// Behavior tests for Check a quotation (ui-leptos/src/quotation.rs), from
// the palette: what it opens with, each answer it shows against the backend's
// own comparison, the refusals beside their fields, an answer that's late or
// out of date, and the button that opens the passage. Every quotation is a
// bundled verse, or one changed at a place the test chooses.

import { after, test } from 'node:test';
import assert from 'node:assert/strict';
import { bookId, callsOf, clickAndWaitForCalls as clickAndWait, closeBridge, el, select, settle, shownVerse, storedVerse, withApp } from './harness.mjs';

after(closeBridge);

const COMMAND = 'Check a quotation…';
const isOpen = (app) => !el(app, 'quotation-overlay').hidden;
const quotation = (app) => el(app, 'quotation-input');
const reference = (app) => el(app, 'quotation-reference');
const translation = (app) => el(app, 'quotation-translation');
const openButton = (app) => el(app, 'quotation-open');
const said = (app, name) => el(app, `quotation-${name}`)?.textContent ?? null;
const focused = (app) => app.document.activeElement?.id;
const checksSent = (app) => callsOf(app, 'check_quotation').length;
const PLAIN = 'web';

/** `text` with the character at `at` replaced by `by`. */
const changed = (text, at, by) => text.slice(0, at) + by + text.slice(at + 1);
/** What a piece's mark holds, and whether that's a name rather than a character. */
const mark = (app, side) => {
    const node = el(app, `quotation-${side}`).querySelector('mark');
    return [node.textContent, node.classList.contains('is-named')];
};

async function openIt(app) {
    app.key('k', { ctrlKey: true });
    app.type(app.searchInput(), '>check a quotation');
    await settle();
    const command = app.document.querySelector('#search-results .search-command');
    assert.equal(command.querySelector('.palette-label').textContent, COMMAND);
    app.click(command);
    await app.until(() => isOpen(app), 'the dialog');
    await settle();
}

/** Fills in what's given, checks, and waits for the answer. */
async function check(app, { quote, at, code } = {}) {
    if (quote !== undefined) app.type(quotation(app), quote);
    if (at !== undefined) app.type(reference(app), at);
    if (code !== undefined) {
        translation(app).value = code;
        translation(app).dispatchEvent(new app.window.Event('change', { bubbles: true }));
    }
    await clickAndWait(app, el(app, 'quotation-check'), 'check_quotation');
}

const nothingShown = (app) => el(app, 'quotation-answer').textContent === '' && !el(app, 'quotation-passage') && openButton(app).hidden;

test('it opens empty for no selection, on the translation being read, with the installed ones to choose from', () =>
    withApp({ translation: 'web' }, async (app) => {
        await openIt(app);
        assert.equal(focused(app), 'quotation-input');
        assert.equal(quotation(app).value, '');
        assert.equal(reference(app).value, '');
        assert.equal(translation(app).value, 'web');
        const installed = [...el(app, 'translation-select').options];
        assert.deepEqual([...translation(app).options].map((o) => o.value), installed.map((o) => o.value));
        for (const [i, option] of [...translation(app).options].entries()) {
            assert.equal(option.textContent, `${installed[i].textContent} (${installed[i].value.toUpperCase()})`);
        }
        assert.ok(nothingShown(app));
        assert.equal(checksSent(app), 0, 'nothing is checked unasked');
        // Each field is labelled, and the dialog named.
        for (const field of [quotation(app), reference(app), translation(app)]) {
            assert.ok(app.document.querySelector(`label[for="${field.id}"]`).textContent, field.id);
        }
        assert.equal(el(app, 'quotation-title').textContent, 'Check a quotation');
        assert.equal(el(app, 'quotation-panel').getAttribute('aria-labelledby'), 'quotation-title');
        assert.equal(el(app, 'quotation-answer').getAttribute('aria-live'), 'polite');
    }));

test('the reference starts as the verses selected', () =>
    withApp({}, async (app) => {
        await select(app, 16);
        await openIt(app);
        assert.equal(reference(app).value, 'John 3:16');
        await app.key('Escape', {}, quotation(app));
        await app.key('Escape');
        assert.deepEqual(app.selectedVerseNumbers(), []);
        await select(app, 16, 18);
        await openIt(app);
        assert.equal(reference(app).value, 'John 3:16–18');
        // As written there, the backend reads it.
        const verses = await Promise.all([16, 17, 18].map((n) => shownVerse('kjv', 'John', 3, n)));
        await check(app, { quote: verses.map((v) => v.text).join(' ') });
        assert.equal(said(app, 'verdict'), 'This is exactly John 3:16–18 in the KJV.');
    }));

