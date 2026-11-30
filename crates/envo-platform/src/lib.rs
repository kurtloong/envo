pub mod atomic_fs;
pub mod discovery;
pub mod git;
pub mod global_env;
pub mod keychain;

pub use atomic_fs::{atomic_write_bytes, atomic_write_string, sha256_bytes, sha256_file};
pub use discovery::{
    discover_project_files, is_dotenv_filename, is_excluded_dotenv_template, scan_workspace_roots,
    DiscoveredFile, DiscoveredFileKind, DiscoveredProject,
};
pub use git::{detect_git_remote, list_git_tracked_files, normalize_git_remote, resolve_git_dir};
pub use global_env::{
    shell_single_quote, validate_global_env_key, GlobalEnvApplyReport, GlobalEnvManager,
    ManagedGlobalManifest,
};
pub use keychain::{MemorySecretStore, OsKeychainStore, SecretStore, KEYCHAIN_SERVICE};

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn git_remote_normalization_handles_ssh_https_and_ports() {
        assert_eq!(
            normalize_git_remote("git@github.com:Kurt/Envo.git"),
            "github.com/kurt/envo"
        );
        assert_eq!(
            normalize_git_remote("https://github.com/kurt/envo.git"),
            "github.com/kurt/envo"
        );
        assert_eq!(
            normalize_git_remote("ssh://git@gitlab.company.com:2222/team/app.git/"),
            "gitlab.company.com/team/app"
        );
    }

    #[test]
    fn discovery_finds_git_repos_and_untracked_dotenv_even_when_gitignored() {
        let dir = TempDir::new().unwrap();
        let repo = dir.path().join("my-app");
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::write(
            repo.join(".git/config"),
            "[remote \"origin\"]\n\turl = git@github.com:kurt/my-app.git\n",
        )
        .unwrap();
        fs::write(repo.join(".gitignore"), ".env\n*.local.json\n").unwrap();
        fs::write(repo.join(".env"), "SECRET=123\n").unwrap();
        fs::write(repo.join(".env.example"), "SECRET=\n").unwrap();
        fs::write(repo.join("config.local.json"), "{\"port\":3000}").unwrap();

        let repos = scan_workspace_roots(&[dir.path().to_path_buf()], 3);
        assert_eq!(repos.len(), 1);
        assert_eq!(
            repos[0].normalized_remote.as_deref(),
            Some("github.com/kurt/my-app")
        );

        let files = discover_project_files(&repo, &["*.local.json".into()], 10 * 1024 * 1024).unwrap();
        let rels: Vec<&str> = files.iter().map(|f| f.rel_path.as_str()).collect();
        assert_eq!(rels, vec![".env", "config.local.json"]);
    }

    #[test]
    fn global_env_manager_applies_idempotently_and_uninstalls_cleanly() {
        let dir = TempDir::new().unwrap();
        let zshrc = dir.path().join(".zshrc");
        fs::write(&zshrc, "# User existing config\nexport FOO=bar\n").unwrap();

        let mgr = GlobalEnvManager::new_for_tests(dir.path().to_path_buf());
        let mut vars = BTreeMap::new();
        vars.insert("OPENAI_API_KEY".into(), "sk-test'123".into());
        vars.insert("CUSTOM_PORT".into(), "9090".into());

        let rep1 = mgr.apply(&vars, false).unwrap();
        assert_eq!(rep1.applied_keys, 2);
        let rep2 = mgr.apply(&vars, false).unwrap();
        assert_eq!(rep2.removed_keys, 0);

        let zsh_text = fs::read_to_string(&zshrc).unwrap();
        assert_eq!(zsh_text.matches("envo managed start").count(), 1);
        assert!(zsh_text.contains("export FOO=bar"));

        let env_sh = fs::read_to_string(mgr.env_script_path()).unwrap();
        assert!(env_sh.contains("export OPENAI_API_KEY='sk-test'\\''123'"));

        // Protected key rejected
        let mut bad_vars = BTreeMap::new();
        bad_vars.insert("PATH".into(), "/bad".into());
        assert!(mgr.apply(&bad_vars, false).is_err());

        // Uninstall cleans block and files while preserving user config
        mgr.uninstall(false).unwrap();
        let zsh_after = fs::read_to_string(&zshrc).unwrap();
        assert!(!zsh_after.contains("envo managed start"));
        assert!(zsh_after.contains("export FOO=bar"));
        assert!(!mgr.env_script_path().exists());
    }

    #[test]
    fn memory_secret_store_round_trip() {
        let store = MemorySecretStore::new();
        assert_eq!(store.get_secret("vk").unwrap(), None);
        store.set_secret("vk", "abc").unwrap();
        assert_eq!(store.get_secret("vk").unwrap().as_deref(), Some("abc"));
        store.delete_secret("vk").unwrap();
        assert_eq!(store.get_secret("vk").unwrap(), None);
    }
}
