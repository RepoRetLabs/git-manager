use super::*;
use std::fs;

fn texts(blocks: &[MdBlock]) -> String {
    let mut out = String::new();
    for block in blocks {
        match block {
            MdBlock::Heading { children, .. } | MdBlock::Paragraph(children) => {
                write_plain(children, &mut out);
                out.push('\n');
            }
            MdBlock::Quote(inner) | MdBlock::Alert { body: inner, .. } => {
                out.push_str(&texts(inner));
            }
            MdBlock::List { items, .. } => {
                for item in items {
                    out.push_str(&texts(&item.blocks));
                }
            }
            MdBlock::Code { body, .. } => out.push_str(body),
            MdBlock::Table { header, rows, .. } => {
                for cell in header {
                    write_plain(cell, &mut out);
                }
                for row in rows {
                    for cell in row {
                        write_plain(cell, &mut out);
                    }
                }
            }
            MdBlock::FootnoteDef { children, .. } => out.push_str(&texts(children)),
            MdBlock::Rule | MdBlock::FrontMatter { .. } => {}
        }
    }
    out
}

#[test]
fn paragraph_copy_span_keeps_the_markers() {
    let src = "**hi**\n";
    let _ = parse_markdown(src);
    let (start, end) = take_markdown_copy_span().expect("span");
    assert_eq!(&src[start..end], "**hi**\n");
}

#[test]
fn t1_is_markdown_path() {
    assert!(is_markdown_path(Path::new("README.md")));
    assert!(is_markdown_path(Path::new("docs/a.markdown")));
    assert!(is_markdown_path(Path::new("note.mdown")));
    assert!(is_markdown_path(Path::new("ReadMe.MD")));
    assert!(!is_markdown_path(Path::new("src/main.rs")));
    assert!(!is_markdown_path(Path::new("notes.txt")));
    assert!(!is_markdown_path(Path::new("app.mdx")));
    assert!(!is_markdown_path(Path::new("LICENSE")));
}

#[test]
fn t2_parse_atx_headings_and_paragraph() {
    let src = "# H1\n## H2\n### H3\n#### H4\n##### H5\n###### H6\n\nA paragraph.\n";
    let blocks = parse_markdown(src);
    let mut levels = Vec::new();
    for block in &blocks {
        if let MdBlock::Heading {
            level,
            children,
            line,
        } = block
        {
            levels.push(*level);
            assert!(!children.is_empty());
            assert!(*line >= 1);
        }
    }
    assert_eq!(levels, vec![1, 2, 3, 4, 5, 6]);
    assert!(blocks.iter().any(|block| matches!(
            block,
            MdBlock::Paragraph(children) if children.iter().any(|n| matches!(n, MdInline::Text(t) if t.contains("paragraph")))
        )));
}

