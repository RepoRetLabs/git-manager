//! GTK print dialog for one Markdown buffer. The item list is built once per
//! Ctrl+P, not while typing. Cancel does not write the buffer.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk::cairo::{self, Context};
use gtk::prelude::*;

use crate::host::linux::common::preview::paint;
use crate::markdown::print::{print_items, MdPrintItem, MdPrintPiece};
use crate::preview::decode::{raster_header, RasterHeader};
use crate::preview::media::{self, PreviewKind};

const MARGIN: f64 = 36.0;
const IMAGE_MAX_H: f64 = 180.0;

struct Run {
    indent: f64,
    quote: bool,
    band: bool,
    kind: RunKind,
}

enum RunKind {
    Spans(Vec<Span>),
    Rule(Ink),
    Image { rel: PathBuf },
    Gap(f64),
}

struct Span {
    text: String,
    size: f64,
    ink: Ink,
    bold: bool,
    mono: bool,
    chip: bool,
}

/// Opaque light-preview colors. Named GTK colors in the light `.repo-md-*`
/// rules are painted on `#ffffff`, so the page does not follow the live theme.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ink {
    /// `.repo-md label` / headings: `@theme_fg_color` `RGB(0 0 6 / 80%)` on white.
    Body,
    /// Same ink as the body. Headings are heavier, not a second color.
    Heading,
    /// `.repo-md label link`: light `@accent_color` `#0461be`.
    Link,
    /// Light inline code (`orange_5` `#c64600`).
    Code,
    /// `.repo-md-quote label`: `alpha(@theme_fg_color, 0.55)` on white.
    Quote,
    /// `.repo-md-hr` / heading rules: light `@borders`.
    Rule,
    /// `.repo-md-fence`: `alpha(@theme_fg_color, 0.06)` on white.
    CodeBg,
    /// Quote rule: `alpha(@theme_fg_color, 0.18)` on white.
    QuoteBar,
    /// `.repo-md-alert-tip`: light `@success_color`.
    Tip,
    /// `.repo-md-alert-warning`: light `@warning_color`.
    Warning,
    /// `.repo-md-alert-caution`: light `@error_color`.
    Caution,
}

fn ink_rgb(ink: Ink) -> (f64, f64, f64) {
    let hex = match ink {
        Ink::Body | Ink::Heading => 0x33_33_38,
        Ink::Link => 0x04_61_be,
        Ink::Code => 0xc6_46_00,
        Ink::Quote => 0x73_73_76,
        Ink::Rule => 0xe0_e0_e1,
        Ink::CodeBg => 0xf0_f0_f0,
        Ink::QuoteBar => 0xd1_d1_d2,
        Ink::Tip => 0x00_7c_3d,
        Ink::Warning => 0x90_54_00,
        Ink::Caution => 0xc3_00_00,
    };
    (
        f64::from((hex >> 16) & 0xff) / 255.0,
        f64::from((hex >> 8) & 0xff) / 255.0,
        f64::from(hex & 0xff) / 255.0,
    )
}

#[derive(Clone)]
enum Op {
    Text {
        text: String,
        x: f64,
        y: f64,
        size: f64,
        bold: bool,
        mono: bool,
        ink: Ink,
    },
    Rule {
        x: f64,
        y: f64,
        w: f64,
        ink: Ink,
    },
    VRule {
        x: f64,
        y: f64,
        h: f64,
        ink: Ink,
    },
    Fill {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        ink: Ink,
    },
    Image {
        rel: PathBuf,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
    },
}

/// Open the system print dialog for `src`. PDF is a destination that dialog
/// already offers. The buffer is only read.
pub(crate) fn present_markdown_print(
    window: &impl IsA<gtk::Window>,
    title: &str,
    src: &str,
    workdir: Option<&Path>,
    file_rel: Option<&Path>,
) {
    let op = markdown_print_operation(title, src, workdir, file_rel);
    let _ = op.run(gtk::PrintOperationAction::PrintDialog, Some(window));
}

