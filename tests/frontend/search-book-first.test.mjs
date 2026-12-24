// Behavior tests for a word search from the book being read: its verses come
// first in a group of their own, then the rest of the Bible's, each with its
// own Show more, and a book left behind is never shown as the one being
// read. Which verses match, and in what order, is the backend's answer to a
// search without a book, so no reference is written here by hand.

import { after, test } from 'node:test';
import assert from 'node:assert/strict';
import { backend, bookId, closeBridge, settle, withApp } from './harness.mjs';

after(closeBridge);

const $ = (app, id) => app.document.getElementById(id);
const input = (app) => app.searchInput();
const list = (app) => $(app, 'search-results');
const more = (app) => $(app, 'search-more');
const row = (app) => app.document.querySelector('#search-results .search-book-more');
const options = (app) => [...list(app).querySelectorAll('[role="option"]')];
const refsIn = (el) => [...el.querySelectorAll('.search-ref')].map((r) => r.textContent);
const groups = (app) => [...list(app).querySelectorAll('[role="group"]')].map((group) => ({
    heading: $(app, group.getAttribute('aria-labelledby')).textContent,
    refs: refsIn(group),
    row: group.querySelector('.search-book-more')?.textContent ?? null,
}));
const headings = (app) => groups(app).map((g) => g.heading);
const searches = (app, since = 0) => app.calls.slice(since).filter((c) => c.cmd === 'search').map((c) => c.args);
const active = (app) => {
    const id = input(app).getAttribute('aria-activedescendant');
    return id ? $(app, id) : null;
};
const activeRef = (app) => active(app)?.querySelector('.search-ref')?.textContent ?? null;
const thousands = (n) => n.toLocaleString('en');

/** Every match in Bible order, from searches without a book, split by `book`. */
async function matches(query, code, book) {
    const all = [];
    for (;;) {
        const { results } = await backend('search', { query, translationCode: code, offset: all.length });
        if (results.length === 0) break;
        all.push(...results.map((r) => r.reference));
    }
    const inBook = (r) => r.startsWith(`${book} `);
    return { all, inBook: all.filter(inBook), rest: all.filter((r) => !inBook(r)) };
}

/** Does `act`, then waits for the search it leads to. */
async function searching(app, act) {
    const before = app.calls.length;
    act();
    await app.idle(before, 'search');
}

/** The list is sound: each option numbered by its place, and described by its own group's heading. */
function assertSound(app) {
    assert.deepEqual(options(app).map((o) => o.id), options(app).map((_, i) => `palette-option-${i}`));
    const ids = [...list(app).querySelectorAll('.palette-group-label')].map((label) => label.id);
    assert.equal(new Set(ids).size, ids.length, 'each heading has its own id');
    for (const option of options(app)) {
        assert.equal(
            option.getAttribute('aria-describedby'),
            option.closest('[role="group"]').getAttribute('aria-labelledby'),
        );
    }
    const refs = refsIn(list(app));
    assert.equal(new Set(refs).size, refs.length, 'no verse twice');
}

const ROMANS_4 = { book: 'Romans', chapter: 4, translation: 'web' };

test('the book being read comes first: five of its verses, a row for more, then the rest of the Bible', () =>
    withApp(ROMANS_4, async (app) => {
        const { all, inBook, rest } = await matches('righteousness', 'web', 'Romans');
        assert.ok(inBook.length > 5 && inBook.length <= 55 && rest.length > 100, 'fixture');
        await app.search('righteousness');
        assert.equal(searches(app).length, 1, 'one search answers both groups');
        assert.deepEqual(groups(app), [
            {
                heading: `In Romans (${inBook.length})`,
                refs: inBook.slice(0, 5),
                row: `Show ${inBook.length - 5} more in Romans (of ${inBook.length})`,
            },
            { heading: `Rest of the Bible (${rest.length})`, refs: rest.slice(0, 50), row: null },
        ]);
        assert.equal(app.searchStatus(), `${all.length} verses in the WEB, ${inBook.length} in Romans, showing 55.`);
        assert.equal(more(app).hidden, false);
        assert.equal(more(app).textContent, `Show 50 more (of ${rest.length})`);
        assert.equal(active(app), null, 'nothing is chosen until ↓');
        assertSound(app);
    }));

