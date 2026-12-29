# Everywhere: several computers, several people, a phone

How one library is used from two computers without losing what each wrote, by several people who each have their own reading, and on a phone or a tablet. What each session has to do is in the [audit](AUDIT.md), "The sessions of the six fields"; this page is what they build, and it is kept up to date as they build it. What the six fields share is in [AFTER-1.0.md](AFTER-1.0.md).

Written on 2026-12-28. It is the roadmap's "Version 2: everywhere", begun early on the maintainer's word.

## What is there today

Read in the code on 2026-12-28 `[seen]`.

- **The library is a folder of small files**, with no database in it, so that a sync tool (Dropbox, Syncthing, iCloud Drive) can carry it. Each computer has its own index.
- **A card knows when each of its fields changed** (`changed`), and keeps its earlier versions (`history/`).
- **Two versions of one thing are put together without asking** since EV1 (2026-12-29, `folder/together.rs`), when nothing is in doubt: a card, a book's notes, a shelf, the library's fields, the goals, an e-reader's record. See "How two versions are put together". What is in doubt waits in "My library" (`folder/found.rs`), as before.
- **`.armarius/` is watched** for the shelves, the fields, the e-readers' records and the copies a sync tool leaves there. Goals changed by another computer show when "My reading" is opened again.
- **A person exists as a first name on an e-reader** (`owner`, with a colour), tied to no reading. A card has one rating and one reading; any e-reader's marks go to that one card.
- **For a phone** (before EV4): the Rust is already built as the kinds of library a phone wants (`staticlib`, `cdylib`); `#[cfg_attr(mobile, tauri::mobile_entry_point)]` is above the wrong line of `lib.rs` (above a `use`, not above `run`); there is no `gen/android` nor `gen/apple`; no `cfg(desktop)` anywhere. What a phone cannot have is spread through the Rust: the update, one window at a time for one data folder, MTP, ejecting, the cover engine started as a program, the assistant's door, the bin, the secure store, the watch on the folder, the sign-in's listener.
- **The window** holds from 480 points wide and 300 high since 2026-12-28. A phone is 360 to 430 wide.

## Decisions

Taken by the main session on 2026-12-28.

### Several computers

1. **What one computer alone writes never meets another version**: its reading places, its journal of reading (READER.md, READING-LIFE.md) are files under its own name, `<library>/.armarius/computers/<computer>/`. This is the roadmap's "one journal per device".
2. **What several write is put together by Armarius itself**, when the sync tool leaves two versions:
   - **a card**: the merge that exists, done without asking when no field is crossed. Inside a field, where it can be done without a doubt: tags added on one side and removed on the other, each from the version both come from; the days finished, all of them; the fields of one's own, one by one; the reading, by its rule (read stays read; else the later day). A field truly crossed (two titles) still waits for the user, as today;
   - **a book's notes** (`notes.json`): by each note's identity, the later change kept, a note removed staying removed;
   - **a shelf**: its books, all of them (a book taken off on one side while the other added one cannot be told from a book added: nothing is lost, one may come back); its name and its search, the later;
   - **the small files** (`fields.json`, `people.json`, `goals.json`, an e-reader's record): entry by entry, the later change.
3. **Both versions go to `history/`** before a card is put together, and Messages says how many books were, with Ctrl+Z.
4. **`.armarius/` is watched**: what another computer changed there shows without a new reading of the folder.
5. **How the folder travels is still the user's tool.** WebDAV, S3 and SFTP from Armarius itself, with rclone as an engine, come after: once Armarius merges, any tool will do.

### People

6. **The people of a library** are in `<library>/.armarius/people.json`: an identity, a first name, a colour. Until a second is added there is one, and nothing shows.
7. **The card keeps the first person's reading**, as today, so an earlier version reads it right. **Each other person's is a file of their own**, `<library>/.armarius/people/<person>/marks.json`: by book, the status, the part read, the days finished, the stars.
8. **Who is at the window** is this computer's to remember, changed at the foot of the menu. What they see is theirs: the marks on the covers, the filters by reading, "To read" (a shelf each), "My reading", the goals, the notes they wrote. The books, their cards, the other shelves are everyone's.
9. **An e-reader is a person's**: its marks are written to them. The first name it has today becomes that person.
10. **The home server knows people by KOReader's user name** (NETWORK.md, decision 11), and gives a Kobo its owner's reading.

### A phone, a tablet

11. **The same application**, by Tauri's own way to Android and iOS: the window narrowed to one column under 480 points, a finger where there was a pointer. **Android first**: it is built on the Linux computers GitHub lends; iOS needs a Mac and Apple's signing, the maintainer's.
12. **What a phone does not have** is taken out by `cfg(desktop)`, in one pass: e-readers by the cable, the cover engine, the assistant's door, the update (the shop's own), the watch on the folder, taking a calibre library in.
13. **The books of a phone are in the application's own folder**, and come from the Armarius of a computer over the house's network: the phone asks the home server (NETWORK.md) for the cards, the covers and the books of the shelves chosen, and gives back its own files (its places, its journal, the notes). No other application is needed, and no folder of the phone is opened. `[thought]` Opening a folder another tool syncs (Syncthing, Nextcloud) asks Android for a leave the shops refuse to most applications.
14. **Nothing is published in a shop by a session.** A session builds an application that is not signed, and starts it in the workflow.

