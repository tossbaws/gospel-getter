#!/usr/bin/env python3
"""Record the landing page's walkthrough clip from the real app UI.

The same real page, real command code and real bundled text as
capture_screenshots.py (whose machinery this uses): the app is loaded in
WebKitGTK offscreen and one scene runs in real time while frames are
captured as it goes. The scene does what a reader does, through the page's
own controls: select John 3:16, highlight it, add a note, then compare the
KJV with the WEB. There's no pointer: each control gets the app's own
keyboard focus ring just before it's used, so the eye sees where the next
step happens. Nothing is drawn over the app. Each step's caption goes in a
strip above the app's window, not on it: the browser draws the video's
controls along the bottom, where they'd cover a strip under it.

Usage, from the repository root, after the two builds capture_screenshots.py
names (trunk build --release; cargo build ... --example frontend_bridge):
    PYTHONDONTWRITEBYTECODE=1 python3 tools/site/capture_walkthrough.py [--scale N] [--keep FRAMES_DIR]

Writes site/assets/walkthrough.mp4 (H.264, no sound) and
site/assets/walkthrough-poster.webp (its last frame, which the page shows until
the reader presses play). Needs what capture_screenshots.py needs, plus ffmpeg
with libx264, ImageMagick 7 and Pillow.
"""

import argparse
import json
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

# Sets GDK_SCALE, GDK_BACKEND and WebKit's software rendering before Gtk
# loads, and brings the page, bridge and helpers.
import capture_screenshots as cs  # noqa: E402
from capture_screenshots import Gdk, GLib, WebKit2  # noqa: E402
from PIL import Image, ImageDraw, ImageFont  # noqa: E402

ROOT = cs.ROOT
ASSETS = ROOT / "site/assets"
FONT = ROOT / "site/assets/fonts/instrument-sans-wght.woff2"

# The app's window. Narrower than the screenshots' 1280x800, so the picker
# is a popover (closed) and the reading column is larger in the clip.
SIZE = (1024, 680)
# Frames are captured as fast as WebKit gives them, at most this often; the
# clip is then timed from when each frame was taken, so pacing is real time.
FRAME_MS = 50
FPS = 20

# brand.css: --black, --ink, --ink-soft, --gold.
STRIP_BG = (11, 12, 10)
INK = (239, 238, 234)
INK_SOFT = (201, 198, 186)
GOLD = (241, 203, 117)

NOTE = "God’s love is the reason for the gift."

# `__gg.mark(text)` starts a caption; `__gg.focusOn(el)` gives `el` the
# app's focus ring. Steps hold long enough to read each caption.
STEPS = """
    const card = () => document.querySelector('#selection-card .verse-actions');
    const focusOn = (el) => { el.focus(); };
    if (document.activeElement) document.activeElement.blur();
    window.scrollTo(0, 0);
""" + cs.SCROLL_TO % ("__gg.verse(14)", 24) + """
    __gg.mark('');
    await __gg.sleep(1600);

    __gg.mark('Select a verse');
    await __gg.sleep(1100);
    __gg.click(__gg.verse(16));
    await __gg.until(card, 'the card');
    await __gg.sleep(2200);

    __gg.mark('Highlight it');
    const yellow = document.querySelector('#selection-card .highlight-swatch[data-color="yellow"]');
    focusOn(yellow);
    await __gg.sleep(1100);
    __gg.click(yellow);
    await __gg.until(() => __gg.verse(16).dataset.highlight === 'yellow', 'the highlight');
    await __gg.sleep(2000);

    __gg.mark('Add a note');
    const add = document.querySelector('#selection-card .verse-note-btn');
    focusOn(add);
    await __gg.sleep(1100);
    __gg.click(add);
    const input = () => document.getElementById('note-input');
    await __gg.until(() => !document.getElementById('note-overlay').hidden && input(), 'the note editor');
    await __gg.sleep(700);
    input().focus();
    const note = %(note)s;
    for (let i = 1; i <= note.length; i++) {
        input().value = note.slice(0, i);
        input().dispatchEvent(new Event('input', { bubbles: true }));
        await __gg.sleep(55);
    }
    await __gg.sleep(900);
    const save = document.getElementById('note-save');
    await __gg.until(() => !save.disabled, 'Save enabled');
    focusOn(save);
    await __gg.sleep(900);
    __gg.click(save);
    await __gg.until(() => document.getElementById('note-overlay').hidden, 'the editor closed');
    await __gg.until(() => document.querySelector('#selection-card .verse-notes'), 'the note on the card');
    await __gg.sleep(2600);

    __gg.mark('Compare translations');
    __gg.key('Escape');
    await __gg.until(() => !document.querySelector('.verse-selected'), 'no selection');
    const toggle = document.getElementById('translation-toggle');
    focusOn(toggle);
    await __gg.sleep(1100);
    __gg.click(toggle);
    await __gg.until(() => !document.getElementById('translation-popover').hidden, 'the translations');
    await __gg.sleep(900);
    const compare = document.getElementById('compare-btn');
    focusOn(compare);
    await __gg.sleep(1000);
    __gg.click(compare);
    await __gg.until(() => document.querySelector('.compare-grid'), 'the compare grid');
    await __gg.sleep(900);
    __gg.key('Escape');
    await __gg.until(() => document.getElementById('translation-popover').hidden, 'the popover closed');
    // Esc puts focus back on the translation button; the last frames (and
    // the poster) show the comparison with no ring.
    document.activeElement.blur();
""" + cs.SCROLL_TO % ("__gg.verse(14)", 24) + """
    await __gg.sleep(3800);
    __gg.mark(null);
"""

