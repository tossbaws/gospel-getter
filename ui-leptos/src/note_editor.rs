//! The note editor: write a note on the selected verses, or edit or delete
//! one, with the passage quoted as the reader is reading it. The selection
//! card opens it (its + Add note and Edit, N, and the Library's Edit;
//! [`open`]) with a snapshot of the passage and, when adding, the other
//! notes on it, which it updates as they change ([`show_others`]); the
//! editor saves and deletes through the backend, then has the card refresh
//! the notes (markers, the card's Notes section, the Library) before
//! closing, so focus can go back to the note's own Edit. The status
//! afterwards, and a deleted note's Undo, are the card's (its status line,
//! `card::note_done`).
//!
//! A modal, as the page's others: while open it has the keyboard (a
//! capturing `keydown` on `window`, stopping every other handler). Escape
//! closes it at once if nothing changed, and otherwise asks first (and,
//! while asking, keeps editing); Ctrl+Enter (Cmd+Enter) saves; Tab stays
//! inside. Closing gives focus back to what opened it, or the note's Edit,
//! or + Add note, or the chapter heading. No focus it moves scrolls the
//! page.
//!
//! What's typed is kept as a draft (R16), in local storage on this
//! computer only, by the note's id for an edit and by its verses for a new
//! note (`note_text`): once typing pauses, and at once when the text box
//! loses focus, the window is hidden or left, or the editor is closed with
//! "Keep for later" (the discard prompt's third choice). Saving, Discard
//! and Delete forget it. Opened again on that note (or a new note on those
//! verses) with a draft unlike what's saved, the editor says so, with
//! Restore and Discard; it never puts the draft in the text box by itself,
//! and never saves it without Save. The Library lists the drafts (its
//! Notes tab, `library`), and Continue there is the reader asking for the
//! text: the editor opens as ever, then restores it
//! ([`NoteRequest::restore`]).
//!
//! A draft that can't be kept (local storage full, or refusing) is never
//! let go of quietly: the editor stays open with the text (Keep for later
//! doesn't close it), says so once, and offers Copy text; what was kept
//! before stays exactly as it was. The notice goes once a draft is kept
//! again, or the note is saved.
//!
//! An open editor is never replaced while it holds something the reader
//! would lose: text changed from what it opened with (typed since the last
//! draft was kept, or not), or a save or delete still on its way. A request
//! to open another note then is turned down, with a toast saying why, and
//! the open note stays exactly as it was. With nothing changed, a request
//! opens over it.
//!
//! "Keep as mine" on an AI finding (C10) opens this as + Add note on the
//! finding's verses, its text the finding's words, all of them selected as
//! after Ctrl+A, so typing anything replaces them. Saving a note that isn't
//! empty saves it as the reader's own and removes the finding, in one
//! transaction (`keep_finding_as_note`); cancelling, or closing it empty,
//! changes nothing. The reader's notes already on the verse are listed, and
//! never changed.
//!
//! The panel answers within the click or key that asks: opening and
//! closing, the controls that follow the text as it's typed, and the
//! discard prompt are written straight to their elements; the words it
//! shows are signals.

use std::cell::Cell;

use leptos::html;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::{Deserialize, Serialize};
use wasm_bindgen::JsValue;
use web_sys::{HtmlElement, KeyboardEvent, MouseEvent};

use crate::bridge;
use crate::card::{self, NoteDone};
use crate::dom::{self, focus, storage};
use crate::dto::{AddNoteArgs, DeleteNoteArgs, KeepFindingArgs, UpdateNoteArgs};
use crate::ipc;
use crate::note_text::{
    self, DRAFTS_KEY, Draft, DraftPassage, Drafts, Passage, PutBack, UNREADABLE_DRAFTS_KEY,
};

/// What the editor needs from the card to open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteRequest {
    /// `add`, `edit`, or `keep` ("Keep as mine" on an AI finding: adding a
    /// note, from the finding's words).
    pub mode: String,
    /// The note being edited.
    pub note: Option<NoteRef>,
    /// The verses the note is on.
    pub passage: Passage,
    /// The passage's reference, e.g. "John 3:16–18" (the title).
    pub reference: String,
    /// The translation whose text is quoted.
    pub code: String,
    /// The passage quoted, as markup: its verses as the reader draws them
    /// (`reader_text::verse_html`: KJV supplied words in italics, no note
    /// markers, escaped), with what the translation doesn't number said at
    /// the end (`card_text::note_passage_html`). Shown as it is.
    pub passage_html: String,
    /// When adding, the other notes on these verses, read-only.
    pub others: Vec<OtherNote>,
    /// "Keep as mine": the finding the note is made from.
    pub keep: Option<KeepRef>,
    /// The Library's Continue: the draft the editor would offer goes
    /// straight in the text box, as after Restore.
    pub restore: bool,
}

/// The AI finding "Keep as mine" makes a note of: its id and `created_at`
/// (which Keep sends back), and its words, which the editor opens with, all
/// selected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeepRef {
    pub id: i64,
    pub created_at: String,
    pub text: String,
}

/// The note being edited: its id, `created_at` (which Save and Delete send
/// back) and text (the rest stays the card's), as read from the backend's
/// note.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteRef {
    pub id: i64,
    pub created_at: String,
    pub body: String,
}

/// Another note on the passage, as the editor lists it: its reference,
/// the date it was written (as the backend writes dates) and its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtherNote {
    pub reference: String,
    pub date: String,
    pub body: String,
}

