//! Page items and pure-Rust light-preview page renderer for the Markdown print dialog.
//! Uses `pulldown-cmark`, `resvg`/`usvg`, `tiny-skia`, and `image`. No widgets and no network.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use resvg::tiny_skia::{self, Pixmap, Transform};
use resvg::usvg::{self, fontdb};

use super::paths::{remote_md_image, resolve_md_image};
use super::syntax::{inlines_plain, parse_markdown, MdAlign, MdBlock, MdInline, MdListItem};
use crate::preview::decode::{raster_header, raster_rgba, RasterHeader};
use crate::preview::media::{self, PreviewKind};
use crate::preview::svg_raster::{self, SvgFetcher, SvgRaster};

pub const PRINT_MARGIN_PT: f64 = 36.0;
const PRINT_SCALE: f32 = 3.0;
const BASE_FONT_PT: f32 = 10.5;
const CODE_FONT_PT: f32 = 9.0;
const TABLE_FONT_PT: f32 = 9.5;

const INK_BODY: &str = "#333338";
const INK_QUOTE: &str = "#636368";
const INK_MUTED: &str = "#737376";
const INK_LINK: &str = "#0461be";
const INK_CODE: &str = "#c64600";
const INK_RULE: &str = "#e0e0e1";
const INK_TABLE_BORDER: &str = "#d5d5d7";
const INK_TABLE_HEADER_BG: &str = "#f2f2f4";
const INK_FENCE_BG: &str = "#f6f6f7";
const INK_CHIP_BG: (u8, u8, u8) = (0xec, 0xec, 0xed);
const INK_QUOTE_BAR: &str = "#d1d1d2";
const INK_TIP: &str = "#007c3d";
const INK_WARNING: &str = "#905400";
const INK_CAUTION: &str = "#c30000";

/// One inline piece. A link or code span stays separate so the page can
/// color it. This struct has no widgets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MdPrintPiece {
    Text(String),
    Code(String),
    Link(String),
}

/// One structured item the print dialog can place.
/// An image is included only after the worktree jail accepts it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MdPrintItem {
    Heading {
        level: u8,
        text: String,
    },
    Paragraph(Vec<MdPrintPiece>),
    Task {
        checked: bool,
        text: String,
    },
    Bullet {
        ordered: bool,
        number: u32,
        text: String,
    },
    Table {
        header: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    Alert {
        title: String,
        body: Vec<MdPrintItem>,
    },
    /// Fence info string and source. `mermaid` stays a label, not a picture.
    Fence {
        label: String,
        body: String,
    },
    Footnote {
        label: String,
        body: Vec<MdPrintItem>,
    },
    Quote(Vec<MdPrintItem>),
    /// Path relative to the worktree. A target outside the jail is omitted.
    Image {
        rel: PathBuf,
    },
    Rule,
}

/// Paper size preset for Markdown printing (in points, `72 pt = 1 in`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PrintPaper {
    #[default]
    Letter,
    A4,
    Legal,
}

impl PrintPaper {
    pub const ALL: [Self; 3] = [Self::Letter, Self::A4, Self::Legal];

    #[must_use]
    pub const fn portrait_points(self) -> (f64, f64) {
        match self {
            Self::Letter => (612.0, 792.0),
            Self::A4 => (595.28, 841.89),
            Self::Legal => (612.0, 1008.0),
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Letter => "US Letter (8.5 × 11 in)",
            Self::A4 => "A4 (210 × 297 mm)",
            Self::Legal => "US Legal (8.5 × 14 in)",
        }
    }

    #[must_use]
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Letter => "US Letter",
            Self::A4 => "A4",
            Self::Legal => "US Legal",
        }
    }

    #[must_use]
    pub const fn index(self) -> u32 {
        match self {
            Self::Letter => 0,
            Self::A4 => 1,
            Self::Legal => 2,
        }
    }

    #[must_use]
    pub const fn from_index(idx: u32) -> Self {
        match idx {
            1 => Self::A4,
            2 => Self::Legal,
            _ => Self::Letter,
        }
    }
}

/// Page orientation preset for Markdown printing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PrintOrientation {
    #[default]
    Portrait,
    Landscape,
}

impl PrintOrientation {
    pub const ALL: [Self; 2] = [Self::Portrait, Self::Landscape];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Portrait => "Portrait",
            Self::Landscape => "Landscape",
        }
    }

    #[must_use]
    pub const fn index(self) -> u32 {
        match self {
            Self::Portrait => 0,
            Self::Landscape => 1,
        }
    }

    #[must_use]
    pub const fn from_index(idx: u32) -> Self {
        match idx {
            1 => Self::Landscape,
            _ => Self::Portrait,
        }
    }
}

/// Page margin preset for Markdown printing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PrintMargins {
    Narrow,
    #[default]
    Normal,
    Wide,
}

impl PrintMargins {
    pub const ALL: [Self; 3] = [Self::Narrow, Self::Normal, Self::Wide];

    #[must_use]
    pub const fn points(self) -> f32 {
        match self {
            Self::Narrow => 18.0,
            Self::Normal => PRINT_MARGIN_PT as f32,
            Self::Wide => 54.0,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Narrow => "Narrow (0.25 in)",
            Self::Normal => "Normal (0.50 in)",
            Self::Wide => "Wide (0.75 in)",
        }
    }

    #[must_use]
    pub const fn index(self) -> u32 {
        match self {
            Self::Narrow => 0,
            Self::Normal => 1,
            Self::Wide => 2,
        }
    }

    #[must_use]
    pub const fn from_index(idx: u32) -> Self {
        match idx {
            0 => Self::Narrow,
            2 => Self::Wide,
            _ => Self::Normal,
        }
    }
}

/// Font scale preset for Markdown printing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PrintScale {
    Percent80,
    Percent90,
    #[default]
    Percent100,
    Percent110,
    Percent125,
}

impl PrintScale {
    pub const ALL: [Self; 5] = [
        Self::Percent80,
        Self::Percent90,
        Self::Percent100,
        Self::Percent110,
        Self::Percent125,
    ];

    #[must_use]
    pub const fn factor(self) -> f32 {
        match self {
            Self::Percent80 => 0.80,
            Self::Percent90 => 0.90,
            Self::Percent100 => 1.00,
            Self::Percent110 => 1.10,
            Self::Percent125 => 1.25,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Percent80 => "80%",
            Self::Percent90 => "90%",
            Self::Percent100 => "100%",
            Self::Percent110 => "110%",
            Self::Percent125 => "125%",
        }
    }

    #[must_use]
    pub const fn index(self) -> u32 {
        match self {
            Self::Percent80 => 0,
            Self::Percent90 => 1,
            Self::Percent100 => 2,
            Self::Percent110 => 3,
            Self::Percent125 => 4,
        }
    }

    #[must_use]
    pub const fn from_index(idx: u32) -> Self {
        match idx {
            0 => Self::Percent80,
            1 => Self::Percent90,
            3 => Self::Percent110,
            4 => Self::Percent125,
            _ => Self::Percent100,
        }
    }
}

/// Color mode for Markdown and text print output and PDF export.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PrintColorMode {
    #[default]
    Color,
    Grayscale,
    BlackAndWhite,
}

impl PrintColorMode {
    pub const ALL: [Self; 3] = [Self::Color, Self::Grayscale, Self::BlackAndWhite];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Color => "Color",
            Self::Grayscale => "Grayscale",
            Self::BlackAndWhite => "Black & White (Archival)",
        }
    }

    #[must_use]
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Color => "Color",
            Self::Grayscale => "Grayscale",
            Self::BlackAndWhite => "B&W",
        }
    }

    #[must_use]
    pub const fn index(self) -> u32 {
        match self {
            Self::Color => 0,
            Self::Grayscale => 1,
            Self::BlackAndWhite => 2,
        }
    }

    #[must_use]
    pub const fn from_index(idx: u32) -> Self {
        match idx {
            1 => Self::Grayscale,
            2 => Self::BlackAndWhite,
            _ => Self::Color,
        }
    }
}

/// Header and footer visibility flags. All four are enabled by default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeaderFooterSettings {
    pub show_header: bool,
    pub show_file_date: bool,
    pub show_print_date: bool,
    pub show_page_numbers: bool,
}

impl Default for HeaderFooterSettings {
    fn default() -> Self {
        Self {
            show_header: true,
            show_file_date: true,
            show_print_date: true,
            show_page_numbers: true,
        }
    }
}

/// Page setup options for the pure-Rust Markdown and text print layout engine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrintOptions {
    pub title: String,
    pub file_date: String,
    pub print_date: String,
    pub is_markdown: bool,
    pub paper: PrintPaper,
    pub orientation: PrintOrientation,
    pub margins: PrintMargins,
    pub scale: PrintScale,
    pub color_mode: PrintColorMode,
    pub show_header: bool,
    pub show_file_date: bool,
    pub show_print_date: bool,
    pub show_page_numbers: bool,
    pub include_front_matter: bool,
    pub print_backgrounds: bool,
    pub code_line_numbers: bool,
}

impl Default for PrintOptions {
    fn default() -> Self {
        let hf = HeaderFooterSettings::default();
        Self {
            title: String::new(),
            file_date: String::new(),
            print_date: String::new(),
            is_markdown: true,
            paper: PrintPaper::Letter,
            orientation: PrintOrientation::Portrait,
            margins: PrintMargins::Normal,
            scale: PrintScale::Percent100,
            color_mode: PrintColorMode::Color,
            show_header: hf.show_header,
            show_file_date: hf.show_file_date,
            show_print_date: hf.show_print_date,
            show_page_numbers: hf.show_page_numbers,
            include_front_matter: true,
            print_backgrounds: true,
            code_line_numbers: false,
        }
    }
}

impl PrintOptions {
    /// Page `(width_pt, height_pt)` in points (`72 pt = 1 in`).
    #[must_use]
    pub const fn page_dimensions(&self) -> (f64, f64) {
        let (w, h) = self.paper.portrait_points();
        match self.orientation {
            PrintOrientation::Portrait => (w, h),
            PrintOrientation::Landscape => (h, w),
        }
    }

    #[must_use]
    pub const fn header_footer(&self) -> HeaderFooterSettings {
        HeaderFooterSettings {
            show_header: self.show_header,
            show_file_date: self.show_file_date,
            show_print_date: self.show_print_date,
            show_page_numbers: self.show_page_numbers,
        }
    }

    pub fn set_header_footer(&mut self, hf: HeaderFooterSettings) {
        self.show_header = hf.show_header;
        self.show_file_date = hf.show_file_date;
        self.show_print_date = hf.show_print_date;
        self.show_page_numbers = hf.show_page_numbers;
    }

    #[must_use]
    pub fn header_footer_summary(&self) -> &'static str {
        let n = u8::from(self.show_header)
            + u8::from(self.show_file_date)
            + u8::from(self.show_print_date)
            + u8::from(self.show_page_numbers);
        match n {
            4 => "All 4 shown",
            3 => "3 of 4 shown",
            2 => "2 of 4 shown",
            1 => "1 of 4 shown",
            _ => "None shown",
        }
    }
}

/// Format a [`std::time::SystemTime`] as an ISO calendar date (`YYYY-MM-DD`).
#[must_use]
pub fn format_system_date(time: std::time::SystemTime) -> String {
    let secs = time
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Format a file's last-modified date (`Modified YYYY-MM-DD`) inside `workdir`, if readable.
#[must_use]
pub fn file_modified_date(workdir: Option<&Path>, file_rel: Option<&Path>) -> String {
    let (Some(workdir), Some(file_rel)) = (workdir, file_rel) else {
        return String::new();
    };
    let Ok(abs) = crate::workdir::jail_abs(workdir, file_rel) else {
        return String::new();
    };
    let Ok(meta) = std::fs::metadata(abs) else {
        return String::new();
    };
    let Ok(modified) = meta.modified() else {
        return String::new();
    };
    format!("Modified {}", format_system_date(modified))
}

/// Format today's print date (`Printed YYYY-MM-DD`).
#[must_use]
pub fn current_print_date() -> String {
    format!(
        "Printed {}",
        format_system_date(std::time::SystemTime::now())
    )
}

fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    (year as i32, month as u32, day as u32)
}

/// Embedded image placed on a rendered print page.
#[derive(Clone, Debug)]
pub struct MdPrintPlacedImage {
    pub width_px: u32,
    pub height_px: u32,
    pub rgba: Arc<Vec<u8>>,
    pub x_pt: f32,
    pub y_pt: f32,
    pub w_pt: f32,
    pub h_pt: f32,
}

/// One rendered print page: high-DPI preview RGBA8 pixels (`width_px` by `height_px`),
/// the preview SVG, placed images, and the vector marks used for PDF export.
#[derive(Clone, Debug)]
pub struct MdPrintPage {
    pub width_pt: f64,
    pub height_pt: f64,
    pub width_px: u32,
    pub height_px: u32,
    pub rgba: Vec<u8>,
    /// Preview SVG kept with the page. The raster is `rgba`; PDF export uses `draws`.
    #[allow(dead_code)]
    pub vector_svg: String,
    pub images: Vec<MdPrintPlacedImage>,
    pub color_mode: PrintColorMode,
    draws: Vec<PdfDraw>,
}

/// Walk the preview intermediate form into print items.
/// Remote and out-of-jail images are omitted. This does not open a socket.
#[must_use]
pub fn print_items(src: &str, workdir: Option<&Path>, file_rel: Option<&Path>) -> Vec<MdPrintItem> {
    let mut out = Vec::new();
    walk_blocks(&parse_markdown(src), workdir, file_rel, &mut out);
    out
}

