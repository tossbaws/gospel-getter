// Margin notes in reading mode: the reader's notes on the chapter in the
// open space to the right of the text, each beside its first verse (on the
// verse number in Flowing), a thin rule beside a range's verses, notes that
// would overlap stacked downward in verse order; a marker after each noted
// verse where the window is too narrow; none while comparing, or with Aa's
// "Notes beside the text" Off (or out of reading mode, by default), a
// setting kept on this computer and never in a backup ("Always", outside
// reading mode, is notes-beside.test.mjs's). Read-only: a note's reference
// line opens the selection card with its verses selected, and a long
// note's "more" opens it in place. Against the real backend.
// jsdom has no layout: `layOut` gives the page one.

import { after, test } from 'node:test';
import assert from 'node:assert/strict';
import { backend, bookId, cardNotes, clickAndWaitForFrames as clickAndWait, closeBridge, frame, openApp, settle, shown, shownText } from './harness.mjs';

after(closeBridge);

const JOHN = bookId('John');
const MATTHEW = bookId('Matthew');

/**
 * A laid-out page, set up before the page's scripts run: the window
 * `width` px wide (as the page's root says), the reading column from 420px
 * to 1180px and 100px down, verse n 60n px down the column (50px tall, its
 * number 2px lower), each margin note 40px tall (its words' full height
 * while it's open in place), a note's words cut short at 180px, 20px a
 * line, and nothing scrolled.
 */
function layOut(width) {
    return (window) => {
        const html = () => window.document.documentElement;
        Object.defineProperty(window.Element.prototype, 'clientWidth', {
            configurable: true,
            get() { return this === html() ? width : 0; },
        });
        const lines = (el) => 20 * (el.innerHTML.split('<br>').length);
        const isBody = (el) => el.classList.contains('margin-note-body');
        const isOpen = (el) => !!el.closest('.margin-note.is-open');
        Object.defineProperty(window.Element.prototype, 'scrollHeight', {
            configurable: true,
            get() { return isBody(this) ? lines(this) : 0; },
        });
        Object.defineProperty(window.Element.prototype, 'clientHeight', {
            configurable: true,
            get() { return !isBody(this) ? 0 : isOpen(this) ? lines(this) : Math.min(lines(this), 180); },
        });
        Object.defineProperty(window.HTMLElement.prototype, 'offsetHeight', {
            configurable: true,
            get() {
                if (!this.classList.contains('margin-note')) return 0;
                return isOpen(this) ? lines(this.querySelector('.margin-note-body')) : 40;
            },
        });
        const measured = window.HTMLElement.prototype.getBoundingClientRect;
        window.HTMLElement.prototype.getBoundingClientRect = function () {
            const box = (top, height, left = 420, right = 1180) => ({ top, bottom: top + height, left, right, width: right - left, height, x: left, y: top });
            if (this.id === 'top-bar') return box(0, 54, 0, width);
            if (this.matches('#reading-pane-inner .chapter-main, #reading-pane-2-inner .chapter-main')) return box(100, 5000);
            if (this.matches('.chapter-main .verse[data-verse]')) return box(100 + 60 * Number(this.dataset.verse), 50);
            if (this.matches('.chapter-main .verse-num')) {
                return box(102 + 60 * Number(this.closest('.verse').dataset.verse), 12);
            }
            return measured.call(this);
        };
    };
}

/** Adds notes (each [start, end, body], in `book` `chapter`) before the app opens. */
async function seed(notes, book = JOHN, chapter = 3, translationCode = 'kjv') {
    await backend('__reset', { bookId: book, chapter, translationCode });
    const added = [];
    for (const [verseStart, verseEnd, body] of notes) {
        added.push(await backend('add_note', { bookId: book, chapter, verseStart, verseEnd, body }));
    }
    return added;
}

async function withMargin(notes, options, body) {
    await seed(notes, options.bookId ?? JOHN, options.chapter ?? 3, options.translation ?? 'kjv');
    const app = await openApp({
        book: 'John', chapter: 3, readerMode: true, keepBookmarks: true, setUp: layOut(options.width ?? 1600), ...options,
    });
    try {
        await frame(app);
        await body(app);
    } finally {
        app.close();
    }
}

