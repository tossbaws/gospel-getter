//! Export and import of the reader's own data (bookmarks, highlights,
//! notes, the reading position and display preferences): the export file,
//! the preview of a file to import, and applying it.

use anyhow::Context;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use super::{
    AppState, already_exists, app_version, book_name, failed, lock, over_main_window, run_dialog,
    write_atomically, write_new_atomically,
};
use crate::db::notes::grouped;
use crate::db::reader_data::{
    ApplyImportError, FindingsImport, ImportCounts, ImportMode, ReaderSnapshot, ReplaceCheck,
    Replaceable,
};
use crate::db::{self, NoteLimit};
use crate::passage_reference::passage_reference;
use crate::reader_data::{
    self, BookmarkRecord, FindingRecord, HighlightRecord, NewBookmark, NewPosition, NoteRecord,
    PositionRecord, Preferences, ReaderData, ValidatedImport,
};

/// An import the reader is previewing: the file, already validated against
/// this install, waiting for them to confirm. Applying it uses exactly what
/// was previewed, even if the file has changed on disk since; replacing
/// removes only what the preview showed (`check`).
pub struct PendingImport {
    token: u64,
    file_name: String,
    import: ValidatedImport,
    check: ReplaceCheck,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PositionPreviewDto {
    pub translation_code: String,
    pub translation_name: String,
    pub book_id: i64,
    pub book_name: String,
    pub chapter: i64,
    /// e.g. "Romans 8 (WEB)".
    pub reference: String,
}

impl From<&NewPosition> for PositionPreviewDto {
    fn from(p: &NewPosition) -> Self {
        Self {
            reference: format!(
                "{} {} ({})",
                p.book_name,
                p.chapter,
                p.translation_code.to_uppercase()
            ),
            translation_code: p.translation_code.clone(),
            translation_name: p.translation_name.clone(),
            book_id: p.book_id,
            book_name: p.book_name.clone(),
            chapter: p.chapter,
        }
    }
}

/// How an export ended.
#[derive(Debug, Serialize)]
#[serde(
    tag = "status",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ExportOutcome {
    /// The reader closed the save dialog; no file was written.
    Cancelled,
    /// The file was completely written, with what was in it.
    Saved {
        path: String,
        bookmarks: usize,
        highlights: usize,
        notes: usize,
        /// The AI findings.
        findings: usize,
        /// Whether the file holds AI findings and the AI agents setting
        /// ("Let AI agents save findings"): format 4, written when there
        /// are findings or the setting is on.
        findings_included: bool,
        has_position: bool,
        preferences: usize,
    },
}

/// What's in an import file, and what importing it would do.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreviewDto {
    pub token: u64,
    pub file_name: String,
    /// Empty when the file's isn't well formed (see `ValidatedImport`), as
    /// is `app_version`.
    pub exported_at: String,
    pub app_version: String,
    /// Distinct bookmarks in the file.
    pub bookmarks_in_file: usize,
    /// Entries in the file that repeated another one (ignored).
    pub duplicates_in_file: usize,
    /// How many of the file's bookmarks aren't bookmarked here yet.
    pub new_bookmarks: usize,
    /// How many are already bookmarked here (merge leaves those as they are).
    pub already_present: usize,
    /// How many bookmarks there are here now (what replacing would remove).
    pub current_bookmarks: usize,
    /// The first few of the file's bookmarks, e.g. "John 3:16–18".
    pub sample: Vec<String>,
    /// Whether the file's format can hold highlights (format 2 on). A
    /// format 1 file never touches the reader's highlights, even when
    /// replacing.
    pub has_highlights: bool,
    /// Distinct highlighted verses in the file.
    pub highlights_in_file: usize,
    /// Highlight entries that repeated a verse already in the file (ignored).
    pub highlight_duplicates_in_file: usize,
    /// How many of them are for verses not highlighted here yet.
    pub new_highlights: usize,
    /// How many are for verses already highlighted here (merge keeps the
    /// reader's own color on those).
    pub already_highlighted: usize,
    /// How many verses are highlighted here now (what replacing removes).
    pub current_highlights: usize,
    /// Whether the file's format can hold notes (format 3 on). An older
    /// file never touches the reader's notes, even when replacing.
    pub has_notes: bool,
    /// The notes in the file, less repeats (`reader_data::validate`).
    pub notes_in_file: usize,
    /// Note entries without a date that repeated another one in the file
    /// (ignored).
    pub note_duplicates_in_file: usize,
    /// How many of them aren't here yet.
    pub new_notes: usize,
    /// How many are here already (the same passage, text and date; merge
    /// skips those: `reader_data::notes_to_add`).
    pub notes_already_present: usize,
    /// How many notes there are here now (what replacing removes).
    pub current_notes: usize,
    /// Whether the file's format can hold AI findings (format 4 on). An
    /// older file never touches them, even when replacing.
    pub has_findings: bool,
    /// The AI findings in the file.
    pub findings_in_file: usize,
    /// How many of them aren't here yet (merge adds those:
    /// `reader_data::new_findings`).
    pub new_findings: usize,
    /// How many are here already, or repeat one earlier in the file (the
    /// same passage and request; merge leaves those as they are).
    pub findings_already_present: usize,
    /// How many AI findings there are here now (what replacing removes).
    pub current_findings: usize,
    /// The file's "Let AI agents save findings", if it has one (format 4
    /// only). Importing sets it only when the reader asks to
    /// (`apply_pending_import`'s `restore_findings_permission`).
    pub ai_findings_enabled: Option<bool>,
    /// "Let AI agents save findings" here now, for comparing with the
    /// file's.
    pub current_ai_findings_enabled: bool,
    pub position: Option<PositionPreviewDto>,
    pub preferences: Preferences,
    /// The display preferences in the file this version can't apply (a
    /// theme added later, say), each named for the reader. They're
    /// skipped; everything else imports.
    pub skipped_preferences: Vec<String>,
    /// What to tell the reader about them, if any were skipped.
    pub skipped_preferences_notice: Option<String>,
}

