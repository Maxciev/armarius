# Converting books

Asked by the maintainer on 2026-11-27: EPUB to MOBI and back, and if possible every other e-book format; PDF to EPUB would be the grail. Librarian finds the e-reader plugged in, knows the formats it opens, and offers by itself to convert the books it cannot open. Every copy is kept: a book that has a MOBI and needs an EPUB ends up with both in its folder.

Work happens on the `book-conversion` branch, merged once the other branches have landed.

## Decisions (2026-11-27)

- **Kobo: KEPUB.** A book sent to a Kobo for the first time goes as a KEPUB, made from its EPUB without asking; the KEPUB stays in the library. A book the Kobo already holds keeps the format it has there.
- **Librarian's own engine, nothing of calibre.** A first version used calibre's converter (installed by the user, then downloaded on demand and lightened from 930 to 280 MB). The maintainer chose to keep nothing of calibre: Librarian converts by itself, in Rust, inside the application. Nothing to install, download or host; the engine adds about a megabyte to Librarian.
- **Every converted copy is kept.** They are small next to the books, and a book is never converted twice.

## What the user sees

- **E-reader page.** On a Kobo, a new book's tile says "sent as KEPUB". A book none of whose formats the reader opens is no longer greyed when it can be converted: its tile says "converted from EPUB into AZW3 on sending". When such books are sent, Librarian says how many will be converted, into what, and that the new copy stays in the library; nothing is converted before the answer (`confirmFirst`). The transfer bar shows the conversion, then the copy.
- **A book's page.** "Convert" offers the formats the book lacks among EPUB, KEPUB and AZW3. The new file appears among the book's files with "from EPUB".
- **Nothing is overwritten.** A format the book already has is never converted again over it; the user's own file always wins over a converted one. A converted file is Librarian's own: it can be made again (see "Later").

## The engine

`src-tauri/src/convert/`. Every format is read into one model of a book in memory (`book.rs`: its details, its files — pages in XHTML, style sheets, pictures, fonts —, the order of its pages, its table of contents), which is what an EPUB holds; the card's details and cover are put over the file's own; then the book is written in the format wanted. Hub and spokes: each new reader gives every output, each new writer takes every input.

| Piece | File | What it does |
|---|---|---|
| Book in memory, EPUB in and out | `book.rs` | EPUB 2 and 3 (NCX or nav), KEPUB; writes EPUB 2 with an NCX, which every reader opens |
| Loose HTML to XHTML | `xhtml.rs` | html5ever (through `dom_query`, already in Librarian for its window) reads HTML as a browser does; written back as well-formed XML, scripts and event handlers left out |
| EPUB ↔ KEPUB | `kepub.rs` | each sentence in a Kobo span, the body in the Kobo's columns, the cover marked; back to EPUB gives every page again byte for byte |
| AZW3 (KF8) out | `kf8.rs` | see below |
| Palm database, PalmDoc | `palm.rs` | the container of MOBI/AZW files and the compression of their text |
| MOBI, AZW, AZW3, PRC in | `mobi/` | (being written) |
| FB2, TXT, HTML, DOCX, ODT, RTF in | `input/` | (being written) |
| PDF in | `pdf/` | (being written) |

Formats made: EPUB, KEPUB, AZW3 — what readers open. Old Mobipocket (MOBI 6) is not made: every Kindle since 2012 opens AZW3. DOCX, RTF, TXT and PDF are formats for other programs, with no use on a reader. Formats read: EPUB, KEPUB, AZW3, AZW, MOBI, PRC, FB2, DOCX, ODT, HTMLZ, HTML, RTF, TXT, PDF. Not read: LIT (Microsoft Reader, dead since 2012), DjVu and comics (pictures of pages, nothing to reflow).

Each run converts into Librarian's data folder (`convert-work/`), not into the library, so a synchronised drive never sees half a file. The output is checked (an EPUB/KEPUB is a ZIP with `META-INF/container.xml`; an AZW3 a Palm database of type `BOOKMOBI`), copied into the book's folder and read back (SHA-256), then added to the card with what it was made from (format, SHA-256 of the source, `Librarian <version>`, date). The earlier card goes to `history/` as for every change.

A file protected against copying (DRM) cannot be converted, and Librarian does not remove protections: the user is told the file is protected.

### AZW3

