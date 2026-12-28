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

**By OF2 (the window), on 2026-12-28.** Written against OF1's list as it stood that evening. For OF3:

- The window asks `fields` again after every action undone or redone, whatever `Turned.fields` says, at the event `fields-changed`, and when another library is opened.
- A column of the table, or an order, naming a field the open library does not have stays kept and is not shown (the order is then "Recently added"): the field comes back with Ctrl+Z, and another library may have it. It is kept when the user changes the other columns too.
- A library written before the fields, or a Rust that does not know the command `fields`, shows none of it: no part in Settings, no filter.
- The form sends only the fields that changed. It refuses by itself a number or a date it cannot read, a text over the limit, a choice without values.
- A choice removed from a field but still on a book stays offered on that book alone; the form of several books offers only what the field offers.
- Calibre's columns are ticked at first when they hold something and can be brought in; one that is computed ("composite") is named, not offered.
- **Left to OF3**: `connector/layout.rs` does not know `field:<id>` (the window's description, `layoutWords.ts`, says each by its name and shows how); `window-run.mjs` has no page with fields; the names `Field`, `FieldValue`, `FieldFilter` are written by hand in `src/ownFields.ts`, to be compared with the Rust's; the README.

## Tried, and not tried

**The window (OF2)**: tests on the stand-in `src/ownFieldsLocally.ts`, which answers as the contract says, and looked at in a browser on a made-up library of 64 books. Not tried: the Rust, Armarius's own window, a date typed in WebKit, an assistant asking for a layout with fields.

### What only hands can do

- A copy of a real calibre library with columns of its own (line D5 of the check-list): each kind, a column of several values, a rating.
- A library with fields opened by Armarius 0.9.3: the values still there after a book is edited.
