# MD-Viewer — Feature List

A native Markdown editor and viewer for **macOS on Apple Silicon**, **Linux**
and **Windows**, written in Rust with egui/eframe (wgpu → Metal/Vulkan/DX12),
winit and pulldown-cmark.

## Markdown

- **CommonMark + GFM** — headings, emphasis, strikethrough, inline code,
  ordered/unordered/task lists, tables, block quotes, fenced and indented code,
  links, images, footnotes and horizontal rules.
- **Extended dialects** — Obsidian callouts, wiki-links and `![[…]]` embeds,
  tags, block ids, comments and properties; Pandoc/Quarto fenced divs, inline
  notes, citations, heading attributes, grid tables and `[TOC]`; MkDocs
  admonitions and abbreviations; YAML, TOML and JSON front matter.
- **Math** — inline and display LaTeX (`$…$`, `$$…$$`, `\(…\)`, `\[…\]`),
  including matrices, `aligned`, `cases`, sums/products and multi-line formulas.
- **Diagrams** — Mermaid flowcharts, sequence, pie, class, state, Gantt and ER
  diagrams; inline and block SVG rasterized safely.
- **Safe HTML** — `<details>`, HTML tables with `colspan`/`rowspan`, images,
  `<div>`/`<section>` containers and inline formatting. Scripts, styles and
  comments never execute; video/audio/iframe become labelled cards.
- **Code blocks** — language-aware syntax highlighting and a language label.

## Editor & preview

- Rendered preview by default; **Edit** (Cmd/Ctrl+Shift+P or the toolbar)
  switches the whole window to a centered Markdown editor — no split pane.
- The editor styles the source live: headings scale, bold/italic/strikethrough,
  inline and fenced code, quotes, lists, task boxes, tables, links and math are
  recognizable while every byte remains editable. Syntax punctuation is hidden
  except on the caret's line (or selected lines), where it appears dimmed.
- Fenced code collapses its fence lines into a rounded card with a language
  label; inline code keeps its own background. Inactive table delimiter rows
  disappear, and table headers render bold.
- Double-click any preview block to open Edit mode at that source line;
  switching views keeps the section you were reading or editing.
- **Find & replace** (Cmd/Ctrl+F, Cmd/Ctrl+G / Cmd/Ctrl+Shift+G) with match
  counter, next/previous and replace one/all.
- **Outline sidebar** (Cmd/Ctrl+Shift+O) listing headings; click one to jump to
  that section.
- Multiple tabs with per-tab edits, scroll position and unsaved markers.
  Switching tabs restores the exact preview scroll offset and the measured
  block heights, so virtualized documents do not drift or re-estimate.
- Zoom (Cmd/Ctrl+/Cmd/Ctrl−, Cmd/Ctrl+0), picture viewer with pan/zoom,
  drag & drop.
- Large documents are virtualized (visible window plus overscan) above 250
  top-level blocks.
- UTF-8/UTF-16/BOM/Windows-1252 input; a save writes the file back in the same
  encoding (UTF-8 with a warning if a character cannot be represented);
  CJK, Arabic, Hebrew and other scripts via system fonts (Noto/DejaVu on Linux,
  Segoe UI/CJK collections on Windows, SF Pro and the egui fallbacks on macOS),
  with run-level bidi ordering for mixed-direction text.
- Relative `.md` links, wiki-links and wiki embeds open in tabs; `![[Note]]`
  transclusion is cycle-safe. Heading links (`#heading`, `other.md#heading`,
  `[[Note#Heading]]`) and `[TOC]` entries scroll to their section.
- Local files open with the system handler. Programs, unknown file types and
  files on other computers ask for confirmation first, and images on network
  shares are not loaded automatically.
- Mermaid diagrams are drawn in the background with a time limit, so a faulty
  one cannot block the window.
- Remote images are fetched with `curl` (HTTP/HTTPS only, no loopback or
  link-local hosts, redirects restricted) and capped at 25 MB / 40 megapixels.
- Every image and formula texture stays within the GPU's texture limit:
  oversized rasters are downscaled, oversized SVGs are re-rasterized at a
  fitting size, and mis-detected math falls back to styled source instead of
  crashing the renderer.

## Files

- Native open, save and save-as dialogs; drag & drop; a **Recent** menu with the
  last ten files.
- **Crash recovery** — unsaved documents, also untitled ones, are backed up
  every two seconds while you type and offered on the next launch.
