use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Mutex;

use envo_dotenv::PlatformScope;
use rusqlite::{params, Connection, OptionalExtension};

use crate::error::Result;
use crate::models::{
    AppConfig, ItemStatus, ItemType, LocalItemRecord, LocalProject, ProjectBinding,
};

pub struct LocalStore {
    conn: Mutex<Connection>,
}

impl LocalStore {
    pub fn open(db_path: &Path) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(db_path)?;
        let store = Self {
            conn: Mutex::new(conn),
        };
        store.init_schema()?;
        Ok(store)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        let store = Self {
            conn: Mutex::new(conn),
        };
        store.init_schema()?;
        Ok(store)
    }

    fn init_schema(&self) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute_batch(
            r#"
            PRAGMA foreign_keys = ON;
            CREATE TABLE IF NOT EXISTS app_config (
              id INTEGER PRIMARY KEY CHECK (id = 1),
              config_json TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS projects (
              project_id TEXT PRIMARY KEY,
              name TEXT NOT NULL,
              git_remote_normalized TEXT,
              remote_hmac TEXT,
              custom_globs_json TEXT NOT NULL DEFAULT '[]',
              auto_sync INTEGER NOT NULL DEFAULT 1,
              deleted INTEGER NOT NULL DEFAULT 0,
              updated_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS project_bindings (
              project_id TEXT NOT NULL REFERENCES projects(project_id) ON DELETE CASCADE,
              local_path TEXT NOT NULL UNIQUE,
              auto_sync INTEGER NOT NULL DEFAULT 1,
              PRIMARY KEY (project_id, local_path)
            );
            CREATE TABLE IF NOT EXISTS items (
              item_id TEXT PRIMARY KEY,
              project_id TEXT,
              item_type TEXT NOT NULL,
              rel_path TEXT NOT NULL,
              path_hmac TEXT NOT NULL,
              file_mode INTEGER NOT NULL DEFAULT 384,
              platform_scope TEXT NOT NULL DEFAULT 'all',
              disabled_devices_json TEXT NOT NULL DEFAULT '[]',
              current_rev INTEGER NOT NULL DEFAULT 0,
              content_hmac TEXT NOT NULL DEFAULT '',
              base_payload_enc BLOB,
              remote_payload_enc BLOB,
              conflict_json TEXT,
              status TEXT NOT NULL DEFAULT 'synced',
              deleted INTEGER NOT NULL DEFAULT 0,
              updated_by_device_id TEXT NOT NULL DEFAULT '',
              updated_at INTEGER NOT NULL DEFAULT 0
            );
            CREATE INDEX IF NOT EXISTS idx_items_project ON items(project_id);
            "#,
        )?;
        Ok(())
    }

    pub fn get_config(&self) -> Result<AppConfig> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let existing: Option<String> = conn
            .query_row("SELECT config_json FROM app_config WHERE id = 1", [], |r| {
                r.get(0)
            })
            .optional()?;
        if let Some(json) = existing {
            Ok(serde_json::from_str(&json)?)
        } else {
            let default = AppConfig::default();
            let json = serde_json::to_string(&default)?;
            conn.execute(
                "INSERT INTO app_config (id, config_json) VALUES (1, ?1)",
                params![json],
            )?;
            Ok(default)
        }
    }

    pub fn save_config(&self, config: &AppConfig) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let json = serde_json::to_string(config)?;
        conn.execute(
            "INSERT INTO app_config (id, config_json) VALUES (1, ?1)
             ON CONFLICT(id) DO UPDATE SET config_json = excluded.config_json",
            params![json],
        )?;
        Ok(())
    }

    pub fn upsert_project(&self, project: &LocalProject) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let globs_json = serde_json::to_string(&project.custom_globs)?;
        conn.execute(
            "INSERT INTO projects (
               project_id, name, git_remote_normalized, remote_hmac, custom_globs_json,
               auto_sync, deleted, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(project_id) DO UPDATE SET
               name = excluded.name,
               git_remote_normalized = excluded.git_remote_normalized,
               remote_hmac = excluded.remote_hmac,
               custom_globs_json = excluded.custom_globs_json,
               deleted = excluded.deleted,
               updated_at = excluded.updated_at",
            params![
                project.project_id,
                project.name,
                project.git_remote_normalized,
                project.remote_hmac,
                globs_json,
                project.auto_sync as i64,
                project.deleted as i64,
                project.updated_at,
            ],
        )?;
        Ok(())
    }

    pub fn set_project_auto_sync(&self, project_id: &str, auto_sync: bool) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "UPDATE projects SET auto_sync = ?1 WHERE project_id = ?2",
            params![auto_sync as i64, project_id],
        )?;
        conn.execute(
            "UPDATE project_bindings SET auto_sync = ?1 WHERE project_id = ?2",
            params![auto_sync as i64, project_id],
        )?;
        Ok(())
    }

    pub fn get_project(&self, project_id: &str) -> Result<Option<LocalProject>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.query_row(
            "SELECT project_id, name, git_remote_normalized, remote_hmac, custom_globs_json, auto_sync, deleted, updated_at
             FROM projects WHERE project_id = ?1",
            params![project_id],
            row_to_project,
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn find_project_by_remote_hmac(&self, remote_hmac: &str) -> Result<Option<LocalProject>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.query_row(
            "SELECT project_id, name, git_remote_normalized, remote_hmac, custom_globs_json, auto_sync, deleted, updated_at
             FROM projects WHERE remote_hmac = ?1 AND deleted = 0 LIMIT 1",
            params![remote_hmac],
            row_to_project,
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn list_projects(&self, include_deleted: bool) -> Result<Vec<LocalProject>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let sql = if include_deleted {
            "SELECT project_id, name, git_remote_normalized, remote_hmac, custom_globs_json, auto_sync, deleted, updated_at FROM projects ORDER BY name ASC"
        } else {
            "SELECT project_id, name, git_remote_normalized, remote_hmac, custom_globs_json, auto_sync, deleted, updated_at FROM projects WHERE deleted = 0 ORDER BY name ASC"
        };
        let mut stmt = conn.prepare(sql)?;
        let rows = stmt.query_map([], row_to_project)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn add_binding(&self, binding: &ProjectBinding) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "INSERT INTO project_bindings (project_id, local_path, auto_sync) VALUES (?1, ?2, ?3)
             ON CONFLICT(local_path) DO UPDATE SET project_id = excluded.project_id, auto_sync = excluded.auto_sync",
            params![binding.project_id, binding.local_path, binding.auto_sync as i64],
        )?;
        Ok(())
    }

    pub fn remove_binding(&self, project_id: &str, local_path: &str) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "DELETE FROM project_bindings WHERE project_id = ?1 AND local_path = ?2",
            params![project_id, local_path],
        )?;
        Ok(())
    }

    pub fn list_bindings(&self, project_id: Option<&str>) -> Result<Vec<ProjectBinding>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut out = Vec::new();
        if let Some(pid) = project_id {
            let mut stmt = conn.prepare(
                "SELECT project_id, local_path, auto_sync FROM project_bindings WHERE project_id = ?1",
            )?;
            let rows = stmt.query_map(params![pid], |r| {
                Ok(ProjectBinding {
                    project_id: r.get(0)?,
                    local_path: r.get(1)?,
                    auto_sync: r.get::<_, i64>(2)? != 0,
                })
            })?;
            for r in rows {
                out.push(r?);
            }
        } else {
            let mut stmt =
                conn.prepare("SELECT project_id, local_path, auto_sync FROM project_bindings")?;
            let rows = stmt.query_map([], |r| {
                Ok(ProjectBinding {
                    project_id: r.get(0)?,
                    local_path: r.get(1)?,
                    auto_sync: r.get::<_, i64>(2)? != 0,
                })
            })?;
            for r in rows {
                out.push(r?);
            }
        }
        Ok(out)
    }

    pub fn upsert_item(&self, item: &LocalItemRecord) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let scope_str = match item.platform_scope {
            PlatformScope::All => "all",
            PlatformScope::Macos => "macos",
            PlatformScope::Windows => "windows",
        };
        let disabled_json = serde_json::to_string(&item.disabled_devices)?;
        conn.execute(
            "INSERT INTO items (
               item_id, project_id, item_type, rel_path, path_hmac, file_mode,
               platform_scope, disabled_devices_json, current_rev, content_hmac,
               base_payload_enc, remote_payload_enc, conflict_json, status, deleted,
               updated_by_device_id, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)
             ON CONFLICT(item_id) DO UPDATE SET
               project_id = excluded.project_id,
               item_type = excluded.item_type,
               rel_path = excluded.rel_path,
               path_hmac = excluded.path_hmac,
               file_mode = excluded.file_mode,
               platform_scope = excluded.platform_scope,
               disabled_devices_json = excluded.disabled_devices_json,
               current_rev = excluded.current_rev,
               content_hmac = excluded.content_hmac,
               base_payload_enc = excluded.base_payload_enc,
               remote_payload_enc = excluded.remote_payload_enc,
               conflict_json = excluded.conflict_json,
               status = excluded.status,
               deleted = excluded.deleted,
               updated_by_device_id = excluded.updated_by_device_id,
               updated_at = excluded.updated_at",
            params![
                item.item_id,
                item.project_id,
                item.item_type.as_str(),
                item.rel_path,
                item.path_hmac,
                item.file_mode as i64,
                scope_str,
                disabled_json,
                item.current_rev,
                item.content_hmac,
                item.base_payload_enc,
                item.remote_payload_enc,
                item.conflict_json,
                item.status.as_str(),
                item.deleted as i64,
                item.updated_by_device_id,
                item.updated_at,
            ],
        )?;
        Ok(())
    }

    pub fn get_item(&self, item_id: &str) -> Result<Option<LocalItemRecord>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.query_row(
            "SELECT item_id, project_id, item_type, rel_path, path_hmac, file_mode,
                    platform_scope, disabled_devices_json, current_rev, content_hmac,
                    base_payload_enc, remote_payload_enc, conflict_json, status, deleted,
                    updated_by_device_id, updated_at
             FROM items WHERE item_id = ?1",
            params![item_id],
            row_to_item,
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn find_item_by_project_path(
        &self,
        project_id: Option<&str>,
        rel_path: &str,
    ) -> Result<Option<LocalItemRecord>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        if let Some(pid) = project_id {
            conn.query_row(
                "SELECT item_id, project_id, item_type, rel_path, path_hmac, file_mode,
                        platform_scope, disabled_devices_json, current_rev, content_hmac,
                        base_payload_enc, remote_payload_enc, conflict_json, status, deleted,
                        updated_by_device_id, updated_at
                 FROM items WHERE project_id = ?1 AND rel_path = ?2 AND deleted = 0 LIMIT 1",
                params![pid, rel_path],
                row_to_item,
            )
            .optional()
            .map_err(Into::into)
        } else {
            conn.query_row(
                "SELECT item_id, project_id, item_type, rel_path, path_hmac, file_mode,
                        platform_scope, disabled_devices_json, current_rev, content_hmac,
                        base_payload_enc, remote_payload_enc, conflict_json, status, deleted,
                        updated_by_device_id, updated_at
                 FROM items WHERE project_id IS NULL AND item_type = 'global_env' AND deleted = 0 LIMIT 1",
                [],
                row_to_item,
            )
            .optional()
            .map_err(Into::into)
        }
    }

    pub fn list_items_for_project(&self, project_id: &str) -> Result<Vec<LocalItemRecord>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT item_id, project_id, item_type, rel_path, path_hmac, file_mode,
                    platform_scope, disabled_devices_json, current_rev, content_hmac,
                    base_payload_enc, remote_payload_enc, conflict_json, status, deleted,
                    updated_by_device_id, updated_at
             FROM items WHERE project_id = ?1 AND deleted = 0 ORDER BY rel_path ASC",
        )?;
        let rows = stmt.query_map(params![project_id], row_to_item)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn status_counts(&self) -> Result<(usize, usize)> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        Ok(conn.query_row(
            "SELECT (SELECT COUNT(*) FROM projects WHERE deleted = 0),
                    (SELECT COUNT(*) FROM items WHERE deleted = 0 AND status = 'conflict')",
            [], |row| Ok((row.get(0)?, row.get(1)?)),
        )?)
    }

    pub fn project_item_counts(&self, project_id: &str) -> Result<(usize, usize)> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        Ok(conn.query_row(
            "SELECT COUNT(*), COUNT(CASE WHEN status = 'conflict' THEN 1 END)
             FROM items WHERE project_id = ?1 AND deleted = 0",
            [project_id], |row| Ok((row.get(0)?, row.get(1)?)),
        )?)
    }

    pub fn encrypt_legacy_conflicts(&self, subkeys: &envo_crypto::VaultSubkeys) -> Result<()> {
        let mut conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.transaction()?;
        let mut stmt = tx.prepare("SELECT item_id, conflict_json FROM items WHERE substr(conflict_json, 1, 1) = '{'")?;
        let records = stmt.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        drop(stmt);
        for (id, json) in records {
            let encrypted = crate::engine::encrypt_conflict(subkeys, &id, json.as_bytes())?;
            tx.execute("UPDATE items SET conflict_json = ?1 WHERE item_id = ?2", params![encrypted, id])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn list_items_by_status(&self, status: Option<ItemStatus>) -> Result<Vec<LocalItemRecord>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT item_id, project_id, item_type, rel_path, path_hmac, file_mode,
                    platform_scope, disabled_devices_json, current_rev, content_hmac,
                    base_payload_enc, remote_payload_enc, conflict_json, status, deleted,
                    updated_by_device_id, updated_at
             FROM items WHERE deleted = 0 AND (?1 IS NULL OR status = ?1) ORDER BY rel_path ASC",
        )?;
        let rows = stmt.query_map([status.map(ItemStatus::as_str)], row_to_item)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn clear_all_data(&self) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute_batch(
            "DELETE FROM items; DELETE FROM project_bindings; DELETE FROM projects; DELETE FROM app_config;",
        )?;
        Ok(())
    }
}

