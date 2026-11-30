use std::path::PathBuf;
use std::sync::Arc;

use envo_dotenv::{PlatformScope, StructuredEnvPayload};
use envo_platform::GlobalEnvApplyReport;
use envo_sync::{
    AppConfig, AppStateView, ConflictView, DeviceView, FileConflictStrategy, FilePreviewView,
    FileWatcherService, ItemSummaryView, KeyConflictResolution, LocalProject, ProjectView,
    RevisionInfoView, RevisionPreview, SyncEngine, SyncReport, VaultStatusDto,
};
use tauri::State;

pub struct AppRuntime {
    pub engine: Arc<SyncEngine>,
    pub watcher: Arc<FileWatcherService>,
}

fn map_err<E: std::fmt::Display>(err: E) -> String {
    err.to_string()
}

pub fn refresh_watcher_paths(runtime: &AppRuntime) {
    if let Ok(state) = runtime.engine.get_app_state() {
        let mut paths: Vec<PathBuf> = state
            .config
            .workspace_roots
            .iter()
            .map(PathBuf::from)
            .collect();
        if let Ok(projects) = runtime.engine.list_projects() {
            for pv in projects {
                for b in pv.bindings {
                    let p = PathBuf::from(&b.local_path);
                    if !paths.contains(&p) {
                        paths.push(p);
                    }
                }
            }
        }
        if let Err(error) = runtime.watcher.update_watches(&paths) {
            tracing::warn!(%error, "could not update file watches");
        }
    }
}

#[tauri::command]
pub fn get_app_state(runtime: State<'_, AppRuntime>) -> Result<AppStateView, String> {
    runtime.engine.get_app_state().map_err(map_err)
}

