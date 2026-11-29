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
    match std::process::Command::new(program)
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
