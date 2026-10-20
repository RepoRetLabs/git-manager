//! GTK print dialog for one Markdown buffer. The item list is built once per
//! Ctrl+P, not while typing. Cancel does not write the buffer.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk::cairo::{self, Context};
use gtk::prelude::*;

use crate::markdown::print::{print_items, MdPrintItem};
use crate::preview::media::{self, PreviewKind};
use crate::preview::paint::{self, RasterHeader};

const MARGIN: f64 = 36.0;
const IMAGE_MAX_H: f64 = 180.0;

struct Run {
    indent: f64,
    kind: RunKind,
}

enum RunKind {
    Text {
        text: String,
        size: f64,
        bold: bool,
        mono: bool,
    },
    Rule,
    Image {
        rel: PathBuf,
    },
    Gap(f64),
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
    },
    Rule {
        x: f64,
        y: f64,
        w: f64,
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
    let pages_for_draw = Rc::clone(&pages);
    let workdir_for_draw = workdir.clone();
    op.connect_draw_page(move |_op, ctx, page_nr| {
        let index = usize::try_from(page_nr).unwrap_or(usize::MAX);
        let page = {
            let pages = pages_for_draw.borrow();
            pages.get(index).cloned()
        };
        if let Some(page) = page {
            draw_page(ctx, &page, workdir_for_draw.as_deref());
        }
    });
    let _ = op.run(gtk::PrintOperationAction::PrintDialog, Some(window));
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
    flatten_into(items, 0.0, &mut out);
    out
}

fn flatten_into(items: &[MdPrintItem], indent: f64, out: &mut Vec<Run>) {
    for item in items {
        match item {
            MdPrintItem::Heading { level, text } => {
                out.push(text_run(text, heading_size(*level), true, false, indent));
                out.push(Run {
                    indent,
                    kind: RunKind::Gap(8.0),
                });
            }
            MdPrintItem::Paragraph(text) => {
                out.push(text_run(text, 11.0, false, false, indent));
                out.push(Run {
                    indent,
                    kind: RunKind::Gap(8.0),
                });
            }
            MdPrintItem::Task { checked, text } => {
                let mark = if *checked { "[x]" } else { "[ ]" };
                out.push(text_run(
                    &format!("{mark} {text}"),
                    11.0,
                    false,
                    false,
                    indent,
                ));
                out.push(Run {
                    indent,
                    kind: RunKind::Gap(4.0),
                });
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
                    indent,
                ));
                out.push(Run {
                    indent,
                    kind: RunKind::Gap(4.0),
                });
            }
            MdPrintItem::Table { header, rows } => {
                out.push(text_run(&table_line(header), 10.0, true, true, indent));
                for row in rows {
                    out.push(text_run(&table_line(row), 10.0, false, true, indent));
                }
                out.push(Run {
                    indent,
                    kind: RunKind::Gap(8.0),
                });
            }
            MdPrintItem::Alert { title, body } => {
                out.push(text_run(title, 12.0, true, false, indent));
                flatten_into(body, indent + 12.0, out);
            }
            MdPrintItem::Fence { label, body } => {
                if !label.is_empty() {
                    out.push(text_run(label, 9.0, true, true, indent));
                }
                out.push(text_run(body, 9.0, false, true, indent));
                out.push(Run {
                    indent,
                    kind: RunKind::Gap(8.0),
                });
            }
            MdPrintItem::Footnote { label, body } => {
                out.push(text_run(label, 10.0, true, false, indent));
                flatten_into(body, indent + 12.0, out);
            }
            MdPrintItem::Quote(body) => flatten_into(body, indent + 16.0, out),
            MdPrintItem::Image { rel } => {
                out.push(Run {
                    indent,
                    kind: RunKind::Image { rel: rel.clone() },
                });
                out.push(Run {
                    indent,
                    kind: RunKind::Gap(8.0),
                });
            }
            MdPrintItem::Rule => {
                out.push(Run {
                    indent,
                    kind: RunKind::Rule,
                });
                out.push(Run {
                    indent,
                    kind: RunKind::Gap(8.0),
                });
            }
        }
    }
}

fn text_run(text: &str, size: f64, bold: bool, mono: bool, indent: f64) -> Run {
    Run {
        indent,
        kind: RunKind::Text {
            text: text.to_string(),
            size,
            bold,
            mono,
        },
    }
}

fn heading_size(level: u8) -> f64 {
    match level {
        1 => 18.0,
        2 => 16.0,
        3 => 14.0,
        _ => 12.0,
    }
}

fn table_line(cells: &[String]) -> String {
    cells.join(" | ")
}

fn run_height(cr: &Context, run: &Run, content_w: f64, workdir: Option<&Path>) -> f64 {
    match &run.kind {
        RunKind::Gap(points) => *points,
        RunKind::Rule => 8.0,
        RunKind::Text {
            text,
            size,
            bold,
            mono,
        } => {
            use_font(cr, *size, *bold, *mono);
            let width = (content_w - run.indent).max(36.0);
            let lines = wrap_lines(cr, text, width);
            line_height(cr) * f64::from(u32::try_from(lines.len()).unwrap_or(1))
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
        RunKind::Rule => page.push(Op::Rule {
            x,
            y: y + 3.0,
            w: width,
        }),
        RunKind::Text {
            text,
            size,
            bold,
            mono,
        } => {
            use_font(cr, *size, *bold, *mono);
            let step = line_height(cr);
            let mut line_y = y;
            for line in wrap_lines(cr, text, width) {
                page.push(Op::Text {
                    text: line,
                    x,
                    y: line_y,
                    size: *size,
                    bold: *bold,
                    mono: *mono,
                });
                line_y += step;
            }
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

fn draw_page(ctx: &gtk::PrintContext, ops: &[Op], workdir: Option<&Path>) {
    let cr = ctx.cairo_context();
    cr.set_source_rgb(0.0, 0.0, 0.0);
    for op in ops {
        match op {
            Op::Text {
                text,
                x,
                y,
                size,
                bold,
                mono,
            } => {
                use_font(&cr, *size, *bold, *mono);
                let ascent = cr.font_extents().map(|ext| ext.ascent()).unwrap_or(*size);
                cr.move_to(*x, y + ascent);
                let _ = cr.show_text(text);
            }
            Op::Rule { x, y, w } => {
                cr.move_to(*x, *y);
                cr.line_to(x + w, *y);
                let _ = cr.stroke();
            }
            Op::Image { rel, x, y, w, h } => {
                draw_image(&cr, workdir, rel, *x, *y, *w, *h);
            }
        }
    }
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

fn wrap_lines(cr: &Context, text: &str, width: f64) -> Vec<String> {
    let mut lines = Vec::new();
    for para in text.split('\n') {
        if para.is_empty() {
            lines.push(String::new());
            continue;
        }
        let mut current = String::new();
        for word in para.split_whitespace() {
            let trial = if current.is_empty() {
                word.to_string()
            } else {
                format!("{current} {word}")
            };
            let too_wide = cr.text_extents(&trial).is_ok_and(|ext| ext.width() > width);
            if too_wide && !current.is_empty() {
                lines.push(std::mem::take(&mut current));
                current = word.to_string();
            } else {
                current = trial;
            }
        }
        if !current.is_empty() {
            lines.push(current);
        }
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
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
        PreviewKind::Raster => paint::raster_header(bytes) != RasterHeader::Ready,
    }
}
