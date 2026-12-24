// Loads the real ui/index.html into jsdom, runs its scripts and its Rust
// pieces (ui-leptos/, compiled to WebAssembly by Trunk, see `loadLeptos`),
// and answers its Tauri `invoke` calls with the app's real command logic
// and a real SQLite database, through `src-tauri/examples/frontend_bridge.rs`
// (both built by `npm test` before the tests run). Each test file gets one bridge
// process and its own disposable database, a copy of the database the
// bridge prepared once for its build (its `template`); each test
// resets the bookmarks and reading position first. The clipboard is a stub
// that can succeed, fail, or be missing; get_reading can be made to fail,
// or (for escaping tests only) it and other commands can have a clearly
// synthetic answer swapped in; or it can take writes only within a click
// or key press, as WebKitGTK's does. Update checks and
// installs are scripted in the bridge (`setUpdate`), and progress reaches
// the page through a minimal Tauri `Channel`, as in the app. jsdom has no
// layout, so the window's width is a number the page's width media
// queries (window.matchMedia) answer from, and can change (`app.resize`).

import { spawn } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';
import { JSDOM } from 'jsdom';

const root = new URL('../../', import.meta.url);
const read = (path) => readFileSync(new URL(path, root), 'utf8');

// The page, with the same CSS the app gets: jsdom loads no linked
// stylesheet, so Trunk's link to it (which does nothing in a browser
// either) becomes a <style> holding ui/style.css, in the link's place.
// Its lines are indented eight spaces, as for a <style> there, because
// some tests read the stylesheet's text by its indentation.
const STYLESHEET_LINK = '<link data-trunk rel="css" href="style.css" />';
const HTML = (() => {
    const page = read('ui/index.html');
    if (page.split(STYLESHEET_LINK).length !== 2) {
        throw new Error(`ui/index.html should link its stylesheet once, as ${STYLESHEET_LINK}`);
    }
    const css = read('ui/style.css').replace(/^(?=.)/gm, '        ');
    return page.replace(STYLESHEET_LINK, () => `<style>\n${css}    </style>`);
})();

// The page's Rust pieces, as Trunk built them into dist/ (`npm test` runs
// `trunk build` first): the wasm-bindgen glue, a classic script
// (no-modules), and the module. jsdom runs no module scripts and has no
// fetch, so the page's own loader (ui/leptos-loader.js) can't run here; the
// harness runs the glue itself and hands it the bytes, where the loader
// hands it a URL. The same files the app serves, so the tests see what it
// ships.
const LEPTOS_GLUE = read('dist/ui-leptos.js');
const LEPTOS_WASM = readFileSync(new URL('dist/ui-leptos_bg.wasm', root));

// The bundled translation files: the exact strings the seed step stores.
// Tests compare what the page shows and copies against these, so they're
// independent of the database the bridge serves from.
export const BIBLES = {
    kjv: JSON.parse(read('src-tauri/data/kjv.json')),
    // Five verses the WEB doesn't number are empty strings (`isNumbered`).
    web: JSON.parse(read('src-tauri/data/web.json')),
    // A verse the BSB doesn't number is null; its footnotes are apart.
    bsb: JSON.parse(read('src-tauri/data/bsb.json')),
};
const BOOK_NAMES = BIBLES.kjv.map((b) => b.name);

export const bookId = (name) => {
    const index = BOOK_NAMES.indexOf(name);
    if (index === -1) throw new Error(`no book ${name}`);
    return index + 1;
};

/**
 * Whether a bundled file's entry is a verse the translation numbers: not
 * null (the BSB's), and not empty (the WEB's five, Luke 17:36, Acts 8:37,
 * 15:34, 24:7 and Romans 16:25), the seed step's own rule.
 */
const isNumbered = (text) => typeof text === 'string' && text !== '';

/** A verse's stored text: exactly the string in the bundled data file. */
export function storedVerse(code, book, chapter, verse) {
    const text = BIBLES[code][bookId(book) - 1].chapters[chapter - 1][verse - 1];
    if (!isNumbered(text)) throw new Error(`no ${code} ${book} ${chapter}:${verse}`);
    return text;
}