test('five or fewer in the book: all of them, and no row', () =>
    withApp({ book: 'John', chapter: 10, translation: 'web' }, async (app) => {
        const { all, inBook, rest } = await matches('shepherd', 'web', 'John');
        assert.ok(inBook.length > 1 && inBook.length <= 5 && rest.length > 50, 'fixture');
        await app.search('shepherd');
        assert.deepEqual(groups(app), [
            { heading: `In John (${inBook.length})`, refs: inBook, row: null },
            { heading: `Rest of the Bible (${rest.length})`, refs: rest.slice(0, 50), row: null },
        ]);
        // Every verse shown: the status stops counting them.
        await searching(app, () => app.click(more(app)));
        assert.deepEqual(groups(app).map((g) => g.refs), [inBook, rest]);
        assert.equal(app.searchStatus(), `${all.length} verses in the WEB, ${inBook.length} in John.`);
        assert.equal(more(app).hidden, true);
    }));

test('none in the book: one list under Verses, in Bible order, and its words, as ever', () =>
    withApp({ book: 'Ruth', chapter: 1, translation: 'web' }, async (app) => {
        const { all, inBook } = await matches('righteousness', 'web', 'Ruth');
        assert.equal(inBook.length, 0, 'fixture');
        await app.search('righteousness');
        assert.deepEqual(groups(app), [{ heading: 'Verses', refs: all.slice(0, 50), row: null }]);
        assert.equal(app.searchStatus(), `${all.length} verses in the WEB, showing 50.`);
        assert.equal(more(app).textContent, `Show 50 more (of ${all.length})`);
        await searching(app, () => app.click(more(app)));
        assert.deepEqual(groups(app), [{ heading: 'Verses', refs: all.slice(0, 100), row: null }]);
        assert.equal(app.searchStatus(), `${all.length} verses in the WEB, showing 100.`);
        assertSound(app);
    }));

test('every match in the book: one group, paged by the button, with no cap of five', () =>
    withApp({ book: 'Psalms', chapter: 23, translation: 'kjv' }, async (app) => {
        const { all, rest } = await matches('chief musician', 'kjv', 'Psalms');
        assert.ok(rest.length === 0 && all.length > 50 && all.length < 100, 'fixture');
        await app.search('chief musician');
        assert.deepEqual(groups(app), [{ heading: `In Psalms (${all.length})`, refs: all.slice(0, 50), row: null }]);
        assert.equal(app.searchStatus(), `${all.length} verses in the KJV, all in Psalms, showing 50.`);
        assert.equal(more(app).textContent, `Show ${all.length - 50} more (of ${all.length})`);
        await searching(app, () => app.click(more(app)));
        assert.deepEqual(groups(app), [{ heading: `In Psalms (${all.length})`, refs: all, row: null }]);
        assert.equal(app.searchStatus(), `${all.length} verses in the KJV, all in Psalms.`);
        assert.equal(more(app).hidden, true);
        assertSound(app);

        // The only match there is.
        const { all: one } = await matches('"my cup runneth over"', 'kjv', 'Psalms');
        assert.equal(one.length, 1, 'fixture');
        await app.search('"my cup runneth over"');
        assert.deepEqual(groups(app), [{ heading: 'In Psalms (1)', refs: one, row: null }]);
        assert.equal(app.searchStatus(), '1 verse in the KJV, in Psalms.');
    }));

test('a reference, a command and no results are as ever; a book’s name still offers Go to first', () =>
    withApp({ book: 'Ezekiel', chapter: 9, translation: 'web' }, async (app) => {
        await app.search('John 3:16');
        assert.deepEqual(headings(app), ['Go to']);
        assert.equal(app.searchStatus(), 'Press Enter to go there.');
        await app.search('zqxvbn');
        assert.equal(app.searchStatus(), 'No verses in the WEB contain all of: zqxvbn.');
        assert.deepEqual(options(app), []);

        const { all, inBook, rest } = await matches('mark', 'web', 'Ezekiel');
        assert.ok(inBook.length > 0 && rest.length > 0, 'fixture');
        await app.search('mark');
        const [goTo, ...others] = headings(app);
        assert.equal(goTo, 'Go to');
        assert.deepEqual(others.slice(-2), [`In Ezekiel (${inBook.length})`, `Rest of the Bible (${rest.length})`]);
        assert.equal(
            app.searchStatus(),
            `Press Enter to go to Mark 1, or ↓ for the ${all.length} verses in the WEB, ${inBook.length} in Ezekiel.`,
        );
        assert.equal(active(app).textContent, 'Go to Mark 1');
        assertSound(app);
    }));