fn heading_line(blocks: &[MdBlock], title: &str) -> u32 {
    blocks
        .iter()
        .find_map(|block| match block {
            MdBlock::Heading { children, line, .. } if inlines_plain(children) == title => {
                Some(*line)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("heading {title}"))
}

#[test]
fn t21_heading_carries_one_based_line() {
    const SRC: &str = include_str!("../markdown/syntax.rs");
    assert!(SRC.contains("line: u32"));
    let blocks = parse_markdown("# Hello\n");
    let MdBlock::Heading { line, children, .. } = &blocks[0] else {
        panic!("heading");
    };
    assert_eq!(*line, 1);
    assert_eq!(inlines_plain(children), "Hello");
}

#[test]
fn t22_atx_heading_line_matches_source() {
    let src = "alpha\n\n# Title\n";
    assert_eq!(heading_line(&parse_markdown(src), "Title"), 3);
}

#[test]
fn t23_setext_heading_line_is_text_not_underline() {
    let src = "Intro\n\nSetext\n------\n\n# After\n";
    assert_eq!(heading_line(&parse_markdown(src), "Setext"), 3);
    assert_eq!(heading_line(&parse_markdown(src), "After"), 6);
}

#[test]
fn t24_front_matter_heading_line_is_full_buffer() {
    let src = "---\ntitle: Demo\n---\n\n# Real heading\n";
    let blocks = parse_markdown(src);
    assert!(matches!(&blocks[0], MdBlock::FrontMatter { .. }));
    assert_eq!(heading_line(&blocks, "Real heading"), 5);
}

#[test]
fn t25_yaml_region_is_not_headings() {
    let src = "---\n# comment\ntitle: x\n---\n# Real\n";
    let blocks = parse_markdown(src);
    assert_eq!(
        outline_heading_lines(&blocks)
            .iter()
            .filter_map(|line| {
                blocks.iter().find_map(|block| match block {
                    MdBlock::Heading {
                        line: l, children, ..
                    } if l == line => Some(inlines_plain(children)),
                    _ => None,
                })
            })
            .collect::<Vec<_>>(),
        vec!["Real".to_string()]
    );
    assert_eq!(heading_line(&blocks, "Real"), 5);
    assert!(!blocks
        .iter()
        .any(|block| matches!(block, MdBlock::Heading { children, .. } if inlines_plain(children).contains("comment"))));
}

#[test]
fn t26_html_absent_tables_and_strike_still_parse() {
    let blocks =
        parse_markdown("<div>nope</div>\n\n| A | B |\n| --- | --- |\n| 1 | 2 |\n\n~~gone~~\n");
    assert!(!texts(&blocks).contains("nope"));
    assert!(blocks
        .iter()
        .any(|block| matches!(block, MdBlock::Table { .. })));
    assert!(blocks.iter().any(|block| match block {
        MdBlock::Paragraph(children) => children
            .iter()
            .any(|n| matches!(n, MdInline::Strikethrough(_))),
        _ => false,
    }));
}

#[test]
fn t27_outline_heading_lines_skips_zero() {
    let blocks = [
        MdBlock::Heading {
            level: 1,
            children: vec![MdInline::Text("A".into())],
            line: 1,
        },
        MdBlock::Heading {
            level: 2,
            children: vec![MdInline::Text("B".into())],
            line: 0,
        },
        MdBlock::Heading {
            level: 2,
            children: vec![MdInline::Text("C".into())],
            line: 8,
        },
    ];
    assert_eq!(outline_heading_lines(&blocks), vec![1, 8]);
}

#[test]
fn t3_emphasis_strong_inline_code() {
    let blocks = parse_markdown("hello *em* **strong** `code`\n");
    let MdBlock::Paragraph(children) = &blocks[0] else {
        panic!("paragraph");
    };
    assert!(children.iter().any(|n| matches!(n, MdInline::Emphasis(_))));
    assert!(children.iter().any(|n| matches!(n, MdInline::Strong(_))));
    assert!(children
        .iter()
        .any(|n| matches!(n, MdInline::Code(c) if c == "code")));
}

#[test]
fn t32_inline_code_keeps_internal_spaces() {
    let blocks = parse_markdown("`a b`\n");
    let MdBlock::Paragraph(children) = &blocks[0] else {
        panic!("paragraph");
    };
    assert!(children
        .iter()
        .any(|n| matches!(n, MdInline::Code(c) if c == "a b")));
    let tight = parse_markdown("`no-space`\n");
    let MdBlock::Paragraph(children) = &tight[0] else {
        panic!("tight");
    };
    assert!(children
        .iter()
        .any(|n| matches!(n, MdInline::Code(c) if c == "no-space")));
    let spaced = parse_markdown("` width-spacing `\n");
    let MdBlock::Paragraph(children) = &spaced[0] else {
        panic!("spaced");
    };
    assert!(
        children
            .iter()
            .any(|n| matches!(n, MdInline::Code(c) if c == " width-spacing ")),
        "edge spaces between backticks must stay in the IR: {children:?}"
    );
}

#[test]
fn t4_fenced_code_keeps_language_and_body() {
    let blocks = parse_markdown("```rust\nfn x() {}\n```\n");
    assert!(blocks.iter().any(|block| matches!(
        block,
        MdBlock::Code { language, body }
            if language.as_deref() == Some("rust") && body.contains("fn x()")
    )));
}

#[test]
fn t5_unordered_list_and_blockquote() {
    let blocks = parse_markdown("- one\n- two\n\n> quote me\n");
    let list = blocks.iter().find_map(|block| match block {
        MdBlock::List { ordered, items } => Some((*ordered, items.len())),
        _ => None,
    });
    assert_eq!(list, Some((false, 2)));
    assert!(blocks
        .iter()
        .any(|block| matches!(block, MdBlock::Quote(_))));
    let dump = texts(&blocks);
    assert!(dump.contains("one"));
    assert!(dump.contains("two"));
    assert!(dump.contains("quote me"));
}

#[test]
fn t6_html_is_dropped_from_ir() {
    let blocks = parse_markdown(
        "<script>alert(1)</script>\n\nHello <span>x</span> there.\n\n<div>\nhidden\n</div>\n",
    );
    let dump = texts(&blocks);
    assert!(!dump.contains("<script>"));
    assert!(!dump.contains("<span>"));
    assert!(!dump.contains("<div>"));
    assert!(!dump.contains("alert(1)"));
    assert!(!dump.contains("hidden"));
    assert!(dump.contains("Hello"));
    assert!(dump.contains('x'));
    assert!(dump.contains("there"));
    fn has_html_tag(inlines: &[MdInline]) -> bool {
        inlines.iter().any(|n| match n {
            MdInline::Text(t) | MdInline::Code(t) => {
                t.contains('<') && (t.contains("script") || t.contains("span") || t.contains("div"))
            }
            MdInline::Emphasis(c)
            | MdInline::Strong(c)
            | MdInline::Strikethrough(c)
            | MdInline::Link { children: c, .. } => has_html_tag(c),
            MdInline::Image { alt, .. } => alt.contains('<'),
            _ => false,
        })
    }
    for block in &blocks {
        match block {
            MdBlock::Heading { children, .. } | MdBlock::Paragraph(children) => {
                assert!(!has_html_tag(children));
            }
            MdBlock::Table { header, rows, .. } => {
                for cell in header.iter().chain(rows.iter().flatten()) {
                    assert!(!has_html_tag(cell));
                }
            }
            _ => {}
        }
    }
}

#[test]
fn t7_sanitize_keeps_script_link_drops_data_and_empty() {
    assert_eq!(
        sanitize_md_ref("javascript:alert(1)"),
        Some("javascript:alert(1)")
    );
    assert_eq!(sanitize_md_ref("JAVASCRIPT:foo"), Some("JAVASCRIPT:foo"));
    assert!(sanitize_md_ref("data:text/html,x").is_none());
    assert!(sanitize_md_ref("").is_none());
    assert!(sanitize_md_ref("   ").is_none());
    assert_eq!(sanitize_md_ref("./a.png"), Some("./a.png"));
    let blocks =
        parse_markdown("[x](javascript:alert(1)) ![y](data:image/png,aa) ![ok](./a.png)\n");
    let MdBlock::Paragraph(children) = &blocks[0] else {
        panic!("paragraph");
    };
    assert!(children.iter().any(|n| matches!(
        n,
        MdInline::Link { href, .. } if href == "javascript:alert(1)"
    )));
    assert!(!children
        .iter()
        .any(|n| matches!(n, MdInline::Text(t) if t == "x")));
    assert!(!children
        .iter()
        .any(|n| matches!(n, MdInline::Image { src, .. } if src.starts_with("data:"))));
    assert!(children
        .iter()
        .any(|n| matches!(n, MdInline::Image { src, .. } if src == "./a.png")));
    assert!(sanitize_md_ref("blob:foo").is_none());
    assert!(sanitize_md_ref("vbscript:x").is_none());
}

#[test]
fn t36_titled_image_keeps_dest_without_title() {
    let blocks = parse_markdown("![Sample](./IMAGE_1.jpg \"Sample diagram\")\n");
    let MdBlock::Paragraph(children) = &blocks[0] else {
        panic!("paragraph");
    };
    assert!(children.iter().any(|n| matches!(
        n,
        MdInline::Image { src, alt } if src == "./IMAGE_1.jpg" && alt == "Sample"
    )));
    assert!(!children.iter().any(|n| matches!(
        n,
        MdInline::Image { src, .. } if src.contains("Sample diagram") || src.contains('"')
    )));
    assert_eq!(
        strip_md_image_title("./IMAGE_1.jpg \"Sample diagram\""),
        "./IMAGE_1.jpg"
    );
    assert_eq!(strip_md_image_title("./IMAGE_1.jpg"), "./IMAGE_1.jpg");
    assert_eq!(
        strip_md_image_title("./foo bar.jpg \"title\""),
        "./foo bar.jpg \"title\"",
        "title strip must not mint a different whitespace path"
    );

    let tmp = tempfile::tempdir().expect("tmp");
    fs::write(tmp.path().join("note.md"), "#\n").expect("md");
    fs::write(tmp.path().join("IMAGE_1.jpg"), b"jpg").expect("jpg");
    let decoy = tmp.path().join("IMAGE_1.jpg \"Sample diagram\"");
    fs::write(&decoy, b"decoy").expect("decoy");
    let parsed = children
        .iter()
        .find_map(|n| match n {
            MdInline::Image { src, .. } => Some(src.as_str()),
            _ => None,
        })
        .expect("image");
    let abs = resolve_md_image(tmp.path(), Path::new("note.md"), parsed).expect("resolve dest");
    assert!(abs.ends_with("IMAGE_1.jpg"));
    assert!(!abs.as_os_str().to_string_lossy().contains("Sample diagram"));
    let dirty = resolve_md_image(
        tmp.path(),
        Path::new("note.md"),
        "./IMAGE_1.jpg \"Sample diagram\"",
    )
    .expect("strip title then jail");
    assert_eq!(dirty, abs);
    assert_ne!(dirty, decoy);
    assert!(resolve_md_image(tmp.path(), Path::new("note.md"), "http://ex/a.png").is_none());
    assert!(resolve_md_image(tmp.path(), Path::new("note.md"), "data:image/png,aa").is_none());
    assert!(resolve_md_image(tmp.path(), Path::new("note.md"), "javascript:x").is_none());
}

#[test]
fn t35_heading_slug_is_github_style() {
    assert_eq!(heading_slug("Hello World"), "hello-world");
    assert_eq!(heading_slug("Foo, bar!"), "foo-bar");
    assert_eq!(heading_slug("  spaced  out  "), "spaced-out");
    assert_eq!(heading_slug(""), "section");
    assert_eq!(heading_slug("***"), "section");
    assert_eq!(heading_slug("C++"), "c");
    assert_eq!(heading_slug("under_score"), "under_score");
    let mut seen = HashMap::new();
    assert_eq!(unique_heading_slug("foo", &mut seen), "foo");
    assert_eq!(unique_heading_slug("foo", &mut seen), "foo-1");
    assert_eq!(unique_heading_slug("bar", &mut seen), "bar");
    assert_eq!(unique_heading_slug("foo", &mut seen), "foo-2");
}

#[test]
fn t36_classify_fragment_and_external_links() {
    assert_eq!(
        classify_md_link("#Hello-World", None, None),
        MdLinkTarget::Fragment("Hello-World".into())
    );
    assert_eq!(
        classify_md_link("#foo%20bar", None, None),
        MdLinkTarget::Fragment("foo bar".into())
    );
    assert!(matches!(
        classify_md_link("https://example.com/a", None, None),
        MdLinkTarget::External(uri) if uri == "https://example.com/a"
    ));
    assert!(matches!(
        classify_md_link("mailto:a@b.c", None, None),
        MdLinkTarget::External(_)
    ));
    assert_eq!(
        classify_md_link("file:///etc/passwd", None, None),
        MdLinkTarget::Deny
    );
    assert_eq!(
        classify_md_link("javascript:alert(1)", None, None),
        MdLinkTarget::Deny
    );
    let blocks = parse_markdown("[here](#intro)\n");
    let MdBlock::Paragraph(children) = &blocks[0] else {
        panic!("paragraph");
    };
    assert!(children
        .iter()
        .any(|n| matches!(n, MdInline::Link { href, .. } if href == "#intro")));
}

#[test]
fn t37_resolve_md_file_jails_relative_and_dotdot() {
    let tmp = tempfile::tempdir().expect("tmp");
    std::fs::create_dir_all(tmp.path().join("docs")).expect("docs");
    std::fs::write(tmp.path().join("README.md"), "root").expect("readme");
    std::fs::write(tmp.path().join("docs/a.md"), "a").expect("a");
    std::fs::write(tmp.path().join("docs/b.md"), "b").expect("b");
    assert_eq!(
        resolve_md_file(tmp.path(), Path::new("docs/a.md"), "b.md").as_deref(),
        Some(Path::new("docs/b.md"))
    );
    assert_eq!(
        resolve_md_file(tmp.path(), Path::new("docs/a.md"), "../README.md").as_deref(),
        Some(Path::new("README.md"))
    );
    assert_eq!(
        resolve_md_file(tmp.path(), Path::new("docs/a.md"), "/README.md").as_deref(),
        Some(Path::new("README.md"))
    );
    assert!(resolve_md_file(tmp.path(), Path::new("docs/a.md"), "../../etc/passwd").is_none());
    assert!(resolve_md_file(tmp.path(), Path::new("docs/a.md"), ".git/config").is_none());
    assert_eq!(
        classify_md_link(
            "../README.md#Hello",
            Some(tmp.path()),
            Some(Path::new("docs/a.md"))
        ),
        MdLinkTarget::Worktree {
            rel: PathBuf::from("README.md"),
            fragment: Some("Hello".into()),
        }
    );
    assert_eq!(
        classify_md_link("#intro", Some(tmp.path()), Some(Path::new("docs/a.md"))),
        MdLinkTarget::Fragment("intro".into())
    );
}

#[test]
fn t40_yaml_front_matter_is_not_markdown() {
    let blocks = parse_markdown("---\ntitle: Demo\n---\n\n# Real heading\n");
    assert!(matches!(
        &blocks[0],
        MdBlock::FrontMatter { body } if body == "title: Demo"
    ));
    assert!(blocks
            .iter()
            .any(|block| matches!(block, MdBlock::Heading { level: 1, children, .. } if inlines_plain(children) == "Real heading")));
    assert!(!blocks
            .iter()
            .any(|block| matches!(block, MdBlock::Heading { children, .. } if inlines_plain(children).contains("title"))));
    let listed = parse_markdown("---\n- item\n---\n\n# H\n");
    assert!(matches!(&listed[0], MdBlock::FrontMatter { body } if body == "- item"));
    assert!(!listed
        .iter()
        .any(|block| matches!(block, MdBlock::List { .. })));
    let empty = parse_markdown("---\n---\n# H\n");
    assert!(matches!(
        &empty[0],
        MdBlock::FrontMatter { body } if body.is_empty()
    ));
    assert!(empty
        .iter()
        .any(|block| matches!(block, MdBlock::Heading { level: 1, .. })));
    let bom = parse_markdown("\u{feff}---\nkey: v\n---\n# H\n");
    assert!(matches!(
        &bom[0],
        MdBlock::FrontMatter { body } if body == "key: v"
    ));
    let indexed = parse_markdown("---\n# comment\ntitle: x\n- item\n---\n# Real\n");
    assert!(matches!(
        &indexed[0],
        MdBlock::FrontMatter { body }
            if body.contains("# comment") && body.contains("- item")
    ));
    assert_eq!(
        indexed
            .iter()
            .filter_map(|block| match block {
                MdBlock::Heading { children, .. } => Some(inlines_plain(children)),
                _ => None,
            })
            .collect::<Vec<_>>(),
        vec!["Real".to_string()]
    );
    assert!(!indexed
        .iter()
        .any(|block| matches!(block, MdBlock::List { .. })));
}

#[test]
fn t41_unclosed_and_mid_document_dashes_are_not_front_matter() {
    let unclosed = parse_markdown("---\n\n# H\n");
    assert!(!unclosed
        .iter()
        .any(|block| matches!(block, MdBlock::FrontMatter { .. })));
    assert!(unclosed.iter().any(|block| matches!(block, MdBlock::Rule)));
    assert!(unclosed
        .iter()
        .any(|block| matches!(block, MdBlock::Heading { level: 1, .. })));
    let mid = parse_markdown("# H\n\n---\n");
    assert!(!mid
        .iter()
        .any(|block| matches!(block, MdBlock::FrontMatter { .. })));
    assert!(mid.iter().any(|block| matches!(block, MdBlock::Rule)));
    let four = parse_markdown("----\nkey: v\n---\n# H\n");
    assert!(!four
        .iter()
        .any(|block| matches!(block, MdBlock::FrontMatter { .. })));
    assert!(split_yaml_front_matter("---\ntitle: x\n---\n\n# H").is_some());
    assert!(split_yaml_front_matter("----\n---\n").is_none());
    assert!(split_yaml_front_matter("--- \nkey: v\n---\n").is_none());
}

#[test]
fn t42_front_matter_paints_yaml_not_fence() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    assert!(EDITOR.contains("MdBlock::FrontMatter"));
    assert!(EDITOR.contains("fn md_front_matter_view"));
    assert!(EDITOR.contains("fn md_yaml_view"));
    let start = EDITOR.find("fn md_yaml_view").expect("yaml view");
    let body = &EDITOR[start..EDITOR.find("fn md_fence_view").unwrap_or(start + 1600)];
    assert!(body.contains("WrapMode::Char"));
    assert!(body.contains("repo-md-yaml"));
    assert!(body.contains("md_source_language(\"yaml\")"));
    assert!(body.contains("fn md_yaml_sync_height"));
    assert!(body.contains("FILE_HEADER_MARGIN_X"));
    assert!(body.contains("set_height_request(-1)"));
    assert!(body.contains("connect_resize"));
    assert!(!body.contains("repo-md-fence"));
    assert!(!body.contains("md_fence_header"));
    assert!(!body.contains("edit-copy"));
    let hr = EDITOR.find("fn md_front_matter_hr").expect("fm hr");
    let hr_body = &EDITOR[hr..EDITOR.find("fn md_front_matter_view").expect("fm view")];
    assert!(hr_body.contains("repo-md-fm-hr"));
    let fm = EDITOR.find("fn md_front_matter_view").expect("fm view");
    let fm_body = &EDITOR[fm..EDITOR.find("fn md_yaml_view").expect("yaml")];
    assert!(fm_body.contains("md_front_matter_hr"));
    assert!(fm_body.contains("repo-md-front-matter"));
    const CSS: &str = include_str!("../../data/theme-selector.css");
    let hr = css_rule(CSS, ".repo-md-fm-hr {");
    assert!(hr.contains("@borders"));
    assert!(hr.contains("margin-top: 0.55em"));
    assert!(hr.contains("margin-bottom: 0.55em"));
    assert!(!hr.contains('#'));
    let yaml = css_rule(CSS, ".repo-md-yaml {");
    assert!(yaml.contains("font-family: ui-monospace, monospace"));
    assert!(yaml.contains("font-size: 0.9em"));
    assert!(yaml.contains("line-height: 1.25"));
    assert!(yaml.contains("padding-top: 0.35em"));
    assert!(yaml.contains("padding-bottom: 0.35em"));
    assert!(yaml.contains("transparent"));
    assert!(!yaml.contains("border-radius"));
    assert!(!yaml.contains('#'));
    let text = css_rule(CSS, "textview.repo-md-yaml,");
    assert!(text.contains("transparent"));
    assert!(
        !text.lines().any(|line| line.trim().starts_with("color:")),
        "YAML CSS must not flatten SourceView tags: {text}"
    );
}

#[test]
fn t43_strikethrough_is_not_plain_text() {
    let blocks = parse_markdown("a ~~gone~~ b\n");
    let MdBlock::Paragraph(children) = &blocks[0] else {
        panic!("paragraph");
    };
    assert!(children
        .iter()
        .any(|n| matches!(n, MdInline::Strikethrough(inner) if inlines_plain(inner) == "gone")));
    assert_eq!(inlines_plain(children), "a gone b");
    const SRC: &str = include_str!("../markdown/syntax.rs");
    let prod = SRC.split("#[cfg(test)]").next().expect("prod");
    assert!(prod.contains("ENABLE_STRIKETHROUGH"));
    const EDITOR: &str = include_str!("../worktree/md_preview.rs");
    let start = EDITOR.find("fn inline_markup").expect("markup");
    let body = &EDITOR[start..];
    assert!(body.contains("MdInline::Strikethrough"));
    assert!(body.contains("strikethrough=\\\"true\\\""));
    assert!(EDITOR.contains("fn md_dim_pango"));
    assert!(EDITOR.contains("fn md_dim_mix"));
    let dim = EDITOR.find("fn md_dim_mix").expect("dim mix");
    let dim_body = &EDITOR[dim..EDITOR.find("fn md_dim_pango").expect("dim pango")];
    assert!(dim_body.contains("0.44"));
    assert!(dim_body.contains("0.55"));
}

#[test]
fn t44_prose_block_type_matches_document() {
    const CSS: &str = include_str!("../../data/theme-selector.css");
    let page = css_rule(CSS, ".repo-md {");
    assert!(page.contains("min-width: 0"));
    assert!(
        !page.contains("max-width"),
        "GTK CSS has no max-width; AdwClamp owns the measure: {page}"
    );
    assert!(page.contains("padding: 12px"));
    assert!(
        !page.lines().any(|line| line.trim().starts_with("color:")),
        "page color would flatten SourceView tokens: {page}"
    );
    let labels = css_rule(CSS, ".repo-md label {");
    assert!(labels.contains("line-height: 1.6"));
    assert!(labels.contains("color: @theme_fg_color"));
    let blocks = css_rule(CSS, ".repo-md > * {");
    assert!(blocks.contains("margin-top: 0.9em"));
    let first = css_rule(CSS, ".repo-md > :first-child {");
    assert!(first.contains("margin-top: 0"));
    let quote = css_rule(CSS, ".repo-md-quote {");
    assert!(quote.contains("alpha(@theme_fg_color, 0.18)"));
    assert!(
        quote.contains("border-left:"),
        "GTK CSS ignores logical quote borders: {quote}"
    );
    assert!(quote.contains("padding-left: 1rem"));
    assert!(
        !quote.contains("border-inline"),
        "logical quote border does not paint: {quote}"
    );
    assert!(
        !quote.contains("padding-inline"),
        "logical quote pad does not paint: {quote}"
    );
    assert!(!quote.contains('#'));
    let quote_rtl = css_rule(CSS, ".repo-md-quote:dir(rtl) {");
    assert!(quote_rtl.contains("border-right:"));
    assert!(quote_rtl.contains("padding-right: 1rem"));
    let quote_ink = css_rule(CSS, ".repo-md .repo-md-quote label {");
    assert!(quote_ink.contains("alpha(@theme_fg_color, 0.55)"));
    let mark = css_rule(CSS, ".repo-md-list-mark {");
    assert!(mark.contains("min-width: 1.4em"));
    let items = css_rule(CSS, ".repo-md-li + .repo-md-li {");
    assert!(items.contains("margin-top: 0.2em"));
    let hr = css_rule(CSS, ".repo-md-hr {");
    assert!(hr.contains("@borders"));
    assert!(hr.contains("margin-top: 1.6em"));
    assert!(hr.contains("margin-bottom: 1.6em"));
    assert!(hr.contains("min-height: 1px"));
    assert!(!hr.contains('#'));
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    assert!(EDITOR.contains("adw::Clamp"));
    assert!(EDITOR.contains("const MD_PREVIEW_CLAMP_PT: i32 = 46 * 11"));
    assert!(EDITOR.contains("maximum_size(MD_PREVIEW_CLAMP_PT)"));
    assert!(EDITOR.contains("tightening_threshold(MD_PREVIEW_CLAMP_PT)"));
    assert!(EDITOR.contains("LengthUnit::Pt"));
    assert!(!EDITOR.contains("fn follow_column_width"));
    assert!(!EDITOR.contains("MD_PREVIEW_CLAMP_PX"));
    assert!(!EDITOR.contains("maximum_size(8192)"));
    assert!(EDITOR.contains("repo-md-list"));
    assert!(EDITOR.contains("repo-md-hr"));
    assert!(EDITOR.contains("repo-md-p"));
}

#[test]
fn t45_links_underline_on_hover_only() {
    const CSS: &str = include_str!("../../data/theme-selector.css");
    let link = css_rule(CSS, ".repo-md label link {");
    assert!(link.contains("color: @accent_color"));
    assert!(link.contains("text-decoration: none"));
    assert!(!link.contains('#'));
    let hover = css_rule(CSS, ".repo-md label link:hover {");
    assert!(hover.contains("text-decoration: underline"));
}

#[test]
fn t48_open_file_scrolls_to_top() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let show = EDITOR.find("pub(crate) fn show_file").expect("show_file");
    let body = &EDITOR[show..EDITOR.find("fn rebuild_markdown_preview").expect("rebuild")];
    assert!(body.contains("editor_place_insert_start"));
    assert!(body.contains("schedule_open_top"));
    assert!(body.contains("pending_fragment"));
    assert!(body.contains("editor_scroll_to_top"));
    assert!(EDITOR.contains("fn editor_disable_scroll_to_focus"));
    let yaml = EDITOR.find("fn md_yaml_view").expect("yaml");
    let yaml_body = &EDITOR[yaml..EDITOR.find("fn md_yaml_sync_height").expect("yaml sync")];
    assert!(yaml_body.contains("focusable(false)"));
    let fence = EDITOR.find("fn md_fence_view").expect("fence");
    let fence_body = &EDITOR[fence..EDITOR.find("fn md_fence_header").expect("header")];
    assert!(fence_body.contains("focusable(false)"));
    assert!(fence_body.contains("editor_place_insert_start"));
}

#[test]
fn t50_fence_paper_lives_on_the_sourceview() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let start = EDITOR.find("fn md_fence_view").expect("fence");
    let body = &EDITOR[start..EDITOR.find("fn md_fence_header").expect("header")];
    assert!(body.contains("\"repo-md-code\""));
    assert!(body.contains("\"repo-md-code-view\""));
    assert!(body.contains("md_bind_fence_group_paper(&buf, &view)"));
    assert!(!body.contains("css_classes([\"repo-md-code\"])"));
    const CSS: &str = include_str!("../../data/theme-selector.css");
    let paper = css_rule(CSS, ".repo-md-code {");
    assert!(paper.contains("border-radius: 10px"));
    assert!(paper.contains("padding: 8px"));
    assert!(paper.contains("@view_bg_color"));
    let text = css_rule(CSS, "textview.repo-md-code-view > text {");
    assert!(text.contains("transparent"));
    assert!(
        !text.lines().any(|line| line.trim().starts_with("color:")),
        "inner text must not flatten tokens: {text}"
    );
}

