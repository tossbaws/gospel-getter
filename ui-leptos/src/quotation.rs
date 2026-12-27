//! Check a quotation: whether a pasted text is, character for character, in
//! one passage of one translation. Opened from the command palette alone. The
//! backend compares (`check_quotation`) and says what it found; this shows it,
//! in `quotation_text`'s words, with the passage's real text and a button that
//! opens it in the reader.
//!
//! An answer belongs to the fields it was asked for: changing any of them
//! clears it, and one still on its way then, or once the dialog has closed, is
//! dropped. Nothing is kept: it opens fresh every time.
//!
//! A small modal, as the page's others: it has the keyboard while open (a
//! capturing `keydown` on `window`, stopping every other handler), Escape
//! closes it, Tab stays inside, and closing gives focus back to where it was
//! asked for from.

use std::cell::Cell;

use leptos::html;
use leptos::prelude::*;
use leptos::task::{spawn_local, tick};
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement, KeyboardEvent, MouseEvent};

use crate::bridge;
use crate::dom::{self, focus, usable};
use crate::dto::{CheckQuotationArgs, CheckedPassage, Excerpt, QuotationAnswer as Answer};
use crate::ipc;
use crate::palette::Choice;
use crate::pane;
use crate::quotation_text::{self as text, Field, Marked};
use crate::reader::{self, OpenPassage};

/// What the dialog needs, taken when it's asked for: the reference of the
/// verses selected (or nothing), the translations, and the code of the one
/// being read in the active pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenRequest {
    pub reference: String,
    pub translations: Vec<Choice>,
    pub reading: String,
}

thread_local! {
    /// The dialog, once it has mounted (`None` before: see `page`).
    static DIALOG: Cell<Option<Dialog>> = const { Cell::new(None) };
}

/// Opens the dialog for `request`; closing it gives focus back to `return_to`.
/// Whether the dialog is there to open.
pub fn open(request: OpenRequest, return_to: Option<HtmlElement>) -> bool {
    DIALOG
        .get()
        .map(|dialog| dialog.open(request, return_to))
        .is_some()
}

/// The dialog's state and the elements it reaches for. Everything is `Copy`,
/// so the handlers below take the whole thing by value.
#[derive(Clone, Copy)]
struct Dialog {
    open: RwSignal<bool>,
    translations: RwSignal<Vec<Choice>>,
    /// The translation being read, which the Open button names if it isn't
    /// the one checked. It can't change while a modal is open.
    reading: RwSignal<String>,
    quotation: RwSignal<String>,
    reference: RwSignal<String>,
    translation: RwSignal<String>,
    /// What was found, for the fields as they are. Never a refusal.
    answer: RwSignal<Option<Answer>>,
    /// Why nothing was checked, beside the field to put right.
    refusal: RwSignal<Option<(Field, String)>>,
    /// The check itself failed.
    failure: RwSignal<String>,
    /// Bumped by every check, change and closing: an answer to an older check
    /// is dropped.
    token: StoredValue<u64>,
    /// Where focus goes back to on closing.
    return_to: StoredValue<Option<HtmlElement>, LocalStorage>,
    overlay: NodeRef<html::Div>,
    panel: NodeRef<html::Div>,
    body: NodeRef<html::Div>,
    quotation_box: NodeRef<html::Textarea>,
    reference_box: NodeRef<html::Input>,
    answer_box: NodeRef<html::Div>,
}

impl Dialog {
    fn new() -> Self {
        Self {
            open: RwSignal::new(false),
            translations: RwSignal::new(Vec::new()),
            reading: RwSignal::new(String::new()),
            quotation: RwSignal::new(String::new()),
            reference: RwSignal::new(String::new()),
            translation: RwSignal::new(String::new()),
            answer: RwSignal::new(None),
            refusal: RwSignal::new(None),
            failure: RwSignal::new(String::new()),
            token: StoredValue::new(0),
            return_to: StoredValue::new_local(None),
            overlay: NodeRef::new(),
            panel: NodeRef::new(),
            body: NodeRef::new(),
            quotation_box: NodeRef::new(),
            reference_box: NodeRef::new(),
            answer_box: NodeRef::new(),
        }
    }

