//! Whether a quotation is, character for character, in a passage's real text,
//! and if it isn't, where it first departs from it: the one comparison behind
//! `gospel-getter-cli`'s `verify_quote` and the app's Check a quote.
//!
//! The real text is the clean text the app's Copy gives (`Verse::shown`), a
//! passage's verses joined by one space ([`JoinedVerses`]). Nothing here edits
//! it, and nothing here folds or trims a quotation: case, punctuation, the
//! style of an apostrophe and every space inside it all count. A caller trims
//! only the whitespace around the whole of it.

use serde::Serialize;
use unicode_properties::{GeneralCategory, GeneralCategoryGroup, UnicodeGeneralCategory};

use crate::wire::{ExcerptDto, HowItDiffersDto, QuotationDifferenceDto};

/// The longest quotation checked, in characters.
pub const MAX_QUOTE_CHARS: usize = 10_000;
/// How much of the quote and the real text a difference shows, in characters.
const SHOWN_CHARS: usize = 40;

/// What a quote was found to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QuoteStatus {
    /// The whole of the passage, character for character.
    Exact,
    /// A contiguous part of the passage, character for character.
    ExactPart,
    /// Not in the passage: the difference says where it first departs.
    Differs,
    /// Not in the passage given, but character for character in others.
    Elsewhere,
    /// Not in this translation as quoted.
    NotFound,
}

/// Where a quote first departs from a passage.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct QuoteDifference {
    /// Which character of the quote, from 1, counting characters, not bytes.
    pub position: usize,
    /// Which word of the quote it's in, from 1. A space counts to the word
    /// before it.
    pub word: usize,
    /// The quote from that character, up to 40 characters of it.
    pub quoted: String,
    /// The real text from the same point, up to 40 characters of it: empty
    /// where the quote runs on past the end of the text.
    pub actual: String,
    /// When the two characters there only look alike, what each one is. It only
    /// explains the difference: they are still different characters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// A verse of a [`JoinedVerses`]: its number, and its bytes in the text.
#[derive(Debug)]
pub struct JoinedVerse {
    pub number: i64,
    pub start: usize,
    pub end: usize,
}

/// Consecutive verses' text, joined by one space, knowing which verse is where.
#[derive(Debug, Default)]
pub struct JoinedVerses {
    pub text: String,
    pub verses: Vec<JoinedVerse>,
}

impl JoinedVerses {
    /// `verses`, each its number and its clean text (`Verse::shown`), in order.
    pub fn new(verses: impl IntoIterator<Item = (i64, String)>) -> Self {
        let mut joined = Self::default();
        for (number, text) in verses {
            if !joined.verses.is_empty() {
                joined.text.push(' ');
            }
            let start = joined.text.len();
            joined.text.push_str(&text);
            joined.verses.push(JoinedVerse {
                number,
                start,
                end: joined.text.len(),
            });
        }
        joined
    }

    /// Each place `quote` (not empty, no whitespace at its ends) is, character
    /// for character, even across verses: the verses it's in, first and last,
    /// and their whole text.
    pub fn places_of(&self, quote: &str) -> Vec<((i64, i64), &str)> {
        let mut places: Vec<((i64, i64), &str)> = self
            .text
            .char_indices()
            .filter(|&(at, _)| self.text[at..].starts_with(quote))
            .filter_map(|(at, _)| {
                let starting_by = |limit: usize| self.verses.iter().rfind(|v| v.start <= limit);
                let first = starting_by(at)?;
                let last = starting_by(at + quote.len().checked_sub(1)?)?;
                let text = &self.text[first.start..last.end];
                Some(((first.number, last.number), text))
            })
            .collect();
        places.dedup();
        places
    }

    /// The verses from `verse` on, as many as it takes to be at least `chars`
    /// characters long, or all of them if they aren't: the first and last
    /// verses, and their whole text.
    pub fn window_from(&self, verse: i64, chars: usize) -> Option<((i64, i64), &str)> {
        let at = self.verses.iter().position(|v| v.number == verse)?;
        let verses = &self.verses[at..];
        let first = verses.first()?;
        let last = verses
            .iter()
            .find(|v| self.text[first.start..v.end].chars().count() >= chars)
            .or(verses.last())?;
        Some((
            (first.number, last.number),
            &self.text[first.start..last.end],
        ))
    }
}

