# The text of the whole library

How Armarius searches inside every book at once, without a connection, and what it says of the books found in others. What each session has to do is in the [audit](AUDIT.md), "The sessions of the six fields"; this page is what they build, and it is kept up to date as they build it. What the six fields share is in [AFTER-1.0.md](AFTER-1.0.md).

Written on 2026-12-28. The question was left open on 2026-11-28 (the journal, "A whole series in "To organize""): an index of the whole text, or of the first and last pages only. It is answered here: the whole text.

## What is there today

Read in the code on 2026-12-28 `[seen]`.

- **The index of the cards** (`<data>/index.db`, `folder/index.rs`, `folder/find.rs`) is SQLite with its own full-text table (FTS5, rusqlite's own SQLite): titles, authors, series, tags, publishers, identifiers, formats, summaries. It keeps no text (`contentless_delete`), folds accents and case, and sets Chinese, Japanese and Thai characters apart (`fold`). It weighs 613 MB at 100,000 books.
- **A book's text** is read by `bookfile::text(path) -> Option<String>`: EPUB, KEPUB, AZW3, MOBI, AZW, PRC, FB2, DOCX, ODT, RTF, TXT and PDF; the whole text, one line a paragraph, 20 MB at most. **It says neither the chapter nor the place.** Comics, DjVu and scanned PDFs give nothing.
- **"Books found in others"** exists (`folder/overlap.rs`, `<data>/texts.db`): the prints of one sentence in four of each book, kept by the book's identity and its file's date, so that only a changed file is read again; a work that can be stopped, with its progress. It finds a book whole inside another and the same text under two titles. It does not say which stories are shared by their names, and "the same text" is not offered as a duplicate.
- **Measured on 2026-11-28**, on the maintainer's 1,879 books: every text read in about 1 minute 40 the first time, then seconds.
- `examples/make_library.rs` writes book files of a few bytes: it cannot measure a search in the text as it is.

## Decisions

Taken by the main session on 2026-12-28.

1. **The whole text is indexed**, not the first and last pages. The word looked for is as often in chapter 12 as on the copyright page, and an index that answers "not found" for a word the book holds is worse than none.
2. **In a file of its own, on this computer**: `<data>/text.db`. Not in `index.db`, whose budgets it must not touch, and not in the library: it can be thrown away and made again. SQLite FTS5 again: no new engine, no new licence.
3. **One line a part of a book.** A part is a chapter of an EPUB, an AZW3 or an FB2 as the book cuts itself, and some 20,000 characters of the others (a PDF: its pages gathered to that length). So a place found is a part, with its name and where it starts; the reader opens there and looks for the words with its own search (READER.md, decision 7).
4. **No text is kept**, as in the index of the cards. The words shown around a place found are read again from the book, for the few places shown.
5. **Off until the user turns it on**, from the page that would use it: the page says what it costs for this library before anything is read (the size of the books that have a text, and the time, from what `overlap` measured). `[thought]` About a third of the text's size on the disk, and a hundred megabytes of text a minute: TX1 measures both and this page is put right.
6. **Made in the background**, a few books at a time, the window staying as fast: stopped and taken up again, across a closing of Armarius; only a file that changed is read again (its date and size, as `overlap` does); a book that left the library leaves the index. Its progress is in "under way".
7. **What is asked**: words, all of them wanted; `"a phrase"`; `-word`; a word's beginning as it is typed (three letters at least). Folded as the cards' search folds. The filters of the library apply (the books of a shelf, of a language, of an author): the cards' index answers them, and the two answers are crossed by the books' identities.
8. **What is answered**: the books, the best first, and for each its three best places, with the part's name and the words around. Twenty-five books a page.
9. **Where it shows.** A page of its own, "In the text" (`text` among the pages; Ctrl+Shift+F; the palette), with its own box. And in the Library, under the head, when words are typed and the index is on: "Also in the text of 12 books", which leads there. The library's own search stays what it is and as fast.
10. **A place found opens the reader there**: the book, the part, and the words handed to the reader's search.
11. **"Books found in others" says what is shared by its name**: the parts of the smaller book found in the larger are named from the larger one's contents. And **"the same text" becomes a duplicate**: it is listed in "Duplicates" with the others, and merged as they are.
12. **The connector gets no tool for it now.** A tool that reads the text of every book is one more thing for the review of the tools (CONNECTOR.md); it is proposed there, not built here.

## The contract between the Rust and the window

TX1 (the Rust) and TX2 (the window) are written at the same time, against this. TX1 is right where the two differ, and writes the change under "Changed while built"; TX3 brings the window to it.

Everything crosses in camelCase. An error is an `AppError`: `{ code, detail }`.

**The index**

```
TextIndex {
  on: boolean
  state: "off" | "making" | "ready" | "stopped"
  books: number          how many books have a text that can be read
  done: number           how many are in the index
  bytes: number          the index's size on the disk
  guessBytes: number     what it would weigh for this library, when off
  guessSeconds: number   how long it would take
  failed: number         books whose text could not be read
}
```

- `text_index() -> TextIndex`.
- `set_text_index(on: boolean) -> TextIndex`. On: the work starts. Off: it stops, and the file is removed.
- `text_index_pause(paused: boolean) -> TextIndex`.
- The event `text-index` with a `TextIndex`, once a second at most while it is made.
- The index follows the library by itself: after `library-changed`, the books changed are read again, quietly.

**The search**

```
TextQuestion { query: string, filters: Filters, cursor: string | null }
TextAnswer { books: TextFound[], total: number, next: string | null, corrected: Correction[] }
TextFound { id: number, places: TextPlace[], more: number }
TextPlace {
  format: string          the file the place was read in
  part: number            which part of that file
  name: string | null     the part's name
  href: string | null     for an EPUB, the part's own address in the book
  fraction: number        where the part starts, as a part of the book
  before: string, match: string, after: string
}
```

- `text_find(question: TextQuestion) -> TextAnswer`. The window asks the books' lines as it does elsewhere (`library_lines`).
- `text_places(id: number, query: string) -> TextPlace[]`: every place in one book, fifty at most, for "12 more".
- Errors: `textOff` (the index is off), `textMaking` is not an error: an index being made answers with what it has, and `TextIndex.state` says so.

**Opening a place**

The window opens the reader as it does today, with one thing more: `{ fraction, href, find: string }`. Nothing crosses to the Rust.

**Books found in others**

- `overlaps_find` answers as today, and each `Part` gains `names: string[]`: the names of the shared parts, six at most.
- `Part.sameText` books are listed by `duplicates` too, with the reason `"sameText"`.

### Changed while built

By TX1, on 2026-12-28. No name and no type of the contract changed; this is what it left open.

- **All the words wanted are in one part** (a chapter), not only in one book; `-word` sets aside the parts that hold it, not the whole book. A question of excluded words alone finds nothing.
- **Only the word being typed is looked for by its beginning**: the last one, with no space after it, outside quotes, from three letters. A word followed by a space is that word. So the window sends the box as it is, its last space included.
- **`done + failed = books` once the index is ready**: `done` counts the books whose text is in it, `failed` those whose files gave none (a scan, a protected file). A book whose file cannot be opened at that moment is in neither, and is looked at again later.
- **`stopped`** is said when the user paused it, and when the work ended before its time: the library is not there, the disk is full. `text_index_pause(false)` takes it up in both cases. An index that is off answers `textOff` to `text_index_pause`.
- **Up to twenty books read again after a change leave the state "ready"**, with no event but the last one; more, and it is "making" again. An event also comes each time the state changes.
- **`guessBytes` and `guessSeconds` are 0 when the index is on**; `done`, `bytes` and `failed` are 0 when it is off.
- **The places of `text_find` come best first, those of `text_places` in the book's order.**
- **`before`, `match` and `after` read as in the book** when put end to end, some 80 characters on each side, cut between two words. `match` is the first of the words there (or the whole phrase). **All three are empty** when the file is not there now or no longer holds the words: the place is still named, and opens.
- **`part`** is the number of the part among those of the file that hold words, from 0. **`name`** is the table of contents' name, else the chapter's own heading, else the name of the part before it; null for a format that does not cut itself (PDF, TXT, RTF, DOCX, ODT). **`href`** is the path in the archive; a `%` of the file's own name is written `%25`.
- **`corrected`** is about words found in no book: at most two of a question, each looked for as the three nearest words of the books that begin with the same two letters.
- **A word in more than 20,000 parts is not put in order of relevance**: the books come by how many of their parts hold it.
- **`cursor`** goes on with the answer of the first page, whatever was written meanwhile.

## Tried, and not tried

Nothing yet.

### What only hands can do

- The index made on a real library: how long, how heavy, and whether the window stays fast meanwhile on a laptop on its battery.
- A word one remembers from a book read years ago.