    fn open(self, request: OpenRequest, return_to: Option<HtmlElement>) {
        if self.open.get_untracked() {
            return;
        }
        crate::page::modal_opening(true);
        self.return_to.set_value(return_to);
        self.forget();
        self.translations.set(request.translations);
        self.translation.set(request.reading.clone());
        self.reading.set(request.reading);
        self.reference.set(request.reference);
        self.open.set(true);
        spawn_local(async move {
            tick().await;
            if !self.open.get_untracked() {
                return;
            }
            if let Some(body) = self.body.get_untracked() {
                body.set_scroll_top(0);
            }
            if let Some(quotation) = self.quotation_box.get_untracked() {
                focus(&quotation);
            }
        });
    }

    /// Closes the dialog and forgets all of it. Focus goes back to where it
    /// was asked for from, or to the page's focus home if that's gone.
    fn close(self) {
        self.open.set(false);
        self.forget();
        match self.return_to.get_value() {
            Some(back) if usable(&back) && !back.has_attribute("disabled") => focus(&back),
            _ => bridge::focus_home(),
        }
        self.return_to.set_value(None);
    }

    fn forget(self) {
        self.changed();
        self.quotation.set(String::new());
        self.reference.set(String::new());
    }

    /// The fields aren't what the answer was for any more: it goes, and so
    /// does one on its way. The token now.
    fn changed(self) -> u64 {
        self.token.update_value(|t| *t += 1);
        self.answer.set(None);
        self.refusal.set(None);
        self.failure.set(String::new());
        self.token.get_value()
    }

    /// Check, and Ctrl+Enter.
    fn check(self) {
        let token = self.changed();
        let args = CheckQuotationArgs {
            quotation: self.quotation.get_untracked(),
            reference: self.reference.get_untracked(),
            translation_code: self.translation.get_untracked(),
        };
        spawn_local(async move {
            let result = match ipc::args(&args) {
                Ok(args) => ipc::invoke::<Answer>("check_quotation", args).await,
                Err(e) => Err(e),
            };
            if self.token.get_value() != token {
                return;
            }
            match result {
                Ok(answer) => match text::refusal(&answer) {
                    Some(refusal) => self.refuse(refusal).await,
                    None => {
                        self.answer.set(Some(answer));
                        self.reveal_answer().await;
                    }
                },
                Err(e) => {
                    ipc::log_error("Checking a quotation failed", &e);
                    self.failure.set(ipc::error_text(&e));
                    self.reveal_answer().await;
                }
            }
        });
    }

    /// Says why beside its field, which takes focus with its text as it was.
    async fn refuse(self, refusal: (Field, String)) {
        let field = refusal.0;
        self.refusal.set(Some(refusal));
        tick().await;
        let field: Option<HtmlElement> = match field {
            Field::Quotation => self.quotation_box.get_untracked().map(Into::into),
            Field::Reference => self.reference_box.get_untracked().map(Into::into),
        };
        if let Some(field) = field {
            focus(&field);
            self.reveal(field.closest(".quotation-field").ok().flatten());
        }
    }

    async fn reveal_answer(self) {
        tick().await;
        let answer = self.answer_box.get_untracked();
        self.reveal(answer.map(|answer| answer.unchecked_into()));
    }

    /// Scrolls `el` into view within the dialog, whose fields fill a small
    /// window; its top, if it doesn't fit.
    fn reveal(self, el: Option<Element>) {
        let (Some(body), Some(el)) = (self.body.get_untracked(), el) else {
            return;
        };
        let (view, el) = (
            body.get_bounding_client_rect(),
            el.get_bounding_client_rect(),
        );
        let above = el.top() - view.top();
        let below = (el.bottom() - view.bottom()).min(above);
        let by = if above < 0.0 { above } else { below.max(0.0) };
        body.set_scroll_top(body.scroll_top() + by.ceil() as i32);
    }

    /// Opens the passage checked, in the active pane and in the translation
    /// checked: the button has said so if that isn't the one being read.
    fn open_passage(self) {
        let passage = self
            .answer
            .with_untracked(|answer| answer.as_ref().and_then(text::passage).cloned());
        let Some(passage) = passage else {
            return;
        };
        self.close();
        let pane = pane::active();
        if passage.translation_code != bridge::translation_code() {
            reader::switch_for_jump(pane, &passage.translation_code);
        }
        let place = OpenPassage {
            book_id: passage.book_id,
            chapter: passage.chapter,
            verse_start: passage.verse_start,
            verse_end: passage.verse_end,
        };
        reader::open(pane, &place, None);
    }

