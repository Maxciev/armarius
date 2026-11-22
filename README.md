# Librarian

A well-ordered digital library: accurate, sourced metadata, series in reading order, missing books and new releases, high-resolution covers. Nothing is written without your approval.

> Early development. Working name.

## Principles

- **Nothing is written without your consent**: every change is proposed with its source, then backed up and verified.
- **No server**: your library is a folder that you put wherever you like (your disk, Google Drive, Dropbox, iCloud, OneDrive, Syncthing, or your own server).
- **Simple by default, deeply configurable** for those who want it.
- **Built for AI**: an MCP connector (Claude Desktop) or an API key, your choice. It also works without AI.
- **Multilingual**: English, Simplified Chinese, Spanish, French, German, Italian and Russian to start with.
- **Free software**: GPL v3.

## What works today

- Import of a calibre library, read-only: Librarian copies `metadata.db` and only ever reads its copy, then makes cover thumbnails (1,700 books in about 8 seconds, then about 1 second to refresh).
- Cover wall, search (title, author, series, cycle), sorting.
- Series list and series page, with the cycles of a calibre custom series column (such as `#cycle`).

## Development

Requirements: [Node.js](https://nodejs.org) and [pnpm](https://pnpm.io), [Rust](https://rustup.rs), and on Windows the Visual Studio C++ build tools (see the [Tauri prerequisites](https://tauri.app/start/prerequisites/)).

```sh
pnpm install
pnpm tauri dev      # run the app in development mode
pnpm tauri build    # build the installer
```

Stack: [Tauri 2](https://tauri.app), React and TypeScript, SQLite, [i18next](https://www.i18next.com).

To run the app on another data folder (tests, portable use), set `LIBRARIAN_DATA_DIR`.

## Translations

Interface texts live in `src/locales/<language>.json`, with English (`en.json`) as the reference. The first translations were machine-assisted and need review by native speakers: corrections are very welcome.

## License

[GNU GPL v3 or later](LICENSE).
