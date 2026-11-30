use std::collections::{BTreeMap, BTreeSet};

use envo_crypto::KdfParams;
use envo_dotenv::{KeyConflict, PlatformScope, StructuredEnvPayload};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemType {
    Dotenv,
    File,
    GlobalEnv,
}

impl ItemType {
    pub fn as_str(self) -> &'static str {
        match self {
            ItemType::Dotenv => "dotenv",
            ItemType::File => "file",
            ItemType::GlobalEnv => "global_env",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "dotenv" => Some(ItemType::Dotenv),
            "file" => Some(ItemType::File),
            "global_env" => Some(ItemType::GlobalEnv),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemStatus {
    Synced,
    Dirty,
    Conflict,
}

impl ItemStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            ItemStatus::Synced => "synced",
            ItemStatus::Dirty => "dirty",
            ItemStatus::Conflict => "conflict",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "dirty" => ItemStatus::Dirty,
            "conflict" => ItemStatus::Conflict,
            _ => ItemStatus::Synced,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceMeta {
    pub device_name: String,
    pub os_version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectMeta {
    pub name: String,
    pub git_remote_normalized: Option<String>,
    #[serde(default)]
    pub custom_globs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemMeta {
    pub rel_path: String,
    #[serde(default = "default_file_mode")]
    pub file_mode: u32,
    #[serde(default)]
    pub platform_scope: PlatformScope,
    #[serde(default)]
    pub disabled_devices: BTreeSet<String>,
}

fn default_file_mode() -> u32 {
    0o600
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArbitraryFilePayload {
    pub schema_version: u32,
    pub content_b64: String,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub server_url: Option<String>,
    pub device_id: String,
    pub device_name: String,
    pub last_sync_seq: i64,
    pub key_epoch: u32,
    pub poll_interval_secs: u64,
    pub enable_launchctl: bool,
    pub autostart: bool,
    pub workspace_roots: Vec<String>,
    pub custom_globs: Vec<String>,
    pub max_file_bytes: u64,
    pub revoked: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            server_url: None,
            device_id: uuid::Uuid::new_v4().to_string(),
            device_name: default_device_name(),
            last_sync_seq: 0,
            key_epoch: 1,
            poll_interval_secs: 30,
            enable_launchctl: true,
            autostart: false,
            workspace_roots: Vec::new(),
            custom_globs: vec![
                "*.local.yml".into(),
                "*.local.yaml".into(),
                "*.local.json".into(),
                "application-local.*".into(),
            ],
            max_file_bytes: 10 * 1024 * 1024,
            revoked: false,
        }
    }
}

fn default_device_name() -> String {
    std::env::var("HOSTNAME")
        .or_else(|_| std::env::var("COMPUTERNAME"))
        .unwrap_or_else(|_| {
            if cfg!(target_os = "windows") {
                "Windows-PC".into()
            } else {
                "Mac-Dev".into()
            }
        })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalProject {
    pub project_id: String,
    pub name: String,
    pub git_remote_normalized: Option<String>,
    pub remote_hmac: Option<String>,
    pub custom_globs: Vec<String>,
    pub auto_sync: bool,
    pub deleted: bool,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectBinding {
    pub project_id: String,
    pub local_path: String,
    pub auto_sync: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectView {
    pub project: LocalProject,
    pub bindings: Vec<ProjectBinding>,
    pub item_count: usize,
    pub conflict_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalItemRecord {
    pub item_id: String,
    pub project_id: Option<String>,
    pub item_type: ItemType,
    pub rel_path: String,
    pub path_hmac: String,
    pub file_mode: u32,
    pub platform_scope: PlatformScope,
    pub disabled_devices: BTreeSet<String>,
    pub current_rev: i64,
    pub content_hmac: String,
    pub base_payload_enc: Option<Vec<u8>>,
    pub remote_payload_enc: Option<Vec<u8>>,
    pub conflict_json: Option<String>,
    pub status: ItemStatus,
    pub deleted: bool,
    pub updated_by_device_id: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemSummaryView {
    pub item_id: String,
    pub project_id: Option<String>,
    pub item_type: ItemType,
    pub rel_path: String,
    pub file_mode: u32,
    pub platform_scope: PlatformScope,
    pub disabled_for_current_device: bool,
    pub current_rev: i64,
    pub status: ItemStatus,
    pub updated_at: i64,
    pub size_bytes: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StoredConflict {
    Dotenv {
        remote_rev: i64,
        remote_payload: StructuredEnvPayload,
        local_payload: StructuredEnvPayload,
        conflicts: Vec<KeyConflict>,
    },
    File {
        remote_rev: i64,
        remote_payload: ArbitraryFilePayload,
        local_payload: ArbitraryFilePayload,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConflictView {
    pub item_id: String,
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    pub item_type: ItemType,
    pub rel_path: String,
    pub conflict: StoredConflict,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyChoice {
    Local,
    Remote,
    Custom { value: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyConflictResolution {
    pub key: String,
    pub choice: KeyChoice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileConflictStrategy {
    UseRemoteWithBackup,
    KeepLocal,
    SaveCopy,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RevisionInfoView {
    pub item_id: String,
    pub rev: i64,
    pub size_bytes: i64,
    pub updated_by_device_id: String,
    pub updated_by_device_name: Option<String>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RevisionPreview {
    Dotenv {
        rev: i64,
        payload: StructuredEnvPayload,
    },
    File {
        rev: i64,
        size_bytes: usize,
        is_text: bool,
        text_preview: Option<String>,
        sha256: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilePreviewView {
    pub item_id: String,
    pub rel_path: String,
    pub size_bytes: usize,
    pub sha256: String,
    pub is_text: bool,
    pub text_preview: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceView {
    pub device_id: String,
    pub device_name: String,
    pub os_version: String,
    pub platform: String,
    pub created_at: i64,
    pub last_seen_at: i64,
    pub revoked_at: Option<i64>,
    pub is_current: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VaultLockState {
    Uninitialized,
    Locked,
    Unlocked,
    Revoked,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppStateView {
    pub lock_state: VaultLockState,
    pub config: AppConfig,
    pub conflict_count: usize,
    pub project_count: usize,
    pub last_synced_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SyncReport {
    pub pulled_projects: usize,
    pub pulled_items: usize,
    pub pushed_items: usize,
    pub auto_linked_projects: Vec<String>,
    pub conflicts: Vec<String>,
    pub global_env_applied: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EngineEvent {
    SyncStarted,
    SyncCompleted { report: SyncReport },
    ConflictDetected { item_id: String, rel_path: String },
    RepoAutoLinked { project_name: String, local_path: String },
    DeviceRevoked,
    LockStateChanged { lock_state: VaultLockState },
    SyncError { message: String },
}

// --- Server Wire DTOs ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultStatusDto {
    pub initialized: bool,
    pub kdf_params: Option<KdfParams>,
    pub kdf_salt: Option<String>,
    pub key_epoch: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultInitRequestDto {
    pub device_id: String,
    pub device_meta_enc: String,
    pub platform: String,
    pub kdf_params: KdfParams,
    pub kdf_salt: String,
    pub wrapped_vault_key_kek: String,
    pub wrapped_vault_key_recovery: String,
    pub auth_key_b64: String,
    pub recovery_auth_key_b64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultInitResponseDto {
    pub device_id: String,
    pub access_token: String,
    pub key_epoch: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthLoginRequestDto {
    pub device_id: String,
    pub device_meta_enc: String,
    pub platform: String,
    pub auth_key_b64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthLoginResponseDto {
    pub device_id: String,
    pub access_token: String,
    pub kdf_params: KdfParams,
    pub kdf_salt: String,
    pub wrapped_vault_key_kek: String,
    pub wrapped_vault_key_recovery: String,
    pub key_epoch: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthRecoverRequestDto {
    pub recovery_auth_key_b64: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device_meta_enc: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_kdf_params: Option<KdfParams>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_kdf_salt: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_wrapped_vault_key_kek: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_auth_key_b64: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthRecoverResponseDto {
    pub wrapped_vault_key_recovery: String,
    pub key_epoch: u32,
    pub device_id: Option<String>,
    pub access_token: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultPasswordUpdateRequestDto {
    pub current_auth_key_b64: String,
    pub new_kdf_params: KdfParams,
    pub new_kdf_salt: String,
    pub new_wrapped_vault_key_kek: String,
    pub new_auth_key_b64: String,
    pub key_epoch: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceDto {
    pub device_id: String,
    pub device_meta_enc: String,
    pub platform: String,
    pub created_at: i64,
    pub last_seen_at: i64,
    pub revoked_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectUpsertRequestDto {
    pub remote_hmac: Option<String>,
    pub encrypted_meta: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectDto {
    pub project_id: String,
    pub remote_hmac: Option<String>,
    pub encrypted_meta: String,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemUpsertMetaDto {
    pub project_id: Option<String>,
    pub item_type: String,
    pub path_hmac: String,
    pub encrypted_meta: String,
    pub content_hmac: String,
    pub expected_rev: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemDto {
    pub item_id: String,
    pub project_id: Option<String>,
    pub item_type: String,
    pub path_hmac: String,
    pub encrypted_meta: String,
    pub current_rev: i64,
    pub content_hmac: String,
    pub updated_by_device_id: String,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemRevisionDto {
    pub item_id: String,
    pub rev: i64,
    pub size_bytes: i64,
    pub updated_by_device_id: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncEventDto {
    pub seq: i64,
    pub entity_type: String,
    pub entity_id: String,
    pub action: String,
    pub rev: Option<i64>,
    pub device_id: Option<String>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncChangesResponseDto {
    pub latest_seq: i64,
    pub has_more: bool,
    pub events: Vec<SyncEventDto>,
    pub projects: Vec<ProjectDto>,
    pub items: Vec<ItemDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerErrorEnvelope {
    pub error: ServerErrorBody,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerErrorBody {
    pub code: String,
    pub message: String,
    pub details: Option<BTreeMap<String, serde_json::Value>>,
}