test('in split view, it starts on the active pane’s translation and verses, and opens there', () =>
    withApp({ translation: 'kjv' }, async (app) => {
        const before = app.calls.length;
        await app.window.gospelGetterPanes.openBeside({ bookId: bookId('Romans'), chapter: 5, translation: 'bsb' });
        await app.idle(before);
        await openIt(app);
        assert.equal(translation(app).value, 'bsb');
        await check(app, { quote: storedVerse('bsb', 'Romans', 5, 8), at: 'Romans 5:8' });
        assert.equal(said(app, 'verdict'), 'This is exactly Romans 5:8 in the BSB.');
        await clickAndWait(app, openButton(app));
        const verse = app.document.querySelector('#reading-pane-2 .verse-selected');
        assert.equal(verse.dataset.verse, '8');
        assert.equal(app.document.querySelector('#reading-pane .chapter-heading').textContent, 'John 3', 'the other pane stays');
    }));

test('an exact match and an exact part, with the passage’s real text, spaces around the paste aside', () =>
    withApp({ translation: PLAIN }, async (app) => {
        const text = storedVerse(PLAIN, 'John', 3, 16);
        await openIt(app);
        await check(app, { quote: `\n  ${text} \n`, at: 'jn 3.16' });
        assert.equal(said(app, 'verdict'), 'This is exactly John 3:16 in the WEB.');
        assert.equal(said(app, 'what'), null);
        assert.equal(said(app, 'passage-title'), 'John 3:16 in the WEB');
        assert.equal(said(app, 'passage'), text);
        assert.ok(!el(app, 'quotation-answer').contains(el(app, 'quotation-passage')), 'a long passage isn’t read out');
        assert.equal(openButton(app).textContent, 'Open John 3:16');
        assert.ok(!openButton(app).hidden);

        const words = text.split(' ');
        await check(app, { quote: words.slice(2, 9).join(' ') });
        assert.equal(said(app, 'verdict'), 'This is an exact part of John 3:16 in the WEB.');
        assert.equal(said(app, 'passage'), text);
    }));

test('the KJV is compared as it reads, without the marks its file stores', () =>
    withApp({}, async (app) => {
        const { text } = await shownVerse('kjv', 'John', 3, 16);
        const stored = storedVerse('kjv', 'Genesis', 1, 4);
        const shown = (await shownVerse('kjv', 'Genesis', 1, 4)).text;
        assert.notEqual(stored, shown, 'a verse whose file has marks');
        await openIt(app);
        await check(app, { quote: text, at: 'John 3:16' });
        assert.equal(said(app, 'verdict'), 'This is exactly John 3:16 in the KJV.');
        await check(app, { quote: shown, at: 'Genesis 1:4' });
        assert.equal(said(app, 'verdict'), 'This is exactly Genesis 1:4 in the KJV.');
        assert.equal(said(app, 'passage'), shown);
    }));

test('a difference: the word, what differs in words, and each side with the character marked', () =>
    withApp({ translation: PLAIN }, async (app) => {
        const text = storedVerse(PLAIN, 'John', 3, 16);
        const at = text.indexOf(' ', 20) + 1; // a word's first letter
        const word = text.slice(0, at + 1).split(' ').length;
        await openIt(app);
        await check(app, { quote: changed(text, at, 'Q'), at: 'John 3:16' });
        assert.equal(said(app, 'verdict'), `This differs from John 3:16 in the WEB at word ${word}.`);
        assert.equal(said(app, 'what'), `Your quotation has “Q” where the WEB has “${text[at]}”.`);
        assert.deepEqual(mark(app, 'yours'), ['Q', false]);
        assert.deepEqual(mark(app, 'theirs'), [text[at], false]);
        const labels = [...app.document.querySelectorAll('.quotation-pieces dt')].map((d) => d.textContent);
        assert.deepEqual(labels, ['Your quotation', 'The WEB']);
        // Each piece is the text around it, cut where it says so.
        const piece = said(app, 'theirs').replace(/^…|…$/g, '');
        assert.ok(text.includes(piece), piece);
        assert.ok(said(app, 'theirs').endsWith('…'), 'the verse goes on');
        assert.equal(said(app, 'passage'), text);
        assert.ok(el(app, 'quotation-answer').contains(el(app, 'quotation-what')), 'read out with the answer');
        assert.ok(!openButton(app).hidden);
    }));

