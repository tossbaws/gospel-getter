//! The Library's tabs and its three lists: Bookmarks, Highlights (every
//! highlighted passage, with a color filter) and Notes, each row one link
//! to its passage with its own × or Edit beside it, and Open beside.
//!
//! The Library is one of the page's surfaces: `surfaces` opens and closes
//! `#library-panel` (not in reading mode), keeps one surface open at a
//! time and focuses the chosen tab when it opens. This draws what's
//! inside it (put there by [`place`]), switches the tabs, loads the lists
//! and acts on their rows: opening a row closes the Library and has the
//! reader jump to the passage (a note's Edit then has the page open the
//! note editor), and a row's Open beside closes it and opens the passage
//! in the second pane (`reader::open_beside`, S8);
//! removing a bookmark or a highlight keeps focus in the list, on the next
//! row, once the list is reloaded, but only while the Library still owns
//! focus (GG-11): nothing newer since (another tab, the color filter, any
//! header surface opened or closed, the Library's own among them), the
//! Library still open on that list, focus still in it or nowhere (the row
//! it was on gone), and the row there to take it. Otherwise focus stays
//! where the reader has put it since: a note editor, the search box.
//!
//! The Notes tab has a search box at its top: typing in it filters the
//! list (on the notes already loaded, once typing pauses for
//! `SEARCH_DELAY_MS`), says how many of how many it shows, and marks what
//! it found in each row; Escape in it clears it first. What finds a note
//! and what's marked is `library_text`'s. A note's row shows its start as
//! Markdown, run onto one line (`note_markdown`), beside the row's link
//! rather than in it, so the links in the note are links of their own;
//! its Edit and Copy as Markdown follow.
//!
//! Above the notes, only when there are any, are the drafts on this
//! computer (text typed in the note editor and not saved, `note_text`):
//! those the editor would offer, newest first, the first few until "Show
//! all" is pressed, filtered by the same search. Continue opens the
//! passage and the editor with the draft's text in it; Discard forgets the
//! draft, with Undo in the toast. They're read again as the Library opens,
//! as the notes load (which a save, a delete and an import have them do)
//! and after a Discard or its Undo, and reading them writes nothing.
//!
//! Boot, an import, a translation switch and the card ask for the lists to
//! be reloaded ([`refresh`]), and `page` and the card are given what the
//! welcome and the reader's own marks need as each list loads
//! (`page::library_loaded`, then `card::library_loaded`): each list is
//! asked of the backend here, once per reload, never there too. Only the latest of
//! overlapping reloads of a list is shown (each list has its own token).
//!
//! The Notes tab also lists the AI-flagged findings an agent saved at the
//! reader's request (C4), apart from "My notes" under their own heading,
//! grouped by request: each with who found them, how many verses and when,
//! its verses (each opening its passage) and "Remove all", which removes
//! them together, with Undo in the toast (`findings`). They're read again
//! each time the Library opens and whenever the notes are, so what an agent
//! saved while the app was open shows then.
//!
//! The tabs answer within the click or key; the lists are signals.

use std::cell::Cell;

use leptos::html;
use leptos::prelude::*;
use leptos::task::{spawn_local, tick};
use serde::de::DeserializeOwned;
use wasm_bindgen::prelude::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Element, HtmlElement, KeyboardEvent, MouseEvent};

use crate::bridge;
use crate::card::{self, Writing};
use crate::card_text::{OPEN_BESIDE, UNDO_MS, beside_label};
use crate::dom::{self, closest, data_number};
use crate::dto::{
    Bookmark, FindingRequest, HighlightPassage, Note, PassageArgs, RemoveBookmarkArgs,
    TranslationArgs,
};
use crate::findings_text;
use crate::intent::{Claim, Generation};
use crate::ipc;
use crate::library_text::{self as text, List};
use crate::note_editor::{self, draft_reference};
use crate::note_markdown::{self, Layout};
use crate::note_text::{self, Draft, DraftPassage, Drafts, PutBack, Saved};
use crate::surfaces::{self, Surface};

/// A list as last shown: its rows, or why it couldn't be loaded (or a row
/// removed) in place of them. The rows stay meanwhile: the color filter
/// shows them again.
#[derive(Clone)]
struct Shown<T> {
    items: Vec<T>,
    error: Option<String>,
}

impl<T> Shown<T> {
    fn rows(items: Vec<T>) -> Self {
        Self { items, error: None }
    }
}

/// The count beside a tab: how many rows, or nothing before the first
/// answer or after a failure.
fn count<T>(shown: Option<&Shown<T>>) -> String {
    match shown {
        Some(Shown { items, error: None }) => items.len().to_string(),
        _ => String::new(),
    }
}

/// A note in the list, with the note as the backend gave it, which the
/// page's note editor is opened on, and what the search looks for in it.
#[derive(Clone)]
struct NoteRow {
    note: Note,
    raw: JsValue,
    search: text::Searchable,
}

impl NoteRow {
    fn new(note: Note, raw: JsValue) -> Self {
        let search = text::Searchable::new(
            note.book_id,
            &note.book_name,
            note.chapter,
            (note.verse_start, note.verse_end),
            &note.body,
        );
        Self { note, raw, search }
    }
}

/// The drafts as last read, and when the Library was last opened: "2 hours
/// ago" is worked out then, so it doesn't change under the reader.
struct DraftsRead {
    drafts: Drafts,
    opened: f64,
}

/// A draft in the list, and what the search looks for in it.
#[derive(Clone, PartialEq)]
struct DraftRow {
    draft: Draft,
    reference: String,
    /// "New note · 2 hours ago".
    meta: String,
    search: text::Searchable,
}

impl DraftRow {
    fn new(draft: Draft, opened: f64) -> Self {
        let DraftPassage {
            book,
            chapter,
            start,
            end,
        } = draft.passage;
        Self {
            reference: draft_reference(draft.passage),
            meta: text::draft_meta(
                draft.edits_note().is_some(),
                &note_text::ago(opened - draft.at),
            ),
            search: text::Searchable::new(
                book,
                &crate::page::book_name(book).unwrap_or_default(),
                chapter,
                (start, end),
                &draft.text,
            ),
            draft,
        }
    }
}

thread_local! {
    /// The Library, once it has mounted (`None` before: see `page`).
    static LIBRARY: Cell<Option<Library>> = const { Cell::new(None) };
}

/// Has the Library reload `lists` (`bookmarks`, `highlights`, `notes`;
/// the findings come with the notes): each named starts reloading now. A
/// promise that settles once each has its answer shown (or is dropped, when
/// a newer reload of the same list has been asked for: only the latest of
/// overlapping reloads shows), or `None` if the Library isn't there yet.
pub fn refresh(lists: &[&str]) -> Option<js_sys::Promise> {
    LIBRARY.get().map(|library| library.refresh(lists))
}

/// A header surface opened (`surfaces`): a removal waiting to move focus
/// is let go, as any surface opening or closing (the Library's own among
/// them, and a modal's, which closes them) is newer than it; and the
/// Library opening reads the drafts again, folded, and the findings (an
/// agent may have saved some while the app was open).
pub fn surface_opened(surface: Surface) {
    let Some(library) = LIBRARY.get() else {
        return;
    };
    library.focus.update_value(Generation::cancel);
    if surface == Surface::Library {
        library.drafts_unfolded.set(false);
        library.drafts.set(DraftsRead {
            drafts: note_editor::read_drafts(),
            opened: note_editor::now(),
        });
        spawn_local(library.reload_findings());
    }
}

/// A header surface closed (`surfaces`): a removal waiting to move focus is
/// let go (see [`surface_opened`]).
pub fn surface_closed() {
    if let Some(library) = LIBRARY.get() {
        library.focus.update_value(Generation::cancel);
    }
}

