use super::{bullet, in_fence, numbered, table, task};

#[test]
fn selection_menu_omits_italic_and_bold() {
    let editor = include_str!("../host/linux/common/worktree/editor.rs");
    let helper = include_str!("../host/linux/common/markdown/helper.rs");
    let hook = editor
        .find("bind_insert_menu(&pane.view")
        .expect("files source hook");
    assert_eq!(editor.matches("bind_insert_menu(&pane.view").count(), 1);
    assert_eq!(editor.matches("fn bind_insert_menu").count(), 1);
    let hook_line = editor[hook..].lines().next().expect("hook line");
    assert!(!hook_line.contains("compare"));
    let body_at = editor.find("fn bind_insert_menu").expect("menu fn");
    let body_end = editor[body_at..]
        .find("\nfn ")
        .expect("menu fn ends before the next function");
    let body = &editor[body_at..body_at + body_end];
    assert!(
        !body.contains("(\"Italic\""),
        "the selection menu still has an Italic row"
    );
    assert!(
        !body.contains("(\"Bold\""),
        "the selection menu still has a Bold row"
    );
    assert!(!body.contains("MarkKind::Italic"));
    assert!(!body.contains("MarkKind::Bold"));
    assert!(!body.contains("toggle_mark"));
    assert!(!body.contains("Bullet list"));
    assert!(!body.contains("Numbered list"));
    assert!(!body.contains("Task list"));
    assert!(!body.contains("InsertKind::Table"));
    assert!(
        helper.contains("\"Italic\""),
        "the header helper no longer lists Italic"
    );
    assert!(
        helper.contains("\"Bold\""),
        "the header helper no longer lists Bold"
    );
    let insert_at = editor.find("fn apply_source_insert").expect("insert");
    let insert_end = editor[insert_at..].find("\nfn ").expect("insert fn ends");
    let insert = &editor[insert_at..insert_at + insert_end];
    assert!(insert.contains("begin_user_action"));
    assert!(insert.contains("end_user_action"));
}

#[test]
fn four_snippets_insert_one_item_or_a_piped_table() {
    assert_eq!(bullet(), "- ");
    assert_eq!(numbered(), "1. ");
    assert_eq!(task(), "- [ ] ");
    let rows = table();
    assert_eq!(rows, "|  |  |\n| --- | --- |\n|  |  |");
    for row in rows.lines() {
        assert!(row.starts_with('|'), "{row}");
    }
    assert!(rows.contains("| --- | --- |"));
    assert_eq!(super::table_sized(2, 2), rows);
    let wide = super::table_sized(3, 2);
    let wide_rows: Vec<&str> = wide.lines().collect();
    assert_eq!(
        wide_rows.len(),
        3,
        "a 3×2 is a header, a separator, and one body row"
    );
    assert_eq!(wide_rows[0], "|  |  |  |");
    assert_eq!(wide_rows[1], "| --- | --- | --- |");
    assert_eq!(
        super::table_sized(9, 9).matches('|').count(),
        super::table_sized(5, 5).matches('|').count()
    );
}

#[test]
fn caret_on_a_table_row_is_not_another_table() {
    let text = "para\n| a | b |\n| --- | --- |\n|  |  |\nafter\n";
    assert!(!super::on_table_row(text, 0));
    assert!(super::on_table_row(text, text.find("| a").expect("row")));
    assert!(super::on_table_row(text, text.find("---").expect("rule")));
    assert!(!super::on_table_row(
        text,
        text.find("after").expect("after")
    ));
    assert!(!super::on_table_row("see | this | pipe\n", 2));
}

