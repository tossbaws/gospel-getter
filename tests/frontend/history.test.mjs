// Behavior tests for passage history: the places the reader jumped to
// this session, Alt+← and Alt+→ (and the palette's Back and Forward, and a
// mouse's back and forward buttons), where each returns to, and what isn't
// recorded.

import { after, test } from 'node:test';
import assert from 'node:assert/strict';
import { askedSince, backend, closeBridge, el, openApp, pickerChapter, settle, waitFor, where, withApp } from './harness.mjs';

after(closeBridge);

// jsdom has no layout: the page's scroll position is a number the test
// keeps, which scrollTo and scrollBy set as a browser would.
function fakeScroll(app) {
    const w = app.window;
    let y = 0;
    Object.defineProperty(w, 'scrollY', { configurable: true, get: () => y });
    w.scrollTo = (x, top) => { y = typeof x === 'object' ? x.top || 0 : top; };
    w.scrollBy = (x, dy) => { y += dy; };
    return { get: () => y, set: (v) => { y = v; } };
}

async function typeCommand(app, text) {
    if (app.searchPanel().hidden) app.key('/');
    app.type(app.searchInput(), text);
    await app.idle(0);
}

const back = (app) => waitFor(app, () => app.key('ArrowLeft', { altKey: true }));
const forward = (app) => waitFor(app, () => app.key('ArrowRight', { altKey: true }));

// Alt+← or Alt+→ where history has nothing: says so, reads nothing.
async function nothingThere(app, key, message) {
    const before = app.calls.length;
    const event = app.key(key, { altKey: true });
    assert.ok(event.defaultPrevented);
    await app.idle(before);
    assert.equal(app.calls.slice(before).filter((c) => c.cmd === 'get_reading').length, 0);
    assert.equal(app.toast().textContent, message);
}

test('a picker jump records; Back and Forward return, and the webview’s own history is never touched', () =>
    withApp({ book: 'John', chapter: 3 }, async (app) => {
        const length = app.window.history.length;
        await waitFor(app, () => app.click(pickerChapter(app, 'Psalms', 23)));
        assert.deepEqual(where(app), ['Psalms 23', []]);
        await back(app);
        assert.deepEqual(where(app), ['John 3', []]);
        await forward(app);
        assert.deepEqual(where(app), ['Psalms 23', []]);
        await nothingThere(app, 'ArrowRight', 'Nothing later in this session.');
        assert.equal(app.window.history.length, length, 'no pushState');
        // A popstate (the webview's own back) reads nothing and pushes nothing.
        const before = app.calls.length;
        app.window.dispatchEvent(new app.window.PopStateEvent('popstate', { state: { bookId: 43, chapter: 3 } }));
        await app.idle(before);
        assert.deepEqual(askedSince(app, before), []);
        assert.equal(app.heading(), 'Psalms 23');
        assert.equal(app.window.history.length, length);
    }));

test('moving on isn’t a jump: ← and →, the end-of-chapter buttons, a neighbor’s heading, [ and ], the translation and compare', () =>
    withApp({ book: 'John', chapter: 3 }, async (app) => {
        await nothingThere(app, 'ArrowLeft', 'Nothing earlier in this session.');
        await waitFor(app, () => app.key('ArrowRight'));
        await waitFor(app, () => app.key('ArrowLeft'));
        await waitFor(app, () => app.click(app.document.querySelector('.chapter-step-next')));
        await waitFor(app, () => app.click(app.document.querySelector('.chapter-side-prev .chapter-heading-link')));
        await waitFor(app, () => app.key(']'));
        await waitFor(app, () => app.key('['));
        assert.equal(app.heading(), 'John 1');
        app.open('translation');
        await waitFor(app, () => app.click(app.document.querySelector('#translation-choices [data-value="web"]')));
        app.key('Escape', {}, app.document.activeElement);
        await waitFor(app, () => app.key('c'), 'get_compare');
        app.key('c');
        await app.idle(0);
        await nothingThere(app, 'ArrowLeft', 'Nothing earlier in this session.');
        await nothingThere(app, 'ArrowRight', 'Nothing later in this session.');
    }));

