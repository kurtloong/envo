pub mod api;
pub mod engine;
pub mod error;
pub mod models;
pub mod store;
pub mod watcher;

pub use api::ApiClient;
pub use engine::SyncEngine;
pub use error::{Result, SyncError};
pub use models::*;
pub use store::LocalStore;
pub use watcher::{EchoGuard, FileWatcherService};

#[cfg(test)]
mod tests {
    use super::*;
    use envo_crypto::KdfParams;
    use envo_dotenv::Platform;
    use envo_platform::{GlobalEnvManager, MemorySecretStore};
    use std::sync::Arc;
    use tempfile::TempDir;

    #[test]
    fn engine_starts_uninitialized_and_persists_settings() {
        let dir = TempDir::new().unwrap();
        let store = Arc::new(LocalStore::open_in_memory().unwrap());
        let secrets = Arc::new(MemorySecretStore::new());
        let global_env = GlobalEnvManager::new_for_tests(dir.path().to_path_buf());
        let echo = EchoGuard::new();
        let engine = SyncEngine::new(
            store,
            secrets,
            global_env,
            echo,
            Platform::Macos,
            KdfParams::fast_for_tests(),
        );

        let state = engine.get_app_state().unwrap();
        assert!(matches!(state.lock_state, VaultLockState::Uninitialized));

        let updated = engine
            .set_workspace_roots(vec![dir.path().display().to_string()])
            .unwrap();
        assert_eq!(updated.workspace_roots.len(), 1);
    }

    #[test]
    fn echo_guard_suppresses_identical_writes() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join(".env");
        std::fs::write(&file, "FOO=bar\n").unwrap();
        let hash = envo_platform::sha256_bytes(b"FOO=bar\n");

        let guard = EchoGuard::new();
        guard.record_write(&file, hash);
        assert!(guard.is_echo(&file));

        // External modification breaks echo match
        std::fs::write(&file, "FOO=baz\n").unwrap();
        assert!(!guard.is_echo(&file));
    }
}
