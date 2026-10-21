//! Misspelling spans for one string. Offsets are bytes.

use std::collections::HashMap;
#[cfg(test)]
use std::path::Path;

use super::broker;

/// One misspelled word. `start` and `end` are byte offsets into the checked text.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Spelling {
    pub start: usize,
    pub end: usize,
}

/// A dictionary answer. [`SpellReport::Unavailable`] means editing continues with no marks.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum SpellReport {
    Unavailable,
    Words(Vec<Spelling>),
}

const MAX_WORD_BYTES: usize = 64;

pub(crate) fn check_text(text: &str) -> SpellReport {
    report(broker::system(|correct| collect(text, correct)))
}

#[cfg(test)]
pub(crate) fn check_language(text: &str, language: &str) -> SpellReport {
    report(broker::language(language, |correct| collect(text, correct)))
}

#[cfg(test)]
pub(crate) fn check_word_list(text: &str, word_list: &Path) -> SpellReport {
    if !word_list.is_file() {
        return SpellReport::Unavailable;
    }
    let Some(path) = word_list.to_str() else {
        return SpellReport::Unavailable;
    };
    report(broker::word_list(path, |correct| collect(text, correct)))
}

fn report(words: Option<Vec<Spelling>>) -> SpellReport {
    match words {
        Some(words) => SpellReport::Words(words),
        None => SpellReport::Unavailable,
    }
}

fn collect(text: &str, mut correct: impl FnMut(&str) -> bool) -> Vec<Spelling> {
    let mut known: HashMap<&str, bool> = HashMap::new();
    let mut out = Vec::new();
    for (start, end) in word_spans(text) {
        let word = &text[start..end];
        let misspelled = *known.entry(word).or_insert_with(|| !correct(word));
        if misspelled {
            out.push(Spelling { start, end });
        }
    }
    out
}

fn word_spans(text: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut index = 0;
    while index < text.len() {
        let Some(ch) = text[index..].chars().next() else {
            break;
        };
        let width = ch.len_utf8();
        if !ch.is_alphabetic() {
            index += width;
            continue;
        }
        let start = index;
        index += width;
        while index < text.len() {
            let Some(next) = text[index..].chars().next() else {
                break;
            };
            if next.is_alphabetic() || next == '\'' || next == '\u{2019}' || next == '-' {
                index += next.len_utf8();
            } else {
                break;
            }
        }
        let mut end = index;
        while end > start {
            let Some(prev) = text[..end].chars().next_back() else {
                break;
            };
            if prev == '\'' || prev == '\u{2019}' || prev == '-' {
                end -= prev.len_utf8();
            } else {
                break;
            }
        }
        if end > start && end - start <= MAX_WORD_BYTES {
            spans.push((start, end));
        }
    }
    spans
}

#[cfg(test)]
#[path = "check_tests.rs"]
mod check_tests;
