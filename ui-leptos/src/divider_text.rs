//! The divider's arithmetic, free of the DOM (`divider` puts it on the
//! page): where the text and the notes beside it sit with no divider set,
//! how far the divider can go between them, and where a pointer, a key or a
//! saved width puts it. It trades width between the two: the text's left
//! edge and the notes' right edge never move, so nothing re-centers.
//!
//! The stylesheet works out the same widths from the same lengths (its
//! `[data-divider]` rules), so that a saved split is there from the first
//! frame: move both together; frontend_markup.rs fails if the lengths
//! differ, and GUI check 81 if the widths do.

use crate::margin_text::{self, GAP_REM, MAX_WIDTH_REM};
use crate::preferences::DIVIDER_MIN_REM;

/// The narrowest the divider makes the notes, in rem: still comfortable to
/// read, where the margin's own least (`margin_text::MIN_WIDTH_REM`) is only
/// better than no margin.
pub const NOTES_MIN_REM: f64 = 20.0;
/// The page's padding on each side of the reading row, in rem.
const PAGE_REM: f64 = 1.5;
/// How far a press of Left or Right moves the divider, in rem.
pub const STEP_REM: f64 = 1.5;

/// What the divider is called, and its tooltip.
const NAME: &str = "Text width";
const TOOLTIP: &str = "Drag to resize. Double-click to reset.";

/// The divider: a separator the keyboard reaches, its whole box the handle,
/// with the grip drawn in it.
pub fn html() -> String {
    format!(
        r#"<div class="text-divider" role="separator" tabindex="0" aria-orientation="vertical" aria-label="{NAME}" title="{TOOLTIP}"><span class="text-divider-grip"></span></div>"#
    )
}

/// The room the page has for the text and the notes, in px.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Space {
    /// The window's width, less its scroll bar and the sidebar.
    pub width: f64,
    /// The text's width at the chosen Width (`--reader-column`).
    pub column: f64,
    /// The page's rem.
    pub rem: f64,
    /// Reading mode centers the text; outside it, the text and the widest
    /// notes are centered together.
    pub reading_mode: bool,
}

/// The text and the notes beside it as they are with no divider set, in px.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pair {
    /// The text's left edge, from where the [`Space`] starts.
    pub left: f64,
    pub text: f64,
    pub notes: f64,
    rem: f64,
}

/// The pair in `space`, or none where there's no room for the notes (markers
/// take their place, and the divider has nothing to do).
pub fn pair(space: Space) -> Option<Pair> {
    let Space { width, rem, .. } = space;
    let row = width - 2.0 * PAGE_REM * rem;
    let (left, text) = if space.reading_mode {
        let text = space.column.min(row);
        ((width - text) / 2.0, text)
    } else {
        let beside = |notes: f64| (notes + GAP_REM + margin_text::EDGE_REM) * rem;
        let row = row.min(space.column + beside(MAX_WIDTH_REM));
        let text = space
            .column
            .min(row - beside(margin_text::MIN_WIDTH_REM))
            .max(DIVIDER_MIN_REM * rem);
        ((width - row) / 2.0, text)
    };
    let notes = margin_text::width(width - left - text, rem)?;
    Some(Pair {
        left,
        text,
        notes,
        rem,
    })
}

impl Pair {
    /// The notes' right edge, which stays where it is.
    pub fn right(&self) -> f64 {
        self.left + self.text + GAP_REM * self.rem + self.notes
    }

    /// The least and the most the text can be given: never under
    /// [`DIVIDER_MIN_REM`], nor the notes under [`NOTES_MIN_REM`]; where the
    /// window already gives them less than that, the text gets no more than
    /// it has.
    pub fn limits(&self) -> (f64, f64) {
        let most = self.text + (self.notes - NOTES_MIN_REM * self.rem).max(0.0);
        ((DIVIDER_MIN_REM * self.rem).min(self.text), most)
    }