test('↓ and ↑ go through the book, the row and the rest; Enter on the row adds the book’s next page in place', () =>
    withApp(ROMANS_4, async (app) => {
        const { all, inBook, rest } = await matches('righteousness', 'web', 'Romans');
        await app.search('righteousness');
        app.key('Enter', {}, input(app));
        await settle();
        assert.equal(app.searchPanel().hidden, false, 'Enter does nothing until an option is chosen');

        for (const ref of inBook.slice(0, 5)) {
            app.key('ArrowDown', {}, input(app));
            assert.equal(activeRef(app), ref);
        }
        app.key('ArrowDown', {}, input(app));
        assert.equal(active(app), row(app));
        assert.equal(row(app).getAttribute('aria-selected'), 'true');
        assert.equal(row(app).querySelector('.search-beside'), null, 'not a verse');
        app.key('ArrowDown', {}, input(app));
        assert.equal(activeRef(app), rest[0]);
        app.key('ArrowUp', {}, input(app));
        assert.equal(active(app), row(app));

        const before = app.calls.length;
        await searching(app, () => app.key('Enter', {}, input(app)));
        assert.deepEqual(searches(app, before).map((a) => [a.group, a.offset, a.bookId]), [['book', 5, bookId('Romans')]]);
        assert.equal(app.searchPanel().hidden, false, 'the box stays open');
        assert.equal(app.document.activeElement, input(app));
        assert.equal(app.heading(), 'Romans 4');
        assert.deepEqual(groups(app).map((g) => g.refs), [inBook, rest.slice(0, 50)]);
        assert.equal(row(app), null, 'nothing more in Romans');
        assert.equal(activeRef(app), inBook[5], 'the first new verse is chosen');
        assert.equal(app.searchStatus(), `${all.length} verses in the WEB, ${inBook.length} in Romans, showing ${inBook.length + 50}.`);
        assertSound(app);

        // And Enter opens it.
        const opening = app.calls.length;
        app.key('Enter', {}, input(app));
        await app.idle(opening, 'get_reading');
        assert.equal(app.heading(), inBook[5].replace(/:\d+$/, ''));
    }));

test('the row clicked, or run with Alt+Enter, adds a page of fifty at a time and opens nothing beside', () =>
    withApp({ book: 'Psalms', chapter: 23, translation: 'web' }, async (app) => {
        const { all, inBook } = await matches('yahweh', 'web', 'Psalms');
        assert.ok(inBook.length > 105 && all.length > 1000, 'fixture');
        const [many, total] = [thousands(all.length), thousands(inBook.length)];
        await app.search('yahweh');
        assert.equal(app.searchStatus(), `${many} verses in the WEB, ${total} in Psalms, showing 55.`);
        assert.equal(headings(app)[1], `Rest of the Bible (${thousands(all.length - inBook.length)})`);
        assert.equal(row(app).textContent, `Show 50 more in Psalms (of ${total})`);

        const press = app.click(row(app));
        assert.ok(press.defaultPrevented, 'the box keeps focus');
        await app.idle(0);
        assert.deepEqual(groups(app)[0].refs, inBook.slice(0, 55));
        assert.equal(activeRef(app), inBook[5]);
        assert.equal(app.document.activeElement, input(app));
        assert.equal(app.searchStatus(), `${many} verses in the WEB, ${total} in Psalms, showing 105.`);

        for (let i = 0; i < 50; i++) app.key('ArrowDown', {}, input(app));
        assert.equal(active(app), row(app), 'the row is after them');
        await searching(app, () => app.key('Enter', { altKey: true }, input(app)));
        assert.deepEqual(groups(app)[0].refs, inBook.slice(0, 105));
        assert.equal(activeRef(app), inBook[55]);
        assert.deepEqual([...app.window.gospelGetterPanes.shown()], ['first']);
        assertSound(app);
    }));