/// How a quote stands to a passage's text, if it's there at all: the promise of
/// the comparison, in characters, with nothing folded and nothing trimmed.
pub fn verbatim(quote: &str, text: &str) -> Option<QuoteStatus> {
    if quote == text {
        Some(QuoteStatus::Exact)
    } else if text.contains(quote) {
        Some(QuoteStatus::ExactPart)
    } else {
        None
    }
}

/// How many characters two runs share from their start.
fn common_prefix(a: &[char], b: &[char]) -> usize {
    a.iter().zip(b).take_while(|(x, y)| x == y).count()
}

/// Which word the character at `position` (from 1) of `quote` is in, from 1.
fn word_at(quote: &[char], position: usize) -> usize {
    let mut words = 0;
    let mut in_word = false;
    for c in quote.iter().take(position) {
        if c.is_whitespace() {
            in_word = false;
        } else if !in_word {
            in_word = true;
            words += 1;
        }
    }
    words
}

/// The apostrophes and single quotes that can pass for one another.
const APOSTROPHES: [char; 4] = ['\'', '\u{2018}', '\u{2019}', '\u{2bc}'];
/// The double quotes that can pass for one another.
const DOUBLE_QUOTES: [char; 3] = ['"', '\u{201c}', '\u{201d}'];
/// The hyphens and dashes that can pass for one another.
const DASHES: [char; 6] = [
    '-', '\u{2010}', '\u{2011}', '\u{2013}', '\u{2014}', '\u{2212}',
];

/// Whether two different characters can pass for one another on a page.
fn look_alike(a: char, b: char) -> bool {
    let of_a_kind = |kind: &[char]| kind.contains(&a) && kind.contains(&b);
    a != b
        && ((a.is_whitespace() && b.is_whitespace())
            || of_a_kind(&APOSTROPHES)
            || of_a_kind(&DOUBLE_QUOTES)
            || of_a_kind(&DASHES))
}

/// What to call one of the characters [`look_alike`] takes in, in a sentence.
fn name_of(c: char) -> &'static str {
    match c {
        ' ' => "a space",
        '\u{a0}' => "a no-break space",
        '\t' => "a tab",
        '\n' => "a newline",
        '\r' => "a carriage return",
        '\u{2002}' => "an en space",
        '\u{2003}' => "an em space",
        '\u{2009}' => "a thin space",
        '\u{200a}' => "a hair space",
        '\u{202f}' => "a narrow no-break space",
        '\u{3000}' => "an ideographic space",
        '\'' => "an apostrophe",
        '\u{2018}' => "a left single quotation mark",
        '\u{2019}' => "a right single quotation mark",
        '\u{2bc}' => "a modifier letter apostrophe",
        '"' => "a straight double quotation mark",
        '\u{201c}' => "a left double quotation mark",
        '\u{201d}' => "a right double quotation mark",
        '-' => "a hyphen",
        '\u{2010}' => "a Unicode hyphen",
        '\u{2011}' => "a non-breaking hyphen",
        '\u{2013}' => "an en dash",
        '\u{2014}' => "an em dash",
        '\u{2212}' => "a minus sign",
        _ => "a whitespace character",
    }
}

/// The sentence for a quote's character and the text's at a difference, when
/// they only look alike.
fn look_alike_note(quoted: char, actual: char) -> Option<String> {
    look_alike(quoted, actual).then(|| {
        format!(
            "The text has {} (U+{:04X}) where the quote has {} (U+{:04X}).",
            name_of(actual),
            u32::from(actual),
            name_of(quoted),
            u32::from(quoted),
        )
    })
}

