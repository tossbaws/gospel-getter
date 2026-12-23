//! Import data…: choose a file (the backend's native open dialog), see
//! what importing it would do, and confirm or cancel; or, for a file that
//! can't be imported, why, with each problem found in it. The backend
//! validates the file, holds it under a token until it's confirmed or
//! cancelled, and imports all or nothing; this only shows it and asks.
//!
//! A modal, as the page's others: while open it has the keyboard (a
//! capturing `keydown` on `window`, stopping every other handler), Escape
//! cancels, Tab stays inside, and closing gives focus to the page's focus
//! home (☰, where Import data… was chosen). After an import what's shown of
//! the reader's data is reloaded (`page::imported`).
//!
//! Once Import is pressed the import can't be cancelled: the backend may
//! already have committed it, so "Nothing was changed" could be untrue.
//! Until its answer comes, Cancel, Escape and every choice do nothing (they
//! are disabled, and the dialog itself keeps focus); then it closes and
//! says what was done, or, if it failed, gives them back to try again or
//! cancel. An answer for a preview no longer shown changes nothing on
//! screen.
//!
//! The radio buttons and checkboxes are the reader's (and the tests'), so
//! their state is read from them when it matters; the warning and the
//! confirm button's label follow the add-or-replace choice within the
//! change that made it.
//!
//! Replacing every note loses the reader's unsaved edits of saved notes:
//! a draft follows its note's id (`note_text::draft_key`), and replaced
//! notes come back under new ids. So while Replace is chosen for a file
//! that holds notes and there are such drafts, the dialog says how many and
//! where, offers to cancel and go to the first of them, and won't replace
//! until "Remove my unsaved edits too" is ticked. A draft is never moved
//! to another note, however alike their words: Add, Cancel or a failed
//! import leave every draft as it was.
//!
//! Replace removes only what the preview showed: if the reader's data
//! changed since (an agent saved a finding, say), the backend replaces
//! nothing and answers with the file's preview as it is now, under a new
//! token. The dialog shows it with the reader's choices as they were, says
//! why, and waits for Import to be pressed again.

use std::cell::Cell;

use leptos::html;
use leptos::prelude::*;
use leptos::task::{spawn_local, tick};
use wasm_bindgen::JsValue;
use web_sys::{KeyboardEvent, MouseEvent};

use crate::bridge;
use crate::dom;
use crate::dto::{ApplyImportArgs, ApplyOutcome, CancelImportArgs, ImportChoice, ImportPreview};
use crate::import_text;
use crate::ipc;
use crate::note_text::{Draft, DraftPassage};
use crate::page;

/// The reader's choices in the dialog, kept when Replace asks again.
#[derive(Debug, Clone, Copy)]
struct Choices {
    replace: bool,
    position: bool,
    prefs: bool,
    /// The permission option's tick, if it was offered.
    permission: Option<bool>,
    drafts_tick: bool,
}

/// What the dialog shows: a preview to confirm, or why a file can't be
/// imported.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Shown {
    Preview,
    Invalid {
        message: String,
        problems: Vec<String>,
    },
}

thread_local! {
    /// The import, once it has mounted (`None` before: see `page`).
    static IMPORT: Cell<Option<Import>> = const { Cell::new(None) };
}

/// ☰ → Import data…: the file is chosen, then previewed. Whether the
/// import is there to begin.
pub fn begin() -> bool {
    IMPORT.get().map(Import::choose).is_some()
}