const margin = (app) => app.document.querySelector('.chapter-main .margin-notes');
const marginNotes = (app) => [...app.document.querySelectorAll('.margin-notes .margin-note')].map((note) => ({
    label: note.getAttribute('aria-label'),
    reference: note.querySelector('.margin-note-ref').textContent,
    body: shownText(note.querySelector('.margin-note-body')),
    top: note.style.top,
}));
const markers = (app) => [...app.document.querySelectorAll('.chapter-main .verse .margin-marker')].map((m) => ({
    verse: Number(m.closest('.verse').dataset.verse),
    label: m.getAttribute('aria-label'),
}));

test('in reading mode the notes sit in the margin beside their verses, in verse order, as a labelled landmark', () =>
    withMargin([[21, 21, 'Light.'], [16, 18, 'For God so loved.\nThe world.'], [16, 16, 'Again on 16.']], {}, async (app) => {
        assert.equal(shown(app), 'margin');
        const aside = margin(app);
        assert.equal(aside.getAttribute('role'), 'complementary');
        assert.equal(aside.getAttribute('aria-label'), 'Your notes');
        // After the chapter's text in reading order.
        const text = app.document.querySelector('.chapter-main .chapter-text');
        assert.ok(text.compareDocumentPosition(aside) & app.window.Node.DOCUMENT_POSITION_FOLLOWING);
        // In verse order, as the card lists them (16 before 16–18).
        assert.deepEqual(marginNotes(app), [
            { label: 'Note on John 3:16', reference: 'John 3:16', body: 'Again on 16.', top: '960px' },
            // Would overlap the one above: stacked below it, 8px apart.
            { label: 'Note on John 3:16–18', reference: 'John 3:16–18', body: 'For God so loved.\nThe world.', top: '1008px' },
            { label: 'Note on John 3:21', reference: 'John 3:21', body: 'Light.', top: '1260px' },
        ]);
        // The range's rule runs beside verses 16 to 18.
        const rules = [...aside.querySelectorAll('.margin-rule')];
        assert.equal(rules.length, 1);
        assert.equal(rules[0].getAttribute('aria-hidden'), 'true');
        assert.deepEqual([rules[0].style.top, rules[0].style.height], ['960px', '170px']);
        // 1600px wide, the column ending at 1180px: 420px beside it, less
        // the gap and the edge (42px).
        assert.equal(aside.style.getPropertyValue('--margin-width'), '378px');
        // The notes are buttons a keyboard reaches; nothing traps focus.
        for (const button of aside.querySelectorAll('.margin-note-ref')) assert.equal(button.type, 'button');
        assert.deepEqual(app.consoleErrors, []);
    }));

test('in Flowing a note sits beside its verse number', () =>
    withMargin([[16, 16, 'On the number.']], { storage: { 'gospel-getter-layout': 'flowing' } }, async (app) => {
        assert.equal(app.document.documentElement.dataset.layout, 'flowing');
        assert.deepEqual(marginNotes(app).map((n) => n.top), ['962px']);
    }));

test('a margin note’s reference line opens the card with its verses selected and the note in it; a short note’s words do nothing', () =>
    withMargin([[16, 18, 'For God so loved.'], [21, 21, 'Light.']], {}, async (app) => {
        const reference = margin(app).querySelector('.margin-note-ref');
        assert.equal(reference.tagName, 'BUTTON', 'Enter and Space press it');
        assert.equal(reference.title, 'Edit');
        assert.equal(reference.getAttribute('aria-label'), 'Edit note on John 3:16–18');
        await clickAndWait(app, margin(app).querySelector('.margin-note[data-note-id] .margin-note-ref'), 'list_notes');
        assert.deepEqual(app.selectedVerseNumbers(), [16, 17, 18]);
        assert.deepEqual(cardNotes(app), ['For God so loved.']);
        // A click on a short note's words does nothing: the selection stays
        // (the click goes no further, where a click away would clear it),
        // and nothing opens in place.
        const light = noteWith(app, 'Light.');
        app.click(light.querySelector('.margin-note-body'));
        await frame(app);
        assert.deepEqual(app.selectedVerseNumbers(), [16, 17, 18]);
        assert.deepEqual(cardNotes(app), ['For God so loved.']);
        assert.equal(light.className, 'margin-note');
        assert.ok(light.querySelector('.margin-note-more').hidden);
        // Its reference opens it.
        await clickAndWait(app, light.querySelector('.margin-note-ref'), 'list_notes');
        assert.deepEqual(app.selectedVerseNumbers(), [21]);
        assert.deepEqual(cardNotes(app), ['Light.']);
        assert.ok(!app.document.getElementById('note-overlay') || app.document.getElementById('note-overlay').hidden, 'no editor');
    }));