#[test]
fn t51_header_save_and_discard_are_icons() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(EDITOR.contains("\"document-save-symbolic\""));
    assert!(!EDITOR.contains("\"edit-clear-all-symbolic\""));
    assert!(!EDITOR.contains("file-action-discard"));
    assert!(!EDITOR.contains("fn discard_edits"));
    assert!(EDITOR.contains("fn header_icon_button"));
    let save_btn = EDITOR
        .find("fn header_icon_button")
        .expect("header_icon_button");
    let save_body = &EDITOR[save_btn..EDITOR.find("fn header_versions_button").expect("versions")];
    assert!(save_body.contains("set_pixel_size(16)"));
    assert!(save_body.contains("from_icon_name"));
    assert!(!save_body.contains(".icon_name(icon)"));
    assert!(!EDITOR.contains("label(\"Save\")"));
    assert!(EDITOR.contains("file_actions.append(&save)"));
    assert!(!EDITOR.contains("file_actions.append(&discard)"));
    assert!(EDITOR.contains("header_bar.prepend(&file_actions_sizer)"));
    assert!(EDITOR.contains("self.save.set_visible(show)"));
    assert!(EDITOR.contains("file_actions_shown(self.view.is_editable(), self.is_dirty())"));
    assert!(!WINDOW.contains("editor.discard.connect_clicked"));
    assert!(!WINDOW.contains("reload.editor.discard_edits()"));
    assert!(!WINDOW.contains("Save changes?"));
    assert!(WINDOW.contains("Discard unstaged changes?"));
    assert!(WINDOW.contains("edit-clear-all-symbolic"));
}

#[test]
fn t49_preview_labels_are_not_auto_focused() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let shell = EDITOR.find("fn md_label_shell").expect("shell");
    let body = &EDITOR[shell..EDITOR.find("fn apply_markup").expect("markup")];
    assert!(body.contains("selectable(true)"));
    assert!(body.contains("set_focusable(false)"));
}

#[test]
fn t46_fence_type_is_mono_scheme_tokens() {
    const CSS: &str = include_str!("../../data/theme-selector.css");
    let view = css_rule(CSS, ".repo-md-code-view {");
    assert!(view.contains("font-family: ui-monospace, monospace"));
    assert!(view.contains("font-size: 0.9em"));
    assert!(view.contains("line-height: 1;"));
    assert!(!view.contains("line-height: 1.25"));
    assert!(
        !view.lines().any(|line| line.trim().starts_with("color:")),
        "fence type CSS must not flatten SourceView tags: {view}"
    );
    assert!(!view.contains('#'));
    let box_ = css_rule(CSS, ".repo-md-fence {");
    assert!(box_.contains("border-radius: 10px"));
    let code = css_rule(CSS, ".repo-md-code {");
    assert!(code.contains("padding: 8px"));
    assert!(code.contains("border-radius: 10px"));
    assert!(
        !code.contains("font-size: 0.9em"),
        "type lives on the view class, not the paper rule: {code}"
    );
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let start = EDITOR.find("fn md_fence_view").expect("md_fence_view");
    let body = &EDITOR[start..EDITOR.find("fn md_table_widget").expect("table")];
    assert!(body.contains("highlight_syntax(true)"));
    assert!(body.contains("bind_sourceview_scheme"));
    assert!(body.contains("WrapMode::None"));
    assert!(!body.to_ascii_lowercase().contains("syntect"));
    assert!(!body.contains("md-syn-"));
    assert!(!body.to_ascii_lowercase().contains("webkit"));
}

#[test]
fn t8_pulldown_cmark_not_webkit() {
    const SRC: &str = include_str!("../markdown/syntax.rs");
    const CARGO: &str = include_str!("../../Cargo.toml");
    let prod = SRC.split("#[cfg(test)]").next().expect("prod");
    assert!(prod.contains("pulldown_cmark"));
    assert!(CARGO.contains("pulldown-cmark"));
    assert!(CARGO.contains("0.10"));
    assert!(!prod.to_ascii_lowercase().contains("webkit"));
    assert!(!CARGO.to_ascii_lowercase().contains("webkit"));
}

fn first_table(blocks: &[MdBlock]) -> &MdBlock {
    blocks
        .iter()
        .find(|block| matches!(block, MdBlock::Table { .. }))
        .expect("table")
}

#[test]
fn t1_enable_tables_new_ext() {
    const SRC: &str = include_str!("../markdown/syntax.rs");
    let prod = SRC.split("#[cfg(test)]").next().expect("prod");
    assert!(prod.contains("Parser::new_ext"));
    assert!(prod.contains("ENABLE_TABLES"));
    assert!(prod.contains("ENABLE_STRIKETHROUGH"));
    assert!(prod.contains("ENABLE_TASKLISTS"));
    assert!(prod.contains("ENABLE_FOOTNOTES"));
    assert!(!prod.contains("ENABLE_SMART_PUNCTUATION"));
}

#[test]
fn t2_gfm_pipe_table_three_columns() {
    let blocks = parse_markdown("| A | B | C |\n| --- | --- | --- |\n| d | e | f |\n");
    let MdBlock::Table {
        alignments,
        header,
        rows,
    } = first_table(&blocks)
    else {
        panic!("table");
    };
    assert_eq!(alignments.len(), 3);
    assert_eq!(header.len(), 3);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].len(), 3);
    let dump = texts(&blocks);
    assert!(dump.contains('A'));
    assert!(dump.contains('B'));
    assert!(dump.contains('C'));
    assert!(dump.contains('d'));
    assert!(dump.contains('e'));
    assert!(dump.contains('f'));
}

#[test]
fn t3_gfm_table_alignments() {
    let blocks = parse_markdown("| L | C | R |\n|:---|:---:|---:|\n| a | b | c |\n");
    let MdBlock::Table { alignments, .. } = first_table(&blocks) else {
        panic!("table");
    };
    assert_eq!(
        alignments,
        &[MdAlign::Left, MdAlign::Center, MdAlign::Right]
    );
}

#[test]
fn t4_gfm_table_cell_inlines() {
    let blocks = parse_markdown("| H |\n| --- |\n| **bold** `code` |\n");
    let MdBlock::Table { header, rows, .. } = first_table(&blocks) else {
        panic!("table");
    };
    assert!(header.iter().any(|cell| cell
        .iter()
        .any(|n| matches!(n, MdInline::Text(t) if t == "H"))));
    let cell = &rows[0][0];
    assert!(cell.iter().any(|n| matches!(n, MdInline::Strong(_))));
    assert!(cell
        .iter()
        .any(|n| matches!(n, MdInline::Code(c) if c == "code")));
}

#[test]
fn t5_pipeless_row_is_paragraph() {
    let blocks = parse_markdown("not a table\na | b\n--- | ---\nc | d\n");
    assert!(!blocks
        .iter()
        .any(|block| matches!(block, MdBlock::Table { .. })));
    let dump = texts(&blocks);
    assert!(dump.contains("not a table"));
    assert!(dump.contains('a'));
    assert!(dump.contains('b'));
}

#[test]
fn t7_atx_and_fence_regression() {
    let src = "# Title\n\n```rust\nfn x() {}\n```\n\n| A | B |\n| --- | --- |\n| 1 | 2 |\n";
    let blocks = parse_markdown(src);
    assert!(blocks
        .iter()
        .any(|block| matches!(block, MdBlock::Heading { level: 1, .. })));
    assert!(blocks.iter().any(|block| matches!(
        block,
        MdBlock::Code { language, body }
            if language.as_deref() == Some("rust") && body.contains("fn x()")
    )));
    assert!(blocks
        .iter()
        .any(|block| matches!(block, MdBlock::Table { .. })));
}

#[test]
fn t9_editor_stack_has_markdown_page() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    assert!(EDITOR.contains("pages.add_named(&work_page, Some(\"work\"))"));
    assert!(EDITOR.contains("md_split.append(&scroll)"));
    assert!(EDITOR.contains("md_split.append(&md_preview_host)"));
}

#[test]
fn t10_markdown_path_defaults_to_preview_rs_stays_file() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let start = EDITOR.find("pub(crate) fn show_file").expect("show_file");
    let rest = &EDITOR[start..];
    let end = rest.find("fn rebuild_markdown_preview").unwrap_or(1600);
    let body = &rest[..end];
    assert!(body.contains("is_markdown_path"));
    assert!(body.contains("show_work_page("));
    assert!(body.contains("MdViewMode::Split"));
    assert!(body.contains("set_preview_pane_visible(false)"));
    assert!(body.contains("set_editor_pane_visible(true)"));
}

#[test]
fn t11_header_preview_source_hidden_when_not_markdown() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    assert!(EDITOR.contains("view-reveal-symbolic"));
    assert!(EDITOR.contains("view-dual-symbolic"));
    assert!(EDITOR.contains("document-edit-symbolic"));
    assert!(!EDITOR.contains(".label(\"Preview\")"));
    assert!(!EDITOR.contains(".label(\"Source\")"));
    assert!(EDITOR.contains("md_mode.set_visible(false)"));
    assert!(EDITOR.contains("md_mode.set_visible(true)"));
}

#[test]
fn t12_source_keeps_editable_sourceview_and_save() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let start = EDITOR.find("pub(crate) fn show_file").expect("show_file");
    let rest = &EDITOR[start..];
    let end = rest.find("fn rebuild_markdown_preview").unwrap_or(1600);
    let body = &rest[..end];
    assert!(body.contains("set_editable_view(true)"));
    assert!(EDITOR.contains("sourceview5::View"));
    assert!(EDITOR.contains("\"document-save-symbolic\""));
}

#[test]
fn t13_preview_rebuilds_from_buffer_not_load_file() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let start = EDITOR
        .find("fn rebuild_markdown_preview")
        .expect("rebuild_markdown_preview");
    let rest = &EDITOR[start..];
    let end = rest.find("fn show_source_page").unwrap_or(400);
    let body = &rest[..end];
    assert!(body.contains("buffer_text"));
    assert!(body.contains("fill_markdown_preview"));
    assert!(!body.contains("load_file"));
    let fill = EDITOR
        .find("fn fill_markdown_preview")
        .expect("fill_markdown_preview");
    let fill_body = &EDITOR[fill..fill + 400];
    assert!(fill_body.contains("parse_markdown"));
    assert!(!fill_body.contains("load_file"));
    assert!(!fill_body.contains("write_file"));
}

#[test]
fn t33_preview_rebuilds_inline_code_on_dark_notify() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let start = EDITOR.find("fn md_flow_label").expect("flow label");
    let body = &EDITOR[start..EDITOR.find("fn md_label_shell").expect("shell")];
    assert!(body.contains("connect_dark_notify"));
    assert!(body.contains("md_apply_flow_markup"));
    assert!(body.contains("inline_markup"));
    assert!(!body.contains("fill_markdown_preview"));
    assert!(
        !EDITOR.contains("fn bind_markdown_preview_theme"),
        "theme switch must not destroy GtkSourceView fences"
    );
}

#[test]
fn t34_fence_keeps_height_across_preview_rebuild() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let start = EDITOR.find("fn md_fence_view").expect("fence");
    let body = &EDITOR[start..EDITOR.find("fn md_fence_header").expect("header")];
    assert!(body.contains("min_content_height"));
    assert!(body.contains("set_height_request"));
    assert!(body.contains("md_fence_sync_height"));
    assert!(body.contains("connect_map"));
    assert!(body.contains("queue_draw"));
    let set_text = body.find("set_text(body)").expect("set_text after view");
    let append = body.find("host.append(&scroll)").expect("parent first");
    assert!(
        append < set_text,
        "buffer text must be set after the view is parented: {body}"
    );
    let apply_at = EDITOR
        .find("pub(crate) fn set_md_view")
        .expect("set_md_view");
    let apply = &EDITOR[apply_at..EDITOR.find("fn sync_md_view_buttons").expect("sync")];
    assert!(apply.contains("md_painted"));
    let vis = apply
        .find("md_scroll.set_visible(preview)")
        .expect("preview visible");
    let fill = apply
        .find("fill_markdown_preview")
        .expect("set_md_view fills preview");
    assert!(
        vis < fill,
        "Preview must be visible before GtkSourceView fences are built: {apply}"
    );
    let show_at = EDITOR.find("pub(crate) fn show_file").expect("show_file");
    let show = &EDITOR[show_at..EDITOR.find("fn rebuild_markdown_preview").expect("rebuild")];
    let md = show.find("is_markdown_path").expect("md path");
    let vis_md = show[md..]
        .find("show_work_page(")
        .expect("show_file shows work");
    let rebuild = show[md..]
        .find("set_md_view")
        .expect("show_file applies view");
    assert!(
        vis_md < rebuild,
        "open markdown must show the work paned before painting fences: {show}"
    );
    const CSS: &str = include_str!("../../data/theme-selector.css");
    let code = css_rule(CSS, ".repo-md-code {");
    assert!(
        !code.contains("min-height: 0"),
        "fence ScrolledWindow must not collapse: {code}"
    );
}

#[test]
fn t38_preview_links_are_in_flow_anchors() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_link_review.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let markup = EDITOR.find("fn inline_markup").expect("markup");
    let arm = &EDITOR[markup..];
    assert!(arm.contains("<a href="));
    assert!(!arm.contains("</u> ("));
    assert!(EDITOR.contains("connect_activate_link"));
    assert!(EDITOR.contains("fn md_handle_link"));
    assert!(EDITOR.contains("fn md_jump_fragment"));
    assert!(EDITOR.contains("MdLinkTarget::Fragment"));
    assert!(EDITOR.contains("MdLinkTarget::Worktree"));
    assert!(EDITOR.contains("launch_allowed_uri"));
    let handle = EDITOR.find("fn md_handle_link").expect("handle");
    let handle_body = &EDITOR[handle..EDITOR.find("fn md_jump_fragment").expect("jump")];
    assert!(!handle_body.contains("write_file"));
    assert!(EDITOR.contains("classify_md_link"));
    assert!(EDITOR.contains("go-previous-symbolic"));
    assert!(EDITOR.contains("file-nav-back"));
    assert!(EDITOR.contains("FILE_NAV_MOUSE_BACK"));
    const CSS: &str = include_str!("../../data/theme-selector.css");
    let link = css_rule(CSS, ".repo-md label link {");
    assert!(
        link.contains("@accent_color"),
        "preview links use the accent: {link}"
    );
    assert!(!link.contains('#'));
}

#[test]
fn t39_preview_link_click_drops_refcell_before_rebuild() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    assert!(
        !EDITOR.contains("if let Some(slug) = nav.pending_fragment.borrow()"),
        "if-let must not hold pending_fragment across md_jump_fragment"
    );
    assert!(
        !EDITOR.contains("if let Some(hook) = nav.on_open_path.borrow()"),
        "if-let must not hold on_open_path across the open hook"
    );
    let handle = EDITOR.find("fn md_handle_link").expect("handle");
    let body = &EDITOR[handle..EDITOR.find("fn md_scroll_to_widget").expect("scroll")];
    assert!(body.contains("idle_add_local_once"));
    assert!(body.contains("let hook = nav.on_open_path.borrow().clone()"));
    assert!(body.contains("let headings = nav.headings.borrow()"));
}

#[test]
fn t14_preview_toggle_does_not_write_file() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let start = EDITOR
        .find("pub(crate) fn set_md_view")
        .expect("set_md_view");
    let end = EDITOR.find("fn sync_md_view_buttons").expect("sync");
    let body = &EDITOR[start..end];
    assert!(body.contains("fill_markdown_preview"));
    assert!(body.contains("buffer_text"));
    assert!(!body.contains("write_file"));
    assert!(!EDITOR.contains("workdir::write_file"));
}