fn walk_blocks(
    blocks: &[MdBlock],
    workdir: Option<&Path>,
    file_rel: Option<&Path>,
    out: &mut Vec<MdPrintItem>,
) {
    for block in blocks {
        match block {
            MdBlock::Heading {
                level, children, ..
            } => {
                out.push(MdPrintItem::Heading {
                    level: *level,
                    text: inlines_plain(children),
                });
            }
            MdBlock::Paragraph(children) => push_paragraph(children, workdir, file_rel, out),
            MdBlock::Quote(inner) => {
                let mut body = Vec::new();
                walk_blocks(inner, workdir, file_rel, &mut body);
                out.push(MdPrintItem::Quote(body));
            }
            MdBlock::Alert { kind, body } => {
                let mut nested = Vec::new();
                walk_blocks(body, workdir, file_rel, &mut nested);
                out.push(MdPrintItem::Alert {
                    title: kind.title().to_string(),
                    body: nested,
                });
            }
            MdBlock::List { ordered, items } => {
                push_list(*ordered, items, workdir, file_rel, out);
            }
            MdBlock::Code { language, body } => {
                // mermaid, geojson, topojson, stl, and math stay labeled source.
                out.push(MdPrintItem::Fence {
                    label: language.clone().unwrap_or_default(),
                    body: body.clone(),
                });
            }
            MdBlock::Table { header, rows, .. } => {
                out.push(MdPrintItem::Table {
                    header: header.iter().map(|cell| inlines_plain(cell)).collect(),
                    rows: rows
                        .iter()
                        .map(|row| row.iter().map(|cell| inlines_plain(cell)).collect())
                        .collect(),
                });
                for cell in header.iter().chain(rows.iter().flatten()) {
                    push_cell_images(cell, workdir, file_rel, out);
                }
            }
            MdBlock::Rule => out.push(MdPrintItem::Rule),
            MdBlock::FrontMatter { body } => out.push(MdPrintItem::Fence {
                label: "yaml".to_string(),
                body: body.clone(),
            }),
            MdBlock::FootnoteDef { label, children } => {
                let mut body = Vec::new();
                walk_blocks(children, workdir, file_rel, &mut body);
                out.push(MdPrintItem::Footnote {
                    label: label.clone(),
                    body,
                });
            }
        }
    }
}

fn push_list(
    ordered: bool,
    items: &[MdListItem],
    workdir: Option<&Path>,
    file_rel: Option<&Path>,
    out: &mut Vec<MdPrintItem>,
) {
    for (index, item) in items.iter().enumerate() {
        let mut children = Vec::new();
        walk_blocks(&item.blocks, workdir, file_rel, &mut children);
        let text = children
            .iter()
            .find_map(|child| match child {
                MdPrintItem::Paragraph(pieces) => Some(pieces_plain(pieces)),
                _ => None,
            })
            .unwrap_or_default();
        let number = u32::try_from(index.saturating_add(1)).unwrap_or(u32::MAX);
        if let Some(checked) = item.checked {
            out.push(MdPrintItem::Task { checked, text });
        } else {
            out.push(MdPrintItem::Bullet {
                ordered,
                number,
                text,
            });
        }
        for (at, child) in children.into_iter().enumerate() {
            if at == 0 && matches!(child, MdPrintItem::Paragraph(_)) {
                continue;
            }
            out.push(child);
        }
    }
}

fn push_paragraph(
    inlines: &[MdInline],
    workdir: Option<&Path>,
    file_rel: Option<&Path>,
    out: &mut Vec<MdPrintItem>,
) {
    let mut text = String::new();
    let mut pieces = Vec::new();
    push_inline_pieces(inlines, workdir, file_rel, out, &mut text, &mut pieces);
    flush_text(&mut text, &mut pieces);
    flush_pieces(&mut pieces, out);
}

fn push_inline_pieces(
    inlines: &[MdInline],
    workdir: Option<&Path>,
    file_rel: Option<&Path>,
    out: &mut Vec<MdPrintItem>,
    text: &mut String,
    pieces: &mut Vec<MdPrintPiece>,
) {
    for inline in inlines {
        match inline {
            MdInline::Image { src, .. } => {
                flush_text(text, pieces);
                flush_pieces(pieces, out);
                push_image(src, workdir, file_rel, out);
            }
            MdInline::Code(code) => {
                flush_text(text, pieces);
                pieces.push(MdPrintPiece::Code(code.clone()));
            }
            MdInline::Link { children, .. } => {
                flush_text(text, pieces);
                let label = inlines_plain(children);
                if !label.is_empty() {
                    pieces.push(MdPrintPiece::Link(label));
                }
            }
            MdInline::Emphasis(children)
            | MdInline::Strong(children)
            | MdInline::Strikethrough(children) => {
                push_inline_pieces(children, workdir, file_rel, out, text, pieces);
            }
            MdInline::SoftBreak => text.push(' '),
            MdInline::HardBreak => text.push('\n'),
            MdInline::Text(body) => text.push_str(body),
            MdInline::FootnoteRef(label) => text.push_str(label),
        }
    }
}

fn flush_text(text: &mut String, pieces: &mut Vec<MdPrintPiece>) {
    if text.is_empty() {
        return;
    }
    pieces.push(MdPrintPiece::Text(std::mem::take(text)));
}

fn flush_pieces(pieces: &mut Vec<MdPrintPiece>, out: &mut Vec<MdPrintItem>) {
    if pieces_blank(pieces) {
        pieces.clear();
        return;
    }
    out.push(MdPrintItem::Paragraph(std::mem::take(pieces)));
}

fn pieces_blank(pieces: &[MdPrintPiece]) -> bool {
    pieces.iter().all(
        |piece| matches!(piece, MdPrintPiece::Text(text) if text.chars().all(char::is_whitespace)),
    )
}

fn pieces_plain(pieces: &[MdPrintPiece]) -> String {
    let mut out = String::new();
    for piece in pieces {
        match piece {
            MdPrintPiece::Text(text) | MdPrintPiece::Code(text) | MdPrintPiece::Link(text) => {
                out.push_str(text);
            }
        }
    }
    out
}

fn push_cell_images(
    inlines: &[MdInline],
    workdir: Option<&Path>,
    file_rel: Option<&Path>,
    out: &mut Vec<MdPrintItem>,
) {
    for inline in inlines {
        if let MdInline::Image { src, .. } = inline {
            push_image(src, workdir, file_rel, out);
        }
    }
}

fn push_image(
    src: &str,
    workdir: Option<&Path>,
    file_rel: Option<&Path>,
    out: &mut Vec<MdPrintItem>,
) {
    let (Some(workdir), Some(file_rel)) = (workdir, file_rel) else {
        return;
    };
    let Some(abs) = resolve_md_image(workdir, file_rel, src) else {
        return;
    };
    let Ok(root) = crate::workdir::jail_abs(workdir, Path::new("")) else {
        return;
    };
    let Ok(rel) = abs.strip_prefix(&root) else {
        return;
    };
    if rel.as_os_str().is_empty() {
        return;
    }
    out.push(MdPrintItem::Image {
        rel: rel.to_path_buf(),
    });
}

struct PrintFonts {
    fontdb: Arc<fontdb::Database>,
    sans_reg: [f32; 95],
    sans_bold: [f32; 95],
    mono_reg: [f32; 95],
}

fn print_fonts() -> &'static PrintFonts {
    static FONTS: OnceLock<PrintFonts> = OnceLock::new();
    FONTS.get_or_init(|| {
        let mut db = fontdb::Database::new();
        for dir in [
            "/usr/share/fonts/truetype/dejavu",
            "/usr/share/fonts/truetype/liberation",
            "/usr/share/fonts/opentype/cantarell",
        ] {
            let path = Path::new(dir);
            if path.is_dir() {
                db.load_fonts_dir(path);
            }
        }
        if db.faces().next().is_none() {
            db.load_system_fonts();
        }
        db.set_sans_serif_family("DejaVu Sans");
        db.set_monospace_family("DejaVu Sans Mono");
        db.set_serif_family("DejaVu Serif");
        let fontdb = Arc::new(db);
        let sans_reg = measure_ascii_table(
            &fontdb,
            "DejaVu Sans, Liberation Sans, sans-serif",
            "normal",
        );
        let sans_bold =
            measure_ascii_table(&fontdb, "DejaVu Sans, Liberation Sans, sans-serif", "bold");
        let mono_reg = measure_ascii_table(
            &fontdb,
            "DejaVu Sans Mono, Liberation Mono, monospace",
            "normal",
        );
        PrintFonts {
            fontdb,
            sans_reg,
            sans_bold,
            mono_reg,
        }
    })
}

