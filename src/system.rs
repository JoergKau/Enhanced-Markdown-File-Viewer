//! Opening local files with the operating system's default application.
//!
//! Used for two things:
//!
//! * a clicked local link that is not a Markdown document (`[spec](spec.pdf)`),
//! * the temporary PDF produced by **Print**, which is handed to the desktop
//!   PDF viewer so the user can print it from there.
//!
//! macOS and Linux shell out to `open` and `xdg-open`; Windows calls
//! `ShellExecuteW` directly. The API call takes the path as a single UTF-16
//! string, so spaces, `&` and non-ASCII characters need no shell quoting — an
//! important difference from spawning `cmd /C start`.
//!
//! The function only *starts* the handler and returns immediately, so the UI
//! thread never waits for the external viewer.

use std::path::Path;
use std::process::Command;

/// A command for a console program (`curl`, `weasyprint`).
///
/// Windows opens a console window for such a program when a GUI app starts it,
/// unless `CREATE_NO_WINDOW` is set.
pub fn console_command(program: &Path) -> Command {
    #[cfg_attr(not(target_os = "windows"), allow(unused_mut))]
    let mut command = Command::new(program);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// File types that only show content. Everything else a link points to may run
/// code (`.exe`, `.bat`, `.command`, `.desktop`, macro documents, …) and is
/// opened only after the user has confirmed it.
const PASSIVE_EXTENSIONS: &[&str] = &[
    "pdf", "txt", "log", "csv", "tsv", "json", "xml", "yaml", "yml", "toml", "png", "jpg", "jpeg",
    "gif", "webp", "bmp", "tif", "tiff", "avif", "heic", "ico", "mp3", "m4a", "wav", "flac", "ogg",
    "mp4", "m4v", "mov", "mkv", "webm", "avi", "docx", "xlsx", "pptx", "odt", "ods", "odp", "rtf",
    "epub",
];

/// True if opening `path` cannot start a program.
pub fn is_passive(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            PASSIVE_EXTENSIONS
                .iter()
                .any(|known| ext.eq_ignore_ascii_case(known))
        })
}

/// Opens `path` with the default application for its file type.
///
/// Returns an error message suitable for the status bar when the handler
/// cannot be started; the handler itself may still fail afterwards.
#[cfg(not(target_os = "windows"))]
pub fn open_path(path: &Path) -> Result<(), String> {
    // `open` is the macOS launcher; every freedesktop Linux ships `xdg-open`.
    let program = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    match Command::new(program)
        .arg(path)
        .current_dir(path.parent().unwrap_or(Path::new("/")))
        .spawn()
    {
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(if cfg!(target_os = "macos") {
            "the `open` command is not available".to_string()
        } else {
            "xdg-open not found — install the xdg-utils package".to_string()
        }),
        Err(e) => Err(format!("could not open {}: {e}", path.display())),
    }
}

/// Opens `path` with the default application for its file type (Windows).
///
/// `ShellExecuteW` returns a value greater than 32 on success; smaller values
/// are `SE_ERR_*` codes (for example `SE_ERR_NOASSOC` = 31).
#[cfg(target_os = "windows")]
pub fn open_path(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt as _;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOW;

    // `ShellExecuteW` expects NUL-terminated wide strings.
    let mut file: Vec<u16> = path.as_os_str().encode_wide().collect();
    if file.contains(&0) {
        return Err("the file path contains a NUL character".to_string());
    }
    file.push(0);
    let operation: Vec<u16> = "open\0".encode_utf16().collect();

    // SAFETY: both buffers are NUL-terminated and outlive the call; a null
    // owner window and the default working directory are valid arguments.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            operation.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOW,
        )
    };
    let code = result as isize;
    if code > 32 {
        Ok(())
    } else {
        Err(format!(
            "could not open {} (ShellExecute error {code})",
            path.display()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_and_unknown_types_need_confirmation() {
        for name in ["a.pdf", "a.PNG", "dir/b.docx"] {
            assert!(is_passive(Path::new(name)), "{name}");
        }
        for name in [
            "a.exe",
            "a.pdf.exe",
            "a.bat",
            "a.command",
            "a.desktop",
            "a.docm",
            "a.lnk",
            "run",
            "a.",
        ] {
            assert!(!is_passive(Path::new(name)), "{name}");
        }
    }

    /// `New-Item -Force` empties an existing registry key, also the values
    /// other programs stored in it. Only the guarded helper may use it.
    #[test]
    fn the_windows_installer_never_recreates_registry_keys() {
        let script = include_str!("../install_windows.ps1");
        let unguarded = script
            .lines()
            .filter(|line| line.contains("New-Item ") && !line.contains("-ItemType Directory"))
            .filter(|line| !line.trim_start().starts_with('#'))
            .count();
        assert_eq!(unguarded, 1);
        assert!(script.contains("if (-not (Test-Path -LiteralPath $Path)) {"));
    }
}