/// A list has loaded (`items`, the backend's answer as it came, or `null`
/// if it failed): `page` keeps the notes' count, the card the bookmarks.
fn loaded(list: List, items: &JsValue) {
    crate::page::library_loaded(list, items);
    card::library_loaded(list, items);
}

#[derive(Clone, Copy)]
struct Library {
    /// `None` until the list's first answer: the list is empty, and its
    /// count blank.
    bookmarks: RwSignal<Option<Shown<Bookmark>>>,
    highlights: RwSignal<Option<Shown<HighlightPassage>>>,
    notes: RwSignal<Option<Shown<NoteRow>>, LocalStorage>,
    drafts: RwSignal<DraftsRead>,
    /// The drafts listed, before the search filters them. A memo, so notes
    /// reloaded with nothing changed for the drafts leave their rows, and
    /// focus in them, alone.
    draft_rows: Memo<Vec<DraftRow>>,
    /// Whether "Show all" has been pressed since the Library opened.
    drafts_unfolded: RwSignal<bool>,
    draft_box: NodeRef<html::Div>,
    /// The AI findings, by request; and their latest reload.
    findings: RwSignal<Option<Shown<FindingRequest>>>,
    findings_token: StoredValue<u64>,
    finding_box: NodeRef<html::Div>,
    /// The color filter: `all` or a color, for this session only.
    filter: RwSignal<String>,
    /// What the Notes tab's search box held when typing last paused (the
    /// list follows this), for this session only.
    query: RwSignal<String>,
    /// The pause being waited for, if one is.
    search_timer: StoredValue<Option<i32>>,
    /// What that timer calls: one callback, made once (`dom::kept_callback`).
    search_later: StoredValue<Option<js_sys::Function>, LocalStorage>,
    note_search: NodeRef<html::Input>,
    /// Each list's latest reload, by `List::index`.
    tokens: StoredValue<[u64; 3]>,
    /// Each list's latest load, by `List::index`: settled once its answer is
    /// shown, or dropped as out of date ([`Library::reload`]).
    loads: StoredValue<[Option<js_sys::Promise>; 3], LocalStorage>,
    /// A removal waiting to move focus to the next row: claimed by each
    /// removal, cancelled by a tab switched, the color filter changed, and
    /// any header surface opening or closing ([`Library::refocus`]).
    focus: StoredValue<Generation>,
    tabs: [NodeRef<html::Button>; 3],
    panels: [NodeRef<html::Div>; 3],
    bookmark_list: NodeRef<html::Ul>,
    highlight_filter: NodeRef<html::Div>,
    highlight_list: NodeRef<html::Ul>,
    note_list: NodeRef<html::Ul>,
}

/// The answer to `cmd`, as the rows and as it came.
async fn fetch<T: DeserializeOwned>(cmd: &str, args: JsValue) -> Result<(T, JsValue), JsValue> {
    let raw = ipc::invoke_value(cmd, args).await?;
    let items = serde_wasm_bindgen::from_value(raw.clone()).map_err(JsValue::from)?;
    Ok((items, raw))
}

/// The translation previewed: its code's arguments.
fn translation_args(code: &str) -> Result<JsValue, JsValue> {
    ipc::args(&TranslationArgs {
        translation_code: code,
    })
}

/// The element an event happened on.
fn target_of(event: &web_sys::Event) -> Option<Element> {
    event.target()?.dyn_into::<Element>().ok()
}

/// A plain `focus()`.
fn focus_plain(el: &HtmlElement) {
    let _ = el.focus();
}

impl Library {
    fn new() -> Self {
        let notes = RwSignal::new_local(None);
        let drafts = RwSignal::new(DraftsRead {
            drafts: Drafts::default(),
            opened: note_editor::now(),
        });
        Self {
            bookmarks: RwSignal::new(None),
            highlights: RwSignal::new(None),
            notes,
            drafts,
            draft_rows: Memo::new(move |_| {
                notes.with(|notes| drafts.with(|read| draft_rows(read, notes.as_ref())))
            }),
            drafts_unfolded: RwSignal::new(false),
            draft_box: NodeRef::new(),
            findings: RwSignal::new(None),
            findings_token: StoredValue::new(0),
            finding_box: NodeRef::new(),
            filter: RwSignal::new(text::ALL.to_string()),
            query: RwSignal::new(String::new()),
            search_timer: StoredValue::new(None),
            search_later: StoredValue::new_local(None),
            note_search: NodeRef::new(),
            tokens: StoredValue::new([0; 3]),
            loads: StoredValue::new_local([None, None, None]),
            focus: StoredValue::new(Generation::default()),
            tabs: [NodeRef::new(), NodeRef::new(), NodeRef::new()],
            panels: [NodeRef::new(), NodeRef::new(), NodeRef::new()],
            bookmark_list: NodeRef::new(),
            highlight_filter: NodeRef::new(),
            highlight_list: NodeRef::new(),
            note_list: NodeRef::new(),
        }
    }

    // ---- The tabs: the one chosen is kept for this session only.

    fn select_tab(self, index: usize, focus: bool) {
        // Another list (or this one again): a removal's focus is let go.
        self.focus.update_value(Generation::cancel);
        for (i, (tab, panel)) in self.tabs.iter().zip(&self.panels).enumerate() {
            let selected = i == index;
            if let Some(tab) = tab.get_untracked() {
                let _ = tab.set_attribute("aria-selected", if selected { "true" } else { "false" });
                tab.set_tab_index(if selected { 0 } else { -1 });
                if selected && focus {
                    focus_plain(&tab);
                }
            }
            if let Some(panel) = panel.get_untracked() {
                panel.set_hidden(!selected);
            }
        }
    }

    /// Which tab `el` is (or is in).
    fn tab_index(self, el: &Element) -> Option<usize> {
        let tab = closest(el, "[role=\"tab\"]")?;
        self.tabs.iter().position(|t| {
            t.get_untracked()
                .is_some_and(|t| dom::same(Some(&tab), t.as_ref()))
        })
    }

    fn on_tab_click(self, event: &MouseEvent) {
        if let Some(index) = target_of(event).and_then(|el| self.tab_index(&el)) {
            self.select_tab(index, false);
        }
    }

    /// Arrow keys, Home and End move between the tabs, and are no chapter
    /// turn: they stop here, before the keyboard dispatcher (`keyboard`).
    fn on_tab_key(self, event: &KeyboardEvent) {
        let Some(index) = target_of(event).and_then(|el| self.tab_index(&el)) else {
            return;
        };
        let Some(next) = text::tab_after(index, self.tabs.len(), &event.key()) else {
            return;
        };
        event.prevent_default();
        event.stop_propagation();
        self.select_tab(next, true);
    }

    // ---- Loading: only the latest reload of a list is shown.

