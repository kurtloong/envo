use std::collections::{BTreeMap, BTreeSet};

use crate::model::{
    DeviceOverride, Platform, PlatformScope, StructuredEntry, StructuredEnvPayload,
};
use crate::parser::{parse_dotenv_lines, ParsedLine};

pub fn format_dotenv_value(val: &str) -> String {
    if val.is_empty() {
        return String::new();
    }
    let needs_quotes = val.contains('\n')
        || val.contains('\r')
        || val.contains('\t')
        || val.contains(' ')
        || val.contains('#')
        || val.contains('"')
        || val.contains('\'')
        || val.contains('\\')
        || val.starts_with(' ')
        || val.ends_with(' ');

    if !needs_quotes {
        return val.to_string();
    }

    let mut escaped = String::with_capacity(val.len() + 2);
    escaped.push('"');
    for ch in val.chars() {
        match ch {
            '\\' => escaped.push_str("\\\\"),
            '"' => escaped.push_str("\\\""),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            other => escaped.push(other),
        }
    }
    escaped.push('"');
    escaped
}

pub fn materialize_for_device(
    payload: &StructuredEnvPayload,
    device_id: &str,
    platform: Platform,
    existing_template: Option<&str>,
) -> String {
    let effective = payload.effective_map(device_id, platform);
    let mut emitted_keys: BTreeSet<String> = BTreeSet::new();
    let mut lines_out: Vec<String> = Vec::new();

    if let Some(template) = existing_template {
        let parsed = parse_dotenv_lines(template);
        for item in parsed {
            match item {
                ParsedLine::Blank => lines_out.push(String::new()),
                ParsedLine::Comment(c) => lines_out.push(c),
                ParsedLine::Entry {
                    key,
                    value: old_val,
                    export_prefix,
                    inline_comment,
                    raw_lines,
                } => {
                    if let Some(new_val) = effective.get(&key) {
                        emitted_keys.insert(key.clone());
                        if new_val == &old_val {
                            lines_out.extend(raw_lines);
                        } else {
                            let prefix = if export_prefix { "export " } else { "" };
                            let formatted = format_dotenv_value(new_val);
                            let mut line = format!("{prefix}{key}={formatted}");
                            if let Some(comment) = inline_comment {
                                line.push_str(&format!(" # {comment}"));
                            }
                            lines_out.push(line);
                        }
                    }
                }
            }
        }
    }

    let mut remaining: Vec<&StructuredEntry> = payload
        .entries
        .iter()
        .filter(|e| !emitted_keys.contains(&e.key))
        .collect();
    remaining.sort_by_key(|e| (e.order, e.key.clone()));

    for entry in remaining {
        let Some(val) = StructuredEnvPayload::effective_value_for_device(entry, device_id, platform)
        else {
            continue;
        };
        if existing_template.is_none() {
            if let Some(comment) = &entry.comment {
                for cline in comment.lines() {
                    if cline.trim_start().starts_with('#') {
                        lines_out.push(cline.to_string());
                    } else {
                        lines_out.push(format!("# {cline}"));
                    }
                }
            }
        }
        lines_out.push(format!("{}={}", entry.key, format_dotenv_value(&val)));
    }

    if lines_out.is_empty() {
        String::new()
    } else {
        let mut out = lines_out.join("\n");
        out.push('\n');
        out
    }
}

pub fn ingest_local_disk_edit(
    previous: &StructuredEnvPayload,
    local_disk_text: &str,
    device_id: &str,
    platform: Platform,
) -> StructuredEnvPayload {
    let disk_parsed = parse_dotenv_lines(local_disk_text);
    let mut disk_values: BTreeMap<String, (String, Option<String>, i32)> = BTreeMap::new();
    let mut pending_comments: Vec<String> = Vec::new();
    let mut disk_order = 0;

    for line in disk_parsed {
        match line {
            ParsedLine::Blank => pending_comments.clear(),
            ParsedLine::Comment(c) => pending_comments.push(c),
            ParsedLine::Entry {
                key,
                value,
                inline_comment,
                ..
            } => {
                let comment = if !pending_comments.is_empty() {
                    Some(pending_comments.join("\n"))
                } else {
                    inline_comment
                };
                pending_comments.clear();
                disk_values.insert(key, (value, comment, disk_order));
                disk_order += 1;
            }
        }
    }

    let mut new_entries: Vec<StructuredEntry> = Vec::new();
    let mut seen_keys: BTreeSet<String> = BTreeSet::new();
    let mut max_order = previous.entries.iter().map(|e| e.order).max().unwrap_or(-1);

    for old in &previous.entries {
        seen_keys.insert(old.key.clone());
        let was_visible =
            StructuredEnvPayload::effective_value_for_device(old, device_id, platform).is_some();

        if let Some((disk_val, disk_comment, _)) = disk_values.get(&old.key) {
            let mut updated = old.clone();
            match old.device_overrides.get(device_id) {
                Some(DeviceOverride::Override { .. }) => {
                    // Critical rule: editing an overridden key on disk ONLY updates this device's override.
                    updated.device_overrides.insert(
                        device_id.to_string(),
                        DeviceOverride::Override {
                            value: disk_val.clone(),
                        },
                    );
                }
                Some(DeviceOverride::Omit) => {
                    if disk_val == &old.base_value {
                        updated.device_overrides.remove(device_id);
                    } else {
                        updated.device_overrides.insert(
                            device_id.to_string(),
                            DeviceOverride::Override {
                                value: disk_val.clone(),
                            },
                        );
                    }
                }
                None => {
                    if !old.platform_scope.matches(platform) {
                        updated.device_overrides.insert(
                            device_id.to_string(),
                            DeviceOverride::Override {
                                value: disk_val.clone(),
                            },
                        );
                    } else {
                        updated.base_value = disk_val.clone();
                        if disk_comment.is_some() {
                            updated.comment = disk_comment.clone();
                        }
                    }
                }
            }
            new_entries.push(updated);
        } else if !was_visible {
            // Hidden on this device (platform mismatch or Omit): preserve untouched.
            new_entries.push(old.clone());
        } else if matches!(
            old.device_overrides.get(device_id),
            Some(DeviceOverride::Override { .. })
        ) {
            // Removing an overridden key turns it into Omit rather than deleting shared base_value.
            let mut updated = old.clone();
            updated
                .device_overrides
                .insert(device_id.to_string(), DeviceOverride::Omit);
            new_entries.push(updated);
        }
        // Otherwise: shared visible key was intentionally deleted on disk -> omit from new_entries.
    }

    // Add brand-new keys created locally on disk
    let mut additions: Vec<(String, String, Option<String>, i32)> = disk_values
        .into_iter()
        .filter(|(k, _)| !seen_keys.contains(k))
        .map(|(k, (v, c, o))| (k, v, c, o))
        .collect();
    additions.sort_by_key(|x| x.3);

    for (key, value, comment, _) in additions {
        max_order += 1;
        new_entries.push(StructuredEntry {
            key,
            base_value: value,
            platform_scope: PlatformScope::All,
            device_overrides: BTreeMap::new(),
            comment,
            order: max_order,
        });
    }

    StructuredEnvPayload {
        schema_version: previous.schema_version.max(1),
        entries: new_entries,
    }
}
