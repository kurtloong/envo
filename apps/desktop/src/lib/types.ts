export type PlatformScope = "all" | "macos" | "windows";

export type DeviceOverride =
  | { mode: "override"; value: string }
  | { mode: "omit" };

export interface StructuredEntry {
  key: string;
  base_value: string;
  platform_scope: PlatformScope;
  device_overrides: Record<string, DeviceOverride>;
  comment: string | null;
  order: number;
}

export interface StructuredEnvPayload {
  schema_version: number;
  entries: StructuredEntry[];
}

export type VaultLockState = "uninitialized" | "locked" | "unlocked" | "revoked";

export interface AppConfig {
  server_url: string | null;
  device_id: string;
  device_name: string;
  last_sync_seq: number;
  key_epoch: number;
  poll_interval_secs: number;
  enable_launchctl: boolean;
  autostart: boolean;
  workspace_roots: string[];
  custom_globs: string[];
  max_file_bytes: number;
  revoked: boolean;
}

export interface AppStateView {
  lock_state: VaultLockState;
  config: AppConfig;
  conflict_count: number;
  project_count: number;
  last_synced_at: number | null;
}

export interface VaultStatusDto {
  initialized: boolean;
  key_epoch?: number;
}

export interface LocalProject {
  project_id: string;
  name: string;
  git_remote_normalized: string | null;
  remote_hmac: string | null;
  custom_globs: string[];
  auto_sync: boolean;
  deleted: boolean;
  updated_at: number;
}

export interface ProjectBinding {
  project_id: string;
  local_path: string;
  auto_sync: boolean;
}

export interface ProjectView {
  project: LocalProject;
  bindings: ProjectBinding[];
  item_count: number;
  conflict_count: number;
}

export type ItemType = "dotenv" | "file" | "global_env";
export type ItemStatus = "synced" | "dirty" | "conflict";

export interface ItemSummaryView {
  item_id: string;
  project_id: string | null;
  item_type: ItemType;
  rel_path: string;
  file_mode: number;
  platform_scope: PlatformScope;
  disabled_for_current_device: boolean;
  current_rev: number;
  status: ItemStatus;
  updated_at: number;
  size_bytes: number | null;
}

export interface FilePreviewView {
  item_id: string;
  rel_path: string;
  size_bytes: number;
  sha256: string;
  is_text: boolean;
  text_preview: string | null;
}

export interface KeyConflict {
  key: string;
  base: StructuredEntry | null;
  local: StructuredEntry | null;
  remote: StructuredEntry | null;
}

export interface ArbitraryFilePayload {
  schema_version: number;
  content_b64: string;
  sha256: string;
}

export type StoredConflict =
  | {
      kind: "dotenv";
      remote_rev: number;
      remote_payload: StructuredEnvPayload;
      local_payload: StructuredEnvPayload;
      conflicts: KeyConflict[];
    }
  | {
      kind: "file";
      remote_rev: number;
      remote_payload: ArbitraryFilePayload;
      local_payload: ArbitraryFilePayload;
    };

export interface ConflictView {
  item_id: string;
  project_id: string | null;
  project_name: string | null;
  item_type: ItemType;
  rel_path: string;
  conflict: StoredConflict;
}

export type KeyChoice = "local" | "remote" | { custom: { value: string } };

export interface KeyConflictResolution {
  key: string;
  choice: KeyChoice;
}

export type FileConflictStrategy =
  | "use_remote_with_backup"
  | "keep_local"
  | "save_copy";

export interface RevisionInfoView {
  item_id: string;
  rev: number;
  size_bytes: number;
  updated_by_device_id: string;
  updated_by_device_name: string | null;
  created_at: number;
}

export type RevisionPreview =
  | {
      kind: "dotenv";
      rev: number;
      payload: StructuredEnvPayload;
    }
  | {
      kind: "file";
      rev: number;
      size_bytes: number;
      is_text: boolean;
      text_preview: string | null;
      sha256: string;
    };

export interface DeviceView {
  device_id: string;
  device_name: string;
  os_version: string;
  platform: string;
  created_at: number;
  last_seen_at: number;
  revoked_at: number | null;
  is_current: boolean;
}

export interface GlobalEnvApplyReport {
  applied_keys: number;
  removed_keys: number;
  env_file_path: string | null;
  launchctl_synced: boolean;
}

export interface SyncReport {
  pulled_projects: number;
  pulled_items: number;
  pushed_items: number;
  auto_linked_projects: string[];
  conflicts: string[];
  global_env_applied: boolean;
}

export type EngineEvent =
  | { type: "sync_started" }
  | { type: "sync_completed"; report: SyncReport }
  | { type: "conflict_detected"; item_id: string; rel_path: string }
  | { type: "repo_auto_linked"; project_name: string; local_path: string }
  | { type: "device_revoked" }
  | { type: "lock_state_changed"; lock_state: VaultLockState }
  | { type: "sync_error"; message: string };
