use super::{enter_list, nest_lines, prefix_lines, tab_indent, PrefixKind};

fn nest_applied(text: &str, start: usize, end: usize) -> (String, usize, bool) {
    let edit = nest_lines(text, start, end);
    assert!(edit.start <= edit.end && edit.end <= text.len());
    assert!(text.is_char_boundary(edit.start) && text.is_char_boundary(edit.end));
    let mut out = text.to_string();
    if edit.changed {
        out.replace_range(edit.start..edit.end, &edit.insert);
    }
    assert!(edit.caret <= out.len());
    assert!(out.is_char_boundary(edit.caret));
    (out, edit.caret, edit.changed)
}

fn apply(text: &str, caret: usize) -> (String, usize, bool) {
    let edit = enter_list(text, caret);
    assert!(edit.start <= edit.end && edit.end <= text.len());
    assert!(text.is_char_boundary(edit.start) && text.is_char_boundary(edit.end));
    let mut out = text.to_string();
    if edit.changed {
        out.replace_range(edit.start..edit.end, &edit.insert);
    }
    assert!(edit.caret <= out.len());
    assert!(out.is_char_boundary(edit.caret));
    (out, edit.caret, edit.changed)
}

fn line_index(text: &str, caret: usize) -> usize {
    text[..caret].bytes().filter(|byte| *byte == b'\n').count()
}

#[test]
fn filled_bullet_grows_the_next_bullet() {
    let text = "- alpha";
    let (out, caret, changed) = apply(text, text.len());
    assert!(changed, "filled bullet should continue");
    assert_eq!(out, "- alpha\n- ");
    assert_eq!(caret, out.len());
}

#[test]
fn second_enter_on_empty_bullet_leaves_a_plain_line() {
    let text = "- alpha\n- ";
    let at = text.len();
    let (out, caret, changed) = apply(text, at);
    assert!(changed, "empty bullet should demote");
    assert_eq!(out, "- alpha\n");
    assert_eq!(line_index(&out, caret), line_index(text, at));
    assert_eq!(caret, out.len());
}

#[test]
fn level_two_empty_marker_demotes_then_becomes_plain() {
    let text = "- alpha\n  - ";
    let (out, caret, changed) = apply(text, text.len());
    assert!(changed);
    assert_eq!(out, "- alpha\n- ");
    assert_eq!(line_index(&out, caret), 1);
    let at = caret;
    let (out, caret, changed) = apply(&out, at);
    assert!(changed);
    assert_eq!(out, "- alpha\n");
    assert_eq!(line_index(&out, caret), line_index("- alpha\n- ", at));
}

#[test]
fn ordered_list_continues_from_the_first_marker() {
    let text = "3. alpha";
    let (out, caret, changed) = apply(text, text.len());
    assert!(changed);
    assert_eq!(out, "3. alpha\n4. ");
    assert_eq!(caret, out.len());
    let filled = "3. alpha\n4. beta";
    let (out, caret, changed) = apply(filled, filled.len());
    assert!(changed);
    assert_eq!(out, "3. alpha\n4. beta\n5. ");
    assert_eq!(caret, out.len());
}

#[test]
fn tab_request_is_two_spaces() {
    let indent = tab_indent();
    assert_eq!(indent, "  ");
    assert_eq!(indent.chars().count(), 2);
    assert!(indent.bytes().all(|byte| byte == b' '));
    assert!(!indent.contains('\t'));
}

