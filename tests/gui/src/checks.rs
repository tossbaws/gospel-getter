//! The checks, in the order a person would meet them: the app starts and
//! its page boots (1), and on a fresh install the welcome greets them (5);
//! the Leptos pieces mounted and the Content Security Policy blocked
//! nothing (2, judged at the end of the run); Export notes end to end,
//! from ☰ → Export data… → My notes (3), and that chooser itself, with the
//! Library's Notes tab left without a button (71);
//! the note editor editing and asking before discarding (6); the keyboard
//! shortcuts sheet (7); Export data… then Import data… to the preview (8);
//! the Library's Bookmarks, Highlights and Notes, each filled from the
//! reader, opening a row and removing one (14 to 16, `library`); search, a
//! reference gone to and a palette command run (17 to 19, `search`); the
//! book and chapter picker as a popover and as the sidebar, Random chapter,
//! its keyboard, and the sidebar keeping the reading place (20 to 24,
//! `picker`); a translation switch, Compare and reading mode (27 to 29),
//! and every Aa control (25, `display`); the header's popovers and panels:
//! one at a time, Escape's order, a click outside, the ☰ menu by keyboard,
//! About's Tab, G and the sidebar's button, and the window crossing 1200 px
//! (30 to 37, `surfaces`); the reader: the chapter's end, Compare's grid,
//! the chapter's lists, a cross-reference and the mouse's back and forward
//! buttons, Psalm 119 and Try again (38 to 43, `reader`); the selection
//! card: verses selected with the mouse and the card placed by them, Copy
//! and Copy as… read back from the clipboard, a bookmark, highlights and a
//! note from the card, a cross-reference read in it, and the Shift ghost
//! (46 to 52, `card`); the keyboard, and Aa's Single-key shortcuts
//! switched off and on (53 to 57 and 72, `keys`); margin notes in reading
//! mode: beside their verses,
//! the switch leaving the text where it was, the markers in a narrow
//! window, Psalm 119 with a note on every verse (60 to 63, `margin`);
//! notes beside the text "Always", outside reading mode, beside a text
//! that never moves, and S opening and closing split view (69, `beside`);
//! a long margin note's "more" opening it in place, over the note below it,
//! with no card, and the divider dragged (81, `margin_open`); a quotation
//! checked against its passage from the palette (82, `quotation`); the
//! Library's Notes tab searched (64, `notes`) and a note's Markdown and
//! references in the card, the Library and the margin, and Copy as
//! Markdown (66, `notes`); an AI-flagged finding saved by gospel-getter-cli
//! while the app runs, shown in the margin, opened and kept as the
//! reader's note (70, `findings`); two passages side by side, each pane
//! scrolling on its own and the keys scrolling the active one (75,
//! `split`), and as tabs on a narrow window and in reading mode, each
//! keeping its place (76, `split`), and Open beside from a cross-reference
//! preview, F6 switching panes (78, `split`); Skip to passage, by Tab and
//! Enter, in one pane and the second of two (83, `skip`);
//! the app opened again while it's open,
//! the second launch handing over and exiting (73, `instance`); and, last,
//! the plain-text fallback (44, `reader`);
//! screenshots in Chi Rho and Vellum (4, most taken by the other checks).
//! Then the app started again on the same data, keeping Aa's settings (26)
//! and the chapter's lists as left (45), at the verse the first session
//! left at the top (59, `place`), a second session, which quits with a
//! note being typed, offered back as a draft when the app is started once
//! more (65, `notes`); two passages side by side as the app quits, both
//! where they were when it's started again (77, `split`, in two sessions of
//! its own); and, in a last session on the GUI checks' test
//! build, the updater (9 to 13, `updates`), Skip this version on the banner
//! (79) and Go back to the previous version from About (80). Before any of it, with no
//! session, the app started on a database it can't open, saying why in a
//! native message and its log, and exiting with code 1 (74, `startup`).

mod beside;
mod card;
mod dialogs;
mod display;
mod exited;
mod findings;
mod instance;
mod keys;
mod library;
mod margin;
mod margin_open;
mod notes;
mod picker;
mod place;
mod quotation;
mod reader;
mod search;
mod skip;
mod split;
mod startup;
mod surfaces;
mod updates;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use thirtyfour::prelude::*;

use crate::config::Config;
use crate::native;
use crate::repeat::{Repeat, Runs};
use crate::report::{Check, Report, is_skip};
use crate::ui::{Ui, log_line};
use crate::update_server::UpdateServer;

/// How long the app's first-run search index build may take (3 to 4
/// seconds on a desktop; CI runners are slower).
const INDEX_BUILD: Duration = Duration::from_secs(60);

/// Asks the app, through the page's own IPC, whether its first-run search
/// index build has ended: `search` answers `unavailable` while it runs,
/// and after it failed ("couldn't be built"). Ready once it answers with
/// results, or says it failed (an app fault the check reports, and the
/// build no longer competes for the database). One call in flight at a
/// time; each poll reports the last answer. Read-only.
const INDEX_READY_JS: &str = "
    const s = window.__guiCheckIndex || (window.__guiCheckIndex = {});
    if (s.kind === 'text') return [true, 'ready'];
    if (s.kind === 'unavailable' && /couldn.t be built/.test(s.message || '')) return [true, 'failed: ' + s.message];
    if (!s.pending) {
        s.pending = true;
        window.__TAURI__.core.invoke('search', { query: 'beginning', translationCode: null, offset: 0 })
            .then((r) => { s.kind = r.kind; s.message = r.message || null; },
                  (e) => { s.kind = 'error'; s.message = String(e); })
            .finally(() => { s.pending = false; });
    }
    return [false, { kind: s.kind || 'asking', message: s.message || null }];
";

/// The note check 3 writes, and looks for in the exported file.
const NOTE_TEXT: &str = "gui-check smoke note: In the beginning";

/// Where the exported file goes, in the run's own folder.
const EXPORT_FILE: &str = "gui-check-notes.md";

/// The window's title, all session (D24; `src-tauri/src/window.rs`).
const TITLE: &str = "Gospel Getter";

/// The save dialog's title (`commands::export_notes`).
const SAVE_DIALOG_TITLE: &str = "Export notes";

/// Whether an element is shown: not hidden itself or inside something
/// hidden, and laid out. Prepended to the scripts below.
const VISIBLE_JS: &str = "const visible = (el) => !!el && !el.hidden && !el.closest('[hidden]') \
    && el.getClientRects().length > 0;";

/// A short description of an element, for logs and failures.
const DESCRIBE_JS: &str = "const describe = (el) => !el ? null : el.id ? '#' + el.id \
    : el.tagName.toLowerCase() + (el.className ? '.' + String(el.className).split(' ').join('.') : '') \
    + (el.textContent ? ' \"' + el.textContent.trim().slice(0, 30) + '\"' : '');";

/// Installs the `securitypolicyviolation` listener on the app's own page,
/// the moment WebDriver can first see it (the wait polls this). Not on
/// about:blank or an earlier document, whose listener would be lost.
const CSP_LISTENER_JS: &str = "
    const href = String(location.href);
    if (!/^(tauri:\\/\\/localhost|https?:\\/\\/tauri\\.localhost)/.test(href)) return [false, href];
    if (!window.__guiCheckCsp) {
        const seen = [];
        window.__guiCheckCsp = seen;
        document.addEventListener('securitypolicyviolation', (e) => seen.push(
            `${e.effectiveDirective} blocked ${e.blockedURI || '(inline)'} at ${e.sourceFile || '?'}:${e.lineNumber}`
            + (e.sample ? ` (${e.sample})` : '')));
        window.__guiCheckCspAt = document.readyState;
    }
    return [true, { href, readyState: window.__guiCheckCspAt }];
