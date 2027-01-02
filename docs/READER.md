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
- **What the page may do**: no call to the network (`connect-src`), frames from `blob:` only, no worker from `blob:`. A book's page runs no code. `speechSynthesis` is under no rule. **[tried]** (RD7) It speaks in WebView2 159, with the voices of Windows, and in the Mac's WKWebView (macOS 26.7); on Linux, WebKitGTK 2.52 (Ubuntu 26.04) does not have it at all, even beside speech-dispatcher and espeak-ng.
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
| `usePinch.ts`, `usePull.ts` | two fingers spread on a touchpad; a page larger than the window pulled with the mouse |
| `Bar.tsx`, `Foot.tsx`, `Panel.tsx`, `PassageBar.tsx` | the bar, the foot, a tool's panel, the small bar beside a passage |
| `Contents.tsx`, `Display.tsx` | the first two tools' panels; `OwnFont.tsx`, a typeface typed by its name; `Pages.tsx`, how a comic's or a PDF's pages are shown |
| `NotesOver.tsx`, `NotesPanel.tsx`, `NoteBox.tsx` | the highlights, notes and bookmarks: what is drawn over the page, the panel, the box of one note |
| `notesKept.ts`, `findNote.ts`, `drawNote.ts` | a book's notes while it is read: asked for, written one after the other, each place looked for; a passage found again by its text; its colour on the page |
| `Footnote.tsx`, `footnotes.ts` | a note over the page; what link calls one, what paragraph is one, and what is kept of it |
| `Define.tsx`, `wordAsked.ts` | the meanings of a word over the page; what passage is a word, and of what language |
| `NoteBeside.tsx` | the small panel both are drawn in: where it is put, Escape, the focus |
| `Search.tsx`, `SearchAsked.tsx`, `searchBook.ts`, `marks.ts` | the search: its panel; a book opened at words; the places gathered from the engine; their marks on the page |
| `scrolled.ts` | a chapter scrolled: its ends, how far a key goes, how many heights of the window it has |
| `Aloud.tsx`, `AskVoices.tsx`, `voices.ts`, `speaker.ts`, `sentences.ts` | the strip that reads aloud; the voices asked for when the book opens, and those offered; the sentences said one after the other, marked, the page turned with them; the sentences of a page |

**To add a tool**: its files here, and its entry in `TOOLS`. The entry says, each if it has one:

- `button` ("start" or "end" of the bar) and `key`, which open its `panel`; or, without a panel, `act`, what they do, and `on`, whether it is on;
- `panel`: its body, read late (`late(() => import("./Search"))`), and a class for its place on the stage. The frame, the focus, Escape and the shade are given. With `beside`, it stays open beside the page: no shade, and a click on the page does not close it;
- `over`: a part drawn over the page as long as the book is open. It is where a tool listens to the engine (`reader.view.addEventListener("link", …)`, "create-overlay", "draw-annotation") and shows what opens by itself (a footnote, a mark at the corner);
- `passage`: what it offers for a passage selected, a button each. A colour has a `className` of its own, and its name is then said, not written. One may be for some books only (`offered`), and the tool may say a line under them (`passageSaid`);
- `offered(reader)`: the books it is for (`reader.fixed`, `reader.format`); `early`: it works before the book is open.

What its button, its panel and what it draws share is kept in the reader: `reader.keep("notes", …)`, `reader.kept.notes`. The place of a passage is `reader.view.getCFI(passage.index, passage.range)`. Its key is also written in `SHORTCUTS` (`keys.ts`, the group "reader"): a test says when it is not.

**To open a book at a place**: `readBook(book, { format?, href?, fraction?, find? })`. `href` is an address of the book or a CFI, and goes before `fraction`; what is not in the file is skipped, and the book opens where it was left. `find` is in `reader.start`, a new object each time it is asked, given to the tools once the place is reached: the search opens with these words, as one phrase, and goes to the first place at or after the one given, else to the last before it. **A place asked for is looked at first** (TX3): the page where the book was left stays the one kept, and the card is not marked, until ten pages have been turned forward from there or the reader has come back to that page; "Back to where I was" leads to it, in a book just opened too.

**In a test**: `src/testing/foliate.ts` stands for the engine; `layPage` lays a page in a frame. `readerTools.test.tsx` has a tool made for the test, with one of each thing above.

## Decisions

Taken by the main session on 2026-12-28. The maintainer asked for the whole; what is chosen here is theirs to change.

