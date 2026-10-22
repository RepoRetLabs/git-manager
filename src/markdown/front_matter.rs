//! Closed document-start YAML (`---` … `---`). No widgets.

/// Closed line-1 `---` … `---` (optional BOM). Unclosed or mid-document `---` is not YAML.
#[must_use]
pub fn split_yaml_front_matter(src: &str) -> Option<(&str, &str)> {
    let src = src.strip_prefix('\u{feff}').unwrap_or(src);
    let after_open = strip_fm_open(src)?;
    split_fm_close(after_open)
}

fn strip_fm_open(src: &str) -> Option<&str> {
    let rest = src.strip_prefix("---")?;
    if rest.starts_with('\n') {
        Some(&rest[1..])
    } else if rest.starts_with("\r\n") {
        Some(&rest[2..])
    } else {
        None
    }
}

fn split_fm_close(src: &str) -> Option<(&str, &str)> {
    let mut idx = 0usize;
    for line in src.split_inclusive('\n') {
        let without_nl = line.strip_suffix('\n').unwrap_or(line);
        let content = without_nl.strip_suffix('\r').unwrap_or(without_nl);
        if content == "---" {
            return Some((&src[..idx], &src[idx + line.len()..]));
        }
        idx += line.len();
    }
    None
}

pub(super) fn strip_one_edge_newline(s: &str) -> &str {
    let s = s
        .strip_prefix("\r\n")
        .or_else(|| s.strip_prefix('\n'))
        .unwrap_or(s);
    s.strip_suffix("\r\n")
        .or_else(|| s.strip_suffix('\n'))
        .unwrap_or(s)
}

#[cfg(test)]
#[path = "front_matter_tests.rs"]
mod front_matter_tests;
