//! Replace removes only what the reader's preview showed: what it would
//! remove is read when the file is previewed (`reader_data::replace_check`)
//! and compared again inside the import's write transaction, before the
//! first delete. Any change in between, of any kind, in any collection the
//! file replaces, refuses the import and changes nothing. And no write can
//! land between that comparison and the deletes: the import stops at
//! [`after_the_check`] only inside a test's [`Pause`], so another process's
//! write is tried right there, in order, without sleeps. Each test gets its
//! own disposable database (see `test_support`).

use std::sync::Arc;
use std::time::Duration;

use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{ConnectOptions, Connection};
use tokio::sync::Notify;

use super::bookmarks::{add_bookmark, remove_bookmark};
use super::findings::{add_findings, all_findings, remove_finding};
use super::highlights::{remove_highlights, set_highlights};
use super::notes::{Passage, add_note, delete_note, list_notes, update_note};
use super::reader_data::{
    ApplyImportError, FindingsImport, ImportMode, NewBookmark, NewNote, ReaderSnapshot,
    Replaceable, all_bookmarks, apply_import, replace_check, snapshot,
};
use super::test_support::{TempDb, fresh_database};
use super::{Db, HighlightColor, NewFinding};

const JOHN: i64 = 43;

const EVERYTHING: Replaceable = Replaceable {
    highlights: true,
    notes: true,
    findings: true,
};

/// Where a test holds the import: it says when it's there (`reached`) and
/// waits to be let go (`resume`), as `snapshot_tests`' pause does.
#[derive(Default)]
struct Pause {
    reached: Notify,
    resume: Notify,
}

tokio::task_local! {
    static PAUSE: Arc<Pause>;
}

/// The import's pause point, between its check and its first delete.
/// Outside a test's [`PAUSE`] scope (every other import) it does nothing.
pub(super) async fn after_the_check() {
    if let Ok(pause) = PAUSE.try_with(Arc::clone) {
        pause.reached.notify_one();
        pause.resume.notified().await;
    }
}

fn verse(chapter: i64, verse: i64) -> Passage {
    Passage {
        book_id: JOHN,
        chapter,
        verse_start: verse,
        verse_end: verse,
    }
}

fn finding(chapter: i64, v: i64, request: &str) -> NewFinding {
    NewFinding {
        passage: verse(chapter, v),
        agent: "Claude".to_string(),
        request: request.to_string(),
        created_at: None,
    }
}

/// The reader's records before the preview: a bookmark, a highlight, a note
/// and an AI finding, each in John 3.
async fn readers_records(pool: &Db) {
    add_bookmark(pool.write(), JOHN, 3, 16, 16)
        .await
        .expect("a bookmark");
    set_highlights(pool.write(), JOHN, 3, 16, 16, HighlightColor::Yellow)
        .await
        .expect("a highlight");
    add_note(pool.write(), &verse(3, 16), "Loved.", None)
        .await
        .expect("a note");
    add_findings(pool.write(), &[finding(3, 16, "love")])
        .await
        .expect("a finding");
}

/// The file's records: a bookmark and a note on John 1:1, and a finding.
struct File {
    bookmarks: Vec<NewBookmark>,
    notes: Vec<NewNote>,
    findings: Vec<NewFinding>,
}

fn file() -> File {
    let at = Some("2026-01-02T03:04:05.006Z".to_string());
    File {
        bookmarks: vec![NewBookmark {
            book_id: JOHN,
            chapter: 1,
            verse_start: 1,
            verse_end: 1,
            created_at: at.clone(),
        }],
        notes: vec![NewNote {
            book_id: JOHN,
            chapter: 1,
            verse_start: 1,
            verse_end: 1,
            body: "In the beginning.".to_string(),
            created_at: at.clone(),
            updated_at: at,
        }],
        findings: vec![finding(1, 1, "word")],
    }
}

/// Replaces every collection with `file`'s, as the preview's `check` saw
/// them.
async fn replace(
    pool: &Db,
    file: &File,
    check: &super::reader_data::ReplaceCheck,
) -> Result<super::reader_data::ImportCounts, ApplyImportError> {
    apply_import(
        pool.write(),
        &file.bookmarks,
        Some(&[]),
        Some(&file.notes),
        Some(FindingsImport {
            findings: &file.findings,
            enabled: None,
        }),
        ImportMode::Replace(check),
        None,
    )
    .await
}

