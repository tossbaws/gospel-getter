//! The divider between the text and the notes beside it: dragged, or moved
//! with the keys while it has focus, it trades width between the two
//! (`divider_text` has the arithmetic). `margin` has it drawn wherever it
//! draws the notes' column, and nowhere else: never in Compare, nor with two
//! panes open, where the chosen Width applies.
//!
//! What it gives the text is `<html>`'s `data-divider` and `--divider-text`,
//! which the stylesheet sizes the text from, on chapters without notes too,
//! so the text never jumps between chapters. It's saved on this computer
//! (`preferences::DIVIDER_KEY`) as a drag ends, and shown again by the
//! pre-paint script before the first frame. In a window too small for it
//! the stylesheet shows less and what's saved stays. Choosing a Width
//! forgets it ([`reset`]).
//!
//! A drag moves the text at most once a frame, and the notes in that same
//! frame (`margin::place_now`): placed a frame later, as after any other
//! reflow, their right edge would trail the pointer. Its listeners are on
//! the page, not on the divider, which goes when a chapter is drawn again.

use std::cell::{Cell, RefCell};

use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;
use web_sys::{
    CssStyleDeclaration, Element, Event, HtmlElement, KeyboardEvent, MouseEvent, PointerEvent,
};

use crate::bridge;
use crate::card;
use crate::divider_text::{self as text, Pair, Space};
use crate::dom::{self, closest};
use crate::keyboard_text::{self, Press, Route};
use crate::margin;
use crate::margin_text::GAP_REM;
use crate::pane::{self, PaneId};
use crate::preferences::{self, DIVIDER_KEY};
use crate::prefs;
use crate::surfaces::{self, Place};

const DIVIDER: &str = ".text-divider";
/// The text's width on `<html>`, and that there is one: for the stylesheet.
/// The pre-paint script sets both by these names.
const WIDTH_VAR: &str = "--divider-text";
const SHOWN: &str = "data-divider";
/// On `<html>` in a drag: the cursor everywhere, and no text selected.
const DRAGGING: &str = "is-dividing";

/// A drag under way.
struct Drag {
    pane: PaneId,
    divider: HtmlElement,
    pointer: i32,
    /// Where the pointer took hold, where it is now, and the text's width
    /// as it took hold, in px.
    from_x: f64,
    x: f64,
    from: f64,
    /// What was shown as it began, for Escape.
    before: Option<String>,
    /// The reader's place as it began, and where the last step left the
    /// page scrolled: each step puts the same place back, so its rounding
    /// to whole pixels can't add up, unless the reader has scrolled since.
    place: Option<Place>,
    scroll: Option<f64>,
    /// The pointer has moved: until then it's a press, which changes and
    /// saves nothing.
    moved: bool,
    frame_pending: bool,
}

thread_local! {
    static DRAG: RefCell<Option<Drag>> = const { RefCell::new(None) };
    /// A drag just ended: the click its release makes isn't one.
    static RELEASED: Cell<bool> = const { Cell::new(false) };
}

fn root() -> Option<HtmlElement> {
    bridge::document()?
        .document_element()?
        .dyn_into::<HtmlElement>()
        .ok()
}

// ---- What's shown and saved.

/// The width the divider gives the text, as it's saved, if it gives one.
fn shown() -> Option<String> {
    let html = root()?;
    if !html.has_attribute(SHOWN) {
        return None;
    }
    let width = html.style().get_property_value(WIDTH_VAR).ok()?;
    Some(width.trim().trim_end_matches("rem").to_string())
}

fn show(width: Option<&str>) {
    let Some(html) = root() else {
        return;
    };
    if let Some(width) = width {
        let _ = html.style().set_property(WIDTH_VAR, &format!("{width}rem"));
        let _ = html.set_attribute(SHOWN, "");
    } else {
        let _ = html.remove_attribute(SHOWN);
        let _ = html.style().remove_property(WIDTH_VAR);
    }
}

/// Runs `change` with the reader's place kept (`place`, or as it's found),
/// and the notes, and a selection's card, moved with the text.
fn in_place(change: impl FnOnce(), place: Option<Place>) {
    surfaces::keep_reading_place(change, place);
    margin::place_now();
    card::layout_changed();
}

/// Saves what's shown; quietly not, if local storage can't be written.
fn save() {
    if let (Some(storage), Some(width)) = (dom::storage(), shown()) {
        let _ = storage.set_item(DIVIDER_KEY, &width);
    }
}

/// Back to the chosen Width's own split, the saved one forgotten.
pub fn reset() {
    if let Some(storage) = dom::storage() {
        let _ = storage.remove_item(DIVIDER_KEY);
    }
    if shown().is_some() {
        in_place(|| show(None), None);
    }
}

// ---- Where things are.

fn px(style: &CssStyleDeclaration, name: &str) -> Option<f64> {
    let value = style.get_property_value(name).ok()?;
    value.trim().trim_end_matches("px").parse().ok()
}

