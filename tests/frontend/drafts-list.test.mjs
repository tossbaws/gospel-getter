// The drafts listed in the Library's Notes tab: what was typed in the note
// editor and not saved, above the saved notes, newest first. Continue opens
// the passage and the editor with the draft's text in it; Discard forgets
// it, with Undo. Reading the list writes nothing, and nothing is saved but
// by Save. Against the real backend and database; keeping and offering
// drafts is note-drafts.test.mjs's.

import { after, test } from 'node:test';
import assert from 'node:assert/strict';
import { backend, bookId, closeBridge, el, notePanelOpen as editorOpen, openApp, select, settle } from './harness.mjs';

after(closeBridge);

const JOHN = bookId('John');
const ROMANS = bookId('Romans');
const MATTHEW = bookId('Matthew');
const DRAFTS_KEY = 'gospel-getter-note-drafts';
const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
/** How long the lists wait for typing to pause (`library_text::SEARCH_DELAY_MS`). */
const SEARCH_DELAY_MS = 150;

const passage = (book, chapter, start, end = start) => ({ book, chapter, start, end });
/** A new note's draft on `on`, or an edit's of `note`, kept `ago` ms ago. */
const newDraft = (on, text, ago) => ({ key: `new:${on.book}:${on.chapter}:${on.start}-${on.end}`, passage: on, text, at: Date.now() - ago });
const editDraft = (note, text, ago) => ({
    key: `note:${note.id}`, passage: passage(note.bookId, note.chapter, note.verseStart, note.verseEnd), text, at: Date.now() - ago,
});

/**
 * Adds `notes` ([book, chapter, first, last, text]), keeps the drafts
 * `drafts` makes of them (oldest first, as the page writes them), opens the
 * app (John 3 unless `options` says) and runs `body` with it, the notes and
 * the drafts as local storage has them.
 */
async function withDrafts(notes, drafts, body, options = {}) {
    await backend('__reset', { bookId: JOHN, chapter: 3, translationCode: 'kjv' });
    const added = [];
    for (const [book, chapter, verseStart, verseEnd, text] of notes) {
        added.push(await backend('add_note', { bookId: book, chapter, verseStart, verseEnd, body: text }));
    }
    const list = drafts(added).toSorted((a, b) => a.at - b.at);
    const raw = JSON.stringify({ drafts: list });
    const app = await openApp({ book: 'John', chapter: 3, keepBookmarks: true, storage: { [DRAFTS_KEY]: raw }, ...options });
    try {
        await body(app, { notes: added, raw });
    } finally {
        app.close();
    }
}

const openNotes = async (app) => {
    app.openLibrary('notes');
    await settle();
};
const section = (app) => app.document.querySelector('#library-notes .drafts');
const rows = (app) => [...app.document.querySelectorAll('#library-notes .draft-item')].map((row) => ({
    row,
    reference: row.querySelector('.bookmark-ref').textContent,
    meta: row.querySelector('.draft-meta').textContent,
    text: row.querySelector('.note-preview').textContent,
    go: row.querySelector('.draft-continue'),
    discard: row.querySelector('.draft-discard'),
}));
const texts = (app) => rows(app).map((r) => r.text);
const showAll = (app) => app.document.querySelector('#library-notes .drafts-show-all');
const raw = (app) => app.window.localStorage.getItem(DRAFTS_KEY);
const kept = (app) => JSON.parse(raw(app) || '{"drafts":[]}').drafts;
const input = (app) => el(app, 'note-input');
const offerShown = (app) => !el(app, 'note-draft').hidden;
const toast = (app) => (app.toast().classList.contains('is-hidden') ? '' : app.toast().firstChild?.textContent.trim() ?? '');
const undo = (app) => app.toast().querySelector('.toast-action');
const saved = async () => (await backend('list_all_notes')).map((n) => n.body);

/** Presses `button` (Continue, or a row), and waits for the editor. */
async function goOn(app, button) {
    const before = app.calls.length;
    app.click(button);
    assert.ok(app.surface('library').hidden, 'the Library closes at once');
    await app.until(() => editorOpen(app), 'the note editor to open');
    await app.idle(before);
}

