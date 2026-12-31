# The market

The programs that keep a library of e-books, ranked by how much they are used, with what each does better than Armarius and what Armarius does that they do not. What Armarius does today is in the [README](../README.md); what it will do is in the [roadmap](ROADMAP.md).

Made on 2026-12-28, against Armarius 0.9.3 (published on 2026-12-22; this page said "not yet" until 2026-12-31).

## How this was checked

- **Counted on 2026-12-28**: the stars, the last version and the licence of each project, asked of GitHub; the downloads of each server's image, asked of Docker Hub; calibre's installs, read on its own page of usage.
- **Read on 2026-12-28**: each project's own page of presentation (its README, or its website for calibre, Citadel and Alfa). What a program does is taken from what it says of itself. None was installed and tried for this audit.
- **Not checked**: the speed of any of them, and anything about the store applications (Kindle, Apple Books, Kobo, Google Play Books), which publish no figures. What is said of them, and a few points marked "from memory", come from general knowledge.
- **What the figures are worth.** Only calibre publishes how many people use it. Stars on GitHub count developers who noticed a project, not readers who use it: a reading application for phones gathers them faster than a desktop tool. Docker's downloads count machines fetching an image again at each update, so an image rebuilt every week climbs without a single new user (LazyLibrarian's shows 243 million downloads for a repository of 306 stars). They are given for the order of size only.

## The field, in four families

1. **The stores' own applications** (Kindle, Apple Books, Kobo, Google Play Books). Most people who read e-books never leave them. They keep what was bought there, in step on every device, and little else. They are not ranked below: they publish no figures, and they do not keep a folder of files.
2. **Desktop library managers**: calibre, and around it Citadel, Alfa and a handful of very young projects. This is where Armarius stands.
3. **Reading applications that keep a shelf** (Koodo Reader, Readest, Thorium): made to read, on every device, with a library that orders and searches but does little for the details of the books.
4. **Servers one hosts oneself** (Calibre-Web, Calibre-Web Automated, Kavita, Komga, BookOrbit, Grimmory, Stump): a library reached from a browser, for several people, installed with Docker on a machine that stays on. Their users are people who run a server at home.

## Ranked by popularity

calibre first, as the only one whose users are counted, and far ahead; the others by their stars on GitHub.

