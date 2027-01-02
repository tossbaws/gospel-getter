//! The header's popovers and panels, and the book and chapter picker's two
//! shapes: what opens and closes them. The surfaces are the translation
//! button's popover, Aa, the Library, the ☰ menu, About, the picker when
//! it's a popover, and Recent places (`surfaces_text::Surface`). Only one
//! is open at a time; Escape closes it, and so does a click outside a
//! popover (the translation's, Aa's, the menus or the picker). Opening one
//! moves focus into it, and closing it gives focus back to the button that
//! opened it, without scrolling the page.
//!
//! The picker is a sidebar down the left on a window at least 1200px wide
//! (`preferences::WIDE_QUERY`), unless the reader hid it or is in reading
//! mode, and a popover from the reference button otherwise. At 1200px the
//! sidebar (`--sidebar-width`, 264px) and the page's gutters leave 888px
//! for the chapter and its two faded neighbors: a reading column of about
//! 51 characters at the default size (55 in the default 1280px window,
//! which gets the sidebar; 62 from 1440px up, as without it). Any narrower
//! and the column drops below 50. The page's pre-paint script sets
//! `html[data-wide]` and `html[data-picker]` before the first frame, so
//! the page is laid out for it from the start; this keeps them from then
//! on.
//!
//! What's inside them is the other pieces': Aa and the translations
//! (`aa`, drawn here as they open), the Library's tabs and lists
//! (`library`), the picker's books and chapters (`picker`), About
//! (`about`, whose own keys close it through here). The ☰ menu's items
//! are the page's, and this crate's for About.
//!
//! The keyboard (`keyboard`) and the page's glue (`page`) open and close
//! them here ([`current`], [`close`], [`toggle_surface`], [`open_picker`]);
//! the pieces that follow them are told as each opens (the Library, then
//! search) and closes (the updater, then the Library). The frontend tests and the GUI checks
//! read which is open from `window.gospelGetterSurfaces.current()`
//! ([`export_surfaces`]). Without this module, nothing opens.
//!
//! Everything happens within the click or key. A resize across 1200px
//! (D14), or with two panes open across 900px (tabs, `pane`), keeps the
//! reading place the reader last saw, in every pane
//! ([`on_shape_change`],
//! [`note_painted_place`]), even right after a scroll, and in Chromium,
//! whatever place its scroll anchoring kept ([`SCROLL_BEFORE_RESIZE`]),
//! also when the scroll's own events came after the resize's
//! ([`SCROLLED_AFTER_RESIZE`]).

use std::cell::{Cell, RefCell};

use wasm_bindgen::prelude::*;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{
    AddEventListenerOptions, Element, EventTarget, HtmlElement, KeyboardEvent, MediaQueryList,
    Node, ResizeObserver,
};

use crate::aa;
use crate::bridge;
use crate::dom::{self, by_id};
use crate::nav;
use crate::pane::{self, PaneId, PerPane, Scroller};
use crate::preferences;
use crate::prefs;
pub use crate::surfaces_text::Surface;
use crate::surfaces_text::{self as text, MenuKey};

thread_local! {
    /// The surface that's open.
    static CURRENT: Cell<Option<Surface>> = const { Cell::new(None) };
    /// Where focus goes back to as it closes.
    static RETURN_FOCUS: RefCell<Option<HtmlElement>> = const { RefCell::new(None) };
    /// The picker is open as the popover.
    static PICKER_POPOVER_OPEN: Cell<bool> = const { Cell::new(false) };
    /// `matchMedia(WIDE_QUERY)`: is there room for the sidebar?
    static WIDE: RefCell<Option<MediaQueryList>> = const { RefCell::new(None) };
    /// `matchMedia(pane_text::BARS_QUERY)`: is there room for two panes
    /// side by side?
    static TWO_ACROSS: RefCell<Option<MediaQueryList>> = const { RefCell::new(None) };
    /// Each pane's place as it went out of view ([`Parked`]).
    static PARKED: RefCell<PerPane<Option<Parked>>> = RefCell::new(PerPane::default());
    /// Each pane as last painted ([`note_painted_place`]).
    static PAINTED_LAYOUT: RefCell<PerPane<Option<PaintedLayout>>> =
        RefCell::new(PerPane::default());
    /// A frame is asked for, to note the painted layout.
    static LAYOUT_PENDING: Cell<bool> = const { Cell::new(false) };
    /// The scroll position the page's last `scroll` event found.
    static SCROLL_SEEN: Cell<f64> = const { Cell::new(0.0) };
    /// Each pane's verse put back where the reader was ([`hold_place`]),
    /// kept there as the page settles until the reader scrolls.
    static HELD: RefCell<PerPane<Option<Held>>> = RefCell::new(PerPane::default());
    /// The scrollers [`hold_place`]'s scroll listener is on (each stays,
    /// idle, after): the window, or a pane's column.
    static LISTENING_FOR_HELD: RefCell<Vec<EventTarget>> = const { RefCell::new(Vec::new()) };
    /// [`SCROLL_SEEN`] as the last resize's event came, before the scroll
    /// event of anything that scrolled for it ([`on_shape_change`]).
    static SCROLL_BEFORE_RESIZE: Cell<Option<f64>> = const { Cell::new(None) };
    /// A scroll ended (`scrollend`) after the last resize's event: a scroll
    /// with no frame between it and the resize, whose events come after
    /// the resize's, so [`SCROLL_BEFORE_RESIZE`] is older than the
    /// reader's place. Chromium's anchoring scrolls without one.
    static SCROLLED_AFTER_RESIZE: Cell<bool> = const { Cell::new(false) };
}

// ---- The page's elements.

/// The surface's element. About's is looked up whenever it's needed.
fn element(surface: Surface) -> Option<HtmlElement> {
    by_id(surface.element_id())
}