/** The editor holds `text`, as after Restore, with no offer. */
function assertRestored(app, reference, text) {
    assert.equal(el(app, 'note-title').textContent, reference);
    assert.equal(input(app).value, text);
    assert.equal(app.document.activeElement, input(app));
    assert.deepEqual([input(app).selectionStart, input(app).selectionEnd], [text.length, text.length], 'the caret at the end');
    assert.ok(!offerShown(app), 'nothing left to offer');
    assert.equal(el(app, 'note-save').disabled, false);
}

async function save(app) {
    const before = app.calls.length;
    app.click(el(app, 'note-save'));
    await app.until(() => !editorOpen(app), 'the editor to close');
    await app.idle(before);
}

async function cancelWith(app, choice) {
    app.click(el(app, 'note-cancel'));
    app.click(el(app, choice));
    await settle();
    assert.ok(!editorOpen(app));
}

async function search(app, query) {
    app.type(el(app, 'note-search'), query);
    await new Promise((resolve) => setTimeout(resolve, SEARCH_DELAY_MS + 50));
    await settle();
}

/** Makes local storage refuse writes to the drafts, until the returned function is called. */
function refuseWrites(app) {
    const proto = app.window.Storage.prototype;
    const original = proto.setItem;
    proto.setItem = function setItem(k, v) {
        if (k === DRAFTS_KEY) throw new app.window.DOMException('The quota has been exceeded.', 'QuotaExceededError');
        return original.call(this, k, v);
    };
    return () => {
        proto.setItem = original;
    };
}

const LOVED = [JOHN, 3, 16, 16, 'Loved.'];
const THREE_16 = passage(JOHN, 3, 16);

test('without drafts the Notes tab has no section and no “My notes”', () =>
    withDrafts([LOVED], () => [], async (app) => {
        await openNotes(app);
        assert.equal(section(app), null);
        assert.equal(el(app, 'library-notes').querySelector('.my-notes-title').hidden, true);
        assert.equal(el(app, 'note-search').getAttribute('aria-controls'), 'note-list');
        assert.equal(app.document.querySelectorAll('#note-list .note-item').length, 1);
    }));

test('drafts are listed newest first, a new note’s and an edit’s told apart, and listing them writes nothing', () =>
    withDrafts([LOVED], ([note]) => [
        editDraft(note, 'Loved, all of it.', 30 * HOUR),
        newDraft(passage(JOHN, 3, 16, 18), 'A first thought.', 2 * HOUR),
        newDraft(THREE_16, 'Another on the verse.', 3 * HOUR),
    ], async (app, { raw: before }) => {
        await openNotes(app);
        assert.equal(section(app).querySelector('h3').textContent, 'Drafts on this computer');
        assert.equal(section(app).querySelector('.drafts-kept').textContent, 'Kept for 30 days, the newest 20. Not in backups.');
        assert.deepEqual(rows(app).map((r) => [r.reference, r.meta, r.text]), [
            ['John 3:16–18', 'New note · 2 hours ago', 'A first thought.'],
            ['John 3:16', 'New note · 3 hours ago', 'Another on the verse.'],
            ['John 3:16', 'Changes to a saved note · yesterday', 'Loved, all of it.'],
        ]);
        assert.deepEqual(rows(app).map((r) => [r.go.textContent, r.discard.textContent]), Array(3).fill(['Continue', 'Discard']));
        assert.deepEqual(rows(app).slice(1).flatMap((r) => [r.go, r.discard]).map((b) => b.getAttribute('aria-label')), [
            'Continue the new note on John 3:16',
            'Discard the new note on John 3:16',
            'Continue your changes to the note on John 3:16',
            'Discard your changes to the note on John 3:16',
        ]);
        // Two edits on one passage have one name: the text tells them apart.
        for (const { go, discard, text } of rows(app)) {
            for (const button of [go, discard]) {
                assert.equal(el(app, button.getAttribute('aria-describedby')).textContent, text);
            }
        }
        // Above the notes, which have their heading and their own count.
        const title = el(app, 'library-notes').querySelector('.my-notes-title');
        assert.equal(title.hidden, false);
        assert.ok(section(app).compareDocumentPosition(title) & app.window.Node.DOCUMENT_POSITION_FOLLOWING);
        assert.equal(el(app, 'note-count').textContent, '1');
        assert.equal(showAll(app), null, 'three show without a button');
        assert.equal(raw(app), before, 'byte for byte');
    }));

