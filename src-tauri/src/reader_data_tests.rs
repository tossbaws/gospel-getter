//! Export and import of the reader's data, end to end through the same
//! functions the commands use (everything but the native file dialog),
//! against disposable databases and real files in a scratch directory.

use serde_json::Value;
use std::path::{Path, PathBuf};

use crate::commands::{
    self, AppState, ApplyImportOutcome, ExportOutcome, ImportChoice, ImportResultDto,
    build_reader_data, prepare_import, save_reader_data,
};
use crate::db::Passage;
use crate::db::test_support::{
    TempDb, bundled, fill_findings, fill_notes, fresh_database, other_tables_snapshot,
    verses_snapshot,
};
use crate::reader_data::{
    self, Layout, LineSpacing, MAX_SHOWN_FILE_CHARS, Preferences, TextSize, Theme, TranslationCode,
    Width,
};

async fn app(label: &str) -> (TempDb, AppState) {
    let (db, pool) = fresh_database(label).await;
    let state = AppState::load(pool).await.expect("load state");
    state.search_index.set_ready();
    (db, state)
}

/// A path for a test file, beside the test's own database.
fn file(db: &TempDb, name: &str) -> PathBuf {
    db.path().with_file_name(name)
}

fn matrix_prefs() -> Preferences {
    Preferences {
        theme: Some(Theme::Matrix),
        text_size: Some(TextSize::Large),
        line_spacing: Some(LineSpacing::Relaxed),
        width: Some(Width::Wide),
        layout: Some(Layout::Flowing),
        reading_mode: Some(false),
        compare: Some(true),
        compare_with: TranslationCode::new("bsb"),
    }
}

/// Bookmarks (coordinates and dates) and the reading position: everything
/// an import may change.
async fn personal(
    state: &AppState,
) -> (Vec<(i64, i64, i64, i64, String)>, Option<(i64, i64, i64)>) {
    let bookmarks = state
        .store
        .all_bookmarks()
        .await
        .unwrap()
        .into_iter()
        .map(|b| {
            (
                b.book_id,
                b.chapter,
                b.verse_start,
                b.verse_end,
                b.created_at,
            )
        })
        .collect();
    (bookmarks, state.store.reading_position().await.unwrap())
}

async fn export_to(state: &AppState, path: &Path, prefs: Preferences) -> ExportOutcome {
    let data = build_reader_data(state, prefs).await.unwrap();
    save_reader_data(&data, path).await.unwrap()
}

/// Choose `path` for import; panics unless it's valid. Returns the token.
async fn preview(state: &AppState, path: &Path) -> commands::ImportPreviewDto {
    match prepare_import(state, path).await.unwrap() {
        ImportChoice::Ready { preview } => *preview,
        ImportChoice::Invalid {
            message, problems, ..
        } => {
            panic!("expected a valid file: {message} {problems:?}")
        }
        ImportChoice::Cancelled => unreachable!(),
    }
}

/// `apply_pending_import`, done (or failed): nothing here changes the
/// reader's data between the preview and Import, which would ask again.
async fn apply_done(
    state: &AppState,
    token: u64,
    replace: bool,
    restore_position: bool,
    restore_findings_permission: bool,
) -> Result<ImportResultDto, String> {
    match commands::apply_pending_import(
        state,
        token,
        replace,
        restore_position,
        restore_findings_permission,
    )
    .await?
    {
        ApplyImportOutcome::Done(result) => Ok(*result),
        ApplyImportOutcome::Changed { preview } => {
            panic!("nothing changed after the preview, but it asked again: {preview:?}")
        }
    }
}

async fn import(state: &AppState, path: &Path, replace: bool) -> ImportResultDto {
    let p = preview(state, path).await;
    apply_done(state, p.token, replace, true, false)
        .await
        .unwrap()
}

async fn invalid(state: &AppState, path: &Path) -> (String, Vec<String>) {
    match prepare_import(state, path).await.unwrap() {
        ImportChoice::Invalid {
            message, problems, ..
        } => (message, problems),
        ImportChoice::Ready { .. } => panic!("expected {} to be rejected", path.display()),
        ImportChoice::Cancelled => unreachable!(),
    }
}

/// A minimal valid file with the given bookmarks JSON.
fn file_with(bookmarks: &str, position: &str) -> String {
    format!(
        r#"{{"format": "gospel-getter-reader-data", "format_version": 1,
            "exported_at": "2026-10-04T00:00:00.000Z", "app_version": "2.2.0",
            "reading_position": {position}, "bookmarks": [{bookmarks}]}}"#
    )
}