#[test]
fn editor_header_holds_the_helper_group() {
    let editor = include_str!("../host/linux/common/worktree/editor.rs");
    let helper = include_str!("../host/linux/common/markdown/helper.rs");
    assert!(
        editor.contains("fn bind_md_helper"),
        "the Editor header has no helper group beside Viewer, Split, and Editor"
    );
    assert!(
        !editor.contains("header_bar.append(&md_helper.group)"),
        "the helper group is appended to the header while it already has a parent"
    );
    assert!(
        helper.contains("insert_before(&center, &pane.file_header, &pane.md_mode_sizer)"),
        "the helper slot is not placed left of Viewer, Split, and Editor"
    );
    assert!(!editor.contains("fn bind_format_bar"));
    assert!(!editor.contains("fn format_bar_above"));
    let icons = [
        "format-text-group-symbolic",
        "view-list-group-symbolic",
        "view-grid-symbolic",
        "insert-image-symbolic",
        "insert-link-symbolic",
        "format-text-italic-symbolic",
        "format-text-bold-symbolic",
        "format-text-strikethrough-symbolic",
        "format-text-inlinecode-symbolic",
        "format-text-codeblock-symbolic",
        "view-list-bullet-round-symbolic",
        "view-list-ordered-symbolic",
        "view-list-checklist-symbolic",
    ];
    let mut at = 0usize;
    for icon in icons {
        let found = helper[at..].find(icon).expect(icon);
        at += found + icon.len();
    }
    assert!(
        !helper.contains("Image::from_file"),
        "helper icons must load by icon name so GTK can recolor them"
    );
    assert!(helper.contains("view-more-symbolic"));
    assert!(!helper.contains("document-print-symbolic"));
    assert!(!helper.contains("sidebar-show-symbolic"));
    assert!(!helper.contains("format-indent-more-symbolic"));
    assert!(!helper.contains("format-indent-less-symbolic"));
    assert!(helper.contains("compare_focus_right"));
    assert!(helper.contains("set_sensitive"));
    assert!(helper.contains("prefix_lines"));
    assert!(helper.contains("table_sized"));
    assert!(helper.contains("on_table_row"));
    assert!(helper.contains("in_fence"));
    assert!(helper.contains("is_editable"));
    assert!(helper.contains("is_markdown_path"));
    assert!(helper.contains("helper_inline_count"));
    assert!(helper.contains("crate::markdown::links::markdown_link"));
    let panel = include_str!("../host/linux/common/markdown/link_panel.rs");
    assert!(
        panel.contains("crate::markdown::links::file_address"),
        "a file choice must fill the address"
    );
}

#[test]
fn picture_button_inserts_a_jailed_relative_image() {
    let editor = include_str!("../host/linux/common/worktree/editor.rs");
    let helper = include_str!("../host/linux/common/markdown/helper.rs");
    assert!(
        helper.contains("insert-image-symbolic"),
        "the header helper has no Picture button"
    );
    assert!(
        helper.contains("present_picture_dialog"),
        "the Picture button does not open a chooser"
    );
    assert!(
        helper.contains("selection_text"),
        "a selection is not kept as the picture alt text"
    );
    let dialog_at = editor.find("fn present_picture_dialog").expect("chooser");
    let dialog_end = editor[dialog_at..].find("\nfn ").expect("chooser ends");
    let dialog = &editor[dialog_at..dialog_at + dialog_end];
    assert!(dialog.contains("FileDialog"), "picture chooser is missing");
    assert!(
        dialog.contains("insert_chosen_picture"),
        "the chooser does not insert the chosen picture"
    );
    let chosen_at = editor.find("fn insert_chosen_picture").expect("insert");
    let chosen_end = editor[chosen_at..].find("\nfn ").expect("insert ends");
    let chosen = &editor[chosen_at..chosen_at + chosen_end];
    assert!(
        chosen.contains("picture_target"),
        "the chooser does not use the picture target"
    );
    assert!(
        chosen.contains("markdown_image"),
        "the picture is not markdown image text"
    );
    assert!(
        chosen.contains("insert_user_text"),
        "the picture insert is not one undo step"
    );
    let target_at = editor.find("fn picture_target").expect("target");
    let target_end = editor[target_at..].find("\nfn ").expect("target ends");
    let target = &editor[target_at..target_at + target_end];
    assert!(
        target.contains("svg_risk_denied"),
        "an SVG is not checked with the preview jail"
    );
    assert!(
        target.contains("resolve_md_image"),
        "the picture path does not use the preview image resolve"
    );
    assert!(
        target.contains("repo_link"),
        "the picture target is not relative to the open file"
    );
    assert!(
        !chosen.contains("docs/import"),
        "a picture outside the repository is not copied in"
    );
    assert!(
        !chosen.contains("display()"),
        "a picture must not insert a machine path"
    );
}

#[test]
fn caret_inside_a_fence_is_not_an_insert_point() {
    let text = "para\n```\ncode\n```\nafter\n";
    assert!(!in_fence(text, 0));
    assert!(in_fence(text, text.find("```").expect("open")));
    assert!(in_fence(text, text.find("code").expect("body")));
    assert!(in_fence(text, text.rfind("```").expect("close")));
    assert!(!in_fence(text, text.find("after").expect("after")));
    let open = "```rs\nlet x = 1;";
    assert!(in_fence(open, open.len()));
    let tilde = "~~~\nbody\n~~~\n";
    assert!(in_fence(tilde, tilde.find('b').expect("tilde body")));
    assert!(!in_fence("    ```\nnot a fence\n", 8));
}
