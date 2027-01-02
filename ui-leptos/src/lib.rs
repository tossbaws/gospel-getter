//! Gospel Getter's UI: Rust (Leptos) compiled to WebAssembly and loaded by
//! `ui/index.html` (Trunk builds the page; see `Trunk.toml`). Each module's
//! role is in the module map, this crate's `README.md`.
//!
//! If this module fails to load, the chapter still shows, as plain text, in
//! the saved look (the page's small fallback reads it, and its pre-paint
//! script applies the look), with a line saying the rest of the reader
//! isn't available. That line is all a reader is told: nothing else on the
//! page answers a click or a key (the page has no script of its own to say
//! what isn't available), nothing opens, no setting can be changed, and no
//! update is offered.

mod aa;
mod aa_text;
mod about;
mod boot;
// The books' abbreviations, shared with the backend, which compiles the same
// file.
#[path = "../../shared/book_aliases.rs"]
pub mod book_aliases;
mod bridge;
mod card;
mod card_text;
mod clicks;
// The values the backend must agree on (the highlight colors, the support
// page), shared with the backend, which compiles the same file.
#[path = "../../shared/constants.rs"]
pub mod constants;
mod divider;
mod divider_text;
mod dom;
mod dto;
mod export_choice;
mod export_notes;
mod findings;
mod findings_text;
mod import_preview;
mod import_text;
mod install;
mod intent;
mod ipc;
mod keyboard;
mod keyboard_text;
mod library;
mod library_text;
mod margin;
mod margin_text;
mod nav;
mod nav_text;
mod note_copy;
mod note_editor;
mod note_links;
mod note_markdown;
mod note_text;
mod overlays;
mod page;
mod page_text;
mod palette;
mod pane;
mod pane_text;
// How a passage is named, shared with the backend, which compiles the same
// file.
#[path = "../../shared/passage_reference.rs"]
pub mod passage_reference;
mod picker;
mod picker_text;
// The saved settings' one table, shared with the backend (src-tauri), which
// compiles the same file.
#[path = "../../shared/preferences.rs"]
pub mod preferences;
mod prefs;
mod quotation;
mod quotation_text;
mod reader;
mod reader_text;
mod search;
mod search_text;
mod shortcut_table;
mod shortcuts;
mod surfaces;
mod surfaces_text;
mod text;
mod update_text;
mod updates;
// A verse's parts and footnotes, shared with the backend, which compiles the
// same file.
#[path = "../../shared/verse_parts.rs"]
pub mod verse_parts;
mod welcome;
// The commands' answers both sides read whole, shared with the backend,
// which compiles the same file.
#[path = "../../shared/wire.rs"]
pub mod wire;

use wasm_bindgen::prelude::*;

/// Mounts every piece, the reader with the first (see `mount_the_rest`).
/// Called by wasm-bindgen once the module is loaded.
#[wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();
    // The page's own listeners first (the ☰ items, the click dispatcher, the
    // keyboard dispatcher), so each runs before any piece's listener for the
    // same event on the same element.
    page::mount();
    // Before anything under the document sees a click on a note's link.
    note_links::mount();
    // The popovers and panels, and the picker's shape, ahead of the other
    // pieces.
    surfaces::mount();
    // The panes: a press or focus in one makes it active, and the tests'
    // way into a second one (`window.gospelGetterPanes`).
    pane::mount();
    // Aa and the saved settings next: their records (the `<select>`s) are
    // filled before any piece reads them.
    aa::mount();
    // Aa's "Let AI agents save findings".
    findings::mount();
    // The selection card, which the reader tells about each chapter, and
    // the reader, before the rest; then boot: its chapter is on its way (or
    // in, and drawn now, within this call).
    card::mount();
    margin::mount();
    // The divider beside the notes: its keys before the dispatcher's.
    divider::mount();
    reader::mount();
    // Back, Forward and Recent places hear boot's books.
    nav::mount();
    boot::start();
    // The table of shortcuts, for the tests (`window.gospelGetterShortcuts`).
    bridge::export_shortcuts();
    // The overlays' one list, for the tests (`window.gospelGetterOverlays`).
    overlays::export();
    clicks::offer_skip_link();
    // The rest in a task of its own, so the chapter is shown (painted)
    // before they mount.
    let rest = Closure::once_into_js(mount_the_rest);
    if web_sys::window()
        .and_then(|w| w.set_timeout_with_callback(rest.unchecked_ref()).ok())
        .is_none()
    {
        mount_the_rest();
    }
}

/// What runs once every piece has mounted, in this order: what each asked
/// for before the piece it asked had mounted, asked again. `page` first
/// (boot's Library lists, its welcome question, the picker's books, the
/// launch check), then the card (its Library lists), then the reader (the
/// picker's chapter). The names are for the test that pins the order.
const READY: [(&str, fn()); 3] = [
    ("page", page::on_ready),
    ("card", card::on_ready),
    ("reader", reader::on_ready),
];

/// Mounts the dialogs, About, the Library, search and the picker, then runs
/// [`READY`].
fn mount_the_rest() {
    let Some(body) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.body())
    else {
        return;
    };
    // Each dialog is a modal overlay (position: fixed, above the page's
    // toast and banner by z-index), so where it sits in the body does not
    // matter; they go at the end. The handles are forgotten on purpose:
    // the dialogs live as long as the page.
    leptos::mount::mount_to(body.clone(), export_choice::ExportChoice).forget();
    leptos::mount::mount_to(body.clone(), export_notes::ExportNotes).forget();
    leptos::mount::mount_to(body.clone(), quotation::Quotation).forget();
    leptos::mount::mount_to(body.clone(), shortcuts::Shortcuts).forget();
    leptos::mount::mount_to(body.clone(), welcome::WelcomeCard).forget();
    leptos::mount::mount_to(body.clone(), import_preview::ImportDialog).forget();
    leptos::mount::mount_to(body, note_editor::NoteEditor).forget();
    // About and the update banner are not modals stacked anywhere: each
    // has its own place in the page (focus order), so they are drawn in a
    // holder first and moved there.
    if let Some(holder) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.create_element("div").ok())
        .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
    {
        leptos::mount::mount_to(holder.clone(), about::AboutAndUpdates).forget();
        about::place(&holder);
    }
    // The Library's tabs and lists go inside the page's panel, and
    // the search box's contents inside the page's search panel.
    library::mount();
    search::mount();
    // The picker's books and chapters go inside the page's picker.
    picker::mount();
    // Every piece is there: what was asked of one before it mounted is
    // asked again.
    for (_, on_ready) in READY {
        on_ready();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn ready_runs_page_then_card_then_reader() {
        let order: Vec<&str> = super::READY.iter().map(|(name, _)| *name).collect();
        assert_eq!(order, ["page", "card", "reader"]);
    }
}