- **External changes** — an open file that another program changed is reloaded
  at the same position. With unsaved changes you choose which version to keep.
- Saves are atomic: an interrupted save leaves the previous file intact.
- macOS: Finder double-click and **Open With** work on cold start and for a
  running instance (Apple Events forwarded through a delegate hook).
- Linux: the `.desktop` entry registers MD-Viewer for `text/markdown` and
  `text/x-markdown`; files open from the file manager.
- Windows: the installer registers a per-user *Open with MD-Viewer* entry for
  `.md`, `.markdown` and `.mdown`; double-clicking a file starts the app with
  the file path as its argument.
- Close confirmation with **Save / Don't Save / Cancel**; closing the window
  saves all dirty tabs.
- `start-up.md` is loaded at launch as an untitled document. macOS reads
  `MD-Viewer.app/Contents/Resources/start-up.md`; Linux reads
  `$XDG_DATA_HOME/md-viewer/start-up.md` (default
  `~/.local/share/md-viewer/`); Windows reads the copy next to `MD-Viewer.exe`
  (fallback `%APPDATA%\md-viewer\start-up.md`). `cargo run` uses the working
  directory. Relative images resolve against its folder. Deleting it starts an
  empty document.

## PDF export

- One-click **Export PDF** (Cmd/Ctrl+E) with a native save dialog. **Print**
  (Cmd/Ctrl+P) exports a temporary PDF and shows the native macOS print dialog
  (PDFKit) or opens it in the platform's default PDF viewer (`xdg-open` on
  Linux, `ShellExecuteW` on Windows). The export runs in the background, so the
  window stays responsive.
- A4 pagination, running footer, selectable text, clickable links, embedded
  images, styled code/tables/callouts, typeset math and Mermaid diagrams.
- Uses the mandatory **WeasyPrint** CLI (`brew install weasyprint` on macOS,
  `sudo apt install weasyprint` on Linux, the Windows executable from
  weasyprint.org or `pip install weasyprint` on Windows) — no fallback writer.
  When it is missing, the button is greyed out and an onboarding dialog offers
  the platform's install command and a re-check.
- Preview and PDF share one parser, so callouts, definition lists, highlights,
  sub/superscript, table alignment and front matter come out the same. Headings,
  `[TOC]` entries and footnotes are linked. Embedded notes are printed as a label.

## User interface

- **Dark** slate/charcoal theme plus a warm **Paper** light theme. Theme, zoom and
  window size are remembered.
- macOS uses SF Pro for UI and Markdown and SF Mono for code (Helvetica Neue
  fallback); Linux uses Ubuntu Sans and Ubuntu Sans Mono with Noto/DejaVu
  fallbacks; Windows uses Segoe UI with Consolas for code and the Windows CJK /
  Indic / Thai collections as script fallbacks. No font picker.
- Native app icon and `.app`/`.desktop`/Start Menu integration, an About panel
  with a clickable project link, status toasts.
- Keyboard shortcuts: Cmd/Ctrl+O, +S, +Shift+S, +E, +P, +W, +F,
  +G/+Shift+G, +Shift+O, +Shift+P, +/−/0, +X/C/V, +A. On macOS, Ctrl+C/X/V/A
  also work.

## Technical

- Rust 2024 · eframe/egui 0.37 · wgpu (Metal on macOS, Vulkan on Linux,
  DX12 on Windows) · winit 0.30 · pulldown-cmark 0.13.
- macOS: arm64, macOS 11+. Linux: x86_64, built against Ubuntu 26.04 and
  running on any desktop Linux with X11/Wayland and Vulkan. Windows: x64,
  Windows 10/11.
- More than 230 unit/integration tests on every platform plus an ignored deep
  render pass; zero build, clippy and rustfmt warnings on macOS,
  and the same sources check cleanly for the Linux and Windows targets.
- Packaging: `build_app.sh` creates a signed/notarizable `.app` and
  `dist/md-viewer-<version>-macos.zip` with SHA-256 checksum; `build_linux.sh`
  installs user-locally (`~/.local/bin`, `.desktop`, hicolor icons) and creates
  `dist/md-viewer-<version>-linux.tar.gz` with SHA-256 checksum;
  `build_windows.ps1` installs per-user (`%LOCALAPPDATA%\Programs\MD-Viewer`,
  Start Menu shortcut, file association) and creates
  `dist/md-viewer-<version>-windows-<arch>.zip` with SHA-256 checksum.
  `build.sh` dispatches to the right script.
