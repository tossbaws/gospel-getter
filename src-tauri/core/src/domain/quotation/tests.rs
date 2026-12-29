use super::*;

#[test]
fn a_difference_is_counted_in_characters() {
    // Each of these is more than one byte, and they fall around the 40 shown.
    let quote: String = "\u{201c}".repeat(3) + "b" + &"\u{2014}".repeat(50);
    let text: String = "\u{201c}".repeat(3) + "c" + &"\u{2019}".repeat(50);
    let difference = first_difference(&quote, &text);
    assert_eq!(difference.position, 4);
    assert_eq!(difference.word, 1);
    assert_eq!(difference.quoted.chars().count(), SHOWN_CHARS);
    assert_eq!(difference.actual.chars().count(), SHOWN_CHARS);
    assert!(difference.quoted.starts_with('b'));
    assert!(difference.actual.starts_with('c'));
}

#[test]
fn a_quote_is_aligned_where_the_text_shares_the_most_with_it() {
    // The earlier "the" shares less than the later "the world".
    let difference = first_difference("the world!", "see the sea and the world, too");
    assert_eq!(difference.position, 10);
    assert_eq!(difference.quoted, "!");
    assert_eq!(difference.actual, ", too");

    // Of two that share as much, the earliest.
    let difference = first_difference("abX", "abC abD");
    assert_eq!(difference.actual, "C abD");

    // Unless a later one differs only by a look-alike: that one, with its
    // note. The earliest of those, and the earliest when the first has one.
    let difference = first_difference("the LORD\u{2019}S", "unto the LORD; and the LORD'S.");
    assert_eq!(difference.actual, "'S.");
    assert!(difference.note.is_some(), "{difference:?}");
    assert_eq!(difference.position, 9);
    let difference = first_difference("a b\u{2019}x", "a b' a b\u{2018} a b'");
    assert_eq!(difference.actual, "' a b\u{2018} a b'");
    let difference = first_difference("a b\u{2019}x", "a bC a b' a b\u{2018}");
    assert_eq!(difference.actual, "' a b\u{2018}");

    // Sharing nothing, the start of each.
    assert_eq!(
        first_difference("xyz", "abc"),
        QuoteDifference {
            position: 1,
            word: 1,
            quoted: "xyz".to_string(),
            actual: "abc".to_string(),
            note: None,
        }
    );

    // A space counts to the word before it.
    let difference = first_difference("one two three", "one two, three");
    assert_eq!((difference.position, difference.word), (8, 2));
}

#[test]
fn a_best_alignment_counts_only_past_the_first_word() {
    // Inside the first word: the start of the text, whatever shares more.
    let difference = first_difference("forest", "Forget the fore");
    assert_eq!((difference.position, difference.word), (1, 1));
    assert_eq!(difference.quoted, "forest");
    assert_eq!(difference.actual, "Forget the fore");

    // And what the start itself shares still counts.
    let difference = first_difference("Frog God", "Far and Fro");
    assert_eq!((difference.position, difference.word), (2, 1));
    assert_eq!(difference.quoted, "rog God");
    assert_eq!(difference.actual, "ar and Fro");

    // Mid-text, past the first word: that alignment stands.
    let difference = first_difference("so loved the wrld", "For God so loved the world");
    assert_eq!((difference.position, difference.word), (15, 4));
    assert_eq!(difference.quoted, "rld");
    assert_eq!(difference.actual, "orld");

    // All of the first word, and the difference right after it: it stands too.
    let difference = first_difference("one two", "x one, two");
    assert_eq!((difference.position, difference.word), (4, 1));
    assert_eq!(difference.quoted, " two");
    assert_eq!(difference.actual, ", two");
}

#[test]
fn a_note_names_both_characters_and_gives_their_codes() {
    for (quoted, actual, note) in [
        (
            ' ',
            '\u{a0}',
            "The text has a no-break space (U+00A0) where the quote has a space (U+0020).",
        ),
        (
            '\n',
            ' ',
            "The text has a space (U+0020) where the quote has a newline (U+000A).",
        ),
        (
            '\u{2005}',
            '\t',
            "The text has a tab (U+0009) where the quote has a whitespace character (U+2005).",
        ),
        (
            '\'',
            '\u{2019}',
            "The text has a right single quotation mark (U+2019) where the quote has an \
             apostrophe (U+0027).",
        ),
        (
            '\u{2018}',
            '\u{2bc}',
            "The text has a modifier letter apostrophe (U+02BC) where the quote has a left \
             single quotation mark (U+2018).",
        ),
        (
            '"',
            '\u{201c}',
            "The text has a left double quotation mark (U+201C) where the quote has a straight \
             double quotation mark (U+0022).",
        ),
        (
            '\u{201d}',
            '"',
            "The text has a straight double quotation mark (U+0022) where the quote has a right \
             double quotation mark (U+201D).",
        ),
        (
            '-',
            '\u{2014}',
            "The text has an em dash (U+2014) where the quote has a hyphen (U+002D).",
        ),
        (
            '\u{2013}',
            '\u{2212}',
            "The text has a minus sign (U+2212) where the quote has an en dash (U+2013).",
        ),
        (
            '\u{2010}',
            '\u{2011}',
            "The text has a non-breaking hyphen (U+2011) where the quote has a Unicode hyphen \
             (U+2010).",
        ),
    ] {
        let difference = first_difference(&format!("one{quoted}two"), &format!("one{actual}two"));
        assert_eq!(difference.position, 4, "{note}");
        assert_eq!(difference.note.as_deref(), Some(note));
    }

    // Every pair of a kind, each way, and a character is no look-alike of itself.
    let spaces = [' ', '\u{a0}', '\t', '\n', '\r', '\u{2003}', '\u{3000}'];
    for kind in [&spaces[..], &APOSTROPHES, &DOUBLE_QUOTES, &DASHES] {
        for &a in kind {
            for &b in kind {
                let note = first_difference(&format!("x{a}y"), &format!("x{b}y")).note;
                assert_eq!(note.is_some(), a != b, "{a:?} and {b:?}");
            }
        }
    }
}

