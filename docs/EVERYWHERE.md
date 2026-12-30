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
9. **An e-reader is a person's**: its marks are written to them. The first name it has today becomes that person. **Whose it is is written in its record, never worked out**: once a library has had a second person, a reader whose record names nobody is nobody's, not the first's, until the user says (decided on 2026-12-30, after five readings of EV2).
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

**One doubt leaves the whole copy** to the user, and nothing is written. So does a card that differs and seems only older, unless it was put together before: it may be a change taken back on the other computer, whose history has not come. An e-reader's record too, when the two give it two owners, two persons, two colours or two addresses, or when one names a person and the other another first name; "My library" lists that one only when its name holds the tool's words ("conflicted copy"). It is looked at again when something of that book changes.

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
| The system's secure store | not asked: the keys stay in the settings file, in the application's own folder (what EV6 made of it is below, "A password on a phone") |
| A folder to choose | the first page asks for the computer to take books from (`taking.rs`, `components/Taking.tsx`) |

**The window knows that it is on a phone** (EV5) by what the web view says of itself: `onPhone()`, in `src/phone.ts`. An iPad says it is a Mac: its fingers tell. It then shows neither what calls the commands above, nor a folder in the system's file manager, nor the search for an update. For the next sessions:

- **Something new in the window that calls a command a phone does not have** is not drawn there: `onPhone() ? null : …`. `src/phone.test.tsx` reads the list in `lib.rs`, opens every page and every part of Settings as a phone, and fails when one of those commands is asked. It opens no dialog.
- **A phone and a narrow window are two things.** `useHand()` (`src/narrow.ts`) is a window under 480 points, a computer's too: the menu is a bar at the bottom. `onPhone()` is a phone or a tablet of any width: a book has the whole window. `<html data-finger>` is either: what is pressed is about 44 points high (`src/styles/25-hand.css`).

**Books are asked of a computer, not of a folder** (EV6), on the first page and in Settings › My library, when the Rust says that it is a phone: `app_info` (`phone`). On a computer, `ARMARIUS_AS_PHONE=1` says the same, for the runs. On a phone both say so; the two are apart because a run on a computer has the commands `onPhone()` hides.

## How a phone takes its books

Built by EV6 (2026-12-29). `src-tauri/src/taking.rs`; what is asked is in NETWORK.md, "By EV6". It is not under `cfg(mobile)`: a computer runs the same code, and that is how it is tried.

```
<data>/library/              the library made here: folders and cards like any other's
<data>/taking.json           the computer: its address, its name, its library, the shelves chosen, the last time. Never the password
<data>/taken/<print>.json    each book as it was last given: what tells the computer's changes from the phone's
<data>/taking/<print>/       a book on its way, removed once it is in its place
```

