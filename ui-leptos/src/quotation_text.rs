//! Check a quote's words: what it says of each answer the backend gives,
//! kept free of the DOM so they are tested natively (`cargo test`). They're
//! labels and fragments, with no full stop: the marked character is the
//! answer, and the words are for what can't be seen or heard in it. What a
//! character is called comes with the answer (`wire::HowItDiffersDto`), and a
//! translation is named by its code, as the header names it.

use crate::dto::{
    CheckedPassage, Excerpt, HowItDiffers, QuotationAnswer as Answer, QuotationDifference,
};
use crate::text::thousands;

pub const TITLE: &str = "Check a quote";
pub const QUOTE: &str = "Quote";
pub const REFERENCE: &str = "Reference";
pub const TRANSLATION: &str = "Translation";
pub const CHECK: &str = "Check";
pub const CLOSE: &str = "Close";
/// The label of the quote's piece around a difference; the text's is the
/// translation's code ([`code`]).
pub const YOURS: &str = "Yours";
/// What the mark shows where the text has ended.
const END: &str = "end";

/// The field a refusal is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Quotation,
    Reference,
}

/// Why nothing was checked, and the field to put right; `None` for an answer.
pub fn refusal(answer: &Answer) -> Option<(Field, String)> {
    match answer {
        Answer::Empty => Some((Field::Quotation, "Paste or type a quote.".to_string())),
        Answer::TooLong { characters, most } => Some((
            Field::Quotation,
            format!(
                "Too long: {} characters. The limit is {}.",
                thousands(*characters as u64),
                thousands(*most as u64)
            ),
        )),
        Answer::BadReference { message } => Some((Field::Reference, message.clone())),
        Answer::Exact { .. } | Answer::ExactPart { .. } | Answer::Differs { .. } => None,
    }
}

/// The passage an answer is about; `None` for a refusal.
pub fn passage(answer: &Answer) -> Option<&CheckedPassage> {
    match answer {
        Answer::Exact { passage }
        | Answer::ExactPart { passage }
        | Answer::Differs { passage, .. } => Some(passage),
        Answer::Empty | Answer::TooLong { .. } | Answer::BadReference { .. } => None,
    }
}

/// The difference an answer found, if it found one.
pub fn difference(answer: &Answer) -> Option<&QuotationDifference> {
    match answer {
        Answer::Differs { difference, .. } => Some(difference),
        _ => None,
    }
}

/// "WEB": the passage's translation, and the label of the text's piece around
/// a difference.
pub fn code(passage: &CheckedPassage) -> String {
    passage.translation_code.to_uppercase()
}

/// The answer in one line, "Exact: John 3:16, WEB"; empty for a refusal.
pub fn verdict(answer: &Answer) -> String {
    let (found, passage) = match answer {
        Answer::Exact { passage } => ("Exact".to_string(), passage),
        Answer::ExactPart { passage } => ("Exact part".to_string(), passage),
        Answer::Differs {
            passage,
            difference,
        } => (
            format!("Differs at word {}", thousands(difference.word as u64)),
            passage,
        ),
        Answer::Empty | Answer::TooLong { .. } | Answer::BadReference { .. } => {
            return String::new();
        }
    };
    format!("{found}: {}, {}", passage.reference, code(passage))
}

/// What the difference is, in a few words, the quote's side first: a space or
/// an accent can't be seen in the pieces, and a mark can't be heard.
pub fn what_differs(difference: &QuotationDifference) -> String {
    match &difference.how {
        HowItDiffers::OpeningMark => "Extra opening quote mark".to_string(),
        HowItDiffers::TextEnds => "Runs past the end of the passage".to_string(),
        HowItDiffers::ExtraSpace { space } => format!("Extra {space}"),
        HowItDiffers::MissingSpace { space } => format!("Missing {space}"),
        HowItDiffers::Characters { quoted, actual } => {
            format!("{} instead of {actual}", capitalized(quoted))
        }
    }
}

fn capitalized(name: &str) -> String {
    let mut chars = name.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// What a piece's mark holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Marked {
    /// The character that differs.
    Character(String),
    /// The name of one that shows nothing ("line break"), or [`END`]: a label,
    /// drawn so it isn't taken for the text's own words.
    Name(String),
}

pub fn marked(excerpt: &Excerpt) -> Marked {
    match &excerpt.unseen {
        Some(name) => Marked::Name(name.clone()),
        None if excerpt.at.is_empty() => Marked::Name(END.to_string()),
        None => Marked::Character(excerpt.at.clone()),
    }
}