    /// While open it has the keyboard: none of the reader's shortcuts run.
    fn on_keydown(self, event: &KeyboardEvent) {
        if !self.open.get_untracked() {
            return;
        }
        event.stop_propagation();
        match event.key().as_str() {
            "Escape" => {
                event.prevent_default();
                self.close();
            }
            "Enter" if event.ctrl_key() || event.meta_key() => {
                event.prevent_default();
                self.check();
            }
            "Tab" => {
                if let Some(panel) = self.panel.get_untracked() {
                    let stops =
                        dom::focusable(&panel, "textarea, input, select, button, [tabindex=\"0\"]");
                    dom::trap_tab(event, &panel, &stops);
                }
            }
            _ => {}
        }
    }

    fn listen(self) {
        DIALOG.set(Some(self));
        dom::on_window_keydown(move |event: KeyboardEvent| self.on_keydown(&event));
    }

    /// What's wrong with `field`, or nothing (tracked).
    fn refusal_of(self, field: Field) -> String {
        self.refusal.with(|refusal| match refusal {
            Some((of, why)) if *of == field => why.clone(),
            _ => String::new(),
        })
    }

    /// `aria-invalid` for `field` (tracked).
    fn invalid(self, field: Field) -> Option<&'static str> {
        (!self.refusal_of(field).is_empty()).then_some("true")
    }

    /// The passage of the answer, if there's one (tracked).
    fn passage(self) -> Option<CheckedPassage> {
        self.answer
            .with(|answer| answer.as_ref().and_then(text::passage).cloned())
    }
}

/// One side of a difference: its label, and a little text with the character
/// that differs marked. Everything in it is text, never markup: one side is
/// whatever the reader pasted.
fn piece(id: &'static str, label: String, excerpt: &Excerpt) -> impl IntoView + use<> {
    let more = |more: bool| more.then_some("…");
    // A space before the "…" would be only where the piece was cut.
    let after = if excerpt.goes_on {
        excerpt.after.trim_end()
    } else {
        &excerpt.after
    };
    let mark = match text::marked(excerpt) {
        Marked::Character(c) => view! { <mark class="quotation-mark">{c}</mark> }.into_any(),
        Marked::Name(name) => {
            view! { <mark class="quotation-mark is-named">{name}</mark> }.into_any()
        }
    };
    view! {
        <dt class="note-label">{label}</dt>
        <dd id=id class="note-passage quotation-piece">
            {more(excerpt.starts_inside)}
            {excerpt.before.clone()}
            {mark}
            {after.to_string()}
            {more(excerpt.goes_on)}
        </dd>
    }
}

/// What was found: the sentences, the pieces and any notice.
fn answer_view(answer: &Answer) -> Option<impl IntoView + use<>> {
    let passage = text::passage(answer)?;
    let differs = text::difference(answer).map(|difference| {
        view! {
            <p id="quotation-what">{text::what_differs(passage, difference)}</p>
            <dl class="quotation-pieces">
                {piece("quotation-yours", text::YOURS.to_string(), &difference.quoted)}
                {piece(
                    "quotation-theirs",
                    text::the_text(&passage.translation_code),
                    &difference.actual,
                )}
            </dl>
        }
    });
    let notice = passage
        .notice
        .clone()
        .map(|notice| view! { <p id="quotation-notice">{notice}</p> });
    Some(view! {
        <p id="quotation-verdict" class="quotation-verdict">{text::verdict(answer)}</p>
        {differs}
        {notice}
    })
}

