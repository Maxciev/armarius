# Roadmap

What comes next for Armarius, in the order it will be done. What works today is in the [README](../README.md); what was done, tried and decided so far, day by day, is in the [journal](JOURNAL.md).

Rewritten on 2026-12-02 after an audit of version 0.4.0: the code, the tests, and every page of the application. The [audit](AUDIT.md) is kept up to date: what each finding has become, and the sessions of work that follow from it.

## The aim

The best e-book library there is: **fast, simple, beautiful, and yours**.

- **Fast**: a library of 100,000 books opens, scrolls and answers a search the way one of 1,000 does.
- **Simple**: an everyday thing takes one gesture, and nothing has to be learnt before the first book is on its shelf.
- **Beautiful**: a place one likes to open. The bookcase is Armarius's own; nothing else looks like it.
- **Yours**: your folder, your sources, your themes, your layout. No account, no server of ours.

What does not change: nothing is written without the user's consent, the library is a plain folder, everything works without AI, and Armarius is free software.

## How the work is ordered

1. **Depth before breadth.** Armarius already does many things (its own converter, readers over MTP, covers enlarged, wallpapers hung at their repeat) while everyday gestures are missing (choosing several books, a filter by tag, a right-click menu, the keyboard). No new field of work starts before "Now" is done, and everyday use comes before anything else.
2. **Speed is measured, not felt.** A made-up library of 100,000 books, and budgets checked on it at every change (see "Fast at any size").
3. **Tried on the real thing.** A part checked only on a device made from a folder, or on one library, says so until someone has tried it for real. Testers are wanted with what the maintainer's library lacks: non-fiction, comics and manga, PDFs, 20,000 books and more, a Mac, a Kindle.
4. **This page stays short.** One line per thing to do. What was done, and why, goes to the journal.

## Now: foundations

Before the first announcement. Nothing here shows on screen; all of it is what the rest stands on.

### No book is ever lost

- **Written through, to finish.** Copies, cards and covers are on the disk before they take their name, and an original the recycle bin does not take stays where it is (done 2026-12-02, see the journal). Left: a `.part` file left by a cut is not yet found and offered back when the folder is read; and none of it was tried by cutting the power for real, nor on a disk without a recycle bin.
- **One writer per book.** A lock for each book inside Armarius, and the card looked at again just before it is written: the window, the covers being enhanced, a reader being read and the user's sync tool can all write the same card today, and one of them can be lost (`folder/edit.rs`, `folder/apply.rs`).
- **Conflict copies are seen.** The copies a sync tool leaves when two devices wrote the same card ("book (conflict).json") are found when the folder is read, and shown.
- **A book keeps one identity, to try.** A batch of "To organize" and a cover thumbnail name their book by the identifier in its card, and an update no longer gives books other numbers (done 2026-12-02, see the journal). Left: to try it in the window on an index left by 0.4.0. Making every card and thumbnail again takes 20 s at 10,000 made-up books and 4.5 min at 100,000 (measured 2026-12-03, see the journal).
- **Undo undoes what it says.** Undoing a book of a batch restores what that batch wrote, not the latest change whatever it was (`revert_in_batch` in `folder/apply.rs`).
- **`history/` does not grow for ever.** Each change of cover keeps the earlier picture in the synced folder; how many are kept is bounded, and can be set.
- **Kobo.** The backup made before a write takes the database's `-wal` file too, and the database is checked once written (`device/kobo.rs`).
- **A damaged or hostile file cannot close the window.** The converter reads each part of an archive up to a size, as the reading of details already does (`convert/book.rs`, `convert/input/mod.rs`, `convert/kepub.rs`); pictures are decoded within limits.
- **A job that failed can be started again** without restarting Armarius: its "running" mark is taken down whatever happens (`lib.rs`).

### Checked at every change

- The workflow that runs on every push and on every pull request, merged with `main` (`.github/workflows/ci.yml`: the type check, the interface's tests, the Rust tests, clippy, the examples compiled; since 2026-12-03, see the journal) gains rustfmt, once the code has been formatted in a commit of its own, then ESLint.
- ESLint (with the rules for React hooks and for accessibility) and Prettier; a `rustfmt.toml`.
- The first tests of the interface itself: going from page to page, the cover wall, the reader's frame. Then one run through the whole application at each release, the way it was done by hand (WebView2's debugging port).
- Tests where there are none: `calibre.rs`, `releases/http.rs`, and more for `lib.rs` and `library.rs`, which have their first since 2026-12-03.

### Fast at any size