fn measure_ascii_table(fontdb: &Arc<fontdb::Database>, family: &str, weight: &str) -> [f32; 95] {
    let mut table = [0.60_f32; 95];
    let mut svg =
        String::from(r#"<svg xmlns="http://www.w3.org/2000/svg" width="2000" height="2000">"#);
    svg.push_str(&format!(
        r#"<text id="base" x="0" y="100" font-family="{family}" font-weight="{weight}" font-size="100" xml:space="preserve">MM</text>"#
    ));
    for code in 32u8..=126 {
        let ch = char::from(code);
        let esc = xml_escape_char(ch);
        svg.push_str(&format!(
            r#"<text id="c{code}" x="0" y="100" font-family="{family}" font-weight="{weight}" font-size="100" xml:space="preserve">M{esc}M</text>"#
        ));
    }
    svg.push_str("</svg>");
    let opt = usvg::Options {
        fontdb: Arc::clone(fontdb),
        font_family: "DejaVu Sans".to_string(),
        ..usvg::Options::default()
    };
    let Ok(tree) = usvg::Tree::from_str(&svg, &opt) else {
        return table;
    };
    let Some(usvg::Node::Text(base_node)) = tree.node_by_id("base") else {
        return table;
    };
    let base_w = base_node.bounding_box().width();
    for code in 32u8..=126 {
        let id = format!("c{code}");
        if let Some(usvg::Node::Text(node)) = tree.node_by_id(&id) {
            let w = (node.bounding_box().width() - base_w) / 100.0;
            if w > 0.05 && w < 2.0 {
                table[usize::from(code - 32)] = w;
            }
        }
    }
    table
}

impl PrintFonts {
    fn char_width(&self, ch: char, size: f32, bold: bool, mono: bool) -> f32 {
        let code = ch as u32;
        let unit = if (32..=126).contains(&code) {
            let idx = (code - 32) as usize;
            if mono {
                self.mono_reg[idx]
            } else if bold {
                self.sans_bold[idx]
            } else {
                self.sans_reg[idx]
            }
        } else if mono {
            0.60
        } else if ch.is_whitespace() {
            0.33
        } else {
            0.68
        };
        unit * size
    }

    fn str_width(&self, text: &str, size: f32, bold: bool, mono: bool) -> f32 {
        text.chars()
            .map(|ch| self.char_width(ch, size, bold, mono))
            .sum()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SpanStyle {
    bold: bool,
    italic: bool,
    strike: bool,
    code: bool,
    link: bool,
    sup: bool,
    quote: bool,
}

impl SpanStyle {
    const fn plain(quote: bool) -> Self {
        Self {
            bold: false,
            italic: false,
            strike: false,
            code: false,
            link: false,
            sup: false,
            quote,
        }
    }
}

#[derive(Clone, Debug)]
struct InlineRun {
    text: String,
    style: SpanStyle,
}

fn flatten_inlines(nodes: &[MdInline], style: SpanStyle, out: &mut Vec<InlineRun>) {
    for node in nodes {
        match node {
            MdInline::Text(text) => {
                if !text.is_empty() {
                    out.push(InlineRun {
                        text: text.clone(),
                        style,
                    });
                }
            }
            MdInline::SoftBreak => out.push(InlineRun {
                text: " ".to_string(),
                style,
            }),
            MdInline::HardBreak => out.push(InlineRun {
                text: "\n".to_string(),
                style,
            }),
            MdInline::Code(code) => {
                if !code.is_empty() {
                    let mut s = style;
                    s.code = true;
                    out.push(InlineRun {
                        text: code.clone(),
                        style: s,
                    });
                }
            }
            MdInline::Emphasis(children) => {
                let mut s = style;
                s.italic = true;
                flatten_inlines(children, s, out);
            }
            MdInline::Strong(children) => {
                let mut s = style;
                s.bold = true;
                flatten_inlines(children, s, out);
            }
            MdInline::Strikethrough(children) => {
                let mut s = style;
                s.strike = true;
                flatten_inlines(children, s, out);
            }
            MdInline::Link { children, .. } => {
                let mut s = style;
                s.link = true;
                flatten_inlines(children, s, out);
            }
            MdInline::FootnoteRef(label) => {
                let mut s = style;
                s.sup = true;
                out.push(InlineRun {
                    text: format!("[{label}]"),
                    style: s,
                });
            }
            MdInline::Image { alt, .. } => {
                if !alt.is_empty() {
                    out.push(InlineRun {
                        text: alt.clone(),
                        style,
                    });
                }
            }
        }
    }
}

fn span_font_size(base_size: f32, style: SpanStyle) -> f32 {
    if style.sup {
        (base_size * 0.78).max(7.0)
    } else if style.code {
        (base_size * 0.90).max(8.0)
    } else {
        base_size
    }
}

fn wrap_runs(
    fonts: &PrintFonts,
    runs: &[InlineRun],
    max_width: f32,
    base_size: f32,
    force_bold: bool,
) -> Vec<Vec<InlineRun>> {
    let limit = (max_width * 0.92).max(24.0);
    let mut lines: Vec<Vec<InlineRun>> = Vec::new();
    let mut cur_line: Vec<InlineRun> = Vec::new();
    let mut cur_w = 0.0_f32;

    for run in runs {
        let mut style = run.style;
        if force_bold {
            style.bold = true;
        }
        let fsize = span_font_size(base_size, style);
        let parts: Vec<&str> = run.text.split('\n').collect();
        for (p_idx, part) in parts.iter().enumerate() {
            if p_idx > 0 {
                lines.push(coalesce_runs(std::mem::take(&mut cur_line)));
                cur_w = 0.0;
            }
            for (tok, is_space) in tokenize_for_wrap(part) {
                if is_space && cur_line.is_empty() {
                    continue;
                }
                let tok_w = fonts.str_width(&tok, fsize, style.bold, style.code);
                if !cur_line.is_empty() && cur_w + tok_w > limit {
                    if is_space {
                        continue;
                    }
                    lines.push(coalesce_runs(std::mem::take(&mut cur_line)));
                    cur_w = 0.0;
                }
                if tok_w > limit && !is_space {
                    for piece in
                        split_overwide_token(fonts, &tok, limit, fsize, style.bold, style.code)
                    {
                        let pw = fonts.str_width(&piece, fsize, style.bold, style.code);
                        if !cur_line.is_empty() && cur_w + pw > limit {
                            lines.push(coalesce_runs(std::mem::take(&mut cur_line)));
                            cur_w = 0.0;
                        }
                        cur_line.push(InlineRun { text: piece, style });
                        cur_w += pw;
                    }
                } else {
                    cur_line.push(InlineRun { text: tok, style });
                    cur_w += tok_w;
                }
            }
        }
    }
    if !cur_line.is_empty() || lines.is_empty() {
        lines.push(coalesce_runs(cur_line));
    }
    lines
}

fn tokenize_for_wrap(part: &str) -> Vec<(String, bool)> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut space = false;
    for ch in part.chars() {
        let is_space = ch.is_whitespace();
        if current.is_empty() {
            space = is_space;
            current.push(ch);
        } else if is_space == space {
            current.push(ch);
            if !is_space && matches!(ch, '/' | '-' | '_' | '=' | ':') && current.len() >= 4 {
                tokens.push((std::mem::take(&mut current), false));
            }
        } else {
            tokens.push((std::mem::take(&mut current), space));
            space = is_space;
            current.push(ch);
        }
    }
    if !current.is_empty() {
        tokens.push((current, space));
    }
    tokens
}

fn split_overwide_token(
    fonts: &PrintFonts,
    token: &str,
    limit: f32,
    size: f32,
    bold: bool,
    mono: bool,
) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut cur_w = 0.0_f32;
    for ch in token.chars() {
        let cw = fonts.char_width(ch, size, bold, mono);
        if !cur.is_empty() && cur_w + cw > limit {
            out.push(std::mem::take(&mut cur));
            cur_w = 0.0;
        }
        cur.push(ch);
        cur_w += cw;
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn coalesce_runs(runs: Vec<InlineRun>) -> Vec<InlineRun> {
    let mut out: Vec<InlineRun> = Vec::new();
    for run in runs {
        if let Some(last) = out.last_mut() {
            if last.style == run.style {
                last.text.push_str(&run.text);
                continue;
            }
        }
        out.push(run);
    }
    if let Some(last) = out.last_mut() {
        let trimmed = last.text.trim_end_matches(' ').len();
        last.text.truncate(trimmed);
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LabelAnchor {
    Start,
    Middle,
    End,
}

/// One vector mark recorded while the page is laid out.
/// The preview still paints `svg_nodes`. The PDF writer paints these marks.
#[derive(Clone, Debug)]
enum PdfDraw {
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        rx: f32,
        fill: Option<[u8; 3]>,
        stroke: Option<([u8; 3], f32)>,
        /// Black & White drops a light fill. A chip has no other stroke, so keep a hairline.
        bw_hairline: bool,
    },
    TopRounded {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        fill: [u8; 3],
    },
    Line {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        color: [u8; 3],
        width: f32,
    },
    Text {
        x: f32,
        baseline: f32,
        size: f32,
        bold: bool,
        italic: bool,
        mono: bool,
        color: [u8; 3],
        text: String,
        strike: bool,
        sup: bool,
    },
}

#[derive(Default)]
struct PageDraft {
    svg_nodes: String,
    images: Vec<MdPrintPlacedImage>,
    draws: Vec<PdfDraw>,
}

struct Paginator<'a> {
    fonts: &'a PrintFonts,
    options: &'a PrintOptions,
    workdir: Option<&'a Path>,
    file_rel: Option<&'a Path>,
    page_w: f32,
    page_h: f32,
    margin: f32,
    top_y: f32,
    bottom: f32,
    pages: Vec<PageDraft>,
    cur: PageDraft,
    y: f32,
}

impl<'a> Paginator<'a> {
    fn new(
        fonts: &'a PrintFonts,
        options: &'a PrintOptions,
        workdir: Option<&'a Path>,
        file_rel: Option<&'a Path>,
        page_w: f32,
        page_h: f32,
    ) -> Self {
        let margin = options.margins.points();
        let has_header_left = options.show_header && !options.title.trim().is_empty();
        let has_header_right = options.show_file_date && !options.file_date.trim().is_empty();
        let header_band = if has_header_left || has_header_right {
            18.0
        } else {
            0.0
        };
        let has_footer_left = options.show_print_date && !options.print_date.trim().is_empty();
        let footer_band = if has_footer_left || options.show_page_numbers {
            18.0
        } else {
            0.0
        };
        let top_y = margin + header_band;
        let bottom = (page_h - margin - footer_band).max(top_y + 72.0);
        Self {
            fonts,
            options,
            workdir,
            file_rel,
            page_w,
            page_h,
            margin,
            top_y,
            bottom,
            pages: Vec::new(),
            cur: PageDraft::default(),
            y: top_y,
        }
    }

    fn scale(&self) -> f32 {
        self.options.scale.factor()
    }

    fn base_font(&self) -> f32 {
        BASE_FONT_PT * self.scale()
    }

    fn code_font(&self) -> f32 {
        CODE_FONT_PT * self.scale()
    }

    fn table_font(&self) -> f32 {
        TABLE_FONT_PT * self.scale()
    }

    fn content_w(&self) -> f32 {
        (self.page_w - self.margin * 2.0).max(72.0)
    }

    fn new_page(&mut self) {
        if !self.cur.svg_nodes.is_empty() || !self.cur.images.is_empty() {
            self.pages.push(std::mem::take(&mut self.cur));
        }
        self.y = self.top_y;
    }

    fn ensure_space(&mut self, needed: f32) {
        if self.y > self.top_y && self.y + needed > self.bottom {
            self.new_page();
        }
    }

    fn finish(mut self) -> Vec<PageDraft> {
        if self.pages.is_empty() || !self.cur.svg_nodes.is_empty() || !self.cur.images.is_empty() {
            self.pages.push(self.cur);
        }
        let total = self.pages.len().max(1);
        let title = self.options.title.trim();
        let file_date = self.options.file_date.trim();
        let print_date = self.options.print_date.trim();
        let show_left_header = self.options.show_header && !title.is_empty();
        let show_right_header = self.options.show_file_date && !file_date.is_empty();
        let show_left_footer = self.options.show_print_date && !print_date.is_empty();
        let show_page_nums = self.options.show_page_numbers;
        for (idx, page) in self.pages.iter_mut().enumerate() {
            if show_left_header {
                emit_label(
                    page,
                    self.fonts,
                    title,
                    self.margin,
                    self.margin + 8.5,
                    8.5,
                    INK_MUTED,
                    false,
                    false,
                    false,
                    LabelAnchor::Start,
                );
            }
            if show_right_header {
                emit_label(
                    page,
                    self.fonts,
                    file_date,
                    self.page_w - self.margin,
                    self.margin + 8.5,
                    8.5,
                    INK_MUTED,
                    false,
                    false,
                    false,
                    LabelAnchor::End,
                );
            }
            if show_left_header || show_right_header {
                emit_line(
                    page,
                    self.margin,
                    self.margin + 12.5,
                    self.page_w - self.margin,
                    self.margin + 12.5,
                    INK_RULE,
                    0.6,
                );
            }
            if show_left_footer || show_page_nums {
                let rule_y = self.page_h - self.margin - 12.5;
                emit_line(
                    page,
                    self.margin,
                    rule_y,
                    self.page_w - self.margin,
                    rule_y,
                    INK_RULE,
                    0.6,
                );
            }
            let footer_y = self.page_h - self.margin - 2.0;
            if show_left_footer {
                emit_label(
                    page,
                    self.fonts,
                    print_date,
                    self.margin,
                    footer_y,
                    8.5,
                    INK_MUTED,
                    false,
                    false,
                    false,
                    LabelAnchor::Start,
                );
            }
            if show_page_nums {
                let label = format!("Page {} of {total}", idx + 1);
                let (x_pos, anchor) = if show_left_footer {
                    (self.page_w - self.margin, LabelAnchor::End)
                } else {
                    (self.page_w * 0.5, LabelAnchor::Middle)
                };
                emit_label(
                    page, self.fonts, &label, x_pos, footer_y, 8.5, INK_MUTED, false, false, false,
                    anchor,
                );
            }
        }
        self.pages
    }

    fn emit_blocks(&mut self, blocks: &[MdBlock], indent: f32, quote: bool) {
        for (idx, block) in blocks.iter().enumerate() {
            self.emit_block(block, indent, quote, idx == 0);
        }
    }

    fn emit_plain_document(&mut self, src: &str) {
        let cf = self.code_font();
        let line_h = cf * 1.38;
        let x = self.margin;
        let avail_w = self.content_w().max(48.0);
        let num_gutter = if self.options.code_line_numbers {
            28.0 * self.scale()
        } else {
            0.0
        };
        let inner_w = (avail_w - num_gutter).max(36.0);
        let clean = src
            .strip_suffix("\r\n")
            .or_else(|| src.strip_suffix('\n'))
            .unwrap_or(src);
        let raw_lines: Vec<&str> = if clean.is_empty() {
            vec![""]
        } else {
            clean.lines().collect()
        };
        for (line_idx, raw) in raw_lines.into_iter().enumerate() {
            let line_no = line_idx + 1;
            let expanded = raw.replace('\t', "    ");
            if expanded.is_empty() {
                self.ensure_space(line_h);
                if self.options.code_line_numbers {
                    let baseline = self.y + cf * 0.86;
                    emit_label(
                        &mut self.cur,
                        self.fonts,
                        &line_no.to_string(),
                        x + num_gutter - 6.0,
                        baseline,
                        cf,
                        INK_MUTED,
                        true,
                        false,
                        false,
                        LabelAnchor::End,
                    );
                }
                self.y += line_h;
                continue;
            }
            let run = InlineRun {
                text: expanded,
                style: SpanStyle {
                    code: true,
                    ..SpanStyle::plain(false)
                },
            };
            let segments = wrap_runs(self.fonts, &[run], inner_w, cf, false);
            for (seg_idx, seg) in segments.into_iter().enumerate() {
                self.ensure_space(line_h);
                let baseline = self.y + cf * 0.86;
                if self.options.code_line_numbers && seg_idx == 0 {
                    emit_label(
                        &mut self.cur,
                        self.fonts,
                        &line_no.to_string(),
                        x + num_gutter - 6.0,
                        baseline,
                        cf,
                        INK_MUTED,
                        true,
                        false,
                        false,
                        LabelAnchor::End,
                    );
                }
                emit_code_line(
                    &mut self.cur,
                    self.fonts,
                    &seg,
                    x + num_gutter,
                    baseline,
                    cf,
                );
                self.y += line_h;
            }
        }
    }

    fn emit_block(&mut self, block: &MdBlock, indent: f32, quote: bool, first_in_group: bool) {
        let x = self.margin + indent;
        let avail_w = (self.content_w() - indent).max(48.0);
        match block {
            MdBlock::Heading {
                level, children, ..
            } => {
                let size = heading_font_size(*level) * self.scale();
                let line_h = size * 1.30;
                if self.y > self.top_y && !first_in_group {
                    self.y += (size * 0.55).min(12.0 * self.scale());
                }
                let mut runs = Vec::new();
                flatten_inlines(children, SpanStyle::plain(quote), &mut runs);
                let lines = wrap_runs(self.fonts, &runs, avail_w, size, true);
                let rule_space = if *level <= 3 { 6.0 } else { 0.0 };
                let block_h = lines.len() as f32 * line_h + rule_space;
                self.ensure_space(block_h + 26.0 * self.scale());
                for line in &lines {
                    self.ensure_space(line_h);
                    let baseline = self.y + size * 0.88;
                    emit_text_line(
                        &mut self.cur,
                        self.fonts,
                        line,
                        x,
                        baseline,
                        size,
                        true,
                        MdAlign::Left,
                        avail_w,
                    );
                    self.y += line_h;
                }
                if *level <= 2 {
                    let rule_y = self.y + 2.0;
                    emit_line(&mut self.cur, x, rule_y, x + avail_w, rule_y, INK_RULE, 1.0);
                    self.y += 6.0;
                } else if *level == 3 {
                    let rule_y = self.y + 2.0;
                    emit_line(
                        &mut self.cur,
                        x,
                        rule_y,
                        x + avail_w,
                        rule_y,
                        "#ececed",
                        1.0,
                    );
                    self.y += 5.0;
                }
                self.y += 5.0;
            }
            MdBlock::Paragraph(children) => {
                self.emit_paragraph(children, indent, quote);
            }
            MdBlock::Rule => {
                self.ensure_space(14.0);
                let rule_y = self.y + 5.0;
                emit_line(&mut self.cur, x, rule_y, x + avail_w, rule_y, INK_RULE, 1.0);
                self.y += 12.0;
            }
            MdBlock::Code { language, body } => {
                self.emit_fence(language.as_deref().unwrap_or(""), body, indent);
            }
            MdBlock::FrontMatter { body } => {
                if self.options.include_front_matter {
                    self.emit_front_matter(body, indent);
                }
            }
            MdBlock::Quote(inner) => {
                self.emit_bar_group(None, INK_QUOTE_BAR, inner, indent, true);
            }
            MdBlock::Alert { kind, body } => {
                let color = match kind.title() {
                    "Tip" => INK_TIP,
                    "Warning" => INK_WARNING,
                    "Caution" => INK_CAUTION,
                    _ => INK_LINK,
                };
                self.emit_bar_group(Some((kind.title(), color)), color, body, indent, quote);
            }
            MdBlock::List { ordered, items } => {
                self.emit_list(*ordered, items, indent, quote);
            }
            MdBlock::Table {
                alignments,
                header,
                rows,
            } => {
                self.emit_table(alignments, header, rows, indent, quote);
            }
            MdBlock::FootnoteDef { label, children } => {
                let tf = self.table_font();
                self.ensure_space(28.0 * self.scale());
                let run = InlineRun {
                    text: format!("[{label}]"),
                    style: SpanStyle {
                        bold: true,
                        ..SpanStyle::plain(true)
                    },
                };
                let baseline = self.y + tf * 0.88;
                emit_text_line(
                    &mut self.cur,
                    self.fonts,
                    &[run],
                    x,
                    baseline,
                    tf,
                    true,
                    MdAlign::Left,
                    avail_w,
                );
                self.y += tf * 1.35;
                self.emit_blocks(children, indent + 14.0, quote);
            }
        }
    }

    fn emit_paragraph(&mut self, children: &[MdInline], indent: f32, quote: bool) {
        let x = self.margin + indent;
        let avail_w = (self.content_w() - indent).max(48.0);
        let mut run_slice: Vec<MdInline> = Vec::new();
        for node in children {
            if let MdInline::Image { src, .. } = node {
                if !run_slice.is_empty() {
                    self.emit_inline_flow(&run_slice, x, avail_w, quote);
                    run_slice.clear();
                }
                self.emit_image(src, x, avail_w);
            } else {
                run_slice.push(node.clone());
            }
        }
        if !run_slice.is_empty() {
            self.emit_inline_flow(&run_slice, x, avail_w, quote);
        }
    }

    fn emit_inline_flow(&mut self, nodes: &[MdInline], x: f32, avail_w: f32, quote: bool) {
        let mut runs = Vec::new();
        flatten_inlines(nodes, SpanStyle::plain(quote), &mut runs);
        if runs.is_empty() {
            return;
        }
        let bf = self.base_font();
        let line_h = bf * 1.48;
        let lines = wrap_runs(self.fonts, &runs, avail_w, bf, false);
        for line in &lines {
            self.ensure_space(line_h);
            let baseline = self.y + bf * 0.88;
            emit_text_line(
                &mut self.cur,
                self.fonts,
                line,
                x,
                baseline,
                bf,
                false,
                MdAlign::Left,
                avail_w,
            );
            self.y += line_h;
        }
        self.y += 6.0;
    }

    fn emit_image(&mut self, src: &str, x: f32, avail_w: f32) {
        if remote_md_image(src) {
            return;
        }
        let (Some(workdir), Some(file_rel)) = (self.workdir, self.file_rel) else {
            return;
        };
        let Some(abs) = resolve_md_image(workdir, file_rel, src) else {
            return;
        };
        let Some((w_px, h_px, rgba)) = load_jailed_image_rgba(workdir, &abs) else {
            return;
        };
        let max_h = ((self.bottom - self.top_y) * 0.52).max(120.0);
        let fit = (avail_w / w_px as f32)
            .min(max_h / h_px as f32)
            .min(1.0)
            .max(0.01);
        let disp_w = (w_px as f32 * fit).max(1.0);
        let disp_h = (h_px as f32 * fit).max(1.0);
        self.ensure_space(disp_h + 6.0);
        self.cur.images.push(MdPrintPlacedImage {
            width_px: w_px,
            height_px: h_px,
            rgba: Arc::new(rgba),
            x_pt: x,
            y_pt: self.y,
            w_pt: disp_w,
            h_pt: disp_h,
        });
        self.y += disp_h + 8.0;
    }

    fn emit_front_matter(&mut self, body: &str, indent: f32) {
        let body = body.trim_matches(&['\r', '\n'][..]);
        if body.is_empty() {
            return;
        }
        let cf = self.code_font();
        let x = self.margin + indent;
        let avail_w = (self.content_w() - indent).max(48.0);
        let line_h = cf * 1.35;
        let mut wrapped = Vec::new();
        for raw_line in body.lines() {
            let run = InlineRun {
                text: raw_line.to_string(),
                style: SpanStyle {
                    code: true,
                    ..SpanStyle::plain(false)
                },
            };
            wrapped.extend(wrap_runs(self.fonts, &[run], avail_w, cf, false));
        }
        let total_h = 14.0 + wrapped.len() as f32 * line_h + 12.0;
        self.ensure_space(total_h.min(120.0));
        let tag = InlineRun {
            text: "YAML - Frontmatter".to_string(),
            style: SpanStyle::plain(true),
        };
        let tag_size = 8.5 * self.scale();
        emit_text_line(
            &mut self.cur,
            self.fonts,
            &[tag],
            x,
            self.y + 8.0,
            tag_size,
            false,
            MdAlign::Left,
            avail_w,
        );
        self.y += 12.0;
        emit_line(&mut self.cur, x, self.y, x + avail_w, self.y, INK_RULE, 1.0);
        self.y += 5.0;
        for line in &wrapped {
            self.ensure_space(line_h);
            let baseline = self.y + cf * 0.86;
            emit_code_line(&mut self.cur, self.fonts, line, x, baseline, cf);
            self.y += line_h;
        }
        self.y += 3.0;
        emit_line(&mut self.cur, x, self.y, x + avail_w, self.y, INK_RULE, 1.0);
        self.y += 8.0;
    }

    fn emit_fence(&mut self, label: &str, body: &str, indent: f32) {
        let cf = self.code_font();
        let x = self.margin + indent;
        let avail_w = (self.content_w() - indent).max(48.0);
        let pad_x = 10.0_f32;
        let pad_y = 7.0_f32;
        let line_h = cf * 1.38;
        let num_gutter = if self.options.code_line_numbers {
            24.0 * self.scale()
        } else {
            0.0
        };
        let inner_w = (avail_w - pad_x * 2.0 - num_gutter).max(36.0);
        let clean = body
            .strip_suffix("\r\n")
            .or_else(|| body.strip_suffix('\n'))
            .unwrap_or(body);
        let mut wrapped: Vec<(Option<usize>, Vec<InlineRun>)> = Vec::new();
        let raw_lines: Vec<&str> = if clean.is_empty() {
            vec![""]
        } else {
            clean.lines().collect()
        };
        for (line_idx, raw) in raw_lines.into_iter().enumerate() {
            let line_no = line_idx + 1;
            if raw.is_empty() {
                wrapped.push((Some(line_no), Vec::new()));
            } else {
                let run = InlineRun {
                    text: raw.to_string(),
                    style: SpanStyle {
                        code: true,
                        ..SpanStyle::plain(false)
                    },
                };
                for (seg_idx, seg) in wrap_runs(self.fonts, &[run], inner_w, cf, false)
                    .into_iter()
                    .enumerate()
                {
                    wrapped.push(((seg_idx == 0).then_some(line_no), seg));
                }
            }
        }
        let header_h = if label.trim().is_empty() { 0.0 } else { 15.0 };
        let first_chunk_h = pad_y * 2.0 + header_h + wrapped.len().min(3) as f32 * line_h;
        self.ensure_space(first_chunk_h);
        let fence_fill = if self.options.print_backgrounds {
            Some(INK_FENCE_BG)
        } else {
            Some("#ffffff")
        };

        let mut idx = 0;
        let mut first_slice = true;
        while idx < wrapped.len() {
            let cur_header = if first_slice { header_h } else { 0.0 };
            let avail_h = (self.bottom - self.y - pad_y * 2.0 - cur_header).max(line_h);
            let max_lines = ((avail_h / line_h).floor() as usize).max(1);
            let take = max_lines.min(wrapped.len() - idx);
            let box_h = pad_y * 2.0 + cur_header + take as f32 * line_h;
            emit_rect(
                &mut self.cur,
                x,
                self.y,
                avail_w,
                box_h,
                6.0,
                fence_fill,
                Some((INK_RULE, 1.0)),
            );
            let mut text_y = self.y + pad_y;
            if first_slice && cur_header > 0.0 {
                let lang_run = InlineRun {
                    text: label.trim().to_string(),
                    style: SpanStyle {
                        code: true,
                        ..SpanStyle::plain(true)
                    },
                };
                let lang_size = 8.0 * self.scale();
                emit_code_line(
                    &mut self.cur,
                    self.fonts,
                    &[lang_run],
                    x + pad_x,
                    text_y + 8.0,
                    lang_size,
                );
                text_y += cur_header;
            }
            for (line_no, line) in &wrapped[idx..idx + take] {
                let baseline = text_y + cf * 0.86;
                if self.options.code_line_numbers {
                    if let Some(n) = line_no {
                        emit_label(
                            &mut self.cur,
                            self.fonts,
                            &n.to_string(),
                            x + pad_x + num_gutter - 6.0,
                            baseline,
                            cf,
                            INK_MUTED,
                            true,
                            false,
                            false,
                            LabelAnchor::End,
                        );
                    }
                }
                emit_code_line(
                    &mut self.cur,
                    self.fonts,
                    line,
                    x + pad_x + num_gutter,
                    baseline,
                    cf,
                );
                text_y += line_h;
            }
            self.y += box_h + 7.0;
            idx += take;
            first_slice = false;
            if idx < wrapped.len() {
                self.new_page();
            }
        }
    }

    fn emit_bar_group(
        &mut self,
        title: Option<(&str, &str)>,
        bar_color: &str,
        body: &[MdBlock],
        indent: f32,
        quote: bool,
    ) {
        let bf = self.base_font();
        let x = self.margin + indent;
        let avail_w = (self.content_w() - indent).max(48.0);
        self.ensure_space(32.0);
        let mut page_idx = self.pages.len();
        let mut bar_start = self.y;
        if let Some((label, color)) = title {
            let line_h = bf * 1.4;
            let baseline = self.y + bf * 0.88;
            emit_label(
                &mut self.cur,
                self.fonts,
                label,
                x + 12.0,
                baseline,
                bf,
                color,
                false,
                true,
                false,
                LabelAnchor::Start,
            );
            self.y += line_h + 2.0;
        }
        for (i, block) in body.iter().enumerate() {
            let prev_page = self.pages.len();
            self.emit_block(block, indent + 12.0, quote, i == 0);
            if self.pages.len() != prev_page {
                if let Some(prev) = self.pages.get_mut(page_idx) {
                    emit_rect(
                        prev,
                        x,
                        bar_start,
                        3.0,
                        (self.bottom - bar_start).max(8.0),
                        1.5,
                        Some(bar_color),
                        None,
                    );
                }
                page_idx = self.pages.len();
                bar_start = self.top_y;
            }
        }
        let bar_end = (self.y - 4.0).max(bar_start + 8.0);
        let _ = avail_w;
        emit_rect(
            &mut self.cur,
            x,
            bar_start,
            3.0,
            bar_end - bar_start,
            1.5,
            Some(bar_color),
            None,
        );
        self.y += 4.0;
    }

    fn emit_list(&mut self, ordered: bool, items: &[MdListItem], indent: f32, quote: bool) {
        let bf = self.base_font();
        let x = self.margin + indent;
        let line_h = bf * 1.48;
        for (idx, item) in items.iter().enumerate() {
            self.ensure_space(line_h);
            let mark_y = self.y;
            if let Some(checked) = item.checked {
                let box_y = mark_y + 2.5;
                if checked {
                    emit_rect(
                        &mut self.cur,
                        x,
                        box_y,
                        10.0,
                        10.0,
                        2.5,
                        Some(INK_LINK),
                        None,
                    );
                    emit_checkmark(&mut self.cur, x, box_y);
                } else {
                    emit_rect(
                        &mut self.cur,
                        x,
                        box_y,
                        10.0,
                        10.0,
                        2.5,
                        Some("#ffffff"),
                        Some((INK_MUTED, 1.2)),
                    );
                }
            } else {
                let marker = if ordered {
                    format!("{}.", idx + 1)
                } else {
                    "•".to_string()
                };
                let baseline = mark_y + bf * 0.88;
                emit_label(
                    &mut self.cur,
                    self.fonts,
                    &marker,
                    x,
                    baseline,
                    bf,
                    INK_MUTED,
                    false,
                    false,
                    false,
                    LabelAnchor::Start,
                );
            }
            for (b_idx, child) in item.blocks.iter().enumerate() {
                self.emit_block(child, indent + 16.0, quote, b_idx == 0);
            }
            self.y = (self.y - 2.0).max(mark_y + line_h);
        }
        self.y += 4.0;
    }

    fn emit_table(
        &mut self,
        alignments: &[MdAlign],
        header: &[Vec<MdInline>],
        rows: &[Vec<Vec<MdInline>>],
        indent: f32,
        quote: bool,
    ) {
        let n_cols = alignments
            .len()
            .max(header.len())
            .max(rows.iter().map(Vec::len).max().unwrap_or(0));
        if n_cols == 0 {
            return;
        }
        let tf = self.table_font();
        let x0 = self.margin + indent;
        let avail_w = (self.content_w() - indent).max(72.0);
        let pad_x = 8.0_f32;
        let pad_y = 5.5_f32;
        let line_h = tf * 1.38;

        let col_widths =
            compute_table_col_widths(self.fonts, n_cols, header, rows, avail_w, pad_x, tf);
        let header_cells = wrap_table_row(
            self.fonts,
            n_cols,
            header,
            &col_widths,
            pad_x,
            true,
            quote,
            tf,
        );
        let header_h = row_box_height(&header_cells, line_h, pad_y);

        let wrapped_rows: Vec<Vec<Vec<Vec<InlineRun>>>> = rows
            .iter()
            .map(|row| {
                wrap_table_row(
                    self.fonts,
                    n_cols,
                    row,
                    &col_widths,
                    pad_x,
                    false,
                    quote,
                    tf,
                )
            })
            .collect();
        let first_row_h = wrapped_rows
            .first()
            .map(|r| row_box_height(r, line_h, pad_y))
            .unwrap_or(0.0);

        self.ensure_space(header_h + first_row_h + 6.0);
        let mut slice_start_y = self.y;
        self.draw_table_row(
            &header_cells,
            &col_widths,
            alignments,
            x0,
            avail_w,
            header_h,
            line_h,
            pad_x,
            pad_y,
            true,
            !wrapped_rows.is_empty(),
        );

        for row_cells in &wrapped_rows {
            let row_h = row_box_height(row_cells, line_h, pad_y);
            if self.y + row_h > self.bottom {
                finish_table_slice(
                    &mut self.cur,
                    x0,
                    slice_start_y,
                    avail_w,
                    self.y - slice_start_y,
                    &col_widths,
                );
                self.new_page();
                slice_start_y = self.y;
                self.draw_table_row(
                    &header_cells,
                    &col_widths,
                    alignments,
                    x0,
                    avail_w,
                    header_h,
                    line_h,
                    pad_x,
                    pad_y,
                    true,
                    true,
                );
            }
            self.draw_table_row(
                row_cells,
                &col_widths,
                alignments,
                x0,
                avail_w,
                row_h,
                line_h,
                pad_x,
                pad_y,
                false,
                true,
            );
        }
        finish_table_slice(
            &mut self.cur,
            x0,
            slice_start_y,
            avail_w,
            self.y - slice_start_y,
            &col_widths,
        );
        self.y += 8.0;
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_table_row(
        &mut self,
        cells: &[Vec<Vec<InlineRun>>],
        col_widths: &[f32],
        alignments: &[MdAlign],
        x0: f32,
        avail_w: f32,
        row_h: f32,
        line_h: f32,
        pad_x: f32,
        pad_y: f32,
        is_header: bool,
        has_rows_below: bool,
    ) {
        let tf = self.table_font();
        if is_header && self.options.print_backgrounds {
            if has_rows_below {
                emit_top_rounded_rect(
                    &mut self.cur,
                    x0,
                    self.y,
                    avail_w,
                    row_h,
                    8.0,
                    INK_TABLE_HEADER_BG,
                );
            } else {
                emit_rect(
                    &mut self.cur,
                    x0,
                    self.y,
                    avail_w,
                    row_h,
                    8.0,
                    Some(INK_TABLE_HEADER_BG),
                    None,
                );
            }
        } else if !is_header {
            emit_line(
                &mut self.cur,
                x0,
                self.y,
                x0 + avail_w,
                self.y,
                INK_TABLE_BORDER,
                0.8,
            );
        }
        let mut col_x = x0;
        for (c, col_w) in col_widths.iter().copied().enumerate() {
            let align = alignments.get(c).copied().unwrap_or(MdAlign::None);
            let inner_w = (col_w - pad_x * 2.0).max(16.0);
            if let Some(lines) = cells.get(c) {
                let mut line_y = self.y + pad_y;
                for line in lines {
                    let baseline = line_y + tf * 0.86;
                    emit_text_line(
                        &mut self.cur,
                        self.fonts,
                        line,
                        col_x + pad_x,
                        baseline,
                        tf,
                        is_header,
                        align,
                        inner_w,
                    );
                    line_y += line_h;
                }
            }
            col_x += col_w;
        }
        self.y += row_h;
    }
}

fn finish_table_slice(
    page: &mut PageDraft,
    x0: f32,
    y0: f32,
    avail_w: f32,
    height: f32,
    col_widths: &[f32],
) {
    if height <= 0.0 {
        return;
    }
    let mut col_x = x0;
    for (c, col_w) in col_widths.iter().copied().enumerate() {
        if c > 0 {
            emit_line(page, col_x, y0, col_x, y0 + height, INK_TABLE_BORDER, 0.8);
        }
        col_x += col_w;
    }
    emit_rect(
        page,
        x0,
        y0,
        avail_w,
        height,
        8.0,
        None,
        Some((INK_TABLE_BORDER, 0.9)),
    );
}

fn emit_top_rounded_rect(page: &mut PageDraft, x: f32, y: f32, w: f32, h: f32, r: f32, fill: &str) {
    let r = r.min(h).min(w * 0.5).max(0.0);
    let x_end = x + w;
    let y_end = y + h;
    page.svg_nodes.push_str(&format!(
        r#"<path d="M {x:.2} {y_end:.2} L {x:.2} {:.2} A {r:.2} {r:.2} 0 0 1 {:.2} {y:.2} L {:.2} {y:.2} A {r:.2} {r:.2} 0 0 1 {x_end:.2} {:.2} L {x_end:.2} {y_end:.2} Z" fill="{fill}"/>"#,
        y + r,
        x + r,
        x_end - r,
        y + r
    ));
    page.draws.push(PdfDraw::TopRounded {
        x,
        y,
        w,
        h,
        r,
        fill: parse_hex_color(fill),
    });
}

fn compute_table_col_widths(
    fonts: &PrintFonts,
    n_cols: usize,
    header: &[Vec<MdInline>],
    rows: &[Vec<Vec<MdInline>>],
    avail_w: f32,
    pad_x: f32,
    table_font: f32,
) -> Vec<f32> {
    let min_col = (44.0_f32).min(avail_w / n_cols as f32);
    let mut nat_widths = vec![min_col; n_cols];
    for (c, slot) in nat_widths.iter_mut().enumerate() {
        if let Some(cell) = header.get(c) {
            let mut runs = Vec::new();
            flatten_inlines(cell, SpanStyle::plain(false), &mut runs);
            let w: f32 = runs
                .iter()
                .map(|r| fonts.str_width(&r.text, table_font, true, r.style.code))
                .sum();
            *slot = slot.max(w + pad_x * 2.0 + 6.0);
        }
        for row in rows {
            if let Some(cell) = row.get(c) {
                let mut runs = Vec::new();
                flatten_inlines(cell, SpanStyle::plain(false), &mut runs);
                let w: f32 = runs
                    .iter()
                    .map(|r| fonts.str_width(&r.text, table_font, r.style.bold, r.style.code))
                    .sum();
                *slot = slot.max(w + pad_x * 2.0 + 4.0);
            }
        }
    }
    let sum_nat: f32 = nat_widths.iter().sum();
    if sum_nat <= avail_w {
        let scale = avail_w / sum_nat.max(1.0);
        return nat_widths.into_iter().map(|w| w * scale).collect();
    }
    let mut weights: Vec<f32> = nat_widths
        .iter()
        .map(|&w| (w - min_col).max(0.0).powf(0.65))
        .collect();
    let weight_sum: f32 = weights.iter().sum();
    let spare = (avail_w - min_col * n_cols as f32).max(0.0);
    if weight_sum <= 0.001 {
        return vec![avail_w / n_cols as f32; n_cols];
    }
    for w in &mut weights {
        *w = min_col + spare * (*w / weight_sum);
    }
    weights
}

#[allow(clippy::too_many_arguments)]
fn wrap_table_row(
    fonts: &PrintFonts,
    n_cols: usize,
    row: &[Vec<MdInline>],
    col_widths: &[f32],
    pad_x: f32,
    is_header: bool,
    quote: bool,
    table_font: f32,
) -> Vec<Vec<Vec<InlineRun>>> {
    (0..n_cols)
        .map(|c| {
            let inner_w = (col_widths[c] - pad_x * 2.0).max(16.0);
            let Some(cell) = row.get(c) else {
                return vec![Vec::new()];
            };
            let mut runs = Vec::new();
            flatten_inlines(cell, SpanStyle::plain(quote), &mut runs);
            wrap_runs(fonts, &runs, inner_w, table_font, is_header)
        })
        .collect()
}

fn row_box_height(cells: &[Vec<Vec<InlineRun>>], line_h: f32, pad_y: f32) -> f32 {
    let max_lines = cells.iter().map(|c| c.len().max(1)).max().unwrap_or(1);
    max_lines as f32 * line_h + pad_y * 2.0
}

fn heading_font_size(level: u8) -> f32 {
    match level {
        1 => BASE_FONT_PT * 2.0,
        2 => BASE_FONT_PT * 1.5,
        3 => BASE_FONT_PT * 1.25,
        4 => BASE_FONT_PT,
        5 => BASE_FONT_PT * 0.875,
        _ => BASE_FONT_PT * 0.85,
    }
}

fn run_width(fonts: &PrintFonts, run: &InlineRun, base_size: f32, force_bold: bool) -> f32 {
    let mut style = run.style;
    if force_bold {
        style.bold = true;
    }
    let fsize = span_font_size(base_size, style);
    fonts.str_width(&run.text, fsize, style.bold, style.code)
}

#[allow(clippy::too_many_arguments)]
fn emit_text_line(
    page: &mut PageDraft,
    fonts: &PrintFonts,
    line: &[InlineRun],
    x: f32,
    baseline_y: f32,
    base_size: f32,
    force_bold: bool,
    align: MdAlign,
    avail_w: f32,
) {
    if line.is_empty() || line.iter().all(|r| r.text.is_empty()) {
        return;
    }
    let total: f32 = line
        .iter()
        .map(|run| run_width(fonts, run, base_size, force_bold))
        .sum();
    let (anchor_x, anchor, left) = match align {
        MdAlign::None | MdAlign::Left => (x, "start", x),
        MdAlign::Center => (x + avail_w * 0.5, "middle", x + avail_w * 0.5 - total * 0.5),
        MdAlign::Right => (x + avail_w, "end", x + avail_w - total),
    };
    page.svg_nodes.push_str(&format!(
        r#"<text x="{anchor_x:.2}" y="{baseline_y:.2}" text-anchor="{anchor}" font-family="DejaVu Sans, Liberation Sans, sans-serif" font-size="{base_size:.2}" fill="{INK_BODY}" xml:space="preserve">"#
    ));
    let mut cursor = left;
    for run in line {
        if run.text.is_empty() {
            continue;
        }
        let mut style = run.style;
        if force_bold {
            style.bold = true;
        }
        let family = if style.code {
            "DejaVu Sans Mono, Liberation Mono, monospace"
        } else {
            "DejaVu Sans, Liberation Sans, sans-serif"
        };
        let fsize = span_font_size(base_size, style);
        let weight = if style.bold { "bold" } else { "normal" };
        let fstyle = if style.italic { "italic" } else { "normal" };
        let fill = if style.code {
            INK_CODE
        } else if style.link {
            INK_LINK
        } else if style.strike {
            INK_MUTED
        } else if style.quote {
            INK_QUOTE
        } else {
            INK_BODY
        };
        let mut attrs = format!(
            r#"font-family="{family}" font-size="{fsize:.2}" font-weight="{weight}" font-style="{fstyle}" fill="{fill}""#
        );
        if style.strike {
            attrs.push_str(r#" text-decoration="line-through""#);
        }
        if style.sup {
            attrs.push_str(r#" baseline-shift="super""#);
        }
        page.svg_nodes
            .push_str(&format!("<tspan {attrs}>{}</tspan>", xml_escape(&run.text)));
        let width = fonts.str_width(&run.text, fsize, style.bold, style.code);
        page.draws.push(PdfDraw::Text {
            x: cursor,
            baseline: baseline_y,
            size: fsize,
            bold: style.bold,
            italic: style.italic,
            mono: style.code,
            color: parse_hex_color(fill),
            text: run.text.clone(),
            strike: style.strike,
            sup: style.sup,
        });
        cursor += width;
    }
    page.svg_nodes.push_str("</text>");
}

fn emit_code_line(
    page: &mut PageDraft,
    _fonts: &PrintFonts,
    line: &[InlineRun],
    x: f32,
    baseline_y: f32,
    size: f32,
) {
    let text: String = line.iter().map(|r| r.text.as_str()).collect();
    if text.is_empty() {
        return;
    }
    let fill = if line.first().is_some_and(|r| r.style.quote) {
        INK_MUTED
    } else {
        INK_BODY
    };
    page.svg_nodes.push_str(&format!(
        r#"<text x="{x:.2}" y="{baseline_y:.2}" font-family="DejaVu Sans Mono, Liberation Mono, monospace" font-size="{size:.2}" fill="{fill}" xml:space="preserve">{}</text>"#,
        xml_escape(&text)
    ));
    page.draws.push(PdfDraw::Text {
        x,
        baseline: baseline_y,
        size,
        bold: false,
        italic: false,
        mono: true,
        color: parse_hex_color(fill),
        text,
        strike: false,
        sup: false,
    });
}

#[allow(clippy::too_many_arguments)]
fn emit_label(
    page: &mut PageDraft,
    fonts: &PrintFonts,
    text: &str,
    anchor_x: f32,
    baseline: f32,
    size: f32,
    fill: &str,
    mono: bool,
    bold: bool,
    italic: bool,
    anchor: LabelAnchor,
) {
    if text.is_empty() {
        return;
    }
    let width = fonts.str_width(text, size, bold, mono);
    let (svg_anchor, left) = match anchor {
        LabelAnchor::Start => ("start", anchor_x),
        LabelAnchor::Middle => ("middle", anchor_x - width * 0.5),
        LabelAnchor::End => ("end", anchor_x - width),
    };
    let family = if mono {
        "DejaVu Sans Mono, Liberation Mono, monospace"
    } else {
        "DejaVu Sans, Liberation Sans, sans-serif"
    };
    let weight = if bold { "bold" } else { "normal" };
    let fstyle = if italic { "italic" } else { "normal" };
    page.svg_nodes.push_str(&format!(
        r#"<text x="{anchor_x:.2}" y="{baseline:.2}" text-anchor="{svg_anchor}" font-family="{family}" font-size="{size:.2}" font-weight="{weight}" font-style="{fstyle}" fill="{fill}" xml:space="preserve">{}</text>"#,
        xml_escape(text)
    ));
    page.draws.push(PdfDraw::Text {
        x: left,
        baseline,
        size,
        bold,
        italic,
        mono,
        color: parse_hex_color(fill),
        text: text.to_string(),
        strike: false,
        sup: false,
    });
}

fn emit_checkmark(page: &mut PageDraft, x: f32, box_y: f32) {
    page.svg_nodes.push_str(&format!(
        r##"<path d="M {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2}" fill="none" stroke="#ffffff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>"##,
        x + 2.2,
        box_y + 5.2,
        x + 4.3,
        box_y + 7.4,
        x + 7.9,
        box_y + 3.0
    ));
    let color = [255, 255, 255];
    page.draws.push(PdfDraw::Line {
        x1: x + 2.2,
        y1: box_y + 5.2,
        x2: x + 4.3,
        y2: box_y + 7.4,
        color,
        width: 1.5,
    });
    page.draws.push(PdfDraw::Line {
        x1: x + 4.3,
        y1: box_y + 7.4,
        x2: x + 7.9,
        y2: box_y + 3.0,
        color,
        width: 1.5,
    });
}

fn emit_line(page: &mut PageDraft, x1: f32, y1: f32, x2: f32, y2: f32, stroke: &str, width: f32) {
    page.svg_nodes.push_str(&format!(
        r#"<line x1="{x1:.2}" y1="{y1:.2}" x2="{x2:.2}" y2="{y2:.2}" stroke="{stroke}" stroke-width="{width:.2}"/>"#
    ));
    page.draws.push(PdfDraw::Line {
        x1,
        y1,
        x2,
        y2,
        color: parse_hex_color(stroke),
        width,
    });
}

#[allow(clippy::too_many_arguments)]
fn emit_rect(
    page: &mut PageDraft,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    rx: f32,
    fill: Option<&str>,
    stroke: Option<(&str, f32)>,
) {
    push_svg_rect(&mut page.svg_nodes, x, y, w, h, rx, fill, stroke);
    page.draws.push(PdfDraw::Rect {
        x,
        y,
        w,
        h,
        rx,
        fill: fill.map(parse_hex_color),
        stroke: stroke.map(|(color, width)| (parse_hex_color(color), width)),
        bw_hairline: false,
    });
}

fn push_svg_rect(
    svg: &mut String,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    rx: f32,
    fill: Option<&str>,
    stroke: Option<(&str, f32)>,
) {
    let fill_attr = fill.unwrap_or("none");
    let stroke_attr = match stroke {
        Some((color, sw)) => format!(r#" stroke="{color}" stroke-width="{sw:.2}""#),
        None => String::new(),
    };
    if rx > 0.0 {
        svg.push_str(&format!(
            r#"<rect x="{x:.2}" y="{y:.2}" width="{w:.2}" height="{h:.2}" rx="{rx:.2}" ry="{rx:.2}" fill="{fill_attr}"{stroke_attr}/>"#
        ));
    } else {
        svg.push_str(&format!(
            r#"<rect x="{x:.2}" y="{y:.2}" width="{w:.2}" height="{h:.2}" fill="{fill_attr}"{stroke_attr}/>"#
        ));
    }
}

fn parse_hex_color(s: &str) -> [u8; 3] {
    let hex = s.trim_start_matches('#');
    if hex.len() == 6 {
        let r = u8::from_str_radix(&hex[0..2], 16).unwrap_or(0x33);
        let g = u8::from_str_radix(&hex[2..4], 16).unwrap_or(0x33);
        let b = u8::from_str_radix(&hex[4..6], 16).unwrap_or(0x38);
        [r, g, b]
    } else {
        [0x33, 0x33, 0x38]
    }
}

fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        out.push_str(&xml_escape_char(ch));
    }
    out
}

fn xml_escape_char(ch: char) -> String {
    match ch {
        '&' => "&amp;".to_string(),
        '<' => "&lt;".to_string(),
        '>' => "&gt;".to_string(),
        '"' => "&quot;".to_string(),
        '\'' => "&apos;".to_string(),
        c if c.is_control() && c != '\t' => String::new(),
        c => c.to_string(),
    }
}

fn load_jailed_image_rgba(workdir: &Path, abs: &Path) -> Option<(u32, u32, Vec<u8>)> {
    let root = crate::workdir::jail_abs(workdir, Path::new("")).ok()?;
    let rel = abs.strip_prefix(&root).ok()?;
    media::jail_preview_src(workdir, rel.to_str()?).ok()?;
    let bytes = crate::workdir::load_capped_bytes(workdir, rel, media::IMAGE_BYTES_MAX)
        .ok()
        .flatten()?;
    let kind = media::preview_kind(rel, Some(&bytes))?;
    let byte_len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    media::media_load_kind(kind, byte_len).ok()?;
    match kind {
        PreviewKind::Raster => {
            if raster_header(&bytes) != RasterHeader::Ready {
                return None;
            }
            raster_rgba(&bytes)
        }
        PreviewKind::Svg => match svg_raster::rasterize(&bytes, &SvgFetcher::noop()) {
            SvgRaster::Image {
                width,
                height,
                rgba,
                ..
            } => Some((width, height, rgba)),
            SvgRaster::Denied | SvgRaster::Unreadable => None,
        },
        PreviewKind::Pdf => None,
    }
}

/// Lay out and render `src` into light-preview pages at `(page_w_pt, page_h_pt)`.
/// Pure Rust (`pulldown-cmark`, `resvg`/`usvg`, `tiny-skia`, `image`). No widgets and no network.
#[cfg(test)]
#[must_use]
pub fn render_print_pages(
    src: &str,
    workdir: Option<&Path>,
    file_rel: Option<&Path>,
    page_w_pt: f64,
    page_h_pt: f64,
) -> Vec<MdPrintPage> {
    render_print_pages_with_options(
        src,
        workdir,
        file_rel,
        page_w_pt,
        page_h_pt,
        &PrintOptions::default(),
    )
}

/// Lay out and render `src` into light-preview pages at `(page_w_pt, page_h_pt)` with `options`.
/// Pure Rust (`pulldown-cmark`, `resvg`/`usvg`, `tiny-skia`, `image`). No widgets and no network.
#[cfg(test)]
#[must_use]
pub fn render_print_pages_with_options(
    src: &str,
    workdir: Option<&Path>,
    file_rel: Option<&Path>,
    page_w_pt: f64,
    page_h_pt: f64,
    options: &PrintOptions,
) -> Vec<MdPrintPage> {
    let page_w = (page_w_pt.max(144.0)) as f32;
    let page_h = (page_h_pt.max(144.0)) as f32;
    let _ = print_items(src, workdir, file_rel);
    let fonts = print_fonts();
    let mut paginator = Paginator::new(fonts, options, workdir, file_rel, page_w, page_h);
    if options.is_markdown {
        let blocks = parse_markdown(src);
        paginator.emit_blocks(&blocks, 0.0, false);
    } else {
        paginator.emit_plain_document(src);
    }
    let drafts = paginator.finish();

    let width_px = ((page_w * PRINT_SCALE).round() as u32).max(1);
    let height_px = ((page_h * PRINT_SCALE).round() as u32).max(1);
    drafts
        .into_iter()
        .map(|draft| {
            render_page_draft(
                fonts,
                &draft,
                page_w,
                page_h,
                width_px,
                height_px,
                options.print_backgrounds,
                options.color_mode,
            )
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn render_page_draft(
    fonts: &PrintFonts,
    draft: &PageDraft,
    page_w: f32,
    page_h: f32,
    width_px: u32,
    height_px: u32,
    print_backgrounds: bool,
    color_mode: PrintColorMode,
) -> MdPrintPage {
    let mut pixmap = Pixmap::new(width_px, height_px).expect("page pixmap");
    pixmap.fill(tiny_skia::Color::WHITE);

    let full_svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{page_w:.2}" height="{page_h:.2}" viewBox="0 0 {page_w:.2} {page_h:.2}">{}</svg>"#,
        draft.svg_nodes
    );
    let opt = usvg::Options {
        fontdb: Arc::clone(&fonts.fontdb),
        font_family: "DejaVu Sans".to_string(),
        ..usvg::Options::default()
    };
    let mut final_svg = full_svg.clone();
    let mut chip_draws = Vec::new();
    if let Ok(tree) = usvg::Tree::from_str(&full_svg, &opt) {
        let mut chip_rects = Vec::new();
        if print_backgrounds {
            collect_inline_code_chips(tree.root(), &mut chip_rects);
        }
        for (x, y, w, h) in &chip_rects {
            chip_draws.push(PdfDraw::Rect {
                x: x - 2.0,
                y: y - 1.5,
                w: w + 4.0,
                h: h + 3.0,
                rx: 2.5,
                fill: Some([INK_CHIP_BG.0, INK_CHIP_BG.1, INK_CHIP_BG.2]),
                stroke: None,
                bw_hairline: true,
            });
        }
        let paint_chips = color_mode != PrintColorMode::BlackAndWhite && !chip_rects.is_empty();
        if paint_chips {
            let mut chip_svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="{page_w:.2}" height="{page_h:.2}" viewBox="0 0 {page_w:.2} {page_h:.2}">"#
            );
            for (x, y, w, h) in chip_rects {
                push_svg_rect(
                    &mut chip_svg,
                    x - 2.0,
                    y - 1.5,
                    w + 4.0,
                    h + 3.0,
                    2.5,
                    Some("#ececed"),
                    None,
                );
            }
            chip_svg.push_str(&draft.svg_nodes);
            chip_svg.push_str("</svg>");
            if let Ok(with_chips) = usvg::Tree::from_str(&chip_svg, &opt) {
                resvg::render(
                    &with_chips,
                    Transform::from_scale(PRINT_SCALE, PRINT_SCALE),
                    &mut pixmap.as_mut(),
                );
                final_svg = chip_svg;
            } else {
                resvg::render(
                    &tree,
                    Transform::from_scale(PRINT_SCALE, PRINT_SCALE),
                    &mut pixmap.as_mut(),
                );
            }
        } else {
            resvg::render(
                &tree,
                Transform::from_scale(PRINT_SCALE, PRINT_SCALE),
                &mut pixmap.as_mut(),
            );
        }
    }

    let mut rgba = pixmap.take_demultiplied();
    for img in &draft.images {
        composite_image(&mut rgba, width_px, height_px, img);
    }
    apply_color_mode_to_rgba(&mut rgba, color_mode);
    let mut draws = chip_draws;
    draws.extend(draft.draws.iter().cloned());

    MdPrintPage {
        width_pt: f64::from(page_w),
        height_pt: f64::from(page_h),
        width_px,
        height_px,
        rgba,
        vector_svg: final_svg,
        images: draft.images.clone(),
        color_mode,
        draws,
    }
}

fn apply_color_mode_to_rgba(rgba: &mut [u8], mode: PrintColorMode) {
    match mode {
        PrintColorMode::Color => {}
        PrintColorMode::Grayscale => {
            for px in rgba.as_chunks_mut::<4>().0 {
                let luma =
                    ((u32::from(px[0]) * 77 + u32::from(px[1]) * 150 + u32::from(px[2]) * 29) >> 8)
                        as u8;
                px[0] = luma;
                px[1] = luma;
                px[2] = luma;
            }
        }
        PrintColorMode::BlackAndWhite => {
            for px in rgba.as_chunks_mut::<4>().0 {
                let luma =
                    ((u32::from(px[0]) * 77 + u32::from(px[1]) * 150 + u32::from(px[2]) * 29) >> 8)
                        as u8;
                let bw = if luma < 200 { 0u8 } else { 255u8 };
                px[0] = bw;
                px[1] = bw;
                px[2] = bw;
            }
        }
    }
}

fn collect_inline_code_chips(group: &usvg::Group, out: &mut Vec<(f32, f32, f32, f32)>) {
    for node in group.children() {
        match node {
            usvg::Node::Group(g) => collect_inline_code_chips(g, out),
            usvg::Node::Text(text) => {
                for child in text.flattened().children() {
                    if let usvg::Node::Path(path) = child {
                        if is_inline_code_paint(path.fill()) {
                            let b = path.abs_bounding_box();
                            if b.width() > 0.5 && b.height() > 0.5 {
                                out.push((b.left(), b.top(), b.width(), b.height()));
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

fn is_inline_code_paint(fill: Option<&usvg::Fill>) -> bool {
    let Some(fill) = fill else {
        return false;
    };
    matches!(
        fill.paint(),
        usvg::Paint::Color(c) if c.red == 0xc6 && c.green == 0x46 && c.blue == 0x00
    )
}

fn composite_image(dst_rgba: &mut [u8], page_w_px: u32, page_h_px: u32, img: &MdPrintPlacedImage) {
    let dst_x = ((img.x_pt * PRINT_SCALE).round() as i32).max(0) as u32;
    let dst_y = ((img.y_pt * PRINT_SCALE).round() as i32).max(0) as u32;
    let dst_w = ((img.w_pt * PRINT_SCALE).round() as u32).max(1);
    let dst_h = ((img.h_pt * PRINT_SCALE).round() as u32).max(1);
    let Some(src_buf) =
        image::RgbaImage::from_raw(img.width_px, img.height_px, (*img.rgba).clone())
    else {
        return;
    };
    let scaled = image::imageops::resize(
        &src_buf,
        dst_w,
        dst_h,
        image::imageops::FilterType::Lanczos3,
    );
    for sy in 0..dst_h {
        let py = dst_y + sy;
        if py >= page_h_px {
            break;
        }
        for sx in 0..dst_w {
            let px = dst_x + sx;
            if px >= page_w_px {
                break;
            }
            let sp = scaled.get_pixel(sx, sy).0;
            let sa = u32::from(sp[3]);
            if sa == 0 {
                continue;
            }
            let idx = ((py * page_w_px + px) * 4) as usize;
            if sa == 255 {
                dst_rgba[idx] = sp[0];
                dst_rgba[idx + 1] = sp[1];
                dst_rgba[idx + 2] = sp[2];
                dst_rgba[idx + 3] = 255;
            } else {
                let inv = 255 - sa;
                dst_rgba[idx] =
                    ((u32::from(sp[0]) * sa + u32::from(dst_rgba[idx]) * inv) / 255) as u8;
                dst_rgba[idx + 1] =
                    ((u32::from(sp[1]) * sa + u32::from(dst_rgba[idx + 1]) * inv) / 255) as u8;
                dst_rgba[idx + 2] =
                    ((u32::from(sp[2]) * sa + u32::from(dst_rgba[idx + 2]) * inv) / 255) as u8;
                dst_rgba[idx + 3] = 255;
            }
        }
    }
}

/// Lay out and render `src` using the paper size and orientation in `options`.
/// Pure Rust (`pulldown-cmark`, `resvg`/`usvg`, `tiny-skia`, `image`). No widgets and no network.
#[cfg(test)]
#[must_use]
pub fn render_print_document(
    src: &str,
    workdir: Option<&Path>,
    file_rel: Option<&Path>,
    options: &PrintOptions,
) -> Vec<MdPrintPage> {
    let (page_w_pt, page_h_pt) = options.page_dimensions();
    render_print_pages_with_options(src, workdir, file_rel, page_w_pt, page_h_pt, options)
}

/// Lay out and render `src` using the paper size and orientation in `options`,
/// reporting `(completed_pages, total_pages)` and aborting early if `cancel` is set.
/// Pure Rust (`pulldown-cmark`, `resvg`/`usvg`, `tiny-skia`, `image`). No widgets and no network.
#[must_use]
pub fn render_print_document_with_progress(
    src: &str,
    workdir: Option<&Path>,
    file_rel: Option<&Path>,
    options: &PrintOptions,
    cancel: &std::sync::atomic::AtomicBool,
    mut on_progress: impl FnMut(usize, usize),
) -> Option<Vec<MdPrintPage>> {
    use std::sync::atomic::Ordering;

    if cancel.load(Ordering::SeqCst) {
        return None;
    }
    let (page_w_pt, page_h_pt) = options.page_dimensions();
    let page_w = (page_w_pt.max(144.0)) as f32;
    let page_h = (page_h_pt.max(144.0)) as f32;
    let _ = print_items(src, workdir, file_rel);
    let fonts = print_fonts();
    let mut paginator = Paginator::new(fonts, options, workdir, file_rel, page_w, page_h);
    if options.is_markdown {
        let blocks = parse_markdown(src);
        paginator.emit_blocks(&blocks, 0.0, false);
    } else {
        paginator.emit_plain_document(src);
    }
    let drafts = paginator.finish();
    if cancel.load(Ordering::SeqCst) {
        return None;
    }
    let total = drafts.len().max(1);
    on_progress(0, total);

    let width_px = ((page_w * PRINT_SCALE).round() as u32).max(1);
    let height_px = ((page_h * PRINT_SCALE).round() as u32).max(1);
    let mut pages = Vec::with_capacity(total);
    for (idx, draft) in drafts.into_iter().enumerate() {
        if cancel.load(Ordering::SeqCst) {
            return None;
        }
        let page = render_page_draft(
            fonts,
            &draft,
            page_w,
            page_h,
            width_px,
            height_px,
            options.print_backgrounds,
            options.color_mode,
        );
        pages.push(page);
        on_progress(idx + 1, total);
    }
    if cancel.load(Ordering::SeqCst) {
        return None;
    }
    Some(pages)
}

/// Default `.pdf` file name for a Markdown print job title or relative path.
#[must_use]
pub fn pdf_default_filename(title: &str) -> String {
    let stem = Path::new(title.trim())
        .file_stem()
        .and_then(|s| s.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("document");
    format!("{stem}.pdf")
}

/// Encode rendered [`MdPrintPage`]s into a multi-page PDF 1.4 byte vector in pure Rust.
///
/// Text is one visible Standard 14 layer (`BT /F1..F6 ... Tj ET`), placed with the
/// same advances as the preview. Tables, fences, chips, rules, and checkboxes are
/// vector paths. Page content streams are Flate-compressed. Raster `XObject` images
/// are embedded only for a Markdown picture: 24-bit RGB, 8-bit gray, or 1-bit
/// monochrome.
#[must_use]
pub fn encode_print_pdf(pages: &[MdPrintPage]) -> Vec<u8> {
    use std::io::Write as _;

    let fonts = print_fonts();
    let mut out = Vec::with_capacity(32 * 1024);
    out.extend_from_slice(b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n");

    let mut offsets: Vec<usize> = vec![0; 9];
    offsets[1] = out.len();
    out.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");

    for (idx, name) in [
        "Helvetica",
        "Helvetica-Bold",
        "Helvetica-Oblique",
        "Helvetica-BoldOblique",
        "Courier",
        "Courier-Bold",
    ]
    .iter()
    .enumerate()
    {
        let id = 3 + idx;
        offsets[id] = out.len();
        let _ = write!(
            out,
            "{id} 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /{name} /Encoding /WinAnsiEncoding >>\nendobj\n"
        );
    }

    let mut page_obj_ids = Vec::with_capacity(pages.len());

    for page in pages {
        let w_pt = page.width_pt.max(72.0);
        let h_pt = page.height_pt.max(72.0);
        let h_f32 = h_pt as f32;

        let mut img_obj_ids = Vec::with_capacity(page.images.len());
        for img in &page.images {
            let (dict_header, idat) = encode_placed_image_xobject(img, page.color_mode);
            let img_id = offsets.len();
            offsets.push(out.len());
            let _ = write!(
                out,
                "{img_id} 0 obj\n{dict_header} /Length {} >>\nstream\n",
                idat.len()
            );
            out.extend_from_slice(&idat);
            out.extend_from_slice(b"\nendstream\nendobj\n");
            img_obj_ids.push(img_id);
        }

        let content_bytes = build_vector_page_content(fonts, page, h_f32);
        let content_id = offsets.len();
        offsets.push(out.len());
        let _ = write!(
            out,
            "{content_id} 0 obj\n<< /Filter /FlateDecode /Length {} >>\nstream\n",
            content_bytes.len()
        );
        out.extend_from_slice(&content_bytes);
        out.extend_from_slice(b"\nendstream\nendobj\n");

        let mut xobj_entries = String::new();
        for (idx, img_id) in img_obj_ids.iter().enumerate() {
            xobj_entries.push_str(&format!("/Im{idx} {img_id} 0 R "));
        }
        let xobj_dict = if xobj_entries.is_empty() {
            String::new()
        } else {
            format!(" /XObject << {xobj_entries}>>")
        };

        let page_id = offsets.len();
        offsets.push(out.len());
        let _ = write!(
            out,
            "{page_id} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w_pt:.2} {h_pt:.2}] /Resources << /Font << /F1 3 0 R /F2 4 0 R /F3 5 0 R /F4 6 0 R /F5 7 0 R /F6 8 0 R >>{xobj_dict} >> /Contents {content_id} 0 R >>\nendobj\n"
        );
        page_obj_ids.push(page_id);
    }

    offsets[2] = out.len();
    let kids = page_obj_ids
        .iter()
        .map(|id| format!("{id} 0 R"))
        .collect::<Vec<_>>()
        .join(" ");
    let _ = write!(
        out,
        "2 0 obj\n<< /Type /Pages /Kids [{kids}] /Count {} >>\nendobj\n",
        page_obj_ids.len()
    );

    let xref_offset = out.len();
    let entry_count = offsets.len();
    let _ = write!(out, "xref\n0 {entry_count}\n0000000000 65535 f \n");
    for &offset in &offsets[1..] {
        let _ = writeln!(out, "{offset:010} 00000 n ");
    }
    let _ = write!(
        out,
        "trailer\n<< /Size {entry_count} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n"
    );
    out
}

fn build_vector_page_content(fonts: &PrintFonts, page: &MdPrintPage, page_h: f32) -> Vec<u8> {
    use std::fmt::Write as _;

    let mut s = String::with_capacity(8 * 1024);
    for draw in &page.draws {
        match draw {
            PdfDraw::Rect {
                x,
                y,
                w,
                h,
                rx,
                fill,
                stroke,
                bw_hairline,
            } => emit_pdf_rect(
                &mut s,
                *x,
                *y,
                *w,
                *h,
                *rx,
                *fill,
                *stroke,
                *bw_hairline,
                page_h,
                page.color_mode,
            ),
            PdfDraw::TopRounded {
                x,
                y,
                w,
                h,
                r,
                fill,
            } => {
                emit_pdf_top_rounded(&mut s, *x, *y, *w, *h, *r, *fill, page_h, page.color_mode);
            }
            PdfDraw::Line {
                x1,
                y1,
                x2,
                y2,
                color,
                width,
            } => emit_pdf_line(
                &mut s,
                *x1,
                *y1,
                *x2,
                *y2,
                *color,
                *width,
                page_h,
                page.color_mode,
            ),
            PdfDraw::Text {
                x,
                baseline,
                size,
                bold,
                italic,
                mono,
                color,
                text,
                strike,
                sup,
            } => emit_pdf_text_run(
                &mut s,
                fonts,
                *x,
                *baseline,
                *size,
                *bold,
                *italic,
                *mono,
                *color,
                text,
                *strike,
                *sup,
                page_h,
                page.color_mode,
            ),
        }
    }
    for (idx, img) in page.images.iter().enumerate() {
        let pdf_y = page_h - (img.y_pt + img.h_pt);
        let _ = writeln!(
            s,
            "q {:.2} 0 0 {:.2} {:.2} {:.2} cm /Im{idx} Do Q",
            img.w_pt, img.h_pt, img.x_pt, pdf_y
        );
    }
    flate_zlib(s.as_bytes())
}

fn flate_zlib(data: &[u8]) -> Vec<u8> {
    use std::io::Write as _;

    let mut enc = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::new(6));
    if enc.write_all(data).is_err() {
        return data.to_vec();
    }
    enc.finish().unwrap_or_else(|_| data.to_vec())
}

#[derive(Clone, Copy)]
enum PdfInk {
    Rgb(u8, u8, u8),
    Gray(u8),
}

fn luma_of(r: u8, g: u8, b: u8) -> u8 {
    ((u32::from(r) * 77 + u32::from(g) * 150 + u32::from(b) * 29) >> 8) as u8
}

fn is_paper_white(r: u8, g: u8, b: u8) -> bool {
    r > 250 && g > 250 && b > 250
}

fn fill_ink(rgb: [u8; 3], mode: PrintColorMode) -> Option<PdfInk> {
    match mode {
        PrintColorMode::Color => Some(PdfInk::Rgb(rgb[0], rgb[1], rgb[2])),
        PrintColorMode::Grayscale => Some(PdfInk::Gray(luma_of(rgb[0], rgb[1], rgb[2]))),
        PrintColorMode::BlackAndWhite => {
            if luma_of(rgb[0], rgb[1], rgb[2]) >= 210 {
                None
            } else {
                Some(PdfInk::Gray(0))
            }
        }
    }
}

fn stroke_ink(rgb: [u8; 3], mode: PrintColorMode) -> PdfInk {
    match mode {
        PrintColorMode::Color => PdfInk::Rgb(rgb[0], rgb[1], rgb[2]),
        PrintColorMode::Grayscale => PdfInk::Gray(luma_of(rgb[0], rgb[1], rgb[2])),
        PrintColorMode::BlackAndWhite => {
            if is_paper_white(rgb[0], rgb[1], rgb[2]) {
                PdfInk::Gray(255)
            } else {
                PdfInk::Gray(0)
            }
        }
    }
}

fn text_ink(rgb: [u8; 3], mode: PrintColorMode) -> PdfInk {
    match mode {
        PrintColorMode::Color => PdfInk::Rgb(rgb[0], rgb[1], rgb[2]),
        PrintColorMode::Grayscale => PdfInk::Gray(luma_of(rgb[0], rgb[1], rgb[2])),
        PrintColorMode::BlackAndWhite => PdfInk::Gray(0),
    }
}

fn write_pdf_ink(out: &mut String, ink: PdfInk, stroke: bool) {
    use std::fmt::Write as _;

    match ink {
        PdfInk::Rgb(r, g, b) => {
            let rf = f32::from(r) / 255.0;
            let gf = f32::from(g) / 255.0;
            let bf = f32::from(b) / 255.0;
            if stroke {
                let _ = writeln!(out, "{rf:.3} {gf:.3} {bf:.3} RG");
            } else {
                let _ = writeln!(out, "{rf:.3} {gf:.3} {bf:.3} rg");
            }
        }
        PdfInk::Gray(g) => {
            let gf = f32::from(g) / 255.0;
            if stroke {
                let _ = writeln!(out, "{gf:.3} G");
            } else {
                let _ = writeln!(out, "{gf:.3} g");
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_pdf_rect(
    out: &mut String,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    rx: f32,
    fill: Option<[u8; 3]>,
    stroke: Option<([u8; 3], f32)>,
    bw_hairline: bool,
    page_h: f32,
    mode: PrintColorMode,
) {
    use std::fmt::Write as _;

    let fill_paint = fill.and_then(|rgb| fill_ink(rgb, mode));
    let mut stroke_paint = stroke.map(|(rgb, width)| {
        let width =
            if mode == PrintColorMode::BlackAndWhite && !is_paper_white(rgb[0], rgb[1], rgb[2]) {
                width.max(0.75)
            } else {
                width
            };
        (stroke_ink(rgb, mode), width)
    });
    if fill_paint.is_none()
        && stroke_paint.is_none()
        && bw_hairline
        && mode == PrintColorMode::BlackAndWhite
    {
        stroke_paint = Some((PdfInk::Gray(0), 0.6));
    }
    if fill_paint.is_none() && stroke_paint.is_none() {
        return;
    }
    let _ = writeln!(out, "q");
    if let Some(ink) = fill_paint {
        write_pdf_ink(out, ink, false);
    }
    if let Some((ink, width)) = stroke_paint {
        write_pdf_ink(out, ink, true);
        let _ = writeln!(out, "{width:.2} w 1 J 1 j");
    }
    emit_pdf_round_rect(out, x, y, w, h, rx, page_h);
    match (fill_paint.is_some(), stroke_paint.is_some()) {
        (true, true) => {
            let _ = writeln!(out, "B");
        }
        (true, false) => {
            let _ = writeln!(out, "f");
        }
        (false, true) => {
            let _ = writeln!(out, "S");
        }
        (false, false) => {}
    }
    let _ = writeln!(out, "Q");
}

#[allow(clippy::too_many_arguments)]
fn emit_pdf_top_rounded(
    out: &mut String,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    fill: [u8; 3],
    page_h: f32,
    mode: PrintColorMode,
) {
    use std::fmt::Write as _;

    let Some(ink) = fill_ink(fill, mode) else {
        return;
    };
    let _ = writeln!(out, "q");
    write_pdf_ink(out, ink, false);
    emit_pdf_top_round_path(out, x, y, w, h, r, page_h);
    let _ = writeln!(out, "f");
    let _ = writeln!(out, "Q");
}

#[allow(clippy::too_many_arguments)]
fn emit_pdf_line(
    out: &mut String,
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    color: [u8; 3],
    width: f32,
    page_h: f32,
    mode: PrintColorMode,
) {
    use std::fmt::Write as _;

    let ink = stroke_ink(color, mode);
    let width =
        if mode == PrintColorMode::BlackAndWhite && !is_paper_white(color[0], color[1], color[2]) {
            width.max(0.75)
        } else {
            width
        };
    let _ = writeln!(out, "q");
    write_pdf_ink(out, ink, true);
    let _ = writeln!(out, "{width:.2} w 1 J 1 j");
    let _ = writeln!(
        out,
        "{:.2} {:.2} m {:.2} {:.2} l S",
        x1,
        page_h - y1,
        x2,
        page_h - y2
    );
    let _ = writeln!(out, "Q");
}

fn emit_pdf_round_rect(out: &mut String, x: f32, y_top: f32, w: f32, h: f32, rx: f32, page_h: f32) {
    use std::fmt::Write as _;

    let r = rx.min(w * 0.5).min(h * 0.5).max(0.0);
    let y = page_h - (y_top + h);
    if r < 0.05 {
        let _ = writeln!(out, "{x:.2} {y:.2} {w:.2} {h:.2} re");
        return;
    }
    let k = 0.552_284_8 * r;
    let x0 = x;
    let x1 = x + w;
    let y0 = y;
    let y1 = y + h;
    let _ = writeln!(out, "{:.2} {:.2} m", x0 + r, y0);
    let _ = writeln!(out, "{:.2} {:.2} l", x1 - r, y0);
    let _ = writeln!(
        out,
        "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c",
        x1 - r + k,
        y0,
        x1,
        y0 + r - k,
        x1,
        y0 + r
    );
    let _ = writeln!(out, "{:.2} {:.2} l", x1, y1 - r);
    let _ = writeln!(
        out,
        "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c",
        x1,
        y1 - r + k,
        x1 - r + k,
        y1,
        x1 - r,
        y1
    );
    let _ = writeln!(out, "{:.2} {:.2} l", x0 + r, y1);
    let _ = writeln!(
        out,
        "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c",
        x0 + r - k,
        y1,
        x0,
        y1 - r + k,
        x0,
        y1 - r
    );
    let _ = writeln!(out, "{:.2} {:.2} l", x0, y0 + r);
    let _ = writeln!(
        out,
        "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c",
        x0,
        y0 + r - k,
        x0 + r - k,
        y0,
        x0 + r,
        y0
    );
    let _ = writeln!(out, "h");
}

fn emit_pdf_top_round_path(
    out: &mut String,
    x: f32,
    y_top: f32,
    w: f32,
    h: f32,
    r: f32,
    page_h: f32,
) {
    use std::fmt::Write as _;

    let r = r.min(h).min(w * 0.5).max(0.0);
    let y0 = page_h - (y_top + h);
    let y1 = page_h - y_top;
    if r < 0.05 {
        let _ = writeln!(out, "{x:.2} {y0:.2} {w:.2} {h:.2} re");
        return;
    }
    let k = 0.552_284_8 * r;
    let x1 = x + w;
    let _ = writeln!(out, "{:.2} {:.2} m", x, y0);
    let _ = writeln!(out, "{:.2} {:.2} l", x, y1 - r);
    let _ = writeln!(
        out,
        "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c",
        x,
        y1 - r + k,
        x + r - k,
        y1,
        x + r,
        y1
    );
    let _ = writeln!(out, "{:.2} {:.2} l", x1 - r, y1);
    let _ = writeln!(
        out,
        "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c",
        x1 - r + k,
        y1,
        x1,
        y1 - r + k,
        x1,
        y1 - r
    );
    let _ = writeln!(out, "{:.2} {:.2} l", x1, y0);
    let _ = writeln!(out, "h");
}

#[allow(clippy::too_many_arguments)]
fn emit_pdf_text_run(
    out: &mut String,
    fonts: &PrintFonts,
    x: f32,
    baseline: f32,
    size: f32,
    bold: bool,
    italic: bool,
    mono: bool,
    color: [u8; 3],
    text: &str,
    strike: bool,
    sup: bool,
    page_h: f32,
    mode: PrintColorMode,
) {
    use std::fmt::Write as _;

    if text.is_empty() {
        return;
    }
    let font = match (mono, bold, italic) {
        (true, true, _) => "/F6",
        (true, false, _) => "/F5",
        (false, true, true) => "/F4",
        (false, true, false) => "/F2",
        (false, false, true) => "/F3",
        (false, false, false) => "/F1",
    };
    let baseline = if sup {
        baseline - size * 0.35
    } else {
        baseline
    };
    let pdf_y = page_h - baseline;
    write_pdf_ink(out, text_ink(color, mode), false);
    let _ = writeln!(out, "BT {font} {size:.2} Tf");
    let mut cursor = x;
    for ch in text.chars() {
        let adv = fonts.char_width(ch, size, bold, mono);
        if let Some(glyph) = pdf_winansi_glyph(ch) {
            let _ = writeln!(out, "1 0 0 1 {cursor:.2} {pdf_y:.2} Tm ({glyph}) Tj");
        }
        cursor += adv;
    }
    let _ = writeln!(out, "ET");
    if strike && cursor > x {
        let mid = baseline - size * 0.30;
        emit_pdf_line(
            out,
            x,
            mid,
            cursor,
            mid,
            color,
            (size * 0.06).max(0.4),
            page_h,
            mode,
        );
    }
}

fn pdf_winansi_glyph(ch: char) -> Option<String> {
    match ch {
        '(' => Some("\\(".to_string()),
        ')' => Some("\\)".to_string()),
        '\\' => Some("\\\\".to_string()),
        c if (' '..='~').contains(&c) => Some(c.to_string()),
        '•' => Some("*".to_string()),
        '—' | '–' => Some("-".to_string()),
        '→' => Some(">".to_string()),
        c if c.is_whitespace() => Some(" ".to_string()),
        _ => None,
    }
}
fn encode_placed_image_xobject(
    img: &MdPrintPlacedImage,
    mode: PrintColorMode,
) -> (String, Vec<u8>) {
    use image::ImageEncoder as _;

    let w = img.width_px.max(1);
    let h = img.height_px.max(1);
    let pixel_count = (w as usize).saturating_mul(h as usize);
    match mode {
        PrintColorMode::Color => {
            let mut rgb = Vec::with_capacity(pixel_count * 3);
            for px in img.rgba.as_chunks::<4>().0.iter().take(pixel_count) {
                let a = u32::from(px[3]);
                let inv = 255 - a;
                rgb.push(((u32::from(px[0]) * a + 255 * inv) / 255) as u8);
                rgb.push(((u32::from(px[1]) * a + 255 * inv) / 255) as u8);
                rgb.push(((u32::from(px[2]) * a + 255 * inv) / 255) as u8);
            }
            let mut png = Vec::new();
            let _ = image::codecs::png::PngEncoder::new(&mut png).write_image(
                &rgb,
                w,
                h,
                image::ExtendedColorType::Rgb8,
            );
            let header = format!(
                "<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Interpolate true /Filter /FlateDecode /DecodeParms << /Predictor 15 /Colors 3 /BitsPerComponent 8 /Columns {w} >>"
            );
            (header, extract_png_idat(&png))
        }
        PrintColorMode::Grayscale => {
            let mut gray = Vec::with_capacity(pixel_count);
            for px in img.rgba.as_chunks::<4>().0.iter().take(pixel_count) {
                let a = u32::from(px[3]);
                let inv = 255 - a;
                let r = (u32::from(px[0]) * a + 255 * inv) / 255;
                let g = (u32::from(px[1]) * a + 255 * inv) / 255;
                let b = (u32::from(px[2]) * a + 255 * inv) / 255;
                gray.push(((r * 77 + g * 150 + b * 29) >> 8) as u8);
            }
            let mut png = Vec::new();
            let _ = image::codecs::png::PngEncoder::new(&mut png).write_image(
                &gray,
                w,
                h,
                image::ExtendedColorType::L8,
            );
            let header = format!(
                "<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceGray /BitsPerComponent 8 /Interpolate true /Filter /FlateDecode /DecodeParms << /Predictor 15 /Colors 1 /BitsPerComponent 8 /Columns {w} >>"
            );
            (header, extract_png_idat(&png))
        }
        PrintColorMode::BlackAndWhite => {
            let row_bytes = (w as usize).div_ceil(8);
            let mut packed = vec![0u8; row_bytes * (h as usize)];
            let rows = img.rgba.as_chunks::<4>().0;
            for y in 0..(h as usize) {
                let row_start = y * (w as usize);
                for x in 0..(w as usize) {
                    let px = rows
                        .get(row_start + x)
                        .copied()
                        .unwrap_or([255, 255, 255, 255]);
                    let a = u32::from(px[3]);
                    let inv = 255 - a;
                    let r = (u32::from(px[0]) * a + 255 * inv) / 255;
                    let g = (u32::from(px[1]) * a + 255 * inv) / 255;
                    let b = (u32::from(px[2]) * a + 255 * inv) / 255;
                    let luma = (r * 77 + g * 150 + b * 29) >> 8;
                    if luma >= 160 {
                        packed[y * row_bytes + (x / 8)] |= 1 << (7 - (x % 8));
                    }
                }
            }
            let header = format!(
                "<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceGray /BitsPerComponent 1 /Interpolate false /Filter /FlateDecode"
            );
            (header, flate_zlib(&packed))
        }
    }
}

fn extract_png_idat(png: &[u8]) -> Vec<u8> {
    if png.len() < 8 || &png[..8] != b"\x89PNG\r\n\x1a\n" {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut pos = 8usize;
    while pos + 8 <= png.len() {
        let Ok(len_bytes) = <[u8; 4]>::try_from(&png[pos..pos + 4]) else {
            break;
        };
        let len = u32::from_be_bytes(len_bytes) as usize;
        let kind = &png[pos + 4..pos + 8];
        let data_start = pos + 8;
        let Some(data_end) = data_start.checked_add(len) else {
            break;
        };
        if data_end > png.len() {
            break;
        }
        if kind == b"IDAT" {
            out.extend_from_slice(&png[data_start..data_end]);
        } else if kind == b"IEND" {
            break;
        }
        pos = data_end.saturating_add(4);
    }
    out
}

#[cfg(test)]
#[path = "print_tests.rs"]
mod print_tests;
