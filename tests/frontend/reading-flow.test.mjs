// Behavior tests for the Tier 2 reading flow: the chapter ends with a next
// step (the chapters before and after it, as buttons) and its Footnotes
// and Cross references as disclosures that remember being opened.
// Against the real backend and database.

import { after, test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { backend, bookId, card, clickAndWaitForCalls as clickAndWait, closeBridge, el as $, main, openApp, waitFor, withApp } from './harness.mjs';

const dir = mkdtempSync(join(tmpdir(), 'gospel-getter-reading-flow-'));
after(async () => {
    await closeBridge();
    rmSync(dir, { recursive: true, force: true });
});

const steps = (app) => [...main(app).querySelectorAll('.chapter-end .chapter-step')].map((b) => ({
    which: b.classList.contains('chapter-step-prev') ? 'prev' : 'next',
    text: b.textContent.replace(/\s+/g, ' ').trim(),
    label: b.getAttribute('aria-label'),
}));
const toggles = (app, kind) => [...app.document.querySelectorAll(`.disclosure-toggle[data-disclosure="${kind}"]`)];
const bodyOf = (app, toggle) => app.document.getElementById(toggle.getAttribute('aria-controls'));

// ---- The chapter ends with a next step

test('after the last verse come the chapters before and after, as buttons, then the hint', () =>
    withApp({ book: 'John', chapter: 3, translation: 'kjv' }, async (app) => {
        assert.deepEqual(steps(app), [
            { which: 'prev', text: '← John 2', label: 'John 2, previous chapter' },
            { which: 'next', text: 'John 4 →', label: 'John 4, next chapter' },
        ]);
        const end = main(app).querySelector('.chapter-end');
        assert.equal(end.tagName, 'NAV');
        // Straight after the verses, before the chapter's lists.
        const verses = main(app).querySelectorAll('.verse[data-translation]');
        assert.equal(end.previousElementSibling, main(app).querySelector('.chapter-text'));
        assert.equal(end.previousElementSibling.lastElementChild, verses[verses.length - 1]);
        assert.ok(end.nextElementSibling.classList.contains('nav-hint'));
        const hint = end.nextElementSibling;
        assert.equal(hint.textContent.replace(/\s+/g, ' '), 'Use Left arrow and Right arrow to move a chapter at a time, and ? for all keyboard shortcuts.');
        // Three key caps alike; the arrows drawn, their names for screen readers.
        assert.deepEqual([...hint.querySelectorAll('kbd')].map((k) => k.textContent), ['Left arrow', 'Right arrow', '?']);
        assert.equal(hint.querySelectorAll('kbd svg[aria-hidden="true"]').length, 2);
        assert.ok([...hint.querySelectorAll('kbd .visually-hidden')].every((n) => n.nextElementSibling.tagName === 'svg'));
        assert.equal(app.document.querySelectorAll('.nav-hint').length, 1, 'one hint, in the chapter');

        await clickAndWait(app, main(app).querySelector('.chapter-step-next'), 'get_reading');
        assert.equal(app.heading(), 'John 4');
        await clickAndWait(app, main(app).querySelector('.chapter-step-prev'), 'get_reading');
        assert.equal(app.heading(), 'John 3');
    }));

test('the buttons cross books, and the first and last chapters have only one', async () => {
    await withApp({ book: 'Genesis', chapter: 50, translation: 'kjv' }, async (app) => {
        assert.deepEqual(steps(app).map((s) => s.text), ['← Genesis 49', 'Exodus 1 →']);
        await clickAndWait(app, main(app).querySelector('.chapter-step-next'), 'get_reading');
        assert.equal(app.heading(), 'Exodus 1');
    });
    await withApp({ book: 'Genesis', chapter: 1, translation: 'web' }, async (app) => {
        assert.deepEqual(steps(app).map((s) => s.which), ['next']);
        assert.equal(steps(app)[0].text, 'Genesis 2 →');
    });
    await withApp({ book: 'Revelation', chapter: 22, translation: 'kjv' }, async (app) => {
        assert.deepEqual(steps(app).map((s) => s.which), ['prev']);
        assert.equal(steps(app)[0].text, '← Revelation 21');
    });
});

test('the buttons are there in reading mode and while comparing', async () => {
    await withApp({ book: 'John', chapter: 3, readerMode: true }, async (app) => {
        assert.equal(app.document.documentElement.dataset.readerMode, 'on');
        assert.deepEqual(steps(app).map((s) => s.text), ['← John 2', 'John 4 →']);
        await clickAndWait(app, main(app).querySelector('.chapter-step-next'), 'get_reading');
        assert.equal(app.heading(), 'John 4');
    });
    await withApp({ book: 'Psalms', chapter: 23, compare: true }, async (app) => {
        assert.ok(app.isComparing());
        assert.deepEqual(steps(app).map((s) => s.text), ['← Psalms 22', 'Psalms 24 →']);
        // After the passage being compared.
        assert.ok(main(app).querySelector('.chapter-end').previousElementSibling.classList.contains('compare-grid'));
        await clickAndWait(app, main(app).querySelector('.chapter-step-next'), 'get_compare');
        assert.equal(app.heading(), 'Psalms 24');
        assert.ok(app.isComparing());
    });
});

// ---- Every chapter turn opens the chapter at its top

// jsdom has no layout: the page's scroll position is a number the test
// keeps, which scrollTo sets as a browser would.
function fakeScroll(app) {
    let y = 0;
    Object.defineProperty(app.window, 'scrollY', { configurable: true, get: () => y });
    app.window.scrollTo = (x, top) => { y = typeof x === 'object' ? x.top || 0 : top; };
    return { get: () => y, set: (v) => { y = v; } };
}

test('←, → and the top bar’s ‹ and › open the chapter at its top, as the chapter’s end does', () =>
    withApp({ book: 'John', chapter: 3, translation: 'kjv' }, async (app) => {
        const scroll = fakeScroll(app);
        for (const [turn, to] of [
            [() => app.key('ArrowRight'), 'John 4'],
            [() => app.key('ArrowLeft'), 'John 3'],
            [() => app.click($(app, 'chapter-next')), 'John 4'],
            [() => app.click($(app, 'chapter-prev')), 'John 3'],
            [() => app.click(main(app).querySelector('.chapter-step-next')), 'John 4'],
        ]) {
            scroll.set(640);
            await waitFor(app, turn);
            assert.equal(app.heading(), to);
            assert.equal(scroll.get(), 0, `${to} from its top`);
        }
    }));

for (const [side, which, to] of [['next', 'next', 'John 4'], ['prev', 'previous', 'John 2']]) {
    test(`the faded ${which} chapter’s heading opens it at its top`, () =>
        withApp({ book: 'John', chapter: 3, translation: 'kjv' }, async (app) => {
            const scroll = fakeScroll(app);
            scroll.set(640);
            await waitFor(app, () => app.click(app.document.querySelector(`.chapter-side-${side} .chapter-heading-link`)));
            assert.equal(app.heading(), to);
            assert.equal(scroll.get(), 0, `${to} from its top`);
        }));
}

test('with two panes, → opens the active pane’s next chapter at its top and leaves the other pane where it is', () =>
    withApp({ book: 'John', chapter: 3, translation: 'kjv' }, async (app) => {
        // Open beside leaves the second pane active (S13).
        const before = app.calls.length;
        assert.equal(await app.window.gospelGetterPanes.openBeside({ bookId: bookId('Romans'), chapter: 5 }), true);
        await app.idle(before);
        const scrolled = {};
        const column = (name) => app.document.querySelector(`.pane[data-pane="${name}"]`);
        for (const name of ['first', 'second']) {
            Object.defineProperty(column(name), 'scrollTop', {
                configurable: true,
                get: () => scrolled[name],
                set: (y) => { scrolled[name] = y; },
            });
        }
        scrolled.first = 300;
        scrolled.second = 500;
        const heading = (id) => $(app, id).querySelector('.chapter-heading').textContent;
        await waitFor(app, () => app.key('ArrowRight'));
        assert.equal(heading('reading-pane-2'), 'Romans 6');
        assert.equal(heading('reading-pane'), 'John 3');
        assert.equal(scrolled.second, 0, 'the active pane from its top');
        assert.equal(scrolled.first, 300, 'the other pane where it was');
    }));

test('there is no tagline footer', () =>
    withApp({}, async (app) => {
        assert.equal(app.document.querySelector('footer'), null);
        assert.doesNotMatch(app.document.body.textContent, /whole counsel of God/);
    }));

// ---- Footnotes and Cross references are disclosures

test('Footnotes and Cross references start closed, with their counts', () =>
    withApp({ book: 'Psalms', chapter: 23, translation: 'kjv' }, async (app) => {
        const [footnotes] = toggles(app, 'footnotes');
        const [xrefs] = toggles(app, 'xrefs');
        assert.equal(footnotes.textContent, 'Footnotes (4)');
        assert.match(xrefs.textContent, /^Cross references \(\d+\)$/);
        const count = Number(/\((\d+)\)/.exec(xrefs.textContent)[1]);
        assert.equal(bodyOf(app, xrefs).querySelectorAll('.xref-summary-chip').length, 0, 'a closed list has no rows yet');
        for (const toggle of [footnotes, xrefs]) {
            assert.equal(toggle.tagName, 'BUTTON');
            assert.equal(toggle.getAttribute('aria-expanded'), 'false');
            assert.equal(bodyOf(app, toggle).hidden, true);
            // Not shown, though the lists are grids.
            assert.equal(app.window.getComputedStyle(bodyOf(app, toggle)).display, 'none');
        }
        // The cross-references' credit stays in view.
        assert.equal(app.document.querySelector('.xref-credit').closest('[hidden]'), null);
        app.click(xrefs);
        assert.equal(count, bodyOf(app, xrefs).querySelectorAll('.xref-summary-chip').length);
    }));

// The Cross references list's rows as the reader draws them
// (reader_text.rs's `xref_rows`), from the backend's own answer.
const escaped = (text) => text.replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);
const xrefRows = (dto) => dto.currentVerses.filter((v) => v.xrefs.length > 0).map((v) => {
    const chips = v.xrefs.map((x) => {
        const end = x.endVerse == null ? '' : ` data-end-verse="${x.endVerse}"`;
        const note = x.rangeUnavailable ? ' <span class="xref-range-note">(full range not available)</span>' : '';
        return `<span class="xref-summary-item"><button type="button" class="xref-summary-chip" data-book="${x.bookId}" data-chapter="${x.chapter}" data-verse="${x.verse}"${end}>${escaped(x.citation)}</button>${note}</span>`;
    }).join('');
    return `<div class="xref-summary-row">\n${' '.repeat(28)}<span class="xref-summary-verse">${dto.currentChapter}:${v.number}</span>\n${' '.repeat(28)}<span class="xref-summary-chips">${chips}</span>\n${' '.repeat(24)}</div>`;
}).join('');
const reading = (chapter) => backend('get_reading', { bookId: bookId('Psalms'), chapter, translationCode: 'kjv' });