test('letter case is a difference', () =>
    withApp({ translation: PLAIN }, async (app) => {
        const text = storedVerse(PLAIN, 'John', 3, 16);
        assert.notEqual(text[0], text[0].toLowerCase());
        await openIt(app);
        await check(app, { quote: text[0].toLowerCase() + text.slice(1), at: 'John 3:16' });
        assert.equal(said(app, 'verdict'), 'This differs from John 3:16 in the WEB at word 1.');
        assert.equal(said(app, 'what'), `Your quotation has a small “${text[0].toLowerCase()}” where the WEB has a capital “${text[0]}”.`);
    }));

test('what can’t be seen is said: a look-alike, a space, a line break, the end, and a quotation mark of the reader’s', () =>
    withApp({ translation: PLAIN }, async (app) => {
        await openIt(app);
        const psalm = storedVerse(PLAIN, 'Psalms', 23, 6);
        const curly = psalm.indexOf('’');
        assert.notEqual(curly, -1);
        await check(app, { quote: changed(psalm, curly, "'"), at: 'Psalm 23:6' });
        assert.equal(said(app, 'what'), 'The two characters look alike: the WEB has a right single quotation mark where your quotation has an apostrophe.');
        assert.doesNotMatch(el(app, 'quotation-panel').textContent, /U\+/);

        const text = storedVerse(PLAIN, 'John', 3, 16);
        const gap = text.indexOf(' ', 20);
        await check(app, { quote: changed(text, gap, '\n'), at: 'John 3:16' });
        assert.match(said(app, 'what'), /look alike: the WEB has a space where your quotation has a line break\.$/);
        assert.deepEqual(mark(app, 'yours'), ['line break', true]);
        assert.deepEqual(mark(app, 'theirs'), ['space', true]);

        await check(app, { quote: `${text.slice(0, gap)} ${text.slice(gap)}` });
        assert.equal(said(app, 'what'), 'Your quotation has a space there that the WEB doesn’t have.');
        await check(app, { quote: text.slice(0, gap) + text.slice(gap + 1) });
        assert.equal(said(app, 'what'), 'The WEB has a space there that your quotation doesn’t have.');

        await check(app, { quote: `${text} Amen.` });
        assert.equal(said(app, 'what'), 'John 3:16 ends there in the WEB, and your quotation goes on.');
        assert.deepEqual(mark(app, 'theirs'), ['end', true]);

        await check(app, { quote: `“${text}”` });
        assert.equal(said(app, 'verdict'), 'This differs from John 3:16 in the WEB at word 1.');
        assert.equal(said(app, 'what'), 'Your quotation starts with a quotation mark that the WEB doesn’t have there. It was compared as pasted.');
        assert.deepEqual(mark(app, 'yours'), ['“', false]);
        assert.equal(quotation(app).value, `“${text}”`, 'nothing is taken off');
    }));

test('a passage with verses the translation doesn’t number says so', () =>
    withApp({ translation: PLAIN }, async (app) => {
        await openIt(app);
        await check(app, { quote: storedVerse(PLAIN, 'Romans', 16, 1), at: 'Romans 16' });
        assert.equal(said(app, 'verdict'), 'This is an exact part of Romans 16 in the WEB.');
        assert.match(said(app, 'notice'), /Romans 16/);
        assert.ok(el(app, 'quotation-answer').contains(el(app, 'quotation-notice')));
    }));