test('Back returns to where the reader left: the chapter they’d moved on to, scrolled as it was', () =>
    withApp({ book: 'John', chapter: 3 }, async (app) => {
        const scroll = fakeScroll(app);
        await waitFor(app, () => app.key('ArrowRight'));
        scroll.set(640);
        await waitFor(app, () => app.click(pickerChapter(app, 'Psalms', 23)));
        scroll.set(120);
        await back(app);
        assert.deepEqual(where(app), ['John 4', []]);
        assert.equal(scroll.get(), 640);
        await forward(app);
        assert.deepEqual(where(app), ['Psalms 23', []]);
        assert.equal(scroll.get(), 120, 'forward too returns to where Psalm 23 was left');
    }));

test('a turn after a jump moves that place on: Back from the next jump returns to the chapter turned to', () =>
    withApp({ book: 'John', chapter: 3 }, async (app) => {
        const scroll = fakeScroll(app);
        await waitFor(app, () => app.click(pickerChapter(app, 'Psalms', 23)));
        scroll.set(500);
        await waitFor(app, () => app.key('ArrowRight'));
        assert.deepEqual(where(app), ['Psalms 24', []]);
        assert.equal(scroll.get(), 0, 'the turn opens Psalm 24 at its top');
        scroll.set(300);
        await waitFor(app, () => app.click(pickerChapter(app, 'Romans', 5)));
        await back(app);
        assert.deepEqual(where(app), ['Psalms 24', []]);
        assert.equal(scroll.get(), 300, 'scrolled as it was left');
        await back(app);
        assert.deepEqual(where(app), ['John 3', []]);
        await nothingThere(app, 'ArrowLeft', 'Nothing earlier in this session.');
    }));

test('search: Go to and a verse result record, with the verses they landed on', () =>
    withApp({ book: 'John', chapter: 3, translation: 'web' }, async (app) => {
        const scroll = fakeScroll(app);
        await app.search('rom 5:8');
        await waitFor(app, () => app.key('Enter', {}, app.searchInput()));
        assert.deepEqual(where(app), ['Romans 5', [8]]);
        scroll.set(900);
        await app.search('brother keeper');
        const result = app.searchResults().find((r) => r.querySelector('.search-ref').textContent === 'Genesis 4:9');
        await waitFor(app, () => app.click(result));
        assert.deepEqual(where(app), ['Genesis 4', [9]]);
        await back(app);
        assert.deepEqual(where(app), ['Romans 5', [8]], 'the landed verse, selected again');
        assert.equal(scroll.get(), 900);
        await back(app);
        assert.deepEqual(where(app), ['John 3', []]);
        await forward(app);
        await forward(app);
        assert.deepEqual(where(app), ['Genesis 4', [9]]);
    }));

test('a cross-reference’s Go to and a chapter-end cross-reference record; Back is what “Back returns” always meant', () =>
    withApp({ book: 'John', chapter: 3, translation: 'kjv' }, async (app) => {
        await waitFor(app, () => app.click(app.verse(16)), 'list_notes');
        const chip = [...app.document.querySelectorAll('#selection-card .xref-citation')].find((c) => c.textContent === 'Romans 5:8');
        await waitFor(app, () => app.click(chip), 'get_passage');
        await waitFor(app, () => app.click(app.document.querySelector('#xref-preview .xref-preview-go')));
        assert.deepEqual(where(app), ['Romans 5', [8]]);
        await back(app);
        assert.equal(app.heading(), 'John 3');

        const toggle = app.document.querySelector('.xref-summary .disclosure-toggle');
        if (toggle.getAttribute('aria-expanded') !== 'true') app.click(toggle);
        const listed = [...app.document.querySelectorAll('.xref-summary-chip')].find((c) => c.textContent === '1 John 4:9–10');
        await waitFor(app, () => app.click(listed));
        assert.deepEqual(where(app), ['1 John 4', [9, 10]]);
        await back(app);
        assert.equal(app.heading(), 'John 3');
        await forward(app);
        assert.deepEqual(where(app), ['1 John 4', [9, 10]], 'the newer jump replaced Romans 5 ahead');
    }));