    /// `text` within the [`limits`](Self::limits).
    pub fn clamp(&self, text: f64) -> f64 {
        let (least, most) = self.limits();
        text.max(least).min(most)
    }

    /// The text's width with the pointer `by` px right of where it took hold
    /// of the divider, which gave the text `from`.
    pub fn dragged(&self, from: f64, by: f64) -> f64 {
        self.clamp(from + by)
    }

    /// The text's width once `key` has moved it from `text`; none to reset
    /// it.
    pub fn moved(&self, text: f64, key: Key) -> Option<f64> {
        let (least, most) = self.limits();
        match key {
            Key::Steps(steps) => Some(self.clamp(text + steps * STEP_REM * self.rem)),
            Key::Least => Some(least),
            Key::Most => Some(most),
            Key::Reset => None,
        }
    }

    /// `text` as the share of the pair a screen reader is told, in percent:
    /// a width in rem says nothing to a reader.
    fn percent(&self, text: f64) -> f64 {
        (100.0 * text / (self.text + self.notes)).round()
    }

    /// `aria-valuenow`, `-valuemin`, `-valuemax` and `-valuetext` with the
    /// text `text` wide.
    pub fn values(&self, text: f64) -> [(&'static str, String); 4] {
        let (least, most) = self.limits();
        let now = self.percent(text);
        [
            ("aria-valuenow", now.to_string()),
            ("aria-valuemin", self.percent(least).to_string()),
            ("aria-valuemax", self.percent(most).to_string()),
            (
                "aria-valuetext",
                format!("Text {now}%, notes {}%", 100.0 - now),
            ),
        ]
    }

    /// `text` as it's saved ([`divider_width`](crate::preferences::divider_width)).
    pub fn saved(&self, text: f64) -> String {
        format!("{:.4}", text / self.rem)
    }
}

/// What a key does to the divider.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Key {
    /// This many steps to the right (left, if negative).
    Steps(f64),
    /// As far left as it goes.
    Least,
    /// As far right.
    Most,
    /// Back to the chosen Width's own split.
    Reset,
}

