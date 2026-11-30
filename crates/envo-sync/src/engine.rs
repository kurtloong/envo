use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use envo_crypto::{
    blind_index, content_mac, decrypt_aead, decrypt_aead_b64, derive_master_subkeys,
    derive_vault_subkeys, encrypt_aead, encrypt_aead_b64, generate_salt, generate_vault_key,
    unwrap_vault_key_kek, unwrap_vault_key_recovery, wrap_vault_key_kek, wrap_vault_key_recovery,
    KdfParams, RecoveryKey, VaultSubkeys,
};
use envo_dotenv::{
    ingest_local_disk_edit, materialize_for_device, parse_dotenv_to_payload, three_way_merge,
    Platform, PlatformScope, StructuredEntry, StructuredEnvPayload,
};
use envo_platform::{
    atomic_write_bytes, atomic_write_string, detect_git_remote, discover_project_files,
    is_dotenv_filename, normalize_git_remote, scan_workspace_roots, sha256_bytes,
    DiscoveredFileKind, GlobalEnvApplyReport, GlobalEnvManager, SecretStore,
};
use tokio::sync::broadcast;
use zeroize::Zeroizing;

use crate::api::ApiClient;
use crate::error::{Result, SyncError};
use crate::models::{
    AppConfig, AppStateView, ArbitraryFilePayload, AuthLoginRequestDto, AuthRecoverRequestDto,
    ConflictView, DeviceMeta, DeviceView, EngineEvent, FileConflictStrategy, FilePreviewView,
    ItemDto, ItemMeta, ItemStatus, ItemSummaryView, ItemType, ItemUpsertMetaDto, KeyChoice,
    KeyConflictResolution, LocalItemRecord, LocalProject, ProjectBinding, ProjectMeta,
    ProjectUpsertRequestDto, ProjectView, RevisionInfoView, RevisionPreview, StoredConflict,
    SyncReport, VaultInitRequestDto, VaultLockState, VaultPasswordUpdateRequestDto,
    VaultStatusDto,
};
use crate::store::LocalStore;
use crate::watcher::EchoGuard;

const SECRET_VAULT_KEY: &str = "vault_key_b64";
const SECRET_DEVICE_TOKEN: &str = "device_token";
const GLOBAL_ENV_REL_PATH: &str = "__global_env__";

struct UnlockedSession {
    vault_key: Zeroizing<[u8; 32]>,
    device_token: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum StoredPayload {
    Dotenv(StructuredEnvPayload),
    File(ArbitraryFilePayload),
}

pub struct SyncEngine {
    store: Arc<LocalStore>,
    secrets: Arc<dyn SecretStore>,
    global_env: GlobalEnvManager,
    echo_guard: EchoGuard,
    platform: Platform,
    kdf_params: KdfParams,
    session: Mutex<Option<UnlockedSession>>,
    last_synced_at: Mutex<Option<i64>>,
    sync_lock: tokio::sync::Mutex<()>,
    events_tx: broadcast::Sender<EngineEvent>,
}

impl SyncEngine {
    pub fn new(
        store: Arc<LocalStore>,
        secrets: Arc<dyn SecretStore>,
        global_env: GlobalEnvManager,
        echo_guard: EchoGuard,
        platform: Platform,
        kdf_params: KdfParams,
    ) -> Self {
        let (events_tx, _) = broadcast::channel(128);
        Self {
            store,
            secrets,
            global_env,
            echo_guard,
            platform,
            kdf_params,
            session: Mutex::new(None),
            last_synced_at: Mutex::new(None),
            sync_lock: tokio::sync::Mutex::new(()),
            events_tx,
        }
    }

    pub fn subscribe_events(&self) -> broadcast::Receiver<EngineEvent> {
        self.events_tx.subscribe()
    }

    pub fn echo_guard(&self) -> &EchoGuard {
        &self.echo_guard
    }

    fn emit(&self, ev: EngineEvent) {
        let _ = self.events_tx.send(ev);
    }

    fn api_client(&self) -> Result<ApiClient> {
        let cfg = self.store.get_config()?;
        let url = cfg.server_url.ok_or(SyncError::NotConfigured)?;
        Ok(ApiClient::new(&url))
    }

    fn require_unlocked(&self) -> Result<(Zeroizing<[u8; 32]>, VaultSubkeys, String)> {
        let guard = self.session.lock().expect("session mutex poisoned");
        let Some(sess) = guard.as_ref() else {
            return Err(SyncError::Locked);
        };
        let subkeys = derive_vault_subkeys(&sess.vault_key)?;
        Ok((sess.vault_key.clone(), subkeys, sess.device_token.clone()))
    }

    pub fn get_app_state(&self) -> Result<AppStateView> {
        let config = self.store.get_config()?;
        let lock_state = if config.revoked {
            VaultLockState::Revoked
        } else if config.server_url.is_none() {
            VaultLockState::Uninitialized
        } else if self.session.lock().unwrap().is_some() {
            VaultLockState::Unlocked
        } else {
            VaultLockState::Locked
        };
        let (project_count, conflict_count) = self.store.status_counts()?;
        let last_synced_at = *self.last_synced_at.lock().unwrap();
        Ok(AppStateView {
            lock_state,
            config,
            conflict_count,
            project_count,
            last_synced_at,
        })
    }

    pub async fn check_server_status(&self, server_url: &str) -> Result<VaultStatusDto> {
        let client = ApiClient::new(server_url);
        client.get_vault_status().await
    }

    pub async fn init_vault(
        &self,
        server_url: &str,
        setup_token: &str,
        device_name: &str,
        master_password: &str,
    ) -> Result<String> {
        let mut cfg = self.store.get_config()?;
        cfg.server_url = Some(server_url.trim().trim_end_matches('/').to_string());
        cfg.device_name = device_name.trim().to_string();
        cfg.revoked = false;
        cfg.key_epoch = 1;
        cfg.last_sync_seq = 0;

        let salt = generate_salt();
        let master_subkeys = derive_master_subkeys(master_password, &salt, &self.kdf_params)?;
        let vault_key = generate_vault_key();
        let vault_subkeys = derive_vault_subkeys(&vault_key)?;

        let recovery_key = RecoveryKey::generate();
        let recovery_display = recovery_key.format_display();
        let recovery_wrap_key = recovery_key.derive_wrap_key()?;
        let recovery_auth_key = recovery_key.derive_auth_key()?;

        let wrapped_kek = wrap_vault_key_kek(&master_subkeys.kek, &vault_key, 1)?;
        let wrapped_rec = wrap_vault_key_recovery(&recovery_wrap_key, &vault_key, 1)?;

        let device_meta = DeviceMeta {
            device_name: cfg.device_name.clone(),
            os_version: os_label(),
        };
        let device_meta_enc = encrypt_aead_b64(
            &vault_subkeys.data_key,
            &serde_json::to_vec(&device_meta)?,
            device_meta_aad(&cfg.device_id, 1).as_bytes(),
        )?;

        let req = VaultInitRequestDto {
            device_id: cfg.device_id.clone(),
            device_meta_enc,
            platform: self.platform.as_str().to_string(),
            kdf_params: self.kdf_params.clone(),
            kdf_salt: B64.encode(salt),
            wrapped_vault_key_kek: wrapped_kek,
            wrapped_vault_key_recovery: wrapped_rec,
            auth_key_b64: B64.encode(master_subkeys.auth_key),
            recovery_auth_key_b64: B64.encode(*recovery_auth_key),
        };

        let client = ApiClient::new(server_url);
        let resp = client.init_vault(setup_token, &req).await?;
        cfg.key_epoch = resp.key_epoch;

        self.store.save_config(&cfg)?;
        self.persist_session(vault_key, resp.access_token)?;
        self.emit(EngineEvent::LockStateChanged {
            lock_state: VaultLockState::Unlocked,
        });

        Ok(recovery_display.to_string())
    }

    pub async fn login_device(
        &self,
        server_url: &str,
        device_name: &str,
        master_password: &str,
    ) -> Result<()> {
        let client = ApiClient::new(server_url);
        let status = client.get_vault_status().await?;
        if !status.initialized {
            return Err(SyncError::NotConfigured);
        }
        let params = status.kdf_params.ok_or(SyncError::NotConfigured)?;
        let salt_b64 = status.kdf_salt.ok_or(SyncError::NotConfigured)?;
        let salt = B64
            .decode(salt_b64.as_bytes())
            .map_err(|e| SyncError::Other(e.into()))?;

        let master_subkeys = derive_master_subkeys(master_password, &salt, &params)?;

        let mut cfg = self.store.get_config()?;
        cfg.server_url = Some(server_url.trim().trim_end_matches('/').to_string());
        cfg.device_name = device_name.trim().to_string();
        cfg.revoked = false;
        cfg.last_sync_seq = 0;

        // First authenticate using auth_key (with placeholder encrypted meta, or re-update?
        // Actually we don't have vault_key until login returns wrapped_vault_key_kek!
        //Wait: server stores device_meta_enc. If we can't encrypt device_meta_enc before having vault_key,
        // wait: let's check how login handles device_meta_enc!
        // We can send an auth-less or base64 placeholder? No, better: after login returns wrapped_vault_key_kek,
        // wait — why didn't we encrypt device_meta_enc? Because login needs auth_key first, then returns vault_key!
        // So during initial login request, we send a JSON-encoded unencrypted fallback OR we re-register?
        // Wait: to keep server ZERO-KNOWLEDGE even for device_name, we can encrypt device_meta with `auth_key`? No, other devices don't have `auth_key`!
        // Wait: `login` returns `wrapped_vault_key_kek`, then client unwraps `vault_key` and CAN encrypt `device_meta_enc` with `vault_key`!
        // OR even cleaner: client sends a placeholder `"pending"` on first login call, unwraps `vault_key`, and calls login again (or updates) with encrypted `device_meta_enc`!
        // Wait: `POST /api/v1/auth/login` uses `ON CONFLICT(device_id) DO UPDATE SET device_meta_enc = excluded.device_meta_enc`!
        // Calling login or updating? Wait: if we call login twice it creates 2 tokens (the second overwrites token_hash, clean and zero extra endpoints!).
        let pre_req = AuthLoginRequestDto {
            device_id: cfg.device_id.clone(),
            device_meta_enc: "pending".into(),
            platform: self.platform.as_str().to_string(),
            auth_key_b64: B64.encode(master_subkeys.auth_key),
        };
        let pre_resp = client.login(&pre_req).await?;
        let vault_key = unwrap_vault_key_kek(
            &master_subkeys.kek,
            &pre_resp.wrapped_vault_key_kek,
            pre_resp.key_epoch,
        )?;
        let vault_subkeys = derive_vault_subkeys(&vault_key)?;

        let device_meta = DeviceMeta {
            device_name: cfg.device_name.clone(),
            os_version: os_label(),
        };
        let device_meta_enc = encrypt_aead_b64(
            &vault_subkeys.data_key,
            &serde_json::to_vec(&device_meta)?,
            device_meta_aad(&cfg.device_id, pre_resp.key_epoch).as_bytes(),
        )?;
        let final_req = AuthLoginRequestDto {
            device_id: cfg.device_id.clone(),
            device_meta_enc,
            platform: self.platform.as_str().to_string(),
            auth_key_b64: B64.encode(master_subkeys.auth_key),
        };
        let final_resp = client.login(&final_req).await?;
        cfg.key_epoch = final_resp.key_epoch;

        self.store.save_config(&cfg)?;
        self.persist_session(vault_key, final_resp.access_token)?;
        self.emit(EngineEvent::LockStateChanged {
            lock_state: VaultLockState::Unlocked,
        });
        Ok(())
    }

