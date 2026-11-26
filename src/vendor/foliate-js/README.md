# foliate-js

The engine that shows a book's pages in Librarian's own reader: EPUB, MOBI, AZW3 (KF8), FB2
and CBZ.

- Source: <https://github.com/johnfactotum/foliate-js> (the engine of the Foliate e-book reader)
- Commit: `78914aef4466eb960965702401634c2cb348e9b1` (2026-05-01)
- License: MIT (see `LICENSE`). `vendor/zip.js` is zip.js (BSD-3-Clause, Gildas Lormeau);
  `vendor/fflate.js` is fflate (MIT, Arjun Barrett).

The project publishes no package of its own, so its files are copied here. Only the files the
reader needs are kept (no PDF engine, no dictionary or catalogue client).

## Changes made for Librarian

Each is marked `Librarian:` in the code.

1. `view.js`: a PDF is refused (its engine, pdf.js, weighs several megabytes and is not shipped).
2. `paginator.js`, `fixed-layout.js`: the frame a book is shown in runs no script
   (`sandbox="allow-same-origin"`), except on WebKit, where the engine needs `allow-scripts` for
   its own events; there, the Content Security Policy of the application blocks a book's scripts.
3. `paginator.js`: setting the styles of a book closed in the meantime no longer fails.
4. Line endings normalised.

`view.d.ts` is Librarian's own: the types of the part it uses.

A book is content from anywhere: besides the two barriers above, `src/reading.ts` removes scripts
from every page of an EPUB before it is shown.
