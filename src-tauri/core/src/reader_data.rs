//! The reader's own data — bookmarks, highlights, notes, last reading
//! position and display preferences — as a portable, human-readable JSON
//! file, for moving between installs or keeping a backup.
//!
//! The file never contains Bible text, cross-references, the search index,
//! database ids or anything else the app can rebuild from its bundled data.
//! Passages are canonical coordinates (book number 1–66, chapter, inclusive
//! verse range, or one verse for a highlight) and the reading position
//! names its translation by code, so a file imports into any install that
//! has those books and translations.
//!
//! Format 2 (from v2.5.0) adds `highlights`; format 1 files, which can't
//! have them, still import exactly as before.
//!
//! Format 3 (from v2.8.0) adds notes: `notes`, each a passage and the
//! reader's plain text about it. Format 1 and 2 files, which can't have
//! them, still import exactly as before and leave the reader's notes
//! alone.
//!
//! Format 4 (from v2.26.0) adds AI-flagged findings: `findings`, each a
//! passage, the agent that found it and the reader's request (never any
//! text about the verse), and `ai_findings_enabled`, the reader's switch.
//! An export is written as format 4 only when it has findings or the switch
//! is on, and as format 3 otherwise, so a backup without findings still
//! restores in full in 2.8.0 to 2.25.x; one with findings is refused there
//! with their plain "made by a newer version" message. A format 4 export
//! always says whether the switch is on or off (2.26.0 and 2.27.0 wrote it
//! only when it was on); a format 4 file without it leaves the switch as it
//! is. Format 1 to 3 files still import exactly as before and leave the
//! findings and the switch alone.
//!
//! Display preferences are read leniently: one this version
//! doesn't know, or with a value it doesn't offer (a theme added later,
//! say), is skipped and named in `ReaderData::skipped_preferences`, and the
//! rest of the file imports. Everything else is checked strictly.
//!
//! This module is the format and its validation; reading and writing the
//! database is `db::reader_data`, and the commands (with the native file
//! pickers) are in `commands`.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::db::findings::{recover_agent, recover_request};
use crate::db::notes::normalize_body;
// The rows an import writes are the database's (`db::reader_data`); named
// here too, as validating a file makes them.
pub use crate::db::reader_data::{
    NewBookmark, NewHighlight, NewNote, NewPosition, NoteKey, StoredNote, notes_to_add,
};
use crate::db::{Book, Finding, HighlightColor, NewFinding, Passage, Translation};
use crate::passage_reference::passage_reference;

/// The `format` every reader-data file declares.
pub const FORMAT: &str = "gospel-getter-reader-data";
/// The newest `format_version` this version writes (when there are AI
/// findings to write, or the switch is on; otherwise `FORMAT_VERSION_3`). It
/// reads this and every older one; anything newer is refused, since it may
/// mean things this version would misread.
pub const FORMAT_VERSION: u64 = 4;
/// The third format: format 2 and notes, but no AI findings.
pub const FORMAT_VERSION_3: u64 = 3;
/// The second format: format 1 and highlights, but no notes.
pub const FORMAT_VERSION_2: u64 = 2;
/// The first format: bookmarks, reading position and preferences, but no
/// highlights or notes.
pub const FORMAT_VERSION_1: u64 = 1;
/// The suggested file-name suffix.
pub const FILE_SUFFIX: &str = ".gospel-getter.json";
/// The largest file import will read: 128 MiB, and the only limit on
/// bookmarks and highlights in a file (bookmarking, highlighting and
/// merging an import have none, so neither does importing): it refuses a
/// file that can't be an export without reading all of it. Sized so every
/// export imports again: with every verse highlighted, the notes at both
/// their limits and the AI findings at theirs, 92,611 bookmarks still fit
/// (`a_maximal_file_fits_the_size_limit` works out each record's worst
/// case). Format 2's limit was 16 MiB; it rose because the reader's notes
/// can hold far more text than every other record together. Checking a
/// file of 128 MiB briefly holds a few times that in memory, which a
/// desktop has to spare.
pub const MAX_FILE_BYTES: u64 = 128 * 1024 * 1024;
/// The most notes one file may hold: as many as the reader can keep.
pub const MAX_NOTES: usize = crate::db::notes::MAX_NOTES;
/// The most AI findings agents can save, which `MAX_FILE_BYTES` is sized
/// for. A file isn't refused for holding more (an install from before the
/// cap may have them): see `db::findings::MAX_FINDINGS`.
pub const MAX_FINDINGS: usize = crate::db::findings::MAX_FINDINGS;
/// The most characters the notes in one file may hold together: as many
/// as the reader's notes can.
pub const MAX_TOTAL_NOTE_CHARS: usize = crate::db::notes::MAX_TOTAL_NOTE_CHARS;
/// How many problems an invalid file reports before summarizing the rest.
const MAX_REPORTED_PROBLEMS: usize = 12;

/// A whole reader-data file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReaderData {
    pub format: String,
    pub format_version: u64,
    /// When the file was written (UTC, ISO 8601). Informational.
    pub exported_at: String,
    /// The Gospel Getter version that wrote it. Informational.
    pub app_version: String,
    pub reading_position: Option<PositionRecord>,
    #[serde(default)]
    pub bookmarks: Vec<BookmarkRecord>,
    /// Format 2 only. Left out when there are none, so a format 1 file
    /// written back out stays a valid format 1 file.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub highlights: Vec<HighlightRecord>,
    /// Format 3 and newer, and likewise left out when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<NoteRecord>,
    /// Format 4 only, and likewise left out when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<FindingRecord>,
    /// Format 4 only: "Let AI agents save findings", on or off. Every
    /// format 4 export writes it (2.26.0 and 2.27.0 wrote it only when it
    /// was on). Imported, it can turn the switch on or off; absent, the
    /// switch is left as it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_findings_enabled: Option<bool>,
    #[serde(default)]
    pub preferences: Preferences,
    /// The display preferences in the file that `parse` skipped, each as
    /// the reader should see it named, e.g. `theme “neon”`. Never written.
    #[serde(skip)]
    pub skipped_preferences: Vec<String>,
}

/// The last chapter read, and in which translation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PositionRecord {
    /// Translation code, e.g. `kjv`.
    pub translation: String,
    /// Canonical book number, Genesis = 1 … Revelation = 66.
    pub book: i64,
    /// The book's name, for people reading the file. If present on import,
    /// it must match `book`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub book_name: Option<String>,
    pub chapter: i64,
}

/// One bookmarked passage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BookmarkRecord {
    /// Canonical book number, Genesis = 1 … Revelation = 66.
    pub book: i64,
    /// The book's name, for people reading the file. If present on import,
    /// it must match `book`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub book_name: Option<String>,
    pub chapter: i64,
    pub verse_start: i64,
    pub verse_end: i64,
    /// When it was bookmarked (UTC, ISO 8601). Kept on import; a bookmark
    /// without one is dated when it's imported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
}

/// One highlighted verse.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HighlightRecord {
    /// Canonical book number, Genesis = 1 … Revelation = 66.
    pub book: i64,
    /// The book's name, for people reading the file. If present on import,
    /// it must match `book`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub book_name: Option<String>,
    pub chapter: i64,
    pub verse: i64,
    pub color: HighlightColor,
    /// When the verse was first highlighted, and when its color was last
    /// set (UTC, ISO 8601). Kept on import; missing ones are "now".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
}

/// One note: a passage and the reader's text about it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoteRecord {
    /// Canonical book number, Genesis = 1 … Revelation = 66.
    pub book: i64,
    /// The book's name, for people reading the file. If present on import,
    /// it must match `book`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub book_name: Option<String>,
    pub chapter: i64,
    pub verse_start: i64,
    pub verse_end: i64,
    /// Plain text (see `db::notes::normalize_body`).
    pub body: String,
    /// When the note was written, and when its text was last changed (UTC,
    /// ISO 8601). Kept on import; missing ones are "now".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
}

/// One AI-flagged finding: a passage, who found it and for which of the
/// reader's requests (see `db::findings`). No text: a finding never says
/// anything about the verse.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FindingRecord {
    /// Canonical book number, Genesis = 1 … Revelation = 66.
    pub book: i64,
    /// The book's name, for people reading the file. If present on import,
    /// it must match `book`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub book_name: Option<String>,
    pub chapter: i64,
    pub verse_start: i64,
    pub verse_end: i64,
    /// Who found it: "Claude".
    pub agent: String,
    /// What the reader asked for: "grief".
    pub request: String,
    /// When it was found (UTC, ISO 8601). Kept on import; a missing one is
    /// "now".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
}