/**
 * A verse as the app shows it ({ text, parts, footnotes }), from its stored
 * text, by the backend's own rule: the KJV's supplied words as words and
 * its margin notes as footnotes; any other translation as stored.
 */
export function shownVerse(code, book, chapter, verse) {
    return backend('__verse_text', { code, text: storedVerse(code, book, chapter, verse) });
}

/** The chapter's last verse in the translation: the last one it numbers. */
export function verseCount(code, book, chapter) {
    const verses = BIBLES[code][bookId(book) - 1].chapters[chapter - 1];
    return verses.findLastIndex(isNumbered) + 1;
}

// ---- The bridge process

const BRIDGE = process.env.GOSPEL_GETTER_BRIDGE
    || fileURLToPath(new URL(`src-tauri/target/debug/examples/frontend_bridge${process.platform === 'win32' ? '.exe' : ''}`, root));

let bridge = null;

function startBridge() {
    const dir = mkdtempSync(join(tmpdir(), 'gospel-getter-frontend-'));
    const removeDir = () => rmSync(dir, { recursive: true, force: true });
    // A file that ends without closing its bridge leaves no database behind
    // either, where it can: on Windows, the bridge may still have it open.
    const removeAtExit = () => {
        try {
            removeDir();
        } catch {}
    };
    process.once('exit', removeAtExit);
    const child = spawn(BRIDGE, [join(dir, 'gospel_getter.db')], { stdio: ['pipe', 'pipe', 'pipe'] });
    const pending = new Map();
    let stderr = '';
    let nextId = 1;
    child.stderr.on('data', (chunk) => {
        stderr = (stderr + chunk).slice(-4000);
    });
    let markReady;
    let markFailed;
    const ready = new Promise((resolve, reject) => {
        markReady = resolve;
        markFailed = reject;
    });
    createInterface({ input: child.stdout }).on('line', (line) => {
        const message = JSON.parse(line);
        if (message.ready) {
            markReady();
            return;
        }
        if (message.channel) {
            // A Channel message for a call still in progress.
            const channel = pending.get(message.id)?.channels[message.channel];
            if (channel) channel.onmessage(message.message);
            return;
        }
        const request = pending.get(message.id);
        pending.delete(message.id);
        if (!request) return;
        if ('err' in message) {
            // Tauri's invoke rejects with the command's error value itself.
            request.reject(message.err);
        } else {
            request.resolve(message.ok);
        }
    });
    const exited = new Promise((resolve) => child.on('exit', resolve));
    child.on('error', (e) => markFailed(new Error(`couldn't start ${BRIDGE}: ${e.message}`)));
    exited.then((code) => {
        const error = new Error(`frontend bridge exited (${code}):\n${stderr}`);
        markFailed(error);
        for (const request of pending.values()) request.reject(error);
        pending.clear();
    });
    return {
        ready,
        call(cmd, args, channels = {}) {
            const id = nextId++;
            return new Promise((resolve, reject) => {
                pending.set(id, { resolve, reject, channels });
                child.stdin.write(`${JSON.stringify({ id, cmd, args })}\n`);
            });
        },
        async close() {
            child.stdin.end();
            await exited;
            process.removeListener('exit', removeAtExit);
            removeDir();
        },
    };
}

/** Calls a command on the real backend. */
export async function backend(cmd, args = {}, channels = {}) {
    if (!bridge) bridge = startBridge();
    await bridge.ready;
    return bridge.call(cmd, args, channels);
}

/**
 * Scripts updates for the next calls (until the next openApp): `check` is
 * null (no update), an update ({ version, notes, date, canSelfUpdate }),
 * { problem } or { noAnswer: true } (given up on after the app's own time
 * limit, which `checkTimeoutMs` shortens); `install` is { events, problem }
 * (no problem: it restarts, and never answers), and installing Go back's
 * release too. `previous` is what this release's previous.json names, {
 * version, schemaVersion } (none: offline or a 404), which the app's own
 * rules judge; `backupFolder` is where Go back saves its backup in place
 * of beside the database; `mode: 'link'` is a build that can't update
 * itself (Go back's rule; the check's is `canSelfUpdate`). Problems are the app's: offline, noReleaseInfo,
 * notForThisInstall, notVerified, packageNotInstalled,
 * installerDidntStart, other.
 */
