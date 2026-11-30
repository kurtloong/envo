use std::sync::Arc;

use envo_sync::{SyncEngine, VaultLockState};
use tauri::{
    menu::{MenuBuilder, MenuItem, MenuItemBuilder, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, Runtime,
};

pub const TRAY_ID: &str = "main-tray";

pub struct TrayController<R: Runtime> {
    status_item: MenuItem<R>,
}

impl<R: Runtime> TrayController<R> {
    pub fn update_status(&self, engine: &SyncEngine) {
        if let Ok(state) = engine.get_app_state() {
            let label = match state.lock_state {
                VaultLockState::Uninitialized => "状态：未配置".to_string(),
                VaultLockState::Locked => "状态：已锁定".to_string(),
                VaultLockState::Revoked => "状态：设备已吊销".to_string(),
                VaultLockState::Unlocked => {
                    if state.conflict_count > 0 {
                        format!("状态：存在 {} 项冲突", state.conflict_count)
                    } else {
                        format!("状态：已同步（{} 个项目）", state.project_count)
                    }
                }
            };
            let _ = self.status_item.set_text(label);
        }
    }
}

pub fn setup_tray<R: Runtime>(
    app: &AppHandle<R>,
    engine: Arc<SyncEngine>,
) -> tauri::Result<TrayController<R>> {
    let status_item = MenuItemBuilder::with_id("status", "状态：初始化中...")
        .enabled(false)
        .build(app)?;
    let open_item = MenuItemBuilder::with_id("open", "打开 Envo").build(app)?;
    let sync_item = MenuItemBuilder::with_id("sync", "立即同步").build(app)?;
    let lock_item = MenuItemBuilder::with_id("lock", "锁定保险库").build(app)?;
    let quit_item = MenuItemBuilder::with_id("quit", "退出").build(app)?;

    let menu = MenuBuilder::new(app)
        .item(&status_item)
        .item(&PredefinedMenuItem::separator(app)?)
        .item(&open_item)
        .item(&sync_item)
        .item(&lock_item)
        .item(&PredefinedMenuItem::separator(app)?)
        .item(&quit_item)
        .build()?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .tooltip("Envo — 端到端加密环境同步")
        .show_menu_on_left_click(false)
        .on_menu_event({
            let engine = engine.clone();
            move |app_handle, event| match event.id().as_ref() {
                "open" => show_main_window(app_handle),
                "sync" => {
                    let eng = engine.clone();
                    tauri::async_runtime::spawn(async move {
                        let _ = eng.sync_now().await;
                    });
                }
                "lock" => {
                    let _ = engine.lock();
                }
                "quit" => {
                    app_handle.exit(0);
                }
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app)?;
    let controller = TrayController { status_item };
    controller.update_status(&engine);
    Ok(controller)
}

pub fn show_main_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}
