# The library on the home network

How Armarius gives its books without the cable to what is in the house: a catalogue any reading application can browse (OPDS), the library in a browser, the place reached kept between KOReader's devices, and a Kobo that syncs with Armarius as it does with its maker's shop. What each session has to do is in the [audit](AUDIT.md), "The sessions of the six fields"; this page is what they build, and it is kept up to date as they build it. What the six fields share is in [AFTER-1.0.md](AFTER-1.0.md).

Written on 2026-12-28. It is the first time Armarius listens on a port. Books sent by mail are in [MAIL.md](MAIL.md).

## What is there today

Read in the code on 2026-12-28 `[seen]`.

- **Nothing listens on the network.** The only listener is the sign-in's, on `127.0.0.1`, for one answer (`oauth.rs`). The assistant's door is a named pipe or a socket file, made without a port on purpose: "so that no page of the Web can knock at it" (`connector/door.rs`).
- **How a thing that lives beside the window is started and stopped**: the connector (`connector/mod.rs`): a runtime of its own, opened or closed as its setting says (`Connector::follow`), started in `setup`, stopped when Armarius ends.
- **What a caller may read is already written**: `find::ask` and `find::lines` (the books, as the window asks them), `Card::read`, `card::own_file` (the only safe way to a file a card names), the thumbnails' folder.
- **What an e-reader says of a reading** enters by `device/shelf.rs`, `sync_reading`: read stays read, the part read follows the reader, the stars go to a book that has none.
- **KOReader's files** are read whole (`device/koreader.rs`); nothing is written to KOReader. Armarius keeps a SHA-256 of each file, not the print KOReader makes of a book.
- **A Kobo** is known by its `.kobo` folder; its database is read on a copy and written in one transaction after a backup (`device/kobo.rs`). Its settings file was never touched before NW5. Armarius makes KEPUB files (`convert`, `examples/kepub_check.rs`).
- **A password** is kept in the system's secure store (`vault.rs`, `settings.rs`), never sent back to the window.

## What is known of each caller

The lines on OPDS were read by NW1, those on KOReader's sync by NW4, those on a Kobo by NW5: in the sources of the programs that call or are called, and nowhere on a device.

**OPDS.** Read on 2026-12-28: the specification (OPDS 1.2, opds-community/specs, `opds-1.2.md`), the source of KOReader (`plugins/opds.koplugin/opdsbrowser.lua`, `opdsparser.lua`), the source of Librera (`com/foobnix/opds/OPDS.java`, `Link.java`) and Readest's notes on OPDS. A catalogue is Atom feeds over HTTP: feeds that lead to feeds (navigation) and feeds of books (acquisition), a link by file with its kind, a picture and a thumbnail, a search described by an OpenSearch file, pages by `rel="next"`: as was thought. What the three programs add:

- **KOReader** sends the password with its first call. It asks for OPDS 2.0 first and reads 1.x as well. It takes a file by its `type` and does not know `application/kepub+zip`, so a KEPUB is given as the EPUB it is. It asks `HEAD` for a file's name, in `Content-Disposition`. It follows `rel="next"` by itself, and takes the search from the OpenSearch file or from an Atom link holding `{searchTerms}`.
- **Librera** asks first without a password, then again after the 401: a call without one is no wrong password. It shows one author only, the last. It keeps a feed ten minutes.
- **Readest** keeps a cover until its book's `updated` changes. It is a web page in a window of its own, so its calls may carry an `Origin`: a call is refused by its `Host`, never by its `Origin`. It reads strict XML.

Moon+ Reader, KyBook, Panels, Marvin and Thorium are said to read OPDS too `[thought]`: no page of theirs was read. OPDS 2.0 (JSON) can come later.

**KOReader's progress sync.** Read on 2026-12-29: its server's source (koreader/koreader-sync-server: `syncs_controller.lua`, `routes.lua`, `errors.lua`), KOReader's (`plugins/kosync.koplugin/main.lua`, `KOSyncClient.lua`, `api.json`, `frontend/util.lua`), and a description of the protocol by someone else, with figures to check against (pid1/kosync-conformance). The four calls are as was thought: `POST /users/create`, `GET /users/auth`, `PUT /syncs/progress`, `GET /syncs/progress/<document>`, in JSON. What the sources add:

- **The key** is the MD5 of the password, in small letters, in `x-auth-key`, with the name in `x-auth-user`. "Register" sends both in the body instead. The password itself never leaves KOReader; the key is worth as much as it for these calls.
- **A document's print** (`util.partialMD5`): the MD5 of 1,024 bytes taken at twelve places, 0 then 1,024 × 4ⁿ for n from 0 to 10, as far as the file goes. The code reads as if the first place were 256; it is 0, for the shift it uses counts in 32 bits. The published figures say so, and the tests hold them. The user may choose the MD5 of the file's name instead: nothing in the call tells one from the other.
- **What is said**: `document` (letters, digits and `_`), `progress` (a path in the page, or a page's number), `percentage` (0 to 1), `device`, `device_id`, sometimes the title and the file's name. The answer gives the server's own time. The last one said wins, though it goes back.
- **A document nobody spoke of** is answered 200 with `{}`: a 404 is shown as a fault.
- **A refusal** is `{ code, message }`. KOReader shows the message of a 401 at "Login" and of a 402 at "Register". After a 401 it does not try again; after another fault it keeps the place and says it later.
- **It waits little**: 2 seconds for an answer to a place, 5 in all.

**A Kobo's own sync.** Kobo publishes nothing of it. Read on 2026-12-29, in what those who answer a Kobo wrote: Calibre-Web (`cps/kobo.py`, `kobo_auth.py`, `services/SyncToken.py`, and its issues 1484, 2603, 2610, 2637, 3492), Komga (`KoboController.kt`, its DTOs, `KoboMissingPortFilter.kt`, its guide), Omnibus (`server/src/backend/kobo/`, `docs/kobo.md`), Calibre-Web-Automated's and Fliks's pages. What they agree on:

- **The settings file** is `.kobo/Kobo/Kobo eReader.conf`, the line `api_endpoint=https://storeapi.kobo.com` of `[OneStoreServices]`, added when it is not there. **The same section keeps other addresses**, which the Kobo writes itself from what the server answers (`image_host`, `image_url_template`, `image_url_quality_template`, `reading_services_host`…): putting `api_endpoint` back alone leaves covers and the shop's page asking the old server. An update of the Kobo, or a return to its first state, may write the file anew.
- **Plain `http://` is taken**: Komga's guide gives such an address for a house.
- **The Kobo leaves the port out of `Host`**: an address built from it leads nowhere, and touching a book only draws the page again. Addresses are built from the one the call reached.
- **It has to be signed in** to an account of its maker: without one it offers no sync at all.
- **The calls**: `v1/initialization` (some 150 addresses and settings), `v1/auth/device` and `v1/auth/refresh` (the second since the software 4.38 of November 2025: a sync without it fails), `v1/library/sync` (what is new, changed or gone since the token of the last answer, in pieces, `x-kobo-sync: continue` while there is more), `v1/library/<book>/metadata`, `…/state` read and written, `DELETE v1/library/<book>`, `v1/library/tags` (its collections), a cover at the size asked, a file by the address its details give, and a dozen others answered with nothing.
- **What was read** comes as "ReadyToRead", "Reading" or "Finished", with a part and a place in the Kobo's own marks (`kobo.12.3`), which only its KEPUB has. A book never opened is said "ReadyToRead". A finished book's place is the first page's, not the last's.
- **A file changed after the Kobo took it is not taken again**; its details and its cover are.
- **Highlights go by another road** (`reading_services_host`, a host without a path), and it is a dangerous one. When a book is opened, the Kobo asks there for its highlights, and **an answer of "none" erases those it holds**. Its maker answers "none" for a book it did not sell: measured by someone on a Kobo of theirs, 88 highlights before a sync and none after (Calibre-Web, issue 2610). Omnibus answers "not changed" (304) as long as it was told nothing, and the Kobo keeps its own.

## Decisions

Taken by the main session on 2026-12-28.

1. **Off until turned on**, in a part of Settings of its own ("Sharing"). The README's "Privacy" says what is given, to whom and when.
2. **One server, in the Rust** (`src-tauri/src/served/`), reading as the window reads. It lives while Armarius is open, and the window says so: a library on a computer that sleeps is not there.
3. **Two reaches**: this computer only (`127.0.0.1`), or the house's network: the one this computer is on when the sharing is turned on, and those the user adds; on any other the port is closed (since 2026-12-31, below). The first time the second is chosen, the system may ask to let Armarius through its firewall: the window says it before.
4. **A password, always**, even for this computer only: a page of the Web must not be able to read the library through the browser. It is the user's to choose, kept in the secure store, and asked the web's plain way (HTTP Basic), which every reading application knows. Ten wrong passwords from one address, and that address waits a minute.
5. **Plain HTTP**, and it is said: on the house's network a certificate nobody trusts would stop most reading applications. Whoever is on that network can read what passes. It is not for the internet, and the window says that too; nothing here opens a port on the router. **HTTPS was asked for on 2026-12-31 and is kept for the phone**: no authority vouches for an address of a house, so a browser would warn and most reading applications would refuse `[thought]`, and it does not close the port at the café. An Armarius on a phone has none of this against it: it can take the computer's own certificate from a QR code the window shows, and trust that one alone.
6. **A call is answered only for a name of this computer** (its addresses, its name, `localhost`): a page of the Web that points a name of its own at this computer is refused.
7. **The server writes nothing in the library**, with one exception: what a reader says of a reading, by the road the cable takes (`sync_reading`). No call adds, changes or removes a book. No path of the disk ever goes out; a file is found by the card.
8. **No crate: HTTP is written on `std::net`** (`served/http.rs`), as the sign-in's is. `tiny_http` was thought of, and read on 2026-12-28 (0.12.0 and 0.12.2): its licences would do (MIT or Apache-2.0, three small crates with it), but a caller has no time limit and its connection cannot be reached to set one, the size of a question has none either and it is read before any password, connections have no ceiling and those open go on once the server is stopped. Two faults of 2026 (CVE-2026-66753, CVE-2026-66752) are in every version before 0.12.2, published this very day.
9. **The catalogue** (`/opds`): new books, authors (by their first letter when they are many), series, tags, shelves, and a search that asks what the window's box asks. Fifty books a page. Each file of a book as it is in the library, unchanged.
10. **The library in a browser** (`/`): pages made by the Rust, that need no script to browse: the covers, the search, a book's page with its files to take. **Reading in the browser** (`/read/<book>`) is one page with the engine Armarius reads with, for the formats it reads without pdf.js (EPUB, KEPUB, AZW3, MOBI, FB2, CBZ); a PDF opens in the browser's own reader. The words are in the 17 languages, in the browser's language.
11. **KOReader's sync** (`/kosync`): any user name, with the server's password; the name of one of the library's people says that what it read is theirs, and among several people a name nobody has is on no card (EVERYWHERE.md, decision 10). Armarius keeps what each device says, gives it back to the others, and writes the part read on the book's card when it knows which book the document is: it makes KOReader's print of each file it gives through the catalogue. A document it does not know is kept all the same, so two KOReaders still agree. The part is written as being read, never as read: the last page is also where one looks at the index. A document named by its file's name is kept and is on no card.
12. **A Kobo syncs with Armarius** (`/kobo/<token>`): asked reader by reader, the Kobo plugged in. Armarius writes its own address in the Kobo's settings file, keeps the line that was there, and puts it back when the sync is turned off. The Kobo then receives **the books of one shelf** the user names (or the whole library), as KEPUB, with their covers and series, and says back what was read. **While it is on, the Kobo no longer syncs with its maker's shop**: Armarius answers nothing in the shop's place and passes nothing on, so a book bought there does not come until the sync is turned off, and the window says so before. (The pages of the maker's site, its dictionaries and the Kobo's own updates are still the maker's: Armarius does not touch their addresses.) It is marked "a trial" in the window until a real Kobo has been seen doing it.
13. **The computer's address must not change** for a Kobo to find it again; the window says how it is today and that the box of the house can be told to keep it.
14. **No session writes on a real e-reader, nor listens on the house's network**: every trial is on `127.0.0.1`, on a made-up library, with a Kobo made from a folder (`ARMARIUS_DEVICE_DIR`).
15. **No version holds the server before it is reviewed** (session NWR, by the model that audits), as the connector's door was.

