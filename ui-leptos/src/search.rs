//! Search and go-to-reference, and the command palette, in one box
//! (`#search-panel`, opened with ⌕, `/` or Ctrl+K). As the reader types,
//! the results come in three groups: "Go to" (the reference typed, as the
//! backend reads it, or a book's first chapter when its name is typed
//! alone), "Commands" (the app's own actions, `palette`) and
//! "Verses" (the search's matches, the words found marked). When some are in
//! the book being read, that last group is two, the book's own first and
//! then the rest of the Bible's ([`Found`]). A leading ">"
//! lists commands only; the empty box suggests a few. Focus stays in the
//! box, a combobox: ↓ and ↑ move through every group's options, Enter runs
//! the one that's active, Escape closes it. Alt+Enter, or a verse's own
//! Open beside, opens a passage in the second pane instead
//! (`reader::open_beside`, S8).
//!
//! The panel is the page's (`#search-panel`, whose `hidden` the page
//! reads); this draws what's inside it and opens and closes it, from its
//! button, from the keys and a click away ([`set_open`], `page`), and when
//! a surface opens ([`surface_opened`]). Opening it closes the surfaces. A result opens
//! as a jump of the reader's (`reader::open`), a command through its own
//! control or through `page` (`palette::Run`). Only the latest search's
//! answer shows.
//!
//! Enter pressed while a search for what's typed is still on its way runs
//! the active option once that search is answered, but only if the search
//! is still the current one and Enter still belongs to what it was pressed
//! on (GG-09): the box still open, the same words in the same translation
//! from the same book, and nothing newer since (typing, the arrows, a click in the box, closing
//! or reopening it, a translation switch, or any navigation,
//! `reader::loads`). Otherwise the late answer is shown and nothing runs.
//!
//! Everything a test or a reader sees at once happens within the key or
//! click: the list is drawn (as Leptos views, built and put in place there
//! and then) and the active option set before the event is over.

use std::cell::Cell;

use leptos::html;
use leptos::prelude::*;
use leptos::tachys::view::{Mountable, Render};
use leptos::task::spawn_local;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Element, HtmlElement, KeyboardEvent};

use crate::aa;
use crate::bridge;
use crate::card_text::{OPEN_BESIDE, beside_label};
use crate::dom::{self, by_id, closest, data_number};
use crate::dto::{GoTo, SearchAnswer, SearchArgs, SearchGroup, SearchVerse};
use crate::intent::{Claim, Generation};
use crate::ipc;
use crate::palette::{self, Command, Query, Run};
use crate::search_text::{self as text};
use crate::shortcuts::drawn_arrow;
use crate::surfaces::{self, Surface};

/// A verse's Open beside's tooltip, naming its key.
const BESIDE_TITLE: &str = "Open beside (Alt+Enter)";

/// How long typing pauses before the words are searched.
const DEBOUNCE_MS: i32 = 150;

/// What a search is for: the words as typed, the translation they're
/// searched in, and the book being read, whose verses come first. All are the
/// active pane's.
#[derive(Clone, PartialEq, Eq)]
struct Asked {
    query: String,
    translation_code: String,
    book_id: Option<i64>,
}

/// What the Go to and Verses groups show: the last search's answer, kept
/// while the next one is on its way.
#[derive(Clone)]
enum Shown {
    Passage {
        book_id: i64,
        chapter: i64,
        verse_start: Option<i64>,
        verse_end: Option<i64>,
        reference: String,
    },
    Text(Found),
}

/// The verses found so far: the first answer's, and the pages Show more
/// added to them.
///
/// Show more belongs to the verses shown (AUD-02): what they were searched
/// for is kept with them, it shows only while a search now would be for the
/// same, and a page is added only to its own group of its own search's
/// verses. Anything else starts from the first page.
#[derive(Clone)]
struct Found {
    asked: Asked,
    terms: Vec<String>,
    only_first: Option<usize>,
    /// A book typed by name alone: its first chapter, offered first.
    go_to: Option<GoTo>,
    /// Every match, in both groups.
    total: i64,
    /// How many a page holds.
    page_size: i64,
    /// The book being read's name and its verses, if it has any.
    book: Option<(String, Group)>,
    /// Every other verse: all of them, without `book`.
    rest: Group,
}

/// One group's verses so far.
#[derive(Clone)]
struct Group {
    total: i64,
    verses: Vec<SearchVerse>,
    /// Where its next page starts, if it has one.
    next: Option<i64>,
    /// That page is on its way: asked for once, however often it's pressed.
    loading: bool,
}

impl Group {
    fn new(total: i64, verses: Vec<SearchVerse>) -> Self {
        Self {
            total,
            next: text::more_from(0, verses.len(), total),
            verses,
            loading: false,
        }
    }

    fn shown(&self) -> i64 {
        self.verses.len() as i64
    }
}

/// A group of verses as it's drawn.
struct Section<'a> {
    id: &'static str,
    heading: String,
    verses: Vec<&'a SearchVerse>,
    /// The label of the row that ends it and shows more of it.
    more: Option<String>,
}

impl Found {
    /// The group Show more, under the list, goes on with: the last one.
    fn last_group(&self) -> SearchGroup {
        match &self.book {
            Some(_) if self.rest.total == 0 => SearchGroup::Book,
            _ => SearchGroup::Rest,
        }
    }

    fn group(&self, group: SearchGroup) -> Option<&Group> {
        match group {
            SearchGroup::Book => self.book.as_ref().map(|(_, group)| group),
            SearchGroup::Rest => Some(&self.rest),
        }
    }