/// Display preferences. Each is optional: a file only changes the ones it
/// names. The values are the ones Aa offers and the page keeps: the enums
/// are the saved settings' one table's (`preferences`, shared with the
/// page's Rust pieces).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preferences {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<Theme>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_size: Option<TextSize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_spacing: Option<LineSpacing>,
    /// The reading column's width. Added in 2.13; older versions skip it
    /// (2.12) or refuse the file (2.11 and older, which also refuse 2.12's
    /// themes). 2.40 and 2.41 could write `fill`, which is read as `wide`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<Width>,
    /// Verses one to a line, or flowing as prose. Added in 2.14; 2.12 and
    /// 2.13 skip it, with their notice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<Layout>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reading_mode: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compare: Option<bool>,
    /// The translation compare shows beside the one being read, once the
    /// reader has chosen one. Added in 2.15; 2.12 to 2.14 skip it, with
    /// their notice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compare_with: Option<TranslationCode>,
}

impl Preferences {
    /// Every preference's name in the file.
    pub const NAMES: [&'static str; 8] = [
        "theme",
        "text_size",
        "line_spacing",
        "width",
        "layout",
        "reading_mode",
        "compare",
        "compare_with",
    ];

    /// How many preferences are set.
    pub fn count(&self) -> usize {
        [
            self.theme.is_some(),
            self.text_size.is_some(),
            self.line_spacing.is_some(),
            self.width.is_some(),
            self.layout.is_some(),
            self.reading_mode.is_some(),
            self.compare.is_some(),
            self.compare_with.is_some(),
        ]
        .into_iter()
        .filter(|&set| set)
        .count()
    }
}

/// A bundled translation's code ("kjv", "bsb", "web"). Any other is
/// refused, so a file naming one this version doesn't have skips it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct TranslationCode(String);

impl TranslationCode {
    /// `code`, if it's a bundled translation's.
    pub fn new(code: &str) -> Option<Self> {
        crate::db::seed::source(code).map(|t| Self(t.code.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for TranslationCode {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let code = String::deserialize(deserializer)?;
        Self::new(&code).ok_or_else(|| {
            serde::de::Error::custom(format!("no translation \"{}\"", from_file(&code)))
        })
    }
}

pub use crate::preferences::{Layout, LineSpacing, TextSize, Theme, Width};

/// Why a file can't be imported, in words for the reader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportError {
    TooLarge {
        bytes: u64,
    },
    NotJson(String),
    NotReaderData,
    UnsupportedVersion(String),
    Malformed(String),
    /// The file is well-formed, but these things in it don't fit this
    /// install's Bible (or aren't valid at all).
    Invalid(Vec<String>),
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge { bytes } => write!(
                f,
                "The file is too large to be a Gospel Getter export ({} KB; the limit is {} KB).",
                bytes / 1024,
                MAX_FILE_BYTES / 1024
            ),
            Self::NotJson(detail) => write!(f, "The file isn't valid JSON ({detail})."),
            Self::NotReaderData => {
                write!(
                    f,
                    "This isn't a Gospel Getter file of bookmarks, highlights, notes and settings."
                )
            }
            Self::UnsupportedVersion(message) | Self::Malformed(message) => f.write_str(message),
            Self::Invalid(problems) => write!(
                f,
                "The file can't be imported: {} {} found.",
                problems.len(),
                if problems.len() == 1 {
                    "problem was"
                } else {
                    "problems were"
                }
            ),
        }
    }
}

impl std::error::Error for ImportError {}

impl ImportError {
    /// The individual problems, for an `Invalid` file.
    pub fn problems(&self) -> &[String] {
        match self {
            Self::Invalid(problems) => problems,
            _ => &[],
        }
    }
}

/// Parse a file's bytes: size, JSON, format and version first (so a newer
/// file gets a clear "newer version" message rather than a confusing
/// field error), then the full structure.
pub fn parse(bytes: &[u8]) -> Result<ReaderData, ImportError> {
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(ImportError::TooLarge {
            bytes: bytes.len() as u64,
        });
    }
    let value: Value = serde_json::from_slice(bytes)
        .map_err(|e| ImportError::NotJson(format!("line {}, column {}", e.line(), e.column())))?;
    if value.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err(ImportError::NotReaderData);
    }
    match value.get("format_version").and_then(Value::as_u64) {
        Some(FORMAT_VERSION) => {}
        // A format 1 to 3 file is read exactly as it always was: one that
        // names highlights (format 1), notes (formats 1 and 2) or findings
        // has a field its format doesn't define.
        Some(old @ (FORMAT_VERSION_1 | FORMAT_VERSION_2 | FORMAT_VERSION_3)) => {
            for (field, since) in [
                ("highlights", FORMAT_VERSION_2),
                ("notes", FORMAT_VERSION_3),
                ("findings", FORMAT_VERSION),
                ("ai_findings_enabled", FORMAT_VERSION),
            ] {
                if old < since && value.get(field).is_some() {
                    return Err(ImportError::Malformed(format!(
                        "The file doesn't have the expected layout: unknown field `{field}` \
                         (data format {old} has no {field})."
                    )));
                }
            }
        }
        Some(newer) if newer > FORMAT_VERSION => {
            return Err(ImportError::UnsupportedVersion(format!(
                "This file was made by a newer version of Gospel Getter (data format \
                 {newer}). This version reads format {FORMAT_VERSION}; update Gospel Getter \
                 to import it."
            )));
        }
        _ => {
            return Err(ImportError::UnsupportedVersion(format!(
                "This file's data format version isn't one this version of Gospel Getter \
                 reads (it reads formats {FORMAT_VERSION_1} to {FORMAT_VERSION})."
            )));
        }
    }
    let mut value = value;
    let skipped_preferences = value
        .get_mut("preferences")
        .map(drop_unknown_preferences)
        .unwrap_or_default();
    let mut data: ReaderData = serde_json::from_value(value).map_err(|e| {
        ImportError::Malformed(format!(
            "The file doesn't have the expected layout: {}.",
            shorten_quoted(&e.to_string())
        ))
    })?;
    data.skipped_preferences = skipped_preferences;
    Ok(data)
}

/// The longest a skipped preference's name or value is shown, in
/// characters, before it's cut short with "…".
const MAX_SHOWN_PREFERENCE_CHARS: usize = 40;

/// The longest any other string from the file (a book name, a translation
/// code, a value the layout check quotes) is shown in a problem message, in
/// characters, before it's cut short with "…".
pub const MAX_SHOWN_FILE_CHARS: usize = 80;

/// The longest the layout check's whole message is shown, in characters,
/// even after each string in it is cut short (a string can be full of the
/// quote marks the cutting goes by).
const MAX_LAYOUT_DETAIL_CHARS: usize = 400;

/// `text`, or, if it's longer than `max` characters, its first `max - 1`
/// and "…".
fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() > max {
        let cut: String = text.chars().take(max - 1).collect();
        format!("{cut}…")
    } else {
        text.to_owned()
    }
}

/// A string from the file, as a problem message shows it.
fn from_file(text: &str) -> String {
    shorten(text, MAX_SHOWN_FILE_CHARS)
}

/// serde's description of what's wrong with the file's layout, with each
/// string it quotes from the file (an `unknown variant` or field in
/// backticks, a `string "…"` in Rust's escaped quotes) cut short, then the
/// whole message.
fn shorten_quoted(message: &str) -> String {
    let mut out = String::new();
    let mut chars = message.chars();
    while let Some(open) = chars.next() {
        out.push(open);
        if open != '`' && open != '"' {
            continue;
        }
        // Up to the matching mark (in "…", one not escaped with \).
        let mut quoted = String::new();
        let mut closed = false;
        let mut escaped = false;
        for q in chars.by_ref() {
            if q == open && !escaped {
                closed = true;
                break;
            }
            escaped = open == '"' && q == '\\' && !escaped;
            quoted.push(q);
        }
        out.push_str(&from_file(&quoted));
        if closed {
            out.push(open);
        }
    }
    shorten(&out, MAX_LAYOUT_DETAIL_CHARS)
}

/// Removes from a file's `preferences` object every entry this version
/// can't apply: a name it doesn't have, or a value it doesn't offer for
/// that name. Returns them as the reader should see them named: the
/// settings this version has first, in Aa's order, then any others by
/// name. Anything but an object is left for the structural check to
/// refuse.
fn drop_unknown_preferences(preferences: &mut Value) -> Vec<String> {
    let Some(entries) = preferences.as_object_mut() else {
        return Vec::new();
    };
    let mut skipped = Vec::new();
    entries.retain(|name, value| {
        let single = Value::Object([(name.clone(), value.clone())].into_iter().collect());
        if serde_json::from_value::<Preferences>(single).is_ok() {
            return true;
        }
        let known = Preferences::NAMES.iter().position(|n| n == name);
        skipped.push((
            known.unwrap_or(Preferences::NAMES.len()),
            name.clone(),
            describe_skipped_preference(name, value),
        ));
        false
    });
    skipped.sort();
    skipped.into_iter().map(|(_, _, shown)| shown).collect()
}

