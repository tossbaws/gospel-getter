//! `verify_quote`: whether a quotation is, character for character, in the real
//! text of one translation, so an agent can check its own quoting (B3, B4).
//!
//! The real text is what `get_passage` gives: the clean text the app's Copy
//! gives (F1), a passage's verses joined by one space. Nothing here edits it,
//! and only the quote's own ends are trimmed. Case, punctuation, the style of
//! an apostrophe and every space inside the quote all count. The comparison is
//! core's `domain::quotation`, which the app's Check a quotation makes too.
//!
//! A phrase search only suggests where to look: it folds case and punctuation,
//! so it can't say a quote is there. Only [`verbatim`] and
//! [`JoinedVerses::places_of`], which compare characters, can.

use anyhow::bail;
use clap::Args;
use gospel_getter_core::db::{self, Translation};
use gospel_getter_core::domain::query::SearchQuery;
use gospel_getter_core::domain::quotation::{
    JoinedVerses, MAX_QUOTE_CHARS, QuoteDifference, QuoteStatus, first_difference, verbatim,
};
use gospel_getter_core::passage_reference::passage_reference;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

use super::{Library, OPEN_THE_APP};

/// The most verses one phrase search suggests, and places a quote is said to be.
const MAX_CANDIDATES: u32 = 200;
/// How many of a quote's words make a phrase to search for.
const PHRASE_WORDS: usize = 8;
/// How many of a quote's words a phrase may start at.
const PHRASE_STARTS: usize = 32;

/// Arguments of `verify_quote`.
#[derive(Debug, Clone, Args, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VerifyQuoteArgs {
    /// The quotation. Compared character for character: only whitespace around the whole of it is trimmed.
    pub text: String,
    /// The one passage it should be in, as the app's Go to reads it: "John 3:16", "John 3:16-18" or "Psalm 23". Default: find it by phrase search.
    #[arg(long)]
    pub reference: Option<String>,
    /// A translation's code, such as kjv, bsb or web. Default: the one the reader last read. No other translation is looked in.
    #[arg(long)]
    pub translation: Option<String>,
}

/// A passage that has a quote, character for character.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct QuotePlace {
    pub reference: String,
    pub text: String,
}

/// The answer of `verify_quote`.
#[derive(Debug, Serialize)]
pub struct VerifyQuoteOut {
    pub status: QuoteStatus,
    /// The code of the one translation looked in.
    pub translation: String,
    /// The passage checked or found, as `get_passage` names it. None when
    /// `not_found`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    /// That passage's real text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// All of this in one plain sentence or two, for a person.
    pub message: String,
    /// Where the quote departs from `text`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub difference: Option<QuoteDifference>,
    /// Where it is instead (`elsewhere`), or every place it is when no
    /// reference was given and it's in more than one.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub found_at: Vec<QuotePlace>,
    /// What `get_passage` says of the reference given: which of its verses
    /// this translation doesn't number. Only with a reference, and only when
    /// it names one; `text` is the verses it does number, and the message
    /// ends with this.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notice: Option<String>,
    /// False when the search was cut short: the quote's words are in more
    /// verses than were read, so it may be in places not given, and the
    /// message says so. Left out (true) otherwise.
    #[serde(skip_serializing_if = "is_true")]
    pub complete: bool,
}

/// Whether a flag is set: [`VerifyQuoteOut::complete`] is only given when it isn't.
fn is_true(flag: &bool) -> bool {
    *flag
}

/// What a search for a quote came to.
#[derive(Debug, Default)]
struct Search {
    /// Where it is, character for character, in Bible order.
    places: Vec<QuotePlace>,
    /// The first verse with the quote's first words, if any: book, chapter
    /// and verse. It may only have those words in another case or punctuation.
    closest: Option<(i64, i64, i64)>,
    /// Not every place it could be was seen: the quote's words are in more
    /// verses than were read, in a way that could have hidden it (see
    /// [`may_have_missed`]), or it's in more places than are given.
    cut_short: bool,
}

