//! The search box's words and rules (`search`), free of the DOM so they are
//! tested natively (`cargo test`): its status sentences, which option is
//! active as the reader types and moves, Show more's next page and label,
//! and a verse's text split at the words the search matched (the backend
//! says where they are: `marks`, the one rule for which words those are,
//! beside the search's own).

/// The empty box says what it takes, words in quotes (a phrase) among it.
pub const HINT: &str = "Type words to search (\"in quotes\" for an exact phrase), a reference to go there, or > for a command.";

/// A reference was found: Enter goes there.
pub const GO_THERE: &str = "Press Enter to go there.";

/// ">" and words no command has.
pub const NO_COMMANDS: &str = "No commands match.";

/// The search failed, with why.
pub fn failed(error: &str) -> String {
    format!("Search failed: {error}")
}

/// A command that can't run now, chosen: what it is and why not.
pub fn cannot_run(label: &str, reason: &str) -> String {
    format!("{label}: {reason}.")
}

/// `n` as `toLocaleString('en')` writes a count: "12,345".
pub fn thousands(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(d);
    }
    if n < 0 { format!("-{out}") } else { out }
}

/// The status line for a page of verses: how many verses in `code`
/// (the translation searched, any case) have every term, and how many are
/// shown so far if not all. With `book` (the book being read and how many
/// of them are in it, when it has any), it says so, or that they all are.
/// With `go_to` (a book typed by name alone: its first chapter's reference),
/// Enter goes there first, and it says so.
pub fn verses_status(
    total: i64,
    shown: i64,
    code: &str,
    terms: &[String],
    book: Option<(&str, i64)>,
    go_to: Option<&str>,
) -> String {
    let code = code.to_uppercase();
    let go_to = go_to.map(|reference| format!("Press Enter to go to {reference}"));
    if total == 0 {
        let none = format!(
            "No verses in the {code} contain all of: {}.",
            terms.join(", ")
        );
        return match go_to {
            Some(go_to) => format!("{go_to}. {none}"),
            None => none,
        };
    }
    let count = if total == 1 {
        "1 verse".to_string()
    } else {
        format!("{} verses", thousands(total))
    };
    let in_book = match book {
        Some((name, 1)) if total == 1 => format!(", in {name}"),
        Some((name, n)) if n == total => format!(", all in {name}"),
        Some((name, n)) => format!(", {} in {name}", thousands(n)),
        None => String::new(),
    };
    let showing = if shown < total {
        format!(", showing {}", thousands(shown))
    } else {
        String::new()
    };
    let verses = format!("{count} in the {code}{in_book}{showing}");
    match go_to {
        Some(go_to) => format!("{go_to}, or ↓ for the {verses}."),
        None => format!("{verses}."),
    }
}

/// [`verses_status`], saying too, when what was typed had more words than
/// a search matches on (`only_first`, how many it did), that only those
/// were searched for, and which: a search for fewer words can find verses
/// without the rest, so the count never passes for a match of them all.
/// With no verses, the terms are named already.
pub fn search_status(
    total: i64,
    shown: i64,
    code: &str,
    terms: &[String],
    book: Option<(&str, i64)>,
    go_to: Option<&str>,
    only_first: Option<usize>,
) -> String {
    let status = verses_status(total, shown, code, terms, book, go_to);
    match only_first {
        None => status,
        Some(n) if total == 0 => {
            format!("{status} Only those first {n} words were searched for.")
        }
        Some(n) => format!(
            "{status} Only the first {n} words were searched for: {}.",
            terms.join(", ")
        ),
    }
}

/// Said instead of searching when a phrase in quotes would be cut short:
/// one search checks up to `max_words` words.
pub fn phrase_too_long(max_words: usize) -> String {
    format!(
        "A search checks up to {max_words} words, so this phrase would be cut short. Try a shorter phrase, or fewer words around it."
    )
}

/// Where Show more starts, if there are more verses than shown: the page
/// of `count` verses at `offset` of `total`.
pub fn more_from(offset: i64, count: usize, total: i64) -> Option<i64> {
    let next = offset + count as i64;
    (next < total).then_some(next)
}

/// Show more's label, its accessible name too, once `shown` of `total`
/// verses are: how many the next page holds (pages of `page_size`), and of
/// how many, as the status line writes counts: "Show 50 more (of 1,234)".
pub fn more_label(shown: i64, page_size: i64, total: i64) -> String {
    format!(
        "Show {} more (of {})",
        thousands(page_size.min(total - shown)),
        thousands(total)
    )
}