test('the Library’s rows record: a bookmark, a highlight and a note', async () => {
    // Saved before the app opens, as a reader's earlier session would.
    await backend('__reset', { bookId: 19, chapter: 23, translationCode: 'kjv' });
    await backend('add_bookmark', { bookId: 43, chapter: 3, verseStart: 16, verseEnd: 16 });
    await backend('set_highlight', { bookId: 45, chapter: 5, verseStart: 8, verseEnd: 8, color: 'yellow' });
    await backend('add_note', { bookId: 1, chapter: 1, verseStart: 1, verseEnd: 1, body: 'In the beginning.' });
    await withApp({ book: 'Psalms', chapter: 23, translation: 'kjv', keepBookmarks: true }, async (app) => {
        for (const [tab, selector, expected] of [
            ['bookmarks', '#bookmark-list .bookmark-open', ['John 3', [16]]],
            ['highlights', '#highlight-list .bookmark-open', ['Romans 5', [8]]],
            ['notes', '#note-list .bookmark-open', ['Genesis 1', [1]]],
        ]) {
            app.openLibrary(tab);
            await app.idle(0);
            const row = app.document.querySelector(selector);
            assert.ok(row, tab);
            await waitFor(app, () => app.click(row));
            assert.deepEqual(where(app), expected, tab);
            await back(app);
            assert.equal(app.heading(), 'Psalms 23', tab);
            app.key('Escape', {}, app.document.activeElement);
        }
    });
});

test('the welcome’s places to start, Random chapter and the palette’s Go to record', () =>
    withApp({ book: 'John', chapter: 3, fresh: true }, async (app) => {
        const row = app.document.querySelector('.welcome-start-row');
        assert.ok(row && !app.document.getElementById('welcome-overlay').hidden, 'a fresh install opens the welcome');
        await waitFor(app, () => app.click(row));
        const first = app.heading();
        await back(app);
        const start = app.heading();
        await forward(app);
        assert.equal(app.heading(), first);

        // Random chapter, from the picker or the palette.
        // Pinned (the last book's last chapter): a pick of the chapter already open records nothing.
        app.window.Math.random = () => 0.999999;
        await waitFor(app, () => app.click(app.document.getElementById('random-chapter-btn')));
        const random = app.heading();
        assert.equal(random, 'Revelation 22');
        assert.notEqual(random, first, 'Random chapter must land away from the open chapter, or nothing is recorded');
        await back(app);
        assert.equal(app.heading(), first);
        await forward(app);
        assert.equal(app.heading(), random);

        // The palette's Go to.
        await app.search('ps 23');
        await waitFor(app, () => app.key('Enter', {}, app.searchInput()));
        assert.equal(app.heading(), 'Psalms 23');
        await back(app);
        assert.equal(app.heading(), random);
        assert.ok(start);
    }));

test('a jump after going back drops the places ahead', () =>
    withApp({ book: 'John', chapter: 3 }, async (app) => {
        await waitFor(app, () => app.click(pickerChapter(app, 'Mark', 1)));
        await waitFor(app, () => app.click(pickerChapter(app, 'Luke', 1)));
        await back(app);
        assert.equal(app.heading(), 'Mark 1');
        await waitFor(app, () => app.click(pickerChapter(app, 'Acts', 2)));
        await nothingThere(app, 'ArrowRight', 'Nothing later in this session.');
        await back(app);
        assert.equal(app.heading(), 'Mark 1');
        await back(app);
        assert.equal(app.heading(), 'John 3');
        await nothingThere(app, 'ArrowLeft', 'Nothing earlier in this session.');
    }));

test('history keeps the last 50 places', () =>
    withApp({ book: 'Genesis', chapter: 1 }, async (app) => {
        // 55 jumps, to Psalms 1–55: with Genesis 1, 56 places.
        for (let n = 1; n <= 55; n++) await waitFor(app, () => app.click(pickerChapter(app, 'Psalms', n)));
        let backs = 0;
        for (;;) {
            const before = app.calls.length;
            app.key('ArrowLeft', { altKey: true });
            await app.idle(before);
            if (!app.calls.slice(before).some((c) => c.cmd === 'get_reading')) break;
            backs += 1;
        }
        assert.equal(backs, 49);
        assert.equal(app.heading(), 'Psalms 6', 'the oldest kept place');
        assert.equal(app.toast().textContent, 'Nothing earlier in this session.');
    }));

