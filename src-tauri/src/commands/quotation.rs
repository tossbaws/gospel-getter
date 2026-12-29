//! Check a quote (`check_quotation`): whether a pasted text is, character
//! for character, in one passage of one translation, and if it isn't, where
//! it first departs from it. The comparison is core's (`domain::quotation`),
//! the one `gospel-getter-cli`'s `verify_quote` makes; `quotation_cases` holds
//! the two to the same answers.
//!
//! The quotation is the reader's own text: it's never logged (see
//! `log_file`), kept or sent anywhere, and nowhere else is searched for it.

use anyhow::Context;

use super::{AppState, book_name, failed};
use crate::db::Translation;
use crate::domain::passage::{chapter_numbering_notice, numbering_notice};
use crate::domain::query::{self, Interpretation, PassageRef};
use crate::domain::quotation::{
    JoinedVerses, MAX_QUOTE_CHARS, QuoteStatus, shown_difference, verbatim,
};
use crate::passage_reference::passage_reference;
// Shared with the page, which reads them whole (see shared/wire.rs).
pub use crate::wire::{
    CheckedPassageDto, ExcerptDto, HowItDiffersDto, QuotationDifferenceDto, QuotationDto,
};

/// Checks `quotation` against the passage `reference` names, as Go to reads
/// it, in `translation_code`.
#[tauri::command]
pub async fn check_quotation(
    state: tauri::State<'_, AppState>,
    quotation: String,
    reference: String,
    translation_code: String,
) -> Result<QuotationDto, String> {
    checked_quotation(&state, &quotation, &reference, &translation_code).await
}

/// The logic behind `check_quotation`. Only whitespace around the whole of the
/// quotation is trimmed. A quotation or a reference that can't be checked is
/// an answer, for its field; a translation that isn't there is an error.
pub async fn checked_quotation(
    state: &AppState,
    quotation: &str,
    reference: &str,
    translation_code: &str,
) -> Result<QuotationDto, String> {
    let translation = state
        .translations
        .iter()
        .find(|t| t.code == translation_code)
        .ok_or_else(|| format!("There's no translation \"{translation_code}\"."))?;
    let quote = quotation.trim();
    let characters = quote.chars().count();
    if characters == 0 {
        return Ok(QuotationDto::Empty);
    }
    if characters > MAX_QUOTE_CHARS {
        return Ok(QuotationDto::TooLong {
            characters,
            most: MAX_QUOTE_CHARS,
        });
    }
    let passage = match passage_named(state, reference) {
        Ok(passage) => passage,
        Err(message) => return Ok(QuotationDto::BadReference { message }),
    };
    let passage = read(state, translation, passage)
        .await
        .context("Failed to read a passage to check a quote against")
        .map_err(failed("That passage couldn’t be read."))?;
    let (passage, text) = match passage {
        Ok(passage) => passage,
        Err(message) => return Ok(QuotationDto::BadReference { message }),
    };
    Ok(match verbatim(quote, &text) {
        Some(QuoteStatus::Exact) => QuotationDto::Exact { passage },
        Some(_) => QuotationDto::ExactPart { passage },
        None => QuotationDto::Differs {
            difference: Box::new(shown_difference(quote, &text)),
            passage,
        },
    })
}

/// The one passage `reference` names (a book's name alone is its first
/// chapter, as `verify_quote` reads it), or why it names none.
fn passage_named(state: &AppState, reference: &str) -> Result<PassageRef, String> {
    let reference = reference.trim();
    if let Some((first, rest)) = reference.split_once([',', ';'])
        && !rest.trim().is_empty()
        && let Interpretation::Passage(first) = query::interpret(first, &state.books)
    {
        let name = book_name(state, first.book_id).unwrap_or("?");
        return Err(format!(
            "Check one passage at a time, for example {}.",
            passage_reference(name, first.chapter, first.verses)
        ));
    }
    match query::interpret(reference, &state.books) {
        Interpretation::Passage(passage) | Interpretation::TextOrBook(_, passage) => Ok(passage),
        Interpretation::InvalidReference(message) => Err(message),
        Interpretation::Empty if reference.is_empty() => {
            Err("Which passage? Try something like John 3:16.".to_string())
        }
        Interpretation::Empty | Interpretation::Text(_) => Err(format!(
            "\u{201c}{reference}\u{201d} isn’t a Bible reference. Try something like John 3:16."
        )),
    }
}

