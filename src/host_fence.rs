//! Import fence for leaves that the core/host map already calls host-free.
//!
//! GTK, Adwaita, SourceView, VTE, libsecret, and gio settings or trash
//! belong on the Linux host. This module is test-only.

use std::fs;
use std::path::{Path, PathBuf};

const HOST_NEEDLES: &[&str] = &[
    "use gtk",
    "use adw",
    "use sourceview5",
    "use vte4",
    "use vte::",
    "use libsecret",
    "gio::Settings",
    "sourceview5::",
    "vte4::",
    "libsecret::",
    ".trash(",
];

/// Markdown IR leaves. The segment face and the GTK views are not in this list.
const MARKDOWN_IR: &[&str] = &[
    "front_matter.rs",
    "front_matter_tests.rs",
    "insert.rs",
    "insert_tests.rs",
    "links.rs",
    "links_tests.rs",
    "lists.rs",
    "lists_tests.rs",
    "marks.rs",
    "marks_tests.rs",
    "paths.rs",
    "paths_tests.rs",
    "print.rs",
    "print_tests.rs",
    "scroll.rs",
    "scroll_tests.rs",
    "syntax.rs",
    "tasks.rs",
    "tasks_tests.rs",
];

fn is_host_import(line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.starts_with("//") || trimmed.starts_with('*') || trimmed.starts_with("/*") {
        return false;
    }
    HOST_NEEDLES.iter().any(|needle| trimmed.contains(needle))
}

fn rust_files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(dir).unwrap_or_else(|err| {
        panic!("read {}: {err}", dir.display());
    });
    for entry in entries {
        let entry = entry.expect("dir entry");
        let path = entry.path();
        if path.is_dir() {
            rust_files_under(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

fn fenced_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    rust_files_under(&root.join("src/git"), &mut files);
    rust_files_under(&root.join("src/pack"), &mut files);
    for name in MARKDOWN_IR {
        files.push(root.join("src/markdown").join(name));
    }
    files.sort();
    files
}

fn violations(path: &Path) -> Vec<(usize, String)> {
    let text = fs::read_to_string(path).unwrap_or_else(|err| {
        panic!("read {}: {err}", path.display());
    });
    text.lines()
        .enumerate()
        .filter(|(_, line)| is_host_import(line))
        .map(|(index, line)| (index + 1, line.trim().to_string()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{fenced_files, is_host_import, violations};

    #[test]
    fn sample_gtk_use_is_a_host_import() {
        assert!(is_host_import("use gtk::prelude::*;"));
        assert!(is_host_import("    use sourceview5::View;"));
        assert!(is_host_import("gio::Settings::new(id);"));
        assert!(is_host_import("file.trash(None::<&gtk::gio::Cancellable>)"));
    }

    #[test]
    fn sample_comment_and_word_are_not_host_imports() {
        assert!(!is_host_import("// use gtk::prelude::*;"));
        assert!(!is_host_import("    for banned in [\"gtk\", \"adw\"] {"));
        assert!(!is_host_import("assert!(!src.contains(\"gtk\"));"));
    }

    #[test]
    fn core_leaves_have_no_host_import() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let mut found = Vec::new();
        for path in fenced_files(&root) {
            for (line_no, line) in violations(&path) {
                found.push(format!("{}:{line_no}: {line}", path.display()));
            }
        }
        assert!(
            found.is_empty(),
            "host import in a core leaf:\n{}",
            found.join("\n")
        );
    }

    use std::path::PathBuf;
}
