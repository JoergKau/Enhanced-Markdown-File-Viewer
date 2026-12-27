//! Crash recovery: unsaved documents are copied to a private folder while the
//! user types and offered again after a crash.
//!
//! The user's own files are never written here; only **Save** does that.
//!
//! Every running window owns a session folder below `recovery/` and holds a
//! lock on its `lock` file. A folder whose lock is free belongs to a process
//! that is gone. A regular exit removes the folder, so drafts found in an
//! unlocked folder were left behind by a crash.

use crate::encoding::TextEncoding;
use crate::files::{self, DiskStamp};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Shortest time between two copies of the same document.
const WRITE_INTERVAL: Duration = Duration::from_secs(2);

/// The version of a file a document was loaded from or saved as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiskState {
    pub stamp: DiskStamp,
    /// Hash of the text, so a file that was only touched is not a change.
    pub hash: u64,
}

/// An unsaved document.
#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
    /// `None` for a document that was never saved.
    pub path: Option<PathBuf>,
    pub text: String,
    pub encoding: TextEncoding,
    pub disk: Option<DiskState>,
}

/// Drafts left behind by a crashed session.
pub struct Orphan {
    dir: PathBuf,
    /// Keeps a second window from offering the same drafts.
    lock: File,
    pub drafts: Vec<Draft>,
}

impl Orphan {
    /// Deletes the drafts, after they were restored or declined.
    pub fn remove(self) {
        // Windows cannot delete an open file.
        drop(self.lock);
        remove_dir(&self.dir);
    }
}

enum Job {
    Write(PathBuf, Box<Draft>),
    Remove(PathBuf),
    RemoveOrphan(Orphan),
}

/// The running session. Files are written on a worker thread.
pub struct Recovery {
    dir: PathBuf,
    lock: Option<File>,
    jobs: Option<Sender<Job>>,
    worker: Option<JoinHandle<()>>,
    /// Document id → copied revision and time of the copy.
    written: HashMap<u64, (u64, Instant)>,
    interval: Duration,
}

impl Recovery {
    /// Opens a session below `root` and collects the drafts of crashed ones.
    pub fn start(root: &Path) -> std::io::Result<(Self, Vec<Orphan>)> {
        files::create_private_dir(root)?;
        // One window at a time, so a folder that is just being created is not
        // mistaken for a crashed session.
        let startup = File::create(root.join("startup.lock"))?;
        startup.lock()?;
        let orphans = collect_orphans(root);

        let since_epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let dir = root.join(format!("{}-{}", since_epoch.as_nanos(), std::process::id()));
        files::create_private_dir(&dir)?;
        let lock = File::create(dir.join("lock"))?;
        lock.lock()?;

        let (jobs, receiver) = channel();
        let worker = std::thread::spawn(move || run_jobs(&receiver));
        let session = Self {
            dir,
            lock: Some(lock),
            jobs: Some(jobs),
            worker: Some(worker),
            written: HashMap::new(),
            interval: WRITE_INTERVAL,
        };
        Ok((session, orphans))
    }

    /// Copies the unsaved document `id` if it changed. `draft` is only called
    /// when a copy is due. Returns how long to wait for the next copy, or
    /// `None` when this revision is already stored.
    pub fn keep(
        &mut self,
        id: u64,
        revision: u64,
        draft: impl FnOnce() -> Draft,
    ) -> Option<Duration> {
        if let Some((stored, at)) = self.written.get(&id) {
            if *stored == revision {
                return None;
            }
            let wait = self.interval.saturating_sub(at.elapsed());
            if !wait.is_zero() {
                return Some(wait);
            }
        }
        self.written.insert(id, (revision, Instant::now()));
        self.send(Job::Write(self.file(id), Box::new(draft())));
        None
    }

    /// Removes the copies of all documents that are not in `unsaved`.
    pub fn retain(&mut self, unsaved: &[u64]) {
        let obsolete: Vec<u64> = self
            .written
            .keys()
            .copied()
            .filter(|id| !unsaved.contains(id))
            .collect();
        for id in obsolete {
            self.written.remove(&id);
            self.send(Job::Remove(self.file(id)));
        }
    }

    /// From now on [`Recovery::keep`] does not wait. Called before the exit.
    pub fn write_immediately(&mut self) {
        self.interval = Duration::ZERO;
    }

    /// Deletes the drafts of a crashed session once all pending copies are
    /// written. If a copy failed, they are kept and offered again.
    pub fn remove_orphan(&self, orphan: Orphan) {
        self.send(Job::RemoveOrphan(orphan));
    }

    fn file(&self, id: u64) -> PathBuf {
        self.dir.join(format!("{id}.json"))
    }

    fn send(&self, job: Job) {
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(job);
        }
    }
}

#[cfg(test)]
impl Recovery {
    /// Ends the session the way a crash does: the lock is released and nothing
    /// is cleaned up.
    pub fn crash(mut self) {
        self.jobs = None;
        self.worker.take().unwrap().join().unwrap();
        self.lock = None;
        std::mem::forget(self);
    }
}

impl Drop for Recovery {
    /// Finishes pending work. The folder is deleted unless it still holds an
    /// unsaved document.
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        self.lock = None;
        if self.written.is_empty() {
            remove_dir(&self.dir);
        }
    }
}