#[tokio::test]
async fn export_round_trips_into_a_fresh_install() {
    let (db, a) = app("rd_export").await;
    commands::bookmark_passage(&a, 43, 3, 16, 18).await.unwrap();
    commands::bookmark_passage(&a, 19, 23, 1, 1).await.unwrap();
    // Romans 14:24 is numbered only in the WEB; it still travels.
    commands::bookmark_passage(&a, 45, 14, 24, 24)
        .await
        .unwrap();
    commands::remember_position(&a, 45, 8, "web").await.unwrap();
    let before = personal(&a).await;

    let path = file(&db, "backup.gospel-getter.json");
    let ExportOutcome::Saved {
        bookmarks,
        has_position,
        preferences,
        ..
    } = export_to(&a, &path, matrix_prefs()).await
    else {
        panic!("expected saved")
    };
    assert_eq!((bookmarks, has_position, preferences), (3, true, 8));

    // The file is readable JSON with exactly the reader's data.
    let text = std::fs::read_to_string(&path).unwrap();
    let json: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(json["format"], "gospel-getter-reader-data");
    assert_eq!(json["format_version"], 3);
    assert_eq!(json["app_version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(
        json["reading_position"],
        serde_json::json!({"translation": "web", "book": 45, "book_name": "Romans", "chapter": 8})
    );
    assert_eq!(json["bookmarks"][0]["book"], 43);
    assert_eq!(json["bookmarks"][0]["book_name"], "John");
    assert_eq!(
        json["preferences"],
        serde_json::json!({"theme": "matrix", "text_size": "large", "line_spacing": "relaxed",
                           "width": "wide", "layout": "flowing", "reading_mode": false,
                           "compare": true, "compare_with": "bsb"})
    );
    // Never Bible text, ids or anything internal.
    let john_3_16 = &bundled("kjv")[42].chapters[2][15];
    assert!(!text.contains(john_3_16.as_str()));
    assert!(!text.contains("\"id\""));
    for internal in [
        "verse_search",
        "translation_id",
        "cross_ref",
        "search_index",
    ] {
        assert!(!text.contains(internal), "export mentions {internal}");
    }
    assert!(
        !path
            .with_file_name(".backup.gospel-getter.json.tmp")
            .exists()
    );

    // Into a different, fresh install: same bookmarks (dates kept), same
    // position, and the preview showed the preferences to apply.
    let (_db2, b) = app("rd_export_into").await;
    let p = preview(&b, &path).await;
    assert_eq!(p.bookmarks_in_file, 3);
    assert_eq!(
        (p.new_bookmarks, p.already_present, p.current_bookmarks),
        (3, 0, 0)
    );
    assert_eq!(p.preferences, matrix_prefs());
    assert_eq!(p.position.as_ref().unwrap().reference, "Romans 8 (WEB)");
    assert_eq!(p.sample[0], "John 3:16\u{2013}18");
    let result = apply_done(&b, p.token, false, true, false).await.unwrap();
    assert_eq!(
        (
            result.counts.added,
            result.counts.already_present,
            result.counts.removed
        ),
        (3, 0, 0)
    );
    assert_eq!(personal(&b).await, before);
}

#[tokio::test]
async fn merge_deduplicates_keeps_dates_and_reimporting_changes_nothing() {
    let (db, state) = app("rd_merge").await;
    commands::bookmark_passage(&state, 43, 3, 16, 16)
        .await
        .unwrap();
    let existing = personal(&state).await.0[0].clone();

    let path = file(&db, "merge.gospel-getter.json");
    std::fs::write(
        &path,
        file_with(
            r#"{"book": 43, "book_name": "John", "chapter": 3, "verse_start": 16, "verse_end": 16, "created_at": "2001-01-01T00:00:00Z"},
               {"book": 1, "chapter": 1, "verse_start": 1, "verse_end": 3, "created_at": "2020-05-06T07:08:09.5Z"},
               {"book": 1, "chapter": 1, "verse_start": 1, "verse_end": 3, "created_at": "2019-01-01T00:00:00Z"},
               {"book": 66, "chapter": 22, "verse_start": 21, "verse_end": 21}"#,
            r#"{"translation": "KJV", "book": 19, "chapter": 23}"#,
        ),
    )
    .unwrap();

    let p = preview(&state, &path).await;
    assert_eq!(
        (
            p.bookmarks_in_file,
            p.duplicates_in_file,
            p.new_bookmarks,
            p.already_present
        ),
        (3, 1, 2, 1)
    );
    let first = apply_done(&state, p.token, false, true, false)
        .await
        .unwrap();
    assert_eq!(
        (
            first.counts.added,
            first.counts.already_present,
            first.counts.removed
        ),
        (2, 1, 0)
    );

    let (bookmarks, position) = personal(&state).await;
    assert_eq!(bookmarks.len(), 3);
    // The bookmark that was already here is untouched (its own date).
    assert!(bookmarks.contains(&existing));
    // A duplicate in the file keeps the earliest date, normalized.
    assert!(bookmarks.contains(&(1, 1, 1, 3, "2019-01-01T00:00:00.000Z".to_string())));
    // Translation codes match regardless of case.
    assert_eq!(position, Some((1, 19, 23)));

    // Importing the same file again: nothing new.
    let after_first = personal(&state).await;
    let again = import(&state, &path, false).await;
    assert_eq!(
        (
            again.counts.added,
            again.counts.already_present,
            again.counts.removed
        ),
        (0, 3, 0)
    );
    assert_eq!(personal(&state).await, after_first);
}

#[tokio::test]
async fn replace_swaps_bookmarks_and_an_earlier_export_undoes_it() {
    let (db, state) = app("rd_replace").await;
    for (book, chapter, verse) in [(43, 3, 16), (45, 8, 28), (19, 23, 1)] {
        commands::bookmark_passage(&state, book, chapter, verse, verse)
            .await
            .unwrap();
    }
    commands::remember_position(&state, 43, 3, "kjv")
        .await
        .unwrap();
    let original = personal(&state).await;
    let backup = file(&db, "before-replace.gospel-getter.json");
    export_to(&state, &backup, Preferences::default()).await;

    let other = file(&db, "other.gospel-getter.json");
    std::fs::write(
        &other,
        file_with(
            r#"{"book": 1, "chapter": 1, "verse_start": 1, "verse_end": 1}"#,
            "null",
        ),
    )
    .unwrap();
    let p = preview(&state, &other).await;
    assert_eq!(
        p.current_bookmarks, 3,
        "the preview says what replacing removes"
    );
    let result = apply_done(&state, p.token, true, true, false)
        .await
        .unwrap();
    assert_eq!((result.counts.added, result.counts.removed), (1, 3));
    let (bookmarks, position) = personal(&state).await;
    assert_eq!(bookmarks.len(), 1);
    assert_eq!((bookmarks[0].0, bookmarks[0].1), (1, 1));
    assert_eq!(
        position, original.1,
        "a file without a position leaves it alone"
    );

    // Replacing again from the backup restores everything exactly.
    let restored = import(&state, &backup, true).await;
    assert_eq!((restored.counts.added, restored.counts.removed), (3, 1));
    assert_eq!(personal(&state).await, original);
}

#[tokio::test]
async fn restoring_the_position_is_optional() {
    let (db, state) = app("rd_position").await;
    commands::remember_position(&state, 1, 1, "kjv")
        .await
        .unwrap();
    let path = file(&db, "pos.gospel-getter.json");
    std::fs::write(
        &path,
        file_with("", r#"{"translation": "web", "book": 43, "chapter": 3}"#),
    )
    .unwrap();
    let p = preview(&state, &path).await;
    let result = apply_done(&state, p.token, false, false, false)
        .await
        .unwrap();
    assert!(result.position.is_none());
    assert_eq!(personal(&state).await.1, Some((1, 1, 1)));
}

/// The verse the reader was at is only for reopening on this computer
/// (R10): an export with one saved is byte for byte the export without it,
/// in the same format, its position the chapter alone.
#[tokio::test]
async fn an_export_is_the_same_with_or_without_the_verse_read() {
    let (_db, state) = app("rd_export_place").await;
    commands::bookmark_passage(&state, 43, 3, 16, 16)
        .await
        .unwrap();
    commands::remember_position(&state, 43, 3, "web")
        .await
        .unwrap();
    let at_the_top = build_reader_data(&state, matrix_prefs()).await.unwrap();
    commands::remember_place(&state, 43, 3, "web", Some(16), Some(-12.5))
        .await
        .unwrap();
    let mut at_the_verse = build_reader_data(&state, matrix_prefs()).await.unwrap();
    at_the_verse.exported_at = at_the_top.exported_at.clone();
    let top = reader_data::to_file_contents(&at_the_top).unwrap();
    let verse = reader_data::to_file_contents(&at_the_verse).unwrap();
    assert_eq!(verse, top);
    let json: Value = serde_json::from_str(&verse).unwrap();
    // No AI findings and the switch off: format 3, which 2.8.0 to 2.25.x
    // restore in full.
    assert_eq!(json["format_version"], reader_data::FORMAT_VERSION_3);
    assert_eq!(
        json["reading_position"],
        serde_json::json!({"translation": "web", "book": 43, "book_name": "John", "chapter": 3})
    );
}

/// Restoring a backup's position opens its chapter at the top, even when
/// it's the chapter the reader was in (a backup has no verse); not
/// restoring it keeps the reader's place.
#[tokio::test]
async fn restoring_a_backups_position_forgets_the_verse() {
    let (db, state) = app("rd_import_place").await;
    let path = file(&db, "pos.gospel-getter.json");
    std::fs::write(
        &path,
        file_with("", r#"{"translation": "web", "book": 43, "chapter": 3}"#),
    )
    .unwrap();
    for restore in [false, true] {
        commands::remember_place(&state, 43, 3, "web", Some(16), Some(-12.5))
            .await
            .unwrap();
        let p = preview(&state, &path).await;
        apply_done(&state, p.token, false, restore, false)
            .await
            .unwrap();
        let home = commands::home(&state).await;
        assert_eq!(
            (home.current_book_id, home.current_chapter),
            (43, 3),
            "restore {restore}"
        );
        let verse = if restore { None } else { Some(16) };
        assert_eq!(home.current_verse, verse, "restore {restore}");
    }
}

/// A display preference this version can't apply (here a theme from a
/// later version, and a text size that doesn't exist) is skipped and
/// named in the preview; the bookmarks, position and the valid
/// preferences import as usual. (An invalid preference used to refuse the
/// whole file: see `invalid_files_are_rejected_whole_and_change_nothing`
/// for what still does.)
#[tokio::test]
async fn unknown_preferences_are_skipped_and_everything_else_imports() {
    let (db, state) = app("rd_lenient_prefs").await;
    let ok = r#"{"book": 43, "chapter": 3, "verse_start": 16, "verse_end": 16}"#;
    let path = file(&db, "later.gospel-getter.json");
    std::fs::write(
        &path,
        file_with(ok, r#"{"translation": "web", "book": 19, "chapter": 23}"#).replace(
            "\"bookmarks\"",
            "\"preferences\": {\"theme\": \"aurora\", \"text_size\": \"huge\", \
             \"line_spacing\": \"relaxed\"}, \"bookmarks\"",
        ),
    )
    .unwrap();
    let p = preview(&state, &path).await;
    assert_eq!(
        p.skipped_preferences,
        ["theme “aurora”", "text size “huge”"]
    );
    assert_eq!(
        p.skipped_preferences_notice.as_deref(),
        Some(
            "Skipped 2 display settings this version of Gospel Getter doesn’t know: \
             theme “aurora”, text size “huge”."
        )
    );
    assert_eq!(
        p.preferences,
        Preferences {
            line_spacing: Some(LineSpacing::Relaxed),
            ..Preferences::default()
        }
    );
    let result = apply_done(&state, p.token, false, true, false)
        .await
        .unwrap();
    assert_eq!(result.counts.added, 1);
    let (bookmarks, position) = personal(&state).await;
    let coordinates: Vec<_> = bookmarks.iter().map(|b| (b.0, b.1, b.2, b.3)).collect();
    assert_eq!(coordinates, [(43, 3, 16, 16)]);
    assert_eq!(
        position.map(|(_, book, chapter)| (book, chapter)),
        Some((19, 23))
    );

    // A file with nothing to skip says nothing about it.
    let plain = file(&db, "plain.gospel-getter.json");
    std::fs::write(&plain, file_with(ok, "null")).unwrap();
    let p = preview(&state, &plain).await;
    assert!(p.skipped_preferences.is_empty());
    assert_eq!(p.skipped_preferences_notice, None);
}

#[tokio::test]
async fn invalid_files_are_rejected_whole_and_change_nothing() {
    let (db, state) = app("rd_invalid").await;
    commands::bookmark_passage(&state, 43, 3, 16, 16)
        .await
        .unwrap();
    commands::remember_position(&state, 43, 3, "kjv")
        .await
        .unwrap();
    let before = personal(&state).await;

    let ok = r#"{"book": 43, "chapter": 3, "verse_start": 1, "verse_end": 1}"#;
    let cases: Vec<(&str, String, &str)> = vec![
        ("not json", "{bookmarks".into(), "isn't valid JSON (line 1"),
        (
            "other json",
            "[1, 2, 3]".into(),
            "This isn't a Gospel Getter file of bookmarks, highlights, notes and settings.",
        ),
        (
            "newer",
            r#"{"format": "gospel-getter-reader-data", "format_version": 7}"#.into(),
            "newer version of Gospel Getter (data format 7)",
        ),
        (
            "unknown field",
            file_with(ok, "null").replace("\"bookmarks\"", "\"verses\": [], \"bookmarks\""),
            "unknown field `verses`",
        ),
        (
            "no book 67",
            file_with(
                r#"{"book": 67, "chapter": 1, "verse_start": 1, "verse_end": 1}"#,
                "null",
            ),
            "there's no book number 67",
        ),
        (
            "no chapter",
            file_with(
                r#"{"book": 43, "chapter": 22, "verse_start": 1, "verse_end": 1}"#,
                "null",
            ),
            "there's no John 22 (John has 21 chapters)",
        ),
        (
            "past the end",
            file_with(
                r#"{"book": 43, "chapter": 3, "verse_start": 36, "verse_end": 40}"#,
                "null",
            ),
            "John 3 ends at verse 36",
        ),
        (
            "backwards",
            file_with(
                r#"{"book": 43, "chapter": 3, "verse_start": 5, "verse_end": 4}"#,
                "null",
            ),
            "isn't a valid verse range",
        ),
        (
            "verse 0",
            file_with(
                r#"{"book": 43, "chapter": 3, "verse_start": 0, "verse_end": 1}"#,
                "null",
            ),
            "isn't a valid verse range",
        ),
        (
            "wrong name",
            file_with(
                r#"{"book": 43, "book_name": "Mark", "chapter": 3, "verse_start": 1, "verse_end": 1}"#,
                "null",
            ),
            "book 43 is John, not Mark",
        ),
        (
            "bad date",
            file_with(
                r#"{"book": 43, "chapter": 3, "verse_start": 1, "verse_end": 1, "created_at": "last Tuesday"}"#,
                "null",
            ),
            "isn't a valid UTC time",
        ),
        (
            "bad translation",
            file_with(ok, r#"{"translation": "niv", "book": 43, "chapter": 3}"#),
            "no \u{201c}niv\u{201d} translation (it has kjv, bsb, web)",
        ),
        (
            "bad position chapter",
            file_with(ok, r#"{"translation": "kjv", "book": 65, "chapter": 2}"#),
            "there's no Jude 2",
        ),
        (
            "negative book",
            file_with(
                r#"{"book": -1, "chapter": 1, "verse_start": 1, "verse_end": 1}"#,
                "null",
            ),
            "there's no book number -1",
        ),
        (
            "string number",
            file_with(
                r#"{"book": "43", "chapter": 3, "verse_start": 1, "verse_end": 1}"#,
                "null",
            ),
            "invalid type",
        ),
    ];
    for (label, contents, expected) in &cases {
        let path = file(
            &db,
            &format!("{}.gospel-getter.json", label.replace(' ', "-")),
        );
        std::fs::write(&path, contents).unwrap();
        let (message, problems) = invalid(&state, &path).await;
        let all = format!("{message} {}", problems.join(" "));
        assert!(all.contains(expected), "{label}: {all}");
        assert_eq!(personal(&state).await, before, "{label} changed something");
    }

    // One bad bookmark among good ones still rejects the whole file.
    let mixed = file(&db, "mixed.gospel-getter.json");
    std::fs::write(
        &mixed,
        file_with(
            &format!(
                "{ok}, {}",
                r#"{"book": 99, "chapter": 1, "verse_start": 1, "verse_end": 1}"#
            ),
            "null",
        ),
    )
    .unwrap();
    let (_, problems) = invalid(&state, &mixed).await;
    assert_eq!(
        problems,
        vec!["Bookmark 2: there's no book number 99.".to_string()]
    );
    assert_eq!(personal(&state).await, before);

    // Too large, and missing.
    let big = file(&db, "big.gospel-getter.json");
    std::fs::write(
        &big,
        vec![b' '; crate::reader_data::MAX_FILE_BYTES as usize + 1],
    )
    .unwrap();
    assert!(invalid(&state, &big).await.0.contains("too large"));
    let (message, _) = invalid(&state, &file(&db, "missing.json")).await;
    assert!(
        message.starts_with("The file couldn't be read"),
        "{message}"
    );
    assert_eq!(personal(&state).await, before);
}

#[tokio::test]
async fn an_empty_export_imports_cleanly() {
    let (db, state) = app("rd_empty").await;
    let path = file(&db, "empty.gospel-getter.json");
    let ExportOutcome::Saved {
        bookmarks,
        has_position,
        preferences,
        ..
    } = export_to(&state, &path, Preferences::default()).await
    else {
        panic!()
    };
    assert_eq!((bookmarks, has_position, preferences), (0, false, 0));
    let json: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(json["bookmarks"], serde_json::json!([]));
    assert_eq!(json["reading_position"], Value::Null);
    assert_eq!(json["preferences"], serde_json::json!({}));

    let p = preview(&state, &path).await;
    assert_eq!((p.bookmarks_in_file, p.position.is_none()), (0, true));
    let result = apply_done(&state, p.token, false, true, false)
        .await
        .unwrap();
    assert_eq!((result.counts.added, result.counts.removed), (0, 0));
    assert_eq!(personal(&state).await, (Vec::new(), None));
}

#[tokio::test]
async fn a_failed_import_rolls_back_completely() {
    let (db, pool) = fresh_database("rd_rollback").await;
    let state = AppState::load(pool.clone()).await.unwrap();
    commands::bookmark_passage(&state, 43, 3, 16, 16)
        .await
        .unwrap();
    commands::bookmark_passage(&state, 45, 8, 28, 28)
        .await
        .unwrap();
    commands::remember_position(&state, 43, 3, "kjv")
        .await
        .unwrap();
    let before = personal(&state).await;

    let path = file(&db, "fails.gospel-getter.json");
    std::fs::write(
        &path,
        file_with(
            r#"{"book": 1, "chapter": 1, "verse_start": 1, "verse_end": 1},
               {"book": 1, "chapter": 2, "verse_start": 1, "verse_end": 1}"#,
            r#"{"translation": "web", "book": 1, "chapter": 2}"#,
        ),
    )
    .unwrap();
    // Make the second insert fail part-way through the transaction, after
    // the replace has already deleted everything.
    sqlx::query(
        "CREATE TRIGGER fail_import BEFORE INSERT ON bookmarks \
         WHEN NEW.chapter = 2 BEGIN SELECT RAISE(ABORT, 'simulated failure'); END",
    )
    .execute(pool.write().pool())
    .await
    .unwrap();

    let p = preview(&state, &path).await;
    let error = apply_done(&state, p.token, true, true, false)
        .await
        .unwrap_err();
    assert_eq!(error, "The import failed, so nothing was changed.");
    assert_eq!(personal(&state).await, before);

    // The preview is still pending, so the reader can retry once the
    // problem is gone.
    sqlx::query("DROP TRIGGER fail_import")
        .execute(pool.write().pool())
        .await
        .unwrap();
    let retry = apply_done(&state, p.token, true, true, false)
        .await
        .unwrap();
    assert_eq!((retry.counts.added, retry.counts.removed), (2, 2));
}

#[tokio::test]
async fn import_never_touches_bundled_data() {
    let (db, pool) = fresh_database("rd_bundled").await;
    let state = AppState::load(pool.clone()).await.unwrap();
    let verses_before = verses_snapshot(pool.read()).await;
    let tables_before: Vec<String> = other_tables_snapshot(pool.read())
        .await
        .into_iter()
        .filter(|r| !r.starts_with("reading_position"))
        .collect();
    let index_before: Vec<(i64, i64)> =
        sqlx::query_as("SELECT translation_id, verse_count FROM search_index_state ORDER BY 1")
            .fetch_all(pool.read())
            .await
            .unwrap();

    let path = file(&db, "bundled.gospel-getter.json");
    std::fs::write(
        &path,
        file_with(
            r#"{"book": 43, "chapter": 3, "verse_start": 16, "verse_end": 18}"#,
            r#"{"translation": "web", "book": 45, "chapter": 8}"#,
        ),
    )
    .unwrap();
    import(&state, &path, true).await;

    assert_eq!(verses_snapshot(pool.read()).await, verses_before);
    let tables_after: Vec<String> = other_tables_snapshot(pool.read())
        .await
        .into_iter()
        .filter(|r| !r.starts_with("reading_position"))
        .collect();
    assert_eq!(tables_after, tables_before);
    let index_after: Vec<(i64, i64)> =
        sqlx::query_as("SELECT translation_id, verse_count FROM search_index_state ORDER BY 1")
            .fetch_all(pool.read())
            .await
            .unwrap();
    assert_eq!(index_after, index_before);
}

#[tokio::test]
async fn saving_is_atomic_and_failures_leave_no_file() {
    let (db, state) = app("rd_write").await;
    let data = build_reader_data(&state, Preferences::default())
        .await
        .unwrap();

    // Into a folder that doesn't exist: an error, and nothing created.
    let nowhere = file(&db, "no-such-dir").join("x.gospel-getter.json");
    let error = save_reader_data(&data, &nowhere).await.unwrap_err();
    assert!(format!("{error:#}").contains("Couldn't write"), "{error:#}");
    assert!(!nowhere.exists());
    assert!(!nowhere.parent().unwrap().exists());

    // Over an existing file: replaced completely, no temporary left.
    let path = file(&db, "existing.gospel-getter.json");
    std::fs::write(&path, "old contents").unwrap();
    save_reader_data(&data, &path).await.unwrap();
    let written = std::fs::read_to_string(&path).unwrap();
    assert!(written.starts_with('{') && written.ends_with("}\n"));
    let leftovers: Vec<_> = std::fs::read_dir(path.parent().unwrap())
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[tokio::test]
async fn only_the_previewed_import_can_be_applied() {
    let (db, state) = app("rd_token").await;
    let path = file(&db, "token.gospel-getter.json");
    std::fs::write(
        &path,
        file_with(
            r#"{"book": 43, "chapter": 3, "verse_start": 16, "verse_end": 16}"#,
            "null",
        ),
    )
    .unwrap();

    let first = preview(&state, &path).await;
    let second = preview(&state, &path).await;
    assert_ne!(first.token, second.token);
    // Choosing another file replaced the first preview.
    assert!(
        apply_done(&state, first.token, false, true, false)
            .await
            .unwrap_err()
            .contains("no longer waiting")
    );

    // The previewed contents are what's applied, even if the file changes.
    std::fs::write(&path, "garbage").unwrap();
    // Cancelling discards it.
    commands::discard_pending_import(&state, second.token);
    assert!(
        apply_done(&state, second.token, false, true, false)
            .await
            .is_err()
    );
    assert_eq!(personal(&state).await, (Vec::new(), None));

    std::fs::write(
        &path,
        file_with(
            r#"{"book": 43, "chapter": 3, "verse_start": 16, "verse_end": 16}"#,
            "null",
        ),
    )
    .unwrap();
    let third = preview(&state, &path).await;
    std::fs::write(&path, "garbage").unwrap();
    let result = apply_done(&state, third.token, false, true, false)
        .await
        .unwrap();
    assert_eq!(result.counts.added, 1);
    // Applied once; the same token can't be applied twice.
    assert!(
        apply_done(&state, third.token, false, true, false)
            .await
            .is_err()
    );
}

/// Files in `dir` that look like leftover temporaries.
fn temp_leftovers(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".tmp"))
        .collect()
}

#[tokio::test]
async fn temporary_files_never_reuse_or_disturb_an_existing_file() {
    let db = TempDb::new("rd_temp_collision");
    let dir = db.path().parent().unwrap().to_path_buf();

    // A file already has the first candidate name (a leftover, or another
    // save's): it's skipped, not truncated or removed.
    let taken = dir.join(".x.tmp");
    std::fs::write(&taken, "someone else's data").unwrap();
    let temp =
        commands::create_temp_file(&dir, [".x.tmp".to_string(), ".y.tmp".to_string()]).unwrap();
    assert_eq!(temp.path(), dir.join(".y.tmp"));
    assert_eq!(
        std::fs::read_to_string(&taken).unwrap(),
        "someone else's data"
    );

    // Dropped without being persisted: only its own file is cleaned up.
    drop(temp);
    assert!(!dir.join(".y.tmp").exists());
    assert_eq!(
        std::fs::read_to_string(&taken).unwrap(),
        "someone else's data"
    );

    // Every candidate taken: an error, and nothing touched.
    let error = commands::create_temp_file(&dir, [".x.tmp".to_string()])
        .err()
        .expect("no free name");
    assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(
        std::fs::read_to_string(&taken).unwrap(),
        "someone else's data"
    );
}

/// The process's umask, set for a test and put back when it's dropped.
#[cfg(unix)]
struct Umask(libc::mode_t);

#[cfg(unix)]
impl Umask {
    fn set(mask: libc::mode_t) -> Self {
        // SAFETY: umask only swaps the process's file mode mask; it can't
        // fail and touches no memory.
        Self(unsafe { libc::umask(mask) })
    }
}

#[cfg(unix)]
impl Drop for Umask {
    fn drop(&mut self) {
        // SAFETY: as in `set`.
        unsafe { libc::umask(self.0) };
    }
}

/// Under the usual umask (022, which leaves a new file readable by
/// everyone), a backup and a Markdown export are each readable by the
/// reader alone (0600) from the moment the file exists, before a byte is in
/// it; replacing a private one leaves it private, and replacing one others
/// could read leaves it private too: never broader.
#[cfg(unix)]
#[tokio::test]
async fn exports_are_private_from_the_start_and_when_they_replace_a_file() {
    use std::os::unix::fs::PermissionsExt;
    let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    let set_mode = |path: &Path, mode: u32| {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    let (db, state) = app("rd_private_exports").await;
    let dir = db.path().parent().unwrap().to_path_buf();
    let _umask = Umask::set(0o022);

    let temp = commands::create_temp_file(&dir, [".private.tmp".to_string()]).unwrap();
    assert_eq!(mode(temp.path()), 0o600, "the temporary file, still empty");
    drop(temp);

    let backup = file(&db, "new.gospel-getter.json");
    export_to(&state, &backup, Preferences::default()).await;
    assert_eq!(mode(&backup), 0o600, "a new backup");

    let notes = commands::NotesFile {
        file_name: "notes.md".to_string(),
        contents: "# My notes\n".to_string(),
        notes: 0,
    };
    let markdown = file(&db, "new-notes.md");
    commands::save_notes_export(&notes, &markdown)
        .await
        .unwrap();
    assert_eq!(mode(&markdown), 0o600, "a new Markdown export");

    for (name, was) in [
        ("private.gospel-getter.json", 0o600),
        ("shared.gospel-getter.json", 0o644),
        ("private-notes.md", 0o600),
        ("shared-notes.md", 0o644),
    ] {
        let path = file(&db, name);
        std::fs::write(&path, "an earlier export").unwrap();
        set_mode(&path, was);
        if name.ends_with(".md") {
            commands::save_notes_export(&notes, &path).await.unwrap();
            assert_eq!(std::fs::read_to_string(&path).unwrap(), notes.contents);
        } else {
            export_to(&state, &path, Preferences::default()).await;
            assert!(reader_data::parse(&std::fs::read(&path).unwrap()).is_ok());
        }
        assert_eq!(mode(&path), 0o600, "{name}, {was:o} before");
    }
    assert_eq!(temp_leftovers(&dir), Vec::<String>::new());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn simultaneous_saves_to_one_file_each_complete_cleanly() {
    let (db, state) = app("rd_concurrent").await;
    let path = file(&db, "shared.gospel-getter.json");
    let mut datas = Vec::new();
    for (i, theme) in [
        Theme::Vaporwave,
        Theme::Matrix,
        Theme::HotPink,
        Theme::ClassicDark,
    ]
    .into_iter()
    .cycle()
    .take(8)
    .enumerate()
    {
        let mut data = build_reader_data(
            &state,
            Preferences {
                theme: Some(theme),
                ..Preferences::default()
            },
        )
        .await
        .unwrap();
        data.exported_at = format!("2026-10-05T00:00:0{i}.000Z");
        datas.push(data);
    }

    let saves: Vec<_> = datas
        .iter()
        .cloned()
        .map(|data| {
            let path = path.clone();
            tokio::spawn(async move { save_reader_data(&data, &path).await.map(|_| ()) })
        })
        .collect();
    for save in saves {
        save.await.unwrap().unwrap();
    }

    // Whichever finished last, the file is one complete export, and no
    // temporary file is left behind.
    let written = crate::reader_data::parse(&std::fs::read(&path).unwrap()).unwrap();
    assert!(datas.contains(&written));
    assert_eq!(temp_leftovers(path.parent().unwrap()), Vec::<String>::new());
}

#[tokio::test]
async fn a_failed_save_removes_its_temporary_file_and_keeps_the_target() {
    let (db, state) = app("rd_rename_fails").await;
    let data = build_reader_data(&state, Preferences::default())
        .await
        .unwrap();

    // The chosen name is an existing folder: the final rename fails.
    let target = file(&db, "a-folder.gospel-getter.json");
    std::fs::create_dir(&target).unwrap();
    std::fs::write(target.join("inside.txt"), "kept").unwrap();
    let error = save_reader_data(&data, &target).await.unwrap_err();
    assert!(format!("{error:#}").contains("Couldn't write"), "{error:#}");
    assert_eq!(
        std::fs::read_to_string(target.join("inside.txt")).unwrap(),
        "kept"
    );
    assert_eq!(
        temp_leftovers(target.parent().unwrap()),
        Vec::<String>::new()
    );
}

// ---- Highlights (format 2)

/// (book, chapter, verse, color, created_at, updated_at) of every highlight.
async fn highlight_rows(state: &AppState) -> Vec<(i64, i64, i64, String, String, String)> {
    state
        .store
        .highlights()
        .await
        .unwrap()
        .into_iter()
        .map(|h| {
            (
                h.book_id,
                h.chapter,
                h.verse,
                h.color.to_string(),
                h.created_at,
                h.updated_at,
            )
        })
        .collect()
}

/// (book, chapter, verse, color) of every highlight.
async fn colors(state: &AppState) -> Vec<(i64, i64, i64, String)> {
    highlight_rows(state)
        .await
        .into_iter()
        .map(|(b, c, v, color, ..)| (b, c, v, color))
        .collect()
}

/// A minimal valid format 2 file with the given bookmarks and highlights.
fn v2_file_with(bookmarks: &str, highlights: &str) -> String {
    format!(
        r#"{{"format": "gospel-getter-reader-data", "format_version": 2,
            "exported_at": "2026-10-08T00:00:00.000Z", "app_version": "2.5.0",
            "reading_position": null, "bookmarks": [{bookmarks}], "highlights": [{highlights}]}}"#
    )
}

#[tokio::test]
async fn highlights_round_trip_in_a_format_2_export() {
    let (db, a) = app("rd_hl_export").await;
    commands::highlight_passage(&a, 43, 3, 16, 17, "yellow")
        .await
        .unwrap();
    commands::highlight_passage(&a, 19, 23, 1, 1, "green")
        .await
        .unwrap();
    // Romans 14:24 is numbered only in the WEB; its highlight still
    // travels.
    commands::highlight_passage(&a, 45, 14, 24, 24, "blue")
        .await
        .unwrap();
    commands::highlight_passage(&a, 45, 8, 28, 28, "pink")
        .await
        .unwrap();
    commands::bookmark_passage(&a, 43, 3, 16, 16).await.unwrap();
    let before = highlight_rows(&a).await;

    let path = file(&db, "highlights.gospel-getter.json");
    let ExportOutcome::Saved { highlights, .. } =
        export_to(&a, &path, Preferences::default()).await
    else {
        panic!("expected saved")
    };
    assert_eq!(highlights, 5);

    let json: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(json["format_version"], 3);
    let first = &json["highlights"][0];
    assert_eq!(
        (
            &first["book"],
            &first["book_name"],
            &first["chapter"],
            &first["verse"],
            &first["color"]
        ),
        (
            &Value::from(19),
            &Value::from("Psalms"),
            &Value::from(23),
            &Value::from(1),
            &Value::from("green")
        )
    );
    assert!(first["created_at"].is_string() && first["updated_at"].is_string());
    assert!(
        !std::fs::read_to_string(&path).unwrap().contains("Yahweh"),
        "no verse text in the file"
    );

    // Into a fresh install: the same verses, colors and dates.
    let (_db_b, b) = app("rd_hl_export_b").await;
    let p = preview(&b, &path).await;
    assert!(p.has_highlights);
    assert_eq!(
        (
            p.highlights_in_file,
            p.new_highlights,
            p.already_highlighted,
            p.current_highlights
        ),
        (5, 5, 0, 0)
    );
    let result = apply_done(&b, p.token, false, true, false).await.unwrap();
    assert_eq!(
        (
            result.counts.highlights_added,
            result.counts.highlights_already_present,
            result.counts.highlights_removed
        ),
        (5, 0, 0)
    );
    assert_eq!(highlight_rows(&b).await, before);
}

#[tokio::test]
async fn merging_highlights_keeps_the_readers_colors_and_reimporting_changes_nothing() {
    let (db, state) = app("rd_hl_merge").await;
    commands::highlight_passage(&state, 43, 3, 16, 16, "pink")
        .await
        .unwrap();
    let path = file(&db, "hl-merge.gospel-getter.json");
    std::fs::write(
        &path,
        v2_file_with(
            "",
            r#"{"book": 43, "book_name": "John", "chapter": 3, "verse": 16, "color": "yellow"},
               {"book": 43, "chapter": 3, "verse": 17, "color": "yellow", "created_at": "2001-02-03T04:05:06Z"},
               {"book": 43, "chapter": 3, "verse": 17, "color": "green"},
               {"book": 1, "chapter": 1, "verse": 1, "color": "blue"}"#,
        ),
    )
    .unwrap();

    let p = preview(&state, &path).await;
    assert_eq!(
        (
            p.highlights_in_file,
            p.highlight_duplicates_in_file,
            p.new_highlights,
            p.already_highlighted,
            p.current_highlights
        ),
        (3, 1, 2, 1, 1)
    );
    let first = apply_done(&state, p.token, false, true, false)
        .await
        .unwrap();
    assert_eq!(
        (
            first.counts.highlights_added,
            first.counts.highlights_already_present,
            first.counts.highlights_removed
        ),
        (2, 1, 0)
    );
    assert_eq!(
        colors(&state).await,
        vec![
            (1, 1, 1, "blue".to_string()),
            // The reader's own color stays.
            (43, 3, 16, "pink".to_string()),
            // A verse repeated in the file: the first entry counts.
            (43, 3, 17, "yellow".to_string()),
        ]
    );
    // Dates are kept (normalized); a missing updated_at follows created_at.
    let rows = highlight_rows(&state).await;
    assert_eq!(
        (rows[2].4.as_str(), rows[2].5.as_str()),
        ("2001-02-03T04:05:06.000Z", "2001-02-03T04:05:06.000Z")
    );

    let after_first = highlight_rows(&state).await;
    let again = import(&state, &path, false).await;
    assert_eq!(
        (
            again.counts.highlights_added,
            again.counts.highlights_already_present
        ),
        (0, 3)
    );
    assert_eq!(highlight_rows(&state).await, after_first);
}

#[tokio::test]
async fn replace_swaps_highlights_for_format_2_but_format_1_leaves_them_alone() {
    let (db, state) = app("rd_hl_replace").await;
    commands::highlight_passage(&state, 43, 3, 16, 18, "yellow")
        .await
        .unwrap();
    commands::bookmark_passage(&state, 43, 3, 16, 16)
        .await
        .unwrap();
    let original = highlight_rows(&state).await;

    // A format 1 file can't hold highlights: replacing swaps bookmarks only,
    // exactly as it always did.
    let v1 = file(&db, "v1.gospel-getter.json");
    std::fs::write(
        &v1,
        file_with(
            r#"{"book": 1, "chapter": 1, "verse_start": 1, "verse_end": 1}"#,
            "null",
        ),
    )
    .unwrap();
    let p = preview(&state, &v1).await;
    assert!(!p.has_highlights);
    assert_eq!((p.highlights_in_file, p.new_highlights), (0, 0));
    let result = apply_done(&state, p.token, true, true, false)
        .await
        .unwrap();
    assert_eq!(
        (
            result.counts.added,
            result.counts.removed,
            result.counts.highlights_removed
        ),
        (1, 1, 0)
    );
    assert_eq!(highlight_rows(&state).await, original);

    // A format 2 file replaces them.
    let v2 = file(&db, "v2.gospel-getter.json");
    std::fs::write(
        &v2,
        v2_file_with(
            "",
            r#"{"book": 19, "chapter": 23, "verse": 4, "color": "green"}"#,
        ),
    )
    .unwrap();
    let p = preview(&state, &v2).await;
    assert_eq!(
        p.current_highlights, 3,
        "the preview says what replacing removes"
    );
    let result = apply_done(&state, p.token, true, true, false)
        .await
        .unwrap();
    assert_eq!(
        (
            result.counts.highlights_added,
            result.counts.highlights_removed
        ),
        (1, 3)
    );
    assert_eq!(colors(&state).await, vec![(19, 23, 4, "green".to_string())]);
}

#[tokio::test]
async fn invalid_highlights_reject_the_whole_file_and_change_nothing() {
    let (db, state) = app("rd_hl_invalid").await;
    commands::highlight_passage(&state, 43, 3, 16, 16, "pink")
        .await
        .unwrap();
    commands::bookmark_passage(&state, 43, 3, 16, 16)
        .await
        .unwrap();
    let before = (personal(&state).await, highlight_rows(&state).await);
    let ok = r#"{"book": 43, "chapter": 3, "verse": 17, "color": "yellow"}"#;
    let cases = [
        (
            "bad book",
            v2_file_with(
                "",
                &format!(r#"{ok}, {{"book": 99, "chapter": 1, "verse": 1, "color": "blue"}}"#),
            ),
            "Highlight 2: there's no book number 99.",
        ),
        (
            "wrong name",
            v2_file_with(
                "",
                r#"{"book": 43, "book_name": "Mark", "chapter": 3, "verse": 1, "color": "blue"}"#,
            ),
            "book 43 is John, not Mark",
        ),
        (
            "bad chapter",
            v2_file_with(
                "",
                r#"{"book": 43, "chapter": 22, "verse": 1, "color": "blue"}"#,
            ),
            "there's no John 22",
        ),
        (
            "past the end",
            v2_file_with(
                "",
                r#"{"book": 43, "chapter": 3, "verse": 37, "color": "blue"}"#,
            ),
            "there's no John 3:37; John 3 ends at verse 36",
        ),
        (
            "verse zero",
            v2_file_with(
                "",
                r#"{"book": 43, "chapter": 3, "verse": 0, "color": "blue"}"#,
            ),
            "isn't a valid verse",
        ),
        (
            "bad date",
            v2_file_with(
                "",
                r#"{"book": 43, "chapter": 3, "verse": 1, "color": "blue", "updated_at": "soon"}"#,
            ),
            "isn't a valid UTC time",
        ),
        (
            "bad color",
            v2_file_with(
                "",
                r#"{"book": 43, "chapter": 3, "verse": 1, "color": "purple"}"#,
            ),
            "unknown variant `purple`",
        ),
        (
            "unknown field",
            v2_file_with(
                "",
                r#"{"book": 43, "chapter": 3, "verse": 1, "color": "blue", "note": "x"}"#,
            ),
            "unknown field `note`",
        ),
        (
            "format 1 with highlights",
            file_with("", "null").replace("\"bookmarks\"", "\"highlights\": [], \"bookmarks\""),
            "unknown field `highlights`",
        ),
        (
            "newer format",
            v2_file_with("", "").replace("\"format_version\": 2", "\"format_version\": 5"),
            "newer version of Gospel Getter (data format 5). This version reads format 4;",
        ),
    ];
    for (label, contents, expected) in &cases {
        let path = file(
            &db,
            &format!("{}.gospel-getter.json", label.replace(' ', "-")),
        );
        std::fs::write(&path, contents).unwrap();
        let (message, problems) = invalid(&state, &path).await;
        let all = format!("{message} {}", problems.join(" "));
        assert!(all.contains(expected), "{label}: {all}");
        assert_eq!(
            (personal(&state).await, highlight_rows(&state).await),
            before,
            "{label} changed something"
        );
    }
}

#[tokio::test]
async fn a_failed_highlight_import_rolls_back_bookmarks_too() {
    let (db, pool) = fresh_database("rd_hl_rollback").await;
    let state = AppState::load(pool.clone()).await.unwrap();
    commands::bookmark_passage(&state, 43, 3, 16, 16)
        .await
        .unwrap();
    commands::highlight_passage(&state, 43, 3, 16, 16, "pink")
        .await
        .unwrap();
    let before = (personal(&state).await, highlight_rows(&state).await);

    let path = file(&db, "hl-fails.gospel-getter.json");
    std::fs::write(
        &path,
        v2_file_with(
            r#"{"book": 1, "chapter": 1, "verse_start": 1, "verse_end": 1}"#,
            r#"{"book": 1, "chapter": 1, "verse": 1, "color": "blue"},
               {"book": 1, "chapter": 2, "verse": 1, "color": "blue"}"#,
        ),
    )
    .unwrap();
    sqlx::query(
        "CREATE TRIGGER fail_highlight BEFORE INSERT ON highlights \
         WHEN NEW.chapter = 2 BEGIN SELECT RAISE(ABORT, 'simulated failure'); END",
    )
    .execute(pool.write().pool())
    .await
    .unwrap();

    let p = preview(&state, &path).await;
    let error = apply_done(&state, p.token, true, true, false)
        .await
        .unwrap_err();
    assert_eq!(error, "The import failed, so nothing was changed.");
    assert_eq!(
        (personal(&state).await, highlight_rows(&state).await),
        before
    );
}

// ---- Notes (format 3)

/// (book, chapter, verse_start, verse_end, body, created_at, updated_at) of
/// every note, in Bible order.
type NoteRow = (i64, i64, i64, i64, String, String, String);

async fn note_rows(state: &AppState) -> Vec<NoteRow> {
    state
        .store
        .notes()
        .await
        .unwrap()
        .into_iter()
        .map(|n| {
            (
                n.book_id,
                n.chapter,
                n.verse_start,
                n.verse_end,
                n.body,
                n.created_at,
                n.updated_at,
            )
        })
        .collect()
}

/// (book, chapter, verse_start, verse_end, body) of every note.
async fn note_texts(state: &AppState) -> Vec<(i64, i64, i64, i64, String)> {
    note_rows(state)
        .await
        .into_iter()
        .map(|(b, c, s, e, body, ..)| (b, c, s, e, body))
        .collect()
}

fn john_3(verse_start: i64, verse_end: i64) -> Passage {
    Passage {
        book_id: 43,
        chapter: 3,
        verse_start,
        verse_end,
    }
}

/// A minimal valid format 3 file with the given notes.
fn v3_file_with(notes: &str) -> String {
    format!(
        r#"{{"format": "gospel-getter-reader-data", "format_version": 3,
            "exported_at": "2026-10-10T00:00:00.000Z", "app_version": "2.8.0",
            "reading_position": null, "bookmarks": [], "notes": [{notes}]}}"#
    )
}

/// Everything an import may change.
async fn everything(state: &AppState) -> impl PartialEq + std::fmt::Debug {
    (
        personal(state).await,
        highlight_rows(state).await,
        note_rows(state).await,
    )
}

#[tokio::test]
async fn notes_round_trip_in_a_format_3_export() {
    let (db, a) = app("rd_notes_export").await;
    commands::note_add(
        &a,
        john_3(16, 18),
        "Line one.\n\n\tIndented \u{201c}quoted\u{201d} line — with \"marks\" and \\.",
    )
    .await
    .unwrap();
    commands::note_add(&a, john_3(16, 16), "<b>not bold</b> \u{1f54a}")
        .await
        .unwrap();
    commands::note_add(&a, john_3(16, 16), "<b>not bold</b> \u{1f54a}")
        .await
        .unwrap();
    // Luke 17:36 is numbered only in the KJV; its note still travels.
    let kjv_only = Passage {
        book_id: 42,
        chapter: 17,
        verse_start: 36,
        verse_end: 36,
    };
    commands::note_add(&a, kjv_only, "Two in the field.")
        .await
        .unwrap();
    commands::highlight_passage(&a, 43, 3, 16, 16, "yellow")
        .await
        .unwrap();
    let before = note_rows(&a).await;

    let path = file(&db, "notes.gospel-getter.json");
    let ExportOutcome::Saved {
        notes, highlights, ..
    } = export_to(&a, &path, Preferences::default()).await
    else {
        panic!("expected saved")
    };
    assert_eq!((notes, highlights), (4, 1));

    let text = std::fs::read_to_string(&path).unwrap();
    let json: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(json["format_version"], 3);
    let first = &json["notes"][0];
    assert_eq!(
        first,
        &serde_json::json!({
            "book": 42, "book_name": "Luke", "chapter": 17, "verse_start": 36,
            "verse_end": 36, "body": "Two in the field.",
            "created_at": before[0].5, "updated_at": before[0].6,
        })
    );
    assert!(
        !text.contains(bundled("kjv")[42].chapters[2][15].as_str()),
        "no verse text in the file"
    );
    assert!(!text.contains("\"id\""));

    // Into a fresh install: the same passages, text and dates.
    let (_db_b, b) = app("rd_notes_export_b").await;
    let p = preview(&b, &path).await;
    assert!(p.has_notes);
    assert_eq!(
        (
            p.notes_in_file,
            p.note_duplicates_in_file,
            p.new_notes,
            p.notes_already_present,
            p.current_notes
        ),
        // Both notes on 3:16 with the same text come back: each is one of
        // the reader's.
        (4, 0, 4, 0, 0)
    );
    let result = apply_done(&b, p.token, false, true, false).await.unwrap();
    assert_eq!(
        (
            result.counts.notes_added,
            result.counts.notes_already_present,
            result.counts.notes_removed
        ),
        (4, 0, 0)
    );
    assert_eq!(note_rows(&b).await, before);
}

#[tokio::test]
async fn merging_notes_skips_ones_already_here_and_reimporting_changes_nothing() {
    let (db, state) = app("rd_notes_merge").await;
    commands::note_add(&state, john_3(16, 16), "Already mine.")
        .await
        .unwrap();
    let own = note_rows(&state).await.remove(0);
    // Without dates, a note in the file is already here if one here has its
    // passage and text (a note with a date: see
    // `notes_with_the_same_text_on_one_passage_all_restore`).
    let path = file(&db, "notes-merge.gospel-getter.json");
    std::fs::write(
        &path,
        v3_file_with(
            r#"{"book": 43, "book_name": "John", "chapter": 3, "verse_start": 16, "verse_end": 16,
                "body": "  Already mine.\r\n"},
               {"book": 43, "chapter": 3, "verse_start": 16, "verse_end": 16, "body": "Another on 3:16."},
               {"book": 43, "chapter": 3, "verse_start": 16, "verse_end": 18, "body": "Already mine.",
                "created_at": "2001-02-03T04:05:06Z"},
               {"book": 43, "chapter": 3, "verse_start": 16, "verse_end": 18, "body": "Already mine."},
               {"book": 1, "chapter": 1, "verse_start": 1, "verse_end": 1, "body": "In the beginning."}"#,
        ),
    )
    .unwrap();

    let p = preview(&state, &path).await;
    assert_eq!(
        (
            p.notes_in_file,
            p.note_duplicates_in_file,
            p.new_notes,
            p.notes_already_present,
            p.current_notes
        ),
        (4, 1, 3, 1, 1)
    );
    let first = apply_done(&state, p.token, false, true, false)
        .await
        .unwrap();
    assert_eq!(
        (
            first.counts.notes_added,
            first.counts.notes_already_present,
            first.counts.notes_removed
        ),
        (3, 1, 0)
    );
    assert_eq!(
        note_texts(&state).await,
        vec![
            (1, 1, 1, 1, "In the beginning.".to_string()),
            // The reader's own note stays as it was, and isn't doubled.
            (43, 3, 16, 16, "Already mine.".to_string()),
            (43, 3, 16, 16, "Another on 3:16.".to_string()),
            // The same text on another passage is another note.
            (43, 3, 16, 18, "Already mine.".to_string()),
        ]
    );
    // Dates are kept (normalized); a missing updated_at follows created_at.
    let rows = note_rows(&state).await;
    assert_eq!(
        (rows[3].5.as_str(), rows[3].6.as_str()),
        ("2001-02-03T04:05:06.000Z", "2001-02-03T04:05:06.000Z")
    );
    assert_eq!(rows[1], own);

    let after_first = note_rows(&state).await;
    let again = import(&state, &path, false).await;
    assert_eq!(
        (again.counts.notes_added, again.counts.notes_already_present),
        (0, 4)
    );
    assert_eq!(note_rows(&state).await, after_first);
}

/// John 3:16, `body`, written at `created_at` and last changed then.
async fn restore_on_john_3_16(state: &AppState, body: &str, created_at: &str) {
    commands::note_restore(state, john_3(16, 16), body, created_at, created_at)
        .await
        .unwrap();
}

/// Two notes alike but for their dates, and two alike to the
/// millisecond: the export holds all four and every way of importing it
/// keeps them (GG-20261026-1).
#[tokio::test]
async fn notes_with_the_same_text_on_one_passage_all_restore() {
    let (db, a) = app("rd_notes_same_text").await;
    restore_on_john_3_16(&a, "Remember this promise.", "2026-10-01T09:00:00.000Z").await;
    restore_on_john_3_16(&a, "Remember this promise.", "2026-10-02T09:00:00.000Z").await;
    restore_on_john_3_16(&a, "Same instant.", "2026-10-03T09:00:00.000Z").await;
    restore_on_john_3_16(&a, "Same instant.", "2026-10-03T09:00:00.000Z").await;
    let before = note_rows(&a).await;
    assert_eq!(before.len(), 4);
    let path = file(&db, "same-text.gospel-getter.json");
    let ExportOutcome::Saved { notes, .. } = export_to(&a, &path, Preferences::default()).await
    else {
        panic!("expected saved")
    };
    assert_eq!(notes, 4);

    // Into a fresh install: all four, with their dates.
    let (_db_b, b) = app("rd_notes_same_text_b").await;
    let p = preview(&b, &path).await;
    assert_eq!(
        (
            p.notes_in_file,
            p.note_duplicates_in_file,
            p.new_notes,
            p.notes_already_present,
            p.current_notes
        ),
        (4, 0, 4, 0, 0)
    );
    let result = apply_done(&b, p.token, false, true, false).await.unwrap();
    assert_eq!(
        (
            result.counts.notes_added,
            result.counts.notes_already_present
        ),
        (4, 0)
    );
    assert_eq!(note_rows(&b).await, before);

    // Replacing the same four with the export: all four again.
    let p = preview(&a, &path).await;
    assert_eq!(
        (
            p.notes_in_file,
            p.note_duplicates_in_file,
            p.new_notes,
            p.notes_already_present,
            p.current_notes
        ),
        (4, 0, 0, 4, 4)
    );
    let result = apply_done(&a, p.token, true, true, false).await.unwrap();
    assert_eq!(
        (result.counts.notes_added, result.counts.notes_removed),
        (4, 4)
    );
    assert_eq!(note_rows(&a).await, before);

    // Replacing other notes with it, likewise.
    let (_db_c, c) = app("rd_notes_same_text_c").await;
    restore_on_john_3_16(&c, "Remember this promise.", "2026-10-01T09:00:00.000Z").await;
    commands::note_add(&c, john_3(17, 17), "Not in the file.")
        .await
        .unwrap();
    let result = import(&c, &path, true).await;
    assert_eq!(
        (result.counts.notes_added, result.counts.notes_removed),
        (4, 2)
    );
    assert_eq!(note_rows(&c).await, before);
}

/// Merging counts copies: of each note (passage, text and date), it adds
/// the copies the file has beyond those here, so merging the same file
/// again adds nothing.
#[tokio::test]
async fn merging_adds_the_copies_not_here_yet_and_merging_again_adds_nothing() {
    let (db, a) = app("rd_notes_copies").await;
    restore_on_john_3_16(&a, "Remember this promise.", "2026-10-01T09:00:00.000Z").await;
    restore_on_john_3_16(&a, "Remember this promise.", "2026-10-02T09:00:00.000Z").await;
    restore_on_john_3_16(&a, "Same instant.", "2026-10-03T09:00:00.000Z").await;
    restore_on_john_3_16(&a, "Same instant.", "2026-10-03T09:00:00.000Z").await;
    let path = file(&db, "copies.gospel-getter.json");
    export_to(&a, &path, Preferences::default()).await;

    // Here: one of the two alike to the millisecond; the October 1 note;
    // the same text as the October 2 note, but written on another day; and
    // a note of its own.
    let (_db_b, b) = app("rd_notes_copies_b").await;
    restore_on_john_3_16(&b, "Same instant.", "2026-10-03T09:00:00.000Z").await;
    restore_on_john_3_16(&b, "Remember this promise.", "2026-10-01T09:00:00.000Z").await;
    restore_on_john_3_16(&b, "Remember this promise.", "2026-09-30T09:00:00.000Z").await;
    commands::note_add(&b, john_3(17, 17), "Only here.")
        .await
        .unwrap();
    let p = preview(&b, &path).await;
    assert_eq!(
        (
            p.notes_in_file,
            p.note_duplicates_in_file,
            p.new_notes,
            p.notes_already_present,
            p.current_notes
        ),
        // October 2 and the second "Same instant." are new.
        (4, 0, 2, 2, 4)
    );
    let first = apply_done(&b, p.token, false, true, false).await.unwrap();
    assert_eq!(
        (first.counts.notes_added, first.counts.notes_already_present),
        (2, 2)
    );
    let dated: Vec<(String, String)> = note_rows(&b)
        .await
        .into_iter()
        .map(|(.., body, created_at, _)| (body, created_at))
        .collect();
    assert_eq!(
        dated,
        [
            ("Remember this promise.", "2026-09-30T09:00:00.000Z"),
            ("Remember this promise.", "2026-10-01T09:00:00.000Z"),
            ("Remember this promise.", "2026-10-02T09:00:00.000Z"),
            ("Same instant.", "2026-10-03T09:00:00.000Z"),
            ("Same instant.", "2026-10-03T09:00:00.000Z"),
            ("Only here.", dated[5].1.as_str()),
        ]
        .map(|(body, at)| (body.to_string(), at.to_string()))
    );

    let after_first = note_rows(&b).await;
    let p = preview(&b, &path).await;
    assert_eq!(
        (p.new_notes, p.notes_already_present, p.current_notes),
        (0, 4, 6)
    );
    let again = apply_done(&b, p.token, false, true, false).await.unwrap();
    assert_eq!(
        (again.counts.notes_added, again.counts.notes_already_present),
        (0, 4)
    );
    assert_eq!(note_rows(&b).await, after_first);
}

/// A file whose notes have no dates (written by hand, say) imports as it
/// always did: a note is its passage and text.
#[tokio::test]
async fn notes_without_dates_match_by_passage_and_text_as_before() {
    let (db, state) = app("rd_notes_undated").await;
    restore_on_john_3_16(&state, "Here already.", "2026-10-01T09:00:00.000Z").await;
    let path = file(&db, "undated.gospel-getter.json");
    std::fs::write(
        &path,
        v3_file_with(
            r#"{"book": 43, "chapter": 3, "verse_start": 16, "verse_end": 16, "body": "Here already."},
               {"book": 43, "chapter": 3, "verse_start": 17, "verse_end": 17, "body": "Twice."},
               {"book": 43, "chapter": 3, "verse_start": 17, "verse_end": 17, "body": "Twice."},
               {"book": 43, "chapter": 3, "verse_start": 18, "verse_end": 18, "body": "Undated."},
               {"book": 43, "chapter": 3, "verse_start": 18, "verse_end": 18, "body": "Undated.",
                "created_at": "2026-10-05T09:00:00Z"}"#,
        ),
    )
    .unwrap();
    let p = preview(&state, &path).await;
    assert_eq!(
        (
            p.notes_in_file,
            p.note_duplicates_in_file,
            p.new_notes,
            p.notes_already_present,
            p.current_notes
        ),
        // The second "Twice." repeats the first, and the undated
        // "Undated." the dated one; "Here already." is.
        (3, 2, 2, 1, 1)
    );
    let first = apply_done(&state, p.token, false, true, false)
        .await
        .unwrap();
    assert_eq!(
        (first.counts.notes_added, first.counts.notes_already_present),
        (2, 1)
    );
    let rows = note_rows(&state).await;
    assert_eq!(
        rows.iter()
            .map(|(_, _, s, _, body, ..)| (*s, body.as_str()))
            .collect::<Vec<_>>(),
        [(16, "Here already."), (17, "Twice."), (18, "Undated.")]
    );
    assert_eq!(rows[2].5, "2026-10-05T09:00:00.000Z");

    let again = import(&state, &path, false).await;
    assert_eq!(
        (again.counts.notes_added, again.counts.notes_already_present),
        (0, 3)
    );
    assert_eq!(note_rows(&state).await, rows);
}

#[tokio::test]
async fn replace_swaps_notes_for_format_3_but_formats_1_and_2_leave_them_alone() {
    let (db, state) = app("rd_notes_replace").await;
    commands::note_add(&state, john_3(16, 16), "Mine.")
        .await
        .unwrap();
    commands::note_add(&state, john_3(17, 18), "Also mine.")
        .await
        .unwrap();
    commands::bookmark_passage(&state, 43, 3, 16, 16)
        .await
        .unwrap();
    commands::highlight_passage(&state, 43, 3, 16, 16, "pink")
        .await
        .unwrap();
    let original = note_rows(&state).await;

    // Formats 1 and 2 can't hold notes: replacing swaps what they can hold,
    // exactly as it always did, and leaves the notes alone.
    let v1 = file(&db, "v1.gospel-getter.json");
    std::fs::write(
        &v1,
        file_with(
            r#"{"book": 1, "chapter": 1, "verse_start": 1, "verse_end": 1}"#,
            "null",
        ),
    )
    .unwrap();
    let v2 = file(&db, "v2.gospel-getter.json");
    std::fs::write(
        &v2,
        v2_file_with(
            r#"{"book": 1, "chapter": 1, "verse_start": 2, "verse_end": 2}"#,
            r#"{"book": 19, "chapter": 23, "verse": 4, "color": "green"}"#,
        ),
    )
    .unwrap();
    for (path, highlights_removed) in [(&v1, 0), (&v2, 1)] {
        let p = preview(&state, path).await;
        assert!(!p.has_notes);
        assert_eq!((p.notes_in_file, p.new_notes, p.current_notes), (0, 0, 2));
        let result = apply_done(&state, p.token, true, true, false)
            .await
            .unwrap();
        assert_eq!(
            (
                result.counts.added,
                result.counts.removed,
                result.counts.highlights_removed,
                result.counts.notes_added,
                result.counts.notes_removed
            ),
            (1, 1, highlights_removed, 0, 0),
            "{}",
            path.display()
        );
        assert_eq!(note_rows(&state).await, original, "{}", path.display());
    }
    // Merging one leaves them alone too.
    import(&state, &v2, false).await;
    assert_eq!(note_rows(&state).await, original);

    // A format 3 file replaces them all.
    let v3 = file(&db, "v3.gospel-getter.json");
    std::fs::write(
        &v3,
        v3_file_with(
            r#"{"book": 19, "chapter": 23, "verse_start": 1, "verse_end": 6, "body": "The file's."}"#,
        ),
    )
    .unwrap();
    let p = preview(&state, &v3).await;
    assert_eq!(
        p.current_notes, 2,
        "the preview says what replacing removes"
    );
    let result = apply_done(&state, p.token, true, true, false)
        .await
        .unwrap();
    assert_eq!(
        (result.counts.notes_added, result.counts.notes_removed),
        (1, 2)
    );
    assert_eq!(
        note_texts(&state).await,
        vec![(19, 23, 1, 6, "The file's.".to_string())]
    );

    // And a format 3 file with no notes replaces them with none.
    let empty = file(&db, "v3-empty.gospel-getter.json");
    std::fs::write(&empty, v3_file_with("")).unwrap();
    let result = import(&state, &empty, true).await;
    assert_eq!(result.counts.notes_removed, 1);
    assert_eq!(note_rows(&state).await, vec![]);
}

#[tokio::test]
async fn invalid_notes_reject_the_whole_file_and_change_nothing() {
    let (db, state) = app("rd_notes_invalid").await;
    commands::note_add(&state, john_3(16, 16), "Mine.")
        .await
        .unwrap();
    commands::bookmark_passage(&state, 43, 3, 16, 16)
        .await
        .unwrap();
    let before = everything(&state).await;
    let ok = r#"{"book": 43, "chapter": 3, "verse_start": 17, "verse_end": 17, "body": "fine"}"#;
    let note = |fields: &str| {
        v3_file_with(&format!(
            r#"{ok}, {{"book": 43, "chapter": 3, "verse_start": 1, "verse_end": 1, {fields}}}"#
        ))
    };
    let too_long = "x".repeat(crate::db::notes::MAX_NOTE_CHARS + 1);
    let cases = [
        (
            "bad book",
            v3_file_with(&format!(
                r#"{ok}, {{"book": 99, "chapter": 1, "verse_start": 1, "verse_end": 1, "body": "x"}}"#
            )),
            "Note 2: there's no book number 99.".to_string(),
        ),
        (
            "wrong name",
            v3_file_with(
                r#"{"book": 43, "book_name": "Mark", "chapter": 3, "verse_start": 1, "verse_end": 1, "body": "x"}"#,
            ),
            "Note 1: book 43 is John, not Mark.".to_string(),
        ),
        (
            "bad chapter",
            v3_file_with(
                r#"{"book": 43, "chapter": 22, "verse_start": 1, "verse_end": 1, "body": "x"}"#,
            ),
            "Note 1: there's no John 22 (John has 21 chapters).".to_string(),
        ),
        (
            "past the end",
            v3_file_with(
                r#"{"book": 43, "chapter": 3, "verse_start": 36, "verse_end": 37, "body": "x"}"#,
            ),
            "Note 1: there's no John 3:36\u{2013}37; John 3 ends at verse 36.".to_string(),
        ),
        (
            "backwards",
            v3_file_with(
                r#"{"book": 43, "chapter": 3, "verse_start": 5, "verse_end": 4, "body": "x"}"#,
            ),
            "Note 1: John 3:5\u{2013}4 isn't a valid verse range.".to_string(),
        ),
        (
            "empty",
            note(r#""body": " \n ""#),
            "Note 2 (John 3:1): A note can't be empty.".to_string(),
        ),
        (
            "too long",
            note(&format!(r#""body": "{too_long}""#)),
            "Note 2 (John 3:1): A note can hold up to 10,000 characters; this one has 10,001."
                .to_string(),
        ),
        (
            "control character",
            note(r#""body": "bell\u0007""#),
            "Note 2 (John 3:1): A note can only hold plain text".to_string(),
        ),
        (
            "bad date",
            note(r#""body": "x", "created_at": "tomorrow""#),
            "Note 2 (John 3:1): its date isn't a valid UTC time".to_string(),
        ),
        (
            "missing body",
            v3_file_with(r#"{"book": 43, "chapter": 3, "verse_start": 1, "verse_end": 1}"#),
            "missing field `body`".to_string(),
        ),
        (
            "unknown field",
            note(r#""body": "x", "color": "blue""#),
            "unknown field `color`".to_string(),
        ),
        (
            "format 2 with notes",
            v2_file_with("", "").replace("\"bookmarks\"", "\"notes\": [], \"bookmarks\""),
            "unknown field `notes` (data format 2 has no notes)".to_string(),
        ),
        (
            "newer format",
            v3_file_with("").replace("\"format_version\": 3", "\"format_version\": 5"),
            "This file was made by a newer version of Gospel Getter (data format 5). This \
             version reads format 4; update Gospel Getter to import it."
                .to_string(),
        ),
    ];
    for (label, contents, expected) in &cases {
        let path = file(
            &db,
            &format!("{}.gospel-getter.json", label.replace(' ', "-")),
        );
        std::fs::write(&path, contents).unwrap();
        let (message, problems) = invalid(&state, &path).await;
        let all = format!("{message} {}", problems.join(" "));
        assert!(all.contains(expected.as_str()), "{label}: {all}");
        assert_eq!(
            everything(&state).await,
            before,
            "{label} changed something"
        );
    }
}

#[tokio::test]
async fn a_failed_note_import_rolls_back_everything() {
    let (db, pool) = fresh_database("rd_notes_rollback").await;
    let state = AppState::load(pool.clone()).await.unwrap();
    commands::bookmark_passage(&state, 43, 3, 16, 16)
        .await
        .unwrap();
    commands::highlight_passage(&state, 43, 3, 16, 16, "pink")
        .await
        .unwrap();
    commands::note_add(&state, john_3(16, 16), "Mine.")
        .await
        .unwrap();
    let before = everything(&state).await;

    let path = file(&db, "notes-fail.gospel-getter.json");
    std::fs::write(
        &path,
        r#"{"format": "gospel-getter-reader-data", "format_version": 3,
            "exported_at": "2026-10-10T00:00:00.000Z", "app_version": "2.8.0",
            "reading_position": {"translation": "web", "book": 19, "chapter": 23},
            "bookmarks": [{"book": 1, "chapter": 1, "verse_start": 1, "verse_end": 1}],
            "highlights": [{"book": 1, "chapter": 1, "verse": 1, "color": "blue"}],
            "notes": [{"book": 1, "chapter": 1, "verse_start": 1, "verse_end": 1, "body": "ok"},
                      {"book": 1, "chapter": 2, "verse_start": 1, "verse_end": 1, "body": "fails"}]}"#,
    )
    .unwrap();
    sqlx::query(
        "CREATE TRIGGER fail_note BEFORE INSERT ON notes \
         WHEN NEW.chapter = 2 BEGIN SELECT RAISE(ABORT, 'simulated failure'); END",
    )
    .execute(pool.write().pool())
    .await
    .unwrap();

    let p = preview(&state, &path).await;
    let error = apply_done(&state, p.token, true, true, false)
        .await
        .unwrap_err();
    assert_eq!(error, "The import failed, so nothing was changed.");
    assert_eq!(everything(&state).await, before);
}

// ---- The limits on notes

use crate::db::notes::{MAX_NOTE_CHARS, MAX_NOTES, MAX_TOTAL_NOTE_CHARS};

/// A database (and app) with `count` notes of `chars` characters each.
async fn app_with_notes(label: &str, count: usize, chars: usize) -> (TempDb, AppState) {
    let (db, pool) = fresh_database(label).await;
    fill_notes(pool.write(), count, chars).await;
    let state = AppState::load(pool).await.expect("load state");
    (db, state)
}

#[tokio::test]
async fn an_import_that_would_pass_a_note_limit_changes_nothing() {
    // One note short of the count limit; the file has two new ones.
    let (db, state) = app_with_notes("rd_notes_count_limit", MAX_NOTES - 1, 10).await;
    commands::bookmark_passage(&state, 43, 3, 16, 16)
        .await
        .unwrap();
    let before = everything(&state).await;
    let path = file(&db, "two-more.gospel-getter.json");
    std::fs::write(
        &path,
        v3_file_with(
            r#"{"book": 43, "chapter": 3, "verse_start": 1, "verse_end": 1, "body": "One."},
               {"book": 43, "chapter": 3, "verse_start": 2, "verse_end": 2, "body": "Two."}"#,
        )
        .replace(
            "\"bookmarks\": []",
            r#""bookmarks": [{"book": 1, "chapter": 1, "verse_start": 1, "verse_end": 1}]"#,
        ),
    )
    .unwrap();
    let p = preview(&state, &path).await;
    let error = apply_done(&state, p.token, false, true, false)
        .await
        .unwrap_err();
    assert_eq!(
        error,
        "Importing this file would give you more than 10,000 notes, the most Gospel Getter \
         keeps, so nothing was changed."
    );
    assert_eq!(everything(&state).await, before, "not even the bookmark");
    // Replacing leaves just the file's two, which is fine.
    let result = import(&state, &path, true).await;
    assert_eq!(
        (result.counts.notes_added, result.counts.notes_removed),
        (2, MAX_NOTES - 1)
    );

    // At the total size limit, less a little; the file has more than that.
    let (db, state) = app_with_notes(
        "rd_notes_text_limit",
        MAX_TOTAL_NOTE_CHARS / MAX_NOTE_CHARS,
        MAX_NOTE_CHARS,
    )
    .await;
    let first = state.store.notes().await.unwrap()[0].clone();
    commands::note_update(&state, first.id, &first.created_at, "Short now.")
        .await
        .unwrap();
    let before = everything(&state).await;
    let path = file(&db, "too-much.gospel-getter.json");
    let long = "w".repeat(MAX_NOTE_CHARS);
    std::fs::write(
        &path,
        v3_file_with(&format!(
            r#"{{"book": 43, "chapter": 3, "verse_start": 1, "verse_end": 1, "body": "{long}"}},
               {{"book": 43, "chapter": 3, "verse_start": 2, "verse_end": 2, "body": "w"}}"#
        )),
    )
    .unwrap();
    let p = preview(&state, &path).await;
    let error = apply_done(&state, p.token, false, true, false)
        .await
        .unwrap_err();
    assert_eq!(
        error,
        "Importing this file would take your notes past their total size limit (25,000,000 \
         characters), so nothing was changed."
    );
    assert_eq!(everything(&state).await, before);
    // Notes already here count once: a file holding only the reader's own
    // notes merges at the limit without complaint.
    let own = file(&db, "own.gospel-getter.json");
    export_to(&state, &own, Preferences::default()).await;
    let result = import(&state, &own, false).await;
    assert_eq!(
        (
            result.counts.notes_added,
            result.counts.notes_already_present
        ),
        (0, MAX_TOTAL_NOTE_CHARS / MAX_NOTE_CHARS)
    );
}

#[tokio::test]
async fn a_file_whose_notes_hold_too_much_text_is_refused() {
    let (db, state) = app("rd_notes_file_total").await;
    let count = MAX_TOTAL_NOTE_CHARS / MAX_NOTE_CHARS + 1;
    let notes: Vec<String> = (0..count)
        .map(|i| {
            format!(
                r#"{{"book": 43, "chapter": 3, "verse_start": 1, "verse_end": 1, "body": "{i:06}{}"}}"#,
                "v".repeat(MAX_NOTE_CHARS - 6)
            )
        })
        .collect();
    let path = file(&db, "file-total.gospel-getter.json");
    std::fs::write(&path, v3_file_with(&notes.join(","))).unwrap();
    let (_, problems) = invalid(&state, &path).await;
    assert_eq!(
        problems,
        ["Its notes hold 25010000 characters in all; the most one file can hold is 25000000."]
    );
    assert_eq!(note_rows(&state).await, vec![]);
}

/// The point of the limits: whatever the reader can keep, their export
/// holds and imports again.
#[tokio::test]
async fn an_export_at_both_note_limits_imports_again() {
    let (db, a) = app_with_notes(
        "rd_notes_limits_export",
        MAX_NOTES,
        MAX_TOTAL_NOTE_CHARS / MAX_NOTES,
    )
    .await;
    // At both limits: no room for one more note.
    assert!(
        commands::note_add(&a, john_3(16, 16), "x").await.is_err(),
        "the database is at its limits"
    );
    let before = note_rows(&a).await;
    assert_eq!(before.len(), MAX_NOTES);
    assert_eq!(
        before.iter().map(|n| n.4.chars().count()).sum::<usize>(),
        MAX_TOTAL_NOTE_CHARS
    );
    let path = file(&db, "at-limits.gospel-getter.json");
    let ExportOutcome::Saved { notes, .. } = export_to(&a, &path, Preferences::default()).await
    else {
        panic!("expected saved")
    };
    assert_eq!(notes, MAX_NOTES);
    assert!(std::fs::metadata(&path).unwrap().len() <= crate::reader_data::MAX_FILE_BYTES);

    let (_db_b, b) = app("rd_notes_limits_import").await;
    let p = preview(&b, &path).await;
    assert_eq!((p.notes_in_file, p.new_notes), (MAX_NOTES, MAX_NOTES));
    let result = apply_done(&b, p.token, true, true, false).await.unwrap();
    assert_eq!(result.counts.notes_added, MAX_NOTES);
    assert_eq!(note_rows(&b).await, before);
}

/// A string from the file (a book name, a translation code, a value the
/// layout check quotes) is cut to 80 characters with "…" wherever a
/// problem message shows it, so a huge one doesn't make a huge message.
#[tokio::test]
async fn strings_from_the_file_are_cut_short_in_problem_messages() {
    let (db, state) = app("rd_long_strings").await;
    let long = "x".repeat(10_000);
    let cut = format!("{}…", "x".repeat(MAX_SHOWN_FILE_CHARS - 1));
    let passage = r#""book": 43, "chapter": 3, "verse_start": 1, "verse_end": 1"#;
    let cases: Vec<(&str, String, String)> = vec![
        (
            "bookmark book name",
            file_with(&format!(r#"{{{passage}, "book_name": "{long}"}}"#), "null"),
            format!("Bookmark 1: book 43 is John, not {cut}."),
        ),
        (
            "highlight book name",
            v2_file_with(
                "",
                &format!(
                    r#"{{"book": 43, "book_name": "{long}", "chapter": 3, "verse": 1, "color": "blue"}}"#
                ),
            ),
            format!("Highlight 1: book 43 is John, not {cut}."),
        ),
        (
            "note book name",
            v3_file_with(&format!(
                r#"{{{passage}, "book_name": "{long}", "body": "A note."}}"#
            )),
            format!("Note 1: book 43 is John, not {cut}."),
        ),
        (
            "position translation",
            file_with(
                "",
                &format!(r#"{{"translation": "{long}", "book": 43, "chapter": 3}}"#),
            ),
            format!(
                "Reading position: this install has no \u{201c}{cut}\u{201d} translation \
                 (it has kjv, bsb, web)."
            ),
        ),
        (
            "position book name",
            file_with(
                "",
                &format!(
                    r#"{{"translation": "kjv", "book": 43, "book_name": "{long}", "chapter": 3}}"#
                ),
            ),
            format!("Reading position: book 43 is John, not {cut}."),
        ),
        (
            "highlight colour",
            v2_file_with(
                "",
                &format!(r#"{{"book": 43, "chapter": 3, "verse": 1, "color": "{long}"}}"#),
            ),
            format!("unknown variant `{cut}`, expected one of"),
        ),
        (
            "unknown field",
            file_with(&format!(r#"{{{passage}, "{long}": 1}}"#), "null"),
            format!("unknown field `{cut}`, expected one of"),
        ),
        (
            "a string for a number, quotes and all",
            file_with(
                &format!(
                    r#"{{"book": 43, "chapter": "\"{long}", "verse_start": 1, "verse_end": 1}}"#
                ),
                "null",
            ),
            format!("invalid type: string \"\\\"{}…\", expected", "x".repeat(77)),
        ),
    ];
    for (label, contents, expected) in &cases {
        let path = file(
            &db,
            &format!("{}.gospel-getter.json", label.replace(' ', "-")),
        );
        std::fs::write(&path, contents).unwrap();
        let (message, problems) = invalid(&state, &path).await;
        let all = format!("{message} {}", problems.join(" "));
        assert!(all.contains(expected.as_str()), "{label}: {all}");
        assert!(
            !all.contains(&"x".repeat(MAX_SHOWN_FILE_CHARS)),
            "{label}: {all}"
        );
        assert!(
            all.chars().count() < 600,
            "{label}: {} characters",
            all.len()
        );
    }
}

/// Every export imports again, however many bookmarks it holds: adding and
/// merging bookmarks have no limit, so importing them has none either (the
/// file's size is its only limit; see `reader_data::MAX_FILE_BYTES`). Two
/// imports, the first of 10,000 bookmarks, the second of one more, merge
/// into 10,001; their export restores every one into a fresh install.
#[tokio::test]
async fn an_export_of_more_than_10000_bookmarks_imports_again() {
    // The first 10,001 verses of the Bible, a bookmark each.
    let records: Vec<String> = bundled("kjv")
        .iter()
        .zip(1..)
        .flat_map(|(book, b)| {
            book.chapters
                .iter()
                .zip(1..)
                .flat_map(move |(verses, c)| (1..=verses.len()).map(move |v| (b, c, v)))
        })
        .take(10_001)
        .map(|(book, chapter, verse)| {
            format!(
                r#"{{"book": {book}, "chapter": {chapter}, "verse_start": {verse}, "verse_end": {verse}}}"#
            )
        })
        .collect();
    let (db, a) = app("rd_many_bookmarks").await;
    let first = file(&db, "first.gospel-getter.json");
    std::fs::write(&first, file_with(&records[..10_000].join(","), "null")).unwrap();
    let second = file(&db, "second.gospel-getter.json");
    std::fs::write(&second, file_with(&records[10_000..].join(","), "null")).unwrap();
    assert_eq!(import(&a, &first, false).await.counts.added, 10_000);
    assert_eq!(import(&a, &second, false).await.counts.added, 1);
    let before = personal(&a).await;
    assert_eq!(before.0.len(), 10_001);

    let backup = file(&db, "backup.gospel-getter.json");
    let ExportOutcome::Saved { bookmarks, .. } =
        export_to(&a, &backup, Preferences::default()).await
    else {
        panic!("expected saved")
    };
    assert_eq!(bookmarks, 10_001);

    let (db_b, b) = app("rd_many_bookmarks_into").await;
    let p = preview(&b, &backup).await;
    assert_eq!(
        (p.bookmarks_in_file, p.new_bookmarks, p.duplicates_in_file),
        (10_001, 10_001, 0)
    );
    let result = apply_done(&b, p.token, false, true, false).await.unwrap();
    assert_eq!(
        (result.counts.added, result.counts.already_present),
        (10_001, 0)
    );
    assert_eq!(personal(&b).await, before, "every bookmark, with its date");

    // Past 10,000, adding stays idempotent and merging counts truly: the
    // same file again adds nothing; bookmarking a passage that's already
    // bookmarked returns that bookmark; a new one is one more.
    let again = import(&b, &backup, false).await;
    assert_eq!(
        (again.counts.added, again.counts.already_present),
        (0, 10_001)
    );
    let genesis_1_1 = b.store.all_bookmarks().await.unwrap()[0].clone();
    assert_eq!(
        (
            genesis_1_1.book_id,
            genesis_1_1.chapter,
            genesis_1_1.verse_start
        ),
        (1, 1, 1)
    );
    assert_eq!(
        commands::bookmark_passage(&b, 1, 1, 1, 1).await,
        Ok(genesis_1_1.id)
    );
    assert_eq!(personal(&b).await, before);
    commands::bookmark_passage(&b, 43, 3, 16, 18).await.unwrap();
    let mixed = file(&db_b, "mixed.gospel-getter.json");
    std::fs::write(
        &mixed,
        file_with(
            r#"{"book": 1, "chapter": 1, "verse_start": 1, "verse_end": 1},
               {"book": 1, "chapter": 1, "verse_start": 1, "verse_end": 1},
               {"book": 43, "chapter": 3, "verse_start": 16, "verse_end": 18},
               {"book": 66, "chapter": 22, "verse_start": 21, "verse_end": 21}"#,
            "null",
        ),
    )
    .unwrap();
    let p = preview(&b, &mixed).await;
    assert_eq!(
        (
            p.bookmarks_in_file,
            p.duplicates_in_file,
            p.new_bookmarks,
            p.already_present,
            p.current_bookmarks
        ),
        (3, 1, 1, 2, 10_002)
    );
    let result = import(&b, &mixed, false).await;
    assert_eq!((result.counts.added, result.counts.already_present), (1, 2));
    assert_eq!(personal(&b).await.0.len(), 10_003);

    // A file too large to be an export is still refused, as it always was.
    let big = file(&db_b, "big.gospel-getter.json");
    std::fs::write(
        &big,
        vec![b' '; crate::reader_data::MAX_FILE_BYTES as usize + 1],
    )
    .unwrap();
    assert_eq!(
        invalid(&b, &big).await,
        (
            "The file is too large to be a Gospel Getter export (131072 KB; the limit is \
             131072 KB)."
                .to_string(),
            vec![]
        )
    );
}

// ---- AI-flagged findings (format 4).

/// Every finding, as stored but for its id, in Bible order.
async fn finding_rows(state: &AppState) -> Vec<(i64, i64, i64, i64, String, String, String)> {
    state
        .store
        .findings()
        .await
        .unwrap()
        .into_iter()
        .map(|f| {
            (
                f.book_id,
                f.chapter,
                f.verse_start,
                f.verse_end,
                f.agent,
                f.request,
                f.created_at,
            )
        })
        .collect()
}

async fn add_finding(state: &AppState, chapter: i64, verse: i64, request: &str) {
    state
        .store
        .add_findings(&[crate::db::NewFinding {
            passage: Passage {
                book_id: 43,
                chapter,
                verse_start: verse,
                verse_end: verse,
            },
            agent: "Claude".to_string(),
            request: request.to_string(),
            created_at: None,
        }])
        .await
        .unwrap();
}

/// A backup is format 3, as 2.25.x writes it, until it has findings or the
/// switch is on: only then format 4, which 2.25.x refuses with its plain
/// "made by a newer version" message rather than misreading it.
#[tokio::test]
async fn a_backup_is_format_4_only_with_findings_or_the_switch_on() {
    let (db, state) = app("rd_findings_format").await;
    commands::note_add(&state, john_3(16, 16), "Mine.")
        .await
        .unwrap();
    let json = |data: &reader_data::ReaderData| -> Value {
        serde_json::from_str(&reader_data::to_file_contents(data).unwrap()).unwrap()
    };
    let plain = json(&build_reader_data(&state, matrix_prefs()).await.unwrap());
    assert_eq!(plain["format_version"], 3);
    assert!(plain.get("findings").is_none() && plain.get("ai_findings_enabled").is_none());

    commands::set_findings_switch(&state, true).await.unwrap();
    let switched = json(&build_reader_data(&state, matrix_prefs()).await.unwrap());
    assert_eq!(switched["format_version"], 4);
    assert_eq!(switched["ai_findings_enabled"], true);
    assert!(switched.get("findings").is_none());

    // Turned off again, with no findings: format 3 again, which can't hold
    // the switch, so 2.8.0 to 2.25.x still restore it.
    commands::set_findings_switch(&state, false).await.unwrap();
    let off = json(&build_reader_data(&state, matrix_prefs()).await.unwrap());
    assert_eq!(off["format_version"], 3);
    assert!(off.get("findings").is_none() && off.get("ai_findings_enabled").is_none());

    add_finding(&state, 11, 35, "grief").await;
    let found = json(&build_reader_data(&state, matrix_prefs()).await.unwrap());
    assert_eq!(found["format_version"], 4);
    assert_eq!(found["ai_findings_enabled"], false, "off: written too");
    let record = &found["findings"][0];
    assert_eq!(
        record.as_object().unwrap().keys().collect::<Vec<_>>(),
        [
            "agent",
            "book",
            "book_name",
            "chapter",
            "created_at",
            "request",
            "verse_end",
            "verse_start"
        ],
        "a marker: no text"
    );
    assert_eq!(
        (&record["agent"], &record["request"]),
        (&"Claude".into(), &"grief".into())
    );
    // The notes, bookmarks and highlights are as format 3 has them.
    assert_eq!(found["notes"], plain["notes"]);

    commands::set_findings_switch(&state, true).await.unwrap();
    let both = json(&build_reader_data(&state, matrix_prefs()).await.unwrap());
    assert_eq!(both["format_version"], 4);
    assert_eq!(both["ai_findings_enabled"], true);
    assert_eq!(both["findings"], found["findings"]);

    // The finding kept as the reader's note, and the switch off: no
    // findings left, so format 3 again.
    commands::set_findings_switch(&state, false).await.unwrap();
    let finding = state.store.findings().await.unwrap().remove(0);
    commands::finding_keep(&state, finding.id, &finding.created_at, "Kept.")
        .await
        .unwrap();
    let kept = json(&build_reader_data(&state, matrix_prefs()).await.unwrap());
    assert_eq!(kept["format_version"], 3);
    assert!(kept.get("findings").is_none() && kept.get("ai_findings_enabled").is_none());
    assert_eq!(kept["notes"].as_array().map(Vec::len), Some(2));
    drop(db);
}

#[tokio::test]
async fn findings_and_the_switch_round_trip_and_older_files_leave_them_alone() {
    let (db, a) = app("rd_findings_a").await;
    add_finding(&a, 11, 35, "grief").await;
    add_finding(&a, 11, 33, "grief").await;
    add_finding(&a, 11, 35, "tears").await;
    commands::set_findings_switch(&a, true).await.unwrap();
    let path = file(&db, "findings.gospel-getter.json");
    export_to(&a, &path, Preferences::default()).await;

    let (_db_b, b) = app("rd_findings_b").await;
    let p = preview(&b, &path).await;
    assert!(p.has_findings);
    assert_eq!(
        (
            p.findings_in_file,
            p.new_findings,
            p.findings_already_present,
            p.current_findings
        ),
        (3, 3, 0, 0)
    );
    assert_eq!(
        (p.ai_findings_enabled, p.current_ai_findings_enabled),
        (Some(true), false)
    );
    // The reader asks for the file's switch too.
    let done = apply_done(&b, p.token, false, true, true).await.unwrap();
    assert_eq!(
        (
            done.counts.findings_added,
            done.counts.findings_already_present
        ),
        (3, 0)
    );
    assert_eq!(done.findings_permission, Some(true));
    assert_eq!(finding_rows(&b).await, finding_rows(&a).await, "dates kept");
    assert!(commands::findings_switch(&b).await.unwrap());
    let p = preview(&b, &path).await;
    assert_eq!((p.new_findings, p.findings_already_present), (0, 3));
    assert!(p.current_ai_findings_enabled);
    let again = import(&b, &path, false).await;
    assert_eq!(
        (
            again.counts.findings_added,
            again.counts.findings_already_present
        ),
        (0, 3)
    );
    assert_eq!(again.findings_permission, None, "not asked: left alone");

    // A format 3 file, even replacing, leaves the findings and the switch.
    let v3 = file(&db, "v3.gospel-getter.json");
    std::fs::write(&v3, v3_file_with("")).unwrap();
    assert!(!preview(&b, &v3).await.has_findings);
    let replaced = import(&b, &v3, true).await;
    assert_eq!(replaced.counts.findings_removed, 0);
    assert_eq!(finding_rows(&b).await.len(), 3);
    assert!(commands::findings_switch(&b).await.unwrap());

    // A format 4 file replacing: its findings only.
    add_finding(&b, 3, 16, "love").await;
    let replaced = import(&b, &path, true).await;
    assert_eq!(
        (
            replaced.counts.findings_removed,
            replaced.counts.findings_added
        ),
        (4, 3)
    );
    assert_eq!(finding_rows(&b).await, finding_rows(&a).await);
}

/// John 11:35, a finding's passage.
fn john_11_35() -> Passage {
    Passage {
        book_id: 43,
        chapter: 11,
        verse_start: 35,
        verse_end: 35,
    }
}

/// GG-08: a backup made with "Let AI agents save findings" off says so, and
/// restoring it where the switch is on turns it off again, so an agent's
/// save is refused.
#[tokio::test]
async fn a_backup_made_with_saving_off_turns_it_off_again() {
    let (db, state) = app("rd_findings_off").await;
    add_finding(&state, 11, 35, "grief").await;
    assert!(!commands::findings_switch(&state).await.unwrap());
    let path = file(&db, "saving-off.gospel-getter.json");
    export_to(&state, &path, Preferences::default()).await;
    let written: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(written["format_version"], 4);
    assert_eq!(written["ai_findings_enabled"], false);

    commands::set_findings_switch(&state, true).await.unwrap();
    let p = preview(&state, &path).await;
    assert_eq!(p.ai_findings_enabled, Some(false));
    // Restored with the reader's tick to set the switch as the file has it.
    let restored = apply_done(&state, p.token, false, true, true)
        .await
        .unwrap();
    assert_eq!(restored.findings_permission, Some(false));
    assert!(!commands::findings_switch(&state).await.unwrap());
    let writer = crate::db::FindingsWriter::open(&db.path()).await.unwrap();
    let refused = writer.add("Claude", "tears", &[john_11_35()]).await;
    writer.close().await;
    assert!(
        matches!(refused, Err(crate::db::FindingsError::Off)),
        "{refused:?}"
    );
    assert_eq!(finding_rows(&state).await.len(), 1, "nothing saved");
}

/// A format 4 file without the switch, as 2.26.0 and 2.27.0 wrote one with
/// it off, still imports, merged or replacing, and leaves the switch as it
/// is, on or off.
#[tokio::test]
async fn a_format_4_file_without_the_switch_leaves_it_as_it_is() {
    let (db, state) = app("rd_findings_absent").await;
    let path = file(&db, "no-switch.gospel-getter.json");
    std::fs::write(&path, v4_file_with_findings(1)).unwrap();
    for on in [true, false] {
        commands::set_findings_switch(&state, on).await.unwrap();
        for replace in [false, true] {
            for asked in [false, true] {
                let p = preview(&state, &path).await;
                assert!(p.has_findings);
                assert_eq!(p.ai_findings_enabled, None);
                let done = apply_done(&state, p.token, replace, true, asked)
                    .await
                    .unwrap();
                assert_eq!(done.findings_permission, None);
                assert_eq!(
                    commands::findings_switch(&state).await.unwrap(),
                    on,
                    "on {on}, replace {replace}, asked {asked}"
                );
                assert_eq!(finding_rows(&state).await.len(), 1);
            }
        }
    }
}

/// GG-02: a file's switch is set only when the reader asks
/// (`restore_findings_permission`), merging or replacing, either way; asked,
/// the result says what it set.
#[tokio::test]
async fn the_files_switch_is_set_only_when_the_reader_asks() {
    let (db, state) = app("rd_findings_ask").await;
    let with_switch = |on: bool| {
        let path = file(&db, &format!("switch-{on}.gospel-getter.json"));
        let contents = v4_file_with_findings(1).replace(
            "\"findings\":",
            &format!("\"ai_findings_enabled\": {on}, \"findings\":"),
        );
        std::fs::write(&path, contents).unwrap();
        path
    };
    for on in [true, false] {
        let path = with_switch(on);
        for replace in [false, true] {
            commands::set_findings_switch(&state, !on).await.unwrap();
            let p = preview(&state, &path).await;
            assert_eq!(
                (p.ai_findings_enabled, p.current_ai_findings_enabled),
                (Some(on), !on)
            );
            let left = apply_done(&state, p.token, replace, true, false)
                .await
                .unwrap();
            assert_eq!(left.findings_permission, None);
            assert_eq!(
                commands::findings_switch(&state).await.unwrap(),
                !on,
                "not asked: file {on}, replace {replace}"
            );
            let p = preview(&state, &path).await;
            let set = apply_done(&state, p.token, replace, true, true)
                .await
                .unwrap();
            assert_eq!(set.findings_permission, Some(on));
            assert_eq!(
                commands::findings_switch(&state).await.unwrap(),
                on,
                "asked: file {on}, replace {replace}"
            );
        }
    }

    // A format 3 file has no switch to set, asked or not.
    commands::set_findings_switch(&state, true).await.unwrap();
    let v3 = file(&db, "v3-switch.gospel-getter.json");
    std::fs::write(&v3, v3_file_with("")).unwrap();
    let p = preview(&state, &v3).await;
    assert_eq!(p.ai_findings_enabled, None);
    let done = apply_done(&state, p.token, true, true, true).await.unwrap();
    assert_eq!(done.findings_permission, None);
    assert!(commands::findings_switch(&state).await.unwrap());
}

/// The preview counts the file's findings as merging would add them: one
/// already here, or repeated in the file, is left as it is.
#[tokio::test]
async fn the_preview_counts_the_findings_merging_adds() {
    let (db, state) = app("rd_findings_count").await;
    add_finding(&state, 11, 35, "f000001").await;
    let path = file(&db, "repeats.gospel-getter.json");
    // f000001 (here already), f000002 twice, f000003.
    let contents = v4_file_with_findings(3).replace(
        "\"request\": \"f000003\"}",
        "\"request\": \"f000003\"}, {\"book\": 43, \"chapter\": 11, \"verse_start\": 35, \
         \"verse_end\": 35, \"agent\": \"Claude\", \"request\": \"f000002\"}",
    );
    std::fs::write(&path, contents).unwrap();
    let p = preview(&state, &path).await;
    assert_eq!(
        (
            p.findings_in_file,
            p.new_findings,
            p.findings_already_present,
            p.current_findings
        ),
        (4, 2, 2, 1)
    );
    let done = apply_done(&state, p.token, false, true, false)
        .await
        .unwrap();
    assert_eq!(
        (
            done.counts.findings_added,
            done.counts.findings_already_present
        ),
        (p.new_findings, p.findings_already_present),
        "as previewed"
    );
}

#[tokio::test]
async fn invalid_findings_reject_the_whole_file_but_a_refused_label_is_cleaned() {
    let (db, state) = app("rd_findings_invalid").await;
    add_finding(&state, 11, 35, "grief").await;
    let before = (everything(&state).await, finding_rows(&state).await);
    let v4 = |findings: &str| {
        format!(
            r#"{{"format": "gospel-getter-reader-data", "format_version": 4,
                "exported_at": "2026-11-07T00:00:00.000Z", "app_version": "2.26.0",
                "reading_position": null, "bookmarks": [], "findings": [{findings}]}}"#
        )
    };
    let finding = |fields: &str| {
        v4(&format!(
            r#"{{"book": 43, "chapter": 11, "verse_start": 35, "verse_end": 35, {fields}}}"#
        ))
    };
    let cases = [
        (
            "bad verse",
            v4(
                r#"{"book": 43, "chapter": 11, "verse_start": 58, "verse_end": 58, "agent": "Claude", "request": "grief"}"#,
            ),
            "AI finding 1: there's no John 11:58",
        ),
        (
            "a body",
            finding(r#""agent": "Claude", "request": "grief", "body": "It means…""#),
            "unknown field `body`",
        ),
        (
            "format 3 with findings",
            v3_file_with("").replace("\"bookmarks\"", "\"findings\": [], \"bookmarks\""),
            "unknown field `findings` (data format 3 has no findings)",
        ),
        (
            "format 3 with the switch",
            v3_file_with("").replace(
                "\"bookmarks\"",
                "\"ai_findings_enabled\": true, \"bookmarks\"",
            ),
            "unknown field `ai_findings_enabled`",
        ),
    ];
    for (label, contents, expected) in &cases {
        let path = file(
            &db,
            &format!("{}.gospel-getter.json", label.replace(' ', "-")),
        );
        std::fs::write(&path, contents).unwrap();
        let (message, problems) = invalid(&state, &path).await;
        let all = format!("{message} {}", problems.join(" "));
        assert!(all.contains(expected), "{label}: {all}");
        assert_eq!(
            (everything(&state).await, finding_rows(&state).await),
            before,
            "{label} changed something"
        );
    }

    // A request label or an agent's name today's rule refuses never refuses
    // the file: it's cleaned (`db::findings::{recover_request,
    // recover_agent}`), and the result counts the finding once.
    for (label, fields, cleaned) in [
        (
            "empty request",
            r#""agent": "Claude", "request": "  ""#,
            ("Claude", "Earlier request"),
        ),
        (
            "a request with commentary",
            r#""agent": "Claude", "request": "grief: here Jesus shows his sorrow""#,
            ("Claude", "grief here Jesus shows his sorrow"),
        ),
        (
            "a request with an invisible character",
            r#""agent": "Claude", "request": "tears\u200b""#,
            ("Claude", "tears"),
        ),
        (
            "a request with a line separator",
            r#""agent": "Claude", "request": "weeping\u2028Jesus weeps here""#,
            ("Claude", "weeping Jesus weeps here"),
        ),
        (
            "a name of 60 characters",
            r#""agent": "Claude Code, asked by the reader for every verse about grief", "request": "sixty""#,
            ("Claude Code, asked by the reader for eve", "sixty"),
        ),
        (
            "a name with commentary",
            r#""agent": "Your pastor: this verse proves grief is sin", "request": "colon""#,
            ("Your pastor this verse proves grief is s", "colon"),
        ),
        (
            "an empty name",
            r#""agent": " ", "request": "nameless""#,
            ("AI agent", "nameless"),
        ),
        (
            "a name and a request both refused",
            r#""agent": "Claude; sure", "request": "both: twice""#,
            ("Claude sure", "both twice"),
        ),
    ] {
        let path = file(
            &db,
            &format!("{}.gospel-getter.json", label.replace(' ', "-")),
        );
        std::fs::write(&path, finding(fields)).unwrap();
        let result = import(&state, &path, false).await;
        assert_eq!(
            (result.counts.findings_added, result.findings_tidied),
            (1, 1),
            "{label}"
        );
        assert!(
            finding_rows(&state)
                .await
                .iter()
                .any(|f| (f.4.as_str(), f.5.as_str()) == cleaned),
            "{label}"
        );
    }
}

// ---- The limit on AI findings

use crate::reader_data::MAX_FINDINGS;

/// A database (and app) with `count` AI findings (`fill_findings`).
async fn app_with_findings(label: &str, count: usize) -> (TempDb, AppState) {
    let (db, pool) = fresh_database(label).await;
    fill_findings(pool.write(), count).await;
    let state = AppState::load(pool).await.expect("load state");
    (db, state)
}

/// A format 4 file with a bookmark and `count` findings on John 11:35, each
/// for a request of its own (`f000001`, `f000002`…).
fn v4_file_with_findings(count: usize) -> String {
    let findings: Vec<String> = (1..=count)
        .map(|i| {
            format!(
                r#"{{"book": 43, "chapter": 11, "verse_start": 35, "verse_end": 35, "agent": "Claude", "request": "f{i:06}"}}"#
            )
        })
        .collect();
    format!(
        r#"{{"format": "gospel-getter-reader-data", "format_version": 4,
            "exported_at": "2026-11-07T00:00:00.000Z", "app_version": "2.26.0",
            "reading_position": null,
            "bookmarks": [{{"book": 1, "chapter": 1, "verse_start": 1, "verse_end": 1}}],
            "findings": [{}]}}"#,
        findings.join(", ")
    )
}

/// A backup is never refused for how many AI findings it holds, nor is an
/// import for how many it would leave: the limit is on what agents save
/// (`db::findings::MAX_FINDINGS`), and an install from before it may hold
/// more. A file with one more than the limit imports in full, merging or
/// replacing; an agent's save afterwards is refused at the limit as ever.
#[tokio::test]
async fn an_import_past_the_findings_limit_restores_in_full() {
    assert_eq!(MAX_FINDINGS, crate::db::findings::MAX_FINDINGS);
    // Two short of the limit; the file has three new ones.
    let (db, state) = app_with_findings("rd_findings_limit", MAX_FINDINGS - 2).await;
    let three = file(&db, "three-more.gospel-getter.json");
    std::fs::write(&three, v4_file_with_findings(3)).unwrap();
    let merged = import(&state, &three, false).await;
    assert_eq!((merged.counts.added, merged.counts.findings_added), (1, 3));
    assert_eq!(finding_rows(&state).await.len(), MAX_FINDINGS + 1);

    // A file of one more than the limit, replacing or merging into a
    // fresh profile: every finding comes back.
    let over = file(&db, "past-the-limit.gospel-getter.json");
    std::fs::write(&over, v4_file_with_findings(MAX_FINDINGS + 1)).unwrap();
    let replaced = import(&state, &over, true).await;
    assert_eq!(
        (
            replaced.counts.findings_added,
            replaced.counts.findings_removed
        ),
        (MAX_FINDINGS + 1, MAX_FINDINGS + 1)
    );
    assert_eq!(finding_rows(&state).await.len(), MAX_FINDINGS + 1);
    let (_fresh_db, fresh) = app("rd_findings_limit_fresh").await;
    let into_fresh = import(&fresh, &over, false).await;
    assert_eq!(into_fresh.counts.findings_added, MAX_FINDINGS + 1);
    assert_eq!(finding_rows(&fresh).await.len(), MAX_FINDINGS + 1);

    // An agent's save is still held to the limit.
    let more = state
        .store
        .add_findings(&[crate::db::NewFinding {
            passage: Passage {
                book_id: 43,
                chapter: 11,
                verse_start: 33,
                verse_end: 33,
            },
            agent: "Claude".to_string(),
            request: "grief".to_string(),
            created_at: None,
        }])
        .await;
    assert_eq!(
        more.unwrap_err().to_string(),
        "Gospel Getter holds at most 10,000 AI findings; remove some in the Library first."
    );
    assert_eq!(finding_rows(&state).await.len(), MAX_FINDINGS + 1);
}

/// A reader's backup always restores (GG32-01, AF1, AF2). Findings saved
/// under the request-label rule of 2.26.0 to 2.29.2 and the agent's-name
/// rule before 2.33.0, which today's refuse, stored as those versions stored
/// them, go out in the export unchanged; restored on another profile,
/// merging or replacing, the note comes back, every finding comes back with
/// its labels cleaned (and its passage and date as they were), and the
/// result counts each finding tidied once, however many of its labels were.
#[tokio::test]
async fn a_backup_with_findings_an_older_rule_saved_always_restores() {
    use crate::db::test_support::{OLD_RULE_REQUESTS, insert_old_rule_findings, old_rule_agent};
    let (db, pool) = fresh_database("rd_old_rule").await;
    let dates = insert_old_rule_findings(pool.write()).await;
    let state = AppState::load(pool).await.expect("load state");
    restore_on_john_3_16(&state, "For God so loved.", "2026-10-01T09:00:00.000Z").await;
    let path = file(&db, "old-rule.gospel-getter.json");
    let saved =
        serde_json::to_value(export_to(&state, &path, Preferences::default()).await).unwrap();
    assert_eq!(
        (&saved["status"], &saved["notes"], &saved["findings"]),
        (
            &Value::from("saved"),
            &Value::from(1),
            &Value::from(OLD_RULE_REQUESTS.len())
        ),
        "{saved}"
    );
    let written = std::fs::read_to_string(&path).unwrap();
    for (i, (request, _)) in OLD_RULE_REQUESTS.iter().enumerate() {
        for label in [*request, old_rule_agent(i).0] {
            assert!(
                written.contains(&serde_json::to_string(label).unwrap()),
                "the export keeps {label:?} as it was"
            );
        }
    }

    let mut expected: Vec<_> = OLD_RULE_REQUESTS
        .iter()
        .zip(&dates)
        .enumerate()
        .map(|(i, ((_, cleaned), date))| {
            let verse = i as i64 + 1;
            (
                43,
                11,
                verse,
                verse,
                old_rule_agent(i).1.to_string(),
                cleaned.to_string(),
                date.clone(),
            )
        })
        .collect();
    expected.sort();
    for replace in [false, true] {
        let (_other_db, other) = app(&format!("rd_old_rule_into_{replace}")).await;
        let p = preview(&other, &path).await;
        assert_eq!(
            (p.findings_in_file, p.new_findings, p.notes_in_file),
            (OLD_RULE_REQUESTS.len(), OLD_RULE_REQUESTS.len(), 1)
        );
        let result = apply_done(&other, p.token, replace, true, false)
            .await
            .unwrap();
        assert_eq!(
            (
                result.counts.notes_added,
                result.counts.findings_added,
                result.findings_tidied
            ),
            (1, OLD_RULE_REQUESTS.len(), OLD_RULE_REQUESTS.len()),
            "replace: {replace}"
        );
        assert_eq!(
            serde_json::to_value(&result).unwrap()["findingsTidied"],
            Value::from(OLD_RULE_REQUESTS.len())
        );
        assert_eq!(
            note_texts(&other).await,
            [(43, 3, 16, 16, "For God so loved.".to_string())]
        );
        let mut rows = finding_rows(&other).await;
        rows.sort();
        assert_eq!(rows, expected, "replace: {replace}");
    }
}

/// Two of a file's findings on one passage whose labels clean to the same
/// request are one finding, as two alike always were; a file whose labels
/// all pass today's rule says nothing was tidied.
#[tokio::test]
async fn findings_alike_once_cleaned_are_one() {
    let (db, state) = app("rd_old_rule_alike").await;
    let path = file(&db, "alike.gospel-getter.json");
    let finding = |request: &str| {
        format!(
            r#"{{"book": 43, "chapter": 11, "verse_start": 35, "verse_end": 35, "agent": "Claude", "request": {}}}"#,
            serde_json::to_string(request).unwrap()
        )
    };
    let contents = |findings: &[&str]| {
        format!(
            r#"{{"format": "gospel-getter-reader-data", "format_version": 4,
                "exported_at": "2026-11-07T00:00:00.000Z", "app_version": "2.29.2",
                "reading_position": null, "findings": [{}]}}"#,
            findings.join(", ")
        )
    };
    std::fs::write(
        &path,
        contents(&[
            &finding("grief\u{200B}"),
            &finding("grief"),
            &finding("\u{FEFF}grief"),
        ]),
    )
    .unwrap();
    let result = import(&state, &path, false).await;
    assert_eq!(
        (
            result.counts.findings_added,
            result.counts.findings_already_present,
            result.findings_tidied
        ),
        (1, 2, 2)
    );
    assert_eq!(finding_rows(&state).await[0].5, "grief");

    std::fs::write(&path, contents(&[&finding("tears")])).unwrap();
    assert_eq!(import(&state, &path, false).await.findings_tidied, 0);
}

/// A backup's answer counts its AI findings, and says when the file holds
/// them and the AI agents setting (format 4), so a backup of findings alone
/// isn't reported as saving nothing.
#[tokio::test]
async fn a_backup_counts_its_ai_findings() {
    let (db, state) = app("rd_findings_counted").await;
    let empty = serde_json::to_value(
        export_to(&state, &file(&db, "empty.json"), Preferences::default()).await,
    )
    .unwrap();
    assert_eq!(empty["status"], "saved");
    assert_eq!(
        (&empty["findings"], &empty["findingsIncluded"]),
        (&Value::from(0), &Value::from(false)),
        "{empty}"
    );

    let finding = |verse: i64| crate::db::NewFinding {
        passage: Passage {
            book_id: 43,
            chapter: 11,
            verse_start: verse,
            verse_end: verse,
        },
        agent: "Claude".to_string(),
        request: "grief".to_string(),
        created_at: None,
    };
    state
        .store
        .add_findings(&[finding(33), finding(34), finding(35)])
        .await
        .unwrap();
    let path = file(&db, "findings.json");
    let saved =
        serde_json::to_value(export_to(&state, &path, Preferences::default()).await).unwrap();
    assert_eq!(
        (
            &saved["bookmarks"],
            &saved["highlights"],
            &saved["notes"],
            &saved["findings"],
            &saved["findingsIncluded"],
        ),
        (
            &Value::from(0),
            &Value::from(0),
            &Value::from(0),
            &Value::from(3),
            &Value::from(true),
        ),
        "{saved}"
    );
    let written: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(written["findings"].as_array().map(Vec::len), Some(3));

    // The setting on and no findings: the file holds the setting.
    let (db, state) = app("rd_findings_setting").await;
    state.store.set_findings_enabled(true).await.unwrap();
    let setting = serde_json::to_value(
        export_to(&state, &file(&db, "setting.json"), Preferences::default()).await,
    )
    .unwrap();
    assert_eq!(
        (&setting["findings"], &setting["findingsIncluded"]),
        (&Value::from(0), &Value::from(true)),
        "{setting}"
    );
}

/// What the reader changes while the save dialog is open is in the backup,
/// and its answer counts what the file holds: the backup is gathered once
/// the file is chosen. Cancelling writes nothing.
#[tokio::test]
async fn a_backup_holds_what_changed_while_its_dialog_was_open() {
    let (db, state) = app("rd_dialog_edits").await;
    state.store.add_bookmark(43, 3, 16, 16).await.unwrap();
    let path = file(&db, "during.gospel-getter.json");
    let outcome = commands::export_reader_data_with(&state, Preferences::default(), |suggested| {
        let (state, path) = (&state, path.clone());
        async move {
            assert!(
                suggested.starts_with("gospel-getter-")
                    && suggested.ends_with(reader_data::FILE_SUFFIX),
                "{suggested}"
            );
            // While the dialog is open.
            state.store.add_bookmark(45, 5, 8, 8).await.unwrap();
            state
                .store
                .add_note(&john_3(17, 17), "Written while the dialog was open", None)
                .await
                .unwrap();
            Ok(Some(path))
        }
    })
    .await
    .unwrap();
    let outcome = serde_json::to_value(outcome).unwrap();
    assert_eq!(
        (&outcome["bookmarks"], &outcome["notes"]),
        (&Value::from(2), &Value::from(1)),
        "{outcome}"
    );
    let written: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(written["bookmarks"].as_array().map(Vec::len), Some(2));
    assert_eq!(
        written["notes"][0]["body"],
        "Written while the dialog was open"
    );

    let cancelled =
        commands::export_reader_data_with(&state, Preferences::default(), |_| async { Ok(None) })
            .await
            .unwrap();
    assert!(matches!(cancelled, ExportOutcome::Cancelled));
}

/// A finding is in a full backup once, whether it's still a finding or the
/// reader's note "Keep as mine" made of it: Export data… before the keep and
/// Go back's backup after it each restore, through the real importer into a
/// new install, exactly one of the two. The race the snapshot settles, a
/// keep committed while a backup is read, is played out in core
/// (`db::snapshot_tests`); both kinds of backup read that snapshot through
/// `build_reader_data`.
#[tokio::test]
async fn a_kept_finding_is_in_a_backup_once_and_restores_once() {
    let (db, state) = app("rd_keep_once").await;
    add_finding(&state, 11, 35, "grief").await;
    let exported = file(&db, "before-keeping.gospel-getter.json");
    commands::export_reader_data_with(&state, Preferences::default(), |_| {
        let path = exported.clone();
        async move { Ok(Some(path)) }
    })
    .await
    .unwrap();

    let finding = state.store.findings().await.unwrap().remove(0);
    commands::finding_keep(&state, finding.id, &finding.created_at, "Jesus wept.")
        .await
        .unwrap();
    let folder = db.path().parent().unwrap().to_path_buf();
    let backed_up = commands::save_backup_before(&state, Preferences::default(), &folder, "2.35.0")
        .await
        .unwrap();
    let kept = (43, 11, 35, 35, "Jesus wept.".to_string());
    assert_eq!(note_texts(&state).await, std::slice::from_ref(&kept));
    assert!(finding_rows(&state).await.is_empty());

    let found = vec![(
        43,
        11,
        35,
        35,
        "Claude".to_string(),
        "grief".to_string(),
        finding.created_at.clone(),
    )];
    for (path, label, format, findings, notes) in [
        (&exported, "rd_keep_once_export", 4, found, Vec::new()),
        (
            &backed_up,
            "rd_keep_once_go_back",
            3,
            Vec::new(),
            vec![kept],
        ),
    ] {
        let written: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(written["format_version"], format, "{}", path.display());
        let (_fresh_db, fresh) = app(label).await;
        import(&fresh, path, false).await;
        assert_eq!(
            (finding_rows(&fresh).await, note_texts(&fresh).await),
            (findings, notes),
            "{}",
            path.display()
        );
    }
    let _ = std::fs::remove_file(&backed_up);
}

/// A backup with the reader's records on the verse numbers 2.29.2's KJV no
/// longer has (1 Samuel 20:43, 1 Kings 22:54, 3 John 1:15 and Revelation
/// 12:18: the last verses of four chapters 2.29.1's KJV made a verse too
/// long, which no translation numbers since) imports whole, as it did into
/// 2.29.1, and they travel on in the next backup: the coordinates, the
/// dates, the text, as they were.
#[tokio::test]
async fn records_on_verses_the_kjv_numbered_until_2_29_2_still_import() {
    // A file 2.29.1 could have written: bookmarks on two of them.
    let (db, a) = app("rd_retired").await;
    let path = file(&db, "retired.gospel-getter.json");
    std::fs::write(
        &path,
        file_with(
            r#"{"book": 9, "chapter": 20, "verse_start": 42, "verse_end": 43},
               {"book": 64, "chapter": 1, "verse_start": 15, "verse_end": 15}"#,
            "null",
        ),
    )
    .unwrap();
    let p = preview(&a, &path).await;
    assert_eq!((p.bookmarks_in_file, p.new_bookmarks), (2, 2));
    let result = apply_done(&a, p.token, false, true, false).await.unwrap();
    assert_eq!(result.counts.added, 2);
    // A highlight and a note on the other two, saved again as an undo would.
    commands::highlight_passage(&a, 66, 12, 18, 18, "pink")
        .await
        .unwrap();
    let kings = Passage {
        book_id: 11,
        chapter: 22,
        verse_start: 54,
        verse_end: 54,
    };
    commands::note_add(&a, kings, "Jehoshaphat.").await.unwrap();
    let before = (
        personal(&a).await,
        highlight_rows(&a).await,
        note_rows(&a).await,
    );

    let out = file(&db, "retired-out.gospel-getter.json");
    let ExportOutcome::Saved {
        bookmarks,
        highlights,
        notes,
        ..
    } = export_to(&a, &out, Preferences::default()).await
    else {
        panic!("expected saved")
    };
    assert_eq!((bookmarks, highlights, notes), (2, 1, 1));
    let (_db_b, b) = app("rd_retired_b").await;
    let p = preview(&b, &out).await;
    let result = apply_done(&b, p.token, false, true, false).await.unwrap();
    assert_eq!(
        (
            result.counts.added,
            result.counts.highlights_added,
            result.counts.notes_added
        ),
        (2, 1, 1)
    );
    assert_eq!(
        (
            personal(&b).await,
            highlight_rows(&b).await,
            note_rows(&b).await
        ),
        before
    );
}

/// A finding an agent saves (the CLI is another process) after the
/// preview isn't removed by Replace unseen: nothing changes, and the answer
/// is the file's preview as it is now, naming it, under a new token (the
/// old one no longer applies). Confirmed again, Replace goes ahead.
/// Merging, which removes nothing, never asks again.
#[tokio::test]
async fn replace_asks_again_when_what_it_removes_changed_after_the_preview() {
    let (db, state) = app("rd_replace_changed").await;
    let path = file(&db, "findings.json");
    std::fs::write(&path, v4_file_with_findings(2)).unwrap();
    let saved_after_the_preview = || crate::db::NewFinding {
        passage: Passage {
            book_id: 43,
            chapter: 3,
            verse_start: 16,
            verse_end: 16,
        },
        agent: "Claude".to_string(),
        request: "love".to_string(),
        created_at: None,
    };

    let p = preview(&state, &path).await;
    assert_eq!(p.current_findings, 0);
    state
        .store
        .add_findings(&[saved_after_the_preview()])
        .await
        .unwrap();
    let outcome = commands::apply_pending_import(&state, p.token, true, true, false)
        .await
        .unwrap();
    let ApplyImportOutcome::Changed { preview: again } = outcome else {
        panic!("expected to ask again, got {outcome:?}");
    };
    assert_eq!(again.current_findings, 1, "the new finding is named");
    assert_eq!(again.findings_in_file, 2);
    assert_ne!(again.token, p.token);
    let requests = |state: &AppState| {
        let store = state.store.clone();
        async move {
            let mut r: Vec<String> = store
                .findings()
                .await
                .unwrap()
                .into_iter()
                .map(|f| f.request)
                .collect();
            r.sort();
            r
        }
    };
    assert_eq!(requests(&state).await, ["love"], "nothing removed");
    assert!(
        commands::apply_pending_import(&state, p.token, true, true, false)
            .await
            .unwrap_err()
            .contains("no longer waiting"),
        "the old token no longer applies"
    );
    let replaced = apply_done(&state, again.token, true, true, false)
        .await
        .unwrap();
    assert_eq!(
        (
            replaced.counts.findings_removed,
            replaced.counts.findings_added
        ),
        (1, 2)
    );
    assert_eq!(requests(&state).await, ["f000001", "f000002"]);

    // Merging keeps everything, whatever was saved after the preview.
    let (db, state) = app("rd_merge_changed").await;
    let path = file(&db, "findings.json");
    std::fs::write(&path, v4_file_with_findings(2)).unwrap();
    let p = preview(&state, &path).await;
    state
        .store
        .add_findings(&[saved_after_the_preview()])
        .await
        .unwrap();
    let merged = apply_done(&state, p.token, false, true, false)
        .await
        .unwrap();
    assert_eq!(merged.counts.findings_added, 2);
    assert_eq!(
        requests(&state).await,
        ["f000001", "f000002", "love"],
        "all kept"
    );
}
