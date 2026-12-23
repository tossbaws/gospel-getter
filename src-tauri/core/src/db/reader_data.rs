//! Reading and writing the reader's own data (bookmarks, highlights, notes
//! and reading position) for export and import. The file format is
//! [`crate::reader_data`].
//! Bundled data — verses, books, translations, cross-references, the
//! search index — is never written here.

use anyhow::Context;
use serde::Serialize;
use sqlx::{SqliteConnection, SqlitePool};
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasher, RandomState};

use crate::db::findings::{all_findings_on, enabled_on, insert_findings, set_enabled_on};
use crate::db::highlights::list_highlights_on;
use crate::db::notes::{MAX_NOTE_CHARS, NoteLimit, NoteTotals, list_notes_on, note_totals};
use crate::db::queries::get_reading_position_on;
use crate::db::{Bookmark, Finding, Highlight, HighlightColor, NewFinding, Note, WritePool};

/// A bookmark ready to insert, after validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewBookmark {
    pub book_id: i64,
    pub chapter: i64,
    pub verse_start: i64,
    pub verse_end: i64,
    /// Normalized to the database's own format; `None` means "now".
    pub created_at: Option<String>,
}

impl NewBookmark {
    pub fn coordinates(&self) -> (i64, i64, i64, i64) {
        (self.book_id, self.chapter, self.verse_start, self.verse_end)
    }
}

/// A highlight ready to save, after validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewHighlight {
    pub book_id: i64,
    pub chapter: i64,
    pub verse: i64,
    pub color: HighlightColor,
    /// Normalized to the database's own format; `None` means "now".
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

impl NewHighlight {
    pub fn coordinates(&self) -> (i64, i64, i64) {
        (self.book_id, self.chapter, self.verse)
    }
}

/// The passage and text of a note. For importing, a note is this and when
/// it was written (see `notes_to_add`).
pub type NoteKey = (i64, i64, i64, i64, String);

/// A note already here, for matching a file's notes against: its passage
/// and text, and when it was written.
pub type StoredNote = (NoteKey, String);

/// Which of a file's `notes` an import adds, in the file's order, given
/// the notes already here (`stored`; none when replacing them).
///
/// A note is its passage, its text and when it was written. Of each such
/// note, the import adds the copies the file has beyond those already
/// here: replacing restores every note in the file, two notes that differ
/// only in their dates are both kept, and merging the same file again adds
/// nothing. A note with no date (a file written by hand, say) is already
/// here if any note here has its passage and text.
pub fn notes_to_add<'a>(notes: &'a [NewNote], stored: &[StoredNote]) -> Vec<&'a NewNote> {
    let mut copies_here: HashMap<(NoteKey, &str), usize> = HashMap::new();
    let mut passages_and_texts: HashSet<&NoteKey> = HashSet::new();
    for (key, created_at) in stored {
        *copies_here
            .entry((key.clone(), created_at.as_str()))
            .or_default() += 1;
        passages_and_texts.insert(key);
    }
    notes
        .iter()
        .filter(|n| match n.created_at.as_deref() {
            Some(created_at) => match copies_here.get_mut(&(n.key(), created_at)) {
                Some(copies) if *copies > 0 => {
                    *copies -= 1;
                    false
                }
                _ => true,
            },
            None => !passages_and_texts.contains(&n.key()),
        })
        .collect()
}

/// A note ready to save, after validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewNote {
    pub book_id: i64,
    pub chapter: i64,
    pub verse_start: i64,
    pub verse_end: i64,
    /// Normalized, as it's stored.
    pub body: String,
    /// Normalized to the database's own format; `None` means "now".
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

impl NewNote {
    pub fn key(&self) -> NoteKey {
        (
            self.book_id,
            self.chapter,
            self.verse_start,
            self.verse_end,
            self.body.clone(),
        )
    }
}

/// A reading position ready to save, after validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPosition {
    pub translation_id: i64,
    pub translation_code: String,
    pub translation_name: String,
    pub book_id: i64,
    pub book_name: String,
    pub chapter: i64,
}

/// Every bookmark, oldest first (the order they were made).
pub async fn all_bookmarks(pool: &SqlitePool) -> anyhow::Result<Vec<Bookmark>> {
    let mut conn = pool
        .acquire()
        .await
        .context("Failed to read bookmarks for export")?;
    all_bookmarks_on(&mut conn).await
}