/// `theme “neon”`, `text size “huge”` or `reading mode 3` for a value this
/// version doesn't offer; `“font” (not a setting in this version)` for a
/// name it doesn't have.
fn describe_skipped_preference(name: &str, value: &Value) -> String {
    let shown = |text: &str| shorten(text, MAX_SHOWN_PREFERENCE_CHARS);
    if !Preferences::NAMES.contains(&name) {
        return format!("“{}” (not a setting in this version)", shown(name));
    }
    let label = name.replace('_', " ");
    match value {
        Value::String(text) => format!("{label} “{}”", shown(text)),
        other => format!("{label} {}", shown(&other.to_string())),
    }
}

/// The notice for the reader when an import skipped display preferences,
/// naming each one; `None` when it skipped none.
pub fn skipped_preferences_notice(skipped: &[String]) -> Option<String> {
    match skipped {
        [] => None,
        [one] => Some(format!(
            "Skipped a display setting this version of Gospel Getter doesn’t know: {one}."
        )),
        many => Some(format!(
            "Skipped {} display settings this version of Gospel Getter doesn’t know: {}.",
            many.len(),
            many.join(", ")
        )),
    }
}

/// Serialize for writing: pretty-printed, with a trailing newline. A
/// serialization failure is returned, never written as an empty file.
pub fn to_file_contents(data: &ReaderData) -> Result<String, serde_json::Error> {
    pretty_json_line(data)
}

fn pretty_json_line<T: Serialize + ?Sized>(value: &T) -> Result<String, serde_json::Error> {
    let mut out = serde_json::to_string_pretty(value)?;
    out.push('\n');
    Ok(out)
}

/// A file that has passed every check against this install.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedImport {
    /// When the file says it was written, in the database's form, or empty
    /// when that isn't a timestamp ([`normalize_timestamp`]).
    pub exported_at: String,
    /// The version the file says wrote it ([`shown_app_version`]), or empty.
    pub app_version: String,
    /// De-duplicated, in the file's order.
    pub bookmarks: Vec<NewBookmark>,
    /// How many bookmarks in the file repeated another one in it.
    pub duplicates_in_file: usize,
    /// De-duplicated, in the file's order. `None` for a format 1 file,
    /// which can't hold highlights, so importing it leaves them alone.
    pub highlights: Option<Vec<NewHighlight>>,
    /// How many highlights in the file repeated a verse already in it.
    pub highlight_duplicates_in_file: usize,
    /// In the file's order, less repeats: every note with a date is kept,
    /// even two alike (see `notes_to_add`). `None` for a format 1 or 2
    /// file, which can't hold notes, so importing it leaves them alone.
    pub notes: Option<Vec<NewNote>>,
    /// How many notes in the file had no date and repeated another one in
    /// it (the same passage and text).
    pub note_duplicates_in_file: usize,
    /// In the file's order. `None` for a format 1 to 3 file, which can't
    /// hold findings, so importing it leaves them alone.
    pub findings: Option<Vec<NewFinding>>,
    /// How many of them had a request label or an agent's name today's rule
    /// refuses, so it was cleaned (`db::findings::{recover_request,
    /// recover_agent}`): one per finding, however many of its labels were.
    pub findings_tidied: usize,
    /// The file's "Let AI agents save findings", if it has one.
    pub ai_findings_enabled: Option<bool>,
    pub position: Option<NewPosition>,
    pub preferences: Preferences,
    /// The file's display preferences that were skipped (see
    /// `ReaderData::skipped_preferences`).
    pub skipped_preferences: Vec<String>,
}

/// How many of a file's `findings` merging would add to the `stored`
/// ones: each passage and request not saved yet, once. The database keeps
/// one finding per passage and request (`db::findings`), so the rest are
/// left as they are.
pub fn new_findings(findings: &[NewFinding], stored: &[Finding]) -> usize {
    let mut saved: HashSet<(Passage, &str)> = stored
        .iter()
        .map(|f| (f.passage(), f.request.as_str()))
        .collect();
    findings
        .iter()
        .filter(|f| saved.insert((f.passage, f.request.as_str())))
        .count()
}

/// Check a record's book (by number, and by name if the file gives one)
/// and chapter against this install's books. Returns the book, or the
/// problem, labelled `label` ("Bookmark 2", "Reading position").
fn check_chapter<'a>(
    label: &str,
    book_number: i64,
    book_name: &Option<String>,
    chapter: i64,
    books: &'a [Book],
) -> Result<&'a Book, String> {
    let Some(found) = books.iter().find(|b| b.id == book_number) else {
        return Err(format!("{label}: there's no book number {book_number}."));
    };
    if !name_matches(found, book_name) {
        return Err(format!(
            "{label}: book {book_number} is {}, not {}.",
            found.name,
            from_file(book_name.as_deref().unwrap_or_default())
        ));
    }
    if !(1..=found.chapter_count).contains(&chapter) {
        return Err(format!(
            "{label}: there's no {} {chapter} ({} has {} chapters).",
            found.name, found.name, found.chapter_count
        ));
    }
    Ok(found)
}

/// Check one passage in a file (a bookmark's, a note's or an AI
/// finding's, labelled `label`) against this install's books and verse
/// numbering. Returns the book and the passage's reference, e.g. "John
/// 3:16–18", or the problem.
fn check_passage_record<'a>(
    label: &str,
    (book_number, book_name, chapter, verse_start, verse_end): (
        i64,
        &Option<String>,
        i64,
        i64,
        i64,
    ),
    books: &'a [Book],
    last_verses: &HashMap<(i64, i64), i64>,
) -> Result<(&'a Book, String), String> {
    let found = check_chapter(label, book_number, book_name, chapter, books)?;
    let reference = passage_reference(&found.name, chapter, Some((verse_start, verse_end)));
    let last = last_verses.get(&(found.id, chapter)).copied().unwrap_or(0);
    if verse_start < 1 || verse_end < verse_start {
        return Err(format!("{label}: {reference} isn't a valid verse range."));
    }
    if verse_end > last {
        return Err(past_chapter_end(label, &reference, found, chapter, last));
    }
    Ok((found, reference))
}

/// Check one verse in a file (a highlight's, labelled `label`) against
/// this install's books and verse numbering. Returns the book and the
/// verse's reference, e.g. "John 3:16", or the problem.
fn check_verse_record<'a>(
    label: &str,
    (book_number, book_name, chapter, verse): (i64, &Option<String>, i64, i64),
    books: &'a [Book],
    last_verses: &HashMap<(i64, i64), i64>,
) -> Result<(&'a Book, String), String> {
    let found = check_chapter(label, book_number, book_name, chapter, books)?;
    let reference = passage_reference(&found.name, chapter, Some((verse, verse)));
    let last = last_verses.get(&(found.id, chapter)).copied().unwrap_or(0);
    if verse < 1 {
        return Err(format!("{label}: {reference} isn't a valid verse."));
    }
    if verse > last {
        return Err(past_chapter_end(label, &reference, found, chapter, last));
    }
    Ok((found, reference))
}

fn past_chapter_end(label: &str, reference: &str, book: &Book, chapter: i64, last: i64) -> String {
    format!(
        "{label}: there's no {reference}; {} {chapter} ends at verse {last}.",
        book.name
    )
}

/// A problem with a record whose passage checked out: "Note 2 (John
/// 3:1): A note can't be empty."
fn record_problem(label: &str, reference: &str, problem: impl fmt::Display) -> String {
    format!("{label} ({reference}): {problem}")
}

/// A record's date as the database keeps it (`normalize_timestamp`),
/// `None` if the file gives none, or the problem.
fn checked_date(
    label: &str,
    reference: &str,
    date: Option<&str>,
) -> Result<Option<String>, String> {
    date.map(|date| {
        normalize_timestamp(date).ok_or_else(|| {
            record_problem(
                label,
                reference,
                "its date isn't a valid UTC time like 2026-10-04T12:30:00Z.",
            )
        })
    })
    .transpose()
}

/// The records `check` accepts, in the file's order, each refused one's
/// problem added to `problems`. `check` is given the record's index, for
/// its label. What makes a record valid, and what happens to repeats, is
/// each kind's own (`validate_bookmarks` and the rest).
fn valid_records<R, T>(
    records: Vec<R>,
    problems: &mut Vec<String>,
    check: impl Fn(usize, R) -> Result<T, String>,
) -> Vec<T> {
    let mut valid = Vec::new();
    for (i, record) in records.into_iter().enumerate() {
        match check(i, record) {
            Ok(checked) => valid.push(checked),
            Err(problem) => problems.push(problem),
        }
    }
    valid
}

/// Whether a file's optional book name (if any) names `book`.
fn name_matches(book: &Book, name: &Option<String>) -> bool {
    name.as_deref()
        .is_none_or(|n| n.trim().eq_ignore_ascii_case(&book.name))
}