/// The heading over the matches when none are in the book being read.
pub const VERSES: &str = "Verses";

/// The heading over the matches in the book being read, `total` of them.
pub fn book_heading(name: &str, total: i64) -> String {
    format!("In {name} ({})", thousands(total))
}

/// The heading over the matches in every other book, `total` of them.
pub fn rest_heading(total: i64) -> String {
    format!("Rest of the Bible ({})", thousands(total))
}

/// [`more_label`] for the row that ends the book's group.
pub fn book_more_label(name: &str, shown: i64, page_size: i64, total: i64) -> String {
    format!(
        "Show {} more in {name} (of {})",
        thousands(page_size.min(total - shown)),
        thousands(total)
    )
}

/// The options' keys: a Go to, a command, and the row that shows more of the
/// book's verses. A verse's is `verse:<book>:<chapter>:<verse>`.
pub const GO_KEY: &str = "go";
pub const COMMAND_KEY: &str = "cmd:";
pub const MORE_KEY: &str = "more:book";

/// Which option is active once the list is drawn, given the options' keys
/// in order: if the reader chose one with the arrows, that one, if it's
/// still there; otherwise, while typing, the first if it's a Go to or a
/// command (so Enter goes there or runs it, as Enter on a reference always
/// has); with the empty box, or anything else first, none until ↓.
pub fn active_after_drawing(
    keys: &[String],
    moved: bool,
    chosen: Option<&str>,
    empty: bool,
) -> Option<usize> {
    if moved {
        return keys.iter().position(|k| Some(k.as_str()) == chosen);
    }
    match keys.first() {
        Some(first) if !empty && (first == GO_KEY || first.starts_with(COMMAND_KEY)) => Some(0),
        _ => None,
    }
}

/// ↓ (`down`) or ↑ from the option `at` (none: the box itself) among
/// `count`: ↓ stops at the last, ↑ goes back up to the box.
pub fn step(at: Option<usize>, count: usize, down: bool) -> Option<usize> {
    if count == 0 {
        return at;
    }
    let at = at.map_or(-1, |i| i as isize);
    let next = if down {
        (at + 1).min(count as isize - 1)
    } else {
        (at - 1).max(-1)
    };
    usize::try_from(next).ok()
}

