//! Case-insensitive repository name ranking.
//!
//! Every term has to match. A name whose terms are all contiguous substrings
//! ranks ahead of an in-order subsequence. This module does not use GTK.

use std::cmp::Ordering;

/// Sort key for one matching name.
///
/// Smaller ranks first: contiguous, then more hits, then an earlier first
/// term, then the lowercase name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Score {
    contiguous: bool,
    hits: u32,
    first: usize,
    name: String,
}

impl PartialOrd for Score {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Score {
    fn cmp(&self, other: &Self) -> Ordering {
        self.rank_key().cmp(&other.rank_key())
    }
}

impl Score {
    fn rank_key(&self) -> (bool, std::cmp::Reverse<u32>, usize, &str) {
        (
            !self.contiguous,
            std::cmp::Reverse(self.hits),
            self.first,
            self.name.as_str(),
        )
    }
}

/// Lowercase words. An empty or all-whitespace query has no terms.
#[must_use]
pub fn terms(query: &str) -> Vec<String> {
    query
        .split_whitespace()
        .map(str::to_lowercase)
        .filter(|term| !term.is_empty())
        .collect()
}

/// `None` when `terms` is empty or any term fails to match.
#[must_use]
pub fn score(name: &str, terms: &[String]) -> Option<Score> {
    if terms.is_empty() {
        return None;
    }
    let lower = name.to_lowercase();
    let mut contiguous = true;
    let mut hits = 0u32;
    let mut first = 0usize;
    for (index, term) in terms.iter().enumerate() {
        let matched = match_term(&lower, term)?;
        contiguous &= matched.contiguous;
        hits = hits.saturating_add(matched.hits);
        if index == 0 {
            first = matched.first;
        }
    }
    Some(Score {
        contiguous,
        hits,
        first,
        name: lower,
    })
}

/// Matching names in rank order. An empty query returns `names` unchanged.
#[must_use]
pub fn rank(names: &[&str], query: &str) -> Vec<String> {
    let terms = terms(query);
    if terms.is_empty() {
        return names.iter().map(|name| (*name).to_string()).collect();
    }
    let mut matched: Vec<(Score, String)> = names
        .iter()
        .filter_map(|name| score(name, &terms).map(|scored| (scored, (*name).to_string())))
        .collect();
    matched.sort_by(|left, right| left.0.cmp(&right.0));
    matched.into_iter().map(|(_, name)| name).collect()
}

struct TermMatch {
    contiguous: bool,
    hits: u32,
    first: usize,
}

fn match_term(name: &str, term: &str) -> Option<TermMatch> {
    if term.is_empty() {
        return None;
    }
    if let Some(found) = contiguous_match(name, term) {
        return Some(found);
    }
    fuzzy_match(name, term)
}

/// Non-overlapping copies of `term` in `name`.
///
/// `match_indices` stays on char boundaries. A repeated letter still matches,
/// so `aab` is found in `aaab`.
fn contiguous_match(name: &str, term: &str) -> Option<TermMatch> {
    if term.is_empty() {
        return None;
    }
    let mut hits = 0u32;
    let mut first = None;
    for (byte_at, _) in name.match_indices(term) {
        hits = hits.saturating_add(1);
        if first.is_none() {
            first = Some(name[..byte_at].chars().count());
        }
    }
    first.map(|first| TermMatch {
        contiguous: true,
        hits,
        first,
    })
}

/// One left-to-right pass. Each term character must appear in order.
fn fuzzy_match(name: &str, term: &str) -> Option<TermMatch> {
    let term_chars: Vec<char> = term.chars().collect();
    if term_chars.is_empty() {
        return None;
    }
    let mut term_index = 0usize;
    let mut first = None;
    let mut hits = 0u32;
    for (index, ch) in name.chars().enumerate() {
        if term_index < term_chars.len() && ch == term_chars[term_index] {
            if first.is_none() {
                first = Some(index);
            }
            hits = hits.saturating_add(1);
            term_index += 1;
        }
    }
    if term_index != term_chars.len() {
        return None;
    }
    Some(TermMatch {
        contiguous: false,
        hits,
        first: first.unwrap_or(0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contiguous_then_hits_then_position_then_name() {
        let fuzzy_after = rank(&["a-l-p", "alpha"], "alp");
        assert_eq!(fuzzy_after, vec!["alpha".to_string(), "a-l-p".to_string()]);

        let hits = rank(&["aaa", "aaaa"], "aa");
        assert_eq!(hits, vec!["aaaa".to_string(), "aaa".to_string()]);

        let position = rank(&["xxab", "abxx"], "ab");
        assert_eq!(position, vec!["abxx".to_string(), "xxab".to_string()]);

        let alpha = rank(&["beta", "bear"], "b");
        assert_eq!(alpha, vec!["bear".to_string(), "beta".to_string()]);
    }

    #[test]
    fn matching_is_case_insensitive() {
        let ranked = rank(&["Git Manager"], "git manager");
        assert_eq!(ranked, vec!["Git Manager".to_string()]);
        assert!(score("Notes", &terms("NOTES")).is_some());
    }

    #[test]
    fn every_term_must_match() {
        assert!(score("git manager", &terms("git man")).is_some());
        assert!(score("git", &terms("git man")).is_none());
        let ranked = rank(&["only-git", "git manager"], "git man");
        assert_eq!(ranked, vec!["git manager".to_string()]);
    }

    #[test]
    fn first_term_position_follows_query_order() {
        let ranked = rank(&["xx ab", "ab xx"], "ab xx");
        assert_eq!(ranked, vec!["ab xx".to_string(), "xx ab".to_string()]);
    }

    #[test]
    fn aab_is_contiguous_inside_aaab() {
        let scored = score("aaab", &terms("aab")).expect("aab in aaab");
        assert!(scored.contiguous);
        assert_eq!(scored.hits, 1);
        assert_eq!(scored.first, 1);
        let ranked = rank(&["a-a-b", "aaab"], "aab");
        assert_eq!(ranked, vec!["aaab".to_string(), "a-a-b".to_string()]);
    }

    #[test]
    fn length_changing_lowercase_still_matches() {
        // U+0130 LATIN CAPITAL LETTER I WITH DOT ABOVE lowercases to
        // i + combining dot above, which is longer than one scalar.
        let lower = "İ".to_lowercase();
        assert!(lower.chars().count() > 1);
        assert!(lower.len() > "İ".len());
        let fuzzy = score("İstanbul", &terms("ist")).expect("ist still matches");
        assert!(!fuzzy.contiguous);
        assert_eq!(fuzzy.first, 0);
        let dotted = score("İstanbul", &terms("İst")).expect("İst matches");
        assert!(dotted.contiguous);
        assert_eq!(dotted.first, 0);
        let ranked = rank(&["notes", "İstanbul"], "İst");
        assert_eq!(ranked, vec!["İstanbul".to_string()]);
    }

    #[test]
    fn accented_names_match_case_insensitively() {
        let scored = score("Ärger", &terms("ärger")).expect("Ärger");
        assert!(scored.contiguous);
        assert!(score("ärger", &terms("Ärger")).is_some());
        let ranked = rank(&["notes", "Ärger"], "ärger");
        assert_eq!(ranked, vec!["Ärger".to_string()]);
    }

    #[test]
    fn empty_query_keeps_the_given_order() {
        let names = ["zeta", "alpha"];
        assert_eq!(
            rank(&names, "   "),
            vec!["zeta".to_string(), "alpha".to_string()]
        );
        assert!(terms("").is_empty());
        assert!(score("alpha", &terms("")).is_none());
    }
}