/// The result of choosing a file to import.
#[derive(Debug, Serialize)]
#[serde(
    tag = "status",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ImportChoice {
    /// The reader closed the open dialog.
    Cancelled,
    /// The file can't be imported; nothing was changed.
    Invalid {
        file_name: String,
        message: String,
        problems: Vec<String>,
    },
    /// Valid; here's what it would do. Nothing has been changed yet.
    Ready { preview: Box<ImportPreviewDto> },
}

/// What Import came to: done, or (replacing) not done because what it
/// would remove changed after the preview, with the preview as it is now,
/// under a new token, to ask the reader again (`apply_pending_import`).
#[derive(Debug, Serialize)]
#[serde(tag = "outcome", rename_all = "camelCase")]
pub enum ApplyImportOutcome {
    Done(Box<ImportResultDto>),
    Changed { preview: Box<ImportPreviewDto> },
}

/// What a confirmed import did.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResultDto {
    #[serde(flatten)]
    pub counts: ImportCounts,
    /// "Let AI agents save findings" as the import set it, when the reader
    /// chose to restore the file's (`restore_findings_permission`) and it
    /// has one; `None` when the switch was left as it was.
    pub findings_permission: Option<bool>,
    /// How many of the file's AI findings had a request label or an agent's
    /// name this version's rule refuses, so it was cleaned, one per finding
    /// (`reader_data::validate_findings`).
    pub findings_tidied: usize,
    /// The reading position saved, if the reader chose to restore it.
    pub position: Option<PositionPreviewDto>,
}

fn passage_reference_for(state: &AppState, b: &NewBookmark) -> String {
    passage_reference(
        book_name(state, b.book_id).unwrap_or("?"),
        b.chapter,
        Some((b.verse_start, b.verse_end)),
    )
}

