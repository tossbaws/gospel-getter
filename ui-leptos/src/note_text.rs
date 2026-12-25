//! The note editor's rules and words: how long a note may be, when Save can
//! save, what the length line says, whether a note has changed, and whose
//! other notes it lists; and its drafts: which draft is whose, which are
//! kept and for how long, when one is offered back, which of them the
//! Library lists and what bringing one back does. Kept free of the DOM so
//! it is tested natively (`cargo test`).

use serde::{Deserialize, Serialize};

use crate::text::thousands;

/// The verses a note is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Passage {
    pub book_id: i64,
    pub chapter: i64,
    pub start: i64,
    pub end: i64,
}

/// Whether the other notes the card listed for `listed` go in the editor,
/// open on `editing` (`None`: it's closed) and `keeping` a finding or not:
/// only while it's open, not keeping (a kept finding's verse has its own),
/// and only for its own passage, never another's the card listed meanwhile
/// (C2-01).
pub fn lists_others(editing: Option<&Passage>, keeping: bool, listed: &Passage) -> bool {
    !keeping && editing == Some(listed)
}

/// The longest note, in characters (code points), as the backend allows.
pub const MAX_CHARS: u64 = 10_000;

/// The length line appears this close to the limit.
const WARN_WITHIN: u64 = 500;

/// A note's length: its characters (code points) once trimmed.
pub fn length(text: &str) -> u64 {
    text.trim().chars().count() as u64
}

/// Whether Save can save `text`: something to save, not too long, and
/// nothing under way.
pub fn can_save(text: &str, busy: bool) -> bool {
    let length = length(text);
    !busy && length > 0 && length <= MAX_CHARS
}

/// What the length line says: nothing until near the limit, then how many
/// of how many, then why it's too long.
pub fn length_line(text: &str) -> String {
    let length = length(text);
    if length > MAX_CHARS {
        format!(
            "{} characters: a note can hold up to {}.",
            thousands(length),
            thousands(MAX_CHARS)
        )
    } else if length > MAX_CHARS - WARN_WITHIN {
        format!(
            "{} of {} characters",
            thousands(length),
            thousands(MAX_CHARS)
        )
    } else {
        String::new()
    }
}

/// Whether the text differs from what the editor opened with (spaces at
/// either end don't count).
pub fn changed(text: &str, initial: &str) -> bool {
    text.trim() != initial.trim()
}

/// Said when another note is asked to open while the editor holds text the
/// reader hasn't saved (or is saving it): the open note stays as it is.
pub const STILL_WRITING: &str =
    "You\u{2019}re still writing a note: save it or close it before opening another.";

// ---- Drafts (R16): what's being typed is kept on this computer, in local
// storage, until it's saved or discarded, and offered back when that note,
// or a new note on that passage, is opened again. Never in a backup (it's
// none of the saved settings, `preferences`) or the notes export.

/// The local storage key every draft is kept under, as one list.
pub const DRAFTS_KEY: &str = "gospel-getter-note-drafts";

/// Where what [`DRAFTS_KEY`] held is moved when it can't be read as
/// drafts, before a draft is kept in its place: one slot, the latest
/// moved. Never read back by the app; it's there so no text a reader typed
/// is ever thrown away unseen.
pub const UNREADABLE_DRAFTS_KEY: &str = "gospel-getter-note-drafts-unreadable";

/// How long after the last key the text is kept as a draft, in
/// milliseconds (and at once when the text box loses focus, the window is
/// hidden or left, or the editor closes keeping it).
pub const DRAFT_DELAY_MS: i32 = 500;

/// The most drafts kept: the oldest go first.
pub const MAX_DRAFTS: usize = 20;

/// How long a draft is kept, in days.
pub const DRAFT_DAYS: f64 = 30.0;

const DAY_MS: f64 = 24.0 * 60.0 * 60.0 * 1000.0;

/// Whether a draft kept at `at` is still kept at `now`: within
/// [`DRAFT_DAYS`] of it. A draft kept "in the future", by a clock since put
/// back, counts as just kept (no time has passed since), so it isn't lost
/// to the clock; it ages from when the clock catches up with it.
fn within_days(at: f64, now: f64) -> bool {
    (now - at).max(0.0) <= DRAFT_DAYS * DAY_MS
}

