// Behavior tests for Skip to passage (`#skip-to-passage`, answered by
// ui-leptos/src/clicks.rs): the page's first Tab stop, which moves focus to
// the active pane's passage and changes nothing else. jsdom has no layout,
// so where the text matters the tests give the verses boxes of their own;
// what's really in view, and the real Tab, are the GUI suite's check
// (tests/gui/src/checks/skip.rs).

import { after, test } from 'node:test';
import assert from 'node:assert/strict';
import { askedSince, bookId, closeBridge, el, frame, select, settle, withApp } from './harness.mjs';

after(closeBridge);

const link = (app) => el(app, 'skip-to-passage');
const focused = (app) => app.document.activeElement;
const heading = (app, root = 'reading-pane') => el(app, root).querySelector('.chapter-main .chapter-heading');

/** What Tab stops at, in page order: every control that's on and shown. */
const tabStops = (app) => [...app.document.querySelectorAll('a[href], button, input, select, textarea, summary, [tabindex]')]
    .filter((node) => node.tabIndex >= 0 && !node.disabled && !node.closest('[hidden]')
        && app.window.getComputedStyle(node).display !== 'none');

/** Enter on the link: a browser's click from the keyboard. True if the browser was left to follow it. */
async function activate(app) {
    link(app).focus();
    const click = new app.window.MouseEvent('click', { bubbles: true, cancelable: true, detail: 0 });
    const followed = link(app).dispatchEvent(click);
    await settle();
    return followed;
}

/** Puts `node` from `top` to `bottom` on screen. */
const box = (node, top, bottom) => {
    node.getBoundingClientRect = () => ({ top, bottom, left: 0, right: 100, width: 100, height: bottom - top, x: 0, y: top });
};

/**
 * Lays the chapter in `root` out as scrolled by `y`, under a bar that ends
 * at 50: its heading, then 20px a verse, then its end's blocks.
 */
function layOut(app, y, root = 'reading-pane') {
    box(el(app, 'top-bar'), 0, 50);
    const blocks = [
        heading(app, root),
        ...el(app, root).querySelectorAll('.chapter-main .chapter-text > .verse'),
        ...el(app, root).querySelectorAll('.chapter-end, .chapter-end ~ *'),
    ];
    blocks.forEach((node, i) => box(node, 50 + 20 * i - y, 70 + 20 * i - y));
}

test('it is the first Tab stop, with the sidebar open or hidden, the Library open and in reading mode', async () => {
    const first = (app) => {
        assert.equal(tabStops(app)[0], link(app));
        assert.equal(link(app).textContent, 'Skip to passage');
    };
    await withApp({}, async (app) => {
        first(app);
        await app.click(el(app, 'sidebar-toggle'));
        first(app);
        app.open('library');
        first(app);
    });
    await withApp({ readerMode: true, storage: { 'gospel-getter-single-key-shortcuts': 'off' } }, async (app) => {
        first(app);
        await activate(app);
        assert.equal(focused(app), heading(app));
    });
});

test('it moves focus to the first verse below the bar, and changes nothing else', () =>
    withApp({ book: 'John', chapter: 3 }, async (app) => {
        layOut(app, 105);
        const before = app.calls.length;
        const [address, steps] = [app.window.location.href, app.window.history.length];
        const stops = tabStops(app).length;
        assert.equal(await activate(app), false, 'the browser doesn’t follow it');
        // The heading and four verses are above the bar, and verse 5 partly.
        assert.equal(focused(app), app.verse(5));
        assert.equal(app.verse(5).getAttribute('tabindex'), '-1');
        // Verse 4's last 3px, only the space under its line, don't count.
        layOut(app, 97);
        await activate(app);
        assert.equal(focused(app), app.verse(5));
        assert.equal(tabStops(app).length, stops, 'no Tab stop more');
        assert.equal(app.window.location.href, address);
        assert.equal(app.window.history.length, steps);
        assert.deepEqual(app.selectedVerseNumbers(), []);
        assert.equal(app.actions(), null, 'no card');
        await frame(app);
        assert.deepEqual(askedSince(app, before), []);
        assert.equal(el(app, 'history-back').getAttribute('aria-disabled'), 'true', 'nothing for Back to return to');
    }));