    fn group_mut(&mut self, group: SearchGroup) -> Option<&mut Group> {
        match group {
            SearchGroup::Book => self.book.as_mut().map(|(_, group)| group),
            SearchGroup::Rest => Some(&mut self.rest),
        }
    }

    fn status(&self) -> String {
        let in_book = self.book.as_ref();
        text::search_status(
            self.total,
            self.rest.shown() + in_book.map_or(0, |(_, group)| group.shown()),
            &self.asked.translation_code,
            &self.terms,
            in_book.map(|(name, group)| (name.as_str(), group.total)),
            self.go_to.as_ref().map(|g| g.reference.as_str()),
            self.only_first,
        )
    }

    /// The groups to draw, for a reader who'd now ask for `now`. Verses found
    /// from another book than theirs are one plain list until they're
    /// searched for again ([`Search::left_its_book`]): no heading ever
    /// calls a book left behind the one being read.
    fn sections(&self, now: &Asked) -> Vec<Section<'_>> {
        let mut sections = match &self.book {
            Some((name, group)) if self.asked.book_id == now.book_id => vec![
                Section {
                    id: "book",
                    heading: text::book_heading(name, group.total),
                    verses: group.verses.iter().collect(),
                    more: group
                        .next
                        .filter(|_| self.asked == *now && self.last_group() == SearchGroup::Rest)
                        .map(|next| text::book_more_label(name, next, self.page_size, group.total)),
                },
                Section {
                    id: "rest",
                    heading: text::rest_heading(self.rest.total),
                    verses: self.rest.verses.iter().collect(),
                    more: None,
                },
            ],
            book => {
                let in_book = book.iter().flat_map(|(_, group)| &group.verses);
                let mut verses: Vec<_> = in_book.chain(&self.rest.verses).collect();
                verses.sort_by_key(|v| (v.book_id, v.chapter, v.verse));
                vec![Section {
                    id: "verses",
                    heading: text::VERSES.to_string(),
                    verses,
                    more: None,
                }]
            }
        };
        sections.retain(|section| !section.verses.is_empty());
        sections
    }
}

fn verse_key(verse: &SearchVerse) -> String {
    format!("verse:{}:{}:{}", verse.book_id, verse.chapter, verse.verse)
}

#[derive(Default)]
struct State {
    /// The latest search's number: only its answer shows, and only pages
    /// asked for since are added to it.
    token: u64,
    /// What the latest search was for, answered or not.
    sent: Option<Asked>,
    /// It hasn't been answered.
    waiting: bool,
    /// The search waiting for typing to pause.
    timer: Option<i32>,
    /// What the search answered last was for.
    last: Option<Asked>,
    shown: Option<Shown>,
    /// The active option's key ("go", "cmd:compare", "verse:43:3:16",
    /// "more:book").
    active: Option<String>,
    /// Whether the reader chose it with the arrows (otherwise it follows
    /// what's typed).
    moved: bool,
    /// Where focus was when the box opened, for a command to give it back
    /// to.
    return_focus: Option<HtmlElement>,
    /// Enter waiting for its search: claimed by Enter, cancelled by
    /// anything newer done in the box (see [`Search::still_pressed`]).
    enter: Generation,
}

thread_local! {
    /// The search box, once it has mounted (`None` before: see `page`).
    static SEARCH: Cell<Option<Search>> = const { Cell::new(None) };
}

/// Opens or closes the search box (its keys, a click away, a dialog
/// opening; `page`). Whether the box is there to.
pub fn set_open(open: bool) -> bool {
    SEARCH.get().map(|search| search.set_open(open)).is_some()
}

/// A header surface opened (`surfaces`): one popover or panel at a time,
/// so the search box closes.
pub fn surface_opened() {
    if let Some(search) = SEARCH.get()
        && Search::is_open()
    {
        search.set_open(false);
    }
}

/// The active pane shows a chapter, or another pane is the active one: if
/// that's another book, an open box's results are searched for again (a
/// closed one's are when it opens).
pub fn book_shown() {
    if let Some(search) = SEARCH.get()
        && Search::is_open()
        && search.left_its_book()
    {
        search.render();
        search.search_now();
    }
}

#[derive(Clone, Copy)]
struct Search {
    state: StoredValue<State, LocalStorage>,
    /// The debounced search, as a function `setTimeout` can call.
    later: StoredValue<Option<js_sys::Function>, LocalStorage>,
    input: NodeRef<html::Input>,
    status: NodeRef<html::P>,
    results: NodeRef<html::Div>,
    more: NodeRef<html::Button>,
}

fn panel() -> Option<HtmlElement> {
    by_id("search-panel")
}

fn toggle() -> Option<HtmlElement> {
    by_id("search-toggle")
}

fn target_of(event: &web_sys::Event) -> Option<Element> {
    event.target()?.dyn_into::<Element>().ok()
}

impl Search {
    fn new() -> Self {
        Self {
            state: StoredValue::new_local(State::default()),
            later: StoredValue::new_local(None),
            input: NodeRef::new(),
            status: NodeRef::new(),
            results: NodeRef::new(),
            more: NodeRef::new(),
        }
    }

    fn value(self) -> String {
        self.input
            .get_untracked()
            .map(|input| input.value())
            .unwrap_or_default()
    }

    fn query(self) -> Query {
        Query::parse(&self.value())
    }

    /// What a search sent now would be for.
    fn asking(self) -> Asked {
        Asked {
            query: self.value(),
            translation_code: bridge::translation_code(),
            book_id: crate::reader::book(crate::pane::active()),
        }
    }