/// `text` in pieces, each marked (a word the search matched) or not:
/// `marks` are byte ranges of `text`, in order, as the backend gives them.
/// Every character of `text` is in exactly one piece, so the pieces
/// together are the text exactly; a mark that doesn't fit (out of order,
/// out of range, or not on a character's edge) is left out.
pub fn marked<'a>(text: &'a str, marks: &[(usize, usize)]) -> Vec<(&'a str, bool)> {
    let mut pieces = Vec::new();
    let mut at = 0;
    for &(start, end) in marks {
        let fits = at <= start
            && start < end
            && end <= text.len()
            && text.is_char_boundary(start)
            && text.is_char_boundary(end);
        if !fits {
            continue;
        }
        if at < start {
            pieces.push((&text[at..start], false));
        }
        pieces.push((&text[start..end], true));
        at = end;
    }
    if at < text.len() {
        pieces.push((&text[at..], false));
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(keys: &[&str]) -> Vec<String> {
        keys.iter().map(|k| k.to_string()).collect()
    }

    #[test]
    fn counts_are_written_with_thousands_commas() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(50), "50");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1000), "1,000");
        assert_eq!(thousands(31102), "31,102");
        assert_eq!(thousands(1234567), "1,234,567");
        assert_eq!(thousands(-1234), "-1,234");
    }

    #[test]
    fn the_status_says_how_many_and_how_many_are_shown() {
        let terms = keys(&["faith", "hope"]);
        assert_eq!(
            verses_status(0, 0, "kjv", &terms, None, None),
            "No verses in the KJV contain all of: faith, hope."
        );
        assert_eq!(
            verses_status(1, 1, "web", &terms, None, None),
            "1 verse in the WEB."
        );
        assert_eq!(
            verses_status(12, 12, "kjv", &terms, None, None),
            "12 verses in the KJV."
        );
        assert_eq!(
            verses_status(1234, 50, "WEB", &terms, None, None),
            "1,234 verses in the WEB, showing 50."
        );
        assert_eq!(
            verses_status(1234, 1234, "bsb", &terms, None, None),
            "1,234 verses in the BSB."
        );
        assert_eq!(failed("Search failed."), "Search failed: Search failed.");
        assert_eq!(
            cannot_run("Compare with: WEB", "Only while comparing"),
            "Compare with: WEB: Only while comparing."
        );
    }

    #[test]
    fn a_book_alone_says_enter_goes_to_its_first_chapter() {
        let psalms = keys(&["psalms"]);
        assert_eq!(
            verses_status(42, 42, "kjv", &psalms, None, Some("Psalms 1")),
            "Press Enter to go to Psalms 1, or ↓ for the 42 verses in the KJV."
        );
        assert_eq!(
            verses_status(1, 1, "web", &psalms, None, Some("Psalms 1")),
            "Press Enter to go to Psalms 1, or ↓ for the 1 verse in the WEB."
        );
        assert_eq!(
            verses_status(1234, 50, "kjv", &keys(&["mark"]), None, Some("Mark 1")),
            "Press Enter to go to Mark 1, or ↓ for the 1,234 verses in the KJV, showing 50."
        );
        // No verse has the words: the chapter is still offered.
        assert_eq!(
            verses_status(
                0,
                0,
                "kjv",
                &keys(&["1", "cor"]),
                None,
                Some("1 Corinthians 1")
            ),
            "Press Enter to go to 1 Corinthians 1. No verses in the KJV contain all of: 1, cor."
        );
    }

    /// Words left out are said, and named, however many verses
    /// were found (none, one, many, a page of them, after a Go to).
    #[test]
    fn words_left_out_are_said_with_any_count() {
        let terms = keys(&["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l"]);
        let named = "a, b, c, d, e, f, g, h, i, j, k, l";
        assert_eq!(
            search_status(0, 0, "web", &terms, None, None, Some(12)),
            format!(
                "No verses in the WEB contain all of: {named}. Only those first 12 words were searched for."
            )
        );
        assert_eq!(
            search_status(1, 1, "web", &terms, None, None, Some(12)),
            format!("1 verse in the WEB. Only the first 12 words were searched for: {named}.")
        );
        assert_eq!(
            search_status(1234, 100, "kjv", &terms, None, None, Some(12)),
            format!(
                "1,234 verses in the KJV, showing 100. Only the first 12 words were searched for: {named}."
            )
        );
        assert_eq!(
            search_status(3, 3, "kjv", &terms, None, Some("Psalms 1"), Some(12)),
            format!(
                "Press Enter to go to Psalms 1, or ↓ for the 3 verses in the KJV. Only the first 12 words were searched for: {named}."
            )
        );
        assert_eq!(
            search_status(0, 0, "kjv", &terms, None, Some("Psalms 1"), Some(12)),
            format!(
                "Press Enter to go to Psalms 1. No verses in the KJV contain all of: {named}. Only those first 12 words were searched for."
            )
        );
        // Nothing left out: as ever.
        assert_eq!(
            search_status(1, 1, "web", &terms, None, None, None),
            verses_status(1, 1, "web", &terms, None, None)
        );
        assert_eq!(
            phrase_too_long(12),
            "A search checks up to 12 words, so this phrase would be cut short. Try a shorter phrase, or fewer words around it."
        );
    }

    #[test]
    fn the_status_says_how_many_are_in_the_book_being_read() {
        let terms = keys(&["righteousness"]);
        let status = |total, shown, book| verses_status(total, shown, "web", &terms, book, None);
        assert_eq!(
            status(300, 55, Some(("Romans", 31))),
            "300 verses in the WEB, 31 in Romans, showing 55."
        );
        assert_eq!(
            status(12, 12, Some(("John", 5))),
            "12 verses in the WEB, 5 in John."
        );
        assert_eq!(
            status(31, 31, Some(("Romans", 31))),
            "31 verses in the WEB, all in Romans."
        );
        assert_eq!(
            status(1055, 50, Some(("Psalms", 1055))),
            "1,055 verses in the WEB, all in Psalms, showing 50."
        );
        assert_eq!(
            status(5795, 55, Some(("Psalms", 1631))),
            "5,795 verses in the WEB, 1,631 in Psalms, showing 55."
        );
        assert_eq!(
            status(1, 1, Some(("Romans", 1))),
            "1 verse in the WEB, in Romans."
        );
        // The sentences around it keep their forms.
        assert_eq!(
            search_status(
                60,
                55,
                "web",
                &terms,
                Some(("Mark", 6)),
                Some("Mark 1"),
                Some(12)
            ),
            "Press Enter to go to Mark 1, or ↓ for the 60 verses in the WEB, 6 in Mark, showing \
             55. Only the first 12 words were searched for: righteousness."
        );
    }

    #[test]
    fn the_groups_say_their_book_and_how_many() {
        assert_eq!(book_heading("Romans", 31), "In Romans (31)");
        assert_eq!(book_heading("1 John", 1234), "In 1 John (1,234)");
        assert_eq!(rest_heading(269), "Rest of the Bible (269)");
        assert_eq!(rest_heading(5164), "Rest of the Bible (5,164)");
        assert_eq!(
            book_more_label("Romans", 5, 50, 31),
            "Show 26 more in Romans (of 31)"
        );
        assert_eq!(
            book_more_label("Psalms", 55, 50, 1631),
            "Show 50 more in Psalms (of 1,631)"
        );
    }

    #[test]
    fn show_more_starts_after_what_is_shown() {
        assert_eq!(more_from(0, 50, 120), Some(50));
        assert_eq!(more_from(50, 50, 120), Some(100));
        assert_eq!(more_from(100, 20, 120), None);
        assert_eq!(more_from(0, 0, 0), None);
    }

    #[test]
    fn show_more_says_how_many_more_of_how_many() {
        // The first page, the next one, then the last (smaller) one.
        assert_eq!(more_label(50, 50, 235), "Show 50 more (of 235)");
        assert_eq!(more_label(100, 50, 235), "Show 50 more (of 235)");
        assert_eq!(more_label(200, 50, 235), "Show 35 more (of 235)");
        // Thousands separators, as in the status line.
        assert_eq!(more_label(50, 50, 31102), "Show 50 more (of 31,102)");
        assert_eq!(more_label(31100, 50, 31102), "Show 2 more (of 31,102)");
        assert_eq!(more_label(1000, 1500, 3000), "Show 1,500 more (of 3,000)");
    }

    #[test]
    fn the_first_go_to_or_command_is_active_as_the_reader_types() {
        let go = keys(&["go", "cmd:compare"]);
        let commands = keys(&["cmd:compare", "verse:43:3:16"]);
        let verses = keys(&["verse:43:3:16", "verse:43:3:17"]);
        assert_eq!(active_after_drawing(&go, false, None, false), Some(0));
        assert_eq!(active_after_drawing(&commands, false, None, false), Some(0));
        assert_eq!(active_after_drawing(&verses, false, None, false), None);
        assert_eq!(active_after_drawing(&commands, false, None, true), None);
        assert_eq!(active_after_drawing(&[], false, None, false), None);
        // The row that shows more is never what Enter runs unasked.
        let more = keys(&[MORE_KEY, "verse:1:1:1"]);
        assert_eq!(active_after_drawing(&more, false, None, false), None);
        // Chosen with the arrows: kept, by its key, while it's there.
        assert_eq!(
            active_after_drawing(&verses, true, Some("verse:43:3:17"), false),
            Some(1)
        );
        assert_eq!(active_after_drawing(&verses, true, Some("go"), false), None);
        assert_eq!(active_after_drawing(&go, true, None, false), None);
    }

    #[test]
    fn the_arrows_stop_at_the_last_and_go_back_up_to_the_box() {
        assert_eq!(step(None, 3, true), Some(0));
        assert_eq!(step(Some(0), 3, true), Some(1));
        assert_eq!(step(Some(2), 3, true), Some(2));
        assert_eq!(step(Some(1), 3, false), Some(0));
        assert_eq!(step(Some(0), 3, false), None);
        assert_eq!(step(None, 3, false), None);
        assert_eq!(step(None, 0, true), None);
        assert_eq!(step(Some(4), 0, true), Some(4), "nothing to move through");
    }

    #[test]
    fn marks_split_the_text_and_keep_every_character() {
        let text = "And now abideth faith, hope, charity";
        let pieces = marked(text, &[(16, 21), (23, 27), (29, 36)]);
        assert_eq!(
            pieces,
            [
                ("And now abideth ", false),
                ("faith", true),
                (", ", false),
                ("hope", true),
                (", ", false),
                ("charity", true),
            ]
        );
        assert_eq!(pieces.iter().map(|(s, _)| *s).collect::<String>(), text);
        assert_eq!(marked(text, &[]), [(text, false)]);
        assert_eq!(marked("", &[]), Vec::<(&str, bool)>::new());
    }

    #[test]
    fn marks_that_dont_fit_are_left_out() {
        let text = "é love";
        // Inside "é" (two bytes), past the end, backwards, empty, and
        // overlapping the one before.
        let pieces = marked(text, &[(1, 2), (3, 7), (6, 99), (5, 4), (4, 4), (4, 6)]);
        assert_eq!(pieces, [("é ", false), ("love", true)]);
        assert_eq!(pieces.iter().map(|(s, _)| *s).collect::<String>(), text);
    }
}