test('a closed Cross references list gets its rows when opened, the same rows an open one is drawn with', async () => {
    const psalm119 = await reading(119);
    const count = psalm119.currentVerses.reduce((n, v) => n + v.xrefs.length, 0);
    assert.ok(count > 800, 'fixture: Psalm 119 has many cross-references');
    let opened;
    await withApp({ book: 'Psalms', chapter: 119, translation: 'kjv' }, async (app) => {
        const [xrefs] = toggles(app, 'xrefs');
        assert.equal(xrefs.textContent, `Cross references (${count})`);
        const list = bodyOf(app, xrefs);
        assert.equal(list.childNodes.length, 0);
        xrefs.focus();
        app.click(xrefs);
        assert.equal(list.hidden, false);
        assert.equal(xrefs.getAttribute('aria-expanded'), 'true');
        assert.equal(list.innerHTML, xrefRows(psalm119));
        assert.equal(list.querySelectorAll('.xref-summary-chip').length, count);
        assert.equal(app.document.activeElement, xrefs, 'focus stays on the toggle');
        opened = app.document.querySelector('.xref-summary').outerHTML;

        // Closed and opened again: the same rows, once.
        app.click(xrefs);
        assert.equal(list.hidden, true);
        app.click(xrefs);
        assert.equal(list.innerHTML, xrefRows(psalm119));

        // A chapter turned with the list open shows the new chapter's rows.
        await clickAndWait(app, main(app).querySelector('.chapter-step-next'), 'get_reading');
        assert.equal(app.heading(), 'Psalms 120');
        const [next] = toggles(app, 'xrefs');
        assert.equal(next.getAttribute('aria-expanded'), 'true');
        assert.equal(bodyOf(app, next).innerHTML, xrefRows(await reading(120)));
    });
    // Saved open, the chapter is drawn with the very list opening it filled.
    await withApp({ book: 'Psalms', chapter: 119, translation: 'kjv', storage: { 'gospel-getter-cross-references': 'open' } }, async (app) => {
        assert.equal(app.document.querySelector('.xref-summary').outerHTML, opened);
    });
    // While comparing, the list is the chapter's, as in a single column.
    await withApp({ book: 'Psalms', chapter: 119, translation: 'kjv', compare: true }, async (app) => {
        assert.ok(app.isComparing());
        app.click(toggles(app, 'xrefs')[0]);
        assert.equal(app.document.querySelector('.xref-summary').outerHTML, opened);
    });
});