    /// The latest search was from another book than the one being read now:
    /// its verses are grouped for a place the reader has left.
    fn left_its_book(self) -> bool {
        let book_id = self.asking().book_id;
        self.state
            .with_value(|s| s.sent.as_ref().is_some_and(|sent| sent.book_id != book_id))
    }

    fn is_open() -> bool {
        panel().is_some_and(|panel| !panel.hidden())
    }

    // ---- Opening and closing.

    /// Opens (remembering where focus was, closing the surfaces, drawing
    /// the list and putting focus in the box, its text selected) or closes.
    fn set_open(self, open: bool) {
        // Closed, or opened again: an Enter waiting for its search is let
        // go.
        self.cancel_enter();
        let Some(panel) = panel() else {
            return;
        };
        if open && panel.hidden() {
            let body = bridge::document().and_then(|d| d.body());
            let active = dom::active_element()
                .filter(|el| !body.as_ref().is_some_and(|body| dom::same(Some(el), body)))
                .and_then(|el| el.dyn_into::<HtmlElement>().ok());
            self.state.update_value(|s| s.return_focus = active);
        }
        panel.set_hidden(!open);
        if let Some(toggle) = toggle() {
            let _ = toggle.set_attribute("aria-expanded", if open { "true" } else { "false" });
        }
        if open {
            surfaces::close(false);
            self.state.update_value(|s| s.moved = false);
            self.render();
            if self.left_its_book() {
                self.search_now();
            }
            if let Some(input) = self.input.get_untracked() {
                let _ = input.focus();
                input.select();
            }
        }
    }

    /// Closes, and focus goes to the search button.
    fn close_to_toggle(self) {
        self.set_open(false);
        if let Some(toggle) = toggle() {
            let _ = toggle.focus();
        }
    }

    fn set_status(self, message: &str, is_error: bool) {
        if let Some(status) = self.status.get_untracked() {
            status.set_text_content(Some(message));
            let _ = status.class_list().toggle_with_force("is-error", is_error);
        }
    }

    // ---- Searching: only the latest answer shows.

