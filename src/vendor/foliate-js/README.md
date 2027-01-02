# foliate-js

The engine that shows a book's pages in Armarius's own reader: EPUB, MOBI, AZW3 (KF8), FB2,
CBZ and PDF.

- Source: <https://github.com/johnfactotum/foliate-js> (the engine of the Foliate e-book reader)
- Commit: `78914aef4466eb960965702401634c2cb348e9b1` (2026-05-01)
- License: MIT (see `LICENSE`). `vendor/zip.js` is zip.js (BSD-3-Clause, Gildas Lormeau);
  `vendor/fflate.js` is fflate (MIT, Arjun Barrett); `vendor/pdfjs/*.css` are two style sheets
  of pdf.js (Apache 2.0, Mozilla), tag v5.5.207.
- PDF: pdf.js itself is the `pdfjs-dist` package (5.5.207, Apache 2.0, the version this
  commit of foliate-js was written for), not a copy here.

The project publishes no package of its own, so its files are copied here. Only the files the
reader needs are kept (no dictionary or catalogue client).

## Changes made for Armarius

Each is marked `Armarius:` in the code.

1. `pdf.js`: pdf.js is imported from `pdfjs-dist` (its worker bundled by Vite; the character
   maps, standard fonts and picture decoders served at `/pdfjs/`, see `vite.config.ts`), and
   only loaded when a PDF is opened. Each page is drawn on a canvas and shown as a picture,
   since the frame of a page runs no script (2 below) and a canvas shows nothing there. Links
   in a PDF are kept only when they go to the web; its scripts and XFA forms are never run.
   Its text layer and links are emptied before a page is drawn again at another size, and the
   pages made are let go with the book. Until 2026-12-07 a PDF was refused in `view.js`.
2. `paginator.js`, `fixed-layout.js`: the frame a book is shown in runs no script
   (`sandbox="allow-same-origin"`), except on WebKit, where the engine needs `allow-scripts` for
   its own events; there, the Content Security Policy of the application blocks a book's scripts.
3. `paginator.js`: setting the styles of a book closed in the meantime, or measuring its page, no
   longer fails; nor does drawing it again while its next chapter is still being opened.
4. `mobi.js`: a page of a MOBI, and of an AZW3, passes by `transformTarget` as an EPUB's does, for
   its scripts to be taken out (until 2026-12-21 only the Content Security Policy held them).
5. `search.js`: a word typed with straight quotes is found as a book prints it (`’`); a whole word is
   one that no letter touches ("été" in "l’été"), but in the languages written with no space between
   words, whose words are still the segmenter's; the words around a place are taken from the pieces
   of text beside it too (`text-walker.js` says which are of another paragraph), and those of a place over several pieces are all there.
   Two words that a line's end (`<br>`), a paragraph's or a cell's parts are two words, though the
   file has no space between them: "lasers fills" is found, and "lasersfills" is not.
6. `view.js`: each place found by a search of the book says its own chapter, and each group which part
   of the book it is in.
7. `pdf.js`, `pdf-text.js` (Armarius's own): the text of a PDF's page is asked of pdf.js without
   drawing the page, to search in it; a page says (`text-layer`) when its text is there.
   `fixed-layout.js`: the pages shown say their number.
8. `paginator.js`, a chapter scrolled (`flow="scrolled"`): going on after the end of the last chapter,
   or back before the first, does nothing (it failed, and nothing turned any more); the part of the
   book read counts what shows, as for a page; a first scroll at the top of a chapter is said as the
   others are; a picture is no higher than the window.
9. `fixed-layout.js`, books of pages (comics, PDFs, EPUBs of pages): one page, two, or as the window
   allows (`spread`), and the direction (`direction`), given and changed while the book is open; a
   number given to `zoom` is so many times the size fitted to the page (it was a scale of the file's
   own points, another for each scan); a page larger than the view is reached whole (what went over
   the left was cut off), is moved by `next`, `prev` (with a distance) and `aside`, begins at its top
   and keeps its middle when its size changes; the left page stays on the left in a window written
   from right to left; pages asked for while others are being read take their place; gone to the
   second of two pages shown one at a time, it says so. Of two pages shown, the place is the first's,
   and `last` says the second: `view.js` counts what is read to its end. A part of a Kindle file that
   holds nothing is no page.
10. `pdf.js`: a page is drawn again only at another size, the last asked alone, on 32 million points
    at most; the one there is stretched meanwhile. Sizes asked one right after another (two fingers on
    a touchpad) only stretch it: it is drawn once no other comes for 150 ms.
11. `comic-book.js`: a picture whose name ends in capitals (`.JPG`) is a page too.
12. Line endings normalised.
13. `paginator.js`: the engine's own hearing of a finger is taken out (it dragged the page with the
    finger, and turned it on a slant): the reader turns the page as the finger leaves it
    (`src/reader/useFinger.ts`), in a comic and a PDF as in a text.
14. `view.js`: a mouse that moves takes away only the cursor the engine hid: it took away the hand
    that says a page can be pulled (`src/reader/usePull.ts`).

`view.d.ts`, `epubcfi.d.ts` and `overlayer.d.ts` are Armarius's own: the types of the part it uses.

A book is content from anywhere: besides the two barriers above, `src/reading.ts` removes scripts
from every page of an EPUB, a MOBI and an AZW3 before it is shown (an FB2 is written anew, element
by element; a comic's and a PDF's pages are pictures).
