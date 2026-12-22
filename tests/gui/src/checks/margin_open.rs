//! Check 81: a long margin note opened in place (ui-leptos/src/margin.rs),
//! with Aa's "Notes beside the text: Always", on John 3 in the KJV with
//! three notes added through the page's own IPC: a long one, a short one on
//! the next verse, which sits just below it, and a longer one on the
//! chapter's last verse. In a 1440x900 window, or what the screen holds:
//!
//! - "more", clicked with the pointer, shows the whole note over the one
//!   below it (what's under the pointer there is the open note), becomes
//!   "less", selects nothing and opens no card; neither note's top moves.
//! - "less" folds it: everything is where it was. Opened again, Escape
//!   folds it.
//! - The last verse's note, open, can be read to its end: the page scrolls
//!   as far as its foot, where its "less" is.
//! - The Fill width gives the text all the room past the widest margin,
//!   and never less than Normal does: with the sidebar open, and in reading
//!   mode, which has no sidebar and so has room to give.
//!
//! The notes are deleted after, and the settings and the window put back,
//! whether or not the check passed.

use anyhow::{Result, ensure};
use serde_json::{Value, json};
use thirtyfour::prelude::*;

use super::beside::Left;
use super::{Run, VISIBLE_JS};

/// The screenshots check 81 takes (check 4 lists them).
pub(super) const MARGIN_OPEN_SHOTS: [&str; 2] = [
    "81-margin-note-open-chi-rho.png",
    "81-margin-fill-chi-rho.png",
];

/// The widest the margin is drawn, in rem (`margin_text::MAX_WIDTH_REM`).
const MAX_WIDTH_REM: f64 = 28.0;

/// John 3's notes (first verse, last verse, words): the long one, the one
/// it covers, and the chapter's last.
const JOHN_NOTES: [(u32, u32, &str); 3] = [
    (
        5,
        5,
        "A long note.\nLine two.\nLine three.\nLine four.\nLine five.\nLine six.\nLine seven.\nLine eight.\nLine nine.\nLine ten.\nLine eleven.\nLine twelve.\nLine thirteen.\nLine fourteen.\nLine fifteen.\nLine sixteen.\nLine seventeen.\nLine eighteen.",
    ),
    (6, 6, "The note below it."),
    (
        36,
        36,
        "The last note.\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n13\n14\n15\n16\n17\n18\n19\n20\n21\n22\n23\n24\n25\n26\n27\n28\n29\n30\n31\n32\n33\n34\n35\n36\n37\n38\n39\nThe last line.",
    ),
];

/// Note `arguments[0]` as laid out (tops from the column's, so a scroll
/// changes none), the note below it (`arguments[1]`, or null), and what a
/// click on a note might have opened.
const NOTE_JS: &str = "const main = document.querySelector('#reading-pane .chapter-main');
    const byId = (id) => id === null ? null : main.querySelector(`.margin-notes .margin-note[data-note-id=\"${id}\"]`);
    const note = byId(arguments[0]), below = byId(arguments[1]);
    if (!note) return { missing: true };
    const body = note.querySelector('.margin-note-body'), more = note.querySelector('.margin-note-more');
    const top = main.getBoundingClientRect().top;
    const box = note.getBoundingClientRect(), under = below && below.getBoundingClientRect();
    const hit = under && document.elementFromPoint(under.left + 10, (under.top + under.bottom) / 2);
    const card = document.getElementById('selection-card');
    return { open: note.classList.contains('is-open'), folded: note.classList.contains('is-folded'),
             more: more.hidden ? null : more.textContent, expanded: more.getAttribute('aria-expanded'),
             top: box.top - top, height: box.height, left: box.left, bottomInView: box.bottom,
             shown: body.clientHeight, full: body.scrollHeight,
             below: under && { top: under.top - top, height: under.height, covered: !!hit && note.contains(hit) },
             openNotes: document.querySelectorAll('.margin-note.is-open').length,
             selected: document.querySelectorAll('.verse-selected').length,
             card: !!card && visible(card), innerHeight: window.innerHeight, innerWidth: window.innerWidth };";

