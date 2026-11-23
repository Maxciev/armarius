# Roadmap

Librarian is built desktop first; the reading app (Android, iOS, e-ink readers) comes in version 2. Nothing below needs a server of ours.

## Done

- Cover wall, search, sorting, series list, series page with cycles.
- Interface in 17 languages, including right-to-left Arabic and Hebrew.
- Book language detection and a registry of metadata sources per language (`src/metadata/`).
- Missing books and release watch: for each series, the volumes listed by Hardcover (with a personal key) or Wikidata (no key), matched with the books owned (titles, or number and year for translated titles, across the whole library); missing volumes shown in their place in each series; "New releases", "Coming soon" and side stories listed apart; large sagas followed cycle by cycle; checks in the background (daily for series with an announced book, then weekly by default), resumable and stoppable.
- "Where to buy" on each missing or upcoming volume: Kobo, Fnac (French books), Google Play Books, Amazon, Bookshop.org and Apple Books (found through Apple's public search), searched by ISBN when known, with a preferred store listed first. Publishers known to sell DRM-free (Tor, Baen, Angry Robot, Bragelonne, ActuSF, Le Bélial'…) are marked in every store, with the source of that policy; otherwise the panel says DRM depends on the edition and is shown on the store page. Each store says what you get: an EPUB file for the library, or a book that stays in the Kindle or Apple Books app.
- Sorting engine (`src-tauri/src/sorting/`): the reference Python scripts' arbitration and tag vote, ported. For each book it crosses the sources' findings, proposes clean metadata and covers, gives the source of every change and raises alerts. Checked by `examples/sort_check.rs`: the same decisions as the scripts on all 473 books of the 11 batches sorted so far.
- "To sort" page: a batch's books with their alerts; for each book the changes (current, proposed, source) with a box to refuse each one, the cover to choose, the title to pick when a book had several; "Skip" or "Validate". Choices are saved in Librarian's data folder. For now a batch comes from a folder prepared by the scripts.
- Librarian's own library (`src-tauri/src/folder/`): a folder holding one sub-folder per book (`Author/Title/` with the book's files, `cover.jpg` and the card `book.json`), created from the calibre library, which is only read. Each file is read back after the copy and compared with the original (SHA-256); the work can be stopped and continued, and running it again copies the books added to calibre since without touching the others. No database in the folder: each device keeps an index in its data folder, rebuilt from the folder. Checked by `examples/library_check.rs` against calibre, field by field, on 1,702 books.
- Writing "To sort" choices: the validated books of a batch are written into their cards (and the chosen cover downloaded and checked) when the user asks; the earlier card and cover go to the book's `history/` folder, the folder and files are renamed after the new title and author, and each change can be undone.
- Adding books (`src-tauri/src/folder/add.rs`, `src-tauri/src/bookfile.rs`): files or folders, picked or dropped onto the window, are copied (and checked) into new book folders; the originals are left alone. The card comes from what the file says about itself (EPUB and KEPUB: title, authors by role, series, language, publisher, date, summary, ISBN, subjects, cover) or from its name ("Title - Author"). Formats of the same book dropped together make one book; a file whose bytes are already in the library (SHA-256, kept in each card) is not added again. A library can be started empty or opened from an existing folder: calibre is not needed.
- Sending books to a Kobo over USB (`src-tauri/src/device.rs`, `src-tauri/src/bookfile/embed.rs`): the reader is recognised by its `.kobo` folder; the best format it opens is sent (KEPUB, EPUB, PDF, CBZ, CBR, MOBI, TXT, RTF) into a `Librarian` folder. For an EPUB whose own record differs from the card, the copy sent is rewritten to say what the card says (title, authors, series the EPUB 2 and EPUB 3 ways, the library's cover when the file's is a JPEG); every other part is copied byte for byte, the copy is read back, and the library's file is left alone. A list on the reader remembers what was sent, so a book is replaced rather than sent twice. Checked with a simulated reader; to be confirmed on a real Kobo (in particular whether its firmware shows the series).
- Other e-readers seen as a USB disk: a table of families (Kobo, Kindle, tolino, Sony, Nook, PocketBook and Vivlio, Bookeen, Onyx Boox, and "any other reader or disk") gives the formats each opens, best first, and its books folder, taken from calibre's device drivers. calibre tells readers apart by their USB identifiers; Librarian looks at the disk: folders only one family has (`.kobo`, `documents` and `system` on a Kindle, `.tolino`, `Sony_Reader`, `NOOK/My Files`) or the disk's name, and only on disks that can be unplugged. For a disk it does not recognise, the user says which brand it is, and that is remembered for that disk. Checked with simulated readers only.
- Light and dark themes: the system's by default, the user's choice kept on the device.
- A page for each book (`src-tauri/src/folder/edit.rs`): details, summary and the source of each value; editing the card by hand (title, authors, series and cycle, each with its name and number side by side, tags, language, first publication, publisher, rating, summary), a new cover from an image file, undoing the last change, and removing the book, whose folder goes to the system's recycle bin. Edits keep the earlier card like every other change, and the folder and files follow a new title or author.
- A table view of the library besides the cover wall (`src/table.ts`, `src/components/BookTable.tsx`): columns to show or hide, any column to sort on, the choice kept on the device. The series and the cycle each take two columns, name and number: sorting on "Cycle" orders by name, then by number inside each cycle, and books with nothing in the sorted column come last either way. Only the visible rows are drawn.
- Collecting the sources inside the app (`src-tauri/src/sorting/collect.rs`, `src-tauri/src/folder/gather.rs`): the user picks books of the library, and Librarian asks ISFDB, Apple Books, Open Library, Google Books, Wikipedia and Hardcover about each one, and reads the book's own text (EPUB), with the reference script's matching rules (same title, same author, same volume number) and the pause each service asks for. The answers make a batch to review like any other. Hardcover and Google Books are asked with the user's own keys (Settings); without a key Google Books mostly refuses. Checked against the scripts' own results on real books with `examples/collect_check.rs`. The other titles a book was published under (British and American titles…) are read from the ISFDB record of the work, as the scripts' second step did. A sort can be started from the To sort page, from a book's page or for a whole series.
- The user's keys (Hardcover, Google Books) are kept in the system's secure store (`src-tauri/src/vault.rs`): Windows Credential Manager, macOS Keychain, the Secret Service on Linux. A key saved earlier in the settings file moves there by itself; a system without a store keeps the file.
- Taking a library where it is (`src-tauri/src/folder/adopt.rs`): the first screen asks for the folder of the books, says what is in it and what will happen, then makes it the library in place. A calibre library: a card is written next to each book from calibre's database (read from a copy), files and folders keep their names, calibre's own files are untouched. A folder of book files: a book alone in an `Author/Title` folder stays there, the others are moved (not copied) into folders of their own, exact copies are left aside, files that are not books are not touched. A card that exists is never overwritten, so the work can be stopped and continued. The same chooser, in Settings, changes library. Copying a calibre library into a new folder (`folder/create.rs`) is no longer offered. Checked by `examples/adopt_check.rs` on a copy of a real calibre library: 1,711 books taken in 7 seconds on a local disk, no file moved or changed, and for every book the same values as calibre.
- On a book's page: the author's name opens the list of their books, the series its page, the cycle the series on that cycle; "Change the cover" asks the sources that hold images (about ten seconds) and the cover picked there replaces the book's, undoably. When sorting, a series of one book is not kept as a series, translations and adaptations are left out of the covers, and a refused key is said on the batch.
- Updates (`src/updates.ts`, Tauri's updater plugin): at each start Librarian asks the address in `tauri.conf.json` for a newer version, shows a banner, and on request downloads it, checks its signature, installs it and starts again; "Updates" in Settings does the same on demand. Not switched on yet, see below.
- E-readers, what they hold (`src-tauri/src/device/shelf.rs`): Librarian reads its own list, calibre's (`metadata.calibre`, whose book identities a library taken over from calibre keeps) and, on a Kobo, a copy of the reader's database (never the file itself). Each book of the reader is tied to the library by identity, else by title and author. Books finished on the Kobo are marked read in their cards (`reading`), shown by a mark on covers and settable by hand on the book's page; books whose title, author, series or cover the library changed since are listed and replaced where they are; an author's or a series' books are shown side by side, in colour when on the reader, greyed when only in the library. The library keeps what each reader held (`.librarian/readers/`, one file per reader, shared by every computer using the library): a dot of the reader's colour on each cover. Kobo model and software version, with the latest version Kobo's update service names (the serial number is not sent); an eject button (`device/eject.rs`). Checked by `examples/reader_check.rs` on copies of a real Kobo's lists: 707 books, 700 tied to the library, 76 read, 235 changed since.
- An Authors page in the menu (each author with a few covers, by name or by number of books), and "organize" instead of "sort" for putting the details of books in order.
- Sharper covers inside the app (`src-tauri/src/folder/enhance.rs`): in "Change the cover", a cover under 1,000 pixels is offered to be enlarged four times by Real-ESRGAN (the x4plus model) and brought down to fit in 1650 × 2200, as the reference script `enhance.py` does. The engine is not shipped with Librarian: the program `realesrgan-ncnn-vulkan` (MIT licence; its model and the ncnn library are BSD 3-Clause) is downloaded once from its authors' release page when the user agrees, the size being shown first (45 MB on Windows), checked against a SHA-256 written in the code, and kept in Librarian's data folder (`engines/`). It runs as a separate process on the graphics card, through Vulkan, on a copy of the cover: no image leaves the computer. Progress and a stop button; the earlier cover goes to `history/` like any other, and the card says the cover was sharpened, and from what size. A computer without a Vulkan graphics card, a download that fails or is not the file expected each get their own message, and nothing is changed. Tried on Windows with an NVIDIA card on real covers (200 × 323 → 800 × 1292, 410 × 661 → 1365 × 2200, about 8 seconds each, the first one including the download); the macOS and Linux engines are wired in with their checksums and not tried.

## Version 1 — desktop

### Doing without calibre (next)
- Publishing, so that updates work: a signing key (`pnpm tauri signer generate`; the public half goes in `plugins.updater.pubkey`, the private half stays with the maintainer and in the build's secrets), `bundle.createUpdaterArtifacts`, a release workflow that builds the installers for Windows, macOS and Linux and publishes `latest.json`, and a place the app can read without an account (the repository made public, or a public repository holding only the releases). Until the public key is set, the app does not look for updates and says so.
- Sharper covers: trying the macOS and Linux engines; an engine for computers without a Vulkan graphics card (an ONNX runtime inside the app is the candidate); sharpening the small covers of several books at once; removing the engine from Settings.
- Adding books: details read from MOBI, AZW3 and PDF files (only their name is read today), a watched "inbox" folder, and proposing to attach a new format to a book already in the library.
- E-readers: reading progress and status from KOReader's sidecar files and from readers other than Kobo (calibre itself reads none from modern Kindle files); writing a book's title and series into the Kobo's own database, as calibre's driver does, so that a refreshed book shows its new name at once (today the reader re-reads the replaced file by itself, which is not checked on a real Kobo); removing a book from the reader; converting formats the reader does not open; the eject button is not tried on a real reader yet, nor on macOS and Linux.
- E-readers that do not show up as a disk and speak MTP instead: recent Kindles, Android readers such as today's Boox, the latest Nook, Supernote. Old Sony readers (PRS-300 to 950) need their own catalogue file updated. Cover thumbnails some readers want next to the book (Kindle `system/thumbnails`, first Nook) are not written.
- Editing several books at once; merging two books that are the same one; attaching another format to a book.
- In the table view: columns to reorder and resize, the publisher as a column, and choosing several books to act on them at once.
- From calibre: custom columns other than a "cycle" series column, reading positions and annotations are not taken yet. The read-only view of a calibre library, from before libraries were taken in place, is still in the code (`library::import`) and can go.

### Missing books and new releases (next)
- More sources for the watch (ISFDB, national libraries), and series names cleaned by sorting the library so fewer series are "not found".
- A notification when a new volume appears.

### Buying a missing book
- Affiliate programmes (Kobo/Rakuten, Fnac, Amazon Associates, Apple, Bookshop.org): clearly labelled links that can be turned off, with the disclosure shown before the first one is enabled. Links carry no tag today.
- A longer, sourced list of DRM-free publishers, per country.
- The purchase happens in the store; Librarian never sells books itself.
- Downloaded DRM-free files are picked up from a watched folder (Downloads or an "inbox"), identified and proposed for filing. Books locked by DRM (Apple Books, Kindle, Adobe DRM) are recorded as "owned at…" with a link.

### Sorting a library ("To sort") (next)
- Collecting: sources chosen by the book's language (today everything is asked in English), reading the text of formats other than EPUB, and an estimate of the time a large batch will take.
- A "simulate" step before writing, and the cover actions of the mock-up (keep a spare cover, add an image).
- Identification by the AI (MCP or API key) in the scripts' decision format, and user rules (series names, tags) as settings.
- Sources chosen by the book's language (see below).

### Metadata sources by language
- Universal: Wikidata, Wikipedia, Google Books, Open Library, Apple Books (storefront chosen by language), ISFDB for genre fiction.
- National and community sources first when the language is known: BnF (French), Deutsche Nationalbibliothek (German), Biblioteca Nacional de España, OPAC SBN (Italian), Biblioteca Nacional do Brasil, FantLab (Russian, Ukrainian), Biblioteka Narodowa (Polish), KB (Dutch), NDL Search (Japanese), National Library of Korea, National Central Library of Taiwan, National Library of Israel…
- Amazon only through its official Creators API (Associates account with enough qualifying sales); never scraped.
- Sources marked `verify` in `src/metadata/sources.ts` must have their access terms checked before they are wired in.

### Sync: the library is a folder
- Simple: any folder synced by the user's own tool (Google Drive, Dropbox, OneDrive, iCloud Drive, Proton Drive, pCloud, Syncthing, a NAS…).
- No database in the shared folder: one folder per book and a local index rebuilt from the folder (done); one journal per device for reading status, rating and progress, and merging two versions of a card field by field (the cards already record when each field changed).
- Advanced (and needed for phones in v2): WebDAV (Nextcloud, Synology, kDrive, Yandex Disk, Jianguoyun), S3-compatible storage, SFTP; rclone as an optional engine.

### Integrations
1. Kobo over USB and KOReader: read status, rating and progress come back to the library.
2. Import of Goodreads and StoryGraph exports, and Hardcover through its API (both ways).
3. OPDS catalogue on the home network, so any reading app can browse the library.
4. Readwise (highlights) and Send to Kindle.
5. Obsidian: one Markdown note per book in a vault folder (metadata, rating, status, then highlights).
6. Later: Audiobookshelf, public libraries (Libby, PNB), Notion as an option.

### AI
- Every action is a tool: used by the interface, by Claude Desktop through MCP (no API key), or by an agent with the user's own API key.
- It works without AI; the AI proposes, the user validates.

### Themes
- Restful themes that recall a library, in place of today's two plain ones: light oak, dark walnut, metal, paper… each a set of colours, a texture and type, easy on the eyes.
- A theme is a small file of named colours (the interface already takes all its colours from such names), so several can be offered, switched between, and imported.
- "Make your own with your AI": Settings gives a ready-made prompt describing the theme file; the user pastes it into their assistant, gets a file back and imports it. An imported theme is checked before it is applied (colours only, text contrast high enough to read).

### A first version to live with
- An installer built from the repository (`pnpm tauri build`), tried in the real window on the maintainer's own library: opening the library in place, organizing a batch, sending to and refreshing a real Kobo, ejecting it.
- Then publishing (see "Publishing" above), so that later versions arrive by themselves.

## Version 2 — reading
- The same app on Android and iOS; reading with foliate-js.
- "You finished this book — your rating?" (1 to 5 stars), and the book shows as read in the library.
- Direct sync with cloud storage from phones; KOReader plugin for e-ink readers.

## Translations
English is the reference. The other languages were machine-assisted and need native review; they will move to Weblate (free hosting for free software) once the repository is public.