test('what can’t be checked is said beside its field, which takes focus with its text kept', () =>
    withApp({ translation: PLAIN }, async (app) => {
        const text = storedVerse(PLAIN, 'John', 3, 16);
        await openIt(app);
        const refused = async (fields, field, words) => {
            await check(app, fields);
            assert.equal(focused(app), field.id, words);
            const error = el(app, field.getAttribute('aria-describedby'));
            assert.equal(error.textContent, words);
            assert.equal(error.getAttribute('role'), 'alert');
            assert.equal(field.getAttribute('aria-invalid'), 'true');
            assert.ok(nothingShown(app));
        };
        await refused({ quote: ' \n ', at: 'John 3:16' }, quotation(app), 'There’s nothing to check yet. Paste or type a quotation.');
        assert.equal(quotation(app).value, ' \n ');
        // Characters, not bytes or UTF-16 units: 10,001 of a letter beyond them.
        await refused({ quote: '𝔸'.repeat(10_001) }, quotation(app), 'That’s 10,001 characters. A quotation can have up to 10,000.');
        assert.equal(quotation(app).value.length, 20_002, 'nothing is cut');
        const at = (reference, words) => refused({ quote: text, at: reference }, el(app, 'quotation-reference'), words);
        await at('', 'Which passage? Try something like John 3:16.');
        await at('the vine', '“the vine” isn’t a Bible reference. Try something like John 3:16.');
        await at('John 3:16; Romans 5:8', 'Check one passage at a time, for example John 3:16.');
        assert.equal(reference(app).value, 'John 3:16; Romans 5:8');
        await at('John 99', 'No such chapter or verse: John 99. John has 21 chapters.');
        assert.equal(quotation(app).value, text);
        // Typing in it takes the words away.
        app.type(reference(app), 'John 3:16');
        await settle();
        assert.equal(said(app, 'reference-error'), '');
        assert.equal(reference(app).getAttribute('aria-invalid'), null);
        await check(app);
        assert.equal(said(app, 'verdict'), 'This is exactly John 3:16 in the WEB.');
    }));

test('changing any field clears the answer', () =>
    withApp({ translation: PLAIN }, async (app) => {
        const text = storedVerse(PLAIN, 'John', 3, 16);
        await openIt(app);
        for (const change of [
            () => app.type(quotation(app), `${text} `),
            () => app.type(reference(app), 'John 3:1'),
            () => {
                translation(app).value = 'kjv';
                translation(app).dispatchEvent(new app.window.Event('change', { bubbles: true }));
            },
        ]) {
            await check(app, { quote: text, at: 'John 3:16', code: PLAIN });
            assert.ok(!nothingShown(app));
            change();
            await settle();
            assert.ok(nothingShown(app));
        }
    }));

test('an answer that comes after a field changed, or after closing, is dropped', () =>
    withApp({ translation: PLAIN }, async (app) => {
        const text = storedVerse(PLAIN, 'John', 3, 16);
        await openIt(app);
        app.type(quotation(app), text);
        app.type(reference(app), 'John 3:16');
        let release = app.holdAnswer('check_quotation');
        let before = app.calls.length;
        await app.click(el(app, 'quotation-check'));
        app.type(quotation(app), `${text}!`);
        release();
        await app.idle(before, 'check_quotation');
        assert.ok(nothingShown(app), 'it was for other words');

        // A refusal too: it would take focus from wherever the reader is.
        app.type(reference(app), 'nowhere');
        release = app.holdAnswer('check_quotation');
        before = app.calls.length;
        await app.click(el(app, 'quotation-check'));
        await app.key('Escape', {}, el(app, 'quotation-check'));
        assert.ok(!isOpen(app));
        await openIt(app);
        release();
        await app.idle(before, 'check_quotation');
        assert.equal(said(app, 'reference-error'), '');
        assert.equal(focused(app), 'quotation-input');
    }));

test('Open goes to the passage in the same translation, its verses selected', () =>
    withApp({ translation: PLAIN }, async (app) => {
        await openIt(app);
        await check(app, { quote: storedVerse(PLAIN, 'Romans', 5, 8), at: 'Romans 5:8' });
        assert.equal(openButton(app).textContent, 'Open Romans 5:8');
        await clickAndWait(app, openButton(app), 'get_reading');
        assert.ok(!isOpen(app));
        assert.equal(app.heading(), 'Romans 5');
        assert.deepEqual(app.selectedVerseNumbers(), [8]);
        assert.equal(app.verse(8).dataset.translation, PLAIN);
    }));

test('Open says when it changes the translation, and then it does', () =>
    withApp({ translation: PLAIN }, async (app) => {
        await openIt(app);
        const { text } = await shownVerse('kjv', 'John', 3, 16);
        await check(app, { quote: text, at: 'John 3:16', code: 'kjv' });
        assert.equal(said(app, 'verdict'), 'This is exactly John 3:16 in the KJV.');
        assert.equal(openButton(app).textContent, 'Open John 3:16 in the KJV');
        assert.equal(el(app, 'translation-select').value, PLAIN, 'not before it’s pressed');
        await clickAndWait(app, openButton(app), 'get_reading');
        assert.equal(el(app, 'translation-select').value, 'kjv');
        assert.equal(app.heading(), 'John 3');
        assert.deepEqual(app.selectedVerseNumbers('kjv'), [16]);
    }));

