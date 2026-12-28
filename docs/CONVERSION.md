# Converting books

Asked by the maintainer on 2026-11-27: EPUB to MOBI and back, and if possible every other e-book format; PDF to EPUB would be the grail. Armarius finds the e-reader plugged in, knows the formats it opens, and offers by itself to convert the books it cannot open. Every copy is kept: a book that has a MOBI and needs an EPUB ends up with both in its folder.

Work happens on the `book-conversion` branch, merged once the other branches have landed.

## Decisions (2026-11-27)

- **Kobo: KEPUB.** A book sent to a Kobo for the first time goes as a KEPUB, made from its EPUB without asking; the KEPUB stays in the library. A book the Kobo already holds keeps the format it has there.
- **Armarius's own engine, nothing of calibre.** A first version used calibre's converter (installed by the user, then downloaded on demand and lightened from 930 to 280 MB). The maintainer chose to keep nothing of calibre: Armarius converts by itself, in Rust, inside the application. Nothing to install, download or host; the engine adds about a megabyte to Armarius.
- **Every converted copy is kept.** They are small next to the books, and a book is never converted twice.

## What the user sees

- **E-reader page.** On a Kobo, a new book's tile says "sent as KEPUB". A book none of whose formats the reader opens is no longer greyed when it can be converted: its tile says "converted from EPUB into AZW3 on sending". When such books are sent, Armarius says how many will be converted, into what, and that the new copy stays in the library; nothing is converted before the answer (`confirmFirst`). The transfer bar shows the conversion, then the copy. The book is free while it is converted: it is sent from where it is by the end, its file on the reader named after the title it has by then (inside an AZW3 the title stays the one it was made with). A book taken out of the library once the sending has begun, before its turn, is not sent, and the report names it.
- **A book's page.** "Convert" offers the formats the book lacks among EPUB, KEPUB and AZW3, a PDF included (with a word that the result is to be checked). The new file appears among the book's files with "from EPUB". A comic kept as a CBR is offered a CBZ, and nothing else (2026-12-23).
- **A book that is only a PDF, on the E-reader page** (2026-12-07). Its tile says "PDF, or KEPUB if you choose it when sending". When such books are sent, Armarius asks whether to send the PDFs as they are (their pages as printed) or to make them into the reader's own format first, the text flowing to fit the screen: two buttons, "Convert into KEPUB" and "Send the PDF". A PDF that gives no flowing copy (a scan) is said so and sent as a PDF.
- **Nothing is overwritten.** A format the book already has is never converted again over it; the user's own file always wins over a converted one. A converted file is Armarius's own: it can be made again (see "Later").

## The engine

`src-tauri/src/convert/`. Every format is read into one model of a book in memory (`book.rs`: its details, its files — pages in XHTML, style sheets, pictures, fonts —, the order of its pages, its table of contents), which is what an EPUB holds; the card's details and cover are put over the file's own; then the book is written in the format wanted. Hub and spokes: each new reader gives every output, each new writer takes every input.

| Piece | File | What it does |
|---|---|---|
| Book in memory, EPUB in and out | `book.rs` | EPUB 2 and 3 (NCX or nav), KEPUB; writes EPUB 2 with an NCX, which every reader opens |
| Loose HTML to XHTML | `xhtml.rs` | html5ever (through `dom_query`, already in Armarius for its window) reads HTML as a browser does; written back as well-formed XML, scripts and event handlers left out |
| EPUB ↔ KEPUB | `kepub.rs` | each sentence in a Kobo span, the body in the Kobo's columns, the cover marked; back to EPUB gives every page again byte for byte |
| AZW3 (KF8) out | `kf8.rs` | see below |
| Palm database, PalmDoc | `palm.rs` | the container of MOBI/AZW files and the compression of their text |
| MOBI, AZW, AZW3, PRC in | `mobi/` | Palm database, PalmDoc and HUFF/CDIC text, old Mobipocket (MOBI 6) and KF8 (the KF8 part of a joint file first), its indexes, pictures, fonts, cover and table of contents; a protected file is told apart and refused |
| FB2, FBZ, TXT, HTML, HTMLZ, DOCX, ODT, RTF in | `input/` | each into XHTML pages: FB2 sections and notes, paragraphs and headings found in plain text (and its encoding guessed), Word and OpenDocument styles made into italic, bold and headings, RTF groups and code pages; pictures kept |
| PDF in | `pdf/` | the text of each page put back into a flowing book, with its pictures (`pictures.rs`; see below), pdfboss (MIT or Apache 2.0, pure Rust) reading the PDF itself |