";

/// The screenshots check 4 asks for, by file name.
const SHOTS: [&str; 9] = [
    "1-reading-chi-rho.png",
    "2-export-dialog-chi-rho.png",
    "3-reading-vellum.png",
    "4-export-dialog-vellum.png",
    "5-welcome-vellum.png",
    "6-note-editor-chi-rho.png",
    "7-shortcuts-chi-rho.png",
    "8-import-preview-chi-rho.png",
    "9-translation-chi-rho.png",
];

/// ☰ → Export data…'s chooser (check 71), in Chi Rho (dark) and Vellum
/// (light).
const EXPORT_CHOICE_SHOTS: [&str; 2] = [
    "71-export-choice-chi-rho.png",
    "71-export-choice-vellum.png",
];

/// The import preview's screenshot: on Windows the native open dialog is
/// only seen to appear, so no preview opens there.
const IMPORT_SHOT: &str = SHOTS[7];

/// The screenshots taken so far, and why any is missing.
#[derive(Debug, Default)]
struct Shots {
    taken: Vec<(&'static str, Result<u64, String>)>,
}

impl Shots {
    fn note(&mut self, name: &'static str, outcome: Result<u64>) {
        self.taken
            .push((name, outcome.map_err(|e| format!("{e:#}"))));
    }