export function setUpdate(script) {
    return backend('__set_update', script);
}

// Tauri's Channel, as much of it as the page uses: a message handler, and
// the id it's passed to a command as.
let channelCount = 0;
class Channel {
    constructor(onmessage) {
        this.id = ++channelCount;
        this.onmessage = onmessage || (() => {});
    }

    toJSON() {
        return `__CHANNEL__:${this.id}`;
    }
}

/** Stops this test file's bridge and deletes its database. */
export async function closeBridge() {
    if (bridge) {
        const b = bridge;
        bridge = null;
        await b.close();
    }
}

// ---- The page

/**
 * Boots the page at `book` `chapter` in `translation` (as a saved reading
 * position) and waits for the reading pane. `clipboard` is 'ok', 'reject',
 * 'missing' or 'gesture' (it writes only within `app.click` or `app.key`,
 * as WebKitGTK's clipboard writes only within the click or key press that
 * asked: a write after an await is refused); `compare` and `readerMode`
 * preset those display settings;
 * `failing` maps commands to the error they reject with from the start.
 * `fresh` starts with no saved reading position, as a new install does;
 * `keepPosition` keeps the one the last session saved (with where in its
 * chapter the reader was), as a restart does;
 * `storage` presets the page's local storage (see `app.storage()`);
 * `update` scripts updates from the start (see `setUpdate`);
 * `hold` lists commands held from the start, until `app.release(cmd)`
 * (waiting for the page to be idle doesn't wait for them meanwhile);
 * `width` is the window's width for matchMedia (1280, the app's default,
 * which shows the book and chapter sidebar; see `app.resize`);
 * `alterReading` and `alter` (command name → function) rewrite answers,
 * for escaping tests only.
 */