test('Alt+← and Alt+→ do nothing while typing; a mouse’s back and forward buttons work', () =>
    withApp({ book: 'John', chapter: 3 }, async (app) => {
        await waitFor(app, () => app.click(pickerChapter(app, 'Psalms', 23)));
        app.key('/');
        const before = app.calls.length;
        const typed = app.key('ArrowLeft', { altKey: true }, app.searchInput());
        assert.ok(!typed.defaultPrevented, 'the box keeps its own Alt+←');
        await app.idle(before);
        assert.equal(app.heading(), 'Psalms 23');
        app.key('Escape', {}, app.searchInput());

        const mouse = (button) => app.window.dispatchEvent(new app.window.MouseEvent('mouseup', { button, bubbles: true, cancelable: true }));
        await waitFor(app, () => mouse(3));
        assert.equal(app.heading(), 'John 3');
        await waitFor(app, () => mouse(4));
        assert.equal(app.heading(), 'Psalms 23');
    }));

test('the palette’s Back and Forward, disabled with a reason at the ends', () =>
    withApp({ book: 'John', chapter: 3 }, async (app) => {
        const command = (label) => [...app.document.querySelectorAll('#search-results .search-command')]
            .find((el) => el.querySelector('.palette-label').textContent === label);
        const reason = (label) => {
            const el = command(label);
            return el.getAttribute('aria-disabled') === 'true' ? el.querySelector('.palette-reason').textContent : null;
        };
        await typeCommand(app, '>back');
        assert.equal(reason('Back'), 'Nothing earlier in this session');
        assert.equal(command('Back').querySelector('kbd').textContent, 'Alt+←');
        assert.equal(command('Back').getAttribute('aria-keyshortcuts'), 'Alt+ArrowLeft');
        app.key('Escape', {}, app.searchInput());

        await waitFor(app, () => app.click(pickerChapter(app, 'Psalms', 23)));
        await typeCommand(app, '>back');
        assert.equal(reason('Back'), null);
        // ("back" begins "backup" too, Export data…'s, listed first.)
        await waitFor(app, () => app.click(command('Back')));
        assert.equal(app.heading(), 'John 3');
        await typeCommand(app, '>forward');
        assert.equal(reason('Forward'), null);
        await waitFor(app, () => app.key('Enter', {}, app.searchInput()));
        assert.equal(app.heading(), 'Psalms 23');
        await typeCommand(app, '>forward');
        assert.equal(reason('Forward'), 'Nothing later in this session');
    }));