#[test]
fn only_look_alikes_have_a_note() {
    for (quote, text) in [
        ("one two", "one tao"),
        ("one two", "one Two"),
        ("one  two", "one two"),
        // Of different kinds.
        ("a'b", "a\"b"),
        ("a-b", "a'b"),
        ("a b", "a-b"),
        ("a b", "a,b"),
        // No character in the text to compare it with.
        ("a'", "a"),
        ("a b", "a"),
    ] {
        let difference = first_difference(quote, text);
        assert_eq!(difference.note, None, "{quote:?} and {text:?}");
    }
}

#[test]
fn the_comparison_folds_nothing() {
    for (quote, text, status) in [
        ("a b", "a b", Some(QuoteStatus::Exact)),
        ("a", "a b", Some(QuoteStatus::ExactPart)),
        ("A b", "a b", None),
        ("a  b", "a b", None),
        ("a\nb", "a b", None),
        ("a,b", "a b", None),
        ("\u{2019}", "'", None),
        ("\u{e9}", "e\u{301}", None),
    ] {
        assert_eq!(verbatim(quote, text), status, "{quote:?} in {text:?}");
    }
}

#[test]
fn places_across_verses_name_those_verses() {
    let joined = JoinedVerses::new([
        (1, "one two".to_string()),
        (2, "three \u{2014} four".to_string()),
        (4, "five two".to_string()),
    ]);
    assert_eq!(joined.text, "one two three \u{2014} four five two");
    assert_eq!(joined.places_of("nope"), []);
    assert_eq!(
        joined.places_of("two"),
        [((1, 1), "one two"), ((4, 4), "five two")]
    );
    assert_eq!(
        joined.places_of("two three"),
        [((1, 2), "one two three \u{2014} four")]
    );
    assert_eq!(
        joined.places_of("four five"),
        [((2, 4), "three \u{2014} four five two")]
    );
    // Two in one verse are one place.
    let joined = JoinedVerses::new([(1, "a a".to_string())]);
    assert_eq!(joined.places_of("a"), [((1, 1), "a a")]);
    // Overlapping itself, across verses.
    let joined = JoinedVerses::new([
        (1, "a.".to_string()),
        (2, "a.".to_string()),
        (3, "a.".to_string()),
    ]);
    assert_eq!(
        joined.places_of("a. a."),
        [((1, 2), "a. a."), ((2, 3), "a. a.")]
    );
    assert_eq!(joined.window_from(2, 1), Some(((2, 2), "a.")));
    assert_eq!(joined.window_from(2, 4), Some(((2, 3), "a. a.")));
    assert_eq!(joined.window_from(2, 400), Some(((2, 3), "a. a.")));
    assert_eq!(joined.window_from(9, 1), None);
}

// ---- What the app shows of a difference.

/// How `quote` differs from `text`.
fn how(quote: &str, text: &str) -> HowItDiffersDto {
    shown_difference(quote, text).how
}

fn characters(quoted: &str, actual: &str) -> HowItDiffersDto {
    HowItDiffersDto::Characters {
        quoted: quoted.to_string(),
        actual: actual.to_string(),
    }
}

/// The pieces are cut between characters, whatever came before the
/// difference: an emoji of two characters and a letter with a combining accent
/// are more bytes than characters, and more characters than are seen.
#[test]
fn the_pieces_are_cut_where_the_difference_is_counted() {
    let shared = "\u{1f44d}\u{1f3fd} cafe\u{301} \u{201c}";
    let shown = shown_difference(&format!("{shared}yes"), &format!("{shared}no"));
    assert_eq!(shown.position, shared.chars().count() + 1);
    assert_eq!(shown.quoted.before, shared);
    assert_eq!(shown.actual.before, shared);
    assert_eq!((&*shown.quoted.at, &*shown.quoted.after), ("y", "es"));
    assert_eq!((&*shown.actual.at, &*shown.actual.after), ("n", "o"));
    assert!(!shown.quoted.starts_inside && !shown.quoted.goes_on);
    assert!(!shown.actual.starts_inside && !shown.actual.goes_on);
}