fn toggle_of(surface: Surface) -> Option<HtmlElement> {
    surface.toggle_id().and_then(by_id)
}

/// An attribute of `<html>`.
fn root_data(name: &str) -> Option<String> {
    bridge::document()?.document_element()?.get_attribute(name)
}

fn is_reader_mode() -> bool {
    root_data("data-reader-mode").as_deref() == Some("on")
}

fn is_wide() -> bool {
    WIDE.with_borrow(|wide| wide.as_ref().is_some_and(MediaQueryList::matches))
}

/// There's room for two panes side by side (`pane_text::BARS_QUERY`); with
/// no media queries to ask, there is.
pub fn two_across() -> bool {
    TWO_ACROSS.with_borrow(|query| query.as_ref().is_none_or(MediaQueryList::matches))
}

/// The sidebar shows on a wide window unless the reader hid it; reading
/// mode never shows it.
fn sidebar_shown() -> bool {
    text::sidebar_shown(
        is_wide(),
        root_data("data-sidebar").as_deref(),
        root_data("data-reader-mode").as_deref(),
    )
}

/// On the page and shown: somewhere focus can go back to.
fn shown(el: &HtmlElement) -> bool {
    dom::usable(el)
        && web_sys::window()
            .and_then(|w| w.get_computed_style(el).ok().flatten())
            .and_then(|style| style.get_property_value("display").ok())
            .is_none_or(|display| display != "none")
}

/// The element that has focus: what a focus that was inside a surface
/// would be.
fn active() -> Option<Element> {
    dom::active_element()
}

fn contains(el: &Element, node: Option<&Node>) -> bool {
    node.is_some() && el.contains(node)
}

// ---- The picker's two shapes.

/// On `<html>`, for the CSS: `data-wide` while there's room for the
/// sidebar, and `data-picker="sidebar"` while it shows (the page makes room
/// for it).
fn apply_picker_shape() {
    let Some(root) = bridge::document().and_then(|d| d.document_element()) else {
        return;
    };
    if is_wide() {
        let _ = root.set_attribute("data-wide", "");
    } else {
        let _ = root.remove_attribute("data-wide");
    }
    if sidebar_shown() {
        let _ = root.set_attribute("data-picker", "sidebar");
    } else {
        let _ = root.remove_attribute("data-picker");
    }
}

/// The picker takes the shape the window, reading mode and the sidebar
/// setting call for. As the sidebar it's a navigation landmark, shown
/// while [`sidebar_shown`]; as the popover it's a dialog, shown while open.
/// The reference button and the sidebar's own button say which. As it
/// appears, the picker (`picker`) scrolls to the book being read.
pub fn sync_picker() {
    apply_picker_shape();
    let (Some(picker), Some(ref_btn), Some(sidebar_toggle)) =
        (by_id("picker"), by_id("ref-btn"), by_id("sidebar-toggle"))
    else {
        return;
    };
    let sidebar = sidebar_shown();
    let was_hidden = picker.hidden();
    picker.set_hidden(!(sidebar || PICKER_POPOVER_OPEN.get()));
    if sidebar {
        let _ = picker.remove_attribute("role");
        let _ = ref_btn.remove_attribute("aria-haspopup");
    } else {
        let _ = picker.set_attribute("role", "dialog");
        let _ = ref_btn.set_attribute("aria-haspopup", "dialog");
    }
    let _ = ref_btn.set_attribute("aria-expanded", &(!picker.hidden()).to_string());
    let _ = sidebar_toggle.set_attribute("aria-expanded", &sidebar.to_string());
    crate::pane::picker_synced(&ref_btn);
    if was_hidden && !picker.hidden() {
        crate::picker::picker_shown();
    }
}

/// What a reading place can be: a heading or verse of the chapter being
/// read, or a gap in compare's columns.
const PLACE_MARKS: &str =
    ".chapter-main .chapter-heading, .chapter-main .verse[data-verse], .chapter-main .compare-gap";

/// Every heading and verse of the reading row, the faded chapters'
/// beside it too, in page order: what Chromium's scroll anchoring keeps in
/// place ([`scroll_before_anchoring`]).
const ROW_MARKS: &str = ".reading-row .chapter-heading, .reading-row .chapter-heading-link, \
     .reading-row .edge-card-title, .reading-row .edge-card-detail, \
     .reading-row .verse[data-verse], .reading-row .compare-gap";

/// The heading of the chapter being read.
const HEADING: &str = ".chapter-main .chapter-heading";

/// What follows the chapter's verses: its end's buttons, Copy chapter…
/// and its lists; not the divider beside the notes, which runs down the
/// whole chapter.
const AFTER_THE_VERSES: &str = ".chapter-main > .chapter-end, \
     .chapter-main > .chapter-end ~ :not(.text-divider)";

/// The marks a reading place can be in `pane`, in order.
fn place_marks(pane: PaneId) -> Vec<HtmlElement> {
    pane.query_all(PLACE_MARKS)
}

/// Each element's top and bottom in the page, scrolled to `y`.
fn page_boxes(elements: &[HtmlElement], y: f64) -> Vec<(f64, f64)> {
    elements
        .iter()
        .map(|element| {
            let rect = element.get_bounding_client_rect();
            (rect.top() + y, rect.bottom() + y)
        })
        .collect()
}

/// The reader's place in a pane: the first heading or verse of the chapter
/// being read there that reaches below the bar over it, and where it is on
/// screen (`top`), as is the foot of that bar (`bar`).
#[derive(Clone)]
pub struct Place {
    pane: PaneId,
    mark: HtmlElement,
    top: f64,
    bar: f64,
}

