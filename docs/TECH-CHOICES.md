# Why Tauri and Rust

Armarius is a [Tauri 2](https://tauri.app) application. The engine (reading book files, the library folder, covers, the sorting engine, e-readers, the system's secure store, updates) is written in Rust, in `src-tauri/`. The interface is written in TypeScript with React, in `src/`. When this was written (2026-11-27), the Rust side had about 18,000 lines and the interface about 10,500.

The real choice was Tauri. Rust is the language Tauri's back end is written in. This page explains why it was chosen, what it costs, and what else was possible.

## What the application asks for

- It works on large libraries: thousands of books to read, compare, hash and draw covers for.
- It works on the user's own files: the library is taken where it is, and books are moved, renamed, rewritten for an e-reader and sent to the recycle bin. A mistake can lose someone's books.
- It talks to the system: removable disks and ejecting them, the recycle bin, the secure store for keys, a single running instance, signed updates.
- It is installed by people who are not developers, on Windows first, then macOS and Linux.

## Why Tauri and Rust fit

1. **Small and light.** Tauri draws the interface with the web engine the system already has (WebView2 on Windows) instead of shipping a browser. The Windows installer is about 6 MB, and memory use stays low. An Electron application usually starts at 80 to 150 MB.
2. **Fast on big libraries.** Rust compiles to native code, as fast as C. Work on many books is spread over every processor core (`rayon`). Taking a calibre library of 1,711 books in place takes about 7 seconds on a local disk.
3. **Careful with files.** This is the strongest reason. Rust will not build a program until every possible error is handled: a missing file, a value that may be empty, two threads changing the same data at the same time. A whole class of bugs never reaches a user's library. The same care shows in the code's habits: every copy is read back and compared before an original is taken away.
4. **A narrow door between the interface and the system.** In Tauri the interface can only call the commands the engine exposes and the permissions listed in `src-tauri/capabilities/`. A bug or a hostile page in the interface cannot reach the disk by itself.
5. **Direct access to the system.** The Windows API for ejecting a reader (`windows-sys`), the recycle bin (`trash`), the secure store (`keyring`), plus Tauri's own single-instance and signed-update plugins.
6. **One file to install.** Nothing else is needed on the user's computer: no Python, Java or .NET runtime.

## What it costs

- **Slow builds.** A first build takes minutes, and the `target/` folder takes a lot of disk space. Each try is slower than in JavaScript or Python.
- **A demanding language.** Rust developers are fewer, and cost more, than JavaScript or Python developers. A contributor needs more time before being useful.
- **Two languages.** Rust and TypeScript, with a boundary between them (Tauri commands, values passed as JSON) to keep in step.
- **The web engine differs by system.** WebView2 (Chromium) on Windows, WebKit on macOS and Linux. The interface must be checked on each. Electron draws the same everywhere.
- **Fewer libraries for books.** Nothing in Rust matches calibre's format conversion. Converting formats will most likely call an outside tool (calibre's `ebook-convert`, or pandoc) instead of code of our own.

## The alternatives

