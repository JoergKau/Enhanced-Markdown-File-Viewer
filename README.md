# MD-Viewer

A native Markdown editor and viewer for **macOS (Apple Silicon)** and
**Linux** — written in Rust with **egui/eframe** (wgpu → Metal/Vulkan),
**winit** and **pulldown-cmark**.

Read the rendered document, switch the whole window into a centered
live-styled Markdown editor, and export the document as a PDF. The editor and
preview are self-contained — no Node, no browser engine, no webview. PDF export
uses the `weasyprint` CLI as its single, mandatory conversion step (no fallback
writer), so it has to be installed once; the app shows an onboarding dialog
with the exact command for the current platform.

![Rust](https://img.shields.io/badge/Rust-2024-000?logo=rust)
![Platform](https://img.shields.io/badge/platform-macOS%20arm64%20%7C%20Linux-lightgrey)
![PDF export](https://img.shields.io/badge/PDF%20export-WeasyPrint-orange)

---

## Highlights

- **Complete Markdown** — CommonMark + GFM, tables, task lists, footnotes,
  callouts, code highlighting and typeset LaTeX math.
- **Obsidian & Pandoc** — wiki-links, `![[…]]` embeds, front matter, fenced
  divs, admonitions and `[TOC]`.
- **Live preview & rich editor** — **Edit** switches the whole window to a
  centered editor that styles headings, emphasis, code, quotes, lists and
  tables live while every byte stays editable. Double-click any preview block
  to open its source line; switching views keeps the section you were reading.
  Find & replace and an outline sidebar keep long documents navigable, and
  switching tabs restores the exact reading position.
- **Print-quality PDF** — A4, running footer, clickable links, images, math and
  Mermaid via WeasyPrint.
- **Native UI per platform** — dark and Paper themes, SF Pro/SF Mono on macOS,
  Ubuntu Sans/Ubuntu Sans Mono on Linux, tabs, drag & drop and native dialogs.
- **Fast & self-contained** — Metal/Vulkan-accelerated rendering, virtualized
  large documents, GPU-texture-capped images and formulas, no browser engine.

See [feature-list.md](feature-list.md) for a concise feature overview and the
technical characteristics.

---

## Installation (release archives)

### macOS

The macOS archive is `md-viewer-<version>-macos.zip` and contains
`MD-Viewer.app`. It runs on Apple Silicon (arm64) Macs with macOS 11 or newer;
Intel Macs are not supported.

1. Download and unzip `md-viewer-<version>-macos.zip`.
2. Drag `MD-Viewer.app` into **Applications**.
3. First launch: the app is not notarized by default, so macOS may block it.
   Right-click the app → **Open** → **Open**, or use
   **System Settings → Privacy & Security → Open Anyway**.
   If macOS reports the app as *damaged*, remove the quarantine flag:
   `xattr -dr com.apple.quarantine /Applications/MD-Viewer.app`.
4. PDF export only: install WeasyPrint once with
   `brew install weasyprint` (requires [Homebrew](https://brew.sh)).
   MD-Viewer shows an onboarding dialog at launch with the same command and a
   **Check again** button. The editor and preview work without WeasyPrint.

Verify the download:

```bash
shasum -a 256 -c md-viewer-<version>-macos.zip.sha256
```

### Linux

The Linux archive is `md-viewer-<version>-linux.tar.gz`. It is a portable,
user-local install (no `sudo` needed).

1. Unpack: `tar -xzf md-viewer-<version>-linux.tar.gz`
2. Run the installer: `./md-viewer-<version>/install.sh` — installs the binary,
   a `.desktop` entry and theme icons into `~/.local`.
3. Log out/in once (or run `update-desktop-database`) so the menu picks up the
   new entry; afterwards *MD-Viewer* appears in the application menu and opens
   `.md` files from the file manager.
4. PDF export only: install WeasyPrint once with
   `sudo apt install weasyprint`.
   MD-Viewer shows an onboarding dialog at launch with the same command and a
   **Check again** button. The editor and preview work without WeasyPrint.

Verify the download:

```bash
sha256sum -c md-viewer-<version>-linux.tar.gz.sha256
```

---

## Requirements

| Requirement | macOS | Linux |
| --- | --- | --- |
| OS | macOS 11 (Big Sur) or newer, Apple Silicon (arm64) | Ubuntu 22.04 or newer (or any Linux with Vulkan/X11/Wayland) |
| Rust | Stable toolchain via [rustup](https://rustup.rs) | Stable toolchain via [rustup](https://rustup.rs) |
| Build tools | Xcode Command Line Tools (`xcode-select --install`) | `sudo apt install build-essential pkg-config` |
| PDF export | WeasyPrint: `brew install weasyprint` | WeasyPrint: `sudo apt install weasyprint` (or `pip install weasyprint`) |
| Printing | Native print dialog (PDFKit, built in) | `xdg-utils` for **Print** (`xdg-open`) |

No extra packages are needed for the editor and preview. All Rust dependencies
are pure-Rust crates fetched by Cargo. Remote images are downloaded with
`curl`, which ships with macOS and every Ubuntu installation.

On Linux, the Vulkan runtime (`mesa-vulkan-drivers`, installed by default on
Ubuntu desktops) serves as the wgpu backend; the window runs on X11 or Wayland,
whichever the session uses. On macOS, wgpu uses Metal.

Verify your toolchain:

```bash
rustc --version
cargo --version
```

---

## Quick Start

```bash
git clone https://github.com/JoergKau/Enhanced-Markdown-File-Viewer.git MD-Viewer
cd MD-Viewer
cargo run --release
```

The first build compiles the full wgpu/egui stack and can take a few minutes.
Subsequent builds are incremental. The same checkout builds on macOS and Linux;
the platform-specific dependencies (Objective-C glue for macOS, X11/Wayland
features for Linux) are selected by Cargo.

For development (faster compile, debug assertions):

```bash
cargo run
```

---

## Startup document

MD-Viewer opens `start-up.md` when it launches. The file is loaded at runtime,
not compiled into the binary. Candidates, in order:

**macOS**

- **App bundle:** `MD-Viewer.app/Contents/Resources/start-up.md`
- **`cargo run`:** `start-up.md` in the current working directory

**Linux**

- **Installed app:** `$XDG_DATA_HOME/md-viewer/start-up.md`
  (default `~/.local/share/md-viewer/start-up.md`)
- **`cargo run`:** `start-up.md` in the current working directory

It is opened as an untitled document, so edits require **Save As…** and never
modify the shipped file. Relative images and links resolve against the file's
own folder. If the file is missing or unreadable, the app starts with an empty
document — deleting `start-up.md` is always safe.

---

## Building

### Debug build

```bash
cargo build
```

Binary: `target/debug/md_viewer`

### Release build (recommended)

```bash
cargo build --release
```

Binary: `target/release/md_viewer` (the installed Linux name is `md-viewer`).

The release build runs with thin LTO and stripped symbols
(`[profile.release]` in `Cargo.toml`).

### Platform packaging

`build.sh` dispatches to the matching platform script:

```bash
./build.sh                 # build the release binary for this platform
./build.sh --install       # install for the current user
./build.sh --package       # create a distributable archive under dist/
./build.sh --uninstall     # Linux only: remove the user-local install
```

The scripts remain directly runnable: `./build_app.sh` (macOS) and
`./build_linux.sh` (Linux).

#### macOS `.app` bundle

`build_app.sh` builds the release binary, writes the `Info.plist`, embeds the
icon, signs the bundle and verifies the signature:

```bash
./build_app.sh            # MD-Viewer.app (ad-hoc signed)
./build_app.sh --package  # + dist/md-viewer-<version>-macos.zip (+ .sha256)
./build_app.sh --install  # + replace /Applications/MD-Viewer.app
```

The version is read from `Cargo.toml`. The bundle identifier defaults to
`com.kauschke.mdviewer` and can be overridden with `BUNDLE_ID=...`.

Result:

```text
MD-Viewer.app/
└── Contents/
    ├── Info.plist
    ├── MacOS/
    │   └── MD-Viewer
    └── Resources/
        ├── AppIcon.icns
        └── start-up.md
```

`--package` writes `dist/md-viewer-<version>-macos.zip` and a `.sha256`
checksum. Because the archive is ad-hoc signed unless you configure a Developer
ID, the first launch on another Mac requires one of:

1. Right-click → **Open**, then confirm, **or**
2. `System Settings → Privacy & Security → Open Anyway`.

If macOS reports the app as “damaged” (e.g. after downloading a zipped build),
remove the quarantine attribute:

```bash
xattr -dr com.apple.quarantine /Applications/MD-Viewer.app
```

##### Signing and notarization

With an Apple Developer account, sign with a **Developer ID Application**
certificate and notarize the archive so users do not see the Gatekeeper
warning:

```bash
# once: store notarization credentials in the keychain
xcrun notarytool store-credentials mdviewer-notary \
  --apple-id you@example.com --team-id TEAMID \
  --password <app-specific-password>

CODESIGN_IDENTITY="Developer ID Application: Your Name (TEAMID)" \
NOTARY_PROFILE="mdviewer-notary" \
./build_app.sh --package
```

The script then signs with the hardened runtime, uploads the zip to Apple,
staples the ticket into the bundle and re-creates the archive. Verify with:

```bash
codesign --verify --deep --strict --verbose=2 MD-Viewer.app
spctl --assess --type execute --verbose=4 MD-Viewer.app   # must say "accepted"
```

`--install` replaces `/Applications/MD-Viewer.app` and removes the local build
copy. Use it instead of copying manually: two bundles with the same
`CFBundleIdentifier` make macOS show **two entries with the same name** in
Spotlight, Launchpad and the Apps view (one of them usually keeps a stale icon
until the LaunchServices cache is refreshed). The script unregisters the
removed copy and re-registers the installed one.

#### Linux desktop install

`build_linux.sh` builds the release binary and installs it as a desktop
application for the current user (no `sudo`):

```bash
./build_linux.sh                 # build target/release/md_viewer
./build_linux.sh --install       # + ~/.local/bin/md-viewer, .desktop entry,
                                 #   icons, ~/.local/share/md-viewer/start-up.md,
                                 #   registers the Markdown MIME handler
./build_linux.sh --package       # + dist/md-viewer-<version>-linux.tar.gz (+ .sha256)
./build_linux.sh --uninstall     # remove everything --install placed in ~/.local
```

The `.desktop` entry registers `md-viewer` for `text/markdown` /
`text/x-markdown` via `xdg-mime`, sets `StartupWMClass=md-viewer` and shares
that id with the app (`ViewportBuilder::with_app_id("md-viewer")` in
`main.rs`, matching the X11 `WM_CLASS` derived from the binary name), so the
window manager can associate the running window with the launcher icon.

### Tests and lints

```bash
cargo test
cargo clippy --all-targets
```

All tests must pass and there should be zero warnings. The 203 tests cover the
parser (including HTML block conversion and the extended compatibility
corpus), the print-HTML renderer (preprocessors, sanitizer, template,
math/Mermaid image embedding, escape/base64 helpers), the WeasyPrint runner
(missing/failing binary handling and a real end-to-end export when WeasyPrint
is installed), the dark/Paper palettes, the tab state machine, encoding
detection, bidi reordering, link resolution, preview virtualization and
per-tab scroll restore, Pandoc/MkDocs/Obsidian extension parsing, front matter
formats, media/SVG handling, texture limits, picture-viewer logic and
magnification.

The platform-specific code is checked on both targets:

```bash
cargo check --target x86_64-unknown-linux-gnu
cargo clippy --target x86_64-unknown-linux-gnu --all-targets
```

Two regression guards keep feature coverage complete:

- **Variant coverage** — a compiled-in fixture must exercise every `Block` and
  `Inline` variant the parser can produce. Adding a new construct without a
  fixture fails the test and names what is missing.
- **Headless render smoke** — a gallery document containing every construct is
  laid out with egui in both themes at four widths; the test asserts that the
  content of each feature actually appears in the draw list (not just that
  rendering did not panic).

All fixtures live in `src/test_fixtures.rs`, so the suite needs no external
Markdown files. For a slower end-to-end pass:
`cargo test full_documents_render_headlessly -- --ignored`.

---

## App icon

<p align="center"><img src="assets/AppIcon-1024.png" width="180" alt="MD-Viewer app icon"></p>

The shipped files:

| File | Purpose |
| --- | --- |
| `assets/AppIcon.icns` | macOS bundle icon, picked up by `build_app.sh` |
| `assets/AppIcon-1024.png` | 1024×1024 master, embedded for the runtime window/Dock icon |
| `assets/md-viewer-512.png` / `assets/md-viewer-256.png` | Linux hicolor theme icons, installed by `build_linux.sh --install` |

The design is a dark-slate squircle (`#0C1015`–`#2B3644`) with the blue accent
(`#0A84FF`) and the motif of a Markdown page with a folded corner carrying the
Markdown `M↓` mark. On macOS it follows Apple's icon grid (824×824 content on
a 1024×1024 canvas).

The 1024 px master is embedded in the binary and passed to
`ViewportBuilder::with_icon`. On macOS this is required because eframe
otherwise installs the egui logo as the **runtime** app icon, which is what the
Dock and minimized window use; on Linux it supplies the taskbar/GNOME icon.

To regenerate the `.icns` after editing the master:

```bash
cd assets
rm -rf AppIcon.iconset && mkdir AppIcon.iconset
sips -z 16 16   AppIcon-1024.png --out AppIcon.iconset/icon_16x16.png
sips -z 32 32   AppIcon-1024.png --out AppIcon.iconset/icon_16x16@2x.png
sips -z 32 32   AppIcon-1024.png --out AppIcon.iconset/icon_32x32.png
sips -z 64 64   AppIcon-1024.png --out AppIcon.iconset/icon_32x32@2x.png
sips -z 128 128 AppIcon-1024.png --out AppIcon.iconset/icon_128x128.png
sips -z 256 256 AppIcon-1024.png --out AppIcon.iconset/icon_128x128@2x.png
sips -z 256 256 AppIcon-1024.png --out AppIcon.iconset/icon_256x256.png
sips -z 512 512 AppIcon-1024.png --out AppIcon.iconset/icon_256x256@2x.png
sips -z 512 512 AppIcon-1024.png --out AppIcon.iconset/icon_512x512.png
sips -z 1024 1024 AppIcon-1024.png --out AppIcon.iconset/icon_512x512@2x.png
iconutil -c icns AppIcon.iconset -o AppIcon.icns
```

---

## Usage

On macOS use ⌘ where Linux uses Ctrl.

| Action | How |
| --- | --- |
| Open a file | Toolbar **Open**, Cmd/Ctrl+O, drag & drop, Finder **Open With** (macOS) or the file manager's *Open with MD-Viewer* (Linux) — opens in a new tab |
| Switch tabs | Click a tab, or re-open a file to jump to its existing tab (the tab strip appears with 2+ documents) |
| Close tab | Tab **×** button, middle-click, or Cmd/Ctrl+W (prompts to save when dirty; closing down to one tab hides the strip) |
| Follow a local link | Click `[text](other.md)` or `[[Note]]` — opens in a tab (fragments are not scrolled to yet) |
| Save | Toolbar **Save**, Cmd/Ctrl+S |
| Save as | Cmd/Ctrl+Shift+S |
| Export PDF | Toolbar **Export PDF**, Cmd/Ctrl+E. Without WeasyPrint the button is greyed out and opens the setup dialog; the rest of the app works normally |
| Print | Toolbar **Print**, Cmd/Ctrl+P — exports a temporary PDF and shows the native macOS print dialog, or opens it in the desktop PDF viewer on Linux |
| Find & replace | Toolbar **Find**, Cmd/Ctrl+F; Cmd/Ctrl+G / Cmd/Ctrl+Shift+G next/previous, Esc closes |
| Outline | Toolbar **Outline**, Cmd/Ctrl+Shift+O — click a heading to jump to that section |
| Toggle dark / Paper theme | Toolbar sun/moon button at the right (sun = dark active, moon = Paper active) |
| Switch view | Toolbar **Preview / Edit**, Cmd/Ctrl+Shift+P — Edit is a full-window, live-styled Markdown editor; double-click a preview block to open its source line |
| Zoom | Toolbar **A−/A+**, Cmd/Ctrl+/Cmd/Ctrl−; the percentage readout between them shows the current magnification and resets to 100% when clicked (also Cmd/Ctrl+0) |
| Inspect an image | Click an image in the preview; scroll to zoom, drag to pan, **Esc** (or **Close**) returns to the document |
| Cut / copy / paste | Cmd/Ctrl+X / Cmd/Ctrl+C / Cmd/Ctrl+V or right-click in the editor (Ctrl also works on macOS) |
| Select all | Cmd/Ctrl+A or right-click → **Select All** |
| About | Toolbar **ⓘ** (macOS also has the standard app menu item) |

Supported file extensions: `.md`, `.markdown`, `.mdown`, `.txt`.

---

## Project Structure

```text
MD-Viewer/
├── Cargo.toml / Cargo.lock
├── build.sh                    # platform dispatcher
├── build_app.sh                # macOS .app bundle, signing, notarization
├── build_linux.sh              # Linux ~/.local install and tar packaging
├── README.md
├── LICENSE                     # MIT
├── feature-list.md             # concise feature overview
├── start-up.md                 # document shown on launch (runtime-loaded)
├── assets/
│   ├── AppIcon.icns            # macOS bundle icon
│   ├── AppIcon-1024.png        # master, embedded for the runtime icon
│   ├── md-viewer-512.png       # Linux hicolor theme icon
│   └── md-viewer-256.png       # Linux hicolor theme icon
└── src/
    ├── main.rs                 # entry point, window + wgpu setup, platform hooks
    ├── parser.rs               # Markdown → Document model
    ├── encoding.rs             # UTF-8/UTF-16/legacy file decoding
    ├── ui.rs                   # egui app: theme, panels, preview, highlighting
    ├── html_export.rs          # Markdown → sanitized print HTML
    ├── export.rs               # PDF export: mandatory WeasyPrint runner
    ├── macos_open.rs           # Finder "Open With" Apple Events (macOS)
    ├── macos_about.rs          # About panel credits (macOS)
    ├── macos_print.rs          # native print dialog via PDFKit (macOS)
    └── test_fixtures.rs        # compiled-in Markdown corpus for the tests
```

Test documents, reference checkouts and build artifacts are intentionally not
part of the published tree (see `.gitignore`).

---

## Architecture

```text
 ┌────────────┐   text    ┌────────────┐   Document   ┌───────────────────────┐
 │  ui::App   │ ────────► │ parser.rs  │ ───────────► │ ui.rs (preview)       │
 │ (editor)   │           │ pulldown-  │              └───────────────────────┘
 └────────────┘ ◄──────── │ cmark      │ ◄───────────
          ▲        doc      └────────────┘   re-parsed     ┌─► export.rs (PDF:
                                on every change           │   raw Markdown →
                                                          │   html_export.rs →
                                                          │   WeasyPrint CLI)
 ```

1. `App::text` is the single source of truth.
2. On every edit, `parser::parse` rebuilds `App::doc`.
3. The preview renders `App::doc`; the PDF export renders the raw Markdown
   through the `html_export.rs` pipeline, so both follow the same source.

The document model (`parser::Block` / `parser::Inline`) is deliberately
UI-independent. To add a new Markdown feature, see the extension guides in the
module docs of `parser.rs`.

### PDF export pipeline

```text
raw Markdown ──► html_export.rs ──► print-ready HTML ──► weasyprint CLI ──► PDF
                  (fence/inline-code protection,       (A4 @page rules,
                   math/emoji/wiki/callout              running footer,
                   preprocessors, image data URIs,      .markdown-body CSS)
                   pulldown-cmark, ammonia sanitize)
```

WeasyPrint is the only conversion step. The executable is detected at export
time (`PATH`, then the platform's common install locations: Homebrew paths on
macOS, `/usr/local/bin` and `/usr/bin` on Linux), so desktop-launched instances
find the installation. A missing binary or a non-zero exit is returned to the
UI as an error message (including the CLI's stderr) — no PDF is written and
there is no fallback writer.

### Platform integration

| Feature | macOS | Linux |
| --- | --- | --- |
| Open files from the OS | Swizzled `NSApplication` delegate receives Finder open events (cold start and running instance) | Command-line argument from the `.desktop` `Exec=%f` |
| About | Native About panel with clickable project link + in-app **ⓘ** panel | In-app **ⓘ** panel |
| Print | Native print dialog (PDFKit) | Exports a temporary PDF and opens it with `xdg-open` |
| Fonts | SF Pro, SF Mono, Helvetica Neue fallback | Ubuntu Sans, Ubuntu Sans Mono, Noto/DejaVu fallbacks |
| GPU backend | wgpu → Metal | wgpu → Vulkan |

---

## Dependencies

| Crate | Version | Purpose |
| --- | --- | --- |
| `eframe` | 0.37 | App shell, winit integration, wgpu backend (`x11` + `wayland` features on Linux) |
| `egui_extras` | 0.37 | Local image loaders (plus in-tree background downloader for remote images) |
| `image` | 0.25 | PNG/JPEG/GIF/WebP/BMP/TIFF/ICO decoding |
| `resvg` | 0.45 | SVG rasterizer (images and Mermaid diagrams) |
| `latex-rust` | 3.0.1 | Pure-Rust LaTeX math typesetting (preview) |
| `mermaid-svg` | 0.7 | Pure-Rust Mermaid parser/layout (preview) |
| `pulldown-cmark` | 0.13 | CommonMark + GFM parser (preview and print HTML) |
| `encoding_rs` | 0.8 | UTF-16/Windows-1252 decoding for opened files |
| `unicode-bidi` | 0.3 | Bidi levels for mixed LTR/RTL preview text |
| `toml` / `serde_json` | 0.8 / 1 | TOML and JSON front matter |
| `tl` | 0.7 | Small HTML parser for converting safe raw HTML blocks |
| `ammonia` | 4 | HTML sanitizer for the print pipeline |
| `regex` | 1 | Print preprocessors (math, emoji, wiki-links, callouts) |
| `rfd` | 0.16 | Native file dialogs (GTK portal on Linux, AppKit on macOS) |
| `winit` | 0.30 | Windowing/event loop |
| `objc2`, `objc2-app-kit`, `objc2-pdf-kit`, `objc2-foundation` | 0.3–0.6 | macOS Finder open events, About panel and PDFKit printing |
| `env_logger`, `log` | 0.11 / 0.4 | Logging (`RUST_LOG=debug`) |

PDF export uses the WeasyPrint CLI as its single conversion step (an external
program, not a Rust dependency); `src/export.rs` and `src/html_export.rs`
implement the pipeline and add no other runtime requirements.

---

## Fonts

The UI uses the fonts installed on the system, read at runtime (nothing is
bundled):

**macOS**

- **Body text:** SF Pro (variable font, optical size fixed at 17), falling back
  to Helvetica Neue; real bold/italic/bold-italic cuts.
- **Code:** SF Mono.

**Linux**

- **Body text:** Ubuntu Sans (variable file, all weights), falling back to Noto
  Sans or DejaVu Sans; real bold/italic/bold-italic cuts.
- **Code:** Ubuntu Sans Mono, else DejaVu Sans Mono / Noto Sans Mono.
- **Script fallbacks:** Noto CJK (JP/KR/SC/TC/HK), Noto Naskh Arabic, Noto Sans
  Hebrew, Devanagari, Thai, Lao, Tamil and Bengali fonts are added
  automatically when installed, so multi-script documents render in the
  preview and the editor.

The print HTML (PDF export) uses a cross-platform CSS font stack (SF Pro/Ubuntu
Sans/SF Mono/Ubuntu Sans Mono with generic fallbacks), which WeasyPrint
resolves via the system font configuration.

---

## Troubleshooting

**PDF export fails with "WeasyPrint not found"**

WeasyPrint is mandatory for PDF export. Check that it is installed and
executable:

```bash
which weasyprint
weasyprint --version
```

Install it with `brew install weasyprint` (macOS) or
`sudo apt install weasyprint` (Linux). The app checks `PATH` plus the platform
fallback locations at export time.

**PDF export fails with a WeasyPrint error**

The status bar shows the CLI's exit status and stderr. Enable logging
(`RUST_LOG=info`, see below) for the full message. No PDF is written in that
case — by design there is no fallback writer, so a broken file can never be
produced silently.

**The window does not appear / GPU error**

Run with logging enabled:

```bash
RUST_LOG=info cargo run
```

On Linux, wgpu selects the Vulkan backend automatically. On machines whose only
Vulkan driver is lavapipe (software rendering) the app still runs, just slower;
the packages `mesa-vulkan-drivers` (default) or a vendor driver provide hardware
acceleration. Check with `vulkaninfo --summary` (package `vulkan-tools`).

**Remote images do not load**

Remote images are fetched with `curl`, so they honour the system proxy/VPN
configuration. Make sure the image URL is reachable from a terminal:

```bash
curl -I "https://img.shields.io/badge/Rust-2024-000?logo=rust"
```

Failed images are shown with a framed placeholder explaining the likely cause.

**Build is slow the first time**

The wgpu/egui dependency tree is large. Use `cargo build --release` once and
afterwards incremental builds are fast.

**Linux: the app does not appear in the file manager's "Open With" list**

Re-register the handler (as run by `./build.sh --install`):

```bash
xdg-mime default md-viewer.desktop text/markdown
update-desktop-database ~/.local/share/applications
```

**Debugging when launched from the desktop menu / Finder**

Menu-launched apps have no visible stderr. Redirect the log to a file:

```bash
MD_VIEWER_LOG_FILE=/tmp/md-viewer.log RUST_LOG=info md-viewer /path/to/document.md
# inspect /tmp/md-viewer.log
```

On Linux, log into a running desktop session with `journalctl --user -xe`.

---

## License

MIT — see [LICENSE](LICENSE).