    pub async fn recover_vault_with_key(
        &self,
        server_url: &str,
        recovery_key_input: &str,
        new_master_password: &str,
        device_name: &str,
    ) -> Result<()> {
        let rk = RecoveryKey::parse(recovery_key_input)?;
        let recovery_auth_key = rk.derive_auth_key()?;
        let recovery_wrap_key = rk.derive_wrap_key()?;
        let client = ApiClient::new(server_url);

        // Step 1: fetch wrapped_vault_key_recovery
        let step1 = client
            .recover(&AuthRecoverRequestDto {
                recovery_auth_key_b64: B64.encode(*recovery_auth_key),
                device_id: None,
                device_meta_enc: None,
                platform: None,
                new_kdf_params: None,
                new_kdf_salt: None,
                new_wrapped_vault_key_kek: None,
                new_auth_key_b64: None,
            })
            .await?;

        let vault_key = unwrap_vault_key_recovery(
            &recovery_wrap_key,
            &step1.wrapped_vault_key_recovery,
            step1.key_epoch,
        )?;
        let vault_subkeys = derive_vault_subkeys(&vault_key)?;

        let new_salt = generate_salt();
        let new_master = derive_master_subkeys(new_master_password, &new_salt, &self.kdf_params)?;
        let new_wrapped_kek =
            wrap_vault_key_kek(&new_master.kek, &vault_key, step1.key_epoch)?;

        let mut cfg = self.store.get_config()?;
        cfg.server_url = Some(server_url.trim().trim_end_matches('/').to_string());
        cfg.device_name = device_name.trim().to_string();
        cfg.revoked = false;
        cfg.key_epoch = step1.key_epoch;

        let device_meta = DeviceMeta {
            device_name: cfg.device_name.clone(),
            os_version: os_label(),
        };
        let device_meta_enc = encrypt_aead_b64(
            &vault_subkeys.data_key,
            &serde_json::to_vec(&device_meta)?,
            device_meta_aad(&cfg.device_id, step1.key_epoch).as_bytes(),
        )?;

        let step2 = client
            .recover(&AuthRecoverRequestDto {
                recovery_auth_key_b64: B64.encode(*recovery_auth_key),
                device_id: Some(cfg.device_id.clone()),
                device_meta_enc: Some(device_meta_enc),
                platform: Some(self.platform.as_str().to_string()),
                new_kdf_params: Some(self.kdf_params.clone()),
                new_kdf_salt: Some(B64.encode(new_salt)),
                new_wrapped_vault_key_kek: Some(new_wrapped_kek),
                new_auth_key_b64: Some(B64.encode(new_master.auth_key)),
            })
            .await?;

        let token = step2
            .access_token
            .ok_or_else(|| SyncError::Other(anyhow::anyhow!("missing access_token after recovery")))?;

        self.store.save_config(&cfg)?;
        self.persist_session(vault_key, token)?;
        self.emit(EngineEvent::LockStateChanged {
            lock_state: VaultLockState::Unlocked,
        });
        Ok(())
    }

    pub fn unlock_from_keychain(&self) -> Result<bool> {
        let cfg = self.store.get_config()?;
        if cfg.server_url.is_none() || cfg.revoked {
            return Ok(false);
        }
        let Some(vk_b64) = self.secrets.get_secret(SECRET_VAULT_KEY).map_err(SyncError::Other)?
        else {
            return Ok(false);
        };
        let Some(token) = self
            .secrets
            .get_secret(SECRET_DEVICE_TOKEN)
            .map_err(SyncError::Other)?
        else {
            return Ok(false);
        };

        let raw = B64
            .decode(vk_b64.as_bytes())
            .map_err(|e| SyncError::Other(e.into()))?;
        let arr: [u8; 32] = raw
            .as_slice()
            .try_into()
            .map_err(|_| SyncError::Other(anyhow::anyhow!("invalid cached vault key length")))?;
        let vk = Zeroizing::new(arr);
        self.store.encrypt_legacy_conflicts(&derive_vault_subkeys(&vk)?)?;

        *self.session.lock().unwrap() = Some(UnlockedSession {
            vault_key: vk,
            device_token: token,
        });
        self.emit(EngineEvent::LockStateChanged {
            lock_state: VaultLockState::Unlocked,
        });
        Ok(true)
    }

    pub async fn unlock_with_password(&self, master_password: &str) -> Result<()> {
        let cfg = self.store.get_config()?;
        let server_url = cfg.server_url.clone().ok_or(SyncError::NotConfigured)?;
        let device_name = cfg.device_name.clone();
        self.login_device(&server_url, &device_name, master_password).await
    }

    pub fn lock(&self) -> Result<()> {
        self.secrets.delete_secret(SECRET_VAULT_KEY)?;
        *self.session.lock().unwrap() = None;
        self.emit(EngineEvent::LockStateChanged {
            lock_state: VaultLockState::Locked,
        });
        Ok(())
    }

    pub async fn change_master_password(
        &self,
        current_password: &str,
        new_password: &str,
    ) -> Result<()> {
        let (vault_key, _, token) = self.require_unlocked()?;
        let client = self.api_client()?;
        let status = client.get_vault_status().await?;
        let params = status.kdf_params.ok_or(SyncError::NotConfigured)?;
        let salt_b64 = status.kdf_salt.ok_or(SyncError::NotConfigured)?;
        let epoch = status.key_epoch.unwrap_or(1);
        let salt = B64
            .decode(salt_b64.as_bytes())
            .map_err(|e| SyncError::Other(e.into()))?;

        let cur_sub = derive_master_subkeys(current_password, &salt, &params)?;
        let new_salt = generate_salt();
        let new_sub = derive_master_subkeys(new_password, &new_salt, &self.kdf_params)?;
        let new_wrapped_kek = wrap_vault_key_kek(&new_sub.kek, &vault_key, epoch)?;

        client
            .update_password(
                &token,
                &VaultPasswordUpdateRequestDto {
                    current_auth_key_b64: B64.encode(cur_sub.auth_key),
                    new_kdf_params: self.kdf_params.clone(),
                    new_kdf_salt: B64.encode(new_salt),
                    new_wrapped_vault_key_kek: new_wrapped_kek,
                    new_auth_key_b64: B64.encode(new_sub.auth_key),
                    key_epoch: Some(epoch),
                },
            )
            .await
    }

    fn persist_session(&self, vault_key: Zeroizing<[u8; 32]>, token: String) -> Result<()> {
        self.store.encrypt_legacy_conflicts(&derive_vault_subkeys(&vault_key)?)?;
        let vk_b64 = Zeroizing::new(B64.encode(*vault_key));
        self.secrets
            .set_secret(SECRET_VAULT_KEY, &vk_b64)
            .map_err(SyncError::Other)?;
        self.secrets
            .set_secret(SECRET_DEVICE_TOKEN, &token)
            .map_err(SyncError::Other)?;
        *self.session.lock().unwrap() = Some(UnlockedSession {
            vault_key,
            device_token: token,
        });
        Ok(())
    }

    pub fn update_settings(&self, updated: AppConfig) -> Result<AppConfig> {
        let mut current = self.store.get_config()?;
        current.device_name = updated.device_name;
        current.poll_interval_secs = updated.poll_interval_secs.max(10);
        current.enable_launchctl = updated.enable_launchctl;
        current.autostart = updated.autostart;
        current.workspace_roots = updated.workspace_roots;
        current.custom_globs = updated.custom_globs;
        current.max_file_bytes = updated.max_file_bytes.clamp(1024, 100 * 1024 * 1024);
        self.store.save_config(&current)?;
        Ok(current)
    }

    pub fn set_workspace_roots(&self, roots: Vec<String>) -> Result<AppConfig> {
        let mut cfg = self.store.get_config()?;
        cfg.workspace_roots = roots;
        self.store.save_config(&cfg)?;
        Ok(cfg)
    }

    pub fn list_projects(&self) -> Result<Vec<ProjectView>> {
        let projects = self.store.list_projects(false)?;
        let mut views = Vec::with_capacity(projects.len());
        for project in projects {
            let bindings = self.store.list_bindings(Some(&project.project_id))?;
            let (item_count, conflict_count) = self.store.project_item_counts(&project.project_id)?;
            views.push(ProjectView {
                project,
                bindings,
                item_count,
                conflict_count,
            });
        }
        Ok(views)
    }

    pub fn list_project_items(&self, project_id: &str) -> Result<Vec<ItemSummaryView>> {
        let cfg = self.store.get_config()?;
        let items = self.store.list_items_for_project(project_id)?;
        let (_vk, subkeys, _) = self.require_unlocked()?;
        let mut views = Vec::with_capacity(items.len());
        for item in items {
            let size_bytes = item
                .base_payload_enc
                .as_ref()
                .and_then(|enc| {
                    decrypt_aead(
                        &subkeys.local_key,
                        enc,
                        local_cache_aad(&item.item_id).as_bytes(),
                    )
                    .ok()
                })
                .map(|v| v.len());

            views.push(ItemSummaryView {
                item_id: item.item_id,
                project_id: item.project_id,
                item_type: item.item_type,
                rel_path: item.rel_path,
                file_mode: item.file_mode,
                platform_scope: item.platform_scope,
                disabled_for_current_device: item.disabled_devices.contains(&cfg.device_id),
                current_rev: item.current_rev,
                status: item.status,
                updated_at: item.updated_at,
                size_bytes,
            });
        }
        Ok(views)
    }