## How two versions are put together

Built by EV1 (2026-12-29), in `folder/together.rs`.

**What is taken for another version of a file**: its name, then a sync tool's words ("conflicted copy", ".sync-conflict-"…), a number (" (1)", " 2") or a computer's name in capitals ("-LAPTOP"); and, inside, the same identity. A copy made by hand ("book - Copy.json") is the user's.

**Two folders of one book are not put together.** A title or an author changed renames the book's folder; when the other computer changed the card meanwhile, the sync tool may leave that card alone in a folder of the old name. It was built, then taken out: a folder left behind and a folder still coming, its card before its book, cannot be told apart from what the disk holds, and the one that was coming went to the bin. Both folders stay as they are, and "My library" shows them. So a title changed on one computer and tags on the other is, most of the time, still the user's to settle.

**Who changed a field is proven, never guessed.** Each change of a field keeps the card as it was in `history/`, under the moment the field is dated by. The values a field had are followed back that way on each side, to the first both had: one side changed it, or both did. A date alone proves nothing. Nor does a field one side has and the other never had. When the entries are not there (not come yet, or beyond what the library keeps), or when an entry shows a change that was taken back, it is a doubt.

| | One side changed it | Both did, or nothing proves it |
|---|---|---|
| Tags | that side | from the version both come from: those added on either side, less those removed on either. No proof: a doubt |
| Days finished | that side | those of both |
| Reading | that side | read stays read; else the later; a mark taken off last stays off |
| Aside | the later | the later; never on a book that is read |
| Files, cover | that side, if they are in the folder | a doubt |
| Everything else, one's own fields one by one | that side | a doubt |

**One doubt leaves the whole copy** to the user, and nothing is written. So does a card that differs and seems only older, unless it was put together before: it may be a change taken back on the other computer, whose history has not come. An e-reader's record too, when the two give it two owners, two colours or two addresses; "My library" lists that one only when its name holds the tool's words ("conflicted copy"). It is looked at again when something of that book changes.

**The order**: both versions in `history/` (`…-own-book.json`, `…-copy-book.json`), then the card, only if its file is still as it was read, then the copy to the bin, only if it is still as it was read. Those of `.armarius/` are kept in `.armarius/history/`, the last sixty.

**No date is made**: a field keeps the date of the side it came from. Two computers that each put the same two together write the same bytes, and leave the sync tool nothing to hesitate on.

**When**: as the folder's watch reads what came; after the library is shown, at an opening; and when the user has the folder read again.

## What a phone does not have

Built by EV4 (2026-12-29). `desktop` and `mobile` are set by Tauri's own build: `desktop` is Windows, the Mac and Linux, `mobile` is Android and iOS.