thread_local! {
    /// The editor, once it has mounted (`None` before: the card says it
    /// isn't available).
    static EDITOR: Cell<Option<Editor>> = const { Cell::new(None) };
}

/// Opens the editor for `request`, on `note` (the note being edited, as the
/// backend gave it, or `null`; handed back with `card::note_done`); closing
/// it gives focus back to `return_to`. Whether the editor is there to open.
pub fn open(request: NoteRequest, note: JsValue, return_to: Option<HtmlElement>) -> bool {
    EDITOR
        .get()
        .map(|editor| editor.open(request, note, return_to))
        .is_some()
}

/// The card's notes on `passage`, the passage they were listed for, have
/// changed: an open editor lists them if they're its own passage's
/// (`note_text::lists_others`).
pub fn show_others(passage: &Passage, others: Vec<OtherNote>) {
    let Some(editor) = EDITOR.get() else {
        return;
    };
    let open = editor.is_open();
    let ours = editor.session.with_value(|s| {
        s.as_ref().is_some_and(|s| {
            let editing = open.then_some(&s.request.passage);
            note_text::lists_others(editing, s.request.keep.is_some(), passage)
        })
    });
    if ours {
        editor.set_others(others);
    }
}

// ---- The drafts, as local storage keeps them.

/// The time, as drafts keep it (`Draft::at`).
pub fn now() -> f64 {
    js_sys::Date::now()
}

/// What local storage holds under [`DRAFTS_KEY`].
enum Stored {
    Nothing,
    Drafts(Drafts),
    /// Something that can't be read as drafts (not JSON, or not their
    /// shape), as it's written: moved aside before anything replaces it.
    Unreadable(String),
}

/// What's kept under [`DRAFTS_KEY`]; an error when local storage refuses
/// to say (or there's none), which is a failure to keep, never "none".
fn read_stored() -> Result<Stored, JsValue> {
    let storage = storage().ok_or_else(|| JsValue::from_str("local storage is not available"))?;
    let Some(text) = storage.get_item(DRAFTS_KEY)? else {
        return Ok(Stored::Nothing);
    };
    let drafts = js_sys::JSON::parse(&text)
        .ok()
        .and_then(|value| serde_wasm_bindgen::from_value::<Drafts>(value).ok());
    Ok(drafts.map_or(Stored::Unreadable(text), Stored::Drafts))
}

/// Every draft kept, for offering one or listing them: none if local
/// storage holds none, can't be read, or what it holds can't be read as
/// drafts. Reading writes nothing.
pub fn read_drafts() -> Drafts {
    match read_stored() {
        Ok(Stored::Drafts(drafts)) => drafts,
        _ => Drafts::default(),
    }
}

/// Keeps `drafts` in place of what's kept, in one write: if it fails
/// (local storage full, or refusing) what was kept stays exactly as it was.
/// No draft is ever dropped to make room, so typing in one note can't cost
/// another its draft. None left: the key goes.
fn write_drafts(drafts: &Drafts) -> Result<(), JsValue> {
    let storage = storage().ok_or_else(|| JsValue::from_str("local storage is not available"))?;
    if drafts.drafts.is_empty() {
        return storage.remove_item(DRAFTS_KEY);
    }
    let serializer = serde_wasm_bindgen::Serializer::json_compatible();
    let json = drafts
        .serialize(&serializer)
        .map_err(JsValue::from)
        .and_then(|value| js_sys::JSON::stringify(&value))?;
    storage.set_item(DRAFTS_KEY, &String::from(json))
}

/// Changes the drafts with `change`, dropping those too old or too many,
/// and keeps them if anything changed (`change` says whether it did).
/// Something unreadable kept is moved to [`UNREADABLE_DRAFTS_KEY`] first;
/// if that fails, nothing is written. An error is a failure to keep: what
/// was kept is as it was.
fn change_drafts(change: impl FnOnce(&mut Drafts) -> bool) -> Result<(), JsValue> {
    let (mut drafts, unreadable) = match read_stored()? {
        Stored::Nothing => (Drafts::default(), None),
        Stored::Drafts(drafts) => (drafts, None),
        Stored::Unreadable(text) => (Drafts::default(), Some(text)),
    };
    let pruned = drafts.prune(now());
    if !(change(&mut drafts) || pruned) {
        return Ok(());
    }
    if let Some(text) = unreadable {
        storage()
            .ok_or_else(|| JsValue::from_str("local storage is not available"))?
            .set_item(UNREADABLE_DRAFTS_KEY, &text)?;
    }
    write_drafts(&drafts)
}

/// [`change_drafts`] where a failure costs the reader nothing they typed
/// (a draft forgotten, or pruned): it's logged, and the page carries on.
fn change_drafts_or_log(change: impl FnOnce(&mut Drafts) -> bool) {
    if let Err(e) = change_drafts(change) {
        ipc::log_error("The note drafts couldn't be updated", &e);
    }
}

/// The drafts that are edits of saved notes (`Drafts::edits`), as kept
/// now: what replacing every note would lose (the import dialog says so).
pub fn edit_drafts() -> Vec<Draft> {
    read_drafts().edits(now()).into_iter().cloned().collect()
}