    pub fn set_project_auto_sync(&self, project_id: &str, auto_sync: bool) -> Result<()> {
        self.store.set_project_auto_sync(project_id, auto_sync)
    }

    pub async fn set_project_custom_globs(
        &self,
        project_id: &str,
        custom_globs: Vec<String>,
    ) -> Result<()> {
        let (_, subkeys, token) = self.require_unlocked()?;
        let cfg = self.store.get_config()?;
        let mut project = self
            .store
            .get_project(project_id)?
            .ok_or_else(|| SyncError::Other(anyhow::anyhow!("project not found")))?;
        project.custom_globs = custom_globs;
        project.updated_at = chrono::Utc::now().timestamp_millis();
        self.store.upsert_project(&project)?;
        let client = self.api_client()?;
        self.push_project(&client, &token, &subkeys, cfg.key_epoch, &project)
            .await
    }

    pub async fn scan_workspaces_and_link(&self) -> Result<Vec<String>> {
        let (_, subkeys, token) = self.require_unlocked()?;
        let cfg = self.store.get_config()?;
        let client = self.api_client()?;
        let roots: Vec<PathBuf> = cfg.workspace_roots.iter().map(PathBuf::from).collect();
        let discovered = scan_workspace_roots(&roots, 3);

        let mut linked_names = Vec::new();
        for repo in discovered {
            let local_str = repo.local_path.display().to_string();
            let remote_hmac = repo
                .normalized_remote
                .as_deref()
                .map(|r| blind_index(&subkeys.index_key, "remote", r));

            let existing = if let Some(ref hmac) = remote_hmac {
                self.store.find_project_by_remote_hmac(hmac)?
            } else {
                None
            };

            let project = if let Some(p) = existing {
                p
            } else {
                let project_id = uuid::Uuid::new_v4().to_string();
                let new_proj = LocalProject {
                    project_id: project_id.clone(),
                    name: repo.name.clone(),
                    git_remote_normalized: repo.normalized_remote.clone(),
                    remote_hmac: remote_hmac.clone(),
                    custom_globs: Vec::new(),
                    auto_sync: true,
                    deleted: false,
                    updated_at: chrono::Utc::now().timestamp_millis(),
                };
                self.store.upsert_project(&new_proj)?;
                self.push_project(&client, &token, &subkeys, cfg.key_epoch, &new_proj)
                    .await?;
                new_proj
            };

            let current_bindings = self.store.list_bindings(Some(&project.project_id))?;
            let already_bound = current_bindings.iter().any(|b| b.local_path == local_str);
            if !already_bound {
                self.store.add_binding(&ProjectBinding {
                    project_id: project.project_id.clone(),
                    local_path: local_str.clone(),
                    auto_sync: project.auto_sync,
                })?;
                linked_names.push(project.name.clone());
                self.emit(EngineEvent::RepoAutoLinked {
                    project_name: project.name.clone(),
                    local_path: local_str,
                });
            }
        }

        Ok(linked_names)
    }

    pub async fn bind_local_folder(
        &self,
        local_dir: &str,
        project_id_override: Option<String>,
    ) -> Result<LocalProject> {
        let (_, subkeys, token) = self.require_unlocked()?;
        let cfg = self.store.get_config()?;
        let client = self.api_client()?;
        let dir_path = PathBuf::from(local_dir);
        if !dir_path.is_dir() {
            return Err(SyncError::Other(anyhow::anyhow!("selected path is not a directory")));
        }

        let project = if let Some(pid) = project_id_override {
            self.store
                .get_project(&pid)?
                .ok_or_else(|| SyncError::Other(anyhow::anyhow!("project not found")))?
        } else {
            let normalized_remote =
                detect_git_remote(&dir_path).map(|r| normalize_git_remote(&r));
            let remote_hmac = normalized_remote
                .as_deref()
                .map(|r| blind_index(&subkeys.index_key, "remote", r));

            if let Some(ref hmac) = remote_hmac {
                if let Some(found) = self.store.find_project_by_remote_hmac(hmac)? {
                    self.store.add_binding(&ProjectBinding {
                        project_id: found.project_id.clone(),
                        local_path: dir_path.display().to_string(),
                        auto_sync: found.auto_sync,
                    })?;
                    return Ok(found);
                }
            }

            let name = dir_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("project")
                .to_string();
            let created = LocalProject {
                project_id: uuid::Uuid::new_v4().to_string(),
                name,
                git_remote_normalized: normalized_remote,
                remote_hmac,
                custom_globs: Vec::new(),
                auto_sync: true,
                deleted: false,
                updated_at: chrono::Utc::now().timestamp_millis(),
            };
            self.store.upsert_project(&created)?;
            self.push_project(&client, &token, &subkeys, cfg.key_epoch, &created)
                .await?;
            created
        };

        self.store.add_binding(&ProjectBinding {
            project_id: project.project_id.clone(),
            local_path: dir_path.display().to_string(),
            auto_sync: project.auto_sync,
        })?;
        Ok(project)
    }

    pub fn unbind_local_folder(&self, project_id: &str, local_path: &str) -> Result<()> {
        self.store.remove_binding(project_id, local_path)
    }

    pub async fn enroll_local_file(
        &self,
        project_id: &str,
        file_path: &str,
    ) -> Result<ItemSummaryView> {
        let (_, subkeys, token) = self.require_unlocked()?;
        let cfg = self.store.get_config()?;
        let client = self.api_client()?;

        let bindings = self.store.list_bindings(Some(project_id))?;
        let abs = PathBuf::from(file_path);
        let rel_path = bindings
            .iter()
            .find_map(|b| abs.strip_prefix(&b.local_path).ok())
            .map(|rel| {
                rel.components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/")
            })
            .ok_or_else(|| {
                SyncError::Other(anyhow::anyhow!(
                    "file must be inside one of the project's bound directories"
                ))
            })?;

        let raw = fs::read(&abs)?;
        if raw.len() as u64 > cfg.max_file_bytes {
            return Err(SyncError::Other(anyhow::anyhow!(
                "file exceeds max size limit ({} bytes)",
                cfg.max_file_bytes
            )));
        }

        let filename = abs.file_name().and_then(|s| s.to_str()).unwrap_or("");
        let item_type = if is_dotenv_filename(filename) {
            ItemType::Dotenv
        } else {
            ItemType::File
        };

        let payload = match item_type {
            ItemType::Dotenv => {
                let text = String::from_utf8_lossy(&raw);
                StoredPayload::Dotenv(parse_dotenv_to_payload(&text))
            }
            ItemType::File | ItemType::GlobalEnv => StoredPayload::File(ArbitraryFilePayload {
                schema_version: 1,
                content_b64: B64.encode(&raw),
                sha256: sha256_bytes(&raw),
            }),
        };

        let mut item = if let Some(existing) = self
            .store
            .find_item_by_project_path(Some(project_id), &rel_path)?
        {
            existing
        } else {
            LocalItemRecord {
                item_id: uuid::Uuid::new_v4().to_string(),
                project_id: Some(project_id.to_string()),
                item_type,
                rel_path: rel_path.clone(),
                path_hmac: blind_index(&subkeys.index_key, "path", &rel_path),
                file_mode: 0o600,
                platform_scope: PlatformScope::All,
                disabled_devices: BTreeSet::new(),
                current_rev: 0,
                content_hmac: String::new(),
                base_payload_enc: None,
                remote_payload_enc: None,
                conflict_json: None,
                status: ItemStatus::Dirty,
                deleted: false,
                updated_by_device_id: cfg.device_id.clone(),
                updated_at: chrono::Utc::now().timestamp_millis(),
            }
        };

        let plain_bytes = serde_json::to_vec(&payload)?;
        item.remote_payload_enc = Some(encrypt_aead(
            &subkeys.local_key,
            &plain_bytes,
            local_cache_aad(&item.item_id).as_bytes(),
        )?);
        item.status = ItemStatus::Dirty;
        self.store.upsert_item(&item)?;

        self.push_item_payload(&client, &token, &subkeys, &cfg, &mut item, &payload)
            .await?;

        Ok(ItemSummaryView {
            item_id: item.item_id,
            project_id: item.project_id,
            item_type: item.item_type,
            rel_path: item.rel_path,
            file_mode: item.file_mode,
            platform_scope: item.platform_scope,
            disabled_for_current_device: false,
            current_rev: item.current_rev,
            status: item.status,
            updated_at: item.updated_at,
            size_bytes: Some(plain_bytes.len()),
        })
    }

    pub fn get_dotenv_payload(&self, item_id: &str) -> Result<StructuredEnvPayload> {
        let (_, subkeys, _) = self.require_unlocked()?;
        let item = self
            .store
            .get_item(item_id)?
            .ok_or_else(|| SyncError::Other(anyhow::anyhow!("item not found")))?;
        match self.load_effective_local_payload(&subkeys, &item)? {
            Some(StoredPayload::Dotenv(p)) => Ok(p),
            _ => Ok(StructuredEnvPayload::default()),
        }
    }

    pub async fn save_dotenv_payload(
        &self,
        item_id: &str,
        payload: StructuredEnvPayload,
    ) -> Result<()> {
        let (_, subkeys, token) = self.require_unlocked()?;
        let cfg = self.store.get_config()?;
        let client = self.api_client()?;

        let mut item = self
            .store
            .get_item(item_id)?
            .ok_or_else(|| SyncError::Other(anyhow::anyhow!("item not found")))?;

        let wrapped = StoredPayload::Dotenv(payload);
        self.materialize_item_to_disk(&cfg, &item, &wrapped)?;

        let plain_bytes = serde_json::to_vec(&wrapped)?;
        item.remote_payload_enc = Some(encrypt_aead(
            &subkeys.local_key,
            &plain_bytes,
            local_cache_aad(&item.item_id).as_bytes(),
        )?);
        item.status = ItemStatus::Dirty;
        self.store.upsert_item(&item)?;

        self.push_item_payload(&client, &token, &subkeys, &cfg, &mut item, &wrapped)
            .await?;
        Ok(())
    }