- Changing one book changes one book: today it reads the whole library again and fetches every visible thumbnail again (`BookPage.tsx`, `reloadLibrary` in `App.tsx`).
- The Authors page is built in one pass (it goes through every book once per author), and the Series and Authors pages draw only what is seen, like the wall and the table.
- What a search looks at is prepared once per book, not at each key; typing never waits for the list.
- An answer that comes late cannot replace a newer one (reloading, rescanning, adding).
- **Budgets**, at 100,000 books made up by `examples/make_library.rs` and timed by `examples/measure.rs` on the maintainer's computer, release profile (measured 2026-12-03 on `main` after session 2, today's figure in brackets; at 10,000 books each is about a tenth or less; see the journal):
  - a search answered in 50 ms, whatever is typed (a word 1.2 ms, `tag:` 46 ms: hold; a word with a wrong letter 84 ms, one letter 177 ms: not yet); typing never waits for the list (a word of nine letters is 0.3 s of searches in line, 3.1 s before session 2);
  - the lists of filters in 50 ms (113 ms);
  - opening with nothing to do in 300 ms (600 ms), and the window sent at most 5 MB (54 MB, 544 bytes a book: what it is sent must become the page it shows, see "The index does the searching");
  - a book changed in 20 ms (12 ms: holds);
  - the first reading of the folder in 4 minutes, and the reading after an update no longer than the first (3.5 and 4.5 min before session 2, with covers smaller than real ones), the window answering throughout and showing the progress (it waited 5 min 21 s at the first opening after an update before session 2; it no longer waits, the progress is not shown yet);
  - not measured yet: scrolling that never drops a frame, and the time the window takes to show the library it is sent.
- These budgets in the workflow, at 10,000 books (a search for a word, the opening, the bytes sent per book): not before `measure` can fail above a ceiling and the spread of GitHub's runners is known (see the journal).

### Tidying

- The read-only view of a calibre library, from before libraries were taken in place, goes (`library::import`): the first screen then says one thing.
- One way of asking the network (waiting its turn, trying again, stopping) instead of two (`releases/http.rs`, `sorting/collect.rs`); a "not found" is not asked three times; a wait can be stopped.
- Commands that touch the disk or the secure store leave the window's thread.
- `App.tsx` gives up the library, the reading tabs and the watch to parts of their own; the longest functions are cut (`arbitrate`, the AZW3 writer).

### With the announcement (carried over)

- The website: conversion, sharper covers and the reader shown with the rest.
- The trademark filed (INPI, word mark ARMARIUS, classes 9 and 42).

## Version 1.0: everyday use

### macOS and Linux