test('at the chapter’s top it goes to the heading; past the last verse, to what is in view there', () =>
    withApp({ book: 'John', chapter: 3 }, async (app) => {
        layOut(app, 0);
        await activate(app);
        assert.equal(focused(app), heading(app));
        layOut(app, 20 * (1 + 36) + 25);
        await activate(app);
        assert.equal(focused(app), app.document.querySelector('.chapter-main .nav-hint'));
        // Nothing of the chapter in view.
        layOut(app, 5000);
        await activate(app);
        assert.equal(focused(app), heading(app));
    }));

test('a selection stays, and so does its card', () =>
    withApp({ book: 'John', chapter: 3 }, async (app) => {
        await select(app, 16, 17);
        layOut(app, 105);
        await activate(app);
        assert.equal(focused(app), app.verse(5));
        assert.deepEqual(app.selectedVerseNumbers(), [16, 17]);
        assert.ok(app.actions());
    }));

test('in Compare it goes to the verse being read, below the column headings', () =>
    withApp({ book: 'John', chapter: 3, translation: 'web', compare: true }, async (app) => {
        assert.ok(app.isComparing());
        box(el(app, 'top-bar'), 0, 50);
        box(heading(app), -40, -20);
        for (const head of app.document.querySelectorAll('.compare-head')) box(head, 50, 80);
        for (const verse of app.document.querySelectorAll('.chapter-main .verse[data-translation]')) {
            // A verse to a row; the other column's is longer, and still in
            // view where the one being read has gone.
            const top = 10 + 30 * Number(verse.dataset.verse);
            box(verse, top, top + (verse.dataset.translation === 'web' ? 14 : 25));
        }
        await activate(app);
        // Verses 1 and 2 (70 to 84) are under the headings, but for 4px.
        assert.equal(focused(app), app.verse(3, 'web'));
    }));

test('with two passages open it goes to the active one’s, side by side and as tabs', () =>
    withApp({ book: 'John', chapter: 3 }, async (app) => {
        const panes = app.window.gospelGetterPanes;
        const before = app.calls.length;
        await panes.openBeside({ bookId: bookId('Romans'), chapter: 5 });
        await app.idle(before);
        const shape = async () => {
            assert.equal(tabStops(app)[0], link(app));
            for (const [pane, root] of [['second', 'reading-pane-2'], ['first', 'reading-pane']]) {
                el(app, root).dispatchEvent(new app.window.MouseEvent('pointerdown', { bubbles: true }));
                if (panes.active() !== pane) await app.click(app.document.querySelector('.pane-tab[aria-selected="false"]'));
                assert.equal(panes.active(), pane);
                layOut(app, 105, root);
                box(el(app, root).closest('.pane').querySelector('.pane-bar'), 0, 50);
                await activate(app);
                assert.equal(focused(app).closest('#reading-pane, #reading-pane-2').id, root);
                assert.ok(focused(app).matches('.verse[data-verse="5"]'), focused(app).outerHTML);
                assert.equal(panes.active(), pane);
            }
        };
        await shape();
        app.resize(800);
        await settle();
        await shape();
    }));

test('Tab in the welcome and in a dialog never gets out to it', async () => {
    const trapped = (app, panel) => {
        for (const shiftKey of [false, true]) {
            focused(app).blur();
            assert.ok(app.key('Tab', { shiftKey }).defaultPrevented);
            assert.ok(el(app, panel).contains(focused(app)), `${panel}: ${focused(app).id}`);
        }
    };
    await withApp({ fresh: true }, async (app) => {
        await app.until(() => el(app, 'welcome-overlay') && !el(app, 'welcome-overlay').hidden, 'the welcome');
        await settle();
        trapped(app, 'welcome-overlay');
    });
    await withApp({}, async (app) => {
        await app.key('?', { shiftKey: true });
        trapped(app, 'shortcuts-overlay');
    });
});

test('it is offered only by the pieces: not before they load, nor if they fail to', async () => {
    await withApp({ leptos: false }, async (app) => {
        assert.ok(app.document.querySelector('.chapter-main .verse'), 'the chapter shows as plain text');
        assert.equal(link(app).hidden, true);
        assert.ok(!tabStops(app).includes(link(app)));
    });
    await withApp({ leptos: 'late' }, async (app) => {
        assert.equal(link(app).hidden, true);
        await app.loadPieces();
        assert.equal(link(app).hidden, false);
    });
});

test('with no chapter to go to, focus stays on it', () =>
    withApp({ failing: { get_reading: "John 3 couldn't be loaded." } }, async (app) => {
        assert.equal(app.document.querySelector('.chapter-main'), null);
        assert.equal(await activate(app), false);
        assert.equal(focused(app), link(app));
    }));
