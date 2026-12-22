// The website in site/ downloads through GitHub's
// releases/latest/download/<name> links, which always resolve to the newest
// release because the release assets have the same names every time. These
// tests require exactly those five stable links, refuse any versioned
// download link (it would go stale with the next release), and fail until
// the version the site shows matches src-tauri/tauri.conf.json, so a
// version bump can't merge without updating it. They also check that the
// site's own links stay relative (it's served from /gospel-getter/ on
// github.io and later from a domain's root), that in-page anchors and local
// files exist, and that images keep their dimensions and alt text. The
// Support section's tips are plain links to Stripe Payment Links, the
// Stripe customer portal and Ko-fi: nothing from Stripe or Ko-fi loads on
// the site, and it never says "donate" or "donation".

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { JSDOM } from 'jsdom';
import { decodePng, icoFrames } from './png.mjs';

const root = new URL('../../', import.meta.url);
const site = new URL('site/', root);
// The site never shows a pre-release: the Website workflow and its gate
// (tools/release/site_version_gate.py) ignore them, so a pre-release's
// site shows the release it leads to (2.19.0-beta.1's shows 2.19.0). That
// can merge safely: the gate holds any deploy whose version isn't
// published yet.
const VERSION = JSON.parse(readFileSync(new URL('src-tauri/tauri.conf.json', root), 'utf8'))
    .version.replace(/[-+].*$/, '');
const REPO = 'https://github.com/tossbaws/gospel-getter';
const DOWNLOAD = `${REPO}/releases/latest/download/`;

// The release assets' names, the same in every release from v2.4.0 on.
const ASSETS = [
    'Gospel-Getter_x64-setup.exe',
    'Gospel-Getter_x64_en-US.msi',
    'Gospel-Getter_amd64.AppImage',
    'Gospel-Getter_amd64.deb',
    'SHA256SUMS',
];

const pages = readdirSync(site)
    .filter((name) => name.endsWith('.html'))
    .map((name) => {
        const html = readFileSync(new URL(name, site), 'utf8');
        return { name, html, document: new JSDOM(html).window.document };
    });

const links = (page) => [...page.document.querySelectorAll('a[href]')].map((a) => a.getAttribute('href'));
const allLinks = () => pages.flatMap((page) => links(page).map((href) => ({ page: page.name, href })));

test('the site has a homepage', () => {
    assert.ok(pages.some((p) => p.name === 'index.html'), 'site/index.html is missing');
});

test('the homepage links to all five release files by their stable latest-release links', () => {
    const index = pages.find((p) => p.name === 'index.html');
    const hrefs = new Set(links(index));
    const missing = ASSETS.filter((file) => !hrefs.has(DOWNLOAD + file));
    assert.deepEqual(missing, [], `site/index.html has no link to ${missing.map((f) => DOWNLOAD + f).join(', ')}`);
});

test('no download or release link names a version', () => {
    const versioned = allLinks().filter(({ href }) =>
        /\/releases\/(download|tag)\//.test(href)
        || (href.includes('/releases/latest/download/') && /\d+\.\d+\.\d+/.test(href)));
    assert.deepEqual(versioned, [], 'use releases/latest/download/<stable name> and releases/latest instead');
    const unknown = allLinks().filter(({ href }) =>
        href.startsWith(DOWNLOAD) && !ASSETS.includes(href.slice(DOWNLOAD.length)));
    assert.deepEqual(unknown, [], 'links to a release file the release doesn\'t have');
});

test(`every version number the site shows is ${VERSION}`, () => {
    for (const page of pages) {
        const text = page.document.body.textContent;
        const versions = [...text.matchAll(/\b\d+\.\d+\.\d+\b/g)].map((m) => m[0]);
        const stale = [...new Set(versions.filter((v) => v !== VERSION))];
        assert.deepEqual(stale, [], `${page.name} shows version ${stale.join(', ')}, but the app is ${VERSION}`);
        if (page.name === 'index.html') {
            assert.ok(versions.includes(VERSION), `${page.name} doesn't show the version ${VERSION}`);
        }
    }
});