#[test]
fn t52_markdown_view_modes_are_icons_split_default() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(EDITOR.contains("view-reveal-symbolic"));
    assert!(EDITOR.contains("view-dual-symbolic"));
    assert!(EDITOR.contains("document-edit-symbolic"));
    assert!(EDITOR.contains("MdViewMode::Split"));
    assert!(EDITOR.contains("fn on_tools_overlay"));
    assert!(EDITOR.contains("set_sensitive(!open && !self.covering_split.get())"));
    assert!(EDITOR.contains("covering_split"));
    assert!(WINDOW.contains("editor.on_tools_overlay(want_show)"));
    assert!(EDITOR.contains("fn holds_preview_static"));
    assert!(WINDOW.contains("holds_preview_static"));
    assert!(WINDOW.contains("editor_slide.set_progress(0.0)"));
    assert!(WINDOW.contains("editor_slide.set_progress(progress)"));
    let show = EDITOR.find("pub(crate) fn show_file").expect("show_file");
    let body = &EDITOR[show..EDITOR.find("fn rebuild_markdown_preview").expect("rebuild")];
    assert!(body.contains("MdViewMode::Split"));
    assert!(body.contains("md_open_covers_as_preview"));
    assert!(body.contains("apply_markdown_tools_preview"));
    assert!(body.contains("md_view_for_markdown"));
    assert!(!body.contains("md_view_by_file"));
    assert!(body.contains("set_md_view(MdViewMode::Preview)"));
    assert!(body.contains("set_md_view(MdViewMode::Editor)"));
    assert!(EDITOR.contains("fn remember_md_view"));
}

#[test]
fn t85_markdown_open_with_tools_keeps_split_shows_preview() {
    assert!(crate::editor::md_open_covers_as_preview(true));
    assert!(!crate::editor::md_open_covers_as_preview(false));
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let apply = EDITOR
        .find("pub(crate) fn apply_markdown_tools_preview")
        .expect("apply_markdown_tools_preview");
    let apply_body = &EDITOR[apply..EDITOR.find("fn find_bar_revealed").unwrap_or(apply + 900)];
    assert!(apply_body.contains("md_view.set(MdViewMode::Split)"));
    assert!(apply_body.contains("covering_split.set(true)"));
    assert!(apply_body.contains("covering_editor_front.set(false)"));
    assert!(apply_body.contains("set_covering_split_view(MdViewMode::Preview)"));
    let cover = apply_body
        .find("set_covering_split_view(MdViewMode::Preview)")
        .expect("cover");
    let tuck = apply_body
        .find("set_stack_full(false)")
        .expect("hold preview");
    assert!(
        cover < tuck,
        "Split keeps half width so Preview can hold while Editor slides"
    );
    let column = apply_body
        .find("sync_tools_column()")
        .expect("restore full host");
    assert!(
        tuck < column,
        "held Split restores the full host after the empty page inset the column"
    );
    assert!(!apply_body.contains("set_md_view(MdViewMode::Preview)"));
    assert!(!apply_body.contains("set_md_view(MdViewMode::Split)"));
    let present = WINDOW
        .find("pub(crate) fn present_worktree_file")
        .expect("present_worktree_file");
    let present_body = &WINDOW[present..present + 700];
    assert!(present_body.contains("apply_markdown_tools_preview"));
}

#[test]
fn t86_preview_editor_stack_full_width_for_scroll_follow() {
    assert!(crate::editor::md_split_stack_full(
        crate::editor::MdViewMode::Preview,
        false
    ));
    assert!(crate::editor::md_split_stack_full(
        crate::editor::MdViewMode::Editor,
        false
    ));
    assert!(!crate::editor::md_split_stack_full(
        crate::editor::MdViewMode::Split,
        false
    ));
    assert!(!crate::editor::md_split_stack_full(
        crate::editor::MdViewMode::Preview,
        true
    ));
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    assert!(EDITOR.contains("set_stack_full(stack)"));
    assert!(EDITOR.contains("follow_stacked_peer"));
    assert!(EDITOR.contains("fn apply_anchor_to_editor"));
}

#[test]
fn t87_covering_preview_stays_half_width_under_tools() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let cover = EDITOR
        .find("fn set_covering_split_view")
        .expect("covering view");
    let cover_body = &EDITOR[cover..EDITOR.find("fn restack_covering_split").expect("restack")];
    assert!(cover_body.contains("set_stack_full(true)"));
    assert!(!cover_body.contains("md_covering_preview_full_width"));
    assert!(!EDITOR.contains("md_covering_preview_full_width"));
    assert!(cover_body.contains("file_scroll.set_can_target(false)"));
    assert!(cover_body.contains("restack_covering_split(false)"));
    assert!(!cover_body.contains("md_view.set"));
    let progress = EDITOR
        .find("pub(crate) fn set_tools_progress")
        .expect("progress");
    let progress_body = &EDITOR[progress
        ..EDITOR
            .find("pub(crate) fn on_tools_overlay")
            .expect("overlay")];
    assert!(progress_body.contains("set_stack_full(stack)"));
    assert!(progress_body.contains("md_view_for_markdown"));
    assert!(progress_body.contains("md_view.set(mode)"));
    let show = EDITOR.find("pub(crate) fn show_file").expect("show_file");
    let show_body = &EDITOR[show..EDITOR.find("fn rebuild_markdown_preview").expect("rebuild")];
    assert!(show_body.contains("md_open_covers_as_preview"));
    assert!(show_body.contains("apply_markdown_tools_preview"));
    assert!(show_body.contains("md_view_for_markdown"));
    assert!(show_body.contains("set_md_view(MdViewMode::Preview)"));
}

#[test]
fn t88_shortcuts_and_session_switch_keep_the_markdown_mode() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(EDITOR.contains("pub(crate) fn choose_md_view"));
    assert!(EDITOR.contains("pane.choose_md_view(MdViewMode::Preview)"));
    assert!(EDITOR.contains("pane.choose_md_view(MdViewMode::Split)"));
    assert!(EDITOR.contains("pane.choose_md_view(MdViewMode::Editor)"));
    assert!(WINDOW.contains("reload.editor.choose_md_view(editor::MdViewMode::Preview)"));
    assert!(WINDOW.contains("reload.editor.choose_md_view(editor::MdViewMode::Split)"));
    assert!(WINDOW.contains("reload.editor.choose_md_view(editor::MdViewMode::Editor)"));
    let switched = WINDOW
        .find("pub(crate) fn switch_tools_session")
        .expect("switch");
    let switched_body = &WINDOW[switched..switched + 500];
    assert!(switched_body.contains("reapply_markdown_view"));
    let fill = EDITOR.find("fn fill_markdown_preview").expect("fill");
    let fill_body = &EDITOR[fill..EDITOR.find("fn patch_markdown_preview").expect("patch")];
    assert!(fill_body.contains("patch_markdown_preview"));
    assert!(fill_body.contains("scroll_hold"));
    assert!(EDITOR.contains("fn patch_markdown_preview"));
    assert!(EDITOR.contains("md_blocks_same_shape"));
}

#[test]
fn t89_preview_patch_keeps_shape_when_only_text_changes() {
    let before = parse_markdown("# Title\n\nHello\n\n```rust\nfn a() {}\n```\n");
    let after = parse_markdown("# Title\n\nHello!\n\n```rust\nfn a() {}\n```\n");
    assert!(md_blocks_same_shape(&before, &after));
    assert_ne!(before, after);
    let fence = parse_markdown("# Title\n\nHello\n\n```\nfn a() {}\n```\n");
    assert!(!md_blocks_same_shape(&before, &fence));
    let image = parse_markdown("# Title\n\n![a](./a.png)\n");
    let text = parse_markdown("# Title\n\nno image\n");
    assert!(!md_blocks_same_shape(&image, &text));
}

#[test]
fn t53_split_editor_tucks_under_viewer() {
    assert_eq!(crate::editor::md_split_editor_x(0.0, 1000), 500);
    assert_eq!(crate::editor::md_split_editor_x(1.0, 1000), 0);
    assert_eq!(crate::editor::md_split_editor_x(0.5, 1000), 250);
    assert_eq!(crate::editor::md_split_editor_x(2.0, 1000), 0);
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    assert!(EDITOR.contains("md_split.append(&scroll)"));
    assert!(EDITOR.contains("md_split.append(&md_preview_host)"));
    assert!(EDITOR.contains("Overflow::Hidden"));
    let overlay = EDITOR
        .find("pub(crate) fn on_tools_overlay")
        .expect("overlay");
    let body = &EDITOR[overlay
        ..EDITOR
            .find("fn apply_markdown_tools_preview")
            .expect("apply")];
    assert!(body.contains("MdViewMode::Split"));
    assert!(body.contains("restack_covering_split(false)"));
    assert!(body.contains("set_stack_full(false)"));
    assert!(!body.contains("set_covering_split_view"));
    assert!(!body.contains("set_stack_full(true)"));
    assert!(!body.contains("set_md_view(MdViewMode::Preview)"));
    assert!(!body.contains("MdViewMode::Editor"));
    assert!(body.contains("covering_split.set(true)"));
}

#[test]
fn t55_tools_overlay_keeps_editor_only_mode() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let overlay = EDITOR
        .find("pub(crate) fn on_tools_overlay")
        .expect("overlay");
    let body = &EDITOR[overlay..EDITOR.find("fn find_bar_revealed").expect("find")];
    assert!(body.contains("MdViewMode::Split"));
    assert!(!body.contains("set_md_view(MdViewMode::Preview)"));
    assert!(!body.contains("MdViewMode::Editor"));
}

#[test]
fn t54_split_tuck_keeps_wrap_always() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let freeze = EDITOR
        .find("pub(crate) fn freeze_wrap_for_slide")
        .expect("freeze");
    let freeze_body = &EDITOR[freeze..EDITOR.find("pub(crate) fn shows").expect("shows")];
    assert!(freeze_body.contains("self.wrap_text.get()"));
    assert!(!freeze_body.contains("apply_wrap(&self.view, false)"));
    assert!(!EDITOR.contains("fn set_tucked_editor_idle"));
    let overlay = EDITOR
        .find("pub(crate) fn on_tools_overlay")
        .expect("overlay");
    let overlay_body = &EDITOR[overlay..EDITOR.find("fn find_bar_revealed").expect("find")];
    assert!(!overlay_body.contains("apply_wrap"));
    let apply = WINDOW.find("fn apply_tools_pane_mode").expect("apply");
    let apply_body = &WINDOW[apply..WINDOW.find("fn sync_tools_pane_width").expect("width")];
    let cover = apply_body
        .find("editor.on_tools_overlay(want_show)")
        .expect("overlay first");
    let play = apply_body.find("play_preview_slide").expect("play");
    assert!(
        cover < play,
        "mark Split covering before the Tools slide: {apply_body}"
    );
}

#[test]
fn t56_tools_slide_keeps_wrap_for_every_file() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let freeze = EDITOR
        .find("pub(crate) fn freeze_wrap_for_slide")
        .expect("freeze");
    let freeze_body = &EDITOR[freeze..EDITOR.find("pub(crate) fn shows").expect("shows")];
    assert!(freeze_body.contains("self.wrap_text.get()"));
    assert!(!freeze_body.contains("MdViewMode::Editor"));
    assert!(!freeze_body.contains("apply_wrap(&self.view, false)"));
    assert!(!EDITOR.contains("fn set_tucked_editor_idle"));
}

#[test]
fn t59_covering_split_editor_restacks_in_front() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    assert!(EDITOR.contains("md-split-editor"));
    assert!(EDITOR.contains("md-split-preview"));
    assert!(EDITOR.contains("fn set_covering_split_view"));
    assert!(EDITOR.contains("fn restack_covering_split"));
    assert!(EDITOR.contains("insert_after"));
    let set_view = EDITOR
        .find("pub(crate) fn set_md_view")
        .expect("set_md_view");
    let set_body = &EDITOR[set_view..EDITOR.find("fn set_covering_split_view").expect("cover fn")];
    assert!(set_body.contains("covering_split.get()"));
    assert!(set_body.contains("set_covering_split_view"));
    let cover = EDITOR
        .find("fn set_covering_split_view")
        .expect("covering view");
    let cover_body = &EDITOR[cover..EDITOR.find("fn restack_covering_split").expect("restack")];
    assert!(!cover_body.contains("covering_split.set(false)"));
    assert!(cover_body.contains("set_preview_pane_visible(true)"));
    assert!(cover_body.contains("set_editor_pane_visible(true)"));
    let preview_vis = EDITOR
        .find("fn set_preview_pane_visible")
        .expect("preview pane");
    let preview_body = &EDITOR[preview_vis
        ..EDITOR
            .find("fn set_editor_pane_visible")
            .expect("editor pane")];
    assert!(preview_body.contains("md_scroll.set_visible"));
    assert!(preview_body.contains("md_preview_host.set_visible"));
    let restack = EDITOR.find("fn restack_covering_split").expect("restack");
    let restack_body = &EDITOR[restack
        ..EDITOR[restack..]
            .find("fn sync_md_view_buttons")
            .unwrap_or(800)
            + restack];
    assert!(
        restack_body.contains("md_preview_host"),
        "restack moves the preview hold, not the inner scroll"
    );
    assert!(!restack_body.contains("md_nav.md_scroll"));
    assert!(cover_body.contains("restack_covering_split(true)"));
    assert!(cover_body.contains("covering_editor_front.set(true)"));
    assert!(!cover_body.contains("md_view.set"));
    assert!(set_body.contains("sync_md_split_pane_rule"));
    assert!(cover_body.contains("sync_md_split_pane_rule"));
    let rule = EDITOR
        .find("fn sync_md_split_pane_rule")
        .expect("sync_md_split_pane_rule");
    let rule_body = &EDITOR[rule..EDITOR.find("fn set_covering_split_view").expect("cover fn")];
    assert!(rule_body.contains("add_css_class(\"pane-rule-start\")"));
    assert!(rule_body.contains("remove_css_class(\"pane-rule-start\")"));
    assert!(rule_body.contains("md_scroll.is_visible()"));
    assert!(rule_body.contains("file_scroll.is_visible()"));
    let progress = EDITOR
        .find("pub(crate) fn set_tools_progress")
        .expect("progress");
    let progress_body = &EDITOR[progress
        ..EDITOR
            .find("pub(crate) fn on_tools_overlay")
            .expect("overlay")];
    assert!(progress_body.contains("follow_tuck"));
    assert!(progress_body.contains("tools_overlay.get()"));
    assert!(progress_body.contains("covering_editor_front"));
}

#[test]
fn t61_covering_close_restores_the_remembered_mode() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let cover = EDITOR
        .find("fn set_covering_split_view")
        .expect("covering view");
    let cover_body = &EDITOR[cover..EDITOR.find("fn restack_covering_split").expect("restack")];
    assert!(!cover_body.contains("md_view.set"));
    let progress = EDITOR
        .find("pub(crate) fn set_tools_progress")
        .expect("progress");
    let progress_body = &EDITOR[progress
        ..EDITOR
            .find("pub(crate) fn on_tools_overlay")
            .expect("overlay")];
    assert!(progress_body.contains("md_view_for_markdown"));
    assert!(progress_body.contains("md_view.set(mode)"));
    assert!(progress_body.contains("md_split_stack_full"));
    assert!(!progress_body.contains("restack_covering_split(false)"));
    assert!(!progress_body.contains("restore_scroll_after_uncover"));
    assert!(!cover_body.contains("restore_scroll_sync"));
    assert!(!progress_body.contains("md_scroll.set_visible(false)"));
    assert!(!progress_body.contains("file_scroll.set_visible(false)"));
    assert!(progress_body.contains("tools_overlay.get()"));
    assert!(progress_body.contains("covering_editor_front.get()"));
}