test('nothing is kept: it opens fresh, and never writes', () =>
    withApp({ translation: PLAIN }, async (app) => {
        await openIt(app);
        const before = app.calls.length;
        const stored = JSON.stringify(app.storage());
        await check(app, { quote: storedVerse(PLAIN, 'John', 3, 16), at: 'John 3:16', code: 'kjv' });
        assert.ok(!nothingShown(app));
        await app.click(el(app, 'quotation-close'));
        assert.ok(!isOpen(app));
        assert.deepEqual([...new Set(app.calls.slice(before).map((c) => c.cmd))], ['check_quotation']);
        assert.equal(JSON.stringify(app.storage()), stored);
        await openIt(app);
        assert.equal(quotation(app).value, '');
        assert.equal(reference(app).value, '');
        assert.equal(translation(app).value, PLAIN);
        assert.ok(nothingShown(app));
    }));

test('pasted markup is shown as text', () =>
    withApp({ translation: PLAIN }, async (app) => {
        const text = storedVerse(PLAIN, 'John', 3, 16);
        const hostile = `${text.slice(0, 7)}<img src=x onerror="window.pwned = 1"><b>${text.slice(7)}`;
        await openIt(app);
        await check(app, { quote: hostile, at: 'John 3:16' });
        assert.equal(el(app, 'quotation-panel').querySelector('img, b, script'), null);
        assert.ok(said(app, 'yours').includes('<img src=x'), said(app, 'yours'));
        await check(app, { quote: text, at: '<img src=x>' });
        assert.equal(el(app, 'quotation-panel').querySelector('img'), null);
        assert.equal(said(app, 'reference-error'), '“<img src=x>” isn’t a Bible reference. Try something like John 3:16.');
        assert.equal(app.window.pwned, undefined);
    }));

test('Ctrl+Enter checks from a field; the reader’s keys do nothing; Tab stays inside', () =>
    withApp({ translation: PLAIN }, async (app) => {
        await openIt(app);
        app.type(quotation(app), storedVerse(PLAIN, 'John', 3, 16));
        app.type(reference(app), 'John 3:16');
        const before = app.calls.length;
        const plain = app.key('Enter', {}, quotation(app));
        assert.ok(!plain.defaultPrevented, 'Enter alone is a new line');
        for (const key of ['b', 'n', 's', 'j', '/', '?', 'ArrowRight', '1']) {
            assert.ok(!app.key(key, {}, quotation(app)).defaultPrevented, key);
        }
        await app.idle(before);
        assert.equal(app.calls.length, before);
        const enter = app.key('Enter', { ctrlKey: true }, reference(app));
        assert.ok(enter.defaultPrevented);
        await app.idle(before, 'check_quotation');
        assert.equal(checksSent(app), 1);
        assert.equal(said(app, 'verdict'), 'This is exactly John 3:16 in the WEB.');
        assert.equal(app.heading(), 'John 3');

        const last = el(app, 'quotation-close');
        last.focus();
        assert.ok(app.key('Tab', {}, last).defaultPrevented);
        assert.equal(focused(app), 'quotation-input');
        assert.ok(app.key('Tab', { shiftKey: true }, quotation(app)).defaultPrevented);
        assert.equal(focused(app), 'quotation-close');
    }));

test('Escape closes only the dialog; focus and the selection are as they were', () =>
    withApp({}, async (app) => {
        await select(app, 16);
        const from = el(app, 'ref-btn');
        from.focus();
        await openIt(app);
        const readsBefore = callsOf(app, 'get_reading').length;
        await app.key('Escape', {}, quotation(app));
        assert.ok(!isOpen(app));
        assert.equal(app.document.activeElement, from);
        assert.deepEqual(app.selectedVerseNumbers(), [16]);
        assert.equal(callsOf(app, 'get_reading').length, readsBefore);
    }));

test('a check that fails says so, and the text stays', () =>
    withApp({ translation: PLAIN, failing: { check_quotation: 'That passage couldn’t be read.' } }, async (app) => {
        const text = storedVerse(PLAIN, 'John', 3, 16);
        await openIt(app);
        await check(app, { quote: text, at: 'John 3:16' });
        assert.equal(said(app, 'failure'), 'That passage couldn’t be read.');
        assert.ok(openButton(app).hidden);
        assert.equal(quotation(app).value, text);
    }));
