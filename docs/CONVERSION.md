# Converting books

Asked by the maintainer on 2026-11-27: EPUB to MOBI and back, and if possible every other e-book format; PDF to EPUB would be the grail. Librarian finds the e-reader plugged in, knows the formats it opens, and offers by itself to convert the books it cannot open. Every copy is kept: a book that has a MOBI and needs an EPUB ends up with both in its folder.

Work happens on the `book-conversion` branch, merged once the other branches have landed.

## Decisions (2026-11-27)

- **Kobo: KEPUB.** A book sent to a Kobo for the first time goes as a KEPUB, made from its EPUB by Librarian itself, without asking; the KEPUB stays in the library. A book the Kobo already holds keeps the format it has there.
- **Without calibre: downloaded on demand,** like the cover engine: offered with what it weighs, never fetched silently. 900 MB was too heavy: Librarian keeps only what the converter uses (about 280 MB).
- **Every converted copy is kept.** They are small next to the books, and a book is never converted twice.

## What the user sees

- **E-reader page.** On a Kobo, a new book's tile says "sent as KEPUB". A book none of whose formats the reader opens is no longer greyed when it can be converted: its tile says "converted from EPUB into AZW3 on sending". When books calibre has to convert are sent, Librarian says how many, into what, and that the new copy stays in the library; nothing is converted by calibre before the answer (`confirmFirst`). The transfer bar shows the conversion, then the copy. Without calibre, the page says how many books need it and offers to download it.
- **A book's page.** "Convert" offers the formats the book lacks: KEPUB or EPUB (made from each other) at once, the others once calibre's converter is there (greyed until then, with the offer to download it). The new file appears among the book's files with "from EPUB".
- **Nothing is overwritten.** A format the book already has is never converted again over it; the user's own file always wins over a converted one. A converted file is Librarian's own: it can be made again (see "Later").

## Two engines

### Librarian itself: EPUB ↔ KEPUB

`src-tauri/src/convert/kepub.rs`. A KEPUB is an EPUB in which each sentence of the text is in a `<span class="koboSpan" id="kobo.P.S">` (P counts the paragraphs, S the sentences in one), the body is inside `<div id="book-columns"><div id="book-inner">`, and the cover is marked `cover-image` in the package: what kepubify (MIT) and calibre's KEPUB output do. The Kobo uses the spans for highlights, bookmarks, its reading statistics and time left in the chapter, and turns pages faster.

