//! Print-ready HTML generation for the PDF export.
//!
//! ```text
//! Markdown
//!   └─ parser::parse             → the document model the preview shows
//!        └─ Writer               → HTML (math, Mermaid and local images are
//!                                  embedded as data URIs)
//!             └─ ammonia         → sanitized HTML
//!                  └─ print template (A4 page rules, footer, print CSS)
//!                       └─ weasyprint CLI → PDF  (see export.rs)
//! ```
//!
//! Preview and PDF share one parser, so a document means the same in both.
//! WeasyPrint has no JavaScript, so formulas and diagrams are typeset here
//! with the same engines as in the preview.

use crate::parser::{self, AlertKind, Block, Document, Inline, TableAlign, TableCell};
use ammonia::Builder as SanitizerBuilder;
use regex::{Captures, Regex};
use std::borrow::Cow;
use std::fmt::Write as _;
use std::path::Path;
use std::sync::LazyLock;

// ---------------------------------------------------------------------------
// Emoji shortcodes (ported from the reference implementation lib.rs)
// ---------------------------------------------------------------------------

fn emoji_map() -> &'static [(&'static str, char)] {
    &[
        ("rocket", '🚀'),
        ("heart", '❤'),
        ("thumbsup", '👍'),
        ("+1", '👍'),
        ("smile", '😊'),
        ("fire", '🔥'),
        ("star", '⭐'),
        ("eye", '👁'),
        ("memo", '📝'),
        ("warning", '⚠'),
        ("sparkles", '✨'),
        ("bulb", '💡'),
        ("lock", '🔒'),
        ("unlock", '🔓'),
        ("check", '✅'),
        ("x", '❌'),
        ("question", '❓'),
        ("lightning", '⚡'),
        ("bell", '🔔'),
        ("gear", '⚙'),
        ("book", '📖'),
        ("link", '🔗'),
        ("clipboard", '📋'),
        ("pencil", '✏'),
        ("zap", '⚡'),
        ("globe", '🌍'),
        ("camera", '📷'),
        ("music", '🎵'),
        ("sun", '☀'),
        ("moon", '🌙'),
        ("cloud", '☁'),
        ("rain", '🌧'),
        ("snow", '❄'),
        ("umbrella", '☂'),
        ("anchor", '⚓'),
        ("hammer", '🔨'),
        ("wrench", '🔧'),
        ("shield", '🛡'),
        ("key", '🔑'),
        ("gift", '🎁'),
        ("trophy", '🏆'),
        ("medal", '🎖'),
        ("flag", '🚩'),
        ("target", '🎯'),
        ("chart", '📊'),
        ("bar", '📈'),
        ("email", '📧'),
        ("phone", '📱'),
        ("computer", '💻'),
        ("mobile", '📲'),
        ("desktop", '🖥'),
        ("printer", '🖨'),
        ("battery", '🔋'),
        ("movie", '🎬'),
        ("game", '🎮'),
        ("sports", '⚽'),
        ("music_note", '🎶'),
        ("art", '🎨'),
        ("microphone", '🎤'),
        ("headphone", '🎧'),
        ("tv", '📺'),
        ("frame", '🖼'),
        ("palette", '🎨'),
    ]
}

/// Replaces emoji shortcodes (`:emoji:`) in running text.
fn replace_emojis(text: &str) -> Cow<'_, str> {
    static EMOJI_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r":([a-z0-9_+-]+):").unwrap());
    EMOJI_RE.replace_all(text, |caps: &Captures| {
        let key = &caps[1];
        for (k, v) in emoji_map() {
            if *k == key {
                return v.to_string();
            }
        }
        caps[0].to_string() // no match, keep original
    })
}

// ---------------------------------------------------------------------------
// Math
// ---------------------------------------------------------------------------

/// Renders one formula into a print-sized PNG data URI.
///
/// WeasyPrint cannot run MathJax/KaTeX, so formulas are typeset up-front with
/// the same pure-Rust engine as the preview (`latex-rust`) and embedded as
/// high-resolution PNGs. The `width` attribute converts the raster at
/// `DPI` into CSS pixels (96 px/inch) so the formula matches the body text
/// size instead of being blown up to its raw pixel size.
fn math_img(tex: &str, display: bool, font: &latex_rust::MathFont) -> Option<(String, u32)> {
    const DPI: i64 = 300;
    let source = if display {
        crate::parser::normalize_display_math(tex)
    } else {
        tex.to_string()
    };
    let mut options = latex_rust::PngOptions::new();
    options.font_size_pt = latex_rust::Dim::from_i64(if display { 14 } else { 10 });
    options.dpi = latex_rust::Dim::from_i64(DPI);
    options.color = latex_rust::Color::rgb(26, 26, 26);
    options.display = display;

    let png = latex_rust::latex_to_png(&source, font, &options).ok()?;
    let (width, _) =
        image::ImageReader::with_format(std::io::Cursor::new(&png), image::ImageFormat::Png)
            .into_dimensions()
            .ok()?;
    let width_css = (width as f32 * 96.0 / DPI as f32).round().max(1.0) as u32;
    Some((
        format!("data:image/png;base64,{}", base64_encode(&png)),
        width_css,
    ))
}

// ---------------------------------------------------------------------------
// Image path resolution (ported)
// ---------------------------------------------------------------------------

/// Simple base64 encoder for inline image data URIs (ported).
pub(crate) fn base64_encode(data: &[u8]) -> String {
    const CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut result = String::new();
    let mut i = 0;
    let len = data.len();
    while i < len {
        let remaining = len - i;
        let b0 = data[i] as u32;
        if remaining > 1 {
            let b1 = data[i + 1] as u32;
            if remaining > 2 {
                let b2 = data[i + 2] as u32;
                let buf = (b0 << 16) | (b1 << 8) | b2;
                result.push(CHARS[(buf >> 18) as usize] as char);
                result.push(CHARS[((buf >> 12) & 0x3F) as usize] as char);
                result.push(CHARS[((buf >> 6) & 0x3F) as usize] as char);
                result.push(CHARS[(buf & 0x3F) as usize] as char);
                i += 3;
            } else {
                let buf = (b0 << 16) | (b1 << 8);
                result.push(CHARS[(buf >> 18) as usize] as char);
                result.push(CHARS[((buf >> 12) & 0x3F) as usize] as char);
                result.push(CHARS[((buf >> 6) & 0x3F) as usize] as char);
                result.push('=');
                i += 2;
            }
        } else {
            let buf = b0 << 16;
            result.push(CHARS[(buf >> 18) as usize] as char);
            result.push(CHARS[((buf >> 12) & 0x3F) as usize] as char);
            result.push('=');
            result.push('=');
            i += 1;
        }
    }
    result
}