/// [`all_bookmarks`] on `conn` (in a backup's snapshot, say).
pub(crate) async fn all_bookmarks_on(conn: &mut SqliteConnection) -> anyhow::Result<Vec<Bookmark>> {
    sqlx::query_as::<_, Bookmark>(
        "SELECT id, book_id, chapter, verse_start, verse_end, created_at FROM bookmarks \
         ORDER BY created_at, id",
    )
    .fetch_all(&mut *conn)
    .await
    .context("Failed to read bookmarks for export")
}

/// The coordinates of every bookmark, for telling new from already-present.
pub async fn bookmark_coordinates(
    pool: &SqlitePool,
) -> anyhow::Result<HashSet<(i64, i64, i64, i64)>> {
    let rows: Vec<(i64, i64, i64, i64)> =
        sqlx::query_as("SELECT book_id, chapter, verse_start, verse_end FROM bookmarks")
            .fetch_all(pool)
            .await
            .context("Failed to read bookmarks")?;
    Ok(rows.into_iter().collect())
}

/// The coordinates of every highlighted verse, for telling new from
/// already-highlighted.
pub async fn highlight_coordinates(pool: &SqlitePool) -> anyhow::Result<HashSet<(i64, i64, i64)>> {
    let rows: Vec<(i64, i64, i64)> =
        sqlx::query_as("SELECT book_id, chapter, verse FROM highlights")
            .fetch_all(pool)
            .await
            .context("Failed to read highlights")?;
    Ok(rows.into_iter().collect())
}

/// The passage, text and date of every note, for telling new from
/// already-present (`reader_data::notes_to_add`).
pub async fn stored_notes<'c>(
    conn: impl sqlx::SqliteExecutor<'c>,
) -> anyhow::Result<Vec<StoredNote>> {
    let rows: Vec<(i64, i64, i64, i64, String, String)> = sqlx::query_as(
        "SELECT book_id, chapter, verse_start, verse_end, body, created_at FROM notes",
    )
    .fetch_all(conn)
    .await
    .context("Failed to read notes")?;
    Ok(rows
        .into_iter()
        .map(|(b, c, s, e, body, created_at)| ((b, c, s, e, body), created_at))
        .collect())
}

/// The highest verse number any installed translation has, per
/// `(book, chapter)`, or that the bundled data had there before a step took
/// it away (`seed::RETIRED_VERSES`) — the limit a bookmark's range is
/// checked against.
pub async fn last_verses(pool: &SqlitePool) -> anyhow::Result<HashMap<(i64, i64), i64>> {
    let rows: Vec<(i64, i64, i64)> =
        sqlx::query_as("SELECT book_id, chapter, MAX(verse) FROM verses GROUP BY book_id, chapter")
            .fetch_all(pool)
            .await
            .context("Failed to read chapter lengths")?;
    let mut last: HashMap<(i64, i64), i64> =
        rows.into_iter().map(|(b, c, v)| ((b, c), v)).collect();
    for (book, chapter, verse) in crate::db::seed::RETIRED_VERSES {
        let at = last.entry((book, chapter)).or_default();
        *at = (*at).max(verse);
    }
    Ok(last)
}

/// The current time in the database's timestamp format.
pub async fn now(pool: &SqlitePool) -> anyhow::Result<String> {
    sqlx::query_scalar("SELECT strftime('%Y-%m-%dT%H:%M:%fZ', 'now')")
        .fetch_one(pool)
        .await
        .context("Failed to read the time")
}

/// Everything of the reader's a full backup holds, as the database had it
/// at one moment: what [`snapshot`] reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReaderSnapshot {
    /// Oldest first, as [`all_bookmarks`] lists them.
    pub bookmarks: Vec<Bookmark>,
    /// In Bible order, as [`list_highlights`](super::highlights::list_highlights)
    /// lists them.
    pub highlights: Vec<Highlight>,
    /// In Bible order, as [`list_notes`](super::notes::list_notes) lists them.
    pub notes: Vec<Note>,
    /// In Bible order, as [`all_findings`](super::findings::all_findings) lists
    /// them.
    pub findings: Vec<Finding>,
    /// Whether "Let AI agents save findings" is on.
    pub findings_enabled: bool,
    /// The last chapter read (translation, book, chapter), if any.
    pub reading_position: Option<(i64, i64, i64)>,
}