MARK_JS = """
window.__gg.mark = function (text) {
    window.webkit.messageHandlers.mark.postMessage(JSON.stringify(text));
};
"""


class Recorder(cs.Capturer):
    """Runs one scene in real time and keeps every frame with its time."""

    def record(self, frames_dir, *, size, prefs, position, steps):
        book, chapter, translation = position
        self.bridge.call("__reset", {"bookId": cs.book_id(book), "chapter": chapter,
                                     "translationCode": translation})
        self.ucm.remove_all_scripts()
        self.ucm.add_script(WebKit2.UserScript.new(
            cs.INIT_JS % {"prefs": json.dumps(prefs)} + MARK_JS,
            WebKit2.UserContentInjectedFrames.TOP_FRAME,
            WebKit2.UserScriptInjectionTime.START, None, None))
        self.ucm.register_script_message_handler("mark")
        marks = []  # (seconds, caption or None for the end)
        frames = []  # (seconds, path)
        state = {"start": None, "busy": False, "running": False}

        def on_mark(_ucm, result):
            value = result.get_js_value() if hasattr(result, "get_js_value") else result
            text = json.loads(value.to_string())
            if state["start"] is None:
                state["start"] = time.monotonic()
                state["running"] = True
                GLib.timeout_add(FRAME_MS, tick)
            marks.append((time.monotonic() - state["start"], text))

        mark_handler = self.ucm.connect("script-message-received::mark", on_mark)

        def tick():
            if not state["running"]:
                return False
            if not state["busy"]:
                state["busy"] = True
                taken = time.monotonic() - state["start"]
                self.view.get_snapshot(WebKit2.SnapshotRegion.VISIBLE, WebKit2.SnapshotOptions.NONE,
                                       None, lambda v, r: shot(v, r, taken))
            return True

        def shot(view, res, taken):
            surface = view.get_snapshot_finish(res)
            path = Path(frames_dir) / f"frame-{len(frames):05d}.png"
            surface.write_to_png(str(path))
            frames.append((taken, path))
            state["busy"] = False

        size = (size[0] * self.scale, size[1] * self.scale)
        self.window.resize(*size)
        self.view.set_size_request(*size)

        def loaded(view, event):
            if event != WebKit2.LoadEvent.FINISHED:
                return
            view.disconnect(handler)
            focus_in(view)
            body = "await __gg.booted();\n" + steps
            view.call_async_javascript_function(body, -1, None, None, None, None, ran)

        def ran(view, res):
            try:
                view.call_async_javascript_function_finish(res)
            except GLib.Error as e:
                state["running"] = False
                self.done(RuntimeError(f"walkthrough: {e.message}"))
                return
            state["running"] = False
            # Let a snapshot in flight land before stopping.
            GLib.timeout_add(300, lambda: (self.done(), False)[1])

        handler = self.view.connect("load-changed", loaded)
        self.view.load_uri(self.base_url)
        try:
            self.wait()
        finally:
            self.ucm.disconnect(mark_handler)
            self.ucm.unregister_script_message_handler("mark")

        return frames, marks


def focus_in(view):
    """Give the view keyboard focus, as a window in front would have. An
    offscreen window never gets it, and without it the page isn't focused
    (document.hasFocus() is false), so no control shows its :focus-visible
    ring however it's focused."""
    view.grab_focus()
    event = Gdk.Event.new(Gdk.EventType.FOCUS_CHANGE)
    event.focus_change.window = view.get_window()
    event.focus_change.send_event = True
    event.focus_change.in_ = 1
    view.event(event)


def caption_at(marks, t):
    text = ""
    for when, caption in marks:
        if when <= t and caption is not None:
            text = caption
    return text