/// A change made between the preview and Import.
#[derive(Debug, Clone, Copy)]
enum Change {
    AddBookmark,
    RemoveBookmark,
    SwapBookmark,
    AddHighlight,
    RemoveHighlight,
    RecolorHighlight,
    SwapHighlight,
    AddNote,
    RemoveNote,
    EditNote,
    SwapNote,
    AddFinding,
    RemoveFinding,
    SwapFinding,
}

impl Change {
    async fn make(self, pool: &Db) {
        let w = pool.write();
        let bookmark = || async { all_bookmarks(pool.read()).await.expect("bookmarks")[0].clone() };
        let note = || async { list_notes(pool.read()).await.expect("notes")[0].clone() };
        let finding_here =
            || async { all_findings(pool.read()).await.expect("findings")[0].clone() };
        match self {
            Self::AddBookmark => drop(add_bookmark(w, JOHN, 3, 17, 17).await.expect("added")),
            Self::RemoveBookmark | Self::SwapBookmark => {
                let b = bookmark().await;
                assert!(
                    remove_bookmark(w, b.id, &b.created_at)
                        .await
                        .expect("removed")
                );
                if matches!(self, Self::SwapBookmark) {
                    add_bookmark(w, JOHN, 3, 17, 17).await.expect("added");
                }
            }
            Self::AddHighlight => set_highlights(w, JOHN, 3, 17, 17, HighlightColor::Green)
                .await
                .expect("added"),
            Self::RemoveHighlight | Self::SwapHighlight => {
                remove_highlights(w, JOHN, 3, 16, 16)
                    .await
                    .expect("removed");
                if matches!(self, Self::SwapHighlight) {
                    set_highlights(w, JOHN, 3, 17, 17, HighlightColor::Yellow)
                        .await
                        .expect("added");
                }
            }
            Self::RecolorHighlight => set_highlights(w, JOHN, 3, 16, 16, HighlightColor::Green)
                .await
                .expect("recolored"),
            Self::AddNote => drop(
                add_note(w, &verse(3, 17), "More.", None)
                    .await
                    .expect("added"),
            ),
            Self::RemoveNote | Self::SwapNote => {
                let n = note().await;
                delete_note(w, n.id, &n.created_at).await.expect("removed");
                if matches!(self, Self::SwapNote) {
                    // The same passage and words, under another id.
                    add_note(w, &verse(3, 16), "Loved.", None)
                        .await
                        .expect("added");
                }
            }
            Self::EditNote => {
                let n = note().await;
                update_note(w, n.id, &n.created_at, "Loved, all of it.")
                    .await
                    .expect("edited");
            }
            Self::AddFinding => drop(
                add_findings(w, &[finding(3, 17, "light")])
                    .await
                    .expect("added"),
            ),
            Self::RemoveFinding | Self::SwapFinding => {
                let f = finding_here().await;
                remove_finding(w, f.id, &f.created_at)
                    .await
                    .expect("removed");
                if matches!(self, Self::SwapFinding) {
                    add_findings(w, &[finding(3, 16, "love")])
                        .await
                        .expect("added");
                }
            }
        }
    }
}

/// Each kind of change in each collection, made after the preview's check:
/// Replace refuses, and the database is exactly as the change left it.
#[tokio::test]
async fn any_change_after_the_preview_refuses_replace_and_changes_nothing() {
    use Change::*;
    for change in [
        AddBookmark,
        RemoveBookmark,
        SwapBookmark,
        AddHighlight,
        RemoveHighlight,
        RecolorHighlight,
        SwapHighlight,
        AddNote,
        RemoveNote,
        EditNote,
        SwapNote,
        AddFinding,
        RemoveFinding,
        SwapFinding,
    ] {
        let (_db, pool) = fresh_database("replace_check_change").await;
        readers_records(&pool).await;
        let check = replace_check(pool.read(), EVERYTHING)
            .await
            .expect("the check");
        change.make(&pool).await;
        let before: ReaderSnapshot = snapshot(pool.read()).await.expect("a snapshot");
        let refused = replace(&pool, &file(), &check).await;
        assert!(
            matches!(refused, Err(ApplyImportError::Changed)),
            "{change:?}: {refused:?}"
        );
        assert_eq!(
            snapshot(pool.read()).await.expect("a snapshot"),
            before,
            "{change:?}: nothing changed"
        );
    }
}