test('Continue on a new note’s draft opens the editor with it; Save saves it exactly, and its row goes', () => {
    const text = '  A first thought,\nand *another*. ';
    return withDrafts([LOVED], () => [newDraft(passage(JOHN, 3, 16, 18), text, HOUR)], async (app) => {
        await openNotes(app);
        await goOn(app, rows(app)[0].go);
        assertRestored(app, 'John 3:16–18', text);
        assert.deepEqual(app.selectedVerseNumbers(), [16, 17, 18]);
        assert.deepEqual([...app.document.querySelectorAll('#note-others-list .note-others-body')].map((n) => n.textContent), ['Loved.']);
        assert.deepEqual(await saved(), ['Loved.'], 'nothing saved without Save');
        assert.deepEqual(kept(app).map((d) => d.text), [text], 'and still kept');
        await save(app);
        const typed = await backend('add_note', { bookId: ROMANS, chapter: 1, verseStart: 1, verseEnd: 1, body: text });
        const [, note] = await backend('list_all_notes');
        assert.deepEqual([note.verseStart, note.verseEnd, note.body], [16, 18, typed.body], 'as the same text typed is saved');
        assert.deepEqual(kept(app), []);
        await openNotes(app);
        assert.equal(section(app), null);
    });
});

test('Continue on an edit’s draft opens that note with it, a click anywhere in the row too; Save changes the note', () =>
    withDrafts([LOVED, [JOHN, 3, 16, 16, 'A second note there.']], ([, second]) => [
        editDraft(second, 'A second note there, changed.', HOUR),
    ], async (app, { notes }) => {
        await openNotes(app);
        await goOn(app, rows(app)[0].row.querySelector('.draft-meta'));
        assertRestored(app, 'John 3:16', 'A second note there, changed.');
        assert.equal(el(app, 'note-delete').hidden, false, 'editing it');
        assert.deepEqual(await saved(), ['Loved.', 'A second note there.']);
        await save(app);
        const now = await backend('list_all_notes');
        assert.equal(now.find((n) => n.id === notes[1].id).body, 'A second note there, changed.');
        assert.equal(now.length, 2);
        await openNotes(app);
        assert.equal(section(app), null);
    }));

test('Continue, then Cancel: Keep for later keeps it listed, Discard doesn’t', () =>
    withDrafts([], () => [newDraft(THREE_16, 'A thought.', HOUR)], async (app) => {
        await openNotes(app);
        await goOn(app, rows(app)[0].go);
        app.type(input(app), 'A thought, and more.');
        await cancelWith(app, 'note-keep-later');
        await openNotes(app);
        assert.deepEqual(rows(app).map((r) => [r.text, r.meta]), [['A thought, and more.', 'New note · a moment ago']]);
        await goOn(app, rows(app)[0].go);
        await cancelWith(app, 'note-discard-yes');
        await openNotes(app);
        assert.equal(section(app), null);
        assert.deepEqual(kept(app), []);
        assert.deepEqual(await saved(), []);
    }));

test('Continue goes to another chapter, and lists the other notes there', () =>
    withDrafts([[ROMANS, 8, 28, 30, 'All things.']], () => [newDraft(passage(ROMANS, 8, 28), 'Work together.', HOUR)], async (app) => {
        await openNotes(app);
        await goOn(app, rows(app)[0].go);
        assert.equal(app.heading(), 'Romans 8');
        assert.deepEqual(app.selectedVerseNumbers(), [28]);
        assertRestored(app, 'Romans 8:28', 'Work together.');
        assert.equal(el(app, 'note-others-summary').textContent, 'Other notes on these verses (1)');
    }));

