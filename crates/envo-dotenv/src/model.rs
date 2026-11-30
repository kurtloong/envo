use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    Macos,
    Windows,
}

impl Platform {
    pub fn current() -> Self {
        if cfg!(target_os = "windows") {
            Platform::Windows
        } else {
            Platform::Macos
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Platform::Macos => "macos",
            Platform::Windows => "windows",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PlatformScope {
    #[default]
    All,
    Macos,
    Windows,
}

impl PlatformScope {
    pub fn matches(self, platform: Platform) -> bool {
        matches!(
            (self, platform),
            (PlatformScope::All, _)
                | (PlatformScope::Macos, Platform::Macos)
                | (PlatformScope::Windows, Platform::Windows)
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum DeviceOverride {
    Override { value: String },
    Omit,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StructuredEntry {
    pub key: String,
    pub base_value: String,
    #[serde(default)]
    pub platform_scope: PlatformScope,
    #[serde(default)]
    pub device_overrides: BTreeMap<String, DeviceOverride>,
    #[serde(default)]
    pub comment: Option<String>,
    #[serde(default)]
    pub order: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StructuredEnvPayload {
    pub schema_version: u32,
    pub entries: Vec<StructuredEntry>,
}

impl Default for StructuredEnvPayload {
    fn default() -> Self {
        Self {
            schema_version: 1,
            entries: Vec::new(),
        }
    }
}

impl StructuredEnvPayload {
    pub fn entry_map(&self) -> BTreeMap<&str, &StructuredEntry> {
        self.entries.iter().map(|e| (e.key.as_str(), e)).collect()
    }

    pub fn effective_value_for_device(
        entry: &StructuredEntry,
        device_id: &str,
        platform: Platform,
    ) -> Option<String> {
        if !entry.platform_scope.matches(platform) {
            return None;
        }
        match entry.device_overrides.get(device_id) {
            Some(DeviceOverride::Omit) => None,
            Some(DeviceOverride::Override { value }) => Some(value.clone()),
            None => Some(entry.base_value.clone()),
        }
    }

    pub fn effective_map(&self, device_id: &str, platform: Platform) -> BTreeMap<String, String> {
        let mut sorted = self.entries.clone();
        sorted.sort_by_key(|e| (e.order, e.key.clone()));
        let mut out = BTreeMap::new();
        for entry in sorted {
            if let Some(val) = Self::effective_value_for_device(&entry, device_id, platform) {
                out.insert(entry.key, val);
            }
        }
        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyConflict {
    pub key: String,
    pub base: Option<StructuredEntry>,
    pub local: Option<StructuredEntry>,
    pub remote: Option<StructuredEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergeResult {
    pub merged: StructuredEnvPayload,
    pub conflicts: Vec<KeyConflict>,
}

impl MergeResult {
    pub fn is_clean(&self) -> bool {
        self.conflicts.is_empty()
    }
}
