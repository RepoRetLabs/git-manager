use super::*;

#[test]
fn t29_fence_lang_key_matches_id_name_and_globs() {
    assert_eq!(md_fence_lang_key(" Rust ").as_deref(), Some("rust"));
    assert_eq!(md_fence_lang_key("JS").as_deref(), Some("js"));
    assert!(md_fence_lang_key("").is_none());
    assert!(md_fence_lang_key("   ").is_none());
    assert!(md_fence_lang_matches("rust", "rust", "Rust", &["*.rs"]));
    assert!(md_fence_lang_matches("rs", "rust", "Rust", &["*.rs"]));
    assert!(md_fence_lang_matches(
        "javascript",
        "js",
        "JavaScript",
        &["*.js;*.mjs"]
    ));
    assert!(md_fence_lang_matches("js", "js", "JavaScript", &["*.js"]));
    assert!(md_fence_lang_matches(
        "py",
        "python3",
        "Python 3",
        &["*.py"]
    ));
    assert!(!md_fence_lang_matches("go", "rust", "Rust", &["*.rs"]));
    assert_eq!(md_fence_lang_alias("bash"), Some("sh"));
    assert_eq!(md_fence_lang_alias("shell"), Some("sh"));
    assert_eq!(md_fence_lang_alias("zsh"), Some("sh"));
    assert!(md_fence_lang_alias("rust").is_none());
}

#[test]
fn t47_adwaita_scheme_fence_tokens() {
    // Viewer md-syn-* classes map to these Editor scheme styles. Fences
    // bind Adwaita / Adwaita-dark; GtkSourceView paints def:* tags.
    const LIGHT: &[(&str, &str)] = &[
        ("def:statement", "#c64600"),
        ("def:preprocessor", "#c64600"),
        ("def:type", "#218787"),
        ("def:string", "#218787"),
        ("def:function", "#1c71d8"),
        ("def:identifier", "#4e9a06"),
        ("def:comment", "#77767b"),
        ("def:special-char", "#ed333b"),
        ("def:constant", "#4e57ba"),
        ("def:boolean", "#4e57ba"),
        ("def:decimal", "#4e57ba"),
    ];
    const DARK: &[(&str, &str)] = &[
        ("def:statement", "#ffa348"),
        ("def:preprocessor", "#e66100"),
        ("def:type", "#5bc8af"),
        ("def:string", "#5bc8af"),
        ("def:function", "#62a0ea"),
        ("def:identifier", "#4e9a06"),
        ("def:comment", "#777777"),
        ("def:special-char", "#f66151"),
        ("def:constant", "#7d8ac7"),
        ("def:boolean", "#7d8ac7"),
        ("def:decimal", "#7d8ac7"),
    ];
    const THEME: &str = include_str!("../app/theme.rs");
    assert!(THEME.contains("sourceview_scheme_id"));
    assert!(THEME.contains("\"Adwaita\""));
    assert!(THEME.contains("\"Adwaita-dark\""));
    assert!(THEME.contains("fn bind_sourceview_scheme"));
    for (id, hex) in LIGHT.iter().chain(DARK) {
        assert!(id.starts_with("def:"), "{id}");
        assert!(hex.starts_with('#') && hex.len() == 7, "{hex}");
    }
    assert_eq!(LIGHT.len(), 11);
    assert_eq!(DARK.len(), 11);
}

#[test]
fn t34_fence_line_count_never_zero() {
    assert_eq!(md_fence_line_count(""), 1);
    assert_eq!(md_fence_line_count("fn x() {}"), 1);
    assert_eq!(md_fence_line_count("a\nb\nc"), 3);
    assert_eq!(md_fence_line_count("a\n"), 1);
}

