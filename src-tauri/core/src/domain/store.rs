//! `Store`: the database access the commands use once the app has
//! started.

use std::collections::{HashMap, HashSet};

use crate::db::reader_data::{ApplyImportError, FindingsImport, ImportCounts};
use crate::db::reader_data::{NewBookmark, NewHighlight, NewNote, NewPosition};
use crate::db::{
    self, Bookmark, BookmarkError, BookmarkInTranslation, CrossReference, Db, Finding,
    FindingRequest, FindingsError, Highlight, HighlightColor, HighlightPassageInTranslation,
    KeepError, NewFinding, Note, NoteError, Passage, ReadingPlace, RemovedFinding, SavedFindings,
    SearchHit, TopVerse, Verse,
};
use crate::domain::query::SearchQuery;

/// The store handles all database access after startup: verses, the
/// reading position, bookmarks, highlights, notes and search. The book and translation lists
/// are loaded once at startup directly via
/// `db::get_all_books`/`db::get_all_translations` (see `AppState::load`)
/// and cached in `AppState`, so `Store` itself doesn't need methods for
/// those. Every write goes through the database's one writing connection
/// (see `db::Db`). Cloning is cheap: it shares the same connections.
#[derive(Clone)]
pub struct Store {
    db: Db,
}

impl Store {
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    /// Close every connection, waiting for any in use to be returned. Run
    /// before the app restarts once an update is installed.
    pub async fn close(&self) {
        self.db.close().await;
    }

    /// Fold the write-ahead log into the database file, leaving every
    /// connection open (`Db::checkpoint`). Run right before the Windows
    /// installer starts, after which the app exits without closing anything,
    /// or carries on if the installer didn't start.
    pub async fn checkpoint(&self) -> anyhow::Result<bool> {
        self.db.checkpoint().await
    }

    /// Get every verse in one chapter of one translation, in verse order.
    pub async fn chapter_verses(
        &self,
        translation_id: i64,
        book_id: i64,
        chapter: i64,
    ) -> anyhow::Result<Vec<Verse>> {
        db::get_chapter_verses(self.db.read(), translation_id, book_id, chapter).await
    }

    /// The highest verse number any translation has in one chapter.
    pub async fn chapter_last_verse(&self, book_id: i64, chapter: i64) -> anyhow::Result<i64> {
        db::get_chapter_last_verse(self.db.read(), book_id, chapter).await
    }

    /// The verse numbers a chapter has in any translation, in order.
    pub async fn chapter_verses_numbered_anywhere(
        &self,
        book_id: i64,
        chapter: i64,
    ) -> anyhow::Result<Vec<i64>> {
        db::get_chapter_verses_numbered_anywhere(self.db.read(), book_id, chapter).await
    }

    /// The last chapter read, if any.
    pub async fn reading_position(&self) -> anyhow::Result<Option<(i64, i64, i64)>> {
        db::get_reading_position(self.db.read()).await
    }

    /// The last chapter read, if any, and where in it the reader was, if
    /// that's known for that chapter (`db::get_reading_place`).
    pub async fn reading_place(&self) -> anyhow::Result<Option<ReadingPlace>> {
        db::get_reading_place(self.db.read()).await
    }

    /// Remember the last chapter read, and where in it the reader was
    /// (`at`; `None`, its top).
    pub async fn save_reading_position(
        &self,
        translation_id: i64,
        book_id: i64,
        chapter: i64,
        at: Option<TopVerse>,
    ) -> anyhow::Result<()> {
        db::save_reading_position_at(self.db.write(), translation_id, book_id, chapter, at).await
    }

    /// Cross-references for every verse in one chapter, ordered by verse
    /// then descending relevance score.
    pub async fn chapter_cross_references(
        &self,
        book_id: i64,
        chapter: i64,
    ) -> anyhow::Result<Vec<CrossReference>> {
        db::get_chapter_cross_references(self.db.read(), book_id, chapter).await
    }

    /// Bookmark a passage (see `db::bookmarks::add_bookmark`).
    pub async fn add_bookmark(
        &self,
        book_id: i64,
        chapter: i64,
        verse_start: i64,
        verse_end: i64,
    ) -> Result<Bookmark, BookmarkError> {
        db::bookmarks::add_bookmark(self.db.write(), book_id, chapter, verse_start, verse_end).await
    }

    /// Every bookmark, newest first, as it reads in one translation.
    pub async fn bookmarks(
        &self,
        translation_id: i64,
    ) -> anyhow::Result<Vec<BookmarkInTranslation>> {
        db::bookmarks::list_bookmarks(self.db.read(), translation_id).await
    }

    /// Remove the bookmark with `id` and `created_at`; returns whether it
    /// existed.
    pub async fn remove_bookmark(&self, id: i64, created_at: &str) -> anyhow::Result<bool> {
        db::bookmarks::remove_bookmark(self.db.write(), id, created_at).await
    }

    /// Highlight every verse of a passage in `color` (see
    /// `db::highlights::set_highlights`).
    pub async fn set_highlights(
        &self,
        book_id: i64,
        chapter: i64,
        verse_start: i64,
        verse_end: i64,
        color: HighlightColor,
    ) -> Result<(), BookmarkError> {
        db::highlights::set_highlights(
            self.db.write(),
            book_id,
            chapter,
            verse_start,
            verse_end,
            color,
        )
        .await
    }