#[derive(Clone, Copy)]
struct Import {
    open: RwSignal<bool>,
    shown: RwSignal<Shown>,
    file_line: RwSignal<String>,
    summary: RwSignal<Vec<String>>,
    choice: RwSignal<import_text::Choice>,
    position_label: RwSignal<String>,
    prefs_label: RwSignal<String>,
    /// The option to set "Let AI agents save findings" as the file has it
    /// (`import_text::permission`), if it's offered.
    permission_label: RwSignal<String>,
    error: RwSignal<String>,
    /// The unsaved-edits warning (`import_text::drafts_warning`), its
    /// button's label and its tick box's, while it's shown.
    drafts_shown: RwSignal<bool>,
    drafts_text: RwSignal<String>,
    drafts_go_label: RwSignal<String>,
    drafts_tick_label: RwSignal<String>,
    /// The first passage with an unsaved edit, where its button goes.
    drafts_first: StoredValue<Option<DraftPassage>>,
    /// Replace is chosen with unsaved edits it would lose, and the reader
    /// hasn't ticked to remove them: Import waits.
    blocked: RwSignal<bool>,
    /// Import is under way, and can't be cancelled.
    confirming: RwSignal<bool>,
    /// The preview being shown, for the view.
    shown_preview: RwSignal<Option<ImportPreview>>,
    /// The preview being shown, and its display settings as the backend
    /// sent them (handed to the page's preferences unchanged).
    preview: StoredValue<Option<(ImportPreview, JsValue)>, LocalStorage>,
    /// Choosing a file is under way.
    choosing: StoredValue<bool>,
    panel: NodeRef<html::Div>,
    merge: NodeRef<html::Input>,
    replace: NodeRef<html::Input>,
    position: NodeRef<html::Input>,
    prefs: NodeRef<html::Input>,
    permission: NodeRef<html::Input>,
    drafts_tick: NodeRef<html::Input>,
    warning: NodeRef<html::P>,
    confirm: NodeRef<html::Button>,
    cancel: NodeRef<html::Button>,
}

/// What Aa calls `value` of the setting its `<select>` `select` records
/// (the one table's label), or the value itself: `label(select, value)`.
fn option_text(select: &str, value: &str) -> String {
    crate::preferences::PREFERENCES
        .iter()
        .find(|p| p.select == Some(select))
        .and_then(|p| p.label(value))
        .map_or_else(|| value.to_string(), str::to_string)
}

impl Import {
    fn preferences_described(preview: &ImportPreview) -> Vec<String> {
        import_text::describe_preferences(&preview.preferences, option_text)
    }

    /// Import data…: the native open dialog, then the preview, or why not.
    fn choose(self) {
        if self.choosing.get_value() || self.open.get_untracked() {
            return;
        }
        self.choosing.set_value(true);
        page::set_data_busy(true);
        crate::page::set_data_status("Choose a file to import…", false);
        spawn_local(async move {
            let answer = ipc::invoke_value("choose_import_file", JsValue::UNDEFINED).await;
            let choice = answer.and_then(|answer| {
                let raw_prefs = js_sys::Reflect::get(&answer, &JsValue::from_str("preview"))
                    .and_then(|preview| {
                        js_sys::Reflect::get(&preview, &JsValue::from_str("preferences"))
                    })
                    .unwrap_or(JsValue::UNDEFINED);
                serde_wasm_bindgen::from_value::<ImportChoice>(answer)
                    .map(|choice| (choice, raw_prefs))
                    .map_err(|e| JsValue::from(e.to_string()))
            });
            match choice {
                Ok((ImportChoice::Cancelled, _)) => {
                    crate::page::set_data_status("Import cancelled. Nothing was changed.", false);
                }
                Ok((
                    ImportChoice::Invalid {
                        file_name,
                        message,
                        problems,
                    },
                    _,
                )) => {
                    crate::page::set_data_status("", false);
                    self.show_problems(file_name, message, problems);
                }
                Ok((ImportChoice::Ready { preview }, raw_prefs)) => {
                    crate::page::set_data_status("", false);
                    self.show_preview(*preview, raw_prefs);
                }
                Err(e) => {
                    ipc::log_error("Import failed", &e);
                    crate::page::set_data_status(
                        &format!(
                            "Import failed: {} Nothing was changed.",
                            ipc::error_text(&e)
                        ),
                        true,
                    );
                }
            }
            self.choosing.set_value(false);
            page::set_data_busy(false);
        });
    }

    fn show_problems(self, file_name: String, message: String, problems: Vec<String>) {
        self.preview.set_value(None);
        self.shown_preview.set(None);
        self.file_line.set(file_name);
        self.error.set(String::new());
        // Nothing is being imported: its Close works.
        self.confirming.set(false);
        self.shown.set(Shown::Invalid {
            message: format!("{message} Nothing was changed."),
            problems,
        });
        self.set_warning(None);
        self.reveal(self.cancel);
    }

