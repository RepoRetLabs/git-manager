use std::io::Write;
use std::path::Path;

use super::{check_language, check_text, check_word_list, SpellReport, Spelling};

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
    match report {
        SpellReport::Unavailable => {}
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