    /// Starts reloading `list` (its token taken, and the translation read,
    /// now); the future finishes once the answer is shown. If it's dropped
    /// because a newer reload was asked for, it finishes when that one does,
    /// so whoever waits on it (a card's bookmark, say) finds the list as new
    /// as what it changed, never the list from before.
    fn reload(self, list: List) -> impl Future<Output = ()> + 'static {
        let index = list.index();
        self.tokens.update_value(|t| t[index] += 1);
        let token = self.tokens.with_value(|t| t[index]);
        let code = bridge::translation_code();
        let load = wasm_bindgen_futures::future_to_promise(async move {
            match list {
                List::Bookmarks => self.load_bookmarks(token, &code).await,
                List::Highlights => self.load_highlights(token, &code).await,
                List::Notes => self.load_notes(token).await,
            }
            Ok(JsValue::UNDEFINED)
        });
        self.loads.update_value(|l| l[index] = Some(load.clone()));
        async move {
            let (mut load, mut token) = (Some(load), token);
            while let Some(waiting) = load.take() {
                let _ = wasm_bindgen_futures::JsFuture::from(waiting).await;
                // Dropped for a newer reload, asked for after this one: it
                // finishes when that one does.
                let latest = self.tokens.with_value(|t| t[index]);
                if latest != token {
                    (load, token) = (self.loads.with_value(|l| l[index].clone()), latest);
                }
            }
            tick().await;
        }
    }

    fn current(self, list: List, token: u64) -> bool {
        self.tokens.with_value(|t| t[list.index()] == token)
    }

    async fn load_bookmarks(self, token: u64, code: &str) {
        let answer = match translation_args(code) {
            Ok(args) => fetch::<Vec<Bookmark>>("list_bookmarks", args).await,
            Err(e) => Err(e),
        };
        if !self.current(List::Bookmarks, token) {
            return;
        }
        match answer {
            Ok((items, raw)) => {
                self.bookmarks.set(Some(Shown::rows(items)));
                loaded(List::Bookmarks, &raw);
            }
            Err(e) => {
                ipc::log_error("Failed to load bookmarks", &e);
                self.show_error(
                    List::Bookmarks,
                    List::Bookmarks.load_failed(&ipc::error_text(&e)),
                );
                loaded(List::Bookmarks, &JsValue::NULL);
            }
        }
    }

    async fn load_highlights(self, token: u64, code: &str) {
        let answer = match translation_args(code) {
            Ok(args) => fetch::<Vec<HighlightPassage>>("list_highlight_passages", args).await,
            Err(e) => Err(e),
        };
        if !self.current(List::Highlights, token) {
            return;
        }
        match answer {
            Ok((items, _)) => self.highlights.set(Some(Shown::rows(items))),
            Err(e) => {
                ipc::log_error("Failed to load highlighted passages", &e);
                self.show_error(
                    List::Highlights,
                    List::Highlights.load_failed(&ipc::error_text(&e)),
                );
            }
        }
    }

    async fn load_notes(self, token: u64) {
        let answer = fetch::<Vec<Note>>("list_all_notes", JsValue::UNDEFINED).await;
        if !self.current(List::Notes, token) {
            return;
        }
        match answer {
            Ok((items, raw)) => {
                // Every note there is: a draft of any other goes.
                note_editor::keep_drafts_of(&items.iter().map(|note| note.id).collect::<Vec<_>>());
                let raw = js_sys::Array::from(&raw);
                let rows = items
                    .into_iter()
                    .zip(raw.iter())
                    .map(|(note, raw)| NoteRow::new(note, raw))
                    .collect();
                self.notes.set(Some(Shown::rows(rows)));
                self.read_drafts();
                loaded(List::Notes, &raw);
            }
            Err(e) => {
                ipc::log_error("Failed to load notes", &e);
                self.show_error(List::Notes, List::Notes.load_failed(&ipc::error_text(&e)));
                self.read_drafts();
                loaded(List::Notes, &JsValue::NULL);
            }
        }
    }

    /// Reloads the AI findings; the future finishes once the answer is shown
    /// (or dropped for a newer reload).
    fn reload_findings(self) -> impl Future<Output = ()> + 'static {
        self.findings_token.update_value(|t| *t += 1);
        let token = self.findings_token.get_value();
        // Asked now, within what asked for it (the Library opening, say),
        // as the other lists are.
        let sent = ipc::send("list_finding_requests", JsValue::UNDEFINED);
        async move {
            let answer = match sent {
                Ok(sent) => wasm_bindgen_futures::JsFuture::from(sent)
                    .await
                    .and_then(|raw| {
                        serde_wasm_bindgen::from_value::<Vec<FindingRequest>>(raw.clone())
                            .map(|groups| (groups, raw))
                            .map_err(JsValue::from)
                    }),
                Err(e) => Err(e),
            };
            if self.findings_token.get_value() != token {
                return;
            }
            match answer {
                Ok((groups, _)) => self.findings.set(Some(Shown::rows(groups))),
                Err(e) => {
                    ipc::log_error("Failed to load the AI findings", &e);
                    let message = format!(
                        "The AI findings couldn\u{2019}t be loaded: {}",
                        ipc::error_text(&e)
                    );
                    self.findings.update(|s| match s {
                        Some(shown) => shown.error = Some(message),
                        None => {
                            *s = Some(Shown {
                                items: Vec::new(),
                                error: Some(message),
                            })
                        }
                    });
                }
            }
            tick().await;
        }
    }

    /// A click in the findings: a verse opens its passage; "Remove all"
    /// removes its request's findings.
    fn on_finding_click(self, event: &MouseEvent) {
        let Some(target) = target_of(event) else {
            return;
        };
        if let Some(remove) = closest(&target, ".finding-remove-all") {
            let Some(request) = remove.get_attribute("data-request") else {
                return;
            };
            spawn_local(async move {
                if let Err(message) = crate::findings::remove_request(request.clone()).await {
                    crate::page::set_data_status(
                        &format!(
                            "The findings for \u{201c}{request}\u{201d} weren\u{2019}t removed: \
                             {message}"
                        ),
                        true,
                    );
                }
            });
            return;
        }
        let Some(open) = closest(&target, ".finding-open") else {
            return;
        };
        let Some(id) = data_number::<i64>(&open, "data-finding-id") else {
            return;
        };
        let found = self.findings.with_untracked(|s| {
            s.as_ref()?
                .items
                .iter()
                .flat_map(|g| &g.findings)
                .find(|f| f.id == id)
                .cloned()
        });
        if let Some(f) = found {
            Self::open(
                PassageArgs {
                    book_id: f.book_id,
                    chapter: f.chapter,
                    verse_start: f.verse_start,
                    verse_end: f.verse_end,
                },
                None,
            );
        }
    }

    /// Shows `message` in place of `list`'s rows (which it keeps).
    fn show_error(self, list: List, message: String) {
        fn set<T>(shown: &mut Option<Shown<T>>, message: String) {
            match shown {
                Some(shown) => shown.error = Some(message),
                None => {
                    *shown = Some(Shown {
                        items: Vec::new(),
                        error: Some(message),
                    })
                }
            }
        }
        match list {
            List::Bookmarks => self.bookmarks.update(|s| set(s, message)),
            List::Highlights => self.highlights.update(|s| set(s, message)),
            List::Notes => self.notes.update(|s| set(s, message)),
        }
    }

    /// Lists asked for: each named starts reloading now, and the promise
    /// settles once all have (each with this answer or a newer one shown,
    /// see [`Library::reload`]).
    fn refresh(self, lists: &[&str]) -> js_sys::Promise {
        let reloads = js_sys::Array::new();
        // The findings sit with the notes, and reload with them.
        if lists
            .iter()
            .any(|&name| name == "findings" || name == "notes")
        {
            let reload = self.reload_findings();
            reloads.push(&wasm_bindgen_futures::future_to_promise(async move {
                reload.await;
                Ok(JsValue::UNDEFINED)
            }));
        }
        for list in lists.iter().filter_map(|name| List::named(name)) {
            let reload = self.reload(list);
            reloads.push(&wasm_bindgen_futures::future_to_promise(async move {
                reload.await;
                Ok(JsValue::UNDEFINED)
            }));
        }
        js_sys::Promise::all(&reloads)
    }

    // ---- The rows' clicks.

    /// A row is one link to its passage: a click anywhere on it outside its
    /// own buttons is a click on its `.bookmark-open` (a draft's row's
    /// Continue). Any other click goes to `on_button`, with the element
    /// clicked.
    fn on_list_click(event: &MouseEvent, on_button: impl FnOnce(Element)) {
        let Some(target) = target_of(event) else {
            return;
        };
        if closest(&target, "button, a, input").is_none() {
            let open = closest(&target, ".bookmark-item")
                .and_then(|row| {
                    row.query_selector(".bookmark-open, .draft-continue")
                        .ok()
                        .flatten()
                })
                .and_then(|open| open.dyn_into::<HtmlElement>().ok());
            if let Some(open) = open {
                open.click();
            }
            return;
        }
        on_button(target);
    }

    /// Moves focus to `target` after a removal from `list` (which claimed
    /// [`Library::focus`] as `claim`) has been reloaded, only if the Library
    /// still owns focus: nothing newer since (another tab, the filter, a
    /// surface opened or closed), the Library still the surface shown with
    /// `list`'s tab chosen, focus still in the Library or nowhere (the row
    /// it was on removed), and `target` there and shown. Otherwise focus is
    /// left where it is.
    fn refocus(self, claim: Option<Claim>, list: List, target: Option<HtmlElement>) {
        let chosen = self.tabs[list.index()]
            .get_untracked()
            .is_some_and(|tab| tab.get_attribute("aria-selected").as_deref() == Some("true"));
        let panel = bridge::document().and_then(|d| d.get_element_by_id("library-panel"));
        let body = bridge::document().and_then(|d| d.body());
        let focus_free = dom::active_element().is_none_or(|active| {
            body.as_ref()
                .is_some_and(|body| dom::same(Some(&active), body))
                || panel
                    .as_ref()
                    .is_some_and(|panel| panel.contains(Some(&active)))
        });
        let owns = claim.is_some_and(|claim| self.focus.with_value(|g| g.holds(claim)))
            && surfaces::current() == Some(Surface::Library)
            && chosen
            && focus_free;
        if let Some(target) = target.filter(|t| owns && dom::usable(t)) {
            focus_plain(&target);
        }
    }

    /// Opens a passage: the Library closes (focus back to its button, or
    /// left for the editor), and the reader jumps there, then opens the
    /// editor on what's to be written, if anything is.
    fn open(passage: PassageArgs, writing: Option<Writing>) {
        surfaces::close(writing.is_none());
        crate::reader::open(
            crate::pane::active(),
            &crate::reader::OpenPassage {
                book_id: passage.book_id,
                chapter: passage.chapter,
                verse_start: Some(passage.verse_start),
                verse_end: Some(passage.verse_end),
            },
            writing,
        );
    }

    /// A row's Open beside: the Library closes (focus back to its button),
    /// and the passage opens in the second pane, as
    /// `gospelGetterPanes.openBeside` opens it (S12, S13, D9).
    fn open_beside(passage: PassageArgs) {
        surfaces::close(true);
        let load = crate::reader::open_beside(
            &crate::reader::OpenPassage {
                book_id: passage.book_id,
                chapter: passage.chapter,
                verse_start: Some(passage.verse_start),
                verse_end: Some(passage.verse_end),
            },
            None,
        );
        spawn_local(async move {
            load.await;
        });
    }

    /// Opens the row's passage (`open`, with a note to edit), or beside
    /// it, as `button` (the row's link, Edit or Open beside) says.
    fn open_from(button: &Element, passage: PassageArgs, writing: Option<Writing>) {
        if button.class_list().contains("library-beside") {
            Self::open_beside(passage);
        } else {
            Self::open(passage, writing);
        }
    }

    fn on_bookmark_click(self, target: Element) {
        let remove = closest(&target, ".bookmark-remove");
        let open = closest(&target, ".bookmark-open, .library-beside");
        let Some(button) = remove.as_ref().or(open.as_ref()) else {
            return;
        };
        let Some(id) = data_number::<i64>(button, "data-bookmark-id") else {
            return;
        };
        let found = self.bookmarks.with_untracked(|s| {
            let items = &s.as_ref()?.items;
            let index = items.iter().position(|b| b.id == id)?;
            Some((index, items[index].clone()))
        });
        let Some((index, bookmark)) = found else {
            return;
        };
        if remove.is_none() {
            Self::open_from(
                button,
                PassageArgs {
                    book_id: bookmark.book_id,
                    chapter: bookmark.chapter,
                    verse_start: bookmark.verse_start,
                    verse_end: bookmark.verse_end,
                },
                None,
            );
            return;
        }
        let claim = self.focus.try_update_value(Generation::claim);
        spawn_local(async move {
            let args = RemoveBookmarkArgs {
                id,
                created_at: &bookmark.created_at,
            };
            let removed = match ipc::args(&args) {
                Ok(args) => ipc::invoke_value("remove_bookmark", args).await,
                Err(e) => Err(e),
            };
            if let Err(e) = removed {
                ipc::log_error("Failed to remove bookmark", &e);
                self.show_error(
                    List::Bookmarks,
                    text::remove_failed(&bookmark.reference, &ipc::error_text(&e)),
                );
                return;
            }
            self.reload(List::Bookmarks).await;
            // Keep keyboard focus in the list, on the next bookmark.
            let next = self
                .bookmark_list
                .get_untracked()
                .and_then(|list| list.query_selector_all(".bookmark-remove").ok())
                .map(|found| dom::elements(&found))
                .and_then(|buttons| {
                    text::next_after_removing(index, buttons.len()).map(|i| buttons[i].clone())
                })
                .or_else(|| self.tabs[0].get_untracked().map(Into::into));
            self.refocus(claim, List::Bookmarks, next);
        });
    }

    fn on_highlight_click(self, target: Element) {
        let remove = closest(&target, ".bookmark-remove");
        let open = closest(&target, ".bookmark-open, .library-beside");
        let Some(button) = remove.as_ref().or(open.as_ref()) else {
            return;
        };
        let Some(index) = data_number::<usize>(button, "data-index") else {
            return;
        };
        let Some(passage) = self
            .highlights
            .with_untracked(|s| s.as_ref()?.items.get(index).cloned())
        else {
            return;
        };
        let args = PassageArgs {
            book_id: passage.book_id,
            chapter: passage.chapter,
            verse_start: passage.verse_start,
            verse_end: passage.verse_end,
        };
        let Some(remove) = remove else {
            Self::open_from(button, args, None);
            return;
        };
        let list = self.highlight_list;
        let buttons = move || {
            list.get_untracked()
                .and_then(|list| list.query_selector_all(".bookmark-remove").ok())
                .map(|found| dom::elements(&found))
                .unwrap_or_default()
        };
        let position = buttons()
            .iter()
            .position(|b| dom::same(Some(&remove), b.as_ref()));
        let claim = self.focus.try_update_value(Generation::claim);
        spawn_local(async move {
            let removed = match ipc::args(&args) {
                Ok(args) => ipc::invoke_value("remove_highlight", args).await,
                Err(e) => Err(e),
            };
            if let Err(e) = removed {
                ipc::log_error("Failed to remove highlight", &e);
                self.show_error(
                    List::Highlights,
                    text::remove_failed(&passage.reference, &ipc::error_text(&e)),
                );
                return;
            }
            // The reader's highlights, then this list.
            card::refresh_highlights().await;
            self.reload(List::Highlights).await;
            // Keep keyboard focus in the list, on the next passage, or on
            // the filter once the list is empty.
            let buttons = buttons();
            let next = position
                .and_then(|p| text::next_after_removing(p, buttons.len()))
                .map(|i| buttons[i].clone())
                .or_else(|| {
                    self.highlight_filter
                        .get_untracked()
                        .and_then(|f| f.query_selector("[aria-pressed=\"true\"]").ok().flatten())
                        .and_then(|b| b.dyn_into::<HtmlElement>().ok())
                });
            self.refocus(claim, List::Highlights, next);
        });
    }

    /// The note row `el` is in, as listed.
    fn note_row(self, el: &Element) -> Option<NoteRow> {
        let id = data_number::<i64>(&closest(el, ".note-item")?, "data-note-id")?;
        self.notes.with_untracked(|s| {
            s.as_ref()?
                .items
                .iter()
                .find(|row| row.note.id == id)
                .cloned()
        })
    }

    /// The pointer or focus came to a note's row: its Markdown is asked
    /// for, so Copy as Markdown can write it within its click.
    fn on_note_near(self, event: &web_sys::Event) {
        if let Some(row) = target_of(event).and_then(|el| self.note_row(&el)) {
            crate::note_copy::prefetch(&(&row.note).into());
        }
    }

    /// Opening a note's row works as opening a bookmark: its chapter, with
    /// its passage selected, so its Notes section shows. Edit does the
    /// same, then opens the note; Open beside opens it in the second pane. Copy as Markdown copies it, and says so
    /// in the toast.
    fn on_note_click(self, target: Element) {
        if closest(&target, ".note-list-copy").is_some() {
            if let Some(NoteRow { note, .. }) = self.note_row(&target) {
                crate::note_copy::copy(&(&note).into(), note.reference, |message, is_error| {
                    crate::page::set_data_status(&message, is_error);
                });
            }
            return;
        }
        let edit = closest(&target, ".note-list-edit");
        let Some(button) = edit
            .clone()
            .or_else(|| closest(&target, ".bookmark-open, .library-beside"))
        else {
            return;
        };
        let Some(id) = data_number::<i64>(&button, "data-note-id") else {
            return;
        };
        let Some(row) = self.notes.with_untracked(|s| {
            s.as_ref()?
                .items
                .iter()
                .find(|row| row.note.id == id)
                .cloned()
        }) else {
            return;
        };
        let note = &row.note;
        Self::open_from(
            &button,
            PassageArgs {
                book_id: note.book_id,
                chapter: note.chapter,
                verse_start: note.verse_start,
                verse_end: note.verse_end,
            },
            edit.is_some().then(|| Writing::Edit(row.raw.clone())),
        );
    }

    // ---- The Notes tab's drafts.

    /// Reads the drafts again: something may have changed them.
    fn read_drafts(self) {
        self.drafts
            .update(|read| read.drafts = note_editor::read_drafts());
    }

    /// The search's words, for the drafts: none while the box is off (no
    /// notes to search), as what's left in it couldn't be cleared.
    fn draft_words(self) -> Vec<String> {
        if self.no_notes() {
            Vec::new()
        } else {
            self.query.with(|q| text::query_words(q))
        }
    }

    /// The drafts the search finds, and how many of them show.
    fn drafts_found(self) -> (Vec<DraftRow>, usize) {
        let words = self.draft_words();
        let found: Vec<DraftRow> = self.draft_rows.with(|rows| {
            let all: Vec<&text::Searchable> = rows.iter().map(|row| &row.search).collect();
            text::found(&all, &words)
                .into_iter()
                .map(|index| rows[index].clone())
                .collect()
        });
        let shown = text::drafts_shown(found.len(), self.drafts_unfolded.get(), !words.is_empty());
        (found, shown)
    }

    /// Whether there are no notes for the search to search.
    fn no_notes(self) -> bool {
        self.notes.with(|s| {
            s.as_ref()
                .is_none_or(|s| s.error.is_some() || s.items.is_empty())
        })
    }

    /// The buttons `selector` finds among the drafts, in the rows' order.
    fn draft_buttons(self, selector: &str) -> Vec<HtmlElement> {
        self.draft_box
            .get_untracked()
            .map(|drafts| dom::query_all(&drafts, selector))
            .unwrap_or_default()
    }

    /// A click in the drafts, on one of their buttons.
    fn on_draft_click(self, target: Element) {
        if closest(&target, ".drafts-show-all").is_some() {
            self.show_all_drafts();
            return;
        }
        let Some(key) = closest(&target, ".draft-item").and_then(|r| r.get_attribute("data-draft"))
        else {
            return;
        };
        let Some(row) = self
            .draft_rows
            .with_untracked(|rows| rows.iter().find(|row| row.draft.key == key).cloned())
        else {
            return;
        };
        if closest(&target, ".draft-continue").is_some() {
            self.continue_draft(row.draft);
        } else if let Some(discard) = closest(&target, ".draft-discard") {
            self.discard_draft(&row, &discard);
        }
    }

    /// "Show all": the rest of the drafts in place, focus on the first of
    /// them, as the button it was on goes.
    fn show_all_drafts(self) {
        let claim = self.focus.try_update_value(Generation::claim);
        self.drafts_unfolded.set(true);
        spawn_local(async move {
            tick().await;
            let first = self
                .draft_buttons(".draft-continue")
                .into_iter()
                .nth(text::DRAFTS_FOLDED);
            self.refocus(claim, List::Notes, first);
        });
    }

    /// Continue: the draft's passage, then the note editor with its text in
    /// it (`reader::open`). The draft stays kept: nothing here changes it.
    fn continue_draft(self, draft: Draft) {
        let note = match draft.edits_note() {
            None => None,
            Some(id) => {
                let Some(raw) = self.notes.with_untracked(|s| {
                    let row = s.as_ref()?.items.iter().find(|row| row.note.id == id)?;
                    Some(row.raw.clone())
                }) else {
                    return;
                };
                Some(raw)
            }
        };
        let passage = draft.passage;
        Self::open(
            PassageArgs {
                book_id: passage.book,
                chapter: passage.chapter,
                verse_start: passage.start,
                verse_end: passage.end,
            },
            Some(Writing::Continue { draft, note }),
        );
    }

    /// Discard: the draft goes at once, with Undo in the toast, and focus
    /// goes to the next one's Discard, else the Notes tab, by the lists'
    /// rule ([`Library::refocus`]). If it can't be forgotten, its row stays
    /// and the toast says why.
    fn discard_draft(self, row: &DraftRow, button: &Element) {
        let position = self
            .draft_buttons(".draft-discard")
            .iter()
            .position(|b| dom::same(Some(button), b.as_ref()));
        match note_editor::take_draft(&row.draft.key) {
            Ok(Some(gone)) => {
                self.offer_draft_undo(&text::draft_discarded(&row.reference), false, gone);
            }
            // Gone already: the list only has to catch up.
            Ok(None) => {}
            Err(e) => {
                ipc::log_error("A note draft couldn't be discarded", &e);
                crate::page::set_data_status(
                    &text::draft_not_discarded(&row.reference, &ipc::error_text(&e)),
                    true,
                );
                return;
            }
        }
        let claim = self.focus.try_update_value(Generation::claim);
        self.read_drafts();
        spawn_local(async move {
            tick().await;
            let buttons = self.draft_buttons(".draft-discard");
            let next = position
                .and_then(|p| text::next_after_removing(p, buttons.len()))
                .map(|i| buttons[i].clone())
                .or_else(|| {
                    self.tabs[List::Notes.index()]
                        .get_untracked()
                        .map(Into::into)
                });
            self.refocus(claim, List::Notes, next);
        });
    }

    /// Says `message` in the toast, with an Undo that brings `gone` back.
    fn offer_draft_undo(self, message: &str, is_error: bool, gone: Draft) {
        let undo = if is_error {
            crate::page::set_data_error_with_action(message, "Undo")
        } else {
            crate::page::set_data_status_with_action(message, "Undo", UNDO_MS)
        };
        if let Some(undo) = undo {
            dom::on_click(&undo, move |_| self.undo_draft_discard(gone.clone()));
        }
    }

    /// Undo: the draft as it was, unless there's a newer one, or the note
    /// it was an edit of has gone (the next notes loaded would drop it,
    /// `note_editor::keep_drafts_of`). One that can't be kept is still
    /// offered.
    fn undo_draft_discard(self, gone: Draft) {
        crate::page::set_data_status("", false);
        let reference = draft_reference(gone.passage);
        let note_gone = gone.edits_note().is_some_and(|id| {
            self.notes.with_untracked(|s| {
                s.as_ref()
                    .is_some_and(|s| s.error.is_none() && !s.items.iter().any(|r| r.note.id == id))
            })
        });
        if note_gone {
            crate::page::set_data_status(&text::draft_note_gone(&reference), false);
            return;
        }
        match note_editor::put_back_draft(gone.clone()) {
            Ok(PutBack::Back) => {
                crate::page::set_data_status(&text::draft_back(&reference), false);
            }
            Ok(PutBack::NewerKept) => {
                crate::page::set_data_status(&text::draft_newer_kept(&reference), false);
            }
            Err(e) => {
                ipc::log_error("A note draft couldn't be brought back", &e);
                let message = text::draft_not_back(&reference, &ipc::error_text(&e));
                self.offer_draft_undo(&message, true, gone);
            }
        }
        self.read_drafts();
    }

    // ---- The Notes tab's search.

    fn cancel_search_timer(self) {
        dom::clear_timeout(self.search_timer.get_value());
        self.search_timer.set_value(None);
    }

    /// Typing has paused: the list follows the box.
    fn on_search_timer(self) {
        self.search_timer.set_value(None);
        self.search_now();
    }

    /// The list follows the box once typing pauses.
    fn on_search_input(self) {
        self.cancel_search_timer();
        let timer = self.search_later.with_value(|later| {
            later
                .as_ref()
                .and_then(|later| dom::set_timeout(later, text::SEARCH_DELAY_MS))
        });
        match timer {
            Some(timer) => self.search_timer.set_value(Some(timer)),
            None => self.search_now(),
        }
    }

    /// The list follows the box now.
    fn search_now(self) {
        let typed = self
            .note_search
            .get_untracked()
            .map(|input| input.value())
            .unwrap_or_default();
        if self.query.with_untracked(|q| *q != typed) {
            self.query.set(typed);
        }
    }

    /// Escape in the box clears it, and the list shows every note again;
    /// with the box empty it's the page's (the Library closes). It's no
    /// chapter turn or shortcut either way (`keyboard` leaves a text box's
    /// keys alone).
    fn on_search_key(self, event: &KeyboardEvent) {
        if event.key() != "Escape" {
            return;
        }
        let Some(input) = self.note_search.get_untracked() else {
            return;
        };
        if input.value().is_empty() {
            return;
        }
        event.prevent_default();
        input.set_value("");
        self.cancel_search_timer();
        self.search_now();
    }

    fn on_filter_click(self, event: &MouseEvent) {
        let Some(button) = target_of(event).and_then(|el| closest(&el, ".highlight-filter-btn"))
        else {
            return;
        };
        let Some(filter) = button.get_attribute("data-filter") else {
            return;
        };
        // Another filter: a removal's focus is let go.
        self.focus.update_value(Generation::cancel);
        self.filter.set(filter);
        // Shown again as a list.
        self.highlights.update(|s| match s {
            Some(shown) => shown.error = None,
            None => *s = Some(Shown::rows(Vec::new())),
        });
    }
}

