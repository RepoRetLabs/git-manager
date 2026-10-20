use super::{toggle_mark, MarkKind};

fn edited(text: &str, start: usize, end: usize, kind: MarkKind) -> (String, usize, usize, bool) {
    let edit = toggle_mark(text, start, end, kind);
    assert!(edit.start <= edit.end && edit.end <= text.len());
    assert!(text.is_char_boundary(edit.start) && text.is_char_boundary(edit.end));
    let mut out = text.to_string();
    if edit.changed {
        out.replace_range(edit.start..edit.end, &edit.insert);
    }
    assert!(edit.sel_start <= edit.sel_end && edit.sel_end <= out.len());
    assert!(out.is_char_boundary(edit.sel_start) && out.is_char_boundary(edit.sel_end));
    (out, edit.sel_start, edit.sel_end, edit.changed)
}

#[test]
fn caret_plain_inserts_italic_placeholder() {
    let (out, start, end, changed) = edited("", 0, 0, MarkKind::Italic);
    assert!(changed);
    assert_eq!(out, "*italic*");
    assert_eq!(&out[start..end], "italic");
}

#[test]
fn caret_plain_inserts_bold_placeholder() {
    let (out, start, end, changed) = edited("say ", 4, 4, MarkKind::Bold);
    assert!(changed);
    assert_eq!(out, "say **bold**");
    assert_eq!(&out[start..end], "bold");
}

#[test]
fn caret_peels_one_mark_from_single_and_triple() {
    let italic_at = "*text*".find('e').expect("caret");
    let (out, start, end, changed) = edited("*text*", italic_at, italic_at, MarkKind::Italic);
    assert!(changed);
    assert_eq!(out, "text");
    assert_eq!(&out[start..end], "text");

    let bold_at = "**text**".find('e').expect("caret");
    let (out, start, end, _) = edited("**text**", bold_at, bold_at, MarkKind::Bold);
    assert_eq!(out, "text");
    assert_eq!(&out[start..end], "text");

    let both = "***text***";
    let at = both.find('e').expect("caret");
    let (out, start, end, _) = edited(both, at, at, MarkKind::Italic);
    assert_eq!(out, "**text**");
    assert_eq!(&out[start..end], "text");
    let (out, start, end, _) = edited(both, at, at, MarkKind::Bold);
    assert_eq!(out, "*text*");
    assert_eq!(&out[start..end], "text");
}

#[test]
fn caret_adds_the_missing_mark() {
    let italic_at = "*text*".find('e').expect("caret");
    let (out, start, end, _) = edited("*text*", italic_at, italic_at, MarkKind::Bold);
    assert_eq!(out, "***text***");
    assert_eq!(&out[start..end], "text");

    let bold_at = "**text**".find('e').expect("caret");
    let (out, start, end, _) = edited("**text**", bold_at, bold_at, MarkKind::Italic);
    assert_eq!(out, "***text***");
    assert_eq!(&out[start..end], "text");
}

#[test]
fn selection_joins_two_italic_words_and_second_toggle_clears() {
    let text = "*alpha* *beta*";
    let (out, start, end, changed) = edited(text, 0, text.len(), MarkKind::Italic);
    assert!(changed);
    assert_eq!(out, "*alpha beta*");
    assert_eq!(&out[start..end], "alpha beta");
    let (cleared, c0, c1, changed) = edited(&out, start, end, MarkKind::Italic);
    assert!(changed);
    assert_eq!(cleared, "alpha beta");
    assert_eq!(&cleared[c0..c1], "alpha beta");
}

#[test]
fn inline_code_and_fence_stay_unchanged() {
    let code = "see `code` here";
    let at = code.find('o').expect("inside code");
    let edit = toggle_mark(code, at, at, MarkKind::Italic);
    assert!(!edit.changed);
    assert_eq!((edit.sel_start, edit.sel_end), (at, at));

    let fenced = "```\ncode\n```\n";
    let at = fenced.find('o').expect("inside fence");
    let end = at + "code".len();
    let edit = toggle_mark(fenced, at, end, MarkKind::Bold);
    assert!(!edit.changed);
    assert_eq!((edit.sel_start, edit.sel_end), (at, end));
}

#[test]
fn offsets_are_bytes_not_chars() {
    let text = "éX";
    assert_eq!(text.len(), 3);
    let (out, start, end, changed) = edited(text, 2, 2, MarkKind::Italic);
    assert!(changed);
    assert_eq!(out, "é*italic*X");
    assert_eq!(&out[start..end], "italic");

    let marked = "*é*";
    let (out, start, end, _) = edited(marked, 2, 2, MarkKind::Italic);
    assert_eq!(out, "é");
    assert_eq!(&out[start..end], "é");
}

#[test]
fn underscore_is_not_a_mark() {
    let text = "_keep_";
    let (out, start, end, changed) = edited(text, 1, 1, MarkKind::Italic);
    assert!(changed);
    assert!(out.contains("_keep_") || (out.contains('_') && out.contains("*italic*")));
    assert_ne!(out, "keep");
    assert_eq!(&out[start..end], "italic");
}

#[test]
fn marks_do_not_parse_for_preview() {
    let src = include_str!("marks.rs");
    assert!(!src.contains("pulldown"));
    assert!(!src.contains("gtk"));
    assert!(!src.contains("git2"));
}
