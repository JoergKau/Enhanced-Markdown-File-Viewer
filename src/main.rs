#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

//! # MD-Viewer — native Markdown editor & viewer for macOS, Linux and Windows
//!
//! A lean desktop application written in Rust with a live preview and PDF
//! export. The binary itself is self-contained, but PDF export depends on
//! one external tool: the WeasyPrint CLI (`brew install weasyprint` on macOS,
//! `sudo apt install weasyprint` on Ubuntu, the Windows executable from
//! weasyprint.org). It is mandatory, with no fallback writer.
//!
//! ## Architecture at a glance
//!
//! ```text
//!  ┌────────────┐   text    ┌────────────┐   Document   ┌───────────────────────┐
//!  │  ui::App   │ ────────► │ parser.rs  │ ───────────► │ ui.rs (preview)       │
//!  │ (editor)   │           │ pulldown-  │              └───────────────────────┘
//!  └────────────┘ ◄──────── │ cmark      │ ◄───────────
//!         ▲        doc      └────────────┘   re-parsed     ┌─► export.rs (PDF:
//!                               on every change           │   raw Markdown →
//!                                                         │   html_export.rs →
//!                                                         │   WeasyPrint CLI)
//! ```
//!
//! * [`parser`] translates Markdown (CommonMark + GFM) into a dedicated,
//!   UI-independent document model ([`parser::Document`]).
//! * [`ui`] draws the editor, preview, tab strip, toolbar and status bar with
//!   egui. It also owns the per-platform look (SF Pro/SF Mono on macOS,
//!   Ubuntu Sans/Ubuntu Sans Mono on Linux).
//! * [`html_export`] writes the document model as print-ready HTML (sanitizer,
//!   print template with `.markdown-body` CSS, typeset math and Mermaid
//!   images).
//! * [`export`] invokes the `weasyprint` CLI on that HTML and writes the PDF
//!   only on success; a missing or failing WeasyPrint is reported as an error.
//! * [`encoding`] decodes UTF-8/UTF-16/legacy files before parsing.
//! * [`diagram`] draws Mermaid diagrams on worker threads with a time limit.
//! * [`files`] saves documents atomically and knows the app's own folders.
//! * [`settings`] remembers theme, zoom, window size and recent files.
//! * [`recovery`] backs up unsaved documents and finds them after a crash.
//! * [`watcher`] notices files changed by other programs.
//! * [`links`] holds the URL helpers shared by preview and PDF.
//! * [`system`] opens local files and the print-preview PDF with the desktop's
//!   default handler (`open`, `xdg-open` or `ShellExecuteW`).
//! * `macos_open` integrates the Finder "Open With" Apple Events (macOS).
//! * `macos_about` adds the project credits to the standard About panel
//!   (macOS).
//! * `macos_print` shows the native print dialog for a generated PDF
//!   (macOS).
//!
//! ## Data flow
//!
//! 1. The user types into `App::text` (a `String`) for the active tab.
//! 2. On every change, `App::reparse()` calls [`parser::parse`] and replaces
//!    `App::doc`.
//! 3. The preview renders `App::doc`; the PDF export parses `App::text` with
//!    the same parser (see [`html_export`]), so both show the same document. Inactive tabs
//!    are kept as snapshots in `App::tabs`.
//!
//! ## Rendering stack
//!
//! `eframe` opens a `winit` window and paints through `egui` using the **wgpu**
//! backend, which uses Metal on macOS, Vulkan on Linux and DX12 on Windows
//! (the Windows backend can be overridden with `WGPU_BACKEND=vulkan` or `gl`).
//! [`main`] requests the high-performance GPU preference (the discrete/
//! performance GPU or performance core cluster on Apple Silicon).
//!
//! ## Extending
//!
//! * New Markdown block/inline type: see the docs on [`parser::Block`] and
//!   [`parser::Inline`] — there are exactly three integration points (parser,
//!   preview, print HTML).
//! * New UI element: `App::toolbar` / `App::tab_bar` / `App::status_bar` in
//!   `ui.rs`.
//! * New keyboard shortcut: `App::handle_shortcuts` in `ui.rs`.
//! * New export format: add another function next to `export_pdf` in
//!   `export.rs`, based on the raw Markdown source.
//! * New platform integration: add a module in `macos_*.rs` style, gate it
//!   with `#[cfg(target_os = ...)]` and keep the UI call sites cfg-gated too.