/// A preview of a passage's first verse in the translation `code`, or that
/// it isn't numbered there (wholly or in part).
fn preview(preview: Option<String>, complete: bool, code: &str) -> AnyView {
    match preview {
        None => view! { <span class="bookmark-preview is-missing">{text::not_numbered(code)}</span> }
            .into_any(),
        Some(preview) => view! {
            <span class="bookmark-preview">{preview}</span>
            {(!complete).then(|| view! { <span class="bookmark-partial">{text::partly_numbered(code)}</span> })}
        }
        .into_any(),
    }
}

/// A list's single row: empty, or what went wrong.
fn message_row(message: String, error: bool) -> AnyView {
    view! { <li class="bookmark-empty" class:is-error=error>{message}</li> }.into_any()
}

fn bookmark_rows(shown: Option<Shown<Bookmark>>) -> AnyView {
    let Some(shown) = shown else {
        return ().into_any();
    };
    if let Some(error) = shown.error {
        return message_row(error, true);
    }
    if shown.items.is_empty() {
        return message_row(List::Bookmarks.empty().to_string(), false);
    }
    let code = bridge::translation_code();
    shown
        .items
        .into_iter()
        .map(|b| {
            let id = b.id.to_string();
            let label = format!("Remove bookmark {}", b.reference);
            let beside = beside_label(&b.reference);
            view! {
                <li class="bookmark-item">
                    <button type="button" class="bookmark-open" data-bookmark-id=id.clone()>
                        <span class="bookmark-ref">{b.reference}</span>
                        " "
                        {preview(b.preview, b.complete, &code)}
                    </button>
                    " "
                    <button type="button" class="library-beside" data-bookmark-id=id.clone() aria-label=beside.clone() title=beside>
                        {OPEN_BESIDE}
                    </button>
                    " "
                    <button type="button" class="bookmark-remove" data-bookmark-id=id aria-label=label title="Remove bookmark">
                        "\u{d7}"
                    </button>
                </li>
            }
        })
        .collect_view()
        .into_any()
}