fn markdown_print_operation(
    title: &str,
    src: &str,
    workdir: Option<&Path>,
    file_rel: Option<&Path>,
) -> gtk::PrintOperation {
    let items = Rc::new(print_items(src, workdir, file_rel));
    let pages = Rc::new(RefCell::new(Vec::<Vec<Op>>::new()));
    let workdir = workdir.map(Path::to_path_buf);
    let op = gtk::PrintOperation::new();
    op.set_job_name(title);
    op.set_unit(gtk::Unit::Points);
    op.set_embed_page_setup(true);
    op.set_n_pages(1);
    let items_for_begin = Rc::clone(&items);
    let pages_for_begin = Rc::clone(&pages);
    let workdir_for_begin = workdir.clone();
    op.connect_begin_print(move |op, ctx| {
        let built = paginate(ctx, &items_for_begin, workdir_for_begin.as_deref());
        let count = i32::try_from(built.len().max(1)).unwrap_or(i32::MAX);
        op.set_n_pages(count);
        *pages_for_begin.borrow_mut() = built;
    });
    let items_for_draw = Rc::clone(&items);
    let pages_for_draw = Rc::clone(&pages);
    let workdir_for_draw = workdir;
    op.connect_draw_page(move |_op, ctx, page_nr| {
        draw_dialog_page(
            ctx,
            &pages_for_draw,
            &items_for_draw,
            page_nr,
            workdir_for_draw.as_deref(),
        );
    });
    op
}

/// Paint one dialog page. The preview can emit `draw-page` while `pages` is
/// still empty, and that call is the only paint the dialog shows.
fn draw_dialog_page(
    ctx: &gtk::PrintContext,
    pages: &RefCell<Vec<Vec<Op>>>,
    items: &[MdPrintItem],
    page_nr: i32,
    workdir: Option<&Path>,
) {
    let index = usize::try_from(page_nr).unwrap_or(usize::MAX);
    let mut page = {
        let pages = pages.borrow();
        pages.get(index).cloned()
    };
    if page.is_none() {
        let built = paginate(ctx, items, workdir);
        let mut slot = pages.borrow_mut();
        if slot.get(index).is_none() {
            *slot = built;
        }
        page = slot.get(index).cloned();
    }
    if let Some(page) = page {
        draw_page(ctx, &page, workdir);
    }
}

fn paginate(
    ctx: &gtk::PrintContext,
    items: &[MdPrintItem],
    workdir: Option<&Path>,
) -> Vec<Vec<Op>> {
    let cr = ctx.cairo_context();
    let page_w = ctx.width().max(144.0);
    let page_h = ctx.height().max(144.0);
    let content_w = (page_w - MARGIN * 2.0).max(72.0);
    let bottom = page_h - MARGIN;
    let runs = flatten(items);
    let mut pages = Vec::new();
    let mut page = Vec::new();
    let mut y = MARGIN;
    for run in &runs {
        let height = run_height(&cr, run, content_w, workdir);
        if y > MARGIN && y + height > bottom {
            pages.push(std::mem::take(&mut page));
            y = MARGIN;
        }
        place_run(&cr, run, MARGIN, y, content_w, workdir, &mut page);
        y += height;
    }
    if pages.is_empty() || !page.is_empty() {
        pages.push(page);
    }
    pages
}

fn flatten(items: &[MdPrintItem]) -> Vec<Run> {
    let mut out = Vec::new();
    flatten_into(items, 0.0, false, &mut out);
    out
}