    /// Remove the highlight from every verse of a passage; returns how
    /// many verses had one.
    pub async fn remove_highlights(
        &self,
        book_id: i64,
        chapter: i64,
        verse_start: i64,
        verse_end: i64,
    ) -> anyhow::Result<usize> {
        db::highlights::remove_highlights(self.db.write(), book_id, chapter, verse_start, verse_end)
            .await
    }

    /// Every highlight, in Bible order.
    pub async fn highlights(&self) -> anyhow::Result<Vec<Highlight>> {
        db::highlights::list_highlights(self.db.read()).await
    }

    /// Every highlighted passage (consecutive verses in one color), in
    /// Bible order, as it reads in one translation.
    pub async fn highlight_passages(
        &self,
        translation_id: i64,
    ) -> anyhow::Result<Vec<HighlightPassageInTranslation>> {
        db::highlights::list_highlight_passages(self.db.read(), translation_id).await
    }

    /// The coordinates of every highlighted verse.
    pub async fn highlight_coordinates(&self) -> anyhow::Result<HashSet<(i64, i64, i64)>> {
        db::reader_data::highlight_coordinates(self.db.read()).await
    }

    /// Save a new note on a passage (see `db::notes::add_note`); `dates`
    /// keeps a restored note's own `created_at` and `updated_at`.
    pub async fn add_note(
        &self,
        passage: &Passage,
        body: &str,
        dates: Option<(&str, &str)>,
    ) -> Result<Note, NoteError> {
        db::notes::add_note(self.db.write(), passage, body, dates).await
    }

    /// Change the text of the note with `id` and `created_at`
    /// (`db::notes::update_note` says why both).
    pub async fn update_note(
        &self,
        id: i64,
        created_at: &str,
        body: &str,
    ) -> Result<Note, NoteError> {
        db::notes::update_note(self.db.write(), id, created_at, body).await
    }

    /// Delete the note with `id` and `created_at`, returning it as it was,
    /// if it existed.
    pub async fn delete_note(&self, id: i64, created_at: &str) -> anyhow::Result<Option<Note>> {
        db::notes::delete_note(self.db.write(), id, created_at).await
    }

    /// The note with `id` and `created_at`, if there is one.
    pub async fn note(&self, id: i64, created_at: &str) -> anyhow::Result<Option<Note>> {
        db::notes::note(self.db.read(), id, created_at).await
    }

    /// Every note overlapping a passage, in the order they're shown.
    pub async fn notes_overlapping(&self, passage: &Passage) -> anyhow::Result<Vec<Note>> {
        db::notes::notes_overlapping(self.db.read(), passage).await
    }

    /// Every note, in Bible order.
    pub async fn notes(&self) -> anyhow::Result<Vec<Note>> {
        db::notes::list_notes(self.db.read()).await
    }

    /// Where every note is and when it was written, without their text (see
    /// `db::notes::note_places`).
    pub async fn note_places(&self) -> anyhow::Result<Vec<db::notes::NotePlace>> {
        db::notes::note_places(self.db.read()).await
    }

    /// The AI findings on one chapter, in the order they're shown.
    pub async fn chapter_findings(
        &self,
        book_id: i64,
        chapter: i64,
    ) -> anyhow::Result<Vec<Finding>> {
        db::findings::list_findings(self.db.read(), book_id, chapter).await
    }

    /// Every AI finding, in Bible order.
    pub async fn findings(&self) -> anyhow::Result<Vec<Finding>> {
        db::findings::all_findings(self.db.read()).await
    }

    /// Every request's findings, the latest request first.
    pub async fn finding_requests(&self) -> anyhow::Result<Vec<FindingRequest>> {
        db::findings::list_requests(self.db.read()).await
    }

    /// Save findings as an agent's save does, all or none
    /// (`db::findings::add_findings`).
    pub async fn add_findings(
        &self,
        findings: &[NewFinding],
    ) -> Result<SavedFindings, FindingsError> {
        db::findings::add_findings(self.db.write(), findings).await
    }

    /// Put back removed findings exactly as they were (Undo), all or none;
    /// how many came back (`db::findings::restore_findings`).
    pub async fn restore_findings(&self, findings: &[RemovedFinding]) -> anyhow::Result<usize> {
        db::findings::restore_findings(self.db.write(), findings).await
    }

    /// Remove the finding with `id` and `created_at`, returning it as it
    /// was, if it existed.
    pub async fn remove_finding(
        &self,
        id: i64,
        created_at: &str,
    ) -> anyhow::Result<Option<Finding>> {
        db::findings::remove_finding(self.db.write(), id, created_at).await
    }

    /// Remove every finding of one request, returning them as they were.
    pub async fn remove_finding_request(&self, request: &str) -> anyhow::Result<Vec<Finding>> {
        db::findings::remove_request(self.db.write(), request).await
    }