export async function openApp({
    book = 'John',
    chapter = 3,
    translation = 'kjv',
    clipboard = 'ok',
    readerMode = false,
    compare = false,
    keepBookmarks = false,
    failing = {},
    fresh = false,
    keepPosition = false,
    storage = {},
    update = null,
    hold = [],
    width = 1280,
    // Whether the page runs in Chromium (window.chrome), which anchors
    // scrolling through a window resize, as WebView2 does; WebKitGTK and
    // jsdom don't.
    chromium = false,
    alterReading = (dto) => dto,
    alter = {},
    // Called with the page's window before its scripts run (fake timers).
    setUp = () => {},
    // The page's Rust pieces: loaded at once (as the app usually has them
    // by the end of boot), not until the test calls `app.loadPieces()`
    // ('late': after boot, as on a slow start; the chapter comes with
    // them), or never (false: as when the WebAssembly fails to load, which
    // the page's loader then says).
    leptos = true,
} = {}) {
    await backend('__reset', fresh
        ? { translationCode: translation, keepBookmarks }
        : { bookId: bookId(book), chapter, translationCode: translation, keepBookmarks, keepPosition });
    if (update) await setUpdate(update);

    const calls = [];
    const clipboardWrites = [];
    const state = { failReading: false, clipboard, gesture: false, failing: new Map(Object.entries(failing)), held: new Map(), heldAnswers: [], heldFailures: [] };
    // Runs `dispatch` as a click or key press: the clipboard's 'gesture'
    // mode writes only meanwhile.
    const gesture = (dispatch) => {
        state.gesture = true;
        try {
            dispatch();
        } finally {
            state.gesture = false;
        }
    };
    const releases = new Map();
    for (const cmd of hold) {
        state.held.set(cmd, new Promise((resolve) => releases.set(cmd, resolve)));
    }

    const invoke = (cmd, args = {}) => {
        const call = { cmd, args, done: false };
        calls.push(call);
        const answered = answer(cmd, args).finally(() => {
            call.done = true;
        });
        // Settles once it's answered, either way: what `idle` waits for.
        call.answered = answered.then(() => {}, () => {});
        return answered;
    };
    const answer = async (cmd, args) => {
        if (cmd === 'get_reading' && state.failReading) {
            throw 'simulated get_reading failure';
        }
        if (state.failing.has(cmd)) {
            throw state.failing.get(cmd);
        }
        const failure = state.heldFailures.findIndex((h) => h.cmd === cmd);
        if (failure !== -1) {
            const { message, until } = state.heldFailures.splice(failure, 1)[0];
            await until;
            throw message;
        }
        if (state.held.has(cmd)) {
            await state.held.get(cmd);
        }
        const channels = Object.fromEntries(Object.entries(args).filter(([, v]) => v instanceof Channel));
        const result = await backend(cmd, JSON.parse(JSON.stringify(args)), channels);
        const late = state.heldAnswers.findIndex((h) => h.cmd === cmd);
        if (late !== -1) await state.heldAnswers.splice(late, 1)[0].until;
        if (cmd === 'get_reading' && result) return alterReading(result);
        return alter[cmd] ? alter[cmd](result) : result;
    };

    const errors = [];
    // Width media queries, answered from `media.width`; each list tells its
    // listeners when its answer changes.
    const media = { width, lists: [] };
    const widthQuery = (query) => {
        const m = /^\((min|max)-width:\s*(\d+)px\)$/.exec(query.trim());
        if (!m) throw new Error(`the harness can't answer the media query ${query}`);
        return () => (m[1] === 'min' ? media.width >= Number(m[2]) : media.width <= Number(m[2]));
    };
    const dom = new JSDOM(HTML, {
        url: 'http://tauri.localhost/',
        runScripts: 'dangerously',
        pretendToBeVisual: true,
        beforeParse(window) {
            for (const [key, value] of Object.entries(storage)) window.localStorage.setItem(key, value);
            if (readerMode) window.localStorage.setItem('gospel-getter-reader-mode', 'on');
            if (compare) window.localStorage.setItem('gospel-getter-compare', 'on');
            if (chromium) window.chrome = {};
            setUp(window);
            window.__TAURI__ = { core: { invoke, Channel } };
            window.matchMedia = (query) => {
                const matches = widthQuery(query);
                const listeners = [];
                const list = {
                    media: query,
                    get matches() { return matches(); },
                    addEventListener(type, fn) { if (type === 'change') listeners.push(fn); },
                    removeEventListener() {},
                    addListener(fn) { listeners.push(fn); },
                    removeListener() {},
                };
                media.lists.push({ list, listeners, last: matches() });
                return list;
            };
            const stub = {
                writeText(text) {
                    if (state.clipboard === 'reject' || (state.clipboard === 'gesture' && !state.gesture)) {
                        return Promise.reject(
                            new window.DOMException('The request is not allowed', 'NotAllowedError'),
                        );
                    }
                    clipboardWrites.push(text);
                    return Promise.resolve();
                },
            };
            Object.defineProperty(window.navigator, 'clipboard', {
                configurable: true,
                get: () => (state.clipboard === 'missing' ? undefined : stub),
            });
            window.console.error = (...args) => errors.push(args);
        },
    });
    const { window } = dom;
    const document = window.document;
    if (leptos === true) await loadLeptos(window);
    // Without them, the page's loader says they failed, as in the app.
    if (leptos === false) document.dispatchEvent(new window.CustomEvent('gospel-getter:pieces-failed'));
    const SELECTABLE = '.chapter-main .verse[data-translation]';

    const app = {
        window,
        document,
        calls,
        clipboardWrites,
        consoleErrors: errors,
        /**
         * Loads the page's Rust pieces now (with `leptos: 'late'`), and
         * waits for what they let go on (the rest of boot: the chapter, the
         * Library's lists, the welcome, the launch check).
         */
        async loadPieces() {
            await loadLeptos(window);
            await settle();
            await app.idle();
        },
        /** The page's local storage, to carry into the next openApp (a restart). */
        storage() {
            const out = {};
            for (let i = 0; i < window.localStorage.length; i++) {
                const key = window.localStorage.key(i);
                out[key] = window.localStorage.getItem(key);
            }
            return out;
        },
        /**
         * Resizes the window to `width`, telling media query listeners that
         * change. `events` are window events to fire first, in order, as a
         * browser fires its resize event (and then the scroll event of
         * anything that scrolled) before media query listeners hear of it.
         */
        resize(newWidth, { events = [] } = {}) {
            media.width = newWidth;
            for (const type of events) window.dispatchEvent(new window.Event(type));
            for (const entry of media.lists) {
                const now = entry.list.matches;
                if (now === entry.last) continue;
                entry.last = now;
                for (const fn of entry.listeners) fn({ matches: now, media: entry.list.media });
            }
        },
        setClipboard(mode) {
            state.clipboard = mode;
        },
        failReading(on = true) {
            state.failReading = on;
        },
        /** Makes `cmd` reject with `message` (as a Tauri command error would), or stop. */
        failCommand(cmd, message = `simulated ${cmd} failure`) {
            if (message === null) state.failing.delete(cmd);
            else state.failing.set(cmd, message);
        },
        /** Lets go of `cmd`, held from the start (see `hold`). */
        release(cmd) {
            state.held.delete(cmd);
            releases.get(cmd)();
            releases.delete(cmd);
        },
        /** Holds every `cmd` call until the returned function is called. */
        holdCommand(cmd) {
            let release;
            state.held.set(cmd, new Promise((resolve) => { release = resolve; }));
            return () => {
                state.held.delete(cmd);
                release();
            };
        },
        /**
         * Answers the next `cmd` call at once, but holds the answer back
         * until the returned function is called: what it says is then out
         * of date, as an answer overtaken by a later one is.
         */
        holdAnswer(cmd) {
            let release;
            state.heldAnswers.push({ cmd, until: new Promise((resolve) => { release = resolve; }) });
            return () => release();
        },
        /**
         * Makes the next `cmd` call fail with `message`, but only when the
         * returned function is called: a failure that arrives late.
         */
        holdFailure(cmd, message) {
            let release;
            state.heldFailures.push({ cmd, message, until: new Promise((resolve) => { release = resolve; }) });
            return () => release();
        },
        /** The answer the next native file dialog gives: a path, or null (cancelled). */
        async pick(path) {
            await backend('__set_picker', { path });
        },
        /** The element of a header surface: 'translation', 'aa', 'library', 'menu', 'about', 'picker' or 'recent'. */
        surface(name) {
            return document.getElementById({ translation: 'translation-popover', aa: 'aa-popover', library: 'library-panel', menu: 'app-menu', about: 'about-overlay', picker: 'picker', recent: 'recent-places-menu' }[name]);
        },
        /** Opens a header surface the way a reader would (About through the ☰ menu). */
        open(name) {
            if (!app.surface(name).hidden) return;
            if (name === 'about') {
                app.open('menu');
                app.click(document.getElementById('about-btn'));
                return;
            }
            app.click(document.getElementById({ translation: 'translation-toggle', aa: 'aa-toggle', library: 'library-toggle', menu: 'menu-toggle', recent: 'recent-places-toggle' }[name]));
        },
        /** Opens the Library on its 'bookmarks' or 'highlights' tab. */
        openLibrary(tab = 'bookmarks') {
            app.open('library');
            app.click(document.getElementById(`library-tab-${tab}`));
        },
        /** ☰ → Export data…: its chooser, open and drawn (Everything, the backup, or My notes). */
        async openExport() {
            app.open('menu');
            app.click(document.getElementById('export-data-btn'));
            await until(() => !document.getElementById('export-choice-overlay').hidden, 'the export chooser');
            await settle();
        },
        /** ☰ → Export data… → Everything (backup): the backup, saved (or not) as the next file dialog answers. */
        async exportEverything() {
            await app.openExport();
            const before = calls.length;
            app.click(document.getElementById('export-choice-everything'));
            await app.idle(before, 'export_reader_data');
        },
        /** The toast export and import report in (its text stays after it fades). */
        toast() {
            return document.getElementById('data-status');
        },
        bookmarkItems() {
            return [...document.querySelectorAll('#bookmark-list .bookmark-item')].map((li) => ({
                reference: li.querySelector('.bookmark-ref').textContent,
                preview: li.querySelector('.bookmark-preview').textContent,
                missing: li.querySelector('.bookmark-preview').classList.contains('is-missing'),
                partial: !!li.querySelector('.bookmark-partial'),
                open: li.querySelector('.bookmark-open'),
                remove: li.querySelector('.bookmark-remove'),
            }));
        },
        bookmarkButton() {
            return document.querySelector('.verse-actions .verse-bookmark-btn');
        },
        searchInput() {
            return document.getElementById('search-input');
        },
        searchPanel() {
            return document.getElementById('search-panel');
        },
        searchStatus() {
            return document.getElementById('search-status').textContent;
        },
        searchResults() {
            return [...document.querySelectorAll('#search-results .search-result')];
        },
        /** Types `query` into the search box and waits for its results. */
        async search(query) {
            if (app.searchPanel().hidden) app.key('/');
            const before = app.calls.length;
            app.type(app.searchInput(), query);
            await app.idle(before, 'search');
        },
        /** Waits until a `cmd` call made after call number `since` has finished, and every call since. */
        async idle(since = 0, cmd = null) {
            if (cmd) {
                await until(() => calls.slice(since).some((c) => c.cmd === cmd), `${cmd} calls`);
                // Its answer itself, not polled for: an export answers once its
                // file is fsynced, which a busy disk can make outlast until's polling.
                if (!releases.has(cmd)) await Promise.all(calls.slice(since).filter((c) => c.cmd === cmd).map((c) => c.answered));
            }
            // Calls can lead to more calls (adding a bookmark reloads the
            // list), so wait until things stay quiet, not just until the
            // first batch finishes.
            for (;;) {
                await until(() => {
                    const recent = calls.slice(since);
                    return (!cmd || recent.some((c) => c.cmd === cmd)) && recent.every((c) => c.done || releases.has(c.cmd));
                }, `${cmd || 'backend'} calls`);
                const count = calls.length;
                await settle();
                await new Promise((r) => setTimeout(r, 10));
                if (calls.length === count && calls.slice(since).every((c) => c.done || releases.has(c.cmd))) return;
            }
        },
        isComparing() {
            return !!document.querySelector('.compare-grid');
        },
        compareColumns() {
            return [...document.querySelectorAll('.compare-head')].map((h) => h.textContent.trim());
        },
        /** Verse `n` of the chapter being read (in column `code` if given). */
        verse(n, code) {
            const column = code ? `[data-translation="${code}"]` : '';
            const els = document.querySelectorAll(`${SELECTABLE}${column}[data-verse="${n}"]`);
            if (els.length !== 1) throw new Error(`expected one verse ${n}${code ? ` (${code})` : ''}, found ${els.length}`);
            return els[0];
        },
        sideVerse(which, n) {
            return document.querySelectorAll(`.chapter-side-${which} .verse`)[n - 1];
        },
        selectedVerseNumbers(code) {
            return [...document.querySelectorAll(`${SELECTABLE}.verse-selected`)]
                .filter((el) => !code || el.dataset.translation === code)
                .map((el) => Number(el.dataset.verse));
        },
        bookmarkedVerseNumbers(code) {
            return [...document.querySelectorAll(`${SELECTABLE}.is-bookmarked`)]
                .filter((el) => !code || el.dataset.translation === code)
                .map((el) => Number(el.dataset.verse));
        },
        actions() {
            return document.querySelector('.verse-actions');
        },
        status() {
            return document.querySelector('.verse-actions-status');
        },
        notice() {
            const el = document.getElementById('reader-notice');
            return el.hidden ? '' : el.textContent;
        },
        heading() {
            return document.querySelector('.chapter-heading').textContent;
        },
        /**
         * Clicks `el` (mousedown, mouseup, click). Returns the mousedown
         * event, which can also be awaited: see `flushed`.
         */
        click(el, opts = {}) {
            const init = { bubbles: true, cancelable: true, button: 0, ...opts };
            const down = new window.MouseEvent('mousedown', init);
            gesture(() => {
                el.dispatchEvent(down);
                el.dispatchEvent(new window.MouseEvent('mouseup', init));
                el.dispatchEvent(new window.MouseEvent('click', init));
            });
            return flushed(down);
        },
        /** Presses `key` on `target`. Returns the keydown event, which can also be awaited: see `flushed`. */
        key(key, opts = {}, target = document.body) {
            const event = new window.KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...opts });
            gesture(() => target.dispatchEvent(event));
            return flushed(event);
        },
        type(input, text) {
            input.value = text;
            input.dispatchEvent(new window.Event('input', { bubbles: true }));
        },
        /** Clicks Copy, and waits for the copy (its text may still be on its way). */
        async copyButton() {
            const btn = document.querySelector('.verse-actions .verse-copy-btn');
            if (!btn) throw new Error('no Copy button shown');
            const before = calls.length;
            app.click(btn);
            await app.idle(Math.max(0, before - 1));
        },
        async waitForHeading(text) {
            await until(() => document.querySelector('.chapter-heading')?.textContent === text, `heading ${text}`);
        },
        until,
        close() {
            window.close();
        },
    };

    // The chapter, or the notice saying it couldn't be read (or, without
    // the pieces, that it's shown as plain text). Pieces that load late draw
    // the chapter then.
    if (leptos !== 'late') {
        await until(() => document.getElementById('reading-pane-inner') || app.notice(), 'reading pane');
    }
    // Boot loads the bookmark list, then the highlights; wait for all of
    // it to finish. The list is the Rust pieces' (the Library), so there is
    // none to wait for without them.
    if (leptos === true) await until(() => document.querySelector('#bookmark-list li'), 'bookmark list');
    await app.idle();
    return app;
}

