use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use crate::atomic_fs::atomic_write_string;

const MANAGED_START: &str = "# >>> envo managed start >>>";
const MANAGED_END: &str = "# <<< envo managed end <<<";

const BLOCKED_OS_KEYS: &[&str] = &[
    "PATH",
    "HOME",
    "USER",
    "LOGNAME",
    "SHELL",
    "PWD",
    "TERM",
    "TMPDIR",
    "TMP",
    "TEMP",
    "USERPROFILE",
    "SYSTEMROOT",
    "WINDIR",
    "COMSPEC",
    "APPDATA",
    "LOCALAPPDATA",
    "PROGRAMFILES",
    "PROGRAMFILES(X86)",
    "SSH_AUTH_SOCK",
    "XDG_RUNTIME_DIR",
];

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ManagedGlobalManifest {
    pub keys: BTreeSet<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlobalEnvApplyReport {
    pub applied_keys: usize,
    pub removed_keys: usize,
    pub env_file_path: Option<String>,
    pub launchctl_synced: bool,
}

pub fn validate_global_env_key(key: &str) -> Result<()> {
    if key.is_empty() {
        bail!("environment variable key cannot be empty");
    }
    let mut chars = key.chars();
    let first = chars.next().unwrap();
    if !(first.is_ascii_alphabetic() || first == '_')
        || !chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        bail!("invalid environment variable key '{key}'");
    }
    let upper = key.to_ascii_uppercase();
    if BLOCKED_OS_KEYS.contains(&upper.as_str()) {
        bail!("refusing to manage protected system variable '{key}'");
    }
    Ok(())
}

pub fn shell_single_quote(val: &str) -> String {
    let mut out = String::with_capacity(val.len() + 2);
    out.push('\'');
    for ch in val.chars() {
        if ch == '\'' {
            out.push_str("'\\''");
        } else {
            out.push(ch);
        }
    }
    out.push('\'');
    out
}

#[derive(Debug, Clone)]
pub struct GlobalEnvManager {
    home_dir: PathBuf,
    dry_run_os_hooks: bool,
}

impl GlobalEnvManager {
    pub fn new(home_dir: PathBuf) -> Self {
        Self {
            home_dir,
            dry_run_os_hooks: false,
        }
    }

    pub fn new_for_tests(home_dir: PathBuf) -> Self {
        Self {
            home_dir,
            dry_run_os_hooks: true,
        }
    }

    pub fn envo_dir(&self) -> PathBuf {
        self.home_dir.join(".envo")
    }

    pub fn env_script_path(&self) -> PathBuf {
        self.envo_dir().join("env.sh")
    }

    pub fn manifest_path(&self) -> PathBuf {
        self.envo_dir().join("managed_global_keys.json")
    }

    pub fn load_manifest(&self) -> ManagedGlobalManifest {
        let path = self.manifest_path();
        if let Ok(text) = fs::read_to_string(path) {
            if let Ok(m) = serde_json::from_str(&text) {
                return m;
            }
        }
        ManagedGlobalManifest::default()
    }

    fn save_manifest(&self, manifest: &ManagedGlobalManifest) -> Result<()> {
        let json = serde_json::to_string_pretty(manifest)?;
        atomic_write_string(&self.manifest_path(), &json, true)
    }

    pub fn apply(
        &self,
        vars: &BTreeMap<String, String>,
        enable_launchctl: bool,
    ) -> Result<GlobalEnvApplyReport> {
        for key in vars.keys() {
            validate_global_env_key(key)?;
        }

        let prev_manifest = self.load_manifest();
        let next_keys: BTreeSet<String> = vars.keys().cloned().collect();
        let removed_keys: Vec<String> = prev_manifest.keys.difference(&next_keys).cloned().collect();

        #[cfg(unix)]
        {
            self.apply_unix(vars, &removed_keys, enable_launchctl)?;
            let next_manifest = ManagedGlobalManifest { keys: next_keys };
            self.save_manifest(&next_manifest)?;
            Ok(GlobalEnvApplyReport {
                applied_keys: vars.len(),
                removed_keys: removed_keys.len(),
                env_file_path: Some(self.env_script_path().display().to_string()),
                launchctl_synced: cfg!(target_os = "macos")
                    && enable_launchctl
                    && !self.dry_run_os_hooks,
            })
        }

        #[cfg(windows)]
        {
            let _ = enable_launchctl;
            self.apply_windows(vars, &removed_keys)?;
            let next_manifest = ManagedGlobalManifest { keys: next_keys };
            self.save_manifest(&next_manifest)?;
            Ok(GlobalEnvApplyReport {
                applied_keys: vars.len(),
                removed_keys: removed_keys.len(),
                env_file_path: None,
                launchctl_synced: false,
            })
        }
    }

    pub fn uninstall(&self, enable_launchctl: bool) -> Result<()> {
        let manifest = self.load_manifest();

        #[cfg(unix)]
        {
            if cfg!(target_os = "macos") && enable_launchctl && !self.dry_run_os_hooks {
                for key in &manifest.keys {
                    let _ = std::process::Command::new("launchctl")
                        .args(["unsetenv", key])
                        .status();
                }
            }
            for rc in self.candidate_rc_files() {
                if rc.is_file() {
                    remove_managed_block(&rc)?;
                }
            }
            let script = self.env_script_path();
            if script.exists() {
                fs::remove_file(script)?;
            }
            let manifest_file = self.manifest_path();
            if manifest_file.exists() {
                fs::remove_file(manifest_file)?;
            }
        }

        #[cfg(windows)]
        {
            let _ = enable_launchctl;
            let keys: Vec<String> = manifest.keys.into_iter().collect();
            self.apply_windows(&BTreeMap::new(), &keys)?;
            let manifest_file = self.manifest_path();
            if manifest_file.exists() {
                fs::remove_file(manifest_file)?;
            }
        }

        Ok(())
    }