    /// Searches what the box holds, in the translation and from the book
    /// being read. The empty box and commands alone (">") search nothing, and
    /// that's done at once (`None`); a search is a future that's done once
    /// its answer (or its failure) is shown, `true`, or dropped because a
    /// newer search replaced it, `false`.
    fn run_search(self) -> Option<impl Future<Output = bool> + 'static> {
        self.cancel_timer();
        let token = self.state.with_value(|s| s.token) + 1;
        let asked = self.asking();
        let parsed = Query::parse(&asked.query);
        self.state.update_value(|s| {
            s.token = token;
            s.sent = parsed.searches().then(|| asked.clone());
            s.waiting = parsed.searches();
            // A page still on its way is dropped with the search before.
            if let Some(Shown::Text(found)) = &mut s.shown {
                for group in [SearchGroup::Book, SearchGroup::Rest] {
                    if let Some(group) = found.group_mut(group) {
                        group.loading = false;
                    }
                }
            }
        });
        if !parsed.searches() {
            self.state.update_value(|s| {
                s.last = None;
                s.shown = None;
            });
            if !parsed.commands_only {
                self.set_status("", false);
            }
            self.render();
            return None;
        }
        // Sent now, within the key or event.
        let sent = send(&asked, 0, None);
        Some(async move {
            let answer = sent.await;
            if self.state.with_value(|s| s.token) != token {
                return false;
            }
            self.state.update_value(|s| s.waiting = false);
            match answer {
                Ok(answer) => {
                    self.state.update_value(|s| s.last = Some(asked.clone()));
                    self.show_answer(answer, asked);
                }
                Err(e) => self.show_failure(&e),
            }
            true
        })
    }

    /// Searches now, without waiting for it.
    fn search_now(self) {
        if let Some(search) = self.run_search() {
            spawn_local(async move {
                search.await;
            });
        }
    }

    /// The next page of `group`, added to the verses shown once it comes, if
    /// they're still what's asked for and it isn't on its way already.
    /// Whether they are. The two groups' pages don't wait for each other:
    /// neither is a new search, so neither replaces the other.
    fn show_more(self, group: SearchGroup) -> bool {
        let asked = self.asking();
        let next = self.state.with_value(|s| match &s.shown {
            Some(Shown::Text(found)) if found.asked == asked => {
                let group = found.group(group)?;
                group.next.map(|next| (next, group.loading))
            }
            _ => None,
        });
        let Some((offset, loading)) = next else {
            return false;
        };
        if loading {
            return true;
        }
        self.cancel_timer();
        self.state.update_value(|s| {
            // Other words' search still on its way isn't what's asked for
            // any more.
            if s.waiting {
                s.token += 1;
                s.waiting = false;
                s.sent = Some(asked.clone());
            }
            if let Some(Shown::Text(found)) = &mut s.shown
                && let Some(group) = found.group_mut(group)
            {
                group.loading = true;
            }
        });
        let token = self.state.with_value(|s| s.token);
        let sent = send(&asked, offset, Some(group));
        spawn_local(async move {
            let answer = sent.await;
            // Dropped if a newer search replaced its own, or the other
            // group's page failed and took the verses with it.
            let follows_on = self.state.with_value(|s| {
                s.token == token
                    && matches!(&s.shown, Some(Shown::Text(found)) if found.asked == asked)
            });
            if !follows_on {
                return;
            }
            match answer {
                Ok(SearchAnswer::Text {
                    offset,
                    results,
                    book,
                    ..
                }) => {
                    let page = match group {
                        SearchGroup::Book => book.map(|b| b.results).unwrap_or_default(),
                        SearchGroup::Rest => results,
                    };
                    self.add_page(group, offset, page);
                }
                Ok(answer) => self.show_answer(answer, asked),
                Err(e) => self.show_failure(&e),
            }
        });
        true
    }

    /// Adds a page to its group. After the book's, the first verse it added
    /// is the active option, in the place of the row that asked for it,
    /// unless the reader has moved off that row meanwhile.
    fn add_page(self, group: SearchGroup, offset: i64, page: Vec<SearchVerse>) {
        let from_row = group == SearchGroup::Book
            && self
                .state
                .with_value(|s| s.active.as_deref() == Some(text::MORE_KEY));
        let mut status = String::new();
        self.state.update_value(|s| {
            if from_row && let Some(first) = page.first() {
                s.active = Some(verse_key(first));
                s.moved = true;
            }
            if let Some(Shown::Text(found)) = &mut s.shown {
                if let Some(group) = found.group_mut(group) {
                    group.next = text::more_from(offset, page.len(), group.total);
                    group.verses.extend(page);
                    group.loading = false;
                }
                status = found.status();
            }
        });
        self.set_status(&status, false);
        // The list stays where the reader has it, unless there's a new
        // active option to show.
        self.draw(false, from_row);
    }

    fn cancel_timer(self) {
        if let Some(handle) = self.state.with_value(|s| s.timer)
            && let Some(window) = web_sys::window()
        {
            window.clear_timeout_with_handle(handle);
        }
        self.state.update_value(|s| s.timer = None);
    }

    /// Searches once typing has paused.
    fn search_soon(self) {
        let (Some(window), Some(later)) = (web_sys::window(), self.later.get_value()) else {
            return;
        };
        let handle = window
            .set_timeout_with_callback_and_timeout_and_arguments_0(&later, DEBOUNCE_MS)
            .ok();
        self.state.update_value(|s| s.timer = handle);
    }

    /// The first answer of a search for `asked`, and its status line.
    fn show_answer(self, answer: SearchAnswer, asked: Asked) {
        let (shown, status, is_error) = match answer {
            SearchAnswer::Passage {
                book_id,
                chapter,
                verse_start,
                verse_end,
                reference,
            } => (
                Some(Shown::Passage {
                    book_id,
                    chapter,
                    verse_start,
                    verse_end,
                    reference,
                }),
                text::GO_THERE.to_string(),
                false,
            ),
            SearchAnswer::Text {
                terms,
                total,
                offset: _,
                page_size,
                results,
                go_to,
                only_first,
                book,
            } => {
                let in_book = book.as_ref().map_or(0, |b| b.total);
                let found = Found {
                    asked,
                    terms,
                    only_first,
                    go_to,
                    total,
                    page_size,
                    book: book.map(|b| (b.name, Group::new(b.total, b.results))),
                    rest: Group::new(total - in_book, results),
                };
                let status = found.status();
                (Some(Shown::Text(found)), status, false)
            }
            SearchAnswer::Empty => (None, String::new(), false),
            SearchAnswer::Invalid { message } | SearchAnswer::Unavailable { message } => {
                (None, message, true)
            }
            // Nothing was searched for: no verses, and why, as for a
            // reference that can't be gone to.
            SearchAnswer::PhraseTooLong { max_words } => {
                (None, text::phrase_too_long(max_words), true)
            }
        };
        self.state.update_value(|s| s.shown = shown);
        self.set_status(&status, is_error);
        self.render();
    }

    fn show_failure(self, error: &JsValue) {
        ipc::log_error("Search failed", error);
        self.state.update_value(|s| s.shown = None);
        self.set_status(&text::failed(&ipc::error_text(error)), true);
        self.render();
    }

    // ---- The listbox.

    /// Draws the listbox: each group a `role="group"` named by its heading,
    /// its options in order, then the box's ARIA, Show more and the status
    /// for the empty box and ">", and the active option, scrolled into view.
    fn render(self) {
        self.draw(false, true);
    }

    /// [`Self::render`]; with `keep_verses`, the verses already drawn stay
    /// as they are (renumbered after the options above them), not built
    /// again: a keystroke can't change them before the search answers, and
    /// every answer, or anything else that changes them, draws them anew.
    /// Without `reveal`, the list isn't scrolled to the active option.
    fn draw(self, keep_verses: bool, reveal: bool) {
        let Some(results) = self.results.get_untracked() else {
            return;
        };
        let query = self.query();
        let commands = palette::shown(&query, palette::commands(&crate::page::palette_state()));
        let shown = if query.searches() {
            self.state.with_value(|s| s.shown.clone())
        } else {
            None
        };

        // Each option's key, in order; an option's id is its place.
        let mut keys = Vec::new();
        let mut groups = Vec::new();

        // The reference typed, or a book's first chapter (its name typed
        // alone, offered before its verses).
        let go_to = match &shown {
            Some(Shown::Passage {
                book_id,
                chapter,
                verse_start,
                verse_end,
                reference,
            }) => Some((*book_id, *chapter, *verse_start, *verse_end, reference)),
            Some(Shown::Text(Found {
                go_to: Some(go_to), ..
            })) => Some((go_to.book_id, go_to.chapter, None, None, &go_to.reference)),
            _ => None,
        };
        if let Some((book_id, chapter, verse_start, verse_end, reference)) = go_to {
            let option = go_to_view(
                keys.len(),
                book_id,
                chapter,
                verse_start,
                verse_end,
                reference.clone(),
            );
            keys.push(text::GO_KEY.to_string());
            groups.push(group_view("goto", "Go to".to_string(), vec![option]));
        }
        if !commands.is_empty() {
            let options = commands
                .iter()
                .map(|c| {
                    let option = command_view(keys.len(), c);
                    keys.push(format!("{}{}", text::COMMAND_KEY, c.id));
                    option
                })
                .collect();
            groups.push(group_view("commands", "Commands".to_string(), options));
        }
        let now = self.asking();
        let found = match &shown {
            Some(Shown::Text(found)) => Some(found),
            _ => None,
        };
        let sections = found.map(|f| f.sections(&now)).unwrap_or_default();
        // Kept only if every group is there already: they're the same
        // verses, grouped the same way.
        let kept: Option<Vec<Element>> = keep_verses
            .then(|| {
                let drawn = |section: &Section| {
                    let group = format!(r#"[aria-labelledby="palette-group-{}"]"#, section.id);
                    results.query_selector(&group).ok().flatten()
                };
                sections.iter().map(drawn).collect()
            })
            .flatten();
        for section in &sections {
            let mut options = Vec::new();
            for verse in &section.verses {
                if kept.is_none() {
                    options.push(verse_view(keys.len(), section.id, verse));
                }
                keys.push(verse_key(verse));
            }
            if let Some(label) = &section.more {
                if kept.is_none() {
                    options.push(more_view(keys.len(), section.id, label.clone()));
                }
                keys.push(text::MORE_KEY.to_string());
            }
            if kept.is_none() {
                groups.push(group_view(section.id, section.heading.clone(), options));
            }
        }
        // Only for what's typed now, in the translation and the book read
        // now.
        let more = found.filter(|f| f.asked == now).and_then(|f| {
            let group = f.group(f.last_group())?;
            let next = group.next?;
            Some((next, text::more_label(next, f.page_size, group.total)))
        });

        while let Some(child) = results.first_child() {
            let _ = results.remove_child(&child);
        }
        // Static views: built and put in place now, and left there (they
        // hold nothing reactive to drop).
        let mut drawn = groups.into_iter().collect_view().build();
        drawn.mount(&results, None);
        if let Some(kept) = kept {
            for (section, group) in sections.iter().zip(&kept) {
                // The row that shows more comes and goes with the words
                // typed, as Show more does.
                if let Some(row) = group.query_selector("[data-more]").ok().flatten() {
                    row.remove();
                }
                if let Some(label) = &section.more {
                    let mut row = more_view(0, section.id, label.clone()).build();
                    row.mount(group, closing_marker(group).as_ref());
                }
                let _ = results.insert_before(group, closing_marker(&results).as_ref());
            }
            for (i, option) in self.options().iter().enumerate() {
                let _ = option.set_attribute("id", &option_id(i));
            }
        }

        if let Some(input) = self.input.get_untracked() {
            let _ = input.set_attribute(
                "aria-expanded",
                if keys.is_empty() { "false" } else { "true" },
            );
        }
        if let Some(button) = self.more.get_untracked() {
            button.set_hidden(more.is_none());
            // Show more says how many the next page holds, of how many.
            if let Some((next, label)) = more {
                let _ = button.set_attribute("data-offset", &next.to_string());
                button.set_text_content(Some(&label));
            }
        }
        if query.empty {
            self.set_status(text::HINT, false);
        } else if query.commands_only {
            self.set_status(
                if commands.is_empty() {
                    text::NO_COMMANDS
                } else {
                    ""
                },
                false,
            );
        }
        let (moved, chosen) = self.state.with_value(|s| (s.moved, s.active.clone()));
        let active = text::active_after_drawing(&keys, moved, chosen.as_deref(), query.empty);
        self.set_active(active, reveal);
    }

    /// The options, in order.
    fn options(self) -> Vec<HtmlElement> {
        self.results
            .get_untracked()
            .and_then(|list| list.query_selector_all("[role=\"option\"]").ok())
            .map(|found| dom::elements(&found))
            .unwrap_or_default()
    }

    /// Makes option `index` the active one (none: the box itself), and with
    /// `reveal` scrolls it into view.
    fn set_active(self, index: Option<usize>, reveal: bool) {
        let options = self.options();
        let option = index.and_then(|i| options.get(i));
        for (i, o) in options.iter().enumerate() {
            let selected = Some(i) == index;
            let _ = o.set_attribute("aria-selected", if selected { "true" } else { "false" });
            let _ = o.class_list().toggle_with_force("is-active", selected);
        }
        let key = option.and_then(|o| o.get_attribute("data-key"));
        self.state.update_value(|s| s.active = key);
        let Some(input) = self.input.get_untracked() else {
            return;
        };
        match option {
            Some(option) => {
                let _ = input.set_attribute("aria-activedescendant", &option.id());
                if reveal {
                    dom::scroll_into_view(option, "nearest");
                }
            }
            None => {
                let _ = input.remove_attribute("aria-activedescendant");
            }
        }
    }

    /// The active option's place among the options.
    fn active_index(self, options: &[HtmlElement]) -> Option<usize> {
        let active = self.state.with_value(|s| s.active.clone())?;
        options
            .iter()
            .position(|o| o.get_attribute("data-key").as_deref() == Some(active.as_str()))
    }

    // ---- Running an option.

    /// Goes to the option's passage: the box closes, and the reader jumps;
    /// or, `beside`, opens it in the second pane, as
    /// `gospelGetterPanes.openBeside` does (S12, S13, D9).
    fn open_result(self, option: &Element, beside: bool) {
        let (Some(book_id), Some(chapter)) = (
            data_number(option, "data-book"),
            data_number(option, "data-chapter"),
        ) else {
            return;
        };
        let passage = crate::reader::OpenPassage {
            book_id,
            chapter,
            verse_start: data_number(option, "data-verse-start"),
            verse_end: data_number(option, "data-verse-end"),
        };
        self.set_open(false);
        if beside {
            let load = crate::reader::open_beside(&passage, None);
            spawn_local(async move {
                load.await;
            });
            return;
        }
        crate::reader::open(crate::pane::active(), &passage, JsValue::NULL);
    }

    /// Runs an option: goes to its passage (`beside`: in the second pane),
    /// shows more of the book's verses (the box stays open), or runs its
    /// command once the box has closed and focus is back where
    /// it was. A command that can't run now says why, and the box stays.
    fn run_option(self, option: &Element, beside: bool) {
        // An option run is newer than an Enter still waiting.
        self.cancel_enter();
        if option.has_attribute("data-more") {
            // Clicked, it's the active one too, as Enter's is.
            let index = self
                .options()
                .iter()
                .position(|o| dom::same(Some(o), option));
            self.state.update_value(|s| s.moved = true);
            self.set_active(index, true);
            self.show_more(SearchGroup::Book);
            return;
        }
        let Some(id) = option.get_attribute("data-command") else {
            self.open_result(option, beside);
            return;
        };
        let command = palette::commands(&crate::page::palette_state())
            .into_iter()
            .find(|c| c.id == id);
        let command = match command {
            Some(command) if command.reason.is_none() => command,
            other => {
                let said = other
                    .and_then(|c| c.reason.map(|reason| text::cannot_run(&c.label, reason)))
                    .unwrap_or_default();
                self.set_status(&said, false);
                return;
            }
        };
        self.set_open(false);
        let back = self.state.with_value(|s| s.return_focus.clone());
        self.state.update_value(|s| s.return_focus = None);
        match back.filter(|back| dom::usable(back)) {
            Some(back) => dom::focus(&back),
            None => {
                if let Some(toggle) = toggle() {
                    let _ = toggle.focus();
                }
            }
        }
        run(&command.run);
    }

    // ---- The reader's keys and clicks.

    fn on_input(self) {
        self.cancel_enter();
        self.cancel_timer();
        self.state.update_value(|s| s.moved = false);
        self.draw(self.query().searches(), true);
        if self.query().searches() {
            self.search_soon();
        } else {
            self.search_now();
        }
    }

    fn on_keydown(self, event: &KeyboardEvent) {
        match event.key().as_str() {
            "Escape" => {
                event.prevent_default();
                self.close_to_toggle();
            }
            key @ ("ArrowDown" | "ArrowUp") => {
                event.prevent_default();
                // Another option chosen: not the one Enter was pressed on.
                self.cancel_enter();
                let options = self.options();
                if options.is_empty() {
                    return;
                }
                let next = text::step(
                    self.active_index(&options),
                    options.len(),
                    key == "ArrowDown",
                );
                self.state.update_value(|s| s.moved = true);
                self.set_active(next, true);
            }
            "Enter" => {
                event.prevent_default();
                // Alt+Enter: a passage opens beside (a command runs as
                // with Enter).
                let beside = event.alt_key();
                // A search still on its way for what's typed (Enter pressed
                // straight after typing a reference) is waited for, so
                // Enter goes there. Otherwise the option
                // runs within the key (copying needs that).
                let asked = self.asking();
                let pending = Query::parse(&asked.query).searches()
                    && self.state.with_value(|s| s.last.as_ref() != Some(&asked));
                let search = if pending { self.run_search() } else { None };
                let Some(search) = search else {
                    self.run_active(beside);
                    return;
                };
                let Some(claim) = self.state.try_update_value(|s| s.enter.claim()) else {
                    return;
                };
                let loads = crate::reader::loads();
                spawn_local(async move {
                    let current = search.await;
                    if current && self.still_pressed(claim, &asked, loads) {
                        self.run_active(beside);
                    }
                });
            }
            _ => {}
        }
    }

    /// Lets go of an Enter waiting for its search: something newer was done
    /// in the box.
    fn cancel_enter(self) {
        self.state.update_value(|s| s.enter.cancel());
    }

    /// Whether Enter, pressed with `claim` on a search for `asked` after
    /// `loads` loads, still owns what it was pressed on: the box open,
    /// nothing newer done in it, the same words in the same translation from
    /// the same book, and the reader gone nowhere since.
    fn still_pressed(self, claim: Claim, asked: &Asked, loads: u64) -> bool {
        Self::is_open()
            && self.state.with_value(|s| s.enter.holds(claim))
            && self.asking() == *asked
            && crate::reader::loads() == loads
    }

    fn run_active(self, beside: bool) {
        let options = self.options();
        if let Some(option) = self.active_index(&options).map(|i| options[i].clone()) {
            self.run_option(&option, beside);
        }
    }

    /// A click on an option runs it (on a verse's Open beside, beside); on
    /// Show more, the last group's next page.
    fn on_panel_click(self, event: &web_sys::Event) {
        let Some(target) = target_of(event) else {
            return;
        };
        if let Some(option) = closest(&target, "#search-results [role=\"option\"]") {
            let beside = closest(&target, ".search-beside").is_some();
            self.run_option(&option, beside);
            return;
        }
        if closest(&target, "#search-more").is_some() {
            self.cancel_enter();
            self.state.update_value(|s| s.moved = true);
            // The next page of the verses shown, if they're still what's
            // asked for; otherwise what's typed, from its first page.
            let group = self.state.with_value(|s| match &s.shown {
                Some(Shown::Text(found)) => found.last_group(),
                _ => SearchGroup::Rest,
            });
            if !self.show_more(group) {
                self.search_now();
            }
        }
    }

    fn listen(self, root: &HtmlElement) {
        if let Some(input) = self.input.get_untracked() {
            dom::on(&input, "input", move |_| self.on_input());
            dom::on(&input, "keydown", move |event| {
                if let Some(event) = event.dyn_ref::<KeyboardEvent>() {
                    self.on_keydown(event);
                }
            });
        }
        // Options are chosen by clicking too; the box keeps focus.
        if let Some(results) = self.results.get_untracked() {
            dom::on(&results, "mousedown", |event| {
                if target_of(&event).is_some_and(|t| closest(&t, "[role=\"option\"]").is_some()) {
                    event.prevent_default();
                }
            });
        }
        dom::on(root, "click", move |event| self.on_panel_click(&event));
        // Escape closes the panel from anywhere in it (Show more).
        dom::on(root, "keydown", move |event| {
            let is_input = self.input.get_untracked().is_some_and(|input| {
                event.target().is_some_and(|t| {
                    let t: &JsValue = t.as_ref();
                    let input: &JsValue = input.as_ref();
                    t == input
                })
            });
            if is_input {
                return;
            }
            if event
                .dyn_ref::<KeyboardEvent>()
                .is_some_and(|e| e.key() == "Escape")
            {
                event.prevent_default();
                self.close_to_toggle();
            }
        });
        if let Some(toggle) = toggle() {
            dom::on(&toggle, "click", move |_| {
                self.set_open(panel().is_some_and(|p| p.hidden()));
            });
        }
        SEARCH.set(Some(self));
        // A new translation: what's typed is searched again in it (and an
        // Enter waiting for the old one's search is let go). Meanwhile the
        // old translation's verses have no more to show in this one.
        if let Some(select) = by_id("translation-select") {
            dom::on(&select, "change", move |_| {
                self.cancel_enter();
                if !palette::js_trim(&self.value()).is_empty() {
                    self.render();
                    self.search_now();
                }
            });
        }
        let later = wasm_bindgen::closure::Closure::<dyn Fn()>::new(move || self.search_now());
        self.later.set_value(Some(
            later.as_ref().unchecked_ref::<js_sys::Function>().clone(),
        ));
        later.forget();
    }
}

