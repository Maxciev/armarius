# A reading life

What Armarius keeps of what its user reads, and what it shows of it: a rating asked when a book is finished, a list of books to read, books set aside, statistics by month and by year, goals, and what was read elsewhere brought in (Goodreads, StoryGraph, Hardcover, beside Babelio). What each session has to do is in the [audit](AUDIT.md), "The sessions of the six fields"; this page is what they build, and it is kept up to date as they build it. What the six fields share is in [AFTER-1.0.md](AFTER-1.0.md).

Written on 2026-12-28.

## What is there today

Read in the code on 2026-12-28 `[seen]`.

- **A card says two things of a reading**: `rating`, and `reading { status: "reading" | "read", percent, date, source }`, where `date` is the last day the book was read. Nothing says when a book was finished, how many times, how long it took, nor that it is wanted or was set aside.
- **Who writes them**: the user by hand (`book_set_read`, the stars through the whole form of the book), Armarius's reader (`mark_reading`: "reading" after ten pages turned, "read" at 99 %), an e-reader (`sync_reading`), Babelio's file (`bring_each`). A mark never goes back by itself.
- **The window knows** `read?: "reading" | "read"` and nothing else of a reading; the part read it shows comes from `reading.json`, this computer's.
- **Babelio's import** (`folder/readings.rs`, `Readings.tsx`) reads a file, finds each line's book (ISBN, title and author, series and number, the BnF's original title), shows what it would write with ticks, and writes on the user's word, as one gesture Ctrl+Z takes back. Its lines "to read" are counted and dropped; it keeps no date. What is Babelio's own in it: the French words of a status, the columns' names, the form ", tome N :" of a title, the BnF. The rest serves any file.
- **Hardcover**: Armarius signs in with the leave `read:catalog read:me:content offline_access` and asks the catalogue alone; nothing of the user's own shelves is read, nothing is ever written there. KOReader's "abandoned" and a Kobo's stars are not read.
- **Shelves** are files of the library (`.armarius/shelves/<id>.json`), a list of books in an order, pinned or not in the menu; a key they do not know is kept.
- The window has no chart of any kind, and no library that draws one.

## Decisions

Taken by the main session on 2026-12-28. The journal's "Ideas for the reader" (2026-11-27) is the maintainer's: goals the reader sets, kind words, never a reproach.

1. **When a book was finished is on its card**: `finished`, a list of days at the card's top, one for each time it was read to its end. An earlier version of Armarius keeps the key. It is written when the book becomes read and the day is known (in Armarius's reader: that day; on an e-reader: the day the reader says; from a file: the day the file says), and by hand on the book's page. A book marked read by hand, or several at once, gets no day unless the user gives one: a book read ten years ago is not this month's.
2. **A book set aside** is a third status for the window, `aside`, and a key of its own on the card: `aside`, the moment it was set aside, beside `reading`, which keeps how far it was read. Not a status of `reading`: 0.9.3 shows a status it does not know as "not read" `[seen]` (`folder/index.rs` keeps "read" and "reading" alone), and, worse, writes "reading" over it each time an e-reader that has the book begun is plugged in `[seen]` (`sync_reading`). A key it does not know, it keeps. In 0.9.3 such a book shows as what `reading` says: being read, or not begun.
3. **"To read" is a shelf of the library**, with an identity of its own (`to-read`), made the first time a book is put on it and pinned in the menu: an ordered list, moved by hand, that every computer has. "Read next" on a book puts it there; a book that becomes read leaves it.
4. **The time and the pages are a journal, one file a computer and a year**: `<library>/.armarius/computers/<computer>/journal/<year>.jsonl`, a line for each stretch read in Armarius's reader. Only that computer writes it, at its end: no sync tool ever sees two versions. The statistics read every computer's files. Time is counted while a book is shown and a page was turned in the last two minutes.
5. **Pages are the reader's own**, the ones its foot shows (1,500 characters a page): a stretch's pages are the part read, times the book's pages. A card keeps no number of pages.
6. **What an e-reader read** is known by its marks only (begun, the part read, finished and when), not by its hours: a Kobo's and KOReader's own counts of time are for later.
7. **A rating is asked when a book is finished**, by a small card under the page, never a dialog in the way: the stars, the day (today, another, none), and "Not now". Where the book was finished in Armarius's reader, and where it is marked read on its page. It can be turned off (the layout's one description: `askRating`).
8. **A page "My reading"** in the menu: the year chosen, month by month (books finished, pages, time), the year's books by their covers in the order they were finished, the authors, tags and languages most read, the ratings given. Drawn with the stylesheet and SVG, no library; each chart has its figures as a table for a screen reader. A book finished with no day is counted apart and said.
9. **Goals are the user's own**: books a year, minutes a week, pages a week, each or none; kept with the library (`.armarius/goals.json`). Off until one is set. Shown as a line on the home page and on "My reading"; one kind sentence when one is met, once; nothing when it is not.
10. **One door for what was read elsewhere**: "Bring in what you read", in Settings › My library. A file's kind is found from its first line (Babelio, Goodreads, StoryGraph); Hardcover is asked through the account already signed in. The same screen, the same ticks, the same Ctrl+Z. What is brought: the status (read, reading, to read, set aside), the stars (to the half: StoryGraph's quarters are rounded, and said), the days finished. What is not: the reviews' text, the shelves and tags of the other site (counted and said).
11. **To Hardcover, on the user's press only**: "Send my marks to Hardcover" lists first what would be written there (status, stars, days), book by book, and writes what is ticked. Never by itself. `[thought]` It asks a leave Armarius does not have today (to write the user's own content), so a registration changed at Hardcover and a new sign-in: the maintainer's.
12. **No real account in any session**: Hardcover is stood in for (`ARMARIUS_SOURCES_AT`), from its published schema, read first.