const LONG = Array.from({ length: 13 }, (_, i) => `Line ${i + 1}.`).join('\n');
const LONG_TOO = LONG.replaceAll('Line', 'Point');
const noteWith = (app, text) => [...margin(app).querySelectorAll('.margin-note')].find((n) => n.textContent.includes(text));
const more = (note) => note.querySelector('.margin-note-more');
const openNotes = (app) => [...app.document.querySelectorAll('.margin-note.is-open')].map((n) => n.querySelector('.margin-note-ref').textContent);
/** What a note shows of its fold: its classes' state and its button. */
const foldOf = (note) => ({
    folded: note.classList.contains('is-folded'), open: note.classList.contains('is-open'),
    button: more(note).hidden ? null : more(note).textContent, expanded: more(note).getAttribute('aria-expanded'),
    label: more(note).getAttribute('aria-label'),
});
const FOLDED = { folded: true, open: false, button: 'more', expanded: 'false' };
const OPEN = { folded: false, open: true, button: 'less', expanded: 'true' };
const nothingSelected = (app) => {
    assert.deepEqual(app.selectedVerseNumbers(), []);
    assert.equal(app.document.getElementById('selection-card')?.isConnected ?? false, false, 'no card');
};

test('“more” opens a long note in place, over the notes below it, and “less” folds it; nothing is selected and no card opens', () =>
    withMargin([[5, 5, LONG], [6, 6, 'Short.'], [16, 18, LONG_TOO]], {}, async (app) => {
        const long = noteWith(app, 'Line 13.');
        const label = (word) => `${word} of the note on John 3:5`;
        const tops = marginNotes(app).map((n) => n.top);
        assert.deepEqual(foldOf(long), { ...FOLDED, label: label('More') });
        assert.equal(more(long).getAttribute('aria-controls'), long.querySelector('.margin-note-body').id);
        const before = app.calls.length;
        app.click(more(long));
        assert.deepEqual(foldOf(long), { ...OPEN, label: label('Less') });
        assert.ok(long.offsetHeight > 40);
        nothingSelected(app);
        // Placed again in the same layout (a font came in, say): still
        // open, and no note moved.
        app.window.dispatchEvent(new app.window.Event('resize'));
        await frame(app);
        assert.deepEqual(openNotes(app), ['John 3:5']);
        assert.deepEqual(marginNotes(app).map((n) => n.top), tops);
        app.click(more(long));
        assert.deepEqual(foldOf(long), { ...FOLDED, label: label('More') });
        app.window.dispatchEvent(new app.window.Event('resize'));
        await frame(app);
        assert.deepEqual(foldOf(long), { ...FOLDED, label: label('More') });
        assert.deepEqual(marginNotes(app).map((n) => n.top), tops);
        nothingSelected(app);
        // But for the reading place, which the page saves by itself once a
        // chapter has been still for 400 ms: on a slow runner that's now.
        const asked = app.calls.slice(before).map((c) => c.cmd).filter((cmd) => cmd !== 'save_reading_position');
        assert.deepEqual(asked, [], 'the backend was asked nothing');
        assert.deepEqual(app.consoleErrors, []);
    }));

test('a click on a long note’s words opens and folds it, unless it ends a text selection; its reference line opens the card', () =>
    withMargin([[5, 5, LONG], [6, 6, 'Short.']], {}, async (app) => {
        const long = noteWith(app, 'Line 13.');
        const words = long.querySelector('.margin-note-body');
        app.click(words);
        assert.deepEqual(openNotes(app), ['John 3:5']);
        app.window.getSelection().selectAllChildren(words);
        app.click(words);
        assert.deepEqual(openNotes(app), ['John 3:5'], 'its words being selected, to copy');
        app.window.getSelection().removeAllRanges();
        app.click(words);
        assert.deepEqual(openNotes(app), []);
        nothingSelected(app);
        await clickAndWait(app, long.querySelector('.margin-note-ref'), 'list_notes');
        assert.deepEqual(app.selectedVerseNumbers(), [5]);
        assert.equal(cardNotes(app).length, 1);
        assert.deepEqual(openNotes(app), []);
    }));

