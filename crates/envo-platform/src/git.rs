use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn normalize_git_remote(raw: &str) -> String {
    let mut s = raw.trim().to_string();

    // Strip ssh://, https://, http://, git://
    for scheme in ["https://", "http://", "ssh://", "git://"] {
        if let Some(rest) = s.strip_prefix(scheme) {
            s = rest.to_string();
            break;
        }
    }

    // Strip user@ prefix (e.g. git@github.com:org/repo.git)
    if let Some(at_idx) = s.find('@') {
        let before_slash = s.find('/').map(|slash| at_idx < slash).unwrap_or(true);
        if before_slash {
            s = s[at_idx + 1..].to_string();
        }
    }

    // Convert SCP-style host:org/repo -> host/org/repo, or strip :port in host:22/org/repo
    if let Some(colon_idx) = s.find(':') {
        let first_slash = s.find('/');
        if first_slash.is_none() || colon_idx < first_slash.unwrap() {
            let (host, after_colon) = s.split_at(colon_idx);
            let after = &after_colon[1..];
            // If after starts with digits followed by '/', it's a port (ssh://git@host:2222/org/repo)
            if let Some(slash_after_port) = after.find('/') {
                let port_part = &after[..slash_after_port];
                if !port_part.is_empty() && port_part.chars().all(|c| c.is_ascii_digit()) {
                    s = format!("{host}{}", &after[slash_after_port..]);
                } else {
                    s = format!("{host}/{after}");
                }
            } else {
                s = format!("{host}/{after}");
            }
        }
    }

    while s.ends_with('/') {
        s.pop();
    }
    if let Some(stripped) = s.strip_suffix(".git") {
        s = stripped.to_string();
    }
    while s.ends_with('/') {
        s.pop();
    }

    s.to_ascii_lowercase()
}

pub fn resolve_git_dir(repo_dir: &Path) -> Option<PathBuf> {
    let dot_git = repo_dir.join(".git");
    if dot_git.is_dir() {
        return Some(dot_git);
    }
    if dot_git.is_file() {
        let content = fs::read_to_string(&dot_git).ok()?;
        let line = content.lines().find(|l| l.trim_start().starts_with("gitdir:"))?;
        let raw_path = line.trim_start().strip_prefix("gitdir:")?.trim();
        let git_dir = PathBuf::from(raw_path);
        let resolved = if git_dir.is_absolute() {
            git_dir
        } else {
            repo_dir.join(git_dir)
        };
        // For worktrees, config lives in commondir if present
        let common_file = resolved.join("commondir");
        if common_file.is_file() {
            if let Ok(rel_common) = fs::read_to_string(&common_file) {
                let cpath = resolved.join(rel_common.trim());
                if cpath.is_dir() {
                    return Some(cpath);
                }
            }
        }
        if resolved.is_dir() {
            return Some(resolved);
        }
    }
    None
}

pub fn detect_git_remote(repo_dir: &Path) -> Option<String> {
    let git_dir = resolve_git_dir(repo_dir)?;
    let config_path = git_dir.join("config");
    let config_text = fs::read_to_string(config_path).ok()?;
    parse_git_config_remote(&config_text)
}

fn parse_git_config_remote(config_text: &str) -> Option<String> {
    let mut current_remote: Option<String> = None;
    let mut origin_url: Option<String> = None;
    let mut first_url: Option<String> = None;

    for raw_line in config_text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let header = &line[1..line.len() - 1].trim();
            current_remote = header
                .strip_prefix("remote \"")
                .and_then(|s| s.strip_suffix('"'))
                .map(|s| s.to_string());
            continue;
        }
        if let Some(ref remote_name) = current_remote {
            if let Some((k, v)) = line.split_once('=') {
                if k.trim().eq_ignore_ascii_case("url") {
                    let url = v.trim().to_string();
                    if remote_name == "origin" {
                        origin_url = Some(url.clone());
                    }
                    if first_url.is_none() {
                        first_url = Some(url);
                    }
                }
            }
        }
    }

    origin_url.or(first_url)
}

pub fn list_git_tracked_files(repo_dir: &Path) -> HashSet<PathBuf> {
    let mut tracked = HashSet::new();
    if resolve_git_dir(repo_dir).is_none() {
        return tracked;
    }

    let output = Command::new("git")
        .arg("-C")
        .arg(repo_dir)
        .arg("ls-files")
        .arg("-z")
        .output();

    let Ok(out) = output else {
        return tracked;
    };
    if !out.status.success() {
        return tracked;
    }

    for entry in out.stdout.split(|b| *b == 0) {
        if entry.is_empty() {
            continue;
        }
        if let Ok(rel_str) = std::str::from_utf8(entry) {
            tracked.insert(PathBuf::from(rel_str));
        }
    }
    tracked
}