fn highlight_rows(shown: Option<Shown<HighlightPassage>>, filter: &str) -> AnyView {
    let Some(shown) = shown else {
        return ().into_any();
    };
    if let Some(error) = shown.error {
        return message_row(error, true);
    }
    if shown.items.is_empty() {
        return message_row(List::Highlights.empty().to_string(), false);
    }
    let indices = text::shown(shown.items.iter().map(|h| h.color.as_str()), filter);
    if indices.is_empty() {
        return message_row(text::no_highlights_in(filter), false);
    }
    let code = bridge::translation_code();
    let mut items: Vec<Option<HighlightPassage>> = shown.items.into_iter().map(Some).collect();
    indices
        .into_iter()
        .filter_map(|index| items[index].take().map(|h| (index, h)))
        .map(|(index, h)| {
            let index = index.to_string();
            let label = format!("Remove highlight {}", h.reference);
            let beside = beside_label(&h.reference);
            let name = text::color_name(&h.color);
            let color = h.color.clone();
            view! {
                <li class="bookmark-item" data-color=color>
                    <button type="button" class="bookmark-open" data-index=index.clone()>
                        <span class="highlight-head">
                            <span class="bookmark-ref">{h.reference}</span>
                            " "
                            <span class="highlight-color">
                                <span class="highlight-dot" data-color=h.color aria-hidden="true"></span>
                                {name}
                            </span>
                        </span>
                        " "
                        {preview(h.preview, h.complete, &code)}
                    </button>
                    " "
                    <button type="button" class="library-beside" data-index=index.clone() aria-label=beside.clone() title=beside>
                        {OPEN_BESIDE}
                    </button>
                    " "
                    <button type="button" class="bookmark-remove" data-index=index aria-label=label title="Remove highlight">
                        "\u{d7}"
                    </button>
                </li>
            }
        })
        .collect_view()
        .into_any()
}

