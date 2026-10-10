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
    let chars: Vec<char> = lower.chars().collect();
    let mut contiguous = true;
    let mut hits = 0u32;
    let mut first = 0usize;
    for (index, term) in terms.iter().enumerate() {
        let term_chars: Vec<char> = term.chars().collect();
        let matched = match_term(&chars, &term_chars)?;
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

fn match_term(name: &[char], term: &[char]) -> Option<TermMatch> {
    if term.is_empty() {
        return None;
    }
    if let Some(found) = contiguous_match(name, term) {
        return Some(found);
    }
    fuzzy_match(name, term)
}

/// One left-to-right pass. Counts non-overlapping substring occurrences.
fn contiguous_match(name: &[char], term: &[char]) -> Option<TermMatch> {
    let mut index = 0usize;
    let mut matched = 0usize;
    let mut start = 0usize;
    let mut hits = 0u32;
    let mut first = None;
    while index < name.len() {
        if name[index] == term[matched] {
            if matched == 0 {
                start = index;
            }
            matched += 1;
            index += 1;
            if matched == term.len() {
                hits = hits.saturating_add(1);
                if first.is_none() {
                    first = Some(start);
                }
                matched = 0;
            }
        } else if matched > 0 {
            matched = 0;
        } else {
            index += 1;
        }
    }
    first.map(|first| TermMatch {
        contiguous: true,
        hits,
        first,
    })
}

/// One left-to-right pass. Each term character must appear in order.
fn fuzzy_match(name: &[char], term: &[char]) -> Option<TermMatch> {
    let mut term_index = 0usize;
    let mut first = None;
    let mut hits = 0u32;
    for (index, ch) in name.iter().enumerate() {
        if term_index < term.len() && *ch == term[term_index] {
            if first.is_none() {
                first = Some(index);
            }
            hits = hits.saturating_add(1);
            term_index += 1;
        }
    }
    if term_index != term.len() {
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
