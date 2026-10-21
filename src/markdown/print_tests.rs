use std::fs;
use std::path::Path;

use super::{print_items, MdPrintItem};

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
}