test('opening or closing one remembers it, for every chapter and after a restart', async () => {
    let storage;
    await withApp({ book: 'Psalms', chapter: 23, translation: 'kjv' }, async (app) => {
        app.click(toggles(app, 'footnotes')[0]);
        assert.equal(toggles(app, 'footnotes')[0].getAttribute('aria-expanded'), 'true');
        assert.equal(bodyOf(app, toggles(app, 'footnotes')[0]).hidden, false);
        assert.equal(bodyOf(app, toggles(app, 'xrefs')[0]).hidden, true, 'each kind on its own');

        await clickAndWait(app, main(app).querySelector('.chapter-step-next'), 'get_reading');
        assert.equal(app.heading(), 'Psalms 24');
        assert.equal(toggles(app, 'footnotes')[0].getAttribute('aria-expanded'), 'true', 'every chapter');
        assert.equal(bodyOf(app, toggles(app, 'footnotes')[0]).hidden, false);

        app.click(toggles(app, 'xrefs')[0]);
        app.click(toggles(app, 'footnotes')[0]);
        assert.equal(bodyOf(app, toggles(app, 'footnotes')[0]).hidden, true);
        storage = app.storage();
    });
    assert.equal(storage['gospel-getter-footnotes'], 'closed');
    assert.equal(storage['gospel-getter-cross-references'], 'open');
    await withApp({ book: 'Psalms', chapter: 23, translation: 'kjv', storage }, async (app) => {
        assert.equal(toggles(app, 'xrefs')[0].getAttribute('aria-expanded'), 'true');
        assert.equal(bodyOf(app, toggles(app, 'xrefs')[0]).hidden, false);
        assert.equal(bodyOf(app, toggles(app, 'footnotes')[0]).hidden, true);
    });
});