test('a chapter from the picker or Random chapter starts at its top, as [ and ] do; a verse jump goes to the verse; Back still restores', () =>
    withApp({ book: 'John', chapter: 3 }, async (app) => {
        const scroll = fakeScroll(app);
        const centred = [];
        app.window.Element.prototype.scrollIntoView = function () { centred.push(this); };

        // The sidebar's chapter, from the top.
        scroll.set(800);
        await waitFor(app, () => app.click(pickerChapter(app, 'Psalms', 23)));
        assert.deepEqual(where(app), ['Psalms 23', []]);
        assert.equal(scroll.get(), 0);
        // The chapter already on screen stays where the reader is in it.
        scroll.set(500);
        await waitFor(app, () => app.click(pickerChapter(app, 'Psalms', 23)));
        assert.equal(scroll.get(), 500);

        // Random chapter (the last book's last chapter), and [.
        app.window.Math.random = () => 0.999999;
        await waitFor(app, () => app.click(app.document.getElementById('random-chapter-btn')));
        assert.deepEqual(where(app), ['Revelation 22', []]);
        assert.equal(scroll.get(), 0);
        scroll.set(700);
        await waitFor(app, () => app.key('['));
        assert.deepEqual(where(app), ['Jude 1', []]);
        assert.equal(scroll.get(), 0);

        // The popover's chapter, from the top too.
        scroll.set(650);
        app.resize(900);
        app.click(app.document.getElementById('ref-btn'));
        await waitFor(app, () => app.click(pickerChapter(app, 'Romans', 8)));
        assert.deepEqual(where(app), ['Romans 8', []]);
        assert.equal(scroll.get(), 0);

        // A jump to a verse goes to the verse, not the top.
        scroll.set(300);
        await app.search('rom 5:8');
        await waitFor(app, () => app.key('Enter', {}, app.searchInput()));
        assert.deepEqual(where(app), ['Romans 5', [8]]);
        assert.equal(scroll.get(), 300, 'not sent to the top');
        assert.equal(centred.at(-1), app.verse(8));

        // Back still returns to each place as it was left: Romans 8 at
        // 300, then Jude 1 (where [ moved on to from Random's Revelation
        // 22) at 650.
        await back(app);
        assert.deepEqual(where(app), ['Romans 8', []]);
        assert.equal(scroll.get(), 300);
        await back(app);
        assert.deepEqual(where(app), ['Jude 1', []]);
        assert.equal(scroll.get(), 650);
    }));

// GG-20261026-2: a step that can't be read leaves the history as it was.
test('a Back that fails changes nothing: Back again reaches the place it skipped, and Forward returns', () =>
    withApp({ book: 'John', chapter: 3 }, async (app) => {
        await waitFor(app, () => app.click(pickerChapter(app, 'Psalms', 23)));
        await waitFor(app, () => app.click(pickerChapter(app, 'Romans', 8)));
        assert.equal(app.heading(), 'Romans 8');
        app.failReading();
        await back(app);
        assert.equal(app.heading(), 'Romans 8', 'still on screen');
        assert.match(app.notice(), /simulated get_reading failure/);
        app.failReading(false);
        await back(app);
        assert.deepEqual(where(app), ['Psalms 23', []], 'not John 3');
        await forward(app);
        assert.deepEqual(where(app), ['Romans 8', []]);
        await nothingThere(app, 'ArrowRight', 'Nothing later in this session.');
        await back(app);
        await back(app);
        assert.deepEqual(where(app), ['John 3', []]);
    }));

test('a Forward that fails changes nothing either, and Try again takes the step', () =>
    withApp({ book: 'John', chapter: 3 }, async (app) => {
        await waitFor(app, () => app.click(pickerChapter(app, 'Psalms', 23)));
        await waitFor(app, () => app.click(pickerChapter(app, 'Romans', 8)));
        await back(app);
        await back(app);
        assert.equal(app.heading(), 'John 3');
        app.failReading();
        await forward(app);
        assert.equal(app.heading(), 'John 3');
        await nothingThere(app, 'ArrowLeft', 'Nothing earlier in this session.');
        app.failReading(false);
        // Try again reads Psalm 23 as the step it was, not as a chapter
        // turn from John 3 (which would put Psalm 23 in John 3's place).
        const retry = app.document.querySelector('#reader-notice .reading-retry');
        assert.equal(retry.textContent, 'Try again');
        await waitFor(app, () => app.click(retry));
        assert.equal(app.heading(), 'Psalms 23');
        await back(app);
        assert.equal(app.heading(), 'John 3');
        await forward(app);
        await forward(app);
        assert.equal(app.heading(), 'Romans 8');
    }));

// GG-W02: a jump or a step that takes over from one still on its way
// keeps the place the reader left (nothing is on screen to leave
// meanwhile), and the one taken over from never lands: Recent places gains
// the place left and the place landed on, never a place passed on the way.

// Recent places, newest first, as the ▾ menu lists them.
function recentRows(app) {
    const toggle = el(app, 'recent-places-toggle');
    const menu = el(app, 'recent-places-menu');
    app.click(toggle);
    assert.ok(!menu.hidden, 'Recent places is open');
    const rows = [...menu.querySelectorAll('.recent-item')].map((r) => r.textContent);
    app.click(toggle);
    assert.ok(menu.hidden, 'Recent places is closed');
    return rows;
}