/// Sends a search for `asked`: its first answer, or `group`'s verses from
/// `offset`. Sent within the call; the answer is waited for.
fn send(
    asked: &Asked,
    offset: i64,
    group: Option<SearchGroup>,
) -> impl Future<Output = Result<SearchAnswer, JsValue>> + use<> {
    let sent = ipc::args(&SearchArgs {
        query: &asked.query,
        translation_code: &asked.translation_code,
        offset,
        book_id: asked.book_id,
        group,
    })
    .map(|args| ipc::invoke_now::<SearchAnswer>("search", args));
    async move { sent?.await }
}

/// The marker Leptos ends a drawn list with, if `parent` has one: what's put
/// before it is where a list drawn afresh has its last item.
fn closing_marker(parent: &Element) -> Option<web_sys::Node> {
    parent
        .last_child()
        .filter(|node| node.node_type() == web_sys::Node::COMMENT_NODE)
}

/// An option's id: its place in the list.
fn option_id(n: usize) -> String {
    format!("palette-option-{n}")
}

/// Runs a command's action: its control, clicked as a reader would, or
/// `page::run_command`.
fn run(action: &Run) {
    let click = |id: &str| {
        if let Some(control) = by_id(id) {
            control.click();
        }
    };
    match action {
        Run::Click(id) => click(id),
        Run::Choice { group, value } => {
            let choice = bridge::document()
                .and_then(|d| {
                    d.query_selector(&format!("#{group} [data-value=\"{value}\"]"))
                        .ok()
                        .flatten()
                })
                .and_then(|el| el.dyn_into::<HtmlElement>().ok());
            if let Some(choice) = choice {
                choice.click();
            }
        }
        Run::Library(tab) => {
            if surfaces::current() != Some(Surface::Library) {
                click("library-toggle");
            }
            if let Some(tab) = by_id(&format!("library-tab-{tab}")) {
                tab.click();
                let _ = tab.focus();
            }
        }
        // About, then its Check now (both this crate's).
        Run::CheckUpdates => {
            click("about-btn");
            click("update-check-btn");
        }
        Run::TextSize(step) => aa::text_size_shortcut(*step),
        Run::Translation(code) => aa::choose_translation(code),
        Run::CompareWith(code) => aa::compare_with(code),
        Run::Page(command) => crate::page::run_command(command),
    }
}