    fn show_preview(self, preview: ImportPreview, raw_prefs: JsValue) {
        self.fill(preview, raw_prefs);
        self.update_mode();
        self.reveal(self.confirm);
    }

    /// The dialog's words and choices for `preview`, each choice as it
    /// starts.
    fn fill(self, preview: ImportPreview, raw_prefs: JsValue) {
        let prefs = Self::preferences_described(&preview);
        self.file_line.set(import_text::file_line(&preview));
        self.summary
            .set(import_text::summary(&preview, !prefs.is_empty()));
        self.choice.set(import_text::choice(&preview));
        self.position_label.set(
            preview
                .position
                .as_ref()
                .map(|p| format!("Go to the file’s reading position: {}", p.reference))
                .unwrap_or_default(),
        );
        self.prefs_label.set(if prefs.is_empty() {
            String::new()
        } else {
            format!("Use the file’s display settings: {}", prefs.join(", "))
        });
        let permission = import_text::permission(&preview);
        self.permission_label.set(
            permission
                .as_ref()
                .map(|(label, _)| label.clone())
                .unwrap_or_default(),
        );
        self.error.set(String::new());
        self.confirming.set(false);
        if let Some(merge) = self.merge.get() {
            merge.set_checked(true);
        }
        if let Some(position) = self.position.get() {
            position.set_checked(preview.position.is_some());
        }
        if let Some(box_) = self.prefs.get() {
            box_.set_checked(!prefs.is_empty());
        }
        if let Some(box_) = self.permission.get() {
            box_.set_checked(permission.is_some_and(|(_, ticked)| ticked));
        }
        if let Some(box_) = self.drafts_tick.get() {
            box_.set_checked(false);
        }
        self.shown_preview.set(Some(preview.clone()));
        self.preview.set_value(Some((preview, raw_prefs)));
        self.shown.set(Shown::Preview);
    }

    fn checked(input: NodeRef<html::Input>) -> bool {
        input.get().is_some_and(|i| i.checked())
    }

    /// The reader's choices as the dialog has them now.
    fn choices(self) -> Choices {
        let permission_offered = self
            .preview
            .with_value(|p| p.as_ref().and_then(|(p, _)| import_text::permission(p)))
            .is_some();
        Choices {
            replace: Self::checked(self.replace),
            position: Self::checked(self.position),
            prefs: Self::checked(self.prefs),
            permission: permission_offered.then(|| Self::checked(self.permission)),
            drafts_tick: Self::checked(self.drafts_tick),
        }
    }

    /// Replace asked again: `preview` (the same file's, now) in place of
    /// the one shown, the reader's `choices` as they were (a permission
    /// option offered only now starts as it always does), with why.
    fn show_again(self, preview: ImportPreview, raw_prefs: JsValue, choices: Choices) {
        self.fill(preview, raw_prefs);
        let set = |input: NodeRef<html::Input>, on: bool| {
            if let Some(input) = input.get() {
                input.set_checked(on);
            }
        };
        if choices.replace {
            set(self.replace, true);
        }
        set(self.position, choices.position);
        set(self.prefs, choices.prefs);
        let offered = self
            .preview
            .with_value(|p| p.as_ref().and_then(|(p, _)| import_text::permission(p)))
            .is_some();
        if let (true, Some(ticked)) = (offered, choices.permission) {
            set(self.permission, ticked);
        }
        set(self.drafts_tick, choices.drafts_tick);
        self.update_mode();
        self.error.set(import_text::CHANGED.to_string());
    }

    /// Shows the dialog, focus on `button` once it's there.
    fn reveal(self, button: NodeRef<html::Button>) {
        crate::page::modal_opening(false);
        self.open.set(true);
        spawn_local(async move {
            tick().await;
            // Closed again before it was on screen: focus stays put.
            if !self.open.get_untracked() {
                return;
            }
            if let Some(button) = button.get() {
                let _ = button.focus();
            }
        });
    }

