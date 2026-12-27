//! Check a quotation's words: what it says of each answer the backend gives,
//! kept free of the DOM so they are tested natively (`cargo test`). What a
//! character is called comes with the answer (`wire::HowItDiffersDto`), and a
//! translation is named by its code, as the header names it: "the WEB".

use crate::dto::{
    CheckedPassage, Excerpt, HowItDiffers, QuotationAnswer as Answer, QuotationDifference,
};
use crate::text::thousands;

pub const TITLE: &str = "Check a quotation";
pub const QUOTATION: &str = "Quotation";
pub const REFERENCE: &str = "Reference";
pub const TRANSLATION: &str = "Translation";
pub const CHECK: &str = "Check";
pub const CLOSE: &str = "Close";
/// The label of the quotation's piece around a difference; the text's is the
/// translation's name ([`the`], with a capital).
pub const YOURS: &str = "Your quotation";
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
        Answer::Empty => Some((
            Field::Quotation,
            "There’s nothing to check yet. Paste or type a quotation.".to_string(),
        )),
        Answer::TooLong { characters, most } => Some((
            Field::Quotation,
            format!(
                "That’s {} characters. A quotation can have up to {}.",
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

/// "the WEB".
fn the(code: &str) -> String {
    format!("the {}", code.to_uppercase())
}

/// "The WEB": the label of the text's piece around a difference.
pub fn the_text(code: &str) -> String {
    format!("The {}", code.to_uppercase())
}

/// "John 3:16 in the WEB": the heading over the passage's text.
pub fn passage_heading(passage: &CheckedPassage) -> String {
    format!(
        "{} in {}",
        passage.reference,
        the(&passage.translation_code)
    )
}

/// The answer in one sentence; empty for a refusal.
pub fn verdict(answer: &Answer) -> String {
    match answer {
        Answer::Exact { passage } => format!("This is exactly {}.", passage_heading(passage)),
        Answer::ExactPart { passage } => {
            format!("This is an exact part of {}.", passage_heading(passage))
        }
        Answer::Differs {
            passage,
            difference,
        } => format!(
            "This differs from {} at word {}.",
            passage_heading(passage),
            thousands(difference.word as u64)
        ),
        Answer::Empty | Answer::TooLong { .. } | Answer::BadReference { .. } => String::new(),
    }
}

/// What the difference is, in words: a space, an accent or the end of the text
/// can't be seen in the pieces, and a mark can't be heard.
pub fn what_differs(passage: &CheckedPassage, difference: &QuotationDifference) -> String {
    let the_text = the_text(&passage.translation_code);
    let the = the(&passage.translation_code);
    match &difference.how {
        HowItDiffers::OpeningMark => format!(
            "Your quotation starts with a quotation mark that {the} doesn’t have there. It was \
             compared as pasted."
        ),
        HowItDiffers::LookAlike { quoted, actual } => format!(
            "The two characters look alike: {the} has {actual} where your quotation has {quoted}."
        ),
        HowItDiffers::TextEnds => format!(
            "{} ends there in {the}, and your quotation goes on.",
            passage.reference
        ),
        HowItDiffers::ExtraSpace { space } => {
            format!("Your quotation has {space} there that {the} doesn’t have.")
        }
        HowItDiffers::MissingSpace { space } => {
            format!("{the_text} has {space} there that your quotation doesn’t have.")
        }
        HowItDiffers::Characters { quoted, actual } => {
            format!("Your quotation has {quoted} where {the} has {actual}.")
        }
    }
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
        // "a space", "an accent mark": as a label, without the article.
        Some(name) => Marked::Name(
            name.split_once(' ')
                .map_or(name.as_str(), |(_, name)| name)
                .to_string(),
        ),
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
        format!("Open {}", passage_heading(passage))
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
            text: "one two".into(),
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
    fn each_answer_in_a_sentence() {
        let passage = john(Some((16, 16)), "John 3:16");
        assert_eq!(
            verdict(&Answer::Exact {
                passage: passage.clone()
            }),
            "This is exactly John 3:16 in the WEB."
        );
        assert_eq!(
            verdict(&Answer::ExactPart {
                passage: passage.clone()
            }),
            "This is an exact part of John 3:16 in the WEB."
        );
        assert_eq!(
            verdict(&Answer::Differs {
                passage,
                difference: Box::new(differs(HowItDiffers::TextEnds))
            }),
            "This differs from John 3:16 in the WEB at word 5."
        );
        assert_eq!(verdict(&Answer::Empty), "");
    }

    #[test]
    fn what_differs_is_said_in_words() {
        let passage = john(Some((16, 16)), "John 3:16");
        for (how, said) in [
            (
                HowItDiffers::OpeningMark,
                "Your quotation starts with a quotation mark that the WEB doesn’t have there. It was compared as pasted.",
            ),
            (
                HowItDiffers::LookAlike {
                    quoted: "an apostrophe".into(),
                    actual: "a right single quotation mark".into(),
                },
                "The two characters look alike: the WEB has a right single quotation mark where your quotation has an apostrophe.",
            ),
            (
                HowItDiffers::TextEnds,
                "John 3:16 ends there in the WEB, and your quotation goes on.",
            ),
            (
                HowItDiffers::ExtraSpace {
                    space: "a line break".into(),
                },
                "Your quotation has a line break there that the WEB doesn’t have.",
            ),
            (
                HowItDiffers::MissingSpace {
                    space: "a space".into(),
                },
                "The WEB has a space there that your quotation doesn’t have.",
            ),
            (
                HowItDiffers::Characters {
                    quoted: "a comma".into(),
                    actual: "“o”".into(),
                },
                "Your quotation has a comma where the WEB has “o”.",
            ),
        ] {
            assert_eq!(what_differs(&passage, &differs(how)), said);
        }
    }

    #[test]
    fn a_refusal_names_its_field() {
        assert_eq!(
            refusal(&Answer::Empty),
            Some((
                Field::Quotation,
                "There’s nothing to check yet. Paste or type a quotation.".into()
            ))
        );
        assert_eq!(
            refusal(&Answer::TooLong {
                characters: 12_345,
                most: 10_000
            }),
            Some((
                Field::Quotation,
                "That’s 12,345 characters. A quotation can have up to 10,000.".into()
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
            (" ", Some("a space"), "space"),
            ("\n", Some("a line break"), "line break"),
            ("\u{301}", Some("an accent mark"), "accent mark"),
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
