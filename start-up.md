# 🚀 MD-Viewer

---
> A native Markdown editor and viewer for **macOS on Apple Silicon**, **Linux** and **Windows**, written in Rust with **egui/eframe** (**wgpu** → Metal/Vulkan/DX12), **winit** and **pulldown-cmark**.

## Markdown

| Feature | Details |
| --- | --- |
| **CommonMark + GFM** | headings, emphasis, strikethrough, inline code, ordered/unordered/task lists, tables, block quotes, fenced and indented code, links, images, footnotes and horizontal rules. |
| **Extended dialects** | Obsidian callouts, wiki-links and `![[…]]` embeds, tags, block ids, comments and properties; Pandoc/Quarto fenced divs, inline notes, citations, heading attributes, grid tables and `[TOC]`; MkDocs admonitions and abbreviations; YAML, TOML and JSON front matter. |
| **Math** | inline and display LaTeX (`$…$`, `$$…$$`, `\(…\)`, `\[…\]`), including matrices, `aligned`, `cases`, sums/products and multi-line formulas. |
| **Diagrams** | Mermaid flowcharts, sequence, pie, class, state, Gantt and ER diagrams; inline and block SVG rasterized safely. |
| **Safe HTML** | `<details>`, HTML tables with `colspan`/`rowspan`, images, `<div>`/`<section>` containers and inline formatting. Scripts, styles and comments never execute; video/audio/iframe become labelled cards. |
| **Code blocks** | language-aware syntax highlighting and a language label. |

> [!NOTE] Editor & preview
> - Rendered preview by default; **Edit** (Cmd/Ctrl+Shift+P) switches the whole
>   window to a centered rich-text Markdown editor. Syntax markers appear only
>   on the line you are editing, and code fences become labelled cards.
> - Double-click any preview block to open Edit mode at that line; switching
>   views keeps the section you were reading or editing.
> - Multiple tabs with per-tab edits, exact scroll position and unsaved markers.
> - Zoom (Cmd/Ctrl+/Cmd/Ctrl−, Cmd/Ctrl+0), picture viewer with pan/zoom,
>   drag & drop.
> - Large documents are virtualized (visible window plus overscan) above 250
>   top-level blocks.
> - UTF-8/UTF-16/BOM/Windows-1252 input; CJK, Arabic and Hebrew via system
>   fonts, with run-level bidi ordering for mixed-direction text.
> - Relative `.md` links, wiki-links and wiki embeds open in tabs; `![[Note]]`
>   transclusion is cycle-safe. Heading links and `[TOC]` entries scroll to
>   their section.

> [!TIP] Files
> - Native open, save and save-as dialogs; drag & drop. On macOS Finder
>   double-click and **Open With** work on cold start and for a running
>   instance; on Linux the `.desktop` entry registers MD-Viewer for Markdown;
>   on Windows the per-user install adds an **Open with MD-Viewer** entry for
>   `.md`, `.markdown` and `.mdown`.
> - **Recent** menu with the last ten files; theme, zoom and window size are
>   remembered.
> - Unsaved documents are backed up while you type and offered again after a
>   crash. Files changed by another program are reloaded or reported, never
>   silently overwritten.
> - Close confirmation with **Save / Don't Save / Cancel**; closing the window
>   saves all dirty tabs.
> - `start-up.md` is loaded at launch as an untitled document; its relative
>   images resolve against its folder. On Windows the copy next to
>   `MD-Viewer.exe` is used. Deleting it starts an empty document.

> [!IMPORTANT] PDF export
> - One-click **Export PDF** (Cmd/Ctrl+E) with a native save dialog.
> - A4 pagination, running footer, selectable text, clickable links, embedded
>   images, styled code/tables/callouts, typeset math and Mermaid diagrams.
> - Uses the mandatory **WeasyPrint** CLI (`brew install weasyprint` on macOS,
>   `sudo apt install weasyprint` on Linux, the Windows build from
>   weasyprint.org or `pip install weasyprint` on Windows) — no fallback
>   writer. When it is missing, the button is greyed out and an onboarding
>   dialog offers the install command and a re-check.
> - **Print** (Cmd/Ctrl+P) exports a temporary PDF and shows the native macOS
>   print dialog, or opens it with the default PDF viewer on Linux and Windows.
> - Preview and PDF share one parser, so both show the same document.

> [!WARNING] User interface
> - **Dark** slate/charcoal theme plus a warm **Paper** light theme.
> - SF Pro/SF Mono on macOS, Ubuntu Sans/Ubuntu Sans Mono on Linux, Segoe
>   UI/Consolas on Windows; no font picker.
> - Native app icon, About panel with a clickable project link, status toasts.
> - Keyboard shortcuts: <kbd>Cmd/Ctrl+O</kbd>, <kbd>+S</kbd>,
>   <kbd>+Shift+S</kbd>, <kbd>+E</kbd>, <kbd>+W</kbd>, <kbd>+P</kbd>,
>   <kbd>+/−/0</kbd>, <kbd>+X/C/V</kbd>, <kbd>+A</kbd>.

> [!NOTE] Technical
> - Rust 2024 · eframe/egui 0.37 · wgpu (Metal/Vulkan/DX12) · winit 0.30 ·
>   pulldown-cmark 0.13 · arm64 macOS 11+, Linux x86_64 and Windows 10/11 x64.
> - More than 230 unit/integration tests on every platform plus an ignored deep
>   render pass; zero build, clippy and rustfmt warnings.
> - `.app` packaging with signing/notarization on macOS; user-local
>   `~/.local` desktop integration on Linux; per-user Start Menu and file
>   association install on Windows.