    fn verdict(&self, expected: &[&'static str]) -> Result<String> {
        let mut done = Vec::new();
        let mut missing = Vec::new();
        for &name in expected {
            match self.taken.iter().find(|(n, _)| *n == name) {
                Some((_, Ok(bytes))) => done.push(format!("{name} ({} KB)", bytes / 1024)),
                Some((_, Err(why))) => missing.push(format!("{name}: {why}")),
                None => missing.push(format!("{name}: not taken (an earlier step failed)")),
            }
        }
        if missing.is_empty() {
            Ok(format!("screenshots/ {}", done.join(", ")))
        } else {
            bail!("{}", missing.join("; "))
        }
    }
}

/// Everything the checks share.
struct Run<'a> {
    config: &'a Config,
    ui: Ui,
    shots: Shots,
}

pub async fn run(config: &Config, report: &mut Report) {
    let started = Instant::now();
    log_line(
        started,
        &format!(
            "budget {}s, step timeout {}s",
            config.budget.as_secs(),
            config.step_timeout.as_secs()
        ),
    );

    // The updater checks' own server, up before anything else: the app as
    // shipped (checks 1 to 8, 14 to 24) must ignore the test settings and send it
    // nothing.
    let server = start_update_server(config).await;
    if let Err(e) = &server {
        log_line(started, &format!("no updater checks: {e:#}"));
    }

    // A start-up that fails (74), first: no other app is running yet for it
    // to hand over to, and it never has a window, so no session.
    let failed_start = startup::startup_failure(config, started).await;
    report.record(Check::StartupFailure, failed_start).await;

    let (looks, saved, left_at) = shipped(config, report, started).await;
    display::restart(config, report, started, looks, saved, left_at).await;

    match server {
        Ok(server) => updates::run(config, report, started, &server).await,
        Err(e) => {
            report
                .fail_the_rest(&Check::UPDATER, &format!("{e:#}"))
                .await
        }
    }
    log_line(
        started,
        &format!("done in {:.1}s", started.elapsed().as_secs_f64()),
    );
}

/// The update server and the test build's first settings (a release
/// installer, checking that server), if the run has a test build.
async fn start_update_server(config: &Config) -> Result<UpdateServer> {
    let (Some(_), Some(settings)) = (&config.updater_app, &config.updater_settings) else {
        bail!(
            "not run: no GUI-check test build of the app (set GUI_CHECK_UPDATER_APP for \
             scripts/gui-check.sh: a build with the gui-test-updater feature)"
        );
    };
    let server = UpdateServer::start().await?;
    server.write_settings(settings, "self", false).await?;
    Ok(server)
}

/// Where the first session leaves the reader for check 59: what the app
/// saved (`save_reading_position`'s arguments), or why there's nothing.
type LeftAt = std::result::Result<Value, String>;

/// Checks 1 to 8, 14 to 25, 27 to 44, 46 to 57, 60 to 64 and 66, on the app as shipped;
/// what check 25 left, for check 26 (or why there's nothing), the chapter
/// the reader is left on, for check 58, and the verse, for check 59.
async fn shipped(
    config: &Config,
    report: &mut Report,
    started: Instant,
) -> (
    std::result::Result<display::Looks, String>,
    Option<String>,
    LeftAt,
) {
    // Check 1 starts with the session; without one nothing else can run.
    let driver = match start_session(config, &config.app, started).await {
        Ok(driver) => driver,
        Err(e) => {
            log_line(started, &format!("FAILED: {e:#}"));
            report.record(Check::Driver, Err(e)).await;
            report
                .fail_the_rest(&Check::SHIPPED, "not run: no WebDriver session (check 1)")
                .await;
            let why = "no WebDriver session (check 1)".to_owned();
            return (Err(why.clone()), None, Err(why));
        }
    };
    let mut looks = Err("the page did not boot (check 1)".to_owned());
    let mut saved = None;
    let mut left_at = Err("the page did not boot (check 1)".to_owned());
    let mut run = Run {
        config,
        ui: Ui::new(driver, started, config.budget, config.step_timeout),
        shots: Shots::default(),
    };

    // Before anything else, so it sees as much of the run as it can.
    let listener = run
        .ui
        .wait(
            "the app's page, to listen for CSP violations on it",
            CSP_LISTENER_JS,
        )
        .await;

    let boot = run.boot().await;
    let booted = boot.is_ok();
    report.record(Check::Driver, boot).await;
    if !booted {
        run.failure_screenshot(Check::Driver).await;
    }

    // The welcome is open over the page once boot is done: it goes first.
    if booted {
        let welcome = run.welcome().await;
        if welcome.is_err() {
            run.failure_screenshot(Check::Welcome).await;
        }
        report.record(Check::Welcome, welcome).await;
    }

    let mounted = run.leptos_mounted().await;

    if booted {
        let theme = run.expect_theme("chi-rho").await;
        let shot = match theme {
            Ok(()) => {
                run.ui
                    .screenshot(
                        "screenshot: reading view, Chi Rho",
                        &run.shot_path(SHOTS[0]),
                    )
                    .await
            }
            Err(e) => Err(e),
        };
        run.shots.note(SHOTS[0], shot);
        if let Err(e) = run.translation_screenshot().await {
            run.failure_screenshot(Check::Screenshots).await;
            if !run.shots.taken.iter().any(|(n, _)| *n == SHOTS[8]) {
                run.shots.note(SHOTS[8], Err(anyhow::anyhow!("{e:#}")));
            }
        }

        let export = run.export_notes().await;
        if export.is_err() {
            run.failure_screenshot(Check::ExportNotes).await;
        }
        report.record(Check::ExportNotes, export).await;

        let choice = run.export_choice().await;
        if choice.is_err() {
            run.failure_screenshot(Check::ExportChoice).await;
        }
        report.record(Check::ExportChoice, choice).await;

        let editor = run.note_editor().await;
        if editor.is_err() {
            run.failure_screenshot(Check::NoteEditor).await;
        }
        report.record(Check::NoteEditor, editor).await;

        let sheet = run.shortcuts().await;
        if sheet.is_err() {
            run.failure_screenshot(Check::Shortcuts).await;
        }
        report.record(Check::Shortcuts, sheet).await;

        let import = run.import_preview().await;
        if import.is_err() {
            run.failure_screenshot(Check::ImportPreview).await;
        }
        report.record(Check::ImportPreview, import).await;

        // Each check once, or as many times in a row as GUI_CHECK_REPEAT
        // asks (`Run::repeated`).
        macro_rules! checked {
            ($check:ident, $method:ident) => {
                (
                    Check::$check,
                    run.repeated(Check::$check, async |r| r.$method().await)
                        .await,
                )
            };
        }
        let ran = [
            checked!(LibraryBookmarks, library_bookmarks),
            checked!(LibraryHighlights, library_highlights),
            checked!(LibraryNotes, library_notes),
            checked!(Search, search_word),
            checked!(SearchGoTo, search_go_to),
            checked!(PaletteCommand, palette_command),
            checked!(PickerPopover, picker_popover),
            checked!(PickerSidebar, picker_sidebar),
            checked!(RandomChapter, random_chapter),
            checked!(PickerKeyboard, picker_keyboard),
            checked!(SidebarPlace, sidebar_reading_place),
            checked!(TranslationSwitch, translation_switch),
            checked!(Compare, compare),
            checked!(ReadingMode, reading_mode),
            checked!(OnePanel, one_panel),
            checked!(EscapeChain, escape_chain),
            checked!(OutsideClick, outside_click),
            checked!(MenuKeyboard, menu_keyboard),
            checked!(AboutTrap, about_trap),
            checked!(GSidebar, g_and_sidebar),
            checked!(ResizePlace, resize_reading_place),
            checked!(ScrollThenResize, scroll_then_resize),
            checked!(ChapterSteps, chapter_steps),
            checked!(CompareGrid, compare_grid),
            checked!(Disclosures, disclosures),
            checked!(BackForward, back_forward),
            checked!(BarHistory, bar_history),
            checked!(BarChapters, bar_chapters),
            checked!(LongChapter, long_chapter),
            checked!(TryAgain, try_again),
            checked!(SelectVerses, select_verses),
            checked!(CopyFormats, copy_formats),
            checked!(CardBookmark, card_bookmark),
            checked!(CardHighlight, card_highlight),
            checked!(CardNote, card_note),
            checked!(XrefPreview, xref_preview),
            checked!(ShiftGhost, shift_ghost),
            checked!(KeyTurns, key_turns),
            checked!(KeySelection, key_selection),
            checked!(KeyCopy, key_copy),
            checked!(KeyHistoryNote, key_history_note),
            checked!(PalettePageCommands, palette_page_commands),
            checked!(Quotation, check_quotation),
            checked!(SplitPanes, split_panes),
            checked!(SplitTabs, split_tabs),
            checked!(OpenBeside, open_beside),
            checked!(SkipToPassage, skip_to_passage),
            checked!(MarginOpen, margin_open),
            checked!(SingleKeys, single_key_switch),
        ];
        if let Some(check) = config.repeat.map(Repeat::check)
            && !split::repeats_itself(check)
            && !ran.iter().any(|(c, _)| *c == check)
        {
            run.ui.log(&format!(
                "GUI_CHECK_REPEAT: check {} {} isn't one of this session's repeatable checks, so it ran once",
                check.number(),
                check.name()
            ));
        }
        for (check, result) in ran {
            // A skip (the sidebar's checks, on a window that can't be made
            // wide enough on Windows) is no failure: no screenshot.
            if result.as_ref().is_err_and(|e| !is_skip(e)) {
                run.failure_screenshot(check).await;
            }
            report.record(check, result).await;
        }
        // Single-key shortcuts back on (72 turns them off), whatever
        // happened, after its failure screenshot.
        if let Err(e) = run.single_keys_clean_up().await {
            log_line(
                started,
                &format!("putting things back after the single-key check failed: {e:#}"),
            );
        }
        // Margin notes (60 to 63), on notes of their own, deleted after.
        let mut margin_left = margin::MarginLeft::default();
        for check in [
            Check::MarginNotes,
            Check::MarginSwitch,
            Check::MarginNarrow,
            Check::MarginPsalm119,
        ] {
            let result = match check {
                Check::MarginNotes => run.margin_notes(&mut margin_left).await,
                Check::MarginSwitch => run.margin_switch().await,
                Check::MarginNarrow => run.margin_narrow().await,
                _ => run.margin_psalm_119(&mut margin_left).await,
            };
            if result.is_err() {
                run.failure_screenshot(check).await;
            }
            report.record(check, result).await;
        }
        if let Err(e) = run.margin_clean_up(&margin_left).await {
            log_line(
                started,
                &format!("putting things back after the margin checks failed: {e:#}"),
            );
        }
        // Notes beside the text, "Always", and S (69), on notes of its own,
        // deleted after.
        let beside = run.notes_beside().await;
        if beside.is_err() {
            run.failure_screenshot(Check::NotesBeside).await;
        }
        report.record(Check::NotesBeside, beside).await;
        // The Notes tab's search (64), on notes of its own, deleted after.
        let search = run.notes_search().await;
        if search.is_err() {
            run.failure_screenshot(Check::NotesSearch).await;
        }
        report.record(Check::NotesSearch, search).await;
        // A note's Markdown and references (66), on a note of its own.
        let markdown = run.note_markdown().await;
        if markdown.is_err() {
            run.failure_screenshot(Check::NoteMarkdown).await;
        }
        report.record(Check::NoteMarkdown, markdown).await;
        // An AI finding (70), saved by the CLI, removed after.
        let findings = run.ai_findings().await;
        if findings.is_err() {
            run.failure_screenshot(Check::AiFindings).await;
        }
        if let Err(e) = run.ai_findings_clean_up().await {
            log_line(
                started,
                &format!("putting things back after the AI findings check failed: {e:#}"),
            );
        }
        report.record(Check::AiFindings, findings).await;
        // The app opened again while it's open (73): the second launch
        // hands over and exits.
        let second = run.second_launch().await;
        if second.is_err() {
            run.failure_screenshot(Check::SecondLaunch).await;
        }
        report.record(Check::SecondLaunch, second).await;

        if let Err(e) = run.vellum_screenshots().await {
            run.failure_screenshot(Check::Screenshots).await;
            for name in SHOTS[2..4].iter().chain(&EXPORT_CHOICE_SHOTS[1..]) {
                if !run.shots.taken.iter().any(|(n, _)| n == name) {
                    run.shots.note(name, Err(anyhow::anyhow!("{e:#}")));
                }
            }
        }
        // Every Aa control, ending in the look check 26 looks for after
        // the restart.
        let controls = run.aa_controls().await;
        if controls.is_err() {
            run.failure_screenshot(Check::AaControls).await;
        }
        let (controls, left) = match controls {
            Ok((said, left)) => (Ok(said), Ok(left)),
            Err(e) => {
                let why = format!("check 25 failed: {e:#}");
                (Err(e), Err(why))
            }
        };
        looks = left;
        report.record(Check::AaControls, controls).await;
        // The verse the reader is left at, the second session's check 59.
        left_at = run.leave_at_verse().await.map_err(|e| format!("{e:#}"));
        // The chapter the reader is left on: the second session starts
        // there (check 58).
        saved = run
            .ui
            .js(
                "const h = document.querySelector('.chapter-main .chapter-heading'); return h ? h.textContent.trim() : null;",
                Vec::new(),
            )
            .await
            .ok()
            .and_then(|h| h.as_str().map(str::to_owned));
        // Last: it leaves the page showing the fallback.
        let plain = run.plain_text_fallback().await;
        if plain.is_err() {
            run.failure_screenshot(Check::PlainText).await;
        }
        report.record(Check::PlainText, plain).await;
        let expected: Vec<&'static str> = SHOTS
            .into_iter()
            .filter(|name| config.xvfb.is_some() || *name != IMPORT_SHOT)
            .chain(EXPORT_CHOICE_SHOTS)
            .chain(library::LIBRARY_SHOTS)
            .chain(search::SEARCH_SHOTS)
            // The sidebar's, only where the window can be wide enough for
            // it (not the Windows runner's screen; see `picker`).
            .chain(
                picker::PICKER_SHOTS
                    .into_iter()
                    .filter(|name| config.xvfb.is_some() || !name.starts_with("21-")),
            )
            .chain(display::DISPLAY_SHOTS)
            .chain(reader::READER_SHOTS)
            .chain(card::CARD_SHOTS)
            .chain(keys::KEYS_SHOTS)
            .chain(keys::SINGLE_KEYS_SHOTS)
            // The margin's own, only where there's room for it (not the
            // Windows runner's screen; see `margin`); its markers' anywhere.
            .chain(
                margin::MARGIN_SHOTS
                    .into_iter()
                    .filter(|name| config.xvfb.is_some() || !name.starts_with("60-")),
            )
            .chain(beside::BESIDE_SHOTS)
            .chain(margin_open::MARGIN_OPEN_SHOTS)
            .chain(quotation::QUOTATION_SHOTS)
            .chain(notes::NOTES_SHOTS)
            // The margin's, only where there's room for it, as check 60's.
            .chain(
                notes::MARKDOWN_SHOTS
                    .into_iter()
                    .filter(|name| config.xvfb.is_some() || !name.contains("-margin-")),
            )
            // The popover on a narrow window, only where the window can be
            // wide enough first (check 36).
            .chain(surfaces::SURFACES_SHOTS.into_iter().filter(|name| {
                config.xvfb.is_some() || !name.starts_with("36-picker-popover-narrow-chi-rho")
            }))
            .collect();
        report
            .record(Check::Screenshots, run.shots.verdict(&expected))
            .await;
    }

    let csp = run.csp_verdict(listener, mounted).await;
    report.record(Check::Csp, csp).await;
    report
        .fail_the_rest(&Check::SHIPPED, "not run: the page did not boot (check 1)")
        .await;

    log_line(started, "close the app (end the WebDriver session)");
    exited::closed_first(run.config, started).await;
    let driver = run.ui.into_driver();
    match tokio::time::timeout(Duration::from_secs(10), driver.quit()).await {
        Ok(Ok(())) => log_line(started, "session ended, app closed"),
        Ok(Err(e)) => log_line(started, &format!("ending the session failed: {e}")),
        Err(_) => log_line(started, "ending the session timed out after 10s"),
    }
    (looks, saved, left_at)
}

/// Starts `app` through tauri-driver: a WebDriver session whose browser
/// is the app. First, every app started before has exited (Windows; see
/// `exited`): the app is one at a time, and would otherwise hand over to
/// one still running and exit. A start-up Edge WebDriver reports as the
/// app's browser exiting ([`start_tried_again`]) is tried once more, once
/// every app started so far, the failed try's too, has exited; any other
/// failure, or a second, fails as it is.
async fn start_session(config: &Config, app: &str, started: Instant) -> Result<WebDriver> {
    match start_session_once(config, app, started).await {
        Err(first) if start_tried_again(&format!("{first:#}")) => {
            log_line(
                started,
                &format!(
                    "  the session didn't start: {first:#}; trying once more, once the app that \
                     try started has exited"
                ),
            );
            start_session_once(config, app, started).await.context(
                "a second try, after the first failed as the app's browser exited (see steps.log)",
            )
        }
        session => session,
    }
}

/// Whether a session that didn't start is tried once more: only when Edge
/// WebDriver says the browser it started, the app's WebView2, exited
/// during start-up ("session not created: Chrome instance exited", run
/// 42741590422, on the updater checks' test build), which a moment's race
/// with the app before it can cause. Not a timeout, nor any other refusal.
fn start_tried_again(error: &str) -> bool {
    error.contains("session not created") && error.contains("instance exited")
}

/// One try at [`start_session`].
async fn start_session_once(config: &Config, app: &str, started: Instant) -> Result<WebDriver> {
    exited::earlier_apps_exited(config, started).await?;
    log_line(
        started,
        &format!("start the app through tauri-driver ({app})"),
    );
    let mut caps = Capabilities::new();
    caps.set("tauri:options", json!({ "application": app }))?;
    let limit = config.session_timeout.min(config.budget);
    let session = WebDriver::builder(config.webdriver_url.as_str(), caps).request_timeout(limit);
    let driver = tokio::time::timeout(limit, session)
        .await
        .with_context(|| {
            format!(
                "starting the app through tauri-driver timed out after {}s",
                limit.as_secs()
            )
        })?
        .context("tauri-driver could not start a session on the app")?;
    log_line(started, "  ok: session started");
    Ok(driver)
}

impl Run<'_> {
    fn shot_path(&self, name: &str) -> PathBuf {
        self.config.out_dir.join("screenshots").join(name)
    }