Only tags are added: the rest of each page is copied byte for byte, and KEPUB → EPUB takes the same tags away again. The text of scripts, styles, SVG and MathML, the head, the table of contents and comments is left alone; a page that is not UTF-8 is copied as it is. Tried on seven real books (three EPUBs of the maintainer's library, four EPUBs made by calibre from MOBI, AZW3, FB2 and a PDF): 0.06 to 0.23 seconds a book, 3,700 to 16,200 sentences, and back to EPUB every page is identical to the original's. (calibre cuts more finely: 11,600 spans for a book where Librarian makes 8,500; the Kobo needs no particular grain.)

### calibre's `ebook-convert`, for the rest

Writing Kindle files (KF8/AZW3, MOBI) is the hard part: no maintained library outside calibre writes them, and Amazon's KindleGen is withdrawn and cannot be redistributed. calibre's converter reads some thirty formats and writes about twenty, is free software under the GPL v3 (Librarian's own licence), and runs as a program of its own, so nothing of it is built into Librarian.

Where it is found, in order:
1. a path the user gives (`LIBRARIAN_EBOOK_CONVERT` today; a field in Settings later);
2. calibre installed in the usual places: `C:\Program Files\Calibre2\`, `Calibre Portable\Calibre\` next to Librarian or in the user's folder (Windows); `/Applications/calibre.app/Contents/MacOS/` (macOS); `/opt/calibre/`, `/usr/bin/` (Linux). calibre installed comes first: the user keeps it up to date;
3. Librarian's own copy, downloaded into its data folder (`engines/calibre-<version>/`), its settings kept there too (`CALIBRE_CONFIG_DIRECTORY`), not in the user's;
4. `ebook-convert` on the system's `PATH`.

**Downloading it** (`src-tauri/src/convert/download.rs`, Windows for now). What is downloaded is calibre's own portable installer, from calibre's site (`download.calibre-ebook.com`, 260 MB for 9.19.0), checked against the SHA-512 calibre publishes (`calibre-ebook.com/signatures/`), written in the code with the version. The installer unpacks calibre into a folder of Librarian's data when given one (it asks nothing then); then everything the converter does not use is taken away:

| Taken away | Size | What it is for in calibre |
|---|---|---|
| `resources/langtool` | 244 MB | grammar checking in the editor |
| Qt WebEngine (`Qt6WebEngineCore.dll`, its process, its data and translations) | about 260 MB | showing books, the editor's preview, writing PDF |
| `onnxruntime`, `DirectML`, FFmpeg (`av*`, `sw*`), Qt Multimedia, text to speech, espeak | about 75 MB | reading aloud, sound, video |
| Qt Quick and QML, software OpenGL, D3D compiler | about 40 MB | windows drawn with Qt Quick |
| dictionaries, recipes, the server, the viewer, icons, the windows' languages | about 40 MB | spelling, news, the content server, the viewer |

927 MB installed become 269 MB (about 280 MB with the settings), tried on this computer: from the lightened copy, EPUB → AZW3, MOBI, KEPUB, DOCX, FB2; MOBI, AZW3, FB2, DOCX and a PDF → EPUB; AZW3 → TXT, RTF; EPUB → MOBI all work. What is lost: writing PDF (which needs the web engine), so PDF is no longer a format Librarian makes (it was only ever chosen when a reader opened nothing else). Two pieces must stay that look unrelated: `avif.dll` (calibre's image code loads it for every book) and the language tables in `resources/localization` (only `locales.zip`, the windows' translations, goes).

The download is offered, never made silently: on the book's page and on the e-reader page, with its size ("260 MB to download, 282 MB on the disk"), a bar, and a Stop; a download stopped, failed or not the file published leaves nothing behind. Not yet on macOS (the disk image is 410 MB and needs mounting) nor Linux (a 240 MB `.txz`): there, Librarian finds calibre installed and says how to get it.

**Running it.** Each run converts a copy into Librarian's data folder (`convert-work/`), not into the library, so a synchronised drive never sees half a file. The card's details go with it (`--title`, `--authors`, `--series`, `--series-index`, `--language`, `--publisher`, `--pubdate`, `--isbn`, `--tags`, `--comments`, `--cover`), so the converted file says what the card says. The output is checked (an EPUB/KEPUB is a ZIP with `META-INF/container.xml`; AZW3/MOBI/AZW start with a Palm database whose type is `BOOKMOBI`), copied into the book's folder and read back (SHA-256), then added to the card. The earlier card goes to `history/` as for every change.

calibre cuts EPUB and KEPUB into pieces of at most 260 KB for old readers; a page it cannot cut (one long chapter without breaks, as in "Robot Visions") made it fail, with calibre installed too. Librarian then converts again without cutting (`--flow-size 0`).

Converting a PDF, calibre names the pages of the new book after the temporary folder it worked in, which holds the user's name (`C:/Users/<name>/AppData/Local/Temp/…`). Every EPUB and KEPUB calibre makes for Librarian is cleaned of the paths of the computer (that folder, the work folder, the user's folder) before it is kept: a page titled that way gets the book's title. The AZW3 files made from the same books carry none (checked by converting them back).

A file protected against copying (DRM) cannot be converted, and Librarian does not remove protections: calibre's own message is recognised and the user is told the file is protected.

## Which format, from which file

`src-tauri/src/convert/plan.rs`, a pure function with its tests.

For a book and a reader:
1. If the reader holds the book already (sent by Librarian, or put there by calibre) in a format the book still has and the reader opens well, that format is sent again, replacing the copy where it is: a file whose name or type changes is a new book for the reader, and what was read in it is lost (found on the maintainer's Kobo).
2. If the book has a format the reader opens well, it is sent as it is. The reader's list of formats is already best first. On a Kobo, a book sent for the first time that has an EPUB and no KEPUB is made into a KEPUB first (by Librarian); if that fails, the EPUB is sent, without a word.
3. Otherwise the target is the first format of the reader's list that can be made; KFX (calibre needs a third-party plugin and Amazon's Kindle Previewer for it), AZW4, PDF and anything calibre cannot write are skipped. Kobo → KEPUB, then EPUB; Kindle → AZW3, then MOBI; tolino, Sony, Nook → EPUB.
4. The source is the book's best file for converting: EPUB, KEPUB, AZW3, AZW, MOBI, PRC, FB2, DOCX, ODT, HTMLZ, RTF, LIT, TXT, then the page formats (PDF, DJVU) and comics (CBZ, CBR) last. A reflowable book is always converted from a reflowable file when it has one. EPUB ↔ KEPUB is made by Librarian; every other pair by calibre.
5. A format the reader opens poorly counts as "not well": MOBI and PRC on a Kobo; TXT and RTF on any reader when the book also has a richer file. Then the book is converted, the poor file is not sent.
6. A PDF is sent as a PDF to a reader that opens it; converting it is the user's choice from the book's page (see below), never automatic.

The plan is one of: send as it is (format); convert (from, to, why: the reader opens nothing / opens it poorly / its own format is better); impossible (no file to convert from, only pages, nothing the reader opens can be made).

## PDF to EPUB, the grail

What comes out depends on what the PDF holds:
- **A novel set in pages (text PDF).** calibre rebuilds paragraphs from the text of each page; headers, footers and page numbers stay in the text unless told where they are, hyphens at the ends of lines are joined by its heuristics. Readable, rarely beautiful. Librarian can do better on its own later: find the lines repeated at the top and bottom of every page, join paragraphs split by a page break, keep italics; that needs a PDF text engine (PDFium or MuPDF, the latter AGPL).
- **A scan.** No text at all: it needs character recognition (Tesseract, Apache 2.0) before anything, and a proof-reading.
- **A comic, a picture book, a manual laid out in pages.** Reflowing destroys it. The right conversion is CBZ (the pages as images) or a fixed-layout EPUB.

So PDF conversion is offered from the book's page only, and only into EPUB (any other format is then made from that EPUB, once checked), with a warning that the result is to be checked. The maintainer's own six PDFs are comics and picture books: they would become CBZ, not EPUB.

## Tried on real books (2026-11-27)

`examples/convert_check.rs` copies book files into a scratch library and converts each the way a Kindle and a Kobo would need, and every PDF into EPUB, then compares the number of words before and after; `examples/kepub_check.rs` makes KEPUBs without calibre and checks that they go back to the same EPUB. On fifteen books of the maintainer's library picked at random by format (three each of EPUB, MOBI, AZW3, PDF, FB2), the library only read:

- 18 conversions by calibre, none failed: EPUB → AZW3 in about a second, MOBI/AZW3 → KEPUB in 2 to 5 seconds, FB2 → AZW3 and KEPUB in about a second.
- The text is kept: the same number of words within 1 % (FB2 notes and tables of contents account for the difference).
- "Tombs of Atuan", a novel in PDF: an EPUB of 46,400 words in 1.6 seconds, paragraphs whole, no page numbers left in the text; 25 words keep a hyphen where a line was cut ("Empire- a"). Better than expected, because that PDF was itself made from an e-book.
- "First Woman", a graphic novel in PDF (86 MB): 41 seconds for an EPUB of 72 MB with 4,500 words around the pictures. It confirms that a comic is to become a CBZ, not an EPUB.
- KEPUB by Librarian: see "Librarian itself" above.

## Later

- **Kept up to date.** A converted file carries the card's details of the day it was made. Its card entry records what it was made from (`converted`: format, SHA-256 of the source, engine and version, date). When the source file or the card's details change, the converted copy is out of date and is made again before it is sent; it is Librarian's own, so replacing it loses nothing.
- **Downloading calibre on macOS and Linux**, and a new version of calibre: the version and its SHA-512 are written in `download.rs`, changed with each release of Librarian.
- **A lighter converter still.** Hosting a lightened calibre ourselves would bring the download from 260 MB to about 90 MB (the 269 MB compressed), but needs a public place to publish it from and the matching sources (GPL): the same decision as for Librarian's own updates.
- **AZW3/MOBI → EPUB without calibre.** A KF8 file is HTML and resources cut into pieces; foliate-js already puts them together to show the book, and the same can write an EPUB. With it, a Kobo, tolino or PocketBook owner would need calibre only for Kindles.
- **Several books at once** from the library (a series, a selection), with the total size added to the library shown first.
- **Sending to a Kindle by e-mail** (Send to Kindle accepts EPUB and converts it itself): see the roadmap's integrations.
