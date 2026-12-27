//! Check 82: Check a quotation, from the palette: ">check a quotation" and
//! Enter opens the dialog with focus in it. Romans 5:8 as the backend has it,
//! typed, is exactly the passage; with words added after it, it differs, and
//! where is said and marked. The button then opens the passage, its verse
//! selected. Everything's typed on the keyboard, but for the buttons.
//!
//! The dialog is closed and the chapter that was being read opened again
//! after, whether or not the check passed.

use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use thirtyfour::prelude::*;

use super::{DESCRIBE_JS, Run, VISIBLE_JS};

/// The screenshot check 82 takes (check 4 lists it).
pub(super) const QUOTATION_SHOTS: [&str; 1] = ["82-quotation-differs-chi-rho.png"];

/// The passage checked: its book's number, chapter, verse and reference.
const BOOK_ID: u32 = 45;
const CHAPTER: u32 = 5;
const VERSE: u32 = 8;
const REFERENCE: &str = "Romans 5:8";

/// The dialog as the reader sees it.
const DIALOG_JS: &str = "const text = (id) => { const el = document.getElementById(id); return el ? el.textContent : null; };
    const overlay = document.getElementById('quotation-overlay');
    const button = document.getElementById('quotation-open');
    const mark = (id) => { const el = document.querySelector(`#${id} mark`); return el ? el.textContent : null; };
    return { open: !!overlay && visible(overlay), focus: describe(document.activeElement),
             verdict: text('quotation-verdict'), what: text('quotation-what'),
             yours: mark('quotation-yours'), theirs: mark('quotation-theirs'),
             passage: text('quotation-passage'), refused: text('quotation-input-error') + text('quotation-reference-error'),
             failed: text('quotation-failure'), button: button && !button.hidden ? button.textContent : null };";

impl Run<'_> {
    /// Check 82 (see the module's docs).
    pub(super) async fn check_quotation(&mut self) -> Result<String> {
        self.plain_reading().await?;
        let here = self.heading().await?;
        let result = self.quotation_checked().await;
        let cleaned = self.quotation_clean_up(&here).await;
        match (result, cleaned) {
            (Ok(said), Ok(())) => Ok(said),
            (Ok(_), Err(e)) => Err(e.context("putting things back after check 82")),
            (Err(e), _) => Err(e),
        }
    }

    /// Waits until `ready` (a JavaScript expression over `seen`, the dialog
    /// as [`DIALOG_JS`] describes it).
    async fn quotation_is(&self, what: &str, ready: &str) -> Result<Value> {
        self.ui
            .wait(
                what,
                &format!(
                    "{VISIBLE_JS} {DESCRIBE_JS} const seen = (() => {{ {DIALOG_JS} }})();
                     return [!!({ready}), seen];"
                ),
            )
            .await
    }

    async fn quotation_checked(&mut self) -> Result<String> {
        let code = self
            .ui
            .js(
                "return document.getElementById('translation-select').value;",
                Vec::new(),
            )
            .await?;
        let name = code.as_str().context("a translation")?.to_uppercase();
        let reading = self
            .ipc(
                "Romans 5's text (get_reading, through the page's IPC)",
                "get_reading",
                json!({ "bookId": BOOK_ID, "chapter": CHAPTER, "translationCode": code }),
            )
            .await?;
        let verse = reading["currentVerses"]
            .as_array()
            .and_then(|verses| verses.iter().find(|v| v["number"] == VERSE))
            .and_then(|verse| verse["text"].as_str())
            .context("Romans 5:8 in get_reading's answer")?
            .to_owned();

        self.open_search_by_key().await?;
        self.type_in_box(">check a quotation").await?;
        self.ui
            .wait(
                "Check a quotation… to be the active command",
                "const input = document.getElementById('search-input');
                 const active = document.getElementById(input.getAttribute('aria-activedescendant'));
                 return [!!active && active.dataset.command === 'check-quotation', active && active.textContent];",
            )
            .await?;
        self.ui
            .press("press Enter (open the dialog)", Key::Enter)
            .await?;
        self.quotation_is(
            "the dialog to open, focus in its quotation",
            "seen.open && seen.focus === '#quotation-input' && seen.button === null",
        )
        .await?;
        self.ui.settled("the dialog to settle").await?;

        self.ui.press("type the verse", verse.as_str()).await?;
        self.ui
            .type_into("type its reference", "#quotation-reference", REFERENCE)
            .await?;
        self.ui.click("click Check", "#quotation-check").await?;
        let exact = self
            .quotation_is(
                "an exact match",
                "seen.verdict !== null || seen.refused || seen.failed",
            )
            .await?;
        ensure!(
            exact["verdict"] == format!("This is exactly {REFERENCE} in the {name}.")
                && exact["passage"] == verse.as_str()
                && exact["button"] == format!("Open {REFERENCE}"),
            "the verse isn't said to be exact: {exact}"
        );

        self.ui
            .type_into("add words after the verse", "#quotation-input", " and more")
            .await?;
        self.quotation_is(
            "the answer to clear",
            "seen.verdict === null && !seen.button",
        )
        .await?;
        self.ui
            .click("click Check again", "#quotation-check")
            .await?;
        let differs = self
            .quotation_is(
                "a difference",
                "seen.verdict !== null || seen.refused || seen.failed",
            )
            .await?;
        ensure!(
            differs["verdict"]
                .as_str()
                .is_some_and(|said| said.starts_with(&format!(
                    "This differs from {REFERENCE} in the {name} at word "
                )))
                && differs["what"]
                    == format!("{REFERENCE} ends there in the {name}, and your quotation goes on.")
                && differs["yours"] == "space"
                && differs["theirs"] == "end",
            "the difference isn't said and marked: {differs}"
        );
        self.shot(
            "screenshot: a quotation that differs, Chi Rho",
            QUOTATION_SHOTS[0],
        )
        .await;

        self.ui
            .click("click the button that opens it", "#quotation-open")
            .await?;
        self.ui
            .wait(
                "Romans 5 to be read, verse 8 selected, the dialog closed",
                "const heading = document.querySelector('.chapter-main .chapter-heading');
                 const seen = { heading: heading ? heading.textContent.trim() : null,
                     selected: [...document.querySelectorAll('.chapter-main .verse-selected[data-translation]')]
                         .map((v) => Number(v.dataset.verse)),
                     closed: document.getElementById('quotation-overlay').hidden };
                 return [seen.heading === 'Romans 5' && seen.selected.join() === '8' && seen.closed, seen];",
            )
            .await?;
        Ok(format!(
            "\"{}\" for the verse typed; with words after it, \"{}\" \"{}\"; {} went there, verse {VERSE} selected",
            exact["verdict"].as_str().unwrap_or_default(),
            differs["verdict"].as_str().unwrap_or_default(),
            differs["what"].as_str().unwrap_or_default(),
            differs["button"],
        ))
    }

    /// Closes the dialog and the search box if the check left either open,
    /// and goes back to the chapter it found.
    async fn quotation_clean_up(&mut self, here: &str) -> Result<()> {
        self.ui
            .js(
                "const overlay = document.getElementById('quotation-overlay');
                 if (overlay && !overlay.hidden) document.getElementById('quotation-close').click();
                 return null;",
                Vec::new(),
            )
            .await?;
        self.quotation_is("the dialog to be closed", "!seen.open")
            .await?;
        self.close_search().await?;
        self.go_to(here, here).await?;
        Ok(())
    }
}
