//! Quotations with what's true of each, for the tests of both programs that
//! check one: `gospel-getter-cli`'s `verify_quote` and the app's
//! `check_quotation`. Neither can link the other, so each is held to these.
//!
//! Every text comes from the bundled files, and each expectation from how its
//! quotation was made (the character changed, by its index), never from the
//! comparison under test.

use super::SHOWN_CHARS;
use crate::db::test_support::{bundled, bundled_bsb};
use crate::domain::kjv_markup::VerseText;

/// A quotation, what it's checked against, and what's true of it.
#[derive(Debug, Clone)]
pub struct QuotationCase {
    /// What it's a case of.
    pub what: &'static str,
    /// As a reader types it.
    pub reference: &'static str,
    pub translation: &'static str,
    pub quote: String,
    /// The passage's real text.
    pub text: String,
    /// `exact`, `exact_part` or `differs`, as `verify_quote` says it.
    pub status: &'static str,
    pub difference: Option<CaseDifference>,
    /// Whether some verses of the reference aren't numbered there.
    pub partly_numbered: bool,
}

/// Where a case's quotation departs from the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaseDifference {
    pub position: usize,
    pub word: usize,
    /// Both from the difference on, 40 characters at most.
    pub quoted: String,
    pub actual: String,
}

/// The books the cases quote: their numbers and names.
const JOHN: usize = 43;
const PSALMS: usize = 19;
const ROMANS: usize = 45;

/// Verses `verses` of a chapter as the reader is shown them, joined by one
/// space; those the translation doesn't number left out.
fn real_text(
    code: &str,
    book: usize,
    chapter: usize,
    verses: std::ops::RangeInclusive<usize>,
) -> String {
    let stored: Vec<Option<String>> = if code == "bsb" {
        bundled_bsb()
            .swap_remove(book - 1)
            .chapters
            .swap_remove(chapter - 1)
    } else {
        let chapter = bundled(code)
            .swap_remove(book - 1)
            .chapters
            .swap_remove(chapter - 1);
        chapter.into_iter().map(Some).collect()
    };
    let shown: Vec<String> = verses
        .filter_map(|n| stored.get(n - 1)?.as_deref())
        .filter(|text| !text.is_empty())
        .map(|text| VerseText::new(code, text).text)
        .collect();
    assert!(
        !shown.is_empty(),
        "{code} {book} {chapter} has no such verse"
    );
    shown.join(" ")
}

fn from(text: &str, at: usize) -> String {
    text.chars().skip(at).take(SHOWN_CHARS).collect()
}

/// The words of `quote` up to and with its character `at`: a space counts to
/// the word before it.
fn word_of(quote: &str, at: usize) -> usize {
    let upto: String = quote.chars().take(at + 1).collect();
    upto.split_whitespace().count()
}

impl QuotationCase {
    fn new(
        what: &'static str,
        reference: &'static str,
        translation: &'static str,
        text: String,
        quote: String,
    ) -> Self {
        let status = if quote == text { "exact" } else { "exact_part" };
        Self {
            what,
            reference,
            translation,
            quote,
            text,
            status,
            difference: None,
            partly_numbered: false,
        }
    }

    /// The whole of the passage.
    fn whole(
        what: &'static str,
        reference: &'static str,
        translation: &'static str,
        text: String,
    ) -> Self {
        Self::new(what, reference, translation, text.clone(), text)
    }

    /// The passage quoted whole but for `edit`, which first changes its
    /// character `at` (from 0), past the first word.
    fn edited(
        what: &'static str,
        (reference, translation, text): (&'static str, &'static str, String),
        at: usize,
        edit: impl Fn(&str, &str) -> String,
    ) -> Self {
        let byte = text.char_indices().nth(at).map_or(text.len(), |(i, _)| i);
        let quote = edit(&text[..byte], &text[byte..]);
        Self {
            difference: Some(CaseDifference {
                position: at + 1,
                word: word_of(&quote, at),
                quoted: from(&quote, at),
                actual: from(&text, at),
            }),
            status: "differs",
            ..Self::new(what, reference, translation, text, quote)
        }
    }
}

/// The index of the `nth` (from 0) character of `text` that's `c`.
fn index_of(text: &str, c: char, nth: usize) -> usize {
    let found = text.chars().enumerate().filter(|&(_, x)| x == c).nth(nth);
    found.unwrap_or_else(|| panic!("{c:?} in {text}")).0
}