1. **The reader is cut into parts before anything is added** (session RD0). `BookReader.tsx` keeps the opening and the stage; each panel and each tool is a file of its own under `src/reader/`, named in one list (`src/reader/tools.ts`). Seven sessions then add each a file and a line of that list, and do not meet in one component. Nothing a user sees changes in RD0.
2. **Highlights, notes and bookmarks are one kind of thing**, a `Note`, kept in **one file per book, in the book's folder**: `notes.json`, beside `book.json`. It follows the library, a merge of two books and the bin. It is the maintainer's design of 2026-11-29 (the journal, "Highlights and notes, sent to Obsidian").
3. **A note is kept by its place and by its text.** The place is the CFI in the file it was made in, and the part of the book; the text is the passage with forty characters on each side. In another file of the same book (a new EPUB, the AZW3) the note is found again by its text near that part of the book; when it is not found, it stays in the list, marked "not found in this file", and is never dropped. A note with no text (a PDF's or a comic's page, a bookmark) has nothing to be looked for by: in another file it leads to the same part of the book, and its line says "around 42 %".
4. **A note removed stays in the file as a mark** (`gone`), so that two computers' files put together do not bring it back. Each note has the time it was last changed: of two versions of one note, the later one is kept (AFTER-1.0.md, "Merges").
5. **Nothing is drawn on a page that does not flow, yet.** In a PDF, a comic or an EPUB of pages: bookmarks, and notes on a page (no passage). The window says so where a passage is selected in a PDF. Drawing there asks for an overlay the engine does not make; it is session RD8's to weigh, after the rest. **Weighed, not built** (RD8): two pages at once, each at a size of its own, a comic drawn smaller than its pictures are and a PDF's text laid again at each size would each need the marks placed anew; it is a session of its own, if someone asks for it.
6. **The place reached follows the library**, one file per device: `<library>/.armarius/computers/<computer>/places.json`, written by that computer alone, so no sync tool ever sees two versions of it. A book opens at the latest place any computer left, and says so when it is another's, with "Back to where I was here". `reading.json` stays what it is: the tabs and the look are this computer's.
7. **Searching in a book** uses the engine's `search`, section by section, with its progress and a Stop. In a PDF the text is asked of pdf.js page by page. A comic has no text: the search is not offered.
8. **A footnote opens over the page.** The engine's `link` is listened to; a call (`epub:type="noteref"`, `role="doc-noteref"`, or a short link to an `aside` or to a numbered paragraph in a notes section) shows the note in a small panel, its markup cleaned as a page's is (`cleanMarkup`), with "Go to the note". Any other link goes where it went.
9. **The dictionary asks Wiktionary, through the Rust, and only once turned on.** The page cannot call the network and must not. `define` is a command; the source is Wiktionary, in the book's language, then in English; it is one more source in Settings › Sources, off until the user turns it on, and the README's "Privacy" says what is sent: the word, and nothing of the book. A dictionary kept on the computer (StarDict files of the user's) is left for later. **Built** (RD5). What was read on Wiktionary's pages on 2026-12-28:
    - **One API gives a word's meanings apart**, `/api/rest_v1/page/definition/{word}`, and only the English Wiktionary has it (the French and the German ones answer 501). It gives the words of every language, the meanings in English.
    - **The other editions give a page**, `w/api.php?action=query&prop=extracts`: titles, paragraphs and lists, laid out in each language in its own way. `dictionary.rs` has a table of fourteen of them (de, es, fr, he, it, ja, ko, nl, pl, pt, ru, tr, uk, zh), read off some fifty pages. The Arabic one gives its titles and no meaning by that way: Arabic is asked of the English one, as is every language not in the table.
    - **Terms**: free, no key. 200 requests a minute for a program that says its name and an address, 10 for one that does not; three at once at most; `Retry-After` when it is too much. Armarius says its name, leaves 300 ms between two, and asks one after the other for a word. The text is under CC BY-SA 4.0 and the GFDL: the panel names the page, links to it and says the licence.
10. **A scrolled view is the engine's**, one chapter at a time: `flow="scrolled"`. The wheel then scrolls and no longer turns the page; the end of a chapter leads to the next. A book scrolled whole, end to end, is not in the engine and is not built. **Built** (RD6): the wheel leaves a chapter by another gesture than the one that came to its end, and an arrow kept down stops there.
11. **Justification becomes a setting**, on as today. **A typeface of one's own** is one the system has, chosen by its name; no file is copied. **Built** (RD6): a name is typed; whether the system has it is measured, for `document.fonts.check` says yes to any name. Not justified, no word is cut either; the book's own `text-align: justify` is given up too, its centred titles are not.
12. **Reading aloud speaks with the system's voices** (`speechSynthesis`), sentence by sentence, the sentence said being marked on the page. Where the window has no voice, the button is not shown and "Display" says why. No voice is downloaded, nothing leaves the computer: a voice that sends the text to a server is not offered. **Built** (RD7), the sentences being cut by Armarius and not by `tts.js` ("Changed while built").
13. **Comics**: one page, two pages, or as the window allows; left to right or right to left; the page fitted to the window, to its width, or made larger. Chosen in "Display", and kept **per book** on this computer (`reading.json`, `books`), since a manga and a novel do not share them. A comic's own `ComicInfo.xml` (`Manga: YesAndRightToLeft`) gives the direction when nothing was chosen. **Built** (RD8): "made larger" is so many times the whole page, from 1.25 to 4 (a page's own measures say nothing: scans differ), with Ctrl and the wheel or in "Display"; Ctrl+0 shows the whole page again. Since 2027-01-02, on Windows, two fingers spread on a touchpad make the page larger by any amount between whole and 4 (the wheel keeps its steps), and the page is pulled with the mouse, its button held, but from words, links and controls.
14. **Keys**: Ctrl+F searches, Ctrl+B sets a bookmark, Ctrl+Shift+N opens the notes, Ctrl+Shift+U reads aloud. They are in the list Settings shows (`SHORTCUTS`), in a group of the reader's own.
15. **Every panel fits a window of 480 by 300** as the pages do since 2026-12-28 (`narrow.ts`), and is dressed by every theme.
16. **A finger turns the page as it leaves it** (EV5, `src/reader/useFinger.ts`): drawn to the left or to the right, 40 points at least; a tap in the first or the last quarter does it too. The page does not follow the finger: the engine's own way did, and turned on a slant; it is taken out (`src/vendor/foliate-js/README.md`, 13). A tap in the middle shows the bar and the foot, or puts them away; on a phone they lie over the page, so no line moves. A finger that selects turns nothing; what is offered for the passage is then at the foot of the page, away from the system's own menu. A mouse does what it did.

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