/// MIME type of an image file, judged by its extension.
fn image_mime(path: &Path) -> Option<&'static str> {
    Some(
        match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "png" => "image/png",
            "jpg" | "jpeg" => "image/jpeg",
            "gif" => "image/gif",
            "svg" => "image/svg+xml",
            "webp" => "image/webp",
            "bmp" => "image/bmp",
            "ico" => "image/x-icon",
            "tiff" | "tif" => "image/tiff",
            "avif" => "image/avif",
            _ => return None,
        },
    )
}

/// Read an image file and return a base64 data URI (ported).
fn read_image_as_data_uri(path: &Path) -> Option<String> {
    let mime = image_mime(path)?;
    let data = std::fs::read(path).ok()?;
    Some(format!("data:{mime};base64,{}", base64_encode(&data)))
}

// ---------------------------------------------------------------------------
// Document model → HTML
// ---------------------------------------------------------------------------

/// Formulas longer than this are prose between two `$` characters; they are
/// printed as text, as in the preview.
const MAX_FORMULA_CHARS: usize = 1_000;

/// Renders Markdown into sanitized HTML for the print template.
///
/// `base_dir` is the document folder. Local images are resolved against it.
fn render_markdown(markdown: &str, base_dir: Option<&Path>) -> String {
    let doc = parser::parse(markdown);
    let mut writer = Writer {
        out: String::with_capacity(markdown.len() * 2),
        base_dir,
        font: None,
    };
    writer.blocks(&doc.blocks);
    writer.footnotes(&doc);
    SANITIZER.clean(&writer.out).to_string()
}

struct Writer<'a> {
    out: String,
    base_dir: Option<&'a Path>,
    /// Loaded with the first formula; `Some(None)` if it cannot be loaded.
    font: Option<Option<latex_rust::MathFont>>,
}

