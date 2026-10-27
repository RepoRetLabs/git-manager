use std::fs;
use std::io::Read;
use std::path::Path;

use super::{
    encode_print_pdf, pdf_default_filename, print_items, render_print_document, render_print_pages,
    render_print_pages_with_options, MdPrintItem, PrintColorMode, PrintMargins, PrintOptions,
    PrintOrientation, PrintPaper, PrintScale,
};

fn bytes_contain(haystack: &[u8], needle: &[u8]) -> bool {
    needle.len() <= haystack.len()
        && haystack
            .windows(needle.len())
            .any(|window| window == needle)
}

/// Concatenate page content streams, inflating FlateDecode streams.
fn pdf_content_text(pdf: &[u8]) -> String {
    let mut out = String::new();
    let mut pos = 0usize;
    let marker = b"stream\n";
    while let Some(rel) = pdf[pos..]
        .windows(marker.len())
        .position(|window| window == marker)
    {
        let stream_at = pos + rel;
        let dict_start = pdf[..stream_at]
            .windows(2)
            .rposition(|window| window == b"<<")
            .unwrap_or(0);
        let dict = &pdf[dict_start..stream_at];
        let data_start = stream_at + marker.len();
        let Some(length) = pdf_dict_length(dict) else {
            pos = data_start;
            continue;
        };
        let Some(data_end) = data_start.checked_add(length) else {
            break;
        };
        if data_end > pdf.len() {
            break;
        }
        let data = &pdf[data_start..data_end];
        if bytes_contain(dict, b"/FlateDecode") {
            let mut decoder = flate2::read::ZlibDecoder::new(data);
            let mut inflated = Vec::new();
            if decoder.read_to_end(&mut inflated).is_ok() {
                if let Ok(text) = String::from_utf8(inflated) {
                    out.push_str(&text);
                    out.push('\n');
                }
            }
        } else if let Ok(text) = String::from_utf8(data.to_vec()) {
            out.push_str(&text);
            out.push('\n');
        }
        pos = data_end;
    }
    out
}

fn pdf_dict_length(dict: &[u8]) -> Option<usize> {
    let key = b"/Length ";
    let rel = dict.windows(key.len()).rposition(|window| window == key)?;
    let rest = &dict[rel + key.len()..];
    let digits: String = rest
        .iter()
        .take_while(|byte| byte.is_ascii_digit())
        .map(|byte| char::from(*byte))
        .collect();
    digits.parse().ok()
}

#[test]
fn md_print_items_are_structured_without_network() {
    let tmp = tempfile::tempdir().expect("tmp");
    fs::write(tmp.path().join("pic.png"), b"png").expect("png");
    let src = "\
# Title

| A | B |
| --- | --- |
| 1 | 2 |

- [x] Done

> [!NOTE]
> Be careful

```mermaid
graph TD
  A-->B
```

![pic](pic.png)
![remote](https://example.invalid/a.png)
";
    let items = print_items(src, Some(tmp.path()), Some(Path::new("note.md")));
    assert!(
        items.iter().any(|item| matches!(
            item,
            MdPrintItem::Heading { level: 1, text } if text == "Title"
        )),
        "a heading is a structured print item"
    );
    assert!(
        items.iter().any(|item| matches!(
            item,
            MdPrintItem::Table { header, rows }
                if header == &vec!["A".to_string(), "B".to_string()]
                    && rows.first().is_some_and(|row| row == &vec!["1".to_string(), "2".to_string()])
        )),
        "a table is a structured print item"
    );
    assert!(
        items.iter().any(|item| matches!(
            item,
            MdPrintItem::Task { checked: true, text } if text.contains("Done")
        )),
        "a task is a structured print item"
    );
    assert!(
        items.iter().any(|item| match item {
            MdPrintItem::Alert { title, body } => {
                title == "Note"
                    && body.iter().any(|child| {
                        matches!(child, MdPrintItem::Paragraph(pieces) if pieces.iter().any(|piece| {
                        matches!(piece, super::MdPrintPiece::Text(text) if text.contains("Be careful"))
                    }))
                    })
            }
            _ => false,
        }),
        "an alert is a structured print item"
    );
    assert!(
        items.iter().any(|item| matches!(
            item,
            MdPrintItem::Fence { label, body }
                if label == "mermaid" && body.contains("graph TD") && body.contains("A-->B")
        )),
        "a mermaid fence is source plus the mermaid label"
    );
    assert!(
        items.iter().any(|item| matches!(
            item,
            MdPrintItem::Image { rel } if rel.ends_with("pic.png")
        )),
        "a jailed image is a local path"
    );
    let dumped = format!("{items:?}");
    assert!(
        !dumped.contains("example.invalid"),
        "a remote image is skipped, not fetched"
    );
    let body = include_str!("print.rs");
    assert!(!body.contains("TcpStream"));
    assert!(!body.contains("reqwest"));
    assert!(!body.contains("std::net"));
    assert!(!body.contains("soup"));
    assert!(!body.contains("hyper"));
    assert!(
        body.contains("emit_top_rounded_rect") && body.contains("finish_table_slice"),
        "tables must use a rounded outer frame and top-rounded header fill"
    );

    let pages = render_print_pages(
        src,
        Some(tmp.path()),
        Some(Path::new("note.md")),
        612.0,
        792.0,
    );
    assert!(
        !pages.is_empty(),
        "render_print_pages produces at least one page"
    );
    let first = &pages[0];
    assert!(first.width_px > 612 && first.height_px > 792);
    let non_white = first
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[0] < 250 || px[1] < 250 || px[2] < 250)
        .count();
    assert!(
        non_white > 500,
        "pure-Rust print page renders visible ink ({non_white})"
    );
}