/**
 * Runs the page's Rust pieces in `window`, as the page's loader does in the
 * app: the glue as a classic script, then the module, which mounts them.
 * `wasm_bindgen` is the glue's top-level binding, and the options object
 * has to be the window's own (the glue tells it from the bytes by its
 * prototype), so the call is made from inside the window.
 */
async function loadLeptos(window) {
    const script = window.document.createElement('script');
    script.textContent = LEPTOS_GLUE;
    window.document.head.append(script);
    await window.eval('(bytes) => wasm_bindgen({ module_or_path: bytes })')(LEPTOS_WASM);
}

/**
 * The event `app.click` or `app.key` dispatched, which can also be awaited:
 * `await app.click(el)` resolves to it once the page's pending DOM updates
 * have flushed. The page's scripts update the DOM within the click or key
 * itself; its Rust pieces update it after the current task, so a test that
 * looks at them right after a click or key awaits it. Not awaited, it is
 * the event, as before.
 */
function flushed(event) {
    event.then = (resolve, reject) => {
        delete event.then;
        settle().then(() => resolve(event), reject);
    };
    return event;
}

export async function settle() {
    for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0));
}

async function until(check, what = 'condition') {
    for (let i = 0; i < 400; i++) {
        if (check()) return;
        await new Promise((r) => setTimeout(r, 5));
    }
    throw new Error(`timed out waiting for ${what}`);
}