Left out: the internet (a name, a certificate, a relay); an announcement on the network (mDNS); OPDS 2.0; books added through the browser; several passwords, one a person (it comes with people, EVERYWHERE.md).

## The addresses

```
/opds                        the catalogue's first feed
/opds/new  /opds/authors[/<letter>]  /opds/author/<name>  /opds/series[/<name>]
/opds/tags[/<tag>]  /opds/shelves[/<id>]  /opds/search?q=…  /opds/opensearch.xml
/file/<card>/<format>        a book's file, by the card's identity
/cover/<card>  /thumb/<card> its cover, whole or small
/                            the library in a browser, ?by=added|title|author&page=…
/search?q=…  /book/<card>  /read/<card>[/<format>]
/web/<file>                  what those pages load: a style, a script, the reader's engine
/kosync/users/create  /kosync/users/auth  /kosync/syncs/progress[/<document>]
/kobo/<token>/v1/…           a Kobo's own calls
/kobo/<token>/file/<card>    a book as KEPUB; /kobo/<token>/cover/… its cover
/api/v3/content/…  /api/UserStorage/…   where a Kobo asks for its highlights
/sync                        another Armarius: whose library, its shelves
/sync/books[/<shelf>]        its books, or a shelf's: an identity and a stamp each
/sync/card/<card>            a book's card, its files, whether it has a cover
/sync/cover/<card>  /sync/file/<card>/<name>   the cover, a file by its own name
```

Everything but `/kobo/<token>/` and the highlights' two asks the password. A Kobo cannot give one: its token (`armarius-` and 32 hexadecimal characters, made for that reader) is in the address, and is that reader's alone. A call for highlights carries no token either: it is answered "not changed", and only while the sync of a Kobo is on. (Put right by NWR on 2026-12-29: these addresses do say two things to a caller without a password: that a Kobo syncs here, and, by the answer to highlights sent, 204 or 503, whether a book of a given identity is in the library. See "By NWR" below. The second is closed since: it is said only where a Kobo called from in the last day.)

## The contract between the Rust and the window

NW1 (the Rust) and NW2 (the window) are written at the same time, against this. NW1 is right where the two differ, and writes the change under "Changed while built"; NW6 brings the window to it.

```
Served { on: boolean, port: number, reach: "computer" | "network", catalogue: boolean, pages: boolean, koreader: boolean }
PublicSettings gains   served: Served,  hasServedPassword: boolean

ServedState {
  listening: boolean
  failed: string | null       a code: "servedPortTaken", "servedNoPassword", "servedFailed",
                              "servedOtherNetwork", "servedNoNetwork"
  addresses: string[]         "http://192.168.1.20:8380", the one to give first
  today: ServedCaller[]
  waited: string[]            the addresses that gave ten wrong passwords in the last day
}
ServedCaller { address: string, what: "catalogue" | "pages" | "koreader" | "kobo", name: string | null, calls: number, books: number, last: string }
                              books: on how many books' cards it wrote how far they were read
```

- `set_served(served: Served, password: string | null) -> PublicSettings`. `password: null` keeps the one saved. Turning it on without a password is `servedNoPassword`; one of fewer than eight characters is `servedPasswordShort`, one that anybody would try first `servedPasswordCommon`.
- `served_state() -> ServedState`, and the event `served-state` when it changes (five seconds apart at most while calls come); the event `readers-changed` when a Kobo has synced (the window asks `readers_known` again).
- `served_here() -> ServedState`: given on the network this computer is on now, too. `servedNoNetwork` when none is recognised.
- The port is 8380 until the user names another. The day's callers are kept in memory, not on the disk.
- `ARMARIUS_SERVE_AT=127.0.0.1:<port>`, for the tests and the runs: the server listens there and nowhere else, whatever the settings say.

