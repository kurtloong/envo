export const API_VERSION = "v1";

export const ERROR_CODES = {
  UNAUTHORIZED: "UNAUTHORIZED",
  DEVICE_REVOKED: "DEVICE_REVOKED",
  INVALID_SETUP_TOKEN: "INVALID_SETUP_TOKEN",
  VAULT_ALREADY_INITIALIZED: "VAULT_ALREADY_INITIALIZED",
  VAULT_NOT_INITIALIZED: "VAULT_NOT_INITIALIZED",
  INVALID_CREDENTIALS: "INVALID_CREDENTIALS",
  CONFLICT: "CONFLICT",
  PAYLOAD_TOO_LARGE: "PAYLOAD_TOO_LARGE",
  NOT_FOUND: "NOT_FOUND",
  BAD_REQUEST: "BAD_REQUEST",
} as const;

export type ErrorCode = (typeof ERROR_CODES)[keyof typeof ERROR_CODES];

export interface ApiErrorResponse {
  error: {
    code: ErrorCode | string;
    message: string;
    details?: unknown;
  };
}

export interface KdfParamsDto {
  m_cost: number;
  t_cost: number;
  p_cost: number;
}

export interface VaultStatusResponse {
  initialized: boolean;
  kdf_params?: KdfParamsDto;
  kdf_salt?: string;
  key_epoch?: number;
}

export interface VaultInitRequest {
  device_id: string;
  device_meta_enc: string;
  platform: "macos" | "windows" | "linux";
  kdf_params: KdfParamsDto;
  kdf_salt: string;
  wrapped_vault_key_kek: string;
  wrapped_vault_key_recovery: string;
  auth_key_b64: string;
  recovery_auth_key_b64: string;
}

export interface VaultInitResponse {
  device_id: string;
  access_token: string;
  key_epoch: number;
}

export interface AuthLoginRequest {
  device_id: string;
  device_meta_enc: string;
  platform: "macos" | "windows" | "linux";
  auth_key_b64: string;
}

export interface AuthLoginResponse {
  device_id: string;
  access_token: string;
  kdf_params: KdfParamsDto;
  kdf_salt: string;
  wrapped_vault_key_kek: string;
  wrapped_vault_key_recovery: string;
  key_epoch: number;
}

export interface AuthRecoverRequest {
  recovery_auth_key_b64: string;
  device_id?: string;
  device_meta_enc?: string;
  platform?: "macos" | "windows" | "linux";
  new_kdf_params?: KdfParamsDto;
  new_kdf_salt?: string;
  new_wrapped_vault_key_kek?: string;
  new_auth_key_b64?: string;
}

export interface AuthRecoverResponse {
  wrapped_vault_key_recovery: string;
  key_epoch: number;
  device_id?: string;
  access_token?: string;
}

export interface VaultPasswordUpdateRequest {
  current_auth_key_b64: string;
  new_kdf_params: KdfParamsDto;
  new_kdf_salt: string;
  new_wrapped_vault_key_kek: string;
  new_auth_key_b64: string;
  key_epoch?: number;
}

export interface DeviceDto {
  device_id: string;
  device_meta_enc: string;
  platform: string;
  created_at: number;
  last_seen_at: number;
  revoked_at: number | null;
}

export interface ProjectUpsertRequest {
  remote_hmac: string | null;
  encrypted_meta: string;
}

export interface ProjectDto {
  project_id: string;
  remote_hmac: string | null;
  encrypted_meta: string;
  updated_at: number;
  deleted_at: number | null;
}

export type ItemType = "dotenv" | "file" | "global_env";

export interface ItemUpsertMeta {
  project_id: string | null;
  item_type: ItemType;
  path_hmac: string;
  encrypted_meta: string;
  content_hmac: string;
  expected_rev: number;
}

export interface ItemDto {
  item_id: string;
  project_id: string | null;
  item_type: ItemType;
  path_hmac: string;
  encrypted_meta: string;
  current_rev: number;
  content_hmac: string;
  updated_by_device_id: string;
  updated_at: number;
  deleted_at: number | null;
}

export interface ItemRevisionDto {
  item_id: string;
  rev: number;
  size_bytes: number;
  updated_by_device_id: string;
  created_at: number;
}

export interface SyncEventDto {
  seq: number;
  entity_type: "project" | "item" | "device" | "vault";
  entity_id: string;
  action: "upsert" | "delete" | "revoke" | "password_update";
  rev: number | null;
  device_id: string | null;
  created_at: number;
}

export interface SyncChangesResponse {
  latest_seq: number;
  has_more: boolean;
  events: SyncEventDto[];
  projects: ProjectDto[];
  items: ItemDto[];
}