/// `text` with the search's marks (byte ranges) as `<mark>`s.
fn with_marks(text: &str, marks: &[(usize, usize)]) -> AnyView {
    if marks.is_empty() {
        return text.to_string().into_any();
    }
    text::marked(text, marks)
        .into_iter()
        .map(|(piece, marked)| {
            let piece = piece.to_string();
            if marked {
                view! { <mark class="note-search-mark">{piece}</mark> }.into_any()
            } else {
                piece.into_any()
            }
        })
        .collect_view()
        .into_any()
}

/// The notes the search shows (all of them while it's empty), each with
/// what it found marked.
fn note_rows(shown: Option<Shown<NoteRow>>, query: &str) -> AnyView {
    let Some(shown) = shown else {
        return ().into_any();
    };
    if let Some(error) = shown.error {
        return message_row(error, true);
    }
    if shown.items.is_empty() {
        return message_row(List::Notes.empty().to_string(), false);
    }
    let words = text::query_words(query);
    let found = text::found(
        &shown
            .items
            .iter()
            .map(|row| &row.search)
            .collect::<Vec<_>>(),
        &words,
    );
    if found.is_empty() {
        return message_row(text::no_notes_match(query), false);
    }
    let mut items: Vec<Option<NoteRow>> = shown.items.into_iter().map(Some).collect();
    found
        .into_iter()
        .filter_map(|index| items[index].take())
        .map(|NoteRow { note, .. }| {
            let id = note.id.to_string();
            let (row_id, open_id, edit_id) = (id.clone(), id.clone(), id.clone());
            let label = format!("Edit note on {}", note.reference);
            let copy_label = format!("Copy the note on {} as Markdown", note.reference);
            let beside = beside_label(&note.reference);
            let beside_id = id.clone();
            let preview_id = format!("note-preview-{id}");
            let reference = with_marks(
                &note.reference,
                &text::reference_marks(&note.reference, note.book_id, &words),
            );
            let preview = note_markdown::note_html(&note.body, &note.links, &words, Layout::OneLine);
            view! {
                <li class="bookmark-item note-item" data-note-id=row_id>
                    <div class="note-item-main">
                        <button type="button" class="bookmark-open" data-note-id=open_id aria-describedby=preview_id.clone()>
                            <span class="bookmark-ref">{reference}</span>
                        </button>
                        <div class="note-preview note-text" id=preview_id inner_html=preview></div>
                    </div>
                    " "
                    <span class="note-item-actions">
                        <button type="button" class="note-list-edit" data-note-id=edit_id aria-label=label title="Edit note">
                            "Edit"
                        </button>
                        <button type="button" class="note-list-copy" data-note-id=id aria-label=copy_label title="Copy as Markdown">
                            "Copy as Markdown"
                        </button>
                        <button type="button" class="library-beside" data-note-id=beside_id aria-label=beside.clone() title=beside>
                            {OPEN_BESIDE}
                        </button>
                    </span>
                </li>
            }
        })
        .collect_view()
        .into_any()
}

