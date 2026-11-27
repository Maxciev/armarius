# Converting books

Asked by the maintainer on 2026-11-27: EPUB to MOBI and back, and if possible every other e-book format; PDF to EPUB would be the grail. Librarian finds the e-reader plugged in, knows the formats it opens, and offers by itself to convert the books it cannot open. Every copy is kept: a book that has a MOBI and needs an EPUB ends up with both in its folder.

Work happens on the `book-conversion` branch, merged once the other branches have landed.

## What the user sees

- **E-reader page.** A book none of whose formats the reader opens is no longer greyed: its tile says "converted to AZW3 on sending". When books like that are sent, Librarian says how many will be converted, into what, and that the new copy stays in the library; nothing is converted before the answer (`confirmFirst`). The transfer bar shows the conversion, then the copy.
- **A book's page.** "Convert" offers the formats the engine can write and the book lacks. The new file appears among the book's files with "converted from EPUB".
- **Nothing is overwritten.** A format the book already has is never converted again over it; the user's own file always wins over a converted one. A converted file is Librarian's own: it can be made again (see "Later").

## The engine: calibre's `ebook-convert`

Writing Kindle files (KF8/AZW3, MOBI) is the hard part: no maintained library outside calibre writes them, and Amazon's KindleGen is withdrawn and cannot be redistributed. calibre's converter reads some thirty formats and writes about twenty, is free software under the GPL v3 (Librarian's own licence), and runs as a program of its own, so nothing of it is built into Librarian.

Tried on the maintainer's computer (calibre 9.19, Windows): from one EPUB, AZW3, MOBI, KEPUB, FB2 and DOCX are each written in under a second, PDF in 3.6 seconds; KEPUB, AZW3 and PDF are read back into EPUB. It prints its progress (`34% Running transforms…`), which the transfer bar can follow.

Where it is found, in order:
1. a path the user gives (`LIBRARIAN_EBOOK_CONVERT` today; a field in Settings later);
2. calibre installed in the usual places: `C:\Program Files\Calibre2\`, `Calibre Portable\Calibre\` next to Librarian or in the user's folder (Windows); `/Applications/calibre.app/Contents/MacOS/` (macOS); `/opt/calibre/`, `/usr/bin/` (Linux);
3. `ebook-convert` on the system's `PATH`.

This follows the rule that Librarian recognises what the user already has. Without calibre, the plan says which conversions need it and Settings says how to get it. Downloading it for the user, the way the cover engine is downloaded, is possible later (an administrative install of the MSI unpacks it without installing anything), but calibre is about 900 MB unpacked: it is offered, never fetched silently.

Each run converts a copy into Librarian's data folder (`convert-work/`), not into the library, so a synchronised drive never sees half a file. The card's details go with it (`--title`, `--authors`, `--series`, `--series-index`, `--language`, `--publisher`, `--pubdate`, `--isbn`, `--tags`, `--comments`, `--cover`), so the converted file says what the card says. The output is checked (an EPUB/KEPUB is a ZIP with `META-INF/container.xml`; AZW3/MOBI/AZW start with a Palm database whose type is `BOOKMOBI`; a PDF starts with `%PDF`), copied into the book's folder and read back (SHA-256), then added to the card. The earlier card goes to `history/` as for every change.

Converting a PDF, calibre names the pages of the new book after the temporary folder it worked in, which holds the user's name (`C:/Users/<name>/AppData/Local/Temp/…`). Every EPUB and KEPUB Librarian makes is cleaned of the paths of the computer (that folder, the work folder, the user's folder) before it is kept: a page titled that way gets the book's title. The AZW3 files made from the same books carry none (checked by converting them back).

A file protected against copying (DRM) cannot be converted, and Librarian does not remove protections: calibre's own message is recognised and the user is told the file is protected.

## Which format, from which file

`src-tauri/src/convert/plan.rs`, a pure function with its tests.

For a book and a reader:
1. If the book has a format the reader opens well, it is sent as it is (today's behaviour). The reader's list of formats is already best first.
2. Otherwise the target is the first format of the reader's list the engine can write; KFX (calibre needs a third-party plugin and Amazon's Kindle Previewer for it), AZW4 and anything the engine cannot write are skipped. Kobo → KEPUB, then EPUB; Kindle → AZW3, then MOBI; tolino, Sony, Nook → EPUB.
3. The source is the book's best file for converting: EPUB, KEPUB, AZW3, AZW, MOBI, PRC, FB2, DOCX, ODT, HTMLZ, RTF, LIT, TXT, then the page formats (PDF, DJVU) and comics (CBZ, CBR) last. A reflowable book is always converted from a reflowable file when it has one.
4. A format the reader opens poorly counts as "not well": MOBI and PRC on a Kobo; TXT and RTF on any reader when the book also has a richer file. Then the book is converted, the poor file is not sent.
5. A PDF is sent as a PDF to a reader that opens it; converting it is the user's choice from the book's page (see below), never automatic.

The plan is one of: send as it is (format); convert (from, to, why: the reader opens nothing / opens it poorly); impossible (no engine, no file to convert from).

## Kobo and KEPUB

KEPUB is the Kobo's own flavour of EPUB (reading statistics, time left in the chapter, faster page turns). A Kobo opens plain EPUB too, so an EPUB is sent as it is today. Sending KEPUB instead is an option to decide (see "Open questions"), and it must never apply to a book already on the reader as an EPUB: a file whose name or type changes is a new book for the Kobo, and what was read in it is lost (found on the maintainer's Kobo, see the roadmap).

## PDF to EPUB, the grail

What comes out depends on what the PDF holds:
- **A novel set in pages (text PDF).** calibre rebuilds paragraphs from the text of each page; headers, footers and page numbers stay in the text unless told where they are, hyphens at the ends of lines are joined by its heuristics. Readable, rarely beautiful. Librarian can do better on its own later: find the lines repeated at the top and bottom of every page, join paragraphs split by a page break, keep italics; that needs a PDF text engine (PDFium or MuPDF, the latter AGPL).
- **A scan.** No text at all: it needs character recognition (Tesseract, Apache 2.0) before anything, and a proof-reading.
- **A comic, a picture book, a manual laid out in pages.** Reflowing destroys it. The right conversion is CBZ (the pages as images) or a fixed-layout EPUB.

So PDF conversion is offered from the book's page only, and only into EPUB (any other format is then made from that EPUB, once checked), with what kind of PDF it is (text or images, found by reading its first pages) and a warning that the result is to be checked. The maintainer's own six PDFs are comics and picture books: they would become CBZ, not EPUB.

## Tried on real books (2026-11-27)

`examples/convert_check.rs` copies book files into a scratch library and converts each the way a Kindle and a Kobo would need, and every PDF into EPUB, then compares the number of words before and after. On fifteen books of the maintainer's library picked at random by format (three each of EPUB, MOBI, AZW3, PDF, FB2), the library only read:

- 18 conversions, none failed: EPUB → AZW3 in about a second, MOBI/AZW3 → KEPUB in 2 to 5 seconds, FB2 → AZW3 and KEPUB in about a second.
- The text is kept: the same number of words within 1 % (FB2 notes and tables of contents account for the difference).
- "Tombs of Atuan", a novel in PDF: an EPUB of 46,400 words in 1.6 seconds, paragraphs whole, no page numbers left in the text; 25 words keep a hyphen where a line was cut ("Empire- a"). Better than expected, because that PDF was itself made from an e-book.
- "First Woman", a graphic novel in PDF (86 MB): 41 seconds for an EPUB of 72 MB with 4,500 words around the pictures. It confirms that a comic is to become a CBZ, not an EPUB.

## Later

- **Kept up to date.** A converted file carries the card's details of the day it was made. Its card entry records what it was made from (`convertedFrom`: format, SHA-256 of the source, engine and version, date). When the source file or the card's details change, the converted copy is out of date and is made again before it is sent; it is Librarian's own, so replacing it loses nothing.
- **KEPUB without calibre.** EPUB → KEPUB is a small, well-known transformation (what kepubify does: each sentence wrapped in a `koboSpan`); written in Rust it would serve Kobo owners without calibre, and KEPUB → EPUB is its reverse.
- **AZW3 → EPUB without calibre.** A KF8 file is HTML and resources cut into pieces; foliate-js already puts them together to show the book, and the same can write an EPUB.
- **Several books at once** from the library (a series, a selection), with the total size added to the library shown first.
- **Sending to a Kindle by e-mail** (Send to Kindle accepts EPUB and converts it itself): see the roadmap's integrations.

## Open questions for the maintainer

1. Kobo: send new books as KEPUB (today a Kobo gets KEPUB only when the book has no EPUB: the plan takes the reader's best format it can make, and KEPUB comes first) (converted, kept in the library) or as EPUB (today)? Books already on the reader keep their format either way.
2. Without calibre: only say how to install it, or also offer to download it for the user (about 200 MB to download, 900 MB on disk)?
3. Converted copies take room in the library (about the size of the source each). Keep them all, as asked, or only those sent to a reader?