// Helpers several test files share, one copy each. A file that called one
// by another name imports it under that name (`el as $`).

/** Opens the app with `options`, runs `body` on it, and closes it even if `body` throws. */
export async function withApp(options, body) {
    const app = await openApp(options);
    try {
        await body(app);
    } finally {
        app.close();
    }
}

export const el = (app, id) => app.document.getElementById(id);

/** The page's next animation frames have run (the margin is placed in one). */
export async function frame(app) {
    for (let i = 0; i < 2; i++) await new Promise((resolve) => app.window.requestAnimationFrame(resolve));
    await settle();
}

/** Clicks `target` and waits for the calls it makes (`cmd` among them, if given) to finish. */
export async function clickAndWaitForCalls(app, target, cmd) {
    const before = app.calls.length;
    app.click(target);
    await app.idle(before, cmd);
}

/** Clicks `target`, waits for the calls it makes (`cmd` among them) to finish, then for the next frames. */
export async function clickAndWaitForFrames(app, target, cmd) {
    const before = app.calls.length;
    app.click(target);
    await app.idle(before, cmd);
    await frame(app);
}

export async function waitFor(app, fn, cmd = 'get_reading') {
    const before = app.calls.length;
    fn();
    await app.idle(before, cmd);
}

export async function select(app, start, end = start) {
    const before = app.calls.length;
    app.click(app.verse(start));
    if (end !== start) app.click(app.verse(end), { shiftKey: true });
    await app.idle(before, 'list_notes');
}