#[test]
fn t58_covering_split_selects_viewer_before_disable() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let overlay = EDITOR
        .find("pub(crate) fn on_tools_overlay")
        .expect("overlay");
    let body = &EDITOR[overlay..EDITOR.find("fn find_bar_revealed").expect("find")];
    let cover = body.find("covering_split.set(true)").expect("cover");
    let sync = body.find("sync_md_view_buttons").expect("sync chrome");
    let sensitive = body
        .find("set_sensitive(!open && !self.covering_split.get())")
        .expect("sensitive");
    assert!(
        cover < sync && sync < sensitive,
        "select Viewer while Split is still sensitive: {body}"
    );
    assert!(!body.contains("set_md_view(MdViewMode::Preview)"));
    assert!(!body.contains("MdViewMode::Editor"));
    let sync_at = EDITOR.find("fn sync_md_view_buttons").expect("sync fn");
    let sync_body = &EDITOR[sync_at
        ..EDITOR
            .find("pub(crate) fn set_tools_progress")
            .expect("progress")];
    assert!(sync_body.contains("covering_split.get()"));
    assert!(!sync_body.contains("tools_overlay.get() && self.covering_split.get()"));
    assert!(sync_body.contains("MdViewMode::Preview"));
    assert!(sync_body.contains("MdViewMode::Split"));
    assert!(sync_body.contains("tools_overlay.get()"));
}

#[test]
fn t60_covering_split_header_uses_preview_slide_inset() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(EDITOR.contains("PreviewSlideLayout::inset()"));
    assert!(EDITOR.contains("wrap_preview_idle(&chrome, &chrome_slide)"));
    assert!(EDITOR.contains("chrome_slide.set_progress"));
    let progress = EDITOR
        .find("pub(crate) fn set_tools_progress")
        .expect("progress");
    let body = &EDITOR[progress
        ..EDITOR
            .find("pub(crate) fn on_tools_overlay")
            .expect("overlay")];
    assert!(body.contains("covering_split.get()"));
    assert!(body.contains("chrome_slide.set_progress"));
    assert!(!body.contains("set_margin_end"));
    assert!(!EDITOR.contains("fn tools_chrome_host_width"));
    assert!(!EDITOR.contains("fn sync_chrome_tools_inset"));
    let overlay = EDITOR
        .find("pub(crate) fn on_tools_overlay")
        .expect("overlay");
    let overlay_body = &EDITOR[overlay..EDITOR.find("fn find_bar_revealed").expect("find")];
    assert!(overlay_body.contains("set_sensitive(!open && !self.covering_split.get())"));
    assert!(!overlay_body.contains("set_visible"));
    assert!(WINDOW.contains("PreviewSlideLayout::inset()"));
    assert!(WINDOW.contains("wrap_preview_idle(&editor.stack"));
}

#[test]
fn t57_split_tools_insets_header_chrome() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let progress = EDITOR
        .find("pub(crate) fn set_tools_progress")
        .expect("progress");
    let body = &EDITOR[progress
        ..EDITOR
            .find("pub(crate) fn on_tools_overlay")
            .expect("overlay")];
    assert!(body.contains("covering_split.get()"));
    assert!(body.contains("chrome_slide.set_progress"));
    assert!(EDITOR.contains("FILE_CHROME_END_PAD"));
    assert!(EDITOR.contains("FILE_CHROME_TOP_PAD"));
    assert!(EDITOR.contains("FILE_CHROME_BOTTOM_PAD"));
    assert!(EDITOR.contains("wrap_preview_idle(&chrome, &chrome_slide)"));
}

#[test]
fn t62_preview_pane_fills_view_paper() {
    const CSS: &str = include_str!("../../data/theme-selector.css");
    let rule = css_rule(CSS, ".md-work-page,");
    assert!(rule.contains("background-color: @view_bg_color"));
    assert!(rule.contains(".md-split-preview"));
    assert!(rule.contains(".md-split-preview > viewport"));
    assert!(
        !rule.lines().any(|line| line.trim().starts_with("color:")),
        "do not set color on the Viewer pane: {rule}"
    );
    assert!(!rule.contains('#'), "named GTK colors only: {rule}");
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    assert!(EDITOR.contains("md-split-preview"));
}

#[test]
fn t63_md_mode_compact_slider_fans_out_on_hover() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    const CSS: &str = include_str!("../../data/theme-selector.css");
    assert!(EDITOR.contains("md-mode"));
    assert!(EDITOR.contains("md-mode-expanded"));
    assert!(EDITOR.contains("EventControllerMotion"));
    assert!(EDITOR.contains("connect_enter"));
    assert!(EDITOR.contains("connect_leave"));
    assert!(EDITOR.contains("view-reveal-symbolic"));
    assert!(EDITOR.contains("view-dual-symbolic"));
    assert!(EDITOR.contains("document-edit-symbolic"));
    let rule = css_rule(CSS, ".md-mode {");
    assert!(rule.contains("border-radius: 999px"));
    assert!(!rule.contains('#'), "named GTK colors only: {rule}");
    let compact = css_rule(
        CSS,
        ".md-mode:not(:hover):not(.md-mode-expanded) button.flat:not(:checked) {",
    );
    assert!(compact.contains("min-width: 10px"));
    let fan = css_rule(CSS, ".md-mode.md-mode-expanded button.flat:not(:checked)");
    assert!(fan.contains("min-width: 34px"));
    let img = css_rule(
        CSS,
        ".md-mode:not(:hover):not(.md-mode-expanded) button.flat:not(:checked) > image {",
    );
    assert!(img.contains("opacity: 0"));
    assert!(EDITOR.contains("md-mode-sizer"));
    assert!(EDITOR.contains("connect_get_child_position"));
    assert!(EDITOR.contains("set_clip_overlay"));
    assert!(EDITOR.contains("Overflow::Visible"));
    let sizer = css_rule(CSS, ".md-mode-sizer {");
    assert!(sizer.contains("min-width: 54px"));
    assert!(sizer.contains("min-height: 38px"));
    assert!(sizer.contains("transition: min-width 160ms ease"));
    let grown = css_rule(CSS, ".md-mode-sizer.md-mode-expanded {");
    assert!(grown.contains("min-width: 102px"));
    let enter = EDITOR.find("md_mode_motion.connect_enter").expect("enter");
    let enter_body = &EDITOR[enter..EDITOR.find("md_mode_motion.connect_leave").expect("leave")];
    assert!(enter_body.contains("md_mode_sizer.add_css_class(\"md-mode-expanded\")"));
}

#[test]
fn t64_md_mode_fan_out_centers_on_sizer_overlay() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    assert!(EDITOR.contains("md-mode-sizer"));
    assert!(EDITOR.contains("connect_get_child_position"));
    assert!(EDITOR.contains("set_clip_overlay"));
    assert!(EDITOR.contains("Overflow::Visible"));
    assert!(EDITOR.contains("slot.x() + slot.width() - w as f32"));
    assert!(!EDITOR.contains("slot.width() - w as f32) / 2.0"));
    const CSS: &str = include_str!("../../data/theme-selector.css");
    let sizer = css_rule(CSS, ".md-mode-sizer {");
    assert!(sizer.contains("min-width: 54px"));
    assert!(sizer.contains("min-height: 38px"));
    assert!(!sizer.contains('#'));
}

#[test]
fn t80_md_mode_fan_out_right_aligns_so_editor_stays_on_screen() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    assert!(EDITOR.contains("from_end"));
    assert!(EDITOR.contains("slot.x() + slot.width() - w as f32"));
    let pos = EDITOR.find("connect_get_child_position").expect("position");
    let body = &EDITOR[pos..EDITOR.find("md_mode_motion.connect_enter").expect("enter")];
    assert!(body.contains("has_css_class(\"md-mode\")"));
    assert!(body.contains("from_end"));
}

#[test]
fn t81_file_header_chrome_matches_index_button_size() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    const CSS: &str = include_str!("../../data/theme-selector.css");
    let index = css_rule(CSS, "button.flat.circular.md-index-toggle {");
    assert!(index.contains("min-width: 34px"));
    assert!(index.contains("min-height: 34px"));
    assert!(index.contains("padding: 0"));
    let index_sizer = css_rule(CSS, ".md-index-toggle-sizer {");
    assert!(index_sizer.contains("min-width: 38px"));
    assert!(index_sizer.contains("min-height: 38px"));
    let back = css_rule(CSS, "button.flat.file-nav-back {");
    assert!(back.contains("border-top-left-radius: 17px"));
    assert!(back.contains("border-bottom-left-radius: 17px"));
    assert!(!back.contains("circular"));
    let pair = css_rule(CSS, "button.flat.file-nav-back,");
    assert!(pair.contains("file-nav-forward"));
    assert!(pair.contains("min-width: 34px"));
    assert!(pair.contains("min-height: 34px"));
    assert!(pair.contains("border-radius: 0"));
    assert!(CSS.contains("button.flat.file-nav-forward {\n  border-top-right-radius: 17px;"));
    assert!(CSS.contains("border-bottom-right-radius: 17px;"));
    let back_sizer = css_rule(CSS, ".file-nav-back-sizer,");
    assert!(back_sizer.contains("min-width: 34px"));
    assert!(back_sizer.contains("min-height: 34px"));
    let inactive = css_rule(CSS, "button.flat.circular.file-undo:disabled,");
    assert!(inactive.contains("file-nav-back:disabled"));
    assert!(inactive.contains("file-nav-forward:disabled"));
    assert!(inactive.contains("color: alpha(@theme_fg_color, 0.72)"));
    assert!(!inactive.contains("0.35"));
    assert!(!inactive.contains('#'));
    let action_btn = css_rule(CSS, "button.flat.circular.file-action-save {");
    assert!(!action_btn.contains("file-action-discard"));
    assert!(action_btn.contains("min-width: 34px"));
    assert!(action_btn.contains("min-height: 34px"));
    assert!(action_btn.contains("padding: 0"));
    assert!(action_btn.contains("background-color: alpha(@theme_fg_color, 0.08)"));
    let action_sizer = css_rule(CSS, ".file-actions-sizer {");
    assert!(action_sizer.contains("min-width: 38px"));
    assert!(action_sizer.contains("min-height: 38px"));
    let mode = css_rule(CSS, ".md-mode {");
    assert!(mode.contains("padding: 0"));
    let mode_btn = css_rule(CSS, ".md-mode button.flat {");
    assert!(mode_btn.contains("min-width: 34px"));
    assert!(mode_btn.contains("min-height: 34px"));
    assert!(mode_btn.contains("padding: 0"));
    let mode_sizer = css_rule(CSS, ".md-mode-sizer {");
    assert!(mode_sizer.contains("min-width: 54px"));
    assert!(mode_sizer.contains("min-height: 38px"));
    let save_btn = EDITOR
        .find("fn header_icon_button")
        .expect("header_icon_button");
    let save_body = &EDITOR[save_btn..EDITOR.find("fn header_versions_button").expect("versions")];
    assert!(save_body.contains("set_pixel_size(16)"));
    let index_btn = EDITOR
        .find("fn header_index_toggle")
        .expect("header_index_toggle");
    let index_body = &EDITOR[index_btn..EDITOR.find("fn header_mode_toggle").expect("mode")];
    assert!(index_body.contains("set_pixel_size(16)"));
    let mode_fn = EDITOR
        .find("fn header_mode_toggle")
        .expect("header_mode_toggle");
    let mode_body = &EDITOR[mode_fn..EDITOR.find("enum FindDir").expect("FindDir")];
    assert!(mode_body.contains("set_pixel_size(16)"));
    assert!(mode_body.contains("\"circular\""));
}

#[test]
fn t65_save_and_discard_are_standard_buttons_left_of_the_path() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    const CSS: &str = include_str!("../../data/theme-selector.css");
    assert!(EDITOR.contains("\"document-save-symbolic\""));
    assert!(!EDITOR.contains("\"edit-clear-all-symbolic\""));
    assert!(EDITOR.contains("file-action-save"));
    assert!(!EDITOR.contains("file-action-discard"));
    assert!(EDITOR.contains("header_bar.prepend(&file_actions_sizer)"));
    assert!(EDITOR.contains("file_actions.append(&save)"));
    assert!(!EDITOR.contains("file_actions.append(&discard)"));
    assert!(EDITOR.contains("fn sync_file_actions"));
    assert!(EDITOR.contains("file_actions_shown"));
    assert!(!EDITOR.contains("fn sync_file_actions_fanout"));
    assert!(!EDITOR.contains("file-actions-expanded"));
    assert!(!EDITOR.contains("file-actions-dirty"));
    assert!(!EDITOR.contains("StateFlags::PRELIGHT"));
    assert!(!EDITOR.contains("discard.set_width_request"));
    assert!(!EDITOR.contains("file_actions.set_overflow"));
    let save = css_rule(CSS, "button.flat.circular.file-action-save {");
    assert!(save.contains("min-width: 34px"));
    assert!(save.contains("min-height: 34px"));
    assert!(save.contains("padding: 0"));
    assert!(save.contains("background-color: alpha(@theme_fg_color, 0.08)"));
    assert!(save.contains("transition: background-color 160ms ease"));
    assert!(!save.contains("min-width 160ms"));
    assert!(!save.contains("file-action-discard"));
    let sizer = css_rule(CSS, ".file-actions-sizer {");
    assert!(sizer.contains("min-width: 38px"));
    assert!(sizer.contains("min-height: 38px"));
    assert!(!sizer.contains("transition"));
    assert!(!sizer.contains("margin-end"));
    assert!(EDITOR.contains("const FILE_ACTIONS_PATH_PAD: i32 = 24"));
    assert!(EDITOR.contains("file_actions_sizer.set_margin_end(FILE_ACTIONS_PATH_PAD)"));
    assert!(!CSS.contains("file-actions-expanded"));
    assert!(!CSS.contains("file-actions-dirty"));
    assert!(!CSS.contains(":has("));
    assert!(!save.contains('#'));
}

#[test]
fn t66_header_save_stays_hidden_while_typing() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let policy = EDITOR.find("fn file_actions_shown").expect("shown");
    let policy_body = &EDITOR[policy..EDITOR.find("fn file_versions_sensitive").expect("versions")];
    assert!(policy_body.contains("false"));
    assert!(!policy_body.contains("editable && dirty"));
    let sync = EDITOR.find("fn sync_file_actions").expect("sync");
    let body = &EDITOR[sync..EDITOR.find("fn set_md_mode_chrome").expect("mode")];
    assert!(body.contains("file_actions_shown(self.view.is_editable(), self.is_dirty())"));
    assert!(body.contains("self.save.set_visible(show)"));
    assert!(!body.contains("self.discard.set_visible(show)"));
    assert!(body.contains("self.file_actions.set_visible(show)"));
    assert!(body.contains("self.file_actions_sizer.set_visible(show)"));
    assert!(body.contains("add_css_class(\"accent\")"));
    assert!(body.contains("remove_css_class(\"accent\")"));
    let dirty = EDITOR.find("fn sync_dirty").expect("dirty");
    let dirty_body = &EDITOR[dirty..sync];
    assert!(dirty_body.contains("self.sync_file_actions()"));
    assert!(EDITOR.contains("pane.sync_dirty_while_typing()"));
    assert!(EDITOR.contains("self.sync_dirty()"));
}

#[test]
fn t67_discard_uses_error_color_and_clear_icon() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    const CSS: &str = include_str!("../../data/theme-selector.css");
    assert!(!EDITOR.contains("\"edit-clear-all-symbolic\""));
    assert!(!EDITOR.contains("file-action-discard"));
    assert!(!EDITOR.contains("fn discard_edits"));
    assert!(!CSS.contains("file-action-discard"));
    assert!(!CSS.contains(".file-actions {"));
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("edit-clear-all-symbolic"));
    assert!(WINDOW.contains("Discard unstaged changes?"));
}

#[test]
fn t68_save_uses_accent_and_discard_uses_destructive() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    const CSS: &str = include_str!("../../data/theme-selector.css");
    assert!(EDITOR.contains("file-action-save"));
    assert!(EDITOR.contains("add_css_class(\"accent\")"));
    assert!(EDITOR.contains("remove_css_class(\"accent\")"));
    assert!(!EDITOR.contains("file-action-discard"));
    let save = css_rule(CSS, "button.flat.circular.file-action-save:hover,");
    assert!(save.contains("color: @accent_color"));
    assert!(!save.contains('#'));
    assert!(!CSS.contains("file-action-discard"));
}