Left out: a public profile, friends, challenges with others; reviews written in Armarius; a Kobo's and KOReader's reading hours; a streak of days (it is a reproach on the day it breaks).

## What is kept, and where

```
book.json gains, at its top
  "finished": [ "2026-03-14", "2027-01-02" ]         days, oldest first
  "aside": "2026-12-28T21:40:12Z"                    when it was set aside; absent for the others
  reading.status stays "reading" or "read"

<library>/.armarius/shelves/to-read.json             a shelf like the others, with  "kind": "toRead"

<library>/.armarius/computers/<computer>/journal/2026.jsonl      one line a stretch
  { "at": "2026-12-28T21:40:12Z", "book": "<card's uuid>", "by": null, "from": 0.412, "to": 0.447, "seconds": 1260, "pages": 19, "with": "armarius" }

<library>/.armarius/goals.json
  { "version": 1, "goals": { "first": { "booksAYear": 24, "minutesAWeek": null, "pagesAWeek": 150, "changed": "…" } } }
```

`by` and the key of `goals` are a person (EVERYWHERE.md, "People"); `null` and `"first"` are the library's first; another is named by their identity (since EV2).

## The contract between the Rust and the window

RL1 (the Rust) and RL2 (the window) are written at the same time, against this. RL1 is right where the two differ, and writes the change under "Changed while built"; RL2's stand-ins are brought to it by the session that joins.

**Marks**

```
Book (the line) gains   read?: "reading" | "read" | "aside",  finished?: string     the last day, when one is known
BookDetails gains       finished: string[]
Filters.read gains      "aside"
Question.order gains    "finished"
```

- `book_set_read(id, read: boolean, on: string | null)`: `on` is the day finished, when `read`.
- `book_set_aside(id: number, aside: boolean) -> Book`.
- `book_finished(id: number, days: string[]) -> Book`: the list, rewritten.
- `book_rate(id: number, rating: number | null) -> Book`: the stars alone, from 0.5 to 5, as one gesture.
- `book_mark_reading` answers as today; the Rust writes today in `finished` when the book becomes read by it.
- A shelf gains `kind?: "toRead"`. `shelf_put { id: "to-read", books, on }` makes the shelf when it is not there. `shelf_order(id: string, books: number[])` puts a shelf's books in the order given.

**The journal**

