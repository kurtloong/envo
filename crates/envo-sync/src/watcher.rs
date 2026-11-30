use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use envo_platform::sha256_file;
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use tokio::sync::mpsc;

#[derive(Clone, Default)]
pub struct EchoGuard {
    entries: Arc<Mutex<HashMap<PathBuf, (String, Instant)>>>,
}

impl EchoGuard {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record_write(&self, path: &Path, sha256: String) {
        let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let mut map = self.entries.lock().expect("echo guard mutex poisoned");
        map.retain(|_, (_, ts)| ts.elapsed() < Duration::from_secs(10));
        map.insert(canonical, (sha256, Instant::now()));
    }

    pub fn is_echo(&self, path: &Path) -> bool {
        let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let mut map = self.entries.lock().expect("echo guard mutex poisoned");
        map.retain(|_, (_, ts)| ts.elapsed() < Duration::from_secs(10));
        let Some((expected_hash, ts)) = map.get(&canonical) else {
            return false;
        };
        if ts.elapsed() > Duration::from_secs(5) {
            return false;
        }
        match sha256_file(path) {
            Ok(actual) => actual == *expected_hash,
            Err(_) => false,
        }
    }
}

pub struct FileWatcherService {
    echo_guard: EchoGuard,
    watcher: Mutex<Option<RecommendedWatcher>>,
    watched_paths: Mutex<Vec<PathBuf>>,
    tx: mpsc::UnboundedSender<PathBuf>,
}

impl FileWatcherService {
    pub fn new(echo_guard: EchoGuard) -> (Self, mpsc::UnboundedReceiver<PathBuf>) {
        let (tx, rx) = mpsc::unbounded_channel();
        let service = Self {
            echo_guard,
            watcher: Mutex::new(None),
            watched_paths: Mutex::new(Vec::new()),
            tx,
        };
        (service, rx)
    }

    pub fn update_watches(&self, dirs: &[PathBuf]) -> anyhow::Result<()> {
        let mut watched = self.watched_paths.lock().expect("watched paths poisoned");
        let normalized: Vec<PathBuf> = dirs
            .iter()
            .filter(|p| p.is_dir())
            .cloned()
            .collect();
        if *watched == normalized && self.watcher.lock().unwrap().is_some() {
            return Ok(());
        }

        let tx = self.tx.clone();
        let guard = self.echo_guard.clone();
        let mut new_watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
            if let Ok(ev) = res {
                for path in ev.paths {
                    let s = path.to_string_lossy();
                    if s.contains("/.git/")
                        || s.contains("\\.git\\")
                        || s.contains("node_modules")
                        || s.contains("/target/")
                        || s.contains("\\target\\")
                        || s.contains(".envo.tmp.")
                    {
                        continue;
                    }
                    if guard.is_echo(&path) {
                        continue;
                    }
                    let _ = tx.send(path);
                }
            }
        })?;

        for dir in &normalized {
            let _ = new_watcher.watch(dir, RecursiveMode::Recursive);
        }

        *self.watcher.lock().expect("watcher mutex poisoned") = Some(new_watcher);
        *watched = normalized;
        Ok(())
    }
}