test('internal links and files are relative, and exist', () => {
    for (const page of pages) {
        const refs = [...page.document.querySelectorAll('[href], [src], [srcset], [poster]')].flatMap((el) => [
            el.getAttribute('href'),
            el.getAttribute('src'),
            el.getAttribute('poster'),
            ...(el.getAttribute('srcset') || '').split(',').map((s) => s.trim().split(/\s+/)[0]),
        ]).filter(Boolean);
        for (const ref of refs) {
            if (/^(https?:|mailto:)/.test(ref) || ref.startsWith('#')) continue;
            assert.ok(!ref.startsWith('/'), `${page.name}: ${ref} is root-relative and would break under /gospel-getter/`);
            const path = ref.split(/[?#]/)[0];
            assert.ok(existsSync(new URL(path, site)), `${page.name}: ${ref} doesn't exist in site/`);
        }
    }
});

test('every in-page anchor has a target', () => {
    for (const page of pages) {
        const anchors = links(page).filter((href) => href.startsWith('#') && href.length > 1);
        const missing = anchors.filter((href) => !page.document.getElementById(href.slice(1)));
        assert.deepEqual([...new Set(missing)], [], `${page.name} links to anchors that don't exist`);
    }
});

test('images have alt text and dimensions', () => {
    for (const page of pages) {
        for (const img of page.document.querySelectorAll('img')) {
            const src = img.getAttribute('src');
            assert.ok(img.hasAttribute('alt'), `${page.name}: ${src} has no alt attribute`);
            assert.ok(img.getAttribute('width') && img.getAttribute('height'), `${page.name}: ${src} has no width/height`);
        }
    }
});

// Moving pictures beside text have to be stoppable (WCAG 2.2.2, Pause, Stop,
// Hide), and without a script only the browser's own video controls do that.
test('videos wait for the reader, can be paused, and are described', () => {
    for (const page of pages) {
        for (const video of page.document.querySelectorAll('video')) {
            const src = video.getAttribute('src');
            assert.ok(video.hasAttribute('controls'), `${page.name}: ${src} can't be paused: it has no controls`);
            for (const attribute of ['autoplay', 'loop']) {
                assert.ok(!video.hasAttribute(attribute), `${page.name}: ${src} has ${attribute}`);
            }
            // index.html says why not "none".
            assert.equal(video.getAttribute('preload'), 'metadata', `${page.name}: ${src} should have preload="metadata"`);
            assert.ok(video.getAttribute('poster'), `${page.name}: ${src} has no poster`);
            assert.ok(video.getAttribute('width') && video.getAttribute('height'), `${page.name}: ${src} has no width/height`);
            assert.ok(video.getAttribute('aria-label'), `${page.name}: ${src} has no label`);
            const description = page.document.getElementById(video.getAttribute('aria-describedby'));
            assert.ok(description?.textContent.trim(), `${page.name}: ${src} has no description`);
        }
    }
    // An animated image can't be paused at all, so none is used.
    const animated = readdirSync(new URL('assets/', site)).filter((name) => /\.(avif|gif|apng)$/.test(name));
    assert.deepEqual(animated, [], 'use a <video> with controls instead of an animated image');
});

test('the Chi Rho Code LLC mark is the favicon and the header icon, and only there and in About', () => {
    const { document } = pages.find((p) => p.name === 'index.html');
    // Favicons: the detailed mark at every size, an .ico holding 16–64, and
    // a 180px Apple touch icon, all written by packaging/generate_icons.py.
    const icons = [...document.querySelectorAll('link[rel="icon"], link[rel="apple-touch-icon"]')]
        .map((l) => [l.getAttribute('rel'), l.getAttribute('sizes'), l.getAttribute('href')]);
    assert.deepEqual(icons, [
        ['icon', '16x16 32x32 48x48 64x64', 'assets/brand/favicon.ico'],
        ['icon', '16x16', 'assets/brand/chirho-code-mark-16.png'],
        ['icon', '32x32', 'assets/brand/chirho-code-mark-32.png'],
        ['icon', '48x48', 'assets/brand/chirho-code-mark-48.png'],
        ['icon', '64x64', 'assets/brand/chirho-code-mark-64.png'],
        ['apple-touch-icon', '180x180', 'assets/brand/chirho-code-mark-180.png'],
    ]);
    // The guide's head carries the same .ico, 32 and Apple touch icon.
    const guide = pages.find((p) => p.name === 'guide.html').document;
    assert.deepEqual(
        [...guide.querySelectorAll('link[rel="icon"], link[rel="apple-touch-icon"]')].map((l) => l.getAttribute('href')),
        ['assets/brand/favicon.ico', 'assets/brand/chirho-code-mark-32.png', 'assets/brand/chirho-code-mark-180.png'],
    );
    // The header brand icon, crisp at 2x, on both pages.
    for (const doc of [document, guide]) {
        const brand = doc.querySelector('.brand > img');
        assert.equal(brand.getAttribute('src'), 'assets/brand/chirho-code-mark-48.png');
        assert.equal(brand.getAttribute('srcset'), 'assets/brand/chirho-code-mark-48.png 1x, assets/brand/chirho-code-mark-180.png 2x');
        assert.equal(brand.getAttribute('alt'), '');
    }
    // So is the footer: no mark, no Alpha and Omega, just the credit.
    const footer = document.querySelector('.site-footer');
    assert.equal(footer.querySelectorAll('img, .ornament').length, 0);
    assert.ok(
        [...footer.querySelectorAll('p')].some((p) => p.textContent === 'Gospel Getter is made by Chi Rho Code LLC and released under the MIT license.'),
    );
    // The app's icon is the same mark: its 16 to 64 px frames are these
    // favicons and the .ico's frames, pixel for pixel (packaging/
    // generate_icons.py writes both; tests/frontend/icons.test.mjs checks
    // every one is the detailed mark).
    const appFrames = new Map(icoFrames(readFileSync(new URL('src-tauri/icons/icon.ico', root))).map((f) => [f.size, f.png]));
    const siteFrames = new Map(icoFrames(readFileSync(new URL('assets/brand/favicon.ico', site))).map((f) => [f.size, f.png]));
    assert.deepEqual([...siteFrames.keys()], [16, 32, 48, 64]);
    for (const size of [16, 32, 48, 64]) {
        const favicon = decodePng(readFileSync(new URL(`assets/brand/chirho-code-mark-${size}.png`, site)));
        const app = decodePng(appFrames.get(size));
        assert.ok(favicon.rgba.equals(app.rgba), `the app's ${size}px icon is the site's`);
        assert.ok(decodePng(siteFrames.get(size)).rgba.equals(app.rgba), `the site's favicon.ico ${size}px is the app's`);
    }
    // The Apple touch icon (and the header's 2x) is the detailed mark too:
    // the round window with clear corners, and its cyan glass.
    const touch = decodePng(readFileSync(new URL('assets/brand/chirho-code-mark-180.png', site)));
    assert.deepEqual([touch.width, touch.height], [180, 180]);
    let opaque = 0;
    let cyan = 0;
    for (let i = 0; i < touch.rgba.length; i += 4) {
        const [r, g, b, a] = touch.rgba.subarray(i, i + 4);
        if (a < 255) continue;
        opaque++;
        if (g > 150 && b > 150 && r < 120) cyan++;
    }
    assert.equal(touch.rgba[3], 0, 'the Apple touch icon\'s corner is transparent');
    assert.ok(cyan > 0.04 * opaque, `the Apple touch icon has the cyan glass (${cyan} of ${opaque} pixels)`);
    // No flat drawing of the mark ships, and nothing on the site names one.
    assert.deepEqual(readdirSync(new URL('assets/brand/', site)).filter((name) => name.includes('flat')), []);
    for (const name of ['index.html', 'guide.html', 'brand.css', 'gospel-getter.css', 'README.md']) {
        assert.ok(!readFileSync(new URL(name, site), 'utf8').includes('chirho-code-flat'), `site/${name} names a flat icon`);
    }
    // One mark in the header: the byline is text only.
    assert.equal(document.querySelector('.brand-byline').textContent, 'by Chi Rho Code LLC');
    assert.equal(document.querySelectorAll('.brand-byline img').length, 0);
    // The detailed mark, large and described, in About the maker.
    const mark = document.querySelector('#about .maker-mark img');
    assert.match(mark.getAttribute('src'), /^assets\/brand\/chirho-code-mark-240\.webp$/);
    assert.match(mark.getAttribute('srcset'), /chirho-code-mark-480\.webp 2x/);
    assert.match(mark.getAttribute('alt'), /^Chi Rho Code LLC logo: a gold Chi-Rho in a round stained-glass window/);
    // Alpha and Omega flank the About heading only, hidden from assistive
    // technology.
    const ornaments = [...document.querySelectorAll('.ornament')];
    assert.deepEqual(ornaments.map((o) => o.textContent), ['Α', 'Ω']);
    for (const o of ornaments) {
        assert.equal(o.getAttribute('aria-hidden'), 'true');
        assert.ok(o.closest('#about-title'));
    }
    assert.equal(
        document.getElementById('about-title').textContent.replace(/[ΑΩ]/g, ''),
        'About the maker',
    );
});

test('the feature screenshots are in the default theme, Chi Rho; the theme demo offers every theme but System, Chi Rho first', () => {
    const { document } = pages.find((p) => p.name === 'index.html');
    for (const img of document.querySelectorAll('.hero-shot img, .feature .shot img')) {
        if (img.getAttribute('alt') === '') continue; // the selection card's lit copy, over its described twin
        assert.match(img.getAttribute('alt'), /in the Chi Rho theme/, img.getAttribute('src'));
        assert.doesNotMatch(img.getAttribute('alt'), /Matrix|Classic Light/);
    }
    // System has no choice of its own: it shows Vellum or Chi Rho, as the computer is set.
    const choices = [...document.querySelectorAll('#themes .control-theme input')];
    assert.deepEqual(
        choices.map((input) => document.querySelector(`label[for="${input.id}"]`).textContent.trim()),
        ['Chi Rho', 'Vellum', 'Classic Light', 'Classic Dark', 'Vaporwave', 'Matrix', 'Beast Slayer', 'Hot Pink'],
    );
    assert.deepEqual(choices.filter((input) => input.hasAttribute('checked')).map((input) => input.id), ['theme-chi-rho']);
});

test('the theme demo uses the app\'s own theme colours', () => {
    const css = readFileSync(new URL('gospel-getter.css', site), 'utf8');
    const app = readFileSync(new URL('ui/style.css', root), 'utf8');
    const block = (text, selector) => {
        const start = text.indexOf(selector);
        assert.ok(start >= 0, `no rule for ${selector}`);
        return text.slice(start, text.indexOf('}', start));
    };
    const value = (rule, property) => rule.match(new RegExp(`\\s${property}:\\s*([^;]+);`))?.[1]
        .replace(/\s+/g, ' ').replace(/\(\s/g, '(').replace(/\s\)/g, ')').trim();
    for (const theme of ['chi-rho', 'vellum', 'classic-light', 'classic-dark', 'vaporwave', 'matrix', 'beast-slayer', 'hot-pink']) {
        const ours = theme === 'chi-rho' ? block(css, '\n.reader {') : block(css, `.demo:has(#theme-${theme}:checked) .reader {`);
        const theirs = block(app, `[data-theme-preview="${theme}"]`);
        for (const property of ['--bg', '--text', '--accent', '--accent-2', '--bar-bg']) {
            assert.equal(value(ours, property), value(theirs, property), `${theme} ${property}`);
        }
    }
});

test('the theme demo quotes Psalm 23 word for word from the bundled WEB', () => {
    const { document } = pages.find((p) => p.name === 'index.html');
    const web = JSON.parse(readFileSync(new URL('src-tauri/data/web.json', root), 'utf8'));
    const psalm = web.find((book) => book.name === 'Psalms').chapters[22];
    const verses = [...document.querySelectorAll('#themes .verse')].map((verse) => {
        const number = verse.querySelector('.verse-num').textContent;
        return [Number(number), verse.textContent.slice(number.length).trim()];
    });
    assert.deepEqual(verses, psalm.map((text, i) => [i + 1, text]));
});

// site/brand.css is a copy of tossbaws/chirhocode-site's site/brand.css. Its header comment names
// the commit it came from and pins the sha256 of every line after the comment, so a change made
// only here fails until both copies are updated together.
test('site/brand.css is still the copy of chirhocode-site\'s brand.css that its header pins', () => {
    const text = readFileSync(new URL('brand.css', site), 'utf8');
    assert.ok(text.startsWith('/*') && text.includes('*/'), 'site/brand.css has no header comment');
    const end = text.indexOf('\n', text.indexOf('*/')) + 1;
    const header = text.slice(0, end);
    const commit = header.match(/Source: tossbaws\/chirhocode-site, site\/brand\.css, commit ([0-9a-f]{40})\n/)?.[1];
    const pinned = header.match(/sha256 of the lines after this comment: ([0-9a-f]{64})\n/)?.[1];
    assert.ok(commit, 'site/brand.css\'s header doesn\'t name the chirhocode-site commit it was copied from');
    assert.ok(pinned, 'site/brand.css\'s header doesn\'t pin the sha256 of its body');
    const actual = createHash('sha256').update(text.slice(end)).digest('hex');
    assert.equal(
        actual,
        pinned,
        `site/brand.css differs from the copy of tossbaws/chirhocode-site's site/brand.css at ${commit}. `
            + 'brand.css is shared: make the change in both copies, then copy it here and update the '
            + 'commit and the pin as site/README.md says ("Updating brand.css").',
    );
});

test('the Support section links to four Payment Links, the customer portal and Ko-fi, and says tips are final', () => {
    const { document } = pages.find((p) => p.name === 'index.html');
    const support = document.getElementById('support');
    assert.ok(support, 'site/index.html has no #support section');
    assert.equal(support.getAttribute('aria-labelledby'), 'support-title');
    assert.equal(document.getElementById('support-title').textContent, 'Support Gospel Getter');
    const hrefs = [...support.querySelectorAll('a[href]')].map((a) => a.getAttribute('href'));
    // One one-time tip and three monthly tiers, each its own Payment Link.
    const paymentLinks = hrefs.filter((href) => href.startsWith('https://buy.stripe.com/'));
    assert.equal(paymentLinks.length, 4, `#support has ${paymentLinks.length} Payment Links, not 4`);
    assert.equal(new Set(paymentLinks).size, 4, '#support repeats a Payment Link');
    assert.ok(
        hrefs.some((href) => href.startsWith('https://billing.stripe.com/p/login/')),
        '#support has no link to the Stripe customer portal',
    );
    assert.ok(hrefs.includes('https://ko-fi.com/crcllc'), '#support has no link to https://ko-fi.com/crcllc');
    // Tips are final: the note says so, for Ko-fi too, and promises no refund.
    const note = support.querySelector('.support-head p.small');
    assert.ok(note, '#support has no note under its intro');
    assert.match(note.textContent, /\bare final\b/, '#support\'s note doesn\'t say tips are final');
    assert.match(note.textContent, /\bKo-fi\b/, '#support\'s note doesn\'t name Ko-fi');
    assert.doesNotMatch(note.textContent, /refund/i, '#support\'s note still promises a refund');
    assert.equal(note.querySelector('a[href^="mailto:"]'), null, '#support\'s note still has a mailto link');
    assert.ok(
        [...support.querySelectorAll('a[href^="https://billing.stripe.com/p/login/"]')]
            .some((a) => a.textContent.trim() === 'Manage or cancel a monthly tip'),
        '#support has no "Manage or cancel a monthly tip" link',
    );
    // The address for questions is still on the page, in the feedback section.
    assert.ok(
        document.querySelector('a[href="mailto:help@chirhocode.com"]'),
        'site/index.html has no link to mailto:help@chirhocode.com',
    );
});

test('no site page links to a Stripe sandbox (test-mode) link', () => {
    for (const page of pages) {
        for (const sandbox of ['buy.stripe.com/test_', 'billing.stripe.com/p/login/test_']) {
            assert.ok(!page.html.includes(sandbox), `${page.name} still has a ${sandbox} link; use the live one`);
        }
    }
});

test('the site runs no scripts and loads nothing from Stripe or Ko-fi', () => {
    const thirdParty = (url) => {
        try {
            const { hostname } = new URL(url);
            return ['stripe.com', 'ko-fi.com'].some((host) => hostname === host || hostname.endsWith(`.${host}`));
        } catch {
            return false; // a relative URL
        }
    };
    for (const page of pages) {
        assert.equal(page.document.querySelectorAll('script').length, 0, `${page.name} has a <script>`);
        const loaded = [...page.document.querySelectorAll('[src], [srcset], link[href]')].flatMap((el) => [
            el.getAttribute('src'),
            el.tagName === 'LINK' ? el.getAttribute('href') : null,
            ...(el.getAttribute('srcset') || '').split(',').map((s) => s.trim().split(/\s+/)[0]),
        ]).filter(Boolean);
        assert.deepEqual(loaded.filter(thirdParty), [], `${page.name} loads something from Stripe or Ko-fi`);
    }
});

test('no site page says "donate" or "donation"', () => {
    for (const page of pages) {
        const found = page.html.match(/donat(e|ion)/gi);
        assert.equal(found, null, `${page.name} says ${found?.join(', ')}; the wording is "Support" or "Tip"`);
    }
});

test('the footer links to Support; the main nav and the hero don\'t', () => {
    const { document } = pages.find((p) => p.name === 'index.html');
    const link = document.querySelector('.site-footer .footer-links a[href="#support"]');
    assert.ok(link, 'the footer has no link to #support');
    assert.equal(link.textContent, 'Support');
    assert.equal(document.querySelectorAll('.site-nav a[href="#support"], .hero a[href="#support"]').length, 0);
});