#[test]
fn tab_nests_a_bullet_by_moving_the_marker() {
    let text = "- text";
    let (out, caret, changed) = nest_applied(text, text.len(), text.len());
    assert_eq!(out, "  - text");
    assert!(changed);
    assert_eq!(caret, out.len());

    let at = "- te".len();
    let (out, caret, _) = nest_applied(text, at, at);
    assert_eq!(out, "  - text");
    assert_eq!(caret, at + 2);
    assert_eq!(&out[caret..caret + 2], "xt");
    let (out, _, _) = nest_applied(text, 2, text.len());
    assert_eq!(out, "  - text");

    let task = "- [ ] text";
    let (out, _, _) = nest_applied(task, 0, 0);
    assert_eq!(out, "  - [ ] text");
    let done = "- [x] text";
    let (out, _, _) = nest_applied(done, done.len(), done.len());
    assert_eq!(out, "  - [x] text");

    let numbered = "1. text";
    let (out, _, _) = nest_applied(numbered, numbered.len(), numbered.len());
    assert_eq!(out, "  1. text");

    let lines = "- alpha\n- beta";
    let (out, caret, changed) = nest_applied(lines, 0, lines.len());
    assert!(changed);
    assert_eq!(out, "  - alpha\n  - beta");
    assert_eq!(caret, out.len());
    let at = "- alpha\n- b".len();
    let (out, caret, _) = nest_applied(lines, at, at);
    assert_eq!(out, "- alpha\n  - beta");
    assert_eq!(caret, at + 2);

    let (out, _, _) = nest_applied("  - text", 8, 8);
    assert_eq!(out, "    - text");
    let (out, _, _) = nest_applied("* text", 6, 6);
    assert_eq!(out, "  * text");
    let (out, _, _) = nest_applied("10. text", 8, 8);
    assert_eq!(out, "  10. text");
    let crlf = "1. a\r\n2. b";
    let (out, _, _) = nest_applied(crlf, 0, crlf.len());
    assert_eq!(out, "  1. a\r\n  2. b");

    let mixed = "- alpha\nplain\n1. beta";
    let (out, _, _) = nest_applied(mixed, 0, mixed.len());
    assert_eq!(out, "  - alpha\nplain\n  1. beta");

    let (nested, _, _) = nest_applied("- alpha", 7, 7);
    let (out, caret, changed) = apply(&nested, nested.len());
    assert!(changed);
    assert_eq!(out, "  - alpha\n  - ");
    assert_eq!(caret, out.len());

    let plain = "hello";
    let (out, _, changed) = nest_applied(plain, 2, 2);
    assert!(
        !changed,
        "a plain line stays put so Tab can insert at the caret"
    );
    assert_eq!(out, plain);

    let editor = include_str!("../host/linux/common/worktree/editor.rs");
    assert!(editor.contains("crate::markdown::lists::nest_lines"));
}

#[test]
fn enter_in_the_middle_splits_and_renumbers() {
    let text = "3. abcdef\n  - nest\n4. tail";
    let at = "3. abc".len();
    let (out, caret, changed) = apply(text, at);
    assert!(changed);
    assert_eq!(out, "3. abc\n4. def\n  - nest\n5. tail");
    assert_eq!(caret, "3. abc\n4. ".len());
}

#[test]
fn task_marker_continues_unchecked() {
    let text = "- [x] done";
    let (out, caret, changed) = apply(text, text.len());
    assert!(changed);
    assert_eq!(out, "- [x] done\n- [ ] ");
    assert_eq!(caret, out.len());
    let split_at = "- [x] ab".len();
    let (out, caret, _) = apply("- [x] abcd", split_at);
    assert_eq!(out, "- [x] ab\n- [ ] cd");
    assert_eq!(caret, "- [x] ab\n- [ ] ".len());
}

#[test]
fn plain_line_is_not_a_list_edit() {
    let edit = enter_list("hello", 2);
    assert!(!edit.changed);
    let trailing = "- alpha\n";
    let edit = enter_list(trailing, trailing.len());
    assert!(!edit.changed);
}

#[test]
fn empty_child_demotes_to_the_parent_marker() {
    let text = "3. alpha\n  - ";
    let (out, caret, changed) = apply(text, text.len());
    assert!(changed);
    assert_eq!(out, "3. alpha\n4. ");
    assert_eq!(line_index(&out, caret), 1);
}

#[test]
fn bullet_character_is_kept() {
    let text = "* alpha";
    let (out, _, changed) = apply(text, text.len());
    assert!(changed);
    assert_eq!(out, "* alpha\n* ");
}

#[test]
fn fence_line_is_not_a_list_edit() {
    let text = "```\n- alpha\n```";
    let at = "```\n- alpha".len();
    assert!(!enter_list(text, at).changed);
}