Formats made: EPUB, KEPUB, AZW3 — what readers open. Old Mobipocket (MOBI 6) is not made: every Kindle since 2012 opens AZW3. DOCX, RTF, TXT and PDF are formats for other programs, with no use on a reader. Formats read: EPUB, KEPUB, AZW3, AZW, MOBI, PRC, FB2, FBZ, DOCX, ODT, HTMLZ, HTML, RTF, TXT, PDF. Not read: LIT (Microsoft Reader, dead since 2012), DjVu and comics (pictures of pages, nothing to reflow).

Each run converts into Armarius's data folder (`convert-work/`), not into the library, so a synchronised drive never sees half a file. The output is checked (an EPUB/KEPUB is a ZIP with `META-INF/container.xml`; an AZW3 a Palm database of type `BOOKMOBI`), copied into the book's folder and read back (SHA-256), then added to the card with what it was made from (format, SHA-256 of the source, `Armarius <version>`, date). The earlier card goes to `history/` as for every change.

A file protected against copying (DRM) cannot be converted, and Armarius does not remove protections: the user is told the file is protected.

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
1. If the reader holds the book already (sent by Armarius, or put there by calibre) in a format the book still has and the reader opens well, that format is sent again, replacing the copy where it is: a file whose name or type changes is a new book for the reader, and what was read in it is lost (found on the maintainer's Kobo).
2. If the book has a format the reader opens well, it is sent as it is. The reader's list of formats is already best first. On a Kobo, a book sent for the first time that has an EPUB and no KEPUB is made into a KEPUB first; if that fails, the EPUB is sent, without a word.
3. Otherwise the target is the first format of the reader's list Armarius makes: Kobo → KEPUB, then EPUB; Kindle → AZW3; tolino, Sony, Nook, PocketBook → EPUB.
4. The source is the book's best file to convert from: EPUB, KEPUB, AZW3, AZW, MOBI, PRC, FB2, DOCX, ODT, HTMLZ, HTML, RTF, TXT, then PDF last.
5. A format the reader opens poorly counts as "not well": MOBI and PRC on a Kobo; TXT, RTF and PDF on any reader when the book also has a reflowable file. Then the book is converted, the poor file is not sent.
6. A book whose only text is a PDF is never converted without the user's say: the plan is to convert it into the reader's best format "if the user chooses it" (`Why::Pages`), asked when it is sent; otherwise, or when that fails, the PDF is sent. A PDF already on the reader stays a PDF (rule 1). From the book's page it can be made into EPUB, KEPUB or AZW3, with a word that the result is to be checked. (Until 2026-12-07 a PDF was always sent as a PDF, and the book's page offered EPUB only.)
7. A PDF of pictures of pages (a comic, a scan without text) has no text to flow. On a reader that opens comics (CBZ: a Kobo, a PocketBook, a Boox…), the plan says what to make instead (`instead: "CBZ"`): when the user chose a copy and the PDF turns out to have no text, a CBZ of its pages is made and sent in place of the PDF (below; the question says what is lost). A Kindle opens no comic file: nothing changes for it, the PDF is sent. A book with a CBZ or a CBR beside its PDF sends the comic to a reader that opens it, and converts nothing.
8. A CBR goes as it is to a reader that opens it (a Kobo, a PocketBook, a Boox). On a reader that opens comics as CBZ only (a Supernote), a book that has a CBR and no CBZ has its CBZ made first, like any file the reader cannot open ("the reader opens nothing"): the same pictures, nothing to check, so nothing more is asked than for those (2026-12-23, below). A reader that opens no comic (a Kindle, a tolino) still gets nothing.

The plan is one of: send as it is (format); convert (from, to, why: the reader opens nothing / opens it poorly / its own format is better / a PDF, if the user chooses it); impossible (no file to convert from, only pages the engine does not read, nothing the reader opens can be made).

## PDF to EPUB, the grail

What comes out depends on what the PDF holds:
- **A novel set in pages (text PDF).** `pdf/layout.rs` takes the runs of text of each page, with their place, size and font, and makes them into lines in reading order (a page in two columns is read one column after the other). Running heads and feet go: lines repeated on nearby pages, page numbers bare or as "Page n", roman numbers in the front matter, the book's title or author. Notes at the foot of a page are held back until the paragraph running over the page ends. Paragraphs come from indents, gaps, lines ending short when the next word would have fitted, a page ending early on a full stop; otherwise a paragraph goes on onto the next page. A word cut by a hyphen at the end of a line is joined again or kept as a compound by the words the book itself uses. Headings come from a bigger size, or a short line that is bold, centred or starts with "Chapter", "Prologue" and the like. Italic, bold, superscripts, drop caps, ligatures are kept. The book is cut into one page per chapter at the PDF's bookmarks, or at its headings when it has none, and the table of contents is made from either. The cover is the first page's picture when it covers the page. A PDF needing a password is refused as protected.
- **A scan or a comic.** No text to make a book from: Armarius says so (`convertPdfNoText`) without converting anything, and offers a CBZ instead (below). A scan with a text layer (recognised characters) is converted.