- `define(word: string, language: string) -> Definition[]`, with `Definition { word, language, saidIn, kind: string | null, meanings: string[], source: string }`. `saidIn` is the language the meanings are written in: the word's, or `en`. `source` is the address of the page. `meanings` are plain text, twenty at most for each part of speech. Errors: `dictionaryOff`, `dictionaryNothing`, and those of a source (`network`, `source`); none says the word, for errors are written in the journal of faults.
- `PublicSettings` gains `dictionary: boolean`; `set_dictionary(on: boolean) -> PublicSettings`.

**A typeface of one's own**

- `system_fonts() -> string[]`: the families the system has, in the alphabet's order.

**A comic's own details**

- `book_file`'s answer does not change. `reading_hints(id: number, format: string) -> { direction: "ltr" | "rtl" | null }`, from `ComicInfo.xml` when the file has one.

### Changed while built

- **RD0**: a tool has two things decision 1 did not name: `over`, a part drawn over the page as long as the book is open (footnotes and highlights listen to the engine, with no panel open), and what it keeps in the reader (`keep`). The books a tool is for are said by a function, not by "flows" or "does not": a search is for a PDF and not for a comic, and neither flows. `readBook` takes the format in the same object as the place.
- **RD2**: a panel may stay beside the page (`beside`); Escape closes a panel from a text box too, but not while a word is being composed (Japanese, Chinese). `reader.start` is given once its place was gone to, not before. The engine's search was changed (the vendor's README lists it): the shape of quotes and apostrophes, whole words after an apostrophe, the words around a place taken past the italics, a chapter's own name for each place, the text of a PDF's page. A page that does not flow has no overlay: its marks are the web view's (`CSS.highlights`).
- **RD3**: `readBook` takes `notes`, which opens the panel of the notes (a book's page uses it); a button of the bar beside a passage may be for some books only (`PassageAction.offered`), and a tool may say a line there (`passageSaid`: why a PDF takes no highlight). A click that a tool took for itself (`preventDefault`) turns no page. **A note is not looked for with the engine's `search`**, as the audit said: that one clears the marks of the search in the book, and finds no passage that runs over two paragraphs or whose spaces, quotes or hyphens differ. `findNote.ts` compares the letters and digits alone, first the whole passage, then its two ends, and chooses by what is written around it. A note found by its text in another file is not written again: its first place stays right for its first file. **While the program does not know `notes_get`, the reader and a book's page say nothing of notes** (`notesKnown`, `src/notes.ts`).
- **RD4**: a note is drawn in the application's window from its words and a list of tags, not from its cleaned markup (decision 8 said `cleanMarkup`). What is safe in a book's frame is not in the window: a style `position: fixed` would cover it, a form would look like the application's. Its pictures are shown when the note is in the page shown; from another part of the book, the words that describe them. A numbered paragraph is taken for a note only when something else says so (its name, the notes around it, a link back): the articles of a law are numbered too.
- **RD6**: the look gains `flow` ("pages", "scrolled"), `justify` and `ownFont`, and `font` the value "own", so that the name is kept while another typeface is chosen.
- **RD5**: `saidIn`, which the contract had not. `PassageAction.offered` is given the passage, for "Define" is for one to three words; the bar is not drawn when nothing is offered for a passage. The panel of a footnote is shared (`NoteBeside.tsx`).
- **RD7**: `tts.js` is not used: it fails on a book that says no language, reads the furigana after the word and the numbers of the notes. `sentences.ts` cuts the page (`Intl.Segmenter`) and gives each sentence its place. The look gains `rate` and `voices`, one voice a language. `Reader` gains `shown`: the voice stops when the book's tab is left. A pause ends the sentence, which is said again: a choice, for `pause` of `speechSynthesis` works on the two systems tried; a sentence taken up in its middle is hard to follow.
- **RD8**: `reading_save_book` and `reading_hints` are in `commands/reader.rs`, the first with the very text of RD1. `book.fit` is "width" or a number; the whole page is no `fit` at all. `Reader` gains `own` and `onOwn`, what was chosen for this book; a place gains `pageTo`, the second of two pages shown. A search's place on a page larger than the window is brought into view (`marks.ts`).

By RD1 (2026-12-29), in the Rust:

- **A book that is not there** answers `bookNotInLibrary`, the code every other command has for it, and not `notFound`.
- **Three errors more** for the notes: `badNotes` (the file does not read; it is left as it is, never written over), `newerLibrary` (a file of a later version: read as far as it is understood, never written), `notesChanged` (another program wrote it three times in a row under the change). The words of `noteNotFound`, `noteTooLong`, `badNotes` and `notesChanged` are RD3's to write in the 17 languages; until then the window shows the code and its detail.
- **`noteTooLong`** is also for `words` over 20,000 characters and a `cfi` over 4,000. `before` is cut to its last 40 characters and `after` to its first 40, without a word.
- **A key with nothing in it**: in a `Place`, `cfi` and `by` are absent rather than `null`. In a `Note` they are `null`.
- **`note_put` on a note `gone` meanwhile** (removed on another computer) brings it back with the change: words typed are not lost. `changed` is the Rust's clock, or a second after the note's own date when the clock is behind it, so that a change is always later than what it was made on. **A note is replaced whole**: words another computer wrote on the same note while its box is open here are replaced by those saved here, and nothing says so.
- **A note of a kind this version does not know** stays in the file, is not in `notes_get`, is not counted in `BookDetails.notes`, and `note_remove` answers `noteNotFound` for it.
- **`BookDetails.notes`** is 0 when the file cannot be read; `notes_get` says why.
- **`notes-changed`** is told once the folder has been quiet for a second and a half, when the file is not as this window last read it (`notes_get`) or wrote it. A window that writes a note without having asked for the book's notes first is told of its own note. When `library-changed` says `whole`, the system lost track of what changed: an open book asks for its notes again.
- **A new event, `places-changed`**, with nothing in it: another computer wrote the places it reached. The window asks `reading_memory` again.
- **`reading_memory`** also has `books`, what "Display" chose for each book. It waits two seconds at most for the library; without an answer the places are this computer's. A place dated more than a day after now is not looked at: that computer's clock is wrong.
- **The library's file of places** is written thirty seconds after the first change not written yet, when the tabs are saved (one closed, another shown), and when Armarius closes, which waits two seconds at most for it. A place in a book the library does not have stays in `reading.json`.
- **`computer.json` is written in the library with the first place reached, or a name given, not at its opening**: a computer that only looks at a library writes nothing in it. An empty name given to `set_computer_name` is the system's again; a name is cut at 60 characters. It is given in Settings › My library, "This computer".
- **`reading_save_book`** with nothing chosen (`{}`) gives the book the display of the others. A `fit` that is a number is above 0; its meaning is the window's.
- **Two books made one**: a note keeps its `cfi` when the book kept has the very file it was taken in, else it becomes `null` and the note is found by its text. Ctrl+Z removes the notes brought that the other book, back, shows again, but those changed since; Ctrl+Shift+Z brings them back, and leaves the other book where it is if it cannot. A merge never removes nor changes a note the book kept shows: when the other's version of that note has other words, or a colour given later, both are there after it, the other's under an identity of its own and with a key `twinOf`, the identity of the note it is a version of. The window need not look at it.

By RD9 (2026-12-29), once all of it was together:

- **The page another computer reached is said** when a book opens there, with the computer's name and "Back to where I was", which leads to this computer's page (`here`; also a step back in the reader's history). `places-changed` is listened to: the places are asked again, but a book that is open keeps its page. Giving a name of one's own to a computer (`set_computer_name`) has no place in Settings yet.
- **Two typefaces for Chinese** (2026-12-30): `font` has the values "song" (Noto Serif SC, 思源宋体) and "wenkai" (LXGW WenKai, 霞鹜文楷). They are offered to a book in Chinese, in a window in Simplified Chinese, and where one is in use (`fontsFor`); a page has their two hundred rules only when one is chosen (`pageStyles`).
- **The typefaces of the computer are listed** under the box where a name is typed (`system_fonts`, asked once), each written in itself, those whose name has what is typed.
- **The bar holds in the window with every button in it.** Each session had added its own; together, in German, "Full screen" went out of a window 900 wide once "Back to where I was" was there, and "Hide the menu" with it while a book was read aloud. That step back is an arrow where the bar is under 1,080 wide, the title goes when it has the room of a letter or two, and the second group goes under the first when nothing shorter holds.
- **The notes no longer depend on what the program knows**: the stand-ins know them from the start. `notesKnown` stays: a window whose program is older says nothing of notes.

## Tried, and not tried

- **RD0**, in a browser (Chromium), on the real engine and a made-up EPUB and CBZ: 24 pictures before and after; the keys, the wheel, Ctrl and the wheel, the strips at the sides, the contents and "Back to where I was"; the bar of a passage with a tool made for the trial, at 1,280 by 820, 900 by 600 and 480 by 300, for a passage that begins on the page before, and in a PDF of three pages at 1,280 by 820. Not tried: the application's own window, a PDF made larger, a book written from top to bottom or read from right to left, WebKit.
- **RD2**, in a browser (Chromium), on the real engine, a made-up EPUB, one of 1.2 million characters and a made-up PDF of three pages: places listed, gone to one after the other, marked; in the PDF, a phrase over two lines; the panel closed; light, dark and light oak at 1,280 by 820, 900 by 600, 400 by 600 and 480 by 300, in English and in German, and one series in Arabic. Not tried: the application's own window; WebKit, where a web view without `CSS.highlights` goes to a PDF's place and does not mark it; a scanned PDF with its text beneath; a real book; `find` given by a page of the application, which is TX3's (tests on the stand-in only).
- **RD3**, in a browser (Chromium), on the real engine and **on stand-ins of RD1's commands** (`src/notesLocally.ts`; `?notes` in the address of the dev server turns them on): made-up books, an EPUB of five chapters and a PDF of three pages; a highlight made and drawn again after a change of chapter and of size, its box, words kept, a removal undone, a note of another format found, one not found, a bookmark on and off, notes on a PDF's page; the three papers; light, dark and light oak at 1,280 by 820, 900 by 600, 480 by 300 and 400 by 600, in English and in German; 400 by 300 in light and German. Not tried: **the real commands**, a file `notes.json`, the application's own window, WebKit, a real or a long book, a real AZW3 beside its EPUB, a book written from right to left or from top to bottom, two computers.
- **RD4**, in a browser (Chromium), on the real engine: a made-up EPUB with notes of three kinds and the book of notes that misbehave; light, dark and light oak, at 1,280 by 820, 900 by 600, 400 by 600 and 480 by 300, in English and in German. In tests, on the engine's own reading: EPUB and FB2. Not tried: the application's own window; WebKit; a note in a MOBI or an AZW3; a real book, whose notes may be made in a way not thought of here (the link is then followed, as before).

- **RD6**, in Edge 159 and in Playwright's WebKit, both on Windows, on the real engine and two made-up EPUBs (four chapters, one a picture, one shorter than the window; the other written from top to bottom): the wheel, the keys, the click by an edge, the end of the last chapter, the place found again after three openings and after each change of view, a typeface there and one that is not. In the window of a development build (WebView2 159), a made-up book: the wheel, the page keys, the next chapter. Not tried: a trackpad's run-on, a touch screen, an AZW3.
- **RD5**, in a browser (Chromium), on the real engine, a made-up EPUB and **a made-up dictionary** (`src/dictionaryLocally.ts`): the panel, off and on, under a word and above it, the bar for a word and none for six; light, dark and light oak, at 1,280 by 820, 900 by 600 and 400 by 600, in English and in German. The Rust on a made-up Wiktionary, and its reading on some fifty real pages, fetched once by a script. Not tried: **Armarius asking the real Wiktionary**; the application's own window; WebKit; a book from right to left.
- **RD7**. The voices, asked of each system: Windows (WebView2, the application's own window), 3 voices, all French, on this computer; macOS 26.7 (a WKWebView on GitHub's machine, not Armarius), 68 voices, all on the computer; Linux (WebKitGTK 2.52), none, no `speechSynthesis`. In the window of a development build on Windows, a made-up French book read by a voice of Windows, on pages and scrolled: the sentences in order and marked, the page turned with them, the pause, a page turned by hand, the sentence before, silence once closed. **Its sound was off: the events were read, nobody listened.** With a stand-in voice, a whole made-up EPUB (191 sentences, 3 parts) in Edge and in Playwright's WebKit: no sentence said with its mark out of sight. Not tried: the voice heard by an ear; Armarius's own window on a Mac; a real book; Japanese or Chinese said by a voice; an AZW3 or a MOBI.
- **RD8**, in Edge 159 and in Playwright's WebKit, both on Windows, on the real engine and made-up files (two comics, one of them from right to left, a PDF of eight pages, an EPUB of pictures): one page and two, the window made higher than wide and back, both directions, the full width, seven sizes, the wheel, the arrows, Ctrl+0, a comic closed and opened again, a place found in a PDF made larger; the size of a PDF changed four times in a row, 25 times over: always one picture, sharp, with its text once. In the window of a development build (WebView2 159) on a library made for the trial: a CBZ from right to left by its own `ComicInfo.xml`, another made as wide as the window, moved, turned, made larger, its choices there after a reload; a PDF twice as large; an AZW3 of pictures made by Armarius's own converter; a comic ended on its last two pages, marked read on its card. Not tried: a trackpad's pinch, a touch screen, a real comic or manga, a real AZW3 of pictures from a shop, a comic of several hundred pages, a Mac's or a Linux's own window.

By RD1: all of it on made-up libraries, by tests. Two computers are two data folders on one disk; the other program that writes `notes.json` is the test. **Not tried**: a real sync tool, a library on a share, the commands asked from Armarius's own window, `system_fonts` compared with what the system's own list shows.

### Tried by RD9, in the application's own window

The final program (WebView2 on Windows, a release build), on a copy of a made-up library of 1,000 books, with the mouse and the keyboard, by the steps `reader-*` of `node scripts/window-run.mjs pages`: a word searched and gone to; a footnote, in an EPUB and in the AZW3 Armarius makes of it; a word defined, nothing being asked while the dictionary is off; a highlight, its note, its removal and "Undo", each looked for in the real `notes.json`; a bookmark; the panel; the count on the book's page; `notes.json` changed by another program while the book is open; the notes found again in the AZW3; a typeface chosen among the 186 of the computer; chapters scrolled with the wheel; the page read aloud, highlights on it; the page of another computer (its two files written by the run), said, and the step back; a comic on two pages from right to left. In light, dark and light oak, at the laptop's size and at 900 by 600, in English and in German.

Still not tried by anyone: Wiktionary itself; a voice heard; a real book, comic or manga; two computers and a sync tool; a trackpad, a touch screen; a book from right to left or from top to bottom in that window; Armarius's own window on a Mac. On Linux, the book whose notes misbehave is opened by the workflow "Window" (`webkit-run.mjs book`), and no other of these steps.

### What only hands can do

- A long book read over days with highlights, on the real window, then its file replaced by a better one: are the notes found again.
- Two computers and a sync tool: a note made on each while the other is off; a book left on one and opened on the other.
- Reading aloud, listened to: is the voice bearable, is the pause between two sentences right, does a real book read well.
- A manga, right to left, on two pages; a PDF made larger on a small screen.
