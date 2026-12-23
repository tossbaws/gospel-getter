// What an import says it will do, and does, with AI findings and "Let AI
// agents save findings" (format 4 files): the preview names the findings
// in the file and the ones replacing would remove, a file of findings alone
// can replace, and the file's switch is set only when the reader ticks the
// option to. And once Import is pressed it can't be cancelled: Cancel,
// Escape and the choices wait for its answer (held here), which is then
// reported. Against the real backend and real files, as
// reader-data.test.mjs; the reader's findings are saved as an agent would
// (the bridge's `__save_findings`).

import { after, test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { backend, bookId, closeBridge, el, openApp, overlayOpen, savingOn, settle, v2File } from './harness.mjs';

const dir = mkdtempSync(join(tmpdir(), 'gospel-getter-import-truth-'));
after(async () => {
    await closeBridge();
    rmSync(dir, { recursive: true, force: true });
});

const JOHN = bookId('John');
let fileCount = 0;

async function withApp(options, body) {
    const app = await openApp({ book: 'John', chapter: 3, translation: 'kjv', ...options });
    try {
        await body(app);
    } finally {
        app.close();
    }
}

const summary = (app) => [...el(app, 'import-summary').children].map((li) => li.textContent);
const permissionShown = (app) => !el(app, 'import-permission-option').hidden;
const permission = (app) => el(app, 'import-permission');

/** Saves findings in John `chapter` as an agent would, whatever the switch says. */
function saveFindings(request, verses, chapter = 3) {
    return backend('__save_findings', {
        request,
        agent: 'Claude',
        references: verses.map((verse) => ({ bookId: JOHN, chapter, verse })),
    });
}

const findingsHere = async (chapter = 3) =>
    (await backend('list_findings', { bookId: JOHN, chapter })).map((f) => `${f.request} ${f.verseStart}`).sort();
const bookmarksHere = async () =>
    (await backend('list_bookmarks', { translationCode: 'kjv' })).map((b) => b.reference).sort();

const finding = (verse, request = 'love') => ({
    book: 43, book_name: 'John', chapter: 3, verse_start: verse, verse_end: verse,
    agent: 'Claude', request, created_at: '2026-11-07T00:00:00.000Z',
});

/** A format 4 file, as 2.28 exports one: two bookmarks, findings on John 3:16 and 17. */
const v4 = (overrides = {}) => ({
    format: 'gospel-getter-reader-data',
    format_version: 4,
    exported_at: '2026-11-08T12:00:00.000Z',
    app_version: '2.28.0',
    reading_position: null,
    bookmarks: [
        { book: 43, book_name: 'John', chapter: 3, verse_start: 16, verse_end: 16, created_at: '2020-01-01T00:00:00.000Z' },
        { book: 19, book_name: 'Psalms', chapter: 23, verse_start: 1, verse_end: 4, created_at: '2021-02-03T04:05:06.000Z' },
    ],
    findings: [finding(16), finding(17)],
    preferences: {},
    ...overrides,
});

function writeFile(data) {
    const path = join(dir, `import-${++fileCount}.gospel-getter.json`);
    writeFileSync(path, JSON.stringify(data, null, 2));
    return path;
}

/** ☰ → Import data…, the open dialog answering with a file of `data`: the preview. */
async function preview(app, data) {
    await app.pick(writeFile(data));
    app.open('menu');
    const before = app.calls.length;
    app.click(el(app, 'import-data-btn'));
    await app.idle(before);
    assert.ok(overlayOpen(app), 'the preview is open');
}

function choose(app, mode) {
    const radio = app.document.querySelector(`input[name="import-mode"][value="${mode}"]`);
    radio.checked = true;
    radio.dispatchEvent(new app.window.Event('change', { bubbles: true }));
}

/** Import, and wait for it and what it reloads. Returns apply_import's arguments. */
async function confirm(app) {
    const before = app.calls.length;
    app.click(el(app, 'import-confirm'));
    await app.idle(before, 'apply_import');
    assert.ok(!overlayOpen(app), 'the preview closed');
    const call = app.calls.slice(before).find((c) => c.cmd === 'apply_import');
    return JSON.parse(JSON.stringify(call.args));
}

test('the preview names the AI findings in the file, merging adds the new ones, and the chapter and the Library show them', () =>
    withApp({}, async (app) => {
        await saveFindings('love', [16]);
        await saveFindings('light', [19]);
        await preview(app, v4());
        assert.deepEqual(summary(app), [
            '2 bookmarks: 2 new, 0 you already have.',
            'Including John 3:16, Psalms 23:1–4',
            'No highlights.',
            'No notes.',
            '2 AI findings: 1 new, 1 you already have.',
            'No reading position.',
            'No display settings.',
        ]);
        assert.equal(el(app, 'import-choice-legend').textContent, 'Bookmarks, highlights, notes and AI findings');
        assert.equal(
            el(app, 'import-merge-label').textContent,
            'Add them to mine (2 new bookmarks, 0 new highlighted verses, 0 new notes, 1 new AI finding; anything I already have stays as it is)',
        );
        assert.ok(!permissionShown(app), 'the file has no switch: nothing to ask');

        const args = await confirm(app);
        assert.equal(args.restoreFindingsPermission, false);
        assert.equal(app.notice(), 'Import complete. Added 2 bookmarks. Added 1 AI finding (1 you already had).');
        assert.deepEqual(await findingsHere(), ['light 19', 'love 16', 'love 17']);
        // The chapter on screen shows the new one without being opened again.
        assert.ok(app.verse(17).classList.contains('has-finding'));
        app.openLibrary('notes');
        await app.idle();
        const love = app.document.querySelector('.finding-group[data-request="love"]');
        assert.deepEqual([...love.querySelectorAll('.finding-open')].map((b) => b.textContent), ['John 3:16', 'John 3:17']);
    }));

test('Replace names the AI findings it removes, even for a file with none, and says it removed them', () =>
    withApp({}, async (app) => {
        await saveFindings('light', [19, 21]);
        await preview(app, v4({ findings: [] }));
        assert.ok(summary(app).includes('No AI findings.'));
        assert.equal(
            el(app, 'import-replace-label').textContent,
            'Replace all my bookmarks, highlights, notes and AI findings with the file’s (removes my 0 current bookmarks, 0 highlighted verses, 0 notes and 2 AI findings)',
        );
        choose(app, 'replace');
        assert.equal(
            el(app, 'import-replace-warning').textContent,
            'This deletes your 0 current bookmarks, 0 highlighted verses, 0 notes and 2 AI findings and keeps only the file’s. If you might want yours back, cancel and export them first.',
        );
        assert.equal(el(app, 'import-confirm').textContent, 'Replace bookmarks, highlights, notes and AI findings and import');

        const args = await confirm(app);
        assert.equal(args.replace, true);
        assert.equal(
            app.notice(),
            'Import complete. Replaced 0 bookmarks with the file’s 2 bookmarks. Replaced 2 AI findings with the file’s 0 AI findings.',
        );
        assert.deepEqual(await findingsHere(), []);
        assert.ok(!app.verse(19).classList.contains('has-finding'), 'the chapter on screen drops them');
    }));

test('Replace leaves AI findings unnamed when there are none to remove', () =>
    withApp({}, async (app) => {
        await preview(app, v4());
        choose(app, 'replace');
        assert.equal(
            el(app, 'import-replace-warning').textContent,
            'This deletes your 0 current bookmarks, 0 highlighted verses and 0 notes and keeps only the file’s. If you might want yours back, cancel and export them first.',
        );
        assert.equal(el(app, 'import-confirm').textContent, 'Replace bookmarks, highlights and notes and import');
        await confirm(app);
        assert.match(app.notice(), /Replaced 0 AI findings with the file’s 2 AI findings\.$/);
        assert.deepEqual(await findingsHere(), ['love 16', 'love 17']);
    }));

test('a file with only AI findings offers Replace, and says what replacing removed', () =>
    withApp({}, async (app) => {
        await backend('add_bookmark', { bookId: JOHN, chapter: 3, verseStart: 5, verseEnd: 5 });
        await saveFindings('light', [19]);
        await preview(app, v4({ bookmarks: [], findings: [finding(16)] }));
        assert.ok(!el(app, 'import-bookmark-choice').hidden, 'the choice is there');
        assert.equal(
            el(app, 'import-replace-label').textContent,
            'Replace all my bookmarks, highlights, notes and AI findings with the file’s (removes my 1 current bookmark, 0 highlighted verses, 0 notes and 1 AI finding)',
        );
        choose(app, 'replace');
        const args = await confirm(app);
        assert.equal(args.replace, true);
        assert.equal(
            app.notice(),
            'Import complete. Replaced 1 bookmark with the file’s 0 bookmarks. Replaced 1 AI finding with the file’s 1 AI finding.',
        );
        assert.deepEqual(await findingsHere(), ['love 16']);
        assert.deepEqual(await bookmarksHere(), []);
    }));

test('a file that would turn AI saving on asks first, unticked, and only turns it on when ticked', () =>
    withApp({}, async (app) => {
        assert.equal(await savingOn(), false);
        const file = v4({ ai_findings_enabled: true });
        for (const mode of ['merge', 'replace']) {
            await preview(app, file);
            assert.ok(permissionShown(app));
            assert.equal(el(app, 'import-permission-label').textContent, 'Also turn on “Let AI agents save findings”, as in the file');
            assert.equal(permission(app).checked, false, 'unticked: turning it on is the reader’s choice');
            choose(app, mode);
            const args = await confirm(app);
            assert.equal(args.restoreFindingsPermission, false);
            assert.equal(await savingOn(), false, `${mode} leaves it off`);
            assert.doesNotMatch(app.notice(), /Let AI agents/);
        }

        await preview(app, file);
        permission(app).checked = true;
        const args = await confirm(app);
        assert.equal(args.restoreFindingsPermission, true);
        assert.equal(await savingOn(), true);
        assert.match(app.notice(), / Turned on “Let AI agents save findings”\.$/);
        assert.equal(el(app, 'ai-findings-toggle').checked, true, 'Aa’s switch shows it');
        app.open('aa');
        await app.idle();
        assert.equal(el(app, 'ai-findings-toggle').checked, true);
    }));

test('a file that would turn AI saving off offers it ticked, and unticked leaves it on', () =>
    withApp({}, async (app) => {
        await backend('set_ai_findings_enabled', { enabled: true });
        app.open('aa');
        await app.idle();
        assert.equal(el(app, 'ai-findings-toggle').checked, true);
        const file = v4({ ai_findings_enabled: false });

        await preview(app, file);
        assert.ok(permissionShown(app));
        assert.equal(el(app, 'import-permission-label').textContent, 'Also turn off “Let AI agents save findings”, as in the file');
        assert.equal(permission(app).checked, true, 'ticked: turning it off is the safe way');
        permission(app).checked = false;
        assert.equal((await confirm(app)).restoreFindingsPermission, false);
        assert.equal(await savingOn(), true, 'unticked: left on');

        await preview(app, file);
        choose(app, 'replace');
        assert.equal((await confirm(app)).restoreFindingsPermission, true);
        assert.equal(await savingOn(), false);
        assert.match(app.notice(), / Turned off “Let AI agents save findings”\.$/);
        app.open('aa');
        await app.idle();
        assert.equal(el(app, 'ai-findings-toggle').checked, false, 'Aa’s switch shows it');
    }));

test('nothing is asked about AI saving when the file agrees with the install or doesn’t say', () =>
    withApp({}, async (app) => {
        const v3 = { ...v4(), format_version: 3 };
        delete v3.findings;
        for (const [here, file] of [[false, v4({ ai_findings_enabled: false })], [true, v4({ ai_findings_enabled: true })], [true, v4()], [false, v4()], [true, v3]]) {
            await backend('set_ai_findings_enabled', { enabled: here });
            await preview(app, file);
            assert.ok(!permissionShown(app), `here ${here}, file ${file.ai_findings_enabled}`);
            choose(app, 'replace');
            assert.equal((await confirm(app)).restoreFindingsPermission, false);
            assert.equal(await savingOn(), here, 'left as it was');
            assert.doesNotMatch(app.notice(), /Let AI agents/);
        }
    }));

// ---- GG-03: once Import starts, it runs to the end.

const panelHasFocus = (app) => el(app, 'import-panel').contains(app.document.activeElement);
const controls = (app) => [
    ...app.document.querySelectorAll('#import-panel input[name="import-mode"]'),
    el(app, 'import-position'),
    el(app, 'import-prefs'),
    el(app, 'import-permission'),
    el(app, 'import-cancel'),
    el(app, 'import-confirm'),
];
const applyCalls = (app) => app.calls.filter((c) => c.cmd === 'apply_import');

/** Everything a reader could do to cancel, while Import runs: none of it does anything. */
async function tryToCancel(app) {
    assert.ok(controls(app).every((c) => c.disabled), 'every choice waits');
    assert.equal(el(app, 'import-panel').getAttribute('aria-busy'), 'true');
    assert.ok(panelHasFocus(app), 'the dialog keeps focus');
    app.click(el(app, 'import-cancel'));
    const escape = app.key('Escape', {}, app.document.activeElement);
    assert.ok(escape.defaultPrevented);
    const tab = app.key('Tab', {}, app.document.activeElement);
    assert.ok(tab.defaultPrevented);
    app.click(el(app, 'import-overlay'));
    await settle();
    assert.ok(overlayOpen(app), 'still open');
    assert.ok(panelHasFocus(app), 'focus stayed in the dialog');
    assert.ok(!app.calls.some((c) => c.cmd === 'cancel_import'), 'not discarded');
    assert.doesNotMatch(app.toast().textContent, /Nothing was changed/);
    assert.equal(applyCalls(app).length, 1);
}

test('once Import starts, Cancel, Escape and the backdrop wait for it, and then it says what it did', () =>
    withApp({}, async (app) => {
        await backend('add_bookmark', { bookId: JOHN, chapter: 3, verseStart: 5, verseEnd: 5 });
        await preview(app, v4({ findings: [] }));
        choose(app, 'replace');
        // The backend commits at once; its answer is held back, as a slow
        // one would be.
        const answer = app.holdAnswer('apply_import');
        app.click(el(app, 'import-confirm'));
        await app.until(() => applyCalls(app).length === 1, 'the import');
        for (let i = 0; (await bookmarksHere()).includes('John 3:5'); i++) {
            assert.ok(i < 200, 'the import never committed');
            await new Promise((resolve) => setTimeout(resolve, 10));
        }
        await tryToCancel(app);

        answer();
        await app.until(() => !overlayOpen(app), 'the import to finish');
        await app.idle();
        assert.equal(app.notice(), 'Import complete. Replaced 1 bookmark with the file’s 2 bookmarks.');
        assert.equal(app.toast().textContent, 'Import complete. Replaced 1 bookmark with the file’s 2 bookmarks.');
        assert.deepEqual(await bookmarksHere(), ['John 3:16', 'Psalms 23:1–4']);
        assert.equal(app.document.activeElement, el(app, 'menu-toggle'), 'focus goes back to ☰');
    }));

test('an import that fails while it can’t be cancelled gives the choices back, to try again or cancel', () =>
    withApp({}, async (app) => {
        await backend('add_bookmark', { bookId: JOHN, chapter: 3, verseStart: 5, verseEnd: 5 });
        await preview(app, v4({ findings: [] }));
        choose(app, 'replace');
        const fail = app.holdFailure('apply_import', 'The import failed, so nothing was changed.');
        app.click(el(app, 'import-confirm'));
        await app.until(() => applyCalls(app).length === 1, 'the import');
        await tryToCancel(app);

        fail();
        await app.until(() => el(app, 'import-error').textContent !== '', 'the failure');
        await app.idle();
        assert.ok(overlayOpen(app));
        assert.equal(el(app, 'import-error').textContent, 'The import failed, so nothing was changed. You can try again, or cancel.');
        assert.ok(controls(app).every((c) => !c.disabled), 'the choices are back');
        assert.equal(el(app, 'import-panel').getAttribute('aria-busy'), null);
        assert.equal(app.document.activeElement, el(app, 'import-confirm'), 'focus on Import, to try again');
        assert.ok(app.document.querySelector('input[name="import-mode"][value="replace"]').checked, 'still Replace');
        assert.deepEqual(await bookmarksHere(), ['John 3:5']);

        // Tried again, it imports.
        const args = await confirm(app);
        assert.equal(args.replace, true);
        assert.equal(applyCalls(app).length, 2);
        assert.match(app.notice(), /^Import complete\. Replaced 1 bookmark with the file’s 2 bookmarks\./);
        assert.deepEqual(await bookmarksHere(), ['John 3:16', 'Psalms 23:1–4']);
    }));

test('after a failure, Cancel cancels again and says nothing was changed', () =>
    withApp({}, async (app) => {
        await preview(app, v4());
        app.failCommand('apply_import', 'The import failed, so nothing was changed.');
        const before = app.calls.length;
        app.click(el(app, 'import-confirm'));
        await app.idle(before, 'apply_import');
        assert.ok(overlayOpen(app));
        app.failCommand('apply_import', null);
        const cancelled = app.calls.length;
        app.click(el(app, 'import-cancel'));
        await app.idle(cancelled, 'cancel_import');
        assert.ok(!overlayOpen(app));
        assert.equal(app.toast().textContent, 'Import cancelled. Nothing was changed.');
        assert.deepEqual(await findingsHere(), []);
    }));

// A backup always restores (GG32-01): findings 2.26.0 to 2.29.2 saved with a
// request label today's rule refuses (a line separator, a zero width space)
// come back with the label tidied up, the note beside them too, and the
// result says how many were tidied.
const NOTE = {
    book: 43, book_name: 'John', chapter: 3, verse_start: 16, verse_end: 16,
    body: 'For God so loved.', created_at: '2026-10-01T09:00:00.000Z', updated_at: '2026-10-01T09:00:00.000Z',
};
const notesHere = async () => (await backend('list_all_notes')).map((n) => `${n.reference} ${n.body}`);

test('a backup with AI findings an older version saved restores, their labels tidied up, the note too', () =>
    withApp({}, async (app) => {
        await preview(app, v4({ notes: [NOTE], findings: [finding(16, 'grief loss'), finding(17, 'comfort​')] }));
        assert.ok(summary(app).includes('2 AI findings: 2 new, 0 you already have.'), summary(app).join(' | '));
        await confirm(app);
        assert.equal(
            app.notice(),
            'Import complete. Added 2 bookmarks. Added 1 note. Added 2 AI findings. 2 AI findings had names or labels this version doesn’t allow, so they were tidied up.',
        );
        assert.deepEqual(await findingsHere(), ['comfort 17', 'grief loss 16']);
        assert.deepEqual(await notesHere(), ['John 3:16 For God so loved.']);
    }));

test('replacing with a backup holding one such finding says it in the singular', () =>
    withApp({}, async (app) => {
        await preview(app, v4({ notes: [NOTE], findings: [finding(16, '﻿hope'), finding(17)] }));
        choose(app, 'replace');
        await confirm(app);
        assert.equal(
            app.notice(),
            'Import complete. Replaced 0 bookmarks with the file’s 2 bookmarks. Replaced 0 notes with the file’s 1 note. Replaced 0 AI findings with the file’s 2 AI findings. 1 AI finding had a name or label this version doesn’t allow, so it was tidied up.',
        );
        assert.deepEqual(await findingsHere(), ['hope 16', 'love 17']);
        assert.deepEqual(await notesHere(), ['John 3:16 For God so loved.']);
    }));

// ---- Replacing every note would lose the reader's unsaved edits of
// saved notes (a draft follows its note's id, and replaced notes come back
// under new ids). Replace says so first, names where they are, offers a way
// back to them, and waits for an explicit tick. Add, Cancel and a failed
// import keep every draft; a new note's draft (kept by its verses) always
// survives; a file that can't hold notes never warns.

const DRAFTS_KEY = 'gospel-getter-note-drafts';
const notePanelOpen = (app) => !el(app, 'note-overlay').hidden;
const draftsShown = (app) => !el(app, 'import-drafts').hidden;
const draftsHere = (app) =>
    JSON.parse(app.window.localStorage.getItem(DRAFTS_KEY) || '{"drafts":[]}').drafts.map((d) => [d.key, d.text]);

/** Chooses Add (`merge`) or Replace, and lets the dialog follow. */
async function chooseNow(app, mode) {
    choose(app, mode);
    await settle();
}

/** Ticks (or unticks) "Remove my unsaved edits too", as a reader would. */
async function tick(app) {
    el(app, 'import-drafts-tick').click();
    await settle();
}

/** Adds notes (each [verse, body], in John 3), keeping them when the app opens. */
async function seedNotes(notes) {
    await backend('__reset', { bookId: JOHN, chapter: 3, translationCode: 'kjv' });
    const added = [];
    for (const [verse, body] of notes) {
        added.push(await backend('add_note', { bookId: JOHN, chapter: 3, verseStart: verse, verseEnd: verse, body }));
    }
    return added;
}

async function selectVerse(app, verse) {
    const before = app.calls.length;
    app.click(app.verse(verse));
    await app.idle(before, 'list_notes');
}

/** The selection's `nth` note's Edit (or + Add note), some text typed, then Cancel → Keep for later. */
async function keepForLater(app, text, nth = 0) {
    const button = nth === 'add'
        ? app.actions().querySelector('.verse-note-btn')
        : app.document.querySelectorAll('.verse-notes .note-edit')[nth];
    app.click(button);
    await app.until(() => notePanelOpen(app), 'the note editor to open');
    await settle();
    app.type(el(app, 'note-input'), text);
    await settle();
    app.click(el(app, 'note-cancel'));
    app.click(el(app, 'note-keep-later'));
    await settle();
    assert.ok(!notePanelOpen(app), 'kept for later');
}

/** ☰ → Import data…, the open dialog answering with the file at `path`: the preview. */
async function previewFile(app, path) {
    await app.pick(path);
    app.open('menu');
    const before = app.calls.length;
    app.click(el(app, 'import-data-btn'));
    await app.idle(before);
    assert.ok(overlayOpen(app), 'the preview is open');
}

/** The backup, as Export data… → Everything saves it now. */
async function backup(app) {
    const path = join(dir, `backup-${++fileCount}.gospel-getter.json`);
    await app.pick(path);
    await app.exportEverything();
    return path;
}

test('Replace warns of an unsaved edit, names its passage, and can’t be confirmed until ticked', async () => {
    const [note] = await seedNotes([[16, 'Loved.']]);
    await withApp({ keepBookmarks: true }, async (app) => {
        const path = await backup(app);
        await selectVerse(app, 16);
        await keepForLater(app, 'Loved, all of it — an unsaved edit.');
        await selectVerse(app, 18);
        await keepForLater(app, 'A new note, unsaved.', 'add');
        const drafts = draftsHere(app);

        await previewFile(app, path);
        assert.ok(!draftsShown(app), 'Add is chosen: nothing to warn of');
        assert.equal(el(app, 'import-confirm').disabled, false);
        await chooseNow(app, 'replace');
        assert.ok(draftsShown(app));
        assert.equal(
            el(app, 'import-drafts-warning').textContent,
            'Replacing your notes also loses your 1 unsaved edit to notes, on John 3:16. To keep it, go there and save it first. To replace anyway, tick “Remove my unsaved edit too”.',
        );
        assert.equal(el(app, 'import-drafts-go').textContent, 'Cancel and go to John 3:16');
        assert.equal(el(app, 'import-drafts-tick-label').textContent, 'Remove my unsaved edit too');
        assert.equal(el(app, 'import-drafts-tick').checked, false, 'unticked');
        assert.ok(el(app, 'import-drafts-option').classList.contains('import-option'));
        assert.equal(el(app, 'import-confirm').disabled, true, 'Replace waits for the tick');
        assert.equal(el(app, 'import-confirm').getAttribute('aria-describedby'), 'import-drafts-warning', 'and says why');
        // Tab reaches the new controls, inside the dialog.
        const stops = [...el(app, 'import-panel').querySelectorAll('input, button')].filter((b) => !b.closest('[hidden]') && !b.disabled);
        assert.ok(stops.includes(el(app, 'import-drafts-go')) && stops.includes(el(app, 'import-drafts-tick')));
        // Add hides it all, and Import works again.
        await chooseNow(app, 'merge');
        assert.ok(!draftsShown(app));
        assert.equal(el(app, 'import-confirm').disabled, false);
        assert.equal(el(app, 'import-confirm').getAttribute('aria-describedby'), null);
        await chooseNow(app, 'replace');
        await tick(app);
        assert.equal(el(app, 'import-confirm').disabled, false, 'ticked: Replace can go ahead');
        await tick(app);
        assert.equal(el(app, 'import-confirm').disabled, true);

        // Escape cancels, as ever: every draft is as it was.
        app.key('Escape', {}, el(app, 'import-drafts-tick'));
        await settle();
        assert.ok(!overlayOpen(app));
        assert.deepEqual(draftsHere(app), drafts);
        assert.ok(drafts.some(([key]) => key === `note:${note.id}`));
    });
});

test('the way back cancels the import, goes to the passage, and Edit there offers the draft exactly', async () => {
    const [note] = await seedNotes([[16, 'Loved.']]);
    const text = 'Loved — all of it, “every word”.\nA second line.';
    const storage = {
        [DRAFTS_KEY]: JSON.stringify({
            drafts: [{ key: `note:${note.id}`, passage: { book: JOHN, chapter: 3, start: 16, end: 16 }, text, at: Date.now() - 60_000 }],
        }),
    };
    // The app opens elsewhere: the button takes the reader there.
    await withApp({ keepBookmarks: true, storage, book: 'Romans', chapter: 8 }, async (app) => {
        const path = writeFile({ ...v4(), format_version: 3, findings: undefined, notes: [] });
        await previewFile(app, path);
        await chooseNow(app, 'replace');
        assert.ok(draftsShown(app));
        const before = app.calls.length;
        app.click(el(app, 'import-drafts-go'));
        await app.idle(before, 'list_notes');
        assert.ok(!overlayOpen(app), 'the import is cancelled');
        assert.ok(app.calls.slice(before).some((c) => c.cmd === 'cancel_import'), 'and its file let go');
        assert.equal(app.heading(), 'John 3');
        assert.deepEqual(app.selectedVerseNumbers(), [16]);
        app.click(app.document.querySelector('.verse-notes .note-edit'));
        await app.until(() => notePanelOpen(app), 'the note editor to open');
        await settle();
        assert.ok(!el(app, 'note-draft').hidden, 'the draft is offered');
        app.click(el(app, 'note-draft-restore'));
        await settle();
        assert.equal(el(app, 'note-input').value, text, 'exactly');
        assert.deepEqual((await backend('list_all_notes')).map((n) => n.body), ['Loved.'], 'nothing replaced');
    });
});

test('Add, Cancel and a failed Replace keep every draft; ticked, Replace goes ahead and a new note’s draft survives', async () => {
    const [first, second] = await seedNotes([[16, 'First on 3:16.'], [16, 'Second on 3:16.']]);
    await withApp({ keepBookmarks: true }, async (app) => {
        const path = await backup(app);
        // Two notes on one verse: two unsaved edits, one passage.
        await selectVerse(app, 16);
        await keepForLater(app, 'First, edited.', 0);
        await keepForLater(app, 'Second, edited.', 1);
        await selectVerse(app, 17);
        await keepForLater(app, 'New on 3:17.', 'add');
        const drafts = draftsHere(app);
        assert.equal(drafts.length, 3);

        // Cancel.
        await previewFile(app, path);
        await chooseNow(app, 'replace');
        assert.match(el(app, 'import-drafts-warning').textContent, /^Replacing your notes also loses your 2 unsaved edits to notes, on John 3:16\. To keep them/);
        app.click(el(app, 'import-cancel'));
        await settle();
        assert.deepEqual(draftsHere(app), drafts);

        // A failed import, ticked: nothing changes, every draft stays.
        await previewFile(app, path);
        await chooseNow(app, 'replace');
        await tick(app);
        app.failCommand('apply_import', 'simulated import failure');
        let before = app.calls.length;
        app.click(el(app, 'import-confirm'));
        await app.idle(before, 'apply_import');
        assert.ok(overlayOpen(app), 'still open, to try again or cancel');
        app.failCommand('apply_import', null);
        app.click(el(app, 'import-cancel'));
        await settle();
        assert.deepEqual(draftsHere(app), drafts);

        // Add: the notes keep their ids, and the drafts their notes.
        await previewFile(app, path);
        assert.equal(el(app, 'import-confirm').disabled, false);
        await confirm(app);
        await app.idle();
        assert.deepEqual(draftsHere(app), drafts);
        const ids = (await backend('list_all_notes')).map((n) => n.id).sort();
        assert.deepEqual(ids, [first.id, second.id].sort());

        // Replace, ticked while it's held: its controls wait meanwhile.
        await previewFile(app, path);
        await chooseNow(app, 'replace');
        await tick(app);
        const release = app.holdCommand('apply_import');
        before = app.calls.length;
        app.click(el(app, 'import-confirm'));
        await app.until(() => app.calls.slice(before).some((c) => c.cmd === 'apply_import'), 'apply_import');
        await settle();
        assert.equal(el(app, 'import-drafts-go').disabled, true);
        assert.equal(el(app, 'import-drafts-tick').disabled, true);
        release();
        await app.idle(before, 'apply_import');
        await app.idle();
        assert.ok(!overlayOpen(app));
        assert.deepEqual(draftsHere(app), [[`new:${JOHN}:3:17-17`, 'New on 3:17.']], 'the edits went; the new note’s draft stayed');
        assert.deepEqual((await backend('list_all_notes')).map((n) => n.body).sort(), ['First on 3:16.', 'Second on 3:16.']);
    });
});

test('a file that can’t hold notes never warns of unsaved edits', async () => {
    const [note] = await seedNotes([[16, 'Loved.']]);
    const storage = {
        [DRAFTS_KEY]: JSON.stringify({
            drafts: [{ key: `note:${note.id}`, passage: { book: JOHN, chapter: 3, start: 16, end: 16 }, text: 'Unsaved.', at: Date.now() - 60_000 }],
        }),
    };
    await withApp({ keepBookmarks: true, storage }, async (app) => {
        await previewFile(app, writeFile(v2File([{ book: 43, book_name: 'John', chapter: 3, verse: 16, color: 'yellow' }])));
        await chooseNow(app, 'replace');
        assert.ok(!draftsShown(app));
        assert.equal(el(app, 'import-confirm').disabled, false);
        await confirm(app);
        await app.idle();
        assert.deepEqual(draftsHere(app), [[`note:${note.id}`, 'Unsaved.']]);
    });
});

// ---- Replace removes only what the preview showed. A finding an
// agent saves after the preview (the CLI is another process) makes Replace
// change nothing and show the preview as it is now, naming it, with the
// reader's choices as they were; pressed again, it replaces. Add, which
// removes nothing, never asks again.

const CHANGED = 'Your data changed while this was open, so nothing was replaced. This is what importing would do now: check it, then press the button again.';

test('a finding saved after the preview: Replace removes nothing, names it, and a second press replaces', () =>
    withApp({}, async (app) => {
        await preview(app, v4({ reading_position: { translation: 'web', book: 19, chapter: 23 } }));
        await chooseNow(app, 'replace');
        assert.equal(el(app, 'import-confirm').textContent, 'Replace bookmarks, highlights and notes and import');
        assert.doesNotMatch(el(app, 'import-replace-warning').textContent, /AI finding/);
        el(app, 'import-position').click();
        await settle();
        assert.equal(el(app, 'import-position').checked, false, 'the reader unticked the position');

        await saveFindings('light', [19]);
        const before = app.calls.length;
        app.click(el(app, 'import-confirm'));
        await app.idle(before, 'apply_import');
        await settle();
        assert.ok(overlayOpen(app), 'still open: asked again');
        assert.equal(el(app, 'import-error').textContent, CHANGED);
        assert.deepEqual(await findingsHere(), ['light 19'], 'nothing removed');
        assert.equal(el(app, 'import-confirm').textContent, 'Replace bookmarks, highlights, notes and AI findings and import');
        assert.match(el(app, 'import-replace-warning').textContent, /1 AI finding/, 'the warning now names it');
        assert.equal(app.document.querySelector('input[name="import-mode"][value="replace"]').checked, true, 'Replace still chosen');
        assert.equal(el(app, 'import-position').checked, false, 'the position as the reader left it');
        assert.equal(el(app, 'import-confirm').disabled, false);
        assert.equal(app.document.activeElement, el(app, 'import-confirm'), 'focus on the button, to press again');

        const args = await confirm(app);
        assert.equal(args.replace, true);
        assert.equal(args.restorePosition, false);
        assert.deepEqual(await findingsHere(), ['love 16', 'love 17'], 'replaced, as the dialog said');
        assert.match(app.notice(), /Replaced 1 AI finding with the file’s 2 AI findings\./);
    }));

test('Add never asks again, and keeps a finding saved after the preview', () =>
    withApp({}, async (app) => {
        await preview(app, v4());
        await saveFindings('light', [19]);
        const args = await confirm(app);
        assert.equal(args.replace, false);
        assert.deepEqual(await findingsHere(), ['light 19', 'love 16', 'love 17']);
    }));
