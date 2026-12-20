# Roadmap

What comes next for Armarius, in the order it will be done. What works today is in the [README](../README.md); what was done, tried and decided so far, day by day, is in the [journal](JOURNAL.md); what each session of work has to do is in the [audit](AUDIT.md).

Brought up to date on 2026-12-17, after version 0.8.0: the code, the pictures of the release and the window were looked at again (the audit, "Review of 2026-12-17"), what follows is cut into sessions, 42 to 57, with the ten points the maintainer noted on 0.8.0 first, N1 to N4 (the audit, "The sessions of version 0.9"), and the budgets became a table: the figures of the versions before are in the journal.

## The aim

The best e-book library there is: **fast, simple, beautiful, and yours**.

- **Fast**: a library of 100,000 books opens, scrolls and answers a search the way one of 1,000 does.
- **Simple**: an everyday thing takes one gesture, and nothing has to be learnt before the first book is on its shelf.
- **Beautiful**: a place one likes to open. The bookcase is Armarius's own; nothing else looks like it.
- **Yours**: your folder, your sources, your themes, your layout. No account, no server of ours.

What does not change: nothing is written without the user's consent, the library is a plain folder, everything works without AI, and Armarius is free software.

## How the work is ordered

1. **Depth before breadth.** Armarius already does many things (its own converter, readers over MTP, covers enlarged, wallpapers hung at their repeat) while everyday gestures are missing (a filter by tag, shelves, several books edited at once). No new field of work starts before "Now" is done, and everyday use comes before anything else.
2. **Speed is measured, not felt.** A made-up library of 100,000 books, and budgets checked on it at every change (see "Fast at any size").
3. **Tried on the real thing.** A part checked only on a device made from a folder, or on one library, says so until someone has tried it for real. Testers are wanted with what the maintainer's library lacks: non-fiction, comics and manga, PDFs, 20,000 books and more, a Mac, a Kindle.
4. **This page stays short.** One line per thing to do. What was done, and why, goes to the journal.

## Now: foundations

Nothing here shows on screen; all of it is what the rest stands on.

### No book is ever lost

Written through, one writer per book, one identity per book, a bin where the disk has none: done, and Armarius killed while it writes 1,250 times lost nothing (the journal, 2026-12-02 to 12-07). Left, and only hands can do it:

- The power cut for real; a disk without a recycle bin; a real sync tool on two computers.
- "To organize" batches and covers on an index left by 0.4.0.

### Checked at every change

- The workflow (`.github/workflows/ci.yml`) runs on every pull request merged with `main`: layout, lint, types, the tests of the interface and of the Rust, clippy, the window's first file (600 kB at most) and the budgets at 10,000 books. On a Mac at each push to `main` only.
- Before each release, by hand, on Windows: `scripts/window-run.mjs time` (the budgets in the window) and `pages` (every page and every gesture, each with its picture).
- Left: tests of the reader, the settings, the e-readers' page and "To organize"; a batch from the collecting to the writing; in the run, a book organized and a book sent to an e-reader; the 72 places in `src/` where an ESLint rule is turned off, put right one by one; one helper for what some sixty commands repeat in `lib.rs`; the longest functions cut (`arbitrate`, the AZW3 writer).

### Fast at any size