#[test]
fn terminal_accel_table_does_not_map_tab_to_lists() {
    let terminal = include_str!("../host/linux/common/tools/terminal.rs");
    let table_at = terminal
        .find("let keys = gtk::ShortcutController::new();")
        .expect("accel table");
    let table_end = terminal[table_at..]
        .find("term.add_controller(keys)")
        .expect("table end");
    let table = &terminal[table_at..table_at + table_end];
    assert!(table.contains("add_term_shortcut"));
    for line in table.lines() {
        if !line.contains("add_term_shortcut") {
            continue;
        }
        assert!(
            !line.contains("Tab") && !line.contains("tab_indent") && !line.contains("lists"),
            "{line}"
        );
    }
    assert!(!terminal.contains("bind_list_keys"));
    assert!(!terminal.contains("tab_indent"));
    assert!(!terminal.contains("markdown::lists"));
}

#[test]
fn files_source_hooks_list_edit_as_one_undo_step() {
    let editor = include_str!("../host/linux/common/worktree/editor.rs");
    let marks = editor.find("bind_mark_keys(&view);").expect("mark hook");
    let lists = editor.find("bind_list_keys(&view);").expect("list hook");
    assert!(lists > marks);
    assert!(lists - marks < 64);
    assert_eq!(editor.matches("bind_list_keys(&view);").count(), 2);
    assert_eq!(
        editor
            .matches("bind_mark_keys(&view);\n        bind_list_keys(&view);")
            .count(),
        2
    );
    let body_at = editor.find("fn bind_list_keys").expect("fn");
    let body_end = editor[body_at..]
        .find("fn bind_mark_keys")
        .expect("marks follow lists");
    let body = &editor[body_at..body_at + body_end];
    assert!(body.contains("begin_user_action"));
    assert!(body.contains("end_user_action"));
    assert!(body.contains("crate::markdown::lists::enter_list"));
    assert!(body.contains("crate::markdown::lists::tab_indent"));
    assert!(body.contains("Key::Tab"));
    assert!(body.contains("is_editable"));
    assert!(!body.contains("gtk::Entry"));
    assert_eq!(editor.matches("fn bind_list_keys").count(), 1);
}

#[test]
fn nested_bullet_continues_at_two_spaces() {
    let text = "- alpha\n  - beta";
    let (out, caret, changed) = apply(text, text.len());
    assert!(changed);
    assert_eq!(out, "- alpha\n  - beta\n  - ");
    assert!(!out.contains('\t'));
    assert_eq!(caret, out.len());
}

#[test]
fn continue_keeps_the_following_item() {
    let text = "- alpha\n- beta";
    let at = "- alpha".len();
    let (out, caret, _) = apply(text, at);
    assert_eq!(out, "- alpha\n- \n- beta");
    assert_eq!(caret, "- alpha\n- ".len());
}

#[test]
fn clearing_an_empty_number_renumbers_the_rest() {
    let text = "3. alpha\n4. \n5. tail";
    let at = "3. alpha\n4. ".len();
    let (out, caret, changed) = apply(text, at);
    assert!(changed);
    assert_eq!(out, "3. alpha\n\n4. tail");
    assert_eq!(line_index(&out, caret), 1);
}

#[test]
fn selected_lines_gain_numbered_markers_in_one_edit() {
    let text = "alpha\nbeta\ngamma";
    let edit = prefix_lines(text, 0, text.len(), PrefixKind::Numbered);
    assert!(edit.changed);
    assert_eq!(edit.start, 0);
    assert_eq!(edit.end, text.len());
    assert_eq!(edit.insert, "1. alpha\n2. beta\n3. gamma");
}

#[test]
fn a_line_that_already_has_the_marker_stays_in_that_same_edit() {
    let text = "alpha\n- beta";
    let edit = prefix_lines(text, 0, text.len(), PrefixKind::Bullet);
    assert!(edit.changed);
    assert_eq!(edit.start, 0);
    assert_eq!(edit.end, text.len());
    assert_eq!(edit.insert, "- alpha\n- beta");
    let same = "- alpha\n- beta";
    let again = prefix_lines(same, 0, same.len(), PrefixKind::Bullet);
    assert!(again.changed);
    assert_eq!(again.insert, same);
}

#[test]
fn demoted_child_renumbers_the_parent_list() {
    let text = "3. alpha\n  - \n4. tail";
    let at = "3. alpha\n  - ".len();
    let (out, caret, changed) = apply(text, at);
    assert!(changed);
    assert_eq!(out, "3. alpha\n4. \n5. tail");
    assert_eq!(line_index(&out, caret), 1);
}