/// The verses a draft is on: a note's own, or a new note's. Any
/// translation's: a note belongs to none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftPassage {
    pub book: i64,
    pub chapter: i64,
    pub start: i64,
    pub end: i64,
}

/// Whose a draft is: note `id`'s (an edit), or a new note's on a passage.
pub fn draft_key(note_id: Option<i64>, passage: DraftPassage) -> String {
    match note_id {
        Some(id) => format!("note:{id}"),
        None => format!(
            "new:{}:{}:{}-{}",
            passage.book, passage.chapter, passage.start, passage.end
        ),
    }
}

/// The note a draft key is an edit of, if it is one.
fn note_of(key: &str) -> Option<i64> {
    key.strip_prefix("note:")?.parse().ok()
}

/// One draft: whose it is, its verses, its text as typed, and when it was
/// kept (milliseconds since the epoch, as `Date.now()`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Draft {
    pub key: String,
    pub passage: DraftPassage,
    pub text: String,
    pub at: f64,
}

/// The saved note a draft may be an edit of: the verses it's on, and what
/// it says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Saved<'a> {
    pub passage: DraftPassage,
    pub text: &'a str,
}

impl Draft {
    /// The saved note this is an edit of, by its id; `None` for a new
    /// note's draft.
    pub fn edits_note(&self) -> Option<i64> {
        note_of(&self.key)
    }

    /// Whether there's something to go on with: kept within [`DRAFT_DAYS`]
    /// of `now` (or in the future, see `within_days`), on the verses the
    /// note is on, its text something other than what's saved. The one rule
    /// for offering a draft in the editor ([`Drafts::offer`]) and for
    /// listing it in the Library ([`Drafts::listed`]), so the Library never
    /// lists one the editor would open without.
    fn continues(&self, saved: Saved<'_>, now: f64) -> bool {
        self.passage == saved.passage
            && within_days(self.at, now)
            && worth_keeping(&self.text, saved.text)
    }
}

/// What bringing a discarded draft back did ([`Drafts::put_back`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PutBack {
    Back,
    /// Something has been typed on the same note since: that draft stays,
    /// and the discarded one isn't kept.
    NewerKept,
}

/// Every draft, oldest first: what local storage holds under
/// [`DRAFTS_KEY`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Drafts {
    pub drafts: Vec<Draft>,
}

/// Whether text typed is worth keeping as a draft: something, and not
/// what the editor opened with.
pub fn worth_keeping(text: &str, initial: &str) -> bool {
    !text.trim().is_empty() && changed(text, initial)
}

impl Drafts {
    /// Drops the drafts older than [`DRAFT_DAYS`], then all but the newest
    /// [`MAX_DRAFTS`]. A draft kept in the future, by a clock since put
    /// back, stays (see `within_days`): like any other, it goes once the
    /// clock says it's older than that, or it's one too many. Whether any
    /// went.
    pub fn prune(&mut self, now: f64) -> bool {
        let before = self.drafts.len();
        self.drafts.retain(|d| within_days(d.at, now));
        self.drafts.sort_by(|a, b| a.at.total_cmp(&b.at));
        let over = self.drafts.len().saturating_sub(MAX_DRAFTS);
        self.drafts.drain(..over);
        self.drafts.len() != before
    }

    /// Keeps `draft`, in place of any draft of the same key.
    pub fn put(&mut self, draft: Draft) {
        self.remove(&draft.key);
        let now = draft.at;
        self.drafts.push(draft);
        self.prune(now);
    }

    /// Forgets the draft `key`. Whether there was one.
    pub fn remove(&mut self, key: &str) -> bool {
        let before = self.drafts.len();
        self.drafts.retain(|d| d.key != key);
        self.drafts.len() != before
    }

    /// Forgets the draft `key`, and gives it back, for its Undo.
    pub fn take(&mut self, key: &str) -> Option<Draft> {
        let index = self.drafts.iter().position(|d| d.key == key)?;
        Some(self.drafts.remove(index))
    }