/// The drafts to list (`Drafts::listed`): an edit's only while its note is
/// among `notes`, which there are none of until they've loaded, or when
/// they couldn't be.
fn draft_rows(read: &DraftsRead, notes: Option<&Shown<NoteRow>>) -> Vec<DraftRow> {
    let notes = notes
        .filter(|s| s.error.is_none())
        .map_or(&[][..], |s| &s.items);
    let saved = |id: i64| {
        let note = &notes.iter().find(|row| row.note.id == id)?.note;
        Some(Saved {
            passage: DraftPassage {
                book: note.book_id,
                chapter: note.chapter,
                start: note.verse_start,
                end: note.verse_end,
            },
            text: &note.body,
        })
    };
    read.drafts
        .listed(saved, read.opened)
        .into_iter()
        .map(|draft| DraftRow::new(draft.clone(), read.opened))
        .collect()
}

/// The drafts on this computer: the first `shown` of `rows`, with what the
/// search's `words` found marked, and "Show all" while there are more;
/// nothing when there are none.
fn draft_section(rows: Vec<DraftRow>, shown: usize, words: &[String]) -> AnyView {
    if rows.is_empty() {
        return ().into_any();
    }
    let count = rows.len();
    let items = rows
        .into_iter()
        .take(shown)
        .enumerate()
        .map(|(index, row)| {
            let DraftRow {
                draft,
                reference,
                meta,
                ..
            } = row;
            let edit = draft.edits_note().is_some();
            let preview_id = format!("draft-preview-{index}");
            let marked = with_marks(
                &reference,
                &text::reference_marks(&reference, draft.passage.book, words),
            );
            // Its references aren't links here: the backend finds those in
            // a note as it's listed, and a draft never goes to it.
            let preview = note_markdown::note_html(&draft.text, &[], words, Layout::OneLine);
            view! {
                <li class="bookmark-item draft-item" data-draft=draft.key>
                    <div class="note-item-main">
                        <span class="bookmark-ref">{marked}</span>
                        <span class="draft-meta">{meta}</span>
                        <div class="note-preview note-text" id=preview_id.clone() inner_html=preview></div>
                    </div>
                    " "
                    <span class="note-item-actions">
                        <button
                            type="button"
                            class="draft-continue"
                            aria-label=text::draft_button("Continue", edit, &reference)
                            aria-describedby=preview_id.clone()
                        >
                            "Continue"
                        </button>
                        <button
                            type="button"
                            class="draft-discard"
                            aria-label=text::draft_button("Discard", edit, &reference)
                            aria-describedby=preview_id
                        >
                            "Discard"
                        </button>
                    </span>
                </li>
            }
        })
        .collect_view();
    view! {
        <section class="drafts" aria-labelledby="drafts-title">
            <h3 id="drafts-title" class="library-section-title drafts-title">{text::DRAFTS_TITLE}</h3>
            <p class="drafts-kept">{text::DRAFTS_KEPT}</p>
            <ul id="draft-list" class="bookmark-list" aria-labelledby="drafts-title">{items}</ul>
            {(shown < count).then(|| view! {
                <button type="button" class="drafts-show-all note-link">{text::show_all_drafts(count)}</button>
            })}
        </section>
    }
    .into_any()
}

/// The AI findings, by request, apart from the reader's own notes: nothing
/// until there are some.
fn finding_groups(shown: Option<Shown<FindingRequest>>) -> AnyView {
    let Some(shown) = shown else {
        return ().into_any();
    };
    if let Some(error) = shown.error {
        return view! { <p class="finding-groups-error" role="alert">{error}</p> }.into_any();
    }
    if shown.items.is_empty() {
        return ().into_any();
    }
    let groups = shown
        .items
        .into_iter()
        .map(|group| {
            let quoted = format!("\u{201c}{}\u{201d}", group.request);
            let meta = findings_text::request_meta(
                &group.agents,
                group.verse_count,
                &group.latest_display,
            );
            let remove_label = format!(
                "Remove all {} for {quoted}",
                if group.findings.len() == 1 {
                    "1 AI finding".to_string()
                } else {
                    format!("{} AI findings", group.findings.len())
                }
            );
            let verses_label = format!("Verses found for {quoted}");
            let (row_request, button_request) = (group.request.clone(), group.request.clone());
            let verses = group
                .findings
                .into_iter()
                .map(|f| {
                    view! {
                        <li>
                            <button type="button" class="finding-open" data-finding-id=f.id.to_string()>
                                {f.reference}
                            </button>
                        </li>
                    }
                })
                .collect_view();
            view! {
                <li class="finding-group" data-request=row_request>
                    <div class="finding-group-head">
                        <span class="finding-group-name">
                            <span class="ai-badge">{findings_text::BADGE}</span>
                            " "
                            {quoted}
                        </span>
                        <span class="finding-group-meta">{meta}</span>
                        <button type="button" class="finding-remove-all note-link" data-request=button_request aria-label=remove_label>
                            {findings_text::REMOVE_ALL}
                        </button>
                    </div>
                    <ul class="finding-group-verses" aria-label=verses_label>{verses}</ul>
                </li>
            }
        })
        .collect_view();
    view! {
        <section class="finding-groups" aria-labelledby="finding-groups-title">
            <h3 id="finding-groups-title" class="library-section-title finding-groups-title">
                {findings_text::FOUND_BY_AI}
            </h3>
            <ul id="finding-group-list" class="finding-group-list">{groups}</ul>
        </section>
    }
    .into_any()
}

/// What a click on one of a list's buttons does, given the element clicked.
type RowClick = fn(Library, Element);