/// The reader's bookmarks, highlights, notes, AI findings, findings switch
/// and reading position, read on one of `pool`'s connections in one read
/// transaction, so all six are the same moment of the database.
///
/// Read one pool call at a time, each could see a different moment: "Keep
/// as mine" (`findings::keep_as_mine`) adds a note and removes its finding
/// in one write, and committed between the notes and the findings it would
/// leave a backup with neither. An import replacing every table, or any other
/// write to more than one, could tear it the same way. With write-ahead
/// logging, a plain (deferred) `BEGIN` on a read connection (`query_only`
/// allows it) takes no lock, and its first read fixes what the rest see,
/// while the writer carries on. The transaction ends here, before anything
/// turns the records into a file.
pub async fn snapshot(pool: &SqlitePool) -> anyhow::Result<ReaderSnapshot> {
    let mut tx = pool
        .begin()
        .await
        .context("Failed to start reading the reader's data")?;
    let bookmarks = all_bookmarks_on(&mut tx).await?;
    let highlights = list_highlights_on(&mut tx).await?;
    let notes = list_notes_on(&mut tx).await?;
    // Between the two tables "Keep as mine" writes (see above): the tests
    // stop here and commit one (`db::snapshot_tests`).
    #[cfg(test)]
    super::snapshot_tests::between_notes_and_findings().await;
    let findings = all_findings_on(&mut tx).await?;
    let findings_enabled = enabled_on(&mut tx).await?;
    let reading_position = get_reading_position_on(&mut tx).await?;
    tx.commit()
        .await
        .context("Failed to finish reading the reader's data")?;
    Ok(ReaderSnapshot {
        bookmarks,
        highlights,
        notes,
        findings,
        findings_enabled,
        reading_position,
    })
}

/// Which of the reader's collections an import replaces: every bookmark
/// always, and each other collection only when the file's format can hold
/// it (`ValidatedImport`'s `highlights`, `notes` and `findings` being
/// `Some`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Replaceable {
    pub highlights: bool,
    pub notes: bool,
    pub findings: bool,
}

/// Every record Replace would remove, as the reader's preview showed them:
/// a digest of each collection it replaces, over every column of every row
/// in order, so an addition, a removal, an edit or a swap of one record for
/// another (the count unchanged) all change it. The key is new for each
/// check, so no record can be written to collide with another on purpose.
///
/// The pending import's token pins the file, not the reader's data: a
/// finding an agent saves (the CLI is another process) or anything else
/// written between the preview and Import would otherwise be removed
/// without the preview having named it. [`apply_import`] compares this
/// with the database inside its write transaction, before it deletes
/// anything, and refuses ([`ApplyImportError::Changed`]) if they differ.
#[derive(Debug, Clone)]
pub struct ReplaceCheck {
    key: RandomState,
    replaceable: Replaceable,
    seen: Digests,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Digests {
    bookmarks: u64,
    highlights: Option<u64>,
    notes: Option<u64>,
    findings: Option<u64>,
}

/// A note's row, every column, as [`digests`] reads it.
type NoteRow = (i64, i64, i64, i64, i64, String, String, String);

/// An AI finding's row, every column, as [`digests`] reads it.
type FindingRow = (i64, i64, i64, i64, i64, String, String, String);

/// What `replaceable` covers on `conn`, digested with `key`.
async fn digests(
    conn: &mut SqliteConnection,
    key: &RandomState,
    replaceable: Replaceable,
) -> anyhow::Result<Digests> {
    let bookmarks: Vec<(i64, i64, i64, i64, i64, String)> = sqlx::query_as(
        "SELECT id, book_id, chapter, verse_start, verse_end, created_at FROM bookmarks \
         ORDER BY id",
    )
    .fetch_all(&mut *conn)
    .await
    .context("Failed to read bookmarks")?;
    let highlights = if replaceable.highlights {
        let rows: Vec<(i64, i64, i64, String, String, String)> = sqlx::query_as(
            "SELECT book_id, chapter, verse, color, created_at, updated_at FROM highlights \
             ORDER BY book_id, chapter, verse",
        )
        .fetch_all(&mut *conn)
        .await
        .context("Failed to read highlights")?;
        Some(key.hash_one(&rows))
    } else {
        None
    };
    let notes = if replaceable.notes {
        let rows: Vec<NoteRow> = sqlx::query_as(
            "SELECT id, book_id, chapter, verse_start, verse_end, body, created_at, updated_at \
             FROM notes ORDER BY id",
        )
        .fetch_all(&mut *conn)
        .await
        .context("Failed to read notes")?;
        Some(key.hash_one(&rows))
    } else {
        None
    };
    let findings = if replaceable.findings {
        let rows: Vec<FindingRow> = sqlx::query_as(
            "SELECT id, book_id, chapter, verse_start, verse_end, agent, request, created_at \
             FROM ai_findings ORDER BY id",
        )
        .fetch_all(&mut *conn)
        .await
        .context("Failed to read the AI findings")?;
        Some(key.hash_one(&rows))
    } else {
        None
    };
    Ok(Digests {
        bookmarks: key.hash_one(&bookmarks),
        highlights,
        notes,
        findings,
    })
}

/// What Replace would remove now, for a file that replaces `replaceable`,
/// read in one read transaction (one moment of the database, as
/// [`snapshot`] reads one). The preview reads this before its counts, so a
/// write landing between the two can only make Import ask again needlessly,
/// never let it remove something the preview didn't count.
pub async fn replace_check(
    pool: &SqlitePool,
    replaceable: Replaceable,
) -> anyhow::Result<ReplaceCheck> {
    let key = RandomState::new();
    let mut tx = pool
        .begin()
        .await
        .context("Failed to start reading what replacing would remove")?;
    let seen = digests(&mut tx, &key, replaceable).await?;
    tx.commit()
        .await
        .context("Failed to finish reading what replacing would remove")?;
    Ok(ReplaceCheck {
        key,
        replaceable,
        seen,
    })
}

impl ReplaceCheck {
    /// Whether what Replace would remove on `conn` is still what was seen.
    async fn holds_on(&self, conn: &mut SqliteConnection) -> anyhow::Result<bool> {
        Ok(digests(conn, &self.key, self.replaceable).await? == self.seen)
    }
}

/// Whether an import merges the file's records with the reader's, or
/// replaces the reader's with them, checking first that those are still
/// what the preview showed.
#[derive(Debug, Clone, Copy)]
pub enum ImportMode<'a> {
    Merge,
    Replace(&'a ReplaceCheck),
}

/// A format 4 file's AI findings and switch, to import.
#[derive(Debug, Clone, Copy)]
pub struct FindingsImport<'a> {
    pub findings: &'a [NewFinding],
    /// The switch, when the file has it.
    pub enabled: Option<bool>,
}

