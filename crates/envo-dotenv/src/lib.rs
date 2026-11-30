pub mod materialize;
pub mod merge;
pub mod model;
pub mod parser;

pub use materialize::{format_dotenv_value, ingest_local_disk_edit, materialize_for_device};
pub use merge::three_way_merge;
pub use model::{
    DeviceOverride, KeyConflict, MergeResult, Platform, PlatformScope, StructuredEntry,
    StructuredEnvPayload,
};
pub use parser::{is_valid_env_key, parse_dotenv_lines, parse_dotenv_to_payload, ParsedLine};

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn parser_handles_bom_crlf_quotes_multiline_and_comments() {
        let raw = "\u{feff}# Header comment\r\nexport PORT=8080 # inline\r\nAPI_URL=\"https://example.com/v1?a=1#frag\"\r\nPRIVATE_KEY=\"line1\\nline2\"\r\nMULTILINE=\"hello\r\nworld\"\r\nSINGLE='raw # not comment'\r\nEMPTY=\r\n";
        let payload = parse_dotenv_to_payload(raw);
        let map = payload.effective_map("dev-a", Platform::Macos);

        assert_eq!(map.get("PORT").unwrap(), "8080");
        assert_eq!(map.get("API_URL").unwrap(), "https://example.com/v1?a=1#frag");
        assert_eq!(map.get("PRIVATE_KEY").unwrap(), "line1\nline2");
        assert_eq!(map.get("MULTILINE").unwrap(), "hello\nworld");
        assert_eq!(map.get("SINGLE").unwrap(), "raw # not comment");
        assert_eq!(map.get("EMPTY").unwrap(), "");
    }

    #[test]
    fn materialize_preserves_comments_and_applies_platform_and_device_overrides() {
        let template = "# Keep header\nexport SHARED=old\nONLY_MAC=1\n";
        let payload = StructuredEnvPayload {
            schema_version: 1,
            entries: vec![
                StructuredEntry {
                    key: "SHARED".into(),
                    base_value: "new value".into(),
                    platform_scope: PlatformScope::All,
                    device_overrides: BTreeMap::from([(
                        "dev-a".into(),
                        DeviceOverride::Override {
                            value: "override-a".into(),
                        },
                    )]),
                    comment: None,
                    order: 0,
                },
                StructuredEntry {
                    key: "ONLY_MAC".into(),
                    base_value: "1".into(),
                    platform_scope: PlatformScope::Macos,
                    device_overrides: BTreeMap::new(),
                    comment: None,
                    order: 1,
                },
                StructuredEntry {
                    key: "ONLY_WIN".into(),
                    base_value: "C:\\dev".into(),
                    platform_scope: PlatformScope::Windows,
                    device_overrides: BTreeMap::new(),
                    comment: None,
                    order: 2,
                },
            ],
        };

        let mac_a = materialize_for_device(&payload, "dev-a", Platform::Macos, Some(template));
        assert!(mac_a.contains("# Keep header"));
        assert!(mac_a.contains("export SHARED=override-a"));
        assert!(mac_a.contains("ONLY_MAC=1"));
        assert!(!mac_a.contains("ONLY_WIN"));

        let win_b = materialize_for_device(&payload, "dev-b", Platform::Windows, Some(template));
        assert!(win_b.contains("export SHARED=\"new value\""));
        assert!(!win_b.contains("ONLY_MAC"));
        assert!(win_b.contains("ONLY_WIN=\"C:\\\\dev\""));
    }

    #[test]
    fn ingest_local_edit_does_not_pollute_shared_base_for_overridden_or_hidden_keys() {
        let payload = StructuredEnvPayload {
            schema_version: 1,
            entries: vec![
                StructuredEntry {
                    key: "HTTP_PROXY".into(),
                    base_value: "".into(),
                    platform_scope: PlatformScope::All,
                    device_overrides: BTreeMap::from([(
                        "work-a".into(),
                        DeviceOverride::Override {
                            value: "http://127.0.0.1:7890".into(),
                        },
                    )]),
                    comment: None,
                    order: 0,
                },
                StructuredEntry {
                    key: "WIN_SDK".into(),
                    base_value: "C:\\sdk".into(),
                    platform_scope: PlatformScope::Windows,
                    device_overrides: BTreeMap::new(),
                    comment: None,
                    order: 1,
                },
                StructuredEntry {
                    key: "SHARED".into(),
                    base_value: "v1".into(),
                    platform_scope: PlatformScope::All,
                    device_overrides: BTreeMap::new(),
                    comment: None,
                    order: 2,
                },
            ],
        };

        // On work-a (macOS), user edits HTTP_PROXY to 8888, edits SHARED to v2, adds NEW_KEY=hi
        let disk = "HTTP_PROXY=http://127.0.0.1:8888\nSHARED=v2\nNEW_KEY=hi\n";
        let updated = ingest_local_disk_edit(&payload, disk, "work-a", Platform::Macos);
        let map = updated.entry_map();

        // Shared base_value of HTTP_PROXY must remain empty!
        assert_eq!(map["HTTP_PROXY"].base_value, "");
        assert_eq!(
            map["HTTP_PROXY"].device_overrides.get("work-a"),
            Some(&DeviceOverride::Override {
                value: "http://127.0.0.1:8888".into()
            })
        );
        // Hidden WIN_SDK must remain preserved untouched!
        assert_eq!(map["WIN_SDK"].base_value, "C:\\sdk");
        assert_eq!(map["SHARED"].base_value, "v2");
        assert_eq!(map["NEW_KEY"].base_value, "hi");
    }

    #[test]
    fn three_way_merge_handles_disjoint_keys_disjoint_overrides_and_conflicts() {
        let base = parse_dotenv_to_payload("A=1\nB=2\nC=3\n");

        let mut local = base.clone();
        local.entries[0].base_value = "10".into(); // local changed A
        local.entries[2].device_overrides.insert(
            "dev-a".into(),
            DeviceOverride::Override {
                value: "3-a".into(),
            },
        );

        let mut remote = base.clone();
        remote.entries[1].base_value = "20".into(); // remote changed B
        remote.entries[2].device_overrides.insert(
            "dev-b".into(),
            DeviceOverride::Override {
                value: "3-b".into(),
            },
        );

        let res = three_way_merge(&base, &local, &remote);
        assert!(res.is_clean(), "expected clean merge, got {:?}", res.conflicts);
        let m = res.merged.entry_map();
        assert_eq!(m["A"].base_value, "10");
        assert_eq!(m["B"].base_value, "20");
        assert_eq!(m["C"].device_overrides.len(), 2);

        // Now trigger an actual conflict on A
        let mut local_conflict = base.clone();
        local_conflict.entries[0].base_value = "local-a".into();
        let mut remote_conflict = base.clone();
        remote_conflict.entries[0].base_value = "remote-a".into();

        let conflict_res = three_way_merge(&base, &local_conflict, &remote_conflict);
        assert_eq!(conflict_res.conflicts.len(), 1);
        assert_eq!(conflict_res.conflicts[0].key, "A");
    }
}