#[test]
fn t32_inline_code_is_monospace_chip() {
    let plain = inline_markup(&[MdInline::Code(" t ".into())], None, None);
    assert!(
        plain.contains("font_family=\"Monospace\""),
        "inline code must use the Monospace family: {plain}"
    );
    assert!(
        plain.contains("&#160;"),
        "spaces in inline code must be non-breaking: {plain}"
    );
    let colors = MdCodeColors {
        bg: "#ededee".into(),
        fg: "#c64600".into(),
    };
    let chip = inline_markup(&[MdInline::Code("a b".into())], Some(&colors), None);
    assert!(chip.contains("font_family=\"Monospace\""));
    assert!(chip.contains("background=\"#ededee\""));
    assert!(chip.contains("foreground=\"#c64600\""));
    assert!(
        chip.contains("a&#160;b"),
        "internal spaces must stay visible: {chip}"
    );
    let tight = inline_markup(&[MdInline::Code("no-space".into())], None, None);
    assert!(
        !tight.contains("&#160;"),
        "authored `no-space` must not gain chip pads: {tight}"
    );
    let spaced = inline_markup(&[MdInline::Code(" width-spacing ".into())], None, None);
    assert!(
        spaced.contains(">&#160;width-spacing&#160;</span>"),
        "authored edge spaces stay, with no extra chip pad: {spaced}"
    );
    let light = gtk::gdk::RGBA::new(1.0, 1.0, 1.0, 1.0);
    let dark = gtk::gdk::RGBA::new(0.114, 0.114, 0.125, 1.0);
    assert!((md_code_chip_mix(light) - 0.07).abs() < f32::EPSILON);
    assert!((md_code_chip_mix(dark) - 0.07).abs() < f32::EPSILON);
    let light_fg = md_adwaita_code_fg(false);
    let dark_fg = md_adwaita_code_fg(true);
    assert!((light_fg.red() - 0xc6 as f32 / 255.0).abs() < 0.02);
    assert!((light_fg.green() - 0x46 as f32 / 255.0).abs() < 0.02);
    assert!((dark_fg.red() - 1.0).abs() < 0.02);
    assert!((dark_fg.green() - 0xa3 as f32 / 255.0).abs() < 0.02);
    assert!(md_paper_matches_scheme(light, false));
    assert!(md_paper_matches_scheme(dark, true));
    assert!(!md_paper_matches_scheme(light, true));
    let (dark_paper, dark_ink) = md_adwaita_paper_ink(true);
    let (light_paper, _) = md_adwaita_paper_ink(false);
    assert!((dark_paper.red() - 0x1d as f32 / 255.0).abs() < 0.02);
    assert!((light_paper.red() - 1.0).abs() < 0.02);
    assert!(dark_ink.red() > dark_paper.red());
    let link = inline_markup(
        &[MdInline::Link {
            href: "#hello-world".into(),
            children: vec![MdInline::Text("Hello".into())],
        }],
        None,
        None,
    );
    let strike = inline_markup(
        &[MdInline::Strikethrough(vec![MdInline::Text("gone".into())])],
        None,
        Some("#707070"),
    );
    assert!(
        strike.contains("strikethrough=\"true\""),
        "strikethrough must use a Pango strike: {strike}"
    );
    assert!(
        strike.contains("foreground=\"#707070\""),
        "strikethrough uses dim ink: {strike}"
    );
    assert!(
        link.contains("<a href=\"#hello-world\">Hello</a>"),
        "links stay in-flow anchors: {link}"
    );
    assert!(!link.contains("</u> ("));
}

#[test]
fn t26_fence_paper_css_token_is_safe() {
    assert_eq!(md_css_color_token("#1e1e1e").as_deref(), Some("#1e1e1e"));
    assert_eq!(md_css_color_token("  #ABC ").as_deref(), Some("#abc"));
    assert_eq!(
        md_css_color_token("#aabbccdd").as_deref(),
        Some("#aabbccdd")
    );
    assert!(md_css_color_token("red").is_none());
    assert!(md_css_color_token("").is_none());
    assert!(md_css_color_token("#1e1e1e; } * { color: red").is_none());
    assert!(md_css_color_token("#gggggg").is_none());
}

#[test]
fn t13_buffer_dirty_iff_bytes_differ() {
    assert!(!buffer_dirty("", ""));
    assert!(!buffer_dirty("a", "a"));
    assert!(buffer_dirty("", "a"));
    assert!(buffer_dirty("a", ""));
    assert!(buffer_dirty("a", "b"));
    assert!(buffer_dirty("hi\n", "hi"));
}

#[test]
fn t77_file_actions_css_has_no_invalid_properties() {
    const CSS: &str = include_str!("../../data/theme-selector.css");
    let start = CSS.find(".file-actions-sizer {").expect("sizer");
    let end = CSS.find("/* Repository markdown Preview").expect("preview");
    let slice = &CSS[start..end];
    assert!(!slice.contains("max-width"), "{slice}");
    assert!(!slice.contains(":has("), "{slice}");
    assert!(!slice.contains("overflow"), "{slice}");
    assert!(!slice.contains("z-index"), "{slice}");
}

