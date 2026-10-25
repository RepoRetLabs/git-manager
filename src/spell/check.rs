//! Misspelling spans and suggestion strings for one string. Offsets are bytes.
//! Neither path uses GTK.

use std::collections::HashMap;
#[cfg(test)]
use std::path::Path;

use crate::host::linux::common::spell::broker;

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

/// Suggestion strings for one word from the system dictionary. No widgets.
/// A missing dictionary or library is an empty list.
pub(crate) fn suggestions(word: &str) -> Vec<String> {
    if !askable(word) {
        return Vec::new();
    }
    broker::system_suggest(word).unwrap_or_default()
}

#[cfg(test)]
pub(crate) fn suggestions_for_language(word: &str, language: &str) -> Vec<String> {
    if !askable(word) {
        return Vec::new();
    }
    broker::language_suggest(language, word).unwrap_or_default()
}

/// Suggestion strings for one word in a fixture list. No widgets.
/// Enchant's personal list is used when it offers any. Otherwise the list's
/// own near words are the correction. A missing list is empty and is not created.
#[cfg(test)]
pub(crate) fn suggestions_for_list(word: &str, word_list: &Path) -> Vec<String> {
    if !word_list.is_file() || !askable(word) {
        return Vec::new();
    }
    if let Some(path) = word_list.to_str() {
        if let Some(offered) = broker::word_list_suggest(path, word) {
            if !offered.is_empty() {
                return offered;
            }
        }
    }
    corrections(word, &words_in(word_list))
}

fn askable(word: &str) -> bool {
    !word.is_empty() && word.len() <= MAX_WORD_BYTES && !word.contains('\0')
}

#[cfg(test)]
fn words_in(word_list: &Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(word_list) else {
        return Vec::new();
    };
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

/// Near words from a fixture. Distance 1 or 2, nearer first. No widgets.
#[cfg(test)]
fn corrections(word: &str, dictionary: &[String]) -> Vec<String> {
    let mut scored = Vec::new();
    for known in dictionary {
        if known == word {
            continue;
        }
        let distance = edit_distance(word, known);
        if (1..=2).contains(&distance) {
            scored.push((distance, known.clone()));
        }
    }
    scored.sort_by(|left, right| left.0.cmp(&right.0).then(left.1.cmp(&right.1)));
    scored.dedup();
    scored.into_iter().map(|(_, known)| known).collect()
}

#[cfg(test)]
fn edit_distance(left: &str, right: &str) -> usize {
    let a: Vec<char> = left.chars().collect();
    let b: Vec<char> = right.chars().collect();
    if a.len().abs_diff(b.len()) > 2 {
        return 3;
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut next = vec![0; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        next[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            next[j + 1] = (prev[j + 1] + 1).min(next[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut next);
    }
    prev[b.len()]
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