    /// The warning and the confirm button's label, for the choice as the
    /// radio buttons have it now.
    fn update_mode(self) {
        let replace = self.replace.get().is_some_and(|r| r.checked());
        let preview = self.preview.get_value();
        let Some((preview, _)) = preview else {
            return;
        };
        let (warning, label) = import_text::mode(&preview, replace);
        self.set_warning(replace.then_some(warning));
        if let Some(confirm) = self.confirm.get() {
            confirm.set_text_content(Some(&label));
        }
        let edits = if replace && preview.has_notes {
            crate::note_editor::edit_drafts()
        } else {
            Vec::new()
        };
        self.show_drafts(&edits);
    }

    /// The unsaved-edits warning for `edits` (none: hidden), and whether
    /// Import waits for its tick box.
    fn show_drafts(self, edits: &[Draft]) {
        self.drafts_first
            .set_value(edits.first().map(|d| d.passage));
        self.drafts_shown.set(!edits.is_empty());
        if let Some(first) = edits.first() {
            let mut references: Vec<String> = Vec::new();
            for draft in edits {
                let reference = reference_of(draft.passage);
                if !references.contains(&reference) {
                    references.push(reference);
                }
            }
            self.drafts_text
                .set(import_text::drafts_warning(edits.len(), &references));
            self.drafts_go_label
                .set(import_text::drafts_go_to(&reference_of(first.passage)));
            self.drafts_tick_label
                .set(import_text::drafts_tick(edits.len()).to_string());
        }
        self.update_blocked();
    }

    fn update_blocked(self) {
        let ticked = self.drafts_tick.get().is_some_and(|t| t.checked());
        self.blocked
            .set(self.drafts_shown.get_untracked() && !ticked);
    }

    /// The unsaved-edits warning's button: the import is cancelled (as
    /// Cancel cancels it) and the reader goes to the first passage with an
    /// unsaved edit, its verses selected, so the card lists its notes and
    /// their Edit offers the draft.
    fn go_to_drafts(self) {
        if self.confirming.get_untracked() {
            return;
        }
        let Some(passage) = self.drafts_first.get_value() else {
            return;
        };
        self.cancel();
        crate::reader::open(
            crate::pane::active(),
            &crate::reader::OpenPassage {
                book_id: passage.book,
                chapter: passage.chapter,
                verse_start: Some(passage.start),
                verse_end: Some(passage.end),
            },
            JsValue::NULL,
        );
    }

    fn set_warning(self, text: Option<String>) {
        if let Some(warning) = self.warning.get() {
            warning.set_hidden(text.is_none());
            if let Some(text) = text {
                warning.set_text_content(Some(&text));
            }
        }
    }

    /// Closes the dialog. An import that was under way has answered by
    /// now (closing is its last step), so the next dialog starts with
    /// nothing under way.
    fn close(self) {
        self.open.set(false);
        self.confirming.set(false);
        self.preview.set_value(None);
    }

    /// Whether the preview `token` is still the one shown: an answer for
    /// any other changes nothing on screen.
    fn owns(self, token: u64) -> bool {
        self.open.get_untracked()
            && self
                .preview
                .with_value(|p| p.as_ref().is_some_and(|(p, _)| p.token == token))
    }

    /// Cancel (or Close, for a file that can't be imported). Focus goes
    /// back to ☰, where Import data… was chosen. Not once Import has
    /// started: it runs to the end (see the module's notes).
    fn cancel(self) {
        if !self.open.get_untracked() || self.confirming.get_untracked() {
            return;
        }
        if let Some((preview, _)) = self.preview.get_value() {
            let token = preview.token;
            spawn_local(async move {
                let result = match ipc::args(&CancelImportArgs { token }) {
                    Ok(args) => ipc::invoke::<()>("cancel_import", args).await,
                    Err(e) => Err(e),
                };
                if let Err(e) = result {
                    ipc::log_error("Failed to discard import", &e);
                }
            });
            crate::page::set_data_status("Import cancelled. Nothing was changed.", false);
        }
        self.close();
        bridge::focus_home();
    }