// Starts a navigation (`start`) whose reading's answer is held, once its
// `get_reading` has been sent: the function returned lets the answer go and
// waits until it's been put to use (or dropped).
async function heldReading(app, start, what) {
    const release = app.holdAnswer('get_reading');
    const before = app.calls.length;
    start();
    await app.until(() => app.calls.slice(before).some((c) => c.cmd === 'get_reading'), what);
    const call = app.calls.slice(before).find((c) => c.cmd === 'get_reading');
    return async () => {
        release();
        await app.until(() => call.done, `${what}, answered`);
        await settle();
    };
}

for (const first of ['the first', 'the second']) {
    test(`a jump that takes over from one on its way keeps the place left, and the first never lands (${first} answered first)`, () =>
        withApp({ book: 'Genesis', chapter: 1, translation: 'kjv' }, async (app) => {
            const scroll = fakeScroll(app);
            await waitFor(app, () => app.click(pickerChapter(app, 'John', 3)));
            await waitFor(app, () => app.key('ArrowRight'));
            assert.equal(app.heading(), 'John 4');
            scroll.set(640);
            assert.deepEqual(recentRows(app), ['John 3 · KJV', 'Genesis 1 · KJV'], 'John 4, turned to, isn’t listed yet');
            const since = app.calls.length;
            const a = await heldReading(app, () => app.click(pickerChapter(app, 'Psalms', 23)), 'Psalm 23’s reading');
            const b = await heldReading(app, () => app.click(pickerChapter(app, 'Romans', 8)), 'Romans 8’s reading');
            if (first === 'the first') {
                await a();
                assert.equal(app.heading(), 'John 4', 'the jump taken over from never lands');
                await b();
            } else {
                await b();
                await a();
            }
            await app.idle(since);
            assert.equal(app.heading(), 'Romans 8');
            assert.deepEqual(recentRows(app), ['Romans 8 · KJVyou are here', 'John 4 · KJV', 'John 3 · KJV', 'Genesis 1 · KJV']);
            await back(app);
            assert.deepEqual(where(app), ['John 4', []]);
            assert.equal(scroll.get(), 640, 'scrolled as it was left');
        }));
}

test('a second Back before the first is read goes back two and keeps the place left; the place passed isn’t recorded', () =>
    withApp({ book: 'John', chapter: 3, translation: 'kjv' }, async (app) => {
        await waitFor(app, () => app.click(pickerChapter(app, 'Psalms', 23)));
        await waitFor(app, () => app.click(pickerChapter(app, 'Romans', 8)));
        await waitFor(app, () => app.click(pickerChapter(app, 'Genesis', 1)));
        await waitFor(app, () => app.key('ArrowRight'));
        assert.equal(app.heading(), 'Genesis 2');
        assert.deepEqual(recentRows(app), ['Genesis 1 · KJV', 'Romans 8 · KJV', 'Psalms 23 · KJV', 'John 3 · KJV']);
        const since = app.calls.length;
        const first = await heldReading(app, () => app.key('ArrowLeft', { altKey: true }), 'the first Back’s reading');
        const second = await heldReading(app, () => app.key('ArrowLeft', { altKey: true }), 'the second Back’s reading');
        await first();
        assert.equal(app.heading(), 'Genesis 2', 'the first Back never lands');
        await second();
        await app.idle(since);
        assert.deepEqual(where(app), ['Psalms 23', []]);
        assert.deepEqual(recentRows(app), ['Psalms 23 · KJVyou are here', 'Genesis 2 · KJV', 'Genesis 1 · KJV', 'Romans 8 · KJV', 'John 3 · KJV']);
    }));