/// The Library's Discard: forgets the draft `key`, and gives it back for
/// its Undo ([`put_back_draft`]); `None` if there's none any more. An error
/// is a write refused: the draft is still kept, as it was.
pub fn take_draft(key: &str) -> Result<Option<Draft>, JsValue> {
    let mut taken = None;
    change_drafts(|drafts| {
        taken = drafts.take(key);
        taken.is_some()
    })?;
    Ok(taken)
}

/// The Library's Undo: keeps `draft` again as it was, unless a newer one
/// has taken its place (`Drafts::put_back`). An error is a write refused:
/// what's kept is as it was.
pub fn put_back_draft(draft: Draft) -> Result<PutBack, JsValue> {
    let mut done = PutBack::NewerKept;
    change_drafts(|drafts| {
        done = drafts.put_back(draft);
        done == PutBack::Back
    })?;
    Ok(done)
}

/// "John 3:16", or "John 3:16–18": a draft's passage, as the card names it.
pub fn draft_reference(passage: DraftPassage) -> String {
    let book = crate::page::book_name(passage.book).unwrap_or_else(|| "?".to_string());
    crate::card_text::reference(&book, passage.chapter, passage.start, passage.end)
}

/// Forgets the drafts of notes not among `ids`, every note there is: the
/// Library calls this with each list of notes it loads, so a note deleted
/// anywhere (or replaced by an import) takes its draft with it.
pub fn keep_drafts_of(ids: &[i64]) {
    change_drafts_or_log(|drafts| drafts.keep_notes(ids));
}

/// The note being written or edited, while the editor is open.
#[derive(Clone)]
struct Session {
    /// Each opening's own number: an answer for an editor since closed and
    /// opened again is not for this one.
    id: u64,
    request: NoteRequest,
    /// The note as the card sent it, handed back for its Undo.
    note: JsValue,
    /// What the editor opened with (the note's text, or nothing).
    initial: String,
    return_to: Option<HtmlElement>,
    /// Whose draft the text is (`note_text::draft_key`), and its verses.
    draft_key: String,
    draft_passage: DraftPassage,
    /// The draft offered when the editor opened, until it's restored or
    /// discarded.
    offered: Option<Draft>,
    /// Whether the text has been typed in (or a draft restored) since the
    /// editor opened: only then is it kept as a draft, so an offered draft
    /// stays until it's answered.
    typed: bool,
}

#[derive(Clone, Copy)]
struct Editor {
    session: StoredValue<Option<Session>, LocalStorage>,
    next_id: StoredValue<u64>,
    busy: StoredValue<bool>,
    /// The pause in typing being waited for, to keep a draft.
    draft_timer: StoredValue<Option<i32>>,
    /// What that timer calls: one callback, made once (`dom::kept_callback`).
    draft_later: StoredValue<Option<js_sys::Function>, LocalStorage>,
    title: RwSignal<String>,
    passage_html: RwSignal<String>,
    text_shown: RwSignal<String>,
    others: RwSignal<Vec<OtherNote>>,
    error: RwSignal<String>,
    /// What the draft offer says.
    draft_line: RwSignal<String>,
    /// Whether the editor says its text couldn't be kept as a draft
    /// (`note_text::NOT_KEPT`, with Copy text).
    not_kept: StoredValue<bool>,
    /// What Copy text says it did.
    copy_line: RwSignal<String>,
    overlay: NodeRef<html::Div>,
    panel: NodeRef<html::Div>,
    body: NodeRef<html::Div>,
    others_box: NodeRef<html::Details>,
    draft_box: NodeRef<html::Div>,
    draft_restore: NodeRef<html::Button>,
    draft_discard: NodeRef<html::Button>,
    input: NodeRef<html::Textarea>,
    copy_box: NodeRef<html::Div>,
    copy_button: NodeRef<html::Button>,
    length: NodeRef<html::P>,
    buttons: NodeRef<html::Div>,
    save: NodeRef<html::Button>,
    delete: NodeRef<html::Button>,
    discard: NodeRef<html::Div>,
    keep: NodeRef<html::Button>,
}

impl Editor {
    fn is_open(self) -> bool {
        self.overlay.get().is_some_and(|o| !o.hidden())
    }

    fn text(self) -> String {
        self.input.get().map(|i| i.value()).unwrap_or_default()
    }

    /// Save and Delete, the draft offer's Restore and Discard, and the
    /// length line, for the text as it is now.
    fn update_controls(self) {
        let text = self.text();
        let busy = self.busy.get_value();
        if let Some(save) = self.save.get() {
            save.set_disabled(!note_text::can_save(&text, busy));
        }
        for button in [self.delete, self.draft_restore, self.draft_discard] {
            if let Some(button) = button.get() {
                button.set_disabled(busy);
            }
        }
        if let Some(length) = self.length.get() {
            length.set_text_content(Some(&note_text::length_line(&text)));
        }
    }

    /// While a save or delete is on its way, through the refresh after it,
    /// the text is read-only (still focusable, and read out), so nothing
    /// typed meanwhile is lost when the editor closes, and Save stays off,
    /// so one save is one note. A draft offered stays as it is meanwhile:
    /// Restore and Discard are off too, so no draft is put in the text box
    /// (or forgotten) while the text that's going is on its way.
    fn set_busy(self, busy: bool) {
        if busy {
            self.cancel_draft_timer();
        }
        self.busy.set_value(busy);
        if let Some(input) = self.input.get() {
            input.set_read_only(busy);
        }
        self.update_controls();
    }