fn row_to_project(r: &rusqlite::Row<'_>) -> rusqlite::Result<LocalProject> {
    let globs_json: String = r.get(4)?;
    let custom_globs: Vec<String> = serde_json::from_str(&globs_json).unwrap_or_default();
    Ok(LocalProject {
        project_id: r.get(0)?,
        name: r.get(1)?,
        git_remote_normalized: r.get(2)?,
        remote_hmac: r.get(3)?,
        custom_globs,
        auto_sync: r.get::<_, i64>(5)? != 0,
        deleted: r.get::<_, i64>(6)? != 0,
        updated_at: r.get(7)?,
    })
}

fn row_to_item(r: &rusqlite::Row<'_>) -> rusqlite::Result<LocalItemRecord> {
    let type_str: String = r.get(2)?;
    let scope_str: String = r.get(6)?;
    let disabled_json: String = r.get(7)?;
    let status_str: String = r.get(13)?;

    let platform_scope = match scope_str.as_str() {
        "macos" => PlatformScope::Macos,
        "windows" => PlatformScope::Windows,
        _ => PlatformScope::All,
    };
    let disabled_devices: BTreeSet<String> =
        serde_json::from_str(&disabled_json).unwrap_or_default();

    Ok(LocalItemRecord {
        item_id: r.get(0)?,
        project_id: r.get(1)?,
        item_type: ItemType::parse(&type_str).unwrap_or(ItemType::File),
        rel_path: r.get(3)?,
        path_hmac: r.get(4)?,
        file_mode: r.get::<_, i64>(5)? as u32,
        platform_scope,
        disabled_devices,
        current_rev: r.get(8)?,
        content_hmac: r.get(9)?,
        base_payload_enc: r.get(10)?,
        remote_payload_enc: r.get(11)?,
        conflict_json: r.get(12)?,
        status: ItemStatus::parse(&status_str),
        deleted: r.get::<_, i64>(14)? != 0,
        updated_by_device_id: r.get(15)?,
        updated_at: r.get(16)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_conflicts_are_encrypted_once_and_only_live_items_are_counted() {
        let store = LocalStore::open_in_memory().unwrap();
        let original = r#"{"kind":"dotenv","local_value":"old-test-value"}"#;
        {
            let conn = store.conn.lock().unwrap();
            conn.execute("INSERT INTO items(item_id,item_type,rel_path,path_hmac,status,conflict_json)
                          VALUES ('visible','dotenv','.env','h','conflict',?1)", [original]).unwrap();
            conn.execute("INSERT INTO items(item_id,item_type,rel_path,path_hmac,status,deleted)
                          VALUES ('removed','dotenv','.env.old','j','conflict',1)", []).unwrap();
        }
        let subkeys = envo_crypto::derive_vault_subkeys(&[5; 32]).unwrap();
        store.encrypt_legacy_conflicts(&subkeys).unwrap();
        let encoded = store.get_item("visible").unwrap().unwrap().conflict_json.unwrap();
        let plain = envo_crypto::decrypt_aead_b64(&subkeys.local_key, &encoded, b"conflict:v1:visible").unwrap();
        assert_eq!(plain, original.as_bytes());
        assert!(!encoded.contains("old-test-value"));
        store.encrypt_legacy_conflicts(&subkeys).unwrap();
        assert_eq!(store.get_item("visible").unwrap().unwrap().conflict_json.as_deref(), Some(encoded.as_str()));
        assert_eq!(store.status_counts().unwrap(), (0, 1));
    }
}
