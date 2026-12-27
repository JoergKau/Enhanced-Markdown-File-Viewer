//! PDF export — mandatory WeasyPrint pipeline (ported from the reference implementation).
//!
//! [`export_pdf`] renders the raw Markdown source into a complete,
//! print-ready HTML file ([`crate::html_export`]), writes it to a temporary
//! file and invokes the external `weasyprint` CLI. This gains real typography
//! for free: `@page` pagination with running footers, `break-inside: avoid`,
//! clickable link annotations, selectable text and system-font Unicode
//! fallback.
//!
//! WeasyPrint is the *only* supported export path: there is deliberately no
//! fallback writer, so a missing or failing `weasyprint` binary is reported
//! to the user as an error instead of producing a low-quality (or invalid)
//! PDF. Keeping a single export path means there is exactly one renderer to
//! keep in sync with the preview.
//!
//! # Pipeline
//!
//! ```text
//! raw Markdown
//!   └─ html_export::print_html_for()  → sanitized print HTML
//!        └─ temp HTML file
//!             └─ weasyprint CLI      → temp PDF beside the target
//!                  └─ rename          → PDF at the target path
//! ```
//!
//! # Extending
//!
//! * Styling/layout: edit the template and CSS in `html_export.rs`
//!   (`prepare_print_html`, `MARKDOWN_BODY_CSS`, `PRINT_CSS`).
//! * WeasyPrint lookup: `PATH` is always searched first; add a fixed
//!   location to [`weasyprint_fallbacks`].

use crate::html_export;
use std::io;
use std::path::{Path, PathBuf};

/// Executable names searched on `PATH` (Windows CLI launchers end in `.exe`).
#[cfg(target_os = "windows")]
const WEASYPRINT_NAMES: [&str; 1] = ["weasyprint.exe"];
#[cfg(not(target_os = "windows"))]
const WEASYPRINT_NAMES: [&str; 1] = ["weasyprint"];

/// Error text when no WeasyPrint executable is found.
#[cfg(target_os = "macos")]
const MISSING_WEASYPRINT: &str = "WeasyPrint not found (checked PATH, /opt/homebrew/bin, /usr/local/bin, /usr/bin). \
     Please install it, e.g. `brew install weasyprint`.";

/// Error text when no WeasyPrint executable is found.
#[cfg(target_os = "linux")]
const MISSING_WEASYPRINT: &str = "WeasyPrint not found (checked PATH, /usr/local/bin, /usr/bin). \
     Please install it, e.g. `sudo apt install weasyprint`.";

/// Error text when no WeasyPrint executable is found.
#[cfg(target_os = "windows")]
const MISSING_WEASYPRINT: &str = "WeasyPrint not found (checked PATH, the Python Scripts folders \
     and %LOCALAPPDATA%\\Programs\\weasyprint). Please install the Windows executable from \
     weasyprint.org, or run `pip install weasyprint`.";

/// Fixed locations probed when `weasyprint` is not on `PATH`.
///
/// GUI apps inherited from Finder/a `.desktop` launcher often have a reduced
/// `PATH`; Windows additionally keeps `pip`, `pipx` and stand-alone installs in
/// per-user folders that are not always exported to the GUI environment.
fn weasyprint_fallbacks() -> Vec<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        [
            "/opt/homebrew/bin/weasyprint", // Apple Silicon Homebrew
            "/usr/local/bin/weasyprint",    // Intel Homebrew / manual install
            "/usr/bin/weasyprint",          // system install
        ]
        .into_iter()
        .map(PathBuf::from)
        .collect()
    }
    #[cfg(target_os = "linux")]
    {
        [
            "/usr/local/bin/weasyprint", // pipx / pip (root) install
            "/usr/bin/weasyprint",       // apt install (python3-weasyprint)
        ]
        .into_iter()
        .map(PathBuf::from)
        .collect()
    }
    #[cfg(target_os = "windows")]
    {
        let mut paths = Vec::new();
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let local = PathBuf::from(local);
            // Stand-alone executable from weasyprint.org, pipx and winget.
            paths.push(
                local
                    .join("Programs")
                    .join("weasyprint")
                    .join("weasyprint.exe"),
            );
            paths.push(
                local
                    .join("Microsoft")
                    .join("WinGet")
                    .join("Links")
                    .join("weasyprint.exe"),
            );
            paths.extend(python_script_dirs(&local.join("Programs").join("Python")));
            // The new Python Install Manager also installs per-user here.
            paths.extend(python_script_dirs(&local.join("Python")));
            // Microsoft Store Python (older 3.7-3.12 packaging).
            paths.extend(store_python_script_dirs(&local.join("Packages")));
        }
        if let Some(roaming) = std::env::var_os("APPDATA") {
            paths.extend(python_script_dirs(&PathBuf::from(roaming).join("Python")));
        }
        if let Some(home) = std::env::var_os("USERPROFILE") {
            paths.push(
                PathBuf::from(home)
                    .join(".local")
                    .join("bin")
                    .join("weasyprint.exe"),
            );
        }
        if let Some(program_files) = std::env::var_os("ProgramFiles") {
            paths.push(
                PathBuf::from(program_files)
                    .join("WeasyPrint")
                    .join("weasyprint.exe"),
            );
        }
        paths
    }
}