- `reading_note(book: string, stretch: { from: number, to: number, seconds: number, pages: number }) -> ()`: `book` is the key `reading_save_place` takes. A stretch under twenty seconds is not kept.

**"My reading"**

```
ReadingYear {
  year: number
  years: number[]                      the years that have something, latest first
  months: { books: number, pages: number, seconds: number }[]      twelve
  books: { id: number, on: string }[]  finished that year, in order
  undated: number                      read, with no day
  authors: Count[], tags: Count[], languages: Count[]     the ten most read that year
  ratings: number[]                    how many books at each half star, ten numbers
}
```

- `reading_year(year: number | null) -> ReadingYear`; `null` is this year.
- `goals() -> Goals`, `set_goals(goals: Goals) -> Goals`, with `Goals { booksAYear: number | null, minutesAWeek: number | null, pagesAWeek: number | null }`.
- `goals_now() -> { books: number, minutes: number, pages: number }`: this year's books, this week's minutes and pages (the week starts on Monday).

**What was read elsewhere**

```
ReadingsLook gains      kind: "babelio" | "goodreads" | "storygraph" | "hardcover",  left: { reviews: number, shelves: number }
ReadingFound gains      finished: string[],  toRead: boolean,  aside: boolean
readings_bring's books gain the same three
```

- `readings_look(path: string | null, online: boolean)`: `path: null` asks Hardcover. Errors: `notReadings` (a file of no known kind), `hardcoverNotSignedIn`, and a source's.
- `readings_send_look() -> { books: ReadingSent[] }` and `readings_send(books: ReadingSent[]) -> { sent: number, failed: number }`, with `ReadingSent { id, title, status, rating, finished, there: string | null }`: what Hardcover would be told. Error `hardcoverNoLeave` while the sign-in does not allow it.

### Changed while built

By RL1, on 2026-12-29:

- **`aside` is kept at the card's top**, not in `reading.status` (decision 2). For the window nothing changes: `Book.read` says "aside". A book read is never set aside: `book_set_aside(id, true)` on one writes nothing, and becoming read takes the word away. `book_set_aside(id, false)` gives back "being read" when the book was.
- **`book_set_read`**: with `on` on a book read already, the day is added: read once more. With `read: false` the days finished go too; Ctrl+Z gives them back, and the book's earlier card, with them, is in its `history/` (so in `book_undo`), as each time days are taken off.
- **`book_mark_reading` writes today when the book becomes read by it, not when a book read already is read again**: the window adds that day itself (`book_finished` with the days there are and today).
- **`book_finished` does not change the status.** A day that is none, or after today, is refused: `badDate`, as in `book_set_read`.
- **`book_rate(id, 0)` is `null`.** `Book.rating` is still in half stars, 0 to 10, as it was; what `book_rate` takes is in stars.
- **A book that becomes read leaves "To read" whoever says it** (the window, the reader, an e-reader, a file of readings), and one on it that is read once more too. Ctrl+Z of a mark made in the window, or of a file of readings, puts it back at its place and answers `shelves: true`. What Armarius's reader (`book_mark_reading`) and an e-reader mark is no gesture of Ctrl+Z, as before: the book is put back on the shelf by hand. Their answers do not say that the shelf changed: the window reads the shelves again when a book becomes read. When two books are made one, the shelf is left as it is.
- **The shelf's name in its file is "To read"**, for a version that does not know its `kind`: the window shows its own word.
- **`shelf_order` is no gesture of Ctrl+Z** (as a shelf's name). A book of the shelf it does not name keeps its place; one that is not on the shelf is not put on it. `shelfSmart` for a shelf that is a search.
- **Four kinds of gesture more**: `aside`, `notAside`, `finished`, `rated`.
- **`facets` gains `aside: number`**; the search box has `read:aside`. "unread" still means "not finished", a book set aside among them.
- **An e-reader's book can say "aside"** (KOReader's "abandoned" and "on hold"): `ReaderBook.read.status`. It is taken when it is later than the library's own word. One set aside in the library is being read again once it was read on there since.
- **`goals`, `set_goals`** answer `goalsUnreadable`, `newerLibrary`, `goalsChanged`; a goal under one is none.
- **`reading_year`, `goals_now`** answer `searchNotReady` while the index is made, as the search does. Days, weeks and months are those of the computer that asks. A year's list of the books finished holds a book twice when it was finished twice; the authors, tags, languages and ratings count it once.
- **`reading_note`** keeps nothing, and says nothing, for a book that is not the library's.
- **The window's calls that name a book's days in a conflict of two cards** can meet two fields more, `aside` and `finished`.