**A Kobo's sync** (NW5)

```
KnownReader gains   sync: { on: boolean, shelf: string | null, asked: string | null } | null     null: not a Kobo
```

- `reader_sync(key: string, on: boolean, shelf: string | null) -> KnownReader`. `shelf: null` with `on` is the whole library. Turning it on or off needs the reader plugged in (`readerNotThere`), since its settings file is written; changing the shelf does not.
- Errors: `servedOff` (the server is not on, or not on the network), `readerNotThere`, `readerNotKobo`.

### Changed while built

By NW1, on 2026-12-28. The types and the names of the contract are as written above.

- **What the contract left unsaid** is as the window supposed it: before anything is turned on, `{ on: false, port: 8380, reach: "computer", catalogue: true, pages: true, koreader: true }`; any user name; `last` in RFC 3339, UTC; `addresses` bare, without a slash at the end; `set_served` saves a password whether the server is on or not, and answers once the server listens or has failed to.
- **An empty password** takes away the one saved; it is refused (`servedNoPassword`) while the server is on. A port 0 is 8380.
- **A port taken** leaves the setting on and is said in the state. On Windows a port the system keeps for itself, or refuses, is said the same way.
- **`ARMARIUS_SERVE_AT` says where, not whether**: the server still has to be on, with a password. An address that is not this computer's own is `servedFailed`.
- **Decision 4**: a call without a password is asked for one and is not counted as a wrong one (Librera's way). Accents typed apart or together, in UTF-8 or Latin-1, are the same password.
- **Decision 6**: a name of this computer is the address the call reached, `localhost` when it came from this computer, or the computer's name, alone or with `.local`, `.lan`, `.home`, `.home.arpa`. Another is answered 421.
- **Only the house is answered**: a call from a public address is hung up on, whatever it asks, so that a port opened by mistake on the router gives nothing.
- **IPv4 only**, and one question a connection.
- **A second file of the same format** is at `/file/<card>/<format>-2`. A book without a file that can be given has no line.
- **Authors** come by letter when they are more than a hundred, with `other` for what begins with none.
- **`pages` and `koreader`** are kept and do nothing until NW3 and NW4: `/` is answered 404. Files, covers and thumbnails are given while the catalogue or the pages are on. `what` was "catalogue" or "pages" then.
- **`today`** is the last 24 hours, not the day since midnight, a hundred callers at most.

By NW3, on 2026-12-29.

- **The pages** (`served/pages.rs`): sixty covers a page, the last added first, or by title or author; the search asks what the window's box asks; an author, a series and a tag on a book's page lead to what the search finds of them. All of it is links and one form. A title, a name or a summary is written as text: a summary's markup is taken out, never passed on.
- **Their words** are the window's own, wherever they are in the locale files, taken by name by `build.rs`; `served.web` holds only what the window did not say already. The language is the first of `Accept-Language` that the window has, else English.
- **`/read/<card>/<format>`** reads one file of the book; without a format, the most comfortable (EPUB, KEPUB, AZW3, MOBI, AZW, PRC, FB2, FBZ, CBZ, then PDF). A CBR is only taken. Where the book was left, the size of the letters and the paper are kept by that browser alone: nothing goes back to the library.
- **The engine is given as it is in `src/vendor/foliate-js`**, with no build of its own. The program is 321 KB larger: 260 of the engine, 29 of the pages' own files, 32 of words.
- **What a book can do on that page**, which has the password: the window's own cleaning is used (`src/bookGuard.js`, one file for both), its pages are in a frame that runs no script (but in Safari, where the engine needs it), and the page's policy lets no script run but this server's and nothing be asked elsewhere.
- **A least length for the password: 8 characters** (`servedPasswordShort`, the number in `detail`), the spaces around it not counted. Ten tries a minute from one address leave 8 characters out of reach; fewer are often a word or a date. One saved before is kept.
- **Passwords with accents** were settled by NW1 (above, "Decision 4").
- **`what`** is "pages" for a browser that takes a file or a cover, "catalogue" for anything else, when both are on.

By NW4, on 2026-12-29.

- **KOReader's calls** (`served/kosync.rs`) are known by the key, and by it alone: the key opens neither the catalogue nor the pages, and the password in HTTP Basic does not open `/kosync`. A wrong key and a wrong password are counted together (ten, then a minute). `what` is "koreader", and `name` is null: KOReader's calls name the library they are made with, not KOReader.
- **A name, a place.** Any user name is taken, whatever its capitals, and each has its own places, as on KOReader's server: two people reading one book do not move each other's page. The devices of one person therefore need the same name; the window says so. The card has one reading: the last one said, whoever said it (since EV2, in a library of several people, whoever has the name of one of them: each has a reading of their own).
- **What is kept**, in the data folder: `kosync-places.json` (5,000 places at most, the oldest let go of) and `kosync-books.json` (the prints of the files given, 20,000 at most). Neither is in the library's folder.
- **The print is made when a file is given** by `/file/…`, to whoever takes it, while KOReader's sync is on. A book put on the reader by cable, or taken before the sync was turned on, is not known: its place goes between the devices, and is not written on the card until it is taken from here once. When two books hold the same file, the part read goes on the card of the one taken first, as long as it is in the library.
- **The card** is written by the road a reader's reading takes (`device::shelf::take_reading`): read stays read, the part follows the reader forwards and back, nothing goes in the book's history. A part under 0.5 % writes nothing. The window is told of the book by `library-changed`. When the card cannot be written the place is kept all the same, and the fault noted.
- **A place said late**: the call does not say when the pages were read, and a KOReader that found Armarius closed says its place at the next occasion. A new part therefore counts as read now: a book set aside, or marked not read, in the meantime is being read again. One marked read stays read.
- **Ctrl+Z**: a part written on a card after a gesture on that book makes Ctrl+Z leave the book as it is, as a reading by the cable or in Armarius's own reader does. An edit is still undone from the book's page.
- **Left out**: removing an account and changing its password, which KOReader never asks for.

By NW5, on 2026-12-29. The contract's types, command and errors are as written above.

- **The settings file** (`device/kobo_sync.rs`): one line is written, `api_endpoint`, the rest of the file byte for byte as it was. A copy of the whole file goes first in the data folder (`reader-backups/<reader>/`: the first ever made, and the last five). Turned off, every address of ours in that section goes back to what it was, those the Kobo wrote itself among them; a line someone else wrote since stays.
- **The address written is the one of the day.** "Update the address" writes it again, with the reader plugged in. The same shelf asked again is that; another shelf asked for needs no reader.
- **What is given is kept in the data folder** (`kobo-sync.json`, `kobo-given/`), nothing in the library's. Each answer has its mark (`ARMARIUS-<run>-<n>`): one the Kobo did not receive is said again; a mark not known, the shop's say, and all is said from the start.
- **A hundred books an answer at most, or five seconds of reading cards**, then `x-kobo-sync: continue`.
- **A shelf deleted takes nothing off the Kobo**, nor does a library that is not there, or another one open: the call fails (503) and the Kobo tries again another day. A book taken off the shelf, or gone from the library, is said gone. **It is said gone only when it is sure**: the index must be this library's (another one opened, then this one again, leaves the other's index until the folder is read: 503), and a book the index does not list must have no card in its folder any more (a card a sync tool holds leaves the index for a moment). While the last reading left a card it could not read, no book out of the index is said gone: "My library" shows such a card, and it is to be put right first.
- **"To read" empties itself**: a book finished on the Kobo leaves that shelf, and so the Kobo. The window says it beside the choice of the shelf, with what else leaves.
- **KEPUB**: the library's own when there is one; otherwise made when the Kobo asks, one at a time, and kept in the data folder (50 files, 500 MB at most). A book that cannot be made into one is given as its EPUB. PDFs and comics are not given.
- **A book removed on the Kobo** stays in the library, and is not given again until it leaves the shelf and comes back, or the sync is turned off and on. The Kobo's collections stay on it; the shelf is not made into one.
- **What was read** goes on the card by the road the cable takes (`take_reading`). "ReadyToRead" writes nothing. A date after today is today's; no part said leaves the one known; a part older than the card's, or 0 % where some was read, is not written. The other way, a new book comes with its state; afterwards the Kobo is told only of a book read elsewhere.
- **Highlights**: 304, always. Those the Kobo sends are taken as received for a book of the library and refused (503) for another, so that it keeps them to send them to its maker later `[thought]`. Armarius keeps none.
- **What a Kobo asks that Armarius does not know** is answered `{}`. The place of a book of the shop's, read while the sync is on, is answered as received and is lost to the shop.
- **The shop's parts are said off** in the addresses given: audiobooks, codes, subscriptions, points, wish list.
- **Forgetting a reader** puts its settings back when it is plugged in. One forgotten while away keeps calling Armarius, which refuses it, until its sync is turned on and off again: the address left there is known by its token's first letters, whatever the computer's address is by then, and the shop's is put back.
- **In the window**: Settings › E-readers, under a Kobo's line. What it costs is said before "Turn on" can be pressed.

