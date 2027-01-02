# Gospel Getter

[![CI](https://github.com/tossbaws/gospel-getter/actions/workflows/ci.yml/badge.svg)](https://github.com/tossbaws/gospel-getter/actions/workflows/ci.yml)
[![Distribution Artifacts](https://github.com/tossbaws/gospel-getter/actions/workflows/dist.yml/badge.svg)](https://github.com/tossbaws/gospel-getter/actions/workflows/dist.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-c9a227.svg)](LICENSE)

An offline Bible reader for Linux and Windows. Read the KJV, BSB or WEB a
chapter at a time with the chapters before and after shown alongside,
search the whole Bible, compare any two translations verse by verse, and
copy, bookmark or write notes on passages. No account and no network
needed.

**Download:** [Windows installer](https://github.com/tossbaws/gospel-getter/releases/latest/download/Gospel-Getter_x64-setup.exe) · [Linux AppImage](https://github.com/tossbaws/gospel-getter/releases/latest/download/Gospel-Getter_amd64.AppImage) · [.deb](https://github.com/tossbaws/gospel-getter/releases/latest/download/Gospel-Getter_amd64.deb) · [All installers and release notes](https://github.com/tossbaws/gospel-getter/releases/latest) · [Website and guide](https://chirhocode.com/gospel-getter/)

**Works with AI agents (optional):** an MCP server lets an agent find
scripture and your own notes, and its tools return the exact text and
where it is, never a rewording. See [Use with AI agents](#use-with-ai-agents).

![The reading view in the Chi Rho theme (parchment text on near-black, gold headings): John 3 in the KJV in the centre, with John 2 and John 4 faded on either side. In the bar, Back and Forward (dimmed, with nowhere to go yet) with ▾ (Recent places) between them, then the reference button "John 3 · KJV" between the chapter arrows ‹ and ›, and the translation button "KJV" beside Aa; and the sidebar on the left lists the books, with John's chapters open and 3 marked. Supplied words such as "of" are in italics, and small letters after verses 3 and 7 mark their footnotes](screenshots/reading-neighboring-chapters.png)

## Features

- **Three complete translations, fully offline.** The King James Version
  (KJV), the Berean Standard Bible (BSB) and the World English Bible (WEB)
  are built into the app, so reading needs no downloads, API keys or
  network access. The translation button in the bar shows the one you're
  reading (**KJV**); it, or `T`, lists them a line each, with each one's
  date and licence. The KJV is the default, and the arrow keys move
  through the list. **About Gospel Getter** credits where each text
  comes from (see [Translations](#translations)).

  ![John 3 in the Berean Standard Bible in the Chi Rho theme, with John 2 and John 4 faded on either side. The bar's reference button, between the chapter arrows ‹ and ›, says "John 3 · BSB" and its translation button "BSB", and small letters after verses 3 and 7 mark the BSB's footnotes](screenshots/bsb.png)

  ![The translation button's popover open in the Chi Rho theme, hanging from the "KJV" button at the right of the top bar, beside Aa, over John 3 in the KJV; at the left of the bar are Back, ▾ and Forward, and the reference between ‹ and ›. Under a Translation heading, three rows: KJV · King James Version · 1611/1769 · public domain, chosen; BSB · Berean Standard Bible · 2023 · public domain; and WEB · World English Bible · public domain. Below them, Compare (C) with BSB or WEB, with WEB chosen as the one to compare with](screenshots/translation-button.png)
- **Read in context.** The chapter you're reading sits in the middle with
  the previous and next chapters faded on either side, scrolling with it.
  ← and → (or ‹ and › either side of the reference in the bar) turn
  chapters across the whole Bible, and each chapter ends with buttons for
  the previous and next chapter.
- **Go to any chapter.** The reference button at the left of the bar
  (`John 3 · KJV`) always says where you are. It, or `G`, opens the book
  and chapter picker: **Random chapter**, then the Old and New Testament
  books, each opening onto its chapters. On wide windows the picker is a
  sidebar you can hide, and on narrow ones a popover. A chapter you choose
  there opens at its top.
- **Search, go to a reference, or run a command.** One box (`/` or Ctrl+K)
  jumps to references such as `John 3:16`, `jn 3:16-18`, `1 Cor 13` or
  `Psalm 23`, and searches the text for anything else. Results show every
  verse in the current translation containing all your words, starting with
  the book you're reading, with the words highlighted. Put words in quotes,
  like `"love one another"`, to find them together in that order, with or
  without other words. A search checks up to 12 words, and says which if
  you type more; a longer phrase in quotes asks for a shorter one. Type a
  book's name, like `Psalms` or
  `1 John`, to go straight to its first chapter, with the verses that
  mention it listed below. The same box runs commands: as you type, it
  lists **Go to**, **Commands** and the verses, in that order, and each
  command shows its key, if it has one. Start with `>` to list commands
  only.

  ![The search box as a command palette in the Chi Rho theme, with ">theme" typed: under a Commands heading, the nine theme commands from Theme: Chi Rho, marked "In use", to Theme: Hot Pink, open over John 3 in the KJV, with John's chapters open in the sidebar](screenshots/palette.png)
- **Check a quote.** Run **Check a quote…** from that box, paste a
  quote and give its reference and translation. It says whether it matches
  the text exactly, or where it first differs, comparing every letter,
  space and mark.
- **Select verses.** Click a verse, or Shift-click another to select a
  range, and a card opens under them (or above, near the bottom of the
  window) with **Copy**, **Copy as…**, **★ Bookmark**, **+ Add note** and
  the highlight colors, then the verses' footnotes, your notes on them
  and their cross-references. It floats over the text, so the text
  doesn't move. Hold Shift and the card fades and lets clicks through, so
  you can Shift-click a verse it covers.
- **Copy verses with their reference.** Select them, then **Copy** or
  Ctrl+C. You get the verse text (in the KJV, without its margin notes),
  followed by e.g. `— John 3:16–18 (WEB)`. **Copy as…** in the card (or
  Ctrl+Shift+C) offers four formats: text with its reference, with verse
  numbers, a Markdown quote, or plain text. **Copy chapter…**, at the end
  of each chapter, copies the whole chapter in any of them. The status
  line says what was copied.
- **Bookmarks.** Save a verse or range with **★ Bookmark**. Bookmarked
  verses get a ★, and the Bookmarks list in the Library (the bookmark
  button at the top, or Ctrl+B) reopens any of them in whichever
  translation you're reading.
- **Highlights.** Select a verse or range and pick yellow, green, blue or
  pink to highlight it, like a highlighter pen; **Remove highlight** clears
  it. Each theme has its own shades, highlights show in both columns of
  compare mode, and they aren't printed.
- **My highlights list.** The Highlights list in the Library shows every
  highlighted passage in Bible order, with its color, reference and a
  preview in the current translation. Neighboring verses highlighted in
  the same color are one entry (`John 3:16–18`). Filter by color, click a
  passage to open it, or remove its highlight with ×.
- **Notes.** Select a verse or range and choose **+ Add note** (or press
  N) to write about it, in a panel that shows the verses. A passage can
  have several notes, and they show in every translation. A small ✎ marks
  verses with notes, selecting verses shows every note on them, and the
  Notes tab in the Library lists them all in Bible order, with a box to
  search them. Notes take a little Markdown (bold, italics, lists and
  links), and a reference you type, like "Rom 5:8", becomes a link that
  goes there. If the app quits, or you close a note with **Keep for
  later**, what you typed is kept as a draft to restore, on this computer
  only: backups don't include drafts. The Library's Notes tab lists your
  drafts above your notes, to continue or discard. If a draft can't be
  kept, the note stays open and says so. Deleting a note offers **Undo**, and
  **Copy as Markdown** copies one with its verses quoted. **My notes**,
  under **Export data…** in the ☰ menu (or **Export notes…** in the
  command palette), saves them as a Markdown file, or
  with **One file per book (a folder)** a file for each book, as notes
  apps such as Obsidian keep them, with each note's verses quoted in the
  translation you're reading, or as a **Commentary** (your notes by verse
  number, without the Bible text), which **Print…** also prints. Pick
  which books to include, a chapter range when you pick one book, and
  when the notes were written (All time, Last 7 days, Last 30 days, This
  year or Custom dates); a live count shows
  how many notes match. In the KJV, translator-supplied words appear in
  italics, as in printed KJVs, and the margin notes are left out.

  ![John 3:16 to 21 selected in the WEB in the Chi Rho theme, with ✎ marks after verses 16, 17, 18 and 21. The card under verse 21 has Copy, Copy as…, Bookmark and + Add note buttons, four highlight color swatches and the citation "John 3:16–21 (WEB)", then a Notes (3) section listing a note on John 3:16, one on John 3:16–18 and one on John 3:21, each with its date and Edit and Copy as Markdown links. The note on John 3:16 shows its Markdown: "Love's measure:" in bold, "gave" in italics, and the references it names, Rom 5:8 and 1 John 4:9-10, underlined as links. The card floats over the verses after the selection](screenshots/notes.png)
- **Compare any two translations.** Press `C` (or **Compare** under the
  translation button) to see the translation you're reading beside
  another, one row per verse number. **Compare (C) with**, under the same
  button, chooses the other one, and it's remembered; until you choose,
  it's the KJV (or, beside the KJV, the WEB). Where only one translation
  numbers a verse, the other column says so instead of shifting anything.
- **Two passages side by side.** `S` opens the chapter you're reading
  beside itself, at the verse you're on (leaving reading mode first), and
  `S` again closes the second. **Open beside** opens a passage next to
  the one you're reading, in its own translation: from a cross-reference's
  preview, a bookmark, highlight or note in the Library, a verse in search
  (or Alt+Enter), or a link in a note (Shift-click or Alt-click, or **Open
  beside** in the card's note row), leaving reading mode first too. Each
  side has its own ‹ and ›, book and chapter button and translation
  button, and × (or `X`) closes the second. The side you last clicked is
  the active one, for the arrow keys, `T`, `G`, `N`, Back and Forward; F6
  or `P` switches sides. Opening beside again replaces the right-hand
  side, and the left is always your saved reading place.
  Compare waits while two passages are open and comes back when you close
  the second. In a narrow window the sides become tabs, reading mode shows
  the active side alone, and printing prints it. The second side reopens
  where you left it, kept on this computer only, out of backups.
- **Cross-references.** Select a verse to see related passages in its
  card. Click one to read it right there in the card, a whole range at
  once, in the translation you're reading; click it again to close it, and
  **Go to** opens it. Only one shows at a time. The Cross references list
  at the end of each chapter links straight to each passage, selected. The
  data gives a range's ending verse but not its ending chapter, so a range
  that doesn't fit its chapter (Genesis 14:18's "Hebrews 6:20–3") shows
  its first verse, "(full range not available)", and opens that verse.
- **Footnotes (KJV and BSB).** In the KJV, translator-supplied words are
  in italics, as in printed KJVs, and the margin notes are moved out of
  the text into lettered footnotes. The BSB's translators' footnotes are
  lettered where the BSB places them, with alternative readings in
  italics. Select a verse (or click its letter) to see its footnotes in
  its card, and each chapter ends with a Footnotes list of all of them.
  That list and the chapter's Cross references are collapsed until you
  open them, and stay open once you have. Copy and search use the verse
  text without the notes.

  ![Psalm 23 in the KJV in the Chi Rho theme, with "art" in italics and small letters after verses 2, 5 and 6, and the Psalms' 150 chapters open in the sidebar, ten to a row. Verse 6 is selected, and the card under it has Copy, Copy as…, Bookmark and + Add note buttons and the highlight swatches, then its Footnotes, "a for ever: Heb. to length of days", and its cross-references. Below the chapter, the Cross references section is collapsed](screenshots/footnotes.png)
- **Comfortable reading.** Scripture is set in Literata, bundled with the
  app. Nine themes: Chi Rho (the default), Vellum, System (which follows
  your computer's light or dark setting, as Vellum or Chi Rho), Vaporwave,
  Classic Dark, Classic Light, Matrix, Beast Slayer and Hot Pink. Four text
  sizes (also Ctrl+= and Ctrl+-, and Ctrl+0 for Medium), which also
  enlarge the card, menus, Library, picker, search and margin notes, three
  line spacings, three widths for the text (Narrow, Normal and Wide), a
  layout, and a distraction-free reading mode, all under **Aa**. Printing
  is always black on white.
- **Notes beside the text.** Your notes on the chapter sit in the margin
  to the right of the text, each beside the verse it's on, with a thin
  line beside a note on several verses; a long one folds after ten lines.
  **more** opens it in place, over the notes below it, and **less** (or
  Esc) folds it; to edit a note, click its reference line, which opens
  it in the card. **Notes beside the text**, under **Aa**, says when:
  **In reading mode** (the default), **Always**, or **Off**. With
  **Always**, the text takes reading mode's single column beside the
  margin, keeping the bar and the sidebar, and a chapter with no notes
  says so at the top of the margin. Drag the divider between the text and
  the notes to give either more room, and double-click it to put it back.
  The split stays on this computer, and choosing a Width forgets it. `M`
  shows or hides them wherever you are. In a window too narrow for the
  margin, or with two passages open, a ✎ after each noted verse opens its
  note instead. The setting stays on this computer, out of backups.

  ![John 3 in the KJV in reading mode, in the Chi Rho theme: no sidebar, and the bar holds only the reference button, "Exit reading mode (Esc)", KJV, Aa and search. The verses run down the middle, with ✎ marks after verses 2, 3 and 5 to 8 and small letters after verses 3 and 7 marking their footnotes. In the margin to the right, each beside its first verse, are three notes under their references: John 3:2, "He comes by night, a ruler of the Jews. By 19:39 he brings myrrh and aloes to bury Jesus."; John 3:3, "“Again” is anothen, which also means “from above” (as in v. 31). Nicodemus hears only “a second time”."; and John 3:5–8, "Water and Spirit together recall Ezekiel 36:25–27: clean water, a new heart, God's Spirit within. A teacher of Israel should have known it (v. 10).", its Ezekiel 36:25–27 underlined as a link, with a thin line beside verses 5 to 8](screenshots/margin-notes.png)
- **Verses or Flowing.** **Layout** under **Aa** sets the verses one to a
  line (**Verses**, the default) or runs each chapter on as prose with
  small raised verse numbers (**Flowing**), in the chapter you're reading,
  the faded chapters beside it, reading mode and print. Selecting, notes,
  highlights, bookmarks and footnotes work the same in both. Compare's
  translations always show a verse to a row.

  ![John 3 in the KJV in the Flowing layout, in the Chi Rho theme: the verses run on as paragraphs, each starting after a small raised number, with John 2 and John 4 faded on either side, also flowing. Supplied words such as "of" are in italics, and small letters after verses 3 and 7 mark their footnotes. The sidebar on the left lists the books, with John's chapters open and 3 marked](screenshots/flowing.png)
- **Everything in reach, out of the way.** A slim bar at the top holds
  Back and Forward, the reference button with ‹ and › (and, on wide
  windows, the button that hides or shows the sidebar), the translation
  button (the translations and Compare), **Aa** (text and display), the
  **Library** (bookmarks, highlights and notes), search and the **☰**
  menu (export, import, the welcome, the **Online guide** on the website,
  the keyboard shortcuts and **About Gospel Getter**). Only one panel or
  popover opens at a time, and Esc closes it. In About, **Report a
  problem** opens a new message to help@chirhocode.com in your own mail
  program, and **Open log folder** opens the folder the app's log is in.
- **Back and forward through passages.** Back and Forward in the bar, or
  Alt+← and Alt+→, go back and forward through the passages you jumped to
  (from the picker, search, cross-references or the Library), each where
  you left it. Turning chapters isn't a jump, and the list lasts until the
  app closes. ▾, between them, lists **Recent places**: the last 10
  places you went to, one per chapter, kept after the app closes.
- **Keys for verses and books.** `j` and `k` select the next or previous
  verse, Shift+j and Shift+k extend the selection, and `[` and `]` go to
  the previous or next book. `?` lists every shortcut (see
  [Keyboard](#keyboard)).
- **Picks up where you left off.** Gospel Getter reopens at the verse you
  were reading. Your chapter, translation, bookmarks, highlights, notes
  and display settings are remembered between sessions.
- **Back up or move your data.** In the ☰ menu, **Export data…** asks
  what to export: **Everything (backup)** saves your bookmarks,
  highlights, notes, AI findings, reading position and display settings
  (Width, Layout and compare's translation included) to a JSON file, and
  **My notes** opens the notes export (see **Notes**). **Import data…**
  shows what a file contains before adding
  it (or, if you choose, replacing your bookmarks, highlights, notes and
  AI findings: the warning names each one it removes, and any unsaved
  edits to your notes it would lose, and it doesn't replace until you
  tick to remove those too). A backup turns
  **Let AI agents save findings** on or off only if you tick the import's
  option to, offered when its setting differs from yours. Once you press
  **Import** it runs to the end, and then says what it did, unless it was
  replacing and your data changed while the window was open: then it
  changes nothing and shows what importing would do now, to ask again.
  Only that personal data is exported, not Bible text or the app's
  database. Files exported by 2.8.0 or newer (data format 3, which adds
  notes) can't be imported by 2.7.0 or older, which say the file is from a
  newer version; files from older versions still import into 2.8.0 and
  newer. Restore a backup made in 2.12 in 2.12 or later: 2.11 and older
  refuse a whole file whose theme they don't know. From 2.12 on, a display
  setting the app doesn't know is skipped, with a notice naming it, and
  the rest of the file imports: 2.12 skips a 2.13 backup's Width that way,
  2.12 and 2.13 skip a 2.14 backup's Layout, 2.12 to 2.14 skip a 2.15
  backup's compare translation, and 2.12 to 2.39 skip a Width of Fill,
  which 2.40 and 2.41.0 could save. From 2.41.1 on, it's read as Wide.
  **Everything (backup)** is the backup, and its file imports again; **My
  notes** makes a readable copy of your notes, which isn't imported. In
  the command palette, **Export data…** and **Export notes…** go straight
  to each.
- **A short welcome.** On a new install, one card opens over the
  chapter. **Pick a look** tries Chi Rho or Vellum on the spot (the other
  themes are under **Aa**), and **Where to start** suggests Mark, John,
  Psalms or Genesis 1, each a click away. **Good to know** says, in three
  lines, that clicking a verse copies, bookmarks, highlights or notes it,
  which key finds a passage, a word or a command, and where every key is
  listed. **Skip**, × or Esc closes it where you are, and **Show
  welcome** in the ☰ menu opens it again.
  Upgrading doesn't show it.
- **Updates from inside the app, always asked first.** When it starts,
  Gospel Getter checks GitHub Releases for a newer version and, if there
  is one, shows a banner with the release notes, **Update and restart**
  and **Later**. **Check now** in **About Gospel Getter** shows an update
  it finds right there, with its release notes, **Update now** and
  **Close**. Nothing is downloaded or installed until you choose to
  update. See [Updates](#updates) for which installs
  update themselves and how to turn the check off.
- **A native desktop app.** Built with Tauri: no browser, no background
  server, nothing listening on a port. The window opens at the size and
  place you left it, on a screen that's still there. It can be as small
  as 640×480.

## A quick tour

All thirteen screenshots in this README, including the one at the top, use
Chi Rho, the default theme, in a window wide enough for the picker's
sidebar. The other eight themes are under **Aa**.

**Search the text, or jump straight to a reference.** Matching words are
highlighted, and clicking a result opens and selects that verse. Words in
quotes, as here, are found as a phrase, together and in that order (a
search checks up to 12 words, so a longer phrase asks for a shorter one).
Case, accents and the letters æ and œ don't matter (`caesar` finds the KJV's
"Cæsar"), though a hyphen does (`bethlehem` doesn't find "Beth-lehem"). Type a
book's name, like `Psalms` or `1 John`, to go straight to its first
chapter, with the verses that mention it listed below.

![The search panel in the Chi Rho theme, open over John 3 in the WEB, with "love one another" typed in quotes: "12 verses in the WEB, 3 in John". Under an "In John (3)" heading are John 13:34, John 15:12 and John 15:17, and under "Rest of the Bible (9)" the others, from Romans 13:8, each with the phrase highlighted and an Open beside button](screenshots/search-results.png)

**Compare two translations verse by verse.** Reading the KJV, compared with
the WEB: in Romans 14 the WEB numbers three verses the KJV doesn't, and
the KJV column says so rather than shifting anything.

![Romans 14 from verse 21 in compare mode in the Chi Rho theme, with KJV and WEB columns side by side, the KJV's supplied words in italics, and verses 24 to 26 marked "Not numbered in the KJV"](screenshots/compare-translations.png)

**Read two passages side by side.** **Open beside**, here from John 3:16's
cross-reference to Romans 5:8, opens a passage next to the one you're
reading. Each side keeps its own translation, and the active one has the
gold heading.

![Two passages side by side in the Chi Rho theme: John 3 in the KJV on the left, and Romans 5 in the BSB on the right, the active side, with its heading in gold. Each side has its own bar with ‹ and ›, the reference button and the translation, and the right-hand bar ends with × to close it. The sidebar on the left lists the books, with the chapters of Romans open and 5 marked](screenshots/split-view.png)

**Select a range and copy it with its reference.** The citation in the
card shows exactly what will be copied.

![John 3:16 to 18 selected in the WEB in the Chi Rho theme. The card under verse 18 has Copy, Copy as…, Bookmark and + Add note buttons, four highlight color swatches and the citation "John 3:16–18 (WEB)", then the cross-references for verses 16, 17 and 18, floating over the verses that follow](screenshots/copy-verse-range.png)

**Bookmark passages and come back to them.** Bookmarked verses are starred
in the text, and the Library (Ctrl+B) lists each one with a preview.

![Psalm 23 in the KJV with verses 1 to 4 starred in the Chi Rho theme, ending with a button back to Psalm 22, the keys hint, Copy chapter… and the collapsed Footnotes and Cross references, and the Library panel open on its Bookmarks tab, beside the Highlights and Notes tabs, listing Psalms 23:1–4, Romans 8:28 and John 3:16](screenshots/bookmarks.png)

## Keyboard

The first Tab on the page shows **Skip to passage**: Enter moves focus past
the bar and the book list, to the first verse in view.

`?`, or **Keyboard shortcuts** in the ☰ menu, lists every key in the app.
The main ones:

| Key | Does |
|---|---|
| ← / → | Previous / next chapter, across books |
| `[` / `]` | Previous / next book, at its first chapter |
| Alt+← / Alt+→ | Back / forward through the passages you jumped to |
| `G` | Open the book and chapter picker. The arrow keys, Home and End move through it; Enter opens a book or chapter |
| `/` or Ctrl+K | Open the search box, which also runs commands; `>` typed first lists commands only. ↓ / ↑ move through what it lists, and Enter goes there or runs it |
| `j` / `k` | Select the next / previous verse |
| Shift+j / Shift+k | Extend the selection down / up a verse |
| Ctrl+C | Copy the selected verses with their reference. If you've highlighted text yourself, that's copied instead, as usual |
| Ctrl+Shift+C | Copy as…: the selected verses with verse numbers, as a Markdown quote, or as plain text |
| `T` | Open or close the translations and Compare (the translation button) |
| `C` | Compare translations on/off |
| `R` | Reading mode on/off (Esc also leaves it) |
| `M` | Notes beside the text: show or hide them where you are |
| F6 / Shift+F6 / `P` | Switch pane, with two passages open side by side |
| `S` | Open this passage beside, or close the second pane (leaves reading mode first) |
| `X` | Close the second pane |
| Ctrl+= / Ctrl+- | Larger / smaller text, through the four sizes |
| Ctrl+0 | Text size back to Medium |
| Ctrl+B | Open or close the Library (bookmarks, highlights and notes) |
| `N` | Write a note on the selected verses |
| `B` | Bookmark the selected verses, or remove their bookmark |
| `H` | Highlight the selected verses in the next color: yellow, green, blue, pink, then none. Verses in mixed colors go to yellow |
| Shift-click | Extend the selection to a range within the chapter. Holding Shift lets the click through the selection card to a verse it covers |
| Esc | Close search or the open panel or popover, then fold a note open in the margin, then clear the selection, then leave reading mode |
| `?` | All the keyboard shortcuts |

The keys that work pressed on their own (`G`, `T`, `C`, `R`, `M`, `N`,
`B`, `H`, `S`, `X`, `P`, `j`, `k`, `[`, `]`, `/` and `?`) can get in the
way of speech input or a screen reader. **Single-key shortcuts** under **Aa** turns them off: those keys
then do nothing, and the shortcuts with Ctrl or Alt, the arrow keys, F6 and
Esc still work. With them off, Ctrl+K opens the search box and the command
palette, and **Keyboard shortcuts** in the ☰ menu (or in the palette) lists
every key, saying they're off. The switch is kept on this computer, not in
backups.

## Installing

**Download** an installer from the
[latest release](https://github.com/tossbaws/gospel-getter/releases/latest)
(older versions are on the
[Releases page](https://github.com/tossbaws/gospel-getter/releases)). Each
release lists a `SHA256SUMS` file to check them with. From v2.4.0 on, the
files have the same names in every release, so these links always get the
newest one:

- **Linux:** the
  [AppImage](https://github.com/tossbaws/gospel-getter/releases/latest/download/Gospel-Getter_amd64.AppImage)
  (most distros, nothing to install) or the
  [`.deb`](https://github.com/tossbaws/gospel-getter/releases/latest/download/Gospel-Getter_amd64.deb)
  (Debian/Ubuntu).
- **Windows:** the NSIS
  [`setup.exe`](https://github.com/tossbaws/gospel-getter/releases/latest/download/Gospel-Getter_x64-setup.exe)
  (recommended) or the
  [MSI](https://github.com/tossbaws/gospel-getter/releases/latest/download/Gospel-Getter_x64_en-US.msi). **The Windows
  installers aren't code-signed**, so SmartScreen will probably warn about
  an "unknown publisher". Choose "More info → Run anyway".

**Build and install it yourself (Linux).** `packaging/install.sh` builds a
release AppImage and adds a launcher and icon to your desktop.
`packaging/uninstall.sh` removes them. It asks first whether to delete your
reading data too (your notes, bookmarks, highlights, AI findings and
reading place, in the app's data folder): only `y` does, so export it
first (☰ → **Export data…**) if you want a copy. Rerun `install.sh` to
update after changing the code. You'll need Rust and the Tauri CLI
(`cargo install tauri-cli --version "^2.0.0" --locked`).

**Run from source.** `cd src-tauri && cargo tauri dev`. The page's Rust
pieces (`ui-leptos/`, compiled to WebAssembly) are built first by
[Trunk](https://trunkrs.dev): you'll need it (`cargo install trunk --locked`)
and the target (`rustup target add wasm32-unknown-unknown`). See
`ui-leptos/README.md`.

**Arch Linux.** `packaging/PKGBUILD` is a draft and is **not published to
the AUR**. It builds with `makepkg` from a release's tagged source (checked
with 2.28.0's, in a clean Arch container); the file lists what's left before
it can be submitted.

Pushes to `main` also build untagged installers as
[workflow artifacts](https://github.com/tossbaws/gospel-getter/actions/workflows/dist.yml),
except a release-prep merge's, which builds nothing (a release's installers
come from the run dispatched on its commit).
These expire after a while, so use a release unless you want a specific
`main` build.

## Updates

**Which installs update themselves.** The Windows `setup.exe` and MSI, the
AppImage and the `.deb` from the
[releases page](https://github.com/tossbaws/gospel-getter/releases) install
an update themselves when you choose **Update and restart**. The download
is checked against the release's signature before anything is installed.
Copies built with `packaging/install.sh`, the AUR recipe or from source
can't update themselves: they show the same notice with a **Download
page** button instead, which opens the releases page in your browser.

**The check, and how to turn it off.** The check runs once each time the
app starts. To stop it, turn off **Check for updates when Gospel Getter
starts** in **About Gospel Getter**, from the ☰ menu; **Check now** there
still checks when you ask. About also shows which version you have. It's a setting for this computer and isn't exported. If the
check fails, for example because you're offline, the app says nothing and
works as usual; **Check now** gives up after 20 seconds and says GitHub
couldn't be reached. **Later** hides the notice until the next start. When
**Check now** finds an update, About shows it in place, with its release
notes, **Update now** (with the download's progress) and **Close**, and
the banner doesn't open as well.

**Skip this version.** **Skip this version** on the notice stops it
offering that version when the app starts. A newer version shows the notice
again, and **Check now** in About still finds a skipped version, says you
skipped it, and offers **Update now**. It's remembered on this computer and
isn't exported.

**Go back to the previous version.** In About, an install that updates
itself offers **Go back to** the release before the one you have, from
2.36.0 on. It asks first, then saves a full backup of your notes,
bookmarks, highlights and settings next to the app's database (named
`gospel-getter-backup-before-<version>-<date>.gospel-getter.json`), skips the
version you're leaving, installs the earlier release (checked against its
signature, like an update) and restarts. If the earlier version can't read
your data as this one has left it, About says so instead of offering it.
A version from before 2.36.0 doesn't know **Skip this version**, so after
going back to one it offers the newer version again when it starts:
**Later** puts it away.

**It always asks first.** An update is never downloaded or installed
without you choosing **Update and restart** or **Update now** (or, going
back, **Go back**).

**Privacy.** Checking downloads a small file from GitHub that names the
latest version, and, on an install that updates itself, one that names the
version before yours, so GitHub sees your IP address, as with any download.
Nothing about your reading or your data is sent.

**Coming from 2.6.0 through 2.41.0?** Each updates itself to 2.41.1: it
offers the update when it starts (or from **Check now**, in **About
Gospel Getter** from the ☰ menu in 2.7.0 and later, or in the Updates
section of Settings in 2.6.0), if it's one of the installs above that
update themselves. The 2.19.0 pre-release updates itself to 2.41.1 the
same way.

**Coming from 2.33.0 on Windows?** 2.33.0 couldn't start on a Windows PC
that had an earlier version, so it can't update itself there. Install the
current release by hand once, from the
[latest release](https://github.com/tossbaws/gospel-getter/releases/latest),
over 2.33.0. Your data is as it was.

**Coming from 2.5.0 or older?** Those versions can't update themselves.
Install 2.41.1 by hand once, from the
[latest release](https://github.com/tossbaws/gospel-getter/releases/latest),
over your current version; updates after that can come from inside the app.
Upgrading keeps your data.

**What changed in each version** is in [CHANGELOG.md](CHANGELOG.md).

## Your data

- Everything (translations, cross-references, reading position, bookmarks,
  highlights, notes and the search index) lives in one SQLite database in the per-app data
  folder. On Linux that's
  `~/.local/share/com.tossbaws.gospel-getter/gospel_getter.db`; on Windows
  it's under `%APPDATA%\com.tossbaws.gospel-getter\`. SQLite may keep
  `-wal` and `-shm` files beside it; they belong with the database. On Linux
  the folder is yours alone (mode 0700) and the database and its files are
  too (0600), as exports are; an earlier version's are narrowed to that when
  the app starts.
- **Upgrades keep your data.** A new version adds any new tables and builds
  the search index once, in the background, without changing your reading
  position, bookmarks, highlights or notes. 2.10.0 rebuilds the index once,
  by itself, so KJV search leaves out the margin notes. 2.16.2 switches the
  database to write-ahead logging when it first opens it. 2.29.2 stores the
  KJV's ten misnumbered chapters again, once, from the text it bundles (see
  [Data provenance](#data-provenance-and-textual-integrity)), and builds
  the KJV's search index again; every other verse is left as it was, and
  your records there stay on the verse numbers they had. 2.33.0 builds the
  search index again once, so `caesar` finds "Cæsar", and rebuilds the
  tables of your bookmarks, highlights, notes and AI findings once, every
  record copied as it is, so that a record's number is never given to
  another after it's deleted. Before that rebuild it saves a copy of the
  whole database beside it, `gospel_getter.db.before-schema-2`, which it
  never deletes; once you've used 2.33 for a while you can delete it.
  2.32.x still reads and writes the rebuilt database. Moving back to an
  older version than that after upgrading hasn't been tested.
- Theme, text size, line spacing, width, layout, compare (and which
  translation it compares with) and reading mode are
  display settings stored in the app's web storage, not the database, as
  are whether the sidebar is shown and whether the chapter's Footnotes and
  Cross references are open (which aren't exported).
- The verse you were reading, which the app reopens at, is kept with your
  reading position in the database, on this computer only: backups don't
  include it, and restoring one opens its chapter at the top.
- Note drafts (what you typed in a note and haven't saved) are kept in the
  app's web storage, on this computer only, for 30 days (the 20 newest).
  Backups and the notes export don't include them.
- **Recent places** (the bar's ▾ list, the last 10) are kept in the app's
  web storage, on this computer only. Backups don't include them.
- Split view's second side (whether two passages are open, and where the
  right-hand one is) is kept in the app's web storage, on this computer
  only. Backups don't include it: the reading position they keep is always
  the left side's.
- The divider's position (the split between the text and the notes beside
  it) is kept in the app's web storage, on this computer only. Backups
  don't include it.
- AI findings (see **Mark findings** under **Use with AI agents**) and the
  **Let AI agents save findings** switch are kept in the database. A backup
  includes them: one with findings, or with the switch on, is data format 4,
  which 2.26.0 and newer restore, and which 2.25.x and older refuse with
  their "made by a newer version" message; a backup with neither is format 3,
  as before, and any version since 2.8.0 restores it in full. A format 4
  backup says whether the switch was on or off (2.26 and 2.27 wrote it only
  when it was on). A finding whose request label an older version allowed
  and this one doesn't (2.26.0 to 2.29.2 allowed invisible characters)
  still restores: its label is tidied up, and the import says how many were.
- The window's size and place are kept in `window-state.json`, beside the
  database, and aren't exported either.
- The app's log (what it did and anything that went wrong, never your notes
  or what you search for) is kept in `gospel-getter.log` in the app's log
  folder (`~/.local/share/com.tossbaws.gospel-getter/logs` on Linux,
  `%LOCALAPPDATA%\com.tossbaws.gospel-getter\logs` on Windows), up to 1 MB,
  with the two before it as `gospel-getter.1.log` and `gospel-getter.2.log`.
  `RUST_LOG` sets how much it says (for example `RUST_LOG=debug`). About →
  **Open log folder** opens that folder. About → **Report a problem**
  opens a new message in your own mail program, with the app's version and
  your OS in its subject: the app sends nothing itself and attaches
  nothing, so you decide what goes in it.
- Coming from the old browser-based Gospel Getter (the local server on
  `localhost:3002`)? The first launch copies its database from
  `~/.local/share/gospel-getter/data/gospel_getter.db` (everything it has
  saved, even while it's still running) and leaves the original untouched.
  If that copy can't be made, Gospel Getter says so and doesn't start,
  rather than start without it; nothing is changed, and the next launch
  tries again. To start fresh instead, move that file somewhere else.

## Use with AI agents

`gospel-getter-cli` lets an AI agent on your computer (Claude Code, Claude
Desktop, any MCP client), or you in a terminal, read your own install: look
up passages, search, compare translations, follow cross-references, and read
your bookmarks, highlights and notes. Scripture comes back as the app's Copy
gives it, with footnotes kept apart.

It's there to help you find and read the words of God for yourself, never to
have an AI summarise, paraphrase or interpret them for you. Its tools return
the exact text and say where it is; its instructions tell an agent to quote
scripture exactly and point you to it.

**Privacy.** Gospel Getter itself sends none of it anywhere. But what an agent
reads through it, your notes included, goes to that agent and its AI service,
like anything else you share with it. Connect only agents you trust.

It reads, with one exception you control. It opens the database with a
read-only connection, and it works while the app is open. The one thing it
can write is an AI finding (see **Mark findings**), and only once you've
turned that on in the app; it can never change your notes, bookmarks or
highlights. It has no network port; an agent talks to it over stdio. Open the
app once first, so the database exists.

**Where it is.** The `.deb` puts `gospel-getter-cli` on your `PATH`. The Windows
installers put it beside the app, in `%LOCALAPPDATA%\Gospel Getter\` (the
`setup.exe`) or `C:\Program Files\Gospel Getter\` (the MSI). An AppImage can't
share it with your shell, so AppImage users download
`gospel-getter-cli-x86_64-unknown-linux-gnu` from the release and `chmod +x` it.

**Claude Code.** On Windows, or for the AppImage's download, use the file's full
path:

```bash
claude mcp add gospel-getter -- gospel-getter-cli mcp
```

**Claude Desktop.** In `claude_desktop_config.json`, on Linux:

```json
{
  "mcpServers": {
    "gospel-getter": {
      "command": "/usr/bin/gospel-getter-cli",
      "args": ["mcp"]
    }
  }
}
```

On Windows, with your own user name:

```json
{
  "mcpServers": {
    "gospel-getter": {
      "command": "C:\\Users\\YOU\\AppData\\Local\\Gospel Getter\\gospel-getter-cli.exe",
      "args": ["mcp"]
    }
  }
}
```

**In a terminal.** Each tool is a subcommand that prints JSON;
`gospel-getter-cli --help` lists them. Each also answers to a kebab-case name,
such as `reading-place` or `verify-quote`.

```bash
gospel-getter-cli passage "John 3:16-18" --translation bsb
gospel-getter-cli search "grace" --book Romans --limit 20
gospel-getter-cli passage "John 3:16, 18; Rom 5:8"
gospel-getter-cli get-passages "John 3:16" "Rom 5:8" --translation bsb
gospel-getter-cli verify-quote "For God so loved the world" --translation kjv
```

**Finding and quoting.** Two tools, and one form of `get_passage`, are made
for an agent quoting scripture or finding every place on a topic:

- `verify_quote` checks a quotation against the real text of one translation,
  character for character (quotes up to 10,000 characters): `exact`,
  `exact_part`, `differs`, `elsewhere` or `not_found`, with the first difference
  and the true reference if a phrase search finds it; where two characters only
  look alike (a no-break space, a curly apostrophe), it says so. Given a
  reference with verses the translation doesn't number, it checks the verses it
  does and says which it doesn't (`notice`), as `get_passage` does (for a
  whole chapter, the verses another installed translation numbers there:
  Romans 16 in the WEB ends at verse 24); `save_findings` lists such
  references in `notices`.
- `get_passages` gives many passages in one call: at most 50 references and 500
  verses, and a reference that fails doesn't stop the rest.
- `get_passage` takes several references separated by commas or semicolons
  (`"John 3:16, 18; Rom 5:8"`), and answers as `get_passages` does. A part of
  only numbers goes on from the reference before it: `"John 3:16, 18"` is John
  3:18, and `"John 3:16-18, 20"` is John 3:20.
- `search` gives at most 200 verses at a time, in Bible order: `offset`
  reads on past them, and `next_offset` is the next page's while more match.
  Only a query's first 12 words count, and its `notice` says when more were
  left out.

**Mark findings.** Ask your agent something like *"note every verse that
deals with grief so I can read them"*, and it can mark each verse it finds in
Gospel Getter with `save_findings`, so you can go through them and read each
one for yourself, and judge whether it got them right.

- **Only when you ask.** Gospel Getter tells an agent to save findings only
  when you ask it to save, note or mark verses. Ask it only to find or list
  them, and it answers and can offer to save them. That's what its
  instructions ask of the agent; the app can't check what you asked. What the
  app does enforce is the setting below.
- **Off until you turn it on.** In the app, choose **Aa**, then under **AI
  agents** turn on **Let AI agents save findings**. Until you do, the tool
  answers with how to turn it on, and saves nothing.
- **Markers, not commentary.** A finding says only who found the verse and
  for which of your requests: "Found by Claude for your request “grief”." It
  never says what the verse means; the verse beside it is left as it is, for
  you to read. The agent's name and the request are the only words an agent
  saves, and both are short labels held to the same rule (no colon,
  semicolon, dash, line break or character that can't be seen; at most 40
  characters for the name and 60 for the request), so neither can carry
  commentary.
- **Add-only.** An agent can add findings, never edit or remove them, and
  never touch your notes, bookmarks or highlights. Saving the same verse for
  the same request again changes nothing.
- **In the app.** In reading mode each finding sits in the margin beside its
  verse, after your own notes there, as a violet **AI** badge and the verse
  (**AI ×2** when there are two); click it to see who found it and for what,
  with **Keep as mine** and **Remove**. A flagged verse has a dotted violet
  underline. **Keep as mine** opens the note editor with the finding's words
  in it, all selected, so typing anything replaces them; saving makes it your
  own note and removes the finding. The Library's Notes tab lists findings by
  request, apart from your notes, with **Remove all** (and Undo). Findings an
  agent saves while the app is open show the next time a chapter is shown or
  the Library is opened. The notes export (☰ → **Export data…** → **My
  notes**) leaves them out; the backup (**Everything**) keeps them.
- `list_findings` lists what's saved (where, by whom, for which request, with
  no text), so an agent can avoid saving a verse twice.

```bash
gospel-getter-cli save-findings --request "grief" --agent "Claude" "John 11:35" "Job 2:11-13"
gospel-getter-cli list-findings --request "grief"
```

**The notes prompt.** One MCP prompt, `summarise-my-notes` (argument: `book`),
asks an agent to summarise and organise *your own notes* on a book: it reads
them with `list_notes`, works only with your words, quotes any verse they
point to exactly with `get_passage`, and never summarises the verses. There
are no prompts that ask an agent to study or explain a passage.

**Passages as resources.** Each chapter of each translation is an MCP
resource, `gg://<translation>/<book>/<chapter>` (`gg://kjv/john/3`,
`gg://web/1-john/4`: the book in lowercase, its spaces as hyphens), so a
client can attach a chapter as context. Its text is exactly what
`get_passage` gives for that chapter; an unknown address is a plain error.

## Translations

Three translations are bundled, all public domain, which is what allows
them to ship offline:

| Translation | Date | Licence |
|---|---|---|
| King James Version (KJV), the default | 1611/1769 | public domain |
| Berean Standard Bible (BSB) | 2023 | public domain (CC0) |
| World English Bible (WEB) | | public domain |

The translation button in the bar (or `T`) chooses one; existing readers
keep the one they had. The KJV's margin notes and the BSB's translators'
footnotes are shown as lettered footnotes. **About Gospel Getter** credits each text's source,
and the cross-references' (see [Data provenance](#data-provenance-and-textual-integrity)).
Copyrighted translations such as the NIV and ESV aren't bundled; including
one would need a licence that permits an offline copy.

**Adding a translation** with a licence that allows an offline copy:

1. Add a JSON file to `src-tauri/data/` shaped like `kjv.json`: 66 books in
   canonical order, each `{"name", "testament", "chapters": [[verse, ...], ...]}`.
   A verse the translation doesn't number is `null` (an empty string is
   read the same way, as in `web.json`). Footnotes kept apart from the
   text go in each book's `footnotes`, as in `bsb.json`.
2. Add an entry to `TRANSLATIONS` and to `TEXTS` in
   `src-tauri/core/src/db/seed.rs`, and its code at the end of
   `SEED_ORDER` there, which is what's seeded (a test checks the three
   agree).

Existing installs seed only translations they don't already have. A
change to one they've already seeded is a step in `DATA_STEPS` (in the
same file), which each install makes once, on its first launch after
upgrading. To seed one again by hand, clear its rows (its footnotes,
verses and its row in `translations`), or the whole database.

## How it's put together

- **Two parts:** `src-tauri/` is the Rust backend (Tauri 2, `sqlx`/SQLite),
  and the frontend is built in Rust too: `ui-leptos/` (Leptos, compiled to
  WebAssembly), which [Trunk](https://trunkrs.dev) builds with
  `ui/index.html`, the page's markup, and `ui/style.css`, its styles, into
  `dist/`. The frontend calls typed Tauri commands, not HTTP. The database
  and domain logic are a crate of their own, free of Tauri
  (`src-tauri/core/`), which the app and `gospel-getter-cli`
  (`src-tauri/cli/`) share.
- **Data model:** book structure is shared between translations, but each
  translation keeps its own verse text and numbering. They number a few
  verses differently, which is expected; the BSB leaves 16 verses
  unnumbered in mid-chapter.
- **Logic:** `domain/bible.rs` works out the previous and next chapter, and
  `domain/query.rs` decides whether search input is a reference or words.
- **Search:** uses an SQLite FTS5 index derived from `verses`. It's never
  written back. It indexes each verse's text as the reader shows it
  (without the KJV's margin notes or the BSB's footnotes), folded for
  search only (accents dropped, æ and œ as two letters), and results show
  the text as the reader does, its own letters marked.
- **Database:** every connection uses SQLite's write-ahead logging, so
  reads and a write don't wait for each other, and the first launch's
  search index build, in the background, doesn't hold up the page. Every
  write goes through one connection, so the app's own writes take turns,
  first come, first served, instead of racing for the write lock; reading
  uses its own connections, which can't write. A transaction that writes
  takes the write lock as it begins (`BEGIN IMMEDIATE`), waiting up to 5
  seconds for it if something outside the app holds it. If the index build
  fails anyway, it's tried again after 1, 2 and 4 seconds before search
  says it's unavailable.
- **Copying:** one formatter in the backend makes the text for Copy, Copy
  as…, Copy chapter and the notes export's quotes. The page fetches it
  ahead and writes it with the webview's own clipboard API, with no plugin
  or extra permission.
- **Links:** the page never opens a web page itself. Release notes, the
  cross-references' credits, the Support link, the Online guide and Aa's
  AI set-up link open in your browser through the backend, which opens
  only addresses on its own fixed list; so do Report a problem's message,
  in your mail program, and the log folder, in your file manager.
  A link you put in one of your own notes opens in your browser only when
  you click it, and only if it's a web address (http or https).
- **Content Security Policy:** the webview loads only the app's own
  scripts, styles, fonts and images, and nothing in the page can reach
  the network; only the app's backend can.

## Tests

```bash
# From the repository root; each line runs on its own.
trunk build --release                          # the page, into dist/ (the backend embeds it): first
(cd ui-leptos && cargo test)                   # the page's Rust pieces: their pure logic
(cd src-tauri && cargo test --all-targets && cargo test --doc)
                                               # backend: database, upgrades, search, references, the CLI
(cd tests/frontend && npm ci && npm test)      # frontend behavior in jsdom (builds the page itself)
python3 -m unittest discover -s tools/release  # the release tools
python3 -m unittest discover -s tools/ci       # the build tools' pins
scripts/test-install.sh                        # which AppImage the install script installs
scripts/gui-check.sh <app or AppImage>         # the GUI checks, on the real app (a release build)
```

- **Backend and page tests** (`cargo test`) run in CI on every pull
  request, with `cargo fmt`, Clippy and the docs build (`ci.yml`); the
  backend's run on Windows too.
- **Frontend tests** load the real `ui/index.html` into jsdom and answer
  its calls with the app's real command code and a throwaway database,
  through a test-only bridge (`src-tauri/examples/frontend_bridge.rs`).
  CI runs them on every pull request, in two halves.
- **The tools' tests** (Python) and the install script's run in CI on
  every pull request.
- **The GUI checks** (`tests/gui/`, run by `scripts/gui-check.sh`) drive
  the built app through its own webview with tauri-driver: they start it,
  click, type and read the page as a reader would. They need a release
  build of the app. On Linux the app runs on a private Xvfb display, so
  nothing reaches your desktop; the script says which tool it's missing,
  if any. CI runs them on the built AppImage in every Distribution
  run (`dist.yml`), and on the Windows installer for a release and for
  pull requests labelled `ci:full`.

`CLAUDE.md` lists the exact commands CI runs, and [RELEASING.md](RELEASING.md)
what a release adds.

## Data provenance and textual integrity

No verse text is altered, cleaned up or "corrected"; every translation is
stored exactly as its source provides it.

- **KJV** comes from the dataset thiagobodruk/bible, which is
  MIT-licensed; the KJV text itself is public domain. Ten chapters that
  dataset numbered wrongly (1 Samuel 20, 1 Kings 22, Matthew 2, 22 and 26,
  Mark 4, 7 and 8, 3 John, Revelation 12) and Revelation 13:1 come instead
  from eBible.org's KJV USFM, kept in
  [`sources/kjv/`](sources/kjv/README.md) exactly as downloaded, and
  copied as it is; every other verse is the dataset's, byte for byte, and
  a test pins them. That source marks translator-supplied words and marginal notes inline as
  `{...}`, in about 56% of verses. These are kept verbatim, including a
  few places where the source's own markup is broken (Hebrews 10:34 has an
  unmatched `}`). The only changes are structural: removing the file's
  byte-order mark and reshaping the JSON. The stored text keeps the
  markup; the app only changes how it's shown. The reader, Copy, search
  and the notes export present it as print does: supplied words in
  italics (plain in Copy and search, italic in Copy as…'s Markdown quote),
  and margin notes as lettered footnotes in the reader, left out of Copy,
  search and the export. The four verses with broken markup are shown as
  stored, braces and all. Copy as…'s formats change no words: they differ
  only in the verse numbers, the reference and the punctuation around
  them, and leave out the KJV's margin notes and the BSB's footnotes.
- **WEB** comes from TehShrike/world-english-bible, which has no licence
  file of its own; the WEB text it carries is public domain, via
  ebible.org. Verses the source splits into several entries, as in the
  Psalms' poetry, are joined back together in the source's own order, with
  nothing added, removed or reworded.
- **BSB** comes from Berean's own downloads
  ([berean.bible](https://berean.bible/downloads.htm)). It's public domain
  (CC0) since April 30, 2023, and Berean asks that only its verbatim text
  carry its name. Two of their files are kept in
  [`sources/bsb/`](sources/bsb/README.md), exactly as downloaded:
  - `bsb.txt`, sha256 `2ac3af1d…ca96`, gives the verse text byte for byte.
    Reading it only drops its byte-order mark and splits it at its CRLF
    line endings.
  - `bsb_usfm.zip`, sha256 `f0c56438…5f87`, gives the 4,854 footnotes,
    each kept as its own USFM characters. Each is placed where the USFM
    puts it, found by lining up the USFM's wording with the text's.

  The USFM's wording differs from the text's in 1,375 verses (spaced
  dashes, stray marks, spacing slips). The text's wording is used, and
  the differences are listed in
  [`sources/bsb/artifacts.tsv`](sources/bsb/artifacts.tsv), never shown.
  The 16 verses the BSB doesn't number (Matthew 17:21, 18:11, 23:14;
  Mark 7:16, 9:44, 9:46, 11:26, 15:28; Luke 17:36, 23:17; John 5:4;
  Acts 8:37, 15:34, 24:7, 28:29; Romans 16:24) are left out where they
  fall, and the footnote on the verse before each gives its wording. The
  Psalm titles are in verse 1, as Berean has them, and section headings
  aren't shown. A test derives the bundled BSB from these two files again
  and fails on any difference.

Cross-references are from [OpenBible.info](https://www.openbible.info/labs/cross-references/)
under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), selected (each
verse's five highest-scored) and reformatted: see
[`sources/cross_references/`](sources/cross_references/README.md), which also
says what isn't known about the file.

## Support

Gospel Getter is free and always will be. If it helps you, you can leave
a tip on [Ko-fi](https://ko-fi.com/crcllc) or on
[the website](https://chirhocode.com/gospel-getter/#support). It's
entirely optional and changes nothing in the app. Tips are final.

## License

[MIT](LICENSE).