/// The reader's data as an export file: bookmarks (oldest first),
/// highlights, notes and AI findings (in Bible order), the saved reading
/// position, "Let AI agents save findings" and the display `preferences` the
/// frontend passed in. Format 4 only when it has findings or the switch on,
/// and then it always says whether the switch is on or off, so restoring it
/// puts the switch back either way. Otherwise format 3, which 2.8.0 to
/// 2.25.x restore: it can't hold the switch, which is off.
///
/// All of it is one moment of the database (`db::reader_data::snapshot`
/// says why). Export data… and Go back's backup both build their file here.
pub async fn build_reader_data(
    state: &AppState,
    preferences: Preferences,
) -> anyhow::Result<ReaderData> {
    let ReaderSnapshot {
        bookmarks,
        highlights,
        notes,
        findings,
        findings_enabled,
        reading_position: position,
    } = state.store.reader_snapshot().await?;
    let reading_position = position.and_then(|(translation_id, book_id, chapter)| {
        let translation = state.translations.iter().find(|t| t.id == translation_id)?;
        Some(PositionRecord {
            translation: translation.code.clone(),
            book: book_id,
            book_name: book_name(state, book_id).map(str::to_string),
            chapter,
        })
    });
    let format_version = if findings.is_empty() && !findings_enabled {
        reader_data::FORMAT_VERSION_3
    } else {
        reader_data::FORMAT_VERSION
    };
    Ok(ReaderData {
        format: reader_data::FORMAT.to_string(),
        format_version,
        exported_at: state.store.now().await?,
        app_version: app_version().to_string(),
        reading_position,
        bookmarks: bookmarks
            .into_iter()
            .map(|b| BookmarkRecord {
                book_name: book_name(state, b.book_id).map(str::to_string),
                book: b.book_id,
                chapter: b.chapter,
                verse_start: b.verse_start,
                verse_end: b.verse_end,
                created_at: Some(b.created_at),
            })
            .collect(),
        highlights: highlights
            .into_iter()
            .map(|h| HighlightRecord {
                book_name: book_name(state, h.book_id).map(str::to_string),
                book: h.book_id,
                chapter: h.chapter,
                verse: h.verse,
                color: h.color,
                created_at: Some(h.created_at),
                updated_at: Some(h.updated_at),
            })
            .collect(),
        notes: notes
            .into_iter()
            .map(|n| NoteRecord {
                book_name: book_name(state, n.book_id).map(str::to_string),
                book: n.book_id,
                chapter: n.chapter,
                verse_start: n.verse_start,
                verse_end: n.verse_end,
                body: n.body,
                created_at: Some(n.created_at),
                updated_at: Some(n.updated_at),
            })
            .collect(),
        findings: findings
            .into_iter()
            .map(|f| FindingRecord {
                book_name: book_name(state, f.book_id).map(str::to_string),
                book: f.book_id,
                chapter: f.chapter,
                verse_start: f.verse_start,
                verse_end: f.verse_end,
                agent: f.agent,
                request: f.request,
                created_at: Some(f.created_at),
            })
            .collect(),
        ai_findings_enabled: (format_version == reader_data::FORMAT_VERSION)
            .then_some(findings_enabled),
        preferences,
        skipped_preferences: Vec::new(),
    })
}

/// Write `data` to `path`, completely or not at all: it's written to a
/// temporary file beside `path`, flushed to disk, then renamed over it, so
/// a failure never leaves a half-written export (or clobbers an existing
/// file with one).
pub async fn save_reader_data(data: &ReaderData, path: &Path) -> anyhow::Result<ExportOutcome> {
    let contents =
        reader_data::to_file_contents(data).context("The export couldn't be converted to JSON")?;
    let target = path.to_path_buf();
    tokio::task::spawn_blocking(move || write_atomically(&target, contents.as_bytes()))
        .await
        .context("The save was interrupted")??;
    Ok(ExportOutcome::Saved {
        path: path.display().to_string(),
        bookmarks: data.bookmarks.len(),
        highlights: data.highlights.len(),
        notes: data.notes.len(),
        findings: data.findings.len(),
        findings_included: data.format_version == reader_data::FORMAT_VERSION,
        has_position: data.reading_position.is_some(),
        preferences: data.preferences.count(),
    })
}