def compose(frames, marks, out_dir, scale):
    """Each frame with its step's caption in a strip above it, and an ffmpeg
    concat list timing each frame by when it was taken."""
    steps = [c for _, c in marks if c]
    strip_h = round(64 * scale)
    font = ImageFont.truetype(str(FONT), round(24 * scale))
    font.set_variation_by_axes([560])
    small = ImageFont.truetype(str(FONT), round(17 * scale))
    small.set_variation_by_axes([500])
    end = next(t for t, c in marks if c is None)
    lines = []
    cache = {}
    for i, (taken, path) in enumerate(frames):
        caption = caption_at(marks, taken)
        frame = Image.open(path).convert("RGB")
        w, h = frame.size
        out = Image.new("RGB", (w, h + strip_h), STRIP_BG)
        out.paste(frame, (0, strip_h))
        if caption not in cache:
            strip = Image.new("RGB", (w, strip_h), STRIP_BG)
            if caption:
                draw = ImageDraw.Draw(strip)
                n = steps.index(caption) + 1
                count = f"{n} of {len(steps)}"
                cw = draw.textlength(count, font=small)
                tw = draw.textlength(caption, font=font)
                gap = round(18 * scale)
                x = (w - (cw + gap + tw)) / 2
                draw.text((x, strip_h / 2), count, font=small, fill=GOLD, anchor="lm")
                draw.text((x + cw + gap, strip_h / 2), caption, font=font, fill=INK, anchor="lm")
            cache[caption] = strip
        out.paste(cache[caption], (0, 0))
        name = out_dir / f"c-{i:05d}.png"
        out.save(name)
        nxt = frames[i + 1][0] if i + 1 < len(frames) else end
        lines.append(f"file '{name}'\nduration {max(nxt - taken, 0.001):.3f}\n")
    # concat needs the last file again for its duration to count.
    lines.append(f"file '{out_dir / f'c-{len(frames) - 1:05d}.png'}'\n")
    listing = out_dir / "frames.txt"
    listing.write_text("".join(lines), encoding="utf-8")
    return listing, out_dir / f"c-{len(frames) - 1:05d}.png"


def encode(listing, poster_src, width):
    # H.264, because it's the one format every current browser plays: Safari
    # plays AV1 only on Macs and iPhones with a hardware decoder. A video, not
    # an animated image, because only a video can be paused. The colours are
    # converted and tagged as BT.709, or the clip starts in slightly different
    # colours from its poster. Level 4.1 (so four reference frames) is what
    # older phones' decoders take. faststart lets it play while it downloads.
    video = ASSETS / "walkthrough.mp4"
    subprocess.run(
        ["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", "-f", "concat", "-safe", "0",
         "-i", str(listing), "-vf", f"fps={FPS},scale={width}:-2:flags=lanczos:out_color_matrix=bt709:out_range=tv,format=yuv420p",
         "-c:v", "libx264", "-crf", "22", "-preset", "veryslow", "-refs", "4", "-level:v", "4.1", "-g", str(FPS * 5),
         "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709",
         "-an", "-map_metadata", "-1", "-movflags", "+faststart", str(video)],
        check=True)
    poster = ASSETS / "walkthrough-poster.webp"
    # The clip's height, as ffmpeg's scale=W:-2 rounds it (down to even).
    w, h = Image.open(poster_src).size
    height = int(h * width / w) // 2 * 2
    subprocess.run(["magick", str(poster_src), "-resize", f"{width}x{height}!", "-strip", "-quality", "82",
                    "-define", "webp:method=6", str(poster)], check=True)
    return video, poster


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--scale", type=float, default=2,
                        help="device pixels per CSS pixel while recording (default 2)")
    parser.add_argument("--width", type=int, default=1600, help="the clip's width in pixels")
    parser.add_argument("--size", default=f"{SIZE[0]}x{SIZE[1]}",
                        help="the app window in CSS pixels, WxH (default %(default)s)")
    parser.add_argument("--keep", type=Path, help="keep the frames in this folder")
    args = parser.parse_args()
    if not cs.BRIDGE.exists() or not (ROOT / "dist/index.html").exists():
        sys.exit("build first: trunk build --release, then cargo build --manifest-path "
                 "src-tauri/Cargo.toml --example frontend_bridge")
    work = Path(tempfile.mkdtemp(prefix="gg-walkthrough-"))
    frames_dir = work / "raw"
    frames_dir.mkdir()
    server = cs.serve(str(ROOT / "dist"))
    try:
        with tempfile.TemporaryDirectory() as db_dir:
            bridge = cs.Bridge(Path(db_dir) / "walkthrough.db")
            try:
                rec = Recorder(work, f"http://127.0.0.1:{server.server_port}/index.html", bridge,
                               scale=args.scale)
                prefs = {**cs.SEEN, "gospel-getter-theme": "chi-rho",
                         "gospel-getter-compare-with": "web"}
                frames, marks = rec.record(frames_dir, size=tuple(int(n) for n in args.size.split("x")), prefs=prefs,
                                           position=("John", 3, "kjv"), steps=STEPS % {
                                               "note": json.dumps(NOTE)})
            finally:
                bridge.proc.kill()
        span = next(t for t, c in marks if c is None)
        print(f"{len(frames)} frames over {span:.1f}s ({len(frames) / span:.1f} fps captured)")
        listing, last = compose(frames, marks, work, args.scale)
        video, poster = encode(listing, last, args.width)
        for p in (video, poster):
            print(f"{p.relative_to(ROOT)}  {p.stat().st_size / 1e6:.2f} MB")
        if args.keep:
            shutil.copytree(work, args.keep, dirs_exist_ok=True)
    finally:
        server.shutdown()
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()