fn flatten_into(items: &[MdPrintItem], indent: f64, quote: bool, out: &mut Vec<Run>) {
    for item in items {
        match item {
            MdPrintItem::Heading { level, text } => {
                out.push(text_run(
                    text,
                    heading_size(*level),
                    true,
                    false,
                    Ink::Heading,
                    indent,
                ));
                if *level <= 2 {
                    out.push(rule_run(indent, Ink::Rule));
                } else if *level == 3 {
                    out.push(rule_run(indent, Ink::CodeBg));
                }
                out.push(gap_run(indent, 8.0));
            }
            MdPrintItem::Paragraph(pieces) => {
                out.push(paragraph_run(pieces, indent, quote));
                out.push(gap_run(indent, 8.0));
            }
            MdPrintItem::Task { checked, text } => {
                let mark = if *checked { "[x]" } else { "[ ]" };
                out.push(text_run(
                    &format!("{mark} {text}"),
                    11.0,
                    false,
                    false,
                    list_ink(quote),
                    indent,
                ));
                out.push(gap_run(indent, 4.0));
            }
            MdPrintItem::Bullet {
                ordered,
                number,
                text,
            } => {
                let mark = if *ordered {
                    format!("{number}.")
                } else {
                    "•".to_string()
                };
                out.push(text_run(
                    &format!("{mark} {text}"),
                    11.0,
                    false,
                    false,
                    list_ink(quote),
                    indent,
                ));
                out.push(gap_run(indent, 4.0));
            }
            MdPrintItem::Table { header, rows } => {
                out.push(text_run(
                    &table_line(header),
                    10.0,
                    true,
                    true,
                    list_ink(quote),
                    indent,
                ));
                for row in rows {
                    out.push(text_run(
                        &table_line(row),
                        10.0,
                        false,
                        true,
                        list_ink(quote),
                        indent,
                    ));
                }
                out.push(gap_run(indent, 8.0));
            }
            MdPrintItem::Alert { title, body } => {
                out.push(text_run(title, 12.0, true, false, alert_ink(title), indent));
                flatten_into(body, indent + 12.0, quote, out);
            }
            MdPrintItem::Fence { label, body } => {
                if !label.is_empty() {
                    out.push(band_run(label, 9.0, true, Ink::Quote, indent));
                }
                out.push(band_run(body, 9.0, false, Ink::Body, indent));
                out.push(gap_run(indent, 8.0));
            }
            MdPrintItem::Footnote { label, body } => {
                out.push(text_run(label, 10.0, true, false, Ink::Body, indent));
                flatten_into(body, indent + 12.0, quote, out);
            }
            MdPrintItem::Quote(body) => flatten_into(body, indent + 16.0, true, out),
            MdPrintItem::Image { rel } => {
                out.push(Run {
                    indent,
                    quote: false,
                    band: false,
                    kind: RunKind::Image { rel: rel.clone() },
                });
                out.push(gap_run(indent, 8.0));
            }
            MdPrintItem::Rule => {
                out.push(rule_run(indent, Ink::Rule));
                out.push(gap_run(indent, 8.0));
            }
        }
    }
}

fn gap_run(indent: f64, points: f64) -> Run {
    Run {
        indent,
        quote: false,
        band: false,
        kind: RunKind::Gap(points),
    }
}

fn rule_run(indent: f64, ink: Ink) -> Run {
    Run {
        indent,
        quote: false,
        band: false,
        kind: RunKind::Rule(ink),
    }
}

fn text_run(text: &str, size: f64, bold: bool, mono: bool, ink: Ink, indent: f64) -> Run {
    span_run(
        vec![Span {
            text: text.to_string(),
            size,
            ink,
            bold,
            mono,
            chip: false,
        }],
        indent,
        false,
        false,
    )
}

fn band_run(text: &str, size: f64, bold: bool, ink: Ink, indent: f64) -> Run {
    span_run(
        vec![Span {
            text: text.to_string(),
            size,
            ink,
            bold,
            mono: true,
            chip: false,
        }],
        indent,
        false,
        true,
    )
}

fn paragraph_run(pieces: &[MdPrintPiece], indent: f64, quote: bool) -> Run {
    let body = list_ink(quote);
    let spans = pieces
        .iter()
        .map(|piece| match piece {
            MdPrintPiece::Text(text) => Span {
                text: text.clone(),
                size: 11.0,
                ink: body,
                bold: false,
                mono: false,
                chip: false,
            },
            MdPrintPiece::Code(text) => Span {
                text: text.clone(),
                size: 10.0,
                ink: Ink::Code,
                bold: false,
                mono: true,
                chip: true,
            },
            MdPrintPiece::Link(text) => Span {
                text: text.clone(),
                size: 11.0,
                ink: Ink::Link,
                bold: false,
                mono: false,
                chip: false,
            },
        })
        .collect();
    span_run(spans, indent, quote, false)
}

fn span_run(spans: Vec<Span>, indent: f64, quote: bool, band: bool) -> Run {
    Run {
        indent,
        quote,
        band,
        kind: RunKind::Spans(spans),
    }
}

fn list_ink(quote: bool) -> Ink {
    if quote {
        Ink::Quote
    } else {
        Ink::Body
    }
}