test('both Show mores add to their own group, in either order, and at once', async () => {
    const { inBook, rest } = await matches('righteousness', 'web', 'Romans');
    const pressRow = (app) => app.click(row(app));
    const pressMore = (app) => app.click(more(app));
    for (const [first, second] of [[pressRow, pressMore], [pressMore, pressRow]]) {
        for (const together of [false, true]) {
            await withApp(ROMANS_4, async (app) => {
                await app.search('righteousness');
                const before = app.calls.length;
                first(app);
                if (!together) await app.idle(before, 'search');
                second(app);
                await app.idle(before, 'search');
                assert.equal(searches(app, before).length, 2);
                assert.deepEqual(groups(app).map((g) => g.refs), [inBook, rest.slice(0, 100)]);
                assert.equal(more(app).textContent, `Show 50 more (of ${rest.length})`);
                assert.equal(row(app), null);
                assert.equal(activeRef(app), inBook[5]);
                assertSound(app);
            });
        }
    }
});

test('a Show more pressed again while its page is on its way asks for nothing and adds nothing twice', () =>
    withApp(ROMANS_4, async (app) => {
        const { inBook, rest } = await matches('righteousness', 'web', 'Romans');
        await app.search('righteousness');
        const release = app.holdCommand('search');
        const before = app.calls.length;
        app.click(row(app));
        app.click(row(app));
        app.key('Enter', {}, input(app));
        app.click(more(app));
        app.click(more(app));
        await settle();
        assert.deepEqual(searches(app, before).map((a) => a.group), ['book', 'rest']);
        release();
        await app.idle(before, 'search');
        assert.deepEqual(groups(app).map((g) => g.refs), [inBook, rest.slice(0, 100)]);
        assertSound(app);
    }));

test('the arrows moved off the row while its page is on its way keep the option they’re on', () =>
    withApp(ROMANS_4, async (app) => {
        const { rest } = await matches('righteousness', 'web', 'Romans');
        await app.search('righteousness');
        const release = app.holdCommand('search');
        const before = app.calls.length;
        app.click(row(app));
        app.key('ArrowDown', {}, input(app));
        assert.equal(activeRef(app), rest[0]);
        release();
        await app.idle(before, 'search');
        assert.equal(activeRef(app), rest[0]);
    }));

test('AUD-02: typing while a page is on its way: neither group’s more stays, and the page never joins the new words’', () =>
    withApp(ROMANS_4, async (app) => {
        const grace = await matches('grace', 'web', 'Romans');
        await app.search('righteousness');
        const drawn = options(app).filter((o) => o !== row(app));
        const letGo = app.holdAnswer('search');
        const before = app.calls.length;
        app.click(row(app));
        app.type(input(app), 'grace');
        assert.equal(row(app), null, 'gone as soon as the words change');
        assert.equal(more(app).hidden, true);
        assert.ok(options(app).every((o, i) => o === drawn[i]), 'the verses stay as drawn');
        assertSound(app);
        await app.until(() => searches(app, before).some((a) => a.query === 'grace'), 'the new words searched');
        await settle();
        letGo();
        await app.idle(before, 'search');
        assert.deepEqual(groups(app).map((g) => g.refs), [grace.inBook.slice(0, 5), grace.rest.slice(0, 50)]);
        assert.equal(active(app), null);

        // The words typed back before the search: their row is back too.
        app.type(input(app), 'graces');
        assert.equal(row(app), null);
        app.type(input(app), 'grace');
        assert.equal(row(app).textContent, `Show ${grace.inBook.length - 5} more in Romans (of ${grace.inBook.length})`);
        assertSound(app);
        await app.idle(before, 'search');
    }));

test('a page that fails says so, and a page of the other group arriving after it brings nothing back', () =>
    withApp(ROMANS_4, async (app) => {
        await app.search('righteousness');
        const before = app.calls.length;
        const fail = app.holdFailure('search', 'Search failed.');
        app.click(row(app));
        await settle();
        const letGo = app.holdAnswer('search');
        app.click(more(app));
        fail();
        await app.until(() => /^Search failed/.test(app.searchStatus()), 'the failure said');
        letGo();
        await app.idle(before, 'search');
        assert.equal(app.searchStatus(), 'Search failed: Search failed.');
        assert.deepEqual(options(app), []);
    }));

// ---- The book the reader has left is never shown as the one being read.

/** Closes the box, as Escape does. */
function close(app) {
    app.key('Escape', {}, input(app));
    assert.equal(app.searchPanel().hidden, true);
}