The budgets, at 100,000 made-up books on the maintainer's computer. The figures are 0.8.0's (2026-12-14; the journal, "Version 0.8.0", has the whole series beside 0.7.0's).

| What | Budget | 0.8.0 | |
|---|--:|--:|---|
| The start, to the page's head / to the first covers | 1 s / 1.5 s | 0.50 / 0.64 s | holds |
| A search answered by the index, whatever is typed | 50 ms | 43 ms at most | holds |
| One letter typed, to its list drawn | 200 ms | 285 ms | holds since session 43: 71 to 75 ms (the first letter is no longer waited for) |
| A word's last key, to its list drawn | 250 ms | 167 ms | holds; 28 to 30 ms since session 43, whose run no longer counts its own 150 ms after the last key |
| Each letter shown in the box | 33 ms | 12 ms | holds |
| A book marked read, to its mark drawn | 100 ms | 104 ms | on the line |
| A book changed, its gesture noted | 20 ms | 5.6 ms | holds |
| A page of series, authors or tags | 50 ms | 32 ms at most | holds |
| The wall grouped / the first time after a change | 50 ms | 17 / 49 to 71 ms | holds, but the first time |
| The wall and the table scrolled, frames over 50 ms late | none | none | holds |
| The page's process, once open | 150 MB | 48 MB | holds |
| The program, the Rust side, once open | 100 MB (new) | 394 MB; 51 MB since session 44, 60 MB after a first reading | holds since session 44 |
| The program and WebView2, the whole wall scrolled (the Task Manager's group; `window-run memory`) | 700 MB (new) | 953 MB at 1,000 books, 1,178 at 10,000 (1,560 seen on the real library of 1,846) | holds since session 46b on a 1× screen: 445 and 632 MB; 605 at 1,000 books on a 2× screen (the real library there: 798, the maintainer's Task Manager; 834.6 on the first 0.9.0 built here, 2026-12-20, over the budget); on a 2× screen the sharp covers of session 54 add some 60 MB at the wall's end and 100 back at its top, at 1,000 books each looked at, nearly nothing scrolled through fast |
| The folder read for the first time: the wall shown | 4 min | 2.4 min | holds |
| … every cover made too | 4 min | 7.0 min | does not; see below |
| The reading after an update | no longer than the first | 1.1 times | does not, by 47 s |

- **The first reading's budget, to decide.** The wall is shown, and can be used, in 2.4 minutes; the covers come after. Proposed: the budget is the wall shown, and no session is spent on the rest before 1.0. Until the maintainer says so, the line above stands as "does not".
- The first frame has the theme's colours and not its textures, nor the size of the interface: they come with the script.

### With the announcement (carried over)

- The website: conversion, sharper covers and the reader shown with the rest.
- The trademark filed (INPI, word mark ARMARIUS, classes 9 and 42).

## Version 1.0: everyday use

Version 1.0 makes four promises: no book is lost and every failure is said; 100,000 books feel like 1,000; an everyday thing takes one gesture; it runs on Windows, macOS and Linux, tried for real on each. Five steps lead to it, each one a version:

| Version | The step | |
|---|---|---|
| 0.6 | Nothing is lost, everything is said | published 2026-12-07 |
| 0.7 | Fast at 100,000 | published 2026-12-11 |
| 0.8 | Everyday gestures | published 2026-12-15 |
| 0.8.1 | What 0.8.0 left: the search, the memory, the drag, what shows wrongly | built locally 2026-12-18, not published on its own: comes with 0.9.0 (46) |
| **0.9** | **Beautiful, and for everyone** | built locally 2026-12-20, to be published (57) |
| 0.9.1 | What the maintainer noted for after 0.9: the reader's books seen, more themes, a connector for an assistant | noted 2026-12-19, not cut into sessions |
| 1.0 | Three systems, tried for real | "macOS and Linux", "Before it is called 1.0", the website, the trademark |

What serves none of the four promises waits for 1.x. From 0.9's publication to 1.0, nothing new is drawn: only faults, the two other systems, and the guide.

### Version 0.8.1: what 0.8.0 left

Before testers are called (sessions 42 to 46, and N1 to N4). The ten points the maintainer noted on 0.8.0 came first (the audit, "What the maintainer found in 0.8.0"): sessions N1 to N4 and 42 have done them.

Then what the review found:

1. To be published with 0.9.0 (46, 57). Built on the maintainer's computer on 2026-12-18 and tried by hand, never published on its own: 0.9.0 is the first version 0.8.0's users are offered (the audit, "46" and "57").

### Version 0.9: beautiful, and for everyone

No new field of work. The pages there are become as clear as the Series page and as handsome as the bookcase promises, in a window of any size, with or without a mouse. Done when a person who has never seen Armarius chooses a bookcase, opens their books and finds their way without reading a line of help. Four parts; the sessions are in the [audit](AUDIT.md).

1. **One look, chosen once** (48, done). The light theme, the buttons and the menu redrawn, in the stylesheet cut by page (`src/styles/`, session 47). The maintainer chose on pictures (2026-12-19) the page as a sheet of paper laid on a desk; everything after stands on it.
2. **The four places that are not simple** (49 to 52, done). A book's page (session 49), Settings (50), "To organize" (51), the first minute (52).
3. **The bookcase, and the covers** (53, 54, done). Every word readable on wood and wallpaper, its inks chosen against the grain as it is drawn, the titles under the cover and before the board (done, session 53); covers sharp on a dense screen (done, session 54).
4. **For everyone** (55, 56, done). Narrow windows (done, session 55); the keyboard, the screen readers, the system's contrast, a little movement (done, session 56; Narrator not listened to).

Then published (57): built on the maintainer's computer on 2026-12-20, a Windows installer to try by hand first; tried by the maintainer that day, twenty points passed and three mended (57b: the reader's display panel scrolls, Settings › Look opens on three themes with the bookcase composed under them, "To organize" shows a batch at work when come back to), a second installer built; then nothing scrolls sideways at 900 px (a third), and on the trial of the third, six small things mended (57d: a book added said once, a message no longer left over the reader, a Shift+click that never selects words, the comparison of two books without its count in brackets, a book's page at 900 px on one line, the review of a batch passing from two columns to one with nothing over anything), a fourth installer built; left, on the maintainer's word: the release workflow, the tag, the publishing, the website, the update from 0.8.0 seen working, the call for testers (the audit, "57"). Beside it, the reader's three rough edges (R, done on 2026-12-20 on the maintainer's word: a book stays open, F11, margins and line spacing). Linux built (L) is kept for the end, by the maintainer's decision (2026-12-18).

