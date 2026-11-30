-- Envo D1 Initial Schema (v1)

CREATE TABLE IF NOT EXISTS vault (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  kdf_params TEXT NOT NULL,
  kdf_salt TEXT NOT NULL,
  wrapped_vault_key_kek TEXT NOT NULL,
  wrapped_vault_key_recovery TEXT NOT NULL,
  auth_salt TEXT NOT NULL,
  auth_verifier TEXT NOT NULL,
  recovery_auth_salt TEXT NOT NULL,
  recovery_auth_verifier TEXT NOT NULL,
  key_epoch INTEGER NOT NULL DEFAULT 1,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS devices (
  device_id TEXT PRIMARY KEY,
  device_meta_enc TEXT NOT NULL,
  platform TEXT NOT NULL,
  token_hash TEXT NOT NULL UNIQUE,
  created_at INTEGER NOT NULL,
  last_seen_at INTEGER NOT NULL,
  revoked_at INTEGER
);

CREATE TABLE IF NOT EXISTS projects (
  project_id TEXT PRIMARY KEY,
  remote_hmac TEXT,
  encrypted_meta TEXT NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER
);

CREATE INDEX IF NOT EXISTS idx_projects_remote_hmac ON projects(remote_hmac);

CREATE TABLE IF NOT EXISTS items (
  item_id TEXT PRIMARY KEY,
  project_id TEXT REFERENCES projects(project_id) ON DELETE CASCADE,
  item_type TEXT NOT NULL,
  path_hmac TEXT NOT NULL,
  encrypted_meta TEXT NOT NULL,
  current_rev INTEGER NOT NULL DEFAULT 0,
  content_hmac TEXT NOT NULL,
  r2_key TEXT NOT NULL,
  updated_by_device_id TEXT NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER
);

CREATE INDEX IF NOT EXISTS idx_items_project_id ON items(project_id);
CREATE INDEX IF NOT EXISTS idx_items_path_hmac ON items(path_hmac);

CREATE TABLE IF NOT EXISTS item_revisions (
  item_id TEXT NOT NULL REFERENCES items(item_id) ON DELETE CASCADE,
  rev INTEGER NOT NULL,
  r2_key TEXT NOT NULL,
  size_bytes INTEGER NOT NULL,
  updated_by_device_id TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  PRIMARY KEY (item_id, rev)
);

CREATE TABLE IF NOT EXISTS sync_events (
  seq INTEGER PRIMARY KEY AUTOINCREMENT,
  entity_type TEXT NOT NULL,
  entity_id TEXT NOT NULL,
  action TEXT NOT NULL,
  rev INTEGER,
  device_id TEXT,
  created_at INTEGER NOT NULL
);