impl Writer<'_> {
    fn blocks(&mut self, blocks: &[Block]) {
        for block in blocks {
            self.block(block);
        }
    }

    fn block(&mut self, block: &Block) {
        match block {
            Block::Heading { level, inlines, id } => {
                let _ = write!(self.out, "<h{level} id=\"{}\">", encode_safe(id));
                self.inlines(inlines);
                let _ = writeln!(self.out, "</h{level}>");
            }
            Block::Paragraph(inlines) => {
                self.out.push_str("<p>");
                self.inlines(inlines);
                self.out.push_str("</p>\n");
            }
            Block::Image { image, center } => {
                self.out.push_str(if *center {
                    "<p class=\"center\">"
                } else {
                    "<p>"
                });
                self.inline(image);
                self.out.push_str("</p>\n");
            }
            Block::Math(tex) => {
                self.out.push_str("<div class=\"math-display\">");
                self.math(tex, true);
                self.out.push_str("</div>\n");
            }
            Block::CodeBlock { lang, code } => self.code_block(lang.as_deref(), code),
            Block::Mermaid(source) => match mermaid_img(source) {
                Some(img) => {
                    let _ = writeln!(self.out, "<div class=\"mermaid\">{img}</div>");
                }
                None => self.code_block(Some("mermaid"), source),
            },
            Block::BlockQuote {
                kind,
                title,
                fold,
                blocks,
            } => self.quote(*kind, title.as_deref(), *fold, blocks),
            Block::List {
                ordered,
                start,
                tight,
                items,
            } => {
                let tag = if *ordered { "ol" } else { "ul" };
                if *ordered && *start != 1 {
                    let _ = writeln!(self.out, "<ol start=\"{start}\">");
                } else {
                    let _ = writeln!(self.out, "<{tag}>");
                }
                for item in items {
                    self.out.push_str("<li>");
                    if let Some(checked) = item.task {
                        self.out.push_str(if checked {
                            "<input type=\"checkbox\" checked=\"\">\n"
                        } else {
                            "<input type=\"checkbox\">\n"
                        });
                    }
                    for (index, block) in item.blocks.iter().enumerate() {
                        match block {
                            Block::Paragraph(inlines) if *tight => {
                                if index > 0 {
                                    self.out.push('\n');
                                }
                                self.inlines(inlines);
                            }
                            _ => self.block(block),
                        }
                    }
                    self.out.push_str("</li>\n");
                }
                let _ = writeln!(self.out, "</{tag}>");
            }
            Block::DefinitionList(items) => {
                self.out.push_str("<dl>\n");
                for item in items {
                    self.out.push_str("<dt>");
                    self.inlines(&item.term);
                    self.out.push_str("</dt>\n");
                    for definition in &item.definitions {
                        self.out.push_str("<dd>");
                        self.blocks(definition);
                        self.out.push_str("</dd>\n");
                    }
                }
                self.out.push_str("</dl>\n");
            }
            Block::Table { aligns, head, rows } => self.table(aligns, head, rows),
            // Printed open: paper cannot be unfolded.
            Block::Details {
                summary, blocks, ..
            } => {
                let _ = writeln!(
                    self.out,
                    "<details open=\"open\"><summary>{}</summary>",
                    encode_safe(summary)
                );
                self.blocks(blocks);
                self.out.push_str("</details>\n");
            }
            Block::Media { kind, url } => {
                let icon = match kind.as_str() {
                    "Video" => "🎬",
                    "Audio" => "🔊",
                    _ => "🌐",
                };
                let _ = writeln!(
                    self.out,
                    "<p class=\"media\">{icon} <a href=\"{}\">{}</a></p>",
                    encode_safe(url),
                    encode_safe(kind)
                );
            }
            Block::Toc(entries) if entries.is_empty() => {}
            Block::Toc(entries) => {
                self.out
                    .push_str("<div class=\"toc\"><strong>Contents</strong><ul>");
                for (level, text, id) in entries {
                    let _ = write!(
                        self.out,
                        "<li class=\"toc-level-{level}\"><a href=\"#{}\">{}</a></li>",
                        encode_safe(id),
                        encode_safe(text)
                    );
                }
                self.out.push_str("</ul></div>\n");
            }
            Block::FencedDiv { class, blocks } => {
                let _ = writeln!(
                    self.out,
                    "<div class=\"fenced-div {}\">",
                    encode_safe(div_class(class))
                );
                self.blocks(blocks);
                self.out.push_str("</div>\n");
            }
            Block::Group(blocks) => self.blocks(blocks),
            // Raw HTML the parser did not convert; the sanitizer cleans it.
            Block::Html(html) => {
                let html = resolve_html_images(html, self.base_dir);
                self.out.push_str(&html);
                self.out.push('\n');
            }
            Block::Rule => self.out.push_str("<hr>\n"),
        }
    }

    fn code_block(&mut self, lang: Option<&str>, code: &str) {
        match lang {
            Some(lang) => {
                let _ = write!(
                    self.out,
                    "<pre><code class=\"language-{}\">",
                    encode_safe(lang)
                );
            }
            None => self.out.push_str("<pre><code>"),
        }
        self.out.push_str(&encode_safe(code));
        self.out.push_str("\n</code></pre>\n");
    }

    /// A plain quote or a callout. Folded callouts are printed open.
    fn quote(
        &mut self,
        kind: Option<AlertKind>,
        title: Option<&str>,
        fold: Option<bool>,
        blocks: &[Block],
    ) {
        let Some(kind) = kind else {
            self.out.push_str("<blockquote>\n");
            self.blocks(blocks);
            self.out.push_str("</blockquote>\n");
            return;
        };
        let (class, name) = callout_names(kind);
        let title = encode_safe(title.unwrap_or(name));
        if fold.is_some() {
            let _ = writeln!(
                self.out,
                "<details class=\"callout {class}\" open=\"open\"><summary>{title}</summary>"
            );
            self.blocks(blocks);
            self.out.push_str("</details>\n");
        } else {
            let _ = writeln!(
                self.out,
                "<div class=\"callout {class}\">\n<p><strong>{title}</strong></p>"
            );
            self.blocks(blocks);
            self.out.push_str("</div>\n");
        }
    }

    fn table(&mut self, aligns: &[TableAlign], head: &[Vec<TableCell>], rows: &[Vec<TableCell>]) {
        self.out.push_str("<table>");
        if !head.is_empty() {
            self.out.push_str("<thead>");
            for row in head {
                self.table_row("th", aligns, row);
            }
            self.out.push_str("</thead>");
        }
        self.out.push_str("<tbody>\n");
        for row in rows {
            self.table_row("td", aligns, row);
            self.out.push('\n');
        }
        self.out.push_str("</tbody></table>\n");
    }

    fn table_row(&mut self, tag: &str, aligns: &[TableAlign], row: &[TableCell]) {
        self.out.push_str("<tr>");
        for cell in row {
            let _ = write!(self.out, "<{tag}");
            // Classes, because the sanitizer removes inline styles.
            match aligns.get(cell.col) {
                Some(TableAlign::Center) => self.out.push_str(" class=\"align-center\""),
                Some(TableAlign::Right) => self.out.push_str(" class=\"align-right\""),
                _ => {}
            }
            if cell.colspan > 1 {
                let _ = write!(self.out, " colspan=\"{}\"", cell.colspan);
            }
            if cell.rowspan > 1 {
                let _ = write!(self.out, " rowspan=\"{}\"", cell.rowspan);
            }
            self.out.push('>');
            self.inlines(&cell.inlines);
            let _ = write!(self.out, "</{tag}>");
        }
        self.out.push_str("</tr>");
    }

    fn footnotes(&mut self, doc: &Document) {
        let mut notes: Vec<_> = doc
            .footnotes
            .iter()
            .map(|(label, blocks)| {
                let number = doc.footnote_numbers.get(label).copied();
                (number.unwrap_or(usize::MAX), label, blocks)
            })
            .collect();
        notes.sort_by_key(|(number, ..)| *number);
        for (number, label, blocks) in notes {
            let mark = if number == usize::MAX {
                encode_safe(label)
            } else {
                number.to_string()
            };
            let _ = writeln!(
                self.out,
                "<div class=\"footnote-definition\" id=\"fn-{mark}\"><sup>{mark}</sup>"
            );
            self.blocks(blocks);
            self.out.push_str("</div>\n");
        }
    }

    fn inlines(&mut self, inlines: &[Inline]) {
        for inline in inlines {
            self.inline(inline);
        }
    }

    fn wrapped(&mut self, tag: &str, inlines: &[Inline]) {
        let _ = write!(self.out, "<{tag}>");
        self.inlines(inlines);
        let _ = write!(self.out, "</{tag}>");
    }

    fn inline(&mut self, inline: &Inline) {
        match inline {
            Inline::Text(text) => {
                let text = encode_safe(&replace_emojis(text)).replace('\n', "<br>\n");
                self.out.push_str(&text);
            }
            Inline::Emph(inner) => self.wrapped("em", inner),
            Inline::Strong(inner) => self.wrapped("strong", inner),
            Inline::Strike(inner) => self.wrapped("del", inner),
            Inline::Highlight(inner) => self.wrapped("mark", inner),
            Inline::Underline(inner) => self.wrapped("u", inner),
            Inline::Kbd(inner) => self.wrapped("kbd", inner),
            Inline::Super(inner) => self.wrapped("sup", inner),
            Inline::Sub(inner) => self.wrapped("sub", inner),
            Inline::Code(code) => {
                let _ = write!(self.out, "<code>{}</code>", encode_safe(code));
            }
            Inline::Math { tex, display } => {
                self.out.push_str(if *display {
                    "<span class=\"math-display\">"
                } else {
                    "<span class=\"math-inline\">"
                });
                self.math(tex, *display);
                self.out.push_str("</span>");
            }
            Inline::Link { inlines, url } => {
                let _ = write!(self.out, "<a href=\"{}\">", encode_safe(url));
                if inlines.is_empty() {
                    self.out.push_str(&encode_safe(url));
                } else {
                    self.inlines(inlines);
                }
                self.out.push_str("</a>");
            }
            Inline::WikiLink { target, label } => {
                let text = if label.trim().is_empty() {
                    target.strip_prefix('#').unwrap_or(target)
                } else {
                    label
                };
                let _ = write!(
                    self.out,
                    "<a href=\"{}\">{}</a>",
                    encode_safe(&wiki_href(target)),
                    encode_safe(text)
                );
            }
            Inline::Image {
                alt,
                url,
                title,
                width,
                height,
            } => self.image(alt, url, title.as_deref(), *width, *height),
            Inline::WikiEmbed { target, label } => {
                let text = if label.trim().is_empty() {
                    target
                } else {
                    label
                };
                let _ = write!(
                    self.out,
                    "<span class=\"embed\">Embedded note: {}</span>",
                    encode_safe(text)
                );
            }
            Inline::FootnoteRef { label, number } => {
                let mark = if *number > 0 {
                    number.to_string()
                } else {
                    encode_safe(label)
                };
                let _ = write!(self.out, "<sup><a href=\"#fn-{mark}\">{mark}</a></sup>");
            }
            Inline::Tag(tag) => {
                let _ = write!(self.out, "<span class=\"tag\">#{}</span>", encode_safe(tag));
            }
            Inline::Citation(cite) => {
                let _ = write!(
                    self.out,
                    "<span class=\"citation\">[{}]</span>",
                    encode_safe(cite)
                );
            }
            Inline::Abbr { text, title } => {
                let _ = write!(
                    self.out,
                    "<abbr title=\"{}\">{}</abbr>",
                    encode_safe(title),
                    encode_safe(text)
                );
            }
        }
    }

    /// Local images are embedded; one that cannot be read becomes its alt text.
    fn image(
        &mut self,
        alt: &str,
        url: &str,
        title: Option<&str>,
        width: Option<f32>,
        height: Option<f32>,
    ) {
        let Some(source) = image_source(url, self.base_dir) else {
            self.out.push_str(&encode_safe(alt));
            return;
        };
        let _ = write!(
            self.out,
            "<img src=\"{}\" alt=\"{}\"",
            encode_safe(&source),
            encode_safe(alt)
        );
        if let Some(title) = title.filter(|title| !title.trim().is_empty()) {
            let _ = write!(self.out, " title=\"{}\"", encode_safe(title));
        }
        for (name, value) in [("width", width), ("height", height)] {
            if let Some(value) = value {
                let _ = write!(self.out, " {name}=\"{}\"", value.round());
            }
        }
        self.out.push('>');
    }

    /// Typesets a formula, or prints its source if that fails.
    fn math(&mut self, tex: &str, display: bool) {
        let alt = encode_safe(tex.trim());
        let image = if tex.chars().count() > MAX_FORMULA_CHARS {
            None
        } else {
            self.font
                .get_or_insert_with(|| latex_rust::MathFont::stix_two_math().ok())
                .as_ref()
                .and_then(|font| math_img(tex, display, font))
        };
        match image {
            Some((uri, width)) => {
                let _ = write!(
                    self.out,
                    "<img src=\"{uri}\" alt=\"{alt}\" width=\"{width}\">"
                );
            }
            None => self.out.push_str(&alt),
        }
    }
}