/// Normal's text in rem (the stylesheet's `--reader-column`), the room the
/// margin takes beside it at its narrowest and its widest (with its gap and
/// edge), and the window from which reading mode has Fill, in px.
const NORMAL_REM: f64 = 45.75;
const LEAST_RESERVE_REM: f64 = 16.625;
const MOST_RESERVE_REM: f64 = 30.625;
const READING_FILL_PX: f64 = 1040.0;

/// The text's and the margin's widths and the row's they share, in rem.
const WIDTHS_JS: &str =
    "const rem = parseFloat(getComputedStyle(document.documentElement).fontSize);
    const main = document.querySelector('#reading-pane .chapter-main');
    const aside = main.querySelector('.margin-notes');
    return { shown: window.gospelGetterMargin.shown(), text: main.getBoundingClientRect().width / rem,
             row: main.parentElement.getBoundingClientRect().width / rem, innerWidth: window.innerWidth,
             margin: aside ? aside.getBoundingClientRect().width / rem : null };";

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}

fn same(a: &Value, b: &Value) -> bool {
    (num(a) - num(b)).abs() <= 0.5
}

impl Run<'_> {
    /// Check 81.
    pub(super) async fn margin_open(&mut self) -> Result<String> {
        let mut left = Left::default();
        let result = self.margin_open_checked(&mut left).await;
        let cleaned = self.margin_open_clean_up(&left).await;
        match (result, cleaned) {
            (Ok(said), Ok(())) => Ok(said),
            (Ok(_), Err(e)) => Err(e.context("putting things back after check 81")),
            (Err(e), _) => Err(e),
        }
    }

    /// Folds a note left open (it would take the first Escape below), then
    /// puts everything else back as check 69 does.
    async fn margin_open_clean_up(&mut self, left: &Left) -> Result<()> {
        self.ui
            .js(
                "const open = document.querySelector('.margin-note.is-open .margin-note-more');
                 if (open) open.click(); return null;",
                Vec::new(),
            )
            .await?;
        self.beside_clean_up(left).await
    }

    async fn margin_open_checked(&mut self, left: &mut Left) -> Result<String> {
        self.beside_set_up(left, &JOHN_NOTES).await?;
        let [long, below, last] = left.notes[..] else {
            anyhow::bail!("three notes: {:?}", left.notes);
        };
        self.open_aa().await?;
        self.aa_choose("layout-choices", "layout", "verses").await?;
        self.aa_choose("theme-choices", "theme", "chi-rho").await?;
        self.aa_choose("width-choices", "width", "normal").await?;
        self.ui
            .click(
                "Aa: notes beside the text always",
                "#notes-beside-choices [data-value=\"always\"]",
            )
            .await?;
        self.close_with_escape("Aa", "aa-popover").await?;
        self.margin_open_placed().await?;

        let folded = self.margin_note_at(long, Some(below), "start").await?;
        ensure!(
            folded["folded"] == true && folded["more"] == "more" && folded["expanded"] == "false",
            "the long note isn't folded with \"more\": {folded}"
        );
        ensure!(
            num(&folded["full"]) > num(&folded["shown"]) + 1.0,
            "the long note isn't cut short: {folded}"
        );
        let open = self.margin_click_more(long, Some(below), true).await?;
        ensure!(
            open["below"]["covered"] == true,
            "the open note isn't over the note below it: {open}"
        );
        ensure!(
            num(&open["top"]) + num(&open["height"])
                >= num(&open["below"]["top"]) + num(&open["below"]["height"]),
            "the open note doesn't reach past the note below it: {open}"
        );
        for (what, before, after) in [
            ("the open note", &folded["top"], &open["top"]),
            (
                "the note below it",
                &folded["below"]["top"],
                &open["below"]["top"],
            ),
        ] {
            ensure!(
                same(before, after),
                "{what} moved from {before} to {after} as the note opened"
            );
        }
        self.shot(
            "screenshot: a margin note open in place, Chi Rho",
            MARGIN_OPEN_SHOTS[0],
        )
        .await;
        let again = self.margin_click_more(long, Some(below), false).await?;
        for name in ["top", "height", "shown"] {
            ensure!(
                same(&folded[name], &again[name]),
                "folded again, the note's {name} isn't what it was: {folded} then {again}"
            );
        }
        ensure!(
            same(&folded["below"]["top"], &again["below"]["top"])
                && again["below"]["covered"] == false,
            "folded again, the note below isn't as it was: {folded} then {again}"
        );

        self.margin_click_more(long, Some(below), true).await?;
        self.ui
            .press("press Escape (fold the open note)", Key::Escape)
            .await?;
        self.margin_note_is(long, Some(below), false, "Escape to fold the note")
            .await?;

        // The chapter's last note: the page scrolls to its foot.
        self.margin_note_at(last, None, "center").await?;
        self.margin_click_more(last, None, true).await?;
        self.ui
            .js(
                "window.scrollTo(0, document.documentElement.scrollHeight); return null;",
                Vec::new(),
            )
            .await?;
        self.ui.settled("the page to settle at its foot").await?;
        let foot = self.margin_note_now(last, None).await?;
        ensure!(
            num(&foot["bottomInView"]) <= num(&foot["innerHeight"]) + 0.5,
            "the page doesn't scroll to the end of the last note: {foot}"
        );
        self.margin_click_more(last, None, false).await?;

        let widths = self.margin_fill().await?;
        Ok(format!(
            "in a {} px window, \"more\" opened John 3:5's note in place ({:.0}px folded, {:.0}px open, \
             its top and the next note's the same), over the note below it, nothing selected and no card; \
             \"less\" and Escape folded it; John 3:36's note, {:.0}px open, could be scrolled to its end; \
             {widths}",
            open["innerWidth"],
            num(&folded["height"]),
            num(&open["height"]),
            num(&foot["height"]),
        ))
    }

    /// Waits until the margin has every note placed, and the page settled.
    async fn margin_open_placed(&self) -> Result<()> {
        self.two_frames().await?;
        self.ui
            .wait_with(
                "the margin to be drawn and placed",
                "const notes = [...document.querySelectorAll('#reading-pane .margin-notes .margin-note')];
                 const shown = window.gospelGetterMargin.shown();
                 return [shown === 'margin' && notes.length === arguments[0] && notes.every((n) => n.style.top !== ''),
                     { shown, notes: notes.length, innerWidth: window.innerWidth }];",
                vec![json!(JOHN_NOTES.len())],
            )
            .await?;
        self.two_frames().await
    }

    /// Note `id` as laid out now ([`NOTE_JS`]), with the one `below` it.
    async fn margin_note_now(&self, id: i64, below: Option<i64>) -> Result<Value> {
        self.ui
            .js(
                &format!("{VISIBLE_JS} {NOTE_JS}"),
                vec![json!(id), json!(below)],
            )
            .await
    }

    /// Scrolls note `id` to the `block` of the window (below the bar), and
    /// measures it there.
    async fn margin_note_at(&self, id: i64, below: Option<i64>, block: &str) -> Result<Value> {
        self.ui
            .js(
                "const note = document.querySelector(`.margin-notes .margin-note[data-note-id=\"${arguments[0]}\"]`);
                 note.scrollIntoView({ block: arguments[1] });
                 if (arguments[1] === 'start') window.scrollBy(0, -120);
                 return null;",
                vec![json!(id), json!(block)],
            )
            .await?;
        self.ui.settled("the page to settle on the note").await?;
        self.margin_note_now(id, below).await
    }

    /// Clicks note `id`'s "more" (to `open` it) or "less" with the pointer,
    /// and waits for it to follow.
    async fn margin_click_more(&self, id: i64, below: Option<i64>, open: bool) -> Result<Value> {
        let word = if open { "more" } else { "less" };
        self.ui
            .click(
                &format!("click the note's \"{word}\""),
                &format!(".margin-notes .margin-note[data-note-id=\"{id}\"] .margin-note-more"),
            )
            .await?;
        self.margin_note_is(id, below, open, &format!("\"{word}\" to take"))
            .await
    }

    /// Waits for note `id` to be open in place, whole, or folded; then, two
    /// frames on, it's still so, with nothing selected and no card.
    async fn margin_note_is(
        &self,
        id: i64,
        below: Option<i64>,
        open: bool,
        what: &str,
    ) -> Result<Value> {
        self.ui
            .wait_with(
                what,
                &format!(
                    "{VISIBLE_JS} const seen = (() => {{ {NOTE_JS} }})();
                     return [seen.open === arguments[2] && seen.folded === !arguments[2], seen];"
                ),
                vec![json!(id), json!(below), json!(open)],
            )
            .await?;
        self.two_frames().await?;
        let seen = self.margin_note_now(id, below).await?;
        let whole = num(&seen["shown"]) >= num(&seen["full"]) - 1.0
            && num(&seen["height"]) >= num(&seen["full"]);
        ensure!(
            seen["open"] == open
                && seen["folded"] == !open
                && whole == open
                && seen["openNotes"] == u32::from(open)
                && seen["more"] == if open { "less" } else { "more" }
                && seen["expanded"] == if open { "true" } else { "false" },
            "the note isn't {}: {seen}",
            if open { "open, whole" } else { "folded" }
        );
        ensure!(
            seen["selected"] == 0 && seen["card"] == false,
            "verses were selected, or the card opened: {seen}"
        );
        Ok(seen)
    }

    /// Fill against Normal, with the sidebar and in reading mode: what each
    /// gives the text and the margin. Leaves the page in reading mode, for
    /// the clean-up to leave.
    async fn margin_fill(&mut self) -> Result<String> {
        let normal = self.ui.js(WIDTHS_JS, Vec::new()).await?;
        self.open_aa().await?;
        self.aa_choose("width-choices", "width", "fill").await?;
        self.close_with_escape("Aa", "aa-popover").await?;
        self.margin_open_placed().await?;
        let fill = self.ui.js(WIDTHS_JS, Vec::new()).await?;
        let row = num(&fill["row"]);
        let least = NORMAL_REM.min(row - LEAST_RESERVE_REM);
        fill_is(&fill, least.max(row - MOST_RESERVE_REM))?;
        ensure!(
            num(&fill["text"]) >= num(&normal["text"]) - 0.05,
            "Fill gives the text less than Normal does: {normal} then {fill}"
        );
        self.shot(
            "screenshot: notes beside the text, Fill, Chi Rho",
            MARGIN_OPEN_SHOTS[1],
        )
        .await;
        let mut said = format!(
            "Normal's text {:.1}rem beside {:.1}rem of margin, Fill's {:.1}rem beside {:.1}rem",
            num(&normal["text"]),
            num(&normal["margin"]),
            num(&fill["text"]),
            num(&fill["margin"])
        );
        self.reading_mode_on().await?;
        self.two_frames().await?;
        let reading = self.ui.js(WIDTHS_JS, Vec::new()).await?;
        if num(&reading["innerWidth"]) >= READING_FILL_PX {
            self.margin_open_placed().await?;
            let reading = self.ui.js(WIDTHS_JS, Vec::new()).await?;
            fill_is(
                &reading,
                NORMAL_REM.max(num(&reading["row"]) - MOST_RESERVE_REM),
            )?;
            said.push_str(&format!(
                "; in reading mode Fill's {:.1}rem beside {:.1}rem",
                num(&reading["text"]),
                num(&reading["margin"])
            ));
        } else {
            said.push_str("; a window too narrow for Fill in reading mode");
        }
        Ok(said)
    }
}

/// Fill's text is `expected` rem wide, and past Normal's only beside the
/// margin at its widest.
fn fill_is(seen: &Value, expected: f64) -> Result<()> {
    let (text, margin) = (num(&seen["text"]), num(&seen["margin"]));
    ensure!(
        (text - expected).abs() <= 0.05,
        "Fill's text should be {expected:.2}rem wide: {seen}"
    );
    ensure!(
        text <= NORMAL_REM + 0.05 || (margin - MAX_WIDTH_REM).abs() <= 0.05,
        "Fill widens the text before the margin is at its widest: {seen}"
    );
    Ok(())
}