test('a list whose saved state can’t be read starts closed', () =>
    withApp({
        book: 'Psalms',
        chapter: 23,
        translation: 'kjv',
        storage: { 'gospel-getter-footnotes': 'open', 'gospel-getter-cross-references': 'open' },
        // Reading the footnotes' state throws, as a blocked storage does.
        setUp: (window) => {
            const getItem = window.Storage.prototype.getItem;
            window.Storage.prototype.getItem = function (key) {
                if (key === 'gospel-getter-footnotes') throw new window.DOMException('blocked', 'SecurityError');
                return getItem.call(this, key);
            };
        },
    }, async (app) => {
        const [footnotes] = toggles(app, 'footnotes');
        assert.equal(footnotes.getAttribute('aria-expanded'), 'false');
        assert.equal(bodyOf(app, footnotes).hidden, true);
        assert.equal(toggles(app, 'xrefs')[0].getAttribute('aria-expanded'), 'true', 'the other kind, read, as saved');
    }));

test('while comparing, both columns’ footnotes open and close together', () =>
    withApp({ book: 'Psalms', chapter: 23, compare: true, storage: { 'gospel-getter-footnotes': 'open' } }, async (app) => {
        const footnotes = toggles(app, 'footnotes');
        assert.deepEqual(footnotes.map((t) => t.textContent), ['KJV footnotes (4)']);
        assert.equal(bodyOf(app, footnotes[0]).hidden, false);
        app.click(footnotes[0]);
        assert.ok(toggles(app, 'footnotes').every((t) => bodyOf(app, t).hidden));
    }));

test('a chapter with neither shows neither', () =>
    withApp({ book: 'Psalms', chapter: 23, translation: 'web', alterReading: (dto) => ({ ...dto, hasChapterXrefs: false, currentVerses: dto.currentVerses.map((v) => ({ ...v, xrefs: [] })) }) }, async (app) => {
        assert.equal(app.document.querySelector('.disclosure-toggle'), null);
        assert.equal(app.document.querySelector('.footnote-summary, .xref-summary'), null);
        assert.ok(main(app).querySelector('.chapter-end'), 'the buttons still show');
    }));

test('printing a closed Cross references list prints its rows', async () => {
    const psalm23 = await reading(23);
    await withApp({ book: 'Psalms', chapter: 23, translation: 'kjv' }, async (app) => {
        const list = bodyOf(app, toggles(app, 'xrefs')[0]);
        assert.equal(list.childNodes.length, 0);
        app.window.dispatchEvent(new app.window.Event('beforeprint'));
        assert.equal(list.innerHTML, xrefRows(psalm23));
        assert.equal(list.hidden, true, 'still closed on screen');
    });
});