test('Continue where the translation leaves out a verse keeps the draft’s own verses and lists their notes', () =>
    withDrafts([[MATTHEW, 17, 21, 21, 'Prayer and fasting.']], () => [
        newDraft(passage(MATTHEW, 17, 20, 21), 'On both verses.', HOUR),
    ], async (app) => {
        await openNotes(app);
        await goOn(app, rows(app)[0].go);
        assert.equal(app.heading(), 'Matthew 17');
        assert.deepEqual(app.selectedVerseNumbers(), [], 'the BSB has no verse 21 to select');
        assertRestored(app, 'Matthew 17:20–21', 'On both verses.');
        assert.deepEqual([...app.document.querySelectorAll('#note-others-list .note-others-body')].map((n) => n.textContent), ['Prayer and fasting.']);
        await save(app);
        const notes = await backend('list_all_notes');
        assert.deepEqual(notes.map((n) => [n.verseStart, n.verseEnd, n.body]).toSorted(), [
            [20, 21, 'On both verses.'],
            [21, 21, 'Prayer and fasting.'],
        ]);
    }, { translation: 'bsb' }));

// What overtakes a Continue on its way: the editor never opens over what
// the reader is doing by then, and the draft is as it was.
for (const [what, overtake, heading] of [
    ['another navigation', async (app) => {
        app.key('ArrowRight');
        await app.waitForHeading('John 4');
    }, 'John 4'],
    ['a note editor opened and closed', async (app) => {
        await select(app, 17);
        app.click(app.actions().querySelector('.verse-note-btn'));
        await settle();
        assert.ok(editorOpen(app));
        app.click(el(app, 'note-cancel'));
    }, 'Romans 8'],
    ['its draft discarded', async (app) => {
        await openNotes(app);
        app.click(rows(app)[0].discard);
        await settle();
    }, 'Romans 8'],
]) {
    test(`Continue overtaken by ${what} opens nothing`, () =>
        withDrafts([], () => [newDraft(passage(ROMANS, 8, 28), 'Work together.', HOUR)], async (app, { raw: before }) => {
            await openNotes(app);
            const release = app.holdAnswer('get_reading');
            app.click(rows(app)[0].go);
            const jump = app.calls.findLast((c) => c.cmd === 'get_reading' && c.args.bookId === ROMANS);
            assert.ok(jump && !jump.done, 'Romans 8 is on its way');
            await overtake(app);
            const since = app.calls.length;
            release();
            await app.until(() => jump.done, 'the jump’s answer');
            await app.idle(since);
            await settle();
            assert.equal(app.heading(), heading);
            assert.ok(!editorOpen(app));
            assert.equal(raw(app), what === 'its draft discarded' ? null : before);
        }));
}

test('Continue whose chapter can’t be read opens nothing, and the draft stays', () =>
    withDrafts([], () => [newDraft(passage(ROMANS, 8, 28), 'Work together.', HOUR)], async (app, { raw: before }) => {
        await openNotes(app);
        const fail = app.holdFailure('get_reading', 'Romans 8 couldn’t be read.');
        app.click(rows(app)[0].go);
        const since = app.calls.length;
        fail();
        await app.idle(since);
        await settle();
        assert.ok(!editorOpen(app));
        assert.equal(raw(app), before);
    }));

test('Discard forgets the draft at once and focuses the next; Undo brings back the same one', () =>
    withDrafts([LOVED], ([note]) => [
        newDraft(passage(JOHN, 3, 18), 'Third.', 3 * HOUR),
        editDraft(note, 'Second.', 2 * HOUR),
        newDraft(THREE_16, 'First.', HOUR),
    ], async (app, { raw: before }) => {
        await openNotes(app);
        rows(app)[1].discard.focus();
        app.click(rows(app)[1].discard);
        assert.equal(toast(app), 'Draft on John 3:16 discarded.', 'with no prompt');
        assert.deepEqual(kept(app).map((d) => d.text), ['Third.', 'First.']);
        await settle();
        assert.deepEqual(texts(app), ['First.', 'Third.']);
        assert.equal(app.document.activeElement, rows(app)[1].discard, 'the one now in its place');
        assert.equal(undo(app).textContent, 'Undo');
        app.click(undo(app));
        await settle();
        assert.equal(toast(app), 'Draft on John 3:16 is back.');
        assert.equal(undo(app), null);
        assert.equal(raw(app), before, 'its key, verses, text, time and place');
        assert.deepEqual(rows(app).map((r) => [r.text, r.meta])[1], ['Second.', 'Changes to a saved note · 2 hours ago']);

        // The last row's: the new last. The only one's: the Notes tab.
        for (const next of [() => rows(app)[1].discard, () => rows(app)[0].discard, () => el(app, 'library-tab-notes')]) {
            const last = rows(app).at(-1).discard;
            last.focus();
            app.click(last);
            await settle();
            assert.equal(app.document.activeElement, next());
        }
        assert.equal(section(app), null);
        assert.equal(el(app, 'library-notes').querySelector('.my-notes-title').hidden, true);
        assert.deepEqual(await saved(), ['Loved.'], 'the notes are never touched');
    }));