test('one note is open at a time, and Escape folds it before it does anything else', () =>
    withMargin([[5, 5, LONG], [16, 18, LONG_TOO]], {}, async (app) => {
        const [first, second] = [noteWith(app, 'Line 13.'), noteWith(app, 'Point 13.')];
        app.click(more(first));
        app.click(more(second));
        assert.deepEqual(openNotes(app), ['John 3:16–18']);
        assert.equal(more(first).textContent, 'more');
        assert.equal(more(first).getAttribute('aria-expanded'), 'false');
        const readingMode = () => app.document.documentElement.dataset.readerMode === 'on';
        // A selection, and reading mode: both wait for the next Escapes.
        await clickAndWait(app, app.verse(20), 'list_notes');
        assert.deepEqual(openNotes(app), ['John 3:16–18'], 'a verse click leaves it open');
        let event = await app.key('Escape');
        assert.ok(event.defaultPrevented, 'consumed');
        assert.deepEqual(openNotes(app), []);
        assert.deepEqual(app.selectedVerseNumbers(), [20]);
        assert.ok(readingMode());
        event = await app.key('Escape');
        assert.ok(event.defaultPrevented);
        assert.deepEqual(app.selectedVerseNumbers(), []);
        assert.ok(readingMode());
        await app.key('Escape');
        assert.ok(!readingMode(), 'as today');
    }));

test('an open popover takes Escape before the note open under it', () =>
    withMargin([[5, 5, LONG]], {}, async (app) => {
        app.click(more(noteWith(app, 'Line 13.')));
        app.open('aa');
        await app.key('Escape');
        assert.ok(app.surface('aa').hidden, 'Aa closed first');
        assert.deepEqual(openNotes(app), ['John 3:5'], 'the note still open');
        await app.key('Escape');
        assert.deepEqual(openNotes(app), []);
    }));

test('a chapter turn and any change of layout fold the open note', () =>
    withMargin([[5, 5, LONG]], { storage: { 'gospel-getter-margin-notes': 'always' } }, async (app) => {
        const choose = (group, value) => app.click(app.document.querySelector(`#${group} [data-value="${value}"]`));
        const changes = {
            resize: () => {
                app.window.innerWidth += 10;
                app.window.dispatchEvent(new app.window.Event('resize'));
            },
            Width: () => choose('width-choices', 'fill'),
            'text size': () => app.click(app.document.getElementById('text-size-up')),
            'notes setting': () => choose('notes-beside-choices', 'reading'),
        };
        for (const [what, change] of Object.entries(changes)) {
            app.click(more(noteWith(app, 'Line 13.')));
            assert.deepEqual(openNotes(app), ['John 3:5'], what);
            change();
            await frame(app);
            assert.equal(shown(app), 'margin', what);
            assert.deepEqual(openNotes(app), [], what);
            assert.equal(more(noteWith(app, 'Line 13.')).textContent, 'more', what);
        }
        // Away and back: folded, and Escape has nothing to fold.
        app.click(more(noteWith(app, 'Line 13.')));
        for (const [key, heading] of [['ArrowRight', 'John 4'], ['ArrowLeft', 'John 3']]) {
            const before = app.calls.length;
            app.key(key);
            await app.waitForHeading(heading);
            await app.idle(before, 'list_notes');
            await frame(app);
            assert.deepEqual(openNotes(app), [], heading);
        }
        assert.equal(more(noteWith(app, 'Line 13.')).textContent, 'more');
        await app.key('Escape');
        assert.equal(app.document.documentElement.dataset.readerMode, undefined, 'Escape left reading mode');
    }));

test('a margin note shows its Markdown, and a reference in it goes to its passage rather than opening the card', () =>
    withMargin([[16, 16, '**Loved**: see Rom 5:8\n- the world\n- whosoever']], {}, async (app) => {
        const body = margin(app).querySelector('.margin-note-body');
        assert.ok(body.classList.contains('note-text'));
        assert.equal(body.querySelector('strong').textContent, 'Loved');
        assert.deepEqual([...body.querySelectorAll('li')].map((li) => li.textContent), ['the world', 'whosoever']);
        const link = body.querySelector('a.note-ref-link');
        assert.equal(link.textContent, 'Rom 5:8');
        await clickAndWait(app, link, 'get_reading');
        await app.waitForHeading('Romans 5');
        assert.deepEqual(app.selectedVerseNumbers(), [8]);
    }));