/// Why an import couldn't be applied. Either way, nothing was changed.
#[derive(Debug)]
pub enum ApplyImportError {
    /// The notes it would leave would go past a limit.
    NoteLimit(NoteLimit),
    /// Replacing: what it would remove isn't what the preview showed
    /// ([`ReplaceCheck`]); the reader is to be asked again.
    Changed,
    Database(anyhow::Error),
}

impl std::fmt::Display for ApplyImportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoteLimit(limit) => write!(f, "the import would go past a limit: {limit}"),
            Self::Changed => write!(
                f,
                "the reader's data changed after the import was previewed"
            ),
            Self::Database(e) => write!(f, "{e:#}"),
        }
    }
}

impl std::error::Error for ApplyImportError {}

impl From<anyhow::Error> for ApplyImportError {
    fn from(e: anyhow::Error) -> Self {
        Self::Database(e)
    }
}

/// The file's notes importing `notes` adds (`reader_data::notes_to_add`),
/// and the notes there would be afterwards: with `replace`, just the
/// file's; otherwise the reader's, plus those.
async fn notes_after_import<'a>(
    conn: &mut sqlx::SqliteConnection,
    notes: &'a [NewNote],
    replace: bool,
) -> anyhow::Result<(Vec<&'a NewNote>, NoteTotals)> {
    let (mut totals, stored) = if replace {
        (NoteTotals::default(), Vec::new())
    } else {
        let stored = stored_notes(&mut *conn).await?;
        (note_totals(conn, None).await?, stored)
    };
    let adding = notes_to_add(notes, &stored);
    for n in &adding {
        totals.count += 1;
        totals.chars += n.body.chars().count();
    }
    Ok((adding, totals))
}

/// What an import changed. `apply_import`'s answer carries it as it is
/// (`commands::ImportResultDto`), so these are its JSON's names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportCounts {
    pub added: usize,
    pub already_present: usize,
    pub removed: usize,
    pub highlights_added: usize,
    pub highlights_already_present: usize,
    pub highlights_removed: usize,
    pub notes_added: usize,
    pub notes_already_present: usize,
    pub notes_removed: usize,
    pub findings_added: usize,
    pub findings_already_present: usize,
    pub findings_removed: usize,
}

