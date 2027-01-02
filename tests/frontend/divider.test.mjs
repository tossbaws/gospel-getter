// The divider between the text and the notes beside it
// (ui-leptos/src/divider.rs): a separator the pointer drags and the keys
// move, trading width between the two; saved on this computer and shown
// from the first frame; forgotten when a Width is chosen; and nowhere but
// beside the notes. Against the real backend. jsdom has no layout: `layOut`
// gives the page the real one's for a 1920px window (the stylesheet's own
// is checked in the real app, GUI check 81).

import { after, test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { backend, bookId, clickAndWaitForFrames as clickAndWait, closeBridge, frame, openApp, settle, shown } from './harness.mjs';

const dir = mkdtempSync(join(tmpdir(), 'gospel-getter-frontend-divider-'));
after(async () => {
    await closeBridge();
    rmSync(dir, { recursive: true, force: true });
});

const JOHN = bookId('John');
const KEY = 'gospel-getter-divider';
const ALWAYS = { 'gospel-getter-margin-notes': 'always', 'gospel-getter-sidebar': 'closed' };

/**
 * The text from 349px (594px in reading mode), 732px wide or as wide as the
 * divider says, from 400px to 860px, as the stylesheet has it at Normal;
 * verse n 60n px down it.
 */
const layOut = (windowWidth) => (window) => {
    const html = () => window.document.documentElement;
    Object.defineProperty(window.Element.prototype, 'clientWidth', {
        configurable: true,
        get() { return this === html() ? windowWidth : 0; },
    });
    const measured = window.HTMLElement.prototype.getBoundingClientRect;
    window.HTMLElement.prototype.getBoundingClientRect = function () {
        const box = (top, height, left, width) => ({ top, bottom: top + height, left, right: left + width, width, height, x: left, y: top });
        const set = html().hasAttribute('data-divider') ? 16 * parseFloat(html().style.getPropertyValue('--divider-text')) : 732;
        const text = Math.min(860, Math.max(400, set));
        const left = html().dataset.readerMode === 'on' ? 594 : 349;
        if (this.id === 'top-bar') return box(0, 54, 0, windowWidth);
        if (this.matches('.chapter-main')) return box(100, 5000, left, text);
        if (this.matches('.chapter-main .verse[data-verse]')) return box(100 + 60 * Number(this.dataset.verse), 50, left, text);
        return measured.call(this);
    };
};

/** Opens John 3 with `notes` (each [start, end, body]) beside the text. */
async function withDivider(body, { notes = [[16, 16, 'Love.']], windowWidth = 1920, ...options } = {}) {
    await backend('__reset', { bookId: JOHN, chapter: 3, translationCode: 'kjv' });
    for (const [verseStart, verseEnd, text] of notes) {
        await backend('add_note', { bookId: JOHN, chapter: 3, verseStart, verseEnd, body: text });
    }
    const app = await openApp({
        keepBookmarks: true, width: 1920, setUp: layOut(windowWidth), ...options, storage: { ...ALWAYS, ...options.storage },
    });
    try {
        await frame(app);
        await body(app);
    } finally {
        app.close();
    }
}

const divider = (app) => app.document.querySelector('.text-divider');
const root = (app) => app.document.documentElement;
/** What the divider gives the text, in px (null: the Width's own split). */
const given = (app) => (root(app).hasAttribute('data-divider') ? 16 * parseFloat(root(app).style.getPropertyValue('--divider-text')) : null);
const saved = (app) => app.storage()[KEY];
const notesWidth = (app) => parseFloat(app.document.querySelector('.margin-notes').style.getPropertyValue('--margin-width'));
const choose = (app, group, value) => app.click(app.document.querySelector(`#${group} [data-value="${value}"]`));

function pointer(app, type, x, { target = divider(app), ...init } = {}) {
    const event = new app.window.PointerEvent(type, {
        bubbles: true, cancelable: true, pointerId: 1, isPrimary: true, button: 0, buttons: type === 'pointerup' ? 0 : 1, clientX: x, ...init,
    });
    target.dispatchEvent(event);
    return event;
}

/** Takes hold of the divider at 1093px and moves `by` px, without letting go. */
async function drag(app, by) {
    pointer(app, 'pointerdown', 1093);
    pointer(app, 'pointermove', 1093 + by);
    await frame(app);
}

test('the divider is a separator between the chapter and the notes, one Tab stop, saying how the two share the width', () =>
    withDivider(async (app) => {
        assert.equal(app.document.querySelectorAll('.text-divider').length, 1);
        const el = divider(app);
        const attributes = (names) => Object.fromEntries(names.map((name) => [name, el.getAttribute(name)]));
        assert.deepEqual(attributes(['role', 'tabindex', 'aria-orientation', 'aria-label', 'title']), {
            role: 'separator', tabindex: '0', 'aria-orientation': 'vertical', 'aria-label': 'Text width', title: 'Drag to resize. Double-click to reset.',
        });
        assert.deepEqual(attributes(['aria-valuenow', 'aria-valuemin', 'aria-valuemax', 'aria-valuetext']), {
            'aria-valuenow': '62', 'aria-valuemin': '34', 'aria-valuemax': '73', 'aria-valuetext': 'Text 62%, notes 38%',
        });
        const follows = app.window.Node.DOCUMENT_POSITION_FOLLOWING;
        assert.ok(app.document.querySelector('.chapter-main .chapter-text').compareDocumentPosition(el) & follows);
        assert.ok(el.compareDocumentPosition(app.document.querySelector('.margin-notes')) & follows);
        assert.equal(el.querySelectorAll('button, a, [tabindex]').length, 0);
        assert.deepEqual([given(app), saved(app)], [null, undefined], 'and nothing is set until it’s moved');
        assert.deepEqual(app.consoleErrors, []);
    }));

test('Left, Right, Home and End move it and save it, Enter resets it, and none turns the chapter', () =>
    withDivider(async (app) => {
        const el = divider(app);
        el.focus();
        const before = app.calls.length;
        for (const [key, width, now] of [['ArrowRight', 756, '64'], ['ArrowLeft', 732, '62'], ['ArrowLeft', 708, '60'], ['Home', 400, '34'], ['ArrowLeft', 400, '34'], ['End', 860, '73'], ['ArrowRight', 860, '73']]) {
            const event = await app.key(key, {}, el);
            assert.ok(event.defaultPrevented, `${key} doesn’t scroll`);
            assert.equal(given(app), width, key);
            assert.equal(16 * Number(saved(app)), width, key);
            assert.equal(el.getAttribute('aria-valuenow'), now, key);
            // The notes end where they did.
            assert.equal(notesWidth(app), 732 + 448 - width, key);
        }
        assert.ok((await app.key('Enter', {}, el)).defaultPrevented);
        assert.deepEqual([given(app), saved(app)], [null, undefined]);
        assert.equal(notesWidth(app), 448);
        await app.key('ArrowRight', { ctrlKey: true }, el);
        assert.equal(given(app), 756, 'nor with Ctrl, which turns it elsewhere');
        await app.idle(before);
        assert.equal(app.heading(), 'John 3');
        assert.equal(divider(app), el);
        assert.equal(app.document.activeElement, el, 'and it keeps its focus');
    }));

test('on the divider Alt with an arrow is still Back, and other keys are the page’s', () =>
    withDivider(async (app) => {
        divider(app).focus();
        await app.key('ArrowLeft', { altKey: true }, divider(app));
        assert.equal(given(app), null);
        assert.match(app.toast().textContent + app.document.getElementById('history-back').title, /Nothing earlier/);
        app.key('?', {}, divider(app));
        await settle();
        assert.ok(!app.document.getElementById('shortcuts-overlay').hidden);
        await app.key('ArrowDown', {}, divider(app));
        assert.equal(given(app), null);
    }));

test('dragging moves the text and the notes with the pointer, to its limits, and saves as it ends', () =>
    withDivider(async (app) => {
        await drag(app, 60);
        assert.equal(given(app), 792);
        assert.equal(notesWidth(app), 388);
        assert.ok(root(app).classList.contains('is-dividing'));
        assert.equal(saved(app), undefined, 'not while it moves');
        pointer(app, 'pointermove', 1900);
        await frame(app);
        assert.deepEqual([given(app), notesWidth(app)], [860, 320]);
        // Back through the limit: it's where the pointer is, not behind it.
        pointer(app, 'pointermove', 1093 - 100);
        await frame(app);
        assert.equal(given(app), 632);
        pointer(app, 'pointermove', 0);
        // Let go before the frame: where the pointer left it all the same.
        pointer(app, 'pointerup', 0);
        assert.deepEqual([given(app), notesWidth(app), Number(saved(app))], [400, 780, 25]);
        assert.ok(!root(app).classList.contains('is-dividing'));
        pointer(app, 'pointermove', 1000);
        await frame(app);
        assert.equal(given(app), 400, 'let go');
        assert.deepEqual(app.consoleErrors, []);
    }));

test('the click a drag ends with selects nothing and clears no selection; the next is a click', () =>
    withDivider(async (app) => {
        await clickAndWait(app, app.verse(3), 'list_notes');
        await drag(app, -300);
        pointer(app, 'pointerup', 793);
        app.click(app.verse(5), { detail: 1 });
        await settle();
        assert.deepEqual(app.selectedVerseNumbers(), [3]);
        // A plain press on the divider isn't a click away either.
        pointer(app, 'pointerdown', 793);
        pointer(app, 'pointerup', 793);
        assert.ok(app.click(divider(app), { detail: 1 }).defaultPrevented, 'no text selection starts there');
        assert.deepEqual(app.selectedVerseNumbers(), [3]);
        pointer(app, 'pointerdown', 500, { target: app.verse(5) });
        await clickAndWait(app, app.verse(5), 'list_notes');
        assert.deepEqual(app.selectedVerseNumbers(), [5]);
    }));

test('a press that doesn’t move saves nothing, and a double-click resets', () =>
    withDivider(async (app) => {
        pointer(app, 'pointerdown', 1093);
        pointer(app, 'pointerup', 1093);
        assert.deepEqual([given(app), saved(app)], [null, undefined]);
        await drag(app, 40);
        pointer(app, 'pointerup', 1133);
        assert.equal(Number(saved(app)), 772 / 16);
        divider(app).dispatchEvent(new app.window.MouseEvent('dblclick', { bubbles: true }));
        assert.deepEqual([given(app), saved(app), notesWidth(app)], [null, undefined, 448]);
    }));

test('Escape in a drag puts the divider back and does nothing else', () =>
    withDivider(async (app) => {
        await clickAndWait(app, app.verse(3), 'list_notes');
        for (const [storedRem, before] of [[undefined, null], ['30.0000', 480]]) {
            if (storedRem) {
                divider(app).focus();
                await app.key('Home', {}, divider(app));
                await drag(app, 80);
                pointer(app, 'pointerup', 1173);
            }
            const was = saved(app);
            assert.equal(given(app), before);
            await drag(app, 200);
            assert.notEqual(given(app), before);
            const escape = await app.key('Escape');
            assert.ok(escape.defaultPrevented);
            assert.equal(given(app), before);
            assert.equal(saved(app), was);
            assert.ok(!root(app).classList.contains('is-dividing'));
            assert.deepEqual(app.selectedVerseNumbers(), [3], 'the selection stays');
            assert.equal(root(app).dataset.readerMode, 'on', 'and so does reading mode');
            pointer(app, 'pointermove', 1500);
            pointer(app, 'pointerup', 1500);
            await frame(app);
            assert.equal(given(app), before, 'the rest of the press moves nothing');
        }
        await app.key('Escape');
        assert.deepEqual(app.selectedVerseNumbers(), [], 'the next Escape is the selection’s');
    }, { readerMode: true }));

test('losing the pointer, or the divider, ends the drag and leaves nothing stuck', () =>
    withDivider(async (app) => {
        const ways = {
            pointercancel: () => pointer(app, 'pointercancel', 0),
            lostpointercapture: () => pointer(app, 'lostpointercapture', 0),
            blur: () => app.window.dispatchEvent(new app.window.Event('blur')),
            'a button let go unheard': () => pointer(app, 'pointermove', 0, { buttons: 0 }),
        };
        for (const [way, lose] of Object.entries(ways)) {
            await app.key('Enter', {}, divider(app));
            await drag(app, 40);
            lose();
            assert.ok(!root(app).classList.contains('is-dividing'), way);
            assert.equal(16 * Number(saved(app)), 772, way);
            pointer(app, 'pointermove', 900);
            await frame(app);
            assert.equal(given(app), 772, way);
        }
        // The chapter turned under it.
        await drag(app, 24);
        const before = app.calls.length;
        app.key('ArrowRight');
        await app.waitForHeading('John 4');
        await app.idle(before, 'list_notes');
        await frame(app);
        assert.ok(!root(app).classList.contains('is-dividing'));
        assert.equal(16 * Number(saved(app)), 796);
    }));

test('moving the divider folds an open note, as any change of layout does', () =>
    withDivider(async (app) => {
        // A split is there already: only its width changes.
        const more = app.document.querySelector('.margin-note-more');
        more.hidden = false;
        app.click(more);
        assert.equal(app.document.querySelectorAll('.margin-note.is-open').length, 1);
        await app.key('ArrowRight', {}, divider(app));
        assert.equal(app.document.querySelectorAll('.margin-note.is-open').length, 0);
    }, { storage: { [KEY]: '45' } }));

test('the saved split is there from the first frame, on every chapter, in reading mode too, and shared by both', async () => {
    const storage = { [KEY]: '50.5000' };
    // The pre-paint script's alone: the pieces never load.
    await withDivider(async (app) => assert.equal(given(app), 808), { storage, leptos: false });
    for (const readerMode of [false, true]) {
        await withDivider(async (app) => {
            assert.deepEqual([given(app), notesWidth(app)], [808, 372]);
            assert.equal(divider(app).getAttribute('aria-valuenow'), '68');
        }, { storage, readerMode });
    }
    // A chapter with no notes has the same text; its divider only beside
    // the line that says so, which reading mode doesn't.
    await withDivider(async (app) => {
        assert.deepEqual([shown(app), !!divider(app), given(app)], ['empty', true, 808]);
    }, { storage, notes: [] });
    await withDivider(async (app) => {
        assert.deepEqual([shown(app), !!divider(app), given(app)], ['nothing', false, 808]);
    }, { storage, notes: [], readerMode: true });
});

test('a saved split the divider can’t have written is ignored', async () => {
    for (const bad of ['', '24', '64', '999999', 'NaN', '40rem', '1e1', '0x20', '40;color:red', ' 40']) {
        await withDivider(async (app) => assert.equal(given(app), null, bad), { storage: { [KEY]: bad }, leptos: false });
    }
});

test('what’s saved outlives a window too small for it', () =>
    withDivider(async (app) => {
        assert.equal(given(app), 1008);
        assert.equal(app.document.querySelector('.chapter-main').getBoundingClientRect().width, 860);
        assert.equal(divider(app).getAttribute('aria-valuenow'), '73', 'as it’s shown');
        assert.equal(saved(app), '63');
    }, { storage: { [KEY]: '63' } }));

test('choosing a Width forgets the split, the one chosen already too, from Aa or the palette', () =>
    withDivider(async (app) => {
        const split = () => app.key('ArrowRight', {}, divider(app));
        for (const width of ['normal', 'narrow', 'narrow', 'wide']) {
            await split();
            assert.ok(saved(app), width);
            app.open('aa');
            choose(app, 'width-choices', width);
            assert.deepEqual([given(app), saved(app)], [null, undefined], width);
            assert.equal(app.document.getElementById('width-select').value, width);
            await app.key('Escape');
            await frame(app);
        }
        await split();
        app.key('k', { ctrlKey: true });
        app.type(app.searchInput(), '>width wide');
        await settle();
        app.key('Enter', {}, app.searchInput());
        await settle();
        assert.deepEqual([given(app), saved(app)], [null, undefined], 'the palette');
    }));

/** Imports a backup whose only content is its display settings. */
async function importPreferences(app, name, preferences) {
    const path = join(dir, `${name}.gospel-getter.json`);
    writeFileSync(path, JSON.stringify({
        format: 'gospel-getter-reader-data', format_version: 3, exported_at: '2026-12-20T00:00:00Z', app_version: '2.41.0',
        reading_position: null, bookmarks: [], highlights: [], notes: [], preferences,
    }));
    await app.pick(path);
    app.open('menu');
    let before = app.calls.length;
    app.click(app.document.getElementById('import-data-btn'));
    await app.idle(before);
    const preview = app.document.getElementById('import-overlay').textContent;
    before = app.calls.length;
    app.click(app.document.getElementById('import-confirm'));
    await app.idle(before);
    return preview + app.toast().textContent;
}

test('an import forgets the split only if it changes the Width, and no backup carries it', () =>
    withDivider(async (app) => {
        assert.ok(!JSON.stringify(app.window.gospelGetterPreferences.current()).includes('50'));
        await importPreferences(app, 'same', { width: 'normal', line_spacing: 'relaxed' });
        assert.equal(root(app).dataset.lineSpacing, 'relaxed');
        assert.deepEqual([given(app), saved(app)], [800, '50'], 'the same Width');
        await importPreferences(app, 'wide', { width: 'wide' });
        assert.equal(root(app).dataset.width, 'wide');
        assert.deepEqual([given(app), saved(app)], [null, undefined]);
    }, { storage: { [KEY]: '50' } }));

test('a saved Fill is Wide from the first frame, and a backup’s Fill imports as Wide with nothing skipped', async () => {
    const fill = { 'gospel-getter-width': 'fill' };
    await withDivider(async (app) => assert.equal(root(app).dataset.width, 'wide'), { storage: fill, leptos: false });
    await withDivider(async (app) => {
        assert.equal(root(app).dataset.width, 'wide');
        assert.equal(app.document.getElementById('width-select').value, 'wide');
        assert.equal(app.storage()['gospel-getter-width'], 'wide');
    }, { storage: fill });
    await withDivider(async (app) => {
        const said = await importPreferences(app, 'fill', { width: 'fill' });
        assert.match(said, /wide width/);
        assert.doesNotMatch(said, /skip/i);
        assert.equal(root(app).dataset.width, 'wide');
    });
});

test('there’s no divider with the notes Off or as markers, in Compare, or with two panes open, and it comes back after', async () => {
    await withDivider(async (app) => {
        assert.equal(shown(app), 'markers');
        assert.equal(divider(app), null);
    }, { windowWidth: 1000 });
    await withDivider(async (app) => {
        const gone = async (what) => {
            await app.idle();
            await frame(app);
            assert.equal(app.document.querySelectorAll('.text-divider').length, 0, what);
            assert.equal(saved(app), '50', `${what}: the split is kept`);
        };
        const back = async (what) => {
            await app.idle();
            await frame(app);
            assert.equal(app.document.querySelectorAll('.text-divider').length, 1, `after ${what}`);
        };
        await back('boot');
        choose(app, 'notes-beside-choices', 'off');
        await gone('Off');
        choose(app, 'notes-beside-choices', 'always');
        await back('Off');
        app.key('c');
        await gone('Compare');
        app.key('c');
        await back('Compare');
        app.key('s');
        await gone('two panes');
        app.key('r');
        await gone('two panes, in reading mode');
        app.key('r');
        app.key('x');
        await back('two panes');
    }, { storage: { [KEY]: '50' } });
});