test('the margin follows the notes as they are added, edited, deleted and restored', () =>
    withMargin([], {}, async (app) => {
        assert.equal(shown(app), 'nothing', 'no notes, no margin');
        assert.equal(margin(app), null);
        // Added from the card.
        await clickAndWait(app, app.verse(20), 'list_notes');
        app.click(app.actions().querySelector('.verse-note-btn'));
        app.type(app.document.getElementById('note-input'), 'Truth comes to the light.');
        await settle();
        await clickAndWait(app, app.document.getElementById('note-save'), 'list_all_notes');
        assert.equal(shown(app), 'margin');
        assert.deepEqual(marginNotes(app).map((n) => [n.reference, n.body, n.top]), [['John 3:20', 'Truth comes to the light.', '1200px']]);
        // Edited.
        app.click(app.document.querySelector('.verse-notes .note-edit'));
        app.type(app.document.getElementById('note-input'), 'Edited.');
        await settle();
        await clickAndWait(app, app.document.getElementById('note-save'), 'list_all_notes');
        assert.deepEqual(marginNotes(app).map((n) => n.body), ['Edited.']);
        // Deleted, then restored with Undo.
        app.click(app.document.querySelector('.verse-notes .note-edit'));
        await clickAndWait(app, app.document.getElementById('note-delete'), 'list_all_notes');
        assert.equal(margin(app), null);
        assert.equal(shown(app), 'nothing');
        await clickAndWait(app, app.status().querySelector('.status-undo'), 'list_all_notes');
        assert.deepEqual(marginNotes(app).map((n) => n.body), ['Edited.']);
    }));

test('too narrow for the margin: a marker after each noted verse opens the card with its note', () =>
    withMargin([[16, 18, 'For God so loved.'], [21, 21, 'Light.']], { width: 1400 }, async (app) => {
        // 220px beside the column: under 14rem once the gap and the edge
        // are taken.
        assert.equal(shown(app), 'markers');
        assert.equal(margin(app), null);
        assert.deepEqual(markers(app), [
            { verse: 16, label: 'Note on John 3:16–18' },
            { verse: 21, label: 'Note on John 3:21' },
        ]);
        const marker = app.verse(21).querySelector('.margin-marker');
        assert.equal(marker.type, 'button');
        await clickAndWait(app, marker, 'list_notes');
        assert.deepEqual(app.selectedVerseNumbers(), [21]);
        assert.deepEqual(cardNotes(app), ['Light.']);
    }));

test('a note on a verse the translation does not number sits by the verse before it, marked, and opens across the gap', () =>
    withMargin([[21, 21, 'The verse the BSB leaves out.']], {
        book: 'Matthew', chapter: 17, translation: 'bsb', bookId: MATTHEW,
    }, async (app) => {
        assert.equal(app.document.querySelector('.chapter-main .verse[data-verse="21"]'), null);
        const [note] = marginNotes(app);
        assert.equal(note.label, 'Note on Matthew 17:21');
        assert.equal(note.reference, 'Matthew 17:21 (not numbered in this translation)');
        assert.equal(margin(app).querySelector('.margin-note-ref').getAttribute('aria-label'), 'Edit note on Matthew 17:21 (not numbered in this translation)');
        assert.equal(note.top, '1200px', 'beside verse 20');
        assert.ok(margin(app).querySelector('.margin-note').classList.contains('is-elsewhere'));
        await clickAndWait(app, margin(app).querySelector('.margin-note-ref'), 'list_notes');
        assert.deepEqual(app.selectedVerseNumbers('bsb'), [20, 22]);
        assert.deepEqual(cardNotes(app), ['The verse the BSB leaves out.']);
    }));