    /// `check`, as `once` runs it: once, or as many times in a row as
    /// GUI_CHECK_REPEAT asks, each run's result in steps.log and a failed
    /// run's screenshots taken as it fails (`fail-52-shift-ghost-run-7.png`);
    /// its result counts the runs (`repeat::Runs`).
    async fn repeated(
        &mut self,
        check: Check,
        mut once: impl AsyncFnMut(&mut Self) -> Result<String>,
    ) -> Result<String> {
        let times = Repeat::times_for(self.config.repeat, check);
        if times == 1 {
            return once(self).await;
        }
        let mut runs = Runs::default();
        for n in 1..=times {
            let result = once(self).await;
            let failed = result.as_ref().is_err_and(|e| !is_skip(e));
            let line = runs.add(n, times, result);
            self.ui.log(&format!(
                "check {} {}, {line}",
                check.number(),
                check.name()
            ));
            if failed {
                self.failure_screenshots(&format!(
                    "fail-{}-{}-run-{n}",
                    check.number(),
                    check.name()
                ))
                .await;
            }
        }
        runs.verdict()
    }

    /// A screenshot of how things looked when `check` failed, if one can
    /// still be taken.
    async fn failure_screenshot(&self, check: Check) {
        self.failure_screenshots(&format!("fail-{}-{}", check.number(), check.name()))
            .await;
    }

    /// The failure screenshots, named from `stem`: the page's, and on
    /// Linux the whole private display's.
    async fn failure_screenshots(&self, stem: &str) {
        let name = format!("{stem}.png");
        if let Err(e) = self
            .ui
            .screenshot(
                &format!("failure screenshot {name}"),
                &self.shot_path(&name),
            )
            .await
        {
            self.ui.log(&format!("no failure screenshot: {e:#}"));
        }
        // Linux: the whole private display too, native dialogs and all.
        if let Some(xvfb) = &self.config.xvfb {
            let name = format!("{stem}-display.png");
            let path = self.shot_path(&name);
            match tokio::time::timeout(Duration::from_secs(10), xvfb.screenshot_root(&path)).await {
                Ok(Ok(())) => self.ui.log(&format!("display screenshot {name}")),
                Ok(Err(e)) => self.ui.log(&format!("no display screenshot: {e:#}")),
                Err(_) => self.ui.log("no display screenshot: timed out"),
            }
        }
    }