fn run_jobs(jobs: &Receiver<Job>) {
    let mut failed = false;
    for job in jobs {
        let result = match job {
            Job::Write(file, draft) => {
                let result = files::write_private(&file, encode(&draft).as_bytes());
                failed |= result.is_err();
                result
            }
            Job::Remove(file) => std::fs::remove_file(file),
            Job::RemoveOrphan(orphan) => {
                if !failed {
                    orphan.remove();
                }
                Ok(())
            }
        };
        if let Err(error) = result {
            log::warn!("recovery copy: {error}");
        }
    }
}

fn collect_orphans(root: &Path) -> Vec<Orphan> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    dirs.sort();
    let mut orphans = Vec::new();
    for dir in dirs {
        let Ok(lock) = File::options().write(true).open(dir.join("lock")) else {
            continue;
        };
        if lock.try_lock().is_err() {
            continue; // still running
        }
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
            .collect();
        files.sort();
        let drafts: Vec<Draft> = files
            .iter()
            .filter_map(|file| decode(&std::fs::read(file).ok()?))
            .collect();
        let orphan = Orphan { dir, lock, drafts };
        if files.is_empty() {
            orphan.remove();
        } else if !orphan.drafts.is_empty() {
            orphans.push(orphan);
        }
    }
    orphans
}

/// Deletes a session folder: only the files this module creates.
fn remove_dir(dir: &Path) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let _ = std::fs::remove_file(entry.path());
    }
    if let Err(error) = std::fs::remove_dir(dir) {
        log::warn!("cannot remove {}: {error}", dir.display());
    }
}

fn encode(draft: &Draft) -> String {
    let disk = draft.disk.map(|disk| {
        let modified = disk
            .stamp
            .modified
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok());
        json!({
            "seconds": modified.map(|time| time.as_secs()),
            "nanos": modified.map(|time| time.subsec_nanos()),
            "len": disk.stamp.len,
            "hash": disk.hash,
        })
    });
    json!({
        "path": draft.path.as_deref().and_then(Path::to_str),
        "encoding": draft.encoding.id(),
        "disk": disk,
        "text": draft.text,
    })
    .to_string()
}

fn decode(bytes: &[u8]) -> Option<Draft> {
    let value: Value = serde_json::from_slice(bytes).ok()?;
    let disk = &value["disk"];
    let modified = disk["seconds"]
        .as_u64()
        .zip(disk["nanos"].as_u64())
        .and_then(|(seconds, nanos)| {
            UNIX_EPOCH.checked_add(Duration::new(seconds, u32::try_from(nanos).ok()?))
        });
    Some(Draft {
        path: value["path"].as_str().map(PathBuf::from),
        text: value["text"].as_str()?.to_owned(),
        encoding: value["encoding"]
            .as_str()
            .and_then(TextEncoding::from_id)
            .unwrap_or_default(),
        disk: disk["len"]
            .as_u64()
            .zip(disk["hash"].as_u64())
            .map(|(len, hash)| DiskState {
                stamp: DiskStamp { modified, len },
                hash,
            }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(text: &str) -> Draft {
        Draft {
            path: Some(PathBuf::from("/notes/a \"b\".md")),
            text: text.into(),
            encoding: TextEncoding::Utf16Le,
            disk: Some(DiskState {
                stamp: DiskStamp {
                    modified: Some(UNIX_EPOCH + Duration::new(1_700_000_000, 123)),
                    len: 42,
                },
                hash: u64::MAX,
            }),
        }
    }

    #[test]
    fn drafts_are_offered_after_a_crash_until_removed() {
        let root = files::test_dir("recovery-crash");
        let (mut session, orphans) = Recovery::start(&root).unwrap();
        assert!(orphans.is_empty());
        assert_eq!(session.keep(1, 1, || draft("ünsaved\n")), None);
        session.crash();

        let (second, orphans) = Recovery::start(&root).unwrap();
        assert_eq!(orphans.len(), 1);
        assert_eq!(orphans[0].drafts, vec![draft("ünsaved\n")]);
        // A third window must not offer the same drafts at the same time.
        let (third, none) = Recovery::start(&root).unwrap();
        assert!(none.is_empty());
        for orphan in orphans {
            orphan.remove();
        }
        drop((second, third));
        assert!(Recovery::start(&root).unwrap().1.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn saved_documents_and_regular_exits_leave_nothing_behind() {
        let root = files::test_dir("recovery-clean");
        let (mut session, _) = Recovery::start(&root).unwrap();
        let dir = session.dir.clone();
        session.keep(1, 1, || draft("x"));
        session.retain(&[]);
        drop(session);
        assert!(!dir.exists());
        assert!(Recovery::start(&root).unwrap().1.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn copies_are_throttled_per_document() {
        let root = files::test_dir("recovery-throttle");
        let (mut session, _) = Recovery::start(&root).unwrap();
        assert_eq!(session.keep(1, 1, || draft("a")), None);
        assert_eq!(session.keep(1, 1, || unreachable!()), None);
        assert!(session.keep(1, 2, || unreachable!()).is_some());
        assert_eq!(session.keep(2, 1, || draft("b")), None);
        session.retain(&[]);
        drop(session);
        let _ = std::fs::remove_dir_all(&root);
    }
}
