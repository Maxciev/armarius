# After 1.0: six fields of work

On 2026-12-28 the features were set beside what other libraries do (the journal, "The features set beside other libraries"). The maintainer's word the same evening: Armarius is behind on too many things, and six fields are begun at once, each planned here and then built by sessions of its own. This page is what the six share, and the order they are built in. Each field has its page; what each session has to do is in the [audit](AUDIT.md), "The sessions of the six fields".

| Field | Its page | Its sessions |
|---|---|---|
| The reader: searching in a book, highlights, notes, bookmarks, footnotes in place, a dictionary, a scrolled view, reading aloud, comics on two pages and from right to left | [READER.md](READER.md) | RD0 to RD9 |
| The text of the whole library: a search without a connection, books found in others | [TEXT.md](TEXT.md) | TX1 to TX4 |
| Without the cable: an OPDS catalogue, the library in a browser, KOReader's progress, a Kobo's own sync | [NETWORK.md](NETWORK.md) | NW1 to NW6, NWR |
| Fields of one's own: calibre's custom columns taken in, fields the user adds, as columns and filters | [OWN-FIELDS.md](OWN-FIELDS.md) | OF1 to OF3 |
| A reading life: a rating at the end of a book, a list to read, statistics, goals, Goodreads, StoryGraph and Hardcover | [READING-LIFE.md](READING-LIFE.md) | RL1 to RL4 |
| Everywhere: a sync that merges, a family in one library, phones and tablets | [EVERYWHERE.md](EVERYWHERE.md) | EV1 to EV6 |

## What does not change

The roadmap's: nothing is written without the user's consent, the library is a plain folder, everything works without AI, no server of ours and no account, Armarius is free software. Each field says where it comes near one of them: the dictionary and Hardcover send a word or a mark to a service the user turned on; the home server gives the library to the house, behind a password, once turned on.

## What this does to version 1.0

"From here nothing new is drawn" was written for 1.0, and the check-list says 1.0 goes out from `main` "with all that has entered it and nothing more". These six are new fields, in `main` on the maintainer's word of 2026-12-28, as the mail account and the connector went in.

- **The branch `before-the-six-fields`** points at the last commit of `main` before any of them (`cdd9a5f`). If 1.0 is to go out without them, it is cut from there; if with them, from `main`, after their reviews. **Said by the maintainer on 2026-12-31: with them, from `main`** (line A9 of the [check-list](CHECKLIST-1.0.md)).
- **Nothing here is on until the user turns it on**, where it costs something or gives something away: the text's index, the dictionary, the home server, a Kobo's sync. What only adds a gesture (a highlight, a field, a day finished) is simply there.
- **No version holds the home server before session NWR has reviewed it**, nor a merge done without asking (EV1) before it was read by someone else.

## What the six share

### Where things are kept

A thing is kept where it is needed and nowhere else. What follows the library is a small file in its folder; what can be made again is on this computer.