/// One `role="group"`, named by its heading.
fn group_view(id: &str, label: String, options: Vec<AnyView>) -> AnyView {
    let label_id = format!("palette-group-{id}");
    let labelled_by = label_id.clone();
    view! {
        <div class=format!("palette-group is-{id}") role="group" aria-labelledby=labelled_by>
            <div class="palette-group-label" id=label_id role="presentation">{label}</div>
            {options}
        </div>
    }
    .into_any()
}

/// The reference typed, to go to.
fn go_to_view(
    n: usize,
    book_id: i64,
    chapter: i64,
    verse_start: Option<i64>,
    verse_end: Option<i64>,
    reference: String,
) -> AnyView {
    // A whole chapter has no verses to select.
    let (start, end) = match verse_start {
        Some(start) => (Some(start), verse_end),
        None => (None, None),
    };
    view! {
        <div
            role="option"
            id=option_id(n)
            class="search-result search-go"
            data-key=text::GO_KEY
            aria-selected="false"
            aria-describedby="palette-group-goto"
            data-book=book_id.to_string()
            data-chapter=chapter.to_string()
            data-verse-start=start.map(|v| v.to_string())
            data-verse-end=end.map(|v| v.to_string())
        >
            "Go to "
            <strong>{reference}</strong>
        </div>
    }
    .into_any()
}