    /// When adding, the other notes on the passage, read-only.
    fn set_others(self, others: Vec<OtherNote>) {
        let adding = self.session.with_value(|s| {
            s.as_ref()
                .is_some_and(|s| matches!(s.request.mode.as_str(), "add" | "keep"))
        });
        let others = if adding { others } else { Vec::new() };
        if let Some(others_box) = self.others_box.get() {
            others_box.set_hidden(others.is_empty());
        }
        self.others.set(others);
    }

    // ---- Drafts.

    fn cancel_draft_timer(self) {
        dom::clear_timeout(self.draft_timer.get_value());
        self.draft_timer.set_value(None);
    }

    /// The pause in typing has come: the text is kept as a draft.
    fn on_draft_timer(self) {
        self.draft_timer.set_value(None);
        self.keep_draft();
    }

    /// Something was typed: the text is kept as a draft once typing
    /// pauses.
    fn on_typed(self) {
        self.session.update_value(|s| {
            if let Some(s) = s {
                s.typed = true;
            }
        });
        self.update_controls();
        self.cancel_draft_timer();
        let timer = self.draft_later.with_value(|later| {
            later
                .as_ref()
                .and_then(|later| dom::set_timeout(later, note_text::DRAFT_DELAY_MS))
        });
        match timer {
            Some(timer) => self.draft_timer.set_value(Some(timer)),
            None => self.keep_draft(),
        }
    }

    /// Keeps the text as the note's draft now, or forgets the draft when
    /// there's nothing worth keeping (`note_text::worth_keeping`); only
    /// once something's been typed, while the editor is open and nothing
    /// is being saved. Whether the text is safe to close on: kept, or
    /// nothing to keep. When it can't be kept the editor says so (once,
    /// however many pauses fail: see [`Self::set_not_kept`]), without
    /// moving focus.
    fn try_keep_draft(self) -> bool {
        self.cancel_draft_timer();
        if !self.is_open() || self.busy.get_value() {
            return true;
        }
        let Some((key, passage, initial)) = self.session.with_value(|s| {
            s.as_ref()
                .filter(|s| s.typed)
                .map(|s| (s.draft_key.clone(), s.draft_passage, s.initial.clone()))
        }) else {
            return true;
        };
        let text = self.text();
        if !note_text::worth_keeping(&text, &initial) {
            // Nothing typed is lost if this fails: the old draft stays.
            change_drafts_or_log(|drafts| drafts.remove(&key));
            return true;
        }
        let kept = change_drafts(|drafts| {
            drafts.put(Draft {
                key,
                passage,
                text,
                at: now(),
            });
            true
        });
        if let Err(e) = &kept
            && !self.not_kept.get_value()
        {
            ipc::log_error("A note draft couldn't be kept", e);
        }
        self.set_not_kept(kept.is_err());
        kept.is_ok()
    }

    /// [`Self::try_keep_draft`], for the timer and the events that keep the
    /// text as it is: a failure is said in the editor.
    fn keep_draft(self) {
        self.try_keep_draft();
    }

    /// Says, or stops saying, that the text couldn't be kept as a draft,
    /// with Copy text beside it. Only a change is written, so the alert is
    /// read out once when it begins, not at every pause that fails again.
    fn set_not_kept(self, not_kept: bool) {
        if self.not_kept.get_value() == not_kept {
            return;
        }
        self.not_kept.set_value(not_kept);
        self.copy_line.set(String::new());
        if let Some(copy_box) = self.copy_box.get() {
            copy_box.set_hidden(!not_kept);
        }
        if not_kept {
            self.error.set(note_text::NOT_KEPT.to_string());
        } else if self.error.with_untracked(|e| e == note_text::NOT_KEPT) {
            self.error.set(String::new());
        }
    }

    /// Copy text: the text box's text, exactly, to the clipboard, within
    /// the click or key press that asked (see `note_copy::write_text`);
    /// it says how that went.
    fn copy_text(self) {
        let Some(id) = self.session.with_value(|s| s.as_ref().map(|s| s.id)) else {
            return;
        };
        let written = crate::note_copy::write_text(&self.text());
        spawn_local(async move {
            let result = match written {
                Ok(promise) => wasm_bindgen_futures::JsFuture::from(promise)
                    .await
                    .map(drop),
                Err(e) => Err(e),
            };
            if !self.same_session(id) {
                return;
            }
            match result {
                Ok(()) => self.copy_line.set(note_text::TEXT_COPIED.to_string()),
                Err(e) => {
                    ipc::log_error("Failed to copy a note's text", &e);
                    self.copy_line
                        .set(note_text::copy_text_failed(&ipc::error_text(&e)));
                }
            }
        });
    }

    /// Forgets the draft `key` of the editor's opening `id`: its note was
    /// saved, discarded or deleted. Nothing more is kept as its draft
    /// while that opening lasts, unless something's typed again.
    fn forget_draft(self, id: u64, key: &str) {
        if self.same_session(id) {
            self.cancel_draft_timer();
            self.session.update_value(|s| {
                if let Some(s) = s {
                    s.typed = false;
                }
            });
        }
        change_drafts_or_log(|drafts| drafts.remove(key));
    }

    fn show_draft_offer(self, offered: Option<&Draft>) {
        self.draft_line.set(
            offered
                .map(|d| note_text::draft_offer(d.at, now()))
                .unwrap_or_default(),
        );
        if let Some(draft_box) = self.draft_box.get() {
            draft_box.set_hidden(offered.is_none());
        }
    }