    /// Check 1: the page booted: the chapter heading is shown, the
    /// reference button says it, the window is titled "Gospel Getter" (on
    /// Linux, the native X window too), and boot ran to the end (a fresh
    /// install's welcome is up; check 5 takes it from there).
    async fn boot(&self) -> Result<String> {
        let ui = &self.ui;
        let seen = ui
            .wait(
                "the chapter heading, the reference, and the app's name as the title",
                &format!(
                    "const heading = document.querySelector('.chapter-main .chapter-heading');
                     const reference = (document.getElementById('ref-text') || {{}}).textContent || '';
                     const text = heading ? heading.textContent.trim() : '';
                     const ok = !!text && !!reference && reference.startsWith(text)
                         && document.title === '{TITLE}';
                     return [ok, {{ heading: text, reference, title: document.title, href: String(location.href) }}];"
                ),
            )
            .await?;
        let heading = seen["heading"].as_str().unwrap_or_default().to_owned();
        let window = self.window_titled().await?;

        // The welcome is the Rust pieces' (ui-leptos), which may load just
        // after the page: its overlay may not exist yet.
        ui.wait(
            "boot to finish (a fresh install shows the welcome)",
            &format!(
                "{VISIBLE_JS} const overlay = document.getElementById('welcome-overlay');
                 return [visible(document.getElementById('welcome-panel')),
                     {{ welcome: overlay ? (overlay.hidden ? 'hidden' : 'shown') : 'not loaded yet' }}];"
            ),
        )
        .await?;

        Ok(format!(
            "session on {}; heading \"{heading}\"; {window}; boot finished (the first-run welcome is up)",
            seen["href"].as_str().unwrap_or("?")
        ))
    }

    /// The native window is titled [`TITLE`]: on Linux, the X window on
    /// the private display (waited for: it's mapped just after the page
    /// boots); on Windows, WebDriver's title, as the native one isn't read
    /// there.
    async fn window_titled(&self) -> Result<String> {
        let ui = &self.ui;
        match &self.config.xvfb {
            Some(xvfb) => {
                let xvfb = xvfb.clone();
                ui.step(
                    "the native window to be titled \"Gospel Getter\" (on the private display)",
                    async move {
                        loop {
                            let windows = xvfb.windows_named(TITLE).await?;
                            if windows.iter().any(|(_, name)| name == TITLE) {
                                return Ok(format!("X window \"{TITLE}\" on {}", xvfb.display()));
                            }
                            tokio::time::sleep(Duration::from_millis(100)).await;
                        }
                    },
                )
                .await
            }
            None => {
                let driver_title = ui.driver().title().await?;
                if driver_title != TITLE {
                    bail!("WebDriver's title is {driver_title:?}, not {TITLE:?}");
                }
                Ok(format!(
                    "title \"{driver_title}\" (WebDriver; the native window title isn't read on Windows)"
                ))
            }
        }
    }

    /// Check 2's first half: the Leptos pieces mounted their dialogs (all
    /// closed by now).
    async fn leptos_mounted(&self) -> Result<String> {
        self.ui
            .wait(
                "the Leptos pieces to mount their six dialogs",
                "const ids = ['export-choice-overlay', 'export-notes-overlay', 'shortcuts-overlay', 'welcome-overlay', 'import-overlay', 'note-overlay'];
                 const state = Object.fromEntries(ids.map((id) => {
                     const el = document.getElementById(id);
                     return [id, el ? (el.hidden ? 'closed' : 'open') : 'missing'];
                 }));
                 return [Object.values(state).every((s) => s === 'closed'), state];",
            )
            .await?;
        Ok("the Leptos pieces mounted their six dialogs (#export-choice-overlay, #export-notes-overlay, \
            #shortcuts-overlay, #welcome-overlay, #import-overlay, #note-overlay; all closed)"
            .to_owned())
    }

    /// Check 2: the Leptos piece mounted and no CSP violation was reported
    /// on the page, from the listener's install to the end of the run.
    async fn csp_verdict(
        &self,
        listener: Result<Value>,
        mounted: Result<String>,
    ) -> Result<String> {
        let installed = listener.context("the CSP listener could not be installed")?;
        let mounted = mounted?;
        let seen = self
            .ui
            .step("read the CSP violations the page reported", async {
                self.ui
                    .js(
                        "return window.__guiCheckCsp ? { violations: window.__guiCheckCsp } : null;",
                        Vec::new(),
                    )
                    .await
            })
            .await?;
        if seen.is_null() {
            bail!(
                "the CSP listener is gone: the page reloaded during the run, so violations before that aren't known"
            );
        }
        let violations: Vec<String> = seen["violations"]
            .as_array()
            .map(|v| {
                v.iter()
                    .map(|x| x.as_str().unwrap_or_default().to_owned())
                    .collect()
            })
            .unwrap_or_default();
        if !violations.is_empty() {
            bail!(
                "{} CSP violation(s): {}",
                violations.len(),
                violations.join(" | ")
            );
        }
        Ok(format!(
            "{mounted}; no CSP violations reported from the listener's install (document readyState \"{}\") \
             to the end of the run",
            installed["readyState"].as_str().unwrap_or("?")
        ))
    }

    /// Fails unless the page shows `theme` (Chi Rho is the default, so it
    /// has no data-theme attribute).
    async fn expect_theme(&self, theme: &str) -> Result<()> {
        self.ui
            .wait_with(
                &format!("the {theme} theme to be on"),
                "const want = arguments[0];
                 const select = document.getElementById('theme-select').value;
                 const attr = document.documentElement.dataset.theme || null;
                 return [select === want && attr === (want === 'chi-rho' ? null : want), { select, attr }];",
                vec![json!(theme)],
            )
            .await?;
        Ok(())
    }

    /// Opens the Library at its Notes tab, if it isn't already.
    async fn open_library_notes(&self) -> Result<()> {
        let ui = &self.ui;
        let open = ui
            .js(
                "return !document.getElementById('library-panel').hidden;",
                Vec::new(),
            )
            .await?;
        if open != Value::Bool(true) {
            ui.click("open the Library", "#library-toggle").await?;
            ui.wait(
                "the Library to show",
                &format!(
                    "{VISIBLE_JS} return [visible(document.getElementById('library-panel')), null];"
                ),
            )
            .await?;
            // Opened, it moves focus to its tab once it has slid in, as
            // `library_tab` waits for: not later, onto a dialog opened
            // from it meanwhile.
            ui.settled("the Library to finish sliding in").await?;
        }
        ui.click("the Library's Notes tab", "#library-tab-notes")
            .await?;
        ui.wait(
            "the Notes tab to show, its search on (there are notes)",
            &format!(
                "{VISIBLE_JS} const search = document.getElementById('note-search');
                 return [visible(search) && !search.disabled,
                     {{ shown: visible(search), disabled: search && search.disabled }}];"
            ),
        )
        .await?;
        Ok(())
    }