test('a Discard’s focus never takes over from something newer', () =>
    withDrafts([], () => [newDraft(THREE_16, 'One.', HOUR), newDraft(passage(JOHN, 3, 17), 'Two.', 2 * HOUR)], async (app) => {
        await openNotes(app);
        app.click(rows(app)[0].discard);
        // Before the list has caught up.
        app.click(el(app, 'library-tab-highlights'));
        el(app, 'library-tab-highlights').focus();
        await settle();
        assert.equal(app.document.activeElement, el(app, 'library-tab-highlights'));
    }));

test('Undo leaves a newer draft of the same note, and says so', () =>
    withDrafts([], () => [newDraft(THREE_16, 'The old one.', HOUR)], async (app) => {
        await openNotes(app);
        app.click(rows(app)[0].discard);
        await settle();
        const old = undo(app);
        await select(app, 16);
        app.click(app.actions().querySelector('.verse-note-btn'));
        await settle();
        app.type(input(app), 'The new one.');
        await cancelWith(app, 'note-keep-later');
        const before = raw(app);
        app.click(old);
        await settle();
        assert.equal(toast(app), 'There’s a newer draft on John 3:16, so the old one wasn’t brought back.');
        assert.equal(raw(app), before);
        await openNotes(app);
        assert.deepEqual(texts(app), ['The new one.']);
    }));

test('Undo after the note itself was deleted says the note is gone, and keeps nothing', () =>
    withDrafts([LOVED], ([note]) => [editDraft(note, 'Loved, all of it.', HOUR)], async (app) => {
        await openNotes(app);
        app.click(rows(app)[0].discard);
        await settle();
        const old = undo(app);
        const before = app.calls.length;
        app.click(app.document.querySelector('#note-list .note-list-edit'));
        await app.until(() => editorOpen(app), 'the editor to open');
        app.click(el(app, 'note-delete'));
        await app.until(() => !editorOpen(app), 'the editor to close');
        await app.idle(before);
        app.click(old);
        await settle();
        assert.equal(toast(app), 'The note on John 3:16 is gone, so its draft wasn’t brought back.');
        assert.deepEqual(kept(app), []);
    }));

test('a Discard or an Undo that can’t be written loses nothing, and says so', () =>
    withDrafts([], () => [newDraft(THREE_16, 'One.', HOUR), newDraft(passage(JOHN, 3, 17), 'Two.', 2 * HOUR)], async (app, { raw: before }) => {
        await openNotes(app);
        let allow = refuseWrites(app);
        app.click(rows(app)[0].discard);
        await settle();
        assert.equal(toast(app), 'The draft on John 3:16 wasn’t discarded: The quota has been exceeded.');
        assert.ok(app.toast().classList.contains('is-error'));
        assert.equal(undo(app), null, 'nothing to undo');
        assert.deepEqual(texts(app), ['One.', 'Two.']);
        assert.equal(raw(app), before);

        allow();
        app.click(rows(app)[0].discard);
        await settle();
        allow = refuseWrites(app);
        const without = raw(app);
        app.click(undo(app));
        await settle();
        assert.equal(toast(app), 'The draft on John 3:16 wasn’t brought back: The quota has been exceeded.');
        assert.ok(app.toast().classList.contains('is-error'));
        assert.equal(raw(app), without);
        assert.ok(!JSON.stringify(app.consoleErrors).includes('One.'), 'the log never has the text');
        // Offered again, and it works once there's room.
        allow();
        app.click(undo(app));
        await settle();
        assert.equal(toast(app), 'Draft on John 3:16 is back.');
        assert.deepEqual(texts(app), ['One.', 'Two.']);
        assert.equal(raw(app), before);
    }));