By RL2, on 2026-12-29, nothing in the contract; what it left to the window:

- **The card asks the day as "Today" at the end of a book read here, and as "No day" where the book is marked read by hand** (decision 1: a book read ten years ago). "Not now" changes nothing: a book finished in the reader keeps the day it was just given.
- **A book read once more to its end**: the card proposes the day, and it is written on "Save" only. It counts as read once more after ten pages turned; opened at its end, it is not. With the card turned off (`askRating`), the second day is not written: it is given by hand on the book's page.
- **The rating and the day are two gestures**: two presses of Ctrl+Z. Ctrl+Shift+Z does again the last one taken back, so in the order they were made (it took the newest, and was refused: `folder/undo.rs`, `next`).
- **"To read"** is ordered by two arrows a line, which a keyboard has too; there is no dragging inside the list. Its name is shown in the language of the window as long as nobody renamed it.
- **A stretch** ends after two minutes without a page turned (they are counted: the last page was being read), when another tab or page is shown, and when the window is minimised, unless the book is read aloud: it is listened to then.
- **The kind sentence** is said once a year, or once a week, for a goal of that size, on each computer; it stays until Armarius is closed.
- **Pages of a PDF or of a comic** are the file's own.

By RL3, on 2026-12-29:

- **`readings_bring(books, kind)`**: the window says whose file it was (`look.kind`), which is written on the card as the source.
- **`ReadingFound.begun`**: the file says the book was set aside, and it is being read here. It is shown, not ticked. The other way round, a book set aside here is not begun again by a file; "read" passes over both.
- **`ReadingsLook.rounded`**: how many ratings were quarters of a star, taken to the half above.
- **Days come from the lines marked "read" alone**, and one that falls within seven days of a day the card has is the same reading (`marks.rs`, `SAME_READING`): the same book ended on a Tuesday in Armarius and noted there on the Thursday. A day after today, or a month without its day, is dropped.
- **A reading of long ago changes nothing of today's**: a book being read here, that the file says was finished more than seven days before it was last read here, gains the day and stays begun; and a book read already that is on "To read" stays there when a file gives it a day more (it is there to be read again).
- **"To read"** takes the books of the file that are neither begun, read nor set aside here, at the end of the shelf, in the file's order. Babelio's "A lire" too, which was counted and dropped.
- **The BnF** is asked of Goodreads' and The StoryGraph's books only when their ISBN is a French one (978-2, 979-10): it knows the French translations.

By RL4, on 2026-12-29:

- **`readings_look(path: null)`** asks Hardcover. While it runs, `readings-look` says how many books were read; `cancel_readings_look` stops it.
- **`readings_send_look`** answers `{ books, same, missing }`: `same` is there as it is here, `missing` has a mark here and is not found there by its ISBN. **`readings_send`** takes the ids of the books ticked; what is written for each is kept on the Rust's side since the look, and the look is asked again after it. It answers `{ sent, failed, stopped, dated }`: `failed` counts the books not written or not wholly, `stopped` says the user ended it between two books, `dated` names those that may be shown there as finished today and could not be put right.
- **The leave.** `[seen]` in Hardcover's own pages: reading a member's shelves asks for `read:library`, writing on them for `write:library`, and an application may ask no more than it was registered for. Armarius's registration has neither. Asking them today would break the sign-in for everyone, so `SCOPE` (`hardcover_auth.rs`) is unchanged, and **only a personal key opens the shelves**: Settings › Sources offers one under the sign-in. When the maintainer has added the two leaves to the registration, they are added to `SCOPE`; those who are signed in sign in once more. Errors: `hardcoverNoLeave`, `hardcoverNotSignedIn`.
- **Which book is which**: a book that is surely one of the member's shelves (the comparison of the files), else the one Hardcover gives for its ISBN. Never by its title alone.
- **Only forward**: to read, then set aside, then being read, then read. A book set aside here and being read there is shown, not ticked. Stars given there stay; stars alone put no book on the shelves. A book hidden there ("Ignored") is left alone.
- **Set aside** is "Paused" there (4), not "Did not finish" (5); both are "set aside" when they come from there.
- **The days.** A day within seven days of one that is there is the same reading; a month or a year there covers its days. Hardcover may write a day by itself when a book becomes read, and its pages do not say which: Armarius gives such a reading the day it knows, or none, before it goes on to the next book. The day a book is begun there, when it becomes "being read", is left to Hardcover.
- **A reading under way there is its own.** A book read here long ago, and being read there again (or put back on "Want to read"), is not said "read": only its old day is added, as a reading apart. A reading begun there keeps its beginning.
- **A book is read there once more just before it is written**, and left alone when it is not as it was shown. Nothing is ever deleted there. "Stop" is heard between two books.
- **Not brought**: reviews (counted), lists (they ask for a leave of their own).
- **Sixty requests a minute**: about three a book, so twenty books a minute. A request refused for that is asked again. When an answer is lost, or cut, what is there is looked at; a day is never added twice.
- **`hardcover-telling.json`**, in the data folder: a book that becomes read there is written in it before, and taken off once its day is right. Armarius closed between the two would else leave a book of ten years ago finished today, there and, by the next import, here. The next look (either way) ends it first; while it cannot, that book is neither brought nor sent. Only a day within one of the sending's is touched: what the member noted since is theirs. The file is this computer's alone: another one that reads the shelves before this one looks again is given the site's day, ticked, and Ctrl+Z takes it back.

What the files hold:

- **Goodreads** `[seen]` in a public sample: 31 columns, ISBN written `="9780…"`, days `2023/01/31`, a rating of 0 for none. One "Date Read", the last, however many times the book was read. "Exclusive Shelf" is `read`, `currently-reading`, `to-read`, or a shelf of the member's own: named dnf, abandoned, on hold and the like, the book is set aside; any other name says nothing. The series is in the title, "(Discworld, #4; Death, #1)".
- **The StoryGraph** `[seen]` in a public sample for its 23 columns; "Dates Read" as stretches parted by commas, and the statuses `did-not-finish` and `paused`, in the code of several open importers, not in a real file `[thought]`.
- Neither site's own page on its export could be read (one is gone, the other refuses a program): where the window says to ask for the file comes from guides written by others and from an answer of The StoryGraph's staff `[thought]`.

## Tried, and not tried

By RL1: tests alone, on made-up libraries and made-up readers. Not tried: the window, a real e-reader, two computers writing the same library through a sync tool, 0.9.3 itself opening a card of today (a stand-in of how it reads and writes one was).

By RL2: the real program on Windows, on a made-up library of 1,000 books (`window-run.mjs pages`, the steps `life-*`): a book marked read, rated and dated, taken back and done again; "To read" ordered, left by a book read, given back by Ctrl+Z; a book set aside; a book read to its end, its time and its pages in the journal's file; the year; the goals. Not tried: a reading of more than a minute; a PDF or a comic to its end in the real window; the Mac's window and Linux's; a library with years of reading.

By RL3: made-up files in the form of the public samples; in the real program on Windows, one of Goodreads brought in and taken back (`window-run.mjs pages`, `life-brought`). Not tried: a file a member of either site has just exported.

By RL4: a stand-in for Hardcover, made from its public pages, in the Rust's tests and in the real program on Windows (`window-run.mjs pages`, `life-hardcover`): a key pasted, two books brought in, two told, nothing proposed a second time. Not tried: a real account, in either direction.

### What only hands can do

- A real file from Goodreads and one from StoryGraph, the maintainer's or a tester's: what is proposed, then Ctrl+Z.
- Hardcover, with a real account: what is read from it; the leave to write, asked of Hardcover; a mark sent and seen on the site.
- A month of real reading: do the hours and the pages look like the truth.