impl Library {
    pub(super) async fn verify_quote(
        &self,
        args: VerifyQuoteArgs,
    ) -> anyhow::Result<VerifyQuoteOut> {
        let quote = args.text.trim();
        check_length(quote)?;
        let translation = self.translation(args.translation.as_deref()).await?;
        match args.reference.as_deref() {
            Some(reference) => self.check_at(translation, quote, reference).await,
            None => self.look_for(translation, quote).await,
        }
    }

    /// Whether the passage `reference` names has the quote, and if it hasn't,
    /// where the quote departs from it and where else the quote is. A passage
    /// that has it needs no search, so no search index.
    async fn check_at(
        &self,
        translation: &Translation,
        quote: &str,
        reference: &str,
    ) -> anyhow::Result<VerifyQuoteOut> {
        let passage = self.passage_in(translation, reference).await?;
        let joined = JoinedVerses::new(passage.verses.into_iter().map(|v| (v.verse, v.text)));
        let checked = QuotePlace {
            reference: passage.reference,
            text: joined.text,
        };
        let notice = passage.notice;
        if let Some(status) = verbatim(quote, &checked.text) {
            let found = held(status, translation, checked, Vec::new(), false);
            return Ok(with_notice(found, notice));
        }
        let search = self.search_for(translation, quote).await?;
        let difference = first_difference(quote, &checked.text);
        let label = label_of(translation);
        let reference = &checked.reference;
        let (status, message) = match search.places.first() {
            Some(first) => (
                QuoteStatus::Elsewhere,
                format!(
                    "This isn't in {reference} in the {label} as quoted, but it is in {}.{}{}",
                    first.reference,
                    more_places(&search.places, search.cut_short),
                    look_alike_sentence(&difference),
                ),
            ),
            None => (
                QuoteStatus::Differs,
                format!(
                    "This differs from {reference} in the {label} at word {}, character {}.{}{}",
                    difference.word,
                    difference.position,
                    not_all_checked(search.cut_short),
                    look_alike_sentence(&difference),
                ),
            ),
        };
        let answer = VerifyQuoteOut {
            status,
            translation: translation.code.clone(),
            reference: Some(checked.reference),
            text: Some(checked.text),
            message,
            difference: Some(difference),
            found_at: search.places,
            notice: None,
            complete: !search.cut_short,
        };
        Ok(with_notice(answer, notice))
    }

    /// Where the quote is, given no reference: a place that has it, the whole
    /// of one before a part of one, else the first verse with its words if
    /// there is one, said to be no match, else nowhere.
    async fn look_for(
        &self,
        translation: &Translation,
        quote: &str,
    ) -> anyhow::Result<VerifyQuoteOut> {
        if quote_words(quote).is_empty() {
            bail!("There are no words in that to look for. Give a reference to check it against.");
        }
        let search = self.search_for(translation, quote).await?;
        let best = search.places.iter().find(|place| place.text == quote);
        if let Some(place) = best.or(search.places.first())
            && let Some(status) = verbatim(quote, &place.text)
        {
            let all = if search.places.len() > 1 {
                search.places.clone()
            } else {
                Vec::new()
            };
            return Ok(held(
                status,
                translation,
                place.clone(),
                all,
                search.cut_short,
            ));
        }
        let label = label_of(translation);
        if let Some((book_id, chapter, verse)) = search.closest {
            let joined = self.joined_chapter(translation, book_id, chapter).await?;
            let name = &self.book(book_id)?.name;
            if let Some((verses, text)) = joined.window_from(verse, quote.chars().count()) {
                let reference = passage_reference(name, chapter, Some(verses));
                let difference = first_difference(quote, text);
                let closest = if verses.0 == verses.1 {
                    format!("The closest verse is {reference}")
                } else {
                    format!("The closest verses are {reference}")
                };
                return Ok(VerifyQuoteOut {
                    status: QuoteStatus::Differs,
                    translation: translation.code.clone(),
                    message: format!(
                        "This isn't in the {label} as quoted. {closest}, not a match: it differs \
                         at word {}, character {}.{}{}",
                        difference.word,
                        difference.position,
                        not_all_checked(search.cut_short),
                        look_alike_sentence(&difference),
                    ),
                    reference: Some(reference),
                    text: Some(text.to_string()),
                    difference: Some(difference),
                    found_at: Vec::new(),
                    notice: None,
                    complete: !search.cut_short,
                });
            }
        }
        let message = if search.cut_short {
            format!(
                "This wasn't found in the {label} as quoted, but its words are too common to \
                 check every verse. Give a reference to check it there."
            )
        } else {
            format!("This text isn't in the {label} as quoted.")
        };
        Ok(VerifyQuoteOut {
            status: QuoteStatus::NotFound,
            translation: translation.code.clone(),
            reference: None,
            text: None,
            message,
            difference: None,
            found_at: Vec::new(),
            notice: None,
            complete: !search.cut_short,
        })
    }