/// A command: its label, why it can't run now (part of its name), and its
/// key.
fn command_view(n: usize, command: &Command) -> AnyView {
    let reason = command.reason.map(|reason| {
        view! {
            <span class="visually-hidden">", "</span>
            <span class="palette-reason">{reason}</span>
        }
    });
    view! {
        <div
            role="option"
            id=option_id(n)
            class=if command.reason.is_some() { "search-command is-disabled" } else { "search-command" }
            data-key=format!("{}{}", text::COMMAND_KEY, command.id)
            aria-selected="false"
            aria-describedby="palette-group-commands"
            aria-disabled=command.reason.map(|_| "true")
            data-command=command.id.clone()
            aria-keyshortcuts=(!command.keys.is_empty()).then_some(command.keys)
        >
            <span class="palette-label">{command.label.clone()}</span>
            {reason}
            {key_view(&command.key)}
        </div>
    }
    .into_any()
}

/// A command's key hint. The arrows are drawn, as in the sheet (the UI
/// sans's are tiny); the arrow itself stays in the key's text, unseen.
fn key_view(key: &str) -> Option<AnyView> {
    if key.is_empty() {
        return None;
    }
    let mut parts: Vec<AnyView> = Vec::new();
    let mut plain = String::new();
    for c in key.chars() {
        let mut buf = [0; 4];
        match drawn_arrow(c.encode_utf8(&mut buf)) {
            Some((_, path)) => {
                if !plain.is_empty() {
                    parts.push(std::mem::take(&mut plain).into_any());
                }
                parts.push(
                    view! {
                        <span class="visually-hidden">{c.to_string()}</span>
                        <svg viewBox="0 0 16 16" aria-hidden="true" focusable="false">
                            <path d=path></path>
                        </svg>
                    }
                    .into_any(),
                );
            }
            None => plain.push(c),
        }
    }
    if !plain.is_empty() {
        parts.push(plain.into_any());
    }
    Some(
        view! {
            <span class="palette-key">
                <span class="visually-hidden">", key "</span>
                <kbd>{parts}</kbd>
            </span>
        }
        .into_any(),
    )
}

