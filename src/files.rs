//! Safe file writes, change detection and the app's own data folders.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Modification time and size of a file: enough to notice that another
/// program has written it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiskStamp {
    pub modified: Option<SystemTime>,
    pub len: u64,
}

impl DiskStamp {
    /// The current stamp of `path`, or `None` if it cannot be read.
    pub fn of(path: &Path) -> Option<Self> {
        let meta = fs::metadata(path).ok()?;
        Some(Self {
            modified: meta.modified().ok(),
            len: meta.len(),
        })
    }
}

/// Saves a user document without ever leaving a half-written file behind.
///
/// The bytes go to a hidden sibling first, which then replaces the target. The
/// sibling starts as a copy of the target, so permissions and (on macOS)
/// Finder tags survive. Files that cannot be replaced this way (hard links,
/// files of another user, read-only folders, a target locked by another program) are written in place.
pub fn save_document(path: &Path, bytes: &[u8]) -> io::Result<()> {
    // Follow symlinks: the link must stay a link.
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if has_hard_links(&target) {
        return write_in_place(&target, bytes);
    }
    let temp = sibling(&target);
    let staged = stage(&target, &temp, bytes);
    let replaced = staged.and_then(|()| fs::rename(&temp, &target));
    let Err(error) = replaced else {
        return Ok(());
    };
    let _ = fs::remove_file(&temp);
    // Writing in place truncates the original first, so never do that when
    // the disk is full.
    if matches!(
        error.kind(),
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded
    ) {
        return Err(error);
    }
    log::info!("atomic save not possible ({error}); writing in place");
    write_in_place(&target, bytes)
}

/// Writes one of the app's own files (settings, recovery drafts) atomically.
/// On Unix only the current user can read it.
pub fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let temp = sibling(path);
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let result = options
        .open(&temp)
        .and_then(|mut file| file.write_all(bytes))
        .and_then(|()| fs::rename(&temp, path));
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

/// Creates `dir`, readable only by the current user on Unix.
pub fn create_private_dir(dir: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        builder.mode(0o700);
    }
    builder.create(dir)
}

/// Folder of the settings file.
pub fn config_dir() -> Option<PathBuf> {
    data_dir("XDG_CONFIG_HOME", ".config")
}

/// Folder of the recovery drafts.
pub fn state_dir() -> Option<PathBuf> {
    data_dir("XDG_STATE_HOME", ".local/state")
}

/// Per-user app folder. macOS and Windows have a single one; Linux uses the
/// XDG folder named by `variable`, or `fallback` below the home folder.
#[cfg_attr(not(target_os = "linux"), allow(unused_variables))]
fn data_dir(variable: &str, fallback: &str) -> Option<PathBuf> {
    let absolute = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    #[cfg(target_os = "macos")]
    {
        Some(absolute("HOME")?.join("Library/Application Support/MD-Viewer"))
    }
    #[cfg(target_os = "windows")]
    {
        Some(absolute("APPDATA")?.join("md-viewer"))
    }
    #[cfg(target_os = "linux")]
    {
        let base = absolute(variable).or_else(|| Some(absolute("HOME")?.join(fallback)))?;
        Some(base.join("md-viewer"))
    }
}

fn stage(target: &Path, temp: &Path, bytes: &[u8]) -> io::Result<()> {
    if target.exists() {
        fs::copy(target, temp)?;
        if !same_owner(target, temp)? {
            return Err(io::Error::other(
                "replacing the file would change its owner",
            ));
        }
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(temp)?;
    file.write_all(bytes)?;
    // On disk before the rename, or a power cut could leave an empty file.
    file.sync_all()
}

fn write_in_place(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// Hidden temporary name next to `path`, so the rename stays on one volume.
fn sibling(path: &Path) -> PathBuf {
    let mut name = std::ffi::OsString::from(".");
    name.push(path.file_name().unwrap_or_default());
    name.push(format!(".{}.tmp", std::process::id()));
    path.with_file_name(name)
}

#[cfg(unix)]
fn has_hard_links(path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    fs::metadata(path).is_ok_and(|meta| meta.nlink() > 1)
}

#[cfg(not(unix))]
fn has_hard_links(_path: &Path) -> bool {
    false
}

#[cfg(unix)]
fn same_owner(a: &Path, b: &Path) -> io::Result<bool> {
    use std::os::unix::fs::MetadataExt as _;
    let (a, b) = (fs::metadata(a)?, fs::metadata(b)?);
    Ok(a.uid() == b.uid() && a.gid() == b.gid())
}

#[cfg(not(unix))]
fn same_owner(_a: &Path, _b: &Path) -> io::Result<bool> {
    Ok(true)
}

/// Empty scratch folder for a test, unique per call.
#[cfg(test)]
pub fn test_dir(tag: &str) -> PathBuf {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "mdviewer-test-{tag}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_replaces_the_content_and_leaves_no_temporary_file() {
        let dir = test_dir("save");
        let path = dir.join("note.md");
        save_document(&path, b"one").unwrap();
        save_document(&path, b"two").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"two");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn saving_keeps_permissions_symlinks_and_hard_links() {
        use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
        let dir = test_dir("links");
        let real = dir.join("real.md");
        fs::write(&real, "old").unwrap();
        fs::set_permissions(&real, fs::Permissions::from_mode(0o640)).unwrap();
        let link = dir.join("link.md");
        std::os::unix::fs::symlink(&real, &link).unwrap();

        save_document(&link, b"new").unwrap();
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(fs::read(&real).unwrap(), b"new");
        assert_eq!(
            fs::metadata(&real).unwrap().permissions().mode() & 0o777,
            0o640
        );

        let hard = dir.join("hard.md");
        fs::hard_link(&real, &hard).unwrap();
        save_document(&real, b"both").unwrap();
        assert_eq!(fs::read(&hard).unwrap(), b"both");
        assert_eq!(fs::metadata(&real).unwrap().nlink(), 2);
        let _ = fs::remove_dir_all(&dir);
    }

    /// A read-only file must report an error instead of being replaced.
    #[cfg(unix)]
    #[test]
    fn read_only_files_are_not_replaced() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = test_dir("readonly");
        let path = dir.join("note.md");
        fs::write(&path, "old").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
        assert!(save_document(&path, b"new").is_err());
        assert_eq!(fs::read(&path).unwrap(), b"old");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        let _ = fs::remove_dir_all(&dir);
    }
}