    pub async fn create_project_dotenv(
        &self,
        project_id: &str,
        rel_path: &str,
    ) -> Result<ItemSummaryView> {
        let (_, subkeys, token) = self.require_unlocked()?;
        let cfg = self.store.get_config()?;
        let client = self.api_client()?;

        if let Some(existing) = self
            .store
            .find_item_by_project_path(Some(project_id), rel_path)?
        {
            return Ok(ItemSummaryView {
                item_id: existing.item_id,
                project_id: existing.project_id,
                item_type: existing.item_type,
                rel_path: existing.rel_path,
                file_mode: existing.file_mode,
                platform_scope: existing.platform_scope,
                disabled_for_current_device: existing.disabled_devices.contains(&cfg.device_id),
                current_rev: existing.current_rev,
                status: existing.status,
                updated_at: existing.updated_at,
                size_bytes: None,
            });
        }

        let mut item = LocalItemRecord {
            item_id: uuid::Uuid::new_v4().to_string(),
            project_id: Some(project_id.to_string()),
            item_type: ItemType::Dotenv,
            rel_path: rel_path.to_string(),
            path_hmac: blind_index(&subkeys.index_key, "path", rel_path),
            file_mode: 0o600,
            platform_scope: PlatformScope::All,
            disabled_devices: BTreeSet::new(),
            current_rev: 0,
            content_hmac: String::new(),
            base_payload_enc: None,
            remote_payload_enc: None,
            conflict_json: None,
            status: ItemStatus::Dirty,
            deleted: false,
            updated_by_device_id: cfg.device_id.clone(),
            updated_at: chrono::Utc::now().timestamp_millis(),
        };
        let payload = StoredPayload::Dotenv(StructuredEnvPayload::default());
        self.materialize_item_to_disk(&cfg, &item, &payload)?;
        self.push_item_payload(&client, &token, &subkeys, &cfg, &mut item, &payload)
            .await?;

        Ok(ItemSummaryView {
            item_id: item.item_id,
            project_id: item.project_id,
            item_type: item.item_type,
            rel_path: item.rel_path,
            file_mode: item.file_mode,
            platform_scope: item.platform_scope,
            disabled_for_current_device: false,
            current_rev: item.current_rev,
            status: item.status,
            updated_at: item.updated_at,
            size_bytes: Some(0),
        })
    }

    pub fn get_global_env_payload(&self) -> Result<StructuredEnvPayload> {
        let (_, subkeys, _) = self.require_unlocked()?;
        let Some(item) = self
            .store
            .find_item_by_project_path(None, GLOBAL_ENV_REL_PATH)?
        else {
            return Ok(StructuredEnvPayload::default());
        };
        match self.load_effective_local_payload(&subkeys, &item)? {
            Some(StoredPayload::Dotenv(p)) => Ok(p),
            _ => Ok(StructuredEnvPayload::default()),
        }
    }

    pub async fn save_global_env_payload(
        &self,
        payload: StructuredEnvPayload,
    ) -> Result<GlobalEnvApplyReport> {
        let (_, subkeys, token) = self.require_unlocked()?;
        let cfg = self.store.get_config()?;
        let client = self.api_client()?;

        let effective = payload.effective_map(&cfg.device_id, self.platform);
        let report = self
            .global_env
            .apply(&effective, cfg.enable_launchctl)
            .map_err(SyncError::Other)?;

        let mut item = match self
            .store
            .find_item_by_project_path(None, GLOBAL_ENV_REL_PATH)?
        {
            Some(existing) => existing,
            None => LocalItemRecord {
                item_id: uuid::Uuid::new_v4().to_string(),
                project_id: None,
                item_type: ItemType::GlobalEnv,
                rel_path: GLOBAL_ENV_REL_PATH.to_string(),
                path_hmac: blind_index(&subkeys.index_key, "path", GLOBAL_ENV_REL_PATH),
                file_mode: 0o600,
                platform_scope: PlatformScope::All,
                disabled_devices: BTreeSet::new(),
                current_rev: 0,
                content_hmac: String::new(),
                base_payload_enc: None,
                remote_payload_enc: None,
                conflict_json: None,
                status: ItemStatus::Dirty,
                deleted: false,
                updated_by_device_id: cfg.device_id.clone(),
                updated_at: chrono::Utc::now().timestamp_millis(),
            },
        };

        let wrapped = StoredPayload::Dotenv(payload);
        let plain_bytes = serde_json::to_vec(&wrapped)?;
        item.remote_payload_enc = Some(encrypt_aead(
            &subkeys.local_key,
            &plain_bytes,
            local_cache_aad(&item.item_id).as_bytes(),
        )?);
        item.status = ItemStatus::Dirty;
        self.store.upsert_item(&item)?;

        self.push_item_payload(&client, &token, &subkeys, &cfg, &mut item, &wrapped)
            .await?;

        Ok(report)
    }

    pub fn get_file_preview(&self, item_id: &str) -> Result<FilePreviewView> {
        let (_, subkeys, _) = self.require_unlocked()?;
        let item = self
            .store
            .get_item(item_id)?
            .ok_or_else(|| SyncError::Other(anyhow::anyhow!("item not found")))?;
        let Some(StoredPayload::File(file_payload)) =
            self.load_effective_local_payload(&subkeys, &item)?
        else {
            return Err(SyncError::Other(anyhow::anyhow!("item is not an arbitrary file")));
        };
        let raw = B64
            .decode(file_payload.content_b64.as_bytes())
            .map_err(|e| SyncError::Other(e.into()))?;
        let text_preview = std::str::from_utf8(&raw)
            .ok()
            .map(|s| s.chars().take(64 * 1024).collect::<String>());
        Ok(FilePreviewView {
            item_id: item.item_id,
            rel_path: item.rel_path,
            size_bytes: raw.len(),
            sha256: file_payload.sha256,
            is_text: text_preview.is_some(),
            text_preview,
        })
    }

    pub async fn update_item_rules(
        &self,
        item_id: &str,
        platform_scope: PlatformScope,
        disabled_for_current_device: bool,
        file_mode: u32,
    ) -> Result<()> {
        let (_, subkeys, token) = self.require_unlocked()?;
        let cfg = self.store.get_config()?;
        let client = self.api_client()?;

        let mut item = self
            .store
            .get_item(item_id)?
            .ok_or_else(|| SyncError::Other(anyhow::anyhow!("item not found")))?;
        item.platform_scope = platform_scope;
        item.file_mode = file_mode;
        if disabled_for_current_device {
            item.disabled_devices.insert(cfg.device_id.clone());
        } else {
            item.disabled_devices.remove(&cfg.device_id);
        }
        let payload = self
            .load_effective_local_payload(&subkeys, &item)?
            .unwrap_or_else(|| StoredPayload::Dotenv(StructuredEnvPayload::default()));
        self.materialize_item_to_disk(&cfg, &item, &payload)?;
        self.push_item_payload(&client, &token, &subkeys, &cfg, &mut item, &payload)
            .await
    }

    pub async fn remove_item(&self, item_id: &str) -> Result<()> {
        let (_, _, token) = self.require_unlocked()?;
        let client = self.api_client()?;
        let mut item = self
            .store
            .get_item(item_id)?
            .ok_or_else(|| SyncError::Other(anyhow::anyhow!("item not found")))?;
        if item.current_rev > 0 {
            client.delete_item(&token, item_id).await?;
        }
        item.deleted = true;
        self.store.upsert_item(&item)?;
        Ok(())
    }

    pub async fn sync_now(&self) -> Result<SyncReport> {
        let _sync_guard = self.sync_lock.lock().await;
        let (_, subkeys, token) = self.require_unlocked()?;
        let mut cfg = self.store.get_config()?;
        let client = self.api_client()?;

        self.emit(EngineEvent::SyncStarted);
        let mut report = SyncReport::default();

        // 0. Capture unsynced local disk edits on already-bound folders before pulling remote changes
        self.scan_and_mark_local_disk_changes(&subkeys, &cfg)?;

        // 1. Pull incremental changes from server
        loop {
            let changes = match client.sync_changes(&token, cfg.last_sync_seq, 200).await {
                Ok(c) => c,
                Err(SyncError::DeviceRevoked) => {
                    self.handle_local_revocation()?;
                    return Err(SyncError::DeviceRevoked);
                }
                Err(e) => {
                    self.emit(EngineEvent::SyncError {
                        message: e.to_string(),
                    });
                    return Err(e);
                }
            };

            // Check if current device was revoked in events
            for ev in &changes.events {
                if ev.entity_type == "device"
                    && ev.action == "revoke"
                    && ev.entity_id == cfg.device_id
                {
                    self.handle_local_revocation()?;
                    return Err(SyncError::DeviceRevoked);
                }
            }

            // Upsert remote projects
            for p_dto in changes.projects {
                if p_dto.deleted_at.is_some() {
                    if let Some(mut existing) = self.store.get_project(&p_dto.project_id)? {
                        existing.deleted = true;
                        existing.updated_at = p_dto.updated_at;
                        self.store.upsert_project(&existing)?;
                    }
                    continue;
                }
                let meta_bytes = decrypt_aead_b64(
                    &subkeys.data_key,
                    &p_dto.encrypted_meta,
                    project_meta_aad(&p_dto.project_id, cfg.key_epoch).as_bytes(),
                )?;
                let meta: ProjectMeta = serde_json::from_slice(&meta_bytes)?;
                let prev_auto = self
                    .store
                    .get_project(&p_dto.project_id)?
                    .map(|p| p.auto_sync)
                    .unwrap_or(true);
                self.store.upsert_project(&LocalProject {
                    project_id: p_dto.project_id,
                    name: meta.name,
                    git_remote_normalized: meta.git_remote_normalized,
                    remote_hmac: p_dto.remote_hmac,
                    custom_globs: meta.custom_globs,
                    auto_sync: prev_auto,
                    deleted: false,
                    updated_at: p_dto.updated_at,
                })?;
                report.pulled_projects += 1;
            }

            // Auto-link matching workspace repos on this machine
            let newly_linked = self.auto_link_existing_workspaces(&subkeys, &cfg)?;
            report.auto_linked_projects.extend(newly_linked);

            // Process changed items
            for i_dto in changes.items {
                self.reconcile_remote_item(&client, &token, &subkeys, &cfg, i_dto, &mut report)
                    .await?;
            }

            cfg.last_sync_seq = changes.latest_seq;
            self.store.save_config(&cfg)?;

            if !changes.has_more {
                break;
            }
        }

        // Also check workspace roots for any newly cloned repos matching already-known projects
        let newly_linked = self.auto_link_existing_workspaces(&subkeys, &cfg)?;
        for name in newly_linked {
            if !report.auto_linked_projects.contains(&name) {
                report.auto_linked_projects.push(name);
            }
        }

        // Materialize synced items to any newly bound project folders
        self.materialize_missing_project_files(&subkeys, &cfg)?;

        // 2. Scan local bound folders (auto_sync enabled) for local disk edits & new untracked env files
        self.scan_and_mark_local_disk_changes(&subkeys, &cfg)?;

        // 3. Push any dirty local items
        let dirty_items = self.store.list_items_by_status(Some(ItemStatus::Dirty))?;
        for mut item in dirty_items {
            if let Some(ref pid) = item.project_id {
                if let Some(proj) = self.store.get_project(pid)? {
                    if !proj.auto_sync {
                        continue;
                    }
                }
            }
            let Some(payload) = self.load_effective_local_payload(&subkeys, &item)? else {
                continue;
            };
            match self
                .push_item_payload(&client, &token, &subkeys, &cfg, &mut item, &payload)
                .await
            {
                Ok(()) => {
                    report.pushed_items += 1;
                }
                Err(SyncError::DeviceRevoked) => {
                    self.handle_local_revocation()?;
                    return Err(SyncError::DeviceRevoked);
                }
                Err(SyncError::Conflict { current_rev, .. }) => {
                    self.handle_push_conflict(
                        &client,
                        &token,
                        &subkeys,
                        &cfg,
                        &mut item,
                        &payload,
                        current_rev,
                        &mut report,
                    )
                    .await?;
                }
                Err(e) => return Err(e),
            }
        }

        // Apply global env if present
        if let Some(global_item) = self
            .store
            .find_item_by_project_path(None, GLOBAL_ENV_REL_PATH)?
        {
            if global_item.status != ItemStatus::Conflict {
                if let Some(StoredPayload::Dotenv(p)) =
                    self.load_effective_local_payload(&subkeys, &global_item)?
                {
                    let eff = p.effective_map(&cfg.device_id, self.platform);
                    self.global_env.apply(&eff, cfg.enable_launchctl)?;
                    report.global_env_applied = true;
                }
            }
        }

        *self.last_synced_at.lock().unwrap() = Some(chrono::Utc::now().timestamp_millis());
        self.emit(EngineEvent::SyncCompleted {
            report: report.clone(),
        });
        Ok(report)
    }

