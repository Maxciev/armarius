# Roadmap

Librarian is built desktop first; the reading app (Android, iOS, e-ink readers) comes in version 2. Nothing below needs a server of ours.

## Done

- Read-only import of a calibre library (database copy + cover thumbnails), checked field by field against calibre itself.
- Cover wall, search, sorting, series list, series page with cycles.
- Interface in 17 languages, including right-to-left Arabic and Hebrew.
- Book language detection and a registry of metadata sources per language (`src/metadata/`).
- Missing books and release watch: for each series, the volumes listed by Hardcover (with a personal key) or Wikidata (no key), matched with the books owned (titles, or number and year for translated titles, across the whole library); missing volumes shown in their place in each series; "New releases", "Coming soon" and side stories listed apart; large sagas followed cycle by cycle; checks in the background (daily for series with an announced book, then weekly by default), resumable and stoppable.
- "Where to buy" on each missing or upcoming volume: Kobo, Fnac (French books), Google Play Books, Amazon, Bookshop.org and Apple Books (found through Apple's public search), searched by ISBN when known, with a preferred store listed first. Publishers known to sell DRM-free (Tor, Baen, Angry Robot, Bragelonne, ActuSF, Le Bélial'…) are marked in every store, with the source of that policy; otherwise the panel says DRM depends on the edition and is shown on the store page. Each store says what you get: an EPUB file for the library, or a book that stays in the Kindle or Apple Books app.

## Version 1 — desktop

### Missing books and new releases (next)
- More sources for the watch (ISFDB, national libraries), and series names cleaned by sorting the library so fewer series are "not found".
- A notification when a new volume appears.

### Buying a missing book
- Affiliate programmes (Kobo/Rakuten, Fnac, Amazon Associates, Apple, Bookshop.org): clearly labelled links that can be turned off, with the disclosure shown before the first one is enabled. Links carry no tag today.
- A longer, sourced list of DRM-free publishers, per country.
- The purchase happens in the store; Librarian never sells books itself.
- Downloaded DRM-free files are picked up from a watched folder (Downloads or an "inbox"), identified and proposed for filing. Books locked by DRM (Apple Books, Kindle, Adobe DRM) are recorded as "owned at…" with a link.

### Sorting a library ("To sort")
- The review page inside the app, with the metadata engine ported from the reference Python scripts.
- Sources chosen by the book's language (see below); every change shows its source and is validated before it is written, then backed up and checked.

### Metadata sources by language
- Universal: Wikidata, Wikipedia, Google Books, Open Library, Apple Books (storefront chosen by language), ISFDB for genre fiction.
- National and community sources first when the language is known: BnF (French), Deutsche Nationalbibliothek (German), Biblioteca Nacional de España, OPAC SBN (Italian), Biblioteca Nacional do Brasil, FantLab (Russian, Ukrainian), Biblioteka Narodowa (Polish), KB (Dutch), NDL Search (Japanese), National Library of Korea, National Central Library of Taiwan, National Library of Israel…
- Amazon only through its official Creators API (Associates account with enough qualifying sales); never scraped.
- Sources marked `verify` in `src/metadata/sources.ts` must have their access terms checked before they are wired in.

### Sync: the library is a folder
- Simple: any folder synced by the user's own tool (Google Drive, Dropbox, OneDrive, iCloud Drive, Proton Drive, pCloud, Syncthing, a NAS…).
- No database in the shared folder: one folder per book, one journal per device, a local index rebuilt from the folder.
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

## Version 2 — reading
- The same app on Android and iOS; reading with foliate-js.
- "You finished this book — your rating?" (1 to 5 stars), and the book shows as read in the library.
- Direct sync with cloud storage from phones; KOReader plugin for e-ink readers.

## Translations
English is the reference. The other languages were machine-assisted and need native review; they will move to Weblate (free hosting for free software) once the repository is public.