- Built by the release workflow next to Windows: a universal `.dmg`, an AppImage and a `.deb`, each with its updater signature.
- To decide: pay for Apple's notarization (99 € a year), or explain the first opening on the download page.
- The cover engine on both (ncnn's macOS and Linux libraries beside the program).
- To try on each: a library opened in place, organizing, reading, converting, a reader plugged in and ejected, "Open with", the secure store, an update from one version to the next. The interface on WebKit, which is not the engine it was drawn on.

### The index does the searching

Everything under "Finding" stands on this.

- Ordering is done in the index too. (Searching and filtering are, since 2026-12-02: the details are in columns and a full-text table, SQLite FTS5. The order is still the window's, which knows each language's alphabet.)
- The window receives the page it shows and what changed, not the whole library at each change.
- One connection kept open (WAL), instead of one opened per call.
- The folder is watched: a book added, changed or removed from outside (a sync tool, another program) shows without "rescan".

### Getting around

- Back and forward (Alt+Left, the mouse's back button), each page found again at its place, with its search and its order.
- The order, the filters and the order of series and authors are remembered.
- The keyboard: arrows and Enter on the wall and in the table, Ctrl+F or `/` to search, Ctrl+A, Delete, Escape; a palette of every action (Ctrl+K); the list of shortcuts in Settings.
- A right-click menu on a book, a series, an author.
- A home page: continue reading, recently added, new in my series, left to organize.

### Finding

Done on 2026-12-02 (see the journal): every field searched, by field for those who want it, a wrong letter forgiven; filters that add up; shelves made by hand and smart shelves, kept with the library.

- To try in the application's window on a real library: the first start after the update reads every card once more, to fill the search. Since 2026-12-03 the window no longer waits for it, one reading is made however many ask, and one that fails leaves the books the index had (see the journal); its progress and its failure are sent, and shown with "Fast in the window".
- The wall grouped by series, author, tag or year; a Tags page.
- Books put on a shelf from a selection of several, or dragged onto it in the menu (with "Acting on several books").
- The Series and Authors pages still search names only; a calibre library that is only read has the plain search (no publisher, ISBN or summary, no wrong letter forgiven).

### Acting on several books

- Choosing several books on the wall and in the table (Ctrl and Shift with a click, Ctrl+A).
- For all those chosen: edit (tags added or removed, series, author, language, publisher, rating, read), send to the reader, convert, organize, enhance the covers, put on a shelf, remove.
- Merging two books that are the same one; attaching another format to a book.
- A book dragged onto a shelf or onto the reader.
- In the table: columns to reorder, the publisher as a column.
- One action that renames every folder cleanly (`Author/Title`, without calibre's number).
- **Fields of one's own**: calibre's custom columns are taken in, and the user adds fields (text, number, date, yes or no, list) kept in the card, shown as columns and filters.

### Adding

- A watched "inbox" folder (Downloads, or one chosen): new book files are identified and proposed, never moved unasked.
- A new format of a book the library has is proposed to be attached to it.
- A book locked by DRM (Apple Books, Kindle, Adobe) is recorded as "owned at…" with a link.
- From calibre: reading positions and annotations.

### The first opening, and what Armarius says

- The first screen offers a bookcase to choose, not only the plain light theme.
- One place for what is being done in the background (covers, the watch, a transfer, a conversion): how far each is, and a way to stop it.
- Messages are kept in a list instead of one banner that hides the one before; a save that failed is said (some fail silently today).

### Seen and reached by everyone

- A name on every button; arrows in the grids; the focus follows the page and stays inside a page laid over another.
- The system's own settings are followed (`prefers-contrast`, forced colours), beside the switch in Settings.
- On a wallpaper every text stands on a label, the line under the title and the notices included.
- Narrow windows: the table, the Series page, a column that folds.
- Thumbnails sharp at the largest covers and on dense screens (two sizes instead of one).

### Missing books, buying, organizing (carried over)

- A notification when a new volume appears; more sources for the watch.
- Affiliate programmes, labelled, that can be turned off, with the disclosure shown first; a longer, sourced list of DRM-free publishers, per country.
- "To organize": an estimate of the time a large batch will take, a "simulate" step before writing, the user's own rules (series names, tags) as settings, a whole cycle renumbered at once.
- Other national catalogues after the BnF (see "Sources by language").

### E-readers still to try

Only a Kobo (as a disk) and an Android phone (MTP, over Windows) have been used with Armarius so far.

- On the real device: a Kindle as a disk and over MTP (sending, its cover pictures, its page numbers), a Boox, the latest Nook, a Supernote, a tolino, a PocketBook or Vivlio, a Bookeen, a Sony reader; KOReader on a real reader; the eject button.
- On macOS (the system's `ptpcamerad` can hold an MTP device) and Linux (udev rules).
- Not handled yet: the old Sony readers (PRS-300 to 950), the cover thumbnails the first Nook wants, a Kindle's cover picture for KFX files, calibre's other ways of making page numbers.

### Converting and covers (carried over)

- Conversion tried in the application's window and on a real reader; several books at once; a converted copy made again when its source or the card changes; pictures inside a PDF's text; MOBI 6 for old Kindles; PDF to CBZ for comics.
- Covers: an estimate of the time left, how many are worked on at once, one process for a whole batch, a smaller engine.

## Version 1.x: reading

### In the reader

- Searching inside a book, highlights, notes and bookmarks. foliate's modules for searching and for drawing over the text are already in the repository, not yet used.
- Highlights and notes kept with the library: one file per book in its folder (`notes.json`), by place and by text, so that they survive a new file of the same book.
- Footnotes shown in place; a dictionary; a scrolled view; margins, line spacing and justification; a typeface of one's own; real full screen.
- A book stays open when one goes to another tab and comes back.
- PDF and CBR. Comics and manga: two pages, right to left, the page fitted to the window.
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

- **The bookcase**: the woods drawn again; a painted back with the relief and the sheen of paint; one light for the whole bookcase (from the upper left today; to decide: from the left, or from behind the reader) and every shadow checked against it; the two uprights kept on every page and the shelves on the Library page only, every width checked so that nothing runs over the wood.
- **The accent**: colours that go with each leather and each paint.
- **Light and dark**: the two plain themes made more elegant and more inviting.
- **Themes**: a better prompt for "Make your own with your AI" (the themes it gives are not handsome yet), typefaces for the interface, seasonal themes offered and never forced, the application's icon matching the theme.
- **Wallpapers**: the crop's frame with the keyboard; a wall photographed at an angle straightened.
- **Layout**: what a cover shows under it (title, author, series, rating, progress, format); which entries the menu has and in what order; the blocks of the home page; a view for each shelf (wall or table, order, columns).
- **Shortcuts** changed by the user.
- Sizes, roundings and type taken from a few named values in the stylesheet, so that a theme can change shapes and letters, not only colours.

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
