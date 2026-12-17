# Roadmap

What comes next for Armarius, in the order it will be done. What works today is in the [README](../README.md); what was done, tried and decided so far, day by day, is in the [journal](JOURNAL.md).

Rewritten on 2026-12-02 after an audit of version 0.4.0: the code, the tests, and every page of the application. The [audit](AUDIT.md) is kept up to date: what each finding has become, and the sessions of work that follow from it.

Brought up to date on 2026-12-06 after a review of version 0.5.0 (the Rust, the interface, and the window looked at on the test library): version 1.0 is cut into five steps, what does not serve them goes after it, and the review's findings are in the audit ("Review of 2026-12-06").

Brought up to date on 2026-12-08, after version 0.6.0: version 0.7 is cut into its sessions (the audit, "The sessions of version 0.7"), and what a look at the window found missing for a version 1.0 worth the name has its line under the step it belongs to (the audit, "Review of 2026-12-08").

Brought up to date on 2026-12-11, with version 0.7.0 published: the budgets of "Fast at any size" carry the figures of 0.6.0 and 0.7.0 timed in one series (the journal, "Version 0.7.0").

Brought up to date the same day for what follows: version 0.8 is cut into its sessions (the audit, "The sessions of version 0.8"), and it takes from 0.9 what its new pages stand on: the named values of the stylesheet and the Library's head (the audit, "Review of 2026-12-11").

Brought up to date on 2026-12-14, with version 0.8.0 prepared: the budgets of "Fast at any size" carry the figures of 0.7.0 and 0.8.0 timed in one series (the journal, "Version 0.8.0"), and what 0.8.0 leaves is the first thing of 0.8.1.

Brought up to date on 2026-12-15, with version 0.8.0 published (the journal, "Version 0.8.0", its last point).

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

Before the first announcement. Nothing here shows on screen; all of it is what the rest stands on.

### No book is ever lost

- **Written through, to try.** Copies, cards, covers and books sent to a reader are on the disk before they take their name (done 2026-12-02 and 2026-12-03, see the journal). Armarius killed while it writes, 1,250 times, lost nothing (2026-12-07, see the journal). Left: none of it was tried by cutting the power for real, nor on a disk without a recycle bin.
- **One writer per book, to try** (done 2026-12-03, see the journal): with a real sync tool on two computers.
- **A book keeps one identity, to try.** A batch of "To organize" and a cover thumbnail name their book by the identifier in its card, and an update no longer gives books other numbers (done 2026-12-02, see the journal). Left: to try it in the window on an index left by 0.4.0. Making every card and thumbnail again takes 20 s at 10,000 made-up books and 4.5 min at 100,000 (measured 2026-12-03, see the journal).

### Checked at every change

- The workflow runs on every push and on every pull request, merged with `main` (`.github/workflows/ci.yml`: rustfmt, Prettier and ESLint, the type check, the interface's tests, the Rust tests, clippy, the examples compiled; since 2026-12-03, see the journal), on Windows; the Rust on a Mac on a push to `main` and by hand only, since 2026-12-10 (GitHub's Macs were missing for 9 runs of 40). Since the same day it holds the window's first file to 600 kB and, at 10,000 books, four budgets of speed to their ceilings (see "Fast at any size").
- The 59 places where ESLint's rules of hooks and of accessibility are turned off, each with its reason (listed in the journal, "Formatted and linted"): put right one by one, where the window shows nothing changes.
- Tests of the interface: since 2026-12-04, the window drawn whole and used as a person does, with a stand-in for the Rust side, and the wall and the grid of series and authors (see the journal). The table's rows and a book's page since 2026-12-13. Next: the reader, the settings, the e-readers' page, "To organize". The run through the whole application at each release is a script since 2026-12-08 (`scripts/window-run.mjs pages`, through WebView2's debugging port, Windows only): every page opened and a picture kept of each, for a person to look at. Since 2026-12-13 it also makes the gestures, on a copy of a made-up library, each checked and pictured: a book added, five edited at once, Ctrl+Z and Ctrl+Shift+Z, a tag renamed and taken back, the wall grouped, a shelf, two books made one, a file attached, a conversion, a book read, every folder renamed and taken back; the first that fails ends the run with the code 1. Still by hand: a book organized, a book sent to an e-reader.
- Tests where there are none: `calibre.rs`, `releases/http.rs`, `lib.rs` and `library.rs` have theirs since 2026-12-04. Left: a batch from the collecting to the writing (it asks the internet). A panic passing through a Tauri command is tested since 2026-12-07 with Tauri's test double, for the commands that do not need the real runtime (see the journal, "A journal of faults").