fn alert_ink(title: &str) -> Ink {
    match title {
        "Tip" => Ink::Tip,
        "Warning" => Ink::Warning,
        "Caution" => Ink::Caution,
        _ => Ink::Link,
    }
}

fn heading_size(level: u8) -> f64 {
    let em = 11.0;
    match level {
        1 => em * 2.0,
        2 => em * 1.5,
        3 => em * 1.25,
        4 => em,
        5 => em * 0.875,
        _ => em * 0.85,
    }
}

fn table_line(cells: &[String]) -> String {
    cells.join(" | ")
}

fn run_height(cr: &Context, run: &Run, content_w: f64, workdir: Option<&Path>) -> f64 {
    match &run.kind {
        RunKind::Gap(points) => *points,
        RunKind::Rule(_) => 8.0,
        RunKind::Spans(spans) => {
            let width = (content_w - run.indent).max(36.0);
            layout_spans(cr, spans, 0.0, 0.0, width, run.quote, run.band).1
        }
        RunKind::Image { rel } => image_box(workdir, rel, content_w - run.indent)
            .map(|(_, _, h)| h)
            .unwrap_or(0.0),
    }
}

fn place_run(
    cr: &Context,
    run: &Run,
    margin: f64,
    y: f64,
    content_w: f64,
    workdir: Option<&Path>,
    page: &mut Vec<Op>,
) {
    let x = margin + run.indent;
    let width = (content_w - run.indent).max(36.0);
    match &run.kind {
        RunKind::Gap(_) => {}
        RunKind::Rule(ink) => page.push(Op::Rule {
            x,
            y: y + 3.0,
            w: width,
            ink: *ink,
        }),
        RunKind::Spans(spans) => {
            let (ops, _) = layout_spans(cr, spans, x, y, width, run.quote, run.band);
            page.extend(ops);
        }
        RunKind::Image { rel } => {
            if let Some((_, w, h)) = image_box(workdir, rel, width) {
                page.push(Op::Image {
                    rel: rel.clone(),
                    x,
                    y,
                    w,
                    h,
                });
            }
        }
    }
}

struct Frag {
    text: String,
    size: f64,
    ink: Ink,
    bold: bool,
    mono: bool,
    chip: bool,
    w: f64,
}

fn layout_spans(
    cr: &Context,
    spans: &[Span],
    x0: f64,
    y0: f64,
    width: f64,
    quote: bool,
    band: bool,
) -> (Vec<Op>, f64) {
    let lines = span_lines(cr, spans, width);
    let mut ops = Vec::new();
    let mut y = y0;
    for line in lines {
        let line = coalesce_line(line);
        let step = line_step(cr, &line);
        if band {
            ops.push(Op::Fill {
                x: x0,
                y,
                w: width,
                h: step,
                ink: Ink::CodeBg,
            });
        }
        if quote {
            ops.push(Op::VRule {
                x: x0 - 12.0,
                y,
                h: step,
                ink: Ink::QuoteBar,
            });
        }
        let mut x = x0;
        for frag in line {
            if frag.chip {
                ops.push(Op::Fill {
                    x,
                    y,
                    w: frag.w.max(1.0),
                    h: step,
                    ink: Ink::CodeBg,
                });
            }
            ops.push(Op::Text {
                text: frag.text,
                x,
                y,
                size: frag.size,
                bold: frag.bold,
                mono: frag.mono,
                ink: frag.ink,
            });
            x += frag.w;
        }
        y += step;
    }
    (ops, y - y0)
}

fn span_lines(cr: &Context, spans: &[Span], width: f64) -> Vec<Vec<Frag>> {
    let mut lines = Vec::new();
    let mut line = Vec::new();
    let mut line_w = 0.0;
    for span in spans {
        let mut parts = span.text.split('\n');
        if let Some(first) = parts.next() {
            push_span_part(cr, span, first, width, &mut lines, &mut line, &mut line_w);
        }
        for part in parts {
            lines.push(std::mem::take(&mut line));
            line_w = 0.0;
            push_span_part(cr, span, part, width, &mut lines, &mut line, &mut line_w);
        }
    }
    if lines.is_empty() || !line.is_empty() {
        lines.push(line);
    }
    if lines.is_empty() {
        lines.push(Vec::new());
    }
    lines
}