/// The button that opens the passage, which says so when that also changes the
/// translation being read (`reading`).
pub fn open_label(passage: &CheckedPassage, reading: &str) -> String {
    if passage.translation_code == reading {
        format!("Open {}", passage.reference)
    } else {
        format!("Open {} in the {}", passage.reference, code(passage))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn john(verses: Option<(i64, i64)>, reference: &str) -> CheckedPassage {
        CheckedPassage {
            book_id: 43,
            chapter: 3,
            verse_start: verses.map(|v| v.0),
            verse_end: verses.map(|v| v.1),
            reference: reference.into(),
            translation_code: "web".into(),
            notice: None,
        }
    }

    fn differs(how: HowItDiffers) -> QuotationDifference {
        QuotationDifference {
            position: 21,
            word: 5,
            how,
            quoted: Excerpt::default(),
            actual: Excerpt::default(),
        }
    }

    #[test]
    fn each_answer_in_a_line() {
        let passage = john(Some((16, 16)), "John 3:16");
        assert_eq!(
            verdict(&Answer::Exact {
                passage: passage.clone()
            }),
            "Exact: John 3:16, WEB"
        );
        assert_eq!(
            verdict(&Answer::ExactPart {
                passage: passage.clone()
            }),
            "Exact part: John 3:16, WEB"
        );
        assert_eq!(
            verdict(&Answer::Differs {
                passage,
                difference: Box::new(differs(HowItDiffers::TextEnds))
            }),
            "Differs at word 5: John 3:16, WEB"
        );
        assert_eq!(verdict(&Answer::Empty), "");
    }

    #[test]
    fn what_differs_is_said_in_a_few_words() {
        let characters = |quoted: &str, actual: &str| HowItDiffers::Characters {
            quoted: quoted.into(),
            actual: actual.into(),
        };
        for (how, said) in [
            (HowItDiffers::OpeningMark, "Extra opening quote mark"),
            (HowItDiffers::TextEnds, "Runs past the end of the passage"),
            (
                HowItDiffers::ExtraSpace {
                    space: "space".into(),
                },
                "Extra space",
            ),
            (
                HowItDiffers::ExtraSpace {
                    space: "line break".into(),
                },
                "Extra line break",
            ),
            (
                HowItDiffers::MissingSpace {
                    space: "space".into(),
                },
                "Missing space",
            ),
            (characters("comma", "“o”"), "Comma instead of “o”"),
            (
                characters("small “f”", "capital “F”"),
                "Small “f” instead of capital “F”",
            ),
            (
                characters("straight apostrophe", "curly apostrophe"),
                "Straight apostrophe instead of curly apostrophe",
            ),
            // The character itself is never changed.
            (characters("“q”", "“t”"), "“q” instead of “t”"),
        ] {
            assert_eq!(what_differs(&differs(how)), said);
        }
    }

    #[test]
    fn a_refusal_names_its_field() {
        assert_eq!(
            refusal(&Answer::Empty),
            Some((Field::Quotation, "Paste or type a quote.".into()))
        );
        assert_eq!(
            refusal(&Answer::TooLong {
                characters: 12_345,
                most: 10_000
            }),
            Some((
                Field::Quotation,
                "Too long: 12,345 characters. The limit is 10,000.".into()
            ))
        );
        assert_eq!(
            refusal(&Answer::BadReference {
                message: "John has 21 chapters.".into()
            }),
            Some((Field::Reference, "John has 21 chapters.".into()))
        );
        assert_eq!(
            refusal(&Answer::Exact {
                passage: john(None, "John 3")
            }),
            None
        );
    }

    #[test]
    fn a_mark_shows_its_character_or_its_name() {
        let excerpt = |at: &str, unseen: Option<&str>| Excerpt {
            at: at.into(),
            unseen: unseen.map(str::to_string),
            ..Excerpt::default()
        };
        assert_eq!(marked(&excerpt("o", None)), Marked::Character("o".into()));
        for (at, unseen, name) in [
            (" ", Some("space"), "space"),
            ("\n", Some("line break"), "line break"),
            ("\u{301}", Some("accent mark"), "accent mark"),
            ("", None, "end"),
        ] {
            assert_eq!(marked(&excerpt(at, unseen)), Marked::Name(name.into()));
        }
    }

    #[test]
    fn the_button_says_when_it_changes_the_translation() {
        let passage = john(Some((16, 18)), "John 3:16–18");
        assert_eq!(open_label(&passage, "web"), "Open John 3:16–18");
        assert_eq!(open_label(&passage, "kjv"), "Open John 3:16–18 in the WEB");
    }
}
