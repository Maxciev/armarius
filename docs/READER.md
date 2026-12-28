# The reader, carried on

What the reader inside Armarius gains after version 1.0: searching in a book, highlights, notes and bookmarks, footnotes shown in place, a dictionary, a scrolled view, reading aloud, and comics on two pages and from right to left. What each session has to do is in the [audit](AUDIT.md), "The sessions of the six fields"; this page is what they build, and it is kept up to date as they build it. What the six fields share (the device, the library's own folder, the merges) is in [AFTER-1.0.md](AFTER-1.0.md).

Written on 2026-12-28, on the maintainer's word of that day: Armarius is behind the other libraries on too many things, and the reader is the first of them (the journal, "The features set beside other libraries").

## What is there today

Read in the code on 2026-12-28 `[seen]`.

- **One component**, `src/components/BookReader.tsx` (652 lines): the opening, the keys, the wheel, the clicks, the bar, the two panels ("Contents", "Display") and the foot. It is loaded only when a book is opened. (Cut into parts by session RD0: see "How the reader is put together".)
- **The engine** is foliate-js, copied into `src/vendor/foliate-js`. Only `view.js` is called. In the folder and never called: `search.js` (searching a book), `overlayer.js` (drawing over the text; an overlay is made for every page that flows and nothing is ever drawn on it), `tts.js` (cutting the text into what is said aloud). Not in the folder: foliate's `footnotes.js` and its dictionary.
- **The types** of the engine (`view.d.ts`, Armarius's own) name only what is called today: `addAnnotation`, `getCFI`, `search`, `initTTS`, the events `draw-annotation`, `show-annotation`, `create-overlay` and `link` are not in them.
- **A book's file** crosses whole, as bytes (`book_file`). A CBR is given as a zip of its pictures made in memory.
- **The place reached** is kept on this computer only, in `reading.json` of the data folder: a CFI, exact in the file it was taken in, and a part of the book, which holds in any format. The card (`book.json`) holds a whole number of percent and "reading" or "read", which do follow the library.
- **The look** (`ReadingLook`, `src/reading.ts`) is one for all books: paper, size, typeface, one or two pages, margins, spacing. A key the reading of it does not know is dropped (`readLook`). The text is always justified; there is no setting for it.
- **Comics and PDFs** already show two pages in a window wider than high, without being asked: the engine pairs the pages of a book that says nothing. They never have a direction: the engine turns from right to left only when the book says so, and a CBZ, a CBR or a PDF never does. The engine has a `zoom` (a number, `fit-width`, `fit-page`) that nothing sets.
- **What the engine cannot do on a page that does not flow** (a PDF, a comic, an EPUB of pages): it draws no overlay there (`fixed-layout.js`, "TODO: index, overlayer"), so a highlight shows nothing; and `search` skips a CBZ and a PDF, whose pages have no document to read.
- **A footnote** is hidden by the page's own rules (`readingPage.ts`), and a click on its call only goes there: nobody listens to the engine's `link`.
- **What the page may do**: no call to the network (`connect-src`), frames from `blob:` only, no worker from `blob:`. A book's page runs no code. `speechSynthesis` is under no rule; nothing uses it. **[thought]** It speaks in WebView2 and in the Mac's WebKit; on Linux, WebKitGTK has it only when built with a speech engine, which most are not.
- **The stand-in of the engine** for the tests is written twice, in `bookReader.test.tsx` and in `dropOnto.test.tsx`.

## How the reader is put together

Since session RD0. `src/components/BookReader.tsx` (160 lines) holds the stage and what is open over it, and knows no tool by its name. The rest is in `src/reader/`:

| File | What it does |
|---|---|
| `reader.ts` | `Reader`, the one object every tool is given: the book, the engine's view, the place, the look, what was asked at the opening, `open` (a panel), `goTo`, `turn`, `keep`; `Passage`, a passage selected |
| `tools.ts` | the list of the tools, and what a tool may say of itself (`ReaderTool`) |
| `late.tsx` | a part read late, and drawn at once when it was read |
| `useEngine.ts` | foliate-js: the file read, the place said and kept, the look given, `hear` (each page laid out) |
| `useKeys.ts`, `usePointer.ts`, `usePassage.ts`, `useFullScreen.ts` | the keys; the wheel and the clicks; the passage selected; the whole screen |
| `Bar.tsx`, `Foot.tsx`, `Panel.tsx`, `PassageBar.tsx` | the bar, the foot, a tool's panel, the small bar beside a passage |
| `Contents.tsx`, `Display.tsx` | the first two tools' panels |

**To add a tool**: its files here, and its entry in `TOOLS`. The entry says, each if it has one:

- `button` ("start" or "end" of the bar) and `key`, which open its `panel`; or, without a panel, `act`, what they do, and `on`, whether it is on;
- `panel`: its body, read late (`late(() => import("./Search"))`), and a class for its place on the stage. The frame, the focus, Escape and the shade are given;
- `over`: a part drawn over the page as long as the book is open. It is where a tool listens to the engine (`reader.view.addEventListener("link", …)`, "create-overlay", "draw-annotation") and shows what opens by itself (a footnote, a mark at the corner);
- `passage`: what it offers for a passage selected, a button each. A colour has a `className` of its own, and its name is then said, not written;
- `offered(reader)`: the books it is for (`reader.fixed`, `reader.format`); `early`: it works before the book is open.

What its button, its panel and what it draws share is kept in the reader: `reader.keep("notes", …)`, `reader.kept.notes`. The place of a passage is `reader.view.getCFI(passage.index, passage.range)`. Its key is also written in `SHORTCUTS` (`keys.ts`, the group "reader"): a test says when it is not.

**To open a book at a place**: `readBook(book, { format?, href?, fraction?, find? })`. `href` is an address of the book or a CFI, and goes before `fraction`; what is not in the file is skipped, and the book opens where it was left. `find` is in `reader.start`, a new object each time it is asked; no tool reads it yet.

**In a test**: `src/testing/foliate.ts` stands for the engine; `layPage` lays a page in a frame. `readerTools.test.tsx` has a tool made for the test, with one of each thing above.

## Decisions

Taken by the main session on 2026-12-28. The maintainer asked for the whole; what is chosen here is theirs to change.

1. **The reader is cut into parts before anything is added** (session RD0). `BookReader.tsx` keeps the opening and the stage; each panel and each tool is a file of its own under `src/reader/`, named in one list (`src/reader/tools.ts`). Seven sessions then add each a file and a line of that list, and do not meet in one component. Nothing a user sees changes in RD0.
2. **Highlights, notes and bookmarks are one kind of thing**, a `Note`, kept in **one file per book, in the book's folder**: `notes.json`, beside `book.json`. It follows the library, a merge of two books and the bin. It is the maintainer's design of 2026-11-29 (the journal, "Highlights and notes, sent to Obsidian").
3. **A note is kept by its place and by its text.** The place is the CFI in the file it was made in, and the part of the book; the text is the passage with forty characters on each side. In another file of the same book (a new EPUB, the AZW3) the note is found again by its text near that part of the book; when it is not found, it stays in the list, marked "not found in this file", and is never dropped.
4. **A note removed stays in the file as a mark** (`gone`), so that two computers' files put together do not bring it back. Each note has the time it was last changed: of two versions of one note, the later one is kept (AFTER-1.0.md, "Merges").
5. **Nothing is drawn on a page that does not flow, yet.** In a PDF, a comic or an EPUB of pages: bookmarks, and notes on a page (no passage). The window says so where a passage is selected in a PDF. Drawing there asks for an overlay the engine does not make; it is session RD8's to weigh, after the rest.
6. **The place reached follows the library**, one file per device: `<library>/.armarius/computers/<computer>/places.json`, written by that computer alone, so no sync tool ever sees two versions of it. A book opens at the latest place any computer left, and says so when it is another's, with "Back to where I was here". `reading.json` stays what it is: the tabs and the look are this computer's.
7. **Searching in a book** uses the engine's `search`, section by section, with its progress and a Stop. In a PDF the text is asked of pdf.js page by page. A comic has no text: the search is not offered.
8. **A footnote opens over the page.** The engine's `link` is listened to; a call (`epub:type="noteref"`, `role="doc-noteref"`, or a short link to an `aside` or to a numbered paragraph in a notes section) shows the note in a small panel, its markup cleaned as a page's is (`cleanMarkup`), with "Go to the note". Any other link goes where it went.
9. **The dictionary asks Wiktionary, through the Rust, and only once turned on.** The page cannot call the network and must not. `define` is a command; the source is Wiktionary's own API, in the book's language; it is one more source in Settings › Sources, off until the user turns it on, and the README's "Privacy" says what is sent: the word, and nothing of the book. A dictionary kept on the computer (StarDict files of the user's) is left for later.
10. **A scrolled view is the engine's**, one chapter at a time: `flow="scrolled"`. The wheel then scrolls and no longer turns the page; the end of a chapter leads to the next. A book scrolled whole, end to end, is not in the engine and is not built.
11. **Justification becomes a setting**, on as today. **A typeface of one's own** is one the system has, chosen by its name; no file is copied.
12. **Reading aloud speaks with the system's voices** (`speechSynthesis`), from the text the engine cuts (`tts.js`), sentence by sentence, the sentence said being marked on the page. Where the window has no voice, the button is not shown and Settings says why. No voice is downloaded, nothing leaves the computer.
13. **Comics**: one page, two pages, or as the window allows; left to right or right to left; the page fitted to the window, to its width, or made larger. Chosen in "Display", and kept **per book** on this computer (`reading.json`, `books`), since a manga and a novel do not share them. A comic's own `ComicInfo.xml` (`Manga: YesAndRightToLeft`) gives the direction when nothing was chosen.
14. **Keys**: Ctrl+F searches, Ctrl+B sets a bookmark, Ctrl+Shift+N opens the notes. They are in the list Settings shows (`SHORTCUTS`), in a group of the reader's own.
15. **Every panel fits a window of 480 by 300** as the pages do since 2026-12-28 (`narrow.ts`), and is dressed by every theme.

## What is kept, and where

```
<book's folder>/notes.json
{ "version": 1, "notes": [ Note, … ] }

Note {
  id        string     sixteen hexadecimal characters, made by whoever writes the note
  kind      "highlight" | "note" | "bookmark"
  format    string     the format of the file the place was taken in ("EPUB")
  cfi       string | null   the place in that file; for a page that does not flow, its page
  fraction  number     the part of the book, 0 to 1
  chapter   string | null   the chapter's name, as the contents say it
  text      string     the passage; "" for a bookmark and for a note on a page; 2,000 characters at most
  before    string     forty characters before it
  after     string     forty characters after it
  colour    "yellow" | "green" | "blue" | "pink" | "violet" | null
  words     string     what the reader wrote; "" when nothing
  made      string     RFC 3339
  changed   string     RFC 3339
  by        string | null   the person (AFTER-1.0.md, "People"); null is the library's first
  from      "armarius" | "kobo" | "koreader"
  gone      boolean
}
```

A key the Rust does not know is kept and written back, as the card's are.

```
<library>/.armarius/computers/<computer>/computer.json
{ "id": "<sixteen hexadecimal characters>", "name": "Maxime's laptop", "system": "windows" | "macos" | "linux" | "android" | "ios", "seen": "<RFC 3339>" }

<library>/.armarius/computers/<computer>/places.json
{ "version": 1, "places": { "<the card's uuid>": Place } }

Place { format, cfi: string | null, fraction, at, by: string | null }
```

```
<data folder>/reading.json gains
  books: { "<the card's uuid, or id:n>": { pages?: "one" | "two" | "auto", direction?: "ltr" | "rtl", fit?: "page" | "width" | number } }
```

## The contract between the Rust and the window

RD1 (the Rust) is written beside RD0; the window's sessions come after both. RD1 is right where the contract had to change, and writes the change under "Changed while built".

Everything crosses in camelCase. An error is an `AppError`: `{ code, detail }`.

**Notes**

- `notes_get(id: number) -> Note[]`: the book's notes, those `gone` left out, in the order of the book.
- `note_put(id: number, note: NoteDraft) -> Note`. A `NoteDraft` is a `Note` without `made`, `changed`, `from` and `gone`, and with `id` or without: without, the note is new. `changed` is the Rust's clock.
- `note_remove(id: number, note: string) -> ()`: the note becomes `gone`.
- `note_restore(id: number, note: string) -> Note`: it comes back, for "Undo" in the reader.
- `BookDetails` gains `notes: number`, how many the book has that are not `gone`, read from the file when the book's page is opened. The index does not keep it: a filter by notes is for later.
- The event `notes-changed` `[id]` when a book's file changed otherwise than by this window (a merge, a sync tool, an e-reader read).
- Errors: `notFound` (the book), `noteNotFound`, `noteTooLong`.

**The place**

- **This computer** has an identity made once, kept in the data folder (`computer.json`), and a name, the system's own name for it until the user gives another: `computer() -> { id, name }`, `set_computer_name(name: string) -> { id, name }`.
- `reading_memory()` answers as today, and each place gains `from: string | null`: the name of the computer that left it when it is not this one, and `here: Place | null`, the place this computer had, for "Back to where I was here".
- `reading_save_place` as today; the Rust writes `reading.json` at once and the library's file thirty seconds after the last change at most, and when the reader closes.
- `reading_save_book(key: string, book: { pages?, direction?, fit? })`: what "Display" chose for that book.

**The dictionary**

- `define(word: string, language: string) -> Definition[]`, with `Definition { word, language, kind: string | null, meanings: string[], source: string }`. `meanings` are plain text. Errors: `dictionaryOff`, `dictionaryNothing`, and those of a source.
- `PublicSettings` gains `dictionary: boolean`; `set_dictionary(on: boolean) -> PublicSettings`.

**A typeface of one's own**

- `system_fonts() -> string[]`: the families the system has, in the alphabet's order.

**A comic's own details**

- `book_file`'s answer does not change. `reading_hints(id: number, format: string) -> { direction: "ltr" | "rtl" | null }`, from `ComicInfo.xml` when the file has one.

### Changed while built

- **RD0**: a tool has two things decision 1 did not name: `over`, a part drawn over the page as long as the book is open (footnotes and highlights listen to the engine, with no panel open), and what it keeps in the reader (`keep`). The books a tool is for are said by a function, not by "flows" or "does not": a search is for a PDF and not for a comic, and neither flows. `readBook` takes the format in the same object as the place.

By RD1 (2026-12-28), in the Rust as written on its branch, not merged yet:

- **A book that is not there** answers `bookNotInLibrary`, the code every other command has for it, and not `notFound`.
- **Three errors more** for the notes: `badNotes` (the file does not read; it is left as it is, never written over), `newerLibrary` (a file of a later version: read as far as it is understood, never written), `notesChanged` (another program wrote it three times in a row under the change). The words of `noteNotFound`, `noteTooLong`, `badNotes` and `notesChanged` are RD3's to write in the 17 languages; until then the window shows the code and its detail.
- **`noteTooLong`** is also for `words` over 20,000 characters and a `cfi` over 4,000. `before` is cut to its last 40 characters and `after` to its first 40, without a word.
- **A key with nothing in it**: in a `Place`, `cfi` and `by` are absent rather than `null`. In a `Note` they are `null`.
- **`note_put` on a note `gone` meanwhile** (removed on another computer) brings it back with the change: words typed are not lost. `changed` is the Rust's clock, or a second after the note's own date when the clock is behind it, so that a change is always later than what it was made on.
- **A note of a kind this version does not know** stays in the file, is not in `notes_get`, is not counted in `BookDetails.notes`, and `note_remove` answers `noteNotFound` for it.
- **`BookDetails.notes`** is 0 when the file cannot be read; `notes_get` says why.
- **`notes-changed`** is told once the folder has been quiet for a second and a half, when the file is not as this window last read it (`notes_get`) or wrote it. A window that writes a note without having asked for the book's notes first is told of its own note. When `library-changed` says `whole`, the system lost track of what changed: an open book asks for its notes again.
- **A new event, `places-changed`**, with nothing in it: another computer wrote the places it reached. The window asks `reading_memory` again.
- **`reading_memory`** also has `books`, what "Display" chose for each book. It waits two seconds at most for the library; without an answer the places are this computer's. A place dated more than a day after now is not looked at: that computer's clock is wrong.
- **The library's file of places** is written thirty seconds after the first change not written yet, when the tabs are saved (one closed, another shown), and when Armarius closes, which waits two seconds at most for it. A place in a book the library does not have stays in `reading.json`.
- **`computer.json` is written in the library with the first place reached, or a name given, not at its opening**: a computer that only looks at a library writes nothing in it. An empty name given to `set_computer_name` is the system's again; a name is cut at 60 characters.
- **`reading_save_book`** with nothing chosen (`{}`) gives the book the display of the others. A `fit` that is a number is above 0; its meaning is the window's.
- **Two books made one**: a note keeps its `cfi` when the book kept has the very file it was taken in, else it becomes `null` and the note is found by its text. Ctrl+Z removes the notes brought that the other book, back, shows again, but those changed since; Ctrl+Shift+Z brings them back, and stops before the other book goes if it cannot (**not in every case yet**: the journal, "The second reading"). A merge never removes a note one of the two books shows.

Until a session of the window shows `from` and `here`, a book opens at the place another computer reached without saying so.

## Tried, and not tried

- **RD0**, in a browser (Chromium), on the real engine and a made-up EPUB and CBZ: 24 pictures before and after; the keys, the wheel, Ctrl and the wheel, the strips at the sides, the contents and "Back to where I was"; the bar of a passage with a tool made for the trial, at 1,280 by 820, 900 by 600 and 480 by 300, for a passage that begins on the page before, and in a PDF of three pages at 1,280 by 820. Not tried: the application's own window, a PDF made larger, a book written from top to bottom or read from right to left, WebKit.

By RD1: all of it on made-up libraries, by tests. Two computers are two data folders on one disk; the other program that writes `notes.json` is the test. **Not tried**: a real sync tool, a library on a share, the commands asked from Armarius's own window (none of the window's code calls the new ones yet), `system_fonts` compared with what the system's own list shows.

### What only hands can do

- A long book read over days with highlights, on the real window, then its file replaced by a better one: are the notes found again.
- Two computers and a sync tool: a note made on each while the other is off; a book left on one and opened on the other.
- Reading aloud, in each system's window: the voices offered, a language the system has no voice for.
- A manga, right to left, on two pages; a PDF made larger on a small screen.