/// With nothing changed, Replace goes ahead; and a collection the file
/// can't replace (findings, for a format 3 file) may change meanwhile: it
/// isn't removed, so it isn't checked.
#[tokio::test]
async fn unchanged_replace_goes_ahead_and_a_collection_the_file_keeps_isnt_checked() {
    let (_db, pool) = fresh_database("replace_check_same").await;
    readers_records(&pool).await;
    let file = file();
    let check = replace_check(pool.read(), EVERYTHING)
        .await
        .expect("the check");
    let counts = replace(&pool, &file, &check).await.expect("replaced");
    assert_eq!(
        (
            counts.removed,
            counts.highlights_removed,
            counts.notes_removed,
            counts.findings_removed
        ),
        (1, 1, 1, 1)
    );

    let (_db, pool) = fresh_database("replace_check_format_3").await;
    readers_records(&pool).await;
    let notes_only = Replaceable {
        findings: false,
        ..EVERYTHING
    };
    let check = replace_check(pool.read(), notes_only)
        .await
        .expect("the check");
    Change::AddFinding.make(&pool).await;
    apply_import(
        pool.write(),
        &file.bookmarks,
        Some(&[]),
        Some(&file.notes),
        None,
        ImportMode::Replace(&check),
        None,
    )
    .await
    .expect("replaced");
    assert_eq!(all_findings(pool.read()).await.expect("findings").len(), 2);
}

/// Merging never asks again: it removes nothing.
#[tokio::test]
async fn merging_is_never_refused() {
    let (_db, pool) = fresh_database("replace_check_merge").await;
    readers_records(&pool).await;
    Change::AddFinding.make(&pool).await;
    let file = file();
    apply_import(
        pool.write(),
        &file.bookmarks,
        Some(&[]),
        Some(&file.notes),
        Some(FindingsImport {
            findings: &file.findings,
            enabled: None,
        }),
        ImportMode::Merge,
        None,
    )
    .await
    .expect("merged");
    assert_eq!(all_findings(pool.read()).await.expect("findings").len(), 3);
}

/// Another process (the CLI saving a finding) can't write between the
/// check and the deletes: held there, the import has the write lock, and a
/// write that won't wait for it is refused at once. Let go, the import
/// commits; the finding saved after it is kept, never removed unseen.
#[tokio::test]
async fn no_write_lands_between_the_check_and_the_deletes() {
    let (db, pool) = fresh_database("replace_check_between").await;
    readers_records(&pool).await;
    let check = replace_check(pool.read(), EVERYTHING)
        .await
        .expect("the check");

    let pause = Arc::new(Pause::default());
    let importing = {
        let pool = pool.clone();
        tokio::spawn(PAUSE.scope(Arc::clone(&pause), async move {
            replace(&pool, &file(), &check).await
        }))
    };
    pause.reached.notified().await;

    let mut other = other_process(&db).await;
    let refused = sqlx::query("BEGIN IMMEDIATE").execute(&mut other).await;
    let message = refused
        .expect_err("the write lock is the import's")
        .to_string();
    assert!(message.contains("database is locked"), "{message}");

    pause.resume.notify_one();
    let counts = importing.await.expect("the import ran").expect("replaced");
    assert_eq!(counts.findings_removed, 1);

    sqlx::query(
        "INSERT INTO ai_findings (book_id, chapter, verse_start, verse_end, agent, request) \
         VALUES (43, 3, 17, 17, 'Claude', 'light')",
    )
    .execute(&mut other)
    .await
    .expect("saved once the import is done");
    let requests: Vec<String> = all_findings(pool.read())
        .await
        .expect("findings")
        .into_iter()
        .map(|f| f.request)
        .collect();
    assert_eq!(requests, ["word", "light"]);
    other.close().await.expect("closed");
}

/// A connection of another process's to the same file, that won't wait
/// for a lock.
async fn other_process(db: &TempDb) -> sqlx::SqliteConnection {
    SqliteConnectOptions::new()
        .filename(db.path())
        .busy_timeout(Duration::ZERO)
        .connect()
        .await
        .expect("another connection")
}
