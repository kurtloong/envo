use std::collections::BTreeMap;
use std::fs;
use std::sync::Arc;

use envo_crypto::KdfParams;
use envo_dotenv::{DeviceOverride, Platform, PlatformScope, StructuredEntry, StructuredEnvPayload};
use envo_platform::{GlobalEnvManager, MemorySecretStore};
use envo_sync::{
    EchoGuard, KeyChoice, KeyConflictResolution, LocalStore, SyncEngine, SyncError, VaultLockState,
};
use tempfile::TempDir;

#[tokio::test]
#[ignore = "requires an empty test vault at ENVO_TEST_SERVER_URL"]
async fn live_wrangler_multi_device_e2e() {
    let server_url = std::env::var("ENVO_TEST_SERVER_URL")
        .unwrap_or_else(|_| "http://127.0.0.1:8789".into());
    let setup_token = std::env::var("ENVO_TEST_SETUP_TOKEN")
        .unwrap_or_else(|_| "e2e-setup-token".into());

    let password = uuid::Uuid::new_v4().to_string();

    // Device A setup (macOS work laptop)
    let dir_a = TempDir::new().unwrap();
    let ws_a = dir_a.path().join("work-code");
    let repo_a = ws_a.join("demo-app");
    fs::create_dir_all(repo_a.join(".git")).unwrap();
    fs::write(
        repo_a.join(".git/config"),
        "[remote \"origin\"]\n\turl = git@github.com:kurt/demo-app.git\n",
    )
    .unwrap();
    fs::write(repo_a.join(".env"), "PORT=3000\nAPI_KEY=secret1\n").unwrap();
    fs::write(repo_a.join("config.local.json"), "{\"debug\":true}").unwrap();

    let home_a = dir_a.path().join("home-a");
    fs::create_dir_all(&home_a).unwrap();
    let store_a = Arc::new(LocalStore::open(&dir_a.path().join("state_a.db")).unwrap());
    let sec_a = Arc::new(MemorySecretStore::new());
    let engine_a = SyncEngine::new(
        store_a,
        sec_a,
        GlobalEnvManager::new_for_tests(home_a.clone()),
        EchoGuard::new(),
        Platform::Macos,
        KdfParams::fast_for_tests(),
    );

    let recovery_key = engine_a
        .init_vault(&server_url, &setup_token, "Company-Mac-A", &password)
        .await
        .expect("init vault failed");
    assert!(recovery_key.starts_with("ENVO-"));

    engine_a
        .set_workspace_roots(vec![ws_a.display().to_string()])
        .unwrap();
    let linked_a = engine_a.scan_workspaces_and_link().await.unwrap();
    assert_eq!(linked_a, vec!["demo-app"]);

    // Save global env on A
    engine_a
        .save_global_env_payload(StructuredEnvPayload {
            schema_version: 1,
            entries: vec![StructuredEntry {
                key: "GLOBAL_TOKEN".into(),
                base_value: "tok-xyz".into(),
                platform_scope: PlatformScope::All,
                device_overrides: BTreeMap::new(),
                comment: None,
                order: 0,
            }],
        })
        .await
        .unwrap();

    let rep_a1 = engine_a.sync_now().await.unwrap();
    assert!(rep_a1.pushed_items >= 2, "expected .env + config.local.json pushed");

    // Device B setup (Windows home PC, HTTPS remote URL format)
    let dir_b = TempDir::new().unwrap();
    let ws_b = dir_b.path().join("home-dev");
    let repo_b = ws_b.join("demo-app-cloned");
    fs::create_dir_all(repo_b.join(".git")).unwrap();
    fs::write(
        repo_b.join(".git/config"),
        "[remote \"origin\"]\n\turl = https://github.com/Kurt/demo-app.git\n",
    )
    .unwrap();

    let home_b = dir_b.path().join("home-b");
    fs::create_dir_all(&home_b).unwrap();
    let store_b = Arc::new(LocalStore::open(&dir_b.path().join("state_b.db")).unwrap());
    let sec_b = Arc::new(MemorySecretStore::new());
    let engine_b = SyncEngine::new(
        store_b,
        sec_b,
        GlobalEnvManager::new_for_tests(home_b.clone()),
        EchoGuard::new(),
        Platform::Windows,
        KdfParams::fast_for_tests(),
    );

    engine_b
        .login_device(&server_url, "Home-Win-B", &password)
        .await
        .expect("login device B failed");
    engine_b
        .set_workspace_roots(vec![ws_b.display().to_string()])
        .unwrap();

    let rep_b1 = engine_b.sync_now().await.unwrap();
    assert_eq!(rep_b1.auto_linked_projects, vec!["demo-app"]);

    let b_env = fs::read_to_string(repo_b.join(".env")).unwrap();
    assert!(b_env.contains("PORT=3000"));
    assert!(b_env.contains("API_KEY=secret1"));
    assert_eq!(
        fs::read_to_string(repo_b.join("config.local.json")).unwrap(),
        "{\"debug\":true}"
    );
    let b_global = fs::read_to_string(home_b.join(".envo/env.sh")).unwrap();
    assert!(b_global.contains("GLOBAL_TOKEN='tok-xyz'"));

    // 3. Disjoint concurrent edits -> automatic 3-way merge
    fs::write(repo_a.join(".env"), "PORT=3001\nAPI_KEY=secret1\n").unwrap();
    engine_a.sync_now().await.unwrap();

    fs::write(
        repo_b.join(".env"),
        "PORT=3000\nAPI_KEY=secret1\nNEW_VAR=hello\n",
    )
    .unwrap();
    let rep_b2 = engine_b.sync_now().await.unwrap();
    assert!(rep_b2.conflicts.is_empty(), "disjoint edits must auto-merge");
    let b_env_merged = fs::read_to_string(repo_b.join(".env")).unwrap();
    assert!(b_env_merged.contains("PORT=3001"));
    assert!(b_env_merged.contains("NEW_VAR=hello"));

    // 4. Overlapping conflict -> detect & resolve
    engine_a.sync_now().await.unwrap();
    fs::write(
        repo_a.join(".env"),
        "PORT=3001\nAPI_KEY=from-A\nNEW_VAR=hello\n",
    )
    .unwrap();
    engine_a.sync_now().await.unwrap();

    fs::write(
        repo_b.join(".env"),
        "PORT=3001\nAPI_KEY=from-B\nNEW_VAR=hello\n",
    )
    .unwrap();
    let rep_b3 = engine_b.sync_now().await.unwrap();
    assert_eq!(rep_b3.conflicts, vec![".env"]);

    let conflicts = engine_b.list_conflicts().unwrap();
    assert_eq!(conflicts.len(), 1);
    let env_item_id = conflicts[0].item_id.clone();

    engine_b
        .resolve_dotenv_conflict(
            &env_item_id,
            vec![KeyConflictResolution {
                key: "API_KEY".into(),
                choice: KeyChoice::Custom {
                    value: "merged-key".into(),
                },
            }],
        )
        .await
        .unwrap();

    engine_a.sync_now().await.unwrap();
    let a_env_resolved = fs::read_to_string(repo_a.join(".env")).unwrap();
    assert!(a_env_resolved.contains("API_KEY=merged-key"));

    // 5. Device override isolation
    let mut payload_a = engine_a.get_dotenv_payload(&env_item_id).unwrap();
    let dev_a_id = engine_a.get_app_state().unwrap().config.device_id;
    payload_a.entries.push(StructuredEntry {
        key: "HTTP_PROXY".into(),
        base_value: "".into(),
        platform_scope: PlatformScope::All,
        device_overrides: BTreeMap::from([(
            dev_a_id,
            DeviceOverride::Override {
                value: "http://127.0.0.1:7890".into(),
            },
        )]),
        comment: None,
        order: 99,
    });
    engine_a.save_dotenv_payload(&env_item_id, payload_a).await.unwrap();
    assert!(fs::read_to_string(repo_a.join(".env"))
        .unwrap()
        .contains("HTTP_PROXY=http://127.0.0.1:7890"));

    engine_b.sync_now().await.unwrap();
    let b_env_after_override = fs::read_to_string(repo_b.join(".env")).unwrap();
    assert!(!b_env_after_override.contains("7890"));

    // 6. Revision rollback to rev 1
    let revs = engine_a.list_revisions(&env_item_id).await.unwrap();
    assert!(revs.len() >= 2);
    engine_a.rollback_revision(&env_item_id, 1).await.unwrap();
    engine_b.sync_now().await.unwrap();
    let b_env_rolled_back = fs::read_to_string(repo_b.join(".env")).unwrap();
    assert!(b_env_rolled_back.contains("PORT=3000"));
    assert!(b_env_rolled_back.contains("API_KEY=secret1"));

    // 7. Device B revocation from A
    let dev_b_id = engine_b.get_app_state().unwrap().config.device_id;
    engine_a.revoke_device(&dev_b_id).await.unwrap();
    let err = engine_b.sync_now().await.unwrap_err();
    assert!(matches!(err, SyncError::DeviceRevoked));
    assert!(matches!(
        engine_b.get_app_state().unwrap().lock_state,
        VaultLockState::Revoked
    ));

    // 8. Secure wipe on A
    engine_a.secure_wipe_device(true).await.unwrap();
    assert!(!repo_a.join(".env").exists());
    assert!(!home_a.join(".envo/env.sh").exists());
    assert!(matches!(
        engine_a.get_app_state().unwrap().lock_state,
        VaultLockState::Uninitialized
    ));
}