/// CSS class and default title of a callout.
fn callout_names(kind: AlertKind) -> (&'static str, &'static str) {
    match kind {
        AlertKind::Note => ("note", "Note"),
        AlertKind::Tip => ("tip", "Tip"),
        AlertKind::Important => ("important", "Important"),
        AlertKind::Warning => ("warning", "Warning"),
        AlertKind::Caution => ("caution", "Caution"),
        AlertKind::Question => ("question", "Question"),
        AlertKind::Success => ("success", "Success"),
        AlertKind::Failure => ("failure", "Failure"),
        AlertKind::Danger => ("danger", "Danger"),
        AlertKind::Bug => ("bug", "Bug"),
        AlertKind::Example => ("example", "Example"),
        AlertKind::Quote => ("quote", "Quote"),
    }
}

/// Class of a fenced div: `warning` for `::: warning` and `::: {#id .warning}`.
fn div_class(info: &str) -> &str {
    let info = info.trim();
    match info.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
        Some(attributes) => attributes
            .split_whitespace()
            .find_map(|token| token.strip_prefix('.')),
        None => info.split_whitespace().next(),
    }
    .unwrap_or("div")
}

/// Link target of `[[Page]]`, `[[#Heading]]` or `[[Page#Heading]]`.
fn wiki_href(target: &str) -> String {
    let (page, heading) = match target.split_once('#') {
        Some((page, heading)) => (page, Some(heading)),
        None => (target, None),
    };
    let mut href = String::new();
    if !page.is_empty() {
        href = page.to_lowercase().replace(' ', "-") + ".html";
    }
    if let Some(heading) = heading {
        href.push('#');
        href.push_str(&parser::heading_slug(heading));
    }
    href
}

/// Renders a Mermaid diagram as an `<img>`; `None` if it cannot be drawn.
fn mermaid_img(source: &str) -> Option<String> {
    let svg = crate::diagram::render_blocking(source, mermaid_svg::Theme::default())?;
    // 2x for crisp print output, capped to a sane pixmap size.
    let raster = crate::svg::rasterize(&svg, 2.0, 2400.0)?;
    let png = raster.pixmap.encode_png().ok()?;
    Some(format!(
        "<img src=\"data:image/png;base64,{}\" alt=\"Mermaid diagram\" width=\"{}\">",
        base64_encode(&png),
        raster.width.round().max(1.0) as u32
    ))
}

/// What to put into `src`: remote and `data:` URLs as they are, local files as
/// data URIs. `None` for files that cannot be read.
///
/// Relative and root-relative (`/a.png`) paths are taken from the document
/// folder, as in the preview. Files on network shares are not opened.
fn image_source<'a>(url: &'a str, base_dir: Option<&Path>) -> Option<Cow<'a, str>> {
    if crate::links::is_remote_url(url) || url.starts_with("data:") {
        return Some(Cow::Borrowed(url));
    }
    if crate::links::is_network_path(url) {
        return None;
    }
    let base_dir = base_dir?;
    let read = |name: &str| read_image_as_data_uri(&base_dir.join(name.trim_start_matches('/')));
    read(url)
        .or_else(|| read(&crate::links::percent_decode(url)))
        .map(Cow::Owned)
}

/// Resolves the images in a raw HTML block like Markdown images.
fn resolve_html_images(html: &str, base_dir: Option<&Path>) -> String {
    static IMG_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?is)<img\b[^>]*>").unwrap());
    static ATTR_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?is)(\s)(src|alt)\s*=\s*(?:"([^"]*)"|'([^']*)')"#).unwrap()
    });
    let attribute = |tag: &str, name: &str| {
        ATTR_RE
            .captures_iter(tag)
            .find(|caps| caps[2].eq_ignore_ascii_case(name))
            .and_then(|caps| caps.get(3).or(caps.get(4)))
            .map(|value| value.as_str().to_owned())
    };
    IMG_RE
        .replace_all(html, |caps: &Captures| {
            let tag = &caps[0];
            let source = attribute(tag, "src");
            match source
                .as_deref()
                .and_then(|url| image_source(url, base_dir))
            {
                Some(uri) => ATTR_RE
                    .replace_all(tag, |caps: &Captures| {
                        if caps[2].eq_ignore_ascii_case("src") {
                            format!("{}src=\"{uri}\"", &caps[1])
                        } else {
                            caps[0].to_string()
                        }
                    })
                    .into_owned(),
                None => attribute(tag, "alt").unwrap_or_default(),
            }
        })
        .into_owned()
}

