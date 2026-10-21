use super::{bullet, in_fence, numbered, table, task};

#[test]
fn selection_menu_calls_apply_source_mark() {
    let editor = include_str!("../worktree/editor.rs");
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
    assert!(body.contains("apply_source_mark"));
    assert!(body.contains("MarkKind::Italic"));
    assert!(body.contains("MarkKind::Bold"));
    assert!(!body.contains("toggle_mark"));
    assert!(body.contains("crate::markdown::insert::bullet"));
    assert!(body.contains("crate::markdown::insert::numbered"));
    assert!(body.contains("crate::markdown::insert::task"));
    assert!(body.contains("crate::markdown::insert::table"));
    assert!(body.contains("in_fence"));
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
}

#[test]
fn right_click_opens_a_format_bar_at_the_caret() {
    let editor = include_str!("../worktree/editor.rs");
    assert!(
        editor.contains("fn bind_format_bar"),
        "right-click does not open a format bar at the caret"
    );
    assert_eq!(editor.matches("fn bind_format_bar").count(), 1);
    assert_eq!(editor.matches("bind_format_bar(&pane)").count(), 1);
    let hook = editor
        .find("bind_format_bar(&pane)")
        .expect("files source hook");
    let hook_line = editor[hook..].lines().next().expect("hook line");
    assert!(
        !hook_line.contains("compare"),
        "compare views must not grow the bar: {hook_line}"
    );
    assert!(!editor.contains("bind_format_bar(&pane.compare"));
    let body_at = editor.find("fn bind_format_bar").expect("bar fn");
    let body_end = editor[body_at..]
        .find("\nfn ")
        .expect("bar fn ends before the next function");
    let body = &editor[body_at..body_at + body_end];
    assert!(body.contains("BUTTON_SECONDARY"));
    assert!(body.contains("format_bar_above"));
    assert!(body.contains("compare_showing"));
    assert!(body.contains("format-text-italic-symbolic"));
    assert!(body.contains("format-text-bold-symbolic"));
    assert!(body.contains("view-list-bullet-symbolic"));
    assert!(body.contains("view-list-ordered-symbolic"));
    assert!(body.contains("view-list-symbolic"));
    assert!(body.contains("view-grid-symbolic"));
    assert!(body.contains("insert-link-symbolic"));
    assert!(
        !body.contains("document-print-symbolic"),
        "print stays on the primary menu, not the caret bar"
    );
    assert!(body.contains("sidebar-show-symbolic"));
    assert!(body.contains("format-indent-more-symbolic"));
    assert!(body.contains("format-indent-less-symbolic"));
    assert!(body.contains("insert-image-symbolic"));
    assert!(body.contains("apply_source_mark"));
    assert!(body.contains("MarkKind::Italic"));
    assert!(body.contains("MarkKind::Bold"));
    assert!(body.contains("apply_source_insert"));
    assert!(body.contains("crate::markdown::insert::bullet"));
    assert!(body.contains("crate::markdown::insert::numbered"));
    assert!(body.contains("crate::markdown::insert::task"));
    assert!(body.contains("crate::markdown::insert::table"));
    assert!(body.contains("apply_list_tab"));
    assert!(body.contains("apply_list_enter"));
    assert!(
        !body.contains("print_markdown"),
        "the caret bar must not print"
    );
    assert!(body.contains("toggle_index"));
    assert!(body.contains("insert_heading_link"));
    assert!(
        body.contains("crate::markdown::links::web_link"),
        "the link button does not insert a web address"
    );
    assert!(
        body.contains("crate::markdown::links::repo_link"),
        "the link button does not insert a repository path"
    );
    assert!(body.contains("crate::markdown::links::markdown_link"));
    assert!(body.contains("in_fence"));
    assert!(body.contains("is_editable"));
    assert!(body.contains("is_markdown_path"));
    assert!(!body.contains("begin_user_action"));
    let place_at = editor.find("fn format_bar_above").expect("placement");
    let place_end = editor[place_at..]
        .find("\nfn ")
        .expect("placement ends before the next function");
    let place = &editor[place_at..place_at + place_end];
    assert!(
        place.contains("space_above >= bar_px"),
        "the bar must sit above the caret only when that space stays in the view"
    );
}

#[test]
fn picture_button_inserts_a_jailed_relative_image() {
    let editor = include_str!("../worktree/editor.rs");
    let body_at = editor.find("fn bind_format_bar").expect("bar fn");
    let body_end = editor[body_at..]
        .find("\nfn ")
        .expect("bar fn ends before the next function");
    let body = &editor[body_at..body_at + body_end];
    assert!(
        body.contains("insert-image-symbolic"),
        "the format bar has no Picture button"
    );
    assert!(
        body.contains("present_picture_dialog"),
        "the Picture button does not open a chooser"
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
        chosen.contains("svg_risk_denied"),
        "an SVG is not checked with the preview jail"
    );
    assert!(
        chosen.contains("resolve_md_image"),
        "the picture path does not use the preview image resolve"
    );
    assert!(
        chosen.contains("markdown_image"),
        "the picture is not markdown image text"
    );
    assert!(
        chosen.contains("insert_user_text"),
        "the picture insert is not one undo step"
    );
    assert!(
        chosen.contains("repo_link"),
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