/** ☰ → Export data… → Everything (backup), with the save dialog answering `path` (null: cancelled). */
export async function exportData(app, path) {
    await app.pick(path);
    await app.exportEverything();
}

/** ☰ → Import data… with the open dialog answering `path`, then Import in its preview. */
export async function importData(app, path) {
    await app.pick(path);
    app.open('menu');
    let before = app.calls.length;
    app.click(app.document.getElementById('import-data-btn'));
    await app.idle(before);
    before = app.calls.length;
    app.click(app.document.getElementById('import-confirm'));
    await app.idle(before, 'apply_import');
}

/** A note's text as shown, its line breaks (`<br>`, the note as Markdown) as new lines. */
export function shownText(el) {
    const copy = el.cloneNode(true);
    for (const br of copy.querySelectorAll('br')) br.replaceWith('\n');
    return copy.textContent;
}

export const pickerChapter = (app, bookName, chapter) => {
    const book = [...app.document.querySelectorAll('#picker .book-item')].find((b) => b.textContent.trim().startsWith(bookName));
    if (book.getAttribute('aria-expanded') !== 'true') app.click(book);
    return app.document.querySelector(`#picker .chapter-grid[data-book-id="${book.dataset.bookId}"] .chapter-btn[data-chapter="${chapter}"]`);
};