    pub fn list_conflicts(&self) -> Result<Vec<ConflictView>> {
        let (_, subkeys, _) = self.require_unlocked()?;
        let projects: BTreeMap<String, String> = self
            .store
            .list_projects(true)?
            .into_iter()
            .map(|p| (p.project_id, p.name))
            .collect();
        let items = self.store.list_items_by_status(Some(ItemStatus::Conflict))?;
        let mut out = Vec::new();
        for item in items {
            let Some(ref cj) = item.conflict_json else {
                continue;
            };
            let conflict: StoredConflict = decrypt_conflict(&subkeys, &item.item_id, cj)?;
            let project_name = item
                .project_id
                .as_ref()
                .and_then(|pid| projects.get(pid).cloned());
            out.push(ConflictView {
                item_id: item.item_id,
                project_id: item.project_id,
                project_name,
                item_type: item.item_type,
                rel_path: item.rel_path,
                conflict,
            });
        }
        Ok(out)
    }

    pub async fn resolve_dotenv_conflict(
        &self,
        item_id: &str,
        resolutions: Vec<KeyConflictResolution>,
    ) -> Result<()> {
        let (_, subkeys, token) = self.require_unlocked()?;
        let cfg = self.store.get_config()?;
        let client = self.api_client()?;

        let mut item = self
            .store
            .get_item(item_id)?
            .ok_or_else(|| SyncError::Other(anyhow::anyhow!("item not found")))?;
        let Some(ref cj) = item.conflict_json else {
            return Err(SyncError::Other(anyhow::anyhow!("item has no conflict")));
        };
        let StoredConflict::Dotenv {
            remote_rev,
            remote_payload,
            local_payload,
            conflicts,
        } = decrypt_conflict(&subkeys, &item.item_id, cj)?
        else {
            return Err(SyncError::Other(anyhow::anyhow!("expected dotenv conflict")));
        };

        let base_payload = match self.load_base_payload(&subkeys, &item)? {
            Some(StoredPayload::Dotenv(b)) => b,
            _ => StructuredEnvPayload::default(),
        };
        let merge_res = three_way_merge(&base_payload, &local_payload, &remote_payload);
        let mut resolved_entries: BTreeMap<String, StructuredEntry> = merge_res
            .merged
            .entries
            .into_iter()
            .map(|e| (e.key.clone(), e))
            .collect();

        let choice_map: BTreeMap<String, KeyChoice> = resolutions
            .into_iter()
            .map(|r| (r.key, r.choice))
            .collect();

        for kc in conflicts {
            let choice = choice_map.get(&kc.key).unwrap_or(&KeyChoice::Local);
            match choice {
                KeyChoice::Local => {
                    if let Some(le) = kc.local {
                        resolved_entries.insert(kc.key, le);
                    } else {
                        resolved_entries.remove(&kc.key);
                    }
                }
                KeyChoice::Remote => {
                    if let Some(re) = kc.remote {
                        resolved_entries.insert(kc.key, re);
                    } else {
                        resolved_entries.remove(&kc.key);
                    }
                }
                KeyChoice::Custom { value } => {
                    let mut entry = kc.local.or(kc.remote).unwrap_or(StructuredEntry {
                        key: kc.key.clone(),
                        base_value: value.clone(),
                        platform_scope: PlatformScope::All,
                        device_overrides: BTreeMap::new(),
                        comment: None,
                        order: resolved_entries.len() as i32,
                    });
                    entry.base_value = value.clone();
                    resolved_entries.insert(kc.key, entry);
                }
            }
        }

        let mut final_entries: Vec<StructuredEntry> = resolved_entries.into_values().collect();
        final_entries.sort_by_key(|e| (e.order, e.key.clone()));
        let final_payload = StoredPayload::Dotenv(StructuredEnvPayload {
            schema_version: 1,
            entries: final_entries,
        });

        item.current_rev = remote_rev;
        item.base_payload_enc = item.remote_payload_enc.clone();
        item.conflict_json = None;
        item.status = ItemStatus::Dirty;

        if item.item_type == ItemType::GlobalEnv {
            if let StoredPayload::Dotenv(ref p) = final_payload {
                let eff = p.effective_map(&cfg.device_id, self.platform);
                let _ = self.global_env.apply(&eff, cfg.enable_launchctl);
            }
        } else {
            self.materialize_item_to_disk(&cfg, &item, &final_payload)?;
        }

        self.push_item_payload(&client, &token, &subkeys, &cfg, &mut item, &final_payload)
            .await?;
        Ok(())
    }

    pub async fn resolve_file_conflict(
        &self,
        item_id: &str,
        strategy: FileConflictStrategy,
    ) -> Result<()> {
        let (_, subkeys, token) = self.require_unlocked()?;
        let cfg = self.store.get_config()?;
        let client = self.api_client()?;

        let mut item = self
            .store
            .get_item(item_id)?
            .ok_or_else(|| SyncError::Other(anyhow::anyhow!("item not found")))?;
        let Some(ref cj) = item.conflict_json else {
            return Err(SyncError::Other(anyhow::anyhow!("item has no conflict")));
        };
        let StoredConflict::File {
            remote_rev,
            remote_payload,
            local_payload,
        } = decrypt_conflict(&subkeys, &item.item_id, cj)?
        else {
            return Err(SyncError::Other(anyhow::anyhow!("expected file conflict")));
        };

        let remote_bytes = B64
            .decode(remote_payload.content_b64.as_bytes())
            .map_err(|e| SyncError::Other(e.into()))?;
        let local_bytes = B64
            .decode(local_payload.content_b64.as_bytes())
            .map_err(|e| SyncError::Other(e.into()))?;

        match strategy {
            FileConflictStrategy::UseRemoteWithBackup => {
                if let Some(ref pid) = item.project_id {
                    for binding in self.store.list_bindings(Some(pid))? {
                        let bak_path = PathBuf::from(&binding.local_path)
                            .join(format!("{}.bak", item.rel_path));
                        let _ = atomic_write_bytes(&bak_path, &local_bytes, true);
                    }
                }
                let wrapped = StoredPayload::File(remote_payload);
                self.materialize_item_to_disk(&cfg, &item, &wrapped)?;
                let enc = encrypt_aead(
                    &subkeys.local_key,
                    &serde_json::to_vec(&wrapped)?,
                    local_cache_aad(&item.item_id).as_bytes(),
                )?;
                item.base_payload_enc = Some(enc);
                item.remote_payload_enc = None;
                item.conflict_json = None;
                item.current_rev = remote_rev;
                item.status = ItemStatus::Synced;
                self.store.upsert_item(&item)?;
            }
            FileConflictStrategy::KeepLocal => {
                let wrapped = StoredPayload::File(local_payload);
                item.current_rev = remote_rev;
                item.conflict_json = None;
                item.status = ItemStatus::Dirty;
                self.push_item_payload(&client, &token, &subkeys, &cfg, &mut item, &wrapped)
                    .await?;
            }
            FileConflictStrategy::SaveCopy => {
                if let Some(ref pid) = item.project_id {
                    for binding in self.store.list_bindings(Some(pid))? {
                        let copy_path = PathBuf::from(&binding.local_path)
                            .join(format!("{}.remote-copy", item.rel_path));
                        let _ = atomic_write_bytes(&copy_path, &remote_bytes, true);
                    }
                }
                let wrapped = StoredPayload::File(local_payload);
                item.current_rev = remote_rev;
                item.conflict_json = None;
                item.status = ItemStatus::Dirty;
                self.push_item_payload(&client, &token, &subkeys, &cfg, &mut item, &wrapped)
                    .await?;
            }
        }

        Ok(())
    }