/// `Scripts\weasyprint.exe` of every Python installation under `root`
/// (`%LOCALAPPDATA%\Programs\Python\Python3xx`, `%LOCALAPPDATA%\Python\Python3xx`,
/// `%APPDATA%\Python\Python3xx`).
#[cfg(target_os = "windows")]
fn python_script_dirs(root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .map(|path| path.join("Scripts").join("weasyprint.exe"))
        .collect()
}

/// `Scripts\weasyprint.exe` of Microsoft Store Python installations.
///
/// Store packages keep their user files below
/// `%LOCALAPPDATA%\Packages\PythonSoftwareFoundation.Python.<version>_<hash>\LocalCache\local-packages\Python3xx\Scripts`.
#[cfg(target_os = "windows")]
fn store_python_script_dirs(packages: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(packages) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .to_ascii_lowercase()
                .starts_with("pythonsoftwarefoundation.python")
        })
        .flat_map(|entry| {
            let local_packages = entry.path().join("LocalCache").join("local-packages");
            python_script_dirs(&local_packages)
        })
        .collect()
}

/// Footer label used for a source without a usable file name.
const DEFAULT_LABEL: &str = "document";

/// Exports the raw Markdown source `markdown` as PDF to `path`.
///
/// WeasyPrint is mandatory: on failure an `io::Error` is returned (shown in
/// the status bar), and an existing file at `path` is left untouched — there
/// is no fallback writer.
///
/// `.pdf` is appended to the file name unless it already ends in `.pdf` (any
/// case). `base_dir` is the folder of the Markdown source (for relative image
/// paths), `source_path` supplies the file name used in the running footer
/// and defaults to [`DEFAULT_LABEL`] when absent. `source_path` is usually
/// `App::path`.
pub fn export_pdf(
    markdown: &str,
    base_dir: Option<&Path>,
    source_path: Option<&Path>,
    path: &Path,
) -> io::Result<PathBuf> {
    let p = pdf_output_path(path);
    let label = footer_label(source_path);
    weasyprint_export(markdown, base_dir, label, &p)?;
    Ok(p)
}

/// Appends `.pdf` to the file name unless it already ends in one (any case).
/// Existing extensions are kept: `Q3.final` becomes `Q3.final.pdf`.
fn pdf_output_path(path: &Path) -> PathBuf {
    if path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
    {
        return path.to_path_buf();
    }
    let mut name = path.as_os_str().to_owned();
    name.push(".pdf");
    PathBuf::from(name)
}

/// File name shown in the running footer (source stem or [`DEFAULT_LABEL`]).
fn footer_label(source_path: Option<&Path>) -> &str {
    source_path
        .and_then(|s| s.file_stem().and_then(|s| s.to_str()))
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(DEFAULT_LABEL)
}