// A chapter turn isn't a history navigation: one that overtakes a jump's
// reading lets the jump settle, so the next jump still has a place to leave.
test('a chapter turn that overtakes a jump on its way lets it settle: the next jump records the place left', () =>
    withApp({ book: 'John', chapter: 3, translation: 'kjv' }, async (app) => {
        const since = app.calls.length;
        const jumped = await heldReading(app, () => app.click(pickerChapter(app, 'Psalms', 23)), 'Psalm 23’s reading');
        await waitFor(app, () => app.key('ArrowRight'));
        assert.equal(app.heading(), 'John 4');
        await jumped();
        await app.idle(since);
        assert.equal(app.heading(), 'John 4', 'the turn, newer, stays');
        await waitFor(app, () => app.click(pickerChapter(app, 'Romans', 8)));
        assert.deepEqual(recentRows(app), ['Romans 8 · KJVyou are here', 'John 4 · KJV']);
        await back(app);
        assert.deepEqual(where(app), ['John 4', []]);
    }));

// C2-01: a mouse's back and forward buttons wait while a dialog is open,
// as Alt+← and Alt+→ do: the note editor, adding on John 3:16, keeps the
// chapter behind it, and its "Other notes" stay John 3:16's. Once it's
// closed, they go back and forward again.
const otherNotes = (app) => [...app.document.querySelectorAll('#note-others-list .note-others-body')].map((b) => b.textContent);
const noteEditorOpen = (app) => !app.document.getElementById('note-overlay').hidden;
const mouseButton = (app, button) => app.window.dispatchEvent(new app.window.MouseEvent('mouseup', { button, bubbles: true, cancelable: true }));

test('C2-01: a mouse’s back and forward buttons wait while the note editor is open, which lists only its own passage’s notes', async () => {
    await backend('__reset', { bookId: 19, chapter: 23, translationCode: 'kjv' });
    await backend('add_note', { bookId: 45, chapter: 8, verseStart: 28, verseEnd: 28, body: 'All things.' });
    await backend('add_note', { bookId: 43, chapter: 3, verseStart: 16, verseEnd: 16, body: 'Loved.' });
    // Another passage's note, in the same chapter: the editor on 3:16 never
    // lists it (note_text::lists_others has the rule's own tests).
    await backend('add_note', { bookId: 43, chapter: 3, verseStart: 17, verseEnd: 17, body: 'Not to condemn.' });
    await withApp({ book: 'Psalms', chapter: 23, translation: 'kjv', keepBookmarks: true }, async (app) => {
        // Romans 8:28, then John 3:16, each from its note's Library row.
        for (const [reference, heading] of [['Romans 8:28', 'Romans 8'], ['John 3:16', 'John 3']]) {
            app.openLibrary('notes');
            await app.idle(0);
            const row = [...app.document.querySelectorAll('#note-list .note-item')]
                .find((r) => r.textContent.includes(reference));
            await waitFor(app, () => app.click(row.querySelector('.bookmark-open')));
            assert.equal(app.heading(), heading);
        }
        assert.deepEqual(where(app), ['John 3', [16]]);
        await app.idle(0);
        app.click(app.actions().querySelector('.verse-note-btn'));
        await app.until(() => noteEditorOpen(app), 'the note editor');
        await app.idle(0);
        assert.deepEqual(otherNotes(app), ['Loved.']);

        for (const button of [3, 4]) {
            const before = app.calls.length;
            const event = new app.window.MouseEvent('mouseup', { button, bubbles: true, cancelable: true });
            app.window.dispatchEvent(event);
            await app.idle(before);
            assert.ok(event.defaultPrevented, 'the webview doesn’t go back either');
            assert.equal(app.calls.slice(before).filter((c) => c.cmd === 'get_reading').length, 0, `button ${button} reads nothing`);
            assert.deepEqual(where(app), ['John 3', [16]]);
            assert.ok(noteEditorOpen(app));
            assert.deepEqual(otherNotes(app), ['Loved.'], 'John 3:16’s, not another passage’s');
        }

        // Closed (nothing typed), the buttons go back and forward again.
        app.click(app.document.getElementById('note-cancel'));
        await app.until(() => !noteEditorOpen(app), 'the editor to close');
        await waitFor(app, () => mouseButton(app, 3));
        assert.deepEqual(where(app), ['Romans 8', [28]]);
        await waitFor(app, () => mouseButton(app, 4));
        assert.deepEqual(where(app), ['John 3', [16]]);
    });
});
