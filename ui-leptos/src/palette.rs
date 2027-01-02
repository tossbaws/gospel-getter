//! The command palette's commands and how the box finds them, free of the
//! DOM so they are tested natively (`cargo test`): every command with its
//! label, the other words it's found by, the shortcut it shows (a row of
//! `shortcut_table`), why it can't run now, and what running it does; the
//! few the empty box suggests; and the box's words, matched as prefixes in
//! any order, ignoring case and accents.
//!
//! What a command can and can't do now depends on the page: whether it's
//! comparing, reading mode, Aa's settings, the chapter shown, the passage
//! history, a busy export. That's read as a [`PaletteState`]
//! each time the palette is drawn or a command chosen (see
//! `page::palette_state`), so the reasons are always the page's state at
//! that moment.

use serde::Deserialize;
use unicode_properties::{GeneralCategoryGroup, UnicodeGeneralCategory};

use crate::preferences::NotesBeside;
use crate::shortcut_table::shortcut;

/// One choice of one of Aa's settings (an `<option>` of its record): the
/// value and what it's called.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
pub struct Choice {
    pub value: String,
    pub label: String,
}

/// What the page knows that the commands need, taken when the palette is
/// drawn or a command is chosen (`page::palette_state`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PaletteState {
    /// Compare is on.
    pub comparing: bool,
    /// The translation compared with (or that would be), if there's one.
    pub partner: Option<String>,
    /// Reading mode is on.
    pub reader_mode: bool,
    /// Aa's "Notes beside the text", as saved ("reading", "always", "off").
    pub notes_beside: String,
    /// The book and chapter picker is the sidebar.
    pub sidebar: bool,
    /// The window is wide enough for the sidebar.
    pub wide: bool,
    /// Aa's settings: each one's choices and the one in use.
    pub layouts: Vec<Choice>,
    pub layout: String,
    pub widths: Vec<Choice>,
    pub width: String,
    /// The divider between the text and the notes has been moved: no Width is
    /// in use, and choosing one goes back to its own split.
    pub divided: bool,
    pub text_sizes: Vec<Choice>,
    pub text_size: String,
    pub themes: Vec<Choice>,
    pub theme: String,
    /// The translations (code and name) and the one being read.
    pub translations: Vec<Choice>,
    pub translation: String,
    /// There are notes to export.
    pub notes: bool,
    /// An export or import is running (the backup waits for it, and ☰'s
    /// Import data… is disabled).
    pub export_busy: bool,
    pub import_busy: bool,
    /// About's Check now is checking.
    pub checking: bool,
    /// The chapter's text is ready to copy.
    pub chapter_copy: bool,
    /// The chapter's Copy as… button is on the page.
    pub chapter_shown: bool,
    /// There's a chapter after (before) the one shown, and a book.
    pub next_chapter: bool,
    pub previous_chapter: bool,
    pub next_book: bool,
    pub previous_book: bool,
    /// There's somewhere to go back (forward) to in the passage history.
    pub back: bool,
    pub forward: bool,
    /// Two panes are open.
    pub split: bool,
}