## PDF to CBZ: the pages as they look

A PDF is made into a CBZ (`pdf/cbz.rs`, since 2026-12-07): a zip of one picture a page, in the order of the pages, named `001.jpg`, `002.png`… (three digits at least, as many as the last number needs) so that every program sorts them right. Neither the card's details nor its cover go into it: a reader shows the first page as the cover. A page that draws nothing is left out.

**A page that is a picture alone is copied.** One picture covers at least 60 % of it, stands straight, and nothing is seen beside or over it: no visible text, no path, no other picture, no note. A picture one can see through is never the page alone (since 2026-12-28): one with a mask of its own, whatever is in the mask, or one the page draws under a transparency, a blending or a mask; the page is drawn, with what shows under it. What the picture hides (a white page, a scan's recognised text behind it) and invisible text over it do not count. A JPEG is written byte for byte, never decoded, unless it is CMYK (made RGB) or stands turned or mirrored on its page or the page is shown turned (`/Rotate`): then it is decoded, turned back and written again (JPEG at quality 90, or PNG when it was one). Other pictures are made PNG, or JPEG for a photograph, as in a book made from a PDF.

**Any other page is drawn** (`pdf/draw.rs`, since 2026-12-23; until then it refused the whole book): the words and bubbles of a comic over its artwork, a page in vectors or in text, a page cut into strips, a cover whose picture is the whole spread (only what the page shows is drawn), a picture in JPEG 2000. The engine is hayro ([TECH-CHOICES.md](TECH-CHOICES.md)). The page is drawn as fine as its own picture, but never coarser than fills a screen of 1,404 × 1,872 pixels, nor finer than fills one of 1,860 × 2,480 (a page wider than high: the same screens, turned; a strip to scroll: by its width, 16 million pixels at most). It is written as a JPEG at quality 90, or as a PNG where that is smaller (a page of words), in grey when it has no colour. The journal has the figures (2026-12-23).

**What is lost is said.** In a CBZ no text can be selected or searched, whether its page was copied or drawn. The window says so before, under "Convert to CBZ" and in the question asked when the book is sent, and after, with the number of pages drawn. The PDF is kept beside the CBZ.

**What is refused**, with `convertPdfPageNotDrawn` and the page's number, so that nothing is lost without a word: a page of which something cannot be read (its content, a form, a picture, a font); letters in a font the PDF does not hold and that the fonts lent in its place do not have (Russian, Chinese, Japanese…; Latin letters of western Europe are drawn in the lent font, as every PDF reader does); a picture past the limits of `bounds.rs`, a part that unpacks to more than 256 MB, a form or a pattern without end; a page that takes more than two minutes. Pages are drawn one at a time, on a thread of their own, so that Stop is heard while a page is drawn.

The window offers it in the PDF's menu on the book's page, beside EPUB, KEPUB and AZW3, for a book whose only text is a PDF and that has no CBZ or CBR; with a word on what a CBZ is, where a conversion into EPUB, KEPUB or AZW3 is refused for having no text; and, on a reader that opens comics, in the question asked when the book is sent (rule 7). `examples/cbz_check.rs` makes CBZs of real PDFs and of damaged copies of them.

Not done: a `ComicInfo.xml` with the card's details; a picture alone that a path cuts to a smaller shape is copied whole, and taken to hide all it would cover uncut; a CMYK picture alone is made RGB more simply than when its page is drawn, so its colours can differ a little from the page beside it.

Tried on 10 PDFs, 3 of them real ones from the maintainer's library and 6 made from EPUBs, so that the text found could be compared with the original's (calibre on the developer's computer as a measuring stick): 99.5 to 100 % of the original's 5-word sequences, as many paragraphs found as calibre or more, no page number and no running title left (calibre leaves one in most books), no word wrongly joined or cut (calibre: up to 6 in a book), a table of contents where calibre found none (*The Tombs of Atuan*: 12 chapters), in 0.07 to 0.40 seconds a book, 10 to 40 times faster than calibre. A graphic novel of 86 MB is refused in 0.06 s (calibre "converts" it in 38 s into pictures). 40 cut or damaged copies of the real PDFs gave a partial book or an error, never a crash. `examples/pdf_check.rs` runs the comparison.

The pictures inside the text (figures, illustrations, photos) are kept, each between the paragraphs around it on its page (2026-12-07, `pdf/pictures.rs`), a JPEG as it is and other pictures as PNG (or JPEG for a photograph). Rules and ornaments, the scan behind recognised text, the cover, and logos or decorations repeated from page to page are left out, as is JPEG 2000, which no e-reader shows. The pictures together never take more than twice the PDF's size plus 16 MB (at most 128 MB); each is checked against the limits of `bounds.rs` before it is decoded, and a picture that cannot be read is left out without stopping the conversion. Tried on a PDF printed by Edge from a page with two illustrations: both kept byte for byte, one after the paragraph it follows, the other under its chapter's heading.

Not done yet: on a page in two columns a picture is placed by its height alone; pictures in patterns, shadings or Type 3 glyphs, colour-key masks and the descriptions of pictures (`/Alt`) are not read; a book with a full-page illustration on most pages is taken for a scan and loses them; tables become one line or paragraph a row; text set sideways is left out; right-to-left and Chinese, Japanese or Korean text are barely handled; notes are put after their paragraph without a link back to the call. The details the PDF gives about itself are often wrong, so the card's details always go over them.

## CBR to CBZ: the same pictures

A CBR and a CBZ hold the same thing, one picture a page; only the archive differs. RAR is a closed format: some e-readers do not open it, or only in its older version, and nothing but its maker's program may write it. So Armarius never makes a CBR, and makes a CBZ of one (`cbr.rs`, since 2026-12-23).

- **The pictures as they are.** Each is taken out of the archive and written into the zip byte for byte, never decoded: the CBZ shows exactly what the CBR showed. The archive is read by rar-reader ([TECH-CHOICES.md](TECH-CHOICES.md)), which checks each picture against the sum the archive keeps of it: a picture that does not match is never copied. They go from one file to the other one at a time, never all in memory.
- **In the order they are read**: by name, a number inside a name counted as a number (`2.jpg` before `10.jpg`), capitals and small letters alike, whatever folders they lie in. They are named `001.jpg`, `002.png`… as in a CBZ made from a PDF, so that every program sorts them the same way, one that sorts letter by letter included. The names the pictures had are not kept.
- **What is kept**: the pictures (JPEG, under any of its names, `.jfif` included, PNG, GIF, WebP, BMP, AVIF, JPEG XL, told by their names), a page the archive keeps as a reference to an identical one, and a `ComicInfo.xml`, as it is. **What is left out**: the files systems add (`Thumbs.db`, `__MACOSX`, names starting with a dot), texts, anything else. Neither the card's details nor its cover go in.
- **A solid archive** (its files packed as one) is gone through once: its pages go into the zip in the order the archive has them, under the numbers of the order they are read in.
- **A zip named `.cbr`**, as many are, is read as the zip it is and gives the same CBZ.
- **What is refused**, with why: an archive under a password; one with no picture; a damaged one; a solid archive of the old RAR format (RAR 4), which rar-reader does not read past its first file; one part of an archive cut in several (the first one too, when the cut falls between two files); a page that cannot be given, so that no comic comes out with a hole unsaid: one whose header is damaged, a link to a file the archive does not hold, a picture of a kind e-readers do not show (TIFF, JPEG 2000, HEIC, JPEG XR, TGA, PCX, PNM); what RAR 7 or the versions before RAR 2.9 pack their own way; a 7z archive; a picture of more than 256 MB, a comic of more than 8 GB or 50,000 files, an archive that asks for more than 320 MB of memory to unpack.

The window offers it in the CBR's menu on the book's page, for a book that has no CBZ, with a word that the pictures are copied as they are and the CBR kept; when books are sent, rule 8. The CBR itself is read in Armarius without a CBZ being made (below). `examples/convert_check.rs` makes the CBZ of every CBR in a folder.

**Read as it is** (2026-12-24). Armarius's reader opens a CBR: its engine opens a zip of pictures and no RAR, so the program gives it the zip above, made in memory when the book is opened and written nowhere (`cbr::pages_of`, called by `reading::file`). The same pages in the same order as the CBZ would have, on the light paper of books of pages; a second or two longer to open than a CBZ, each time. A book that has both is read from its CBZ. A comic that unpacks to more than 1 GB is not held in memory: the reader says so, and a CBZ can be made of it. What is refused above is refused here with the same reason, said as a comic that cannot be read (`comicUnread`).

Not done: a CBR given a cover when it is added; a RAR 4 solid archive; a CBZ whose pictures are named out of order put right the same way; the zip of a CBR kept from one opening to the next.

## Later

- **Kept up to date.** A converted file carries the card's details of the day it was made. When the source file or the card's details change, the converted copy is out of date and is made again before it is sent; it is Armarius's own, so replacing it loses nothing.
- **MOBI 6** for Kindles from before 2012, if anyone asks.
- **Several books at once** from the library (a series, a selection), with the total size added to the library shown first.
- ~~**Sending to a Kindle by e-mail**~~: done on 2026-12-22 ([MAIL.md](MAIL.md)). By mail a Kindle is sent the EPUB, which Amazon converts itself; a book that has none is converted to EPUB first, by the engine above and after the same question as by the cable.
