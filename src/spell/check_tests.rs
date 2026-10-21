use std::io::Write;
use std::path::Path;

use super::{
    check_language, check_text, check_word_list, suggestions, suggestions_for_language,
    suggestions_for_list, SpellReport, Spelling,
};

fn marked_words<'a>(text: &'a str, spans: &[Spelling]) -> Vec<&'a str> {
    spans
        .iter()
        .map(|span| &text[span.start..span.end])
        .collect()
}

#[test]
fn system_dictionary_reports_a_known_misspelling_or_is_unavailable() {
    let text = "hello helllo";
    let report = check_text(text);
    let offered = suggestions("helllo");
    match report {
        SpellReport::Unavailable => {
            assert!(
                offered.is_empty(),
                "no dictionary must not suggest, got {offered:?}"
            );
        }
        SpellReport::Words(spans) => {
            let marked = marked_words(text, &spans);
            assert!(
                marked.contains(&"helllo"),
                "helllo is not marked: {marked:?}"
            );
            assert!(
                marked.iter().all(|word| *word != "hello"),
                "hello must stay unmarked: {marked:?}"
            );
            assert!(
                offered.iter().any(|word| word == "hello"),
                "helllo should suggest hello, got {offered:?}"
            );
        }
    }
}

#[test]
fn missing_dictionary_is_unavailable() {
    let report = check_language("helllo", "zz_ZZ");
    assert_eq!(
        report,
        SpellReport::Unavailable,
        "a missing dictionary must be unavailable, not {report:?}"
    );
    let missing = Path::new("/no/such/git-manager-spell-list");
    let report = check_word_list("helllo", missing);
    assert_eq!(
        report,
        SpellReport::Unavailable,
        "a missing word list must be unavailable, not {report:?}"
    );
    assert!(!missing.exists(), "a missing word list must not be created");
}

#[test]
fn fixture_word_list_suggests_hello_and_a_missing_list_is_empty() {
    let mut file = tempfile::NamedTempFile::new().expect("word list");
    writeln!(file, "hello").expect("word");
    file.flush().expect("flush");
    let got = suggestions_for_list("helllo", file.path());
    assert!(
        got.iter().any(|word| word == "hello"),
        "helllo should suggest hello from the fixture, got {got:?}"
    );
    let missing = Path::new("/no/such/git-manager-spell-suggest");
    let none = suggestions_for_list("helllo", missing);
    assert!(
        none.is_empty(),
        "a missing dictionary must return no suggestions, not {none:?}"
    );
    assert!(!missing.exists(), "a missing word list must not be created");
    let missing_lang = suggestions_for_language("helllo", "zz_ZZ");
    assert!(
        missing_lang.is_empty(),
        "a missing dictionary must return no suggestions, not {missing_lang:?}"
    );
}

#[test]
fn word_list_flags_a_misspelling() {
    let mut file = tempfile::NamedTempFile::new().expect("word list");
    writeln!(file, "hello").expect("word");
    writeln!(file, "world").expect("word");
    file.flush().expect("flush");
    let text = "hello helllo world";
    let report = check_word_list(text, file.path());
    let SpellReport::Words(spans) = report else {
        panic!("a fixture word list must be available, not {report:?}");
    };
    let marked = marked_words(text, &spans);
    assert!(
        marked.contains(&"helllo"),
        "helllo is not marked: {marked:?}"
    );
    assert!(
        marked
            .iter()
            .all(|word| *word != "hello" && *word != "world"),
        "listed words must stay unmarked: {marked:?}"
    );
}