- **It writes in the library it made and in no other.** With another one open, it refuses (`takingOther`), so a computer's own library cannot be reached by it.
- **A book comes whole.** Its folder is made apart, then takes its place in one move, its card in it. A phone stopped in the middle leaves no half book.
- **A cut is gone on with**: three tries, begun anew each time something came, then it stops and says so. What came of a file is kept, and the next time asks for the rest of it if the computer's file is still the same; a file put together of two pieces is compared with the print on the card, and asked again whole when it differs.
- **Asked again, it takes what changed.** A card changed on both sides takes each field from the side that changed it, and the phone's where both did. (A value the same on both sides is no longer the phone's: the computer's next change of it is followed.) A file or a cover changed on the phone stays, whatever the computer does with its own: what is on the disk is read, and only the bytes the computer gave last are replaced. So a file put back from the bin, or a cover from the reserve, is the phone's own. A file the computer's user removed goes to the library's bin on the phone, unless it was changed there.
- **A file is known by its bytes before its name** (`taking/pairing.rs`). A title changed renames a book's files, on the phone as on the computer, and a file can take the name another had. One renamed on the phone is still the one the computer gave: it is not brought again, nor taken for a file removed, and a new one of the computer's takes its place under the name it has there. One renamed on the computer is not brought again, and keeps its name on the phone. A file both changed and renamed on the phone is the phone's own: when the computer's changes in turn, it comes beside it. The price: once a book's files are renamed on one side, a change of its card reads them whole, twice.
- **A cover deleted on the phone stays deleted**, until the computer has another one.
- **What cannot be read is not taken for nothing**: a file, a cover, a card or a record the system refuses for a moment leaves the book as it is, said among those that failed, and it is asked again the next time.
- **A file missing on the computer is not one that was removed.** The computer says which files its card names and its disk has not; the phone keeps its copy, and asks for that book again each time until it is whole.
- **Nothing is removed by it.** A book that left the shelves chosen, or the library, stays on the phone and is counted. One removed on the phone comes back while it is among what is taken: choose fewer shelves. The version removed stays in the phone's bin: once the book has come again it is not put back beside it, from the bin's page or by Ctrl+Z (`binPlaceTaken`), as two folders of one card would hide one of the two. To have it back, remove the one that came, then put it back.
- **A book taken before is looked for on the disk** before it is held for absent: the index can miss it, or name a folder that changed its name since. The cards are read once for a whole taking, and only when a book given before is not where the index says.
- **Not taken**: the shelves themselves, the fields of one's own that the library defines (a card's values come), the notes, the reading places.
- **Ended in the middle, it leaves nothing behind.** What is about to come, the card and the print of each file, is written in the record first (`placing`, `next`): the next time knows a file put in its place and not yet on the card, and a card written before its record. When every file is in its place, the record to come is kept whole beside the old one, before the card is written. Nothing of what a cut left is written in the record as given: it is found out again as long as cuts follow each other. One limit: a field that followed the computer just before the cut, and that the user sets back by hand to what it was, follows the computer once more.
- **What a file replaces goes to the library's bin, every time.** A file lost from the computer's disk and replaced there may have its last copy on the phone, and nothing the phone is told says so. A copy goes to the bin, unless the bin has those bytes already; the book keeps the one until the other takes its name. The price: the room of each file replaced, until the bin is emptied, which only the user does.
- **A file put back from the bin waits** for whoever writes in its book, here as on a computer (`bin::put_back`): a name seen free is free for one writer at a time. When the book's new file took that name first, it is said, and the one put back stays in the bin.
- **The last copy is not replaced**, as long as the computer still names it. A file whose bytes are those of one the computer names and has lost stays, and another file of its name comes beside it (`Title (2).epub`).
- **A card damaged for good** holds back its own book only: that one comes again, in a folder of its own, and the damaged folder is left as it is.

**A password on a phone.** The sharing's password stays in `settings.json`, not encrypted, in the application's private folder. Android's own store (its Keystore) is reached through Java, and nobody could run it here: code for it would have been written blind, and a fault there loses the password or refuses to start. What makes it bearable `[thought]`: Android lets no other application read that folder and encrypts it with the phone's lock; the password opens the sharing alone, from the house alone; the window says where it is kept, and "Forget this computer" removes it. For the session that makes the Android project: try the crate `android-native-keyring-store`; set `allowBackup` to false, else the settings file can go with Google's backup; ask for `INTERNET`, and see whether the Android version aimed at wants a leave of its own for the local network.

## What is kept, and where