/// The most backups Go back saves on one day, before one version: then it
/// says so rather than look further for a free name.
const MAX_BACKUPS_A_DAY: u32 = 100;

/// The backup About's Go back saves before it installs `version`: the whole
/// of the reader's data, exactly as Export data… saves it (the display
/// `preferences` the page passed in), in `folder` (the database's, see
/// `updater::save_backup_before_going_back`), named for the step and the
/// day by the database's clock: `gospel-getter-backup-before-2.35.0-2026-11-22.gospel-getter.json`,
/// then `…-2026-11-22-2.gospel-getter.json` and on if that's taken. It
/// never replaces a file already there (`write_new_atomically`). Where it
/// went, once it's whole on disk.
pub async fn save_backup_before(
    state: &AppState,
    preferences: Preferences,
    folder: &Path,
    version: &str,
) -> anyhow::Result<PathBuf> {
    let now = state
        .store
        .now()
        .await
        .context("Failed to read the date for the backup's name")?;
    let stem = format!(
        "gospel-getter-backup-before-{version}-{}",
        now.get(..10).unwrap_or("today")
    );
    let data = build_reader_data(state, preferences)
        .await
        .context("Failed to gather the data to back up")?;
    let contents =
        reader_data::to_file_contents(&data).context("The backup couldn't be converted to JSON")?;
    let folder = folder.to_path_buf();
    tokio::task::spawn_blocking(move || {
        for n in 1..=MAX_BACKUPS_A_DAY {
            let name = match n {
                1 => format!("{stem}{}", reader_data::FILE_SUFFIX),
                n => format!("{stem}-{n}{}", reader_data::FILE_SUFFIX),
            };
            let path = folder.join(name);
            match write_new_atomically(&path, contents.as_bytes()) {
                Ok(()) => return Ok(path),
                Err(e) if already_exists(&e) => continue,
                Err(e) => return Err(e),
            }
        }
        anyhow::bail!(
            "{} already holds {MAX_BACKUPS_A_DAY} backups made today before {stem}",
            folder.display()
        )
    })
    .await
    .context("The backup was interrupted")?
}

/// The name the save dialog suggests for a backup made now: the day it's
/// made on, by the database's clock (as the file's `exportedAt` is).
async fn suggested_backup_name(state: &AppState) -> anyhow::Result<String> {
    let now = state.store.now().await?;
    Ok(format!(
        "gospel-getter-{}{}",
        now.get(..10).unwrap_or("export"),
        reader_data::FILE_SUFFIX
    ))
}

/// Export the reader's data to the file `choose` answers with (given the
/// name to suggest; `None` if the reader cancelled). What's saved is read
/// once the file is chosen, not before the dialog opens: anything the
/// reader changed while it was open is in the file, and the counts the
/// answer gives are what the file holds.
pub async fn export_reader_data_with<F, Fut>(
    state: &AppState,
    preferences: Preferences,
    choose: F,
) -> Result<ExportOutcome, String>
where
    F: FnOnce(String) -> Fut,
    Fut: std::future::Future<Output = Result<Option<PathBuf>, String>>,
{
    let suggested = suggested_backup_name(state)
        .await
        .context("Failed to read the date for the file's name")
        .map_err(failed("Your data couldn't be read for export."))?;
    let Some(path) = choose(suggested).await? else {
        return Ok(ExportOutcome::Cancelled);
    };
    let data = build_reader_data(state, preferences)
        .await
        .context("Failed to gather data to export")
        .map_err(failed("Your data couldn't be read for export."))?;
    save_reader_data(&data, &path).await.map_err(|e| {
        tracing::error!("Export failed: {e:#}");
        format!("The file couldn't be saved: {e:#}")
    })
}