/// Sanitizer policy for the printed HTML: the reference implementation's tags
/// and attributes plus the elements this pipeline emits.
static SANITIZER: LazyLock<SanitizerBuilder<'static>> = LazyLock::new(|| {
    let mut builder = SanitizerBuilder::new();
    builder
        .add_tags(&[
            "table", "thead", "tbody", "tr", "th", "td", "input", "details", "summary", "img",
            "abbr",
        ])
        .add_tag_attributes("abbr", &["title"])
        .add_tag_attributes("input", &["type", "checked"])
        .add_tag_attributes("code", &["class"])
        .add_tag_attributes("span", &["class"])
        .add_tag_attributes("div", &["class"])
        .add_tag_attributes("details", &["class", "open"])
        .add_tag_attributes("summary", &["class"])
        .add_tag_attributes("img", &["src", "alt", "width", "height", "class"])
        .add_tag_attributes("p", &["class"])
        .add_tag_attributes("li", &["class"])
        .add_tag_attributes("th", &["class"])
        .add_tag_attributes("td", &["class"])
        // Targets of heading and footnote links.
        .add_generic_attributes(&["id"])
        .add_url_schemes(&["data"]);
    builder
});

// ---------------------------------------------------------------------------
// Print template (ported from the reference implementation)
// ---------------------------------------------------------------------------

/// Escapes `&`, `<`, `>`, `"` and `'` for HTML text and attribute values.
fn encode_safe(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#x27;"),
            c => out.push(c),
        }
    }
    out
}

