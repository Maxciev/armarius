# Fields of one's own

How a user adds fields to their books (a place bought, a loan, a mood, a number of pages), sees them as columns and filters by them; and how calibre's custom columns are taken in. What each session has to do is in the [audit](AUDIT.md), "The sessions of the six fields"; this page is what they build, and it is kept up to date as they build it. What the six fields share is in [AFTER-1.0.md](AFTER-1.0.md).

Written on 2026-12-28.

## What is there today

Read in the code on 2026-12-28 `[seen]`.

- **A card** (`book.json`, `folder/card.rs`) has a fixed list of fields. A key it does not know, at its top, is kept and written back (`extra`); inside a nested part (the series, the reading) it is dropped. `changed` says when each field was last changed, and `sources` where its value comes from.
- **Every change by hand** goes through `folder/edit.rs`: `Edit` for one book, `Change` for several. History, the index and Ctrl+Z follow by themselves.
- **The index** (`folder/find.rs`) keeps, per book, a line of facts (publisher, year, rating…) and labels (`labels(book, kind, value)`, with the kinds tag, format and lang; `kind` is free). `find::write` is the one place that fills them. A filter is a key of `Filters`, which keeps the keys it does not know (a shelf made by a later version is not broken by an earlier one).
- **calibre's custom columns**: only a column of the kind "series" is taken, as the cycle. The others are listed to the user as not taken (`calibre::columns_left`, `CalibreColumns.tsx`). A library taken in keeps calibre's own files where they were, so the values can still be read, by the book's number in calibre (`origin.calibre.id`).
- **In the window** the table's columns are a closed list checked by the compiler (`TABLE_COLUMNS`, `windowSettings.ts`; labels, widths, orders and cells each a `Record` of it), and the one description of the layout names them (`layoutWords.ts`, the assistant's `layoutSchema`).

## Decisions

Taken by the main session on 2026-12-28.

1. **The fields are the library's**: `<library>/.armarius/fields.json`, so every computer that opens the library has them. A field has an identity made once (`f-` and eight hexadecimal characters), a name the user can change, and a kind.
2. **Six kinds**: text, number, date, yes or no, a list (several values, as tags are), a choice (one value among those the user lists). No field computed from others: calibre's "composite" columns are not taken.
3. **The values are on the card**, under one key at its top: `fields`, by the field's identity. An earlier version of Armarius keeps the key and writes it back. `CARD_FORMAT` does not change.
4. **A value changes as any field does**: by `Edit` and `Change`, with `changed["fields.<id>"]` and its source, an entry in `history/`, Ctrl+Z.
5. **A field removed is marked `gone`**; its values stay on the cards. Removing asks first, and says how many books have a value.
6. **In the index**: a text, a choice, a yes-or-no and each value of a list are labels of the kind `f:<id>`; a number and a date are in a table of their own, so that they are put in order and filtered between two values. The search's own table gains the texts, so that a word typed finds a book by its fields.
7. **In the search box** a field is asked by its name before a colon, written without spaces nor accents: `bought:paris`, `pages:>300`, `lent:yes`. A name that is one of Armarius's own words (`title`, `tag`…) is asked with a `#` before it, as calibre writes it.
8. **In the window**: a column of the table, an order, a filter (a list of values with their counts for a text, a list or a choice; two bounds for a number or a date; yes, no or either), a line on the book's page, a field in the form of one book and of several. On the wall, nothing: a cover shows what it shows.
9. **calibre's columns are taken in**, each asked first. When a library is taken in, and at any time later from Settings › My library ("Bring in calibre's columns"), for a library that came from calibre and still has its `metadata.db`. Text becomes text (a list when calibre says it holds several), a long text ("comments") a text, whole and decimal numbers a number, yes/no a yes-or-no, a date a date, a rating a number of stars from 0 to 5, an enumeration a choice with calibre's values, a second series its name and number as a text. A column brought in remembers calibre's label, and is not brought twice.
10. **The layout's one description** takes the columns of fields as it takes the others: by their identity. The assistant's tools (`layout_get`, `layout_try`) say a field by its name.
11. **Fifty fields at most**, a name of forty characters, a text value of 2,000, a list of fifty values.

