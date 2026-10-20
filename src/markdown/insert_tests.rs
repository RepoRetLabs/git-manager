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
