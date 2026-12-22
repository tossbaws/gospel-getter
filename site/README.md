# Gospel Getter website

The product page for Gospel Getter (`index.html`) and its full feature guide
(`guide.html`): plain HTML and CSS, with no JavaScript, framework, build step,
analytics or cookies. The fonts are self-hosted in `assets/fonts/`.
`.github/workflows/pages.yml` publishes this folder to GitHub Pages, but
only once the version it shows is a published release (see "Downloads and
releases").

The page is served at `https://chirhocode.com/gospel-getter/`, a folder of
the company site's domain (see "Where the site is served"), so **every
internal URL is relative** (`brand.css`, `assets/…`, `#download`). A link
starting with `/` would point at the company site instead. Never start one
with `/`.

## Preview locally

```bash
python3 -m http.server --directory site 8000
# then open http://localhost:8000/
```

Opening `site/index.html` straight from disk works too.

## Downloads and releases

The download links never change. They use GitHub's
`https://github.com/tossbaws/gospel-getter/releases/latest/download/<name>`
links, which always serve the newest release's file of that name, and
"What's new" / "Release notes" link to `releases/latest`. That works
because, from v2.4.0 on, every release's assets have the same names:

| File | What it is |
|---|---|
| `Gospel-Getter_x64-setup.exe` | Windows installer (NSIS, recommended) |
| `Gospel-Getter_x64_en-US.msi` | Windows MSI package |
| `Gospel-Getter_amd64.AppImage` | Linux AppImage |
| `Gospel-Getter_amd64.deb` | Debian/Ubuntu package |
| `gospel-getter-cli-x86_64-unknown-linux-gnu` | The CLI on its own, for Linux, from v2.24.0 (the site doesn't link it) |
| `gospel-getter-cli-x86_64-pc-windows-msvc.exe` | The CLI on its own, for Windows, from v2.24.0 (the site doesn't link it) |
| `SHA256SUMS` | Checksums of the four installers and the two CLI binaries above, by these names |

The Distribution Artifacts workflow builds versioned file names; they're
renamed to these when the release is published, without changing the
bytes. Releases before v2.4.0 keep their versioned names. The two CLI
binaries are published under the names they're built with.

**On each release, only the displayed version changes:** replace
`Version X.Y.Z` in `index.html` with the new version, and run `npm test` in
`tests/frontend/`. `tests/frontend/site.test.mjs` enforces it: it reads the
version from `src-tauri/tauri.conf.json` and fails until every version the
page shows matches. It also fails if any of the five stable links is
missing, or if any download or release link names a version. CI runs it on
every pull request.

The site deploys itself when the release is published, so the page
never shows a version before its downloads exist:

- The release-prep merge bumps the version; its push deploys nothing (the
  Website run says it's waiting for the release).
- Publishing the release starts the Website workflow on `main`, which
  waits until `releases/latest/download/` serves the new version, then
  deploys.
- A site-only fix pushed to `main` while its version is released deploys
  at once.

`tools/release/site_version_gate.py` makes the call (its tests run in CI);
**Run workflow** on the Website workflow, on `main`, deploys under the
same rule.

## Where the assets come from

- The icons (favicon, header) are the Chi Rho Code LLC mark; see
  "Brand" below.
- The screenshots are the real app (`ui/index.html`) showing the real
  bundled KJV, BSB and WEB text, in WebKitGTK, the engine the Linux app uses.
  The feature screenshots (hero, search, copy, bookmark and note, compare,
  split view, and `og-image.jpg`) are in Chi Rho, the app's default theme,
  in a 1280×800 window, where the book and chapter picker is a sidebar; the
  theme tiles on the guide page show every theme but System, which is Chi
  Rho or Vellum as the computer is set. The README's screenshots (`screenshots/`) come from
  the same script with `--readme`, at their final sizes.
  `tools/site/capture_screenshots.py` loads the page offscreen and answers
  its Tauri calls with the app's real command code, through the frontend
  tests' bridge (`src-tauri/examples/frontend_bridge.rs`) and a throwaway
  database. It then uses the page's own controls, as the frontend tests do.
  Nothing is drawn over or added. `tools/site/build_images.sh` resizes and
  crops the captures into WebP, plus `og-image.jpg` for link previews. The
  scripts live outside `site/` so GitHub Pages doesn't publish them.

  ```bash
  trunk build --release                                                       # the page, into dist/
  cargo build --manifest-path src-tauri/Cargo.toml --example frontend_bridge
  PYTHONDONTWRITEBYTECODE=1 python3 tools/site/capture_screenshots.py --all   # every image, in place
  ```

  `--all` captures the site's scenes into a temporary folder, runs
  `build_images.sh` on them and captures the README's into `screenshots/`.
  To capture some scenes, or look at the raw captures first:

  ```bash
  PYTHONDONTWRITEBYTECODE=1 python3 tools/site/capture_screenshots.py /tmp/gg-raw            # the site's, raw
  PYTHONDONTWRITEBYTECODE=1 python3 tools/site/capture_screenshots.py /tmp/gg-raw reading search compare select split-view
  tools/site/build_images.sh /tmp/gg-raw
  PYTHONDONTWRITEBYTECODE=1 python3 tools/site/capture_screenshots.py --readme screenshots   # the README's, in place
  ```

  `--theme NAME` sets the feature screenshots' theme (default `chi-rho`);
  naming scenes captures only those, and `build_images.sh` leaves any
  theme tile it has no capture for as it is. Every capture marks the
  first-run welcome as seen and sets no highlights, and fails if either
  would be on screen.

  You'll need PyGObject with WebKit2 4.1, a display (no window is shown)
  and ImageMagick 7 with WebP support. Check the alt text in `index.html`
  still describes each image after recapturing.
- The walkthrough clip (`walkthrough.mp4`, about 25 seconds, no sound) is
  the real app recorded the same way, in real time, by
  `tools/site/capture_walkthrough.py`. In a 1024×680 window in Chi Rho, it
  selects John 3:16 in the KJV, highlights it yellow, types and saves a
  note, then compares the KJV with the WEB, all through the page's own
  controls. There's no pointer: each control gets the app's own focus ring
  just before it's used. Each step's caption is in a strip above the app's
  window, not on it, clear of the browser's video controls.
  `walkthrough-poster.webp` is the clip's last frame, shown until the
  reader presses play. The clip never starts by itself or loops: moving
  pictures beside text have to be stoppable (WCAG 2.2.2), and
  `site.test.mjs` fails if a video on the site autoplays or has no
  controls.

  ```bash
  PYTHONDONTWRITEBYTECODE=1 python3 tools/site/capture_walkthrough.py   # both files, in place
  ```

  It needs the two builds above, plus ffmpeg with libx264 and Pillow.
  Keep the clip to about 2–3 MB: every version stays in this public
  repository's history, so re-record it only for a visible change. Check
  its description in `index.html` still matches after re-recording.

## Brand: Chi Rho Code LLC

The Chi Rho Code LLC mark is the site's icon: the favicon (and Apple touch
icon) and the header beside "Gospel Getter". It also appears, large, in
"About the maker". The byline under "Gospel Getter" and the footer are text
only. The site's look follows the mark, a round stained-glass window with
circuit-trace lead lines. Every one of these is the same detailed
stained-glass drawing, and the Gospel Getter app's icon is too: the site's
icons and the app's are written together by `packaging/generate_icons.py`,
from the same frames (see its header, which also says why the frames below
48 px are lightly sharpened).

The Chi-Rho, Alpha (Α) and Omega (Ω) are public-domain symbols. The Alpha
and Omega ornaments beside the About heading are text, hidden from
assistive technology.

**Assets in `assets/brand/`**, all derived locally from
`Brand_Attempts/2026-10-05_brand_chi-rho_C2_circuit-reliquary_polish.png`
(2048×2048, the final mark), which is committed as `packaging/icon-source.png`:

| File | Size | Derivation and use |
|---|---|---|
| `chirho-code-mark-240.webp`, `chirho-code-mark-480.webp` | 240 and 480 px (1x/2x), 22 KB and 60 KB | ImageMagick 7: cropped to the window (1940×1940 at +54+64), the black corners made transparent with a circular mask (radius 967, blurred 2px), resized and saved as WebP with alpha (quality 86). Used large in About. |
| `chirho-code-mark-16.png`, `chirho-code-mark-32.png` | 16 and 32 px | `packaging/generate_icons.py`, the app's 16 and 32 px frames. The 16 and 32 favicons. |
| `chirho-code-mark-48.png`, `chirho-code-mark-64.png` | 48 and 64 px | `packaging/generate_icons.py`, the app's 48 and 64 px frames. The 48 and 64 favicons, and the header icon (48, 40 px shown). |
| `chirho-code-mark-180.png` | 180 px | `packaging/generate_icons.py`. The Apple touch icon, and the header icon's 2x. |
| `favicon.ico` | 16, 32, 48, 64 | `packaging/generate_icons.py`, the same frames as the PNGs. |

Don't edit the generated files by hand: rerun `packaging/generate_icons.py`,
which records them in `packaging/icons.sha256`, and
`tests/frontend/icons.test.mjs` fails if they drift from that record.

## Look and stylesheets (design of 2026-10-31)

The page is built like the mark's stained-glass window: panes of flat colour
fitted edge to edge, with 8px gaps of "lead" (`#26241b`) between them, as on
the Chi Rho Code company site. Gospel Getter sits on the window's emerald
side.

- `brand.css` is a copy of `site/brand.css` in `tossbaws/chirhocode-site`:
  fonts, colours, the header bar, panes, buttons and the footer frame.
  Change both copies together (see "Updating brand.css").
- `gospel-getter.css` is this site's own layout, the theme demo and the
  guide page.

**Make it yours** is the page's one interactive piece: Psalm 23 (WEB, verses
1–6) in Literata, re-set in the app's themes, text sizes and layouts by radio
buttons and `:has()`, with no script. Its theme colours are copied from
`ui/style.css`, and its verses from `src-tauri/data/web.json`;
`tests/frontend/site.test.mjs` fails if either drifts. When a theme changes
or one is added, update `gospel-getter.css` and the radio buttons.

**Keep what matters** shows the selection card cropped from
`select-1600.webp` (640×820 at +660+66). Pointing at a note lights its part
of the card with a `clip-path` whose percentages are of the whole capture.
Re-measure them if that screenshot is recaptured.

**Fonts** (all SIL Open Font License 1.1, licence texts beside them):

| File | Face | Used for |
|---|---|---|
| `source-serif-4-opsz.woff2` | Source Serif 4, variable | Headings and large statements |
| `instrument-sans-wght.woff2` | Instrument Sans, variable | Body text, buttons, navigation |
| `literata-regular.woff2` | Literata 400 | The Psalm 23 sample, as in the app (copied from `ui/fonts/`) |

**Palette** (`brand.css`, `:root`), sampled from the mark:

| Token | Hex | Used for |
|---|---|---|
| `--lead` | `#26241b` | Page background, showing between the panes |
| `--black`, `--night` | `#0b0c0a`, `#121410` | Most panes |
| `--emerald-deep`, `--emerald` | `#0c5734`, `#0e704f` | Gospel Getter's panes |
| `--teal-deep` | `#0b5c5f` | "Made for your computer", Linux download |
| `--gold`, `--gold-glow` | `#f1cb75`, `#fcec9c` | The primary button, chosen controls, the open question, list markers, focus |
| `--ink`, `--ink-soft` | `#efeeea`, `#c9c6ba` | Text and secondary text |
| `--ink-dark`, `--ink-dark-soft` | `#0b0c0a`, `#1d2a24` | Text on gold |

Every text colour meets WCAG AA (4.5:1) on every background it's used on;
the lowest pair is `--ink` on `--emerald`, 5.24:1. Recheck this when
changing a colour.

### Updating brand.css

Everything after `brand.css`'s header comment is the same, byte for byte, as
`site/brand.css` in `tossbaws/chirhocode-site`. The header names the commit it
was copied from, and pins the sha256 of every line after the comment.
`tests/frontend/site.test.mjs` fails if the file no longer matches that pin,
so an edit made only here can't merge.

To change it, make the change in chirhocode-site first and push it. Then,
from this repository's root, with chirhocode-site checked out at
`../chirhocode-site`:

```bash
CHIRHO=../chirhocode-site
C=$(git -C "$CHIRHO" rev-parse HEAD)   # or the branch or commit to copy
# This copy's header, then chirhocode-site's file after its own header.
{
  awk '{ print } /\*\// { exit }' site/brand.css
  git -C "$CHIRHO" show "$C:site/brand.css" | awk 'body; /\*\// { body = 1 }'
} > site/brand.css.new && mv site/brand.css.new site/brand.css
# The new pin, written into the header with the commit.
H=$(awk 'body; /\*\// { body = 1 }' site/brand.css | sha256sum | cut -d ' ' -f 1)
sed -i \
  -e "s/^\(   Source: .*, commit \)[0-9a-f]\{40\}\$/\1$C/" \
  -e "s/^\(   sha256 of the lines after this comment: \)[0-9a-f]\{64\}\$/\1$H/" \
  site/brand.css
git diff site/brand.css                # only the change you meant, and the two header lines
(cd tests/frontend && node --test site.test.mjs)
```

## Where the site is served

Since 2026-12-12 this repository's Pages site has **no custom domain**. The
company site's repository is the account's user site (`tossbaws.github.io`,
custom domain `chirhocode.com`), and GitHub serves every project site
without a custom domain of its own under that domain at `/<repo name>/`. So
this folder appears at `https://chirhocode.com/gospel-getter/`, published by
this repository's own `pages.yml`, as before.

- Don't set a custom domain on this repository or add a `CNAME` file: that
  takes the site off `chirhocode.com/gospel-getter/`.
- The old address, `gospelgetter.chirhocode.com`, is held by
  `tossbaws/gospelgetter-redirect`, whose redirect pages send `guide.html`
  to `/gospel-getter/guide.html` and everything else to `/gospel-getter/`.
  Installed copies up to 2.40.0 open the old guide address.
- `og:url` and `og:image` in `index.html` are the only absolute URLs to this
  site, because Open Graph needs full URLs. They start with
  `https://chirhocode.com/gospel-getter/`.