    /// Import: all or nothing in the backend; then the file's display
    /// settings, if chosen; then what's shown is reloaded (`page`).
    fn confirm(self) {
        let Some((preview, raw_prefs)) = self.preview.get_value() else {
            return;
        };
        if self.confirming.get_untracked() {
            return;
        }
        let replace =
            import_text::offers_choice(&preview) && self.replace.get().is_some_and(|r| r.checked());
        if replace && self.blocked.get_untracked() {
            return;
        }
        let restore_position =
            preview.position.is_some() && self.position.get().is_some_and(|p| p.checked());
        let has_prefs = !Self::preferences_described(&preview).is_empty();
        let use_prefs = has_prefs && self.prefs.get().is_some_and(|p| p.checked());
        // Only ever as the reader ticks it: never because the file says so.
        let restore_findings_permission = import_text::permission(&preview).is_some()
            && self.permission.get().is_some_and(|p| p.checked());
        let token = preview.token;
        self.confirming.set(true);
        self.error.set(String::new());
        // Its controls are disabled meanwhile; the dialog keeps focus.
        if let Some(panel) = self.panel.get() {
            let _ = panel.focus();
        }
        spawn_local(async move {
            let args = ApplyImportArgs {
                token,
                replace,
                restore_position,
                restore_findings_permission,
            };
            let answer = match ipc::args(&args) {
                Ok(args) => ipc::invoke_value("apply_import", args).await,
                Err(e) => Err(e),
            };
            let result = answer.and_then(|answer| {
                let raw_prefs = js_sys::Reflect::get(&answer, &JsValue::from_str("preview"))
                    .and_then(|preview| {
                        js_sys::Reflect::get(&preview, &JsValue::from_str("preferences"))
                    })
                    .unwrap_or(JsValue::UNDEFINED);
                serde_wasm_bindgen::from_value::<ApplyOutcome>(answer)
                    .map(|outcome| (outcome, raw_prefs))
                    .map_err(|e| JsValue::from(e.to_string()))
            });
            if !self.owns(token) {
                return;
            }
            let result = match result {
                Ok((ApplyOutcome::Done(result), _)) => result,
                Ok((ApplyOutcome::Changed { preview: fresh }, raw_prefs)) => {
                    let choices = self.choices();
                    let fresh_token = fresh.token;
                    self.show_again(*fresh, raw_prefs, choices);
                    self.confirming.set(false);
                    tick().await;
                    if self.owns(fresh_token)
                        && let Some(confirm) = self.confirm.get()
                    {
                        let _ = confirm.focus();
                    }
                    return;
                }
                Err(e) => {
                    // All or nothing: nothing changed; the preview stays
                    // open to try again or cancel, focus on Import.
                    ipc::log_error("Import failed", &e);
                    self.error.set(format!(
                        "{} You can try again, or cancel.",
                        ipc::error_text(&e)
                    ));
                    self.confirming.set(false);
                    tick().await;
                    if self.owns(token)
                        && let Some(confirm) = self.confirm.get()
                    {
                        let _ = confirm.focus();
                    }
                    return;
                }
            };
            // The notes may all be new, under the ids the old ones had.
            crate::note_copy::forget_all();
            self.close();
            bridge::focus_home();
            // Aa's switch, shown as it is now the import has set it (the
            // findings and the Library reload with the notes, `page`).
            if result.findings_permission.is_some() {
                crate::findings::draw_switch();
            }
            let mut parts = import_text::result_parts(&preview, replace, &result);
            // Display settings live in the webview's own storage, not the
            // database, so they're applied after the database part has
            // succeeded; a failure here is reported, not hidden.
            if use_prefs {
                let applied = crate::aa::apply_preferences(&raw_prefs).map_err(|e| {
                    ipc::log_error("Failed to apply display settings", &e);
                    ipc::error_text(&e)
                });
                parts.push(import_text::preferences_part(applied));
            }
            page::imported(result.position.clone(), import_text::complete(&parts));
        });
    }

    fn on_keydown(self, event: KeyboardEvent) {
        if !self.open.get_untracked() {
            return;
        }
        event.stop_propagation();
        match event.key().as_str() {
            "Escape" => {
                event.prevent_default();
                self.cancel();
            }
            // While Import runs everything in the dialog is disabled:
            // focus stays on it.
            "Tab" if self.confirming.get_untracked() => event.prevent_default(),
            "Tab" => {
                if let Some(panel) = self.panel.get() {
                    let stops = dom::focusable(&panel, "input, button");
                    dom::trap_tab(&event, &panel, &stops);
                }
            }
            _ => {}
        }
    }

