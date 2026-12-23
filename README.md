# Armarius

A well-ordered digital library: accurate, sourced metadata, series in reading order, missing books and new releases, high-resolution covers. Nothing is written without your approval.

> Early access, on Windows and macOS; on Linux, a trial from version 0.9.2 on. Website: [armarius.app](https://armarius.app).

## Principles

- **Nothing is written without your consent**: every change is proposed with its source, then backed up and verified.
- **No server**: your library is a folder that you put wherever you like (your disk, Google Drive, Dropbox, iCloud, OneDrive, Syncthing, or your own server).
- **Simple by default, deeply configurable** for those who want it.
- **No AI needed**: everything works without it. If you already use an AI assistant that runs on your computer, a connector (MCP), off until you turn it on, lets it read your library; it cannot write in it.
- **Multilingual**: 17 interface languages, including right-to-left Arabic and Hebrew; metadata sources chosen by the language of each book (for books in French, the catalogue of the Bibliothèque nationale de France).
- **Free software**: GPL v3.

## What works today

- Your library is the folder your books are already in, whatever program kept it until now: you can try Armarius on the library you have. At the first opening Armarius asks which folder it is in, says what it found there, lists the books and takes the folder as it is: nothing is copied, nothing is deleted. It then offers to organize the library (clean details for each book, proposed and never written without approval). A library kept by another program keeps every file where it was and each book gets a small card (`book.json`) next to it; a folder of loose book files gets one folder per book. The other program is not needed afterwards.
- The library is a plain folder: one sub-folder per book (the file, the cover and its card). No database in the folder, so it can live in a synced folder (Google Drive, Dropbox, OneDrive, iCloud Drive…); each device keeps its own index, rebuilt from the folder.
- A large library as quick as a small one: the index searches, orders and counts, and the window asks only for the books it shows. On a made-up library of 100,000 books, on a Windows laptop: the first covers 0.6 s after the start, a book marked read shows its mark in 0.07 s, the wall and the table scroll with the screen, and the window holds 45 MB of memory (with version 0.6: 2.1 s, 0.38 s and 324 MB). The first reading of a folder of 100,000 books takes 7 minutes, the wall shown after 2 and the covers made after it (14 to 16 minutes with version 0.7); the update from 0.7 keeps the index and the covers as they are, with nothing to read again.
- Cover wall, sorting, and the wall grouped by series, author, tag or year, each group's head kept at the top while its books scroll; an Authors page (each author with a few covers) beside the Series page, and a Tags page where a tag is renamed, or two made one.
- A home page: the books being read and how far, those added lately, the new volumes of your series, the books to organize. Armarius opens on it while a book is being read, on the Library otherwise (Settings › Opening page).
- Search in every field (title, author, series, tags, publisher, ISBN, summary, format), by field for those who want it (`tag:`, `author:`, `rating:4+`, `read:no`, `year:1980..1999`…), forgiving a wrong letter. Filters that add up: tags, format, rating, year, date added, publisher, e-reader. Shelves made by hand, and smart shelves that keep a search and fill by themselves; they are kept in the library folder.
- The library as a table too: columns to show or hide, any column to sort on. The series and the cycle each have their name and their number in separate columns.
- Everyday gestures: several books chosen at once (Ctrl or Shift with a click, Ctrl+A) and marked read, organized, removed, sent to the e-reader or converted together; several books edited at once (E): tags added and taken away, a series numbered from a start, the authors, the language, the publisher, the rating, with one line saying what will change on how many books before anything is written. Ctrl+Z takes back the last gesture on any page (a card edited, books marked read, removed, put on a shelf, a tag renamed, two books made one), Ctrl+Shift+Z does it again; the last fifty are kept on the computer. Two copies of one book made one, the formats of both kept; another file attached to a book as a format; every folder of the library renamed Author/Title, with what it would do shown first. A right-click menu on a book, a series, an author; the keyboard on the wall and in the table (arrows, Enter, Delete, Ctrl+F, and Ctrl+K for a palette of every page and action); back and forward (Alt+Left, the mouse's side buttons), each page found again as it was left.
- Series list and series page, with the cycles a former catalogue kept in a column of its own (such as `#cycle`).
- Book language detection and a registry of metadata sources per language.
- Missing books and new releases: missing volumes in their place in each series, "New releases" and "Coming soon", checked in the background from Hardcover (optional sign-in or key), else ISFDB (science fiction, fantasy, horror) and Wikidata, which need no account.
- Where to buy a missing book: links to several stores, with the ones that sell it DRM-free marked when the publisher's policy is known.
- Adding books: files or folders picked in a dialog or dropped onto the window are moved into the library, each to its own folder (the copy is checked before the original is sent to the recycle bin; for a whole folder Armarius says how many books it found and asks first; a book on an e-reader stays on it), with a card filled from the file (title, authors, series, language, summary, ISBN and cover for EPUB; the file name for other formats). A file already in the library is not added twice. A library can also be started empty, or opened from a folder made on another device.
- A page for each book: its details and summary, where each value comes from, editing by hand, a new cover found online (Apple Books, Open Library, Google Books, Hardcover) or taken from an image, a small cover enlarged four times and sharpened on your own computer (with the compact Real-ESRGAN model run by ncnn, both shipped with Armarius on Windows: on the graphics card when there is one, on the processor otherwise), undoing the last change, showing its folder, and removing it from the library (to the recycle bin, or to a bin of the library's own where the disk has none: a network share, a USB disk). The author's name, the series and the cycle open the list of their books.
- E-readers plugged in by USB and seen as a disk: Kobo (with its model and whether its software is current), Kindle, tolino, PocketBook and Vivlio, Nook, Sony, Bookeen, Onyx Boox, and any other reader or USB disk once its brand is given. Armarius reads what the reader already holds, whoever put it there (its own books, and those another program sent), marks as read in the library the books finished on a Kobo, lists the books the library has changed since and brings them up to date (on a Kobo through the reader's own database, so that what was read there is kept; elsewhere by replacing the copy in place), shows an author's or a series' books side by side (library and reader), sends books in the best format the reader opens, and ejects the reader. The library remembers what each reader held: a coloured dot on a cover says which reader has the book, even unplugged.
- E-readers that speak MTP instead of showing up as a disk (recent Kindles, Onyx Boox, the latest Nook, Supernote): sending, the list of what they hold, removing a book. A phone or a tablet is only used once you say so. A Kindle gets the cover pictures and the page numbers of the books sent by USB. Tried on an Android phone so far; see the roadmap for the readers still to try.
- E-readers written to by mail: a reader that has an address of its own (a Kindle's `@kindle.com`, a PocketBook's) is sent books without its cable, from your own mail account, one message a book. "Send to…" lists it beside the readers plugged in; a book in a format it does not take that way is converted first, once you said so, and one file can be chosen by hand on the book's page. The account is set up in Settings › E-readers, its password kept in your system's secure store. Not with Outlook.com or Hotmail yet, which take no password from a program. Tried on a mail server of our own so far, not on a real account nor a real Kindle.
- Design (Settings): light, dark or the system's theme, a terminal, four themes ready made (a light terminal, a neon city, a grid of light, a grimoire), or a bookcase of your own (a wood, a metal or a paper for the column; leather, paint or wallpaper for the back), themes to import, an accent colour, evening reading, the size of the covers and of the interface, a colour and an owner for each e-reader. Seven print-book typefaces for reading.
- The library narrowed to the books in one language.
- An assistant connected (Settings › Assistant, off until turned on; not in a published version yet): one that can start a program on your computer (MCP: Claude Desktop, Claude Code, ChatGPT's desktop application and Codex, Gemini CLI, Grok Build, LM Studio, Jan…; Claude Desktop opens one file made by Armarius) finds books in your library, reads their cards and, to check that a file is the right book, its first lines; if you allow it, it has the sources asked about books to organize and proposes details, each with its reason, for you to accept or not. It writes nothing in your library. What it may do is chosen by switches, each thing it asks is listed, and one button stops it all. Tried with a client of our own so far, not yet in those assistants. It also makes themes and arranges the window (the covers, the columns, the order of the books), if you allow it: it tries one in your window, on a page of made-up books, sees a picture of it (on Windows), and you keep it or drop it.
- Updates: Armarius looks for a new version when it starts and installs it on request, without downloading the installer again (switched on with the first published release).
- "To organize": the metadata engine of the reference scripts, ported and checked against them, with a review page (current and proposed values, source of each change, cover choice). Validated choices are written into the books' cards on request; the earlier card and cover are kept, and each change can be undone. Armarius asks the sources itself (ISFDB, Apple Books, Open Library, Google Books, Wikipedia, Hardcover and the book's own text) about the books you choose in your library; a batch prepared by the scripts can still be opened.
- Books in another language than English are organized in their own language: Apple's store, Google Books and Open Library editions in that language, and for books in French the catalogue of the Bibliothèque nationale de France (the edition's title, the series under its French name, the original title of a translation, the publisher's summary). A translated book keeps its title, series name and summary in its language; the English sources still give the date of first publication.
- Reading books inside Armarius, on a page made to look like e-ink; converting books between formats (EPUB, KEPUB, AZW3, MOBI, PDF and more) with Armarius's own engine; enlarging and sharpening small covers on your own computer.
- What Armarius says: what happened is kept in one list of messages (a failure is said, and the ones before stay within reach), and what is being done in the background (the folder read, books added, covers, the watch of new releases, a sending to an e-reader, a conversion) has one place, with how far it is and a Stop where there is one. A journal of faults is kept on your computer and never sent; you can copy it into a message.
- The folder looked after: it is watched, so a book added, changed or removed from outside shows by itself; "My library" in Settings shows what a reading of the folder found that is no book (the copies a sync tool leaves after a conflict, with the two cards compared field by field; files left half written; a book's folder left with no card), what can be done with each, what the library's own bin holds, and how many earlier versions of a card are kept.
- A problem or an idea: Settings opens a message to contact@armarius.app in your mail program, with the version of Armarius already written. You send it, or not: Armarius does not send it itself.

See the [roadmap](docs/ROADMAP.md) for what comes next, the [journal](docs/JOURNAL.md) for what was done and why, and [why Tauri and Rust](docs/TECH-CHOICES.md) for how it is built.

## Development

Requirements: [Node.js](https://nodejs.org) and [pnpm](https://pnpm.io), [Rust](https://rustup.rs), on Windows the Visual Studio C++ build tools, and on Linux WebKitGTK and a few libraries (see the [Tauri prerequisites](https://tauri.app/start/prerequisites/)).

```sh
pnpm install
node scripts/fetch-engine.mjs   # the cover engine's library (once)
pnpm tauri dev      # run the app in development mode
pnpm tauri build    # build the installer
pnpm test           # run the tests
pnpm typecheck      # check the types
pnpm lint           # ESLint
pnpm format         # lay the interface out (Prettier); in src-tauri: cargo fmt
```

Stack: [Tauri 2](https://tauri.app), React and TypeScript, SQLite, [i18next](https://www.i18next.com).

To run the app on another data folder (tests, portable use), set `ARMARIUS_DATA_DIR`.

### Publishing a release

Releases are served from [armarius.app](https://armarius.app), where the app looks for updates (`/releases/latest.json`). Updates are signed: the public key goes in `plugins.updater.pubkey` of `src-tauri/tauri.conf.json`, the private key stays with the maintainer (by default `~/.tauri/armarius.key`, never in this repository).

The Windows and Mac versions are built on GitHub and code-signed there in the name of Alder'Hand, Armarius's publisher: the Windows installer with [Azure Artifact Signing](https://learn.microsoft.com/azure/artifact-signing/), the Mac application (one for Apple silicon and Intel) with Apple's Developer ID certificate, then notarized by Apple. The update signature is made on the maintainer's computer.

The release's notes are written first, once, in [`src/whatIsNew.json`](src/whatIsNew.json): three to eight lines in English and as many in French (and in any other language). The app shows them once after the update and in Settings › About; `publish` puts the English lines in `latest.json`. `prepare` and `publish` refuse a version that has none; `node scripts/release.mjs notes 0.2.1` shows them as they will be published.

```powershell
node scripts/release.mjs prepare 0.2.1
git commit -am "Release 0.2.1"
git tag v0.2.1
git push origin main v0.2.1
```

Pushing the tag starts the [release workflow](.github/workflows/release.yml): it builds and signs the Windows installer (kept as the artifact `Armarius-signed`) and the Mac application (`Armarius-macos`: the disk image and the archive the updater downloads). Only that workflow can sign, in the GitHub environment `release` (tags `v*` and the branch `main`): Azure trusts it without any stored password, and Apple's certificate and notarization key are secrets of that environment (the workflow's first lines name them). Started by hand on another branch, it signs nothing and keeps an installer and a Mac application to try, never to publish (`Armarius-windows-trial`, `Armarius-macos-trial`).

The environment asks for the maintainer's approval before each job that signs (`windows`, `macos`), and GitHub's Macs are often all taken: so the Mac is made in two halves. First the program is compiled outside the environment, with no secret and no approval, by up to four jobs (`macos-compile-1` to `-4`, Intel then Apple silicon then again, each started only when GitHub lent the one before no Mac). Then the job `macos` asks for the approval, on the kind of Mac that has just compiled the program, and makes, signs and notarizes the application from it without compiling again. So the Mac's approval comes when its program is ready, about an hour after the push, later than Windows'; coming back then, both can be approved at once. When GitHub lends no Mac at all, nothing has been approved for it: `publish` lays out Windows and Linux, and says which job to run again for the Mac (`gh run rerun <id> --job <job>`: the first compile, which asks for nothing until a program is there; or `macos`, which asks for the approval again). The whole is in [docs/AUDIT.md](docs/AUDIT.md), "The Mac when GitHub has none to lend".

When the run is green:

```powershell
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = "…"
node scripts/release.mjs publish 0.2.1
```

The script downloads the signed installer, the Mac application and the two files for Linux (with the [GitHub CLI](https://cli.github.com)), checks the installer's code signature (the Mac's was checked by the Mac that built it), signs them all for the updater and lays them out in the website's repository (`../armarius-site/releases/`, or `--site <path>`) with `latest.json` and `downloads.json`. A system built later joins a release already laid out: `publish 0.2.1 --only macos --run <id>`, with the number of the tag's own run once its jobs have been run again (a run started by hand is refused). It uploads and commits nothing. `node scripts/release.mjs 0.2.1` still builds everything locally, without code signing.

The same workflow builds Linux (`Armarius-linux`: an AppImage and a `.deb`, for x86-64), starts each on another Ubuntu and keeps a picture of its first page (`Armarius-linux-first-page`), with what a book opened from the desktop gives. Started by hand, it also updates an older Armarius made for the trial, and starts the AppImage on Debian, Fedora and openSUSE. That part needs no secret: it can be started by hand on any branch (Actions → Release → Run workflow, `linux`). Linux is a trial, laid out by `publish` with the two others since version 0.9.2.

A release for Windows alone: name its tag in the condition of the job `macos-compile-1` of the workflow before tagging, so that the tag builds no Mac application, then `publish 0.2.1 --only windows`. The website keeps offering the Mac application of the release before, with its own version (`downloads.json`). `latest.json` says nothing for a Mac: an Armarius on a Mac is told of no new version at start, and "Check for updates" in its settings answers that the search failed, until a release brings a Mac application again.

## Privacy

Armarius has no account, no analytics and no server of its own: your library stays in your folder. It connects to other systems only for what follows.

- **When it starts**: it asks [armarius.app](https://armarius.app) whether a new version exists (nothing is downloaded until you say so), and, if your library has series, checks for their new releases at [Hardcover](https://hardcover.app) (when you have signed in or given a key), [ISFDB](https://www.isfdb.org) or [Wikidata](https://www.wikidata.org), sending the names of those series (and, to ISFDB, of their authors).
- **When a Kobo's books are shown**: it asks Kobo's own server (api.kobobooks.com) whether newer software exists for that reader, sending its model, its reseller's code and the version of its software (not its serial number).
- **When you ask for it**: looking up a book's details or cover sends its title, authors or ISBN to the sources you use (ISFDB, Apple Books, Open Library, Google Books, Wikipedia, Hardcover, and the Bibliothèque nationale de France for books in French); the covers they propose are shown from where they keep them (Apple, Open Library and archive.org, Google, Hardcover), and the one you choose is downloaded from there; "Where to buy" asks Apple Books for a missing book's price; the engine that sharpens covers, where Armarius does not ship it, is downloaded once from its authors' page on [GitHub](https://github.com/xinntao/Real-ESRGAN) and checked before it is used; a store link opens in your browser; "Write a message" opens your own mail program, and nothing leaves until you send it.
- **When you send a book by mail**, and only once you have set up a mail account in Settings: the message, with the book's file, its title and its first author, goes from your computer to your own mail provider, signed in with your address and your password over an encrypted connection, and your provider carries it to the address you gave the e-reader (Amazon, for a Kindle). It does not go through a server of ours. Setting up the account sends one short message from your address to itself, to try it. With no account set up, Armarius sends no mail.
- **When an assistant is connected**, and only while the connector is on (Settings › Assistant; it is off until you turn it on): Armarius itself sends nothing. It answers the assistant's program on your computer, through a way in that only your own user account can open and no web page can reach. But what the assistant reads goes where your conversations with it go: **to its maker** (Anthropic for Claude, OpenAI for ChatGPT, Google for Gemini…), under that maker's privacy policy, unless the model runs on your computer. It can read the books' cards (title, authors, series, tags, publisher, identifiers such as an ISBN, languages, summary, your rating, the files' names, formats and sizes, where each value comes from, and the dates: published, added, organized, last changed), search the library as the search box does (so also by what you have read, by rating and by date), and the first lines of a book's text, forty at most; these last have a switch of their own. With "Organize books" turned on (it is off until you do), it also has the sources above asked about the books it chooses, as you would yourself, but under words of its choosing (a title, authors, the name of a series; an address is refused, and the askings are counted), and reads what they answered and your own rules. With "Themes" or "Arrange the window" turned on (both are off until you do), it reads how your window is set, and sees pictures of made-up books, never of yours. It cannot read the rest of a book, where your library is, your passwords or your keys. The assistant's own program may keep what it read. Settings lists what was asked in the day.
- **What an assistant can be made to do**: the words of a book or of its card may be written to steer the assistant that reads them. Armarius tells it, in each answer, which words were written by others, and lets it write nothing in your library; but it cannot prevent an assistant from believing them. One that has other tools (the web, your files, a terminal) can then be led to use them, or to send elsewhere what it read here. For a library you did not make yourself, turn "Read a book's first lines" off, and look at what the assistant asks to do. Any program running under your account can connect as an assistant does, and gives the name it likes: Settings shows the name it says.
- **Never**: a book you read asks nothing of the internet. A picture, a style sheet or a typeface its pages name elsewhere is not fetched (so a few books show a picture less); the pictures the book holds are shown. Armarius's window itself shows pictures from no other address than the covers' sources above.

Each of these services has its own privacy policy. The website [armarius.app](https://armarius.app) sets no cookies and only counts downloads.

## Translations

Interface texts live in `src/locales/<language>.json`, with English (`en.json`) as the reference. The tests check that every language has every text, every plural form its grammar needs and the same placeholders as English. The first translations were machine-assisted and need review by native speakers: corrections are very welcome.

## License

[GNU GPL v3 or later](LICENSE).

The typefaces offered for reading books (EB Garamond, Libre Baskerville, Libre Caslon Text, Crimson Pro, Source Serif 4, Literata, Atkinson Hyperlegible Next) are shipped with Armarius under the [SIL Open Font License 1.1](https://openfontlicense.org/), from their `@fontsource` packages, which carry each licence.

"Armarius" is a trademark of its maintainer: the license covers the code, not the name. A fork must be published under another name (see [TRADEMARKS.md](TRADEMARKS.md)).