/// Read at most `MAX_FILE_BYTES + 1` bytes, so an oversized file is
/// reported as too large without reading all of it.
async fn read_bounded(path: &Path) -> std::io::Result<Vec<u8>> {
    let path = path.to_path_buf();
    tokio::task::spawn_blocking(move || {
        use std::io::Read;
        let mut bytes = Vec::new();
        std::fs::File::open(&path)?
            .take(reader_data::MAX_FILE_BYTES + 1)
            .read_to_end(&mut bytes)?;
        Ok(bytes)
    })
    .await
    .map_err(std::io::Error::other)?
}

/// Read and check an import file and work out what importing it would do.
/// Nothing is changed: a valid file becomes the pending import, waiting
/// for `apply_pending_import` (or `discard_pending_import`).
pub async fn prepare_import(state: &AppState, path: &Path) -> anyhow::Result<ImportChoice> {
    let file_name = path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    let bytes = match read_bounded(path).await {
        Ok(bytes) => bytes,
        Err(e) => {
            return Ok(ImportChoice::Invalid {
                file_name,
                message: format!("The file couldn't be read: {e}."),
                problems: Vec::new(),
            });
        }
    };
    let last_verses = state.store.last_verses().await?;
    let validated = reader_data::parse(&bytes).and_then(|data| {
        reader_data::validate(data, &state.books, &state.translations, &last_verses)
    });
    let import = match validated {
        Ok(import) => import,
        Err(e) => {
            return Ok(ImportChoice::Invalid {
                file_name,
                message: e.to_string(),
                problems: e.problems().to_vec(),
            });
        }
    };
    Ok(ImportChoice::Ready {
        preview: preview_import(state, file_name, import).await?,
    })
}

/// What importing the validated `import` would do now, which becomes the
/// pending import under a new token (any other pending import, and its
/// token, no longer applies). What replacing would remove is read first
/// (`replace_check`), then the counts: a write landing between the two can
/// only make Import ask again needlessly, never miss one.
async fn preview_import(
    state: &AppState,
    file_name: String,
    import: ValidatedImport,
) -> anyhow::Result<Box<ImportPreviewDto>> {
    let check = state
        .store
        .replace_check(Replaceable {
            highlights: import.highlights.is_some(),
            notes: import.notes.is_some(),
            findings: import.findings.is_some(),
        })
        .await?;
    let existing = state.store.bookmark_coordinates().await?;
    let new_bookmarks = import
        .bookmarks
        .iter()
        .filter(|b| !existing.contains(&b.coordinates()))
        .count();
    let highlighted = state.store.highlight_coordinates().await?;
    let file_highlights = import.highlights.as_deref().unwrap_or_default();
    let new_highlights = file_highlights
        .iter()
        .filter(|h| !highlighted.contains(&h.coordinates()))
        .count();
    let stored_notes = state.store.stored_notes().await?;
    let file_notes = import.notes.as_deref().unwrap_or_default();
    let new_notes = reader_data::notes_to_add(file_notes, &stored_notes).len();
    let stored_findings = state.store.findings().await?;
    let file_findings = import.findings.as_deref().unwrap_or_default();
    let new_findings = reader_data::new_findings(file_findings, &stored_findings);
    let preview = ImportPreviewDto {
        token: state.next_import_token.fetch_add(1, Ordering::Relaxed),
        file_name: file_name.clone(),
        exported_at: import.exported_at.clone(),
        app_version: import.app_version.clone(),
        bookmarks_in_file: import.bookmarks.len(),
        duplicates_in_file: import.duplicates_in_file,
        new_bookmarks,
        already_present: import.bookmarks.len() - new_bookmarks,
        current_bookmarks: existing.len(),
        sample: import
            .bookmarks
            .iter()
            .take(5)
            .map(|b| passage_reference_for(state, b))
            .collect(),
        has_highlights: import.highlights.is_some(),
        highlights_in_file: file_highlights.len(),
        highlight_duplicates_in_file: import.highlight_duplicates_in_file,
        new_highlights,
        already_highlighted: file_highlights.len() - new_highlights,
        current_highlights: highlighted.len(),
        has_notes: import.notes.is_some(),
        notes_in_file: file_notes.len(),
        note_duplicates_in_file: import.note_duplicates_in_file,
        new_notes,
        notes_already_present: file_notes.len() - new_notes,
        current_notes: stored_notes.len(),
        has_findings: import.findings.is_some(),
        findings_in_file: file_findings.len(),
        new_findings,
        findings_already_present: file_findings.len() - new_findings,
        current_findings: stored_findings.len(),
        ai_findings_enabled: import.ai_findings_enabled,
        current_ai_findings_enabled: state.store.findings_enabled().await?,
        position: import.position.as_ref().map(PositionPreviewDto::from),
        preferences: import.preferences.clone(),
        skipped_preferences_notice: reader_data::skipped_preferences_notice(
            &import.skipped_preferences,
        ),
        skipped_preferences: import.skipped_preferences.clone(),
    };
    *lock(&state.pending_import) = Some(PendingImport {
        token: preview.token,
        file_name,
        import,
        check,
    });
    Ok(Box::new(preview))
}