| What | Where | Who writes it | Two versions of it |
|---|---|---|---|
| A book's own fields, the days finished | `book.json`, keys at its top (`fields`, `finished`) | any computer, through `Open::write` | put together field by field (EV1) |
| A book's highlights, notes, bookmarks | `<book's folder>/notes.json` | any computer | by each note's identity, the later change |
| The fields the library has | `.armarius/fields.json` | any computer | entry by entry |
| "To read" | `.armarius/shelves/to-read.json`, a shelf | any computer | as a shelf |
| Goals, people | `.armarius/goals.json`, `.armarius/people.json` | any computer | entry by entry |
| A person's marks, when there are several | `.armarius/people/<person>/marks.json` | any computer | by book, the later change |
| This computer's name, its reading places, its journal of reading | `.armarius/computers/<computer>/` | **that computer alone** | never two |
| The text's index | `<data>/text.db` | this computer | made again |
| The reader's tabs and look, a book's own display | `<data>/reading.json` | this computer | this computer's own |
| The home server's settings and what KOReader said | `<data>/settings.json`, `<data>/served/` | this computer | this computer's own |

Four rules come from what the code does today:

1. **A new thing on a card is a key at its top.** An earlier version keeps such a key and writes it back; it drops one inside a nested part (the series, the reading). `CARD_FORMAT` stays 1: raising it shuts every earlier version out of the library.
2. **A file several computers write** is written as a shelf is (`shelves.rs`, `rewrite`: read, change, write unless it changed meanwhile, three tries), has a `version`, keeps the keys it does not know, and marks what is removed (`gone`) so that a merge does not bring it back. Each entry says when it last changed.
3. **A file one computer writes** has that computer's identity in its path. No other computer ever writes there.
4. **A book is named by its card's identity** (the uuid) in every file of the library, never by the index's number, which is this computer's.

### This computer

Each copy of Armarius has an identity made once (sixteen hexadecimal characters, in the data folder) and a name, the system's until the user gives another. It writes them in `.armarius/computers/<id>/computer.json` of the library, with the first place reached in one of its books or a name given (not at the opening: a computer that only looks writes nothing). Built by RD1 (READER.md): `folder::computers`, whose `this` gives the identity and the name, `own_id` the identity without making one.

### The Rust and the window, written at the same time

As for the mail account and the connector: where a field has a session in the Rust and one in the window, both are written against the contract of the field's page, the window on stand-ins (`devMock.ts`, `src/testing/backend.ts`). The Rust's session is right where the contract had to change, and writes it under "Changed while built". A third session joins the two, tries them in the application's own window, and writes the README.

### Where sessions meet

Sessions open at once meet in a few files, and the second one merged takes `main` in and keeps both sides: `lib.rs` (the commands and their list), `settings.rs`, `Cargo.toml`, `src/types.ts`, `devMock.ts`, `src/testing/backend.ts`, the 17 files of `src/locales/`, the documents. To meet less:

- **Each field's commands are in a file of its own** (`src-tauri/src/commands/<field>.rs`); `lib.rs` gains their names in its list, in a block of the field's own, and nothing else.
- **Each field's words are a block of their own** in the locale files (`reader`, `text`, `fields`, `served`, `readingLife`, `people`).
- **Each field's types are a file of their own** under `src/` (`src/notes.ts`, `src/textSearch.ts`, `src/ownFields.ts`, `src/served.ts`, `src/readingLife.ts`), `types.ts` gaining only what an existing type gains.
- **The search's version** (`SEARCH_VERSION`, `INDEX_VERSION`): a session that changes what the index keeps raises it by one from what `main` has when it merges; two sessions that both raised it from the same number keep the higher by one more.

### The window's first file

530 kB on 2026-12-28, for a ceiling of 600. English is in it (`i18n.ts`), so every word added counts, and so does every type of page not loaded late. Every new page and every panel of the reader is loaded late (`Pages.tsx`). Each session says the first file's size before and after. **When it passes 580 kB, session W0 is started** (the audit): English read as the sixteen other languages are, with the start measured before and after.

### Risk

A new file of the Rust that writes in the library's folder or on an e-reader is added to the zones of `scripts/risk.mjs` by the session that brings it (`folder/notes.rs`, `folder/fields.rs`, `folder/computers.rs`, `folder/journal.rs`, `folder/people.rs`, `served/kobo.rs`…). What `risk.mjs` then names is read by someone else before the merge (`CLAUDE.md`).

## The order

Four waves, each started when the one before is merged. Sessions of one wave run side by side; the audit's table says what each starts after.

1. **What the others stand on, and the windows drawn against the contracts**: RD0 (the reader cut into parts) and RD1 (what the reader keeps, in the Rust); OF1 and OF2 (fields, the Rust and the window); TX1 and TX2 (the text's index and its page); NW1 and NW2 (the server with its catalogue, and "Sharing").
2. **What shows in the reader, and the first field joined**: RD2 (searching in a book), RD3 (highlights, notes, bookmarks), RD4 (footnotes in place), RD6 (a scrolled view, justification, a typeface); OF3 (joined); NW3 (the library in a browser), NW4 (KOReader's progress); RL1 (a reading life, in the Rust).
3. **The rest of each**: RD5 (the dictionary), RD7 (reading aloud), RD8 (comics); RL2 (a reading life, in the window); TX3 (the text, joined); NW5 (a Kobo's sync); EV1 (merges).
4. **What closes, and what goes further**: RD9 and NW6 (joined, tried in the window, said), NWR (the server reviewed); RL3 (Goodreads and StoryGraph), RL4 (Hardcover); TX4 (books found in others, named); EV2 and EV3 (people); EV4 to EV6 (a phone).

The order between fields is the one proposed on 2026-12-28: the reader, then the library's text, then the network, then fields of one's own. The Rust is built by four sessions at a time at most: the computer's memory is what limits a wave.

## What no session can do

Said once here, and on each field's page under "What only hands can do": a real e-reader (a Kobo syncing, KOReader on a device), a real account (Hardcover, a mail box), a real phone, two real computers and a sync tool, the house's network, the system's voices on each system, a shop that publishes. Each session says where its proof stops; the check-list has the lines that wait.