/// The `.markdown-body` content styles from the reference implementation
/// (light theme values inlined, verbatim classes) plus its `@media print`
/// block (sized headings, break rules, black links).
const MARKDOWN_BODY_CSS: &str = r##"
  .markdown-body { color: #1a1a1a; }
  .markdown-body h1 { font-size: 2em; font-weight: 600; margin: 1em 0 0.5em; padding-bottom: 0.3em; border-bottom: 1px solid #e0e0e0; }
  .markdown-body h2 { font-size: 1.5em; font-weight: 600; margin: 1em 0 0.5em; padding-bottom: 0.3em; border-bottom: 1px solid #e0e0e0; }
  .markdown-body h3 { font-size: 1.25em; font-weight: 600; margin: 1em 0 0.5em; }
  .markdown-body h4 { font-size: 1em; font-weight: 600; margin: 1em 0 0.5em; }
  .markdown-body h5, .markdown-body h6 { font-size: 0.875em; font-weight: 600; margin: 1em 0 0.5em; }
  .markdown-body p { margin: 0 0 1em; }
  .markdown-body a { color: #0366d6; text-decoration: none; }
  .markdown-body strong { font-weight: 600; }
  .markdown-body em { font-style: italic; }
  .markdown-body blockquote { margin: 0 0 1em; padding: 0.5em 1em; color: #1a1a1a; opacity: 0.8; border-left: 0.25em solid #e0e0e0; background: #f1f5f9; }
  .markdown-body code { background: #f6f8fa; padding: 0.2em 0.4em; border-radius: 3px; font-size: 0.875em; font-family: 'SF Mono', 'SFMono-Regular', 'Ubuntu Sans Mono', 'Ubuntu Mono', 'Cascadia Mono', 'Consolas', 'DejaVu Sans Mono', Menlo, Consolas, monospace; }
  .markdown-body pre { background: #f6f8fa; padding: 16px; border-radius: 6px; margin: 0 0 1em; }
  .markdown-body pre code { background: none; padding: 0; font-size: 0.85em; line-height: 1.6; }
  .markdown-body ul, .markdown-body ol { margin: 0 0 1em; padding-left: 2em; }
  .markdown-body li { margin: 0.25em 0; }
  .markdown-body li > ul, .markdown-body li > ol { margin: 0.25em 0 0; }
  .markdown-body input[type="checkbox"] { display: inline-block; margin: 0 0.5em 0 0; }
  .markdown-body table { border-collapse: collapse; width: 100%; margin: 0 0 1em; }
  .markdown-body th, .markdown-body td { border: 1px solid #e0e0e0; padding: 6px 13px; text-align: left; }
  .markdown-body th { font-weight: 600; background: #f6f8fa; }
  .markdown-body .align-center { text-align: center; }
  .markdown-body .align-right { text-align: right; }
  .markdown-body .center { text-align: center; }
  .markdown-body mark { background: #fff3a3; padding: 0 0.15em; }
  .markdown-body kbd { background: #f6f8fa; border: 1px solid #d0d7de; border-radius: 3px; padding: 0 0.35em; font-size: 0.85em; }
  .markdown-body sup, .markdown-body sub { font-size: 0.75em; line-height: 0; }
  .markdown-body dt { font-weight: 600; }
  .markdown-body dd { margin: 0 0 0.75em 1.5em; }
  .markdown-body tr:nth-child(2n) { background: #f6f8fa; }
  .markdown-body img { max-width: 100%; height: auto; border-radius: 4px; }
  .markdown-body hr { border: none; border-top: 1px solid #e0e0e0; margin: 2em 0; }
  .markdown-body .footnote-definition { font-size: 0.85em; opacity: 0.8; margin-top: 0.5em; }
  .markdown-body .footnote-definition sup { font-weight: 600; margin-right: 0.4em; }
  .markdown-body .footnote-definition > sup + p { display: inline; }
  .markdown-body .footnote-definition a[href^="#fnref"] { text-decoration: none; font-weight: 600; }
  .callout { margin: 1em 0; padding: 1em; border-radius: 6px; border-left: 4px solid; }
  .callout.note { background: #dbeafe; border-color: #3b82f6; }
  .callout.tip { background: #d1fae5; border-color: #10b981; }
  .callout.warning { background: #fef3c7; border-color: #f59e0b; }
  .callout.caution { background: #fee2e2; border-color: #ef4444; }
  .callout.important, .callout.example { background: #ede9fe; border-color: #8b5cf6; }
  .callout.question { background: #fef3c7; border-color: #f59e0b; }
  .callout.success { background: #d1fae5; border-color: #10b981; }
  .callout.failure, .callout.danger, .callout.bug { background: #fee2e2; border-color: #ef4444; }
  .callout.quote { background: #f1f5f9; border-color: #94a3b8; }
  .callout summary { cursor: pointer; font-weight: 600; margin-bottom: 0.5em; outline: none; }
  .fenced-div { margin: 1em 0; padding: 0.75em 1em; border-radius: 6px; border-left: 4px solid #94a3b8; background: #f8fafc; }
  .fenced-div.warning, .fenced-div.caution, .fenced-div.danger { border-color: #f59e0b; background: #fffbeb; }
  .fenced-div.tip, .fenced-div.success { border-color: #10b981; background: #ecfdf5; }
  .fenced-div.important { border-color: #8b5cf6; background: #f5f3ff; }
  .tag { color: #0366d6; background: #eef6ff; border-radius: 3px; padding: 0 3px; }
  .toc { margin: 1em 0; padding: 0.75em 1em; background: #f8fafc; border: 1px solid #e2e8f0; border-radius: 6px; }
  .toc ul { margin: 0.5em 0 0; padding-left: 1.5em; }
  .toc .toc-level-2 { margin-left: 1em; }
  .toc .toc-level-3 { margin-left: 2em; }
  .media { margin: 1em 0; padding: 0.6em 0.8em; background: #f6f8fa; border-radius: 6px; }
  .citation { color: #57606a; font-style: italic; }
  .embed { color: #57606a; background: #f6f8fa; border: 1px solid #e0e0e0; border-radius: 3px; padding: 0 4px; }
  abbr { text-decoration: none; border-bottom: 1px dotted #94a3b8; }
  .math-inline { color: #0366d6; }
  .math-inline img { vertical-align: middle; }
  .math-display { display: block; margin: 1em 0; text-align: center; padding: 0.5em 0; }
  .math-display img, .mermaid img { max-width: 100%; height: auto; }
  .mermaid { margin: 1em 0; text-align: center; }
"##;

/// The print media block from the reference implementation, with one
/// deliberate pagination fix: tables may break across pages (`table` is not
/// `page-break-inside: avoid`) and the header repeats via
/// `table-header-group`; rows themselves stay intact. Keeping whole tables
/// together produced nearly empty pages in front of long tables.
const PRINT_CSS: &str = r#"
  @media print {
    body { background: white !important; color: black !important; }
    .markdown-body { font-size: 10pt; line-height: 1.25; }
    h1 { font-size: 16pt !important; }
    h2 { font-size: 13pt !important; }
    h3 { font-size: 11pt !important; }
    img, svg { max-width: 100% !important; page-break-inside: avoid; height: auto !important; }
    a { color: black !important; text-decoration: underline; }
    /* Long tables must be allowed to split across pages: forcing the whole
       table to stay on one page leaves nearly empty pages in front of it.
       Rows stay intact and the header repeats via table-header-group. */
    table { page-break-inside: auto; }
    thead { display: table-header-group; }
    tr { page-break-inside: avoid; }
    pre, blockquote, .callout { page-break-inside: avoid; }
    h1, h2, h3 { page-break-after: avoid; }
  }
"#;

/// Escapes `s` for a double-quoted CSS string inside `<style>`: backslashes,
/// quotes and control characters are escaped, and `<` so the value cannot
/// close the `<style>` element. Unlike [`encode_safe`], HTML entities would
/// print literally here.
fn css_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '<' => out.push_str("\\3C "),
            c if c.is_control() => out.push_str(&format!("\\{:X} ", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// Builds the complete print document — the ported union of the reference implementation's
/// `pdf_export.rs` template (A4 page setup, footer with
/// `filename - Page n of m` counters) and its print `.markdown-body` styles.
///
/// `markdown_html` is sanitized body HTML (see [`render_markdown`]).
fn prepare_print_html(markdown_html: &str, filename: &str) -> String {
    let escaped_filename = encode_safe(filename);
    let css_filename = css_string(filename);
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>{escaped_filename}</title>
<style>
@page {{
  size: A4;
  margin: 2cm 2cm 2.5cm 2cm;
  @bottom-center {{
    content: "{css_filename} - Page " counter(page) " of " counter(pages);
    font-size: 7pt;
    color: #666;
  }}
}}
body {{
  font-family: -apple-system, BlinkMacSystemFont, 'SF Pro Text', 'Segoe UI', 'Ubuntu Sans', 'Ubuntu', 'Noto Sans', 'DejaVu Sans', Helvetica, Arial, sans-serif;
  line-height: 1.5;
  font-size: 10pt;
  color: #1a1a1a;
}}
{MARKDOWN_BODY_CSS}
{PRINT_CSS}
</style>
</head>
<body>
<div class="markdown-body">
{markdown_html}
</div>
</body>
</html>"#,
        escaped_filename = escaped_filename,
        css_filename = css_filename,
        MARKDOWN_BODY_CSS = MARKDOWN_BODY_CSS,
        PRINT_CSS = PRINT_CSS,
        markdown_html = markdown_html
    )
}

// ---------------------------------------------------------------------------
// Public API used by export.rs
// ---------------------------------------------------------------------------

/// Renders the raw Markdown source into the complete print HTML document.
///
/// `base_dir` is the folder containing the source file, used for relative
/// image resolution (data URIs); without it local images become their alt
/// text. `filename` labels the running footer.
pub fn print_html_for(markdown: &str, base_dir: Option<&Path>, filename: &str) -> String {
    let body = render_markdown(markdown, base_dir);
    prepare_print_html(&body, filename)
}

// ---------------------------------------------------------------------------
// Tests (ported assertions from the reference implementation's render_markdown tests plus
// template coverage)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_renders_header() {
        let input = "# Header";
        assert_eq!(
            render_markdown(input, None),
            "<h1 id=\"header\">Header</h1>\n"
        );
    }

    /// Mermaid fences are laid out and rasterized for the PDF instead of
    /// being exported as source code.
    #[test]
    fn it_typesets_mermaid_fences() {
        let input = "```mermaid\ngraph TD;\n    A-->B;\n```";
        let output = render_markdown(input, None);
        assert!(
            output.contains("class=\"mermaid\""),
            "expected a mermaid image block: {output}"
        );
        assert!(output.contains("data:image/png;base64,"));
        assert!(!output.contains("language-mermaid"));
    }

    #[test]
    fn it_sanitizes_xss() {
        let input = "<script>alert('xss')</script>";
        assert!(!render_markdown(input, None).contains("<script>"));
    }

    #[test]
    fn it_renders_tables() {
        let input = " | Header |\n | --- |\n | Cell |";
        assert_eq!(
            render_markdown(input, None),
            "<table><thead><tr><th>Header</th></tr></thead><tbody>\n<tr><td>Cell</td></tr>\n</tbody></table>\n"
        );
    }

    #[test]
    fn it_renders_task_lists() {
        let input = "- [x] Done\n- [ ] Pending";
        assert_eq!(
            render_markdown(input, None),
            "<ul>\n<li><input type=\"checkbox\" checked=\"\">\nDone</li>\n<li><input type=\"checkbox\">\nPending</li>\n</ul>\n"
        );
    }

    #[test]
    fn it_resolves_wikilinks() {
        let input = "[[My Document]]";
        assert_eq!(
            render_markdown(input, None),
            "<p><a href=\"my-document.html\" rel=\"noopener noreferrer\">My Document</a></p>\n"
        );
    }

    #[test]
    fn it_renders_fenced_divs_and_admonitions() {
        let output = render_markdown("::: warning\n**Careful** here.\n:::\n", None);
        assert!(output.contains("fenced-div warning"));
        assert!(output.contains("<strong>Careful</strong>"));

        let output = render_markdown("!!! note \"Custom\"\n    Body text.\n", None);
        assert!(output.contains("class=\"callout note\""));
        assert!(output.contains("Custom"));
    }

    #[test]
    fn it_renders_toc() {
        let output = render_markdown("[TOC]\n\n# One\n\n## Two\n", None);
        assert!(output.contains("class=\"toc\""));
        assert!(output.contains("<a href=\"#one\""));
        assert!(output.contains("<h1 id=\"one\">One</h1>"));
        assert!(output.contains("<li class=\"toc-level-2\"><a href=\"#two\""));
    }

    #[test]
    fn it_renders_tags_and_citations() {
        let output = render_markdown("Tag #project and cite [@doe2024].", None);
        assert!(output.contains("class=\"tag\""));
        assert!(output.contains("class=\"citation\""));
    }

    #[test]
    fn it_renders_emoji_shortcodes() {
        let output = render_markdown(":rocket: :heart: :thumbsup:", None);
        assert!(output.contains("🚀"));
        assert!(output.contains("❤"));
        assert!(output.contains("👍"));
    }

    /// Callouts become styled divs with a lowercase class.
    #[test]
    fn it_renders_callouts() {
        let output = render_markdown("> [!NOTE]\n> careful", None);
        assert!(output.contains("div class=\"callout note\""));
        assert!(output.contains("careful"));
    }

    /// A block directly after a callout must not be swallowed into the
    /// callout's HTML block (the reference implementation bug fixed here).
    #[test]
    fn it_keeps_fence_after_callout() {
        let output = render_markdown("> [!NOTE]\n> careful\n\n```rust\nfn main() {}\n```\n", None);
        assert!(
            output.contains("<pre><code class=\"language-rust\">"),
            "fence after callout was not rendered as code: {output}"
        );
    }

    /// Inline and display math are typeset to embedded PNGs (WeasyPrint has
    /// no JavaScript runtime).
    #[test]
    fn it_typesets_math_as_images() {
        let output = render_markdown("Value $E=mc^2$ inline.\n\n$$a + b$$\n", None);
        assert!(output.contains("class=\"math-inline\""));
        assert!(output.contains("class=\"math-display\""));
        assert_eq!(output.matches("data:image/png;base64,").count(), 2);
    }

    /// Display math may span multiple lines and use top-level row breaks.
    #[test]
    fn it_typesets_multiline_display_math() {
        let output = render_markdown("$$\na = b \\\\\n\\Rightarrow c = d\n$$\n", None);
        assert!(output.contains("class=\"math-display\""));
        assert!(output.contains("<img src=\"data:image/png;base64,"));
    }

    /// Scratch folder holding a stub `dot.png`, unique per test.
    fn image_test_dir(tag: &str) -> std::path::PathBuf {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir =
            std::env::temp_dir().join(format!("mdv-imgtest-{tag}-{}-{ts}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("dot.png"), b"\x89PNG-stub").unwrap();
        dir
    }

    /// Local image files are embedded as data URIs.
    #[test]
    fn it_resolves_local_images_as_data_uris() {
        let dir = image_test_dir("md");
        let output = render_markdown("![Alt](dot.png)", Some(&dir));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(output.contains("data:image/png;base64,"));
        assert!(output.contains("Alt"));
    }

    /// Raw `<img>` tags and root-relative paths resolve against the document
    /// folder, like Markdown images.
    #[test]
    fn html_and_root_relative_images_are_resolved() {
        let dir = image_test_dir("html");
        let output = render_markdown(
            "<img src=\"dot.png\" alt=\"A\">\n\n![B](/dot.png)",
            Some(&dir),
        );
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(output.matches("data:image/png;base64,").count(), 2);
        assert!(!output.contains("src=\"dot.png\""));
    }

    /// Missing or unresolvable local images show their alt text; remote
    /// images are left for WeasyPrint.
    #[test]
    fn missing_local_images_degrade_to_alt_text() {
        let dir = image_test_dir("missing");
        let output = render_markdown(
            "![Logo](missing.png)\n\n<img src=\"gone.png\" alt=\"Gone\">",
            Some(&dir),
        );
        let _ = std::fs::remove_dir_all(&dir);
        assert!(output.contains("Logo") && output.contains("Gone"));
        assert!(!output.contains("missing.png") && !output.contains("gone.png"));
        assert!(!output.contains("<img"));

        let without_folder = render_markdown("![Logo](dot.png)", None);
        assert_eq!(without_folder, "<p>Logo</p>\n");

        let remote = render_markdown("![R](https://example.com/a.png)", None);
        assert!(remote.contains("src=\"https://example.com/a.png\""));
    }

    /// `![[image.png]]` embeds an image; other embeds become a labelled span
    /// instead of a broken image.
    #[test]
    fn wiki_embeds_are_images_or_labelled_spans() {
        let dir = image_test_dir("wiki");
        let image = render_markdown("![[dot.png]]", Some(&dir));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(image.contains("data:image/png;base64,"));

        let note = render_markdown("![[Some Note]]", None);
        assert!(note.contains("<span class=\"embed\">Embedded note: Some Note</span>"));
        assert!(!note.contains("<img"));
    }

    /// Code (fenced and inline) is restored after the text passes, so tags,
    /// emoji and image syntax inside code stay literal.
    #[test]
    fn code_content_is_left_intact() {
        let dir = image_test_dir("code");
        let input = "Use `x = 1  # note` here.\n\n```\n![](dot.png) #tag :rocket:\n```\n";
        let output = render_markdown(input, Some(&dir));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(output.contains("<code>x = 1  # note</code>"));
        assert!(output.contains("![](dot.png) #tag :rocket:"));
        assert!(!output.contains("class=\"tag\""));
        assert!(!output.contains("data:image"));
    }

    /// `#` in a link destination is not a tag; a real `(#tag)` still is.
    #[test]
    fn link_destinations_are_not_tags() {
        let output = render_markdown("[text](#heading) and [[#Heading]] but (#tag) too", None);
        assert!(output.contains("href=\"#heading\""));
        assert_eq!(output.matches("class=\"tag\"").count(), 1);
    }

    /// Non-ASCII callout types must not panic and keep their full name.
    #[test]
    fn callout_with_non_ascii_type() {
        let output = render_markdown("> [!Éclair]\n> Body", None);
        assert!(output.contains("class=\"callout note\""), "{output}");
        assert!(output.contains("Éclair"));
    }

    /// Callout bodies are Markdown: emphasis and several paragraphs render.
    #[test]
    fn callout_bodies_render_as_markdown() {
        let output = render_markdown("> [!NOTE]\n> **bold** text\n>\n> Second paragraph.", None);
        assert!(output.contains("<strong>bold</strong> text"), "{output}");
        assert!(output.contains("<p>Second paragraph.</p>"));
    }

    /// `-` folds a callout closed and `+` opens it, as in the preview.
    #[test]
    fn callout_fold_markers() {
        let folded = render_markdown("> [!tip]-\n> Shown", None);
        assert!(
            folded.contains("<details class=\"callout tip\" open=\"open\"><summary>Tip</summary>")
        );
        let expanded = render_markdown("> [!tip]+\n> Shown", None);
        assert!(expanded.contains("<details class=\"callout tip\" open=\"open\">"));
    }

    /// Pandoc attribute blocks give the class from their `.class` token.
    #[test]
    fn fenced_div_attributes_yield_the_class() {
        let output = render_markdown("::: {#intro .warning}\nBody\n:::\n", None);
        assert!(output.contains("class=\"fenced-div warning\""), "{output}");
    }

    /// CRLF line endings must not hide the YAML frontmatter.
    #[test]
    fn crlf_input_strips_frontmatter() {
        let output = render_markdown("---\r\ntitle: X\r\n---\r\n# Hi\r\n", None);
        assert_eq!(output, "<h1 id=\"hi\">Hi</h1>\n");
    }

    /// The print template carries the A4 page rule, the footer counters and
    /// the markdown-body styles.
    #[test]
    fn print_template_structure() {
        let html = prepare_print_html("<p>content</p>", "test.md");
        assert!(html.starts_with("<!DOCTYPE html>"));
        assert!(html.contains("@page"));
        assert!(html.contains("counter(pages)"));
        assert!(html.contains("\"test.md - Page \" counter(page)"));
        assert!(html.contains("class=\"markdown-body\""));
        assert!(html.contains("<p>content</p>"));
    }

    /// The footer label is CSS-escaped inside the `content` string (no HTML
    /// entities), and the `<title>` is HTML-escaped.
    #[test]
    fn print_template_escapes_filename() {
        let html = prepare_print_html("x", "a&\"\\b.md");
        assert!(html.contains(r#"<title>a&amp;&quot;\b.md</title>"#));
        assert!(html.contains(r#"content: "a&\"\\b.md - Page " counter(page)"#));
    }

    #[test]
    fn css_string_escapes_quotes_backslashes_and_newlines() {
        assert_eq!(css_string("a\"b\\c\nd<"), "a\\\"b\\\\c\\A d\\3C ");
    }

    /// End-to-end: raw markdown → print document.
    #[test]
    fn print_html_for_end_to_end() {
        let html = print_html_for("# T\n\n| A | B |\n| - | - |\n| 1 | 2 |\n", None, "doc.md");
        assert!(html.contains("<h1 id=\"t\">T</h1>"));
        assert!(html.contains("<td>1</td>"));
        assert!(html.contains("doc.md"));
    }

    /// Preview and PDF read a document the same way. Each of these was printed
    /// differently while the PDF had its own Markdown rules.
    #[test]
    fn the_pdf_reads_markdown_like_the_preview() {
        for (markdown, expected) in [
            ("Es kostet $5 heute und $10 morgen.", "$5 heute und $10"),
            (r"\$5 und \$6", "$5 und $6"),
            ("~~weg~~", "<del>weg</del>"),
            (
                "==hell== H~2~O x^2^",
                "<mark>hell</mark> H<sub>2</sub>O x<sup>2</sup>",
            ),
            (
                "~~~sh\necho $A und $B [[x]] :tv:\n~~~",
                "echo $A und $B [[x]] :tv:",
            ),
            ("Text\n\n    echo $A und $B", "echo $A und $B"),
            ("Term\n: Def", "<dt>Term</dt>"),
            (
                "|a|b|\n|:-:|--:|\n|1|2|",
                "<td class=\"align-center\">1</td><td class=\"align-right\">2</td>",
            ),
            ("a<br>b", "a<br>\nb"),
            ("`:tv:`", "<code>:tv:</code>"),
        ] {
            let output = render_markdown(markdown, None);
            assert!(output.contains(expected), "{markdown:?} gave {output}");
        }
    }

    #[test]
    fn hidden_text_is_not_printed() {
        let output = render_markdown(
            "+++\ntitle = \"x\"\n+++\n\nsichtbar %%geheim%% ende\n",
            None,
        );
        assert!(
            !output.contains("title") && !output.contains("geheim"),
            "{output}"
        );
        assert!(output.contains("sichtbar"));
    }

    /// Footnotes and headings are link targets, also in the sanitized HTML.
    #[test]
    fn internal_links_have_a_target() {
        let output = render_markdown("[go](#ziel) a[^n]\n\n## Ziel\n\n[^n]: note\n", None);
        for expected in [
            "href=\"#ziel\"",
            "<h2 id=\"ziel\">",
            "href=\"#fn-1\"",
            "id=\"fn-1\"",
        ] {
            assert!(output.contains(expected), "{expected} missing in {output}");
        }
    }

    #[test]
    fn image_paths_with_spaces_and_parentheses_are_embedded() {
        let dir = crate::files::test_dir("pdf-images");
        for name in ["a b.png", "c(1).png", "100%25.png"] {
            std::fs::write(dir.join(name), b"\x89PNG\r\n\x1a\n").unwrap();
        }
        for markdown in [
            "![x](a%20b.png)",
            "![x](<a b.png>)",
            "![x](c(1).png)",
            "![x](/a%20b.png)",
            "![x](100%25.png)",
            "<div><img alt='x' src='a b.png'></div>",
        ] {
            let output = render_markdown(markdown, Some(&dir));
            assert!(
                output.contains("data:image/png;base64,"),
                "{markdown}: {output}"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn network_images_are_not_opened() {
        for url in ["//server/share/a.png", "file://server/a.png"] {
            assert_eq!(image_source(url, Some(Path::new("/"))), None, "{url}");
        }
    }

    /// A diagram that cannot be drawn is printed as source, without delay.
    #[test]
    fn runaway_diagrams_are_printed_as_source() {
        let source = "gantt\n section S\n a :a1, 2024-01-01, 999999999999d";
        let output = render_markdown(&format!("```mermaid\n{source}\n```\n"), None);
        assert!(output.contains("language-mermaid"), "{output}");
    }
}