    pub async fn list_revisions(&self, item_id: &str) -> Result<Vec<RevisionInfoView>> {
        let (_, subkeys, token) = self.require_unlocked()?;
        let cfg = self.store.get_config()?;
        let client = self.api_client()?;
        let revs = client.list_item_revisions(&token, item_id).await?;
        let devices = client.list_devices(&token).await.unwrap_or_default();

        let mut dev_names = BTreeMap::new();
        for d in devices {
            if let Ok(bytes) = decrypt_aead_b64(
                &subkeys.data_key,
                &d.device_meta_enc,
                device_meta_aad(&d.device_id, cfg.key_epoch).as_bytes(),
            ) {
                if let Ok(meta) = serde_json::from_slice::<DeviceMeta>(&bytes) {
                    dev_names.insert(d.device_id, meta.device_name);
                }
            }
        }

        Ok(revs
            .into_iter()
            .map(|r| RevisionInfoView {
                updated_by_device_name: dev_names.get(&r.updated_by_device_id).cloned(),
                item_id: r.item_id,
                rev: r.rev,
                size_bytes: r.size_bytes,
                updated_by_device_id: r.updated_by_device_id,
                created_at: r.created_at,
            })
            .collect())
    }

    pub async fn preview_revision(&self, item_id: &str, rev: i64) -> Result<RevisionPreview> {
        let (_, subkeys, token) = self.require_unlocked()?;
        let cfg = self.store.get_config()?;
        let client = self.api_client()?;
        let item = self
            .store
            .get_item(item_id)?
            .ok_or_else(|| SyncError::Other(anyhow::anyhow!("item not found")))?;

        let (_, blob) = client.get_item_blob(&token, item_id, Some(rev)).await?;
        let plain = decrypt_aead(
            &subkeys.data_key,
            &blob,
            item_blob_aad(item.project_id.as_deref(), item_id, rev, cfg.key_epoch).as_bytes(),
        )?;
        let payload: StoredPayload = serde_json::from_slice(&plain)?;
        match payload {
            StoredPayload::Dotenv(p) => Ok(RevisionPreview::Dotenv { rev, payload: p }),
            StoredPayload::File(f) => {
                let raw = B64
                    .decode(f.content_b64.as_bytes())
                    .map_err(|e| SyncError::Other(e.into()))?;
                let text_preview = std::str::from_utf8(&raw)
                    .ok()
                    .map(|s| s.chars().take(64 * 1024).collect());
                Ok(RevisionPreview::File {
                    rev,
                    size_bytes: raw.len(),
                    is_text: text_preview.is_some(),
                    text_preview,
                    sha256: f.sha256,
                })
            }
        }
    }

    pub async fn rollback_revision(&self, item_id: &str, rev: i64) -> Result<()> {
        let (_, subkeys, token) = self.require_unlocked()?;
        let cfg = self.store.get_config()?;
        let client = self.api_client()?;

        let mut item = self
            .store
            .get_item(item_id)?
            .ok_or_else(|| SyncError::Other(anyhow::anyhow!("item not found")))?;

        let (_, blob) = client.get_item_blob(&token, item_id, Some(rev)).await?;
        let plain = decrypt_aead(
            &subkeys.data_key,
            &blob,
            item_blob_aad(item.project_id.as_deref(), item_id, rev, cfg.key_epoch).as_bytes(),
        )?;
        let payload: StoredPayload = serde_json::from_slice(&plain)?;

        if item.item_type == ItemType::GlobalEnv {
            if let StoredPayload::Dotenv(ref p) = payload {
                let eff = p.effective_map(&cfg.device_id, self.platform);
                let _ = self.global_env.apply(&eff, cfg.enable_launchctl);
            }
        } else {
            self.materialize_item_to_disk(&cfg, &item, &payload)?;
        }

        item.conflict_json = None;
        item.status = ItemStatus::Dirty;
        self.push_item_payload(&client, &token, &subkeys, &cfg, &mut item, &payload)
            .await?;
        Ok(())
    }

    pub async fn list_devices(&self) -> Result<Vec<DeviceView>> {
        let (_, subkeys, token) = self.require_unlocked()?;
        let cfg = self.store.get_config()?;
        let client = self.api_client()?;
        let raw = client.list_devices(&token).await?;

        let mut out = Vec::with_capacity(raw.len());
        for d in raw {
            let meta = decrypt_aead_b64(
                &subkeys.data_key,
                &d.device_meta_enc,
                device_meta_aad(&d.device_id, cfg.key_epoch).as_bytes(),
            )
            .ok()
            .and_then(|bytes| serde_json::from_slice::<DeviceMeta>(&bytes).ok())
            .unwrap_or(DeviceMeta {
                device_name: d.device_id.clone(),
                os_version: d.platform.clone(),
            });

            out.push(DeviceView {
                is_current: d.device_id == cfg.device_id,
                device_id: d.device_id,
                device_name: meta.device_name,
                os_version: meta.os_version,
                platform: d.platform,
                created_at: d.created_at,
                last_seen_at: d.last_seen_at,
                revoked_at: d.revoked_at,
            });
        }
        Ok(out)
    }

    pub async fn revoke_device(&self, device_id: &str) -> Result<()> {
        let (_, _, token) = self.require_unlocked()?;
        let cfg = self.store.get_config()?;
        let client = self.api_client()?;
        client.revoke_device(&token, device_id).await?;
        if device_id == cfg.device_id {
            self.handle_local_revocation()?;
        }
        Ok(())
    }

    pub fn uninstall_global_env(&self) -> Result<()> {
        let cfg = self.store.get_config()?;
        self.global_env
            .uninstall(cfg.enable_launchctl)
            .map_err(SyncError::Other)
    }

    pub async fn secure_wipe_device(&self, delete_local_secret_files: bool) -> Result<()> {
        let cfg = self.store.get_config()?;
        let current_token = self
            .secrets
            .get_secret(SECRET_DEVICE_TOKEN)
            .ok()
            .flatten();

        // Best-effort remote self-revoke before clearing local credentials
        if let (Some(url), Some(tok)) = (cfg.server_url.as_deref(), current_token.as_deref()) {
            let client = ApiClient::new(url);
            let _ = client.revoke_device(tok, &cfg.device_id).await;
        }

        if delete_local_secret_files {
            let items = self.store.list_items_by_status(None).unwrap_or_default();
            for item in items {
                if let Some(ref pid) = item.project_id {
                    if let Ok(bindings) = self.store.list_bindings(Some(pid)) {
                        for b in bindings {
                            let target = PathBuf::from(&b.local_path).join(&item.rel_path);
                            if target.is_file() {
                                let _ = fs::remove_file(&target);
                            }
                        }
                    }
                }
            }
        }

        let _ = self.global_env.uninstall(cfg.enable_launchctl);
        let _ = self.secrets.delete_secret(SECRET_VAULT_KEY);
        let _ = self.secrets.delete_secret(SECRET_DEVICE_TOKEN);
        *self.session.lock().unwrap() = None;
        self.store.clear_all_data()?;

        self.emit(EngineEvent::LockStateChanged {
            lock_state: VaultLockState::Uninitialized,
        });
        Ok(())
    }

    // --- Internal helpers ---

    fn handle_local_revocation(&self) -> Result<()> {
        let mut cfg = self.store.get_config()?;
        cfg.revoked = true;
        self.store.save_config(&cfg)?;
        *self.session.lock().unwrap() = None;
        let _ = self.secrets.delete_secret(SECRET_VAULT_KEY);
        let _ = self.secrets.delete_secret(SECRET_DEVICE_TOKEN);
        self.emit(EngineEvent::DeviceRevoked);
        self.emit(EngineEvent::LockStateChanged {
            lock_state: VaultLockState::Revoked,
        });
        Ok(())
    }

    async fn push_project(
        &self,
        client: &ApiClient,
        token: &str,
        subkeys: &VaultSubkeys,
        key_epoch: u32,
        project: &LocalProject,
    ) -> Result<()> {
        let meta = ProjectMeta {
            name: project.name.clone(),
            git_remote_normalized: project.git_remote_normalized.clone(),
            custom_globs: project.custom_globs.clone(),
        };
        let encrypted_meta = encrypt_aead_b64(
            &subkeys.data_key,
            &serde_json::to_vec(&meta)?,
            project_meta_aad(&project.project_id, key_epoch).as_bytes(),
        )?;
        client
            .upsert_project(
                token,
                &project.project_id,
                &ProjectUpsertRequestDto {
                    remote_hmac: project.remote_hmac.clone(),
                    encrypted_meta,
                },
            )
            .await?;
        Ok(())
    }

    async fn push_item_payload(
        &self,
        client: &ApiClient,
        token: &str,
        subkeys: &VaultSubkeys,
        cfg: &AppConfig,
        item: &mut LocalItemRecord,
        payload: &StoredPayload,
    ) -> Result<()> {
        let next_rev = item.current_rev + 1;
        let plain_bytes = serde_json::to_vec(payload)?;
        let blob_cipher = encrypt_aead(
            &subkeys.data_key,
            &plain_bytes,
            item_blob_aad(
                item.project_id.as_deref(),
                &item.item_id,
                next_rev,
                cfg.key_epoch,
            )
            .as_bytes(),
        )?;
        let item_meta = ItemMeta {
            rel_path: item.rel_path.clone(),
            file_mode: item.file_mode,
            platform_scope: item.platform_scope,
            disabled_devices: item.disabled_devices.clone(),
        };
        let encrypted_meta = encrypt_aead_b64(
            &subkeys.data_key,
            &serde_json::to_vec(&item_meta)?,
            item_meta_aad(item.project_id.as_deref(), &item.item_id, cfg.key_epoch).as_bytes(),
        )?;

        let c_mac = content_mac(&subkeys.index_key, &plain_bytes);
        let dto = client
            .put_item(
                token,
                &item.item_id,
                &ItemUpsertMetaDto {
                    project_id: item.project_id.clone(),
                    item_type: item.item_type.as_str().to_string(),
                    path_hmac: item.path_hmac.clone(),
                    encrypted_meta,
                    content_hmac: c_mac.clone(),
                    expected_rev: item.current_rev,
                },
                blob_cipher,
            )
            .await?;

        let local_enc = encrypt_aead(
            &subkeys.local_key,
            &plain_bytes,
            local_cache_aad(&item.item_id).as_bytes(),
        )?;

        item.current_rev = dto.current_rev;
        item.content_hmac = dto.content_hmac;
        item.base_payload_enc = Some(local_enc);
        item.remote_payload_enc = None;
        item.conflict_json = None;
        item.status = ItemStatus::Synced;
        item.updated_by_device_id = dto.updated_by_device_id;
        item.updated_at = dto.updated_at;
        self.store.upsert_item(item)?;
        Ok(())
    }

