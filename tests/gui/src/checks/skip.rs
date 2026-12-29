//! Check 83: Skip to passage (`#skip-to-passage`), by real key presses, on
//! Psalm 119 scrolled partway, with the sidebar open:
//!
//! - From the start of the page, the first Tab shows the link, on top at the
//!   window's top left.
//! - Enter moves focus to the first verse in view, below the bar, with a
//!   focus ring; the page is scrolled exactly where it was, with nothing
//!   selected, and the address and the page's history as they were.
//! - The next Tab goes on from that verse: to something after it.
//!
//! Then the same in the second of two panes, the first staying where it
//! was. The Windows runner's screen is too narrow for the sidebar: there the
//! check runs without it, and says so.
//!
//! Whatever happens, the second pane is closed after, and the window's width
//! and the first pane's chapter put back.

use anyhow::{Result, bail, ensure};
use serde_json::{Value, json};
use thirtyfour::prelude::*;

use super::Run;
use super::split::{PSALM, PSALMS};

/// Scrolls the pane `arguments[0]` so verse `arguments[1]` is the first in
/// view: 6px below the bar, closer than the gap to the verse before it, but
/// with room for its ring.
const SCROLL_JS: &str = "const col = document.querySelector(`.pane[data-pane=\"${arguments[0]}\"]`);
    const root = document.getElementById(arguments[0] === 'second' ? 'reading-pane-2' : 'reading-pane');
    const bar = (col ? col.querySelector('.pane-bar') : document.getElementById('top-bar')).getBoundingClientRect().bottom;
    const verse = root.querySelector(`.chapter-main .verse[data-verse=\"${arguments[1]}\"]`);
    (col || window).scrollBy(0, verse.getBoundingClientRect().top - bar - 6);
    return null;";

/// Puts focus at the start of the page, as it is when the app opens. A
/// `blur()` alone leaves the next Tab to go on from what had focus.
const FROM_THE_START_JS: &str = "document.body.setAttribute('tabindex', '-1');
    document.body.focus({ preventScroll: true });
    document.body.removeAttribute('tabindex');
    return null;";

/// What has focus: its verse and pane, its top below the bar and its ring;
/// and what mustn't change.
const LANDED_JS: &str = "const at = document.activeElement;
    const root = at.closest('#reading-pane, #reading-pane-2');
    const col = at.closest('.pane');
    const bar = (col ? col.querySelector('.pane-bar') : document.getElementById('top-bar')).getBoundingClientRect().bottom;
    const ring = getComputedStyle(at);
    const seen = { focus: at.id || at.className || at.tagName, verse: at.dataset.verse || null, root: root && root.id,
        top: Math.round((at.getBoundingClientRect().top - bar) * 10) / 10,
        ring: `${ring.outlineStyle} ${ring.outlineWidth}`, tabindex: at.getAttribute('tabindex'),
        selected: document.querySelectorAll('.verse-selected').length, card: !!document.getElementById('selection-card'),
        address: String(location.href), steps: history.length };";

