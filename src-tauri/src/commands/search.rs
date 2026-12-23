//! Searching the text, and going to a reference typed in the search box
//! (GH-12): `search`.

use anyhow::Context;

use super::{AppState, book_name, code_of, failed, resolve_translation};
use crate::domain::kjv_markup::VerseText;
use crate::domain::passage::no_such_verse;
use crate::domain::query::{self, Interpretation, MAX_SEARCH_TERMS, SearchQuery};
use crate::passage_reference::passage_reference;
// Shared with the page, which reads them whole (see shared/wire.rs).
pub use crate::wire::{GoToDto, SearchDto, SearchResultDto};

/// How many text-search results one `search` call returns.
pub const SEARCH_PAGE_SIZE: i64 = 50;

fn translation_name(state: &AppState, translation_id: i64) -> &str {
    state
        .translations
        .iter()
        .find(|t| t.id == translation_id)
        .map_or("this translation", |t| t.name.as_str())
}

/// Interpret the search box input against one translation: a passage to
/// go to (checking its verses exist in that translation), or a page of
/// text-search results; for a book's name alone, the results and its first
/// chapter to go to (or, while the index isn't ready, just the chapter).
/// Words past [`MAX_SEARCH_TERMS`] are never searched for silently: a
/// quoted phrase they'd cut short isn't searched for at all
/// (`PhraseTooLong`), and free words left out are named with the results
/// (`only_first`). The CLI's search says so in its own words
/// (`gospel-getter-cli`'s `search`).
pub async fn run_search(
    state: &AppState,
    query_text: &str,
    translation_code: Option<&str>,
    offset: i64,
) -> anyhow::Result<SearchDto> {
    let translation_id = resolve_translation(state, translation_code);
    match query::interpret(query_text, &state.books) {
        Interpretation::Empty => Ok(SearchDto::Empty),
        Interpretation::InvalidReference(message) => Ok(SearchDto::Invalid { message }),
        Interpretation::Passage(p) => {
            let name = book_name(state, p.book_id).unwrap_or("?");
            if let Some(verses) = p.verses {
                let chapter = state
                    .store
                    .chapter_verses(translation_id, p.book_id, p.chapter)
                    .await?;
                let verse_count = chapter.last().map_or(0, |v| v.verse);
                let translation = translation_name(state, translation_id);
                if let Some(message) =
                    no_such_verse(name, translation, p.chapter, verses, verse_count)
                {
                    return Ok(SearchDto::Invalid { message });
                }
            }
            Ok(SearchDto::Passage {
                book_id: p.book_id,
                chapter: p.chapter,
                verse_start: p.verses.map(|(first, _)| first),
                verse_end: p.verses.map(|(_, last)| last),
                reference: passage_reference(name, p.chapter, p.verses),
            })
        }
        Interpretation::Text(_) if query::search_query_cuts_phrase(query_text) => {
            Ok(SearchDto::PhraseTooLong {
                max_words: MAX_SEARCH_TERMS,
            })
        }
        Interpretation::Text(terms) => {
            let only_first = only_first(query_text);
            text_search(state, translation_id, terms, offset, None, only_first).await
        }
        Interpretation::TextOrBook(terms, book) => {
            let reference =
                passage_reference(book_name(state, book.book_id).unwrap_or("?"), 1, None);
            // The chapter doesn't need the index; offer it alone until the
            // index is ready, rather than nothing.
            if state.search_index.unavailable_reason().is_some() {
                return Ok(SearchDto::Passage {
                    book_id: book.book_id,
                    chapter: book.chapter,
                    verse_start: None,
                    verse_end: None,
                    reference,
                });
            }
            let go_to = GoToDto {
                book_id: book.book_id,
                chapter: book.chapter,
                reference,
            };
            let only_first = only_first(query_text);
            text_search(
                state,
                translation_id,
                terms,
                offset,
                Some(go_to),
                only_first,
            )
            .await
        }
    }
}

/// [`MAX_SEARCH_TERMS`], when `query_text` has words past it that a search
/// leaves out.
fn only_first(query_text: &str) -> Option<usize> {
    query::search_query_drops_words(query_text).then_some(MAX_SEARCH_TERMS)
}

