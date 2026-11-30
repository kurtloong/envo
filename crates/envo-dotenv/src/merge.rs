use std::collections::{BTreeMap, BTreeSet};

use crate::model::{
    DeviceOverride, KeyConflict, MergeResult, StructuredEntry, StructuredEnvPayload,
};

pub fn three_way_merge(
    base: &StructuredEnvPayload,
    local: &StructuredEnvPayload,
    remote: &StructuredEnvPayload,
) -> MergeResult {
    let base_map = base.entry_map();
    let local_map = local.entry_map();
    let remote_map = remote.entry_map();

    let mut all_keys: BTreeSet<&str> = BTreeSet::new();
    all_keys.extend(base_map.keys().copied());
    all_keys.extend(local_map.keys().copied());
    all_keys.extend(remote_map.keys().copied());

    let mut merged_entries = Vec::new();
    let mut conflicts = Vec::new();

    for key in all_keys {
        let b = base_map.get(key).copied();
        let l = local_map.get(key).copied();
        let r = remote_map.get(key).copied();

        match (b, l, r) {
            (_, None, None) => {}
            (None, Some(le), None) => merged_entries.push(le.clone()),
            (None, None, Some(re)) => merged_entries.push(re.clone()),
            (Some(be), Some(le), None) => {
                if le == be {
                    // Deleted remotely, untouched locally -> accept delete
                } else {
                    conflicts.push(KeyConflict {
                        key: key.to_string(),
                        base: Some(be.clone()),
                        local: Some(le.clone()),
                        remote: None,
                    });
                    merged_entries.push(le.clone());
                }
            }
            (Some(be), None, Some(re)) => {
                if re == be {
                    // Deleted locally, untouched remotely -> accept delete
                } else {
                    conflicts.push(KeyConflict {
                        key: key.to_string(),
                        base: Some(be.clone()),
                        local: None,
                        remote: Some(re.clone()),
                    });
                    merged_entries.push(re.clone());
                }
            }
            (None, Some(le), Some(re)) => {
                if le == re {
                    merged_entries.push(le.clone());
                } else {
                    conflicts.push(KeyConflict {
                        key: key.to_string(),
                        base: None,
                        local: Some(le.clone()),
                        remote: Some(re.clone()),
                    });
                    merged_entries.push(le.clone());
                }
            }
            (Some(be), Some(le), Some(re)) => {
                if le == re {
                    merged_entries.push(le.clone());
                } else if le == be {
                    merged_entries.push(re.clone());
                } else if re == be {
                    merged_entries.push(le.clone());
                } else {
                    match merge_entry_fields(be, le, re) {
                        Ok(merged_entry) => merged_entries.push(merged_entry),
                        Err(()) => {
                            conflicts.push(KeyConflict {
                                key: key.to_string(),
                                base: Some(be.clone()),
                                local: Some(le.clone()),
                                remote: Some(re.clone()),
                            });
                            merged_entries.push(le.clone());
                        }
                    }
                }
            }
        }
    }

    merged_entries.sort_by_key(|e| (e.order, e.key.clone()));

    MergeResult {
        merged: StructuredEnvPayload {
            schema_version: local.schema_version.max(remote.schema_version).max(1),
            entries: merged_entries,
        },
        conflicts,
    }
}

fn merge_entry_fields(
    base: &StructuredEntry,
    local: &StructuredEntry,
    remote: &StructuredEntry,
) -> Result<StructuredEntry, ()> {
    let base_value = pick_3way(&base.base_value, &local.base_value, &remote.base_value)?;
    let platform_scope = pick_3way(
        &base.platform_scope,
        &local.platform_scope,
        &remote.platform_scope,
    )?;

    let mut device_ids: BTreeSet<&str> = BTreeSet::new();
    device_ids.extend(base.device_overrides.keys().map(String::as_str));
    device_ids.extend(local.device_overrides.keys().map(String::as_str));
    device_ids.extend(remote.device_overrides.keys().map(String::as_str));

    let mut device_overrides: BTreeMap<String, DeviceOverride> = BTreeMap::new();
    for dev in device_ids {
        let bo = base.device_overrides.get(dev);
        let lo = local.device_overrides.get(dev);
        let ro = remote.device_overrides.get(dev);
        if let Some(chosen) = pick_3way_opt(bo, lo, ro)? {
            device_overrides.insert(dev.to_string(), chosen);
        }
    }

    let comment = pick_3way_nonblocking(&base.comment, &local.comment, &remote.comment);
    let order = pick_3way_nonblocking(&base.order, &local.order, &remote.order);

    Ok(StructuredEntry {
        key: base.key.clone(),
        base_value,
        platform_scope,
        device_overrides,
        comment,
        order,
    })
}

fn pick_3way<T: PartialEq + Clone>(b: &T, l: &T, r: &T) -> Result<T, ()> {
    if l == r {
        Ok(l.clone())
    } else if l == b {
        Ok(r.clone())
    } else if r == b {
        Ok(l.clone())
    } else {
        Err(())
    }
}

fn pick_3way_opt<T: PartialEq + Clone>(
    b: Option<&T>,
    l: Option<&T>,
    r: Option<&T>,
) -> Result<Option<T>, ()> {
    if l == r {
        Ok(l.cloned())
    } else if l == b {
        Ok(r.cloned())
    } else if r == b {
        Ok(l.cloned())
    } else {
        Err(())
    }
}

fn pick_3way_nonblocking<T: PartialEq + Clone>(b: &T, l: &T, r: &T) -> T {
    if l == r || r == b {
        l.clone()
    } else {
        r.clone()
    }
}