test('printing opens both lists', () =>
    withApp({}, async (app) => {
        const css = [...app.document.querySelectorAll('style')].map((s) => s.textContent).join('\n');
        const print = css.slice(css.indexOf('@media print'));
        assert.match(print, /\.disclosure-body\[hidden\]\s*\{\s*display: block !important;/);
    }));

// ---- The selection card floats over the text

// Lays the page out for placeCard, which jsdom can't: the window, the top
// bar, the reading column, the selected verses and the card's height.
function layout(app, { innerHeight = 800, bar = 56, verses, cardHeight }) {
    const { window, document } = app;
    const rect = (top, bottom, left = 300, right = 800) => ({
        top, bottom, left, right, width: right - left, height: bottom - top, x: left, y: top,
    });
    Object.defineProperty(window, 'innerHeight', { configurable: true, value: innerHeight });
    document.getElementById('top-bar').getBoundingClientRect = () => rect(0, bar, 0, 1280);
    main(app).getBoundingClientRect = () => rect(-2000, 3000);
    for (const [n, [top, bottom]] of Object.entries(verses)) {
        app.verse(Number(n)).getBoundingClientRect = () => rect(top, bottom);
    }
    for (const prop of ['scrollHeight', 'offsetHeight']) {
        Object.defineProperty(card(app), prop, { configurable: true, get: () => cardHeight });
    }
    window.dispatchEvent(new window.Event('resize'));
}

test('selecting puts nothing into the column’s flow: the card floats, and the verses are untouched', () =>
    withApp({ book: 'John', chapter: 3, translation: 'kjv' }, async (app) => {
        const column = [...main(app).children];
        const text = main(app).querySelector('.chapter-text');
        const before = [...text.children];
        const html = before.map((el) => el.innerHTML);
        await clickAndWait(app, app.verse(16), 'list_notes');
        const after = [...text.children];
        // The only new element is the card, straight after the verse; the
        // column around the verses is as it was.
        assert.deepEqual(after.filter((el) => !before.includes(el)), [card(app)]);
        assert.deepEqual([...main(app).children], column);
        assert.equal(card(app).previousElementSibling, app.verse(16));
        assert.equal(app.window.getComputedStyle(card(app)).position, 'absolute');
        // Every verse's own content is exactly as it was.
        assert.deepEqual(before.map((el) => el.innerHTML), html);
        assert.equal(app.verse(16).querySelector('.verse-actions, #selection-card'), null);
        // Out of the flow, in every verse's offsetTop as far as jsdom can tell.
        assert.ok(before.every((el) => el.offsetTop === 0));
    }));

test('the card is a labelled group, next in Tab order after the selection', () =>
    withApp({ book: 'John', chapter: 3, translation: 'web' }, async (app) => {
        app.click(app.verse(16));
        app.click(app.verse(18), { shiftKey: true });
        assert.equal(card(app).getAttribute('role'), 'group');
        assert.equal(card(app).getAttribute('aria-label'), 'Selection: John 3:16–18 (WEB)');
        // In the DOM right after the last selected verse, so Tab from the
        // selection lands on Copy.
        assert.equal(card(app).previousElementSibling, app.verse(18));
        assert.equal(card(app).querySelector('button'), card(app).querySelector('.verse-copy-btn'));
        assert.equal(card(app).firstElementChild, app.actions());
    }));

test('the card goes under the selection, flips above it near the bottom, and docks when neither fits', () =>
    withApp({ book: 'John', chapter: 3, translation: 'kjv' }, async (app) => {
        app.click(app.verse(16));
        app.click(app.verse(17), { shiftKey: true });
        // Room below: under the last selected verse.
        layout(app, { verses: { 16: [200, 260], 17: [268, 300] }, cardHeight: 240 });
        assert.ok(!card(app).classList.contains('is-above'));
        assert.equal(card(app).style.top, `${300 + 2000 + 8}px`);
        assert.equal(card(app).style.maxHeight, '');

        // Near the bottom of the window: above the first selected verse.
        layout(app, { verses: { 16: [600, 660], 17: [668, 720] }, cardHeight: 240 });
        assert.ok(card(app).classList.contains('is-above'));
        assert.equal(card(app).style.top, `${600 + 2000 - 8 - 240}px`);
        const bottom = Number.parseFloat(card(app).style.top) + 240 - 2000;
        assert.ok(bottom <= 600, 'it never covers the selection');

        // Too tall for either side: the roomier side, scrolling inside.
        layout(app, { verses: { 16: [380, 400], 17: [408, 420] }, cardHeight: 500 });
        assert.ok(!card(app).classList.contains('is-docked'));
        assert.equal(card(app).style.maxHeight, `${800 - 420 - 16}px`);

        // A selection filling the window: docked at its bottom.
        layout(app, { verses: { 16: [60, 400], 17: [408, 790] }, cardHeight: 300 });
        assert.ok(card(app).classList.contains('is-docked'));
    }));

test('Esc or a click away closes the card and returns focus to the verse', () =>
    withApp({ book: 'John', chapter: 3, translation: 'kjv' }, async (app) => {
        await clickAndWait(app, app.verse(16), 'list_notes');
        const chip = card(app).querySelector('.xref-citation');
        chip.focus();
        assert.equal(app.document.activeElement, chip);
        app.key('Escape', {}, chip);
        assert.equal(card(app), null);
        assert.deepEqual(app.selectedVerseNumbers(), []);
        assert.equal(app.document.activeElement, app.verse(16));
        assert.equal(app.verse(16).getAttribute('tabindex'), '-1');

        await clickAndWait(app, app.verse(3), 'list_notes');
        card(app).querySelector('.verse-copy-btn').focus();
        app.click(app.document.querySelector('.chapter-main .chapter-heading'));
        assert.equal(card(app), null);
        assert.equal(app.document.activeElement, app.verse(3));

        // Deselecting by clicking the verse again closes it too.
        await clickAndWait(app, app.verse(5), 'list_notes');
        app.click(app.verse(5));
        assert.equal(card(app), null);
    }));

test('a chip’s Go to reads that passage, selected', () =>
    withApp({ book: 'John', chapter: 3, translation: 'kjv' }, async (app) => {
        await clickAndWait(app, app.verse(16), 'list_notes');
        const chip = [...card(app).querySelectorAll('.xref-citation')].find((c) => c.textContent === 'Romans 5:8');
        await clickAndWait(app, chip, 'get_passage');
        await clickAndWait(app, card(app).querySelector('.xref-preview-go'), 'get_reading');
        assert.equal(app.heading(), 'Romans 5');
        assert.deepEqual(app.selectedVerseNumbers(), [8]);
        assert.equal(card(app).previousElementSibling, app.verse(8));
    }));

test('the card works in reading mode', () =>
    withApp({ book: 'John', chapter: 3, readerMode: true }, async (app) => {
        await clickAndWait(app, app.verse(16), 'list_notes');
        assert.ok(card(app));
        assert.equal(card(app).previousElementSibling, app.verse(16));
        app.key('Escape');
        assert.equal(card(app), null);
        assert.equal(app.document.documentElement.dataset.readerMode, 'on', 'Esc closed the card first');
    }));

// ---- Width, and the text size keys

const widthButton = (app, label) => [...$(app, 'width-choices').querySelectorAll('button')].find((b) => b.textContent === label);

test('Width is a row in Aa: Narrow, Normal, Wide and Fill, Normal by default', () =>
    withApp({}, async (app) => {
        app.open('aa');
        const row = $(app, 'width-choices');
        assert.equal(row.getAttribute('role'), 'group');
        assert.equal($(app, row.getAttribute('aria-labelledby')).textContent, 'Width');
        assert.deepEqual([...row.querySelectorAll('button')].map((b) => [b.textContent, b.getAttribute('aria-pressed')]),
            [['Narrow', 'false'], ['Normal', 'true'], ['Wide', 'false'], ['Fill', 'false']]);
        assert.equal(app.document.documentElement.dataset.width, undefined, 'Normal is no attribute: nothing changes');
    }));

test('choosing a width applies it, and it’s remembered after a restart', async () => {
    let storage;
    await withApp({}, async (app) => {
        app.open('aa');
        app.click(widthButton(app, 'Wide'));
        assert.equal(app.document.documentElement.dataset.width, 'wide');
        assert.equal(widthButton(app, 'Wide').getAttribute('aria-pressed'), 'true');
        assert.equal($(app, 'width-select').value, 'wide');
        storage = app.storage();
    });
    assert.equal(storage['gospel-getter-width'], 'wide');
    await withApp({ storage }, async (app) => {
        assert.equal(app.document.documentElement.dataset.width, 'wide');
        app.click(widthButton(app, 'Fill'));
        assert.equal(app.document.documentElement.dataset.width, 'fill');
        assert.equal(app.storage()['gospel-getter-width'], 'fill');
        app.click(widthButton(app, 'Narrow'));
        assert.equal(app.document.documentElement.dataset.width, 'narrow');
        app.click(widthButton(app, 'Normal'));
        assert.equal(app.document.documentElement.dataset.width, undefined);
    });
});

for (const width of ['narrow', 'fill']) test(`Width survives a backup: ${width} exported, then imported into a fresh window`, async () => {
    const path = join(dir, `width-${width}.gospel-getter.json`);
    await withApp({ storage: { 'gospel-getter-width': width } }, async (app) => {
        await app.pick(path);
        await app.exportEverything();
    });
    assert.equal(JSON.parse(readFileSync(path, 'utf8')).preferences.width, width);
    await withApp({}, async (app) => {
        assert.equal(app.document.documentElement.dataset.width, undefined);
        await app.pick(path);
        app.open('menu');
        let before = app.calls.length;
        app.click($(app, 'import-data-btn'));
        await app.idle(before);
        assert.match($(app, 'import-overlay').textContent, new RegExp(`${width} width`));
        before = app.calls.length;
        app.click($(app, 'import-confirm'));
        await app.idle(before);
        assert.equal(app.document.documentElement.dataset.width, width);
        assert.equal(app.storage()['gospel-getter-width'], width);
        assert.equal($(app, 'width-select').value, width);
    });
});

const size = (app) => $(app, 'text-size-select').value;
const ctrl = (app, key, opts = {}, target) => app.key(key, { ctrlKey: true, ...opts }, target);

test('Ctrl+= and Ctrl+- step through the text sizes, clamped at the ends, and Ctrl+0 goes back to Medium', () =>
    withApp({}, async (app) => {
        assert.equal(size(app), 'medium');
        const status = $(app, 'size-status');
        assert.equal(status.getAttribute('role'), 'status');
        assert.equal(status.getAttribute('aria-live'), 'polite');
        assert.ok(status.classList.contains('is-hidden'));

        const first = ctrl(app, '=');
        assert.ok(first.defaultPrevented, 'never the page zoom');
        assert.equal(size(app), 'large');
        assert.equal(app.document.documentElement.dataset.textSize, 'large');
        assert.equal(status.textContent, 'Text size: Large');
        assert.ok(!status.classList.contains('is-hidden'));
        // Aa shows the same size.
        assert.equal($(app, 'text-size-value').textContent, 'Large');

        ctrl(app, '+', { shiftKey: true });
        assert.equal(size(app), 'x-large');
        assert.ok(ctrl(app, '+', { code: 'NumpadAdd' }).defaultPrevented);
        assert.equal(size(app), 'x-large', 'clamped at the largest');
        assert.equal(status.textContent, 'Text size: Extra large');

        for (const expected of ['large', 'medium', 'small', 'small']) {
            assert.ok(ctrl(app, '-').defaultPrevented);
            assert.equal(size(app), expected);
        }
        ctrl(app, '-', { code: 'NumpadSubtract' });
        assert.equal(size(app), 'small', 'clamped at the smallest');
        assert.equal(status.textContent, 'Text size: Small');

        ctrl(app, '0');
        assert.equal(size(app), 'medium');
        assert.equal(app.document.documentElement.dataset.textSize, undefined);
        assert.equal(app.storage()['gospel-getter-text-size'], 'medium');
        ctrl(app, '=', { code: 'NumpadAdd', key: '+' });
        assert.equal(size(app), 'large');
        ctrl(app, '0', { code: 'Numpad0' });
        assert.equal(size(app), 'medium');

        // Without Ctrl, or with Alt, they're nothing to do with size.
        app.key('=');
        app.key('-', { ctrlKey: true, altKey: true });
        assert.equal(size(app), 'medium');
    }));

test('the size keys do nothing while typing in a field', () =>
    withApp({}, async (app) => {
        app.key('/');
        const input = app.searchInput();
        const event = ctrl(app, '=', {}, input);
        assert.ok(event.defaultPrevented, 'still no page zoom');
        assert.equal(size(app), 'medium');
        ctrl(app, '-', {}, input);
        ctrl(app, '0', {}, input);
        assert.equal(size(app), 'medium');
        assert.ok($(app, 'size-status').classList.contains('is-hidden'));
    }));

// ---- Genesis 1 and Revelation 22

const edge = (app, which) => app.document.querySelector(`.chapter-side-${which} .edge-card`);

test('Genesis 1 has a quiet start card where the previous chapter would be', () =>
    withApp({ book: 'Genesis', chapter: 1, translation: 'kjv' }, async (app) => {
        const card = edge(app, 'prev');
        assert.ok(card, 'in the previous chapter’s place, so the column stays put');
        assert.deepEqual([...card.children].map((p) => [p.className, p.textContent]), [
            ['edge-card-title', 'The Old Testament'],
            ['edge-card-detail', 'Genesis · 50 chapters'],
        ]);
        // Presentational: no verses, nothing to click.
        assert.equal(card.closest('.chapter-side').querySelectorAll('.verse, button, a').length, 0);
        assert.equal(edge(app, 'next'), null);
        assert.ok(app.document.querySelector('.chapter-side-next .chapter-heading-link'));
    }));

test('Revelation 22 has “The end of the Bible” where the next chapter would be', () =>
    withApp({ book: 'Revelation', chapter: 22, translation: 'web' }, async (app) => {
        const card = edge(app, 'next');
        assert.deepEqual([...card.children].map((p) => p.textContent), ['The end of the Bible']);
        assert.equal(edge(app, 'prev'), null);
    }));

test('other chapters have no edge card, and comparing shows none', async () => {
    await withApp({ book: 'Malachi', chapter: 4, translation: 'kjv' }, async (app) => {
        assert.equal(app.document.querySelector('.edge-card'), null);
    });
    await withApp({ book: 'Genesis', chapter: 1, compare: true }, async (app) => {
        assert.equal(app.document.querySelector('.edge-card, .chapter-side'), null);
    });
});

// ---- A chapter that couldn't be read

const FAILED = "John 4 couldn't be loaded.";
const toast = (app) => app.document.getElementById('data-status');
const retry = (app) => app.document.querySelector('#reader-notice .reading-retry');

test('a chapter that couldn’t be read says so with a Try again, and the one on screen stays', () =>
    withApp({ book: 'John', chapter: 3, translation: 'kjv' }, async (app) => {
        app.failCommand('get_reading', FAILED);
        const before = app.calls.length;
        app.key('ArrowRight');
        await app.idle(before, 'get_reading');
        assert.equal(app.heading(), 'John 3');
        assert.equal(app.notice(), `${FAILED} Try again`);
        assert.equal(retry(app).tagName, 'BUTTON');
        assert.equal(retry(app).type, 'button');
        // Said where the reader is, too.
        assert.equal(toast(app).textContent, FAILED);
        assert.ok(!toast(app).classList.contains('is-hidden'));
        assert.ok(toast(app).classList.contains('is-error'));
        // Try again asks for the same chapter: still failing, it still
        // says so; once it can be read, it opens and the notice goes.
        await clickAndWait(app, retry(app), 'get_reading');
        assert.equal(app.calls.filter((c) => c.cmd === 'get_reading').at(-1).args.chapter, 4);
        assert.equal(app.heading(), 'John 3');
        assert.equal(app.notice(), `${FAILED} Try again`);
        app.failCommand('get_reading', null);
        await clickAndWait(app, retry(app), 'get_reading');
        assert.equal(app.heading(), 'John 4');
        assert.equal(app.notice(), '');
    }));

test('a chapter that couldn’t be read at startup says so where the chapter would be, and Try again opens it', () =>
    withApp({ book: 'John', chapter: 4, translation: 'kjv', failing: { get_reading: FAILED } }, async (app) => {
        assert.equal(app.notice(), `${FAILED} Try again`);
        assert.equal(main(app), null);
        app.failCommand('get_reading', null);
        await clickAndWait(app, retry(app), 'get_reading');
        assert.equal(app.heading(), 'John 4');
        assert.equal(app.notice(), '');
        // It's where the history starts, as at any startup: a jump can be
        // gone back from to here.
        await app.search('Romans 8');
        const before = app.calls.length;
        app.key('Enter', {}, app.searchInput());
        await app.idle(before, 'get_reading');
        assert.equal(app.heading(), 'Romans 8');
        const back = app.calls.length;
        app.key('ArrowLeft', { altKey: true });
        await app.idle(back, 'get_reading');
        assert.equal(app.heading(), 'John 4');
    }));

test('a failure that arrives after a newer chapter was put on screen says nothing', () =>
    withApp({ book: 'John', chapter: 3, translation: 'kjv' }, async (app) => {
        const fail = app.holdFailure('get_reading', FAILED);
        app.key('ArrowRight');
        const before = app.calls.length;
        app.key('ArrowLeft');
        await app.waitForHeading('John 2');
        fail();
        await app.idle(before);
        assert.equal(app.heading(), 'John 2');
        assert.equal(app.notice(), '');
        assert.ok(toast(app).classList.contains('is-hidden'));
    }));

test('a chapter the Bible doesn’t have changes nothing and says nothing', () =>
    withApp({ book: 'John', chapter: 21, translation: 'kjv' }, async (app) => {
        // The real backend answers a 67th book, and John 22, with no
        // chapter.
        for (const [book, chapter] of [['67', '1'], ['43', '22']]) {
            const inner = app.document.getElementById('reading-pane-inner');
            inner.dataset.nextBook = book;
            inner.dataset.nextChapter = chapter;
            const before = app.calls.length;
            app.key('ArrowRight');
            await app.idle(before, 'get_reading');
            assert.equal(app.heading(), 'John 21');
            assert.ok(toast(app).classList.contains('is-hidden'));
            assert.equal(app.notice(), '');
        }
    }));