/// A verse that matched, the words found marked (as DOM nodes: the text is
/// never markup), and its Open beside: pressed by the pointer only, as the
/// box keeps focus (Alt+Enter is its key), so out of the Tab order. It's
/// described by its own group's heading, `group`'s.
fn verse_view(n: usize, group: &str, verse: &SearchVerse) -> AnyView {
    let beside = beside_label(&verse.reference);
    let pieces = text::marked(&verse.text, &verse.marks)
        .into_iter()
        .map(|(piece, marked)| {
            let piece = piece.to_string();
            if marked {
                view! { <mark>{piece}</mark> }.into_any()
            } else {
                piece.into_any()
            }
        })
        .collect_view();
    view! {
        <div
            role="option"
            id=option_id(n)
            class="search-result"
            data-key=verse_key(verse)
            aria-selected="false"
            aria-describedby=format!("palette-group-{group}")
            data-book=verse.book_id.to_string()
            data-chapter=verse.chapter.to_string()
            data-verse-start=verse.verse.to_string()
            data-verse-end=verse.verse.to_string()
        >
            <span class="search-ref">{verse.reference.clone()}</span>
            " "
            <span class="search-text">{pieces}</span>
            <button type="button" class="search-beside" tabindex="-1" aria-label=beside title=BESIDE_TITLE>
                {OPEN_BESIDE}
            </button>
        </div>
    }
    .into_any()
}

/// The row that ends the book's group while it has more verses: an option,
/// so ↓ and Enter reach it, but no verse.
fn more_view(n: usize, group: &str, label: String) -> AnyView {
    view! {
        <div
            role="option"
            id=option_id(n)
            class="search-book-more"
            data-key=text::MORE_KEY
            aria-selected="false"
            aria-describedby=format!("palette-group-{group}")
            data-more=""
        >
            {label}
        </div>
    }
    .into_any()
}

/// Draws the box's contents inside the page's `#search-panel` and starts
/// listening.
pub fn mount() {
    let Some(panel) = panel() else {
        return;
    };
    let search = Search::new();
    leptos::mount::mount_to(panel.clone(), move || shell(search)).forget();
    search.listen(&panel);
}

fn shell(search: Search) -> impl IntoView {
    view! {
        <input
            node_ref=search.input
            type="search"
            id="search-input"
            class="search-input"
            role="combobox"
            aria-expanded="false"
            aria-controls="search-results"
            aria-autocomplete="list"
            placeholder="Words, a reference like John 3:16, or > for commands"
            aria-label="Search the text, go to a reference, or run a command"
            aria-describedby="search-status"
            autocomplete="off"
            spellcheck="false"
        />
        <p node_ref=search.status id="search-status" class="search-status" role="status" aria-live="polite"></p>
        <div node_ref=search.results id="search-results" class="search-results" role="listbox" aria-label="Results"></div>
        <button node_ref=search.more type="button" id="search-more" class="search-more" hidden>
            "Show more"
        </button>
    }
}