/// Where the room for the text and the notes starts (past the sidebar,
/// which pads the body), and that room.
fn space() -> Option<(f64, Space)> {
    let window = web_sys::window()?;
    let html = root()?;
    let style = window.get_computed_style(&html).ok()??;
    let rem = px(&style, "font-size").unwrap_or(16.0);
    let column = style.get_property_value("--reader-column").ok()?;
    let column: f64 = column.trim().strip_suffix("rem")?.parse().ok()?;
    let start = bridge::document()?
        .body()
        .and_then(|body| window.get_computed_style(&body).ok()?)
        .and_then(|style| px(&style, "padding-left"))
        .unwrap_or(0.0);
    let space = Space {
        width: f64::from(html.client_width()) - start,
        column: column * rem,
        rem,
        reading_mode: prefs::on(&preferences::READER_MODE),
    };
    Some((start, space))
}

fn pair() -> Option<Pair> {
    text::pair(space()?.1)
}

/// How wide the notes beside `column` are, in px, while the divider sets the
/// text's width: what it leaves before the edge they always end at. None
/// while it doesn't (`margin_text::width` says then).
pub fn notes_width(column: &HtmlElement) -> Option<f64> {
    if shown().is_none() || pane::split() {
        return None;
    }
    let (start, space) = space()?;
    let right = start + text::pair(space)?.right();
    Some(right - GAP_REM * space.rem - column.get_bounding_client_rect().right())
}

// ---- On the page.

/// Draws the divider in `pane`'s `column`, or takes it away: it's there
/// while the notes' column is (`beside`), just before it, so Tab comes to
/// it after the chapter and before the notes. One that's there stays, with
/// its focus and its drag.
pub fn sync(pane: PaneId, column: Option<&HtmlElement>, beside: bool) {
    let found = pane.query(DIVIDER);
    let pair = if beside && !pane::split() {
        pair()
    } else {
        None
    };
    if let (Some(column), Some(pair)) = (column, pair) {
        let divider = found.or_else(|| {
            let aside = column.query_selector(".margin-notes").ok()??;
            let _ = aside.insert_adjacent_html("beforebegin", &text::html());
            pane.query(DIVIDER)
        });
        if let Some(divider) = divider {
            for (name, value) in pair.values(column.get_bounding_client_rect().width()) {
                let _ = divider.set_attribute(name, &value);
            }
        }
    } else if let Some(divider) = found {
        divider.remove();
    }
    end_if_gone();
}

/// The text beside `divider`: its pane, and its width now, in px.
fn text_beside(divider: &Element) -> Option<(PaneId, f64)> {
    let column = closest(divider, ".chapter-main")?;
    let pane = pane::of(divider).unwrap_or(PaneId::First);
    Some((pane, column.get_bounding_client_rect().width()))
}

/// The divider `event` is on, if it's on one.
fn divider_at(event: &Event) -> Option<HtmlElement> {
    let target = event.target()?.dyn_into::<Element>().ok()?;
    closest(&target, DIVIDER)?.dyn_into::<HtmlElement>().ok()
}

// ---- Dragging.

fn start(event: &PointerEvent) {
    RELEASED.set(false);
    if event.button() != 0 || !event.is_primary() || DRAG.with_borrow(Option::is_some) {
        return;
    }
    let Some(divider) = divider_at(event) else {
        return;
    };
    let Some((pane, from)) = text_beside(&divider) else {
        return;
    };
    // So the drag goes on past the divider, and past the window's edge.
    let _ = divider.set_pointer_capture(event.pointer_id());
    if let Some(html) = root() {
        let _ = html.class_list().add_1(DRAGGING);
    }
    let x = f64::from(event.client_x());
    DRAG.set(Some(Drag {
        pane,
        divider,
        pointer: event.pointer_id(),
        from_x: x,
        x,
        from,
        before: shown(),
        place: surfaces::reading_place(pane),
        scroll: pane.scroller().y(),
        moved: false,
        frame_pending: false,
    }));
}

/// The pointer moved: the divider follows in the next frame (one asked for
/// at most).
fn follow(event: &PointerEvent) {
    if event.buttons() == 0 {
        // Let go where the page couldn't hear it.
        return end(event.pointer_id());
    }
    let x = f64::from(event.client_x());
    let ask = DRAG.with_borrow_mut(|drag| {
        drag.as_mut()
            .filter(|drag| drag.pointer == event.pointer_id())
            .is_some_and(|drag| {
                drag.moved |= x != drag.from_x;
                drag.x = x;
                drag.moved && !std::mem::replace(&mut drag.frame_pending, true)
            })
    });
    if !ask {
        return;
    }
    let stepped = Closure::once_into_js(|| {
        DRAG.with_borrow_mut(|drag| {
            if let Some(drag) = drag {
                drag.frame_pending = false;
            }
        });
        step();
    });
    if let Some(window) = web_sys::window() {
        let _ = window.request_animation_frame(stepped.unchecked_ref());
    }
}