/// Draws the Library's tablist and its three tab panels, puts them inside
/// `#library-panel` (between its heading and its hint), and is there for
/// the page's reloads ([`refresh`]) and the surfaces ([`surface_opened`],
/// [`surface_closed`]).
pub fn mount() {
    let Some(holder) = bridge::document()
        .and_then(|d| d.create_element("div").ok())
        .and_then(|el| el.dyn_into::<HtmlElement>().ok())
    else {
        return;
    };
    let library = Library::new();
    library
        .search_later
        .set_value(Some(dom::kept_callback(move || library.on_search_timer())));
    leptos::mount::mount_to(holder.clone(), move || lists(library)).forget();
    // The rows' clicks: a click on a row clicks its open button, which
    // comes back up to the same list.
    let lists: [(NodeRef<html::Ul>, RowClick); 3] = [
        (library.bookmark_list, Library::on_bookmark_click),
        (library.highlight_list, Library::on_highlight_click),
        (library.note_list, Library::on_note_click),
    ];
    for (list, on_button) in lists {
        if let Some(list) = list.get_untracked() {
            dom::on_click(&list, move |event| {
                Library::on_list_click(&event, |target| on_button(library, target));
            });
        }
    }
    if let Some(list) = library.note_list.get_untracked() {
        for name in ["pointerover", "focusin"] {
            dom::on(&list, name, move |event| library.on_note_near(&event));
        }
    }
    if let Some(drafts) = library.draft_box.get_untracked() {
        dom::on_click(&drafts, move |event| {
            Library::on_list_click(&event, |target| library.on_draft_click(target));
        });
    }
    if let Some(found) = library.finding_box.get_untracked() {
        dom::on_click(&found, move |event| library.on_finding_click(&event));
    }
    LIBRARY.set(Some(library));
    export_library();
    place(&holder);
}

/// `window.gospelGetterLibrary`, for the GUI checks: `refresh(lists)`, the
/// lists named reloaded as the card has them reloaded after a change
/// ([`refresh`]), a promise that settles once they're shown. Set as the
/// Library mounts.
fn export_library() {
    let Some(window) = web_sys::window() else {
        return;
    };
    let global = js_sys::Object::new();
    let reload = Closure::<dyn Fn(JsValue) -> JsValue>::new(|lists: JsValue| {
        let lists: Vec<String> = serde_wasm_bindgen::from_value(lists).unwrap_or_default();
        let lists: Vec<&str> = lists.iter().map(String::as_str).collect();
        refresh(&lists).map_or(JsValue::NULL, JsValue::from)
    });
    let _ = js_sys::Reflect::set(&global, &JsValue::from_str("refresh"), reload.as_ref());
    let _ = js_sys::Reflect::set(&window, &JsValue::from_str("gospelGetterLibrary"), &global);
    reload.forget();
}

fn lists(library: Library) -> impl IntoView {
    let [tab_bookmarks, tab_highlights, tab_notes] = library.tabs;
    let [panel_bookmarks, panel_highlights, panel_notes] = library.panels;
    // The search needs notes to search.
    let no_notes = move || library.no_notes();
    let no_drafts = move || library.drafts_found().0.is_empty();
    // "My notes" is said only when there are drafts or findings apart from
    // them.
    let no_findings = move || {
        library.findings.with(|s| {
            s.as_ref()
                .is_none_or(|s| s.error.is_some() || s.items.is_empty())
        })
    };
    // How many of how many notes the search shows, while it's searching.
    let search_count = move || {
        let words = library.query.with(|q| text::query_words(q));
        if words.is_empty() {
            return String::new();
        }
        library.notes.with(|s| match s {
            Some(Shown { items, error: None }) if !items.is_empty() => {
                let all: Vec<&text::Searchable> = items.iter().map(|row| &row.search).collect();
                text::search_count(text::found(&all, &words).len(), items.len())
            }
            _ => String::new(),
        })
    };

    view! {
        <div
            class="library-tabs"
            role="tablist"
            aria-labelledby="library-title"
            on:click=move |event: MouseEvent| library.on_tab_click(&event)
            on:keydown=move |event: KeyboardEvent| library.on_tab_key(&event)
        >
            <button node_ref=tab_bookmarks type="button" id="library-tab-bookmarks" class="library-tab" role="tab" aria-controls="library-bookmarks" aria-selected="true">
                "Bookmarks "
                <span id="bookmark-count" class="tab-count">{move || library.bookmarks.with(|s| count(s.as_ref()))}</span>
            </button>
            <button node_ref=tab_highlights type="button" id="library-tab-highlights" class="library-tab" role="tab" aria-controls="library-highlights" aria-selected="false" tabindex="-1">
                "Highlights "
                <span id="highlight-count" class="tab-count">{move || library.highlights.with(|s| count(s.as_ref()))}</span>
            </button>
            <button node_ref=tab_notes type="button" id="library-tab-notes" class="library-tab" role="tab" aria-controls="library-notes" aria-selected="false" tabindex="-1">
                "Notes "
                <span id="note-count" class="tab-count">{move || library.notes.with(|s| count(s.as_ref()))}</span>
            </button>
        </div>
        <div node_ref=panel_bookmarks id="library-bookmarks" class="library-tabpanel" role="tabpanel" aria-labelledby="library-tab-bookmarks">
            <ul
                node_ref=library.bookmark_list
                id="bookmark-list"
                class="bookmark-list"
                aria-labelledby="library-tab-bookmarks"
            >
                {move || bookmark_rows(library.bookmarks.get())}
            </ul>
        </div>
        <div node_ref=panel_highlights id="library-highlights" class="library-tabpanel" role="tabpanel" aria-labelledby="library-tab-highlights" hidden>
            <div
                node_ref=library.highlight_filter
                id="highlight-filter"
                class="highlight-filter"
                role="group"
                aria-label="Show highlights"
                on:click=move |event: MouseEvent| library.on_filter_click(&event)
            >
                {text::filters()
                    .map(|f| {
                        view! {
                            <button
                                type="button"
                                class="highlight-filter-btn"
                                data-filter=f
                                aria-pressed=move || library.filter.with(|chosen| if chosen == f { "true" } else { "false" })
                            >
                                {(f != text::ALL).then(|| view! { <span class="highlight-dot" data-color=f aria-hidden="true"></span> })}
                                {text::filter_label(f)}
                            </button>
                        }
                    })
                    .collect_view()}
            </div>
            <ul
                node_ref=library.highlight_list
                id="highlight-list"
                class="bookmark-list"
                aria-labelledby="library-tab-highlights"
            >
                {move || highlight_rows(library.highlights.get(), &library.filter.get())}
            </ul>
        </div>
        <div node_ref=panel_notes id="library-notes" class="library-tabpanel" role="tabpanel" aria-labelledby="library-tab-notes" hidden>
            <div class="note-tools">
                <input
                    node_ref=library.note_search
                    type="search"
                    id="note-search"
                    class="note-search"
                    placeholder="Search notes"
                    aria-label="Search notes"
                    aria-controls=move || if no_drafts() { "note-list" } else { "draft-list note-list" }
                    aria-describedby="note-search-count"
                    autocomplete="off"
                    spellcheck="false"
                    disabled=no_notes
                    on:input=move |_| library.on_search_input()
                    on:keydown=move |event: KeyboardEvent| library.on_search_key(&event)
                />
            </div>
            <p id="note-search-count" class="note-search-count" aria-live="polite">{search_count}</p>
            <div node_ref=library.draft_box class="draft-box">
                {move || {
                    let (rows, shown) = library.drafts_found();
                    draft_section(rows, shown, &library.draft_words())
                }}
            </div>
            <h3 class="library-section-title my-notes-title" hidden=move || no_findings() && no_drafts()>{findings_text::MY_NOTES}</h3>
            <ul
                node_ref=library.note_list
                id="note-list"
                class="bookmark-list"
                aria-labelledby="library-tab-notes"
            >
                {move || note_rows(library.notes.get(), &library.query.get())}
            </ul>
            <div node_ref=library.finding_box class="finding-box">
                {move || finding_groups(library.findings.get())}
            </div>
        </div>
    }
}

/// Moves the Library's tabs and panels from `holder` into `#library-panel`,
/// before its hint.
fn place(holder: &HtmlElement) {
    let Some(document) = bridge::document() else {
        return;
    };
    let Some(panel) = document.get_element_by_id("library-panel") else {
        return;
    };
    let hint = panel.query_selector(".library-hint").ok().flatten();
    while let Some(child) = holder.first_child() {
        let _ = panel.insert_before(&child, hint.as_ref().map(AsRef::as_ref));
    }
}