    async fn reconcile_remote_item(
        &self,
        client: &ApiClient,
        token: &str,
        subkeys: &VaultSubkeys,
        cfg: &AppConfig,
        dto: ItemDto,
        report: &mut SyncReport,
    ) -> Result<()> {
        let item_type = ItemType::parse(&dto.item_type).unwrap_or(ItemType::File);
        if dto.deleted_at.is_some() {
            if let Some(mut existing) = self.store.get_item(&dto.item_id)? {
                existing.deleted = true;
                existing.current_rev = dto.current_rev;
                existing.updated_at = dto.updated_at;
                self.store.upsert_item(&existing)?;
            }
            return Ok(());
        }

        let existing_opt = self.store.get_item(&dto.item_id)?;
        if let Some(ref existing) = existing_opt {
            if existing.current_rev >= dto.current_rev || existing.status == ItemStatus::Conflict {
                return Ok(());
            }
        }

        let meta_bytes = decrypt_aead_b64(
            &subkeys.data_key,
            &dto.encrypted_meta,
            item_meta_aad(dto.project_id.as_deref(), &dto.item_id, cfg.key_epoch).as_bytes(),
        )?;
        let item_meta: ItemMeta = serde_json::from_slice(&meta_bytes)?;

        let (_, blob_bytes) = client
            .get_item_blob(token, &dto.item_id, Some(dto.current_rev))
            .await?;
        let plain_bytes = decrypt_aead(
            &subkeys.data_key,
            &blob_bytes,
            item_blob_aad(
                dto.project_id.as_deref(),
                &dto.item_id,
                dto.current_rev,
                cfg.key_epoch,
            )
            .as_bytes(),
        )?;
        let remote_payload: StoredPayload = serde_json::from_slice(&plain_bytes)?;
        let remote_local_enc = encrypt_aead(
            &subkeys.local_key,
            &plain_bytes,
            local_cache_aad(&dto.item_id).as_bytes(),
        )?;

        if let Some(mut existing) = existing_opt {
            if existing.status == ItemStatus::Dirty {
                if let Some(local_payload) = self.load_effective_local_payload(subkeys, &existing)? {
                    self.merge_or_mark_conflict(
                        client,
                        token,
                        subkeys,
                        cfg,
                        &mut existing,
                        &local_payload,
                        &remote_payload,
                        dto.current_rev,
                        &remote_local_enc,
                        report,
                    )
                    .await?;
                    return Ok(());
                }
            }

            existing.project_id = dto.project_id;
            existing.item_type = item_type;
            existing.rel_path = item_meta.rel_path;
            existing.path_hmac = dto.path_hmac;
            existing.file_mode = item_meta.file_mode;
            existing.platform_scope = item_meta.platform_scope;
            existing.disabled_devices = item_meta.disabled_devices;
            existing.current_rev = dto.current_rev;
            existing.content_hmac = dto.content_hmac;
            existing.base_payload_enc = Some(remote_local_enc);
            existing.remote_payload_enc = None;
            existing.conflict_json = None;
            existing.status = ItemStatus::Synced;
            existing.updated_by_device_id = dto.updated_by_device_id;
            existing.updated_at = dto.updated_at;
            self.store.upsert_item(&existing)?;
            self.materialize_item_to_disk(cfg, &existing, &remote_payload)?;
        } else {
            let new_item = LocalItemRecord {
                item_id: dto.item_id,
                project_id: dto.project_id,
                item_type,
                rel_path: item_meta.rel_path,
                path_hmac: dto.path_hmac,
                file_mode: item_meta.file_mode,
                platform_scope: item_meta.platform_scope,
                disabled_devices: item_meta.disabled_devices,
                current_rev: dto.current_rev,
                content_hmac: dto.content_hmac,
                base_payload_enc: Some(remote_local_enc),
                remote_payload_enc: None,
                conflict_json: None,
                status: ItemStatus::Synced,
                deleted: false,
                updated_by_device_id: dto.updated_by_device_id,
                updated_at: dto.updated_at,
            };
            self.store.upsert_item(&new_item)?;
            self.materialize_item_to_disk(cfg, &new_item, &remote_payload)?;
        }

        report.pulled_items += 1;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    async fn handle_push_conflict(
        &self,
        client: &ApiClient,
        token: &str,
        subkeys: &VaultSubkeys,
        cfg: &AppConfig,
        item: &mut LocalItemRecord,
        local_payload: &StoredPayload,
        remote_rev: i64,
        report: &mut SyncReport,
    ) -> Result<()> {
        let (_, blob) = client
            .get_item_blob(token, &item.item_id, Some(remote_rev))
            .await?;
        let plain = decrypt_aead(
            &subkeys.data_key,
            &blob,
            item_blob_aad(
                item.project_id.as_deref(),
                &item.item_id,
                remote_rev,
                cfg.key_epoch,
            )
            .as_bytes(),
        )?;
        let remote_payload: StoredPayload = serde_json::from_slice(&plain)?;
        let remote_local_enc = encrypt_aead(
            &subkeys.local_key,
            &plain,
            local_cache_aad(&item.item_id).as_bytes(),
        )?;

        self.merge_or_mark_conflict(
            client,
            token,
            subkeys,
            cfg,
            item,
            local_payload,
            &remote_payload,
            remote_rev,
            &remote_local_enc,
            report,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn merge_or_mark_conflict(
        &self,
        client: &ApiClient,
        token: &str,
        subkeys: &VaultSubkeys,
        cfg: &AppConfig,
        item: &mut LocalItemRecord,
        local_payload: &StoredPayload,
        remote_payload: &StoredPayload,
        remote_rev: i64,
        remote_local_enc: &[u8],
        report: &mut SyncReport,
    ) -> Result<()> {
        match (local_payload, remote_payload) {
            (StoredPayload::Dotenv(local_env), StoredPayload::Dotenv(remote_env)) => {
                let base_env = match self.load_base_payload(subkeys, item)? {
                    Some(StoredPayload::Dotenv(b)) => b,
                    _ => StructuredEnvPayload::default(),
                };
                let merge_res = three_way_merge(&base_env, local_env, remote_env);
                if merge_res.is_clean() {
                    let merged_wrapped = StoredPayload::Dotenv(merge_res.merged);
                    item.current_rev = remote_rev;
                    item.base_payload_enc = Some(remote_local_enc.to_vec());
                    self.materialize_item_to_disk(cfg, item, &merged_wrapped)?;
                    self.push_item_payload(client, token, subkeys, cfg, item, &merged_wrapped)
                        .await?;
                    report.pushed_items += 1;
                } else {
                    let stored = StoredConflict::Dotenv {
                        remote_rev,
                        remote_payload: remote_env.clone(),
                        local_payload: local_env.clone(),
                        conflicts: merge_res.conflicts,
                    };
                    item.remote_payload_enc = Some(remote_local_enc.to_vec());
                    item.conflict_json = Some(encrypt_conflict(subkeys, &item.item_id, &serde_json::to_vec(&stored)?)?);
                    item.status = ItemStatus::Conflict;
                    self.store.upsert_item(item)?;
                    report.conflicts.push(item.rel_path.clone());
                    self.emit(EngineEvent::ConflictDetected {
                        item_id: item.item_id.clone(),
                        rel_path: item.rel_path.clone(),
                    });
                }
            }
            (StoredPayload::File(local_file), StoredPayload::File(remote_file)) => {
                if local_file.sha256 == remote_file.sha256 {
                    item.current_rev = remote_rev;
                    item.base_payload_enc = Some(remote_local_enc.to_vec());
                    item.remote_payload_enc = None;
                    item.conflict_json = None;
                    item.status = ItemStatus::Synced;
                    self.store.upsert_item(item)?;
                } else {
                    let stored = StoredConflict::File {
                        remote_rev,
                        remote_payload: remote_file.clone(),
                        local_payload: local_file.clone(),
                    };
                    item.remote_payload_enc = Some(remote_local_enc.to_vec());
                    item.conflict_json = Some(encrypt_conflict(subkeys, &item.item_id, &serde_json::to_vec(&stored)?)?);
                    item.status = ItemStatus::Conflict;
                    self.store.upsert_item(item)?;
                    report.conflicts.push(item.rel_path.clone());
                    self.emit(EngineEvent::ConflictDetected {
                        item_id: item.item_id.clone(),
                        rel_path: item.rel_path.clone(),
                    });
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn auto_link_existing_workspaces(
        &self,
        subkeys: &VaultSubkeys,
        cfg: &AppConfig,
    ) -> Result<Vec<String>> {
        if cfg.workspace_roots.is_empty() {
            return Ok(Vec::new());
        }
        let roots: Vec<PathBuf> = cfg.workspace_roots.iter().map(PathBuf::from).collect();
        let discovered = scan_workspace_roots(&roots, 3);
        let mut linked = Vec::new();

        for repo in discovered {
            let Some(ref norm_remote) = repo.normalized_remote else {
                continue;
            };
            let hmac = blind_index(&subkeys.index_key, "remote", norm_remote);
            let Some(project) = self.store.find_project_by_remote_hmac(&hmac)? else {
                continue;
            };
            let local_str = repo.local_path.display().to_string();
            let bindings = self.store.list_bindings(Some(&project.project_id))?;
            if !bindings.iter().any(|b| b.local_path == local_str) {
                self.store.add_binding(&ProjectBinding {
                    project_id: project.project_id.clone(),
                    local_path: local_str.clone(),
                    auto_sync: project.auto_sync,
                })?;
                linked.push(project.name.clone());
                self.emit(EngineEvent::RepoAutoLinked {
                    project_name: project.name,
                    local_path: local_str,
                });
            }
        }
        Ok(linked)
    }

    fn materialize_missing_project_files(
        &self,
        subkeys: &VaultSubkeys,
        cfg: &AppConfig,
    ) -> Result<()> {
        for project in self.store.list_projects(false)? {
            let bindings = self.store.list_bindings(Some(&project.project_id))?;
            if bindings.is_empty() {
                continue;
            }
            for item in self.store.list_items_for_project(&project.project_id)? {
                if item.status == ItemStatus::Conflict {
                    continue;
                }
                if !item.platform_scope.matches(self.platform)
                    || item.disabled_devices.contains(&cfg.device_id)
                {
                    continue;
                }
                let Some(payload) = self.load_effective_local_payload(subkeys, &item)? else {
                    continue;
                };
                for b in &bindings {
                    let target = PathBuf::from(&b.local_path).join(&item.rel_path);
                    if !target.exists() {
                        self.write_payload_to_path(&target, cfg, &item, &payload)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn scan_and_mark_local_disk_changes(
        &self,
        subkeys: &VaultSubkeys,
        cfg: &AppConfig,
    ) -> Result<()> {
        for project in self.store.list_projects(false)? {
            if !project.auto_sync {
                continue;
            }
            let bindings = self.store.list_bindings(Some(&project.project_id))?;
            let mut combined_globs = cfg.custom_globs.clone();
            combined_globs.extend(project.custom_globs.clone());

            for binding in bindings {
                if !binding.auto_sync {
                    continue;
                }
                let dir = PathBuf::from(&binding.local_path);
                if !dir.is_dir() {
                    continue;
                }

                // 1. Check already tracked items for edits on disk
                let tracked_items = self.store.list_items_for_project(&project.project_id)?;
                for mut item in tracked_items {
                    if item.status == ItemStatus::Conflict
                        || item.disabled_devices.contains(&cfg.device_id)
                        || !item.platform_scope.matches(self.platform)
                    {
                        continue;
                    }
                    let target = dir.join(&item.rel_path);
                    if !target.is_file() {
                        continue;
                    }
                    let Ok(raw) = fs::read(&target) else {
                        continue;
                    };
                    if raw.len() as u64 > cfg.max_file_bytes {
                        continue;
                    }

                    let Some(base_payload) = self.load_effective_local_payload(subkeys, &item)?
                    else {
                        continue;
                    };
                    match base_payload {
                        StoredPayload::Dotenv(base_env) => {
                            let disk_text = String::from_utf8_lossy(&raw);
                            let disk_eff = parse_dotenv_to_payload(&disk_text)
                                .effective_map(&cfg.device_id, self.platform);
                            let base_eff = base_env.effective_map(&cfg.device_id, self.platform);
                            if disk_eff != base_eff {
                                let updated_env = ingest_local_disk_edit(
                                    &base_env,
                                    &disk_text,
                                    &cfg.device_id,
                                    self.platform,
                                );
                                let wrapped = StoredPayload::Dotenv(updated_env);
                                item.remote_payload_enc = Some(encrypt_aead(
                                    &subkeys.local_key,
                                    &serde_json::to_vec(&wrapped)?,
                                    local_cache_aad(&item.item_id).as_bytes(),
                                )?);
                                item.status = ItemStatus::Dirty;
                                self.store.upsert_item(&item)?;
                            }
                        }
                        StoredPayload::File(base_file) => {
                            let disk_sha = sha256_bytes(&raw);
                            if disk_sha != base_file.sha256 {
                                let wrapped = StoredPayload::File(ArbitraryFilePayload {
                                    schema_version: 1,
                                    content_b64: B64.encode(&raw),
                                    sha256: disk_sha,
                                });
                                item.remote_payload_enc = Some(encrypt_aead(
                                    &subkeys.local_key,
                                    &serde_json::to_vec(&wrapped)?,
                                    local_cache_aad(&item.item_id).as_bytes(),
                                )?);
                                item.status = ItemStatus::Dirty;
                                self.store.upsert_item(&item)?;
                            }
                        }
                    }
                }

                // 2. Discover brand-new untracked .env* or custom-glob files
                if let Ok(discovered) =
                    discover_project_files(&dir, &combined_globs, cfg.max_file_bytes)
                {
                    for df in discovered {
                        if self
                            .store
                            .find_item_by_project_path(Some(&project.project_id), &df.rel_path)?
                            .is_some()
                        {
                            continue;
                        }
                        let target = dir.join(&df.rel_path);
                        let Ok(raw) = fs::read(&target) else {
                            continue;
                        };
                        let item_type = match df.kind {
                            DiscoveredFileKind::Dotenv => ItemType::Dotenv,
                            DiscoveredFileKind::File => ItemType::File,
                        };
                        let wrapped = match item_type {
                            ItemType::Dotenv => StoredPayload::Dotenv(parse_dotenv_to_payload(
                                &String::from_utf8_lossy(&raw),
                            )),
                            _ => StoredPayload::File(ArbitraryFilePayload {
                                schema_version: 1,
                                content_b64: B64.encode(&raw),
                                sha256: sha256_bytes(&raw),
                            }),
                        };
                        let item_id = uuid::Uuid::new_v4().to_string();
                        let local_enc = encrypt_aead(
                            &subkeys.local_key,
                            &serde_json::to_vec(&wrapped)?,
                            local_cache_aad(&item_id).as_bytes(),
                        )?;
                        let new_item = LocalItemRecord {
                            item_id,
                            project_id: Some(project.project_id.clone()),
                            item_type,
                            rel_path: df.rel_path.clone(),
                            path_hmac: blind_index(&subkeys.index_key, "path", &df.rel_path),
                            file_mode: 0o600,
                            platform_scope: PlatformScope::All,
                            disabled_devices: BTreeSet::new(),
                            current_rev: 0,
                            content_hmac: String::new(),
                            base_payload_enc: None,
                            remote_payload_enc: Some(local_enc),
                            conflict_json: None,
                            status: ItemStatus::Dirty,
                            deleted: false,
                            updated_by_device_id: cfg.device_id.clone(),
                            updated_at: chrono::Utc::now().timestamp_millis(),
                        };
                        self.store.upsert_item(&new_item)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn load_base_payload(
        &self,
        subkeys: &VaultSubkeys,
        item: &LocalItemRecord,
    ) -> Result<Option<StoredPayload>> {
        let Some(ref enc) = item.base_payload_enc else {
            return Ok(None);
        };
        let bytes = decrypt_aead(
            &subkeys.local_key,
            enc,
            local_cache_aad(&item.item_id).as_bytes(),
        )?;
        Ok(Some(serde_json::from_slice(&bytes)?))
    }

    fn load_effective_local_payload(
        &self,
        subkeys: &VaultSubkeys,
        item: &LocalItemRecord,
    ) -> Result<Option<StoredPayload>> {
        let enc_opt = if item.status == ItemStatus::Dirty {
            item.remote_payload_enc
                .as_ref()
                .or(item.base_payload_enc.as_ref())
        } else {
            item.base_payload_enc.as_ref()
        };
        let Some(enc) = enc_opt else {
            return Ok(None);
        };
        let bytes = decrypt_aead(
            &subkeys.local_key,
            enc,
            local_cache_aad(&item.item_id).as_bytes(),
        )?;
        Ok(Some(serde_json::from_slice(&bytes)?))
    }

    fn materialize_item_to_disk(
        &self,
        cfg: &AppConfig,
        item: &LocalItemRecord,
        payload: &StoredPayload,
    ) -> Result<()> {
        if item.item_type == ItemType::GlobalEnv {
            return Ok(());
        }
        if !item.platform_scope.matches(self.platform)
            || item.disabled_devices.contains(&cfg.device_id)
        {
            return Ok(());
        }
        let Some(ref pid) = item.project_id else {
            return Ok(());
        };
        let bindings = self.store.list_bindings(Some(pid))?;
        for b in bindings {
            let target = PathBuf::from(&b.local_path).join(&item.rel_path);
            self.write_payload_to_path(&target, cfg, item, payload)?;
        }
        Ok(())
    }

    fn write_payload_to_path(
        &self,
        target: &Path,
        cfg: &AppConfig,
        item: &LocalItemRecord,
        payload: &StoredPayload,
    ) -> Result<()> {
        let restrict_perms = (item.file_mode & 0o077) == 0;
        match payload {
            StoredPayload::Dotenv(env_payload) => {
                let existing_template = fs::read_to_string(target).ok();
                let rendered = materialize_for_device(
                    env_payload,
                    &cfg.device_id,
                    self.platform,
                    existing_template.as_deref(),
                );
                if existing_template.as_deref() == Some(rendered.as_str()) {
                    return Ok(());
                }
                let hash = sha256_bytes(rendered.as_bytes());
                atomic_write_string(target, &rendered, restrict_perms).map_err(SyncError::Other)?;
                self.echo_guard.record_write(target, hash);
            }
            StoredPayload::File(file_payload) => {
                let raw = B64
                    .decode(file_payload.content_b64.as_bytes())
                    .map_err(|e| SyncError::Other(e.into()))?;
                if target.is_file() {
                    if let Ok(existing) = fs::read(target) {
                        if sha256_bytes(&existing) == file_payload.sha256 {
                            return Ok(());
                        }
                    }
                }
                atomic_write_bytes(target, &raw, restrict_perms).map_err(SyncError::Other)?;
                self.echo_guard
                    .record_write(target, file_payload.sha256.clone());
            }
        }
        Ok(())
    }
}

fn project_meta_aad(project_id: &str, key_epoch: u32) -> String {
    format!("v1|project_meta|{project_id}|{key_epoch}")
}

fn device_meta_aad(device_id: &str, key_epoch: u32) -> String {
    format!("v1|device_meta|{device_id}|{key_epoch}")
}

fn item_meta_aad(project_id: Option<&str>, item_id: &str, key_epoch: u32) -> String {
    format!(
        "v1|item_meta|{}|{item_id}|{key_epoch}",
        project_id.unwrap_or("global")
    )
}

fn item_blob_aad(project_id: Option<&str>, item_id: &str, rev: i64, key_epoch: u32) -> String {
    format!(
        "v1|item_blob|{}|{item_id}|{rev}|{key_epoch}",
        project_id.unwrap_or("global")
    )
}

pub(crate) fn encrypt_conflict(subkeys: &VaultSubkeys, item_id: &str, json: &[u8]) -> Result<String> {
    Ok(encrypt_aead_b64(&subkeys.local_key, json, format!("conflict:v1:{item_id}").as_bytes())?)
}

fn decrypt_conflict(subkeys: &VaultSubkeys, item_id: &str, encoded: &str) -> Result<StoredConflict> {
    let json = decrypt_aead_b64(&subkeys.local_key, encoded, format!("conflict:v1:{item_id}").as_bytes())?;
    Ok(serde_json::from_slice(&json)?)
}

fn local_cache_aad(item_id: &str) -> String {
    format!("v1|local_cache|{item_id}")
}

fn os_label() -> String {
    format!("{} {}", std::env::consts::OS, std::env::consts::ARCH)
}