/// A pane's place as it went out of view (two panes open, only the active
/// one showing, `pane::in_view`): its mark, `offset` px below the bar, put
/// back as the pane comes into view again ([`keep_places`]). Kept here,
/// not left to the pane's column: a column hidden (`display: none`) needn't
/// keep its scroll position (the design's UNVERIFIED 3), and a hidden pane
/// has no layout to measure a place in.
struct Parked {
    mark: HtmlElement,
    offset: f64,
}

/// A pane as last painted: where each mark [`reading_place`] looks at is
/// in what scrolls it (its top and bottom; scrolling doesn't move it
/// there), and where the bar over it ends on screen.
struct PaintedLayout {
    bar_bottom: f64,
    marks: Vec<HtmlElement>,
    /// Each mark's top and bottom in the page, in order.
    at: Vec<(f64, f64)>,
    /// The reading row's marks ([`ROW_MARKS`]), and each one's top and
    /// bottom in the page.
    row: Vec<HtmlElement>,
    row_at: Vec<(f64, f64)>,
}

/// The reader's place in `pane` as it's laid out now, if anything of the
/// chapter reaches below the bar.
pub fn reading_place(pane: PaneId) -> Option<Place> {
    let bar = pane.scroller().view()?.top;
    let (mark, top) = first_reaching_below(bar, place_marks(pane))?;
    Some(Place {
        pane,
        mark,
        top,
        bar,
    })
}

/// The first of `marks` that reaches below `bar` on screen, and its top
/// there.
fn first_reaching_below(bar: f64, mut marks: Vec<HtmlElement>) -> Option<(HtmlElement, f64)> {
    // Each mark's box is read once, up to the one kept.
    let mut top = 0.0;
    let index = text::first_below(
        bar,
        marks.iter().map(|mark| {
            let rect = mark.get_bounding_client_rect();
            top = rect.top();
            rect.bottom()
        }),
    )?;
    Some((marks.swap_remove(index), top))
}

/// How much of a verse has to show for Skip to passage to land on it, in
/// px: less is only the space under its last line, and focus there would
/// look like the bar's own edge, or Compare's column heading's.
const SHOWS: f64 = 8.0;

