use pappaya_english::{CASE_FOLDING, CASE_FOLDING_VERSION, fold, same_title, title_key};

const TURKIC_ONLY: [char; 2] = ['\u{49}', '\u{130}'];

#[test]
fn the_folding_table_follows_the_unicode_version_of_the_toolchain() {
    let (major, minor, update) = char::UNICODE_VERSION;
    assert_eq!(
        CASE_FOLDING_VERSION,
        (major, minor, update),
        "regenerate CASE_FOLDING from CaseFolding.txt of the toolchain's Unicode version"
    );
}

#[test]
fn the_folding_table_is_sorted_with_one_row_for_each_character() {
    assert!(CASE_FOLDING.windows(2).all(|pair| pair[0].0 < pair[1].0));
}

#[test]
fn fold_agrees_with_the_toolchain_lowercase_wherever_casefolding_has_no_full_or_turkic_entry() {
    let mut disagreements = Vec::new();
    for c in (0..=0x10ffff).filter_map(char::from_u32) {
        let full = CASE_FOLDING
            .binary_search_by_key(&c, |(from, _)| *from)
            .is_ok_and(|at| CASE_FOLDING[at].1.chars().count() > 1);
        if full || TURKIC_ONLY.contains(&c) {
            continue;
        }
        let lowered: String = c.to_lowercase().collect();
        if fold(&c.to_string()) != fold(&lowered) {
            disagreements.push(format!("U+{:04X}", u32::from(c)));
        }
    }
    assert!(disagreements.is_empty(), "{disagreements:?}");
}

#[test]
fn a_title_key_is_the_canonical_caseless_form_of_the_title() {
    let keys = [
        ("\u{13a0}", "\u{13a0}"),
        ("\u{ab70}", "\u{13a0}"),
        ("\u{13f8}", "\u{13f0}"),
        ("\u{3a3}", "\u{3c3}"),
        ("\u{3c2}", "\u{3c3}"),
        ("Stra\u{df}e", "strasse"),
        ("STRASSE", "strasse"),
        ("\u{fb00}", "ff"),
        ("FF", "ff"),
        ("\u{130}", "i\u{307}"),
        ("\u{131}", "\u{131}"),
        ("I", "i"),
        ("\u{390}", "\u{3b9}\u{308}\u{301}"),
        ("\u{3aa}\u{301}", "\u{3b9}\u{308}\u{301}"),
        ("\u{e9}", "e\u{301}"),
    ];
    for (title, key) in keys {
        assert_eq!(title_key(title), key, "the key of {title:?}");
    }
}

#[test]
fn titles_that_match_without_case_are_one_and_dotless_i_stays_apart() {
    let one = [
        ("X\u{a7ce}", "X\u{a7cf}"),
        ("X\u{16ea0}", "X\u{16ebb}"),
        ("\u{13a0}", "\u{ab70}"),
        ("Stra\u{df}e", "STRASSE"),
        ("\u{390}", "\u{3aa}\u{301}"),
    ];
    for (first, second) in one {
        assert!(same_title(first, second), "{first:?} and {second:?}");
    }
    assert!(!same_title("\u{131}", "i"));
    assert!(!same_title("\u{131}", "I"));
}