#[test]
fn t69_versions_sits_at_the_far_right_outside_view_modes() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    const CSS: &str = include_str!("../../data/theme-selector.css");
    let header = EDITOR
        .find("header_bar.append(&path_slot)")
        .expect("header");
    let built = &EDITOR[header..EDITOR.find("let header_row").expect("row")];
    let versions_at = built
        .find("header_bar.append(&versions_sizer)")
        .expect("versions");
    let mode_at = built
        .find("header_bar.append(&md_mode_sizer)")
        .expect("mode");
    assert!(
        mode_at < versions_at,
        "Versions is after Viewer/Split/Editor, at the far right"
    );
    let last_append = built.rfind("header_bar.append(").expect("last append");
    assert!(
        built[last_append..].contains("versions_sizer"),
        "Versions is the last header slot"
    );
    assert!(!built.contains("md_mode.append(&versions)"));
    assert!(built.contains("header_bar.prepend(&file_actions_sizer)"));
    assert!(!built.contains("prepend(&versions_sizer)"));
    assert!(!built.contains("set_margin_start"));
    let versions_sizer = css_rule(CSS, ".file-versions-sizer {");
    assert!(versions_sizer.contains("margin-left: 6px"));
    let mode_gap = css_rule(CSS, ".md-mode-sizer {");
    assert!(mode_gap.contains("margin-left: 6px"));
    let pos = EDITOR.find("connect_get_child_position").expect("position");
    let pos_body = &EDITOR[pos..EDITOR.find("md_mode_motion.connect_enter").expect("enter")];
    assert!(pos_body.contains("has_css_class(\"file-versions\")"));
    assert!(pos_body.contains("versions_sizer.compute_bounds"));
    assert!(EDITOR.contains("wrap_preview_idle(&chrome, &chrome_slide)"));
    assert!(EDITOR.contains("chrome_slide.set_progress"));
    let progress = EDITOR
        .find("pub(crate) fn set_tools_progress")
        .expect("progress");
    let tools = &EDITOR[progress
        ..EDITOR
            .find("pub(crate) fn on_tools_overlay")
            .expect("overlay")];
    assert!(tools.contains("covering_split.get()"));
    assert!(tools.contains("chrome_slide.set_progress"));
    let hide = EDITOR.find("fn set_md_mode_chrome").expect("chrome");
    let hide_body = &EDITOR[hide..EDITOR.find("pub(crate) fn show_none").expect("none")];
    assert!(hide_body.contains("md_mode_sizer.remove_css_class(\"md-mode-expanded\")"));
    assert!(hide_body.contains("sync_tools_column"));
    let none = EDITOR.find("pub(crate) fn show_none").expect("none");
    let none_body = &EDITOR[none..EDITOR.find("pub(crate) fn show_binary").expect("binary")];
    assert!(none_body.contains("sync_tools_column"));
    assert!(crate::window::WINDOW_ORACLE.contains("bind_tools_column"));
    let grown = css_rule(CSS, ".md-mode-sizer.md-mode-expanded {");
    assert!(grown.contains("min-width: 102px"));
    assert!(!grown.contains('#'));
}

#[test]
fn t79_file_chrome_matches_repo_tab_bar_pad() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(EDITOR.contains("const FILE_CHROME_TOP_PAD: i32 = 2"));
    assert!(EDITOR.contains("const FILE_CHROME_BOTTOM_PAD: i32 = 4"));
    assert!(EDITOR.contains("header_row.set_margin_top(FILE_CHROME_TOP_PAD)"));
    assert!(EDITOR.contains("header_row.set_margin_bottom(FILE_CHROME_BOTTOM_PAD)"));
    assert!(WINDOW.contains(".repo-tab-bar {"));
    assert!(WINDOW.contains("padding: 2px 8px 4px 8px;"));
}

#[test]
fn t76_buffer_changed_calls_sync_dirty() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let start = EDITOR.find("let pane = Self").expect("pane");
    let body = &EDITOR[start
        ..EDITOR
            .find("pane.viewer_btn.connect_toggled")
            .expect("toggled")];
    assert!(body.contains("pane.buf.connect_changed"));
    assert!(body.contains("pane.sync_dirty_while_typing()"));
    let before = &EDITOR[..start];
    assert!(
        !before.contains("buf.connect_changed"),
        "typing must not use a second changed handler that skips sync_dirty"
    );
}

#[test]
fn t15_ctrl_f_stays_editor_find() {
    const CHROME: &str = include_str!("../app/chrome.rs");
    assert!(CHROME.contains("Find"));
    assert!(CHROME.contains("<Ctrl>f"));
    let tree_start = CHROME.find("title(\"Files\")").expect("tree group");
    let tree = &CHROME[tree_start..CHROME.find("title(\"History\")").unwrap_or(CHROME.len())];
    assert!(!tree.contains("Preview"));
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    assert!(!EDITOR.contains("add_shortcut") || !EDITOR.contains("Preview Find"));
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("markdown_page_showing"));
    assert!(WINDOW.contains("<Ctrl>f") || WINDOW.contains("open_find"));
}

#[test]
fn t16_security_markdown_preview_is_gtk_not_webkit() {
    const SEC: &str = include_str!("../../SECURITY.md");
    let start = SEC.find("**Untrusted content**").expect("untrusted");
    let cell = &SEC[start..start + 800];
    assert!(cell.to_ascii_lowercase().contains("gtk"));
    assert!(cell.to_ascii_lowercase().contains("markdown"));
    assert!(cell.to_ascii_lowercase().contains("webkit"));
    assert!(cell.contains("not WebKit") || cell.contains("not a web"));
}

#[test]
fn t17_fenced_preview_guesses_language_from_info() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let start = EDITOR.find("fn md_fence_view").expect("md_fence_view");
    let body = &EDITOR[start..EDITOR.find("fn md_table_widget").expect("table")];
    assert!(body.contains("md_source_language"));
    assert!(body.contains("highlight_syntax(true)"));
    assert!(body.contains("set_language"));
    let resolver = EDITOR
        .find("fn md_source_language")
        .expect("md_source_language");
    let chunk = &EDITOR[resolver
        ..EDITOR
            .find("fn md_bind_fence_group_paper")
            .unwrap_or(resolver + 1800)];
    assert!(chunk.contains("LanguageManager"));
    assert!(chunk.contains(".language(&key)") || chunk.contains("mgr.language"));
    assert!(chunk.contains("guess_language"));
    assert!(chunk.contains("md_fence_lang_matches"));
    assert!(
        !chunk.contains("snippet."),
        "fence info-strings are language ids, not dummy snippet.ext files"
    );
}

#[test]
fn t18_relative_image_jails_from_file_dir() {
    let tmp = tempfile::tempdir().expect("tmp");
    fs::create_dir_all(tmp.path().join("docs")).expect("docs");
    fs::write(tmp.path().join("docs/note.md"), "#\n").expect("md");
    fs::write(tmp.path().join("docs/pic.png"), b"png").expect("png");
    let abs =
        resolve_md_image(tmp.path(), Path::new("docs/note.md"), "./pic.png").expect("relative");
    assert!(abs.ends_with("pic.png"));
    assert!(abs.starts_with(tmp.path()));
    let also = resolve_md_image(tmp.path(), Path::new("docs/note.md"), "pic.png");
    assert!(also.is_some());
}

#[test]
fn t19_image_src_dotdot_absolute_git_http_omitted() {
    let tmp = tempfile::tempdir().expect("tmp");
    fs::create_dir_all(tmp.path().join("docs")).expect("docs");
    fs::create_dir_all(tmp.path().join(".git")).expect("git");
    fs::write(tmp.path().join("docs/note.md"), "#\n").expect("md");
    fs::write(tmp.path().join("root.png"), b"png").expect("root");
    fs::write(tmp.path().join(".git/x.png"), b"png").expect("gitpng");
    fs::write(tmp.path().join("docs/pic.png"), b"png").expect("pic");
    let in_tree =
        resolve_md_image(tmp.path(), Path::new("docs/note.md"), "../root.png").expect("in-tree ..");
    assert!(in_tree.ends_with("root.png"));
    let rooted =
        resolve_md_image(tmp.path(), Path::new("docs/note.md"), "/root.png").expect("worktree /");
    assert!(rooted.ends_with("root.png"));
    assert!(resolve_md_image(tmp.path(), Path::new("docs/note.md"), "/tmp/x.png").is_none());
    assert!(resolve_md_image(tmp.path(), Path::new("docs/note.md"), ".git/x.png").is_none());
    assert!(resolve_md_image(tmp.path(), Path::new("docs/note.md"), "http://ex/a.png").is_none());
    assert!(resolve_md_image(tmp.path(), Path::new("docs/note.md"), "https://ex/a.png").is_none());
    assert!(resolve_md_image(tmp.path(), Path::new("docs/note.md"), "../../escape.png").is_none());
}

#[test]
fn image_outside_the_repo_is_refused() {
    let tmp = tempfile::tempdir().expect("tmp");
    let repo = tmp.path().join("repo");
    fs::create_dir(&repo).expect("repo");
    fs::write(repo.join("note.md"), b"#\n").expect("note");
    let outside = tmp.path().join("outside.png");
    fs::write(&outside, b"png").expect("outside");
    assert!(resolve_md_image(&repo, Path::new("note.md"), "../outside.png").is_none());
    assert!(crate::preview::safety::jail_preview_src(&repo, "../outside.png").is_err());
    let abs = outside.to_str().expect("utf8 path");
    assert!(resolve_md_image(&repo, Path::new("note.md"), abs).is_none());
    assert!(crate::preview::safety::jail_preview_src(&repo, abs).is_err());
}

#[test]
fn remote_image_address_is_not_a_local_file() {
    let mut src = String::from("https");
    src.push_str("://");
    src.push_str("md.invalid/a.png");
    assert!(remote_md_image(&src));
    assert!(!remote_md_image("pic.png"));
    assert!(resolve_md_image(Path::new("repo"), Path::new("note.md"), &src).is_none());
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let start = EDITOR.find("fn md_inlines_widget").expect("inlines");
    let body = &EDITOR[start..EDITOR.find("struct MdCodeColors").expect("colors")];
    assert!(body.contains("resolve_md_image"));
    assert!(body.contains("md_image_picture"));
    assert!(body.contains("Picture"));
    assert!(!body.contains("Picture::for_filename"));
}

#[test]
fn md_image_height_request_is_unset() {
    assert_eq!(crate::editor::md_image_height_request(0), -1);
    assert_eq!(crate::editor::md_image_height_request(1), -1);
    assert_eq!(crate::editor::md_image_height_request(480), -1);
    assert_eq!(crate::editor::md_image_height_request(4096), -1);
    assert_eq!(crate::editor::md_image_height_request(-1), -1);
}

#[test]
fn t9_markdown_image_paints_from_jailed_bytes() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let start = EDITOR.find("fn md_image_picture").expect("picture");
    let body = &EDITOR[start..EDITOR.find("struct MdCodeColors").expect("colors")];
    assert!(body.contains("resolve_md_image"));
    assert!(body.contains("jail_preview_src"));
    assert!(body.contains("IMAGE_BYTES_MAX"));
    assert!(body.contains("texture_from_media_bytes"));
    assert!(body.contains("PreviewKind::Raster"));
    assert!(body.contains("PreviewKind::Svg"));
    assert!(!body.contains("Texture::from_bytes"));
    assert!(body.contains("for_paintable"));
    assert!(body.contains("media::svg_risk_denied"));
    assert!(body.contains("ContentFit::ScaleDown"));
    assert!(body.contains("set_hexpand(true)"));
    assert!(body.contains("set_can_shrink(true)"));
    assert!(body.contains("md_image_height_request"));
    assert!(body.contains("repo-md-img"));
    assert!(
        body.contains("md_image_height_request(texture.intrinsic_height())"),
        "height policy must go through md_image_height_request: {body}"
    );
    assert!(
        !body.contains("set_height_request(texture.intrinsic_height())"),
        "must not pin Picture min-height to native pixels: {body}"
    );
    assert!(!body.contains("for_filename"));
    assert!(!EDITOR.contains("Picture::for_filename"));
}

#[test]
fn t9_markdown_image_css_hugs_block_gap() {
    const CSS: &str = include_str!("../../data/theme-selector.css");
    let img = css_rule(CSS, ".repo-md-img {");
    assert!(img.contains("padding: 0"), "no extra image pad: {img}");
    assert!(
        img.contains("margin: 0"),
        "block gap stays on .repo-md > *: {img}"
    );
    assert!(
        !img.contains("padding-top") && !img.contains("padding-bottom"),
        "no extra vertical chrome: {img}"
    );
    assert!(
        !img.contains("margin-top") && !img.contains("margin-bottom"),
        "do not double the 0.9em prose gap: {img}"
    );
    let blocks = css_rule(CSS, ".repo-md > * {");
    assert!(blocks.contains("margin-top: 0.9em"));
}

#[test]
fn t10_buffer_changed_rebuilds_preview_when_visible() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let start = EDITOR.find("let pane = Self").expect("pane");
    let changed = &EDITOR[start
        ..EDITOR
            .find("pane.viewer_btn.connect_toggled")
            .expect("toggled")];
    assert!(changed.contains("pane.buf.connect_changed"));
    assert!(changed.contains("pane.schedule_markdown_preview_rebuild()"));
    let sched = EDITOR
        .find("fn schedule_markdown_preview_rebuild")
        .expect("schedule");
    let sched_body = &EDITOR[sched..EDITOR.find("fn rebuild_markdown_preview").expect("rebuild")];
    assert!(sched_body.contains("preview_visible()"));
    assert!(sched_body.contains("rebuild_markdown_preview"));
    assert!(sched_body.contains("SCROLL_FRAME"));
    let show = EDITOR.find("pub(crate) fn show_file").expect("show_file");
    let show_body = &EDITOR[show..EDITOR
        .find("fn schedule_markdown_preview_rebuild")
        .expect("sched")];
    assert!(show_body.contains("set_md_view(MdViewMode::Split)"));
    assert!(show_body.contains("md_view_for_markdown"));
    assert!(show_body.contains("preview_visible()"));
    assert!(show_body.contains("rebuild_markdown_preview()"));
}

#[test]
fn t11_fence_line_height_one_no_extra_pixels() {
    const CSS: &str = include_str!("../../data/theme-selector.css");
    let view = css_rule(CSS, ".repo-md-code-view {");
    assert!(
        view.contains("line-height: 1;"),
        "fence line-height must be 1: {view}"
    );
    assert!(!view.contains("line-height: 1.25"));
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let fence = EDITOR.find("fn md_fence_view").expect("fence");
    let fence_body = &EDITOR[fence..EDITOR.find("fn md_fence_header").expect("header")];
    assert!(fence_body.contains("set_pixels_above_lines(0)"));
    assert!(fence_body.contains("set_pixels_below_lines(0)"));
    assert!(fence_body.contains("set_pixels_inside_wrap(0)"));
    let height = EDITOR
        .find("fn md_fence_min_content_height")
        .expect("min height");
    let height_body = &EDITOR[height..EDITOR.find("fn md_fence_sync_height").expect("sync")];
    assert!(
        !height_body.contains("pixels_above_lines"),
        "fence min height must not add pixels-above: {height_body}"
    );
    assert!(!height_body.contains("pixels_below_lines"));
}

