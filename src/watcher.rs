//! Notices when another program changes an open file.
//!
//! A background thread compares modification time and size once per second, so
//! a slow network drive never blocks the window and an unchanged file never
//! causes a repaint.

use crate::files::DiskStamp;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

const POLL_INTERVAL: Duration = Duration::from_secs(1);
/// Many programs empty a file before they write it. A changed file is checked
/// again after this time, so the empty state is not shown.
const SETTLE_TIME: Duration = Duration::from_millis(150);

type Stamps = Mutex<HashMap<PathBuf, Option<DiskStamp>>>;

/// Watches the files passed to [`Watcher::watch`] until it is dropped.
pub struct Watcher {
    stamps: Arc<Stamps>,
}

impl Watcher {
    /// Starts the thread. `wake` is called after a change was seen.
    pub fn start(wake: impl Fn() + Send + 'static) -> Self {
        let stamps = Arc::new(Stamps::default());
        let shared = Arc::downgrade(&stamps);
        std::thread::spawn(move || {
            while let Some(changed) = poll(&shared) {
                if changed {
                    wake();
                }
                std::thread::sleep(POLL_INTERVAL);
            }
        });
        Self { stamps }
    }

    /// Replaces the set of watched files.
    pub fn watch<'a>(&self, paths: impl Iterator<Item = &'a Path>) {
        let Ok(mut stamps) = self.stamps.lock() else {
            return;
        };
        let paths: Vec<&Path> = paths.collect();
        stamps.retain(|known, _| paths.contains(&known.as_path()));
        for path in paths {
            if !stamps.contains_key(path) {
                stamps.insert(path.to_path_buf(), None);
            }
        }
    }

    /// The stamp seen last, or `None` before the first check and for files
    /// that do not exist.
    pub fn last_seen(&self, path: &Path) -> Option<DiskStamp> {
        *self.stamps.lock().ok()?.get(path)?
    }
}

/// One round. Returns whether a file changed, or `None` once the watcher is
/// gone. The lock is not held during file access.
fn poll(shared: &Weak<Stamps>) -> Option<bool> {
    let known: Vec<_> = shared
        .upgrade()?
        .lock()
        .ok()?
        .iter()
        .map(|(path, stamp)| (path.clone(), *stamp))
        .collect();
    let mut found = Vec::new();
    for (path, known) in known {
        let mut stamp = DiskStamp::of(&path);
        if known.is_some() && stamp != known {
            std::thread::sleep(SETTLE_TIME);
            stamp = DiskStamp::of(&path);
        }
        found.push((stamp, path));
    }
    let stamps = shared.upgrade()?;
    let mut stamps = stamps.lock().ok()?;
    let mut changed = false;
    for (stamp, path) in found {
        if let Some(known) = stamps.get_mut(&path)
            && *known != stamp
        {
            *known = stamp;
            changed = true;
        }
    }
    Some(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_are_reported_once() {
        let dir = crate::files::test_dir("watch");
        let path = dir.join("a.md");
        std::fs::write(&path, "one").unwrap();
        let watcher = Watcher {
            stamps: Arc::default(),
        };
        let shared = Arc::downgrade(&watcher.stamps);
        watcher.watch([path.as_path()].into_iter());
        assert_eq!(poll(&shared), Some(true));
        assert_eq!(poll(&shared), Some(false));
        std::fs::write(&path, "longer").unwrap();
        assert_eq!(poll(&shared), Some(true));
        assert_eq!(watcher.last_seen(&path), DiskStamp::of(&path));
        drop(watcher);
        assert_eq!(poll(&shared), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