#[test]
fn print_options_control_header_frontmatter_backgrounds_and_code_line_numbers() {
    let md = "---\ntitle: Doc\n---\n\n# Heading\n\nInline `code` and a table:\n\n| Col 1 | Col 2 |\n| --- | --- |\n| A | B |\n\n```rust\nfn main() {}\n```\n";
    let with_all = PrintOptions {
        title: "docs/guide.md".to_string(),
        file_date: "Modified 2026-10-27".to_string(),
        print_date: "Printed 2026-10-27".to_string(),
        is_markdown: true,
        paper: PrintPaper::Letter,
        orientation: PrintOrientation::Portrait,
        margins: PrintMargins::Narrow,
        scale: PrintScale::Percent110,
        color_mode: PrintColorMode::Color,
        show_header: true,
        show_file_date: true,
        show_print_date: true,
        show_page_numbers: true,
        include_front_matter: true,
        print_backgrounds: true,
        code_line_numbers: true,
    };
    let without_extras = PrintOptions {
        title: "docs/guide.md".to_string(),
        file_date: "Modified 2026-10-27".to_string(),
        print_date: "Printed 2026-10-27".to_string(),
        is_markdown: true,
        paper: PrintPaper::A4,
        orientation: PrintOrientation::Landscape,
        margins: PrintMargins::Wide,
        scale: PrintScale::Percent90,
        color_mode: PrintColorMode::Color,
        show_header: false,
        show_file_date: false,
        show_print_date: false,
        show_page_numbers: false,
        include_front_matter: false,
        print_backgrounds: false,
        code_line_numbers: false,
    };
    let pages_all = render_print_pages_with_options(md, None, None, 612.0, 792.0, &with_all);
    let pages_min = render_print_pages_with_options(md, None, None, 612.0, 792.0, &without_extras);
    assert_eq!(pages_all.len(), 1);
    assert_eq!(pages_min.len(), 1);

    let count_ink = |rgba: &[u8]| -> usize {
        rgba.as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[0] < 250 || px[1] < 250 || px[2] < 250)
            .count()
    };
    let ink_all = count_ink(&pages_all[0].rgba);
    let ink_min = count_ink(&pages_min[0].rgba);
    assert!(
        ink_all > ink_min + 1000,
        "enabling backgrounds, frontmatter, header, footer, and line numbers adds rendered pixels ({ink_all} vs {ink_min})"
    );

    let landscape_pages = render_print_document(md, None, None, &without_extras);
    assert_eq!(landscape_pages.len(), 1);
    assert!(landscape_pages[0].width_pt > landscape_pages[0].height_pt);
    assert_eq!(pdf_default_filename("docs/README.md"), "README.pdf");

    let pdf_bytes = encode_print_pdf(&landscape_pages);
    let pdf_str = String::from_utf8_lossy(&pdf_bytes);
    assert!(
        !pdf_str.contains("/Subtype /Image"),
        "a text-only document must export as 100% vector PDF with zero image XObjects"
    );
    let decoded = pdf_content_text(&pdf_bytes);
    assert!(
        decoded.contains("/F2 ") && decoded.contains("(H) Tj") && !decoded.contains("3 Tr"),
        "vector PDF must include one visible selectable text stream"
    );
    let pdf = hayro::hayro_syntax::Pdf::new(pdf_bytes).expect("pure-Rust PDF parses in hayro");
    assert_eq!(pdf.pages().len(), 1);

    let tmp = tempfile::tempdir().expect("tmp");
    {
        use image::ImageEncoder as _;
        let mut png_bytes = Vec::new();
        let rgba = [200u8, 40, 40, 255].repeat(32 * 20);
        image::codecs::png::PngEncoder::new(&mut png_bytes)
            .write_image(&rgba, 32, 20, image::ExtendedColorType::Rgba8)
            .expect("png");
        fs::write(tmp.path().join("pic.png"), &png_bytes).expect("write pic.png");
    }
    let md_with_img = "# Title\n\n![pic](pic.png)\n";
    let bw_opts = PrintOptions {
        title: "note.md".to_string(),
        color_mode: PrintColorMode::BlackAndWhite,
        ..PrintOptions::default()
    };
    let bw_pages = render_print_document(
        md_with_img,
        Some(tmp.path()),
        Some(Path::new("note.md")),
        &bw_opts,
    );
    let bw_pdf = encode_print_pdf(&bw_pages);
    let bw_str = String::from_utf8_lossy(&bw_pdf);
    assert!(
        bw_str.contains("/Subtype /Image")
            && bw_str.contains("/ColorSpace /DeviceGray /BitsPerComponent 1"),
        "BlackAndWhite archival mode embeds 1-bit DeviceGray image XObjects"
    );
    let parsed_bw =
        hayro::hayro_syntax::Pdf::new(bw_pdf).expect("1-bit archival PDF parses in hayro");
    assert_eq!(parsed_bw.pages().len(), 1);

    let plain_opts = PrintOptions {
        title: "src/main.rs".to_string(),
        is_markdown: false,
        code_line_numbers: true,
        ..PrintOptions::default()
    };
    let plain_pages = render_print_document(
        "fn main() {\n    println!(\"hello\");\n}\n",
        None,
        Some(Path::new("src/main.rs")),
        &plain_opts,
    );
    assert_eq!(plain_pages.len(), 1);
    assert!(count_ink(&plain_pages[0].rgba) > 400);
}