/// Where Skip to passage puts focus in `pane`: its reading place
/// ([`reading_place`]), if [`SHOWS`] of it does, but in Compare a verse of
/// `code`'s column, below the column headings too, which stick under the
/// bar and would cover it. Past the last verse, it's the block of the
/// chapter's end in view there, as focus on a verse would be out of sight;
/// with nothing of the chapter in view (beside a longer neighbor), its
/// heading. None with no chapter drawn.
pub fn landing(pane: PaneId, code: &str) -> Option<HtmlElement> {
    let bar = pane.scroller().view()?.top;
    let first = |selector: &str, bar: f64| {
        first_reaching_below(bar + SHOWS, pane.query_all(selector)).map(|(mark, _)| mark)
    };
    let below_heads = pane
        .query(".chapter-main .compare-head")
        .map_or(bar, |head| {
            bar.max(head.get_bounding_client_rect().bottom())
        });
    let verses = format!(r#".chapter-main .verse[data-translation="{code}"]"#);
    first(HEADING, bar)
        .or_else(|| first(&verses, below_heads))
        .or_else(|| first(AFTER_THE_VERSES, bar))
        .or_else(|| pane.query(HEADING))
}

/// Notes each pane as painted ([`PaintedLayout`]), in the animation frame
/// after anything that can move it (one frame asked for at most). By then
/// that frame's resize and media query listeners have run, so
/// [`on_shape_change`] still finds the layout from before the change.
pub fn note_painted_place() {
    if LAYOUT_PENDING.replace(true) {
        return;
    }
    let noted = Closure::once_into_js(|| {
        LAYOUT_PENDING.set(false);
        for pane in [PaneId::First, PaneId::Second] {
            if !pane::in_view().any(|shown| shown == pane) {
                PAINTED_LAYOUT.with_borrow_mut(|layouts| layouts[pane] = None);
                continue;
            }
            let scroller = pane.scroller();
            let y = scroller.y().unwrap_or(0.0);
            let marks = place_marks(pane);
            let at = page_boxes(&marks, y);
            let row = pane.query_all(ROW_MARKS);
            let row_at = page_boxes(&row, y);
            let Some(view) = scroller.view() else {
                continue;
            };
            let layout = PaintedLayout {
                bar_bottom: view.top,
                marks,
                at,
                row,
                row_at,
            };
            PAINTED_LAYOUT.with_borrow_mut(|layouts| layouts[pane] = Some(layout));
        }
    });
    let asked = web_sys::window().is_some_and(|window| {
        window
            .request_animation_frame(noted.unchecked_ref())
            .is_ok()
    });
    if !asked {
        LAYOUT_PENDING.set(false);
    }
}

/// The reader's place in `pane`'s painted layout scrolled to `y`, as
/// [`reading_place`] would have measured it there; none with no layout
/// painted yet, or a place no longer on the page.
fn painted_place_at(pane: PaneId, y: f64) -> Option<Place> {
    PAINTED_LAYOUT.with_borrow(|layouts| {
        let layout = layouts[pane].as_ref()?;
        let (index, top) = text::place_at(layout.bar_bottom, &layout.at, y)?;
        let mark = &layout.marks[index];
        mark.is_connected().then(|| Place {
            pane,
            mark: mark.clone(),
            top,
            bar: layout.bar_bottom,
        })
    })
}

/// The scroll position `pane` had before Chromium's anchoring scrolled
/// it for a resize: the one at which the painted layout's first mark of
/// the reading row under the bar, Chromium's anchor, stood where it stands
/// now (`surfaces_text::scroll_before_anchoring`). None with no layout
/// painted, or no mark that fits.
fn scroll_before_anchoring(pane: PaneId) -> Option<f64> {
    let height = pane.scroller().view()?.bottom;
    PAINTED_LAYOUT.with_borrow(|layouts| {
        let layout = layouts[pane].as_ref()?;
        let now: Vec<_> = layout
            .row
            .iter()
            .map(|mark| {
                mark.is_connected().then(|| {
                    let rect = mark.get_bounding_client_rect();
                    (rect.top(), rect.bottom())
                })
            })
            .collect();
        text::scroll_before_anchoring(layout.bar_bottom, height, &layout.row_at, &now)
    })
}

/// Runs `change` (which reflows the page) keeping the reader's place in
/// every pane: the first heading or verse of the chapter being read there
/// that reaches below the bar stays where it was on screen, or where
/// `place` says it was in its pane.
pub fn keep_reading_place(change: impl FnOnce(), place: Option<Place>) {
    keep_places(change, place.into_iter().collect());
}

/// [`keep_reading_place`], with a place for any number of panes: each
/// pane's is `given`'s, or as it's found before `change`. `change` can
/// also change which panes are in view (`pane::in_view`: the tabs, or the
/// active one alone): a pane that goes out of view keeps its place as it
/// was ([`Parked`]), and one that comes into view has its place put back.
/// The window's place stays where it was on screen, under the top bar that
/// never moves; a pane's own column keeps its place the same distance
/// below its view's top, which moves as its bar comes or goes (tabs,
/// reading mode): kept where it was on screen, it would be under the bar.
fn keep_places(change: impl FnOnce(), given: Vec<Place>) {
    let before: Vec<PaneId> = pane::in_view().collect();
    let places: Vec<Place> = before
        .iter()
        .filter_map(|&pane| {
            given
                .iter()
                .find(|place| place.pane == pane)
                .cloned()
                .or_else(|| reading_place(pane))
        })
        .collect();
    change();
    let after: Vec<PaneId> = pane::in_view().collect();
    for place in places {
        if !after.contains(&place.pane) {
            let parked = Parked {
                offset: place.top - place.bar,
                mark: place.mark,
            };
            PARKED.with_borrow_mut(|all| all[place.pane] = Some(parked));
            continue;
        }
        let scroller = place.pane.scroller();
        let wanted = match &scroller {
            Scroller::Window => place.top,
            Scroller::Element(_) => scroller
                .view()
                .map_or(place.top, |view| view.top + place.top - place.bar),
        };
        if let Some(shift) = text::scroll_shift(wanted, place.mark.get_bounding_client_rect().top())
        {
            scroller.scroll_by(shift);
        }
    }
    for pane in after.into_iter().filter(|pane| !before.contains(pane)) {
        if let Some(parked) = PARKED.with_borrow_mut(|all| all[pane].take()) {
            put_parked(pane, parked);
        }
    }
    note_painted_place();
}

/// Puts a pane's place back as it comes into view: its mark, or, if its
/// chapter was drawn again while out of view, the same verse in it; the
/// chapter's top if neither is there.
fn put_parked(pane: PaneId, parked: Parked) {
    let mark = if parked.mark.is_connected() {
        Some(parked.mark)
    } else {
        parked
            .mark
            .get_attribute("data-translation")
            .zip(parked.mark.get_attribute("data-verse"))
            .and_then(|(code, verse)| {
                pane.query(&crate::reader_text::verse_selector(
                    &code,
                    verse.parse().ok()?,
                ))
            })
    };
    match mark {
        Some(mark) => put_place(pane, mark, parked.offset),
        None => pane.scroller().scroll_to(0.0),
    }
}

/// Forgets `pane`'s place (the second pane closing).
pub fn forget(pane: PaneId) {
    let_go_of_place(pane);
    PARKED.with_borrow_mut(|all| all[pane] = None);
    PAINTED_LAYOUT.with_borrow_mut(|layouts| layouts[pane] = None);
}

/// The verse at the top of the reading pane, in `code`'s column, and how far
/// its top is below the bar's bottom: the reader's place as
/// [`keep_reading_place`] keeps it, from the painted layout at the scroll
/// position now ([`painted_place_at`]), or, with none painted (or not this
/// chapter's), measured now ([`reading_place`]); for a pane out of view,
/// its place as it went ([`Parked`]). None when the place is the chapter's
/// heading or a gap in Compare's columns (the chapter's top, as far as
/// reopening goes), or nothing of the chapter reaches below the bar.
pub fn top_verse(pane: PaneId, code: &str) -> Option<(i64, f64)> {
    let (mark, offset) = if pane::in_view().any(|shown| shown == pane) {
        let y = pane.scroller().y()?;
        let place = painted_place_at(pane, y).or_else(|| reading_place(pane))?;
        (place.mark, place.top - place.bar)
    } else {
        PARKED.with_borrow(|all| {
            all[pane]
                .as_ref()
                .map(|parked| (parked.mark.clone(), parked.offset))
        })?
    };
    if mark.get_attribute("data-translation").as_deref() != Some(code) {
        return None;
    }
    let verse = mark.get_attribute("data-verse")?.parse().ok()?;
    Some((verse, offset))
}

/// Scrolls `pane` so `mark`'s top is `offset` px below the bar's bottom, as
/// [`keep_reading_place`] puts a place back: to the nearest whole pixel
/// (`surfaces_text::whole_pixel_top`), as the page can only scroll by one.
fn put_place(pane: PaneId, mark: HtmlElement, offset: f64) {
    let Some(view) = pane.scroller().view() else {
        return;
    };
    let wanted = view.top + offset;
    let top = text::whole_pixel_top(mark.get_bounding_client_rect().top(), wanted);
    keep_reading_place(
        || {},
        Some(Place {
            pane,
            mark,
            top,
            bar: view.top,
        }),
    );
}

/// Runs `change`, which moves `pane` into another scroller (a second pane
/// opened beside it, or closed), keeping the reader's place in it: the
/// verse at the top of its view ([`top_verse`], in `code`'s column) goes
/// back the same distance below the bar over it, or the chapter's top if
/// that's where it was.
pub fn move_place(pane: PaneId, code: &str, change: impl FnOnce()) {
    let top = top_verse(pane, code);
    change();
    let mark = top.and_then(|(verse, offset)| {
        Some((
            pane.query(&crate::reader_text::verse_selector(code, verse))?,
            offset,
        ))
    });
    match mark {
        Some((mark, offset)) => put_place(pane, mark, offset),
        None => {
            pane.scroller().scroll_to(0.0);
            note_painted_place();
        }
    }
}

/// A verse put back where the reader was ([`hold_place`]): the scroll
/// position of its pane that left it there, and what sees the pane change
/// size.
struct Held {
    mark: HtmlElement,
    offset: f64,
    y: f64,
    observer: ResizeObserver,
}

/// Puts `mark` (a verse in `pane`) `offset` px below the bar
/// ([`put_place`]) and keeps it there as the page settles, the fonts
/// arriving or the verses' marks changing their lines: whenever the pane
/// changes size, as long as it's still scrolled where this left it. The
/// reader scrolling it, or another chapter drawn in it
/// ([`let_go_of_place`]), ends it. Each pane holds its own: at a launch
/// with the panes split, the second pane's chapter is drawn while the
/// first's verse is still settling. A pane out of view (the tabs, reading
/// mode) has its place parked instead, put back as it comes into view, as
/// [`keep_reading_place`] parks one going out of view.
pub fn hold_place(pane: PaneId, mark: HtmlElement, offset: f64) {
    let_go_of_place(pane);
    if !pane::in_view().any(|shown| shown == pane) {
        PARKED.with_borrow_mut(|all| all[pane] = Some(Parked { mark, offset }));
        return;
    }
    put_place(pane, mark.clone(), offset);
    let (Some(window), Some(root)) = (web_sys::window(), pane.root()) else {
        return;
    };
    if !js_sys::Reflect::has(&window, &JsValue::from_str("ResizeObserver")).unwrap_or(false) {
        return;
    }
    let resized = Closure::<dyn Fn()>::new(move || {
        let held =
            HELD.with_borrow(|held| held[pane].as_ref().map(|h| (h.mark.clone(), h.offset, h.y)));
        let Some((mark, offset, y)) = held else {
            return;
        };
        if !mark.is_connected() || pane.scroller().y() != Some(y) {
            let_go_of_place(pane);
            return;
        }
        put_place(pane, mark, offset);
        note_held_scroll(pane);
    });
    let Ok(observer) = ResizeObserver::new(resized.as_ref().unchecked_ref()) else {
        return;
    };
    resized.forget();
    observer.observe(&root);
    let scroller = pane.scroller();
    HELD.with_borrow_mut(|held| {
        held[pane] = Some(Held {
            mark,
            offset,
            y: scroller.y().unwrap_or(0.0),
            observer,
        });
    });
    let Some(target) = scroller.target() else {
        return;
    };
    let listening = LISTENING_FOR_HELD.with_borrow_mut(|on| {
        let listening = on.contains(&target);
        if !listening {
            on.push(target.clone());
        }
        listening
    });
    if listening {
        return;
    }
    let scrolled = Closure::<dyn Fn()>::new(|| {
        for pane in [PaneId::First, PaneId::Second] {
            let y = HELD.with_borrow(|held| held[pane].as_ref().map(|h| h.y));
            if y.is_some_and(|y| pane.scroller().y() != Some(y)) {
                let_go_of_place(pane);
            }
        }
    });
    let passive = AddEventListenerOptions::new();
    passive.set_passive(true);
    let _ = target.add_event_listener_with_callback_and_add_event_listener_options(
        "scroll",
        scrolled.as_ref().unchecked_ref(),
        &passive,
    );
    scrolled.forget();
}

/// The scroll position `pane`'s held verse was put back at.
fn note_held_scroll(pane: PaneId) {
    let y = pane.scroller().y();
    HELD.with_borrow_mut(|held| {
        if let (Some(held), Some(y)) = (held[pane].as_mut(), y) {
            held.y = y;
        }
    });
}

/// Stops keeping a verse in place in `pane` ([`hold_place`]).
pub fn let_go_of_place(pane: PaneId) {
    if let Some(held) = HELD.with_borrow_mut(|held| held[pane].take()) {
        held.observer.disconnect();
    }
}

/// Shows or hides the sidebar, and remembers it (the saved settings').
fn set_sidebar(open: bool) {
    keep_reading_place(
        || {
            prefs::set(&preferences::SIDEBAR, if open { "open" } else { "closed" });
            sync_picker();
        },
        None,
    );
}

/// The reference button, or G: on a wide window, into the sidebar (showing
/// it, if it was hidden); otherwise the popover, which the button also
/// closes (`toggle`). Focus goes to the chapter being read. The books are
/// `picker`'s: until boot has handed them over, it says they aren't there.
pub fn open_picker(toggle: bool) {
    open_picker_from(toggle, None);
}

/// [`open_picker`], from `opener` (a pane's bar's reference button,
/// `pane`): the control the popover gives focus back to, and which toggles
/// it, as the top bar's own does.
pub fn open_picker_from(toggle: bool, opener: Option<HtmlElement>) {
    if is_wide() && !is_reader_mode() {
        if CURRENT.get().is_some_and(Surface::popover) {
            close(false);
        }
        if !sidebar_shown() {
            set_sidebar(true);
        }
        focus_into(Surface::Picker);
    } else if toggle {
        toggle_surface(Surface::Picker, opener);
    } else if CURRENT.get() != Some(Surface::Picker) {
        open(Surface::Picker, opener);
    }
    if let Some(picker) = by_id("picker")
        && !picker.hidden()
        && picker.query_selector(".book-item").ok().flatten().is_none()
    {
        crate::page::set_data_status("The book list isn\u{2019}t available.", true);
    }
}

/// A window resized across the breakpoint changes shape: an open popover
/// closes, and focus in a sidebar that's gone goes to the reference button.
/// The reading place stays, as with the sidebar's own button. By now the
/// page is laid out at the new width in the old shape, which the reader
/// never saw (and which can have another verse first under the bar).
/// The place is the painted layout's ([`painted_place_at`]) at the scroll
/// position the reader had. WebKitGTK has left the scroll position alone,
/// so that's the one now: right even when the page was scrolled after the
/// last frame, in the same one as the resize, which a place noted in that
/// frame would miss. Chromium's anchoring has already scrolled to keep a
/// place of its own
/// ([`Scroller::anchors_on_resize`](crate::pane::Scroller::anchors_on_resize)),
/// as it laid the page out at
/// the new width (in WebView2 before the resize's event), so it's the one
/// the page's last `scroll` event found as the resize's event came
/// ([`SCROLL_BEFORE_RESIZE`]): the anchoring's own scroll event comes after
/// it. Measured now instead, the first verse under the bar would be
/// wherever Chromium's place left it. But a scroll with no frame between
/// it and the resize has its events after the resize's too (a browser
/// fires a frame's resize events before its scroll events), so then the
/// position seen is older than the reader's, and restoring the place there
/// would take the reader back to it (to the top of the chapter, after a
/// jump down it). Its `scrollend` says so ([`SCROLLED_AFTER_RESIZE`]; the
/// anchoring's scroll has none), and the position is found from the
/// anchoring instead ([`scroll_before_anchoring`]): the newest scroll
/// always wins. With no layout painted yet, a place no longer on the page,
/// or no position found, it's the place found now. The close is
/// inside [`keep_reading_place`] too: it syncs the picker itself, so
/// outside it the new shape would reflow the page before the place was
/// kept.
fn on_shape_change() {
    let Some(picker) = by_id("picker") else {
        return;
    };
    let focus_was_inside = contains(&picker, active().as_deref());
    let before_resize = SCROLL_BEFORE_RESIZE.take();
    // Each pane's place; only the window anchors, so a pane's own column
    // (two panes open) is where WebKitGTK leaves the window: its place is
    // the painted layout's at the scroll position it has now.
    let places = pane::in_view()
        .filter_map(|pane| {
            let scroller = pane.scroller();
            let anchors = scroller.anchors_on_resize();
            if anchors && SCROLLED_AFTER_RESIZE.replace(false) {
                scroll_before_anchoring(pane).and_then(|y| painted_place_at(pane, y))
            } else {
                scroller
                    .y()
                    .map(|now| text::scroll_read_at(anchors, before_resize, now))
                    .and_then(|y| painted_place_at(pane, y))
            }
        })
        .collect();
    keep_places(
        || {
            if CURRENT.get() == Some(Surface::Picker) {
                close(false);
            }
            sync_picker();
            pane::sync_shape();
        },
        places,
    );
    if focus_was_inside
        && picker.hidden()
        && let Some(ref_btn) = by_id("ref-btn")
    {
        let _ = ref_btn.focus();
    }
}

// ---- Opening and closing.

/// The surface that's open, if any.
pub fn current() -> Option<Surface> {
    CURRENT.get()
}

fn set_shown(surface: Surface, open: bool) {
    if surface == Surface::Picker {
        PICKER_POPOVER_OPEN.set(open);
        sync_picker();
        return;
    }
    if let Some(el) = element(surface) {
        el.set_hidden(!open);
    }
    if let Some(toggle) = toggle_of(surface) {
        let _ = toggle.set_attribute("aria-expanded", &open.to_string());
    }
}

/// Closes whatever is open. Focus goes back to the button that opened it,
/// unless it has already moved on to something else (a dialog the surface
/// opened, say), or `restore_focus` is false.
pub fn close(restore_focus: bool) {
    let Some(closing) = CURRENT.get() else {
        return;
    };
    let target = RETURN_FOCUS.take();
    let active = active();
    let body = bridge::document().and_then(|d| d.body());
    let focus_was_inside = match &active {
        None => true,
        Some(active) => {
            body.as_ref()
                .is_some_and(|body| dom::same(Some(active), body))
                || element(closing).is_some_and(|el| el.contains(Some(active)))
        }
    };
    set_shown(closing, false);
    CURRENT.set(None);
    if restore_focus
        && focus_was_inside
        && let Some(target) = target.filter(shown)
    {
        dom::focus(&target);
    }
    // The update banner comes back if About closes on an install.
    crate::updates::surface_closed(closing);
    crate::library::surface_closed();
    crate::pane::surface_closed(closing);
}

/// Moves focus into `surface`, by its first-focus rule.
fn focus_into(surface: Surface) {
    let Some(el) = element(surface) else {
        return;
    };
    let first = surface
        .first_focus()
        .iter()
        .find_map(|selector| el.query_selector(selector).ok().flatten())
        .and_then(|first| first.dyn_into::<HtmlElement>().ok());
    match first {
        // A menu's items are in the fixed bar: nothing to scroll to.
        Some(first) if surface.menu() => dom::focus(&first),
        Some(first) => {
            let _ = first.focus();
        }
        None => {}
    }
}

/// Opens `surface`, closing what was open. `opener` is the control focus
/// returns to on closing: the surface's own button unless given (About,
/// opened from the ☰ menu, returns to ☰).
pub fn open(surface: Surface, opener: Option<HtmlElement>) {
    // The Library's button and Recent places' are hidden in reading mode.
    if matches!(surface, Surface::Library | Surface::Recent) && is_reader_mode() {
        return;
    }
    if element(surface).is_none() {
        return;
    }
    // About is a modal: one still getting ready to open (Export notes)
    // won't now (D2-01). Whatever is open goes, as below.
    if surface == Surface::About {
        crate::page::modal_opening(false);
    }
    if CURRENT.get().is_some() {
        close(false);
    }
    CURRENT.set(Some(surface));
    RETURN_FOCUS.set(opener.or_else(|| toggle_of(surface)));
    // What's in them is drawn as they open, before focus moves in.
    aa::draw(surface);
    nav::draw(surface);
    set_shown(surface, true);
    crate::library::surface_opened(surface);
    // One popover or panel at a time: search closes.
    crate::search::surface_opened();
    focus_into(surface);
}

pub fn toggle_surface(surface: Surface, opener: Option<HtmlElement>) {
    if CURRENT.get() == Some(surface) {
        close(true);
    } else {
        open(surface, opener);
    }
}

// ---- The menus (☰ and Recent places): ↑ and ↓ (and Home and End) move
// between a menu's items, Enter or Space chooses one, and Escape or Tab
// closes it. Choosing an item closes it too.

fn menu_items(surface: Surface) -> Vec<HtmlElement> {
    element(surface)
        .and_then(|menu| menu.query_selector_all(text::MENU_ITEMS).ok())
        .map(|found| dom::elements(&found))
        .unwrap_or_default()
}

fn on_menu_key(event: &KeyboardEvent) {
    let Some(surface) = CURRENT.get().filter(|s| s.menu()) else {
        return;
    };
    let items = menu_items(surface);
    let active = active();
    let index = items
        .iter()
        .position(|item| dom::same(active.as_ref(), item));
    match text::menu_key(&event.key(), index, items.len()) {
        MenuKey::Move(to) => {
            event.prevent_default();
            event.stop_propagation();
            dom::focus(&items[to]);
        }
        MenuKey::Nowhere => {
            event.prevent_default();
            event.stop_propagation();
        }
        MenuKey::Close => {
            event.prevent_default();
            close(true);
        }
        // Not a chapter turn while in the menu.
        MenuKey::Keep => event.stop_propagation(),
        MenuKey::Pass => {}
    }
}

/// ↓ or ↑ on a menu's button (☰, ▾) opens the menu at its first or last
/// item.
fn on_menu_toggle_key(surface: Surface, event: &KeyboardEvent) {
    let key = event.key();
    if key != "ArrowDown" && key != "ArrowUp" {
        return;
    }
    event.prevent_default();
    if CURRENT.get() != Some(surface) {
        open(surface, None);
    }
    let items = menu_items(surface);
    let item = if key == "ArrowDown" {
        items.first()
    } else {
        items.last()
    };
    if let Some(item) = item {
        dom::focus(item);
    }
}

// ---- Listening.

/// Escape backs out one step at a time: first the search panel, then
/// whichever popover or panel is open, then a margin note open in place,
/// then a verse selection, then reading mode. The keyboard dispatcher
/// (`keyboard`) runs first (it's registered before this) and marks an
/// Escape that closed search, folded a margin note or cleared a verse
/// selection as handled. About's Escape never comes here: About has the
/// keyboard while it's open (`about`).
fn on_escape(event: &KeyboardEvent) {
    if event.key() != "Escape" || event.default_prevented() {
        return;
    }
    if CURRENT.get().is_some() {
        event.prevent_default();
        close(true);
    } else if is_reader_mode() {
        aa::set_reader_mode(false);
    }
}

/// A click outside the open popover (and its button) closes it. The
/// Library stays open while the reader reads, and About is modal.
fn on_document_click(event: &web_sys::Event) {
    let Some(surface) = CURRENT.get().filter(|s| s.popover()) else {
        return;
    };
    let target = event.target().and_then(|t| t.dyn_into::<Node>().ok());
    let inside = |el: Option<HtmlElement>| el.is_some_and(|el| contains(&el, target.as_ref()));
    // The button it was opened from counts as its own (a pane's bar's copy
    // of the top bar's, `pane`), which toggles it itself.
    let opener = RETURN_FOCUS.with_borrow(Clone::clone);
    if inside(element(surface)) || inside(toggle_of(surface)) || inside(opener) {
        return;
    }
    close(true);
}

fn on_click_of(id: &str, handler: impl Fn(&web_sys::MouseEvent) + 'static) {
    if let Some(el) = by_id(id) {
        dom::on_click(&el, move |event| handler(&event));
    }
}

fn on_key_of(id: &str, handler: impl Fn(&KeyboardEvent) + 'static) {
    if let Some(el) = by_id(id) {
        dom::on(&el, "keydown", move |event| {
            if let Some(event) = event.dyn_ref::<KeyboardEvent>() {
                handler(event);
            }
        });
    }
}

/// `window.gospelGetterSurfaces`, for the frontend tests and the GUI
/// checks: `current()`, the open surface's name or `null`, answered within
/// the call.
fn export_surfaces() {
    let Some(window) = web_sys::window() else {
        return;
    };
    let global = js_sys::Object::new();
    let current = Closure::<dyn Fn() -> JsValue>::new(|| {
        CURRENT
            .get()
            .map_or(JsValue::NULL, |s| JsValue::from_str(s.name()))
    });
    let _ = js_sys::Reflect::set(&global, &JsValue::from_str("current"), current.as_ref());
    let _ = js_sys::Reflect::set(&window, &JsValue::from_str("gospelGetterSurfaces"), &global);
    current.forget();
}

/// Notes the painted layout after a scroll or a resize, and once now (a
/// reflow of either pane's chapter is `pane`'s to watch). Each scroll's position is noted at once ([`SCROLL_SEEN`]),
/// a resize notes it as its event comes ([`SCROLL_BEFORE_RESIZE`]), and a
/// scroll that ends after that, that it did ([`SCROLLED_AFTER_RESIZE`]).
fn watch_painted_place() {
    let scroller = PaneId::First.scroller();
    if let Some(window) = web_sys::window() {
        SCROLL_SEEN.set(scroller.y().unwrap_or(0.0));
        let scrolled = Closure::<dyn Fn()>::new(|| {
            if let Some(y) = PaneId::First.scroller().y() {
                SCROLL_SEEN.set(y);
            }
            note_painted_place();
        });
        let passive = AddEventListenerOptions::new();
        passive.set_passive(true);
        let target = scroller.target();
        if let Some(target) = &target {
            let _ = target.add_event_listener_with_callback_and_add_event_listener_options(
                "scroll",
                scrolled.as_ref().unchecked_ref(),
                &passive,
            );
        }
        scrolled.forget();
        let ended = Closure::<dyn Fn()>::new(|| {
            if SCROLL_BEFORE_RESIZE.get().is_some() {
                SCROLLED_AFTER_RESIZE.set(true);
            }
        });
        if let Some(target) = &target {
            let _ = target.add_event_listener_with_callback_and_add_event_listener_options(
                "scrollend",
                ended.as_ref().unchecked_ref(),
                &passive,
            );
        }
        ended.forget();
        let resized = Closure::<dyn Fn()>::new(|| {
            SCROLL_BEFORE_RESIZE.set(Some(SCROLL_SEEN.get()));
            SCROLLED_AFTER_RESIZE.set(false);
            note_painted_place();
        });
        let _ = window.add_event_listener_with_callback("resize", resized.as_ref().unchecked_ref());
        resized.forget();
    }
    note_painted_place();
}

/// Takes the picker's shape, listens to the header's buttons, the menu's
/// keys, the window's width and Escape, and puts
/// `window.gospelGetterSurfaces` where the tests read it. Called first of
/// all the pieces (after the page's own listeners, `page`), as the head
/// script ran before them.
pub fn mount() {
    let Some(document) = bridge::document() else {
        return;
    };
    let wide =
        web_sys::window().and_then(|w| w.match_media(preferences::WIDE_QUERY).ok().flatten());
    if let Some(wide) = &wide {
        if js_sys::Reflect::has(wide, &JsValue::from_str("addEventListener")).unwrap_or(false) {
            dom::on(wide, "change", |_| on_shape_change());
        } else {
            let listener = Closure::<dyn Fn()>::new(on_shape_change);
            let _ = wide.add_listener_with_opt_callback(Some(listener.as_ref().unchecked_ref()));
            listener.forget();
        }
    }
    WIDE.set(wide);
    // Only two panes change shape at this width (side by side, or tabs);
    // one pane is the page as ever, whatever the width. A resize across
    // both lines at once (1280px to 800px, say) is one change: `wide`'s
    // listener, the older, runs first and lays the panes out for the new
    // width too (`pane::sync_shape`), so this one finds nothing left to do.
    // Run again, it would find each pane's place in a painted layout from
    // before the first, which is no longer the page.
    let two_across =
        web_sys::window().and_then(|w| w.match_media(crate::pane_text::BARS_QUERY).ok().flatten());
    if let Some(two_across) = &two_across {
        let crossed = || {
            if pane::reshape_due() {
                on_shape_change();
            }
        };
        if js_sys::Reflect::has(two_across, &JsValue::from_str("addEventListener")).unwrap_or(false)
        {
            dom::on(two_across, "change", move |_| crossed());
        } else {
            let listener = Closure::<dyn Fn()>::new(crossed);
            let _ =
                two_across.add_listener_with_opt_callback(Some(listener.as_ref().unchecked_ref()));
            listener.forget();
        }
    }
    TWO_ACROSS.set(two_across);
    watch_painted_place();

    sync_picker();
    on_click_of("ref-btn", |_| open_picker(true));
    on_click_of("sidebar-toggle", |_| set_sidebar(!sidebar_shown()));
    for surface in [
        Surface::Translation,
        Surface::Aa,
        Surface::Library,
        Surface::Menu,
        Surface::Recent,
    ] {
        if let Some(id) = surface.toggle_id() {
            on_click_of(id, move |_| toggle_surface(surface, None));
        }
    }
    on_click_of("library-close", |_| close(true));
    on_click_of("about-btn", |_| {
        open(Surface::About, by_id("menu-toggle"));
    });
    dom::on(&document, "click", |event| on_document_click(&event));

    on_key_of("app-menu", on_menu_key);
    on_key_of("recent-places-menu", on_menu_key);
    on_key_of("menu-toggle", |event| {
        on_menu_toggle_key(Surface::Menu, event)
    });
    on_key_of("recent-places-toggle", |event| {
        on_menu_toggle_key(Surface::Recent, event);
    });
    // Runs after the item's own action (that listener is on the item
    // itself), so an item that opened something else has already closed
    // the menu.
    on_click_of("app-menu", |event| {
        let item = event
            .target()
            .and_then(|t| t.dyn_into::<Element>().ok())
            .and_then(|t| t.closest(r#"[role="menuitem"]"#).ok().flatten());
        if item.is_some() && CURRENT.get() == Some(Surface::Menu) {
            close(true);
        }
    });

    dom::on(&document, "keydown", |event| {
        if let Some(event) = event.dyn_ref::<KeyboardEvent>() {
            on_escape(event);
        }
    });

    export_surfaces();
}