/// The Check a quotation dialog, mounted once, hidden until it's asked for.
#[component]
pub fn Quotation() -> impl IntoView {
    let dialog = Dialog::new();
    dialog.listen();

    let options = move || {
        dialog.translations.with(|translations| {
            translations
                .iter()
                .map(|t| {
                    let code = t.value.clone();
                    view! {
                        <option
                            value=t.value.clone()
                            prop:selected=move || dialog.translation.with(|chosen| *chosen == code)
                        >
                            {format!("{} ({})", t.label, t.value.to_uppercase())}
                        </option>
                    }
                })
                .collect_view()
        })
    };
    let passage_text = move || {
        dialog.passage().map(|passage| {
            view! {
                <h3 id="quotation-passage-title" class="note-label quotation-passage-title">
                    {text::passage_heading(&passage)}
                </h3>
                // It scrolls when it's a long passage, so the keyboard has to
                // be able to reach it.
                <blockquote
                    id="quotation-passage"
                    class="note-passage"
                    tabindex="0"
                    aria-labelledby="quotation-passage-title"
                >
                    {passage.text}
                </blockquote>
            }
        })
    };
    let open_label = move || {
        dialog
            .passage()
            .map(|passage| dialog.reading.with(|code| text::open_label(&passage, code)))
            .unwrap_or_default()
    };

    view! {
        <div
            id="quotation-overlay"
            class="modal-overlay"
            hidden=move || !dialog.open.get()
            node_ref=dialog.overlay
            on:mousedown=move |ev: MouseEvent| {
                // Clicking the dimmed page behind the panel does nothing, and
                // leaves focus where it was.
                if let Some(overlay) = dialog.overlay.get()
                    && dom::targets(&ev, &overlay)
                {
                    ev.prevent_default();
                }
            }
        >
            <div
                id="quotation-panel"
                class="modal-panel"
                role="dialog"
                aria-modal="true"
                aria-labelledby="quotation-title"
                node_ref=dialog.panel
            >
                <div class="modal-body" node_ref=dialog.body>
                    <h2 id="quotation-title" class="note-title">{text::TITLE}</h2>
                    <div class="quotation-field">
                        <label class="note-label" for="quotation-input">{text::QUOTATION}</label>
                        // No maxlength: it would cut a long paste short
                        // without a word, and the rest could then match.
                        <textarea
                            id="quotation-input"
                            class="note-input"
                            rows="4"
                            spellcheck="false"
                            autocomplete="off"
                            aria-describedby="quotation-input-error"
                            aria-invalid=move || dialog.invalid(Field::Quotation)
                            node_ref=dialog.quotation_box
                            prop:value=move || dialog.quotation.get()
                            on:input=move |ev| {
                                dialog.changed();
                                dialog.quotation.set(event_target_value(&ev));
                            }
                        ></textarea>
                        <p id="quotation-input-error" class="note-error" role="alert">
                            {move || dialog.refusal_of(Field::Quotation)}
                        </p>
                    </div>
                    <div class="quotation-field">
                        <label class="note-label" for="quotation-reference">{text::REFERENCE}</label>
                        <input
                            type="text"
                            id="quotation-reference"
                            class="export-notes-field"
                            spellcheck="false"
                            autocomplete="off"
                            aria-describedby="quotation-reference-error"
                            aria-invalid=move || dialog.invalid(Field::Reference)
                            node_ref=dialog.reference_box
                            prop:value=move || dialog.reference.get()
                            on:input=move |ev| {
                                dialog.changed();
                                dialog.reference.set(event_target_value(&ev));
                            }
                        />
                        <p id="quotation-reference-error" class="note-error" role="alert">
                            {move || dialog.refusal_of(Field::Reference)}
                        </p>
                    </div>
                    <div class="quotation-field">
                        <label class="note-label" for="quotation-translation">
                            {text::TRANSLATION}
                        </label>
                        <select
                            id="quotation-translation"
                            class="export-notes-select"
                            on:change=move |ev| {
                                dialog.changed();
                                dialog.translation.set(event_target_value(&ev));
                            }
                        >
                            {options}
                        </select>
                    </div>
                    <div node_ref=dialog.answer_box>
                        <div id="quotation-answer" aria-live="polite" aria-atomic="true">
                            {move || dialog.answer.with(|a| a.as_ref().and_then(answer_view))}
                        </div>
                        <p id="quotation-failure" class="note-error" role="alert">
                            {move || dialog.failure.get()}
                        </p>
                    </div>
                    {passage_text}
                </div>
                <div class="modal-buttons">
                    <button
                        type="button"
                        id="quotation-check"
                        class="import-confirm"
                        on:click=move |_| dialog.check()
                    >
                        {text::CHECK}
                    </button>
                    <button
                        type="button"
                        id="quotation-open"
                        class="reader-mode-btn"
                        hidden=move || dialog.answer.with(Option::is_none)
                        on:click=move |_| dialog.open_passage()
                    >
                        {open_label}
                    </button>
                    <button
                        type="button"
                        id="quotation-close"
                        class="reader-mode-btn"
                        on:click=move |_| dialog.close()
                    >
                        {text::CLOSE}
                    </button>
                </div>
            </div>
        </div>
    }
}