```
<library>/.armarius/computers/<computer>/computer.json   { "id", "name", "system", "seen" }       (READER.md, RD1)
<library>/.armarius/people.json                          { "version": 1, "people": [ { "id", "name", "colour", "changed", "gone" } ] }
<library>/.armarius/people/<person>/marks.json           { "version": 1, "marks": { "<card's uuid>": { "status", "percent", "date", "finished": [], "rating", "changed" } } }
<library>/.armarius/shelves/to-read-<person>.json        a person's own "To read"
<library>/armarius.json gains                            people: true, once a second person was added, and for good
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
- `people_begin_again(lost: boolean) -> Person[]`: the list lost for good made again from what else names people (EV3). A list that can be read keeps what it says, and is given whoever it does not name; without `lost`, one that is away is an error.
- `people_left_out() -> number`: how many people have something in the library's folder and are not in its list, not even as removed.
- `reader_set_person(key, person: string | null)`, answering as `reader_set_owner` does; null: nobody's.
- `KnownReader` gains `person: string` when it has one, and `nobodys: true` when it is nobody's in a library that has, or had, several people. The window has to say it, even once one person is left: nothing that reader says is written until then.
- Every command that reads or writes a mark (`book_set_read`, `book_rate`, `book_mark_reading`, `book_set_aside`, `book_finished`, the filters and orders by reading, `reading_year`, `goals`) is for the person at the window. None takes a person.

**A phone** (EV4 to EV6): what crosses between a phone and a computer is the home server's, under `/sync`, written by EV6 in NETWORK.md.

### Changed while built

**Merges (EV1).** `library-changed` gains `merged` (how many books were put together) and `left` (how many copies are newly the user's to settle), both absent when none. The message's words are `gesture.mergedByItself` and `gesture.mergedByItselfOne`; its "Undo" is there only when the last gesture is that one. No event says that goals changed. Ctrl+Z puts back the version that was under the file's name; the other stays in `history/` and in the bin. "Undo the last change" and a change of "To organize" taken back do not go past two versions put together (`changedSince`): what came before cannot be told from what the other computer changed.

**A phone (EV4).** Nothing in the contract. Decision 12 named six things; the home server, a folder chosen as the library, the bin, the secure store and what a window has on a desktop were left out with them (EV4).

**By EV6: a phone does not give back its own files yet.** Decision 13 says that it does (its places, its journal, its notes). What a phone changes is written on the phone, in its library's `.armarius/computers/<its own>/` as on any computer, and stays there: the window says so before books are taken. Giving it back needs the server to write in the library for a caller, which it does for nothing but the part read; that is read again by the review of the server (NWR) first, and what is given back has to be put together as EV1 does it. It is a line of the roadmap.

**EV2**, on 2026-12-29. Built before EV1 was merged, and brought together with it since. The commands are as the contract says.

- **The first person is listed first**, always, with the identity `first` (as in `goals.json`) and an empty name until one is given with `person_change("first", …)`. They cannot be removed. `set_person("first")` is `set_person(null)`.
- **Names**: forty characters at most, one person a name, whatever its capitals and accents (`personTaken`). A person removed stays in the file (`gone`), and the same name added again brings them back with their marks. One given another name keeps the former (`formerly`), as KOReader still signs in with it, until someone else takes it: it is then theirs for good, and nobody's once they are removed.
- **`marks.json` has some keys more**, written only when they say something: `source` (the e-reader that said it), `aside` (since when), `changes` (when each part changed). What a later version adds is kept.
- **Another person's marks have no `history/`**: only the journal of gestures holds what they were. Ctrl+Z takes such a mark back where it was written, whoever is at the window by then, as long as that person said nothing else of the book since. Days another person takes off by hand are therefore found again by Ctrl+Z alone. And a book their Kobo says finished over the network cannot be taken back from its page, as the first person's can: it is marked not read by hand.
- **"To read"** is `to-read` for the window whoever is there; the files are `to-read.json` for the first and `to-read-<person>.json` for another, named "To read (Zoé)" so that an earlier version lists two shelves that can be told apart. The key `of` of a shelf is read and nothing writes it yet.
- **What is said of one person's marks is never written as another's.** When the marks shown are no longer those of the person chosen (a person removed on another computer, the settings begun again), every mark is refused with `personChanged` (with `peopleUnreadable` while the list of people, or that person's file, is not there), until `set_person` or a new reading of the folder shows the right ones. The window then says who is reading again.
- **A file that is away is not one that never was.** Each person has a `marks.json` from the day they are added, empty as it is, and `people.json` says who has one (`marks`). One that is not there is then awaited: nothing is written for that person, no two books are made one, and what an e-reader asks fails, also when Armarius was opened again since. A file lost for good is let go by removing the person, who begins anew when added again. **The library itself says that it has several people** (`people` in `armarius.json`, without which no library is opened; every version since 0.1.0 keeps there what it does not know), **and so does anything that names one**: the list, a folder in `.armarius/people/`, a shelf `to-read-<person>.json`, an e-reader's record. (The list and `armarius.json` may both be those of a computer that had not heard of the second person.) When `people.json` is away then, whatever asks who there is fails: nobody is added, named or removed, no two books are made one, and whose an e-reader or a name is is not known. So is it for who is at the window when the list there does not name them though something else here does. The first person at the window goes on: their marks are the cards'. Lost for good, `people.json` is put back from a copy; without one, Settings › People begins the list again (`people_begin_again`), once the user says that it is lost: whoever something else names is there again, those removed too, under the name their e-readers have, or none; the damaged file is kept beside. Until then nothing is taken for the first's, and the e-readers are nobody's until the user says.
- **A `marks.json` that cannot be read for a moment** (a sync tool holds it): a book keeps the marks its row had, and the row is looked at again before the next mark. A question asked for an e-reader is never answered from such a row: it reads the person's file, or fails, since the reader takes books away by the answer.
- **The index shows one person at a time.** Changing who is there writes only the books whose marks differ. While another than the first is shown, the index bears another version, so that an earlier Armarius on this computer reads the cards again rather than show one person's marks for another's.
- **Two books made one** put together what each other person said of both: the days of both, the further reading, the stars of the book kept, else the other's. When one of these files cannot be read, or is of a later version, nothing is made one.
- **An e-reader** is of whom its record names (`person`; `first` for the first), and that is written by the user's own gesture alone: `reader_set_person`; the first name typed for it (`reader_set_owner`), when someone has it; a person added whose first name a reader that is nobody's has already. **One whose record names nobody is nobody's**: what it says is written nowhere, it is told of nobody's reading, and a Kobo keeps the books it has. That is every reader without the new person's name when a second person is added, the first person's own included, one never seen before, and one an earlier version saw since (0.9.3 lets go of `person`, and leaves the first name). The window asks whose they are. A reader of someone removed is nobody's too.
- **Not known now is not nobody's.** When the list of people, a reader's record or a person's marks are away, a Kobo that syncs by the network is refused, and asks again. One that is nobody's gets its books, from a shelf that is neither "To read" nor a search; that it finished a book is refused until the user says whose it is, which ends its sync there, rather than taken and lost. By the cable, all of it is read again the next time.
- **A first name an e-reader has already, given to a person added, makes that reader theirs at once** (decision 9), unless it is someone's. A Kobo that syncs by the network with "To read", or with a smart shelf by what is read or by the stars, then holds the books of that person's shelf: the others leave it at its next sync. The window says it before the person is added.
- **The home server**: a KOReader's user name that is a person's says that what it read is theirs. Alone, any name is the first's, as before; among several people, **a name nobody has writes on no card** (the devices still agree), the first's own included until they have it in the window. The catalogue's shelves are those of the person whose name is given with the password; for another name, everyone's. The same for a phone that takes its books (EV6), which gives no one's name yet: among several people it is shown everyone's shelves, and neither "To read" nor a person's own. The card it is given has the first's marks, as the card always has.
- **Not watched**: a mark another computer writes for a person shows at the next opening, or at "Read the folder again". The event `people-changed` is EV1's, and nothing sends it.

## Tried, and not tried

**Two versions put together (EV1, 2026-12-29)**

- Tried, by tests: two libraries of one book changed by the program's own writers, and a stand-in for the sync tool that carries each file as Dropbox does; the process ended at each step.
- **Not tried: a real sync tool.** The names each one gives are those its maker documents, read by earlier sessions. How long it takes to bring `history/` after the card, and whether it renames a folder or makes it again, are not known.
- Not tried: a share (SMB), the application's own window, a Mac, a phone.

**People, in the Rust (EV2, 2026-12-29)**

- Tried, by tests on made-up libraries: each mark, its Ctrl+Z, the filters, the shelves, the notes, the journal, the goals, an edit by hand, two books made one, for two and three people; a Kobo made from a folder, by the cable and by the network; KOReader's calls; files that do not read, and those a later version wrote.
- **Read seven times by someone else**, and done again after the fifth so that whose a reader is is written, not worked out (the journal, "Written, not worked out"). The last reading is a `PASS`, with four remarks, put right with EV3.

**EV3**, the window, on 2026-12-30.

- **With one person, nothing shows** but the part "People" of Settings, where another is added.
- **The second person added, the first is named with them**, and whose each e-reader is is asked in the same form: the first's, unless its first name is already that of who joins. Those of the first are written before the other is there, so that none is nobody's in between. Later, only the readers that are nobody's are asked about.
- **A reader that has yet another first name is left as it is** by that form: nobody's, until someone of that name is added, who then has it at once.
- **A Kobo that syncs a shelf by the network is given to someone else once the user has read what may leave it**: before it is written, wherever it is done.
- **A list begun again awaits the marks of everyone it names**, there or not: each has had a file from the day they were added. Whoever's marks are lost for good is let go by removing them, once they have a name: without one nothing could bring them back, and "Remove" is not offered.
- **Someone the list does not name, whose folder came later**, is said in Settings › People, with a button that puts them in it. Nothing does it by itself: the folder may only have come before the list.
- **A reader that is nobody's is said to be**, in Settings › E-readers and on the reader's own page while it is plugged in, with what it costs: nothing read on it is marked. Also when one person is left.
- **Who is reading** is at the foot of the menu once there are several; pressed, it offers the others. It is not changed while a book's details are being edited: the form holds the stars of who was there.
- **Another person added on another computer** is seen when the window is come back to (`people-changed` is sent by nothing yet).
- **Known, and not put right** (the sixth reading, in the journal): when a person's `marks.json` is replaced by another version, a Kobo that follows a smart shelf by what is read loses the books that version does not put there. They stay in the library, and come back to the Kobo when the marks do. It needs two versions of that file to be put together.
- **Two versions of `people.json` or of a `marks.json` are not put together.** Both are written as a shelf is (`version`, `changed`, `gone`, what is not known kept), so that EV1's merges can take them; they do not yet. Until then a sync tool that leaves two versions leaves the one it chose, and the other beside it under a name Armarius does not read. A person who is not in the one it chose is then not among the people, and their e-readers are nobody's; nothing of theirs is written as another's, and it is all there again with their list.
- Not tried: a real e-reader, two real computers, a real family.

**The Rust for a phone (EV4, 2026-12-29)**

- Tried, on GitHub's Linux, by Android's own compiler (its NDK), for a 64-bit ARM and Android 7: the Rust compiles without a warning and links into the library an application loads (31.7 MB), with the function Android calls to start it.
- **Not tried: running it.** No application was put together (`gen/android` is not made), none was started, on a phone nor on an emulator. That a page shows, that a file is written, that a call to the network goes through is not known.
- Not tried: iOS; Android on another processor (32-bit, or the 64-bit Intel of the emulators).

**The window in a hand (EV5, 2026-12-29)**

- Tried in Edge, 400 by 800 and 360 by 640, with its emulation of a touch screen and an Android phone's name; the window of a computer at 400 by 600.
- **Not tried: a phone.** Neither Android's own web view nor an iPhone's was opened. What is not known: the system's menu beside a passage selected, the keyboard that comes up, the places a phone draws over (`safe-area-inset`), how fast a page turns.
- **Seen missing**: Android's "Back" leaves the application, as the window keeps no page in the web view's history. An iPhone gives no `contextmenu` for a cover held down: its menu cannot be opened there, nor several books chosen.

**A phone takes its books (EV6, 2026-12-30)**

- Tried: `taking.rs` against the real server, in the tests, gestures at random and cuts among them (`taking/tests/walks.rs`); and two Armarius in release, without the whole-program optimisation of the one published, each in its window on this computer, one of them as a phone at 400 by 600 (`scripts/taking-run.mjs`, on `127.0.0.1` and 60 made-up books): a shelf taken over a line cut every 60,000 bytes, a title changed on each side, the whole library with the program ended in the middle, the computer away. Every file compared byte for byte.
- **A book twice: put right, but for two narrow ways** nobody met without making them by hand. A title changed while the phone's library is being read takes the book out of the index for a moment; its older version put back from the bin in that moment goes beside it. And a book put back while the index cannot be written, with a taking under way that brings the same book, is brought beside it. The library then shows one of the two and "My library" lists the other; no bytes are lost. Beside every gesture at once (titles, removals, put back, every folder renamed, the library read again), 0 books twice in 235 takings, then in 108 by someone else.
- **Seen wrong, not put right, and rare**: a file does not come after two cuts at precise steps and the same bytes given back; nor when the computer lost a file from its disk and names were exchanged around it (3 walks of 40 made for that, no cut needed); a card can name a file the computer names and has lost. No bytes are lost.
- A taking begun beside an edit can stop at once with "database is locked" (20 of those 122): asked again, it works.
- On Android: it compiles (`phone.yml`). **Not tried: running it there**, so neither its folder, nor its network, nor what Android does to a taking when the screen goes dark `[thought: it stops it, and the next one goes on]`.
- Not tried: the house's Wi-Fi; two real computers; a large library, or books of hundreds of megabytes.

### What only hands can do

- Two computers and a real sync tool (line E3 of the check-list): a book's title changed on one and its tags on the other while both are off the network; a note made on each.
- A family: two people, an e-reader each.
- A real phone: the application installed, a library taken from the computer, a book read in a hand.
- iOS: a Mac, Apple's signing, TestFlight.