/// The passage and its real text, as Copy gives it, with a notice on any verse
/// of it `translation` doesn't number, or, when that's all of them, only the
/// notice.
async fn read(
    state: &AppState,
    translation: &Translation,
    passage: PassageRef,
) -> anyhow::Result<Result<(CheckedPassageDto, String), String>> {
    let PassageRef {
        book_id,
        chapter,
        verses,
    } = passage;
    let name = book_name(state, book_id).unwrap_or("?");
    let reference = passage_reference(name, chapter, verses);
    let in_chapter = state
        .store
        .chapter_verses(translation.id, book_id, chapter)
        .await?;
    let last = in_chapter.last().map_or(0, |v| v.verse);
    let joined = JoinedVerses::new(
        in_chapter
            .iter()
            .filter(|v| verses.is_none_or(|(start, end)| (start..=end).contains(&v.verse)))
            .map(|v| (v.verse, v.shown(&translation.code).text)),
    );
    let numbered: Vec<i64> = joined.verses.iter().map(|v| v.number).collect();
    let notice = match verses {
        Some(range) => {
            let last_anywhere = state.store.chapter_last_verse(book_id, chapter).await?;
            numbering_notice(
                name,
                &translation.name,
                chapter,
                range,
                &numbered,
                last,
                last_anywhere,
            )
        }
        None => {
            let anywhere = state
                .store
                .chapter_verses_numbered_anywhere(book_id, chapter)
                .await?;
            chapter_numbering_notice(name, &translation.name, chapter, &numbered, &anywhere, last)
        }
    };
    if numbered.is_empty() {
        return Ok(Err(notice.unwrap_or_else(|| {
            format!("{reference} isn't numbered in the {}.", translation.name)
        })));
    }
    let passage = CheckedPassageDto {
        book_id,
        chapter,
        verse_start: verses.map(|(start, _)| start),
        verse_end: verses.map(|(_, end)| end),
        reference,
        translation_code: translation.code.clone(),
        notice,
    };
    Ok(Ok((passage, joined.text)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::copy_text;
    use crate::commands::tests::app_state;
    use crate::domain::quotation::cases::quotation_cases;
    use crate::log_file::LogFile;
    use tracing_subscriber::layer::SubscriberExt;

    fn passage_of(answer: &QuotationDto) -> &CheckedPassageDto {
        match answer {
            QuotationDto::Exact { passage }
            | QuotationDto::ExactPart { passage }
            | QuotationDto::Differs { passage, .. } => passage,
            refusal => panic!("no passage: {refusal:?}"),
        }
    }

    /// The status, position and pieces `verify_quote` gives for the same
    /// quotation and reference: its own test holds it to the same cases
    /// (`the_cases_the_app_is_held_to`).
    #[tokio::test]
    async fn it_answers_as_verify_quote_does() {
        let (_db, state) = app_state("cmd_quotation_cases").await;
        for case in quotation_cases() {
            let said = format!("{} ({}, {})", case.what, case.reference, case.translation);
            let answer = checked_quotation(&state, &case.quote, case.reference, case.translation)
                .await
                .expect("an answer");
            let passage = passage_of(&answer);
            // It's checked against the passage's whole text.
            let whole =
                checked_quotation(&state, &case.text, case.reference, case.translation).await;
            assert!(
                matches!(whole, Ok(QuotationDto::Exact { .. })),
                "{said}: {whole:?}"
            );
            assert_eq!(passage.translation_code, case.translation, "{said}");
            assert_eq!(passage.notice.is_some(), case.partly_numbered, "{said}");
            let status = match &answer {
                QuotationDto::Exact { .. } => "exact",
                QuotationDto::ExactPart { .. } => "exact_part",
                _ => "differs",
            };
            assert_eq!(status, case.status, "{said}");
            let QuotationDto::Differs { difference, .. } = &answer else {
                assert_eq!(case.difference, None, "{said}");
                continue;
            };
            let expected = case.difference.expect("where it differs");
            assert_eq!(
                (difference.position, difference.word),
                (expected.position, expected.word),
                "{said}"
            );
            let from_there = |shown: &ExcerptDto| format!("{}{}", shown.at, shown.after);
            assert_eq!(from_there(&difference.quoted), expected.quoted, "{said}");
            assert_eq!(from_there(&difference.actual), expected.actual, "{said}");
        }
    }

    /// What Copy gives is exactly the passage, markup and notes left out: Psalm
    /// 119:105 in the KJV has both.
    #[tokio::test]
    async fn what_copy_gives_is_exact() {
        let (_db, state) = app_state("cmd_quotation_copy").await;
        for (code, reference, book, chapter, verses) in [
            ("kjv", "Psalm 119:105", 19, 119, Some((105, 105))),
            ("kjv", "Psalm 23", 19, 23, None),
            ("bsb", "Matthew 17:20-22", 40, 17, Some((20, 22))),
        ] {
            let (start, end) = verses.unzip();
            let copied = copy_text(&state, code, book, chapter, start, end)
                .await
                .expect("a copy")
                .formats
                .plain;
            // With whitespace around it, which goes.
            let pasted = format!("\n  {copied} \t\n");
            let answer = checked_quotation(&state, &pasted, reference, code)
                .await
                .expect("an answer");
            assert!(matches!(answer, QuotationDto::Exact { .. }), "{answer:?}");
            let passage = passage_of(&answer);
            assert_eq!((passage.book_id, passage.chapter), (book, chapter));
            assert_eq!((passage.verse_start, passage.verse_end), (start, end));
        }
    }

    /// What can't be checked says why, for its field; a book's name alone is
    /// its first chapter.
    #[tokio::test]
    async fn what_cannot_be_checked_says_why() {
        let (_db, state) = app_state("cmd_quotation_refused").await;
        let check = async |quotation: &str, reference: &str| {
            checked_quotation(&state, quotation, reference, "web")
                .await
                .expect("an answer")
        };
        assert_eq!(check(" \n\t", "John 3:16").await, QuotationDto::Empty);
        // Characters, not bytes, and only those left once it's trimmed.
        let most = "\u{2014}".repeat(MAX_QUOTE_CHARS);
        let answer = check(&format!(" {most} "), "John 3:16").await;
        assert!(matches!(answer, QuotationDto::Differs { .. }));
        assert_eq!(
            check(&format!("{most}x"), "John 3:16").await,
            QuotationDto::TooLong {
                characters: MAX_QUOTE_CHARS + 1,
                most: MAX_QUOTE_CHARS,
            }
        );
        for (reference, why) in [
            ("  ", "Which passage? Try something like John 3:16."),
            (
                "the vine",
                "\u{201c}the vine\u{201d} isn’t a Bible reference. Try something like John 3:16.",
            ),
            (
                "John 22:1",
                "No such chapter or verse: John 22. John has 21 chapters.",
            ),
            (
                "John 3:16; Romans 5:8",
                "Check one passage at a time, for example John 3:16.",
            ),
            (
                "jn 3:16-17, 20",
                "Check one passage at a time, for example John 3:16\u{2013}17.",
            ),
            (
                "John 3:99",
                "John 3:99 isn't numbered in the World English Bible \u{2014} John 3 ends at \
                 verse 36 there.",
            ),
        ] {
            assert_eq!(
                check("x", reference).await,
                QuotationDto::BadReference {
                    message: why.to_string()
                },
                "{reference:?}"
            );
        }
        let answer = check("x", "John").await;
        assert_eq!(passage_of(&answer).reference, "John 1");
        assert_eq!(
            checked_quotation(&state, "x", "John 3:16", "niv").await,
            Err("There's no translation \"niv\".".to_string())
        );
    }

    /// A failure's log line says what went wrong, never the quotation.
    #[tokio::test]
    async fn the_log_never_holds_the_quotation() {
        const SENTINEL: &str = "zzquotationzz";
        let (db, state) = app_state("cmd_quotation_log").await;
        state.store.close().await;
        let dir = db.path().with_file_name("logs");
        let log = LogFile::new(crate::log_file::MAX_LOG_BYTES, crate::log_file::LOG_FILES);
        log.open_in(&dir).expect("open the log");
        let subscriber = tracing_subscriber::registry().with(
            tracing_subscriber::fmt::layer()
                .with_writer(log.clone())
                .with_ansi(false),
        );
        let answer = {
            let _logging = tracing::subscriber::set_default(subscriber);
            // Failed once before the cache is rebuilt: see search.rs's test of
            // its log.
            let _ = checked_quotation(&state, SENTINEL, "John 3:16", "web").await;
            tracing::callsite::rebuild_interest_cache();
            checked_quotation(&state, SENTINEL, "John 3:16", "web").await
        };
        assert_eq!(answer, Err("That passage couldn’t be read.".to_string()));
        let logged = std::fs::read_to_string(dir.join("gospel-getter.log")).expect("the log");
        assert!(logged.contains("Failed to read a passage"), "{logged}");
        assert!(!logged.contains(SENTINEL), "{logged}");
    }
}