**The rule, for every session that adds something to the Rust:**

1. **A new command is for both**, and says nothing, unless it needs what only a computer has: a cable, another program started, a port opened, a folder of the user's.
2. **A command for a computer alone says `#[cfg(desktop)]` twice**: above itself (above `#[tauri::command]`), and before its name in the list of `lib.rs`. The state it holds is managed in `as_a_computer`, not in `run`.
3. **A whole field for a computer alone** is a file in `commands/` and a module, each with `#[cfg(desktop)]` above its `mod`. What starts it says it too.
4. **A crate only such a module uses** goes under `[target.'cfg(not(any(target_os = "android", target_os = "ios")))'.dependencies]` in `Cargo.toml` (Cargo does not know the word `desktop`).
5. **A module both need, and one line of it only a computer can run**: the line alone is under `cfg`, and what a phone answers instead is written beside it (`folder/bin.rs`, `vault.rs`). When the crate behind it is not made for a phone, the module has a stand-in with nothing in it (`device/mtp_none.rs`).
6. **What the window may ask of a plugin only a computer has** is in `capabilities/computer.json`.
7. **`phone.yml` says when it is forgotten**, after the merge or by hand on a branch (`gh workflow run phone.yml --ref <branch>`): a crate that is not made for Android stops the build; a command gated in one of its two places does too, as code that is not used or a name that is not there. What it cannot say is that a command makes no sense on a phone: that is for its author.

**Left out of a phone** (39 commands of 187), and why:

| What | How |
|---|---|
| E-readers by the cable | their commands, `device/eject.rs`, `mtp-rs`, which is not made for Android. The readers written to by mail stay |
| The cover engine | `folder/enhance.rs`, `enhance_queue.rs`, `ncnn.rs`, `libloading` |
| The door for an assistant, and "You might like", which it fills | `connector/`, `rmcp` |
| The library given to the house | `served/`: a phone asks, a computer gives (decision 13) |
| A calibre library taken in, a folder chosen as the library | their commands, `commands/calibre_columns.rs`, `folder/proposed.rs`. `folder/adopt.rs` stays: the rest of the library uses it |
| The update, starting again, one window at a time | their three plugins |
| The window's place, its profile, its desktop, the data of the builds named Librarian | `window_place.rs`, `profile.rs`, `desktop.rs`, `migrate.rs` |
| The watch on the folder | not started; `folder/watch.rs` stays, for its `hold` |
| The system's bin | the library's own is the only one |
| The system's secure store | not asked: the keys stay in the settings file, in the application's own folder (EV6 is to look at Android's own store before a phone keeps a password) |

**The window knows that it is on a phone** (EV5) by what the web view says of itself: `onPhone()`, in `src/phone.ts`. An iPad says it is a Mac: its fingers tell. It then shows neither what calls the commands above, nor a folder in the system's file manager, nor the search for an update. For the next sessions:

- **Something new in the window that calls a command a phone does not have** is not drawn there: `onPhone() ? null : …`. `src/phone.test.tsx` reads the list in `lib.rs`, opens every page and every part of Settings as a phone, and fails when one of those commands is asked. It opens no dialog.
- **A phone and a narrow window are two things.** `useHand()` (`src/narrow.ts`) is a window under 480 points, a computer's too: the menu is a bar at the bottom. `onPhone()` is a phone or a tablet of any width: a book has the whole window. `<html data-finger>` is either: what is pressed is about 44 points high (`src/styles/25-hand.css`).

## What is kept, and where

```
<library>/.armarius/computers/<computer>/computer.json   { "id", "name", "system", "seen" }       (READER.md, RD1)
<library>/.armarius/people.json                          { "version": 1, "people": [ { "id", "name", "colour", "changed", "gone" } ] }
<library>/.armarius/people/<person>/marks.json           { "version": 1, "marks": { "<card's uuid>": { "status", "percent", "date", "finished": [], "rating", "changed" } } }
<data>/settings.json gains                               person: string | null
an e-reader's record gains                               person: string | null
a shelf gains                                            of: string | null
```

## The contract between the Rust and the window

**Merges** (EV1). Nothing new is called. `library-changed` says the books put together; a message's code `mergedByItself` with their number; the gesture's kind `Merged`. The events `shelves-changed`, `fields-changed`, `notes-changed [id]`, `people-changed` when `.armarius/` changed otherwise than by this window.

**People** (EV2 the Rust, EV3 the window)

```
Person { id: string, name: string, colour: string | null }
PublicSettings gains   person: string | null        who is at the window; null is the first
```

- `people() -> Person[]`, `person_add(name) -> Person[]`, `person_change(id, { name?, colour? }) -> Person[]`, `person_remove(id) -> Person[]` (their marks are kept in their folder).
- `set_person(id: string | null) -> PublicSettings`: every question is then answered for them, and `library-changed` is sent whole.
- `reader_set_person(key, person: string | null)`, answering as `reader_set_owner` does.
- Every command that reads or writes a mark (`book_set_read`, `book_rate`, `book_mark_reading`, `book_set_aside`, `book_finished`, the filters and orders by reading, `reading_year`, `goals`) is for the person at the window. None takes a person.

**A phone** (EV4 to EV6): what crosses between a phone and a computer is the home server's, under `/sync`, written by EV6 in NETWORK.md.

### Changed while built

**Merges (EV1).** `library-changed` gains `merged` (how many books were put together) and `left` (how many copies are newly the user's to settle), both absent when none. The message's words are `gesture.mergedByItself` and `gesture.mergedByItselfOne`; its "Undo" is there only when the last gesture is that one. No event says that goals changed. Ctrl+Z puts back the version that was under the file's name; the other stays in `history/` and in the bin. "Undo the last change" and a change of "To organize" taken back do not go past two versions put together (`changedSince`): what came before cannot be told from what the other computer changed.

**A phone (EV4).** Nothing in the contract. Decision 12 named six things; the home server, a folder chosen as the library, the bin, the secure store and what a window has on a desktop were left out with them (EV4).

## Tried, and not tried

**Two versions put together (EV1, 2026-12-29)**

- Tried, by tests: two libraries of one book changed by the program's own writers, and a stand-in for the sync tool that carries each file as Dropbox does; the process ended at each step.
- **Not tried: a real sync tool.** The names each one gives are those its maker documents, read by earlier sessions. How long it takes to bring `history/` after the card, and whether it renames a folder or makes it again, are not known.
- Not tried: a share (SMB), the application's own window, a Mac, a phone.

**The Rust for a phone (EV4, 2026-12-29)**

- Tried, on GitHub's Linux, by Android's own compiler (its NDK), for a 64-bit ARM and Android 7: the Rust compiles without a warning and links into the library an application loads (31.7 MB), with the function Android calls to start it.
- **Not tried: running it.** No application was put together (`gen/android` is not made), none was started, on a phone nor on an emulator. That a page shows, that a file is written, that a call to the network goes through is not known.
- Not tried: iOS; Android on another processor (32-bit, or the 64-bit Intel of the emulators).

**The window in a hand (EV5, 2026-12-29)**

- Tried in Edge, 400 by 800 and 360 by 640, with its emulation of a touch screen and an Android phone's name; the window of a computer at 400 by 600.
- **Not tried: a phone.** Neither Android's own web view nor an iPhone's was opened. What is not known: the system's menu beside a passage selected, the keyboard that comes up, the places a phone draws over (`safe-area-inset`), how fast a page turns.
- **Seen missing**: Android's "Back" leaves the application, as the window keeps no page in the web view's history. An iPhone gives no `contextmenu` for a cover held down: its menu cannot be opened there, nor several books chosen.

### What only hands can do

- Two computers and a real sync tool (line E3 of the check-list): a book's title changed on one and its tags on the other while both are off the network; a note made on each.
- A family: two people, an e-reader each.
- A real phone: the application installed, a library taken from the computer, a book read in a hand.
- iOS: a Mac, Apple's signing, TestFlight.