export const v2File = (highlights) => ({
    format: 'gospel-getter-reader-data',
    format_version: 2,
    exported_at: '2026-10-08T12:00:00.000Z',
    app_version: '2.5.0',
    reading_position: null,
    bookmarks: [],
    highlights,
});

export const main = (app) => app.document.querySelector('.chapter-main');
export const card = (app) => app.document.getElementById('selection-card');
export const isOpen = (app, name) => !app.surface(name).hidden;
export const shownOnScreen = (app, el) => app.window.getComputedStyle(el).display !== 'none';
export const where = (app) => [app.heading(), app.selectedVerseNumbers()];
export const markers = (el) => [...el.querySelectorAll('.fn-marker')].map((m) => m.textContent);
export const swatch = (app, color) => app.actions().querySelector(`.highlight-swatch[data-color="${color}"]`);
export const statusText = (app) => app.status().textContent;
export const shown = (app) => app.window.gospelGetterMargin.shown();
export const cardNotes = (app) => [...app.document.querySelectorAll('.verse-notes .note-card .note-card-body')].map((b) => b.textContent);
export const callsOf = (app, cmd) => app.calls.filter((c) => c.cmd === cmd);
/**
 * The commands asked of the backend since call number `since`, by name,
 * leaving out `save_reading_position`: the page saves the reading place by
 * itself once a chapter has been still for 400 ms (`reader::PLACE_SAVE_MS`),
 * and on a slow runner that lands inside any wait a test makes (an `idle`, a
 * `settle`, a timer, a frame). For a test that checks, after such a wait,
 * that nothing was asked: `assert.deepEqual(askedSince(app, before), [])`
 * names what was.
 */
export const askedSince = (app, since) => app.calls.slice(since).map((c) => c.cmd).filter((cmd) => cmd !== 'save_reading_position');
export const checks = (app) => app.calls.filter((c) => c.cmd === 'check_for_update').length;
export const savingOn = () => backend('get_ai_findings_enabled');
/** ☰ → Export data…'s My notes. */
export const myNotes = (app) => el(app, 'export-choice-notes');
export const chooserOpen = (app) => !el(app, 'export-choice-overlay').hidden;
export const notesDialogOpen = (app) => !el(app, 'export-notes-overlay').hidden;
export const notePanelOpen = (app) => !el(app, 'note-overlay').hidden;
export const overlayOpen = (app) => !el(app, 'import-overlay').hidden;