/// Markdown → HTML → WeasyPrint CLI, with every failure logged and returned
/// as an error carrying the cause (WeasyPrint's stderr when it ran).
fn weasyprint_export(
    markdown: &str,
    base_dir: Option<&Path>,
    label: &str,
    out: &Path,
) -> io::Result<()> {
    let result = match weasyprint_path() {
        Some(program) => render_pdf_with(&program, markdown, base_dir, label, out),
        None => Err(MISSING_WEASYPRINT.to_string()),
    };
    result.map_err(|msg| {
        log::error!("[pdf_export] WeasyPrint export failed: {msg}");
        io::Error::other(msg)
    })
}

/// Renders the print HTML, runs `program` on it and moves the result to `out`.
///
/// The PDF is written beside `out` and only renamed over it on success, so a
/// failed run never truncates an existing file. Temporary files are removed
/// in every case.
fn render_pdf_with(
    program: &Path,
    markdown: &str,
    base_dir: Option<&Path>,
    label: &str,
    out: &Path,
) -> Result<(), String> {
    log::info!(
        "[pdf_export] Exporting to {} via {}",
        out.display(),
        program.display()
    );
    let html = html_export::print_html_for(markdown, base_dir, label);
    let tmp_html = temp_html_path(out);
    std::fs::write(&tmp_html, html)
        .map_err(|e| format!("cannot write temporary HTML to {}: {e}", tmp_html.display()))?;
    let tmp_pdf = temp_pdf_path(out);
    let result = run_weasyprint(program, &tmp_html, &tmp_pdf).and_then(|()| {
        std::fs::rename(&tmp_pdf, out).map_err(|e| format!("cannot write {}: {e}", out.display()))
    });
    let _ = std::fs::remove_file(&tmp_html);
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp_pdf);
    }
    result
}

/// Returns the WeasyPrint executable that PDF export will use, if present.
///
/// `PATH` is searched first, then [`weasyprint_fallbacks`]. This is a cheap
/// file-system check (no process is spawned), used by the startup onboarding
/// dialog and before opening the export dialog.
pub fn weasyprint_path() -> Option<PathBuf> {
    let on_path = std::env::var_os("PATH").and_then(|path| {
        std::env::split_paths(&path).find_map(|dir| {
            WEASYPRINT_NAMES
                .iter()
                .map(|name| dir.join(name))
                .find(|candidate| candidate.is_file())
        })
    });
    on_path.or_else(|| weasyprint_fallbacks().into_iter().find(|p| p.is_file()))
}

/// Runs `program html pdf`. A spawn failure names the program; a non-zero
/// exit returns WeasyPrint's stderr.
fn run_weasyprint(program: &Path, html: &Path, pdf: &Path) -> Result<(), String> {
    let output = crate::system::console_command(program)
        // Without this, WeasyPrint ignores `<img width="…">`, and formulas and
        // diagrams come out at their full pixel size.
        .arg("--presentational-hints")
        .arg(html)
        .arg(pdf)
        .output()
        .map_err(|e| format!("{}: {e}", program.display()))?;
    if output.status.success() {
        return Ok(());
    }
    Err(format!(
        "{} exited with {}: {}",
        program.display(),
        output.status,
        String::from_utf8_lossy(&output.stderr).trim()
    ))
}

/// Unique temporary HTML file in the system temp directory:
/// `mdviewer-print-<slug>-<pid>-<ms>.html`. Reuses nothing, so concurrent
/// exports in different windows cannot collide.
fn temp_html_path(out: &Path) -> PathBuf {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let stem = out
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("document");
    let slug: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == ' ' {
                c
            } else {
                '-'
            }
        })
        .collect();
    std::env::temp_dir().join(format!(
        "mdviewer-print-{slug}-{}-{ts}.html",
        std::process::id()
    ))
}