/// What running a command does: what its own control does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Run {
    /// Clicks the control with this id (Aa's toggles, the ☰ menu's items…).
    Click(&'static str),
    /// Clicks the `[data-value]` choice `value` in the group with this id
    /// (Aa's swatches and segments).
    Choice { group: &'static str, value: String },
    /// Opens the Library (unless it's open) on this tab, focused.
    Library(&'static str),
    /// About, then its Check now.
    CheckUpdates,
    /// Aa's text size step (`aa::text_size_shortcut`), as its keys take
    /// it: a step larger (1) or smaller (-1), or back to Medium (0).
    TextSize(i8),
    /// Reads this translation, as its row in the translation button's
    /// popover does.
    Translation(String),
    /// Compares with this translation, as Compare's "with" does.
    CompareWith(String),
    /// A command `page::run_command` runs: the command's name there.
    Page(&'static str),
}

/// One command, as the palette lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    pub id: String,
    pub label: String,
    /// The first way to press its shortcut ("Ctrl+="), or empty.
    pub key: String,
    /// All of it, as `aria-keyshortcuts` says it, or empty.
    pub keys: &'static str,
    /// Other words it's found by.
    pub words: String,
    /// Why it can't run now, if it can't: it's listed, disabled, with this.
    pub reason: Option<&'static str>,
    pub run: Run,
}

/// The reason a choice already chosen can't be chosen.
pub const IN_USE: &str = "In use";

/// The commands the empty box suggests, in this order.
pub const SUGGESTED: [&str; 5] = [
    "compare",
    "reader-mode",
    "random-chapter",
    "copy-chapter",
    "export-notes",
];

/// The Library's tabs the palette opens: their ids and names.
const LIBRARY_TABS: [(&str, &str); 3] = [
    ("bookmarks", "Bookmarks"),
    ("highlights", "Highlights"),
    ("notes", "Notes"),
];

fn click(id: &'static str) -> Run {
    Run::Click(id)
}

fn page(command: &'static str) -> Run {
    Run::Page(command)
}

/// The reason when `in_use`, else none.
fn in_use(in_use: bool) -> Option<&'static str> {
    in_use.then_some(IN_USE)
}

/// Every command, for the page as `state` says it is, in the palette's
/// order. A command whose control toggles (Compare, Reading mode, the
/// sidebar) is named for what it would do.
pub fn commands(state: &PaletteState) -> Vec<Command> {
    let mut list = Vec::new();
    let mut add = |id: String,
                   label: String,
                   shortcut_id: &str,
                   words: &str,
                   reason: Option<&'static str>,
                   run: Run| {
        let row = (!shortcut_id.is_empty())
            .then(|| shortcut(shortcut_id))
            .flatten();
        // A label that names its key already ("Switch pane (F6)") doesn't
        // show it again.
        let key = row
            .map(|r| r.first_keys())
            .filter(|key| !label.ends_with(&format!("({key})")))
            .unwrap_or_default();
        list.push(Command {
            id,
            label,
            key,
            keys: row.map_or("", |r| r.aria),
            words: words.to_string(),
            reason,
            run,
        });
    };
    let comparing = state.comparing;
    let reader_mode = state.reader_mode;

    add(
        "compare".into(),
        if comparing {
            "Compare off"
        } else {
            "Compare on"
        }
        .into(),
        "compare",
        "translations side by side",
        (!comparing && state.partner.is_none()).then_some("There’s only one translation"),
        click("compare-btn"),
    );
    add(
        "reader-mode".into(),
        if reader_mode {
            "Exit reading mode"
        } else {
            "Reading mode"
        }
        .into(),
        if reader_mode {
            "reader-exit"
        } else {
            "reader-mode"
        },
        "distraction free focus",
        None,
        click(if reader_mode {
            "reader-exit"
        } else {
            "reader-mode-btn"
        }),
    );
    // Aa's three choices, as the theme's are: M toggles where the reader
    // is, so no one of them is M's.
    for choice in NotesBeside::CHOICES {
        add(
            format!("notes-beside-{}", choice.value),
            format!("Notes beside the text: {}", choice.label),
            "",
            "margin my notes",
            in_use(choice.value == state.notes_beside),
            Run::Choice {
                group: "notes-beside-choices",
                value: choice.value.into(),
            },
        );
    }
    for o in &state.layouts {
        add(
            format!("layout-{}", o.value),
            format!("Layout: {}", o.label),
            "",
            "",
            if comparing {
                Some("Compare always shows a verse to a row")
            } else {
                in_use(o.value == state.layout)
            },
            Run::Choice {
                group: "layout-choices",
                value: o.value.clone(),
            },
        );
    }
    for o in &state.widths {
        add(
            format!("width-{}", o.value),
            format!("Width: {}", o.label),
            "",
            "column measure",
            in_use(o.value == state.width && !state.divided),
            Run::Choice {
                group: "width-choices",
                value: o.value.clone(),
            },
        );
    }
    // Where the size in use is among the sizes (none: before the first).
    let size = state
        .text_sizes
        .iter()
        .position(|o| o.value == state.text_size)
        .map_or(-1, |i| i as isize);
    let sizes = state.text_sizes.len() as isize;
    add(
        "text-larger".into(),
        "Text size: Larger".into(),
        "text-larger",
        "bigger increase font",
        (size >= sizes - 1).then_some("Already the largest"),
        Run::TextSize(1),
    );
    add(
        "text-smaller".into(),
        "Text size: Smaller".into(),
        "text-smaller",
        "decrease font",
        (size <= 0).then_some("Already the smallest"),
        Run::TextSize(-1),
    );
    add(
        "text-medium".into(),
        "Text size: Medium".into(),
        "text-medium",
        "reset default font",
        in_use(state.text_size == "medium"),
        Run::TextSize(0),
    );
    for o in &state.themes {
        add(
            format!("theme-{}", o.value),
            format!("Theme: {}", o.label),
            "",
            "colours colors look",
            in_use(o.value == state.theme),
            Run::Choice {
                group: "theme-choices",
                value: o.value.clone(),
            },
        );
    }
    let reading = &state.translation;
    for o in &state.translations {
        add(
            format!("translation-{}", o.value),
            format!("Translation: {}", o.value.to_uppercase()),
            "",
            &o.label,
            in_use(&o.value == reading),
            Run::Translation(o.value.clone()),
        );
    }
    for o in state.translations.iter().filter(|o| &o.value != reading) {
        add(
            format!("compare-with-{}", o.value),
            format!("Compare with: {}", o.value.to_uppercase()),
            "",
            &o.label,
            if comparing {
                in_use(state.partner.as_ref() == Some(&o.value))
            } else {
                Some("Only while comparing")
            },
            Run::CompareWith(o.value.clone()),
        );
    }
    add(
        "random-chapter".into(),
        "Random chapter".into(),
        "",
        "surprise",
        None,
        click("random-chapter-btn"),
    );
    add(
        "sidebar".into(),
        if state.sidebar {
            "Hide sidebar"
        } else {
            "Show sidebar"
        }
        .into(),
        "",
        "books chapters picker",
        if reader_mode {
            Some("Not in reading mode")
        } else {
            (!state.wide).then_some("The window is too narrow for it")
        },
        click("sidebar-toggle"),
    );
    for (tab, name) in LIBRARY_TABS {
        add(
            format!("library-{tab}"),
            format!("Open Library: {name}"),
            "library",
            "",
            reader_mode.then_some("Not in reading mode"),
            Run::Library(tab),
        );
    }
    add(
        "export-notes".into(),
        "Export notes…".into(),
        "",
        "markdown file",
        (!state.notes).then_some("There are no notes yet"),
        page("export-notes"),
    );
    add(
        "export-data".into(),
        "Export data…".into(),
        "",
        "backup save file",
        state.export_busy.then_some("Busy with an export or import"),
        page("export-data"),
    );
    add(
        "import-data".into(),
        "Import data…".into(),
        "",
        "restore backup file",
        state.import_busy.then_some("Busy with an export or import"),
        click("import-data-btn"),
    );
    add(
        "welcome".into(),
        "Show welcome".into(),
        "",
        "start help",
        None,
        click("welcome-btn"),
    );
    add(
        "guide".into(),
        "Online guide".into(),
        "",
        "help manual how",
        None,
        click("guide-btn"),
    );
    add(
        "about".into(),
        "About Gospel Getter".into(),
        "",
        "version credits",
        None,
        click("about-btn"),
    );
    add(
        "report-problem".into(),
        "Report a problem".into(),
        "",
        "bug help email contact support",
        None,
        page("report-problem"),
    );
    add(
        "check-updates".into(),
        "Check for updates".into(),
        "",
        "update version new",
        state.checking.then_some("Already checking"),
        Run::CheckUpdates,
    );
    // Before Copy chapter as…, which "quote" finds too: Enter runs the first.
    add(
        "check-quotation".into(),
        "Check a quote…".into(),
        "",
        "quotation verify compare paste sermon",
        None,
        page("check-quotation"),
    );
    add(
        "copy-chapter".into(),
        "Copy chapter".into(),
        "",
        "clipboard text",
        (!state.chapter_copy).then_some("No chapter is shown"),
        page("copy-chapter"),
    );
    add(
        "copy-chapter-as".into(),
        "Copy chapter as…".into(),
        "",
        "clipboard verse numbers markdown quote plain text",
        (!state.chapter_shown).then_some("No chapter is shown"),
        page("copy-chapter-as"),
    );
    add(
        "next-chapter".into(),
        "Next chapter".into(),
        "next-chapter",
        "",
        (!state.next_chapter).then_some("This is the Bible’s last chapter"),
        page("next-chapter"),
    );
    add(
        "previous-chapter".into(),
        "Previous chapter".into(),
        "previous-chapter",
        "",
        (!state.previous_chapter).then_some("This is the Bible’s first chapter"),
        page("previous-chapter"),
    );
    add(
        "next-book".into(),
        "Next book".into(),
        "next-book",
        "",
        (!state.next_book).then_some("This is the Bible’s last book"),
        page("next-book"),
    );
    add(
        "previous-book".into(),
        "Previous book".into(),
        "previous-book",
        "",
        (!state.previous_book).then_some("This is the Bible’s first book"),
        page("previous-book"),
    );
    add(
        "back".into(),
        "Back".into(),
        "back",
        "history previous passage",
        (!state.back).then_some("Nothing earlier in this session"),
        page("back"),
    );
    add(
        "forward".into(),
        "Forward".into(),
        "forward",
        "history next passage",
        (!state.forward).then_some("Nothing later in this session"),
        page("forward"),
    );
    // S, with one pane; with two, S closes the second (as Close's X does).
    add(
        "open-beside".into(),
        "Open this passage beside".into(),
        if state.split { "" } else { "split" },
        "split second pane side by side",
        (!state.chapter_shown).then_some("No chapter is shown"),
        page("open-beside"),
    );
    // Only while there's a second pane to switch to or close.
    if state.split {
        add(
            "switch-pane".into(),
            "Switch pane (F6)".into(),
            "switch-pane",
            "split second other side",
            None,
            page("switch-pane"),
        );
        add(
            "close-second".into(),
            "Close the second pane".into(),
            "close-pane",
            "split side by side",
            None,
            page("close-second"),
        );
    }
    add(
        "shortcuts".into(),
        "Keyboard shortcuts".into(),
        "shortcuts",
        "keys help",
        None,
        page("shortcuts"),
    );
    list
}

// ---- Matching is by words, in any order, ignoring case and accents:
// every word typed must begin a word of the command's name or its other
// words ("rea mo" is Reading mode, "theme ma" Theme: Matrix). The list
// keeps its own order.

/// `s` decomposed (NFD). In the webview by the engine's own
/// `String.prototype.normalize`, so the module needn't carry the tables
/// (about 64 KB compressed); natively (the tests) by
/// `unicode-normalization`, the same Unicode algorithm.
fn decomposed(s: &str) -> String {
    #[cfg(target_arch = "wasm32")]
    {
        String::from(js_sys::JsString::from(s).normalize("NFD"))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        unicode_normalization::UnicodeNormalization::nfd(s).collect()
    }
}

/// A word folded for matching: decomposed (NFD), its marks dropped,
/// lowercased.
pub fn fold_word(s: &str) -> String {
    decomposed(s)
        .chars()
        .filter(|c| c.general_category_group() != GeneralCategoryGroup::Mark)
        .collect::<String>()
        .to_lowercase()
}

/// A letter or a digit, as `\p{L}` and `\p{N}` say.
fn letter_or_digit(c: char) -> bool {
    matches!(
        c.general_category_group(),
        GeneralCategoryGroup::Letter | GeneralCategoryGroup::Number
    )
}

/// The folded words of `s`: its runs of letters and digits.
pub fn words_of(s: &str) -> Vec<String> {
    fold_word(s)
        .split(|c: char| !letter_or_digit(c))
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// Whether every word `typed` begins a word of the command's label or its
/// other words.
pub fn command_matches(command: &Command, typed: &[String]) -> bool {
    let words = words_of(&format!("{} {}", command.label, command.words));
    typed
        .iter()
        .all(|t| words.iter().any(|w| w.starts_with(t.as_str())))
}

/// What the box holds.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Query {
    /// Nothing but spaces.
    pub empty: bool,
    /// It begins with ">": commands only, no search.
    pub commands_only: bool,
    /// Its words (after the ">"), folded.
    pub words: Vec<String>,
}

/// `s` without the white space JavaScript's `trim` takes off either end
/// (Rust's `trim`, and the byte order mark).
pub fn js_trim(s: &str) -> &str {
    s.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
}

impl Query {
    /// What `value` (the box's text) asks for.
    pub fn parse(value: &str) -> Self {
        let trimmed = js_trim(value);
        let commands_only = trimmed.starts_with('>');
        let text = if commands_only {
            &trimmed[1..]
        } else {
            trimmed
        };
        Self {
            empty: trimmed.is_empty(),
            commands_only,
            words: words_of(text),
        }
    }

    /// Whether this is a search (words to look for, or a reference).
    pub fn searches(&self) -> bool {
        !self.empty && !self.commands_only
    }
}

/// The commands to list for `query`, from `all` (in its order): every one
/// after a bare ">", the suggestions in the empty box, otherwise those the
/// words match.
pub fn shown(query: &Query, all: Vec<Command>) -> Vec<Command> {
    if query.commands_only && query.words.is_empty() {
        return all;
    }
    if query.empty {
        return SUGGESTED
            .iter()
            .filter_map(|id| all.iter().find(|c| c.id == *id).cloned())
            .collect();
    }
    if query.words.is_empty() {
        return Vec::new();
    }
    all.into_iter()
        .filter(|c| command_matches(c, &query.words))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choices(values: &[(&str, &str)]) -> Vec<Choice> {
        values
            .iter()
            .map(|(value, label)| Choice {
                value: value.to_string(),
                label: label.to_string(),
            })
            .collect()
    }

    /// The page at John 3 in the KJV, as the frontend tests boot it.
    fn john_3() -> PaletteState {
        PaletteState {
            partner: Some("web".into()),
            wide: true,
            sidebar: true,
            layouts: choices(&[("verse", "Verse by verse"), ("flowing", "Flowing")]),
            layout: "verse".into(),
            widths: choices(&[("narrow", "Narrow"), ("wide", "Wide")]),
            width: "narrow".into(),
            divided: false,
            text_sizes: choices(&[("small", "Small"), ("medium", "Medium"), ("large", "Large")]),
            text_size: "medium".into(),
            themes: choices(&[("chi-rho", "Chi Rho"), ("matrix", "Matrix")]),
            theme: "chi-rho".into(),
            translations: choices(&[
                ("kjv", "King James Version"),
                ("web", "World English Bible"),
                ("bsb", "Berean Standard Bible"),
            ]),
            translation: "kjv".into(),
            notes_beside: "reading".into(),
            chapter_copy: true,
            chapter_shown: true,
            next_chapter: true,
            previous_chapter: true,
            next_book: true,
            previous_book: true,
            ..PaletteState::default()
        }
    }

    fn find<'a>(list: &'a [Command], id: &str) -> &'a Command {
        list.iter()
            .find(|c| c.id == id)
            .unwrap_or_else(|| panic!("{id}"))
    }

    fn labels(list: &[Command]) -> Vec<&str> {
        list.iter().map(|c| c.label.as_str()).collect()
    }

    fn query(value: &str) -> Query {
        Query::parse(value)
    }

    #[test]
    fn every_command_once_in_the_palettes_order() {
        let list = commands(&john_3());
        assert_eq!(list.first().unwrap().label, "Compare on");
        assert_eq!(list.last().unwrap().label, "Keyboard shortcuts");
        for (i, c) in list.iter().enumerate() {
            assert!(list[..i].iter().all(|o| o.id != c.id), "{} twice", c.id);
        }
        // 2 + 3 notes beside the text + 2 layouts + 2 widths + 3 sizes + 2
        // themes + 3 translations + 2 to compare with + 24 more (one pane:
        // neither Switch pane nor Close the second pane).
        assert_eq!(list.len(), 43);
        let ids: Vec<&str> = list.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(
            &ids[..9],
            [
                "compare",
                "reader-mode",
                "notes-beside-off",
                "notes-beside-reading",
                "notes-beside-always",
                "layout-verse",
                "layout-flowing",
                "width-narrow",
                "width-wide"
            ]
        );
        assert_eq!(
            labels(&list[14..19]),
            [
                "Translation: KJV",
                "Translation: WEB",
                "Translation: BSB",
                "Compare with: WEB",
                "Compare with: BSB"
            ]
        );
        // Compare compares translations only (B2).
        assert!(!ids.iter().any(|id| id.contains("compare-notes")));
    }

    #[test]
    fn keys_come_from_the_shortcut_table() {
        let list = commands(&john_3());
        for (id, key, keys) in [
            ("compare", "C", "C"),
            ("text-larger", "Ctrl+=", "Control+="),
            ("library-notes", "Ctrl+B", "Control+B"),
            ("next-chapter", "→", "ArrowRight"),
            ("back", "Alt+←", "Alt+ArrowLeft"),
            ("shortcuts", "?", "?"),
        ] {
            let c = find(&list, id);
            assert_eq!((c.key.as_str(), c.keys), (key, keys), "{id}");
        }
        // Open this passage beside shows S, as Close the second pane shows
        // X; with two panes S closes the second, so it isn't shown there.
        let beside = find(&list, "open-beside");
        assert_eq!((beside.key.as_str(), beside.keys), ("S", "S"));
        let two = commands(&PaletteState {
            split: true,
            ..john_3()
        });
        let beside = find(&two, "open-beside");
        assert_eq!((beside.key.as_str(), beside.keys), ("", ""));
        let random = find(&list, "random-chapter");
        assert_eq!((random.key.as_str(), random.keys), ("", ""));
        // Off, R turns reading mode on; on, it shows Escape, which leaves
        // it (as R does too).
        let off = find(&list, "reader-mode");
        assert_eq!(
            (off.label.as_str(), off.key.as_str(), off.keys),
            ("Reading mode", "R", "R")
        );
        assert_eq!(off.run, Run::Click("reader-mode-btn"));
        let on = commands(&PaletteState {
            reader_mode: true,
            ..john_3()
        });
        let exit = find(&on, "reader-mode");
        assert_eq!(
            (exit.label.as_str(), exit.key.as_str()),
            ("Exit reading mode", "Esc")
        );
        assert_eq!(exit.run, Run::Click("reader-exit"));
    }

    #[test]
    fn switching_and_closing_panes_are_listed_only_while_split() {
        let ids = |list: &[Command]| -> Vec<String> { list.iter().map(|c| c.id.clone()).collect() };
        let one = commands(&john_3());
        let beside = find(&one, "open-beside");
        assert_eq!(beside.label, "Open this passage beside");
        assert_eq!(
            (beside.reason, &beside.run),
            (None, &Run::Page("open-beside"))
        );
        assert!(!ids(&one).contains(&"switch-pane".to_owned()));
        assert!(!ids(&one).contains(&"close-second".to_owned()));
        let none = commands(&PaletteState {
            chapter_shown: false,
            ..john_3()
        });
        assert_eq!(
            find(&none, "open-beside").reason,
            Some("No chapter is shown")
        );

        let two = commands(&PaletteState {
            split: true,
            ..john_3()
        });
        assert_eq!(two.len(), one.len() + 2);
        let order = ids(&two);
        let at = |id: &str| order.iter().position(|o| o == id).unwrap();
        assert_eq!(
            (
                at("open-beside") + 1,
                at("switch-pane") + 1,
                at("close-second") + 1
            ),
            (at("switch-pane"), at("close-second"), at("shortcuts"))
        );
        let switch = find(&two, "switch-pane");
        // Its label names its key, which isn't shown again; the shortcut
        // is still its own, P and all.
        assert_eq!(
            (switch.label.as_str(), switch.key.as_str(), switch.keys),
            ("Switch pane (F6)", "", "F6 Shift+F6 P")
        );
        assert_eq!(switch.run, Run::Page("switch-pane"));
        let close = find(&two, "close-second");
        assert_eq!(
            (close.label.as_str(), close.key.as_str(), close.keys),
            ("Close the second pane", "X", "X")
        );
        assert_eq!(
            (close.reason, &close.run),
            (None, &Run::Page("close-second"))
        );
    }

    #[test]
    fn reasons_follow_the_page() {
        let list = commands(&john_3());
        let reason = |list: &[Command], id: &str| find(list, id).reason;
        assert_eq!(reason(&list, "compare"), None);
        assert_eq!(
            reason(&list, "compare-with-web"),
            Some("Only while comparing")
        );
        assert_eq!(reason(&list, "theme-chi-rho"), Some(IN_USE));
        assert_eq!(reason(&list, "theme-matrix"), None);
        assert_eq!(reason(&list, "translation-kjv"), Some(IN_USE));
        assert_eq!(reason(&list, "text-medium"), Some(IN_USE));
        assert_eq!(reason(&list, "width-narrow"), Some(IN_USE));
        let divided = commands(&PaletteState {
            divided: true,
            ..john_3()
        });
        assert_eq!(reason(&divided, "width-narrow"), None, "the way back");
        assert_eq!(
            reason(&list, "export-notes"),
            Some("There are no notes yet")
        );
        assert_eq!(
            reason(&list, "back"),
            Some("Nothing earlier in this session")
        );
        assert_eq!(
            reason(&list, "forward"),
            Some("Nothing later in this session")
        );
        assert_eq!(reason(&list, "sidebar"), None);
        assert_eq!(find(&list, "sidebar").label, "Hide sidebar");

        let comparing = commands(&PaletteState {
            comparing: true,
            ..john_3()
        });
        assert_eq!(find(&comparing, "compare").label, "Compare off");
        assert_eq!(reason(&comparing, "compare-with-web"), Some(IN_USE));
        assert_eq!(reason(&comparing, "compare-with-bsb"), None);
        assert_eq!(
            reason(&comparing, "layout-flowing"),
            Some("Compare always shows a verse to a row")
        );
        let alone = commands(&PaletteState {
            partner: None,
            ..john_3()
        });
        assert_eq!(
            reason(&alone, "compare"),
            Some("There’s only one translation")
        );

        let end = commands(&PaletteState {
            next_chapter: false,
            next_book: false,
            chapter_copy: false,
            chapter_shown: false,
            ..john_3()
        });
        assert_eq!(
            reason(&end, "next-chapter"),
            Some("This is the Bible’s last chapter")
        );
        assert_eq!(
            reason(&end, "next-book"),
            Some("This is the Bible’s last book")
        );
        assert_eq!(reason(&end, "previous-chapter"), None);
        assert_eq!(reason(&end, "copy-chapter"), Some("No chapter is shown"));
        assert_eq!(reason(&end, "copy-chapter-as"), Some("No chapter is shown"));

        let reading_mode = commands(&PaletteState {
            reader_mode: true,
            ..john_3()
        });
        assert_eq!(
            reason(&reading_mode, "sidebar"),
            Some("Not in reading mode")
        );
        assert_eq!(
            reason(&reading_mode, "library-bookmarks"),
            Some("Not in reading mode")
        );
        let narrow = commands(&PaletteState {
            wide: false,
            sidebar: false,
            ..john_3()
        });
        assert_eq!(find(&narrow, "sidebar").label, "Show sidebar");
        assert_eq!(
            reason(&narrow, "sidebar"),
            Some("The window is too narrow for it")
        );

        let busy = commands(&PaletteState {
            export_busy: true,
            import_busy: true,
            checking: true,
            notes: true,
            ..john_3()
        });
        assert_eq!(
            reason(&busy, "export-data"),
            Some("Busy with an export or import")
        );
        assert_eq!(
            reason(&busy, "import-data"),
            Some("Busy with an export or import")
        );
        assert_eq!(reason(&busy, "check-updates"), Some("Already checking"));
        assert_eq!(reason(&busy, "export-notes"), None);
    }

    /// B7: Aa's three choices for the notes, as the theme's are: the one in
    /// use is marked, each clicks its own choice in Aa's row.
    #[test]
    fn notes_beside_the_text_has_a_command_for_each_choice() {
        for now in ["off", "reading", "always"] {
            let list = commands(&PaletteState {
                notes_beside: now.into(),
                ..john_3()
            });
            for (value, label) in [
                ("off", "Notes beside the text: Off"),
                ("reading", "Notes beside the text: In reading mode"),
                ("always", "Notes beside the text: Always"),
            ] {
                let c = find(&list, &format!("notes-beside-{value}"));
                assert_eq!(c.label, label);
                assert_eq!(c.reason, in_use(value == now), "{value} with {now}");
                assert_eq!(
                    c.run,
                    Run::Choice {
                        group: "notes-beside-choices",
                        value: value.into()
                    }
                );
                assert_eq!((c.key.as_str(), c.keys), ("", ""));
            }
        }
        let list = commands(&john_3());
        let matching = |typed: &str| {
            labels(&shown(&query(typed), list.clone()))
                .into_iter()
                .map(str::to_string)
                .collect::<Vec<_>>()
        };
        assert_eq!(matching("notes always"), ["Notes beside the text: Always"]);
        assert_eq!(matching("margin off"), ["Notes beside the text: Off"]);
    }

    #[test]
    fn text_size_stops_at_either_end() {
        let at = |size: &str| {
            let list = commands(&PaletteState {
                text_size: size.into(),
                ..john_3()
            });
            (
                find(&list, "text-larger").reason,
                find(&list, "text-smaller").reason,
            )
        };
        assert_eq!(at("large"), (Some("Already the largest"), None));
        assert_eq!(at("small"), (None, Some("Already the smallest")));
        assert_eq!(at("medium"), (None, None));
        // A size the list doesn't have is below the first.
        assert_eq!(at("huge"), (None, Some("Already the smallest")));
    }

    #[test]
    fn each_command_runs_its_own_control() {
        let list = commands(&john_3());
        assert_eq!(find(&list, "compare").run, Run::Click("compare-btn"));
        assert_eq!(
            find(&list, "theme-matrix").run,
            Run::Choice {
                group: "theme-choices",
                value: "matrix".into()
            }
        );
        assert_eq!(
            find(&list, "translation-bsb").run,
            Run::Translation("bsb".into())
        );
        assert_eq!(
            find(&list, "compare-with-web").run,
            Run::CompareWith("web".into())
        );
        assert_eq!(find(&list, "text-larger").run, Run::TextSize(1));
        assert_eq!(find(&list, "text-medium").run, Run::TextSize(0));
        assert_eq!(find(&list, "library-notes").run, Run::Library("notes"));
        assert_eq!(find(&list, "check-updates").run, Run::CheckUpdates);
        assert_eq!(find(&list, "back").run, page("back"));
        assert_eq!(find(&list, "guide").run, Run::Click("guide-btn"));
        assert_eq!(find(&list, "report-problem").run, page("report-problem"));
    }

    /// Enter on "quote" opens Check a quote…, not Copy chapter as…, which has
    /// the word for its Markdown quote.
    #[test]
    fn quote_lists_check_a_quote_first() {
        let list = commands(&john_3());
        let found: Vec<&str> = list
            .iter()
            .filter(|c| command_matches(c, &words_of("quote")))
            .map(|c| c.id.as_str())
            .collect();
        assert_eq!(found, ["check-quotation", "copy-chapter-as"]);
    }

    /// Check a quote… is found by what a reader would call it, and can
    /// always run: it needs no selection, and no chapter.
    #[test]
    fn check_a_quote_is_found_by_its_words() {
        for typed in [
            "check",
            "quotation",
            "verify",
            "quote",
            "compare",
            "paste",
            "sermon",
        ] {
            let found = shown(&Query::parse(typed), commands(&PaletteState::default()));
            let check = found
                .iter()
                .find(|c| c.id == "check-quotation")
                .unwrap_or_else(|| panic!("{typed}"));
            assert_eq!(check.label, "Check a quote…");
            assert_eq!(check.reason, None);
            assert_eq!(check.key, "");
            assert_eq!(check.run, page("check-quotation"));
        }
    }

    /// Export notes… and Export data… keep their labels, words, reasons and
    /// place, between Open Library: Notes and Import data…; and each runs
    /// its own action directly (`page::run_command`), not ☰'s chooser.
    #[test]
    fn the_exports_are_unchanged_and_skip_the_chooser() {
        let shown = |state: &PaletteState| -> Vec<(String, String, String, Option<&str>)> {
            let list = commands(state);
            let at = list
                .iter()
                .position(|c| c.id == "library-notes")
                .expect("Open Library: Notes");
            list[at..at + 4]
                .iter()
                .map(|c| (c.id.clone(), c.label.clone(), c.words.clone(), c.reason))
                .collect()
        };
        let row = |id: &str, label: &str, words: &str, reason: Option<&'static str>| {
            (id.to_string(), label.to_string(), words.to_string(), reason)
        };
        assert_eq!(
            shown(&john_3()),
            [
                row("library-notes", "Open Library: Notes", "", None),
                row(
                    "export-notes",
                    "Export notes…",
                    "markdown file",
                    Some("There are no notes yet")
                ),
                row("export-data", "Export data…", "backup save file", None),
                row("import-data", "Import data…", "restore backup file", None),
            ]
        );
        let busy = PaletteState {
            notes: true,
            export_busy: true,
            import_busy: true,
            ..john_3()
        };
        let busy_now = Some("Busy with an export or import");
        assert_eq!(
            shown(&busy)[1..],
            [
                row("export-notes", "Export notes…", "markdown file", None),
                row("export-data", "Export data…", "backup save file", busy_now),
                row(
                    "import-data",
                    "Import data…",
                    "restore backup file",
                    busy_now
                ),
            ]
        );
        let list = commands(&john_3());
        assert_eq!(find(&list, "export-notes").run, page("export-notes"));
        assert_eq!(find(&list, "export-data").run, page("export-data"));
        for id in ["export-notes", "export-data"] {
            let c = find(&list, id);
            assert_eq!((c.key.as_str(), c.keys), ("", ""), "{id}");
        }
    }

    #[test]
    fn folding_drops_case_and_accents() {
        assert_eq!(fold_word("Thème"), "theme");
        assert_eq!(fold_word("ÉLAN Ångström"), "elan angstrom");
        assert_eq!(
            words_of("Theme: Classic Dark"),
            ["theme", "classic", "dark"]
        );
        assert_eq!(words_of("Export notes…"), ["export", "notes"]);
        assert_eq!(words_of("  --  "), Vec::<String>::new());
        assert_eq!(words_of("Ψαλμός 23"), ["ψαλμος", "23"]);
    }

    #[test]
    fn words_match_as_prefixes_in_any_order() {
        let list = commands(&john_3());
        let matching = |typed: &str| {
            labels(&shown(&query(typed), list.clone()))
                .into_iter()
                .map(str::to_string)
                .collect::<Vec<_>>()
        };
        // Notes beside the text's "In reading mode" too, after it.
        let reading = ["Reading mode", "Notes beside the text: In reading mode"];
        assert_eq!(matching("rea mo"), reading);
        assert_eq!(matching("mo rea"), reading);
        assert_eq!(matching("READING"), reading);
        assert_eq!(matching("theme ma"), ["Theme: Matrix"]);
        assert_eq!(matching("thème ma"), ["Theme: Matrix"]);
        assert_eq!(matching("translation berean"), ["Translation: BSB"]);
        assert_eq!(matching("next ch"), ["Next chapter"]);
        assert_eq!(matching("eading"), Vec::<String>::new());
        assert_eq!(matching("---"), Vec::<String>::new());
    }

    #[test]
    fn the_box_reads_as_commands_suggestions_or_words() {
        assert_eq!(
            query("  "),
            Query {
                empty: true,
                commands_only: false,
                words: vec![]
            }
        );
        assert_eq!(
            query(" > Theme ma "),
            Query {
                empty: false,
                commands_only: true,
                words: vec!["theme".into(), "ma".into()]
            }
        );
        assert!(query("john 3").searches());
        assert!(!query(">john").searches());
        assert!(!query("\u{feff} ").searches());

        let list = commands(&john_3());
        assert_eq!(shown(&query(">"), list.clone()).len(), list.len());
        assert_eq!(
            labels(&shown(&query(""), list.clone())),
            [
                "Compare on",
                "Reading mode",
                "Random chapter",
                "Copy chapter",
                "Export notes…"
            ]
        );
        assert_eq!(
            labels(&shown(&query(">theme ma"), list.clone())),
            ["Theme: Matrix"]
        );
        assert!(shown(&query(">nothing like this"), list).is_empty());
    }
}