    /// ☰ → Export data…, and waits for its chooser: Export, Everything
    /// (backup) and My notes, both enabled (there are notes by now), focus
    /// on Everything. What it shows.
    async fn open_export_chooser(&self) -> Result<Value> {
        self.open_menu().await?;
        let ui = &self.ui;
        ui.click("click Export data…", "#export-data-btn").await?;
        ui.wait(
            "the export chooser to show, focus on Everything, both choices enabled",
            &format!(
                "{VISIBLE_JS} {DESCRIBE_JS}
                 const panel = document.getElementById('export-choice-panel');
                 const all = document.getElementById('export-choice-everything');
                 const notes = document.getElementById('export-choice-notes');
                 const said = (el) => ['name', 'line'].map((part) =>
                     (document.getElementById(el.id + '-' + part) || {{}}).textContent);
                 return [visible(panel) && visible(all) && visible(notes) && !all.disabled && !notes.disabled
                         && document.activeElement === all,
                     {{ title: (document.getElementById('export-choice-title') || {{}}).textContent,
                        everything: said(all), notes: said(notes),
                        menu: visible(document.getElementById('app-menu')),
                        focus: describe(document.activeElement) }}];"
            ),
        )
        .await
    }

    /// The chooser's My notes, and waits for the Export notes dialog, with
    /// focus in it.
    async fn choose_my_notes(&self) -> Result<Value> {
        let ui = &self.ui;
        ui.click("click My notes", "#export-choice-notes").await?;
        ui.wait(
            "the Export notes dialog to show, with focus inside it",
            &format!(
                "{VISIBLE_JS} {DESCRIBE_JS}
                 const panel = document.getElementById('export-notes-panel');
                 const confirm = document.getElementById('export-notes-confirm');
                 return [visible(panel) && panel.contains(document.activeElement) && !confirm.disabled,
                     {{ title: (document.getElementById('export-notes-title') || {{}}).textContent,
                        count: (document.getElementById('export-notes-count') || {{}}).textContent,
                        focus: describe(document.activeElement) }}];"
            ),
        )
        .await
    }

    /// ☰ → Export data… → My notes: the Export notes dialog, focus in it.
    async fn open_export_dialog(&self) -> Result<Value> {
        self.open_export_chooser().await?;
        self.choose_my_notes().await
    }

    /// Escape closes the dialog and focus goes back to ☰, where it was
    /// asked for from.
    async fn escape_export_dialog(&self) -> Result<()> {
        let ui = &self.ui;
        ui.press("press Escape in the dialog", Key::Escape).await?;
        ui.wait(
            "the dialog to close, focus back on ☰ (#menu-toggle)",
            &format!(
                "{DESCRIBE_JS}
                 const overlay = document.getElementById('export-notes-overlay');
                 return [overlay.hidden && document.activeElement && document.activeElement.id === 'menu-toggle',
                     {{ hidden: overlay.hidden, focus: describe(document.activeElement) }}];"
            ),
        )
        .await?;
        Ok(())
    }

    /// Check 3: a note added through the page, then exported through the
    /// dialog and the native save dialog.
    async fn export_notes(&mut self) -> Result<String> {
        let mut said = Vec::new();

        // A note on the first verse: select it, N, type, Save. Not until
        // the app has built its search index, which a fresh install does
        // in the background on its first start: a note saved meanwhile
        // fails ("database is locked").
        let index = {
            let ui = &self.ui;
            let index = ui
                .wait_within(
                    "the first-run search index build to end (asked through the page's IPC)",
                    INDEX_READY_JS,
                    Vec::new(),
                    Some(INDEX_BUILD),
                )
                .await?;
            let verse = ".chapter-main .verse[data-translation][data-verse=\"1\"]";
            ui.click("select verse 1", verse).await?;
            ui.wait(
                "verse 1 to be selected",
                "const v = document.querySelector('.chapter-main .verse[data-translation][data-verse=\"1\"]');
                 return [!!v && v.classList.contains('verse-selected'), null];",
            )
            .await?;
            ui.press("press N (write a note)", "n").await?;
            ui.wait(
                "the note dialog to show, focus in its text box",
                &format!(
                    "{VISIBLE_JS} {DESCRIBE_JS}
                     return [visible(document.getElementById('note-panel'))
                         && document.activeElement && document.activeElement.id === 'note-input',
                         {{ title: document.getElementById('note-title').textContent,
                            focus: describe(document.activeElement) }}];"
                ),
            )
            .await?;
            ui.type_into("type the note", "#note-input", NOTE_TEXT)
                .await?;
            ui.wait(
                "Save to be enabled",
                "return [!document.getElementById('note-save').disabled, null];",
            )
            .await?;
            ui.click("click Save", "#note-save").await?;
            ui.wait(
                "the note dialog to close",
                "return [document.getElementById('note-overlay').hidden, null];",
            )
            .await?;
            index
        };
        said.push(match index.as_str() {
            Some(failed) if failed.starts_with("failed") => format!(
                "note added (verse 1, N, Save) after the first-run search index build ended; THE APP'S \
                 INDEX BUILD FAILED ({failed}), an app fault outside this check"
            ),
            _ => "note added (verse 1, N, Save, after the first-run search index build)".to_owned(),
        });

        let shown = self.open_export_dialog().await?;
        said.push(format!(
            "dialog opened from ☰ → Export data… → My notes (\"{}\", \"{}\")",
            shown["title"].as_str().unwrap_or_default(),
            shown["count"].as_str().unwrap_or_default().trim()
        ));
        let theme = self.expect_theme("chi-rho").await;
        let shot = match theme {
            Ok(()) => {
                self.ui
                    .screenshot(
                        "screenshot: Export notes dialog, Chi Rho",
                        &self.shot_path(SHOTS[1]),
                    )
                    .await
            }
            Err(e) => Err(e),
        };
        self.shots.note(SHOTS[1], shot);

        self.escape_export_dialog().await?;
        said.push("Escape closed it, focus back on ☰ (#menu-toggle)".to_owned());

        self.open_export_dialog().await?;
        said.push(self.tab_cycle().await?);

        // Export…: the dialog closes and the native save dialog opens.
        let ui = &self.ui;
        ui.click("click Export…", "#export-notes-confirm").await?;
        ui.wait(
            "the Export notes dialog to close for the save dialog",
            "return [document.getElementById('export-notes-overlay').hidden, null];",
        )
        .await?;

        match &self.config.xvfb {
            Some(xvfb) => {
                let window = ui
                    .step(
                        "the GTK save dialog to appear on the private display",
                        async {
                            loop {
                                let windows = xvfb.windows_named(SAVE_DIALOG_TITLE).await?;
                                if let Some((id, _)) =
                                    windows.iter().find(|(_, name)| name == SAVE_DIALOG_TITLE)
                                {
                                    return Ok(id.clone());
                                }
                                tokio::time::sleep(Duration::from_millis(100)).await;
                            }
                        },
                    )
                    .await?;
                let path = self.config.export_dir.join(EXPORT_FILE);
                ui.step(
                    "type the file's path into the save dialog and press Enter (xdotool)",
                    async { xvfb.save_as(&window, &path).await },
                )
                .await?;
                let bytes = ui
                    .step("the exported file, with the note in it", async {
                        loop {
                            if let Ok(text) = tokio::fs::read_to_string(&path).await
                                && text.contains(NOTE_TEXT)
                            {
                                return Ok(text.len());
                            }
                            tokio::time::sleep(Duration::from_millis(100)).await;
                        }
                    })
                    .await?;
                let toast = ui
                    .wait(
                        "the toast \"Exported 1 note\"",
                        "const toast = document.getElementById('data-status');
                         const text = toast.textContent;
                         return [text.startsWith('Exported 1 note') && !toast.classList.contains('is-hidden')
                             && !toast.classList.contains('is-error'), text];",
                    )
                    .await?;
                ui.step("the save dialog to be gone", async {
                    while !xvfb.windows_named(SAVE_DIALOG_TITLE).await?.is_empty() {
                        tokio::time::sleep(Duration::from_millis(100)).await;
                    }
                    Ok(())
                })
                .await?;
                said.push(format!(
                    "GTK save dialog on {} took the path from xdotool; {EXPORT_FILE} has the note ({bytes} bytes); \
                     toast \"{}\"",
                    xvfb.display(),
                    toast.as_str().unwrap_or_default()
                ));
            }
            None => {
                let limit = self.config.step_timeout;
                let class = ui
                    .step(
                        "the save dialog to appear (UI Automation), then close it",
                        async {
                            native::windows_find_and_close(
                                SAVE_DIALOG_TITLE,
                                limit,
                                &self.config.export_dir,
                            )
                            .await
                        },
                    )
                    .await?;
                said.push(format!(
                    "the native save dialog appeared (window class {class}) and was closed; \
                     on Windows the check stops there"
                ));
            }
        }
        Ok(said.join("; "))
    }