| Option | For | Against |
|---|---|---|
| **Electron** (JavaScript or TypeScript throughout; VS Code, Slack, Obsidian) | One language; the largest choice of libraries; the same rendering on every system; contributors easy to find | 80 to 150 MB to install and a lot of memory; slower for heavy work unless native modules are added; security to set up by hand |
| **Python and Qt** (calibre's choice) | The same language as the original calibre-librarian scripts; good ebook libraries; quick to write | Hard to package (large bundles, often flagged by antivirus software); slower; harder to give a modern look |
| **C# and .NET** (WPF, WinUI, Avalonia, MAUI) | Excellent on Windows; fast; very good tools | WPF and WinUI are Windows only; the cross-platform toolkits are less mature; a runtime to ship |
| **Flutter** (Dart) | The same code could later serve phones; polished interfaces | Less mature on the desktop; few libraries for ebooks, files and USB disks |
| **Go and Wails** (the same idea as Tauri) | A simpler language; fast builds | A smaller community; a less complete permission model |
| **A web page and a local server** (like the scripts' `review_server.py`) | The simplest to write | Not a real application: a server to start, and poor access to readers, folders and the recycle bin |

## Verdict

For a local application that works on large numbers of the user's own files, is installed by the public and starts on Windows before macOS and Linux, Tauri and Rust remain a good choice. The only serious alternative is Electron, if finding contributors easily or identical rendering everywhere mattered more than size, speed and safety. Changing now would mean rewriting the engine, and nothing calls for it.

## Drawing the pages of a PDF: hayro (2026-12-23)

A PDF made into a CBZ needs some of its pages drawn into pictures ([CONVERSION.md](CONVERSION.md), "PDF to CBZ"). Reading PDFs stays with pdfboss; the drawing is done by [hayro](https://github.com/LaurenzV/hayro) 0.10, in Rust alone, under MIT or Apache 2.0. It brings the fourteen fonts every PDF reader has, and adds 5.9 MB to the program (46.0 to 51.9), about 1.9 MB once packed as an installer packs it.

The choice was made on the pictures: seven pages of a real comic (*White Sand*, volume 2: a cover cut from its spread, a page in vectors, lettering over CMYK artwork), drawn by each and compared with what pdf.js shows in Armarius's own reader.

| Option | What it gave |
|---|---|
| **hayro** | Every word, bubble and crop; the colours of pdf.js; 0.09 to 0.43 s a page |
| **pdfboss-render** (the family already here) | Every word, bubble and crop too, and a list of what it dropped, which hayro says less fully; but CMYK pictures in wrong colours (skies turned mint green, a red carpet purple), and 0.5 to 2.1 s a page |
| **PDFium** | Not tried: a library of its own to ship and sign for each system, needed only if nothing in Rust had drawn the file right |
| **MuPDF** | Under the AGPL: left out |
| **pdf.js in the window** | Not needed: the page would have to be open for the work to go on, and the pictures sent through the window |

What it costs: hayro has no limit of its own on what a file made to harm may ask, so what a page holds is checked against ours before it is drawn, and the drawing is done on a thread that can be left behind.

## Reading a CBR: rar-reader (2026-12-23)

A CBR is a RAR archive of pictures; making a CBZ of it ([CONVERSION.md](CONVERSION.md), "CBR to CBZ") means reading RAR. RAR's own code, unRAR, is given under a licence that forbids using it to write a program that makes RAR archives: it is not a free licence (Debian and Fedora keep unRAR out of their free parts), and such a condition cannot be added to a program under the GPL. So the question was what reads RAR without it.

| Option | What it is |
|---|---|
| **rar-reader** 0.1.0 | libarchive's two RAR readers (RAR 1.5 to 4, RAR 5) carried over to Rust, under libarchive's own licence (BSD, two clauses). 8,000 lines, no dependency, no `unsafe` (the crate forbids it), limits of its own on what an archive may ask. Its notice says no unRAR code was used or read |
| **unrar** (the crate) | unRAR's C++ code built into the program: the licence above. Left out |
| **rars** | Rust alone, Apache 2.0, the most used; 200,000 lines, and it writes RAR too, which nothing here needs. Where its packing code comes from was not looked into: not needed once the first read the files |
| **libarchive** itself | The same readers in C: a library to build and ship for each system, for what 8,000 lines of Rust do |
| **A program on the computer** (7-Zip, WinRAR) | Armarius converts with nothing to install |

rar-reader was tried on the five CBRs of the maintainer's library before it was taken (the journal has the figures), and each picture it gives was compared with what calibre's own reader of RAR gives.

What it costs: it is a first version, three weeks old when taken (2026-11-29), so the version is held exactly (`=0.1.0`) and a newer one is taken on purpose, tried on the same files. It reads what libarchive reads: not a solid archive of RAR 4 past its first file, not an archive under a password, not what RAR 7 packs its own way, nor what the versions before RAR 2.9 packed. Each is refused with why.
