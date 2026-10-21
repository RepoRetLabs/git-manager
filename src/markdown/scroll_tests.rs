//! Placement: the heading-span formula is owned here, not in the worktree file.

#[test]
fn scroll_formula_owned_by_markdown() {
    let root = env!("CARGO_MANIFEST_DIR");
    let sync = std::fs::read_to_string(format!("{root}/src/worktree/scroll_sync.rs"))
        .expect("worktree scroll_sync");
    let formula =
        std::fs::read_to_string(format!("{root}/src/markdown/scroll.rs")).unwrap_or_default();
    assert!(
        formula.contains("fn anchor_at"),
        "src/markdown/scroll.rs must own anchor_at"
    );
    assert!(
        sync.contains("pub use crate::markdown::scroll::"),
        "worktree scroll_sync must re-export the markdown formula"
    );
    assert!(
        !sync.contains("fn anchor_at"),
        "anchor_at must not stay defined in the worktree file"
    );
    for banned in ["gtk", "gio", "adw", "vte", "git2"] {
        assert!(
            !formula.contains(banned),
            "markdown scroll must not name {banned}"
        );
    }
}