    /// Check 71: ☰ → Export data… is the one place to export (D20). Its
    /// chooser says Export, with Everything (backup) and My notes, each
    /// with its line, both enabled once there's a note (check 3's); ↓ moves
    /// between them and Escape closes it, focus back on ☰. The Library's
    /// Notes tab has no Export notes… button any more: its search box is
    /// alone, across the tab. The Library is left open there, as check 3
    /// left it before, for check 6.
    async fn export_choice(&mut self) -> Result<String> {
        let shown = self.open_export_chooser().await?;
        let expected = json!({
            "title": "Export",
            "everything": [
                "Everything (backup)",
                "Bookmarks, highlights, notes, findings and settings, to restore later"
            ],
            "notes": ["My notes", "Choose notes and a layout, then save or print"],
        });
        for key in ["title", "everything", "notes"] {
            if shown[key] != expected[key] {
                bail!(
                    "the chooser's {key} is {}, not {}",
                    shown[key],
                    expected[key]
                );
            }
        }
        if shown["menu"] != Value::Bool(false) {
            bail!("the ☰ menu stayed open behind the chooser: {shown}");
        }
        let theme = self.expect_theme("chi-rho").await;
        let shot = match theme {
            Ok(()) => {
                self.ui
                    .screenshot(
                        "screenshot: the export chooser, Chi Rho",
                        &self.shot_path(EXPORT_CHOICE_SHOTS[0]),
                    )
                    .await
            }
            Err(e) => Err(e),
        };
        self.shots.note(EXPORT_CHOICE_SHOTS[0], shot);

        let ui = &self.ui;
        ui.press("press ↓ (to My notes)", Key::Down).await?;
        ui.wait(
            "focus on My notes",
            &format!(
                "{DESCRIBE_JS} const active = document.activeElement;
                 return [!!active && active.id === 'export-choice-notes', describe(active)];"
            ),
        )
        .await?;
        ui.press("press Escape in the chooser", Key::Escape).await?;
        ui.wait(
            "the chooser to close, focus back on ☰ (#menu-toggle)",
            &format!(
                "{DESCRIBE_JS}
                 const overlay = document.getElementById('export-choice-overlay');
                 return [overlay.hidden && !!document.activeElement && document.activeElement.id === 'menu-toggle',
                     {{ hidden: overlay.hidden, focus: describe(document.activeElement) }}];"
            ),
        )
        .await?;

        self.open_library_notes().await?;
        let ui = &self.ui;
        let tab = ui
            .wait(
                "the Notes tab without Export notes…, its search box across it",
                &format!(
                    "{VISIBLE_JS}
                     const tools = document.querySelector('#library-notes .note-tools');
                     const search = document.getElementById('note-search');
                     const button = document.getElementById('export-notes-btn');
                     const width = (el) => el ? Math.round(el.getBoundingClientRect().width) : null;
                     return [!button && !!tools && tools.children.length === 1 && visible(search)
                             && Math.abs(width(search) - width(tools)) <= 1,
                         {{ button: !!button, children: tools ? tools.children.length : null,
                            search: width(search), tools: width(tools) }}];"
                ),
            )
            .await?;
        Ok(format!(
            "☰ → Export data… opened the chooser (\"Export\": Everything (backup) and My notes, each with \
             its line, both enabled), the menu closed behind it, focus on Everything; ↓ went to My notes; \
             Escape closed it, focus back on ☰; the Library's Notes tab has no Export notes… button, its \
             search box alone and {}px across",
            tab["search"]
        ))
    }

    /// Tab, pressed once more than the dialog has controls, keeps focus
    /// inside the dialog and comes back round.
    async fn tab_cycle(&self) -> Result<String> {
        let ui = &self.ui;
        let state = format!(
            "{DESCRIBE_JS}
             const panel = document.getElementById('export-notes-panel');
             const controls = [...panel.querySelectorAll('button, input, select, textarea, a[href], [tabindex]')]
                 .filter((el) => !el.disabled && el.tabIndex >= 0 && el.getClientRects().length > 0);
             return {{ inside: panel.contains(document.activeElement), focus: describe(document.activeElement),
                       controls: controls.length }};"
        );
        let start = ui.js(&state, Vec::new()).await?;
        let controls = start["controls"].as_u64().unwrap_or(0);
        if controls < 2 {
            bail!("the dialog has {controls} focusable control(s); expected several");
        }
        let mut focus = vec![start["focus"].clone()];
        for press in 1..=controls + 1 {
            ui.press(&format!("Tab {press} of {}", controls + 1), Key::Tab)
                .await?;
            let now = ui.js(&state, Vec::new()).await?;
            if now["inside"] != Value::Bool(true) {
                bail!(
                    "Tab {press} moved focus out of the dialog, to {}",
                    now["focus"]
                );
            }
            focus.push(now["focus"].clone());
        }
        let wrapped = focus
            .iter()
            .enumerate()
            .any(|(i, f)| focus[i + 1..].contains(f));
        if !wrapped {
            bail!(
                "Tab didn't come back round in {} presses: {focus:?}",
                controls + 1
            );
        }
        Ok(format!(
            "Tab stayed inside and cycled ({controls} controls)"
        ))
    }