#[test]
fn t12_html_img_omitted_no_webkit() {
    let html = parse_markdown("<img src=\"pic.png\" alt=\"x\">\n");
    assert!(
        !format!("{html:?}").contains("Image"),
        "HTML img must not become a markdown image: {html:?}"
    );
    assert!(
        !format!("{html:?}").contains("pic.png"),
        "HTML img src must stay omitted: {html:?}"
    );
    let mixed = parse_markdown("a <img src=\"https://ex/a.png\"> b\n");
    assert!(!format!("{mixed:?}").contains("Image"));
    assert!(!format!("{mixed:?}").contains("https://ex/a.png"));
    let remote = parse_markdown("![x](https://ex/a.png)\n");
    match &remote[0] {
        MdBlock::Paragraph(children) => {
            assert!(children.iter().any(|n| matches!(
                n,
                MdInline::Image { src, .. } if src == "https://ex/a.png"
            )));
        }
        other => panic!("paragraph: {other:?}"),
    }
    assert!(
        resolve_md_image(Path::new("/tmp"), Path::new("note.md"), "https://ex/a.png").is_none()
    );
    const SPLIT: &str = include_str!("../worktree/md_split.rs");
    const CARGO: &str = include_str!("../../Cargo.toml");
    assert!(
        SPLIT.contains("not WebKit"),
        "markdown Preview layout stays GTK, not a web engine"
    );
    assert!(!CARGO.to_ascii_lowercase().contains("webkit"));
    assert!(!include_str!("../markdown/syntax.rs")
        .split("#[cfg(test)]")
        .next()
        .expect("prod")
        .to_ascii_lowercase()
        .contains("webkit"));
}

#[test]
fn t20_repo_md_css_no_hardcoded_rgb() {
    const CSS: &str = include_str!("../../data/theme-selector.css");
    let start = CSS.find(".repo-md {").expect(".repo-md");
    let chunk = &CSS[start..];
    assert!(chunk.contains(".repo-md-quote"));
    assert!(chunk.contains(".repo-md-code"));
    assert!(
        !chunk.contains('#'),
        "repo-md CSS must not hardcode RGB: {chunk}"
    );
}

#[test]
fn t9_heading_classes_are_repo_md() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let arm_at = EDITOR.find("fn md_block_widget").expect("heading widget");
    let arm = &EDITOR[arm_at..arm_at + 500];
    assert!(arm.contains("MdBlock::Heading"));
    assert!(arm.contains("md_heading_class"));
    assert!(!arm.contains("title-1"));
    assert!(!arm.contains("title-2"));
    assert!(!arm.contains("title-3"));
    let start = EDITOR.find("fn md_heading_class").expect("heading class");
    let body = &EDITOR[start..start + 400];
    assert!(body.contains("repo-md-h1"));
    assert!(body.contains("repo-md-h2"));
    assert!(body.contains("repo-md-h3"));
    assert!(body.contains("repo-md-h4"));
    assert!(body.contains("repo-md-h5"));
    assert!(body.contains("repo-md-h6"));
}

#[test]
fn t10_heading_css_underlines() {
    const CSS: &str = include_str!("../../data/theme-selector.css");
    let start = CSS.find(".repo-md-h1 {").expect("h1");
    let chunk = &CSS[start..];
    assert!(chunk.contains(".repo-md-h2 {"));
    assert!(chunk.contains(".repo-md-h3 {"));
    let h1 = css_rule(chunk, ".repo-md-h1 {");
    let h2 = css_rule(chunk, ".repo-md-h2 {");
    let h3 = css_rule(chunk, ".repo-md-h3 {");
    let h4 = css_rule(chunk, ".repo-md-h4 {");
    let h5 = css_rule(chunk, ".repo-md-h5 {");
    let h6 = css_rule(chunk, ".repo-md-h6 {");
    assert!(h1.contains("border-bottom"));
    assert!(h2.contains("border-bottom"));
    assert!(h3.contains("border-bottom"));
    assert!(!h4.contains("border-bottom"));
    assert!(!h5.contains("border-bottom"));
    assert!(!h6.contains("border-bottom"));
    assert!(h1.contains("@borders"));
    assert!(h2.contains("@borders"));
    assert!(h3.contains("alpha(@theme_fg_color"));
    assert!(h1.contains("padding-bottom: 0.35em"));
    assert!(h2.contains("padding-bottom: 0.35em"));
    assert!(h3.contains("padding-bottom: 0.28em"));
    assert!(
        h1.contains("font-size: 2em"),
        "h1 font-size is catalog 2em: {h1}"
    );
    assert!(
        h2.contains("font-size: 1.5em"),
        "h2 font-size is catalog 1.5em: {h2}"
    );
    assert!(
        h3.contains("font-size: 1.25em"),
        "h3 font-size is catalog 1.25em: {h3}"
    );
    assert!(h4.contains("font-size: 1em"));
    assert!(
        h5.contains("font-size: 0.875em"),
        "h5 font-size is catalog 0.875em: {h5}"
    );
    assert!(
        h6.contains("font-size: 0.85em"),
        "h6 font-size is catalog 0.85em: {h6}"
    );
    let heads = css_rule(CSS, ".repo-md .repo-md-h1,");
    assert!(
        heads.contains("margin-top: 1.35em"),
        "heading top gap is 1.35em: {heads}"
    );
    assert!(
        heads.contains("margin-bottom: 0.45em"),
        "heading bottom gap is 0.45em: {heads}"
    );
    assert!(heads.contains("line-height: 1.3"));
    assert!(heads.contains("font-weight: 600"));
    let first = css_rule(CSS, ".repo-md > .repo-md-h1:first-child,");
    assert!(
        first.contains("margin-top: 0"),
        "first heading has no top margin: {first}"
    );
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let box_at = EDITOR.find("let md_box = gtk::Box::new").expect("md_box");
    let box_line = &EDITOR[box_at..box_at + 80];
    assert!(
        box_line.contains("Vertical, 0"),
        "heading em margins must not stack on Box spacing: {box_line}"
    );
}

#[test]
fn t11_inline_code_is_in_flow_markup() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let start = EDITOR.find("fn md_inlines_widget").expect("inlines");
    let body = &EDITOR[start..EDITOR.find("fn md_code_colors").expect("colors")];
    assert!(body.contains("md_flow_label"));
    assert!(!body.contains("MdInline::Code(_)"));
    assert!(!EDITOR.contains("fn md_code_chip("));
    assert!(!EDITOR.contains("fn md_inline_row"));
    let markup = EDITOR.find("fn pango_inline_code").expect("pango code");
    let arm = &EDITOR[markup..EDITOR.find("fn inline_markup").expect("markup") + 400];
    assert!(
        arm.contains("font_family=\\\"Monospace\\\"") || arm.contains("font_family=\"Monospace\"")
    );
    assert!(EDITOR.contains("MdInline::Code"));
}

#[test]
fn t12_inline_code_uses_theme_lookup_not_hbox() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let start = EDITOR.find("fn md_code_chip_mix").expect("chip mix");
    let body = &EDITOR[start..EDITOR.find("fn mix_rgba").expect("mix")];
    assert!(body.contains("lookup_color"));
    assert!(body.contains("view_bg_color"));
    assert!(body.contains("theme_fg_color"));
    assert!(body.contains("0.07"));
    assert!(body.contains("#c64600"));
    assert!(body.contains("#ffa348"));
    assert!(body.contains("#1d1d20"));
    assert!(body.contains("md_paper_matches_scheme"));
    assert!(body.contains("def:preprocessor"));
    assert!(body.contains("def:statement"));
    assert!(body.contains("sourceview_scheme_id"));
    const CSS: &str = include_str!("../../data/theme-selector.css");
    let start = CSS.find(".repo-md {").expect(".repo-md");
    let chunk = &CSS[start..];
    assert!(!chunk.contains(".repo-md-code-inline"));
    assert!(
        !chunk.contains('#'),
        "repo-md CSS must not hardcode RGB: {chunk}"
    );
}

#[test]
fn t13_repo_md_css_named_colors_only() {
    const CSS: &str = include_str!("../../data/theme-selector.css");
    let start = CSS.find(".repo-md {").expect(".repo-md");
    let chunk = &CSS[start..];
    assert!(chunk.contains(".repo-md-h1"));
    assert!(chunk.contains(".repo-md-code"));
    for token in ["@theme_fg_color", "@borders", "alpha("] {
        assert!(chunk.contains(token), "missing {token}");
    }
    assert!(
        !chunk.contains('#'),
        "repo-md CSS must not hardcode RGB: {chunk}"
    );
    assert!(!chunk.contains("rgb("));
}

#[test]
fn t15_fence_wrap_mode_none() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let start = EDITOR.find("fn md_fence_view").expect("md_fence_view");
    let body = &EDITOR[start..start + 1800];
    assert!(body.contains("WrapMode::None"));
    assert!(!body.contains("WrapMode::Char"));
}

#[test]
fn t16_fence_radius_and_lang_label() {
    const CSS: &str = include_str!("../../data/theme-selector.css");
    let rule = css_rule(CSS, ".repo-md-code {");
    assert!(rule.contains("border-radius"));
    let fence = css_rule(CSS, ".repo-md-fence {");
    assert!(
        fence.contains("alpha(@theme_fg_color"),
        "language header band must keep the fence tint: {fence}"
    );
    let lang = css_rule(CSS, ".repo-md-code-lang {");
    assert!(
        lang.contains("padding: 4px 8px 0 8px"),
        "language header padding must stay: {lang}"
    );
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let start = EDITOR.find("fn md_fence_view").expect("md_fence_view");
    let body = &EDITOR[start..EDITOR.find("fn md_table_widget").expect("table")];
    assert!(body.contains("repo-md-code-lang"));
    assert!(body.contains("language"));
}

#[test]
fn t27_fence_header_group_border_matches_fill() {
    const CSS: &str = include_str!("../../data/theme-selector.css");
    let fence = css_rule(CSS, ".repo-md-fence {");
    let lang = css_rule(CSS, ".repo-md-code-lang {");
    assert!(
        fence.contains("background-color: alpha(@theme_fg_color, 0.06)"),
        "header group fill: {fence}"
    );
    assert!(
        fence.contains("border: 1px solid alpha(@theme_fg_color, 0.06)"),
        "header group border must match fill: {fence}"
    );
    assert!(
        !lang.contains("border:"),
        "language label is not the header group: {lang}"
    );
    assert!(
        !fence.contains('#'),
        "header group CSS must not hardcode RGB: {fence}"
    );
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let start = EDITOR.find("fn md_fence_view").expect("md_fence_view");
    let body = &EDITOR[start..EDITOR.find("fn md_table_widget").expect("table")];
    let fence_at = body.find("repo-md-fence").expect("fence class");
    let scroll_at = body.find("ScrolledWindow").expect("scroll");
    assert!(
        fence_at < scroll_at,
        "repo-md-fence must be the top-level host, not the code group"
    );
}

#[test]
fn t25_fence_group_fill_matches_code_paper() {
    const CSS: &str = include_str!("../../data/theme-selector.css");
    let code = css_rule(CSS, ".repo-md-code {");
    assert!(
        !code.contains("alpha(@theme_fg_color"),
        "code group must not use the header tint: {code}"
    );
    assert!(code.contains("@view_bg_color") || code.contains("background-color"));
    assert!(CSS.contains("textview.repo-md-code-view"));
    assert!(CSS.contains("textview.repo-md-code-view > text"));
    let start = CSS.find("textview.repo-md-code-view").expect("view css");
    let chunk = &CSS[start..];
    let block = &chunk[..chunk.find(".repo-md-table").unwrap_or(400)];
    assert!(block.contains("transparent"));
    assert!(
        !block.contains('#'),
        "fence view CSS must not hardcode RGB: {block}"
    );
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let start = EDITOR.find("fn md_fence_view").expect("md_fence_view");
    let body = &EDITOR[start..EDITOR.find("fn md_table_widget").expect("table")];
    assert!(body.contains("repo-md-code-view"));
    assert!(body.contains("md_bind_fence_group_paper"));
    assert!(body.contains("style(\"text\")"));
    assert!(body.contains("Overflow::Hidden"));
    let scroll_at = body.find("ScrolledWindow").expect("scroll");
    let code_at = body.find("\"repo-md-code\"").expect("code class");
    assert!(
        code_at < scroll_at,
        "paper/radius/pad sit on the SourceView, not the scroller: {body}"
    );
    assert!(body.contains("textview.repo-md-code"));
    assert!(body.contains("md_css_color_token"));
}

#[test]
fn t28_fence_header_copy_icon_and_copied_flash() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let start = EDITOR.find("fn md_fence_view").expect("md_fence_view");
    let body = &EDITOR[start..EDITOR.find("fn md_table_widget").expect("table")];
    assert!(body.contains("fn md_fence_header"));
    assert!(body.contains("fn md_fence_copy_button"));
    assert!(body.contains("edit-copy-symbolic"));
    assert!(body.contains("repo-md-copy"));
    assert!(body.contains("Copied"));
    assert!(body.contains("clipboard"));
    assert!(body.contains("set_text"));
    assert!(body.contains("1600"));
    assert!(body.contains("Crossfade"));
    assert!(body.contains("md_copy_fence_text"));
    assert!(
        !body.to_ascii_lowercase().contains("webkit"),
        "fence copy must stay GTK, not WebKit"
    );
    let header = &body[body.find("fn md_fence_header").expect("header")..];
    let copy_at = header.find("md_fence_copy_button").expect("copy in header");
    let rest = &body[body.find("fn md_fence_view").expect("view")..];
    assert!(rest.contains("md_fence_header"));
    assert!(copy_at < header.find("bar.upcast()").unwrap_or(header.len()));
    const CSS: &str = include_str!("../../data/theme-selector.css");
    let copy = css_rule(CSS, ".repo-md-copy {");
    assert!(
        copy.contains("alpha(@theme_fg_color, 0.55)"),
        "idle copy icon must match language-header ink: {copy}"
    );
    assert!(
        !copy.contains('#'),
        "copy CSS must not hardcode RGB: {copy}"
    );
    let hover = css_rule(CSS, ".repo-md-copy:hover {");
    assert!(hover.contains("alpha(@theme_fg_color, 0.08)"));
    assert!(hover.contains("@theme_fg_color"));
    let flash = css_rule(CSS, ".repo-md-copy.copied {");
    assert!(flash.contains("animation:"));
    assert!(CSS.contains("@keyframes repo-md-copied"));
    let label = css_rule(CSS, ".repo-md-copied-label {");
    assert!(label.contains("@success_color"));
    let lang = css_rule(CSS, ".repo-md-code-lang {");
    assert!(
        !lang.contains("edit-copy"),
        "copy icon belongs on the header bar, not the language label"
    );
}

#[test]
fn t29_fence_syntax_uses_sourceview_language_id() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let start = EDITOR.find("fn md_fence_view").expect("md_fence_view");
    let body = &EDITOR[start..EDITOR.find("fn md_table_widget").expect("table")];
    assert!(body.contains("highlight_syntax(true)"));
    assert!(body.contains("bind_sourceview_scheme"));
    assert!(body.contains("md_source_language"));
    assert!(EDITOR.contains("fn md_fence_lang_matches"));
    assert!(EDITOR.contains("fn md_fence_lang_alias"));
    assert!(EDITOR.contains("\"bash\""));
    assert!(
        !body.contains("snippet."),
        "do not guess fence language from snippet.{{info}}"
    );
    const CSS: &str = include_str!("../../data/theme-selector.css");
    let page = css_rule(CSS, ".repo-md {");
    assert!(
        !page.lines().any(|line| line.trim().starts_with("color:")),
        "page color inherits onto GtkSourceView and flattens token colors: {page}"
    );
    let labels = css_rule(CSS, ".repo-md label {");
    assert!(labels.contains("color: @theme_fg_color"));
    let text = css_rule(CSS, "textview.repo-md-code-view > text {");
    assert!(text.contains("background-color: transparent"));
    assert!(
        !text.lines().any(|line| line.trim().starts_with("color:")),
        "CSS color on the text node overrides SourceView tags: {text}"
    );
}

