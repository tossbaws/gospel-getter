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
//! - The divider (ui-leptos/src/divider.rs), dragged with the pointer right
//!   and left, stays under it, up to its limits: 25rem of text, and 20rem
//!   of notes, or where it starts if they have less. The text's left edge
//!   and the notes' right edge never move, nor does the verse at the top of
//!   the page, and no notes overlap. It's saved as it's let go, and a
//!   double-click puts it back and forgets it. With the sidebar open, and in
//!   reading mode, whose text is laid out its own way.
//!
//! The notes are deleted after, and the settings, the divider and the
//! window put back, whether or not the check passed.

use anyhow::{Result, ensure};
use serde_json::{Value, json};
use thirtyfour::prelude::*;

use super::beside::Left;
use super::{Run, VISIBLE_JS};

/// The screenshots check 81 takes (check 4 lists them).
pub(super) const MARGIN_OPEN_SHOTS: [&str; 2] = [
    "81-margin-note-open-chi-rho.png",
    "81-margin-divider-chi-rho.png",
];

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

/// The least the divider leaves the text and the notes, in rem
/// (`--column-min` and `divider_text::NOTES_MIN_REM`).
const TEXT_MIN_REM: f64 = 25.0;
const NOTES_MIN_REM: f64 = 20.0;

/// The text, the notes and the divider between them as laid out, in px, the
/// first verse under the bar, and whether any notes overlap.
const DIVIDER_JS: &str = "const html = document.documentElement;
    const main = document.querySelector('#reading-pane .chapter-main');
    const aside = main.querySelector('.margin-notes'), divider = main.querySelector('.text-divider');
    const boxes = aside ? [...aside.querySelectorAll('.margin-note')].map((n) => n.getBoundingClientRect()) : [];
    const bar = document.getElementById('top-bar').getBoundingClientRect().bottom;
    const verse = [...main.querySelectorAll('.chapter-text > .verse')].find((v) => v.getBoundingClientRect().bottom > bar);
    const text = main.getBoundingClientRect(), notes = aside && aside.getBoundingClientRect();
    const handle = divider && divider.getBoundingClientRect();
    return { shown: window.gospelGetterMargin.shown(), rem: parseFloat(getComputedStyle(html).fontSize),
             left: text.left, text: text.width, notes: notes && notes.width, right: notes && notes.right,
             divider: handle && handle.left + handle.width / 2, middle: Math.round((bar + window.innerHeight) / 2),
             verse: verse && verse.dataset.verse, top: verse && verse.getBoundingClientRect().top,
             overlap: boxes.some((b, i) => i > 0 && b.top < boxes[i - 1].bottom - 0.5),
             saved: localStorage.getItem('gospel-getter-divider'), set: html.hasAttribute('data-divider'),
             dragging: html.classList.contains('is-dividing'), selected: String(window.getSelection()),
             innerWidth: window.innerWidth };";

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

    /// Lets go of the divider and folds a note left open (it would take the
    /// first Escape below), then puts everything else back as check 69 does:
    /// choosing the Width again forgets the divider's split.
    async fn margin_open_clean_up(&mut self, left: &Left) -> Result<()> {
        self.ui
            .step("let go of the pointer", async {
                self.ui.driver().action_chain().release().perform().await?;
                Ok(())
            })
            .await?;
        self.ui
            .js(
                "const open = document.querySelector('.margin-note.is-open .margin-note-more');
                 if (open) open.click(); return null;",
                Vec::new(),
            )
            .await?;
        self.beside_clean_up(left).await?;
        self.ui
            .wait(
                "no divider's split left behind",
                "const saved = localStorage.getItem('gospel-getter-divider');
                 return [saved === null && !document.documentElement.hasAttribute('data-divider'), saved];",
            )
            .await?;
        Ok(())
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

        let beside = self.divider_dragged(true).await?;
        self.reading_mode_on().await?;
        self.two_frames().await?;
        let reading = self.ui.js(DIVIDER_JS, Vec::new()).await?;
        let reading = if reading["shown"] == "margin" {
            self.divider_dragged(false).await?
        } else {
            "has no room for the margin in this window".to_owned()
        };
        Ok(format!(
            "in a {} px window, \"more\" opened John 3:5's note in place ({:.0}px folded, {:.0}px open, \
             its top and the next note's the same), over the note below it, nothing selected and no card; \
             \"less\" and Escape folded it; John 3:36's note, {:.0}px open, could be scrolled to its end; \
             the divider, dragged: {beside}; in reading mode it {reading}",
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

    /// Drags the divider right and left, by a little and past its limits
    /// (module docs), then lets go and double-clicks it. With `shot`, takes
    /// its screenshot, dragged left.
    async fn divider_dragged(&mut self, shot: bool) -> Result<String> {
        // Mid-chapter, so there's room to scroll either way.
        self.ui
            .js(
                "document.querySelector('#reading-pane .chapter-main .verse[data-verse=\"16\"]').scrollIntoView();
                 return null;",
                Vec::new(),
            )
            .await?;
        self.two_frames().await?;
        let rest = self.ui.js(DIVIDER_JS, Vec::new()).await?;
        ensure!(
            rest["shown"] == "margin" && !rest["divider"].is_null() && rest["set"] == false,
            "no divider, or one already moved: {rest}"
        );
        let (rem, text, notes) = (num(&rest["rem"]), num(&rest["text"]), num(&rest["notes"]));
        let least = TEXT_MIN_REM * rem;
        let most = text + (notes - NOTES_MIN_REM * rem).max(0.0);
        // WebDriver points at whole pixels; the divider keeps the distance
        // it was taken hold of at.
        let (from, y) = (num(&rest["divider"]).round(), num(&rest["middle"]) as i64);
        self.ui
            .step("take hold of the divider", async {
                self.ui
                    .driver()
                    .action_chain()
                    .move_to(from as i64, y)
                    .click_and_hold()
                    .perform()
                    .await?;
                Ok(())
            })
            .await?;
        for (what, by) in [
            ("right a little", 12.0),
            ("right past its limit", most - text + 60.0),
            ("left a little", -90.0),
            ("left past its limit", least - text - 60.0),
            ("back left of where it began", -150.0),
        ] {
            let x = (from + by).round();
            self.ui
                .step(&format!("drag the divider {what}"), async {
                    self.ui
                        .driver()
                        .action_chain()
                        .move_to(x as i64, y)
                        .perform()
                        .await?;
                    Ok(())
                })
                .await?;
            self.two_frames().await?;
            let seen = self.ui.js(DIVIDER_JS, Vec::new()).await?;
            let wanted = (text + x - from).clamp(least, most);
            ensure!(
                near(num(&seen["text"]), wanted),
                "dragged {what}, the text should be {wanted:.1}px wide: {seen}, from {rest}"
            );
            ensure!(
                near(num(&seen["divider"]) - num(&rest["divider"]), wanted - text),
                "dragged {what}, the divider isn't where the pointer has it: {seen}, from {rest}"
            );
            for edge in ["left", "right"] {
                ensure!(
                    near(num(&seen[edge]), num(&rest[edge])),
                    "dragged {what}, the {edge} edge moved: {seen}, from {rest}"
                );
            }
            ensure!(
                seen["verse"] == rest["verse"] && near(num(&seen["top"]), num(&rest["top"])),
                "dragged {what}, the verse at the top moved: {seen}, from {rest}"
            );
            ensure!(
                seen["overlap"] == false && seen["selected"] == "" && seen["dragging"] == true,
                "dragged {what}, notes overlap, text is selected or the drag ended: {seen}"
            );
        }
        if shot {
            self.shot(
                "screenshot: the divider dragged left, Chi Rho",
                MARGIN_OPEN_SHOTS[1],
            )
            .await;
        }
        self.ui
            .step("let go of the divider", async {
                self.ui.driver().action_chain().release().perform().await?;
                Ok(())
            })
            .await?;
        let released = self
            .ui
            .wait(
                "the divider let go, and saved",
                &format!(
                    "const seen = (() => {{ {DIVIDER_JS} }})();
                     return [!seen.dragging && seen.saved !== null, seen];"
                ),
            )
            .await?;
        let saved: f64 = released["saved"].as_str().unwrap_or_default().parse()?;
        ensure!(
            near(saved * rem, num(&released["text"])),
            "what's saved isn't what's shown: {released}"
        );
        let at = num(&released["divider"]).round() as i64;
        self.ui
            .step("double-click the divider", async {
                self.ui
                    .driver()
                    .action_chain()
                    .move_to(at, y)
                    .double_click()
                    .perform()
                    .await?;
                Ok(())
            })
            .await?;
        self.ui
            .wait(
                "the divider to be forgotten",
                &format!(
                    "const seen = (() => {{ {DIVIDER_JS} }})();
                     return [!seen.set && seen.saved === null, seen];"
                ),
            )
            .await?;
        self.two_frames().await?;
        let reset = self.ui.js(DIVIDER_JS, Vec::new()).await?;
        for name in ["left", "text", "notes", "right", "top"] {
            ensure!(
                near(num(&reset[name]), num(&rest[name])),
                "double-clicked, {name} isn't what it was: {reset}, from {rest}"
            );
        }
        Ok(format!(
            "gave the text {least:.0}px to {most:.0}px ({text:.0}px to start with, beside {notes:.0}px of notes), \
             both outer edges and verse {} where they were, and a double-click put it back",
            rest["verse"].as_str().unwrap_or("?")
        ))
    }
}

/// Within a pixel, the most a place kept by scrolling can be off.
fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1.0
}