test('past three, the newest three show; Show all shows the rest in place, until the Library opens again', () =>
    withDrafts([], () => [1, 2, 3, 4, 5, 6, 7].map((n) => newDraft(passage(JOHN, 3, n), `Draft ${n}.`, n * HOUR)), async (app) => {
        await openNotes(app);
        assert.deepEqual(texts(app), ['Draft 1.', 'Draft 2.', 'Draft 3.']);
        assert.equal(showAll(app).textContent, 'Show all 7 drafts');
        showAll(app).focus();
        app.click(showAll(app));
        await settle();
        assert.deepEqual(texts(app), [1, 2, 3, 4, 5, 6, 7].map((n) => `Draft ${n}.`));
        assert.equal(showAll(app), null);
        assert.equal(app.document.activeElement, rows(app)[3].go, 'focus on the first one it revealed');
        app.click(el(app, 'library-close'));
        await openNotes(app);
        assert.equal(rows(app).length, 3, 'folded again');
        // One discarded: the next comes up into its place.
        app.click(rows(app)[2].discard);
        await settle();
        assert.deepEqual(texts(app), ['Draft 1.', 'Draft 2.', 'Draft 4.']);
        assert.equal(app.document.activeElement, rows(app)[2].discard);
        assert.equal(showAll(app).textContent, 'Show all 6 drafts');
    }));

test('the search filters the drafts too, unfolded, and its line counts only saved notes', () =>
    withDrafts([LOVED, [ROMANS, 5, 8, 8, 'His love toward us.']], () => [
        ...[1, 2, 3, 4].map((n) => newDraft(passage(JOHN, 3, n), `Lovely ${n}.`, n * HOUR)),
        newDraft(passage(ROMANS, 8, 28), 'Work together.', 5 * HOUR),
    ], async (app) => {
        await openNotes(app);
        assert.equal(el(app, 'note-search').getAttribute('aria-controls'), 'draft-list note-list');
        await search(app, 'love');
        assert.deepEqual(texts(app), ['Lovely 1.', 'Lovely 2.', 'Lovely 3.', 'Lovely 4.'], 'every one that matches');
        assert.equal(showAll(app), null);
        assert.deepEqual([...section(app).querySelectorAll('mark')].map((m) => m.textContent), Array(4).fill('Love'));
        assert.equal(el(app, 'note-search-count').textContent, '2 of 2 notes');
        await search(app, 'rom 8');
        assert.deepEqual(rows(app).map((r) => r.reference), ['Romans 8:28']);
        assert.deepEqual([...section(app).querySelectorAll('mark')].map((m) => m.textContent), ['Rom', '8']);
        assert.equal(el(app, 'note-search-count').textContent, '1 of 2 notes');
        await search(app, 'zzz');
        assert.equal(section(app), null);
        await search(app, '');
        assert.equal(rows(app).length, 3, 'folded as before');
    }));

test('a note deleted takes its draft’s row with it', () =>
    withDrafts([LOVED], ([note]) => [
        editDraft(note, 'Loved, all of it.', HOUR), newDraft(THREE_16, 'A new note.', 2 * HOUR),
    ], async (app) => {
        await openNotes(app);
        assert.equal(rows(app).length, 2);
        const before = app.calls.length;
        app.click(app.document.querySelector('#note-list .note-list-edit'));
        await app.until(() => editorOpen(app), 'the editor to open');
        assert.ok(offerShown(app), 'Edit still offers the draft');
        assert.equal(input(app).value, 'Loved.', 'and never fills the text box');
        app.click(el(app, 'note-delete'));
        await app.until(() => !editorOpen(app), 'the editor to close');
        await app.idle(before);
        await openNotes(app);
        assert.deepEqual(texts(app), ['A new note.']);
    }));