| # | Program | Family | Figures (2026-12-28) | Last version | Licence |
| --- | --- | --- | --- | --- | --- |
| 1 | **calibre** | desktop manager | 2,861,660 active installs in 60 days; 26,889 stars | 9.21.0, 2026-12-18 | GPL v3 |
| 2 | **Koodo Reader** | reader with a shelf | 29,318 stars | 2.5.1, 2026-12-23 | AGPL v3 |
| 3 | **Readest** | reader with a shelf | 27,865 stars | 0.12.26, 2026-11-26 | AGPL v3 |
| 4 | **Calibre-Web** | server | 18,755 stars; 204 M downloads (linuxserver image) | last change 2026-12-13 | GPL v3 |
| 5 | **Kavita** | server, comics first | 12,408 stars; 14.9 M downloads | 0.9.2, 2026-12-17 | GPL v3 |
| 6 | **BookOrbit** (BookLore's successor) | server | 9,087 stars, begun 2026-05 | active | AGPL v3 |
| 7 | **Komga** | server, comics first | 6,967 stars; 49 M downloads | last change 2026-12-23 | MIT |
| 8 | **Calibre-Web Automated** | server | 6,845 stars; 11.7 M downloads | 4.0.8, 2026-09-28 | GPL v3 |
| 9 | **Grimmory** (BookLore's fork) | server | 5,120 stars, begun 2026-03; 3.7 M downloads | 3.7.0, 2026-12-20 | AGPL v3 |
| 10 | **Thorium Reader** | reader with a shelf | 3,010 stars | active | BSD |
| 11 | **Stump** | server, comics first | 2,840 stars; 1.2 M downloads | active | MIT |
| 12 | **Citadel** | desktop manager | 1,341 stars | 0.9.2, 2026-12-28 (its website still offers 0.7.1) | MIT |
| — | **Alfa eBooks Manager** | desktop manager, Windows, paid | no public figure; sold since 2007 | 10 | proprietary, 29.95 to 69.95 $ once |
| — | **Adobe Digital Editions** | reader for borrowed books | no public figure | — | proprietary, free |
| — | **Armarius** | desktop manager | 0 stars; early access, not announced | 0.9.3, 2026-12-22 | GPL v3 |

Three things the table shows:

- **calibre has no rival of its size.** Among programs that keep a folder of books on a computer, nothing else is within a factor of ten. France is its fifth country (6.4 % of installs, about 180,000), Spain its second, Germany its third.
- **The growth is elsewhere.** Koodo Reader and Readest passed calibre in stars with reading applications that run on a phone; the seven servers of the table together have more than twice calibre's stars. What these two families share is that the library is reached from every device.
- **"calibre, made pleasant" is getting crowded.** Citadel has the same promise as Armarius and the same tools (Tauri and Rust); Alfa was rebuilt this year (version 10); and a search of GitHub on 2026-12-28 finds half a dozen desktop managers begun between May and December 2026 (xcalibre, saga, magnitide, shelf, ebook-manager, Bindery), two of them "compatible with calibre libraries", none above 5 stars yet. BookLore's story, in the same year, shows how fast a project in this field can rise and split: after a dispute with its maintainer, former contributors forked it as Grimmory in March 2026, and BookLore itself now points to a successor, BookOrbit.

Left out, and why: KOReader (32,111 stars; it runs on the e-reader itself and keeps no library), Audiobookshelf (15,486; audiobooks first), Foliate (8,949) and Librum (5,323) (readers, neither changed since April 2026), Anx Reader (9,552; a reader for phones), Legado (47,469; web novels, in Chinese), Zotero (16,329; research papers), Sigil (an editor), Readarr (closed on 2025-06-27) with LazyLibrarian, Shelfmark and Chaptarr (they fetch books, which Armarius will not do), and Goodreads, StoryGraph, Hardcover and Babelio (they keep what one has read, not the files).

## What they do better than us

### The same things, said by theme

Most of these are on the roadmap; the version is given where it is.

1. **The library on every device.** Koodo Reader, Readest and BookOrbit have applications for iPhone and Android; every server is read in a browser. Armarius runs on a computer only (roadmap: version 2).
2. **E-readers without the cable.** Calibre-Web, Calibre-Web Automated, Kavita, Komga, BookOrbit and Grimmory answer a Kobo as its own store does, so that books and progress pass over Wi-Fi; most also keep KOReader's progress and offer an OPDS catalogue. calibre has its own wireless connection and content server. Armarius has the cable, MTP and mail (roadmap: version 2).
3. **Reading itself.** Highlights, notes, search inside a book, a dictionary, reading aloud, translation: Koodo Reader and Readest have all of it, calibre and Thorium most of it. Armarius's reader turns pages and keeps the place (roadmap: version 1.x).
4. **Several people.** Every server gives each person their own progress, shelves and rights, with age limits in Kavita and Komga. Armarius is for one reader (roadmap: version 2).
5. **Proof.** calibre has been used since 2006 (from memory), on nearly every e-reader sold. Armarius has been tried on one Kobo and one Android phone, on the maintainer's library, with translations not yet reviewed by native speakers and Linux as a trial. This is the widest gap, and the roadmap cannot close it by writing code.
6. **Extending it.** calibre has hundreds of plugins and fields of one's own (custom columns); Koodo Reader has more than fifty plugins. Armarius has themes, and fields of one's own after 1.0.
7. **Books that file themselves.** Calibre-Web Automated, BookOrbit and Grimmory watch a folder: a file dropped there is recognised and given its details. Calibre-Web Automated goes on to convert it and mail it to the e-reader, with no gesture. Armarius has the gesture of adding; the watched folder is after 1.0.
8. **A reading life.** Statistics, goals and streaks (BookOrbit, Calibre-Web Automated, Koodo Reader); notes sent to Readwise, Notion or Obsidian (Koodo Reader, BookOrbit); Hardcover and StoryGraph kept in step (BookOrbit). Armarius brings in Babelio's export (roadmap: version 1.x).
9. **Comics, manga and audiobooks.** Kavita, Komga and Stump are made for comics (several ways of reading, webtoons in Kavita, reading lists in Kavita and Komga). BookOrbit, Grimmory and Alfa keep audiobooks with the books. Armarius reads a comic one page a screen and keeps no audiobook.
10. **Searching the text of every book.** calibre does it; Readest across a shelf. Armarius searches the cards (roadmap: version 1.x).
11. **Borrowed and locked books.** Thorium opens books lent by public libraries (LCP), Adobe Digital Editions those locked by Adobe, the stores' applications their own. Armarius opens none of them, and plans only to record that they are owned.

### One by one

**calibre.** Besides the above: conversion from and into far more formats, with settings for each; an editor for the inside of a book; news fetched and made into books; virtual libraries, a language of templates, catalogues; notes on authors, series and tags (7.0); a Kobo's KEPUB made by itself (8.0); a book discussed with an AI, if turned on (9.0); far more interface languages; a manual, a forum, and an answer to nearly every question already written somewhere. And since 9.0, a **Bookshelf view**: the books shown as paper books standing on shelves (see "What this changes for us").

**Koodo Reader.** A reader on Windows, macOS, Linux, Android, iOS and the web. The data kept in step by the program itself through a dozen storage services (OneDrive, Google Drive, Dropbox, iCloud, WebDAV, SFTP, S3…), where Armarius leaves it to the folder's own sync. Some thirty formats opened (DjVu, CHM, DOCX, comics). Text recognised in scanned pages. Notes out in five formats. A library that can be locked by a password.

**Readest.** The reader most cared for: two books side by side, an e-book read along with its audiobook, pages clipped from the web, books translated whole, screen readers supported on every system. In the App Store and on Flathub. It browses OPDS catalogues, calibre's included, and keeps KOReader's progress and notes.

**Calibre-Web and Calibre-Web Automated.** A calibre library in a browser, for several people, with a Kobo kept in step and a "magic link" to sign in from an e-reader. Calibre-Web Automated adds what runs by itself: a watched folder taking 27 formats, conversion on arrival, EPUBs repaired, duplicates looked for on a schedule, backups, statistics, Hardcover.

**Kavita, Komga, Stump.** Comics and manga first. Kavita keeps a Kobo's highlights; its paid part (Kavita+) brings details, reviews and recommendations from outside. Komga finds duplicate pages inside comics and has a REST API others build on.

**BookOrbit and Grimmory.** The most complete servers: e-books, PDFs, comics and audiobooks in one library, a Kobo and KOReader kept in step, a watched folder, Send to Kindle, several people with single sign-on. BookOrbit adds applications for iPhone, iPad, Apple Watch and Android, twelve sources of details, reading goals, an AI companion that can be turned on, and requests for books that it finds and downloads.

**Thorium Reader.** Accessibility for blind and partially sighted readers (NVDA, JAWS), borrowed books (LCP, from memory), catalogues browsed by OPDS, thirty languages. It does nothing for a book's details.

**Citadel.** The nearest to Armarius. It **writes calibre's own library**: calibre, Calibre-Web and every tool that reads `metadata.db` keep working on the same folder, both ways. Armarius takes a calibre library where it is, reads `metadata.db` without ever writing in it, and writes its own cards, which calibre does not read: a change made in Armarius does not show in calibre. Citadel also asks two national catalogues Armarius does not have yet (the Library of Congress and the Deutsche Nationalbibliothek, with K10plus), shares the library as an OPDS catalogue, runs as a server without its window, and is made for the Mac first (Linux too; for Windows, unsigned installers on GitHub, which its website does not offer yet). It does not read books and does not convert them, and says so: "convert in Calibre".

**Alfa eBooks Manager.** Paper books, e-books and audiobooks in one catalogue; the library opened on a phone over the home Wi-Fi; reading aloud in thirty languages; lists exchanged with Excel; nineteen years of customers. Windows only, paid.

**The stores' applications.** Buying, reading and keeping in step with no gesture at all, on a phone, and their locked books opened. Nothing else offers that, and it is what most readers compare everything with.

## What sets us apart

Each line says what Armarius does and who else does it, as far as their own pages say.

1. **Nothing is written without a yes, and every value says where it comes from.** Details are proposed beside the present ones, with the source of each; the earlier card and cover are kept; Ctrl+Z takes back the last fifty gestures on any page. calibre shows downloaded details for review but keeps no source per value and has no undo (from memory); the servers that file books by themselves write as they go.
2. **The library is a plain folder, with no database in it.** Each book has its folder and its card beside it, so the library lives in Google Drive, Dropbox, iCloud or Syncthing, and the copies a sync leaves after a conflict are put together field by field, those in doubt shown to the user. calibre's and Citadel's libraries hang on one database file, which calibre's own manual warns against keeping in a synced folder (from memory); every server needs a database and a machine that stays on.
3. **The folder you already have, as it is.** At the first opening nothing is copied and nothing is moved, whichever program kept the library. calibre copies each book into its own tree (from memory); Citadel, Calibre-Web and Calibre-Web Automated need a calibre library to begin with.
4. **Series that know what is missing.** Missing volumes in their place, new releases and "coming soon" watched in the background, and where to buy each, with the DRM-free stores marked. No program in the table names this among what it does. The tools that watch authors (Readarr, closed; LazyLibrarian; Chaptarr) do it to download the books.
5. **Details in the book's own language.** For a book in French, the catalogue of the Bibliothèque nationale de France, the series under its French name, the original title of a translation; Babelio's export for what was read. The others ask Google Books, Open Library, Amazon or Hardcover, in English first; calibre reaches national sources through plugins written by its users (from memory), Citadel through German and American catalogues.
6. **Speed that is measured.** 100,000 books: first covers 0.6 s after the start, 45 MB of memory, budgets checked at every change. Citadel and Alfa promise speed too; none publishes figures, and none was timed here, so this is a claim about Armarius, not yet a comparison.
7. **An e-reader that is remembered.** Which reader holds which book, shown even unplugged; what was finished on a Kobo marked read in the library; the books changed since listed and brought up to date through the Kobo's own database. calibre drives more devices, but needs a plugin for a Kobo's reading state and shows what a reader holds only while it is plugged in (both from memory).
8. **Covers made sharp on the computer.** A small cover enlarged four times by Real-ESRGAN, shipped with Armarius on Windows and downloaded once, when asked for, elsewhere. No program in the table names anything like it.
9. **A place one likes to open.** The bookcase with its woods, leathers and wallpapers, the themes, the page that looks like e-ink. The servers and readers offer light, dark and colours. calibre 9.0 now has shelves of its own (see below).
10. **An assistant that can read and cannot write.** Any assistant running on the computer, through a connector that is off until turned on, with switches for what it may do; the books it proposes are looked up in catalogues before they are shown. calibre 9.0, Koodo Reader and BookOrbit have AI features of their own, tied to a provider's key and made to discuss or summarise a book, not to organise a library.
11. **No account, no analytics, no server.** calibre counts its installs at each start, under a random number; Thorium has usage measurements, with settings; Readest's sync goes through an account (from memory). Armarius counts nothing but downloads on its website.
12. **Signed and notarized on Windows and on the Mac**, with signed updates. Citadel's Windows installer is not signed and says so.

## What this changes for us

Proposed, for the maintainer to weigh; nothing here is decided.

- **Look at calibre 9.0's Bookshelf view.** The roadmap said of the bookcase that "nothing else looks like it". The program with 2.8 million installs now shows books on shelves. **Seen side by side the same day** (the journal, "The bookcase beside calibre's"): Armarius's is much the handsomer, calibre's holds more books on a screen and groups them better. The roadmap's sentence is changed, and what was learnt is under "All along: making it yours".
- **Decide what to say about Citadel.** Same promise, same tools, 1,341 stars and a version published today. It keeps calibre's library and neither reads nor converts; Armarius leaves calibre's library behind and does both. A reader who wants to keep calibre beside will choose Citadel; one who wants to leave it has Armarius. The website does not say this yet.
- **The four gaps readers will name first**, by how many programs above already fill them: the library on a phone, the Kobo without its cable, highlights and notes in the reader, books that file themselves from a watched folder. The first two are in version 2, the third in 1.x, the fourth after 1.0. The watched folder is the smallest of the four and the one every recent server leads with.
- **What to lead with.** The three things nobody else in the table does: missing volumes and new releases, the library as a plain folder that survives a sync, and details in French from the BnF. France is calibre's fifth country, about 180,000 installs.
- **Proof before features.** The gap no session of code closes is that Armarius is used every day by one person, with one e-reader, and two testers have written back (2026-12-28). Testers with a Kindle, a Mac, comics and 20,000 books weigh more, for a reader choosing, than any line above.

## Sources

Read on 2026-12-28.

- calibre: [usage statistics](https://calibre-ebook.com/dynamic/calibre-usage), [new in 9.0](https://calibre-ebook.com/new-in/eighteen), [new in 8.0](https://calibre-ebook.com/new-in/seventeen), [new in 7.0](https://calibre-ebook.com/new-in/sixteen), [repository](https://github.com/kovidgoyal/calibre)
- [Koodo Reader](https://github.com/koodo-reader/koodo-reader), [Readest](https://github.com/readest/readest), [Thorium Reader](https://github.com/edrlab/thorium-reader)
- [Calibre-Web](https://github.com/janeczku/calibre-web), [Calibre-Web Automated](https://github.com/crocodilestick/Calibre-Web-Automated), [Kavita](https://github.com/Kareadita/Kavita), [Komga](https://github.com/gotson/komga), [Stump](https://github.com/stumpapp/stump)
- [BookLore](https://github.com/booklore-app/booklore), [BookOrbit](https://github.com/bookorbit/bookorbit), [Grimmory](https://github.com/grimmory-tools/grimmory); on the split: [ElfHosted, 2026-08-10](https://store.elfhosted.com/blog/2026/08/10/chaptarr-has-arrived-grimmory-steps-up-and-readarr-sails-away/), [Notebookcheck](https://www.notebookcheck.net/Booklore-The-Plex-of-self-hosted-e-book-libraries-sparks-licensing-controversy-and-community-backlash.1287933.0.html) (the accounts of its cause do not agree)
- Citadel: [website](https://citadel.page), [repository](https://github.com/everydaythingssoftware/citadel)
- Alfa eBooks Manager: [website](https://www.alfaebooks.com/), [prices](https://www.alfaebooks.com/buy)
- Docker Hub, the images `linuxserver/calibre-web`, `jvmilazz0/kavita`, `gotson/komga`, `crocodilestick/calibre-web-automated`, `grimmory/grimmory`, `aaronleopold/stump`, `linuxserver/lazylibrarian`