/// What `key` does on the focused divider, if anything.
pub fn key(key: &str) -> Option<Key> {
    match key {
        "ArrowLeft" => Some(Key::Steps(-1.0)),
        "ArrowRight" => Some(Key::Steps(1.0)),
        "Home" => Some(Key::Least),
        "End" => Some(Key::Most),
        "Enter" => Some(Key::Reset),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preferences::{DIVIDER_MAX_REM, divider_width};

    const NORMAL: f64 = 732.0;
    const WIDE: f64 = 880.0;

    fn space(width: f64, column: f64, reading_mode: bool) -> Space {
        Space {
            width,
            column,
            rem: 16.0,
            reading_mode,
        }
    }

    fn at(width: f64, column: f64, reading_mode: bool) -> Pair {
        pair(space(width, column, reading_mode)).expect("room for the notes")
    }

    /// What `text` leaves the notes, up to the edge they end at.
    fn notes_beside(pair: &Pair, text: f64) -> f64 {
        pair.right() - (pair.left + text + 24.0)
    }

    #[test]
    fn the_pair_and_its_limits_on_the_screens_it_was_drawn_for() {
        // The sidebar takes 288px of the 1440px window.
        for (what, pair, left, text, notes, limits) in [
            (
                "1920",
                at(1920.0, NORMAL, false),
                349.0,
                732.0,
                448.0,
                (400.0, 860.0),
            ),
            (
                "1920 Wide",
                at(1920.0, WIDE, false),
                275.0,
                880.0,
                448.0,
                (400.0, 1008.0),
            ),
            (
                "1440",
                at(1152.0, NORMAL, false),
                24.0,
                732.0,
                354.0,
                (400.0, 766.0),
            ),
            (
                "1920 reading",
                at(1920.0, NORMAL, true),
                594.0,
                732.0,
                448.0,
                (400.0, 860.0),
            ),
        ] {
            assert_eq!(
                (pair.left, pair.text, pair.notes),
                (left, text, notes),
                "{what}"
            );
            assert_eq!(pair.right(), left + text + 24.0 + notes, "{what}");
            assert_eq!(pair.limits(), limits, "{what}");
            assert_eq!(notes_beside(&pair, limits.1), 320.0, "{what}");
            assert_eq!(notes_beside(&pair, 400.0), notes + text - 400.0, "{what}");
        }
    }

    #[test]
    fn a_window_that_leaves_the_notes_little_stops_the_divider_where_it_starts() {
        // 1280px in reading mode: 232px of notes beside Normal's text.
        let tight = at(1280.0, NORMAL, true);
        assert_eq!(tight.notes, 232.0);
        assert_eq!(tight.limits(), (400.0, 732.0));
        // "Always" narrows the text for the notes' least, down to 25rem.
        let narrow = at(700.0, NORMAL, false);
        assert_eq!((narrow.text, narrow.limits().1), (400.0, 400.0));
        assert_eq!(narrow.clamp(900.0), 400.0);
        // No room for the notes, no divider.
        assert_eq!(pair(space(1200.0, NORMAL, true)), None);
        assert_eq!(pair(space(640.0, NORMAL, false)), None);
        assert_eq!(pair(space(0.0, NORMAL, false)), None);
    }

    #[test]
    fn the_divider_follows_the_pointer_to_its_limits() {
        let pair = at(1920.0, NORMAL, false);
        assert_eq!(pair.dragged(732.0, 37.25), 769.25);
        assert_eq!(pair.dragged(732.0, -100.0), 632.0);
        assert_eq!(pair.dragged(732.0, 5000.0), 860.0);
        assert_eq!(pair.dragged(732.0, -5000.0), 400.0);
    }

    #[test]
    fn keys_step_it_take_it_to_its_ends_and_reset_it() {
        let pair = at(1920.0, NORMAL, false);
        let press = |text, name| pair.moved(text, key(name).expect(name));
        assert_eq!(press(732.0, "ArrowRight"), Some(756.0));
        assert_eq!(press(732.0, "ArrowLeft"), Some(708.0));
        assert_eq!(press(850.0, "ArrowRight"), Some(860.0));
        assert_eq!(press(732.0, "Home"), Some(400.0));
        assert_eq!(press(732.0, "End"), Some(860.0));
        assert_eq!(press(800.0, "Enter"), None);
        for other in ["ArrowUp", "ArrowDown", " ", "Tab", "Escape", "j"] {
            assert_eq!(key(other), None, "{other}");
        }
    }

    #[test]
    fn a_screen_reader_is_told_the_text_s_share() {
        let pair = at(1920.0, NORMAL, false);
        assert_eq!(
            pair.values(732.0).map(|(_, value)| value),
            ["62", "34", "73", "Text 62%, notes 38%"]
        );
    }

    #[test]
    fn only_a_width_the_divider_could_have_saved_is_read_back() {
        let wide = at(1920.0, WIDE, false);
        for text in [400.0, 732.0, 769.25, 1008.0, 1000.0 / 3.0 + 100.0] {
            let saved = wide.saved(text);
            let read = divider_width(&saved).unwrap_or_else(|| panic!("{saved}"));
            assert!((read * 16.0 - text).abs() < 0.01, "{text}: {saved}");
        }
        assert_eq!(wide.limits().1, DIVIDER_MAX_REM * 16.0);
        assert_eq!(divider_width("25"), Some(25.0));
        for bad in [
            "", "24.9", "63.1", "NaN", "inf", "-30", "+30", "1e1", "300", "30.", ".5", "30.12345",
            " 30", "30rem", "0x20",
        ] {
            assert_eq!(divider_width(bad), None, "{bad:?}");
        }
    }
}