test('only what the editor would offer is listed: not one past 30 days, nor one the same as what’s saved', () =>
    withDrafts([LOVED], ([note]) => [
        newDraft(passage(JOHN, 3, 17), 'Ancient.', 31 * DAY),
        editDraft(note, ' Loved. ', HOUR),
        newDraft(passage(JOHN, 3, 18), 'From a clock ahead.', -HOUR),
        newDraft(passage(JOHN, 3, 19), 'Nearly gone.', 30 * DAY - HOUR),
    ], async (app) => {
        await openNotes(app);
        assert.deepEqual(rows(app).map((r) => [r.text, r.meta]), [
            ['From a clock ahead.', 'New note · a moment ago'],
            ['Nearly gone.', 'New note · 29 days ago'],
        ]);
    }));

test('with no saved notes the drafts are still listed, and the search stays off', () =>
    withDrafts([], () => [newDraft(THREE_16, 'A thought.', HOUR)], async (app) => {
        await openNotes(app);
        assert.deepEqual(texts(app), ['A thought.']);
        assert.equal(el(app, 'note-search').disabled, true);
        assert.equal(el(app, 'note-list').textContent, 'No notes yet. Click a verse, then + Add note (or press N).');
        assert.equal(el(app, 'note-count').textContent, '0');
    }));

test('with the notes not loaded, new notes’ drafts are still listed', () =>
    withDrafts([LOVED], ([note]) => [
        editDraft(note, 'Loved, all of it.', HOUR), newDraft(THREE_16, 'A new note.', 2 * HOUR),
    ], async (app, { raw: before }) => {
        await openNotes(app);
        assert.deepEqual(texts(app), ['A new note.']);
        assert.equal(raw(app), before, 'and the edit’s is still kept');
        app.failCommand('list_all_notes', null);
        await app.window.gospelGetterLibrary.refresh(['notes']);
        await settle();
        assert.deepEqual(texts(app), ['Loved, all of it.', 'A new note.']);
    }, { failing: { list_all_notes: 'simulated failure' } }));

test('after a relaunch the draft typed is listed, and goes on from there', async () => {
    let storage;
    await withDrafts([], () => [], async (app) => {
        await select(app, 16);
        app.click(app.actions().querySelector('.verse-note-btn'));
        await settle();
        app.type(input(app), 'Typed, then the app quit.');
        app.window.dispatchEvent(new app.window.Event('pagehide'));
        storage = app.storage();
    });
    const app = await openApp({ book: 'John', chapter: 3, keepBookmarks: true, storage });
    try {
        await openNotes(app);
        assert.match(rows(app)[0].meta, /^New note · a (moment|minute) ago$/);
        await goOn(app, rows(app)[0].go);
        assertRestored(app, 'John 3:16', 'Typed, then the app quit.');
    } finally {
        app.close();
    }
});

test('the notes read again leave focus in the drafts, and show what has changed', () =>
    withDrafts([LOVED], () => [newDraft(THREE_16, 'One.', HOUR)], async (app) => {
        await openNotes(app);
        rows(app)[0].go.focus();
        await app.window.gospelGetterLibrary.refresh(['notes']);
        await settle();
        assert.equal(app.document.activeElement, rows(app)[0].go);
        app.window.localStorage.setItem(DRAFTS_KEY, JSON.stringify({ drafts: [newDraft(THREE_16, 'Two.', HOUR)] }));
        await app.window.gospelGetterLibrary.refresh(['notes']);
        await settle();
        assert.deepEqual(texts(app), ['Two.']);
    }));

test('a draft’s text is shown as text, never as markup', () => {
    const hostile = '<img src=x onerror="window.pwned = 1"><script>window.pwned = 1</script> "quoted" & \'more\'';
    return withDrafts([], () => [newDraft(THREE_16, hostile, HOUR)], async (app) => {
        await openNotes(app);
        assert.deepEqual(texts(app), [hostile]);
        assert.equal(section(app).querySelector('img, script'), null);
        assert.equal(app.window.pwned, undefined);
        await goOn(app, rows(app)[0].go);
        assertRestored(app, 'John 3:16', hostile);
    });
});