/** Opens the box again: at once, no heading names `left`; then the groups are `book`'s. */
async function reopened(app, left, book, code = 'web') {
    const { all, inBook, rest } = await matches('righteousness', code, book);
    const release = app.holdCommand('search');
    const before = app.calls.length;
    app.key('/');
    assert.equal(app.searchPanel().hidden, false);
    assert.equal(input(app).value, 'righteousness');
    assert.deepEqual(headings(app), ['Verses'], `nothing says ${left}`);
    assert.equal(row(app), null);
    assert.equal(more(app).hidden, true);
    assertSound(app);
    release();
    await app.idle(before, 'search');
    assert.deepEqual(headings(app), inBook.length
        ? [`In ${book} (${inBook.length})`, `Rest of the Bible (${rest.length})`]
        : ['Verses']);
    assert.deepEqual(refsIn(list(app)), inBook.length
        ? [...inBook.slice(0, 5), ...rest.slice(0, 50)]
        : all.slice(0, 50));
    assert.equal(searches(app, before).length, 1);
    assertSound(app);
}

test('moved to the next book with →: reopening searches again from it, and never shows the old book’s group', () =>
    withApp({ ...ROMANS_4, chapter: 16 }, async (app) => {
        await app.search('righteousness');
        assert.match(headings(app)[0], /^In Romans /);
        close(app);
        let before = app.calls.length;
        app.key('ArrowRight');
        await app.idle(before, 'get_reading');
        assert.equal(app.heading(), '1 Corinthians 1');
        assert.deepEqual(searches(app, before), [], 'a closed box waits until it’s opened');
        await reopened(app, 'Romans', '1 Corinthians');

        // Another chapter of the same book: nothing to search again.
        close(app);
        before = app.calls.length;
        app.key('ArrowRight');
        await app.idle(before, 'get_reading');
        app.key('/');
        await app.idle(before);
        assert.deepEqual(searches(app, before), []);
        assert.match(headings(app)[0], /^In 1 Corinthians /);

        // Back, twice: into Romans again.
        close(app);
        before = app.calls.length;
        app.key('ArrowLeft');
        await app.idle(before, 'get_reading');
        before = app.calls.length;
        app.key('ArrowLeft');
        await app.idle(before, 'get_reading');
        assert.equal(app.heading(), 'Romans 16');
        await reopened(app, '1 Corinthians', 'Romans');
    }));

test('moved with the picker, to a book with no match and then by Back: the same', () =>
    withApp(ROMANS_4, async (app) => {
        await app.search('righteousness');
        close(app);
        const pick = (selector, text) => [...app.document.querySelectorAll(`#picker ${selector}`)].find((b) => b.textContent === text);
        app.click(pick('.book-item', 'Ruth'));
        await settle();
        let before = app.calls.length;
        app.click(pick('.chapter-btn', '2'));
        await app.idle(before, 'get_reading');
        assert.equal(app.heading(), 'Ruth 2');
        await reopened(app, 'Romans', 'Ruth');
        close(app);
        before = app.calls.length;
        app.key('ArrowLeft', { altKey: true });
        await app.idle(before, 'get_reading');
        assert.equal(app.heading(), 'Romans 4');
        await reopened(app, 'Ruth', 'Romans');
    }));

test('moved by opening a result in another book: the same', () =>
    withApp(ROMANS_4, async (app) => {
        const { rest } = await matches('righteousness', 'web', 'Romans');
        await app.search('righteousness');
        const before = app.calls.length;
        app.click(app.searchResults().find((r) => refsIn(r)[0] === rest[0]));
        await app.idle(before, 'get_reading');
        assert.equal(`${app.heading()}:${app.selectedVerseNumbers()[0]}`, rest[0]);
        await reopened(app, 'Romans', rest[0].replace(/ \d+:\d+$/, ''));
    }));

test('a chapter of another book landing under the open box: it searches again from there', () =>
    withApp({ ...ROMANS_4, chapter: 16 }, async (app) => {
        const { inBook } = await matches('righteousness', 'web', '1 Corinthians');
        await app.search('righteousness');
        close(app);
        const letGo = app.holdCommand('get_reading');
        const before = app.calls.length;
        app.key('ArrowRight');
        app.key('/');
        await settle();
        assert.match(headings(app)[0], /^In Romans /, 'still what’s on screen');
        letGo();
        await app.idle(before, 'search');
        assert.equal(app.heading(), '1 Corinthians 1');
        assert.equal(headings(app)[0], `In 1 Corinthians (${inBook.length})`);
    }));