fn push_span_part(
    cr: &Context,
    span: &Span,
    part: &str,
    width: f64,
    lines: &mut Vec<Vec<Frag>>,
    line: &mut Vec<Frag>,
    line_w: &mut f64,
) {
    if part.is_empty() {
        return;
    }
    for (text, is_space) in span_tokens(part) {
        use_font(cr, span.size, span.bold, span.mono);
        let w = text_width(cr, &text);
        if is_space && *line_w == 0.0 {
            continue;
        }
        if !line.is_empty() && *line_w + w > width {
            if is_space {
                continue;
            }
            lines.push(std::mem::take(line));
            *line_w = 0.0;
        }
        line.push(Frag {
            text,
            size: span.size,
            ink: span.ink,
            bold: span.bold,
            mono: span.mono,
            chip: span.chip,
            w,
        });
        *line_w += w;
    }
}

fn span_tokens(part: &str) -> Vec<(String, bool)> {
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

fn coalesce_line(line: Vec<Frag>) -> Vec<Frag> {
    let mut out = Vec::new();
    for frag in line {
        let same = out.last().is_some_and(|prev: &Frag| {
            prev.size == frag.size
                && prev.bold == frag.bold
                && prev.mono == frag.mono
                && prev.chip == frag.chip
                && prev.ink == frag.ink
        });
        if same {
            let prev = out.last_mut().expect("same style");
            prev.text.push_str(&frag.text);
            prev.w += frag.w;
        } else {
            out.push(frag);
        }
    }
    out
}

fn line_step(cr: &Context, line: &[Frag]) -> f64 {
    let mut step = 12.0_f64;
    for frag in line {
        use_font(cr, frag.size, frag.bold, frag.mono);
        step = step.max(line_height(cr));
    }
    step
}

fn text_width(cr: &Context, text: &str) -> f64 {
    cr.text_extents(text)
        .map(|ext| ext.width().max(0.0))
        .unwrap_or(0.0)
}

fn draw_page(ctx: &gtk::PrintContext, ops: &[Op], workdir: Option<&Path>) {
    let cr = ctx.cairo_context();
    cr.set_source_rgb(1.0, 1.0, 1.0);
    cr.rectangle(0.0, 0.0, ctx.width().max(1.0), ctx.height().max(1.0));
    let _ = cr.fill();
    for op in ops {
        match op {
            Op::Text {
                text,
                x,
                y,
                size,
                bold,
                mono,
                ink,
            } => {
                set_ink(&cr, *ink);
                use_font(&cr, *size, *bold, *mono);
                let ascent = cr.font_extents().map(|ext| ext.ascent()).unwrap_or(*size);
                cr.move_to(*x, y + ascent);
                let _ = cr.show_text(text);
            }
            Op::Rule { x, y, w, ink } => {
                set_ink(&cr, *ink);
                cr.set_line_width(1.0);
                cr.move_to(*x, *y);
                cr.line_to(x + w, *y);
                let _ = cr.stroke();
            }
            Op::VRule { x, y, h, ink } => {
                set_ink(&cr, *ink);
                cr.set_line_width(3.0);
                cr.move_to(*x, *y);
                cr.line_to(*x, y + h);
                let _ = cr.stroke();
            }
            Op::Fill { x, y, w, h, ink } => {
                set_ink(&cr, *ink);
                cr.rectangle(*x, *y, *w, *h);
                let _ = cr.fill();
            }
            Op::Image { rel, x, y, w, h } => {
                draw_image(&cr, workdir, rel, *x, *y, *w, *h);
            }
        }
    }
}

fn set_ink(cr: &Context, ink: Ink) {
    let (red, green, blue) = ink_rgb(ink);
    cr.set_source_rgb(red, green, blue);
}

fn use_font(cr: &Context, size: f64, bold: bool, mono: bool) {
    let family = if mono { "Monospace" } else { "Sans" };
    let weight = if bold {
        cairo::FontWeight::Bold
    } else {
        cairo::FontWeight::Normal
    };
    cr.select_font_face(family, cairo::FontSlant::Normal, weight);
    cr.set_font_size(size);
}

fn line_height(cr: &Context) -> f64 {
    cr.font_extents()
        .map(|ext| ext.height().max(1.0))
        .unwrap_or(12.0)
}

fn image_box(
    workdir: Option<&Path>,
    rel: &Path,
    max_w: f64,
) -> Option<(gtk::gdk::Texture, f64, f64)> {
    let texture = load_print_image(workdir?, rel)?;
    let px_w = f64::from(texture.width().max(1));
    let px_h = f64::from(texture.height().max(1));
    let fit = (max_w / px_w).min(IMAGE_MAX_H / px_h).min(1.0).max(0.01);
    Some((texture, px_w * fit, px_h * fit))
}

fn draw_image(cr: &Context, workdir: Option<&Path>, rel: &Path, x: f64, y: f64, w: f64, h: f64) {
    let Some(workdir) = workdir else {
        return;
    };
    let Some(texture) = load_print_image(workdir, rel) else {
        return;
    };
    let Some(surface) = texture_surface(&texture) else {
        return;
    };
    let px_w = f64::from(texture.width().max(1));
    let px_h = f64::from(texture.height().max(1));
    let _ = cr.save();
    cr.translate(x, y);
    cr.scale(w / px_w, h / px_h);
    let _ = cr.set_source_surface(&surface, 0.0, 0.0);
    let _ = cr.paint();
    let _ = cr.restore();
}

fn texture_surface(texture: &gtk::gdk::Texture) -> Option<cairo::ImageSurface> {
    let width = texture.width();
    let height = texture.height();
    if width <= 0 || height <= 0 {
        return None;
    }
    let stride = cairo::Format::ARgb32
        .stride_for_width(u32::try_from(width).ok()?)
        .ok()?;
    let rows = usize::try_from(height).ok()?;
    let stride_usize = usize::try_from(stride).ok()?;
    let mut data = vec![0u8; stride_usize.checked_mul(rows)?];
    texture.download(&mut data, stride_usize);
    cairo::ImageSurface::create_for_data(data, cairo::Format::ARgb32, width, height, stride).ok()
}

fn load_print_image(workdir: &Path, rel: &Path) -> Option<gtk::gdk::Texture> {
    let rel_str = rel.to_str()?;
    media::jail_preview_src(workdir, rel_str).ok()?;
    let loaded = crate::workdir::load_capped_bytes(workdir, rel, media::IMAGE_BYTES_MAX);
    let bytes = loaded.ok().flatten()?;
    if print_image_denied(rel, &bytes) {
        return None;
    }
    let kind = media::preview_kind(rel, Some(&bytes))?;
    match kind {
        PreviewKind::Raster | PreviewKind::Svg => paint::texture_from_media_bytes(kind, &bytes),
        PreviewKind::Pdf => None,
    }
}

fn print_image_denied(path: &Path, bytes: &[u8]) -> bool {
    let Some(kind) = media::preview_kind(path, Some(bytes)) else {
        return true;
    };
    let byte_len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if media::media_load_kind(kind, byte_len).is_err() {
        return true;
    }
    match kind {
        PreviewKind::Pdf => true,
        PreviewKind::Svg => std::str::from_utf8(bytes)
            .map(media::svg_risk_denied)
            .unwrap_or(true),
        PreviewKind::Raster => raster_header(bytes) != RasterHeader::Ready,
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use gtk::prelude::PrintOperationExt;

    use super::markdown_print_operation;
    use crate::markdown::print::print_items;

    /// Dark pixels on page 1. A blank print has none.
    fn page_ink(bytes: &[u8]) -> usize {
        use hayro::hayro_interpret::InterpreterSettings;
        use hayro::hayro_syntax::Pdf;
        use hayro::vello_cpu::color::palette::css::WHITE;
        use hayro::{render, RenderCache, RenderSettings};

        let pdf = Pdf::new(bytes.to_vec()).expect("pdf");
        let page = pdf.pages().first().expect("page");
        let (width_pt, height_pt) = page.render_dimensions();
        let pix_w = u16::try_from(width_pt.round() as u32).unwrap_or(1).max(1);
        let pix_h = u16::try_from(height_pt.round() as u32).unwrap_or(1).max(1);
        let settings = RenderSettings {
            x_scale: f32::from(pix_w) / width_pt,
            y_scale: f32::from(pix_h) / height_pt,
            width: Some(pix_w),
            height: Some(pix_h),
            bg_color: WHITE,
            ..Default::default()
        };
        let pixmap = render(
            page,
            &RenderCache::new(),
            &InterpreterSettings::default(),
            &settings,
        );
        pixmap
            .take_unpremultiplied()
            .into_iter()
            .filter(|px| px.r < 250 || px.g < 250 || px.b < 250)
            .count()
    }

    #[test]
    fn printed_page_draws_a_heading() {
        let _ = adw::init();
        let dir = tempfile::tempdir().expect("tmp");
        let path = dir.path().join("note.pdf");
        let op = markdown_print_operation(
            "note",
            "# Visible heading\n\nA paragraph of words.\n",
            None,
            None,
        );
        op.set_export_filename(&path);
        let parent: Option<&gtk::Window> = None;
        op.run(gtk::PrintOperationAction::Export, parent)
            .expect("export");
        let bytes = std::fs::read(&path).expect("pdf bytes");
        let ink = page_ink(&bytes);
        assert!(
            ink > 40,
            "a heading and a paragraph draw no visible ink on the printed page (ink={ink})"
        );
    }

    fn pdf_text(bytes: &[u8]) -> String {
        #[link(name = "z")]
        unsafe extern "C" {
            fn uncompress(
                dest: *mut u8,
                dest_len: *mut libc::c_ulong,
                source: *const u8,
                source_len: libc::c_ulong,
            ) -> i32;
        }
        let mut out = String::new();
        let mut rest = bytes;
        while let Some(at) = rest.windows(6).position(|w| w == b"stream") {
            let mut start = at + 6;
            if rest.get(start) == Some(&b'\r') {
                start += 1;
            }
            if rest.get(start) == Some(&b'\n') {
                start += 1;
            }
            let tail = &rest[start..];
            let Some(end) = tail.windows(9).position(|w| w == b"endstream") else {
                break;
            };
            let raw = tail[..end].strip_suffix(b"\n").unwrap_or(&tail[..end]);
            let raw = raw.strip_suffix(b"\r").unwrap_or(raw);
            let mut dest = vec![0u8; raw.len().saturating_mul(8).max(4096)];
            let mut dest_len = dest.len() as libc::c_ulong;
            let status = unsafe {
                uncompress(
                    dest.as_mut_ptr(),
                    &mut dest_len,
                    raw.as_ptr(),
                    raw.len() as libc::c_ulong,
                )
            };
            if status == 0 {
                let n = usize::try_from(dest_len).unwrap_or(0);
                out.push_str(&String::from_utf8_lossy(&dest[..n.min(dest.len())]));
            }
            rest = &tail[end + 9..];
        }
        out
    }

    #[test]
    fn dialog_draw_page_paints_a_heading_when_the_page_list_starts_empty() {
        use gtk::prelude::*;

        let _ = adw::init();
        let dir = tempfile::tempdir().expect("tmp");
        let path = dir.path().join("note.pdf");
        let op = gtk::PrintOperation::new();
        op.set_unit(gtk::Unit::Points);
        op.set_n_pages(1);
        op.set_export_filename(&path);
        let items = print_items("# Visible heading\n\nA paragraph of words.\n", None, None);
        let pages = Rc::new(RefCell::new(Vec::<Vec<super::Op>>::new()));
        let pages_for_draw = Rc::clone(&pages);
        let first_draw = Rc::new(Cell::new(true));
        op.connect_draw_page(move |_op, ctx, page_nr| {
            if first_draw.get() {
                assert!(
                    pages_for_draw.borrow().is_empty(),
                    "this draw-page must run before the page list is filled"
                );
                first_draw.set(false);
            }
            super::draw_dialog_page(ctx, &pages_for_draw, &items, page_nr, None);
            if let Some(page) = pages_for_draw.borrow_mut().first_mut() {
                for op in page.iter_mut() {
                    if let super::Op::Text { text, .. } = op {
                        if text.contains("Visible") {
                            text.replace_range(.., "Second paint");
                        }
                    }
                }
            }
            super::draw_dialog_page(ctx, &pages_for_draw, &items, page_nr, None);
        });
        let parent: Option<&gtk::Window> = None;
        op.run(gtk::PrintOperationAction::Export, parent)
            .expect("export");
        let bytes = std::fs::read(&path).expect("pdf bytes");
        let text = pdf_text(&bytes);
        let kept = pages.borrow().first().is_some_and(|page| {
            page.iter()
                .any(|op| matches!(op, super::Op::Text { text, .. } if text == "Second paint"))
        });
        assert!(
            kept && text.contains("Visible heading") && text.contains("Second paint"),
            "dialog draw-page left an empty page for a heading (kept={kept}, text={text:?})"
        );
    }

    /// Light `.repo-md label link` is `@accent_color`. On the light stylesheet
    /// that color is `#0461be` (oklab from `--accent-blue: #3584e4`).
    const LIGHT_LINK: [u8; 3] = [0x04, 0x61, 0xbe];

    fn page_pixels(bytes: &[u8]) -> Vec<(u8, u8, u8)> {
        use hayro::hayro_interpret::InterpreterSettings;
        use hayro::hayro_syntax::Pdf;
        use hayro::vello_cpu::color::palette::css::WHITE;
        use hayro::{render, RenderCache, RenderSettings};

        let pdf = Pdf::new(bytes.to_vec()).expect("pdf");
        let page = pdf.pages().first().expect("page");
        let (width_pt, height_pt) = page.render_dimensions();
        let pix_w = u16::try_from(width_pt.round() as u32).unwrap_or(1).max(1);
        let pix_h = u16::try_from(height_pt.round() as u32).unwrap_or(1).max(1);
        let settings = RenderSettings {
            x_scale: f32::from(pix_w) / width_pt,
            y_scale: f32::from(pix_h) / height_pt,
            width: Some(pix_w),
            height: Some(pix_h),
            bg_color: WHITE,
            ..Default::default()
        };
        let pixmap = render(
            page,
            &RenderCache::new(),
            &InterpreterSettings::default(),
            &settings,
        );
        pixmap
            .take_unpremultiplied()
            .into_iter()
            .map(|px| (px.r, px.g, px.b))
            .collect()
    }

    /// Ink along the segment from white paper to `#0461be`, not black body text.
    fn light_link_pixel(pixels: &[(u8, u8, u8)]) -> Option<(u8, u8, u8)> {
        let er = f64::from(255 - LIGHT_LINK[0]);
        let eg = f64::from(255 - LIGHT_LINK[1]);
        let eb = f64::from(255 - LIGHT_LINK[2]);
        pixels.iter().copied().find(|(r, g, b)| {
            let dr = f64::from(255 - r);
            let dg = f64::from(255 - g);
            let db = f64::from(255 - b);
            if dr < 40.0 {
                return false;
            }
            let t = dr / er;
            (dg - t * eg).abs() < 28.0 && (db - t * eb).abs() < 28.0 && dr > dg + 15.0
        })
    }

    #[test]
    fn printed_link_uses_the_light_preview_color_and_keeps_the_color_scheme() {
        let _ = adw::init();
        let scheme = adw::StyleManager::default().color_scheme();
        let dark = adw::StyleManager::default().is_dark();
        let dir = tempfile::tempdir().expect("tmp");
        let path = dir.path().join("note.pdf");
        let op = markdown_print_operation(
            "note",
            "# Heading\n\n[Preview link](https://example.com)\n",
            None,
            None,
        );
        assert_eq!(
            adw::StyleManager::default().color_scheme(),
            scheme,
            "building the print job changed the live color scheme"
        );
        assert_eq!(adw::StyleManager::default().is_dark(), dark);
        op.set_export_filename(&path);
        let parent: Option<&gtk::Window> = None;
        op.run(gtk::PrintOperationAction::Export, parent)
            .expect("export");
        assert_eq!(
            adw::StyleManager::default().color_scheme(),
            scheme,
            "printing changed the live color scheme"
        );
        assert_eq!(adw::StyleManager::default().is_dark(), dark);
        let bytes = std::fs::read(&path).expect("pdf bytes");
        let pixels = page_pixels(&bytes);
        let hit = light_link_pixel(&pixels);
        assert!(
            hit.is_some(),
            "a link is not painted with the light preview color #0461be (sample={hit:?})"
        );
    }
}