impl Run<'_> {
    /// Check 83.
    pub(super) async fn skip_to_passage(&mut self) -> Result<String> {
        self.plain_reading().await?;
        let width = self.split_window_width().await?;
        let was = self
            .ui
            .js(
                "const inner = document.getElementById('reading-pane-inner');
                 const h = document.querySelector('.chapter-main .chapter-heading');
                 return { book: Number(inner.dataset.currentBook), chapter: Number(inner.dataset.currentChapter),
                          heading: h.textContent.trim() };",
                Vec::new(),
            )
            .await?;
        let checked = self.skip_to_passage_steps().await;
        let put_back = self.split_clean_up(width, &was).await;
        let said = checked?;
        put_back?;
        Ok(said)
    }

    async fn skip_to_passage_steps(&self) -> Result<String> {
        let ui = &self.ui;
        let mut said = Vec::new();
        match self.ensure_wide().await? {
            Ok(()) => {
                ui.wait(
                    "the sidebar to show",
                    "return [document.documentElement.dataset.picker === 'sidebar', null];",
                )
                .await?;
                said.push("the sidebar open".to_owned());
            }
            Err(why) if self.config.xvfb.is_none() => {
                said.push(format!("without the sidebar on Windows: {why}"));
            }
            Err(why) => bail!("{why}"),
        }
        if self.heading().await? != "Psalms 119" {
            self.read_in_picker(PSALMS, PSALM, "Psalms 119").await?;
        }
        said.push(self.skip_from("first", 40).await?);

        ui.js(
            "window.gospelGetterPanes.openBeside({ bookId: arguments[0], chapter: arguments[1], translation: 'web' });
             return null;",
            vec![json!(PSALMS), json!(PSALM)],
        )
        .await?;
        ui.wait(
            "the second pane to show Psalms 119, active",
            "const h = document.querySelector('#reading-pane-2 .chapter-heading');
             return [!!h && h.textContent === 'Psalms 119' && window.gospelGetterPanes.active() === 'second', null];",
        )
        .await?;
        said.push(self.skip_from("second", 100).await?);
        Ok(said.join("; "))
    }

    /// The check's steps in `pane`, the active one, with `verse` the first
    /// in view.
    async fn skip_from(&self, pane: &str, verse: u32) -> Result<String> {
        let ui = &self.ui;
        ui.settled("the page to settle").await?;
        ui.js(SCROLL_JS, vec![json!(pane), json!(verse)]).await?;
        ui.js(FROM_THE_START_JS, Vec::new()).await?;
        let before = self.panes().await?;
        ensure!(
            before[pane]["verse"] == json!(verse.to_string())
                && before[pane]["y"].as_f64().is_some_and(|y| y > 500.0),
            "verse {verse} isn't the first in view, partway down, in the {pane} pane: {before}"
        );
        let outside = ui
            .js(
                "return { address: String(location.href), steps: history.length };",
                Vec::new(),
            )
            .await?;

        ui.press("press Tab (from the start of the page)", Key::Tab)
            .await?;
        let link = ui
            .wait(
                "Skip to passage to have focus, shown on top at the top left",
                "const link = document.getElementById('skip-to-passage');
                 const r = link.getBoundingClientRect();
                 const on_top = document.elementFromPoint((r.left + r.right) / 2, (r.top + r.bottom) / 2) === link;
                 const seen = { focus: document.activeElement.id || document.activeElement.tagName, on_top,
                     text: link.textContent, left: r.left, top: r.top, width: Math.round(r.width) };
                 return [document.activeElement === link && on_top && r.left >= 0 && r.left < 40
                     && r.top >= 0 && r.top < 20, seen];",
            )
            .await?;

        ui.press("press Enter (Skip to passage)", Key::Enter)
            .await?;
        let landed = ui
            .wait(
                "focus to leave the link",
                &format!("{LANDED_JS} return [at.id !== 'skip-to-passage', seen];"),
            )
            .await?;
        let root = if pane == "second" {
            "reading-pane-2"
        } else {
            "reading-pane"
        };
        ensure!(
            landed["verse"] == json!(verse.to_string())
                && landed["root"] == json!(root)
                && landed["top"].as_f64().is_some_and(|top| top >= 0.0)
                && landed["ring"] == "solid 2px"
                && landed["tabindex"] == "-1",
            "focus isn't on verse {verse} of the {pane} pane, below the bar, with its ring: {landed}"
        );
        ensure!(
            landed["selected"] == json!(0) && landed["card"] == json!(false),
            "the verse is selected: {landed}"
        );
        ensure!(
            landed["address"] == outside["address"] && landed["steps"] == outside["steps"],
            "the address or the page's history changed: {outside}, then {landed}"
        );
        ui.settled("the page to stay still").await?;
        let after = self.panes().await?;
        for name in ["first", "second"] {
            ensure!(
                Self::still(&before[name], &after[name]),
                "the {name} pane scrolled: {before}, then {after}"
            );
        }
        ensure!(
            before["windowY"] == after["windowY"] && before["active"] == after["active"],
            "the page scrolled, or another pane is active: {before}, then {after}"
        );

        ui.press("press Tab (on from the verse)", Key::Tab).await?;
        let next = ui
            .wait_with(
                "focus to go on to something after the verse",
                "const verse = document.querySelector(`#${arguments[0]} .chapter-main .verse[data-verse=\"${arguments[1]}\"]`);
                 const at = document.activeElement;
                 return [at !== verse && !!(verse.compareDocumentPosition(at) & Node.DOCUMENT_POSITION_FOLLOWING),
                     at.id || at.className || at.tagName];",
                vec![json!(root), json!(verse)],
            )
            .await?;
        Ok(format!(
            "{pane} pane: Tab: {link}; Enter: verse {verse}, {} px below the bar, still scrolled {}; Tab: on to {next}",
            landed["top"], after[pane]["y"]
        ))
    }

    /// The pane is scrolled exactly where it was (or isn't there, before
    /// and after).
    fn still(before: &Value, after: &Value) -> bool {
        before["y"] == after["y"] && before["verse"] == after["verse"]
    }
}