/// One page of the verses with every word and phrase of `terms`, in Bible
/// order, with `go_to` and `only_first` passed through.
async fn text_search(
    state: &AppState,
    translation_id: i64,
    terms: SearchQuery,
    offset: i64,
    go_to: Option<GoToDto>,
    only_first: Option<usize>,
) -> anyhow::Result<SearchDto> {
    if let Some(message) = state.search_index.unavailable_reason() {
        return Ok(SearchDto::Unavailable {
            message: message.to_string(),
        });
    }
    let offset = offset.max(0);
    let (total, hits) = state
        .store
        .search(translation_id, &terms, SEARCH_PAGE_SIZE, offset)
        .await?;
    let code = code_of(state, translation_id);
    let results = hits
        .into_iter()
        .map(|h| {
            let text = VerseText::new(code, &h.text).text;
            SearchResultDto {
                reference: passage_reference(
                    book_name(state, h.book_id).unwrap_or("?"),
                    h.chapter,
                    Some((h.verse, h.verse)),
                ),
                book_id: h.book_id,
                chapter: h.chapter,
                verse: h.verse,
                marks: query::term_marks(&text, &terms),
                text,
            }
        })
        .collect();
    Ok(SearchDto::Text {
        terms: terms.labels(),
        total,
        offset,
        page_size: SEARCH_PAGE_SIZE,
        results,
        go_to,
        only_first,
    })
}

#[tauri::command]
pub async fn search(
    state: tauri::State<'_, AppState>,
    query: String,
    translation_code: Option<String>,
    offset: Option<i64>,
) -> Result<SearchDto, String> {
    answer_search(
        &state,
        &query,
        translation_code.as_deref(),
        offset.unwrap_or(0),
    )
    .await
}

