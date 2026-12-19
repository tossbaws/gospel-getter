//! The keyboard: the page's one dispatcher for the reader's keys, on
//! `document`. ← and → leaf through the whole Bible a chapter at a time, by
//! the chapters before and after that the reading pane says it was drawn
//! with (`#reading-pane-inner`'s `data-prev-*` and `data-next-*`, the
//! backend's, so books are crossed without this knowing the Bible's
//! shape); `[` and `]` go a book at a time; j and k (with Shift, extending)
//! step the selection a verse; Alt+← and Alt+→ go back and forward; Escape
//! backs out a step; Ctrl+C and Ctrl+Shift+C copy; N writes a note, B
//! bookmarks and H highlights; `/` and Ctrl+K search; `?` the shortcuts;
//! Ctrl+B, G, T, C and R the Library, the picker, the translations, Compare
//! and reading mode; M shows or hides the notes beside the text; S opens
//! this passage beside, or closes the second pane; F6, Shift+F6 and P
//! switch panes while two are open, and X closes the second. Which key does
//! what, and the selection's steps, are `keyboard_text`'s, tested on the
//! host. With Aa's "Single-key shortcuts" off
//! (`preferences::SINGLE_KEY_SHORTCUTS`), the keys that are a character
//! pressed on its own (G, T, C, R, M, N, B, H, S, X, P, j and k, `[` and
//! `]`, `/` and `?`) are left alone, unprevented, as if unheard; those with Ctrl,
//! Cmd or Alt, the arrows, F6 and Escape still work. The sheet (☰ → Keyboard shortcuts) and
//! the palette (Ctrl+K) are reached either way. Every key that acts on a
//! passage acts on the active pane (`pane::active`); while two panes are
//! open, the keys that scroll a page (Page Down, Space, Home…) scroll the
//! active pane's column, here (`pane::on_scroll_key`).
//!
//! Each `preventDefault` is within the key. The dispatcher is registered
//! first of the pieces' `document` listeners (`page::mount`), so the Escape
//! it uses is marked handled before the surfaces' Escape (`surfaces`) and
//! Aa's keys hear it; the modals' capturing listeners on `window` still
//! come before it, and stop the keys they take.

use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;
use web_sys::{Element, HtmlElement, KeyboardEvent};

use crate::aa;
use crate::bridge;
use crate::card::{self, Ask, SelectionFacts};
use crate::card_text::{self, Slot};
use crate::dom;
use crate::keyboard_text::{self as text, Press, Rect, Route, Selected};
use crate::margin;
use crate::page;
use crate::pane;
use crate::pane_text::{self, SplitKey};
use crate::preferences;
use crate::prefs;
use crate::reader::{self, Load, Request};
use crate::reader_text::Which;
use crate::surfaces::{self, Surface};

/// Every verse the reader can select: the chapter being read, in each
/// translation column it's shown in. Neither the faded neighbors nor
/// cross-reference text carry `data-translation`.
pub const SELECTABLE: &str = ".chapter-main .verse[data-translation]";

/// Runs `load` (a load's remainder, after what it sent within the key).
fn spawn(load: Load) {
    spawn_local(async move {
        load.await;
    });
}

/// The chapter before (`Prev`) or after (`Next`) the one on screen, as ←
/// and → (and ‹ and ›, and the palette's commands) turn to it, from its top
/// ([`reader::turn_to`]): by the active pane's inner element's
/// `data-prev-book` and `data-prev-chapter` (or `data-next-*`), the
/// backend's.
pub fn turn_chapter(which: Which) {
    let Some(inner) = pane::active().inner() else {
        return;
    };
    let (book, chapter) = match which {
        Which::Prev => ("data-prev-book", "data-prev-chapter"),
        Which::Next => ("data-next-book", "data-next-chapter"),
    };
    let Some(book) = inner.get_attribute(book).filter(|b| !b.is_empty()) else {
        return;
    };
    let number = |value: Option<String>| value.and_then(|v| v.trim().parse::<i64>().ok());
    if let (Some(book_id), Some(chapter)) =
        (number(Some(book)), number(inner.get_attribute(chapter)))
    {
        reader::turn_to(pane::active(), book_id, chapter);
    }
}