`kf8.rs` follows calibre's KF8 writer (GPL v3, worked out from what Amazon's kindlegen makes), rewritten around the book model. An AZW3 is a Palm database: a first record with the book's details (MOBI header, EXTH entries), the text cut into PalmDoc-compressed records of 4,096 bytes, indexes, then pictures and fonts. The text is one stream: each page as a "skeleton" (its markup without the body's content) followed by "chunks" of at most 8 KB that the Kindle puts back; style sheets and SVG pictures follow as further "flows". Links point to a chunk and an offset in it, so every element that can be pointed at gets an `aid`. Three indexes (skeletons, chunks, table of contents) with their strings, trailing byte sequences on each text record for moving between chapters, the cover and a 180 × 240 thumbnail, `EBOK` and an ASIN so the Kindle shows the cover and syncs the reading position.

Two things done better than calibre: JPEGs get the JFIF header the Kindle needs and lose their EXIF block (which keeps covers from showing) without being decoded and encoded again — only a photo that EXIF says to turn is; a text too long for one chunk is cut between two words, not in the middle of one.

Each page is checked to go back together from its skeleton and chunks before the file is written; a page that would not is an error, never a broken book.

Tried on 29 real EPUBs (7 earlier test books, 22 picked at random from the maintainer's library, copied aside, the library only read), each AZW3 read back by calibre (installed on the developer's computer as a test tool only): the same words (100 % of the original's 5-word sequences; the one book below 100 % lost only calibre's own "jacket" page, which calibre removes when it reads), the same table of contents entry for entry, `calibre-debug --inspect-mobi` without error, in 0.06 to 0.54 seconds a book, 2 to 15 times faster than calibre; a book with 17 MB of pictures in 0.16 s, the file 30 % smaller than before the JPEG change. `examples/kf8_check.rs` runs the comparison.

### KEPUB

A KEPUB is the Kobo's own flavour of EPUB: each sentence of the text in a `<span class="koboSpan" id="kobo.P.S">` (P counts the paragraphs, S the sentences in one), the body inside `<div id="book-columns"><div id="book-inner">`, the cover marked `cover-image` in the package — what kepubify (MIT) and calibre's KEPUB output do. The Kobo uses the spans for highlights, bookmarks, reading statistics and time left in the chapter, and turns pages faster. Only tags are added: the rest of each page is copied byte for byte, and KEPUB → EPUB takes the same tags away again. On seven real books: 0.06 to 0.23 seconds a book, and back to EPUB every page is identical to the original's.

## Which format, from which file

`src-tauri/src/convert/plan.rs`, a pure function with its tests.

For a book and a reader:
1. If the reader holds the book already (sent by Librarian, or put there by calibre) in a format the book still has and the reader opens well, that format is sent again, replacing the copy where it is: a file whose name or type changes is a new book for the reader, and what was read in it is lost (found on the maintainer's Kobo).
2. If the book has a format the reader opens well, it is sent as it is. The reader's list of formats is already best first. On a Kobo, a book sent for the first time that has an EPUB and no KEPUB is made into a KEPUB first; if that fails, the EPUB is sent, without a word.
3. Otherwise the target is the first format of the reader's list Librarian makes: Kobo → KEPUB, then EPUB; Kindle → AZW3; tolino, Sony, Nook, PocketBook → EPUB.
4. The source is the book's best file to convert from: EPUB, KEPUB, AZW3, AZW, MOBI, PRC, FB2, DOCX, ODT, HTMLZ, HTML, RTF, TXT, then PDF last.
5. A format the reader opens poorly counts as "not well": MOBI and PRC on a Kobo; TXT, RTF and PDF on any reader when the book also has a reflowable file. Then the book is converted, the poor file is not sent.
6. A PDF is sent as a PDF to a reader that opens it; converting it is the user's choice from the book's page (into EPUB only, with a word that the result is to be checked), never automatic.

The plan is one of: send as it is (format); convert (from, to, why: the reader opens nothing / opens it poorly / its own format is better); impossible (no file to convert from, only pages, nothing the reader opens can be made).

## PDF to EPUB, the grail

What comes out depends on what the PDF holds:
- **A novel set in pages (text PDF).** The text of each page, with its position and font, is put back into lines and paragraphs; running headers, footers and page numbers are taken out; hyphens at the ends of lines joined; paragraphs cut by a page break joined; italics kept.
- **A scan.** No text at all: it would need character recognition first. Librarian says so.
- **A comic, a picture book.** Reflowing destroys it: kept as a PDF (or CBZ).

## Later

- **Kept up to date.** A converted file carries the card's details of the day it was made. When the source file or the card's details change, the converted copy is out of date and is made again before it is sent; it is Librarian's own, so replacing it loses nothing.
- **MOBI 6** for Kindles from before 2012, if anyone asks.
- **Several books at once** from the library (a series, a selection), with the total size added to the library shown first.
- **Sending to a Kindle by e-mail** (Send to Kindle accepts EPUB and converts it itself): see the roadmap's integrations.