/// Check every passage and the reading position against this install's
/// books, translations and verse numbering (`last_verses` maps
/// `(book, chapter)` to the highest verse number any installed
/// translation has, the same rule bookmarking uses). Either everything is
/// valid, or nothing is imported and every problem (up to a limit) is
/// listed, in the order the kinds are checked here.
pub fn validate(
    data: ReaderData,
    books: &[Book],
    translations: &[Translation],
    last_verses: &HashMap<(i64, i64), i64>,
) -> Result<ValidatedImport, ImportError> {
    if data.notes.len() > MAX_NOTES {
        return Err(ImportError::Invalid(vec![format!(
            "It has {} notes; the most one file can hold is {MAX_NOTES}.",
            data.notes.len()
        )]));
    }

    let mut problems = Vec::new();
    let (bookmarks, duplicates_in_file) =
        validate_bookmarks(data.bookmarks, books, last_verses, &mut problems);
    let (highlights, highlight_duplicates_in_file) =
        validate_highlights(data.highlights, books, last_verses, &mut problems);
    let (notes, note_duplicates_in_file) =
        validate_notes(data.notes, books, last_verses, &mut problems);
    let (findings, findings_tidied) =
        validate_findings(data.findings, books, last_verses, &mut problems);
    let position = validate_position(data.reading_position, books, translations, &mut problems);

    if !problems.is_empty() {
        let extra = problems.len().saturating_sub(MAX_REPORTED_PROBLEMS);
        problems.truncate(MAX_REPORTED_PROBLEMS);
        if extra > 0 {
            problems.push(format!("…and {extra} more."));
        }
        return Err(ImportError::Invalid(problems));
    }

    Ok(ValidatedImport {
        exported_at: normalize_timestamp(&data.exported_at).unwrap_or_default(),
        app_version: shown_app_version(&data.app_version),
        bookmarks,
        duplicates_in_file,
        highlights: (data.format_version != FORMAT_VERSION_1).then_some(highlights),
        highlight_duplicates_in_file,
        notes: (data.format_version >= FORMAT_VERSION_3).then_some(notes),
        note_duplicates_in_file,
        findings: (data.format_version >= FORMAT_VERSION).then_some(findings),
        findings_tidied,
        ai_findings_enabled: data.ai_findings_enabled,
        position,
        preferences: data.preferences,
        skipped_preferences: data.skipped_preferences,
    })
}

/// A file's bookmarks: each a passage this install has, with a valid date
/// if it has one. Returns them, less repeats, and how many repeats there
/// were.
fn validate_bookmarks(
    records: Vec<BookmarkRecord>,
    books: &[Book],
    last_verses: &HashMap<(i64, i64), i64>,
    problems: &mut Vec<String>,
) -> (Vec<NewBookmark>, usize) {
    let checked = valid_records(records, problems, |i, b: BookmarkRecord| {
        let label = format!("Bookmark {}", i + 1);
        let (found, reference) = check_passage_record(
            &label,
            (b.book, &b.book_name, b.chapter, b.verse_start, b.verse_end),
            books,
            last_verses,
        )?;
        Ok(NewBookmark {
            book_id: found.id,
            chapter: b.chapter,
            verse_start: b.verse_start,
            verse_end: b.verse_end,
            created_at: checked_date(&label, &reference, b.created_at.as_deref())?,
        })
    });

    let mut bookmarks: Vec<NewBookmark> = Vec::new();
    let mut index_of: HashMap<(i64, i64, i64, i64), usize> = HashMap::new();
    let mut duplicates_in_file = 0;
    for new in checked {
        // The same passage twice: keep one, with the earliest date.
        match index_of.get(&new.coordinates()) {
            Some(&j) => {
                duplicates_in_file += 1;
                let kept = &mut bookmarks[j];
                if let Some(t) = new.created_at
                    && kept.created_at.as_ref().is_none_or(|k| &t < k)
                {
                    kept.created_at = Some(t);
                }
            }
            None => {
                index_of.insert(new.coordinates(), bookmarks.len());
                bookmarks.push(new);
            }
        }
    }
    (bookmarks, duplicates_in_file)
}

/// A file's highlights: each a verse this install has, with valid dates
/// if it has them. Returns them, less repeats, and how many repeats there
/// were.
fn validate_highlights(
    records: Vec<HighlightRecord>,
    books: &[Book],
    last_verses: &HashMap<(i64, i64), i64>,
    problems: &mut Vec<String>,
) -> (Vec<NewHighlight>, usize) {
    let mut highlights = valid_records(records, problems, |i, h: HighlightRecord| {
        let label = format!("Highlight {}", i + 1);
        let (found, reference) = check_verse_record(
            &label,
            (h.book, &h.book_name, h.chapter, h.verse),
            books,
            last_verses,
        )?;
        Ok(NewHighlight {
            book_id: found.id,
            chapter: h.chapter,
            verse: h.verse,
            color: h.color,
            created_at: checked_date(&label, &reference, h.created_at.as_deref())?,
            updated_at: checked_date(&label, &reference, h.updated_at.as_deref())?,
        })
    });

    // The same verse twice: the first one counts.
    let mut highlighted: HashSet<(i64, i64, i64)> = HashSet::new();
    let file_highlights = highlights.len();
    highlights.retain(|h| highlighted.insert(h.coordinates()));
    let highlight_duplicates_in_file = file_highlights - highlights.len();
    (highlights, highlight_duplicates_in_file)
}

/// A file's notes: each a passage this install has and plain text
/// (`normalize_body`), with valid dates if it has them, and all of them
/// within `MAX_TOTAL_NOTE_CHARS`. Returns them, less repeats, and how many
/// repeats there were.
fn validate_notes(
    records: Vec<NoteRecord>,
    books: &[Book],
    last_verses: &HashMap<(i64, i64), i64>,
    problems: &mut Vec<String>,
) -> (Vec<NewNote>, usize) {
    let mut notes = valid_records(records, problems, |i, n: NoteRecord| {
        let label = format!("Note {}", i + 1);
        let (found, reference) = check_passage_record(
            &label,
            (n.book, &n.book_name, n.chapter, n.verse_start, n.verse_end),
            books,
            last_verses,
        )?;
        let body = normalize_body(&n.body).map_err(|e| record_problem(&label, &reference, e))?;
        Ok(NewNote {
            book_id: found.id,
            chapter: n.chapter,
            verse_start: n.verse_start,
            verse_end: n.verse_end,
            body,
            created_at: checked_date(&label, &reference, n.created_at.as_deref())?,
            updated_at: checked_date(&label, &reference, n.updated_at.as_deref())?,
        })
    });

    // Every note with a date is kept, even two alike: each is one of the
    // reader's. One without a date repeats any other with its passage and
    // text, so it counts only if it's the first and none has a date.
    let dated: HashSet<NoteKey> = notes
        .iter()
        .filter(|n| n.created_at.is_some())
        .map(NewNote::key)
        .collect();
    let mut undated: HashSet<NoteKey> = HashSet::new();
    let file_notes = notes.len();
    notes.retain(|n| {
        n.created_at.is_some() || (!dated.contains(&n.key()) && undated.insert(n.key()))
    });
    let note_duplicates_in_file = file_notes - notes.len();

    let note_chars: usize = notes.iter().map(|n| n.body.chars().count()).sum();
    if note_chars > MAX_TOTAL_NOTE_CHARS {
        problems.push(format!(
            "Its notes hold {note_chars} characters in all; the most one file can hold is \
             {MAX_TOTAL_NOTE_CHARS}."
        ));
    }
    (notes, note_duplicates_in_file)
}

/// A file's AI findings: each a passage this install has, with a valid date
/// if it has one, and its request label and agent's name as today's rule
/// allows them (`recover_request`, `recover_agent`: cleaned, never refused).
/// Returns them, and how many findings had a label cleaned. Repeats are all kept here: merging keeps one per
/// passage and request (`new_findings`).
fn validate_findings(
    records: Vec<FindingRecord>,
    books: &[Book],
    last_verses: &HashMap<(i64, i64), i64>,
    problems: &mut Vec<String>,
) -> (Vec<NewFinding>, usize) {
    let checked = valid_records(records, problems, |i, f: FindingRecord| {
        let label = format!("AI finding {}", i + 1);
        let (found, reference) = check_passage_record(
            &label,
            (f.book, &f.book_name, f.chapter, f.verse_start, f.verse_end),
            books,
            last_verses,
        )?;
        let request = recover_request(&f.request);
        let agent = recover_agent(&f.agent);
        let finding = NewFinding {
            passage: Passage {
                book_id: found.id,
                chapter: f.chapter,
                verse_start: f.verse_start,
                verse_end: f.verse_end,
            },
            agent: agent.label,
            request: request.label,
            created_at: checked_date(&label, &reference, f.created_at.as_deref())?,
        };
        Ok((finding, request.adjusted || agent.adjusted))
    });
    let tidied = checked.iter().filter(|(_, adjusted)| *adjusted).count();
    (checked.into_iter().map(|(f, _)| f).collect(), tidied)
}