    /// Keeps `draft`, discarded a moment ago, as it was, unless a newer one
    /// has its key. Not [`Self::put`], which drops the oldest past
    /// [`MAX_DRAFTS`]: if one has been kept since the Discard, that could be
    /// another note's draft, or this very one just as the reader is told
    /// it's back. The limit holds again from the next [`Self::prune`].
    pub fn put_back(&mut self, draft: Draft) -> PutBack {
        if self.drafts.iter().any(|d| d.key == draft.key) {
            return PutBack::NewerKept;
        }
        self.drafts.push(draft);
        self.drafts.sort_by(|a, b| a.at.total_cmp(&b.at));
        PutBack::Back
    }

    /// The drafts the Library lists, newest first: those the editor would
    /// offer (`Draft::continues`). `saved` finds a note by its id; one it
    /// doesn't find has no draft to list, so with the notes not loaded only
    /// new notes' drafts are.
    pub fn listed<'a>(&self, saved: impl Fn(i64) -> Option<Saved<'a>>, now: f64) -> Vec<&Draft> {
        let mut listed: Vec<&Draft> = self
            .drafts
            .iter()
            .filter(|d| {
                let of = match d.edits_note() {
                    Some(id) => saved(id),
                    None => (d.key == draft_key(None, d.passage)).then_some(Saved {
                        passage: d.passage,
                        text: "",
                    }),
                };
                of.is_some_and(|of| d.continues(of, now))
            })
            .collect();
        listed.sort_by(|a, b| b.at.total_cmp(&a.at));
        listed
    }

    /// Forgets the drafts of notes that aren't among `ids` (every note
    /// there is): a note deleted takes its draft with it. Whether any went.
    pub fn keep_notes(&mut self, ids: &[i64]) -> bool {
        let before = self.drafts.len();
        self.drafts
            .retain(|d| note_of(&d.key).is_none_or(|id| ids.contains(&id)));
        self.drafts.len() != before
    }

    /// The drafts that are edits of saved notes, kept within
    /// [`DRAFT_DAYS`] of `now` (or in the future, see `within_days`), in
    /// Bible order: what replacing every note would lose, since a draft
    /// follows its note's id and the replaced notes come back under new
    /// ones. New notes' drafts follow their verses, and stay.
    pub fn edits(&self, now: f64) -> Vec<&Draft> {
        let mut edits: Vec<&Draft> = self
            .drafts
            .iter()
            .filter(|d| note_of(&d.key).is_some() && within_days(d.at, now))
            .collect();
        edits.sort_by_key(|d| {
            (
                d.passage.book,
                d.passage.chapter,
                d.passage.start,
                d.passage.end,
            )
        });
        edits
    }

    /// The draft to offer when the editor opens with `key` on `passage`,
    /// the note saying `saved` (nothing, for a new note): one kept within
    /// [`DRAFT_DAYS`] (or in the future, see `within_days`) on the same
    /// verses, whose text is something other than what's saved.
    pub fn offer(&self, key: &str, passage: DraftPassage, saved: &str, now: f64) -> Option<&Draft> {
        let saved = Saved {
            passage,
            text: saved,
        };
        self.drafts
            .iter()
            .find(|d| d.key == key && d.continues(saved, now))
    }
}

/// How long ago something was, in words: "a moment ago", "5 minutes
/// ago", "2 hours ago", "yesterday", "3 days ago". Time to come (a clock
/// since put back) is no time: "a moment ago".
pub fn ago(elapsed_ms: f64) -> String {
    let minutes = (elapsed_ms.max(0.0) / 60_000.0).floor() as u64;
    let hours = minutes / 60;
    let days = hours / 24;
    match (minutes, hours, days) {
        (0, _, _) => "a moment ago".to_string(),
        (1, _, _) => "a minute ago".to_string(),
        (m, 0, _) => format!("{m} minutes ago"),
        (_, 1, _) => "an hour ago".to_string(),
        (_, h, 0) => format!("{h} hours ago"),
        (_, _, 1) => "yesterday".to_string(),
        (_, _, d) => format!("{} days ago", thousands(d)),
    }
}

/// What the editor says when it opens with a draft to offer, kept at `at`.
pub fn draft_offer(at: f64, now: f64) -> String {
    format!("You have unsaved text from {}.", ago(now - at))
}

/// Said in the open editor when what's typed couldn't be kept as a draft
/// (local storage full, or refusing): the text is only in the editor.
pub const NOT_KEPT: &str = "This text couldn\u{2019}t be kept for later on this computer. Save the note, or copy the text before you close it.";