#[test]
fn t24_prose_line_height_not_code() {
    const CSS: &str = include_str!("../../data/theme-selector.css");
    let prose = css_rule(CSS, ".repo-md label {");
    assert!(prose.contains("line-height: 1.6"));
    let code = css_rule(CSS, ".repo-md-code {");
    assert!(
        !code.contains("line-height: 1.6"),
        "fenced code must not use prose leading: {code}"
    );
}

#[test]
fn t17_table_paints_gtk_grid() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    assert!(EDITOR.contains("MdBlock::Table"));
    assert!(EDITOR.contains("fn md_table_widget"));
    let start = EDITOR.find("fn md_table_widget").expect("table widget");
    let body = &EDITOR[start..start + 900];
    assert!(body.contains("gtk::Grid"));
    assert!(body.contains("repo-md-table"));
}

#[test]
fn t18_table_header_body_css_classes() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let start = EDITOR.find("fn md_table_cell").expect("table cell");
    let body = &EDITOR[start..start + 600];
    assert!(body.contains("repo-md-th"));
    assert!(body.contains("repo-md-td"));
    const CSS: &str = include_str!("../../data/theme-selector.css");
    assert!(CSS.contains(".repo-md-th"));
    assert!(CSS.contains(".repo-md-td"));
}

#[test]
fn t19_table_align_xalign() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let start = EDITOR.find("fn md_align_xalign").expect("xalign");
    let body = &EDITOR[start..start + 280];
    assert!(body.contains("0.0"));
    assert!(body.contains("0.5"));
    assert!(body.contains("1.0"));
    assert!(body.contains("MdAlign::Left"));
    assert!(body.contains("MdAlign::Center"));
    assert!(body.contains("MdAlign::Right"));
}

#[test]
fn t20_table_css_named_and_image_jail() {
    const CSS: &str = include_str!("../../data/theme-selector.css");
    let start = CSS.find(".repo-md-table {").expect("table css");
    let chunk = &CSS[start..];
    assert!(chunk.contains(".repo-md-th"));
    assert!(chunk.contains(".repo-md-td"));
    assert!(
        !chunk.contains('#'),
        "table CSS must not hardcode RGB: {chunk}"
    );
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let inlines = EDITOR.find("fn md_inlines_widget").expect("inlines");
    let body = &EDITOR[inlines..EDITOR.find("struct MdCodeColors").expect("colors")];
    assert!(body.contains("resolve_md_image"));
    assert!(body.contains("Picture"));
    assert!(!body.contains("Picture::for_filename"));
    let table = EDITOR.find("fn md_table_widget").expect("table");
    let table_body = &EDITOR[table..table + 1200];
    assert!(!table_body.contains("http://"));
    assert!(!table_body.contains("https://"));
}

#[test]
fn t21_table_fills_columns_no_last_row_stretch() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let start = EDITOR.find("fn md_table_widget").expect("table widget");
    let body = &EDITOR[start..EDITOR.find("fn md_table_cell").expect("cell")];
    assert!(body.contains("hexpand(true)"));
    assert!(body.contains("vexpand(false)"));
    assert!(body.contains("halign(gtk::Align::Fill)"));
    assert!(body.contains("valign(gtk::Align::Start)"));
    assert!(body.contains("column_homogeneous(false)"));
    assert!(body.contains("md_table_column_count"));
    assert!(
        !body.contains("ScrolledWindow"),
        "table must not sit in a ScrolledWindow (min-height gap under the grid)"
    );
    let cell_at = EDITOR.find("fn md_table_cell").expect("cell");
    let cell = &EDITOR[cell_at..EDITOR.find("fn md_align_xalign").expect("xalign")];
    assert!(cell.contains("set_hexpand(true)"));
    assert!(cell.contains("set_vexpand(false)"));
    assert!(cell.contains("NaturalWrapMode::None"));
    assert!(cell.contains("repo-md-cell-end"));
    assert!(cell.contains("repo-md-row-end"));
    assert!(!cell.contains("set_hexpand(false)"));
}

#[test]
fn t31_table_css_column_rules_are_physical() {
    const CSS: &str = include_str!("../../data/theme-selector.css");
    let cells = css_rule(CSS, ".repo-md-th,\n.repo-md-td {");
    assert!(
        cells.contains("border-right:"),
        "GTK CSS ignores border-inline-end, so column rules must be border-right: {cells}"
    );
    assert!(
        !cells.contains("border-inline-end"),
        "border-inline-end does not paint column lines: {cells}"
    );
    assert!(cells.contains("min-width: 0"));
    let end = css_rule(CSS, ".repo-md-cell-end {");
    assert!(end.contains("border-right: none"));
    let row_end = css_rule(CSS, ".repo-md-row-end {");
    assert!(row_end.contains("border-bottom: none"));
    let table = css_rule(CSS, ".repo-md-table {");
    assert!(table.contains("min-width: 0"));
    assert!(
        !table.contains('#'),
        "table CSS must not hardcode RGB: {table}"
    );
}

#[test]
fn t22_inline_code_stays_in_flow() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let start = EDITOR.find("fn md_inlines_widget").expect("inlines");
    let body = &EDITOR[start..EDITOR.find("struct MdCodeColors").expect("colors")];
    assert!(body.contains("md_flow_label"));
    assert!(!body.contains("Orientation::Horizontal"));
    let shell = EDITOR.find("fn md_label_shell").expect("shell");
    let wrap = &EDITOR[shell..shell + 400];
    assert!(wrap.contains("wrap(true)"));
    assert!(wrap.contains("WrapMode::WordChar"));
}

#[test]
fn t23_markdown_preview_constrains_width() {
    const EDITOR: &str = concat!(
        include_str!("../worktree/editor.rs"),
        include_str!("../worktree/md_preview.rs"),
        include_str!("../worktree/md_split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let start = EDITOR
        .find("md_box.add_css_class(\"repo-md\")")
        .expect("repo-md");
    let body = &EDITOR[start
        ..EDITOR
            .find("editor_disable_scroll_to_focus")
            .expect("scroll")];
    assert!(body.contains("hscrollbar_policy(gtk::PolicyType::Never)"));
    assert!(body.contains("maximum_size(MD_PREVIEW_CLAMP_PT)"));
    assert!(body.contains("LengthUnit::Pt"));
    assert!(!body.contains("hscrollbar_policy(gtk::PolicyType::Automatic)"));
}

#[test]
fn t90_file_toolbar_buttons_share_hover() {
    const CSS: &str = include_str!("../../data/theme-selector.css");
    let hover = css_rule(CSS, "button.flat.circular.file-undo:hover,");
    for marker in [
        "file-redo:hover",
        "file-nav-back:hover",
        "file-nav-forward:hover",
        "md-index-toggle:hover",
        "file-versions:hover",
        "file-action-save:hover",
        "file-versions-tool:hover",
        "file-versions-changes:hover",
        "preview-hunk-toggle:hover",
        ".media-chrome-bar button.flat:hover",
        "background-color: alpha(@theme_fg_color, 0.16)",
    ] {
        assert!(hover.contains(marker), "hover ladder missing {marker}");
    }
    assert!(!hover.contains('#'));
    let press = css_rule(CSS, "button.flat.circular.file-undo:active,");
    assert!(press.contains("background-color: alpha(@theme_fg_color, 0.22)"));
    assert!(press.contains("file-nav-forward:active"));
    assert!(press.contains(".media-chrome-bar button.flat:active"));
    let held = css_rule(CSS, "button.flat.circular.md-index-toggle:checked:hover,");
    assert!(held.contains("file-versions:checked:hover"));
    assert!(held.contains("file-versions:checked:active"));
    assert!(held.contains("background-color: alpha(@theme_fg_color, 0.22)"));
    let index_on = css_rule(CSS, "button.flat.circular.md-index-toggle:checked {");
    assert!(index_on.contains("background-color: alpha(@theme_fg_color, 0.16)"));
    let versions_on = css_rule(CSS, "button.flat.circular.file-versions:checked {");
    assert!(versions_on.contains("background-color: alpha(@theme_fg_color, 0.16)"));
    let diff_on = css_rule(CSS, "button.flat.circular.file-versions-changes:checked,");
    assert!(diff_on.contains("preview-hunk-toggle:checked"));
    assert!(diff_on.contains("background-color: alpha(@theme_fg_color, 0.16)"));
    assert!(diff_on.contains("color: @accent_color"));
    let mode_on = css_rule(CSS, ".md-mode button.flat:checked {");
    assert!(mode_on.contains("background-color: alpha(@theme_fg_color, 0.16)"));
    let mode_hover = css_rule(CSS, ".md-mode button.flat:hover {");
    assert!(mode_hover.contains("background-color: alpha(@theme_fg_color, 0.16)"));
    let mode = css_rule(CSS, ".md-mode button.flat {");
    assert!(mode.contains("background-color 160ms ease"));
    let quiet = css_rule(CSS, "button.flat.circular.file-undo:disabled:hover,");
    assert!(quiet.contains("file-nav-back:disabled:hover"));
    assert!(quiet.contains("file-nav-forward:disabled:active"));
    assert!(quiet.contains("file-versions-tool:disabled:hover"));
    assert!(quiet.contains("background-color: alpha(@theme_fg_color, 0.08)"));
    assert!(quiet.contains("color: alpha(@theme_fg_color, 0.72)"));
    let media_rest = css_rule(CSS, ".media-chrome-bar button.flat {");
    assert!(media_rest.contains("background-color: alpha(@window_fg_color, 0.08)"));
    assert!(media_rest.contains("box-shadow: inset 0 0 0 1px alpha(@window_fg_color, 0.50)"));
    assert!(!media_rest.contains("outline"));
    assert!(!CSS.contains("@media"));
    let media_off = css_rule(CSS, ".media-chrome-bar button.flat:disabled,");
    assert!(media_off.contains(":disabled:hover"));
    assert!(media_off.contains("background-color: transparent"));
    let path = css_rule(CSS, "button.flat.file-edited-menu {");
    assert!(path.contains("transition: background-color 160ms ease"));
    let mode_off = css_rule(CSS, ".md-mode button.flat:disabled:not(:checked),");
    assert!(mode_off.contains(":disabled:not(:checked):hover"));
    assert!(mode_off.contains("background-color: transparent"));
    assert!(!CSS.contains(":has("));
}

#[test]
fn media_zoom_menu_uses_the_flat_resting_fill() {
    const CSS: &str = include_str!("../../data/theme-selector.css");
    const MEDIA: &str = include_str!("media_view.rs");
    assert!(
        MEDIA.contains("css_classes([\"flat\", \"media-zoom-menu\"])"),
        "zoom menu must be a flat button so the viewer resting fill applies"
    );
    let media_rest = css_rule(CSS, ".media-chrome-bar button.flat {");
    assert!(media_rest.contains("background-color: alpha(@window_fg_color, 0.08)"));
    assert!(media_rest.contains("box-shadow: inset 0 0 0 1px alpha(@window_fg_color, 0.50)"));
    assert!(!CSS.contains(".media-zoom-menu {"));
}

#[gtk::test]
fn theme_css_has_no_parsing_error() {
    let errors = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let sink = std::rc::Rc::clone(&errors);
    let provider = gtk::CssProvider::new();
    provider.connect_parsing_error(move |_provider, section, error| {
        let line = section.start_location().lines() + 1;
        let message = error.to_string();
        let mut found = sink.borrow_mut();
        found.push(format!("{line}: {message}"));
    });
    provider.load_from_string(crate::theme::THEME_CSS);
    let found = errors.borrow().clone();
    assert!(found.is_empty(), "THEME_CSS parsing-error: {found:?}");
}

#[test]
fn task_list_checkbox_is_a_picture_not_bracket_text() {
    let blocks = parse_markdown("- [ ] open\n- [x] done\n");
    let dump = format!("{blocks:?}");
    assert!(
        dump.contains("checked: Some(false)"),
        "open task is an unchecked box, got {dump}"
    );
    assert!(
        dump.contains("checked: Some(true)"),
        "done task is a checked box, got {dump}"
    );
    let body = texts(&blocks);
    assert!(body.contains("open") && body.contains("done"), "{body}");
    assert!(
        !body.contains("[ ]"),
        "checkbox marker is not body text: {body}"
    );
    assert!(
        !body.contains("[x]"),
        "checkbox marker is not body text: {body}"
    );
}

#[test]
fn footnote_marker_and_definition_at_bottom() {
    let blocks = parse_markdown("See [^1].\n\n[^1]: The note.\n");
    let dump = format!("{blocks:?}");
    assert!(
        dump.contains("FootnoteRef"),
        "marker is a footnote reference, got {dump}"
    );
    assert!(
        format!("{:?}", blocks.last()).contains("FootnoteDef"),
        "definition is the last block, got {dump}"
    );
    let body = texts(&blocks);
    assert!(body.contains("The note"), "{body}");
    assert!(
        !body.contains("[^1]"),
        "footnote label is not raw marker text: {body}"
    );
}

#[test]
fn five_alerts_use_the_type_line_as_title() {
    for (marker, kind) in [
        ("[!NOTE]", "kind: Note"),
        ("[!TIP]", "kind: Tip"),
        ("[!IMPORTANT]", "kind: Important"),
        ("[!WARNING]", "kind: Warning"),
        ("[!CAUTION]", "kind: Caution"),
    ] {
        let blocks = parse_markdown(&format!("> {marker}\n> Keep this.\n"));
        let dump = format!("{blocks:?}");
        assert!(dump.contains(kind), "{marker} alert, got {dump}");
        let body = texts(&blocks);
        assert!(body.contains("Keep this"), "{body}");
        assert!(
            !body.contains(marker),
            "{marker} type line is the title, not body text: {body}"
        );
    }
}

#[test]
fn mermaid_fence_stays_a_labeled_source_block() {
    let blocks = parse_markdown("```mermaid\ngraph TD\n  A-->B\n```\n");
    match &blocks[0] {
        MdBlock::Code { language, body } => {
            assert_eq!(language.as_deref(), Some("mermaid"));
            assert!(body.contains("graph TD"), "{body}");
            assert!(body.contains("A-->B"), "{body}");
        }
        other => panic!("mermaid fence is a code block, got {other:?}"),
    }
}

#[test]
fn two_space_child_under_wide_number_is_nested() {
    let blocks = parse_markdown("10. parent\n  - child\n");
    assert_eq!(
        blocks.len(),
        1,
        "child must not be a sibling list: {blocks:?}"
    );
    let MdBlock::List { ordered, items } = &blocks[0] else {
        panic!("parent list: {blocks:?}");
    };
    assert!(*ordered);
    assert_eq!(items.len(), 1);
    let nested = items[0]
        .blocks
        .iter()
        .any(|block| matches!(block, MdBlock::List { ordered: false, .. }));
    assert!(
        nested,
        "two-space dash under 10. is a child list: {blocks:?}"
    );
    assert!(texts(&blocks).contains("parent"));
    assert!(texts(&blocks).contains("child"));

    let indented = parse_markdown("  10. parent\n    - child\n");
    let MdBlock::List { items, .. } = &indented[0] else {
        panic!("indented parent list: {indented:?}");
    };
    let nested = items[0]
        .blocks
        .iter()
        .any(|block| matches!(block, MdBlock::List { ordered: false, .. }));
    assert!(
        nested,
        "two spaces under an indented 10. is a child list, not paragraph text: {indented:?}"
    );
}

fn css_rule<'a>(css: &'a str, opener: &str) -> &'a str {
    let start = css.find(opener).expect(opener);
    let rest = &css[start..];
    let end = rest.find('}').expect("rule close");
    &rest[..=end]
}