/// A file's reading position, if it has one: a translation this install
/// has (its code in any case, spaces around it aside), then a chapter of
/// a book it has. Only the first problem is reported.
fn validate_position(
    record: Option<PositionRecord>,
    books: &[Book],
    translations: &[Translation],
    problems: &mut Vec<String>,
) -> Option<NewPosition> {
    let p = record?;
    let Some(t) = translations
        .iter()
        .find(|t| t.code.eq_ignore_ascii_case(p.translation.trim()))
    else {
        let codes: Vec<&str> = translations.iter().map(|t| t.code.as_str()).collect();
        problems.push(format!(
            "Reading position: this install has no \u{201c}{}\u{201d} translation \
             (it has {}).",
            from_file(&p.translation),
            codes.join(", ")
        ));
        return None;
    };
    match check_chapter("Reading position", p.book, &p.book_name, p.chapter, books) {
        Ok(found) => Some(NewPosition {
            translation_id: t.id,
            translation_code: t.code.clone(),
            translation_name: t.name.clone(),
            book_id: found.id,
            book_name: found.name.clone(),
            chapter: p.chapter,
        }),
        Err(problem) => {
            problems.push(problem);
            None
        }
    }
}

/// The longest version the import preview names.
const MAX_SHOWN_APP_VERSION_CHARS: usize = 32;

/// A file's `app_version` as the import preview names it, inside the app's
/// own sentence ("exported … by Gospel Getter 2.2.0"): only numbers joined
/// by dots, at most `MAX_SHOWN_APP_VERSION_CHARS`; anything else is empty,
/// and the sentence leaves the version out. Both fields are informational,
/// so a file isn't refused for them, but a shared file mustn't make the
/// app's sentence say whatever it likes, at any length (B-03).
pub fn shown_app_version(claimed: &str) -> String {
    let dotted_numbers = claimed.len() <= MAX_SHOWN_APP_VERSION_CHARS
        && claimed.split('.').count() >= 2
        && claimed
            .split('.')
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()));
    if dotted_numbers {
        claimed.to_string()
    } else {
        String::new()
    }
}

