//! Page items for the Markdown print dialog. No widgets and no network.

use std::path::{Path, PathBuf};

use super::paths::resolve_md_image;
use super::syntax::{inlines_plain, parse_markdown, MdBlock, MdInline, MdListItem};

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

#[cfg(test)]
#[path = "print_tests.rs"]
mod print_tests;