By EV6, on 2026-12-29: **another Armarius** (`served/sync.rs`; the asking side is `taking.rs`).

```
Served and SERVED_THINGS gain   armarius: boolean          false until turned on (since 2026-12-31)
ServedCaller.what gains         "armarius"

GET /sync                 { format: 1, library, name, books, shelves: [{ id, name, kind?, books }] }
GET /sync/books[/<shelf>] [{ id, stamp }]
GET /sync/card/<card>     { stamp, card, files: [{ name, size, sha256? }], missing?: [{ name, size, sha256? }], cover }

taking_state() -> { possible, from: { address, name, library, shelves: string[] | null, last } | null, hasPassword, keysInVault }
taking_look(address, password | null) -> { address, name, books, shelves }
taking_start(address, password | null, shelves | null) -> { taken, changed, total, left, failed: [{ title, code, detail }], stopped: { code, detail } | null }
taking_cancel()   taking_forget() -> as taking_state
events: "taking-view" (the library, open and still empty), "library-changed" (its books, as they come), "taking-progress"
AppInfo gains   phone: boolean
```

- **It is read, and nothing else**: no call under `/sync` writes. What a phone changes is not sent back yet (EVERYWHERE.md, "Changed while built").
- **A stamp** changes when the card or the cover does. The list is made from the index alone; a card is read from the disk, once asked for.
- **A card goes without where it came from** (`origin` can hold a folder's path), and without the files that are not there, which are named apart (`missing`), as the card remembers them: a file renamed, then lost, is still known on the other side by its print. A file is given by the name its card gives it, and by no other.
- **The rest of the card goes with it**: the rating, what was read and when, the fields of one's own. Not the notes. (The review of the server, below, did not read `/sync`, which was being written.)
- **A layout this version does not know is refused** (`takingNewer`) rather than half read.
- **A shelf with no book is not offered.**
- **The address typed** is an IPv4 address of the house or a name that leads to one; the port is 8380 unless it is said; `https` is refused. The password is sent to an address of the house and to no other, by no proxy, and is not taken along when an answer sends elsewhere.

By NWR, on 2026-12-29: the review of the server (the [audit](AUDIT.md), "Review of 2026-12-29, on the home server"). No code changed. Where the code differs from what this page says, or says more; the numbers are the review's findings.

- **Decision 3, "the house's network"**: the port is open on every network card (`0.0.0.0`), and a caller is "of the house" when its address is private: RFC 1918, 169.254, 100.64/10. A portable computer goes on answering on whatever network it joins: a café's, a hotel's, an office's gives such addresses too. Nothing in the code knows the network changed (2).
- **Decision 4, "ten wrong passwords from one address"**: ten a minute for each address, with no count for all of them together, and 1,000 addresses remembered at most. A wrong Kobo address is counted with the wrong passwords and keys. **A right one of any of the three forgets the wrong ones of its address**: whoever has a Kobo's address is not held to ten passwords a minute (1). A call refused is shown nowhere, not in "Who connected today" either (4).
- **"Eight characters are out of reach"** (NW3) holds for eight drawn at random. Any eight are taken (3).
- **Decision 7, "the server writes nothing in the library" but a reading**: so it is. What a reading is: its state, its part, its day and the device's name on the card; the days finished; and the book taken off the shelf "To read" when a Kobo says it finished. A Kobo's address may say "finished", on any day up to today, of any book of its shelf. Nothing of it is kept in `history/` (12). In the data folder a `GET` of a file writes too: the file's print, while KOReader's progress is on.
- **Decisions 9 and 10, "a search that asks what the window's box asks"**: so it does, by `read:`, `rating:`, `added:`, `organized:` and the fields of one's own as well. What no feed and no page shows of a card can be asked that way (9). A search has no longest length but a question's head, 16 KB (8).
- **Decision 11, "each has its own places"**: a name keeps its places apart, and keeps nobody out: whoever has the password reads and writes the places of any name it gives (14).
- **Decision 12, a Kobo's token**: made once, kept while the sync is on whatever the password becomes, and kept in `kobo-sync.json`, not in the secure store (10).
- **Decision 15**: reviewed. Nothing holds a version back as a fault of the first weight would. Four findings are to be closed before the sharing is offered to users: 1, 2, 12, and 15 (`scripts/risk.mjs` does not name `served/`: a change to who is answered is merged without being read by someone else).
- **Connections**: 128 at once, 64 from one address, ten seconds for a question's head: 64 that say nothing keep their address out meanwhile (5).

By the session that put NWR's findings right, on 2026-12-29. The numbers are the review's; what "By NWR" says above was so before it.

- **Wrong passwords and wrong Kobo addresses are counted apart** (1): a Kobo's address forgets wrong Kobo addresses only, and a Kobo is not made to wait for the wrong passwords of its address.
- **A book finished, or no longer set aside, by the network keeps its card in `history/` first** (12): "Undo the last change", on the book's page, gives it back. A part read keeps nothing: it is said at every page, and twenty of them would push the user's own changes out. Undoing does not put the book back on the shelf "To read". The cable's road is as it was.
- **A day more than 24 hours before the book was in the library is not believed** (12): the book is read, and the day is today's. For a card that does not say when the book came: before 2010, the year of the first Kobo. A part read of such a day never takes the place of one known, nor takes up again a book set aside.
- **The window shows, for each caller, on how many books' cards it wrote** (12), **and the addresses made to wait** (4), the last ten, until Armarius closes or another password is chosen.
- **A connection that has said nothing for a second gives its place** to a caller that finds none (5). The review's other way, eight places for an address, would have refused the fifty covers some applications ask for together.
- **A place in a book is 1,024 characters at most, and a name keeps 1,000** (13), its own oldest let go of first. The files are still written whole at each call: 5 MB at the very most, where it was 21.
- **A search is 500 characters at most** (8), as the assistant's.
- **A password among some hundred of the commonest, or of three different characters or fewer, is refused** (3). One saved before is still taken.
- **Said in the window**: a Kobo's address is not changed by a new password (10); a user name is no lock (14).
- **Highlights** (7): 304 for all, as before. The review proposed to ask the password of an address no Kobo called from; a Kobo that opens a book after Armarius was started again, before it syncs, would then be refused, and nobody knows what it does with its highlights when it is. So only the answer that told a book of the library from another is kept to where a Kobo called from.
- **Left as they are**: a count for all addresses together (3), since holding a wrong answer back does not slow whoever does not wait for it, and takes a place from the others; the name "Armarius" said to a caller without a password (6), which reading applications show their user; that a Kobo syncs here (6), said by the 304 above.

By the session of 2026-12-31: findings 2 and 9, as the maintainer answered, and the phone's part off.

- **The networks the user said** (2; `served/house.rs`): a network is known by its box, a print of the gateway's hardware address and of its IP address, kept in `settings.json` (`servedNetworks`, twenty at most) and never sent to the window. The sharing turned on for the house's network keeps the one this computer is on then, and forgets the others; "Share on this network too" adds one. Of two networks at once, the one kept is the one whose address the window gives first (192.168, then 10, then the rest).
- **On any other, the port is closed**: looked at every ten seconds, and the window told (`servedOtherNetwork`; `servedNoNetwork` when no box is recognised). Back on a network said, it opens again by itself.
- **On two networks at once, one said and one not**, the port is open on every network card (`0.0.0.0`), and a connection that reached this computer by another address than its own on the network said is closed before a byte of it is read. A program that looks for open ports there sees one that hangs up.
- **What is no longer reached**: a private network laid over the Web's (Tailscale's 100.64, a VPN) has no box with a hardware address, so the library is not given on it. A house without a box (two computers and a cable) neither.
- **For ten seconds at most, and the time a silent box takes, the last look still holds**: a computer that wakes on another network with the very address it had at home answers there until the next look, the password still asked. With another address, nothing is answered.
- **Two networks at once on Linux and on a Mac** `[thought]`: what is looked at is the address reached, not the card the call came by; a neighbour on the network not said who sends to the home address through this computer may reach the port, and meets the password.
- **A box that does not answer is waited for** when the sharing is turned on and at the start of Armarius with it on; the small settings saved meanwhile wait too.
- **What it does not hold against**: someone who gives their box the hardware address and the IP address of the user's. On one's own network the password still passes unencrypted (decision 5).
- **Settings of an earlier version**, the sharing on for the house's network: no network was said, so it is paused until the user allows it.
- **How each system says it**: Windows by its own calls (`GetAdaptersAddresses`, the neighbour asked anew unless it was just heard from); a Mac by `netstat` and `arp`; Linux by `/proc/net`. A byte is sent to the box on the last two, so that they ask its hardware address.
- **A search from the house finds nothing by what no page shows** (9): `read:`, `rating:`, `organized:` and `added:` are words like others there, and no word finds a book by a field of one's own. The review had seen the fields by their name only; they were found by a word typed alone too.
- **`armarius` is off until turned on**, there being no Armarius for a phone. Whoever saved a setting of the sharing before keeps theirs.