## What is kept, and where

```
<library>/.armarius/fields.json
{ "version": 1, "fields": [ Field, … ] }

Field {
  id       string    "f-3a9c01de"
  name     string
  kind     "text" | "number" | "date" | "yesNo" | "list" | "choice"
  choices  string[]            for a choice; else absent
  stars    boolean             a number shown as stars (calibre's ratings)
  calibre  string | null       calibre's label, "#bought", when it came from there
  made     string, changed string   RFC 3339
  gone     boolean
}

book.json gains, at its top
  "fields": { "<field id>": string | number | boolean | string[] }
  (a date is "YYYY-MM-DD"; a value absent is a field not filled)
```

The order of `fields` in the file is the order the window shows them in. Two versions of the file are put together field by field, by `changed` (AFTER-1.0.md, "Merges").

## The contract between the Rust and the window

OF1 (the Rust) and OF2 (the window) are written at the same time, against this. OF1 is right where the two differ, and writes the change under "Changed while built"; OF3 brings the window to it.

**The fields**

- `fields() -> Field[]`: those not `gone`, in order.
- `field_create(name: string, kind, choices: string[] | null) -> Field[]`.
- `field_change(id: string, change: { name?: string, choices?: string[], stars?: boolean, before?: string | null }) -> Field[]`. `before` moves the field in front of another, or to the end with `null`. A kind never changes.
- `field_remove(id: string) -> Field[]`, and `field_books(id: string) -> number` to say first how many books have a value.
- The event `fields-changed` when the file changed otherwise than by this window.
- Errors: `fieldNameTaken`, `fieldTooMany`, `fieldNotFound`, `fieldBadValue` (`detail` is the field's name).

**The values**

```
FieldValue = string | number | boolean | string[]
Book (the line the window has) gains   fields?: Record<string, FieldValue>     absent when none
BookEdit gains                         fields: Record<string, FieldValue | null>   null empties one
Change (several books) gains           fields?: Record<string, FieldValue | null>
```

**Asking**

```
Filters gains   fields?: Record<string, FieldFilter>
FieldFilter = { is: string[] }                       text, list, choice: one of
            | { from?: number | string, to?: number | string }   number, date
            | { yes: boolean }
            | { filled: boolean }                    any kind: has a value, or has none
Question.order may be "field:<id>"
Facets gains    fields: Record<string, Count[]>      for text, list, choice and yes or no; the forty most used values
```

**calibre**

- `calibre_columns()` answers as today, and each column gains `as: kind | null` (null: not taken, with `kind` "composite") and `field: string | null` (the field it already became).
- `calibre_columns_bring(labels: string[]) -> { fields: Field[], books: number, failed: number }`, with the event `books-each` as the other works on several books, and `cancel_books_to_each`. One gesture, taken back by Ctrl+Z.
- `library_adopt` takes `columns: string[]`: the labels to bring in with the books.

### Changed while built

By OF1, on 2026-12-28. OF2 and OF3 read this.

**The fields**

- A field's name is known by its letters and digits alone, without capitals nor accents: "Bought at", "bought-at" and "Bôughtat" are one name (`fieldNameTaken`), and `boughtat:` asks it in the search box.
- One more error: `fieldName`, an empty name. And three that a file may cause: `fieldsUnreadable` (the file is damaged: it is never written over), `newerLibrary` (written by a later version), `fieldsChanged` (another program wrote it three times in a row meanwhile).
- `choices` holds 200 values at most. One taken out of it stays on the books that have it: `book_update` accepts a value the book has already, `books_edit` does not.
- A conflict copy of `fields.json`, settled on the page of what does not go together: whichever version is kept, the fields only the other has are added to it, and `fields-changed` is sent. Since EV1 the two are put together field by field without asking (`folder/together.rs`), and only a version that cannot be read comes to that page.
- `field_remove` is a gesture, taken back by Ctrl+Z: of the kind `fieldRemoved`, named by the field. Making or changing a field is none, as for a shelf.
- `library_undo` and `library_redo` (`Turned`) gain `fields: boolean`: the fields are to be asked again, as `shelves` says of the shelves.

**The values**

- An empty text, an empty list, an empty choice and `null` all empty the field.
- A number is kept to fifteen digits.
- A date is typed as the publication's: "2026" is kept as "2026-01-01", "2026-11" as "2026-11-01".
- A number shown as stars is from 0 to 5.
- `book_update` leaves alone a field its `fields` does not name, and an edit without `fields` changes none.
- `Book.fields` holds every value of the card, those of a field removed too: a value whose identity is not in `fields()` is not shown.
- Where two versions of a card differ (`found_*`, and two books made one), each field of one's own is a line of its own, named "fields.<id>", and is chosen as such: the window says the field's name.
- Where a value comes from (`Details.sources`, under "fields.<id>"): `manual`, or `calibreColumn` with the parameter `column` ("#bought"). A value taken in with the library says nothing, as calibre's other fields.

**Asking**

- `{ yes: false }` finds the books that say no; those that say nothing are `{ filled: false }`. In `Facets.fields`, a yes-or-no counts the values "yes" and "no".
- `{ to: "2026" }` holds the whole year, `{ to: "2026-11" }` the whole month.
- `library_facets` leaves a field with no value out of `fields`.
- In the search box: a word asked of a text, a list or a choice begins a word of its value (`bought:par`), words in quotes follow each other (`bought:"rue de paris"`); a number takes `300`, `>300`, `<=300`, `300+` and `100..300`; a date takes a year, a month or a day, the same signs and `2025..2026-03`; both take `none` and `any`, as `rating` does; a yes-or-no takes `yes`, `no`, `none` and `any`. What means nothing for the field is looked for as words. `#` may stand before any field's name.
- The books without a value come last in the order `field:<id>`, whichever the way, by title.

**calibre**

- A column's `kind` stays calibre's own word; `as` is what it becomes. A second series is now listed, with `kind` "series". `Report` (`library_adopt`) and the answer of `calibre_columns_bring` gain `cut: number`: the values longer than 2,000 characters, or lists of more than 50, which were cut (calibre's file still has them whole).
- `calibre_columns_bring` also answers `stopped: boolean` and `changed: Book[]`, the books as they are now, as `books_edit` does. Its gesture is of the kind `columnsBrought`; its `name` is empty.
- A column brought twice makes one field. The second time, its values go to the books that have none and were never changed by hand: a value typed, or emptied, stays so. A column whose field was removed says `field: null`; brought again, that field comes back.
- Bringing the columns renames no folder and no file, unlike an edit by hand: calibre may still open the library. One Ctrl+Z empties what was given, then removes each field made that no book has a value in any more (one typed since keeps its field, and is said in `left`).
- A column whose name another field has is named with a number ("Bought 2").
- `calibre_columns_bring` answers `notCalibreLibrary` when the library's folder has no `metadata.db`.
- A field removed, then brought back by its column, finds again the values the cards had kept; Ctrl+Z takes back what was given and leaves that field, said in `left`.

**By OF2 (the window), on 2026-12-28.** Written against OF1's list as it stood that evening. For OF3:

- The window asks `fields` again after every action undone or redone, whatever `Turned.fields` says, at the event `fields-changed`, and when another library is opened.
- A column of the table, or an order, naming a field the open library does not have stays kept and is not shown (the order is then "Recently added"): the field comes back with Ctrl+Z, and another library may have it. It is kept when the user changes the other columns too.
- A library written before the fields, or a Rust that does not know the command `fields`, shows none of it: no part in Settings, no filter.
- The form sends only the fields that changed. It refuses by itself a number or a date it cannot read, a text over the limit, a choice without values.
- A choice removed from a field but still on a book stays offered on that book alone; the form of several books offers only what the field offers.
- Calibre's columns are ticked at first when they hold something and can be brought in; one that is computed ("composite") is named, not offered.
- What was left to OF3 (the assistant's layout, the run, the two sides' types, the README) is done, just below.

**By OF3 (the two joined), on 2026-12-29.**

- **The names and the shapes written by hand on each side were compared**: `Field`, `Change`, `FieldFilter`, `CalibreColumn`, the answers of the six commands and of `library_undo` are the same. Nothing had to change for the two to meet.
- **The window refuses a whole number of more than fifteen digits** ("too long") when keeping fifteen would change it; the digits after the point beyond the fifteenth are dropped, as the Rust drops them.
- **A conflict copy of `fields.json` has its own words** on the page of the folder: "The list of your own fields", and that the fields only the other version has are added whichever is kept.
- **An assistant is told of the fields apart**: `layout_get` answers `fields: [{ column, name, kind }]`, and the `schema` names each by its column alone (`field:f-3a9c01de`). A field's name may come from a library made by somebody else, so it is said to be written by others; in the schema it would have passed for a word of Armarius's.
- **`books_find` asks a field by its name** (`pages:>300`, `bought:paris`), as the search box does.
- **`book_get` does not give the fields' values.** What is on a card is not given to an assistant until somebody chose that it is; nobody did for these. The maintainer's to say. *Said on 2026-12-31: yes, behind a switch of its own; see just below.*

**Given to an assistant, once allowed** (2026-12-31): Settings › Assistant has a switch, "Read what your own fields hold", off until it is ticked. On, `book_get` gives `fields: [{ name, kind, value }]`, said to be written by others; off, nothing of what the fields hold is in any answer, though a search by a field still says which books match. The whole is in [CONNECTOR.md](CONNECTOR.md), "What the user's own fields hold".

## Tried, and not tried

**OF1, 2026-12-28.** Tried by tests, on made-up libraries: each kind written, read, filtered, searched and put in order; a field removed and brought back; a card written by code that does not know the fields; two versions of a card and of `fields.json` put together; a made-up calibre database with a column of each kind, taken in and brought later, twice, taken back and done again. Measured at 10,000 books without a field (the journal).

Not tried: a `metadata.db` calibre itself wrote with columns; the speed of a library whose 10,000 books have values; two computers with a sync tool; the commands called by the window.

**The window (OF2)**: tests on the stand-in `src/ownFieldsLocally.ts`, which answers as the contract says, and looked at in a browser on a made-up library of 64 books. Not tried: the Rust, Armarius's own window, a date typed in WebKit, an assistant asking for a layout with fields.

**The two joined (OF3), 2026-12-29.** In the application built for release, on Windows, on copies of made-up libraries, each step checked in the index or in the files (`window-run.mjs pages --only "fields-*"`): a field of each kind made; a book's filled in its form; five books given two values at once, taken back and given again; the columns, the order both ways; a filter, a field asked by its name; one removed and back; calibre's columns, one of each kind, brought to forty books and taken back; two versions of `fields.json`; an assistant (the run's own client) told of the fields. And a library of 12 books **written by calibre's own `calibredb`** with a column of each kind, taken in at the first opening: every value arrived as calibre lists it, the day typed in Paris and kept as 23:00 the evening before in universal time included. calibre then opened that library again (`calibredb list`): the 12 books and all their columns as they were.

Not tried: a real library of a user's; calibre's own window on the library afterwards; two computers with a sync tool; the speed when 10,000 books have values; the Mac and Linux windows (a date typed in WebKit); a real assistant; Armarius 0.9.3 on a library with fields.

### What only hands can do

- A copy of a real calibre library with columns of its own (line D5 of the check-list): each kind, a column of several values, a rating.
- A library with fields opened by Armarius 0.9.3: the values still there after a book is edited.
