mod commands;
mod tray;

use std::sync::Arc;
use std::time::Duration;

use commands::{refresh_watcher_paths, AppRuntime};
use envo_crypto::KdfParams;
use envo_dotenv::Platform;
use envo_platform::{GlobalEnvManager, OsKeychainStore};
use envo_sync::{
    EchoGuard, EngineEvent, FileWatcherService, LocalStore, SyncEngine, VaultLockState,
};
use tauri::{Emitter, Manager, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;
use tauri_plugin_notification::NotificationExt;
use tray::setup_tray;

pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .try_init();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .setup(|app| {
            let app_data_dir = app.path().app_data_dir()?;
            let db_path = app_data_dir.join("state.db");
            let store = Arc::new(
                LocalStore::open(&db_path)
                    .map_err(|e| std::io::Error::other(e.to_string()))?,
            );
            let secrets = Arc::new(OsKeychainStore::default());
            let home_dir = dirs::home_dir().unwrap_or_else(|| app_data_dir.clone());
            let global_env = GlobalEnvManager::new(home_dir);
            let echo_guard = EchoGuard::new();

            let engine = Arc::new(SyncEngine::new(
                store,
                secrets,
                global_env,
                echo_guard.clone(),
                Platform::current(),
                KdfParams::default(),
            ));

            // Attempt automatic keychain unlock on startup
            let _ = engine.unlock_from_keychain();

            let (watcher, mut watcher_rx) = FileWatcherService::new(echo_guard);
            let watcher = Arc::new(watcher);
            let runtime = AppRuntime {
                engine: engine.clone(),
                watcher: watcher.clone(),
            };
            refresh_watcher_paths(&runtime);

            tray::setup_popup(app.handle());
            let tray_ctrl = Arc::new(setup_tray(app.handle(), engine.clone())?);

            app.manage(runtime);

            // Bridge EngineEvents -> frontend + tray + OS notifications
            let mut ev_rx = engine.subscribe_events();
            let app_handle_ev = app.handle().clone();
            let eng_ev = engine.clone();
            let tray_ev = tray_ctrl.clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    let event = match ev_rx.recv().await {
                        Ok(event) => event,
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    };
                    let _ = app_handle_ev.emit("envo://event", &event);
                    tray_ev.update_status(&eng_ev);
                    match event {
                        EngineEvent::ConflictDetected { rel_path, .. } => {
                            let _ = app_handle_ev
                                .notification()
                                .builder()
                                .title("Envo 同步冲突")
                                .body(format!("文件 {rel_path} 存在冲突，请打开客户端确认合并方案。"))
                                .show();
                        }
                        EngineEvent::RepoAutoLinked { project_name, .. } => {
                            let _ = app_handle_ev
                                .notification()
                                .builder()
                                .title("Envo 已自动关联项目")
                                .body(format!("检测到仓库 {project_name}，本地配置已自动同步。"))
                                .show();
                        }
                        EngineEvent::DeviceRevoked => {
                            let _ = app_handle_ev
                                .notification()
                                .builder()
                                .title("Envo 设备已吊销")
                                .body("当前设备访问权限已被远程吊销，本地凭据已清理。")
                                .show();
                        }
                        _ => {}
                    }
                }
            });

            // Debounced file watcher -> sync trigger
            let eng_watch = engine.clone();
            tauri::async_runtime::spawn(async move {
                while watcher_rx.recv().await.is_some() {
                    // Debounce burst file changes for 1.5s
                    tokio::time::sleep(Duration::from_millis(1500)).await;
                    while watcher_rx.try_recv().is_ok() {}
                    if let Ok(state) = eng_watch.get_app_state() {
                        if matches!(state.lock_state, VaultLockState::Unlocked) {
                            let _ = eng_watch.sync_now().await;
                        }
                    }
                }
            });

            // Periodic 30s incremental cursor polling
            let eng_poll = engine.clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    let interval_secs = eng_poll
                        .get_app_state()
                        .map(|s| s.config.poll_interval_secs.max(10))
                        .unwrap_or(30);
                    tokio::time::sleep(Duration::from_secs(interval_secs)).await;
                    if let Ok(state) = eng_poll.get_app_state() {
                        if matches!(state.lock_state, VaultLockState::Unlocked) {
                            let _ = eng_poll.sync_now().await;
                        }
                    }
                }
            });

            // Hook window close -> hide to tray, and window focus -> immediate sync
            if let Some(win) = app.get_webview_window("main") {
                if std::env::args_os().any(|arg| arg == "--minimized") {
                    win.hide()?;
                }
                let win_clone = win.clone();
                let eng_focus = engine.clone();
                win.on_window_event(move |event| match event {
                    WindowEvent::CloseRequested { api, .. } => {
                        api.prevent_close();
                        let _ = win_clone.hide();
                    }
                    WindowEvent::Focused(true) => {
                        let eng = eng_focus.clone();
                        tauri::async_runtime::spawn(async move {
                            if let Ok(state) = eng.get_app_state() {
                                if matches!(state.lock_state, VaultLockState::Unlocked) {
                                    let _ = eng.sync_now().await;
                                }
                            }
                        });
                    }
                    _ => {}
                });
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            tray::open_workspace,
            commands::get_app_state,
            commands::check_server_status,
            commands::init_vault,
            commands::login_device,
            commands::recover_vault_with_key,
            commands::unlock_with_password,
            commands::lock_vault,
            commands::change_master_password,
            commands::sync_now,
            commands::update_settings,
            commands::set_workspace_roots,
            commands::scan_workspaces_and_link,
            commands::list_projects,
            commands::bind_local_folder,
            commands::unbind_local_folder,
            commands::set_project_auto_sync,
            commands::set_project_custom_globs,
            commands::list_project_items,
            commands::enroll_local_file,
            commands::create_project_dotenv,
            commands::get_dotenv_payload,
            commands::save_dotenv_payload,
            commands::get_global_env_payload,
            commands::save_global_env_payload,
            commands::uninstall_global_env,
            commands::get_file_preview,
            commands::update_item_rules,
            commands::remove_item,
            commands::list_conflicts,
            commands::resolve_dotenv_conflict,
            commands::resolve_file_conflict,
            commands::list_revisions,
            commands::preview_revision,
            commands::rollback_revision,
            commands::list_devices,
            commands::revoke_device,
            commands::secure_wipe_device,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
