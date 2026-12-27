//! Check a quotation's answer (`commands::quotation`): what the page needs to
//! say how a pasted text stands to one passage. The backend decides it all,
//! down to where the shown pieces are cut, since it counts characters; the
//! page only puts it in sentences (`ui-leptos`'s `quotation_text`).

use serde::{Deserialize, Serialize};

/// What `check_quotation` answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum QuotationDto {
    /// There's no quotation, or only whitespace.
    Empty,
    /// The quotation is longer than one check takes: `most` characters.
    TooLong { characters: usize, most: usize },
    /// The reference isn't one passage this translation numbers a verse of;
    /// say why.
    BadReference { message: String },
    /// The whole of the passage, character for character.
    Exact { passage: CheckedPassageDto },
    /// A contiguous part of the passage, character for character.
    ExactPart { passage: CheckedPassageDto },
    /// Not in the passage: where it first departs from it.
    Differs {
        passage: CheckedPassageDto,
        difference: Box<QuotationDifferenceDto>,
    },
}

/// The passage a quotation was checked against.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckedPassageDto {
    pub book_id: i64,
    pub chapter: i64,
    /// Its verses, or none for the whole chapter.
    pub verse_start: Option<i64>,
    pub verse_end: Option<i64>,
    /// "John 3:16–18".
    pub reference: String,
    pub translation_code: String,
    /// Its real text, as Copy gives it, its verses joined by one space.
    pub text: String,
    /// Which of its verses this translation doesn't number, when any.
    pub notice: Option<String>,
}

/// Where a quotation first departs from the passage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotationDifferenceDto {
    /// Which character of the quotation, from 1.
    pub position: usize,
    /// Which word of the quotation it's in, from 1.
    pub word: usize,
    pub how: HowItDiffersDto,
    pub quoted: ExcerptDto,
    /// The passage's own text at the same point.
    pub actual: ExcerptDto,
}

/// What the difference is. Each `String` is what a character is called in a
/// sentence, with its article where it takes one: "a comma", "“o”".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum HowItDiffersDto {
    /// The quotation begins with a quotation mark, and the text there doesn't.
    OpeningMark,
    /// Two characters that only look alike.
    LookAlike { quoted: String, actual: String },
    /// The text ends, and the quotation goes on.
    TextEnds,
    /// The quotation has whitespace the text doesn't, and is right after it.
    ExtraSpace { space: String },
    /// The text has whitespace the quotation doesn't, and agrees after it.
    MissingSpace { space: String },
    /// One character for another.
    Characters { quoted: String, actual: String },
}

/// A little text around the difference, on one side of it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExcerptDto {
    /// There's more text before `before`: it isn't the beginning.
    pub starts_inside: bool,
    /// What comes before the difference, the same on both sides.
    pub before: String,
    /// The character that differs, to be marked; empty where the text ends.
    pub at: String,
    /// What `at` is called ("a space"), when it would leave nothing to see.
    pub unseen: Option<String>,
    pub after: String,
    /// There's more text after `after`.
    pub goes_on: bool,
}

#[cfg(test)]
mod tests {
    use super::super::pin;
    use super::*;

    fn passage() -> CheckedPassageDto {
        CheckedPassageDto {
            book_id: 43,
            chapter: 3,
            verse_start: Some(16),
            verse_end: Some(16),
            reference: "John 3:16".into(),
            translation_code: "web".into(),
            text: "one two".into(),
            notice: None,
        }
    }

    #[test]
    fn a_refusal() {
        pin(&QuotationDto::Empty, r#"{"kind":"empty"}"#);
        pin(
            &QuotationDto::TooLong {
                characters: 10_001,
                most: 10_000,
            },
            r#"{"kind":"tooLong","characters":10001,"most":10000}"#,
        );
        pin(
            &QuotationDto::BadReference {
                message: "John has 21 chapters.".into(),
            },
            r#"{"kind":"badReference","message":"John has 21 chapters."}"#,
        );
    }

    #[test]
    fn a_match() {
        pin(
            &QuotationDto::Exact { passage: passage() },
            r#"{"kind":"exact","passage":{"bookId":43,"chapter":3,"verseStart":16,"verseEnd":16,"reference":"John 3:16","translationCode":"web","text":"one two","notice":null}}"#,
        );
        let chapter = CheckedPassageDto {
            verse_start: None,
            verse_end: None,
            reference: "John 3".into(),
            notice: Some("In John 3, verse 2 isn't numbered.".into()),
            ..passage()
        };
        pin(
            &QuotationDto::ExactPart { passage: chapter },
            r#"{"kind":"exactPart","passage":{"bookId":43,"chapter":3,"verseStart":null,"verseEnd":null,"reference":"John 3","translationCode":"web","text":"one two","notice":"In John 3, verse 2 isn't numbered."}}"#,
        );
    }

    #[test]
    fn a_difference() {
        pin(
            &QuotationDifferenceDto {
                position: 4,
                word: 1,
                how: HowItDiffersDto::ExtraSpace {
                    space: "a space".into(),
                },
                quoted: ExcerptDto {
                    before: "one".into(),
                    at: " ".into(),
                    unseen: Some("a space".into()),
                    after: " two".into(),
                    ..ExcerptDto::default()
                },
                actual: ExcerptDto {
                    starts_inside: true,
                    before: "one".into(),
                    at: "t".into(),
                    unseen: None,
                    after: "wo".into(),
                    goes_on: true,
                },
            },
            r#"{"position":4,"word":1,"how":{"kind":"extraSpace","space":"a space"},"quoted":{"startsInside":false,"before":"one","at":" ","unseen":"a space","after":" two","goesOn":false},"actual":{"startsInside":true,"before":"one","at":"t","unseen":null,"after":"wo","goesOn":true}}"#,
        );
    }

    #[test]
    fn how_it_differs() {
        pin(&HowItDiffersDto::OpeningMark, r#"{"kind":"openingMark"}"#);
        pin(&HowItDiffersDto::TextEnds, r#"{"kind":"textEnds"}"#);
        pin(
            &HowItDiffersDto::MissingSpace {
                space: "a space".into(),
            },
            r#"{"kind":"missingSpace","space":"a space"}"#,
        );
        for (how, kind) in [
            (
                HowItDiffersDto::LookAlike {
                    quoted: "a hyphen".into(),
                    actual: "an em dash".into(),
                },
                "lookAlike",
            ),
            (
                HowItDiffersDto::Characters {
                    quoted: "a hyphen".into(),
                    actual: "an em dash".into(),
                },
                "characters",
            ),
        ] {
            pin(
                &how,
                &format!(r#"{{"kind":"{kind}","quoted":"a hyphen","actual":"an em dash"}}"#),
            );
        }
    }
}
