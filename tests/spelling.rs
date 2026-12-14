#![cfg(feature = "spelling")]

use ion_of_notes::spelling::SpellChecker;

#[test]
fn multilingual_check_accepts_words_from_either_dictionary_and_reports_byte_ranges() {
    let mut checker = SpellChecker::default();
    checker.add("SET UTF-8\n", "2\nhello\nworld\n").unwrap();
    checker.add("SET UTF-8\n", "2\ncoração\nsaudade\n").unwrap();

    let text = "👋 hello, coração, saudade ande https://example.com/foo";
    let errors = checker.errors(text);
    let words: Vec<_> = errors.iter().map(|range| &text[range.clone()]).collect();
    assert_eq!(words, ["ande"]);
    assert!(
        checker
            .suggestions("helllo")
            .iter()
            .any(|word| word == "hello")
    );
}