By the maintainer's first trial, on 2026-12-31: a real Kobo asked to sync said "failed" ([testers/2026-12-31.md](testers/2026-12-31.md)). **Its cause is not known.** What was read since, in the reports of those whose servers real Kobos called:

- **Between `v1/initialization` and `v1/library/sync` a Kobo asks its maker's shop some ten things more**: `v1/affiliate` (before all), `v1/user/profile`, `v1/user/loyalty/benefits`, `v1/products/books/subscriptions`, `v1/deals`, `v1/assets`, `v1/analytics/gettests`. **One that is refused, or sent elsewhere, ends the sync before the books are asked for**, and the Kobo says "Sync failed" and no more. Armarius answers each `{}` or what Calibre-Web answers, as those do whose syncs go to their end (Calibre-Web, issue 3776; Calibre-Web-Automated, 1679; Calibre-Web-NextGen, 2807).
- **A Kobo never paired, or put back to its first state, asks `POST v1/user/add-device` too**, and gave all up at a 404 (Calibre-Web-Automated, 1476). Armarius answered it `{}`; it now answers what signing in gives, which is what was seen to satisfy one. That `{}` would have stopped it is `[thought]`.
- **The Kobo's software 6** (6.0 in October 2026, 6.1 in December) stops at an answer that sends it elsewhere (307), which 4.46 followed. Its installation took the line `api_endpoint` out of the settings file for some: the Kobo then syncs with the shop, and Armarius's window still says "on". One server's users find no way to sync on 6.1.286258, unexplained when this was written (BookOrbit, issue 2639).
- **`oauth_host` stays the maker's**: a Kobo whose word has run out asks another there, by the Internet, and goes on. Servers that put their own address there without the port were failed by it (Calibre-Web-Automated, 1670).
- **The first sync here brings the mark of the last one at the shop's**, some 4,300 characters (hassio-addons, app-calibre-web, 7). Armarius takes 16 KB of headers in all; past that it answers 431.
- **A Kobo sends its account's own word (`Authorization`) to the address it is given**, says one of those servers, whose maker's shop answered to it (Calibre-Web-NextGen, 3091). Armarius neither reads nor keeps it, and it crosses the house's network in clear. The README and the window say that the account stays between the Kobo and its maker: to be put right once line M-NWR7 of the check-list has seen it on a real one. The first call that brings it has a line in the journal of faults, without what it says.
- **A Kobo that calls and gets no list of books is written in the journal of faults**, two minutes after: the last things it asked, in order, and what each was answered, without the reader's token, its number nor a book's. Nothing was written of it before, there nor in the window. So is, once each time Armarius is open, a question refused before it could be read (its length, its form), with the number it was answered. A Kobo that never reached this computer leaves no line, and is not in "Who connected today" either.
- **A private network laid over the Web's** (a VPN) may keep the house's devices from this computer while it is on, whatever Windows' firewall says `[thought]`. The address written on the Kobo is the house's all the same: seen on a computer with one on.