/// Apply the pending import the reader previewed (`token`), in one
/// database transaction. `replace` swaps every current bookmark (and, for
/// a file that can hold them, every highlight, note and AI finding) for the
/// file's; otherwise they're merged. `restore_position` also saves the
/// file's reading position. `restore_findings_permission` also sets "Let AI
/// agents save findings" as the file has it; without it the switch is never
/// touched, merging or replacing, whatever the file says. Display
/// preferences live in the webview and are applied there, after this
/// succeeds.
///
/// Replacing removes only what the preview showed: if any of it changed
/// since (an agent saved a finding, say), nothing is changed and the
/// answer is the file's preview as it is now, under a new token, for the
/// reader to look at and confirm again. Merging removes nothing, so it
/// never asks again. No lock is held while the reader decides.
pub async fn apply_pending_import(
    state: &AppState,
    token: u64,
    replace: bool,
    restore_position: bool,
    restore_findings_permission: bool,
) -> Result<ApplyImportOutcome, String> {
    // Cloned out so the lock isn't held across the database work.
    let (file_name, import, check) = match lock(&state.pending_import).as_ref() {
        Some(pending) if pending.token == token => (
            pending.file_name.clone(),
            pending.import.clone(),
            pending.check.clone(),
        ),
        _ => {
            return Err(
                "That import is no longer waiting to be confirmed. Choose the file again."
                    .to_string(),
            );
        }
    };
    let position = import.position.as_ref().filter(|_| restore_position);
    let findings_permission = import
        .findings
        .as_ref()
        .and(import.ai_findings_enabled)
        .filter(|_| restore_findings_permission);
    let counts = state
        .store
        .apply_import(
            &import.bookmarks,
            import.highlights.as_deref(),
            import.notes.as_deref(),
            import.findings.as_deref().map(|findings| FindingsImport {
                findings,
                enabled: findings_permission,
            }),
            if replace {
                ImportMode::Replace(&check)
            } else {
                ImportMode::Merge
            },
            position,
        )
        .await;
    let counts = match counts {
        Ok(counts) => counts,
        Err(ApplyImportError::Changed) => {
            let preview = preview_import(state, file_name, import)
                .await
                .context("Failed to preview the import again")
                .map_err(failed("The import failed, so nothing was changed."))?;
            return Ok(ApplyImportOutcome::Changed { preview });
        }
        Err(ApplyImportError::NoteLimit(limit)) => return Err(import_limit_message(limit)),
        Err(ApplyImportError::Database(e)) => {
            tracing::error!("Import failed: {e:#}");
            return Err("The import failed, so nothing was changed.".to_string());
        }
    };
    discard_pending_import(state, token);
    Ok(ApplyImportOutcome::Done(Box::new(ImportResultDto {
        counts,
        findings_permission,
        findings_tidied: import
            .findings
            .as_ref()
            .map_or(0, |_| import.findings_tidied),
        position: position.map(PositionPreviewDto::from),
    })))
}