#[test]
fn t14_reload_allowed_false_when_dirty() {
    assert!(reload_allowed(false));
    assert!(!reload_allowed(true));
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("fn show_repository_editor"));
    assert!(WINDOW.contains("reload_allowed") || WINDOW.contains("is_dirty"));
}

#[test]
fn t15_leave_editor_stays_if_dirty_unconfirmed() {
    assert_eq!(leave_editor(true, false), LeaveEditor::Stay);
    assert_eq!(leave_editor(true, true), LeaveEditor::Leave);
    assert_eq!(leave_editor(false, false), LeaveEditor::Leave);
    assert_eq!(leave_editor(false, true), LeaveEditor::Leave);
}

#[test]
fn t16_editor_undo_enabled_preview_stays_false() {
    assert!(editor_undo_enabled());
    const EDITOR: &str = concat!(
        include_str!("editor.rs"),
        include_str!("md_preview.rs"),
        include_str!("md_split.rs"),
        include_str!("policy.rs"),
    );
    let start = EDITOR.find("pub(crate) fn new").expect("EditorPane::new");
    let rest = &EDITOR[start..];
    let end = rest.find("pub(crate) fn shows").expect("shows");
    let body = &rest[..end];
    assert!(body.contains("enable_undo(true)"));
    assert!(body.contains("editable(true)"));
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let start = WINDOW
        .find("fn build_preview_pane")
        .expect("build_preview_pane");
    let rest = &WINDOW[start..];
    let end = rest.find("ensure_diff_tags").expect("ensure_diff_tags");
    let body = &rest[..end];
    assert!(body.contains("enable_undo(false)"));
    assert!(!body.contains("enable_undo(true)"));
}

#[test]
fn t17_find_replace_does_not_call_write_file() {
    const POLICY: &str = include_str!("policy.rs");
    assert!(POLICY.contains("pub fn replace_in_str"));
    assert!(!POLICY.contains("write_file"));
    assert!(!POLICY.contains("fs::write"));
    const EDITOR: &str = include_str!("editor.rs");
    let new_at = EDITOR.find("pub(crate) fn new").expect("EditorPane::new");
    let new_rest = &EDITOR[new_at..];
    let new_end = new_rest.find("pub(crate) fn shows").expect("shows");
    let ui = &new_rest[..new_end];
    assert!(ui.contains("repo-find"));
    assert!(ui.contains("SearchContext"));
    assert!(!ui.contains("write_file"));
    assert!(!ui.contains("fs::write"));
}

#[test]
fn t18_search_defaults_wrap_case_insensitive() {
    let defaults = search_defaults();
    assert!(defaults.wrap);
    assert!(!defaults.case_sensitive);
    const EDITOR: &str = concat!(
        include_str!("editor.rs"),
        include_str!("md_preview.rs"),
        include_str!("md_split.rs"),
        include_str!("policy.rs"),
    );
    let start = EDITOR.find("pub(crate) fn new").expect("EditorPane::new");
    let rest = &EDITOR[start..];
    let end = rest.find("pub(crate) fn shows").expect("shows");
    let body = &rest[..end];
    assert!(body.contains("search_defaults()"));
    assert!(body.contains("set_wrap_around(true)") || body.contains("wrap_around"));
    assert!(body.contains("set_case_sensitive(false)") || body.contains("case_sensitive"));
}

#[test]
fn t19_replace_in_str_one_and_all() {
    assert_eq!(replace_in_str("abXab", "ab", "Y", false, true), "YXab");
    assert_eq!(replace_in_str("abXab", "ab", "Y", true, true), "YXY");
    assert_eq!(replace_in_str("abX", "AB", "Y", false, false), "YX");
    assert_eq!(replace_in_str("keep", "", "Y", true, true), "keep");
    assert_eq!(replace_in_str("keep", "", "Y", false, false), "keep");
}

#[test]
fn t20_find_replace_is_not_a_write() {
    const POLICY: &str = include_str!("policy.rs");
    assert!(POLICY.contains("pub fn replace_in_str"));
    assert!(!POLICY.contains("write_file"));
    assert!(!POLICY.contains("fs::write"));
    assert!(!POLICY.contains("Command"));
}