/// A UTC timestamp `YYYY-MM-DDTHH:MM:SS[.fraction]Z`, rewritten in the
/// database's own form (`…SS.mmmZ`, so bookmarks still sort by date), or
/// `None` if it isn't one.
pub fn normalize_timestamp(input: &str) -> Option<String> {
    let s = input.trim();
    let body = s.strip_suffix('Z')?;
    let (main, fraction) = match body.split_once('.') {
        Some((main, fraction)) => (main, fraction),
        None => (body, ""),
    };
    let b = main.as_bytes();
    if b.len() != 19
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
    {
        return None;
    }
    let num = |range: std::ops::Range<usize>| -> Option<u32> {
        let part = &main[range];
        part.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| part.parse().ok())?
    };
    let (year, month, day) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (hour, minute, second) = (num(11..13)?, num(14..16)?, num(17..19)?);
    let days_in_month = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        _ => return None,
    };
    if year < 1970 || day == 0 || day > days_in_month || hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    if fraction.len() > 9 || !fraction.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let millis = format!("{fraction:0<3}");
    Some(format!("{main}.{}Z", &millis[..3]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::findings::{normalize_agent, normalize_request};

    fn names<T: Serialize>(values: &[T]) -> Vec<String> {
        values
            .iter()
            .map(|v| {
                serde_json::to_value(v)
                    .unwrap()
                    .as_str()
                    .unwrap()
                    .to_string()
            })
            .collect()
    }

    fn values(choices: &[crate::preferences::Choice]) -> Vec<String> {
        choices.iter().map(|c| c.value.to_string()).collect()
    }

    /// Each enum is written in a file as the value Aa offers and the page
    /// saves: its choice in the one table, in order.
    #[test]
    fn preference_values_match_what_aa_offers() {
        use LineSpacing as L;
        use TextSize as S;
        use Theme as T;
        assert_eq!(
            names(&[
                T::ChiRho,
                T::Vellum,
                T::System,
                T::Vaporwave,
                T::ClassicDark,
                T::ClassicLight,
                T::Matrix,
                T::BeastSlayer,
                T::HotPink
            ]),
            values(Theme::CHOICES)
        );
        assert_eq!(
            names(&[S::Small, S::Medium, S::Large, S::XLarge]),
            values(TextSize::CHOICES)
        );
        assert_eq!(
            names(&[L::Compact, L::Normal, L::Relaxed]),
            values(LineSpacing::CHOICES)
        );
        assert_eq!(
            names(&[Width::Narrow, Width::Normal, Width::Wide]),
            values(Width::CHOICES)
        );
        assert_eq!(
            names(&[Layout::Verses, Layout::Flowing]),
            values(Layout::CHOICES)
        );
        // And a file's preferences are the table's exported ones, by the
        // same names, in the same order.
        let exported: Vec<&str> = crate::preferences::PREFERENCES
            .iter()
            .filter_map(|p| p.file_name)
            .collect();
        assert_eq!(exported, Preferences::NAMES);
    }

    #[test]
    fn the_layout_checks_quotes_from_the_file_are_cut_short() {
        let long = "y".repeat(200);
        let cut = format!("{}…", "y".repeat(MAX_SHOWN_FILE_CHARS - 1));
        // Short quotes, and the words around them, are left as they are.
        let short = "unknown variant `teal`, expected one of `yellow`, `green`";
        assert_eq!(shorten_quoted(short), short);
        assert_eq!(
            shorten_quoted(&format!("unknown field `{long}`, expected `book`")),
            format!("unknown field `{cut}`, expected `book`")
        );
        // Rust's escaped quotes: an escaped " doesn't end the string.
        assert_eq!(
            shorten_quoted(&format!(
                r#"invalid type: string "a\"{long}", expected i64"#
            )),
            format!(
                r#"invalid type: string "a\"{}…", expected i64"#,
                "y".repeat(MAX_SHOWN_FILE_CHARS - 4)
            )
        );
        assert_eq!(
            shorten_quoted(r#"string "a\\", then `b`"#),
            r#"string "a\\", then `b`"#
        );
        // A quote that never closes isn't closed for it.
        assert_eq!(
            shorten_quoted(&format!("unknown variant `{long}")),
            format!("unknown variant `{cut}")
        );
        // However the quotes fall, the whole message is bounded.
        let many = format!("unknown variant `{}`", "y`".repeat(5_000));
        assert_eq!(
            shorten_quoted(&many).chars().count(),
            MAX_LAYOUT_DETAIL_CHARS
        );
    }

    #[test]
    fn timestamps_are_checked_and_normalized() {
        for (input, expected) in [
            ("2026-10-04T12:30:05Z", Some("2026-10-04T12:30:05.000Z")),
            ("2026-10-04T12:30:05.1Z", Some("2026-10-04T12:30:05.100Z")),
            (
                "2026-10-04T12:30:05.123456Z",
                Some("2026-10-04T12:30:05.123Z"),
            ),
            (" 2024-02-29T00:00:00Z ", Some("2024-02-29T00:00:00.000Z")),
            ("2023-02-29T00:00:00Z", None),
            ("2026-13-01T00:00:00Z", None),
            ("2026-10-04T24:00:00Z", None),
            ("2026-10-04 12:30:05Z", None),
            ("2026-10-04T12:30:05", None),
            ("2026-10-04T12:30:05+02:00", None),
            ("2026-10-04T12:30:05.Z", Some("2026-10-04T12:30:05.000Z")),
            ("2026-10-04T12:30:05.1x3Z", None),
            ("yesterday", None),
            ("", None),
        ] {
            assert_eq!(normalize_timestamp(input).as_deref(), expected, "{input:?}");
        }
    }

    #[test]
    fn parse_checks_size_json_format_and_version_first() {
        let too_big = vec![b' '; MAX_FILE_BYTES as usize + 1];
        assert!(matches!(parse(&too_big), Err(ImportError::TooLarge { .. })));
        assert!(matches!(parse(b"{not json"), Err(ImportError::NotJson(_))));
        assert_eq!(parse(b"[]"), Err(ImportError::NotReaderData));
        assert_eq!(
            parse(br#"{"format": "something-else", "format_version": 1}"#),
            Err(ImportError::NotReaderData)
        );
        let newer = parse(
            br#"{"format": "gospel-getter-reader-data", "format_version": 5, "brand_new": true}"#,
        )
        .unwrap_err();
        assert_eq!(
            newer,
            ImportError::UnsupportedVersion(
                "This file was made by a newer version of Gospel Getter (data format 5). This \
                 version reads format 4; update Gospel Getter to import it."
                    .to_string()
            )
        );
        // Format 1 never had highlights: a format 1 file naming them is
        // refused, as format 1 always refused fields it doesn't define.
        let v1_with_highlights = parse(
            br#"{"format": "gospel-getter-reader-data", "format_version": 1, "exported_at": "x",
                 "app_version": "2.4.0", "reading_position": null, "highlights": []}"#,
        )
        .unwrap_err();
        assert!(
            matches!(v1_with_highlights, ImportError::Malformed(_)),
            "{v1_with_highlights:?}"
        );
        // Nor did format 1 or 2 have notes.
        for version in [1, 2] {
            let with_notes = parse(
                format!(
                    r#"{{"format": "gospel-getter-reader-data", "format_version": {version},
                         "exported_at": "x", "app_version": "2.7.0", "reading_position": null,
                         "notes": []}}"#
                )
                .as_bytes(),
            )
            .unwrap_err();
            assert_eq!(
                with_notes,
                ImportError::Malformed(format!(
                    "The file doesn't have the expected layout: unknown field `notes` (data \
                     format {version} has no notes)."
                ))
            );
        }
        let bad_color = parse(
            br#"{"format": "gospel-getter-reader-data", "format_version": 2, "exported_at": "x",
                 "app_version": "2.5.0", "reading_position": null,
                 "highlights": [{"book": 43, "chapter": 3, "verse": 16, "color": "purple"}]}"#,
        )
        .unwrap_err();
        assert!(
            matches!(bad_color, ImportError::Malformed(_))
                && bad_color.to_string().contains("purple"),
            "{bad_color}"
        );
        for version in ["0", "\"1\"", "\"2\"", "1.5", "-1", "null"] {
            let file = format!(
                r#"{{"format": "gospel-getter-reader-data", "format_version": {version}}}"#
            );
            assert!(
                matches!(
                    parse(file.as_bytes()),
                    Err(ImportError::UnsupportedVersion(_))
                ),
                "version {version}"
            );
        }
        let unknown = parse(
            br#"{"format": "gospel-getter-reader-data", "format_version": 1, "exported_at": "x",
                 "app_version": "2.2.0", "reading_position": null, "verses": []}"#,
        )
        .unwrap_err();
        assert!(matches!(unknown, ImportError::Malformed(_)), "{unknown:?}");
        // A theme this version doesn't have is skipped, not a reason to
        // refuse the file (see `unknown_preferences_are_skipped_and_the_rest_imports`).
        let bad_theme = parse(
            br#"{"format": "gospel-getter-reader-data", "format_version": 1, "exported_at": "x",
                 "app_version": "2.2.0", "reading_position": null, "preferences": {"theme": "neon"}}"#,
        )
        .unwrap();
        assert_eq!(bad_theme.preferences, Preferences::default());
        assert_eq!(bad_theme.skipped_preferences, ["theme “neon”"]);
        // But `preferences` itself must still be an object.
        let not_an_object = parse(
            br#"{"format": "gospel-getter-reader-data", "format_version": 1, "exported_at": "x",
                 "app_version": "2.2.0", "reading_position": null, "preferences": "neon"}"#,
        )
        .unwrap_err();
        assert!(
            matches!(not_an_object, ImportError::Malformed(_)),
            "{not_an_object:?}"
        );
    }

    /// Compare's partner is a bundled translation's code: one this version
    /// has round-trips, any other (a translation from a later version, or
    /// none at all) is skipped with the notice, as 2.12 to 2.14 skip the
    /// setting itself.
    #[test]
    fn compare_with_is_a_bundled_translation_or_skipped() {
        let file = |preferences: &str| {
            format!(
                r#"{{"format": "gospel-getter-reader-data", "format_version": 3,
                     "exported_at": "x", "app_version": "9.0.0", "reading_position": null,
                     "bookmarks": [], "preferences": {preferences}}}"#
            )
        };
        for code in ["kjv", "bsb", "web"] {
            let data = parse(file(&format!(r#"{{"compare_with": "{code}"}}"#)).as_bytes()).unwrap();
            assert_eq!(
                data.preferences
                    .compare_with
                    .as_ref()
                    .map(TranslationCode::as_str),
                Some(code)
            );
            assert!(data.skipped_preferences.is_empty());
            let written = serde_json::to_value(&data.preferences).unwrap();
            assert_eq!(written, serde_json::json!({ "compare_with": code }));
        }
        for (value, shown) in [
            (r#""niv""#, "compare with “niv”"),
            (r#""KJV""#, "compare with “KJV”"),
            ("3", "compare with 3"),
        ] {
            let data =
                parse(file(&format!(r#"{{"compare_with": {value}, "compare": true}}"#)).as_bytes())
                    .unwrap();
            assert_eq!(data.preferences.compare_with, None);
            assert_eq!(data.preferences.compare, Some(true), "the rest imports");
            assert_eq!(data.skipped_preferences, [shown]);
        }
    }

    /// Notes beside the text is a setting of the computer's that no backup
    /// carries, so an export's `compare_with` is still only ever a
    /// translation's code, and the format is unchanged. Even a file that
    /// named the notes there (written by hand, when Compare could show
    /// them) imports, as one naming a translation this version lacks does:
    /// that one setting skipped and named, everything else applied.
    #[test]
    fn a_file_naming_the_notes_as_compares_partner_still_imports() {
        let file = r#"{"format": "gospel-getter-reader-data", "format_version": 3,
                     "exported_at": "x", "app_version": "2.23.0", "reading_position": null,
                     "bookmarks": [],
                     "notes": [{"book": 43, "chapter": 3, "verse_start": 3, "verse_end": 5, "body": "Born again."}],
                     "preferences": {"compare": true, "compare_with": "notes", "layout": "flowing"}}"#;
        let data = parse(file.as_bytes()).unwrap();
        assert_eq!(data.preferences.compare_with, None);
        assert_eq!(data.preferences.compare, Some(true));
        assert_eq!(data.preferences.layout, Some(Layout::Flowing));
        assert_eq!(data.skipped_preferences, ["compare with “notes”"]);
        assert_eq!(data.notes.len(), 1);
        assert!(TranslationCode::new("notes").is_none());
        // What this version writes: no new setting, by the table's names.
        assert!(
            crate::preferences::PREFERENCES
                .iter()
                .filter_map(|p| p.file_name)
                .all(|name| Preferences::NAMES.contains(&name))
        );
        assert_eq!(crate::preferences::MARGIN_NOTES.file_name, None);
        // Two panes open is this computer's, never a file's (S9).
        assert_eq!(crate::preferences::SPLIT.file_name, None);
    }

    /// A file from a later version, with display settings this one doesn't
    /// know, imports everything else: each unknown or invalid preference is
    /// skipped and named, and the valid ones still apply. Bookmarks,
    /// highlights and notes stay strict.
    #[test]
    fn unknown_preferences_are_skipped_and_the_rest_imports() {
        let file = |preferences: &str, bookmarks: &str| {
            format!(
                r#"{{"format": "gospel-getter-reader-data", "format_version": 3,
                     "exported_at": "x", "app_version": "9.0.0", "reading_position": null,
                     "bookmarks": {bookmarks}, "preferences": {preferences}}}"#
            )
        };
        let bookmark = r#"[{"book": 43, "chapter": 3, "verse_start": 16, "verse_end": 16}]"#;
        let data = parse(
            file(
                r#"{"theme": "aurora", "text_size": "huge", "line_spacing": "relaxed",
                    "reading_mode": "yes", "compare": true, "font": "serif",
                    "accent": {"hue": 40}}"#,
                bookmark,
            )
            .as_bytes(),
        )
        .unwrap();
        assert_eq!(
            data.preferences,
            Preferences {
                line_spacing: Some(LineSpacing::Relaxed),
                compare: Some(true),
                ..Preferences::default()
            }
        );
        assert_eq!(
            data.skipped_preferences,
            [
                "theme “aurora”",
                "text size “huge”",
                "reading mode “yes”",
                "“accent” (not a setting in this version)",
                "“font” (not a setting in this version)",
            ]
        );
        assert_eq!(data.bookmarks.len(), 1);
        assert_eq!(
            skipped_preferences_notice(&data.skipped_preferences).unwrap(),
            "Skipped 5 display settings this version of Gospel Getter doesn’t know: \
             theme “aurora”, text size “huge”, reading mode “yes”, \
             “accent” (not a setting in this version), “font” (not a setting in this version)."
        );

        // Numbers, nulls and long values: null is "not set", the others are
        // named, and anything long is cut short.
        let long = "x".repeat(100);
        let data = parse(
            file(
                &format!(r#"{{"theme": null, "text_size": 3, "compare": "{long}"}}"#),
                "[]",
            )
            .as_bytes(),
        )
        .unwrap();
        assert_eq!(data.preferences, Preferences::default());
        assert_eq!(
            data.skipped_preferences,
            [
                "text size 3".to_string(),
                format!("compare “{}…”", "x".repeat(39))
            ]
        );
        assert_eq!(
            skipped_preferences_notice(&data.skipped_preferences[..1]).unwrap(),
            "Skipped a display setting this version of Gospel Getter doesn’t know: text size 3."
        );
        assert_eq!(skipped_preferences_notice(&[]), None);

        // Only preferences are lenient: a bad bookmark still refuses the file.
        let bad_bookmark = parse(
            file(
                r#"{"theme": "aurora"}"#,
                r#"[{"book": 43, "chapter": 3, "verse": 16}]"#,
            )
            .as_bytes(),
        )
        .unwrap_err();
        assert!(
            matches!(bad_bookmark, ImportError::Malformed(_)),
            "{bad_bookmark:?}"
        );
        // And so does an unknown field anywhere else.
        let unknown = parse(
            file("{}", "[]")
                .replace("\"bookmarks\"", "\"bookmark\"")
                .as_bytes(),
        )
        .unwrap_err();
        assert!(matches!(unknown, ImportError::Malformed(_)), "{unknown:?}");
    }

    /// `Preferences::NAMES` is exactly the file's preference names, in Aa's
    /// order.
    #[test]
    fn preference_names_match_the_file() {
        let all = Preferences {
            theme: Some(Theme::ChiRho),
            text_size: Some(TextSize::Small),
            line_spacing: Some(LineSpacing::Normal),
            width: Some(Width::Wide),
            layout: Some(Layout::Flowing),
            reading_mode: Some(true),
            compare: Some(false),
            compare_with: TranslationCode::new("bsb"),
        };
        let value = serde_json::to_value(all).unwrap();
        let mut names: Vec<&str> = value
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        let mut expected = Preferences::NAMES.to_vec();
        names.sort_unstable();
        expected.sort_unstable();
        assert_eq!(names, expected);
    }

    /// Every Width comes back from a file as it went in; `fill`, which 2.40
    /// and 2.41 wrote, as Wide, with nothing skipped; and one this version
    /// doesn't know is skipped and named.
    #[test]
    fn every_width_comes_back_from_a_file() {
        let with_width = |width: &Value| {
            let file = format!(
                r#"{{"format": "gospel-getter-reader-data", "format_version": 3,
                     "exported_at": "x", "app_version": "2.40.0", "reading_position": null,
                     "bookmarks": [], "highlights": [], "notes": [],
                     "preferences": {{"width": {width}}}}}"#
            );
            parse(file.as_bytes()).unwrap_or_else(|e| panic!("{width}: {e}"))
        };
        for width in [Width::Narrow, Width::Normal, Width::Wide] {
            let written = serde_json::to_value(width).unwrap();
            let data = with_width(&written);
            assert_eq!(data.preferences.width, Some(width));
            assert!(data.skipped_preferences.is_empty(), "{written}");
        }
        // As the page reads a saved one (`preferences::WIDTH`).
        for &(old, new) in crate::preferences::WIDTH.renamed {
            let data = with_width(&Value::from(old));
            assert_eq!(serde_json::to_value(data.preferences.width).unwrap(), new);
            assert!(data.skipped_preferences.is_empty(), "{old}");
        }
        assert_eq!(
            with_width(&Value::from("fill")).preferences.width,
            Some(Width::Wide)
        );
        let unknown = with_width(&Value::from("fuller"));
        assert_eq!(unknown.preferences.width, None);
        assert_eq!(
            unknown.skipped_preferences,
            ["width \u{201c}fuller\u{201d}"]
        );
    }

    /// The themes added after 2.11 import, and the older ones still do.
    #[test]
    fn the_brand_themes_and_system_import() {
        let with_theme = |theme: &str| {
            parse(
                format!(
                    r#"{{"format": "gospel-getter-reader-data", "format_version": 3,
                         "exported_at": "x", "app_version": "2.11.0", "reading_position": null,
                         "bookmarks": [], "highlights": [], "notes": [],
                         "preferences": {{"theme": "{theme}"}}}}"#
                )
                .as_bytes(),
            )
            .unwrap_or_else(|e| panic!("{theme}: {e}"))
            .preferences
            .theme
        };
        assert_eq!(with_theme("chi-rho"), Some(Theme::ChiRho));
        assert_eq!(with_theme("vellum"), Some(Theme::Vellum));
        assert_eq!(with_theme("system"), Some(Theme::System));
        assert_eq!(with_theme("vaporwave"), Some(Theme::Vaporwave));
    }

    #[test]
    fn serialization_failures_are_reported_not_written_as_empty_files() {
        struct Unserializable;
        impl Serialize for Unserializable {
            fn serialize<S: serde::Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
                Err(serde::ser::Error::custom("cannot be represented"))
            }
        }
        let error = pretty_json_line(&Unserializable).unwrap_err();
        assert!(error.to_string().contains("cannot be represented"));

        let data = parse(
            br#"{"format": "gospel-getter-reader-data", "format_version": 1,
                 "exported_at": "2026-10-04T00:00:00.000Z", "app_version": "2.2.0",
                 "reading_position": null}"#,
        )
        .unwrap();
        let contents = to_file_contents(&data).unwrap();
        assert!(contents.starts_with('{') && contents.ends_with("}\n"));
        assert_eq!(parse(contents.as_bytes()).unwrap(), data);
    }

    /// A file with `bookmarks`, `highlights`, `notes` and `findings` copies
    /// of the largest record of each kind, and every other field at its
    /// largest, as `to_file_contents` writes it: its size in bytes.
    fn maximal_file_size(
        bookmarks: usize,
        highlights: usize,
        notes: usize,
        findings: usize,
    ) -> usize {
        use crate::db::findings::{MAX_AGENT_CHARS, MAX_REQUEST_CHARS, MAX_STORED_AGENT_CHARS};
        let kjv = crate::db::test_support::bundled("kjv");
        let longest_name = kjv.iter().map(|b| b.name.as_str()).max_by_key(|n| n.len());
        let book_name = longest_name.map(str::to_string);
        let book = kjv.len() as i64;
        let chapter = kjv.iter().map(|b| b.chapters.len()).max().unwrap() as i64;
        let verse = kjv
            .iter()
            .flat_map(|b| b.chapters.iter().map(Vec::len))
            .max()
            .unwrap() as i64;
        let at = Some("2026-10-04T12:30:05.123Z".to_string());
        // The character that takes the most bytes in the file, of those a
        // note may hold (see `worst_case_note_characters_take_4_bytes`).
        let body = "\u{10ffff}".repeat(crate::db::notes::MAX_NOTE_CHARS);
        assert_eq!(normalize_body(&body).as_deref(), Ok(body.as_str()));
        // A finding's agent and request at their longest, of the same
        // character (see `worst_case_finding_characters_take_4_bytes`): the
        // agent at the most a stored one holds, since an older version's
        // names were longer than today's and an export writes them as they
        // are.
        let agent = "\u{10ffff}".repeat(MAX_STORED_AGENT_CHARS);
        let todays = "\u{10ffff}".repeat(MAX_AGENT_CHARS);
        assert_eq!(normalize_agent(&todays).as_deref(), Ok(todays.as_str()));
        let request = "\u{10ffff}".repeat(MAX_REQUEST_CHARS);
        assert_eq!(normalize_request(&request).as_deref(), Ok(request.as_str()));
        let finding = FindingRecord {
            book,
            book_name: book_name.clone(),
            chapter,
            verse_start: verse,
            verse_end: verse,
            agent,
            request,
            created_at: at.clone(),
        };
        let data = ReaderData {
            format: FORMAT.to_string(),
            format_version: FORMAT_VERSION,
            exported_at: at.clone().unwrap(),
            app_version: "10.10.10".to_string(),
            reading_position: Some(PositionRecord {
                translation: "kjv".to_string(),
                book,
                book_name: book_name.clone(),
                chapter,
            }),
            bookmarks: vec![
                BookmarkRecord {
                    book,
                    book_name: book_name.clone(),
                    chapter,
                    verse_start: verse,
                    verse_end: verse,
                    created_at: at.clone(),
                };
                bookmarks
            ],
            highlights: vec![
                HighlightRecord {
                    book,
                    book_name: book_name.clone(),
                    chapter,
                    verse,
                    color: HighlightColor::Yellow,
                    created_at: at.clone(),
                    updated_at: at.clone(),
                };
                highlights
            ],
            notes: vec![
                NoteRecord {
                    book,
                    book_name,
                    chapter,
                    verse_start: verse,
                    verse_end: verse,
                    body,
                    created_at: at.clone(),
                    updated_at: at,
                };
                notes
            ],
            findings: vec![finding; findings],
            // Off is the longer of the two values a format 4 export writes.
            ai_findings_enabled: Some(false),
            preferences: Preferences {
                theme: Some(Theme::ClassicLight),
                text_size: Some(TextSize::Medium),
                line_spacing: Some(LineSpacing::Compact),
                width: Some(Width::Narrow),
                layout: Some(Layout::Flowing),
                reading_mode: Some(false),
                compare: Some(false),
                // Every code is three letters.
                compare_with: TranslationCode::new("web"),
            },
            skipped_preferences: Vec::new(),
        };
        to_file_contents(&data).unwrap().len()
    }

    /// Of every character a note may hold, none takes more than 4 bytes in
    /// a file: the control characters JSON would escape as 6 (`\u0001`)
    /// are refused.
    #[test]
    fn worst_case_note_characters_take_4_bytes() {
        let mut widest = 0;
        for c in (0..=0x10_ffff).filter_map(char::from_u32) {
            // Inside the text, so trimming can't drop it.
            if let Ok(text) = normalize_body(&format!("a{c}b")) {
                let encoded = serde_json::to_string(&text).unwrap().len() - 4;
                widest = widest.max(encoded);
            }
        }
        assert_eq!(widest, 4);
    }

    /// Of every character a finding's agent or request may hold, none takes
    /// more than 4 bytes in a file: neither can have a control character
    /// (and an older version stored an agent's as a space).
    #[test]
    fn worst_case_finding_characters_take_4_bytes() {
        let mut widest = (0, 0);
        for c in (0..=0x10_ffff).filter_map(char::from_u32) {
            let encoded = |text: &str| serde_json::to_string(text).unwrap().len() - 4;
            // Inside the text, so trimming can't drop it.
            if let Ok(agent) = normalize_agent(&format!("a{c}b")) {
                widest.0 = usize::max(widest.0, encoded(&agent));
            }
            if let Ok(request) = normalize_request(&format!("a{c}b")) {
                widest.1 = usize::max(widest.1, encoded(&request));
            }
        }
        assert_eq!(widest, (4, 4));
    }

    /// The worst case `MAX_FILE_BYTES` is sized for: every record as large
    /// as it can be, pretty-printed as `to_file_contents` writes it (the
    /// longest book name, the largest book, chapter and verse numbers and
    /// every optional field present), the notes at both their limits and
    /// the AI findings at theirs.
    #[test]
    fn a_maximal_file_fits_the_size_limit() {
        use crate::db::notes::MAX_NOTE_CHARS;
        use crate::db::test_support::bundled_bsb;
        let base = maximal_file_size(1, 1, 1, 1);
        let bookmark = maximal_file_size(2, 1, 1, 1) - base;
        let highlight = maximal_file_size(1, 2, 1, 1) - base;
        let note = maximal_file_size(1, 1, 2, 1) - base;
        let finding = maximal_file_size(1, 1, 1, 2) - base;
        // Each record adds the same bytes, so the size is linear in each count.
        assert_eq!(maximal_file_size(3, 1, 1, 1) - base, 2 * bookmark);
        assert_eq!(maximal_file_size(1, 3, 1, 1) - base, 2 * highlight);
        assert_eq!(maximal_file_size(1, 1, 3, 1) - base, 2 * note);
        assert_eq!(maximal_file_size(1, 1, 1, 3) - base, 2 * finding);
        let rest = base - bookmark - highlight - note - finding;
        // A maximal note's text is 4 bytes a character: 4 bytes of UTF-8
        // unescaped, or 2 for `\n`, `\t`, `\"` and `\\`; the control
        // characters JSON would escape in 6 are refused
        // (`db::notes::normalize_body`). The rest is the record.
        let note_record = note - 4 * MAX_NOTE_CHARS;
        // A bookmark, a highlight, a note besides its text, an AI finding,
        // and the rest of the file.
        assert_eq!(
            (bookmark, highlight, note_record, finding, rest),
            (188, 231, 254, 708, 614)
        );
        let notes = MAX_NOTES * note_record + 4 * MAX_TOTAL_NOTE_CHARS;
        assert_eq!(notes, 102_540_000);
        let findings = MAX_FINDINGS * finding;
        assert_eq!(findings, 7_080_000);

        // The verses a highlight or bookmark can be on: in each chapter,
        // up to the last any bundled translation numbers, or the bundled
        // data numbered before a step took it away (the KJV's four, 2.29.2).
        let mut last_verses: HashMap<(usize, usize), usize> = HashMap::new();
        let mut count = |book: usize, chapter: usize, verses: usize| {
            let last = last_verses.entry((book, chapter)).or_default();
            *last = (*last).max(verses);
        };
        for code in ["kjv", "web"] {
            for (b, book) in crate::db::test_support::bundled(code).iter().enumerate() {
                for (c, verses) in book.chapters.iter().enumerate() {
                    count(b, c, verses.len());
                }
            }
        }
        for (b, book) in bundled_bsb().iter().enumerate() {
            for (c, verses) in book.chapters.iter().enumerate() {
                count(b, c, verses.len());
            }
        }
        for (b, c, v) in crate::db::seed::RETIRED_VERSES {
            let n = |n: i64| usize::try_from(n).unwrap();
            count(n(b) - 1, n(c) - 1, n(v));
        }
        let verses: usize = last_verses.values().sum();
        let ranges: usize = last_verses.values().map(|n| n * (n + 1) / 2).sum();
        assert_eq!((verses, ranges), (31_109, 530_288));

        let size = |bookmarks: usize, notes: usize| {
            (rest + bookmarks * bookmark + verses * highlight + notes + findings) as u64
        };
        assert_eq!(size(50_000, notes), 126_206_793);
        assert!(size(50_000, notes) <= MAX_FILE_BYTES);
        assert!(size(92_611, notes) <= MAX_FILE_BYTES);
        assert!(size(92_612, notes) > MAX_FILE_BYTES);
        assert_eq!(size(ranges, 0), 113_960_937);
        assert!(size(ranges, 0) <= MAX_FILE_BYTES);
    }

    /// More notes, or AI findings, than the reader can keep are refused,
    /// before anything else is checked. Bookmarks and highlights have no
    /// such limit: any number the file holds is checked as usual.
    #[test]
    fn only_notes_and_findings_have_a_count_limit() {
        let empty = || ReaderData {
            format: FORMAT.to_string(),
            format_version: FORMAT_VERSION,
            exported_at: "x".to_string(),
            app_version: "2.8.0".to_string(),
            reading_position: None,
            bookmarks: Vec::new(),
            highlights: Vec::new(),
            notes: Vec::new(),
            findings: Vec::new(),
            ai_findings_enabled: None,
            preferences: Preferences::default(),
            skipped_preferences: Vec::new(),
        };
        let bookmark = BookmarkRecord {
            book: 43,
            book_name: None,
            chapter: 3,
            verse_start: 16,
            verse_end: 16,
            created_at: None,
        };
        let highlight = HighlightRecord {
            book: 43,
            book_name: None,
            chapter: 3,
            verse: 16,
            color: HighlightColor::Blue,
            created_at: None,
            updated_at: None,
        };
        let note = NoteRecord {
            book: 43,
            book_name: None,
            chapter: 3,
            verse_start: 16,
            verse_end: 16,
            body: "x".to_string(),
            created_at: None,
            updated_at: None,
        };
        let refused = |data: ReaderData| validate(data, &[], &[], &HashMap::new()).unwrap_err();
        let many = refused(ReaderData {
            bookmarks: vec![bookmark; 100_000],
            highlights: vec![highlight; 100_000],
            ..empty()
        });
        // Here the book is what's wrong, in every one of them.
        assert_eq!(many.problems()[0], "Bookmark 1: there's no book number 43.");
        assert_eq!(many.problems().last().unwrap(), "…and 199988 more.");
        assert_eq!(
            refused(ReaderData {
                notes: vec![note.clone(); MAX_NOTES + 1],
                ..empty()
            })
            .problems(),
            ["It has 10001 notes; the most one file can hold is 10000."]
        );
        // At the limit, the count is fine.
        let at_limit = refused(ReaderData {
            notes: vec![note; MAX_NOTES],
            ..empty()
        });
        assert_eq!(at_limit.problems()[0], "Note 1: there's no book number 43.");

        let finding = FindingRecord {
            book: 43,
            book_name: None,
            chapter: 3,
            verse_start: 16,
            verse_end: 16,
            agent: "Claude".to_string(),
            request: "love".to_string(),
            created_at: None,
        };
        // Past the agents' limit, a file's findings are still each checked:
        // the count alone never refuses a backup.
        let past_limit = refused(ReaderData {
            findings: vec![finding; MAX_FINDINGS + 1],
            ..empty()
        });
        assert_eq!(
            past_limit.problems()[0],
            "AI finding 1: there's no book number 43."
        );
    }

    #[test]
    fn a_minimal_file_parses() {
        let data = parse(
            br#"{"format": "gospel-getter-reader-data", "format_version": 1,
                 "exported_at": "2026-10-04T00:00:00.000Z", "app_version": "2.2.0",
                 "reading_position": null}"#,
        )
        .unwrap();
        assert!(data.bookmarks.is_empty());
        assert_eq!(data.preferences, Preferences::default());
        assert_eq!(data.preferences.count(), 0);
    }
}