/// Where `quote`, which isn't in `text`, first departs from it. It's aligned at
/// the place in `text` that shares the most with its start; of places that
/// share as much, the earliest where the characters at the difference only look
/// alike, so its note is given (the quote's "the LORD’S" against "unto the
/// LORD; … the LORD'S", Exodus 9:29), else the earliest. But a place that
/// doesn't get through the quote's first word has only a few letters in common
/// with it, so then it's the start of the text. In characters throughout, so
/// nothing is cut inside one. Only what's reported depends on this: the verdict
/// is the comparison's ([`verbatim`]).
pub fn first_difference(quote: &str, text: &str) -> QuoteDifference {
    let quote: Vec<char> = quote.chars().collect();
    let text: Vec<char> = text.chars().collect();
    let (start, common) = alignment(&quote, &text);
    difference_at(&quote, &text, start, common)
}

/// Where in `text` [`first_difference`] aligns `quote`, and how many
/// characters the two share from there.
fn alignment(quote: &[char], text: &[char]) -> (usize, usize) {
    let looks_alike_at = |start: usize, common: usize| {
        quote
            .get(common)
            .zip(text.get(start + common))
            .is_some_and(|(&quoted, &actual)| look_alike(quoted, actual))
    };
    let (mut start, mut common) = (0, 0);
    for at in 0..text.len() {
        let shared = common_prefix(quote, &text[at..]);
        let tie_with_a_note = shared == common
            && shared > 0
            && !looks_alike_at(start, common)
            && looks_alike_at(at, shared);
        if shared > common || tie_with_a_note {
            (start, common) = (at, shared);
        }
    }
    let first_word = quote.iter().take_while(|c| !c.is_whitespace()).count();
    if common < first_word {
        (start, common) = (0, common_prefix(quote, text));
    }
    (start, common)
}

/// The difference `common` characters into `quote`, aligned at `start` in
/// `text`.
fn difference_at(quote: &[char], text: &[char], start: usize, common: usize) -> QuoteDifference {
    let position = common + 1;
    QuoteDifference {
        position,
        word: word_at(quote, position),
        quoted: quote[common..].iter().take(SHOWN_CHARS).collect(),
        actual: text[start + common..].iter().take(SHOWN_CHARS).collect(),
        note: quote
            .get(common)
            .zip(text.get(start + common))
            .and_then(|(&quoted, &actual)| look_alike_note(quoted, actual)),
    }
}

/// [`first_difference`], as the app's Check a quote shows it: the same
/// position and the same pieces of the two texts, with a little of what comes
/// before them, and what the difference is.
pub fn shown_difference(quote: &str, text: &str) -> QuotationDifferenceDto {
    let quote: Vec<char> = quote.chars().collect();
    let text: Vec<char> = text.chars().collect();
    let (start, common) = alignment(&quote, &text);
    let QuoteDifference { position, word, .. } = difference_at(&quote, &text, start, common);
    QuotationDifferenceDto {
        position,
        word,
        how: how_it_differs(&quote[common..], &text[start + common..], common == 0),
        quoted: excerpt(&quote, 0, common),
        actual: excerpt(&text, start, start + common),
    }
}

/// `chars` around `at`, from `start` at the earliest: up to [`SHOWN_CHARS`]
/// before it, from the start of a word if they're cut, and as many from it on.
fn excerpt(chars: &[char], start: usize, at: usize) -> ExcerptDto {
    let mut from = at.saturating_sub(SHOWN_CHARS).max(start);
    if from > start && !chars[from - 1].is_whitespace() {
        // Cut inside a word: the rest of it goes.
        let cut = &chars[from..at];
        from += cut
            .iter()
            .position(|c| c.is_whitespace())
            .map_or(0, |space| space + 1);
    }
    let end = chars.len().min(at + SHOWN_CHARS);
    let marked = chars.get(at).copied();
    ExcerptDto {
        starts_inside: from > 0,
        before: chars[from..at].iter().collect(),
        at: marked.map(String::from).unwrap_or_default(),
        unseen: marked.filter(|&c| leaves_no_mark(c)).map(name_in_words),
        after: chars[end.min(at + 1)..end].iter().collect(),
        goes_on: end < chars.len(),
    }
}