/// Text found part-way in says it starts there, and so does either side cut
/// short, at a word.
#[test]
fn a_piece_that_is_not_the_beginning_or_the_end_says_so() {
    let shown = shown_difference("so loved the wrld", "For God so loved the world");
    assert_eq!(shown.actual.before, "so loved the w");
    assert!(shown.actual.starts_inside);
    assert!(!shown.quoted.starts_inside);

    let long = "one two three four five six seven eight nine ten ";
    let after = "x".repeat(SHOWN_CHARS);
    let shown = shown_difference(&format!("{long}A{after}"), &format!("{long}B"));
    assert_eq!(shown.quoted.before, "four five six seven eight nine ten ");
    assert_eq!(shown.quoted.before, shown.actual.before);
    assert!(shown.quoted.starts_inside && shown.actual.starts_inside);
    assert_eq!(shown.quoted.after.chars().count(), SHOWN_CHARS - 1);
    assert!(shown.quoted.goes_on);
    assert!(!shown.actual.goes_on);
}

#[test]
fn a_space_too_many_or_too_few_is_told_from_another_character() {
    let extra = |space: &str| HowItDiffersDto::ExtraSpace {
        space: space.to_string(),
    };
    let missing = |space: &str| HowItDiffersDto::MissingSpace {
        space: space.to_string(),
    };
    assert_eq!(how("one  two", "one two"), extra("space"));
    assert_eq!(how("one    two", "one two"), extra("space"));
    assert_eq!(how("one \ntwo", "one two"), extra("line break"));
    assert_eq!(how("for ever", "forever"), extra("space"));
    assert_eq!(how("onetwo", "one two"), missing("space"));
    // A comma left out isn't a space too many.
    assert_eq!(how("one two", "one, two"), characters("space", "comma"));
    assert_eq!(how("one, two", "one two"), characters("comma", "space"));
    // What shows nothing is named, to be shown by its name.
    let shown = shown_difference("one  two", "one two");
    assert_eq!(shown.quoted.unseen.as_deref(), Some("space"));
    assert_eq!(shown.actual.unseen, None);
}

#[test]
fn the_end_of_the_text_is_told() {
    let shown = shown_difference("one two three", "one two");
    assert_eq!(shown.how, HowItDiffersDto::TextEnds);
    assert_eq!(shown.quoted.at, " ");
    assert_eq!(
        shown.actual,
        ExcerptDto {
            before: "one two".to_string(),
            ..ExcerptDto::default()
        }
    );
}

#[test]
fn characters_are_named_so_each_can_be_heard() {
    assert_eq!(
        how("one twa", "one two"),
        characters("\u{201c}a\u{201d}", "\u{201c}o\u{201d}")
    );
    assert_eq!(
        how("the Lord", "the LORD"),
        characters("small \u{201c}o\u{201d}", "capital \u{201c}O\u{201d}")
    );
    assert_eq!(
        how("one two;", "one two:"),
        characters("semicolon", "colon")
    );
    assert_eq!(
        how("one t\u{200b}wo", "one two"),
        characters("invisible character", "\u{201c}w\u{201d}")
    );
    assert_eq!(
        how("one e\u{301}", "one ea"),
        characters("accent mark", "\u{201c}a\u{201d}")
    );
}

/// The marks that pass for one another have plain names that tell them apart,
/// and [`first_difference`]'s note keeps its own.
#[test]
fn look_alikes_have_plain_names() {
    for (quoted, actual, names) in [
        (
            '\'',
            '\u{2019}',
            ("straight apostrophe", "curly apostrophe"),
        ),
        (
            '\u{2018}',
            '\'',
            ("opening curly single quote", "straight apostrophe"),
        ),
        (
            '"',
            '\u{201c}',
            ("straight quote mark", "opening curly quote mark"),
        ),
        (
            '\u{201d}',
            '"',
            ("closing curly quote mark", "straight quote mark"),
        ),
        ('-', '\u{2014}', ("hyphen", "em dash")),
        ('\n', ' ', ("line break", "space")),
        ('\u{a0}', ' ', ("no-break space", "space")),
    ] {
        assert_eq!(
            how(&format!("one{quoted}two"), &format!("one{actual}two")),
            characters(names.0, names.1)
        );
    }
    let note = first_difference("one's", "one\u{2019}s").note;
    assert_eq!(
        note.as_deref(),
        Some(
            "The text has a right single quotation mark (U+2019) where the quote has an \
             apostrophe (U+0027)."
        )
    );
}

/// Only at the quotation's start, and only where the text has no quotation
/// mark of its own.
#[test]
fn a_quotation_mark_the_text_does_not_open_with_is_told() {
    for mark in ['"', '\u{201c}', '\'', '\u{2018}', '\u{ab}'] {
        assert_eq!(
            how(&format!("{mark}one two"), "one two"),
            HowItDiffersDto::OpeningMark
        );
    }
    assert_eq!(
        how("\"one two", "\u{201c}one two"),
        characters("straight quote mark", "opening curly quote mark")
    );
    assert_eq!(
        how("one \"two", "one two"),
        characters("straight quote mark", "\u{201c}t\u{201d}")
    );
}