    #[cfg(unix)]
    fn candidate_rc_files(&self) -> Vec<PathBuf> {
        let mut files = vec![self.home_dir.join(".zshrc")];
        for name in [".bash_profile", ".bashrc", ".zprofile"] {
            let p = self.home_dir.join(name);
            if p.is_file() {
                files.push(p);
            }
        }
        files
    }

    #[cfg(unix)]
    fn apply_unix(
        &self,
        vars: &BTreeMap<String, String>,
        removed_keys: &[String],
        enable_launchctl: bool,
    ) -> Result<()> {
        let mut script = String::from("# Generated by Envo. Do not edit manually.\n");
        for (k, v) in vars {
            script.push_str(&format!("export {k}={}\n", shell_single_quote(v)));
        }
        atomic_write_string(&self.env_script_path(), &script, true)?;

        let source_line =
            "[ -f \"$HOME/.envo/env.sh\" ] && . \"$HOME/.envo/env.sh\"".to_string();
        // If home_dir is a custom test directory, use its explicit env_script_path in rc
        let rc_source = if dirs::home_dir().as_ref() == Some(&self.home_dir) {
            source_line
        } else {
            let escaped = shell_single_quote(&self.env_script_path().display().to_string());
            format!("[ -f {escaped} ] && . {escaped}")
        };

        for rc in self.candidate_rc_files() {
            upsert_managed_block(&rc, &rc_source)?;
        }

        if cfg!(target_os = "macos") && enable_launchctl && !self.dry_run_os_hooks {
            for key in removed_keys {
                let _ = std::process::Command::new("launchctl")
                    .args(["unsetenv", key])
                    .status();
            }
            for (key, val) in vars {
                let _ = std::process::Command::new("launchctl")
                    .args(["setenv", key, val])
                    .status();
            }
        }
        Ok(())
    }

    #[cfg(windows)]
    fn apply_windows(
        &self,
        vars: &BTreeMap<String, String>,
        removed_keys: &[String],
    ) -> Result<()> {
        if self.dry_run_os_hooks {
            return Ok(());
        }
        use winreg::enums::HKEY_CURRENT_USER;
        use winreg::RegKey;

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let (env_key, _) = hkcu
            .create_subkey("Environment")
            .context("failed to open HKCU\\Environment")?;

        for key in removed_keys {
            let _ = env_key.delete_value(key);
        }
        for (key, val) in vars {
            env_key
                .set_value(key, val)
                .with_context(|| format!("failed to write HKCU\\Environment\\{key}"))?;
        }

        broadcast_wm_settingchange();
        Ok(())
    }
}

#[cfg(windows)]
fn broadcast_wm_settingchange() {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{LPARAM, WPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE,
    };

    let wide: Vec<u16> = OsStr::new("Environment")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let mut _result: usize = 0;
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0 as WPARAM,
            wide.as_ptr() as LPARAM,
            SMTO_ABORTIFHUNG,
            2000,
            &mut _result,
        );
    }
}

#[cfg(unix)]
fn upsert_managed_block(rc_path: &Path, source_cmd: &str) -> Result<()> {
    let existing = if rc_path.exists() {
        fs::read_to_string(rc_path)
            .with_context(|| format!("failed to read {}", rc_path.display()))?
    } else {
        String::new()
    };

    let block = format!("{MANAGED_START}\n{source_cmd}\n{MANAGED_END}");
    let updated = replace_or_append_block(&existing, Some(&block));
    if updated != existing {
        atomic_write_string(rc_path, &updated, false)?;
    }
    Ok(())
}

#[cfg(unix)]
fn remove_managed_block(rc_path: &Path) -> Result<()> {
    let existing = fs::read_to_string(rc_path)
        .with_context(|| format!("failed to read {}", rc_path.display()))?;
    let updated = replace_or_append_block(&existing, None);
    if updated != existing {
        atomic_write_string(rc_path, &updated, false)?;
    }
    Ok(())
}

#[cfg(unix)]
fn replace_or_append_block(existing: &str, new_block: Option<&str>) -> String {
    if let Some(start_idx) = existing.find(MANAGED_START) {
        if let Some(rel_end) = existing[start_idx..].find(MANAGED_END) {
            let end_idx = start_idx + rel_end + MANAGED_END.len();
            let before = existing[..start_idx].trim_end_matches('\n');
            let after = existing[end_idx..].trim_start_matches('\n');
            let mut parts = Vec::new();
            if !before.is_empty() {
                parts.push(before.to_string());
            }
            if let Some(block) = new_block {
                parts.push(block.to_string());
            }
            if !after.is_empty() {
                parts.push(after.to_string());
            }
            if parts.is_empty() {
                return String::new();
            }
            let mut joined = parts.join("\n\n");
            joined.push('\n');
            return joined;
        }
    }

    match new_block {
        None => existing.to_string(),
        Some(block) => {
            if existing.trim().is_empty() {
                format!("{block}\n")
            } else {
                let mut out = existing.trim_end_matches('\n').to_string();
                out.push_str("\n\n");
                out.push_str(block);
                out.push('\n');
                out
            }
        }
    }
}