    /// "Keep as mine": the reader's note on a finding's verses, and the
    /// finding gone, in one transaction (`db::findings::keep_as_mine`).
    pub async fn keep_finding_as_note(
        &self,
        id: i64,
        created_at: &str,
        body: &str,
    ) -> Result<Note, KeepError> {
        db::findings::keep_as_mine(self.db.write(), id, created_at, body).await
    }

    /// Whether "Let AI agents save findings" is on.
    pub async fn findings_enabled(&self) -> anyhow::Result<bool> {
        db::findings::findings_enabled(self.db.read()).await
    }

    /// Turn "Let AI agents save findings" on or off.
    pub async fn set_findings_enabled(&self, on: bool) -> anyhow::Result<()> {
        db::findings::set_findings_enabled(self.db.write(), on).await
    }

    /// Build whatever part of the search index is missing or stale.
    pub async fn ensure_search_index(&self) -> anyhow::Result<Vec<i64>> {
        db::ensure_search_index(&self.db).await
    }

    /// One page of verses matching every term, in Bible order, and the
    /// total number of matches.
    pub async fn search(
        &self,
        translation_id: i64,
        query: &SearchQuery,
        limit: i64,
        offset: i64,
    ) -> anyhow::Result<(i64, Vec<SearchHit>)> {
        db::search::search_verses(self.db.read(), translation_id, query, limit, offset).await
    }

    /// How many verses match every term, and how many of those are in the
    /// book (`db::search::count_matches`).
    pub async fn search_counts(
        &self,
        translation_id: i64,
        book_id: i64,
        query: &SearchQuery,
    ) -> anyhow::Result<(i64, i64)> {
        db::search::count_matches(self.db.read(), translation_id, book_id, query).await
    }

    /// One page of the book's verses matching every term, in Bible order.
    pub async fn search_in_book(
        &self,
        translation_id: i64,
        book_id: i64,
        query: &SearchQuery,
        limit: i64,
        offset: i64,
    ) -> anyhow::Result<Vec<SearchHit>> {
        let pool = self.db.read();
        db::search::matches_in_book(pool, translation_id, book_id, query, limit, offset).await
    }

    /// One page of every other book's verses matching every term, in Bible
    /// order.
    pub async fn search_outside_book(
        &self,
        translation_id: i64,
        book_id: i64,
        query: &SearchQuery,
        limit: i64,
        offset: i64,
    ) -> anyhow::Result<Vec<SearchHit>> {
        let pool = self.db.read();
        db::search::matches_outside_book(pool, translation_id, book_id, query, limit, offset).await
    }

    /// The reader's data a full backup holds, read as one moment of the
    /// database (`db::reader_data::snapshot`).
    pub async fn reader_snapshot(&self) -> anyhow::Result<db::reader_data::ReaderSnapshot> {
        db::reader_data::snapshot(self.db.read()).await
    }

    /// Every bookmark, oldest first, for export.
    pub async fn all_bookmarks(&self) -> anyhow::Result<Vec<Bookmark>> {
        db::reader_data::all_bookmarks(self.db.read()).await
    }

    /// The coordinates of every bookmark.
    pub async fn bookmark_coordinates(&self) -> anyhow::Result<HashSet<(i64, i64, i64, i64)>> {
        db::reader_data::bookmark_coordinates(self.db.read()).await
    }

    /// The passage, text and date of every note.
    pub async fn stored_notes(&self) -> anyhow::Result<Vec<db::reader_data::StoredNote>> {
        db::reader_data::stored_notes(self.db.read()).await
    }

    /// The highest verse number any translation has, per (book, chapter).
    pub async fn last_verses(&self) -> anyhow::Result<HashMap<(i64, i64), i64>> {
        db::reader_data::last_verses(self.db.read()).await
    }

    /// The current time, in the database's timestamp format.
    pub async fn now(&self) -> anyhow::Result<String> {
        db::reader_data::now(self.db.read()).await
    }

    /// The database's schema version now (`Db::schema_version`).
    pub async fn schema_version(&self) -> anyhow::Result<i64> {
        self.db.schema_version().await
    }

    /// The database's file (`Db::file`).
    pub async fn database_file(&self) -> anyhow::Result<std::path::PathBuf> {
        self.db.file().await
    }

    /// What replacing with a file that replaces `replaceable` would remove
    /// now (`db::reader_data::replace_check`).
    pub async fn replace_check(
        &self,
        replaceable: db::reader_data::Replaceable,
    ) -> anyhow::Result<db::reader_data::ReplaceCheck> {
        db::reader_data::replace_check(self.db.read(), replaceable).await
    }

    /// Apply a validated import, all or nothing.
    pub async fn apply_import(
        &self,
        bookmarks: &[NewBookmark],
        highlights: Option<&[NewHighlight]>,
        notes: Option<&[NewNote]>,
        findings: Option<FindingsImport<'_>>,
        mode: db::reader_data::ImportMode<'_>,
        position: Option<&NewPosition>,
    ) -> Result<ImportCounts, ApplyImportError> {
        db::reader_data::apply_import(
            self.db.write(),
            bookmarks,
            highlights,
            notes,
            findings,
            mode,
            position,
        )
        .await
    }
}