    /// Where the quote is in this translation: every place, by phrase search,
    /// then reading each chapter a search suggests. Every phrase is searched
    /// for, not only until one leads to the quote: a place one phrase finds,
    /// another can't, as when a verse ends among its words (the quote in one
    /// verse and across two, say). Each chapter is read once, and a place
    /// found again is the same place; `places` are in Bible order.
    ///
    /// Bounded: at most one search of [`MAX_CANDIDATES`] verses for each of the
    /// phrases (each different phrase once), and once more than
    /// `MAX_CANDIDATES` places are known it stops, keeping the first of them,
    /// and says it hasn't seen them all (`cut_short`).
    async fn search_for(&self, translation: &Translation, quote: &str) -> anyhow::Result<Search> {
        if !db::search::search_index_is_current(&self.pool, translation.id).await? {
            bail!("The search index isn't built yet. {OPEN_THE_APP}");
        }
        let words = quote_words(quote);
        let limit = i64::from(MAX_CANDIDATES);
        let mut search = Search::default();
        // By book, chapter and verses: Bible order, each place once.
        let mut places = BTreeMap::new();
        let mut searched = HashSet::new();
        let mut chapters_read = HashSet::new();
        let mut too_common = HashSet::new();
        let mut too_many = false;
        for phrase in phrases_of(&words) {
            // Repeated words make the same phrase more than once.
            let first = searched.is_empty();
            if !searched.insert(phrase) {
                continue;
            }
            let query = SearchQuery {
                words: Vec::new(),
                phrases: vec![phrase.to_vec()],
            };
            let (total, hits) =
                db::search::search_verses(&self.pool, translation.id, &query, limit, 0).await?;
            if first {
                search.closest = hits
                    .first()
                    .map(|hit| (hit.book_id, hit.chapter, hit.verse));
            }
            if total > limit {
                too_common.insert(phrase);
            }
            for hit in hits {
                if !chapters_read.insert((hit.book_id, hit.chapter)) {
                    continue;
                }
                let joined = self
                    .joined_chapter(translation, hit.book_id, hit.chapter)
                    .await?;
                let name = &self.book(hit.book_id)?.name;
                for (verses, text) in joined.places_of(quote) {
                    places
                        .entry((hit.book_id, hit.chapter, verses))
                        .or_insert_with(|| QuotePlace {
                            reference: passage_reference(name, hit.chapter, Some(verses)),
                            text: text.to_string(),
                        });
                }
            }
            if places.len() > MAX_CANDIDATES as usize {
                too_many = true;
                break;
            }
        }
        search.places = places.into_values().take(MAX_CANDIDATES as usize).collect();
        search.cut_short = too_many || may_have_missed(&words, &too_common);
        Ok(search)
    }

    /// A chapter's clean text, as `get_passage` gives it.
    async fn joined_chapter(
        &self,
        translation: &Translation,
        book_id: i64,
        chapter: i64,
    ) -> anyhow::Result<JoinedVerses> {
        let verses = db::get_chapter_verses(&self.pool, translation.id, book_id, chapter).await?;
        Ok(JoinedVerses::new(
            verses
                .iter()
                .map(|v| (v.verse, v.shown(&translation.code).text)),
        ))
    }
}

/// The answer for a passage that has the quote.
fn held(
    status: QuoteStatus,
    translation: &Translation,
    place: QuotePlace,
    found_at: Vec<QuotePlace>,
    cut_short: bool,
) -> VerifyQuoteOut {
    let label = label_of(translation);
    let QuotePlace { reference, text } = place;
    let what = if status == QuoteStatus::Exact {
        format!("This is exactly {reference} in the {label}.")
    } else {
        format!("This is an exact part of {reference} in the {label}.")
    };
    VerifyQuoteOut {
        status,
        translation: translation.code.clone(),
        message: format!("{what}{}", more_places(&found_at, cut_short)),
        reference: Some(reference),
        text: Some(text),
        difference: None,
        found_at,
        notice: None,
        complete: !cut_short,
    }
}