/// Hidden temporary PDF next to `out`, so the final rename stays on one
/// volume: `.<name>.<pid>.partial.pdf`.
fn temp_pdf_path(out: &Path) -> PathBuf {
    let name = out
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("document.pdf");
    out.with_file_name(format!(".{name}.{}.partial.pdf", std::process::id()))
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pdf_extension_is_added() {
        assert_eq!(
            pdf_output_path(Path::new("/tmp/report"))
                .file_name()
                .unwrap(),
            "report.pdf"
        );
        assert_eq!(
            pdf_output_path(Path::new("/tmp/report.PDF"))
                .file_name()
                .unwrap(),
            "report.PDF"
        );
        assert_eq!(
            pdf_output_path(Path::new("/tmp/report.pdf"))
                .file_name()
                .unwrap(),
            "report.pdf"
        );
    }

    /// The existing extension is kept and `.pdf` is appended after it.
    #[test]
    fn pdf_extension_is_appended_after_existing_extension() {
        assert_eq!(
            pdf_output_path(Path::new("/tmp/Q3.final")),
            Path::new("/tmp/Q3.final.pdf")
        );
    }

    #[test]
    fn footer_label_from_source_path() {
        assert_eq!(
            footer_label(Some(Path::new("docs/My Notes.md"))),
            "My Notes"
        );
        assert_eq!(footer_label(None), DEFAULT_LABEL);
        assert_eq!(footer_label(Some(Path::new("/tmp/.md"))), ".md");
    }

    /// True when WeasyPrint is installed and runs.
    fn weasyprint_available() -> bool {
        weasyprint_path().is_some_and(|program| {
            std::process::Command::new(program)
                .arg("--version")
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
        })
    }

    #[test]
    fn missing_program_is_an_error() {
        let dir = unique_test_dir("notfound");
        let (html, pdf) = (dir.join("in.html"), dir.join("out.pdf"));
        std::fs::write(&html, "<p>x</p>").unwrap();
        let err =
            run_weasyprint(Path::new("/nonexistent/weasyprint-xyz"), &html, &pdf).unwrap_err();
        assert!(
            err.contains("/nonexistent/weasyprint-xyz"),
            "unexpected error message: {err}"
        );
    }

    #[test]
    fn failing_weasyprint_reports_stderr() {
        let dir = unique_test_dir("failing");
        let (html, pdf) = (dir.join("in.html"), dir.join("out.pdf"));
        std::fs::write(&html, "<p>x</p>").unwrap();
        let err = run_weasyprint(&failing_program(), &html, &pdf).unwrap_err();
        assert!(
            err.contains("exited with"),
            "unexpected error message: {err}"
        );
    }

    /// A non-zero exit leaves the existing PDF untouched and no temporary file
    /// behind.
    #[test]
    fn failed_export_keeps_existing_pdf() {
        let dir = unique_test_dir("keep");
        let out = dir.join("out.pdf");
        std::fs::write(&out, b"old").unwrap();
        let err = render_pdf_with(&failing_program(), "# x", None, "x", &out).unwrap_err();
        assert!(
            err.contains("exited with"),
            "unexpected error message: {err}"
        );
        assert_eq!(std::fs::read(&out).unwrap(), b"old");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    }

    /// Program that exits non-zero without writing a PDF.
    ///
    /// `/usr/bin/false` exists on all Unixes; Windows has no such helper, so
    /// `find.exe` is used: its first two arguments (the HTML and PDF paths)
    /// cannot match and it exits with an error.
    fn failing_program() -> PathBuf {
        #[cfg(unix)]
        {
            PathBuf::from("/usr/bin/false")
        }
        #[cfg(windows)]
        {
            let root = std::env::var_os("SystemRoot")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
            root.join("System32").join("find.exe")
        }
    }

    /// The real export path on a machine with WeasyPrint installed must
    /// produce an actual PDF (skipped otherwise).
    #[test]
    fn weasyprint_export_writes_valid_pdf() {
        if !weasyprint_available() {
            eprintln!("skipping: WeasyPrint not installed");
            return;
        }
        let dir = unique_test_dir("e2e");
        let source = dir.join("source.md");
        let markdown = "# Export Test\n\nSome **content** and a [link](https://example.org).\n";
        std::fs::write(&source, markdown).unwrap();
        let written = export_pdf(markdown, Some(&dir), Some(&source), &dir.join("out")).unwrap();
        let bytes = std::fs::read(&written).unwrap();
        assert!(bytes.starts_with(b"%PDF-"), "not a valid PDF");
        assert!(bytes.len() > 1_000, "PDF suspiciously small");
    }

    fn unique_test_dir(tag: &str) -> PathBuf {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "mdviewer-export-test-{tag}-{}-{ts}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
}
