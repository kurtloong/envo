use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use globset::{Glob, GlobSet, GlobSetBuilder};
use ignore::WalkBuilder;
use serde::{Deserialize, Serialize};

use crate::git::{detect_git_remote, list_git_tracked_files, normalize_git_remote, resolve_git_dir};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DiscoveredProject {
    pub local_path: PathBuf,
    pub name: String,
    pub git_remote: Option<String>,
    pub normalized_remote: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DiscoveredFileKind {
    Dotenv,
    File,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DiscoveredFile {
    pub rel_path: String,
    pub kind: DiscoveredFileKind,
    pub size_bytes: u64,
}

const SKIP_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "dist",
    "build",
    ".next",
    ".nuxt",
    ".wrangler",
    ".venv",
    "venv",
    "__pycache__",
    ".idea",
];

pub fn scan_workspace_roots(roots: &[PathBuf], max_depth: usize) -> Vec<DiscoveredProject> {
    let mut projects = Vec::new();
    for root in roots {
        if !root.is_dir() {
            continue;
        }
        scan_dir_recursive(root, 0, max_depth, &mut projects);
    }
    projects.sort_by(|a, b| a.local_path.cmp(&b.local_path));
    projects.dedup_by(|a, b| a.local_path == b.local_path);
    projects
}

fn scan_dir_recursive(
    dir: &Path,
    depth: usize,
    max_depth: usize,
    out: &mut Vec<DiscoveredProject>,
) {
    if resolve_git_dir(dir).is_some() {
        let git_remote = detect_git_remote(dir);
        let normalized_remote = git_remote.as_deref().map(normalize_git_remote);
        let name = dir
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("project")
            .to_string();
        out.push(DiscoveredProject {
            local_path: dir.to_path_buf(),
            name,
            git_remote,
            normalized_remote,
        });
        return;
    }

    if depth >= max_depth {
        return;
    }

    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with('.') || SKIP_DIRS.contains(&name_str.as_ref()) {
            continue;
        }
        scan_dir_recursive(&path, depth + 1, max_depth, out);
    }
}

pub fn is_excluded_dotenv_template(filename: &str) -> bool {
    let lower = filename.to_ascii_lowercase();
    lower.ends_with(".example")
        || lower.ends_with(".sample")
        || lower.ends_with(".template")
        || lower.ends_with(".dist")
        || lower.ends_with(".bak")
        || lower.contains(".example.")
        || lower.contains(".sample.")
        || lower.contains(".template.")
}

pub fn is_dotenv_filename(filename: &str) -> bool {
    if is_excluded_dotenv_template(filename) {
        return false;
    }
    filename == ".env" || filename.starts_with(".env.")
}

fn build_globset(globs: &[String]) -> Result<Option<GlobSet>> {
    if globs.is_empty() {
        return Ok(None);
    }
    let mut builder = GlobSetBuilder::new();
    for pat in globs {
        let trimmed = pat.trim();
        if !trimmed.is_empty() {
            builder.add(Glob::new(trimmed)?);
        }
    }
    Ok(Some(builder.build()?))
}

pub fn discover_project_files(
    project_dir: &Path,
    custom_globs: &[String],
    max_file_bytes: u64,
) -> Result<Vec<DiscoveredFile>> {
    if !project_dir.is_dir() {
        return Ok(Vec::new());
    }

    let tracked = list_git_tracked_files(project_dir);
    let globset = build_globset(custom_globs)?;
    let mut results = Vec::new();

    let walker = WalkBuilder::new(project_dir)
        .hidden(false)
        .git_ignore(false)
        .git_global(false)
        .git_exclude(false)
        .max_depth(Some(6))
        .filter_entry(|entry| {
            if entry.depth() == 0 {
                return true;
            }
            if entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false) {
                let name = entry.file_name().to_string_lossy();
                return !SKIP_DIRS.contains(&name.as_ref());
            }
            true
        })
        .build();

    for entry in walker.flatten() {
        if !entry.file_type().map(|ft| ft.is_file()).unwrap_or(false) {
            continue;
        }
        let abs_path = entry.path();
        let Ok(rel) = abs_path.strip_prefix(project_dir) else {
            continue;
        };
        if tracked.contains(rel) {
            continue;
        }
        let rel_slash = rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");
        let filename = abs_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("");

        let kind = if is_dotenv_filename(filename) {
            Some(DiscoveredFileKind::Dotenv)
        } else if globset
            .as_ref()
            .map(|gs| gs.is_match(&rel_slash) || gs.is_match(filename))
            .unwrap_or(false)
        {
            Some(DiscoveredFileKind::File)
        } else {
            None
        };

        let Some(kind) = kind else {
            continue;
        };

        let Ok(meta) = fs::metadata(abs_path) else {
            continue;
        };
        if meta.len() > max_file_bytes {
            continue;
        }

        results.push(DiscoveredFile {
            rel_path: rel_slash,
            kind,
            size_bytes: meta.len(),
        });
    }

    results.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    Ok(results)
}
