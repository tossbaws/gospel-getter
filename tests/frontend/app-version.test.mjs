// About Gospel Getter, from the ☰ menu: the app's name, the version it
// reports about itself (which must be the one tauri.conf.json declares),
// Updates, a Release notes link to that version's release page, and a
// Support Gospel Getter link to the Ko-fi page, both of which the backend
// opens, and Report a problem and Open log folder under them. The version
// line stays quietly empty, and the Release notes link hidden, if the
// version can't be read.

import { after, test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { closeBridge, el as $, openApp, withApp } from './harness.mjs';

after(closeBridge);

const VERSION = JSON.parse(
    readFileSync(new URL('../../src-tauri/tauri.conf.json', import.meta.url), 'utf8'),
).version;

const versionLine = (app) => $(app, 'app-version');
const link = (app) => $(app, 'release-notes-link');
const supportLink = (app) => $(app, 'support-link');

test(`About shows the icon, the name and "Version ${VERSION}", as a modal like the import dialog`, () =>
    withApp({}, async (app) => {
        await app.idle(0, 'get_app_version');
        app.open('about');
        const panel = $(app, 'about-panel');
        assert.equal(app.surface('about').hidden, false);
        assert.ok(app.surface('menu').hidden, 'the menu closed behind it');
        assert.equal(panel.getAttribute('role'), 'dialog');
        assert.equal(panel.getAttribute('aria-modal'), 'true');
        assert.ok(panel.classList.contains('import-panel'), 'the import dialog’s look');
        assert.ok($(app, 'about-overlay').classList.contains('import-overlay'));
        assert.equal($(app, panel.getAttribute('aria-labelledby')).textContent, 'Gospel Getter');
        // The app icon at 128 px (icons.test.mjs checks it), shown at 56.
        const icon = panel.querySelector('img');
        assert.equal(icon.getAttribute('src'), 'favicon.png');
        assert.deepEqual([icon.getAttribute('width'), icon.getAttribute('height')], ['56', '56']);
        assert.ok(existsSync(new URL('../../dist/favicon.png', import.meta.url)), 'the page serves it');
        assert.equal(versionLine(app).textContent, `Version ${VERSION}`);
        assert.ok(panel.contains(versionLine(app)));
        assert.equal(app.document.activeElement, $(app, 'about-close'), 'focus moves in');
    }));

test('the Release notes link is this version’s release page, opened by the backend', () =>
    withApp({}, async (app) => {
        await app.idle(0, 'get_app_version');
        app.open('about');
        assert.equal(link(app).hidden, false);
        assert.equal(link(app).textContent, 'Release notes');
        assert.equal(link(app).getAttribute('href'), `https://github.com/tossbaws/gospel-getter/releases/tag/v${VERSION}`);
        assert.ok(link(app).closest('#about-panel'));

        const before = app.calls.length;
        const click = new app.window.MouseEvent('click', { bubbles: true, cancelable: true });
        link(app).dispatchEvent(click);
        assert.ok(click.defaultPrevented, 'the page doesn’t navigate itself');
        await app.idle(before, 'open_release_notes');
        // No URL from the page: the backend builds it from its own version.
        const [call] = app.calls.filter((c) => c.cmd === 'open_release_notes');
        assert.deepEqual(Object.keys(call.args), []);
        assert.equal($(app, 'release-notes-status').textContent, '');
        assert.equal(app.surface('about').hidden, false, 'About stays open');
    }));

test('a release page that can’t be opened says so', () =>
    withApp({ failing: { open_release_notes: 'Couldn’t open the release notes in your browser.' } }, async (app) => {
        await app.idle(0, 'get_app_version');
        app.open('about');
        const before = app.calls.length;
        app.click(link(app));
        await app.idle(before, 'open_release_notes');
        assert.equal($(app, 'release-notes-status').textContent, 'Couldn’t open the release notes in your browser.');
    }));

test('the Support Gospel Getter link is the Ko-fi page, opened by the backend', () =>
    withApp({}, async (app) => {
        await app.idle(0, 'get_app_version');
        app.open('about');
        const support = supportLink(app);
        assert.equal(support.hidden, false);
        assert.equal(support.textContent, 'Support Gospel Getter');
        assert.equal(support.getAttribute('href'), 'https://ko-fi.com/crcllc');
        assert.ok(support.closest('#about-panel .about-links'), 'among About’s links');

        const before = app.calls.length;
        const click = new app.window.MouseEvent('click', { bubbles: true, cancelable: true });
        support.dispatchEvent(click);
        assert.ok(click.defaultPrevented, 'the page doesn’t navigate itself');
        await app.idle(before, 'open_support_page');
        // Called once, with no URL from the page: the backend opens its own.
        const calls = app.calls.slice(before).filter((c) => c.cmd === 'open_support_page');
        assert.equal(calls.length, 1);
        assert.deepEqual(Object.keys(calls[0].args), []);
        assert.equal($(app, 'support-status').textContent, '');
        assert.equal(app.surface('about').hidden, false, 'About stays open');
    }));

test('a Support Gospel Getter page that can’t be opened says so', () =>
    withApp({ failing: { open_support_page: 'Couldn’t open the link in your browser.' } }, async (app) => {
        await app.idle(0, 'get_app_version');
        app.open('about');
        const before = app.calls.length;
        app.click(supportLink(app));
        await app.idle(before, 'open_support_page');
        assert.equal($(app, 'support-status').textContent, 'Couldn’t open the link in your browser.');
        assert.equal($(app, 'support-status').hidden, false);
    }));

test('Report a problem asks the backend for the message, with nothing from the page; the address is there as text', () =>
    withApp({}, async (app) => {
        await app.idle(0, 'get_app_version');
        app.open('about');
        const report = $(app, 'report-link');
        assert.equal(report.textContent, 'Report a problem');
        assert.equal(report.getAttribute('href'), 'mailto:help@chirhocode.com');
        assert.ok(report.closest('#about-panel .about-links'), 'among About’s links');
        assert.equal($(app, 'help-address').textContent, 'Or write to help@chirhocode.com.');

        const before = app.calls.length;
        const click = new app.window.MouseEvent('click', { bubbles: true, cancelable: true });
        report.dispatchEvent(click);
        assert.ok(click.defaultPrevented, 'the page doesn’t open the address itself');
        await app.idle(before, 'open_problem_report');
        const calls = app.calls.slice(before).filter((c) => c.cmd === 'open_problem_report');
        assert.equal(calls.length, 1);
        assert.deepEqual(Object.keys(calls[0].args), []);
        assert.equal($(app, 'report-status').textContent, '');
        assert.equal(app.surface('about').hidden, false, 'About stays open');
    }));

test('a mail program that can’t be opened says so beside Report a problem', () =>
    withApp({ failing: { open_problem_report: 'Couldn’t open your mail program.' } }, async (app) => {
        await app.idle(0, 'get_app_version');
        app.open('about');
        const before = app.calls.length;
        app.click($(app, 'report-link'));
        await app.idle(before, 'open_problem_report');
        assert.equal($(app, 'report-status').textContent, 'Couldn’t open your mail program.');
    }));

test('Open log folder asks the backend, and says why if it can’t', () =>
    withApp({}, async (app) => {
        await app.idle(0, 'get_app_version');
        app.open('about');
        const button = $(app, 'log-folder-btn');
        assert.equal(button.tagName, 'BUTTON');
        assert.equal(button.textContent, 'Open log folder');
        let before = app.calls.length;
        app.click(button);
        await app.idle(before, 'open_log_folder');
        const calls = app.calls.slice(before).filter((c) => c.cmd === 'open_log_folder');
        assert.equal(calls.length, 1);
        assert.deepEqual(Object.keys(calls[0].args), []);
        assert.equal($(app, 'log-folder-status').textContent, '');

        app.failCommand('open_log_folder', 'There’s no log folder on this computer yet.');
        before = app.calls.length;
        app.click(button);
        await app.idle(before, 'open_log_folder');
        assert.equal($(app, 'log-folder-status').textContent, 'There’s no log folder on this computer yet.');
    }));

test('Check now in About works, and About keeps the keyboard while open', () =>
    withApp({}, async (app) => {
        await app.idle(0, 'get_app_version');
        app.open('about');
        const before = app.calls.length;
        app.click($(app, 'update-check-btn'));
        await app.idle(before, 'check_for_update');
        assert.equal($(app, 'update-check-status').textContent, `Gospel Getter ${VERSION} is the latest version.`);

        // Modal: Tab wraps, shortcuts wait, the page behind can't be clicked away to.
        // Open log folder is About's last control.
        const last = $(app, 'log-folder-btn');
        last.focus();
        assert.ok(app.key('Tab', {}, last).defaultPrevented);
        assert.equal(app.document.activeElement, $(app, 'about-close'));
        assert.ok(app.key('Tab', { shiftKey: true }, $(app, 'about-close')).defaultPrevented);
        assert.equal(app.document.activeElement, last);
        app.key('ArrowRight', {}, last);
        app.key('/', {}, last);
        app.key('b', { ctrlKey: true }, last);
        await app.idle(0);
        assert.equal(app.heading(), 'John 3');
        assert.ok(app.searchPanel().hidden);
        assert.ok(app.surface('library').hidden);
        app.click(app.document.querySelector('.chapter-main .chapter-heading'));
        assert.equal(app.surface('about').hidden, false);

        // Escape closes it, and focus goes back to ☰, where it was opened.
        app.key('Escape', {}, last);
        assert.ok(app.surface('about').hidden);
        assert.equal(app.document.activeElement, $(app, 'menu-toggle'));
    }));

test('if the version can\'t be read, the line stays empty, the link hidden, and nothing else breaks', () =>
    withApp({ failing: { get_app_version: 'simulated failure' } }, async (app) => {
        await app.idle(0, 'get_app_version');
        app.open('about');
        assert.equal(versionLine(app).textContent, '');
        assert.equal(link(app).hidden, true);
        assert.deepEqual(app.consoleErrors, []);
        assert.equal(app.heading(), 'John 3');
    }));

// D2-02: About is modal, and its Tab trap brings back focus that got out
// of it, as the other dialogs' do: a click on its dimmed backdrop (which
// doesn't close it) leaves focus on the page behind, and Tab then goes to
// About's first control, Shift+Tab to its last, never into the page.
test('D2-02: focus that got outside About comes back in with Tab', () =>
    withApp({}, async (app) => {
        await app.idle(0, 'get_app_version');
        app.open('about');
        await app.idle(0);
        const panel = $(app, 'about-panel');
        assert.ok(panel.contains(app.document.activeElement), 'opened with focus inside');

        // The backdrop: About stays open; focus leaves it, as a click on
        // the page behind leaves it in a webview.
        await app.click($(app, 'about-overlay'));
        app.document.activeElement.blur();
        assert.equal(app.surface('about').hidden, false, 'About stays open');
        assert.ok(!panel.contains(app.document.activeElement), 'focus is outside About');
        const tab = await app.key('Tab', {}, app.document.activeElement);
        assert.ok(tab.defaultPrevented, 'Tab doesn’t walk into the page');
        assert.equal(app.document.activeElement, $(app, 'about-close'), 'the first control');

        // From a control on the page behind, Shift+Tab: the last.
        $(app, 'menu-toggle').focus();
        assert.equal(app.document.activeElement, $(app, 'menu-toggle'));
        const back = await app.key('Tab', { shiftKey: true }, $(app, 'menu-toggle'));
        assert.ok(back.defaultPrevented);
        assert.equal(app.document.activeElement, $(app, 'log-folder-btn'), 'the last control');
        // Inside, Tab wraps as before.
        assert.ok(app.key('Tab', {}, $(app, 'log-folder-btn')).defaultPrevented);
        assert.equal(app.document.activeElement, $(app, 'about-close'));
        assert.equal(app.surface('about').hidden, false);
    }));