test('an answer from the old book that comes after the move is never shown as the new one’s', () =>
    withApp({ ...ROMANS_4, chapter: 16 }, async (app) => {
        app.key('/');
        const release = app.holdCommand('search');
        let before = app.calls.length;
        app.type(input(app), 'righteousness');
        await app.until(() => searches(app, before).length === 1, 'the search from Romans');
        close(app);
        const moving = app.calls.length;
        app.key('ArrowRight');
        await app.idle(moving, 'get_reading');
        release();
        await app.idle(before, 'search');
        await reopened(app, 'Romans', '1 Corinthians');
    }));

test('split, a different book on each side: the group is the active side’s, whichever is switched to', () =>
    withApp(ROMANS_4, async (app) => {
        const panes = app.window.gospelGetterPanes;
        await panes.openBeside({ bookId: bookId('Psalms'), chapter: 23, translation: 'web' });
        await settle();
        await app.idle();
        assert.equal(panes.active(), 'second');
        await app.search('righteousness');
        assert.match(headings(app)[0], /^In Psalms /);
        close(app);
        app.key('F6');
        await app.idle();
        assert.equal(panes.active(), 'first');
        await reopened(app, 'Psalms', 'Romans');

        // With the box open, as the side switches under it.
        const before = app.calls.length;
        app.document.querySelector('.pane[data-pane="second"]')
            .dispatchEvent(new app.window.MouseEvent('pointerdown', { bubbles: true }));
        assert.equal(panes.active(), 'second');
        assert.deepEqual(headings(app), app.searchPanel().hidden ? headings(app) : ['Verses']);
        await app.idle(before);
        if (app.searchPanel().hidden) app.key('/');
        await app.idle(before, 'search');
        assert.match(headings(app)[0], /^In Psalms /);
    }));

test('split, another translation on each side: one search in the new side’s, from its book', () =>
    withApp(ROMANS_4, async (app) => {
        const panes = app.window.gospelGetterPanes;
        await panes.openBeside({ bookId: bookId('Psalms'), chapter: 23, translation: 'kjv' });
        await settle();
        await app.idle();
        await app.search('righteousness');
        assert.match(app.searchStatus(), / in the KJV, \d+ in Psalms, /);
        close(app);
        const before = app.calls.length;
        app.key('F6');
        await app.idle(before, 'search');
        app.key('/');
        await app.idle(before);
        assert.deepEqual(searches(app, before).map((a) => [a.translationCode, a.bookId]), [['web', bookId('Romans')]]);
        assert.match(app.searchStatus(), / in the WEB, \d+ in Romans, /);
        assert.match(headings(app)[0], /^In Romans /);
    }));

test('a translation switch searches both groups again in the new one, and their mores go meanwhile', () =>
    withApp(ROMANS_4, async (app) => {
        const { inBook, rest } = await matches('righteousness', 'kjv', 'Romans');
        await app.search('righteousness');
        const release = app.holdCommand('search');
        const before = app.calls.length;
        const select = $(app, 'translation-select');
        select.value = 'kjv';
        select.dispatchEvent(new app.window.Event('change', { bubbles: true }));
        assert.equal(row(app), null);
        assert.equal(more(app).hidden, true);
        release();
        await app.idle(before, 'search');
        assert.deepEqual(groups(app).map((g) => g.refs), [inBook.slice(0, 5), rest.slice(0, 50)]);
        assert.match(app.searchStatus(), / in the KJV, \d+ in Romans, showing 55\.$/);
    }));

test('GG-09: Enter pressed before the answer, then the book changes under it: nothing runs', () =>
    withApp({ ...ROMANS_4, chapter: 16 }, async (app) => {
        const landing = app.holdCommand('get_reading');
        const before = app.calls.length;
        app.key('ArrowRight');
        app.key('/');
        const release = app.holdCommand('search');
        app.type(input(app), 'John 3:16');
        app.key('Enter', {}, input(app));
        landing();
        await app.waitForHeading('1 Corinthians 1');
        release();
        await app.idle(before, 'search');
        assert.equal(app.heading(), '1 Corinthians 1');
        assert.equal(app.searchPanel().hidden, false);
        // Offered still, and Enter pressed now goes there.
        const going = app.calls.length;
        app.key('Enter', {}, input(app));
        await app.idle(going, 'get_reading');
        assert.equal(app.heading(), 'John 3');
    }));