/// What `search` answers: [`run_search`]'s answer, or the sentence the page
/// shows for a failure. The failure is logged without the words searched
/// for, which the log never holds (see `log_file`): only what went wrong.
pub(crate) async fn answer_search(
    state: &AppState,
    query: &str,
    translation_code: Option<&str>,
    offset: i64,
) -> Result<SearchDto, String> {
    run_search(state, query, translation_code, offset)
        .await
        .context("Search failed")
        .map_err(failed("Search failed."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tests::{app_state, search_in};
    use crate::commands::*;
    use crate::db::test_support::{bundled, fresh_database};
    use crate::domain::kjv_markup::VerseText;
    use crate::log_file::LogFile;

    /// "caesar" finds Matthew 22:21's "Cæsar" through the app's search, and
    /// its marks are on the verse as shown: "Cæsar" whole, each time, its
    /// "æ" kept.
    #[tokio::test]
    async fn caesar_finds_and_marks_the_kjvs_caesar_with_ae() {
        let (_db, state) = app_state("cmd_search_ae").await;
        let v = search_in(&state, "caesar", "kjv").await;
        let results = v["results"].as_array().expect("text results");
        let hit = results
            .iter()
            .find(|r| r["reference"] == "Matthew 22:21")
            .unwrap_or_else(|| panic!("Matthew 22:21 found: {v}"));
        let text = hit["text"].as_str().unwrap();
        let marked: Vec<&str> = hit["marks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| &text[m[0].as_u64().unwrap() as usize..m[1].as_u64().unwrap() as usize])
            .collect();
        assert_eq!(marked, ["C\u{e6}sar", "C\u{e6}sar", "C\u{e6}sar"], "{text}");
        assert!(
            results.iter().any(|r| r["reference"] == "Matthew 22:17"),
            "and its \"Caesar\": {v}"
        );
    }

    #[tokio::test]
    async fn search_goes_to_references_checked_against_the_translation() {
        let (_db, state) = app_state("cmd_search_ref").await;

        let v = search_in(&state, "jn 3:16-18", "kjv").await;
        assert_eq!(
            v,
            serde_json::json!({
                "kind": "passage", "bookId": 43, "chapter": 3,
                "verseStart": 16, "verseEnd": 18, "reference": "John 3:16\u{2013}18"
            })
        );
        let v = search_in(&state, "Psalm 23", "web").await;
        assert_eq!(v["kind"], "passage");
        assert_eq!(v["verseStart"], serde_json::Value::Null);
        assert_eq!(v["reference"], "Psalms 23");

        // Romans 14:24 is numbered in the WEB only.
        assert_eq!(
            search_in(&state, "Romans 14:24", "web").await["kind"],
            "passage"
        );
        assert_eq!(
            search_in(&state, "Romans 14:24", "kjv").await,
            serde_json::json!({
                "kind": "invalid",
                "message": "No such chapter or verse: Romans 14:24. Romans 14 has 23 verses in the King James Version."
            })
        );
        assert_eq!(
            search_in(&state, "John 22", "kjv").await["message"],
            "No such chapter or verse: John 22. John has 21 chapters."
        );
        assert_eq!(search_in(&state, "   ", "kjv").await["kind"], "empty");
    }

    /// Past the 12 words a search matches on, a quoted phrase is
    /// never reported as found once it's cut short: nothing is searched
    /// for. Free words left out are said with the results. The phrase is
    /// the WEB's own John 3:16, read from the bundled data.
    #[tokio::test]
    async fn a_phrase_past_the_word_limit_isnt_searched_and_words_left_out_are_said() {
        let (_db, state) = app_state("cmd_search_limit").await;
        let verse = &bundled("web")[42].chapters[2][15];
        let words: Vec<&str> = verse
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .collect();
        assert!(words.len() > 13, "{verse}");
        let quoted = |n: usize, last: &str| format!("\"{} {last}\"", words[..n - 1].join(" "));

        // Twelve words, the twelfth made up: searched, and found nowhere.
        let twelve = search_in(&state, &quoted(12, "zqxvbn"), "web").await;
        assert_eq!(
            (&twelve["kind"], &twelve["total"]),
            (&"text".into(), &0.into())
        );
        assert_eq!(twelve.get("onlyFirst"), None);
        // The made-up word thirteenth: not searched for, not "1 verse".
        assert_eq!(
            search_in(&state, &quoted(13, "zqxvbn"), "web").await,
            serde_json::json!({"kind": "phraseTooLong", "maxWords": 12})
        );
        // Thirteen free words: searched for the first 12, and said.
        let free = search_in(&state, &words[..13].join(" "), "web").await;
        assert_eq!(free["kind"], "text");
        assert_eq!(free["onlyFirst"], 12);
        assert_eq!(free["terms"].as_array().map(Vec::len), Some(12));
        assert!(free["total"].as_i64().is_some_and(|n| n >= 1), "{free}");
        // A later page says it too (Show more).
        let later = answer_search(&state, &words[..13].join(" "), Some("web"), 1)
            .await
            .expect("a later page");
        let later = serde_json::to_value(later).expect("JSON");
        assert_eq!(
            (&later["offset"], &later["onlyFirst"]),
            (&1.into(), &12.into())
        );
        // Exactly twelve: as ever.
        let exactly = search_in(&state, &words[..12].join(" "), "web").await;
        assert_eq!(exactly.get("onlyFirst"), None, "{exactly}");
    }

    #[tokio::test]
    async fn text_search_pages_through_verse_text() {
        let (_db, state) = app_state("cmd_search_text").await;

        let v = search_in(&state, "Faith, hope & charity", "kjv").await;
        assert_eq!(v["kind"], "text");
        assert_eq!(v["terms"], serde_json::json!(["faith", "hope", "charity"]));
        let results = v["results"].as_array().unwrap();
        let cor = results
            .iter()
            .find(|r| r["reference"] == "1 Corinthians 13:13")
            .expect("1 Corinthians 13:13 found");
        // The verse's plain text: "And now abideth faith, hope, charity,
        // these three; but the greatest of these {is} charity." without
        // its braces.
        let stored = &bundled("kjv")[45].chapters[12][12];
        assert!(stored.contains("{is}"));
        assert_eq!(cor["text"], VerseText::new("kjv", stored).text);
        assert_eq!(
            cor["text"],
            "And now abideth faith, hope, charity, these three; but the greatest of these is \
             charity."
        );
        // Each word the search matched, where it is in that text.
        assert_eq!(
            cor["marks"],
            serde_json::json!([[16, 21], [23, 27], [29, 36], [80, 87]])
        );

        let first = run_search(&state, "love", Some("web"), 0).await.unwrap();
        let second = run_search(&state, "love", Some("web"), SEARCH_PAGE_SIZE)
            .await
            .unwrap();
        let (
            SearchDto::Text {
                total, results: a, ..
            },
            SearchDto::Text {
                offset, results: b, ..
            },
        ) = (first, second)
        else {
            panic!("expected text results");
        };
        assert!(total > SEARCH_PAGE_SIZE);
        assert_eq!(a.len() as i64, SEARCH_PAGE_SIZE);
        assert_eq!(offset, SEARCH_PAGE_SIZE);
        assert_ne!(a[0].reference, b[0].reference);
    }

    #[tokio::test]
    async fn a_book_alone_offers_its_first_chapter_before_the_verses() {
        let (_db, state) = app_state("cmd_search_book").await;

        let v = search_in(&state, "Psalms", "kjv").await;
        assert_eq!(v["kind"], "text");
        assert_eq!(v["terms"], serde_json::json!(["psalms"]));
        assert_eq!(
            v["goTo"],
            serde_json::json!({ "bookId": 19, "chapter": 1, "reference": "Psalms 1" })
        );
        assert!(v["total"].as_i64().unwrap() > 0, "verses still say psalms");
        assert!(!v["results"].as_array().unwrap().is_empty());

        // Every page carries it, Show more's too.
        let v = run_search(&state, "mark", Some("web"), SEARCH_PAGE_SIZE)
            .await
            .unwrap();
        let SearchDto::Text {
            offset,
            go_to: Some(go_to),
            ..
        } = v
        else {
            panic!("expected text results with a go-to");
        };
        assert_eq!(offset, SEARCH_PAGE_SIZE);
        assert_eq!((go_to.book_id, go_to.chapter), (41, 1));
        assert_eq!(go_to.reference, "Mark 1");

        // No verse has the words; the chapter is still offered.
        let v = search_in(&state, "1 cor", "kjv").await;
        assert_eq!(v["kind"], "text");
        assert_eq!(v["total"], 0);
        assert_eq!(v["goTo"]["reference"], "1 Corinthians 1");
        assert_eq!(v["goTo"]["bookId"], 46);

        // Other words have no go-to at all; the shape is as before.
        let v = search_in(&state, "shepherd", "kjv").await;
        assert_eq!(v["kind"], "text");
        assert!(v.get("goTo").is_none());
        let keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(
            keys,
            ["kind", "offset", "pageSize", "results", "terms", "total"]
        );
        // And a reference is a passage, as before.
        assert_eq!(
            search_in(&state, "Psalms 1", "kjv").await,
            serde_json::json!({
                "kind": "passage",
                "bookId": 19,
                "chapter": 1,
                "verseStart": null,
                "verseEnd": null,
                "reference": "Psalms 1"
            })
        );
    }

    #[tokio::test]
    async fn text_search_waits_for_the_index() {
        let (db, pool) = fresh_database("cmd_search_wait").await;
        let state = AppState::load(pool).await.unwrap();
        let v = serde_json::to_value(run_search(&state, "love", Some("kjv"), 0).await.unwrap())
            .unwrap();
        assert_eq!(v["kind"], "unavailable");
        // Going to a reference doesn't need the index.
        assert_eq!(
            search_in(&state, "John 3:16", "kjv").await["kind"],
            "passage"
        );
        // Nor does a book's first chapter: offered alone until it's ready.
        assert_eq!(
            search_in(&state, "Psalms", "kjv").await,
            serde_json::json!({
                "kind": "passage",
                "bookId": 19,
                "chapter": 1,
                "verseStart": null,
                "verseEnd": null,
                "reference": "Psalms 1"
            })
        );
        state.search_index.set_failed();
        let v = serde_json::to_value(run_search(&state, "love", Some("kjv"), 0).await.unwrap())
            .unwrap();
        assert_eq!(v["kind"], "unavailable");
        drop(db);
    }

    /// A search the store fails (here, its connections closed) logs what
    /// went wrong, into the log file as the app keeps it, and never the
    /// words searched for; the page gets its one sentence.
    #[tokio::test]
    async fn a_failed_search_logs_why_but_never_the_words() {
        use tracing_subscriber::layer::SubscriberExt;
        const SENTINEL: &str = "zebulunsentinel";
        let (db, state) = app_state("cmd_search_private").await;
        state.store.close().await;
        let dir = db.path().with_file_name("logs");
        let log = LogFile::new(crate::log_file::MAX_LOG_BYTES, crate::log_file::LOG_FILES);
        log.open_in(&dir).expect("open the log");
        let subscriber = tracing_subscriber::registry().with(
            tracing_subscriber::fmt::layer()
                .with_writer(log.clone())
                .with_ansi(false),
        );
        let query = format!("faith {SENTINEL}");
        let answer = {
            let _logging = tracing::subscriber::set_default(subscriber);
            // tracing decides once for the whole process whether anyone
            // listens to a log line, on whichever thread logs it first: a
            // test beside this one, failing a command with no subscriber,
            // can settle that nobody does. So fail once, which settles it
            // one way or the other, then have it decided again here, where
            // this subscriber listens. In that order: a line nobody has
            // logged isn't there to decide again, and before there's any
            // subscriber, logging one doesn't count.
            let _ = answer_search(&state, &query, Some("kjv"), 0).await;
            tracing::callsite::rebuild_interest_cache();
            answer_search(&state, &query, Some("kjv"), 0).await
        };
        assert_eq!(answer.err().as_deref(), Some("Search failed."));
        let logged = std::fs::read_to_string(dir.join("gospel-getter.log")).expect("the log");
        assert!(
            logged.contains("Search failed: Failed to count search results"),
            "{logged}"
        );
        assert!(!logged.contains(SENTINEL), "{logged}");
    }
}