#[test]
fn vector_pdf_uses_one_visible_text_layer_and_compressed_streams() {
    let md = "\
# Heading

| A | B |
| --- | --- |
| 1 | 2 |

```rust
fn main() {}
```
";
    let opts = PrintOptions {
        title: "guide.md".to_string(),
        is_markdown: true,
        print_backgrounds: true,
        show_header: false,
        show_file_date: false,
        show_print_date: false,
        show_page_numbers: false,
        include_front_matter: false,
        ..PrintOptions::default()
    };
    let pages = render_print_document(md, None, Some(Path::new("guide.md")), &opts);
    assert_eq!(pages.len(), 1);
    let pdf = encode_print_pdf(&pages);
    let decoded = pdf_content_text(&pdf);
    assert!(
        !decoded.contains("3 Tr"),
        "vector text must be the visible layer, with no invisible text mode"
    );
    assert!(
        decoded.contains("/F2 ") && decoded.contains("/F5 "),
        "headings use Helvetica-Bold (/F2) and code fences use Courier (/F5)"
    );
    assert!(
        decoded.contains("(H) Tj") && decoded.contains("(f) Tj"),
        "each glyph is a visible text show at the layout position"
    );
    assert!(
        bytes_contain(&pdf, b"/Filter /FlateDecode"),
        "page content streams are Flate compressed"
    );
    assert!(
        decoded.contains("0.835 0.835 0.843 RG") && decoded.contains(" c\n"),
        "table borders are stroked rounded vector paths"
    );
    assert!(
        pdf.len() < 40_000,
        "a short text document stays small once glyph outlines are gone (len={})",
        pdf.len()
    );
}

#[test]
fn archival_picture_pdf_is_smaller_than_color_and_grayscale() {
    use image::ImageEncoder as _;

    let tmp = tempfile::tempdir().expect("tmp");
    let w = 180u32;
    let h = 120u32;
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for i in 0..w * h {
        let v = (i.wrapping_mul(17)) as u8;
        rgba.extend_from_slice(&[v, v.wrapping_mul(3), v.wrapping_mul(9), 255]);
    }
    let mut png_bytes = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png_bytes)
        .write_image(&rgba, w, h, image::ExtendedColorType::Rgba8)
        .expect("png");
    fs::write(tmp.path().join("noise.png"), &png_bytes).expect("write");
    let md = "# Title\n\n![noise](noise.png)\n";
    let encode = |mode: PrintColorMode| {
        let opts = PrintOptions {
            title: "note.md".to_string(),
            color_mode: mode,
            show_header: false,
            show_file_date: false,
            show_print_date: false,
            show_page_numbers: false,
            ..PrintOptions::default()
        };
        let pages = render_print_document(md, Some(tmp.path()), Some(Path::new("note.md")), &opts);
        encode_print_pdf(&pages)
    };
    let color = encode(PrintColorMode::Color);
    let gray = encode(PrintColorMode::Grayscale);
    let bw = encode(PrintColorMode::BlackAndWhite);
    assert!(
        bw.len() < gray.len() && gray.len() < color.len(),
        "archival 1-bit is smaller than grayscale, which is smaller than color ({}, {}, {})",
        bw.len(),
        gray.len(),
        color.len()
    );
    let bw_text = String::from_utf8_lossy(&bw);
    assert!(
        bw_text.contains("/BitsPerComponent 1") && !bw_text.contains("DecodeParms"),
        "1-bit images are packed bitmaps without a PNG predictor"
    );
}