/// Why an import that would go past a limit on notes was refused.
fn import_limit_message(limit: NoteLimit) -> String {
    match limit {
        NoteLimit::Count => format!(
            "Importing this file would give you more than {} notes, the most Gospel Getter \
             keeps, so nothing was changed.",
            grouped(db::notes::MAX_NOTES)
        ),
        NoteLimit::TotalText => format!(
            "Importing this file would take your notes past their total size limit ({} \
             characters), so nothing was changed.",
            grouped(db::notes::MAX_TOTAL_NOTE_CHARS)
        ),
    }
}

/// Forget the pending import, if it's still `token`.
pub fn discard_pending_import(state: &AppState, token: u64) {
    let mut pending = lock(&state.pending_import);
    if pending.as_ref().is_some_and(|p| p.token == token) {
        *pending = None;
    }
}

fn reader_data_dialog<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
) -> tauri_plugin_dialog::FileDialogBuilder<R> {
    use tauri_plugin_dialog::DialogExt;
    over_main_window(
        app,
        app.dialog().file().add_filter(
            "Gospel Getter bookmarks, highlights, notes and settings",
            &["json"],
        ),
    )
}

/// Export the reader's bookmarks, highlights, notes, reading position and
/// display preferences to a file they choose with the native save dialog.
#[tauri::command]
pub async fn export_reader_data<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: tauri::State<'_, AppState>,
    preferences: Preferences,
) -> Result<ExportOutcome, String> {
    if let Some(script) = state.bridge_script() {
        return export_reader_data_with(&state, preferences, |_| {
            std::future::ready(script.choose_file())
        })
        .await;
    }
    export_reader_data_with(&state, preferences, |suggested| {
        let dialog = reader_data_dialog(&app)
            .set_title("Export bookmarks, highlights, notes and settings")
            .set_file_name(suggested);
        run_dialog(move || dialog.blocking_save_file())
    })
    .await
}

/// Choose a file to import with the native open dialog, and preview it.
/// Changes nothing.
#[tauri::command]
pub async fn choose_import_file<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: tauri::State<'_, AppState>,
) -> Result<ImportChoice, String> {
    let chosen = match state.bridge_script() {
        Some(script) => script.choose_file(),
        None => {
            let dialog = reader_data_dialog(&app)
                .set_title("Import bookmarks, highlights, notes and settings");
            run_dialog(move || dialog.blocking_pick_file()).await
        }
    };
    let Some(path) = chosen? else {
        return Ok(ImportChoice::Cancelled);
    };
    prepare_import(&state, &path)
        .await
        .context("Failed to check import file")
        .map_err(failed(
            "The file couldn't be checked against your Bible data.",
        ))
}

/// Apply the previewed import (see `apply_pending_import`).
#[tauri::command]
pub async fn apply_import(
    state: tauri::State<'_, AppState>,
    token: u64,
    replace: bool,
    restore_position: bool,
    restore_findings_permission: bool,
) -> Result<ApplyImportOutcome, String> {
    apply_pending_import(
        &state,
        token,
        replace,
        restore_position,
        restore_findings_permission,
    )
    .await
}

/// Forget a previewed import the reader cancelled.
#[tauri::command]
pub fn cancel_import(state: tauri::State<'_, AppState>, token: u64) {
    discard_pending_import(&state, token);
}