### Left unsaid, and what the window supposes (NW2, 2026-12-28)

The Rust is right where it answers otherwise. **Joined by NW6 on 2026-12-29**: read against the Rust and tried in the application's own window, points 1 to 6, 8 and 9 are as supposed. Point 7 is not any more: a password has eight characters at least (`servedPasswordShort`), and the window says so before one is typed; its accents are read however a program sends them (UTF-8 or Latin-1, composed or not).

1. Before anything is turned on: `{ on: false, port: 8380, reach: "computer", catalogue: true, pages: true, koreader: true }` (`SERVED_OFF`).
2. **Any user name** is taken, by the catalogue and the pages as by KOReader's sync: the window says "any user name and your password".
3. `last` is a date and time a browser reads (RFC 3339). One that cannot be read is not shown.
4. `addresses` are bare, without a slash at the end: the window adds `/opds`, `/` and `/kosync`, for what is given only.
5. `set_served` with a password and `on: false` saves the password: the window saves it first, then turns on with `password: null`.
6. `set_served` answers once the server listens or has failed to. A port taken is in the state (`failed`), the setting staying on.
7. The window lets through a port from 1024 to 65535, and any password that is not made of spaces only. **No least length is written anywhere**, and nothing says what becomes of a password with letters outside ASCII, which programs do not all send the same way in HTTP Basic. (Both settled since: see NW3 above.)
8. `today` is the Rust's to empty at midnight: the window shows what it is given.
9. The window's words are `served.*` in the locale files, and all of English is read at the start. The browser pages' words (NW3) are better under `served.web`, for `build.rs` to take that part alone.