    /// Restore: the draft goes in the text box, to be saved with Save (or
    /// kept as the draft it is). Not while a save or delete is on its way
    /// (see [`Self::set_busy`]).
    fn restore_draft(self) {
        if self.busy.get_value() {
            return;
        }
        let Some(offered) = self
            .session
            .with_value(|s| s.as_ref().and_then(|s| s.offered.clone()))
        else {
            return;
        };
        self.session.update_value(|s| {
            if let Some(s) = s {
                s.offered = None;
                s.typed = true;
            }
        });
        self.show_draft_offer(None);
        if let Some(input) = self.input.get() {
            input.set_value(&offered.text);
            focus(&input);
            let end = offered.text.encode_utf16().count() as u32;
            let _ = input.set_selection_range(end, end);
        }
        self.update_controls();
        self.keep_draft();
    }

    /// Discard: the draft offered is forgotten (unless what's typed since
    /// has taken its place), and the text box keeps what it has. Not while
    /// a save or delete is on its way (see [`Self::set_busy`]).
    fn discard_draft(self) {
        if self.busy.get_value() {
            return;
        }
        let Some((key, offered)) = self.session.with_value(|s| {
            s.as_ref()
                .and_then(|s| Some((s.draft_key.clone(), s.offered.clone()?)))
        }) else {
            return;
        };
        self.session.update_value(|s| {
            if let Some(s) = s {
                s.offered = None;
            }
        });
        self.show_draft_offer(None);
        change_drafts_or_log(|drafts| {
            let still = drafts
                .drafts
                .iter()
                .any(|d| d.key == key && d.text == offered.text);
            still && drafts.remove(&key)
        });
        if let Some(input) = self.input.get() {
            focus(&input);
        }
    }

    fn show_discard_prompt(self, show: bool) {
        if let Some(buttons) = self.buttons.get() {
            buttons.set_hidden(show);
        }
        if let Some(discard) = self.discard.get() {
            discard.set_hidden(!show);
        }
        if show && let Some(keep) = self.keep.get() {
            focus(&keep);
        }
    }

    /// Whether the editor is open holding something replacing it would
    /// lose: text changed from what it opened with, or a save or delete on
    /// its way.
    fn holds_unsaved(self) -> bool {
        if !self.is_open() {
            return false;
        }
        let text = self.text();
        self.busy.get_value()
            || self.session.with_value(|s| {
                s.as_ref()
                    .is_some_and(|s| note_text::changed(&text, &s.initial))
            })
    }

    fn open(self, request: NoteRequest, note: JsValue, return_to: Option<HtmlElement>) {
        // Never over unsaved text, whatever asked: the open note stays.
        if self.holds_unsaved() {
            crate::page::set_data_status(note_text::STILL_WRITING, true);
            return;
        }
        let id = self.next_id.get_value() + 1;
        self.next_id.set_value(id);
        let initial = match (&request.keep, &request.note) {
            (Some(keep), _) => keep.text.clone(),
            (None, Some(note)) => note.body.clone(),
            (None, None) => String::new(),
        };
        let keeping = request.keep.is_some();
        let editing = request.mode == "edit";
        let restore = request.restore;
        let draft_passage = DraftPassage {
            book: request.passage.book_id,
            chapter: request.passage.chapter,
            start: request.passage.start,
            end: request.passage.end,
        };
        let draft_key = note_text::draft_key(request.note.as_ref().map(|n| n.id), draft_passage);
        // A draft unlike what's saved is offered; any other of this note's
        // (what's saved now, or on other verses) is forgotten.
        let offered = read_drafts()
            .offer(&draft_key, draft_passage, &initial, now())
            .cloned();
        change_drafts_or_log(|drafts| offered.is_none() && drafts.remove(&draft_key));
        self.cancel_draft_timer();
        let code = request.code.to_uppercase();
        self.title.set(request.reference.clone());
        self.passage_html.set(request.passage_html.clone());
        self.text_shown.set(format!("Text shown: {code}"));
        let others = request.others.clone();
        self.session.set_value(Some(Session {
            id,
            request,
            note,
            initial: initial.clone(),
            return_to,
            draft_key,
            draft_passage,
            offered: offered.clone(),
            typed: false,
        }));
        self.show_draft_offer(offered.as_ref());
        if let Some(others_box) = self.others_box.get() {
            others_box.set_open(false);
        }
        self.set_others(others);
        self.error.set(String::new());
        self.not_kept.set_value(false);
        self.copy_line.set(String::new());
        if let Some(copy_box) = self.copy_box.get() {
            copy_box.set_hidden(true);
        }
        if let Some(input) = self.input.get() {
            input.set_value(&initial);
        }
        if let Some(delete) = self.delete.get() {
            delete.set_hidden(!editing);
        }
        self.show_discard_prompt(false);
        self.set_busy(false);
        if let Some(overlay) = self.overlay.get() {
            overlay.set_hidden(false);
        }
        let body = self.body.get();
        if let Some(body) = &body {
            body.set_scroll_top(0);
        }
        // Focus never scrolls the page behind; in a short window the
        // panel's own body scrolls to show the whole of the note.
        if let Some(input) = self.input.get() {
            focus(&input);
            let end = input.value().encode_utf16().count() as u32;
            // Kept from a finding, all of it is selected, as after Ctrl+A;
            // otherwise the caret is at the end.
            let start = if keeping { 0 } else { end };
            let _ = input.set_selection_range(start, end);
            if let Some(body) = &body {
                let below = input.get_bounding_client_rect().bottom()
                    - body.get_bounding_client_rect().bottom();
                if below > 0.0 {
                    body.set_scroll_top(body.scroll_top() + (below + 8.0) as i32);
                }
            }
        }
        if restore {
            self.restore_draft();
        }
    }