/// `rest` without its first character.
fn after_one(rest: &str) -> &str {
    let mut chars = rest.chars();
    chars.next();
    chars.as_str()
}

/// The cases: each status, a range, a whole chapter, the three translations, a
/// look-alike and a passage only partly numbered.
pub fn quotation_cases() -> Vec<QuotationCase> {
    let john = |code| real_text(code, JOHN, 3, 16..=16);
    let john_range = |code| real_text(code, JOHN, 3, 16..=18);
    let psalm = |code| real_text(code, PSALMS, 23, 1..=6);
    let mut cases = Vec::new();
    for code in ["kjv", "bsb", "web"] {
        let verse = john(code);
        cases.push(QuotationCase::whole(
            "a verse",
            "John 3:16",
            code,
            verse.clone(),
        ));
        cases.push(QuotationCase::whole(
            "a range",
            "John 3:16-18",
            code,
            john_range(code),
        ));
        cases.push(QuotationCase::whole(
            "a chapter",
            "Psalm 23",
            code,
            psalm(code),
        ));
        let (from, to) = (index_of(&verse, ' ', 1) + 1, index_of(&verse, ' ', 6));
        let part = verse.chars().skip(from).take(to - from).collect();
        cases.push(QuotationCase::new(
            "part of a verse",
            "John 3:16",
            code,
            verse.clone(),
            part,
        ));
        // A letter in the fifth word, another letter.
        let at = index_of(&verse, ' ', 3) + 2;
        cases.push(QuotationCase::edited(
            "a letter changed",
            ("John 3:16", code, verse.clone()),
            at,
            |before, rest| format!("{before}#{}", after_one(rest)),
        ));
        // The same letter, as a capital.
        cases.push(QuotationCase::edited(
            "a capital for a small letter",
            ("John 3:16", code, verse.clone()),
            at,
            |before, rest| {
                let letter: String = rest.chars().take(1).collect();
                assert!(letter.chars().all(char::is_lowercase), "{rest}");
                format!("{before}{}{}", letter.to_uppercase(), after_one(rest))
            },
        ));
        // A verse's end: one space, not two.
        let first = verse.chars().count();
        cases.push(QuotationCase::edited(
            "two spaces between a range's verses",
            ("John 3:16-18", code, john_range(code)),
            first + 1,
            |before, rest| format!("{before} {rest}"),
        ));
        cases.push(QuotationCase::edited(
            "a line break for a space, in a chapter",
            ("Psalm 23", code, psalm(code)),
            index_of(&psalm(code), ' ', 30),
            |before, rest| format!("{before}\n{}", after_one(rest)),
        ));
        cases.push(QuotationCase::edited(
            "more than the text has",
            ("John 3:16", code, verse.clone()),
            first,
            |before, _| format!("{before} And more."),
        ));
    }
    // A typewriter apostrophe for the WEB's curly one, and the other way round
    // for the KJV's. (The BSB's Psalm 23 has neither.)
    for (code, theirs, typed) in [("web", '\u{2019}', '\''), ("kjv", '\'', '\u{2019}')] {
        let text = psalm(code);
        let at = index_of(&text, theirs, 0);
        cases.push(QuotationCase::edited(
            "an apostrophe of another style",
            ("Psalm 23", code, text),
            at,
            |before, rest| format!("{before}{typed}{}", after_one(rest)),
        ));
    }
    // The WEB ends Romans 16 at verse 24; the KJV and the BSB have the verses
    // to 27.
    let romans = real_text("web", ROMANS, 16, 23..=27);
    let at = index_of(&romans, ' ', 4);
    for case in [
        QuotationCase::whole("partly numbered", "Romans 16:23-27", "web", romans.clone()),
        QuotationCase::edited(
            "partly numbered, a space left out",
            ("Romans 16:23-27", "web", romans.clone()),
            at,
            |before, rest| format!("{before}{}", after_one(rest)),
        ),
        QuotationCase::whole(
            "a chapter partly numbered",
            "Romans 16",
            "web",
            real_text("web", ROMANS, 16, 1..=27),
        ),
    ] {
        cases.push(QuotationCase {
            partly_numbered: true,
            ..case
        });
    }
    cases
}