/// Apply a validated import in one transaction: either every change
/// happens or none does.
///
/// With `replace`, every existing bookmark is deleted first; otherwise the
/// file's bookmarks are merged in and any already bookmarked (same book,
/// chapter and verse range) are left exactly as they are, so importing the
/// same file again changes nothing. Imported bookmarks keep their dates.
/// `position`, if given, becomes the saved reading position.
///
/// `highlights` work the same way, a verse at a time: merging adds the
/// file's highlights for verses that have none and keeps the reader's own
/// color on any that do; `replace` deletes every highlight first. `None`
/// (a format 1 file, which can't hold highlights) leaves them untouched,
/// even with `replace`.
///
/// `notes` likewise, a note being its passage, text and date: merging adds
/// each of the file's notes but those already here
/// (`reader_data::notes_to_add`), so importing the same file again changes
/// nothing; `replace` deletes every note first and restores every one in
/// the file. `None` (a format 1 or 2 file, which can't hold notes) leaves
/// them untouched.
///
/// `findings` likewise (a format 4 file's AI findings): merging adds each
/// one not already saved for its request; `replace` removes every finding
/// first. Its switch, if the file has it, is set. `None` (a format 1 to 3
/// file) leaves both untouched.
///
/// Replacing ([`ImportMode::Replace`]) first compares what it would remove
/// with its [`ReplaceCheck`], inside the write transaction and so under the
/// write lock: nothing can be written between that comparison and the
/// deletes. If they differ nothing is changed ([`ApplyImportError::Changed`]).
/// Before anything is written, the notes there would be afterwards are
/// checked against `MAX_NOTES` and `MAX_TOTAL_NOTE_CHARS`; an import that
/// would go past either changes nothing. `MAX_FINDINGS` isn't checked: it
/// limits what agents save, never the reader's own records coming back (see
/// `db::findings::MAX_FINDINGS`).
pub async fn apply_import(
    writer: &WritePool,
    bookmarks: &[NewBookmark],
    highlights: Option<&[NewHighlight]>,
    notes: Option<&[NewNote]>,
    findings: Option<FindingsImport<'_>>,
    mode: ImportMode<'_>,
    position: Option<&NewPosition>,
) -> Result<ImportCounts, ApplyImportError> {
    let replace = matches!(mode, ImportMode::Replace(_));
    // The app's checks gave every note 1 to MAX_NOTE_CHARS characters;
    // since schema 2 nothing after this would refuse one that hasn't.
    for note in notes.unwrap_or_default() {
        let chars = note.body.chars().count();
        if !(1..=MAX_NOTE_CHARS).contains(&chars) {
            return Err(anyhow::anyhow!(
                "A note to import has {chars} characters, not 1 to {MAX_NOTE_CHARS}"
            )
            .into());
        }
    }
    let mut tx = crate::db::begin_write(writer)
        .await
        .context("Failed to start the import")?;
    if let ImportMode::Replace(check) = mode
        && !check.holds_on(&mut tx).await?
    {
        return Err(ApplyImportError::Changed);
    }
    // Between the check and the first delete: the tests stop here and try
    // to write (`db::replace_check_tests`).
    #[cfg(test)]
    super::replace_check_tests::after_the_check().await;

    let adding_notes = match notes {
        Some(notes) => {
            let (adding, totals) = notes_after_import(&mut tx, notes, replace).await?;
            if let Some(limit) = totals.exceeded() {
                return Err(ApplyImportError::NoteLimit(limit));
            }
            Some(adding)
        }
        None => None,
    };

    let removed = if replace {
        sqlx::query("DELETE FROM bookmarks")
            .execute(&mut *tx)
            .await
            .context("Failed to clear bookmarks")?
            .rows_affected() as usize
    } else {
        0
    };

    let mut added = 0;
    for b in bookmarks {
        let inserted = sqlx::query(
            "INSERT INTO bookmarks (book_id, chapter, verse_start, verse_end, created_at) \
             VALUES ($1, $2, $3, $4, COALESCE($5, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))) \
             ON CONFLICT (book_id, chapter, verse_start, verse_end) DO NOTHING",
        )
        .bind(b.book_id)
        .bind(b.chapter)
        .bind(b.verse_start)
        .bind(b.verse_end)
        .bind(b.created_at.as_deref())
        .execute(&mut *tx)
        .await
        .context("Failed to add a bookmark")?
        .rows_affected();
        added += inserted as usize;
    }

    let mut highlights_added = 0;
    let mut highlights_removed = 0;
    if let Some(highlights) = highlights {
        if replace {
            highlights_removed = sqlx::query("DELETE FROM highlights")
                .execute(&mut *tx)
                .await
                .context("Failed to clear highlights")?
                .rows_affected() as usize;
        }
        for h in highlights {
            let inserted = sqlx::query(
                "INSERT INTO highlights (book_id, chapter, verse, color, created_at, updated_at) \
                 VALUES ($1, $2, $3, $4, \
                     COALESCE($5, strftime('%Y-%m-%dT%H:%M:%fZ', 'now')), \
                     COALESCE($6, $5, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))) \
                 ON CONFLICT (book_id, chapter, verse) DO NOTHING",
            )
            .bind(h.book_id)
            .bind(h.chapter)
            .bind(h.verse)
            .bind(h.color.as_str())
            .bind(h.created_at.as_deref())
            .bind(h.updated_at.as_deref())
            .execute(&mut *tx)
            .await
            .context("Failed to add a highlight")?
            .rows_affected();
            highlights_added += inserted as usize;
        }
    }

    let mut notes_added = 0;
    let mut notes_removed = 0;
    if let Some(adding) = adding_notes {
        if replace {
            notes_removed = sqlx::query("DELETE FROM notes")
                .execute(&mut *tx)
                .await
                .context("Failed to clear notes")?
                .rows_affected() as usize;
        }
        for n in adding {
            let inserted = sqlx::query(
                "INSERT INTO notes \
                     (book_id, chapter, verse_start, verse_end, body, created_at, updated_at) \
                 VALUES ($1, $2, $3, $4, $5, \
                     COALESCE($6, strftime('%Y-%m-%dT%H:%M:%fZ', 'now')), \
                     COALESCE($7, $6, strftime('%Y-%m-%dT%H:%M:%fZ', 'now')))",
            )
            .bind(n.book_id)
            .bind(n.chapter)
            .bind(n.verse_start)
            .bind(n.verse_end)
            .bind(&n.body)
            .bind(n.created_at.as_deref())
            .bind(n.updated_at.as_deref())
            .execute(&mut *tx)
            .await
            .context("Failed to add a note")?
            .rows_affected();
            notes_added += inserted as usize;
        }
    }

    let mut findings_added = 0;
    let mut findings_already_present = 0;
    let mut findings_removed = 0;
    if let Some(import) = findings {
        if replace {
            findings_removed = sqlx::query("DELETE FROM ai_findings")
                .execute(&mut *tx)
                .await
                .context("Failed to clear the AI findings")?
                .rows_affected() as usize;
        }
        let saved = insert_findings(&mut tx, import.findings, None)
            .await
            .map_err(|e| anyhow::anyhow!("Failed to add the AI findings: {e}"))?;
        findings_added = saved.saved.len();
        findings_already_present = saved.already.len();
        if let Some(on) = import.enabled {
            set_enabled_on(&mut tx, on).await?;
        }
    }

    if let Some(p) = position {
        sqlx::query(
            "INSERT INTO reading_position (id, translation_id, book_id, chapter) \
             VALUES (1, $1, $2, $3) \
             ON CONFLICT(id) DO UPDATE SET \
                 translation_id = excluded.translation_id, \
                 book_id = excluded.book_id, \
                 chapter = excluded.chapter",
        )
        .bind(p.translation_id)
        .bind(p.book_id)
        .bind(p.chapter)
        .execute(&mut *tx)
        .await
        .context("Failed to save the reading position")?;
        // A backup has no place in its chapter (only this computer keeps
        // one): the restored chapter opens at its top.
        sqlx::query("DELETE FROM reading_place")
            .execute(&mut *tx)
            .await
            .context("Failed to forget the reading place")?;
    }

    tx.commit().await.context("Failed to finish the import")?;
    Ok(ImportCounts {
        added,
        already_present: bookmarks.len() - added,
        removed,
        highlights_added,
        highlights_already_present: highlights.map_or(0, <[_]>::len) - highlights_added,
        highlights_removed,
        notes_added,
        notes_already_present: notes.map_or(0, <[_]>::len) - notes_added,
        notes_removed,
        findings_added,
        findings_already_present,
        findings_removed,
    })
}