    fn close(self) {
        self.cancel_draft_timer();
        if let Some(overlay) = self.overlay.get() {
            overlay.set_hidden(true);
        }
        self.show_discard_prompt(false);
        let session = self.session.get_value();
        self.session.set_value(None);
        let note_id = session
            .as_ref()
            .and_then(|s| s.request.note.as_ref().map(|n| n.id));
        let mut target = session
            .and_then(|s| s.return_to)
            .filter(|el| dom::usable(el));
        if target.is_none()
            && let Some(id) = note_id
        {
            target = dom::query(&format!(".verse-notes .note-edit[data-note-id=\"{id}\"]"))
                .filter(|el| dom::usable(el));
        }
        if target.is_none() {
            target = dom::query(".verse-actions .verse-note-btn").filter(|el| dom::usable(el));
        }
        // Last, the active pane's heading: the first pane's may be hidden
        // (reading mode shows the active pane alone), and focusing it would
        // make that pane active (D-05).
        if target.is_none() {
            target = crate::pane::active().query(".chapter-main .chapter-heading");
            if let Some(heading) = &target {
                heading.set_tab_index(-1);
            }
        }
        if let Some(target) = target {
            focus(&target);
        }
    }

    /// Cancel, or Escape: closes at once if nothing changed, and otherwise
    /// asks first.
    fn request_close(self) {
        if self.busy.get_value() {
            return;
        }
        let changed = self.session.with_value(|s| {
            s.as_ref()
                .is_some_and(|s| note_text::changed(&self.text(), &s.initial))
        });
        if changed {
            self.show_discard_prompt(true);
        } else {
            self.close();
        }
    }

    /// The discard prompt's Discard: the text goes, and its draft with it.
    fn discard(self) {
        if let Some((id, key)) = self
            .session
            .with_value(|s| s.as_ref().map(|s| (s.id, s.draft_key.clone())))
        {
            self.forget_draft(id, &key);
        }
        self.close();
    }

    /// The discard prompt's Keep for later: the editor closes, the text
    /// kept as the note's draft, offered when it's opened again. If it
    /// can't be kept, the editor stays open with the text, the prompt goes
    /// (Save, Cancel and Delete are back), it says why, and focus goes to
    /// Copy text.
    fn keep_for_later(self) {
        self.session.update_value(|s| {
            if let Some(s) = s {
                s.typed = true;
            }
        });
        if self.try_keep_draft() {
            self.close();
            return;
        }
        self.show_discard_prompt(false);
        if let Some(copy) = self.copy_button.get() {
            focus(&copy);
        }
    }

    fn same_session(self, id: u64) -> bool {
        self.session
            .with_value(|s| s.as_ref().is_some_and(|s| s.id == id))
    }

    /// A note that can't be saved stays in the editor, with why.
    fn save(self) {
        let Some(session) = self.session.get_value() else {
            return;
        };
        if self.busy.get_value() || self.save.get().is_none_or(|b| b.disabled()) {
            return;
        }
        let body = self.text();
        self.error.set(String::new());
        self.set_busy(true);
        spawn_local(async move {
            let request = &session.request;
            let result = match (&request.keep, &request.note, request.mode.as_str()) {
                (Some(keep), _, _) => {
                    match ipc::args(&KeepFindingArgs {
                        id: keep.id,
                        created_at: &keep.created_at,
                        body: &body,
                    }) {
                        Ok(args) => {
                            ipc::invoke::<serde::de::IgnoredAny>("keep_finding_as_note", args)
                                .await
                                .map(drop)
                        }
                        Err(e) => Err(e),
                    }
                }
                (None, Some(note), "edit") => match ipc::args(&UpdateNoteArgs {
                    id: note.id,
                    created_at: &note.created_at,
                    body: &body,
                }) {
                    Ok(args) => ipc::invoke::<serde::de::IgnoredAny>("update_note", args)
                        .await
                        .map(drop),
                    Err(e) => Err(e),
                },
                _ => {
                    let passage = &request.passage;
                    let args = AddNoteArgs {
                        book_id: passage.book_id,
                        chapter: passage.chapter,
                        verse_start: passage.start,
                        verse_end: passage.end,
                        body: &body,
                    };
                    match ipc::args(&args) {
                        Ok(args) => ipc::invoke::<serde::de::IgnoredAny>("add_note", args)
                            .await
                            .map(drop),
                        Err(e) => Err(e),
                    }
                }
            };
            if result.is_ok() {
                self.forget_draft(session.id, &session.draft_key);
                if self.same_session(session.id) {
                    self.set_not_kept(false);
                }
            }
            if let Err(e) = result {
                ipc::log_error("Failed to save the note", &e);
                if self.same_session(session.id) {
                    self.set_busy(false);
                    self.error.set(format!(
                        "The note wasn’t saved: {} Your text is still here.",
                        ipc::error_text(&e)
                    ));
                    if let Some(input) = self.input.get() {
                        focus(&input);
                    }
                }
                return;
            }
            card::refresh_notes().await;
            if self.same_session(session.id) {
                self.close();
                self.set_busy(false);
            }
            let action = if session.request.mode == "edit" {
                NoteDone::Saved
            } else {
                NoteDone::Added
            };
            card::note_done(action);
        });
    }