mod diagram;
mod encoding;
mod export;
mod files;
mod html_export;
mod links;
#[cfg(target_os = "macos")]
mod macos_about;
#[cfg(target_os = "macos")]
mod macos_open;
#[cfg(target_os = "macos")]
mod macos_print;
mod parser;
mod recovery;
mod settings;
mod svg;
mod system;
#[cfg(test)]
mod test_fixtures;
mod ui;
mod watcher;

use eframe::egui;
use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup};

fn main() {
    // Logging only on demand (use RUST_LOG=debug for details).
    // `MD_VIEWER_LOG_FILE=/path/to/log` redirects the log to a file, which is
    // useful when the app is launched by Finder or a desktop file (stderr is
    // not visible then).
    let mut logger =
        env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn"));
    if let Ok(path) = std::env::var("MD_VIEWER_LOG_FILE")
        && let Ok(file) = std::fs::File::create(path)
    {
        logger.target(env_logger::Target::Pipe(Box::new(file)));
    }
    logger.init();

    // Register the macOS open-documents Apple Event handler before the event
    // loop starts, so cold-start "Open With" launches are not lost.
    #[cfg(target_os = "macos")]
    macos_open::install_early();

    // Add the project credits to the standard "About MD-Viewer" panel. The
    // credits block also makes AppKit grow the panel to fit both lines.
    #[cfg(target_os = "macos")]
    macos_about::install();

    // Prefer the discrete/high-performance GPU when one is present
    // (on Apple Silicon: HighPerformance selects the performance cluster).
    let mut wgpu_options = WgpuConfiguration::default();
    if let WgpuSetup::CreateNew(setup) = &mut wgpu_options.wgpu_setup {
        setup.power_preference = eframe::egui_wgpu::wgpu::PowerPreference::HighPerformance;

        // wgpu's default enumerates every compiled backend, i.e. Vulkan *and*
        // DX12 on Windows. On some dual-GPU laptops that combination crashes
        // inside the graphics drivers during adapter enumeration (observed
        // with NVIDIA + AMD, wgpu 30). DX12 is the native Windows backend, so
        // it is used alone by default; `WGPU_BACKEND=vulkan` (or `gl`) still
        // overrides the choice for machines without a usable DX12 driver.
        #[cfg(target_os = "windows")]
        if std::env::var_os("WGPU_BACKEND").is_none() {
            setup.instance_descriptor.backends = eframe::egui_wgpu::wgpu::Backends::DX12;
        }
    }

    // The runtime window icon. On macOS eframe otherwise installs its own
    // default (the egui logo) in the Dock and the minimized-window tile, while
    // Finder/Launchpad use the bundle's AppIcon; supplying the same artwork
    // keeps them identical (and makes `cargo run` look correct). On Linux it
    // is the taskbar/GNOME icon, with the `.desktop` entry supplying the
    // launcher icon separately.
    let app_icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/AppIcon-1024.png"))
        .expect("bundled app icon must be a valid PNG");

    let settings = settings::SettingsStore::load();
    // The upper limit keeps a damaged settings file from requesting a window
    // larger than any texture.
    let [width, height] = settings.current.window.unwrap_or([1280.0, 860.0]);
    let size = [width.clamp(680.0, 8000.0), height.clamp(440.0, 8000.0)];

    let viewport = egui::ViewportBuilder::default()
        .with_title("MD-Viewer")
        .with_icon(app_icon)
        .with_inner_size(size)
        .with_maximized(settings.current.maximized)
        .with_min_inner_size([680.0, 440.0]);
    // On Linux the desktop integration id must match `StartupWMClass` in the
    // .desktop file so GNOME/KDE can associate the running window. It must
    // also match the installed binary name (X11 derives its WM_CLASS from
    // argv[0]).
    #[cfg(target_os = "linux")]
    let viewport = viewport.with_app_id("md-viewer");

    let native_options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        wgpu_options,
        viewport,
        ..Default::default()
    };

    // Optional first argument: open that file at startup.
    // Absolute, so that links, saving and the recent files do not depend on
    // the working directory.
    let initial = std::env::args_os()
        .nth(1)
        .map(|arg| std::path::absolute(&arg).unwrap_or_else(|_| arg.into()));

    eframe::run_native(
        "MD-Viewer",
        native_options,
        // The app state is created lazily on the first frame.
        Box::new(move |cc| Ok(Box::new(ui::App::new(cc, initial, settings)))),
    )
    .expect("eframe: failed to start the GUI");
}