test('none while comparing, out of reading mode, or with the setting Off; the setting is remembered and never backed up', async () => {
    let storage;
    const choice = (app, label) => [...app.document.querySelectorAll('#notes-beside-choices button')].find((b) => b.textContent === label);
    await withMargin([[16, 16, 'For God so loved.']], {}, async (app) => {
        assert.equal(shown(app), 'margin');
        // Aa's "Notes beside the text": In reading mode by default.
        app.open('aa');
        const off = choice(app, 'Off');
        const reading = choice(app, 'In reading mode');
        assert.equal(reading.getAttribute('aria-pressed'), 'true');
        app.click(off);
        await frame(app);
        assert.equal(off.getAttribute('aria-pressed'), 'true');
        assert.equal(reading.getAttribute('aria-pressed'), 'false');
        assert.equal(app.document.documentElement.dataset.marginNotes, 'off');
        assert.equal(shown(app), 'nothing');
        assert.equal(margin(app), null);
        // Not a display setting a backup carries.
        const exported = JSON.parse(JSON.stringify(app.window.gospelGetterPreferences.current()));
        assert.deepEqual(Object.keys(exported).sort(), ['compare', 'layout', 'line_spacing', 'reading_mode', 'text_size', 'theme', 'width']);
        app.click(reading);
        await frame(app);
        assert.equal(shown(app), 'margin');
        // Compare: no room, no margin.
        app.click(app.document.getElementById('compare-btn'));
        await app.idle(0, 'get_compare');
        await frame(app);
        assert.equal(shown(app), 'nothing');
        assert.equal(margin(app), null);
        app.click(app.document.getElementById('compare-btn'));
        await app.idle();
        await frame(app);
        assert.equal(shown(app), 'margin');
        // Out of reading mode: none.
        app.click(app.document.getElementById('reader-exit'));
        await frame(app);
        assert.equal(shown(app), 'nothing');
        assert.equal(margin(app), null);
        assert.equal(app.document.querySelectorAll('.margin-marker').length, 0);
        // Off again, for the restart.
        app.click(app.document.getElementById('reader-mode-btn'));
        app.open('aa');
        app.click(off);
        await frame(app);
        assert.equal(shown(app), 'nothing');
        storage = app.storage();
    });
    assert.equal(storage['gospel-getter-margin-notes'], 'off');
    await withMargin([[16, 16, 'For God so loved.']], { storage }, async (app) => {
        assert.equal(app.document.documentElement.dataset.marginNotes, 'off', 'applied before the first frame');
        app.open('aa');
        assert.equal(choice(app, 'Off').getAttribute('aria-pressed'), 'true');
        assert.equal(shown(app), 'nothing');
    });
});

// GG32-16: a reflow of either pane's chapter places the margin's notes
// again, the second pane's too (reading mode shows it alone once it's
// active, the margin in it). jsdom has no ResizeObserver: this one is the
// test's to tell.
test('a reflow of the second pane’s chapter places its margin notes again, as the first pane’s does', async () => {
    await seed([[16, 16, 'Again on 16.']]);
    const observed = [];
    let shift = 0;
    const setUp = (window) => {
        layOut(1600)(window);
        window.ResizeObserver = class {
            constructor(callback) { this.callback = callback; }
            observe(el) { observed.push({ el, observer: this }); }
            unobserve() {}
            disconnect() {}
        };
        // Verses `shift` px further down than laid out: a reflow above them.
        const laidOut = window.HTMLElement.prototype.getBoundingClientRect;
        window.HTMLElement.prototype.getBoundingClientRect = function () {
            const box = laidOut.call(this);
            if (!this.matches('.chapter-main .verse[data-verse], .chapter-main .verse-num')) return box;
            return { ...box, top: box.top + shift, bottom: box.bottom + shift, y: box.y + shift };
        };
    };
    const app = await openApp({ book: 'John', chapter: 3, readerMode: true, keepBookmarks: true, setUp });
    try {
        await frame(app);
        const panes = app.window.gospelGetterPanes;
        const before = app.calls.length;
        await panes.openBeside({ bookId: JOHN, chapter: 3 });
        await app.idle(before);
        // Open beside left reading mode (B12); R puts it back, the second
        // pane alone, with its margin.
        app.key('r');
        await frame(app);
        assert.equal(app.document.documentElement.dataset.readerMode, 'on');
        assert.equal(panes.active(), 'second');
        const root = (id) => app.document.getElementById(id);
        const top = () => root('reading-pane-2').querySelector('.margin-notes .margin-note').style.top;
        assert.equal(top(), '960px');
        const reflow = (el) => {
            const watching = observed.filter((o) => o.el === el);
            assert.ok(watching.length > 0, `#${el.id} is watched`);
            for (const { observer } of watching) observer.callback([], observer);
        };
        shift = 100;
        reflow(root('reading-pane-2'));
        await frame(app);
        assert.equal(top(), '1060px', 'placed again');
        // And the first pane's root, watched the same way.
        reflow(root('reading-pane'));
    } finally {
        app.close();
    }
});