    fn delete(self) {
        let Some(session) = self.session.get_value() else {
            return;
        };
        let Some((id, created_at)) = session
            .request
            .note
            .as_ref()
            .map(|n| (n.id, n.created_at.clone()))
        else {
            return;
        };
        if session.request.mode != "edit" || self.busy.get_value() {
            return;
        }
        self.error.set(String::new());
        self.set_busy(true);
        spawn_local(async move {
            let result = match ipc::args(&DeleteNoteArgs {
                id,
                created_at: &created_at,
            }) {
                Ok(args) => ipc::invoke_value("delete_note", args).await,
                Err(e) => Err(e),
            };
            let deleted = match result {
                Ok(deleted) => deleted,
                Err(e) => {
                    ipc::log_error("Failed to delete the note", &e);
                    if self.same_session(session.id) {
                        self.set_busy(false);
                        self.error
                            .set(format!("The note wasn’t deleted: {}", ipc::error_text(&e)));
                    }
                    return;
                }
            };
            self.forget_draft(session.id, &session.draft_key);
            // Its id may be the next note's (SQLite's row ids).
            crate::note_copy::forget(id);
            card::refresh_notes().await;
            if self.same_session(session.id) {
                self.close();
                self.set_busy(false);
            }
            // The note as it was, for the card's Undo.
            let gone = if deleted.is_null() || deleted.is_undefined() {
                session.note.clone()
            } else {
                deleted
            };
            card::note_done(NoteDone::Deleted(gone));
        });
    }

    fn on_keydown(self, event: KeyboardEvent) {
        if !self.is_open() {
            return;
        }
        event.stop_propagation();
        let discarding = self.discard.get().is_some_and(|d| !d.hidden());
        match event.key().as_str() {
            "Escape" => {
                event.prevent_default();
                if discarding {
                    self.show_discard_prompt(false);
                    if let Some(input) = self.input.get() {
                        focus(&input);
                    }
                } else {
                    self.request_close();
                }
            }
            "Enter" if (event.ctrl_key() || event.meta_key()) && !discarding => {
                event.prevent_default();
                self.save();
            }
            "Tab" => self.trap_tab(&event),
            _ => {}
        }
    }

    /// Tab and Shift+Tab wrap among the textarea, the buttons and the
    /// other notes' summary; focus that got out comes back in.
    fn trap_tab(self, event: &KeyboardEvent) {
        let Some(panel) = self.panel.get() else {
            return;
        };
        let stops = dom::focusable(&panel, "textarea, button, summary");
        dom::trap_tab_plain(event, &panel, &stops, false);
    }

    fn listen(self) {
        self.draft_later
            .set_value(Some(dom::kept_callback(move || self.on_draft_timer())));
        EDITOR.set(Some(self));
        dom::on_window_keydown(move |event: KeyboardEvent| self.on_keydown(event));
        // The text is kept at once when the window is hidden or closed,
        // loses focus, or the pointer leaves the page (on its way to the
        // window's close button: closing a window can end the page without
        // a `pagehide`).
        if let Some(window) = web_sys::window() {
            for name in ["pagehide", "blur"] {
                dom::on(&window, name, move |_| self.keep_draft());
            }
            if let Some(document) = window.document() {
                dom::on(&document, "visibilitychange", move |_| {
                    if bridge::document().is_some_and(|d| d.hidden()) {
                        self.keep_draft();
                    }
                });
                dom::on(&document, "mouseleave", move |_| self.keep_draft());
            }
        }
    }
}