/// Moves the divider to where the pointer is.
fn step() {
    end_if_gone();
    let Some(pair) = pair() else {
        return;
    };
    let wanted = DRAG.with_borrow_mut(|drag| {
        let drag = drag.as_mut().filter(|drag| drag.moved)?;
        if drag.pane.scroller().y() != drag.scroll {
            drag.place = surfaces::reading_place(drag.pane);
        }
        let width = pair.saved(pair.dragged(drag.from, drag.x - drag.from_x));
        Some((width, drag.place.clone()))
    });
    let Some((width, place)) = wanted else {
        return;
    };
    if shown().as_ref() != Some(&width) {
        in_place(|| show(Some(&width)), place);
    }
    DRAG.with_borrow_mut(|drag| {
        if let Some(drag) = drag {
            drag.scroll = drag.pane.scroller().y();
        }
    });
}

/// Lets go of the drag under way, if there's one: the page is as it was
/// before it, but for where the divider is.
fn let_go() -> Option<Drag> {
    let drag = DRAG.take()?;
    if let Some(html) = root() {
        let _ = html.class_list().remove_1(DRAGGING);
    }
    let _ = drag.divider.release_pointer_capture(drag.pointer);
    RELEASED.set(drag.moved);
    Some(drag)
}

/// Ends the drag `pointer` has under way, if it has one, where the pointer
/// left it, and saves it.
fn end(pointer: i32) {
    if DRAG.with_borrow(|drag| drag.as_ref().is_some_and(|drag| drag.pointer == pointer)) {
        step();
        if let_go().is_some_and(|drag| drag.moved) {
            save();
        }
    }
}

/// [`end`], whichever pointer has it.
fn end_any() {
    if let Some(pointer) = DRAG.with_borrow(|drag| drag.as_ref().map(|drag| drag.pointer)) {
        end(pointer);
    }
}

/// A drag whose divider left the page (another chapter drawn, the notes
/// hidden) ends where it got to.
fn end_if_gone() {
    let gone = DRAG.with_borrow(|drag| {
        drag.as_ref()
            .is_some_and(|drag| !drag.divider.is_connected())
    });
    if gone && let_go().is_some_and(|drag| drag.moved) {
        save();
    }
}

/// Escape in a drag: back where it began, which is what's still saved.
fn cancel() -> bool {
    let Some(drag) = let_go() else {
        return false;
    };
    if drag.moved {
        in_place(|| show(drag.before.as_deref()), drag.place);
    }
    true
}

// ---- The keyboard.

/// A key on the focused divider, or Escape in a drag. Heard on `window`
/// before the page's dispatcher (`keyboard`), to which Left and Right turn
/// the chapter; Alt with them is still Back and Forward.
fn on_key(event: &KeyboardEvent) {
    let key = event.key();
    if key == "Escape" && cancel() {
        event.prevent_default();
        event.stop_immediate_propagation();
        return;
    }
    let Some(divider) = divider_at(event) else {
        return;
    };
    let press = Press {
        key: &key,
        ctrl: event.ctrl_key(),
        meta: event.meta_key(),
        alt: event.alt_key(),
        shift: event.shift_key(),
        alt_graph: event.get_modifier_state("AltGraph"),
    };
    if matches!(keyboard_text::route(&press), Some(Route::History(_))) {
        return;
    }
    let Some(key) = text::key(&key) else {
        return;
    };
    event.prevent_default();
    event.stop_immediate_propagation();
    let (Some(pair), Some((_, text))) = (pair(), text_beside(&divider)) else {
        return;
    };
    match pair.moved(text, key) {
        Some(width) => {
            in_place(|| show(Some(&pair.saved(width))), None);
            save();
        }
        None => reset(),
    }
}

/// Listens for the pointer and the keys.
pub fn mount() {
    let (Some(window), Some(document)) = (web_sys::window(), bridge::document()) else {
        return;
    };
    let on_pointer = |name: &str, handler: fn(&PointerEvent)| {
        dom::on(&document, name, move |event| {
            if let Some(event) = event.dyn_ref::<PointerEvent>() {
                handler(event);
            }
        });
    };
    on_pointer("pointerdown", start);
    on_pointer("pointermove", follow);
    for over in ["pointerup", "pointercancel", "lostpointercapture"] {
        on_pointer(over, |event| end(event.pointer_id()));
    }
    dom::on(&window, "blur", |_| end_any());
    // A press on the divider starts no text selection, and takes focus from
    // nothing.
    dom::on(&document, "mousedown", |event| {
        if divider_at(&event).is_some() {
            event.prevent_default();
        }
    });
    dom::on(&document, "dblclick", |event| {
        if divider_at(&event).is_some() {
            reset();
        }
    });
    // A drag can be let go over a verse or a note, past the divider's
    // limits: that click is neither's.
    let clicked = Closure::<dyn Fn(MouseEvent)>::new(|event: MouseEvent| {
        if RELEASED.take() && event.detail() > 0 {
            event.prevent_default();
            event.stop_immediate_propagation();
        }
    });
    let _ = window.add_event_listener_with_callback_and_bool(
        "click",
        clicked.as_ref().unchecked_ref(),
        true,
    );
    clicked.forget();
    dom::on_window_keydown(|event| on_key(&event));
}
