# Librarian

A well-ordered digital library: accurate, sourced metadata, series in reading order, missing books and new releases, high-resolution covers. Nothing is written without your approval.

> Early development. Working name.

## Principles

- **Nothing is written without your consent**: every change is proposed with its source, then backed up and verified.
- **No server**: your library is a folder that you put wherever you like (your disk, Google Drive, Dropbox, iCloud, OneDrive, Syncthing, or your own server).
- **Simple by default, deeply configurable** for those who want it.
- **Built for AI**: an MCP connector (Claude Desktop) or an API key, your choice. It also works without AI.
- **Multilingual**: 17 interface languages, including right-to-left Arabic and Hebrew; metadata sources chosen by the language of each book.
- **Free software**: GPL v3.

## What works today

- Import of a calibre library, read-only: Librarian copies `metadata.db` and only ever reads its copy, then makes cover thumbnails (1,700 books in about 8 seconds, then about 1 second to refresh).
- Librarian's own library: a folder with one sub-folder per book (the file, the cover and a `book.json` card), created from the calibre library, which is only read. Every file is read back and compared with the original (1,700 books, 4 GB, in about a minute). No database in the folder, so it can live in a synced folder; each device keeps its own index, rebuilt from the folder.
- Cover wall, search (title, author, series, cycle), sorting.
- The library as a table too: columns to show or hide, any column to sort on. The series and the cycle each have their name and their number in separate columns.
- Series list and series page, with the cycles of a calibre custom series column (such as `#cycle`).
- Book language detection and a registry of metadata sources per language.
- Missing books and new releases: missing volumes in their place in each series, "New releases" and "Coming soon", checked in the background from Hardcover (optional personal key) or Wikidata.
- Where to buy a missing book: links to several stores, with the ones that sell it DRM-free marked when the publisher's policy is known.
- Adding books: files or folders picked in a dialog or dropped onto the window are copied into the library, each in its own folder, with a card filled from the file (title, authors, series, language, summary, ISBN and cover for EPUB; the file name for other formats). A file already in the library is not added twice. A library can also be started empty, or opened from a folder made on another device, without calibre.
- A page for each book: its details and summary, where each value comes from, editing by hand, a new cover from an image, undoing the last change, showing its folder, and removing it from the library (to the recycle bin).
- Sending books to an e-reader plugged in by USB and seen as a disk: Kobo, Kindle, tolino, PocketBook and Vivlio, Nook, Sony, Bookeen, Onyx Boox are recognised, and any other reader or USB disk can be used once its brand is given. Each book goes to the reader's books folder, in the best format that reader opens, as a copy that carries the library's title, authors, series and cover. The library's own files are never changed.
- Light or dark theme: the system's by default, with a button to choose.
- "To sort": the metadata engine of the reference scripts, ported and checked against them, with a review page (current and proposed values, source of each change, cover choice). Validated choices are written into the books' cards on request; the earlier card and cover are kept, and each change can be undone. Librarian asks the sources itself (ISFDB, Apple Books, Open Library, Google Books, Wikipedia, Hardcover and the book's own text) about the books you choose in your library; a batch prepared by the scripts can still be opened.

See the [roadmap](docs/ROADMAP.md) for what comes next.

## Development

Requirements: [Node.js](https://nodejs.org) and [pnpm](https://pnpm.io), [Rust](https://rustup.rs), and on Windows the Visual Studio C++ build tools (see the [Tauri prerequisites](https://tauri.app/start/prerequisites/)).

```sh
pnpm install
pnpm tauri dev      # run the app in development mode
pnpm tauri build    # build the installer
pnpm test           # run the tests
pnpm typecheck      # check the types
```

Stack: [Tauri 2](https://tauri.app), React and TypeScript, SQLite, [i18next](https://www.i18next.com).

To run the app on another data folder (tests, portable use), set `LIBRARIAN_DATA_DIR`.

## Translations

Interface texts live in `src/locales/<language>.json`, with English (`en.json`) as the reference. The tests check that every language has every text, every plural form its grammar needs and the same placeholders as English. The first translations were machine-assisted and need review by native speakers: corrections are very welcome.

## License

[GNU GPL v3 or later](LICENSE).