/// What the difference is between a quotation and the text from where the two
/// part; `at_start`, that's the quotation's first character.
fn how_it_differs(quote: &[char], text: &[char], at_start: bool) -> HowItDiffersDto {
    let (Some(&quoted), Some(&actual)) = (quote.first(), text.first()) else {
        // A quotation the text lacks never ends first: all of it would be there.
        return HowItDiffersDto::TextEnds;
    };
    let past_space = |chars: &[char]| chars.iter().find(|c| !c.is_whitespace()).copied();
    if at_start && is_quotation_mark(quoted) && !is_quotation_mark(actual) {
        HowItDiffersDto::OpeningMark
    } else if quoted.is_whitespace() && past_space(quote) == Some(actual) {
        HowItDiffersDto::ExtraSpace {
            space: name_in_words(quoted),
        }
    } else if actual.is_whitespace() && past_space(text) == Some(quoted) {
        HowItDiffersDto::MissingSpace {
            space: name_in_words(actual),
        }
    } else if quoted.to_lowercase().eq(actual.to_lowercase()) {
        // A screen reader says "L" and "l" alike.
        let sized = |c: char| {
            let size = if c.is_uppercase() { "capital" } else { "small" };
            format!("{size} {}", name_in_words(c))
        };
        HowItDiffersDto::Characters {
            quoted: sized(quoted),
            actual: sized(actual),
        }
    } else {
        HowItDiffersDto::Characters {
            quoted: name_in_words(quoted),
            actual: name_in_words(actual),
        }
    }
}

/// A mark that can open a quotation.
fn is_quotation_mark(c: char) -> bool {
    APOSTROPHES.contains(&c)
        || DOUBLE_QUOTES.contains(&c)
        || matches!(
            c,
            '\u{ab}' | '\u{bb}' | '\u{201a}' | '\u{201b}' | '\u{201e}' | '\u{2039}' | '\u{203a}'
        )
}

/// Whether `c` on its own shows nothing: whitespace, a control or format
/// character (a zero-width space, say), or a combining mark, which only
/// changes the character before it.
fn leaves_no_mark(c: char) -> bool {
    c.is_whitespace() || is_invisible(c) || c.general_category_group() == GeneralCategoryGroup::Mark
}

fn is_invisible(c: char) -> bool {
    matches!(
        c.general_category(),
        GeneralCategory::Control | GeneralCategory::Format
    )
}

/// What to call any character to a reader of the app: in words where it's a
/// mark a screen reader may pass over in silence, else itself in quotes. The
/// quote marks and apostrophes have plainer names than [`name_of`]'s, which
/// are in `verify_quote`'s answers and stay as they are. A pasted line break
/// is a line break, whichever character it is.
fn name_in_words(c: char) -> String {
    let name = match c {
        '\n' | '\r' => "line break",
        '\'' => "straight apostrophe",
        '\u{2019}' => "curly apostrophe",
        '\u{2018}' => "opening curly single quote",
        '"' => "straight quote mark",
        '\u{201c}' => "opening curly quote mark",
        '\u{201d}' => "closing curly quote mark",
        ',' => "comma",
        '.' => "period",
        ';' => "semicolon",
        ':' => "colon",
        '?' => "question mark",
        '!' => "exclamation mark",
        '\u{2026}' => "ellipsis",
        '(' => "opening parenthesis",
        ')' => "closing parenthesis",
        '[' => "opening bracket",
        ']' => "closing bracket",
        _ if c.is_whitespace() || APOSTROPHES.contains(&c) || DASHES.contains(&c) => {
            let name = name_of(c);
            // Without its article.
            name.split_once(' ').map_or(name, |(_, name)| name)
        }
        _ if is_invisible(c) => "invisible character",
        _ if c.general_category_group() == GeneralCategoryGroup::Mark => "accent mark",
        _ => return format!("\u{201c}{c}\u{201d}"),
    };
    name.to_string()
}

#[cfg(any(test, feature = "test-support"))]
pub mod cases;
#[cfg(test)]
mod tests;
