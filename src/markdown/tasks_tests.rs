use super::toggle_task;

fn apply(text: &str, at: usize) -> String {
    let edit = toggle_task(text, at);
    assert!(edit.start <= edit.end && edit.end <= text.len());
    assert!(text.is_char_boundary(edit.start) && text.is_char_boundary(edit.end));
    let mut out = text.to_string();
    if edit.changed {
        out.replace_range(edit.start..edit.end, &edit.insert);
    }
    out
}

#[test]
fn task_marker_flips_checked_and_back() {
    let open = "- [ ] item";
    let at = open.find('[').expect("marker");
    let done = apply(open, at);
    assert_eq!(done, "- [x] item");
    let back = done.find('[').expect("marker");
    assert_eq!(apply(&done, back), "- [ ] item");
}

#[test]
fn parsed_task_brackets_are_the_bytes_a_click_uses() {
    let src = "\u{feff}- [ ] one\n- [x] two\n> - [X] three\n10. parent\n  - [ ] child\n";
    let mut marks = Vec::new();
    collect_marks(&crate::markdown::syntax::parse_markdown(src), &mut marks);
    let expect: Vec<usize> = ["- [ ] one", "- [x] two", "- [X] three", "- [ ] child"]
        .into_iter()
        .map(|needle| src.find(needle).expect(needle) + 2)
        .collect();
    assert_eq!(marks, expect);
    assert_eq!(
        apply(src, marks[0]),
        src.replacen("- [ ] one", "- [x] one", 1)
    );
    assert_eq!(
        apply(src, marks[1]),
        src.replacen("- [x] two", "- [ ] two", 1)
    );
}

fn collect_marks(blocks: &[crate::markdown::syntax::MdBlock], marks: &mut Vec<usize>) {
    for block in blocks {
        match block {
            crate::markdown::syntax::MdBlock::List { items, .. } => {
                for item in items {
                    if let Some(at) = item.marker_at {
                        marks.push(at);
                    }
                    collect_marks(&item.blocks, marks);
                }
            }
            crate::markdown::syntax::MdBlock::Quote(inner)
            | crate::markdown::syntax::MdBlock::Alert { body: inner, .. }
            | crate::markdown::syntax::MdBlock::FootnoteDef {
                children: inner, ..
            } => collect_marks(inner, marks),
            _ => {}
        }
    }
}