    fn listen(self) {
        IMPORT.set(Some(self));
        dom::on_window_keydown(move |event: KeyboardEvent| self.on_keydown(event));
    }
}

/// The import dialog, mounted once, hidden until a file is chosen.
#[component]
pub fn ImportDialog() -> impl IntoView {
    let import = Import {
        open: RwSignal::new(false),
        shown: RwSignal::new(Shown::Preview),
        file_line: RwSignal::new(String::new()),
        summary: RwSignal::new(Vec::new()),
        choice: RwSignal::new(import_text::Choice {
            legend: "Bookmarks".to_string(),
            merge: "Add them to my bookmarks".to_string(),
            replace: "Replace all my bookmarks with these".to_string(),
        }),
        position_label: RwSignal::new(String::new()),
        prefs_label: RwSignal::new(String::new()),
        permission_label: RwSignal::new(String::new()),
        error: RwSignal::new(String::new()),
        drafts_shown: RwSignal::new(false),
        drafts_text: RwSignal::new(String::new()),
        drafts_go_label: RwSignal::new(String::new()),
        drafts_tick_label: RwSignal::new(String::new()),
        drafts_first: StoredValue::new(None),
        blocked: RwSignal::new(false),
        confirming: RwSignal::new(false),
        shown_preview: RwSignal::new(None),
        preview: StoredValue::new_local(None),
        choosing: StoredValue::new(false),
        panel: NodeRef::new(),
        merge: NodeRef::new(),
        replace: NodeRef::new(),
        position: NodeRef::new(),
        prefs: NodeRef::new(),
        permission: NodeRef::new(),
        drafts_tick: NodeRef::new(),
        warning: NodeRef::new(),
        confirm: NodeRef::new(),
        cancel: NodeRef::new(),
    };
    import.listen();

    let invalid = move || matches!(import.shown.get(), Shown::Invalid { .. });
    let preview_flag = move |f: fn(&ImportPreview) -> bool| {
        move || !invalid() && import.shown_preview.with(|p| p.as_ref().is_some_and(f))
    };
    let choice_shown = preview_flag(import_text::offers_choice);
    let position_shown = preview_flag(|p| p.position.is_some());
    let prefs_shown = move || !invalid() && !import.prefs_label.get().is_empty();
    let permission_shown = move || !invalid() && !import.permission_label.get().is_empty();
    let problems = move || match import.shown.get() {
        Shown::Invalid { problems, .. } => problems
            .into_iter()
            .map(|p| view! { <li>{p}</li> })
            .collect_view()
            .into_any(),
        Shown::Preview => ().into_any(),
    };
    // Import is under way: every control waits for it.
    let busy = move || import.confirming.get();
    let invalid_text = move || match import.shown.get() {
        Shown::Invalid { message, .. } => message,
        Shown::Preview => String::new(),
    };

    view! {
        <div id="import-overlay" class="import-overlay" hidden=move || !import.open.get()>
            <div
                id="import-panel"
                class="import-panel"
                role="dialog"
                aria-modal="true"
                aria-labelledby="import-title"
                aria-busy=move || import.confirming.get().then_some("true")
                tabindex="-1"
                aria-describedby=move || {
                    if invalid() { "import-invalid data-problems" } else { "import-summary" }
                }
                node_ref=import.panel
                on:change=move |ev: web_sys::Event| {
                    let input = ev
                        .target()
                        .and_then(|t| wasm_bindgen::JsCast::dyn_into::<web_sys::HtmlInputElement>(t).ok());
                    if input.as_ref().is_some_and(|input| input.name() == "import-mode") {
                        import.update_mode();
                    } else if input.is_some_and(|input| input.id() == "import-drafts-tick") {
                        import.update_blocked();
                    }
                }
            >
                <h2 id="import-title" class="import-title">
                    {move || if invalid() { import_text::INVALID_TITLE } else { import_text::TITLE }}
                </h2>
                <p id="import-file" class="import-file">{move || import.file_line.get()}</p>
                <p id="import-invalid" class="import-invalid" hidden=move || !invalid()>
                    {invalid_text}
                </p>
                <ul id="data-problems" class="data-problems">{problems}</ul>
                <ul id="import-summary" class="import-summary" hidden=invalid>
                    {move || {
                        import
                            .summary
                            .get()
                            .into_iter()
                            .map(|line| view! { <li>{line}</li> })
                            .collect_view()
                    }}
                </ul>
                <fieldset
                    id="import-bookmark-choice"
                    class="import-choices"
                    hidden=move || !choice_shown()
                >
                    <legend id="import-choice-legend">{move || import.choice.get().legend}</legend>
                    <label>
                        <input
                            type="radio"
                            name="import-mode"
                            value="merge"
                            checked
                            disabled=busy
                            node_ref=import.merge
                        />
                        " "
                        <span id="import-merge-label">{move || import.choice.get().merge}</span>
                    </label>
                    <label>
                        <input
                            type="radio"
                            name="import-mode"
                            value="replace"
                            disabled=busy
                            node_ref=import.replace
                        />
                        " "
                        <span id="import-replace-label">{move || import.choice.get().replace}</span>
                    </label>
                </fieldset>
                <p id="import-replace-warning" class="import-warning" hidden node_ref=import.warning></p>
                <div
                    id="import-drafts"
                    class="import-drafts"
                    hidden=move || invalid() || !import.drafts_shown.get()
                >
                    <p id="import-drafts-warning" class="import-warning">
                        {move || import.drafts_text.get()}
                    </p>
                    <button
                        type="button"
                        id="import-drafts-go"
                        class="reader-mode-btn"
                        disabled=busy
                        on:click=move |_: MouseEvent| import.go_to_drafts()
                    >
                        {move || import.drafts_go_label.get()}
                    </button>
                    <label id="import-drafts-option" class="import-option">
                        <input
                            type="checkbox"
                            id="import-drafts-tick"
                            disabled=busy
                            node_ref=import.drafts_tick
                        />
                        " "
                        <span id="import-drafts-tick-label">{move || import.drafts_tick_label.get()}</span>
                    </label>
                </div>
                <label
                    id="import-position-option"
                    class="import-option"
                    hidden=move || !position_shown()
                >
                    <input
                        type="checkbox"
                        id="import-position"
                        checked
                        disabled=busy
                        node_ref=import.position
                    />
                    " "
                    <span id="import-position-label">{move || import.position_label.get()}</span>
                </label>
                <label id="import-prefs-option" class="import-option" hidden=move || !prefs_shown()>
                    <input
                        type="checkbox"
                        id="import-prefs"
                        checked
                        disabled=busy
                        node_ref=import.prefs
                    />
                    " "
                    <span id="import-prefs-label">{move || import.prefs_label.get()}</span>
                </label>
                <label
                    id="import-permission-option"
                    class="import-option"
                    hidden=move || !permission_shown()
                >
                    <input
                        type="checkbox"
                        id="import-permission"
                        disabled=busy
                        node_ref=import.permission
                    />
                    " "
                    <span id="import-permission-label">{move || import.permission_label.get()}</span>
                </label>
                <p id="import-error" class="import-error" role="alert">{move || import.error.get()}</p>
                <div class="import-buttons">
                    <button
                        type="button"
                        id="import-confirm"
                        class="import-confirm"
                        hidden=invalid
                        disabled=move || busy() || import.blocked.get()
                        aria-describedby=move || import.blocked.get().then_some("import-drafts-warning")
                        node_ref=import.confirm
                        on:click=move |_: MouseEvent| import.confirm()
                    >
                        "Import"
                    </button>
                    <button
                        type="button"
                        id="import-cancel"
                        class="reader-mode-btn"
                        disabled=busy
                        node_ref=import.cancel
                        on:click=move |_: MouseEvent| import.cancel()
                    >
                        {move || if invalid() { "Close" } else { "Cancel" }}
                    </button>
                </div>
            </div>
        </div>
    }
}

/// "John 3:16", or "John 3:16–18": a draft's passage, as the card names it.
fn reference_of(passage: DraftPassage) -> String {
    let book = crate::page::book_name(passage.book).unwrap_or_else(|| "?".to_string());
    crate::card_text::reference(&book, passage.chapter, passage.start, passage.end)
}