### Version 0.9.1: noted by the maintainer

Three points noted on 2026-12-19, to do after 0.9 is published. Not cut into sessions yet, and nothing measured or drawn. The second and the third draw something new, which the line above ("from 0.9's publication to 1.0, nothing new is drawn") does not allow: to decide when they are cut, whether that line gives way or they wait.

1. **What is on the reader, seen.** When a reader is plugged in, its page counts ("739 of the 750 books on the reader come from the library") and does not show the books. The 11 others can only be met one author at a time, and removed one by one from there (`ReaderPage.tsx`, `strangers`, `removeFromReader`). Wanted: the reader's contents as a wall or a table, on the principle of the Library page, with a way to show only the books the library does not have, to choose several and to remove them from the reader or leave them, asked first.
2. **More themes ready made.** For example: a light terminal (the terminal there is dark), a neon city in the manner of Cyberpunk 2077, a light grid in the manner of Tron, a school of wizards in the manner of Harry Potter, a reading room in the manner of the Bibliothèque nationale de France. To decide first: the names they carry, these five being marks or institutions of others (`TRADEMARKS.md` covers Armarius's own only). Goes with "Themes" under "All along: making it yours".
3. **A connector for an assistant (MCP)**, for Claude and ChatGPT, with two uses: organizing books with the AI's help, and making a theme to measure (what "Make your own with your AI" does today by a prompt copied by hand). This brings forward "Every action is a tool" from "Later: opening up", and its rules hold: the AI proposes, the user validates, a book's text is never sent without the user's word, and Armarius never needs it.

### macOS and Linux

- macOS: the release workflow builds one application for Apple silicon and Intel, its disk image and the updater's archive (2026-12-04, see the journal); the Rust is tested on a Mac at every push to `main` (since 2026-12-10, not on pull requests: GitHub's Macs were too often missing). Signed with Alder'Hand's Developer ID and notarized by Apple since 2026-12-05 (version 0.5.0). Left: a first tester on a real Mac; an update from one version to the next. Version 0.5.1 (2026-12-07) was for Windows alone; version 0.6.0 brings the Mac application again, and 0.5.0 to 0.6.0 is the first update a Mac will make. Version 0.7.0's tag builds the Mac application too; its update from 0.6.0 makes the index again (some 3 minutes at 100,000 books on Windows), not tried on a Mac.
- Linux: an AppImage and a `.deb` built the same way, each with its updater signature.
- The cover engine on both (ncnn's macOS and Linux libraries beside the program).
- To try on each: a library opened in place, organizing, reading, converting, a reader plugged in and ejected, "Open with", the secure store, an update from one version to the next. The interface on WebKit, which is not the engine it was drawn on.

### To try in the application's window

Done in the code, checked in a browser or on made-up libraries (the journal has each): Alt+Left, the mouse's side buttons and the menu key; the search on a real library; the folder watched (books put back from the recycle bin, a folder moved out and back, a synced folder, a network share, a disk unplugged; on a Mac).

### Seen and reached by everyone (0.9)

- The light theme, four kinds of buttons, a menu with its icons, one typeface for the titles on the three systems (48).
- Every small text at 4.5 to 1, on the plain themes (48), on wood, leather and wallpaper (53, done); a title that belongs to the book above it (53, done).
- The focus follows the page and stays inside a dialog; `prefers-contrast` and forced colours followed; a little movement, off when the system asks for less (56, done; a screen reader still to be listened to).

### Before it is called 1.0

- **Other people.** One person uses Armarius every day and one has a Mac. Some ten testers whose libraries are unlike the maintainer's (see "How the work is ordered", 3): each fault real use found so far, no reading and no test had found.
- **The update seen working**, by the updater itself, on Windows and on a Mac.
- **A guide**, a few pages on the website: the first library, coming from calibre, an e-reader, what the folder holds. "What is new", shown once after an update.
- **Coming from calibre**: custom columns other than a series are not read (`calibre.rs`). The first opening says which ones a library has, and that they stay untouched in calibre's own file ("Fields of one's own" is after 1.0).
- **The 17 languages** read by someone who speaks them, or said not to have been.
- What "What only the maintainer can try" lists in the audit, done or said as not done: the power cut, two computers and a sync tool, a real Mac, a Kindle.

### Missing books, buying, organizing (carried over)

- A notification when a new volume appears; more sources for the watch.
- Affiliate programmes, labelled, that can be turned off, with the disclosure shown first; a longer, sourced list of DRM-free publishers, per country.
- "To organize": an estimate of the time a large batch will take, a "simulate" step before writing, the user's own rules (series names, tags) as settings, a whole cycle renumbered at once.

### Converting and covers (carried over)

- Conversion tried in the application's window and on a real reader; a converted copy made again when its source or the card changes.
- Covers: an estimate of the time left, how many are worked on at once, one process for a whole batch, a smaller engine.

## After 1.0: everyday use, carried on

Set after version 1.0 on 2026-12-06: none of this is needed for its four promises.

### Adding

- A watched "inbox" folder (Downloads, or one chosen): new book files are identified and proposed, never moved unasked.
- A new format of a book the library has is proposed to be attached to it.
- A book locked by DRM (Apple Books, Kindle, Adobe) is recorded as "owned at…" with a link.
- From calibre: reading positions and annotations.

### Acting on several books, the rest

- In the table: columns to reorder, the publisher as a column.
- **Fields of one's own**: calibre's custom columns are taken in, and the user adds fields (text, number, date, yes or no, list) kept in the card, shown as columns and filters.

### E-readers still to try

Version 1.0 says which readers were tried and which were not, and does not wait for them.

Only a Kobo (as a disk) and an Android phone (MTP, over Windows) have been used with Armarius so far.

- On the real device: a Kindle as a disk and over MTP (sending, its cover pictures, its page numbers), a Boox, the latest Nook, a Supernote, a tolino, a PocketBook or Vivlio, a Bookeen, a Sony reader; KOReader on a real reader; the eject button.
- On macOS (the system's `ptpcamerad` can hold an MTP device) and Linux (udev rules).
- Not handled yet: the old Sony readers (PRS-300 to 950), the cover thumbnails the first Nook wants, a Kindle's cover picture for KFX files, calibre's other ways of making page numbers.

### Converting and sources, the rest

- MOBI 6 for old Kindles. (PDF to CBZ for comics: done 2026-12-07, see the journal; left, a page cut into strips or drawn in vectors, which needs a page drawn into a picture.)
- Other national catalogues after the BnF (see "Sources by language").

## Version 1.x: reading

### In the reader

- Searching inside a book, highlights, notes and bookmarks. foliate's modules for searching and for drawing over the text are already in the repository, not yet used.
- Highlights and notes kept with the library: one file per book in its folder (`notes.json`), by place and by text, so that they survive a new file of the same book.
- Footnotes shown in place; a dictionary; a scrolled view; justification; a typeface of one's own.
- CBR. Comics and manga: two pages, right to left, the page fitted to the window. A PDF made larger (Ctrl and the wheel) or fitted to the width. (An EPUB of pages that does not say so, a comic passed through calibre, is read one page a screen since 2026-12-07; an AZW3 of the same kind is not yet.)
- Reading aloud.
- The place reached is kept with the library, not on one computer.

### From readers, and out to notes

- Highlights and notes made on a Kobo (its database) and in KOReader (its files) land in the same list; "set aside"; progress from readers other than Kobo and KOReader.
- Out to Obsidian: one Markdown note per book in the vault's folder, updated between markers. The same for Logseq and any folder of Markdown; then by demand Readwise, Joplin, Notion.

### The whole library's text

- Searching the text of every book, without a connection. To decide: an index of the whole text or of the first and last pages only (the journal has the numbers).
- "Books found in others": which stories two books share, by name; "the same text" turned into a duplicate that can be merged.

### A reading life

- "You finished this book: your rating?"; a list of books to read.
- Statistics: books, pages and time, by month and by year.
- Goals the reader sets, and kind words when they are met; off unless turned on, never a reproach.
- Coming from elsewhere: Goodreads and StoryGraph exports, Hardcover both ways.

## Version 2: everywhere

- **Sync that merges.** One journal per device for status, rating and progress; two versions of a card merged field by field. Then WebDAV, S3-compatible storage and SFTP, with rclone as an optional engine.
- **On the home network.** An OPDS catalogue any reading app can browse, and the library read in a browser.
- **Without the cable.** Each family its own way: a Kobo's Dropbox or Google Drive folder; Send to Kindle from the user's own mail account; PocketBook's and Vivlio's address and cloud; the OPDS catalogue for Boox and KOReader. To study: KOReader's own progress sync, and Kobo's sync as other libraries answer it.
- **Phones and tablets.** The same application on Android and iOS, reading on the e-ink paper of the desktop reader; a KOReader plugin for e-ink readers.
- **A family.** Each person their own reading, ratings and shelves in the same library (each reader already has its owner and its colour).

## Later: opening up

- **Every action is a tool**, used by the interface, by an assistant through MCP, or by an agent with the user's own key. An AI of the user's choice, on their computer or with their key, may propose what the sources leave bare, search by meaning, or say what to read next among the books owned. It proposes, the user validates; a book's text is never sent without the user's word.
- Audiobooks, and Audiobookshelf; public libraries (Libby, PNB).
- A gallery of themes made by others.
- Translations on Weblate, reviewed by native speakers.

## All along: making it yours

Themes, the bookcase, wallpapers, the accent, the size of covers and of the interface are there. Still to come:

- **The bookcase**: the woods drawn again; a painted back with the relief and the sheen of paint; one light for the whole bookcase (from the upper left today; to decide: from the left, or from behind the reader) and every shadow checked against it; the two uprights kept on every page and the shelves on the Library page only, every width checked so that nothing runs over the wood. Perhaps, on the wooden shelves, the place of the title left to the user (noted by the maintainer, 2026-12-19): under the cover, before the board, as since session 53 (the handsomer, but the book seems to float above the shelf), or on a label on the front of the board (the book stands on the shelf, the title on one line).
- **The accent**: colours that go with each leather and each paint.
- **Light and dark**: the two plain themes made more elegant and more inviting.
- **Themes**: a better prompt for "Make your own with your AI" (the themes it gives are not handsome yet), typefaces for the interface, seasonal themes offered and never forced, the application's icon matching the theme.
- **Wallpapers**: the crop's frame with the keyboard; a wall photographed at an angle straightened.
- **Layout**: what a cover shows under it (title, author, series, rating, progress, format); which entries the menu has and in what order; the blocks of the home page; a view for each shelf (wall or table, order, columns).
- **Shortcuts** changed by the user.

## Sources by language

- Everywhere: Wikidata, Wikipedia, Google Books, Open Library, Apple Books (the store of the book's language), ISFDB for science fiction, fantasy and horror.
- National and community sources first when the language is known. Done: BnF (French). Next: Deutsche Nationalbibliothek, Biblioteca Nacional de España, OPAC SBN (Italian), Biblioteca Nacional do Brasil, FantLab (Russian, Ukrainian), Biblioteka Narodowa (Polish), KB (Dutch), NDL Search (Japanese), the National Library of Korea, the National Central Library of Taiwan, the National Library of Israel; noosfere for French science fiction, once its terms are checked.
- Sources marked `verify` in `src/metadata/sources.ts` have their access terms checked before they are wired in.

## What Armarius will not do

- No server of ours, no account, no analytics.
- Nothing written without the user's consent; nothing sent to a service the user did not set up.
- It never sells books: the purchase happens in the store.
- Amazon only through its official API, never scraped.
- It never needs an AI.