/// What's said once Copy text has copied the editor's text.
pub const TEXT_COPIED: &str = "Copied your text.";

/// What's said when Copy text couldn't, with why.
pub fn copy_text_failed(error: &str) -> String {
    format!("Couldn\u{2019}t copy the text: {error}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const EDITING: Passage = Passage {
        book_id: 43,
        chapter: 3,
        start: 16,
        end: 16,
    };

    #[test]
    fn the_editor_lists_only_its_own_passages_other_notes() {
        assert!(lists_others(Some(&EDITING), false, &EDITING));
        let romans_8_28 = Passage {
            book_id: 45,
            chapter: 8,
            start: 28,
            end: 28,
        };
        assert!(!lists_others(Some(&EDITING), false, &romans_8_28));
        // Any one part of the passage differing makes it another's.
        for other in [
            Passage {
                book_id: 44,
                ..EDITING
            },
            Passage {
                chapter: 4,
                ..EDITING
            },
            Passage {
                start: 15,
                ..EDITING
            },
            Passage { end: 17, ..EDITING },
        ] {
            assert!(!lists_others(Some(&EDITING), false, &other), "{other:?}");
        }
    }

    #[test]
    fn a_closed_or_keeping_editor_lists_no_other_notes() {
        assert!(!lists_others(None, false, &EDITING));
        assert!(!lists_others(Some(&EDITING), true, &EDITING));
    }

    #[test]
    fn length_counts_characters_once_trimmed() {
        assert_eq!(length("  abc \n"), 3);
        assert_eq!(length("ε͂ν ἀρχῇ"), 8);
        assert_eq!(length("😀😀"), 2, "code points, not UTF-16 units");
    }

    #[test]
    fn save_needs_text_within_the_limit_and_nothing_under_way() {
        assert!(!can_save("", false));
        assert!(!can_save("   \n ", false), "whitespace is nothing to save");
        assert!(can_save(" a ", false));
        assert!(!can_save("a", true));
        assert!(can_save(&"x".repeat(10_000), false));
        assert!(!can_save(&"x".repeat(10_001), false));
    }

    #[test]
    fn the_length_line_near_and_over_the_limit() {
        assert_eq!(length_line("short"), "");
        assert_eq!(length_line(&"x".repeat(9_500)), "");
        assert_eq!(
            length_line(&"x".repeat(9_501)),
            "9,501 of 10,000 characters"
        );
        assert_eq!(
            length_line(&"x".repeat(10_001)),
            "10,001 characters: a note can hold up to 10,000."
        );
    }

    #[test]
    fn changed_ignores_spaces_at_the_ends() {
        assert!(!changed("  same ", "same"));
        assert!(changed("same.", "same"));
        assert!(changed("draft", ""));
        assert!(!changed("   ", ""));
    }

    const NOW: f64 = 1_800_000_000_000.0;
    const JOHN_3_16: DraftPassage = DraftPassage {
        book: 43,
        chapter: 3,
        start: 16,
        end: 18,
    };

    fn draft(key: &str, text: &str, at: f64) -> Draft {
        Draft {
            key: key.to_string(),
            passage: JOHN_3_16,
            text: text.to_string(),
            at,
        }
    }

    #[test]
    fn a_draft_is_an_edit_s_by_its_note_or_a_new_note_s_by_its_verses() {
        assert_eq!(draft_key(Some(12), JOHN_3_16), "note:12");
        assert_eq!(draft_key(None, JOHN_3_16), "new:43:3:16-18");
        let one = DraftPassage {
            end: 16,
            ..JOHN_3_16
        };
        assert_ne!(draft_key(None, one), draft_key(None, JOHN_3_16));
        assert_eq!(note_of("note:12"), Some(12));
        assert_eq!(note_of("new:43:3:16-18"), None);
    }

    #[test]
    fn a_draft_is_kept_only_when_something_was_typed_that_is_not_saved() {
        assert!(worth_keeping("Loved.", ""));
        assert!(worth_keeping("Loved, all.", "Loved."));
        assert!(
            !worth_keeping("  Loved. ", "Loved."),
            "spaces at the ends don't count"
        );
        assert!(!worth_keeping(" \n ", ""));
        assert!(
            !worth_keeping("", "Loved."),
            "a note emptied can't be saved either"
        );
    }

    #[test]
    fn one_draft_per_key_the_newest() {
        let mut drafts = Drafts::default();
        drafts.put(draft("note:1", "first", NOW - 2000.0));
        drafts.put(draft("new:43:3:16-18", "other", NOW - 1000.0));
        drafts.put(draft("note:1", "second", NOW));
        assert_eq!(drafts.drafts.len(), 2);
        assert_eq!(
            drafts
                .offer("note:1", JOHN_3_16, "", NOW)
                .map(|d| d.text.as_str()),
            Some("second")
        );
        assert!(drafts.remove("note:1"));
        assert!(!drafts.remove("note:1"));
        assert_eq!(drafts.offer("note:1", JOHN_3_16, "", NOW), None);
    }

    #[test]
    fn drafts_older_than_30_days_go_and_at_most_20_are_kept() {
        let mut drafts = Drafts::default();
        drafts
            .drafts
            .push(draft("note:1", "old", NOW - 30.0 * DAY_MS - 1.0));
        drafts
            .drafts
            .push(draft("note:2", "just in", NOW - 30.0 * DAY_MS));
        assert!(drafts.prune(NOW));
        assert_eq!(
            drafts
                .drafts
                .iter()
                .map(|d| d.key.as_str())
                .collect::<Vec<_>>(),
            ["note:2"]
        );
        assert!(!drafts.prune(NOW));

        let mut drafts = Drafts::default();
        for i in 0..25 {
            drafts.put(draft(
                &format!("note:{i}"),
                "text",
                NOW - 25_000.0 + f64::from(i) * 1000.0,
            ));
        }
        assert_eq!(drafts.drafts.len(), MAX_DRAFTS);
        assert_eq!(drafts.drafts[0].key, "note:5", "the oldest went first");
        assert_eq!(drafts.drafts[MAX_DRAFTS - 1].key, "note:24");
    }

    #[test]
    fn a_draft_is_offered_only_on_its_verses_within_30_days_and_unlike_what_is_saved() {
        let mut drafts = Drafts::default();
        drafts.put(draft("note:7", "Loved, all of it.", NOW - 5.0 * 60_000.0));
        let offered = |saved: &str, passage: DraftPassage, now: f64| {
            drafts
                .offer("note:7", passage, saved, now)
                .map(|d| d.text.clone())
        };
        assert_eq!(
            offered("Loved.", JOHN_3_16, NOW).as_deref(),
            Some("Loved, all of it.")
        );
        assert_eq!(
            offered("Loved, all of it. ", JOHN_3_16, NOW),
            None,
            "what's saved already"
        );
        // A note of that id on other verses is another note.
        let other = DraftPassage {
            book: 45,
            ..JOHN_3_16
        };
        assert_eq!(offered("Loved.", other, NOW), None);
        assert_eq!(offered("Loved.", JOHN_3_16, NOW + 31.0 * DAY_MS), None);
        assert_eq!(drafts.offer("note:8", JOHN_3_16, "", NOW), None);
    }

    /// AUD-04: a draft kept while the clock was ahead isn't lost when the
    /// clock is put back. It's kept, offered as just kept, and ages from
    /// then as any other; the limits still hold.
    #[test]
    fn a_draft_from_a_clock_since_put_back_is_kept_and_offered() {
        let ahead = NOW + 10.0 * 60_000.0;
        let mut drafts = Drafts::default();
        drafts.put(draft("note:3", "from a clock ahead", ahead));
        assert!(!drafts.prune(NOW), "kept, not dropped");
        assert_eq!(drafts.drafts.len(), 1);
        let offered = drafts.offer("note:3", JOHN_3_16, "", NOW).cloned();
        assert_eq!(
            offered.as_ref().map(|d| d.text.as_str()),
            Some("from a clock ahead"),
            "and offered"
        );
        assert_eq!(
            offered.map(|d| draft_offer(d.at, NOW)).as_deref(),
            Some("You have unsaved text from a moment ago."),
            "no time has passed"
        );

        // Once the clock has caught up, it ages as any other.
        let later = ahead + DRAFT_DAYS * DAY_MS;
        assert!(drafts.offer("note:3", JOHN_3_16, "", later).is_some());
        assert!(!drafts.prune(later));
        assert!(drafts.offer("note:3", JOHN_3_16, "", later + 1.0).is_none());
        assert!(drafts.prune(later + 1.0), "too old by then");
        assert!(drafts.drafts.is_empty());

        // The most kept still holds, the ones ahead counted as the newest.
        let mut drafts = Drafts::default();
        for i in 0..MAX_DRAFTS {
            drafts.put(draft(&format!("note:{i}"), "text", NOW - 1000.0));
        }
        drafts.put(draft("note:ahead", "text", ahead));
        assert_eq!(drafts.drafts.len(), MAX_DRAFTS);
        assert!(drafts.drafts.iter().any(|d| d.key == "note:ahead"));
    }

    #[test]
    fn a_deleted_note_takes_its_draft_with_it() {
        let mut drafts = Drafts::default();
        drafts.put(draft("note:1", "a", NOW));
        drafts.put(draft("note:2", "b", NOW));
        drafts.put(draft("new:43:3:16-18", "c", NOW));
        assert!(drafts.keep_notes(&[2, 3]));
        assert_eq!(
            drafts
                .drafts
                .iter()
                .map(|d| d.key.as_str())
                .collect::<Vec<_>>(),
            ["note:2", "new:43:3:16-18"]
        );
        assert!(!drafts.keep_notes(&[2]));
    }

    /// The edits of saved notes are what replacing every note would
    /// lose; new notes' drafts aren't among them, nor drafts too old to be
    /// offered. In Bible order, two notes on one verse each counted.
    #[test]
    fn the_edits_of_saved_notes_are_listed_in_bible_order() {
        let mut drafts = Drafts::default();
        let romans = DraftPassage {
            book: 45,
            chapter: 8,
            start: 28,
            end: 28,
        };
        drafts.put(Draft {
            passage: romans,
            ..draft("note:9", "later in the Bible", NOW - 3000.0)
        });
        drafts.put(draft("note:2", "first note on John 3", NOW - 2000.0));
        drafts.put(draft("note:4", "second note on John 3", NOW - 1000.0));
        drafts.put(draft("new:43:3:16-18", "a new note", NOW));
        drafts
            .drafts
            .push(draft("note:5", "too old", NOW - 30.0 * DAY_MS - 1.0));
        let edits: Vec<(&str, &str)> = drafts
            .edits(NOW)
            .iter()
            .map(|d| (d.key.as_str(), d.text.as_str()))
            .collect();
        assert_eq!(
            edits,
            [
                ("note:2", "first note on John 3"),
                ("note:4", "second note on John 3"),
                ("note:9", "later in the Bible"),
            ]
        );
        assert!(Drafts::default().edits(NOW).is_empty());
    }

    fn listed_keys<'a>(drafts: &Drafts, saved: impl Fn(i64) -> Option<Saved<'a>>) -> Vec<&str> {
        drafts
            .listed(saved, NOW)
            .iter()
            .map(|d| d.key.as_str())
            .collect()
    }

    #[test]
    fn the_library_lists_what_the_editor_would_offer_newest_first() {
        let mut drafts = Drafts::default();
        drafts.put(draft("new:43:3:16-18", "a new note", NOW - 2000.0));
        drafts.put(draft("note:2", "Loved. ", NOW - 1000.0));
        drafts.put(draft("note:3", "of a note on other verses", NOW));
        drafts.put(draft("note:9", "of a note that's gone", NOW));
        drafts.put(draft("note:4", "from a clock ahead", NOW + 60_000.0));
        drafts
            .drafts
            .push(draft("note:5", "too old", NOW - 30.0 * DAY_MS - 1.0));
        drafts
            .drafts
            .push(draft("note:1", "just in", NOW - 30.0 * DAY_MS));
        let saved = |id: i64| {
            let on = |passage, text| Some(Saved { passage, text });
            match id {
                1 | 2 | 4 | 5 => on(JOHN_3_16, "Loved."),
                3 => on(
                    DraftPassage {
                        chapter: 4,
                        ..JOHN_3_16
                    },
                    "Loved.",
                ),
                _ => None,
            }
        };
        assert_eq!(
            listed_keys(&drafts, saved),
            ["note:4", "new:43:3:16-18", "note:1"]
        );
        // The same rule as the offer's, draft by draft.
        for d in &drafts.drafts {
            let of = match d.edits_note() {
                Some(id) => saved(id),
                None => Some(Saved {
                    passage: d.passage,
                    text: "",
                }),
            };
            let offered =
                of.is_some_and(|of| drafts.offer(&d.key, of.passage, of.text, NOW).is_some());
            assert_eq!(
                offered,
                listed_keys(&drafts, saved).contains(&d.key.as_str()),
                "{}",
                d.key
            );
        }
    }

    #[test]
    fn with_the_notes_not_loaded_only_new_notes_drafts_are_listed() {
        let mut drafts = Drafts::default();
        drafts.put(draft("note:1", "an edit", NOW));
        drafts.put(draft("new:43:3:16-18", "a new note", NOW));
        assert_eq!(listed_keys(&drafts, |_| None), ["new:43:3:16-18"]);
        assert!(listed_keys(&Drafts::default(), |_| None).is_empty());
    }

    #[test]
    fn a_discarded_draft_comes_back_as_it_was() {
        let mut drafts = Drafts::default();
        drafts.put(draft("note:1", "older", NOW - 2.0 * DAY_MS));
        drafts.put(draft("new:43:3:16-18", "discarded", NOW - DAY_MS));
        drafts.put(draft("note:2", "newer", NOW));
        let before = drafts.clone();
        let gone = drafts.take("new:43:3:16-18").expect("it was kept");
        assert_eq!(drafts.take("new:43:3:16-18"), None);
        assert_eq!(drafts.drafts.len(), 2);
        assert_eq!(drafts.put_back(gone), PutBack::Back);
        assert_eq!(drafts, before, "its verses, text, time and place");
    }

    #[test]
    fn a_newer_draft_of_the_same_note_stays() {
        let mut drafts = Drafts::default();
        drafts.put(draft("note:1", "typed since", NOW));
        let kept = drafts.clone();
        let gone = draft("note:1", "discarded", NOW - 1000.0);
        assert_eq!(drafts.put_back(gone), PutBack::NewerKept);
        assert_eq!(drafts, kept);
    }

    /// The discarded one was the oldest of 20, and another was kept before
    /// Undo: `put` would drop one of them, by its time or by the limit.
    #[test]
    fn putting_a_draft_back_drops_no_other() {
        let mut drafts = Drafts::default();
        let gone = draft("note:99", "discarded", NOW - 29.0 * DAY_MS);
        for i in 0..MAX_DRAFTS {
            drafts.put(draft(&format!("note:{i}"), "text", NOW));
        }
        assert_eq!(drafts.put_back(gone), PutBack::Back);
        assert_eq!(drafts.drafts.len(), MAX_DRAFTS + 1);
        assert_eq!(drafts.drafts[0].key, "note:99");
        assert!(drafts.prune(NOW), "the limit holds from the next change");
        assert_eq!(drafts.drafts.len(), MAX_DRAFTS);
    }

    /// The editor's words when a draft can't be kept, and Copy text's.
    #[test]
    fn a_draft_not_kept_says_so_and_copy_text_says_how_it_went() {
        assert_eq!(
            NOT_KEPT,
            "This text couldn\u{2019}t be kept for later on this computer. Save the note, or copy the text before you close it."
        );
        assert_eq!(TEXT_COPIED, "Copied your text.");
        assert_eq!(
            copy_text_failed("The request is not allowed"),
            "Couldn\u{2019}t copy the text: The request is not allowed"
        );
        assert_ne!(UNREADABLE_DRAFTS_KEY, DRAFTS_KEY);
    }

    #[test]
    fn the_offer_says_how_long_ago_in_words() {
        assert_eq!(ago(-5.0), "a moment ago");
        assert_eq!(ago(59_999.0), "a moment ago");
        assert_eq!(ago(60_000.0), "a minute ago");
        assert_eq!(ago(5.0 * 60_000.0), "5 minutes ago");
        assert_eq!(ago(60.0 * 60_000.0), "an hour ago");
        assert_eq!(ago(23.0 * 3_600_000.0), "23 hours ago");
        assert_eq!(ago(DAY_MS), "yesterday");
        assert_eq!(ago(3.5 * DAY_MS), "3 days ago");
        assert_eq!(
            draft_offer(NOW - 5.0 * 60_000.0, NOW),
            "You have unsaved text from 5 minutes ago."
        );
    }
}