/// `answer`, with what `get_passage` said of its reference, if anything: in
/// its own field, and as the message's last sentence.
fn with_notice(mut answer: VerifyQuoteOut, notice: Option<String>) -> VerifyQuoteOut {
    if let Some(notice) = &notice {
        answer.message = format!("{} {notice}", answer.message);
    }
    answer.notice = notice;
    answer
}

/// How a translation is named in a message: "KJV".
fn label_of(translation: &Translation) -> String {
    translation.code.to_uppercase()
}

/// What a message adds when a quote is in several places, or may be: when
/// not every verse with its words was read, one place found (or none listed)
/// isn't said to be the only one.
fn more_places(places: &[QuotePlace], cut_short: bool) -> String {
    let count = places.len();
    match (count, cut_short) {
        (0 | 1, false) => String::new(),
        (0 | 1, true) => " Its words are too common to check every verse, so it may be in other \
                          places too. Give a reference to check it at one place."
            .to_string(),
        (_, false) => format!(" It's in {count} places; found_at lists them."),
        (_, true) => format!(" It's in at least {count} places; found_at lists those."),
    }
}

/// What a message adds when not every verse with the quote's words was read.
fn not_all_checked(cut_short: bool) -> String {
    if cut_short {
        format!(" Its words are in more than {MAX_CANDIDATES} verses, and not all were checked.")
    } else {
        String::new()
    }
}

/// What a message ends with when the characters at a difference only look alike.
fn look_alike_sentence(difference: &QuoteDifference) -> String {
    difference
        .note
        .as_ref()
        .map_or_else(String::new, |note| format!(" {note}"))
}

/// Refuse what can't be checked.
fn check_length(quote: &str) -> anyhow::Result<()> {
    if quote.is_empty() {
        bail!("There's nothing to check: the quotation is empty.");
    }
    let chars = quote.chars().count();
    if chars > MAX_QUOTE_CHARS {
        bail!("That's {chars} characters; at most {MAX_QUOTE_CHARS} per quotation. Split it.");
    }
    Ok(())
}

/// The words of a quote that matter to a search, lowercased: runs of letters
/// and digits, as the search box and the index split them.
fn quote_words(quote: &str) -> Vec<String> {
    quote
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .take(PHRASE_STARTS + PHRASE_WORDS)
        .map(str::to_lowercase)
        .collect()
}

/// The phrases to search for. First the quote's leading words. The index is by
/// verse, so if a verse ends among those they aren't side by side in any one
/// verse, and a verse with them isn't all there is to find: then as many words
/// from each later start, and last the shorter runs of the leading words,
/// longest first, down to one word in a quote short enough for it to tell.
fn phrases_of(words: &[String]) -> impl Iterator<Item = &[String]> {
    let leading = words.len().min(PHRASE_WORDS);
    let first = (leading > 0).then(|| &words[..leading]);
    let later = words.windows(PHRASE_WORDS).skip(1).take(PHRASE_STARTS - 1);
    let shortest = if words.len() > PHRASE_WORDS { 3 } else { 1 };
    let shorter = (shortest..leading)
        .rev()
        .flat_map(move |length| words[..leading].windows(length));
    first.into_iter().chain(later).chain(shorter)
}

/// Whether a phrase too common to read all of could have hidden the quote: its
/// own leading words; or, in a quote short enough for every split to have been
/// tried, the words either side of the end of a verse, with neither side read in
/// full. Had either been, the chapter with the quote would have been read.
fn may_have_missed(words: &[String], too_common: &HashSet<&[String]>) -> bool {
    let leading = &words[..words.len().min(PHRASE_WORDS)];
    too_common.contains(leading)
        || (words.len() <= PHRASE_WORDS
            && (1..words.len()).any(|split| {
                too_common.contains(&words[..split]) && too_common.contains(&words[split..])
            }))
}

#[cfg(test)]
mod tests;