/// `[` and `]`: chapter 1 of the book before or after, from the top (the
/// backend names them), or a toast at the Bible's ends. Not a jump: like ←
/// and →, it moves on from where the reader is.
pub fn step_book(which: Which) {
    spawn(reader::ask(pane::active(), Request::Book { which }));
}

/// Back (-1) or forward (1) through the passages jumped to.
pub fn go_history(step: i32) {
    spawn(reader::ask(pane::active(), Request::History { step }));
}

fn rect_of(el: &Element) -> Rect {
    let r = el.get_bounding_client_rect();
    Rect {
        top: r.top(),
        bottom: r.bottom(),
        height: r.height(),
    }
}

fn data_verse(el: &Element) -> Option<i64> {
    el.get_attribute("data-verse")?.trim().parse().ok()
}

/// The first (`first`) or last verse of column `code` that's in view, or
/// none when none is (or there's no layout to tell).
fn verse_in_view(code: &str, first: bool) -> Option<i64> {
    let pane = pane::active();
    let found = pane.query_all(&format!(r#"{SELECTABLE}[data-translation="{code}"]"#));
    let view = pane.scroller().view().unwrap_or_default();
    let seen: Vec<HtmlElement> = found
        .into_iter()
        .filter(|el| text::in_view(rect_of(el), view.top, view.bottom))
        .collect();
    let el = if first { seen.first() } else { seen.last() }?;
    data_verse(el)
}

/// Scrolls just enough to bring verse `number` of column `code` into view.
fn reveal_verse(code: &str, number: i64) {
    let pane = pane::active();
    let Some(el) = pane.query(&format!(
        r#"{SELECTABLE}[data-translation="{code}"][data-verse="{number}"]"#
    )) else {
        return;
    };
    let scroller = pane.scroller();
    let view = scroller.view().unwrap_or_default();
    if let Some(by) = text::reveal(rect_of(&el), view.top, view.bottom) {
        scroller.scroll_by(by);
    }
}

/// j and k: the verse after (`step` 1) or before (-1) the selection, in the
/// reading column (the left one while comparing), skipping any the
/// translation doesn't number; with `extend` (Shift), the selection's
/// moving end instead. The chapter and the selection are the card's. The
/// page scrolls only as far as the verse needs.
fn step_selection(step: i64, extend: bool) {
    let facts = card::facts();
    let Some(chapter) = facts.chapter else {
        return;
    };
    let code = chapter.translation_code;
    let selection = facts.selection.as_ref().map(|s: &SelectionFacts| Selected {
        translation_code: &s.translation_code,
        anchor: s.anchor,
        start: s.start,
        end: s.end,
    });
    let Some((anchor, focus)) = text::step_selection(
        &chapter.numbers,
        selection.as_ref(),
        &code,
        step,
        extend,
        || verse_in_view(&code, step > 0),
    ) else {
        return;
    };
    card::ask(Ask::Select {
        translation_code: code.clone(),
        anchor,
        focus,
    });
    reveal_verse(&code, focus);
}

/// Whether the key belongs to something else: a form control (About's
/// checkbox, the search box, which handles its own), the search results or
/// Copy as…, or an open dialog (they handle their own keys).
fn not_ours(event: &KeyboardEvent) -> bool {
    if let Some(target) = event.target().and_then(|t| t.dyn_into::<Element>().ok()) {
        if matches!(target.tag_name().as_str(), "INPUT" | "TEXTAREA" | "SELECT") {
            return true;
        }
        if target
            .closest("#search-panel, #copy-as-menu")
            .ok()
            .flatten()
            .is_some()
        {
            return true;
        }
    }
    crate::overlays::modal_open()
}

/// No text is selected on the page (a drag-highlight copies as usual).
fn no_text_selected() -> bool {
    web_sys::window()
        .and_then(|w| w.get_selection().ok().flatten())
        .is_none_or(|selection| selection.is_collapsed())
}

fn on_keydown(event: &KeyboardEvent) {
    if not_ours(event) {
        return;
    }
    let key = event.key();
    let press = Press {
        key: &key,
        ctrl: event.ctrl_key(),
        meta: event.meta_key(),
        alt: event.alt_key(),
        shift: event.shift_key(),
        alt_graph: event.get_modifier_state("AltGraph"),
    };
    let single_keys = prefs::on(&preferences::SINGLE_KEY_SHORTCUTS);
    let Some(route) = text::route_for(&press, single_keys) else {
        // Page Down, Space, Home and the rest: the active pane's column,
        // while two are open (`pane::on_scroll_key`); the browser's else.
        pane::on_scroll_key(event);
        return;
    };
    if text::always_prevented(route) {
        event.prevent_default();
    }
    match route {
        // Escape backs out one step at a time, the topmost thing first: the
        // search box, then an open popover or panel (closed by `surfaces`,
        // which skips an Escape already handled here), then a margin note
        // open in place (`margin`), then a cross-reference previewed in the
        // card, then a verse selection, then reading mode (`surfaces`).
        Route::Escape => {
            if page::search_shown() {
                page::set_search_open(false);
                event.prevent_default();
            } else if surfaces::current().is_none()
                && (margin::fold_open() || card::ask(Ask::Escape))
            {
                event.prevent_default();
            }
        }
        Route::History(step) => go_history(step),
        Route::Shortcuts => page::open_shortcuts(None),
        Route::Search => page::set_search_open(true),
        // Unless the reader has highlighted some text, which copies as
        // usual.
        Route::Copy => {
            if no_text_selected() && card::ask(Ask::Copy) {
                event.prevent_default();
            }
        }
        Route::CopyAs => {
            if card::ask(Ask::CopyAsOpen(Slot::Selection)) {
                event.prevent_default();
            }
        }
        Route::Library => surfaces::toggle_surface(Surface::Library, None),
        Route::Note => {
            if card::ask(Ask::Note(page::focused())) {
                event.prevent_default();
            }
        }
        Route::Bookmark => {
            if card::ask(Ask::Bookmark) {
                event.prevent_default();
            }
        }
        Route::Highlight => {
            let colors = card::selection_colors();
            let colors: Vec<Option<&str>> = colors.iter().map(Option::as_deref).collect();
            let next = card_text::next_highlight(&colors).map(str::to_owned);
            if card::ask(Ask::Highlight(next)) {
                event.prevent_default();
            }
        }
        Route::ClosePane => {
            if pane::split() {
                pane::close_second();
                event.prevent_default();
            }
        }
        Route::Split => {
            let chapter_shown = reader::chapter_shown(pane::active());
            match pane_text::split_key(pane::split(), chapter_shown) {
                SplitKey::OpenBeside => {
                    spawn(reader::open_here_beside());
                    event.prevent_default();
                }
                SplitKey::CloseSecond => {
                    pane::close_second();
                    event.prevent_default();
                }
                SplitKey::Nothing => {}
            }
        }
        Route::NotesBeside => {
            aa::toggle_notes_beside();
            event.prevent_default();
        }
        Route::Picker => pane::open_picker(),
        Route::Translation => pane::toggle_translation(),
        Route::Step { step, extend } => step_selection(step, extend),
        Route::Book(which) => step_book(which),
        // Through its own toggle, in the translation button's popover.
        Route::Compare => {
            if let Some(compare) = bridge::document()
                .and_then(|d| d.get_element_by_id("compare-btn"))
                .and_then(|el| el.dyn_into::<HtmlElement>().ok())
            {
                compare.click();
            }
        }
        // The call Aa's button makes, so focus and the sidebar follow as
        // they do from it.
        Route::ReadingMode => aa::set_reader_mode(!prefs::on(&preferences::READER_MODE)),
        Route::Turn(which) => turn_chapter(which),
        Route::SwitchPane => {
            if pane::switch() {
                event.prevent_default();
            }
        }
    }
}

/// Listens on `document` for the reader's keys. Called by `page::mount`,
/// before any piece's own `document` listeners.
pub fn mount() {
    let Some(document) = bridge::document() else {
        return;
    };
    dom::on(&document, "keydown", |event| {
        if let Some(event) = event.dyn_ref::<KeyboardEvent>() {
            on_keydown(event);
        }
    });
}
