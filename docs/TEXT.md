# The text of the whole library

How Armarius searches inside every book at once, without a connection, and what it says of the books found in others. What each session has to do is in the [audit](AUDIT.md), "The sessions of the six fields"; this page is what they build, and it is kept up to date as they build it. What the six fields share is in [AFTER-1.0.md](AFTER-1.0.md).

Written on 2026-12-28. The question was left open on 2026-11-28 (the journal, "A whole series in "To organize""): an index of the whole text, or of the first and last pages only. It is answered here: the whole text.

## What is there today

Read in the code on 2026-12-28 `[seen]`.

- **The index of the cards** (`<data>/index.db`, `folder/index.rs`, `folder/find.rs`) is SQLite with its own full-text table (FTS5, rusqlite's own SQLite): titles, authors, series, tags, publishers, identifiers, formats, summaries. It keeps no text (`contentless_delete`), folds accents and case, and sets Chinese, Japanese and Thai characters apart (`fold`). It weighs 613 MB at 100,000 books.
- **A book's text** is read by `bookfile::text(path) -> Option<String>`: EPUB, KEPUB, AZW3, MOBI, AZW, PRC, FB2, DOCX, ODT, RTF, TXT and PDF; the whole text, one line a paragraph, 20 MB at most. **It says neither the chapter nor the place.** Comics, DjVu and scanned PDFs give nothing.
- **"Books found in others"** exists (`folder/overlap.rs`, `<data>/texts.db`): the prints of one sentence in four of each book, kept by the book's identity and its file's date, so that only a changed file is read again; a work that can be stopped, with its progress. It finds a book whole inside another and the same text under two titles. It did not say which stories are shared by their names, nor offer "the same text" as a duplicate: since TX4 it does.
- **Measured on 2026-11-28**, on the maintainer's 1,879 books: every text read in about 1 minute 40 the first time, then seconds.
- `examples/make_library.rs` writes book files of a few bytes: it cannot measure a search in the text as it is.

## Decisions

Taken by the main session on 2026-12-28.

1. **The whole text is indexed**, not the first and last pages. The word looked for is as often in chapter 12 as on the copyright page, and an index that answers "not found" for a word the book holds is worse than none.
2. **In a file of its own, on this computer**: `<data>/text.db`. Not in `index.db`, whose budgets it must not touch, and not in the library: it can be thrown away and made again. SQLite FTS5 again: no new engine, no new licence.
3. **One line a part of a book.** A part is a chapter of an EPUB, an AZW3 or an FB2 as the book cuts itself, and some 20,000 characters of the others (a PDF: its pages gathered to that length). So a place found is a part, with its name and where it starts; the reader opens there and looks for the words with its own search (READER.md, decision 7).
4. **No text is kept**, as in the index of the cards. The words shown around a place found are read again from the book, for the few places shown.
5. **Off until the user turns it on**, from the page that would use it: the page says what it costs for this library before anything is read (the size of the books that have a text, and the time). `[measured]` on 2026-12-29, on made-up books: **37 MB on the disk for 100 MB of text, and 23 MB of text read in a second** ("Measured", below); it had been thought a third, and a hundred megabytes a minute. The guess shown counts 40 MB for 100 and 10 MB a second, for a slower computer.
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

**The index (TX1, 2026-12-29).** No name and no type of the contract changed; this is what it left open.

- **All the words wanted are in one part** (a chapter), not only in one book; `-word` sets aside the parts that hold it, not the whole book. A question of excluded words alone finds nothing.
- **Only the word being typed is looked for by its beginning**: the last one, with no space after it, outside quotes, from three letters. A word followed by a space is that word. So the window sends the box as it is, its last space included.
- **`done + failed = books` once the index is ready**: `done` counts the books whose text is in it, `failed` those whose files gave none (a scan, a protected file). A book whose file cannot be opened at that moment is in neither, and is looked at again later.
- **`stopped`** is said when the user paused it, and when the work ended before its time: the library is not there, the disk is full. `text_index_pause(false)` takes it up in both cases. An index that is off answers `textOff` to `text_index_pause`.
- **Up to twenty books read again after a change leave the state "ready"**, with no event but the last one; more, and it is "making" again. An event also comes each time the state changes.
- **`guessBytes` and `guessSeconds` are 0 when the index is on**; `done`, `bytes` and `failed` are 0 when it is off.
- **The places of `text_find` come best first, those of `text_places` in the book's order.**
- **`before`, `match` and `after` read as in the book** when put end to end, some 80 characters on each side, cut between two words. `match` is the first of the words there, or the whole phrase (since 2027-01-02, all the words typed where they follow each other: “A sentence typed”, below). **All three are empty** when the file is not there now or no longer holds the words: the place is still named, and opens.
- **`part`** is the number of the part among those of the file that hold words, from 0. **`name`** is the table of contents' name, else the chapter's own heading, else the name of the part before it; null for a format that does not cut itself (PDF, TXT, RTF, DOCX, ODT). **`href`** is the path in the archive; a `%` of the file's own name is written `%25`.
- **`corrected`** is about words found in no book: at most two of a question, each looked for as the three nearest words of the books that begin with the same two letters.
- **A word in more than 20,000 parts is not put in order of relevance**: the books come by how many of their parts hold it.
- **`cursor`** goes on with the answer of the first page, whatever was written meanwhile.
- **A file that is not on this computer is not fetched** (a cloud folder that frees the room): a book of which only that is left is in neither `done` nor `failed`, and is read once its file is back; one already in the index stays in it, found without the words around.
- **A book being written by another part of Armarius** (a conversion) is waited for half a second by a search, then its places come without their words.

**The window (TX2, 2026-12-28).** The contract is followed as written. What it left unsaid, and what the window does:

- The library's filters are the page's too: one set, changed from either. The books of a shelf are not one of the `Filters`, so a search in the text does not keep to a shelf.
- A word is asked from three letters on, or from one sign in Chinese, Japanese, Korean and Thai. A query that only leaves words out is not asked.
- The Library's line shows only while `state` is `"ready"`, and not for a query with a field (`author:`), which the text does not know.
- An answer given while the index is made is asked again once, when it is whole; not at each book read, which would move the answer under the eyes.
- An event `text-index` that comes before the answer to `set_text_index(true)` is kept: it is newer than that answer.

**The two joined (TX3, 2026-12-29).** The window's types were the Rust's, field for field. What was brought together:

- **The box is sent with its last space**, so that a word typed whole is not looked for as the beginning of others; the space is not shown in "12 books contain…".
- **`find` is `match`** (but for words that do not follow each other, since 2027-01-02), the words as they are in the book, not as they were typed: a word half typed, or one with a wrong letter, is not there. None is handed over when `match` is empty. The reader's search (RD2) opens with them and goes to the first of them from the place on: the one the page showed.
- **A place asked for is looked at, not read.** The page where the book was left stays the one kept, in the reader's memory and on the card, until ten pages in a row have been turned forward, or ten heights of the window in a chapter scrolled (what already counts as reading, `TURNS_TO_COUNT`; going from one place found to the next turns none), or the reader has come back to the page left: "Back to where I was" leads there, for a book already open and for one that was not. A book never opened is not begun by it. A book closed to make room for others while it is looked at comes back at the place looked at. This holds for every place asked through `readBook`, whoever asks.
- **An address is asked only of the file it was found in**: opened in another of its formats, the book goes to `fraction`.
- **The Library's line still asks a whole `text_find` for its total.** At 10,000 books a word answers in 26 ms, 400 ms after the last key: a question that only counts would spare nothing one can see.

**A sentence typed (M-TX2b, 2027-01-02).** No name and no type of the contract changed, nor which books and parts are found.

- **Words that follow each other in the text, in the order typed, are one place**: `match` is all of them, wherever in the part they are. The parts that hold them so come before those that hold the same words apart, within a book and among the books; then the order is the one there was. `text_places` stays in the book's order, and such a part is never among those left out after fifty.
- **Signs and the ends of lines between the words do not count**, as in a phrase between quotes. The last word may be only begun; a word found in no book is looked for as its nearest ones there too.
- **The reader is given `match` when it holds every word asked.** Otherwise (the words are in the part, but apart) `match` is still the first of them, and the reader is given the passage's own words: six, from that one on, or before it at the end of a part (`toFind`, `textSearch.ts`). One common word alone is no longer looked for through the book.
- **Two words the page shows apart are two words**, in the index (`plain`, `bookfile.rs`) and in the reader's search (`text-walker.js`): the end of a line however its mark is written (`<br class="…"/>`), of a paragraph, a title, a cell, a list's line, a section, or the beginning of one. `w:br`, `w:tab`, `text:s` and `text:tab` too, whatever they say besides.
- **The index is of version 2**: one made before is made again whole, by itself, when Armarius opens.

**Books found in others (TX4, 2026-12-29).** `names` and the reason `"sameText"` are as written. What was left open:

- **`names` is empty** when the two are the same text, when the larger book does not cut itself in parts (a PDF, a plain text), and for parts that have a number for all name: from three "Chapter 1", "Chapter 2" on in a book, none is named.
- **A part is found in the other book** when half of its sentences kept are there, and three at least.
- **`sameText` asks more than four sentences in five shared both ways**, which let a novel and the same novel with a novella more be called the same; merged, the novella went to the bin. The two books are read again: no passage of some 50 sentences in one that the other lacks, lengths within 5 % of each other, 20,000 letters at least (of an album, only the publisher's pages are read). Otherwise the pair is shown with its share and its names.
- **`duplicates` lists what the last comparison wrote** (the table `same` of `texts.db`); it compares nothing itself. A pair one of whose books has another file since is no longer listed.
- **Such a pair is a case of two books**, and joins no third: a book with the wrong file would put two novels in one case. It is not listed when the cards say two numbers of a series, or two languages.
- **A caution of its own**, `"textTitlesDiffer"`: the same text under two titles may be another edition, where the same file under two titles is a mistake in one.

## Measured

By TX1, on 2026-12-29: `measure --text new`, in release, on libraries of `make_library --words 60000` (every book an EPUB of 60,000 words in chapters of 3,000, twelve languages), on the maintainer's desktop computer, with other sessions building on it at the same time (its processor at 44 % just after the first). Four books read at a time. Eleven runs a search, the median and the worst; an answer is a page as the window gets it, the words around read again from the files.

| | 1,000 books | 10,000 books |
|---|--:|--:|
| The text they hold | 466 MB | 4,711 MB |
| The index on the disk | 176 MB | 1,711 MB |
| …for 100 MB of text | 37.8 MB | 36.3 MB |
| Time to make it | 12.5 s | 3 min 24 s |
| One word, in a third of the books | 13.7 ms (15.2) | 26.1 ms (33.6) |
| One word, in one book in eight | 10.6 ms (14.4) | 13.8 ms (15.1) |
| The most common word of the language | 45.9 ms (53.8) | 46.7 ms (52.9) |
| Three letters of a word being typed | 11.7 ms (13.6) | 16.2 ms (18.5) |
| Two words | 3.7 ms (7.2) | 8.1 ms (9.5) |
| A phrase of three words | 31.7 ms (35.3) | 5.9 ms (6.9) |
| The two most common words, as a phrase | 107 ms (114) | 393 ms (433) |
| A word with a wrong letter | 10.9 ms (11.5) | 16.3 ms (19.0) |
| Every place of one book | 3.1 ms (6.6) | 3.8 ms (5.1) |

- **The memory taken while it is made**: 379 MB at the most for the whole of `measure` at 10,000 books, the books' cards and the words it draws from included.
- **On plain English** (the pages of `docs/`, 2.4 MB), the same table weighs 40 MB for 100 MB of text: the made-up words do not flatter it.
- **The room left free in the file** while it is made, a fifth of it at 1,000 books on a loaded computer (215 MB for 176), is given back at the end.
- **In the window** (TX3, `window-run time --text`, in the last series twelve starts at 1,000 books and five at 10,000, other sessions building on the same computer): a word typed key by key, from its last key to the books drawn, 57.6 ms at 1,000 books (52.5 to 79.1) and 242 ms at 10,000 (107 to 275); the slowest key to its letter shown, 13.9 and 11.5 ms.
- **The ceilings** (TX3), in the workflow's job `budgets`: ten runs on ten of GitHub's Windows computers, on 10,000 books of 6,000 words (471 MB of text: with 60,000 the job would take some ten minutes more). The slowest of three words, medians of 15.1 to 21.3 ms: ceiling 42.6. A word being typed, 7.1 to 10.2: ceiling 20.4. The index, 43.6 to 43.8 MB for 100 MB of text (short books weigh more): ceiling 48. Made there in 19 to 50 s, one book at a time.

- **Books found in others** (TX4): 300 made-up books of 60,000 words, 100 volumes that hold three of them each, 20 books twice. 3.5 s the first time; 2.8 to 3.0 s the next ones. On the 300 books alone, which share nothing, the next ones take 0.1 s: the rest is the reading again of the 120 books that hold others and of the 20 pairs, four at a time.

## Tried, and not tried

**The index (TX1, 2026-12-29)**

- **Tried**, by tests on made-up libraries: what "Done when" asks of TX1, one by one; a damaged file and one of another version, made again; the library taken away and given back; a file held by another program; a file marked as a cloud folder marks what it keeps away.
- **Not tried**: a real library; real books, whose files are heavier for the same text and among which are PDFs, slower to read (nothing here says how long a library of PDFs takes); a disk that turns, or a share; a real cloud folder; the window while the index is made; the Mac and Linux beyond their builds.
- **Known and left**: a file whose reading breaks in the middle, on a share, may be indexed without the chapters that failed. A PDF in which no paragraph is told from the next is one part, however long.

**The window (TX2, 2026-12-28)**, on stand-ins only (`src/madeUpText.ts`: made-up texts, its own ranking).

- Tried: 19 tests; every state looked at in light, dark and light oak, at 1,280 by 820, 900 by 600 and 400 by 600, in English and German; a place opened by the real reading engine on a made-up EPUB of four chapters, its parts at the addresses given and then at others: the four places opened the four right chapters both times, the book being open already for three of them.
- Not tried: the real index, so no figure of time or size (the guesses shown in the pictures are the stand-in's); the window of the application; a book whose parts are of unequal length and whose place has no address, where `fraction` could fall at the end of the part before; a place in a PDF or an AZW3; Arabic and Hebrew looked at on the page.

**The two joined (TX3, 2026-12-29)**, in the real window, on Windows.

- Tried, on 1,000 made-up EPUBs of 60,000 words: the index made from its page (12 to 14 s, 176 MB; 40 s and 157 MB were announced), a word typed and the books that hold it counted from their files (296 both ways), a place found opened on the very word with the search beside it, two pages turned, the page kept unchanged, "Back to where I was", the Library's line, the index removed; in light at 1,280 by 820 and 400 by 600 in English, dark at 900 by 600 and light oak at 400 by 600 in German, light oak at 1,280 by 820 in English.
- Not tried: a place in a PDF or an AZW3 in the window (by tests of the Rust only); a real library; the window's speed while an index is made on a laptop; the Mac and Linux.

**Books found in others (TX4, 2026-12-29)**

- Tried, in the real window on Windows, on the library above: the comparison, its names, the 20 pairs in "Duplicates", one merged and taken back by Ctrl+Z. By tests: a story more on either side, poems, an edition mended in one sentence in ten, albums, a third book, two volumes, a translation, a file changed, two books set apart.
- Not tried: a real library; a scanned book against its EPUB; the time a library with many large collections takes.
- Known and left: a piece shorter than some 45 long sentences, or verse up to 5 % of the letters, can be in one book of a pair only. Two copies of a story under 20,000 letters are shown as "100% of its text is found there", not as duplicates.

### What only hands can do

- The index made on a real library: how long, how heavy, and whether the window stays fast meanwhile on a laptop on its battery.
- A word one remembers from a book read years ago.