### Fast at any size

- **Timed in the window**, since 2026-12-08 (`scripts/window-run.mjs`, Windows only; see the journal, "Timed in the window"): the application built for release, started on the made-up libraries and driven through WebView2's debugging port, five starts at each size, some 15 minutes for the three. It is run by hand: it needs the release build and a screen. What it says at 100,000 books: the library itself is 1.8 s of the 2.4 s of the start with 0.6.0 (its answer 1.0 s, the window 0.8 s more to show it); a book marked read holds the page 0.33 to 0.37 s; the page's process holds 324 MB. Not explained then: the table's frames of 0.15 to 0.2 s as it begins to scroll at 1,000 and 10,000 books, and not at 100,000; gone with 0.7.0 (its longest frame 16.7 ms). With 0.7.0 (2026-12-11, timed in one series with 0.6.0; the journal, "Version 0.7.0"), at 100,000 books: the start to the first screen of covers 0.62 s (0.6.0: 2.07 s), the library's answer 17 ms (0.86 s), a book marked read 71 ms (0.38 s), the page's process 45 MB (324 MB).
- A book changed no longer reads the library again (2026-12-03); since session 25 (2026-12-09) the wall takes the book's own line and asks nothing, and each list asks again only when what it shows changed. Since session 26 (2026-12-10) the Series and Authors pages ask the index for a page of 120 rows at a time.
- The release check takes the opening's reading of the library since session 26 (`get_releases` keeps it for `check_releases`): one reading at the start.
- The frame painted before the script has the theme's colours and not its textures (the grain of a bookcase's wood, a wallpaper), nor the size of the interface: they come with the script.
- The reading after an update, every thumbnail made again, is twice the first at 100,000 books (807 s against 412 s, session 30): the index written into the emptied one takes three times as long as into a new one (268 against 83 s), and the thumbnails made by a process that made some before 1.4 times as long.
- **Budgets**, at 100,000 books made up by `examples/make_library.rs` and timed by `examples/measure.rs` on the maintainer's computer, release profile (measured 2026-12-03 on `main` after session 2, today's figure in brackets; at 10,000 books each is about a tenth or less; see the journal). **0.7.0's figure, 2026-12-11**, last in each line, with 0.6.0's in the same series (the journal, "Version 0.7.0"):
  - a search answered in 50 ms, whatever is typed (a word 1.2 ms, `tag:` 46 ms: hold; a word with a wrong letter 17.6 ms since session 6 (84 ms before): holds; one letter 73 ms since session 6 (177 ms before), 12.0 ms since session 24 (89.6 ms before it in the same series): holds, and so does the window's question in every order (36 ms at most). Session 6's figures were taken on a busier computer, where the same code took 238 to 282 ms for one letter); typing never waits for the list (holds since 2026-12-03: a word of nine letters is one search, each key drawn within 30 ms, outside the window; since 2026-12-05 the wait after a key is twice what the answers take, 200 ms at most, so a small library is asked at each key). **0.7.0**: one letter 10.7 ms, a word 1.0 ms, a wrong letter 15.1 ms, `tag:` 7.1 ms, the window's question 42.7 ms at most (0.6.0: 76.9, 0.30, 9.4, 21.5 ms): holds. **0.8.0** (2026-12-13 and 14, in one series with 0.7.0): one letter 5.2 ms, a word 0.24 ms, a wrong letter 8.7 ms, `tag:` 5.0 ms, the window's question 42.9 ms at most, a word of nine letters key by key 15.5 ms in all (0.7.0: 12.6, 0.63, 21.1, 7.5 ms; its question 55.3 ms at most, two filters by tags, an order session 28 did not count; 20.3 ms): holds;
  - the lists of filters in 50 ms (9.1 ms since session 22, counts kept in the index; 97 to 113 ms before): holds. **0.7.0**: 5.1 ms (0.6.0: 108 ms): holds. **0.8.0**: 2.9 ms (0.7.0: 3.1 ms): holds;
  - opening with nothing to do in 300 ms (600 ms; 5.5 ms since session 26: holds), and the window sent at most 5 MB (54 MB, 544 bytes a book; 0.5 MB since session 26, its first questions' answers: holds). **0.7.0**: the opening 5.8 ms, sent 0.5 MB (0.6.0: 625 ms, 54.5 MB): hold. **0.8.0**: the opening 3.5 ms, sent 0.5 MB (0.7.0: 4.4 ms): hold;
  - each page's question in 50 ms (since session 26: a page of series or of authors with no word 0.3 to 2.7 ms, for a word 21 to 32 ms, a series', an author's or a cycle's books 0.1 to 3.7 ms: hold; for a field that finds a third of the library, `tag:`, authors 25 to 46 ms since an index of (book, name), series 34 to 36 ms since they are read from the index of the series: hold; a word typed 21 to 32 ms walks every name, a table of the names' words would look them up). **0.7.0**: a page of series or authors 0.40 to 44.7 ms (one run of 233 ms), a series', an author's or a cycle's books 0.24 to 3.7 ms: holds. **0.8.0**: a page of series or authors 0.17 to 32.0 ms (0.7.0 in the same series: 0.40 to 74.2 ms, over 50 for a word or a tag), a page of tags 0.47 to 11.6 ms (one run of 54.7), a series', an author's or a cycle's books 0.07 to 2.1 ms; the wall grouped 5.6 to 16.6 ms, the first time 48.8 to 70.9 ms (worst 215): holds, but for the wall grouped the first time;
  - a book changed in 20 ms (12 ms: holds). **0.7.0**: 16.2 ms, worst 31.7 (0.6.0: 8.2 ms): holds at the median, twice 0.6.0's. **0.8.0**: 5.6 ms, worst 11.7, its gesture noted for Ctrl+Z (0.7.0: 10.0 ms): holds; a thousand books given a tag 18.0 s, taken back 13.6 s;
  - the first reading of the folder in 4 minutes, and the reading after an update no longer than the first (3.5 and 4.5 min before session 2, with covers smaller than real ones; since session 22 the reading after an update is the shorter, 6 min 5 s against 7 min 11 s on a busy computer, where it was 6 min 56 s against 6 min 18 s before: the second holds, not yet the first; after session 23, 4 min 35 s against 4 min 53 s, the index's version changed; 13.2 min for the first reading with covers the size of real ones, `make_library --real-covers`, 2026-12-08), the window answering throughout and showing the progress (it waited 5 min 21 s at the first opening after an update before session 2; it no longer waits, and since 2026-12-03 the progress is shown). **0.7.0**: the first reading 734.6 s, 12.2 min (0.6.0: 787.7 s): does not hold; the reading after an update, every thumbnail made again, 1,984 s, twice the first reading in the same runs (1,039 s; 0.6.0: 1,831 and 803 s): does not hold; the first opening after the update from 0.6.0, in the window, 15 s at 10,000 books and 2 min 56 s at 100,000, the window answering throughout, the progress shown for 56 s of the 175 (the cards read; nothing said while the index is written): half held. **Session 30** (2026-12-12, 0.7.0's reading then the branch's, one after the other; the journal, "The first reading"): the first reading 411.6 s, 6.9 min (717.5 s), its thumbnails 279.4 s (595.8 s; mimalloc the program's allocator); the wall shown once the cards are read and the index written, the thumbnails after, 132 s (some 122 s): holds as the window has it, not with the thumbnails; the reading after an update 807.3 s (2,217.4 s), twice the first: does not hold; every step said since pull request 73, nothing unsaid longer than 0.6 s. **0.8.0** (2026-12-14, `measure` whole, in one series with 0.7.0; the journal, "Version 0.8.0"): the first reading 419.7 s, 7.0 min (0.7.0: 968.0 s), the wall shown at 141.8 s: does not hold; the reading after an update 467.1 s, 1.1 times the first (0.7.0: 2,209.2 s, 2.3 times): does not hold, by 47 s; the update from 0.7.0 reads nothing again, the covers in the window in under a second at 100,000 books;
  - in the window (since 2026-12-08, `scripts/window-run.mjs time`, five starts; 0.6.0's median in brackets, then `main` after session 21's): from the start to the page's head in 1 s (2.39 s; 0.92 s: holds), and to the first screen of covers in 1.5 s (2.43 s; 3.27 s; 1.62 s after session 25; 0.60 s after session 26: holds); the library shown, from its last byte to the first cover, in 300 ms (0.80 s; 1.17 s; 0.41 s after session 25; 131 ms after session 26, `get_library` a count: holds); one letter typed to its list drawn in 250 ms, the wait after the key included (0.41 s; 0.45 s; 0.25 s after session 25, against 0.33 s for `main` in the same series: on the line; 0.25 s after session 26, still on it), a word's last key in 250 ms (0.20 s; 0.23 s: holds), each letter shown in the box within 33 ms (11 ms, once 60 ms; 10 ms: holds); a book marked read to its mark drawn in 100 ms, with no task of the page over 50 ms (0.46 s, one task of 0.33 s; 0.54 s; 91 ms and no long task after session 25; 65 ms after session 26, once 0.41 s in five starts: holds); a scroll of the wall and of the table with no frame over 50 ms (the wall at 100,000 books holds, at 1,000 and 10,000 books a frame of 0.3 s in one start of five; the table's longest frame 0.17 s at 1,000 books, 17 ms at 100,000; after session 25 both hold at the three sizes, the longest frame 22 to 24 ms; in session 26's series the wall at 100,000 books has frames of 0.26 to 0.31 s, `main` as the branch, not explained: does not hold; the table holds); the page's process under 150 MB once open (324 MB, its JavaScript heap 94 MB; 323 MB; 282 MB and 75 MB after session 25; 45 MB and 6 MB after session 26: holds); the program, the Rust side, 16 to 28 MB (after session 21, 168 to 333 MB in three starts of five at 100,000 books, a second reading of the library under way). **0.7.0**, at 100,000 books: the head 0.46 s, the first screen of covers 0.62 s, the library shown 128 ms, one letter 246 ms (245 to 350: on the line), a word 172 ms, each letter 11 ms, a book marked read 71 ms, the wall and the table scrolled with no frame over 50 ms late in the median start (at 1,000 and at 10,000 books, one of 58 ms in one start of five, the page's own work under 50 ms), the page's process 45 MB, the program 25 MB (0.6.0: 2.04 s, 2.07 s, 693 ms, 358 ms, 167 ms, 15 ms, 375 ms, the wall's longest frame up to 0.31 s at 1,000 books, 324 MB, 29 MB): all hold, the letter on the line. **0.8.0**, at 100,000 books (2026-12-14, five starts right after 0.7.0's five, in the same hour; the journal, "Version 0.8.0"): the head 0.50 s, the first screen of covers 0.64 s, the library shown 121 ms, one letter 285 ms (279 to 437): does not hold, a word 167 ms, each letter 12 ms, a book marked read 104 ms (80 to 152; 42 ms the evening before): on the line, the wall and the table scrolled with no frame over 50 ms late, the page's process 48 MB, the program 394 MB (374 to 423), not a budget (0.7.0 the same morning: 0.50 s, 0.66 s, 134 ms, 250 ms, 178 ms, 11 ms, 64 ms, no frame over 50 ms late in the median start, 45 MB, 25 MB, and once 320 MB in five starts).
- These budgets in the workflow, at 10,000 books, since 2026-12-10 (the job `budgets`, see the journal, "The budgets in the workflow"): a search for a word 0.7 ms, an opening with nothing to do 0.5 ms, a book changed 2.3 ms, each twice the slowest median of ten runs on GitHub's runners; the bytes `get_library` sends 10,000 (154 today). Since 2026-12-13 (session 40, from twenty runs): the wall grouped each of four ways, 2.7 to 3.6 ms, and the first time 12.5 to 20.3 ms; a page of tags 3.4 ms, for a word 1.2, for a tag 4.6; a tag on 5,000 books renamed 81.5 s and taken back 82.3 s. Not yet held there: a page of series and of authors (`series-page`, `authors-page`), a book added. The run in the window is by hand, before each release (`scripts/window-run.mjs`).

### Tidying

- **Tidied, to try** (2026-12-04, see the journal): in the window, the commands taken off its thread, the index kept open while the folder is read again, a check of releases stopped.
- The longest functions are cut (`arbitrate`, the AZW3 writer).

### With the announcement (carried over)

- The website: conversion, sharper covers and the reader shown with the rest.
- The trademark filed (INPI, word mark ARMARIUS, classes 9 and 42).

## Version 1.0: everyday use

Version 1.0 makes four promises: no book is lost and every failure is said; 100,000 books feel like 1,000; an everyday thing takes one gesture; it runs on Windows, macOS and Linux, tried for real on each. Five steps lead to it, each one a version. The first, 0.6 ("Nothing is lost, everything is said"), was made on 2026-12-07 (the journal, "Version 0.6.0"; the sessions are in the [audit](AUDIT.md)); what it could not try is under "No book is ever lost" and in the audit's "What only the maintainer can try". The second, 0.7 ("Fast at 100,000"), was published on 2026-12-11 (the journal, "Version 0.7.0"): its budgets are under "Fast at any size", with what they leave. The third, 0.8 ("Everyday gestures"), was published on 2026-12-15 (the journal, "Version 0.8.0"). What serves none of the four waits for 1.x ("After 1.0", below).

| Version | The step | What it takes in |
|---|---|---|
| 0.8 | Everyday gestures | "Getting around"; "Finding"; "Acting on several books"; of "Simpler", the Library's head; of "Seen and reached by everyone", the named values; the first reading of the folder |
| 0.9 | Beautiful, and for everyone | the rest of "Simpler" and of "Seen and reached by everyone"; the first screen offering a bookcase |
| 1.0 | Three systems, tried for real | "macOS and Linux"; "Converting and covers"; "Before it is called 1.0"; the website and the trademark |

### Version 0.7: fast at 100,000

Nothing new is shown: the same pages and the same gestures, faster. Done when the budgets of "Fast at any size" hold at 100,000 books, timed in the application's window, and those that can be are checked at 10,000 books by the workflow. Three parts, in the order they are felt; the sessions (20 to 28) are in the [audit](AUDIT.md).

1. **Timed in the window** (session 20, **done** 2026-12-08). The application built for release, started on the made-up libraries and driven through WebView2's debugging port: what a person sees is timed, before anything is changed. The same run is the "one run through the whole application" of each release from here on. The figures of 0.6.0 and after session 21, and the budgets of the window, are in "Fast at any size".
2. **Felt at any size** (sessions 21 and 22). The start: the frame at once, the page's head before the library has come, one language loaded and not seventeen, the pages loaded when asked for. The Rust side's small costs: one book added reads its own folders, the filters' lists, an index that cannot be opened made again. These serve a library of 2,000 books as much as one of 100,000.
3. **The index answers, the window shows** (sessions 23 to 26). The index gains columns and a key of order; one question takes the words, the filters and the order, and answers the numbers of the books in order; the wall and the table ask for the lines they draw; the Series and Authors pages ask a question of their own; what is sent whole today becomes "ask again". Everything version 0.8 adds (a home page, the wall grouped, several books edited) is written on this, which is why it comes first.

Then the budgets in the workflow (27, **done** 2026-12-10) and the release (28, **done** 2026-12-11: the run made both ways, the update from 0.6.0 tried on copies, then the tag `v0.7.0` and the files of the build the maintainer tried put on armarius.app). What 0.7.0 leaves: the first reading of the folder at 100,000 books (12.2 minutes, budget 4 minutes), one letter typed on the line (246 ms, budget 250 ms), the progress of the first opening after an update shown for a third of its time. Beside the sessions, what the maintainer finds while using Armarius is put right as it comes, as in 0.6; a new field of work is not opened.

### Version 0.8: everyday gestures

What is done every week takes one gesture, and can be taken back. Done when a library can be kept with Armarius alone: several books edited at once, Ctrl+Z on any page, the wall grouped, a page of tags, a home page, two books made one, the folders renamed. Four parts; the sessions (29 to 41, and L) are in the [audit](AUDIT.md).

1. **The ground** (sessions 29 to 32, together). What the window says wrongly at each start; the first reading of the folder, 12.2 minutes at 100,000 books for a budget of 4, and its progress said to the end; sizes, roundings and type from a few named values; the Library page out of `App.tsx`. The new pages are drawn once, on this.
2. **Taken back, then done to many** (33 and 34). Ctrl+Z first, so that an edit of 300 books is one gesture one key takes back.
3. **Seen another way** (35 to 37). The Library's head on one line, then the wall grouped; a page of tags; a home page.
4. **Files and folders** (38 and 39). The books chosen sent, converted, dragged; two books made one, a format attached, every folder renamed.

Then the run that makes the gestures (40, **done** 2026-12-13: three faults found, settled before the version as the maintainer chose) and the release, with the call for testers (41, **published** 2026-12-15: the run made both ways, the update from 0.7.0 tried on copies, the call written for the maintainer to send). Every session from 29 to 40 was made before the version: it is published once, as the whole plan has it. Linux is built beside it (L), so that what breaks there is known before 1.0. What 0.8.0 leaves: one letter typed at 100,000 books (291 ms, budget 250 ms: does not hold); the program's memory at 100,000 books (some 400 MB once open, 25 MB for 0.7.0); a cover dragged onto a shelf or the e-reader in the application's window (the right-click menu does it); the first reading of the folder (7 minutes at 100,000 books, budget 4; the wall shown in 2.1 to 2.4), and the reading after an update 47 s longer than it; a folder calibre numbered loses its number at an edit, until Ctrl+Z.

### Version 0.8.1: memory, and the drag

Before 0.9, from what 0.8.0 leaves and what the testers say first. **The program's memory**: why it holds some 400 MB once open at 100,000 books, when one start on another data folder held 38 MB, and why the system's allocator made the thumbnails twice as slow there (the journal, "Version 0.8.0", the allocator's hour); then the first reading's thumbnails. **The drag in the window**: a drag of the window's own, made with the pointer's events, since Tauri takes the window's drops for the files dragged from the Explorer. **One letter typed at 100,000 books** under 250 ms again. **Two faults the maintainer found on 0.8.0** (the journal, "Version 0.8.0", its last point): the link to attach a file to a book is not seen on the book's page, and a file refused there (a picture dropped) is said at the top of the page, out of sight when it is scrolled. Once published, the list of the audit (section 41, "What to try once 0.8.1 is published"). Then 0.9.

### macOS and Linux

- macOS: the release workflow builds one application for Apple silicon and Intel, its disk image and the updater's archive (2026-12-04, see the journal); the Rust is tested on a Mac at every push to `main` (since 2026-12-10, not on pull requests: GitHub's Macs were too often missing). Signed with Alder'Hand's Developer ID and notarized by Apple since 2026-12-05 (version 0.5.0). Left: a first tester on a real Mac; an update from one version to the next. Version 0.5.1 (2026-12-07) was for Windows alone; version 0.6.0 brings the Mac application again, and 0.5.0 to 0.6.0 is the first update a Mac will make. Version 0.7.0's tag builds the Mac application too; its update from 0.6.0 makes the index again (some 3 minutes at 100,000 books on Windows), not tried on a Mac.
- Linux: an AppImage and a `.deb` built the same way, each with its updater signature.
- The cover engine on both (ncnn's macOS and Linux libraries beside the program).
- To try on each: a library opened in place, organizing, reading, converting, a reader plugged in and ejected, "Open with", the secure store, an update from one version to the next. The interface on WebKit, which is not the engine it was drawn on.

### The index does the searching

Everything under "Finding" stands on this.

- Ordering is done in the index too. (Searching and filtering are, since 2026-12-02: the details are in columns and a full-text table, SQLite FTS5. The order is still the window's, which knows each language's alphabet.) Once the index orders, the window orders nothing: two orders cannot differ. Since session 23 (2026-12-08, see the journal: "Columns and a key of order") the index can: each thing a list is ordered on is a column, with a key of order made in Rust (ICU4X) as the window's `Intl.Collator` compares, the same order on a thousand names in the 17 languages, and each order walks an index (every number of 100,000 books in order in 6 to 7 ms). Since session 24 (2026-12-09, see the journal: "One question, the numbers in order") one question answers the numbers of the books found, in any of these orders, in the language each question names, 36 ms at most at 100,000 books; the window asks it from session 25.
- The window receives the numbers of the books in order (some 400 KB at 100,000 books; a search already answers numbers alone), asks for the lines of the books it draws, and is told what changed; not the whole library at each change.
- What stands in the way (see the audit): since session 25 (2026-12-09) the wall and the table draw the numbers the index answers and ask the lines of what they show, and since session 26 (2026-12-10) the window holds no book but those it draws: `get_library` sends a count, every column of the table is an order of the index, and the Series and Authors pages, a series', an author's and a cycle's page, the E-readers' page and the choosing in "To organize" each ask their own question. The filter by e-reader is asked in SQL since session 23.
- The folder is watched (done 2026-12-06, see the journal: "The folder watched"): a book added, changed or removed from outside (put back from the recycle bin, moved by hand, a sync tool) shows within a few seconds without "Read the library again". To try in the application's window on the maintainer's library: books put back from the recycle bin, a folder moved out and back, a synced folder (OneDrive, Dropbox, Syncthing), a network share, a disk unplugged; on a Mac.

### Getting around

- Back and forward, the keyboard, the palette and the right-click menu (done 2026-12-02, joined to "Finding" on 2026-12-03, checked in a browser) tried in the application's own window: Alt+Left, the mouse's side buttons and the menu key above all.

### Finding

Done on 2026-12-02 (see the journal): every field searched, by field for those who want it, a wrong letter forgiven; filters that add up; shelves made by hand and smart shelves, kept with the library.

- To try in the application's window on a real library: the first start after the update reads every card once more, to fill the search. Since 2026-12-03 the window no longer waits for it, one reading is made however many ask, and one that fails leaves the books the index had (see the journal); its progress and its failure are shown since "Fast in the window" (2026-12-03), tried with a stand-in only.

### The first opening, and what Armarius says

- The first screen offers a bookcase to choose, not only the plain light theme.

### Simpler

- Settings is one long page that opens on some thirty swatches: a list of its parts; "Soon" removed; importing a theme and "Make your own with your AI" under "Advanced"; each e-reader's colour on the E-readers page; Hardcover and the Google Books key together as "Sources".
- A book's page: six buttons of the same weight, then six lines about the cover engine. "Read" and "Mark as read" first, the rest in a menu, the engine explained when it is asked for.
- In the code: one helper for what some sixty commands repeat in `lib.rs`.

### Seen and reached by everyone

- A name on every button; arrows in the grids; the focus follows the page and stays inside a page laid over another.
- The system's own settings are followed (`prefers-contrast`, forced colours), beside the switch in Settings.
- On a wallpaper every text stands on a label, the line under the title and the notices included. On a wood too: in the column of the oak bookcase the counts and the small lines are hard to read on the grain.
- A little movement, a cover under the pointer and one page giving way to another, off when the system asks for less.
- The other pages held to the Series page, the one that looks finished: one size of card, one line of facts. A book's page above all (six buttons alike, wide empty panels).
- (0.8) The menu's entries all have an icon, or none (one of nine has one today).
- The titles' typeface: the stylesheet asks for Literata, which is loaded inside the reader only, so the window's titles are in Georgia. To ship it to the window too, or to ask for Georgia by name.
- Narrow windows: the table, the Series page, a column that folds. At 820 wide the table's title, author and series are one letter each; to look at the smallest size the window allows (900).
- Thumbnails sharp at the largest covers and on dense screens (two sizes instead of one).

### Before it is called 1.0

- **Other people.** One person uses Armarius every day and one has a Mac. Some ten testers whose libraries are unlike the maintainer's (see "How the work is ordered", 3), from version 0.8 on and not at 1.0: each fault real use found so far, no reading and no test had found.
- **One run through the whole application** at each release, made by the run of version 0.7 ("Timed in the window"): every page opened, a book added, organized, read, converted, sent. Since 2026-12-08 the pages are opened and a picture kept of each (`scripts/window-run.mjs pages`); the rest is by hand.
- **A guide**, a few pages on the website: the first library, coming from calibre, an e-reader, what the folder holds. "What is new", shown once after an update.
- **Coming from calibre**: custom columns other than a series are not read (`calibre.rs`). The first opening says which ones a library has, and that they stay untouched in calibre's own file ("Fields of one's own" is after 1.0).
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
- Footnotes shown in place; a dictionary; a scrolled view; margins, line spacing and justification; a typeface of one's own; real full screen.
- A book stays open when one goes to another tab and comes back.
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

- **The bookcase**: the woods drawn again; a painted back with the relief and the sheen of paint; one light for the whole bookcase (from the upper left today; to decide: from the left, or from behind the reader) and every shadow checked against it; the two uprights kept on every page and the shelves on the Library page only, every width checked so that nothing runs over the wood.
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