    /// Check 4: the translation button's popover open over the reading
    /// view, in Chi Rho. Opened by its button, which gives focus to the
    /// chosen translation; Escape closes it, focus going back to the
    /// button.
    async fn translation_screenshot(&mut self) -> Result<()> {
        {
            let ui = &self.ui;
            ui.click("open the translations", "#translation-toggle")
                .await?;
            ui.wait(
                "the translations to show, focus on the chosen one",
                &format!(
                    "{VISIBLE_JS} const popover = document.getElementById('translation-popover');
                     const active = document.activeElement;
                     return [visible(popover) && popover.contains(active)
                             && active.getAttribute('aria-checked') === 'true',
                             {{ focus: active && active.dataset.value }}];"
                ),
            )
            .await?;
        }
        self.shot(
            "screenshot: the translation button's popover, Chi Rho",
            SHOTS[8],
        )
        .await;
        let ui = &self.ui;
        ui.press("press Escape (close the translations)", Key::Escape)
            .await?;
        ui.wait(
            "the translations to close, focus back on their button",
            "return [document.getElementById('translation-popover').hidden
                     && document.activeElement === document.getElementById('translation-toggle'), null];",
        )
        .await?;
        Ok(())
    }

    /// Check 4's second half: switch to Vellum through the Aa panel, then
    /// the reading view, the dialog and the Library's lists again.
    async fn vellum_screenshots(&mut self) -> Result<()> {
        // Back to plain reading, and no toast.
        self.plain_reading().await?;
        {
            let ui = &self.ui;
            ui.toast_gone().await?;

            ui.click("open Aa", "#aa-toggle").await?;
            ui.wait(
                "the Aa panel to show",
                &format!(
                    "{VISIBLE_JS} return [visible(document.getElementById('aa-popover')), null];"
                ),
            )
            .await?;
            ui.click(
                "choose the Vellum theme",
                "#theme-choices .theme-swatch[data-value=\"vellum\"]",
            )
            .await?;
        }
        self.expect_theme("vellum").await?;
        {
            let ui = &self.ui;
            ui.press("press Escape (close Aa)", Key::Escape).await?;
            ui.wait(
                "the Aa panel to close",
                "return [document.getElementById('aa-popover').hidden, null];",
            )
            .await?;
        }
        let shot = self
            .ui
            .screenshot(
                "screenshot: reading view, Vellum",
                &self.shot_path(SHOTS[2]),
            )
            .await;
        self.shots.note(SHOTS[2], shot);

        self.open_export_chooser().await?;
        let shot = self
            .ui
            .screenshot(
                "screenshot: the export chooser, Vellum",
                &self.shot_path(EXPORT_CHOICE_SHOTS[1]),
            )
            .await;
        self.shots.note(EXPORT_CHOICE_SHOTS[1], shot);
        self.choose_my_notes().await?;
        let shot = self
            .ui
            .screenshot(
                "screenshot: Export notes dialog, Vellum",
                &self.shot_path(SHOTS[3]),
            )
            .await;
        self.shots.note(SHOTS[3], shot);
        self.escape_export_dialog().await?;
        self.library_vellum_screenshots().await?;
        self.search_vellum_screenshots().await?;
        self.picker_vellum_screenshots().await?;
        self.display_vellum_screenshots().await?;
        self.surfaces_vellum_screenshots().await?;
        self.reader_vellum_screenshots().await?;
        self.card_vellum_screenshots().await?;
        self.keys_vellum_screenshots().await
    }
}

#[cfg(test)]
mod tests {
    use super::start_tried_again;
    use crate::report::{Check, Group};

    /// Each group's session code: the top-level functions that run its
    /// checks, by their source file.
    const SESSIONS: [(Group, &str, &[&str]); 4] = [
        (Group::Startup, include_str!("checks.rs"), &["run"]),
        (Group::Shipped, include_str!("checks.rs"), &["shipped"]),
        (
            Group::Relaunch,
            include_str!("checks/display.rs"),
            &["restart", "draft_after_restart"],
        ),
        (Group::Updater, include_str!("checks/updates.rs"), &["run"]),
    ];

    /// The code of the top-level function `name` in `source` (its line
    /// comments left out), from its signature to its closing brace, the
    /// first line that is `}` alone.
    fn body(source: &str, name: &str) -> String {
        let signature = format!("fn {name}(");
        let start = source
            .match_indices(&signature)
            .map(|(at, _)| at)
            .find(|&at| {
                let line = source[..at].rfind('\n').map_or(0, |n| n + 1);
                source[line..at]
                    .split_whitespace()
                    .all(|word| ["pub", "pub(super)", "async"].contains(&word))
                    && !source[line..at].starts_with(char::is_whitespace)
            })
            .unwrap_or_else(|| panic!("no top-level `fn {name}(`"));
        let end = source[start..]
            .find("\n}\n")
            .unwrap_or_else(|| panic!("`fn {name}` doesn't end"));
        source[start..start + end]
            .lines()
            .map(|line| line.split("//").next().unwrap_or_default())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// How many times `code` names `Check::{variant}` (not a longer
    /// variant that starts the same).
    fn named(code: &str, variant: &str) -> usize {
        let path = format!("Check::{variant}");
        code.match_indices(&path)
            .filter(|(at, _)| {
                !code[at + path.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_')
            })
            .count()
    }

    /// Every check has one dispatch arm, as the checks' table says. It's
    /// run in exactly one session, its group's (where that group's own
    /// `fail_the_rest` covers it), named nowhere else among the sessions;
    /// and one in the first session's `checked!` list is there once, and
    /// not run by hand as well. The dispatch can't be made from the table
    /// (each check is its own steps, in a set order, sharing what earlier
    /// ones left), so this reads the sessions' code.
    #[test]
    fn every_check_has_one_dispatch_arm() {
        let sessions: Vec<(Group, String)> = SESSIONS
            .iter()
            .map(|(group, source, names)| {
                let code: Vec<String> = names.iter().map(|name| body(source, name)).collect();
                (*group, code.join("\n"))
            })
            .collect();
        for (group, code) in &sessions {
            assert!(code.contains("report."), "{group}'s session code: {code}");
        }
        let mut wrong = Vec::new();
        for check in Check::all() {
            let variant = check.variant();
            let listed: usize = sessions
                .iter()
                .map(|(_, code)| code.matches(&format!("checked!({variant},")).count())
                .sum();
            let run_by: Vec<Group> = sessions
                .iter()
                .filter(|(_, code)| {
                    named(code, variant) > 0 || code.contains(&format!("checked!({variant},"))
                })
                .map(|(group, _)| *group)
                .collect();
            let by_hand: usize = sessions.iter().map(|(_, code)| named(code, variant)).sum();
            if run_by != [check.group()] {
                wrong.push(format!(
                    "check {} {} ({variant}) is in the {} group, but run by the sessions of {run_by:?}",
                    check.number(),
                    check.name(),
                    check.group()
                ));
            }
            if listed > 1 || (listed == 1 && by_hand > 0) {
                wrong.push(format!(
                    "check {} {} ({variant}) is in `checked!` {listed} time(s) and named by hand \
                     {by_hand} time(s): one dispatch arm only",
                    check.number(),
                    check.name()
                ));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// Only Edge WebDriver's "the browser exited" during start-up is tried
    /// again: not a start that timed out, not another refusal, and not
    /// WebKitWebDriver's (Linux).
    #[test]
    fn only_a_browser_that_exited_at_start_up_is_tried_again() {
        // Run 42741590422, check 9 on the updater checks' test build.
        let exited = "no WebDriver session on the test build: tauri-driver could not start a \
            session on the app: Unable to create WebDriver session:          Status: 500     \
            Additional info:         session not created: Chrome instance exited. Examine \
            ChromeDriver verbose log to determine the cause.         Error: session not created";
        assert!(start_tried_again(exited));
        assert!(start_tried_again(
            "tauri-driver could not start a session on the app: session not created: Microsoft \
             Edge instance exited."
        ));
        for other in [
            "starting the app through tauri-driver timed out after 60s",
            "tauri-driver could not start a session on the app: session not created: \
             DevToolsActivePort file doesn't exist",
            "tauri-driver could not start a session on the app: Unable to create WebDriver \
             session: error sending request: Connection refused",
            "couldn't tell what pid 7896 is: Access is denied. (os error 5)",
            "the app's browser exited",
        ] {
            assert!(!start_tried_again(other), "{other}");
        }
    }
}