#[tauri::command]
pub async fn check_server_status(
    runtime: State<'_, AppRuntime>,
    server_url: String,
) -> Result<VaultStatusDto, String> {
    runtime
        .engine
        .check_server_status(&server_url)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn init_vault(
    runtime: State<'_, AppRuntime>,
    server_url: String,
    setup_token: String,
    device_name: String,
    master_password: String,
) -> Result<String, String> {
    let rec = runtime
        .engine
        .init_vault(&server_url, &setup_token, &device_name, &master_password)
        .await
        .map_err(map_err)?;
    refresh_watcher_paths(&runtime);
    Ok(rec)
}

#[tauri::command]
pub async fn login_device(
    runtime: State<'_, AppRuntime>,
    server_url: String,
    device_name: String,
    master_password: String,
) -> Result<(), String> {
    runtime
        .engine
        .login_device(&server_url, &device_name, &master_password)
        .await
        .map_err(map_err)?;
    let _ = runtime.engine.sync_now().await;
    refresh_watcher_paths(&runtime);
    Ok(())
}

#[tauri::command]
pub async fn recover_vault_with_key(
    runtime: State<'_, AppRuntime>,
    server_url: String,
    recovery_key: String,
    new_master_password: String,
    device_name: String,
) -> Result<(), String> {
    runtime
        .engine
        .recover_vault_with_key(&server_url, &recovery_key, &new_master_password, &device_name)
        .await
        .map_err(map_err)?;
    let _ = runtime.engine.sync_now().await;
    refresh_watcher_paths(&runtime);
    Ok(())
}

#[tauri::command]
pub async fn unlock_with_password(
    runtime: State<'_, AppRuntime>,
    master_password: String,
) -> Result<(), String> {
    runtime
        .engine
        .unlock_with_password(&master_password)
        .await
        .map_err(map_err)?;
    let _ = runtime.engine.sync_now().await;
    refresh_watcher_paths(&runtime);
    Ok(())
}

#[tauri::command]
pub fn lock_vault(runtime: State<'_, AppRuntime>) -> Result<(), String> {
    runtime.engine.lock().map_err(map_err)
}

#[tauri::command]
pub async fn change_master_password(
    runtime: State<'_, AppRuntime>,
    current_password: String,
    new_password: String,
) -> Result<(), String> {
    runtime
        .engine
        .change_master_password(&current_password, &new_password)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn sync_now(runtime: State<'_, AppRuntime>) -> Result<SyncReport, String> {
    let res = runtime.engine.sync_now().await.map_err(map_err)?;
    refresh_watcher_paths(&runtime);
    Ok(res)
}

#[tauri::command]
pub fn update_settings(
    runtime: State<'_, AppRuntime>,
    config: AppConfig,
) -> Result<AppConfig, String> {
    let saved = runtime.engine.update_settings(config).map_err(map_err)?;
    refresh_watcher_paths(&runtime);
    Ok(saved)
}

#[tauri::command]
pub fn set_workspace_roots(
    runtime: State<'_, AppRuntime>,
    roots: Vec<String>,
) -> Result<AppConfig, String> {
    let saved = runtime.engine.set_workspace_roots(roots).map_err(map_err)?;
    refresh_watcher_paths(&runtime);
    Ok(saved)
}

#[tauri::command]
pub async fn scan_workspaces_and_link(
    runtime: State<'_, AppRuntime>,
) -> Result<Vec<String>, String> {
    let linked = runtime
        .engine
        .scan_workspaces_and_link()
        .await
        .map_err(map_err)?;
    let _ = runtime.engine.sync_now().await;
    refresh_watcher_paths(&runtime);
    Ok(linked)
}

#[tauri::command]
pub fn list_projects(runtime: State<'_, AppRuntime>) -> Result<Vec<ProjectView>, String> {
    runtime.engine.list_projects().map_err(map_err)
}

#[tauri::command]
pub async fn bind_local_folder(
    runtime: State<'_, AppRuntime>,
    local_dir: String,
    project_id_override: Option<String>,
) -> Result<LocalProject, String> {
    let proj = runtime
        .engine
        .bind_local_folder(&local_dir, project_id_override)
        .await
        .map_err(map_err)?;
    let _ = runtime.engine.sync_now().await;
    refresh_watcher_paths(&runtime);
    Ok(proj)
}

#[tauri::command]
pub fn unbind_local_folder(
    runtime: State<'_, AppRuntime>,
    project_id: String,
    local_path: String,
) -> Result<(), String> {
    runtime
        .engine
        .unbind_local_folder(&project_id, &local_path)
        .map_err(map_err)?;
    refresh_watcher_paths(&runtime);
    Ok(())
}

#[tauri::command]
pub fn set_project_auto_sync(
    runtime: State<'_, AppRuntime>,
    project_id: String,
    auto_sync: bool,
) -> Result<(), String> {
    runtime
        .engine
        .set_project_auto_sync(&project_id, auto_sync)
        .map_err(map_err)
}

#[tauri::command]
pub async fn set_project_custom_globs(
    runtime: State<'_, AppRuntime>,
    project_id: String,
    custom_globs: Vec<String>,
) -> Result<(), String> {
    runtime
        .engine
        .set_project_custom_globs(&project_id, custom_globs)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub fn list_project_items(
    runtime: State<'_, AppRuntime>,
    project_id: String,
) -> Result<Vec<ItemSummaryView>, String> {
    runtime.engine.list_project_items(&project_id).map_err(map_err)
}

#[tauri::command]
pub async fn enroll_local_file(
    runtime: State<'_, AppRuntime>,
    project_id: String,
    file_path: String,
) -> Result<ItemSummaryView, String> {
    runtime
        .engine
        .enroll_local_file(&project_id, &file_path)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn create_project_dotenv(
    runtime: State<'_, AppRuntime>,
    project_id: String,
    rel_path: String,
) -> Result<ItemSummaryView, String> {
    runtime
        .engine
        .create_project_dotenv(&project_id, &rel_path)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub fn get_dotenv_payload(
    runtime: State<'_, AppRuntime>,
    item_id: String,
) -> Result<StructuredEnvPayload, String> {
    runtime.engine.get_dotenv_payload(&item_id).map_err(map_err)
}

#[tauri::command]
pub async fn save_dotenv_payload(
    runtime: State<'_, AppRuntime>,
    item_id: String,
    payload: StructuredEnvPayload,
) -> Result<(), String> {
    runtime
        .engine
        .save_dotenv_payload(&item_id, payload)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub fn get_global_env_payload(
    runtime: State<'_, AppRuntime>,
) -> Result<StructuredEnvPayload, String> {
    runtime.engine.get_global_env_payload().map_err(map_err)
}

#[tauri::command]
pub async fn save_global_env_payload(
    runtime: State<'_, AppRuntime>,
    payload: StructuredEnvPayload,
) -> Result<GlobalEnvApplyReport, String> {
    runtime
        .engine
        .save_global_env_payload(payload)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub fn uninstall_global_env(runtime: State<'_, AppRuntime>) -> Result<(), String> {
    runtime.engine.uninstall_global_env().map_err(map_err)
}

#[tauri::command]
pub fn get_file_preview(
    runtime: State<'_, AppRuntime>,
    item_id: String,
) -> Result<FilePreviewView, String> {
    runtime.engine.get_file_preview(&item_id).map_err(map_err)
}

#[tauri::command]
pub async fn update_item_rules(
    runtime: State<'_, AppRuntime>,
    item_id: String,
    platform_scope: PlatformScope,
    disabled_for_current_device: bool,
    file_mode: u32,
) -> Result<(), String> {
    runtime
        .engine
        .update_item_rules(
            &item_id,
            platform_scope,
            disabled_for_current_device,
            file_mode,
        )
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn remove_item(runtime: State<'_, AppRuntime>, item_id: String) -> Result<(), String> {
    runtime.engine.remove_item(&item_id).await.map_err(map_err)
}

#[tauri::command]
pub fn list_conflicts(runtime: State<'_, AppRuntime>) -> Result<Vec<ConflictView>, String> {
    runtime.engine.list_conflicts().map_err(map_err)
}

#[tauri::command]
pub async fn resolve_dotenv_conflict(
    runtime: State<'_, AppRuntime>,
    item_id: String,
    resolutions: Vec<KeyConflictResolution>,
) -> Result<(), String> {
    runtime
        .engine
        .resolve_dotenv_conflict(&item_id, resolutions)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn resolve_file_conflict(
    runtime: State<'_, AppRuntime>,
    item_id: String,
    strategy: FileConflictStrategy,
) -> Result<(), String> {
    runtime
        .engine
        .resolve_file_conflict(&item_id, strategy)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn list_revisions(
    runtime: State<'_, AppRuntime>,
    item_id: String,
) -> Result<Vec<RevisionInfoView>, String> {
    runtime.engine.list_revisions(&item_id).await.map_err(map_err)
}

#[tauri::command]
pub async fn preview_revision(
    runtime: State<'_, AppRuntime>,
    item_id: String,
    rev: i64,
) -> Result<RevisionPreview, String> {
    runtime
        .engine
        .preview_revision(&item_id, rev)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn rollback_revision(
    runtime: State<'_, AppRuntime>,
    item_id: String,
    rev: i64,
) -> Result<(), String> {
    runtime
        .engine
        .rollback_revision(&item_id, rev)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn list_devices(runtime: State<'_, AppRuntime>) -> Result<Vec<DeviceView>, String> {
    runtime.engine.list_devices().await.map_err(map_err)
}

#[tauri::command]
pub async fn revoke_device(
    runtime: State<'_, AppRuntime>,
    device_id: String,
) -> Result<(), String> {
    runtime
        .engine
        .revoke_device(&device_id)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn secure_wipe_device(
    runtime: State<'_, AppRuntime>,
    delete_local_secret_files: bool,
) -> Result<(), String> {
    runtime
        .engine
        .secure_wipe_device(delete_local_secret_files)
        .await
        .map_err(map_err)
}