## Tried, and not tried

- **NW1, 2026-12-28**: a client inside the tests, on `127.0.0.1` and on made-up libraries of 1 to 120 books: every feed read to its end, a search, files whole and by parts, each refusal, the server turned off under a download, the library and the data folder compared before and after. No reading application was pointed at it, and nothing listened on the house's network: that a feed pleases KOReader, Librera and Readest is concluded from their sources, not seen.
- **NW3, 2026-12-29**: each page read as text by the tests, in four languages. In Chromium on this computer, on 125 made-up books: browsed, searched, books read as EPUB, FB2 and CBZ, one in Arabic, and pages turned by keys, buttons and touch on a phone's screen that was simulated. The books made to misbehave, as EPUB, MOBI, AZW3 and laid out in advance: no script ran and nothing was asked of the network, with the frame closed to scripts and with it open as it is for Safari. **Not tried**: Safari and Firefox, a real phone, a large book over a slow Wi-Fi, a PDF in each browser's own reader. A comic in EPUB that does not say its pages are pictures is read as text there; the window sees it (`src/pageBook.ts`).
- **The window (NW2)**, on stand-ins only: no server answered it, nothing was typed on another device, and the system's question about its firewall was not seen. It says what decisions 3 and 5 ask it to say.
- **NW5, 2026-12-29**: a Kobo played by the tests, on `127.0.0.1`, with a settings file in a made-up folder: every call as those who answer a Kobo describe them. **Not tried**: a Kobo. That it takes the line, asks in this order, keeps its highlights and finds the shop again afterwards is concluded from what others wrote, not seen.
- **NW4, 2026-12-29**: the four calls as KOReader's source makes them, said by the tests on `127.0.0.1`; the print checked against seven published figures made with KOReader's own code. **Not tried**: KOReader itself, on a reader or on a computer.

- **NW6, 2026-12-29**: the application built for release, its window and its server together, on `127.0.0.1` and a made-up library of 1,000 books: `node scripts/window-run.mjs pages`, the steps `served-*`. The password chosen in Settings (with accents), sharing turned on, then the players of `scripts/served-run.mjs`: a reading application that follows the catalogue's links, a browser, two KOReaders, and a Kobo made from a folder, its settings file changed by one line and put back byte for byte. **Not tried**: any of the real ones; any network; `scripts/served-run.mjs` on a Mac or on Linux.
- **NWR, 2026-12-29** (the review): the code read whole; then `serve_library` on `127.0.0.1`, a made-up library of 300 books, and a script of the review's own: no password, a wrong name, addresses that lead out, sizes, 80 connections that say nothing, wrong passwords with and without a Kobo's address, KOReader's calls well and badly made, a Kobo's "finished", searches by what was read and of 2,000 words. The program was not built by the review: it was the one another session built that morning, from files that were `main`'s when compared. **Not tried**: any real caller; a second address, so nothing of what is counted for each address was seen from two; a network, the firewall, a call from a public address; the window; the reading page with a book written to do harm (NW3 did); a file written to do harm given to the engine that makes a KEPUB; what a real Kobo sends besides what Armarius reads; the Mac and Linux. No test was run.

- **EV6, 2026-12-30**: two Armarius, each the application in release, in its own window, on `127.0.0.1`: `node scripts/taking-run.mjs`. What it found and where it stops is in EVERYWHERE.md, "Tried, and not tried".

### What only hands can do

- The catalogue from a phone's reading application and from KOReader on a real reader, on the house's network: found, browsed, a book taken, its cover.
- The system's question about the firewall, on each system.
- KOReader's sync between two real devices; the part read coming back on the card.
- A real Kobo: the sync turned on, a shelf received, a book read on it and the part read back in the library, a highlight made before still there after a sync, the sync turned off and the shop there again. Until then the window says "a trial".
- The library in a phone's browser; a book read there.
- Two computers, or a computer and a phone: the books of a shelf taken over the house's Wi-Fi, the network cut in the middle.
- From the review (NWR): what a real Kobo sends to the address it is given, heard once on the network, to know whether its account's own token is in it; and a portable computer with sharing on, joined to another network than the house's, to see what the system's firewall lets through there.