/// The note editor, mounted once, hidden until the page opens it.
#[component]
pub fn NoteEditor() -> impl IntoView {
    let editor = Editor {
        session: StoredValue::new_local(None),
        next_id: StoredValue::new(0),
        busy: StoredValue::new(false),
        draft_timer: StoredValue::new(None),
        draft_later: StoredValue::new_local(None),
        title: RwSignal::new(String::new()),
        passage_html: RwSignal::new(String::new()),
        text_shown: RwSignal::new(String::new()),
        others: RwSignal::new(Vec::new()),
        error: RwSignal::new(String::new()),
        draft_line: RwSignal::new(String::new()),
        not_kept: StoredValue::new(false),
        copy_line: RwSignal::new(String::new()),
        overlay: NodeRef::new(),
        panel: NodeRef::new(),
        body: NodeRef::new(),
        others_box: NodeRef::new(),
        draft_box: NodeRef::new(),
        draft_restore: NodeRef::new(),
        draft_discard: NodeRef::new(),
        input: NodeRef::new(),
        copy_box: NodeRef::new(),
        copy_button: NodeRef::new(),
        length: NodeRef::new(),
        buttons: NodeRef::new(),
        save: NodeRef::new(),
        delete: NodeRef::new(),
        discard: NodeRef::new(),
        keep: NodeRef::new(),
    };
    editor.listen();

    let other_rows = move || {
        editor
            .others
            .get()
            .into_iter()
            .map(|n| {
                view! {
                    <li>
                        <span class="note-others-ref">{format!("{} · {}", n.reference, n.date)}</span>
                        <span class="note-others-body">{n.body}</span>
                    </li>
                }
            })
            .collect_view()
    };

    view! {
        <div
            id="note-overlay"
            class="modal-overlay"
            hidden
            node_ref=editor.overlay
            on:mousedown=move |ev: MouseEvent| {
                // Clicking the dimmed page behind the panel does nothing,
                // and leaves focus where it was.
                if let Some(overlay) = editor.overlay.get()
                    && dom::targets(&ev, &overlay)
                {
                    ev.prevent_default();
                }
            }
        >
            <div
                id="note-panel"
                class="modal-panel note-panel"
                role="dialog"
                aria-modal="true"
                aria-labelledby="note-title"
                aria-describedby="note-passage"
                node_ref=editor.panel
            >
                <div class="modal-body" node_ref=editor.body>
                    <h2 id="note-title" class="note-title">{move || editor.title.get()}</h2>
                    <blockquote
                        id="note-passage"
                        class="note-passage"
                        inner_html=move || editor.passage_html.get()
                    ></blockquote>
                    <p id="note-text-shown" class="note-text-shown">{move || editor.text_shown.get()}</p>
                    <details
                        id="note-others"
                        class="note-others"
                        hidden
                        node_ref=editor.others_box
                    >
                        <summary id="note-others-summary">
                            {move || format!("Other notes on these verses ({})", editor.others.with(Vec::len))}
                        </summary>
                        <ul id="note-others-list">{other_rows}</ul>
                    </details>
                    <label id="note-label" class="note-label" for="note-input">
                        {move || {
                            let title = editor.title.get();
                            if title.is_empty() { String::new() } else { format!("Your note on {title}") }
                        }}
                    </label>
                    <div id="note-draft" class="note-draft" hidden node_ref=editor.draft_box>
                        <p id="note-draft-text" class="note-draft-text" role="alert">{move || editor.draft_line.get()}</p>
                        <span class="note-draft-buttons">
                            <button
                                type="button"
                                id="note-draft-restore"
                                class="import-confirm"
                                aria-describedby="note-draft-text"
                                node_ref=editor.draft_restore
                                on:click=move |_| editor.restore_draft()
                            >
                                "Restore"
                            </button>
                            <button
                                type="button"
                                id="note-draft-discard"
                                class="reader-mode-btn"
                                aria-describedby="note-draft-text"
                                node_ref=editor.draft_discard
                                on:click=move |_| editor.discard_draft()
                            >
                                "Discard"
                            </button>
                        </span>
                    </div>
                    <textarea
                        id="note-input"
                        class="note-input"
                        rows="5"
                        aria-describedby="note-length note-error"
                        spellcheck="true"
                        node_ref=editor.input
                        on:input=move |_| editor.on_typed()
                        on:blur=move |_| editor.keep_draft()
                    ></textarea>
                    <p id="note-length" class="note-length" aria-live="polite" node_ref=editor.length></p>
                    <p id="note-error" class="note-error" role="alert">{move || editor.error.get()}</p>
                    <div id="note-not-kept" class="note-not-kept" hidden node_ref=editor.copy_box>
                        <button
                            type="button"
                            id="note-copy-text"
                            class="reader-mode-btn"
                            aria-describedby="note-error"
                            node_ref=editor.copy_button
                            on:click=move |_| editor.copy_text()
                        >
                            "Copy text"
                        </button>
                        <span id="note-copy-status" class="note-copy-status" role="status">
                            {move || editor.copy_line.get()}
                        </span>
                    </div>
                </div>
                <div id="note-buttons" class="modal-buttons note-buttons" node_ref=editor.buttons>
                    <button
                        type="button"
                        id="note-save"
                        class="import-confirm note-save"
                        disabled
                        node_ref=editor.save
                        on:click=move |_| editor.save()
                    >
                        "Save"
                    </button>
                    <button
                        type="button"
                        id="note-cancel"
                        class="reader-mode-btn"
                        on:click=move |_| editor.request_close()
                    >
                        "Cancel"
                    </button>
                    <button
                        type="button"
                        id="note-delete"
                        class="reader-mode-btn note-delete"
                        hidden
                        node_ref=editor.delete
                        on:click=move |_| editor.delete()
                    >
                        "Delete"
                    </button>
                </div>
                <div id="note-discard" class="modal-buttons note-buttons" hidden node_ref=editor.discard>
                    <p id="note-discard-question" class="note-discard-question" role="alert">
                        "Discard this note?"
                    </p>
                    <button
                        type="button"
                        id="note-discard-yes"
                        class="import-confirm"
                        on:click=move |_| editor.discard()
                    >
                        "Discard"
                    </button>
                    <button
                        type="button"
                        id="note-keep"
                        class="reader-mode-btn"
                        aria-describedby="note-discard-question"
                        node_ref=editor.keep
                        on:click=move |_| {
                            editor.show_discard_prompt(false);
                            if let Some(input) = editor.input.get() {
                                focus(&input);
                            }
                        }
                    >
                        "Keep editing"
                    </button>
                    <button
                        type="button"
                        id="note-keep-later"
                        class="reader-mode-btn"
                        aria-describedby="note-discard-question"
                        title="Close, and offer this text again when the note is opened"
                        on:click=move |_| editor.keep_for_later()
                    >
                        "Keep for later"
                    </button>
                </div>
            </div>
        </div>
    }
}
