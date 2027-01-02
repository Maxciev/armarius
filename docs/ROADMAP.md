# Roadmap

What comes next for Armarius, in the order it will be done. What works today is in the [README](../README.md); what was done, tried and decided so far, day by day, is in the [journal](JOURNAL.md); what each session of work has to do is in the [audit](AUDIT.md).

Brought up to date on 2026-12-31. **Version 0.9.3 is the one published**, since 2026-12-22, on Windows, the Mac and Linux; 0.9.1 and 0.9.2 were never published on their own, 0.9.3 holds them. What entered `main` since then is in no version yet: the draft of 1.0's notes, checked line by line, is in the audit, "The notes of version 1.0". On 2026-12-20, after version 0.9.0: the roadmap, the audit and the pictures of the release were looked at again (the audit, "Review of 2026-12-20"), and the way to 1.0 is cut into sessions, 59 to 76 with T, W and L (the audit, "The sessions of version 1.0"). What versions 0.8.1 and 0.9 did is in the journal.

On 2026-12-28 the features were set beside what other libraries do (the journal, "The features set beside other libraries"): seven things this page did not have are added after 1.0 and under "Later", each marked (2026-12-28). None is in a session yet.

The same evening the maintainer began six fields at once, those where the others are ahead: the reader, the text of the whole library, the home network, fields of one's own, a reading life, and several computers, people and phones. What they share and their order is in [AFTER-1.0.md](AFTER-1.0.md); the sessions are in the [audit](AUDIT.md), "The sessions of the six fields". The lines of this page that they build are marked **(begun 2026-12-28)** and leave it as each is done.

## The aim

The best e-book library there is: **fast, simple, beautiful, and yours**.

- **Fast**: a library of 100,000 books opens, scrolls and answers a search the way one of 1,000 does.
- **Simple**: an everyday thing takes one gesture, and nothing has to be learnt before the first book is on its shelf.
- **Beautiful**: a place one likes to open. The bookcase is Armarius's own: calibre has shelves too since its version 9.0, but no other library is as handsome a piece of furniture.
- **Yours**: your folder, your sources, your themes, your layout. No account, no server of ours.

What does not change: nothing is written without the user's consent, the library is a plain folder, everything works without AI, and Armarius is free software.

## How the work is ordered

1. **Depth before breadth.** Armarius already does many things (its own converter, readers over MTP, covers enlarged, wallpapers hung at their repeat) while everyday gestures are missing (a filter by tag, shelves, several books edited at once). No new field of work starts before "Now" is done, and everyday use comes before anything else.
2. **Speed is measured, not felt.** A made-up library of 100,000 books, and budgets checked on it at every change (see "Fast at any size").
3. **Tried on the real thing.** A part checked only on a device made from a folder, or on one library, says so until someone has tried it for real. Testers are wanted with what the maintainer's library lacks: non-fiction, comics and manga, PDFs, 20,000 books and more, a Mac, a Kindle.
4. **This page stays short.** One line per thing to do. What was done, and why, goes to the journal.

## Now: foundations

Nothing here shows on screen; all of it is what the rest stands on.

### No book is ever lost

Written through, one writer per book, one identity per book, a bin where the disk has none: done, and Armarius killed while it writes 1,250 times lost nothing (the journal, 2026-12-02 to 12-07). Left, and only hands can do it:

- A disk without a recycle bin; a USB stick with "move"; a real sync tool on two computers. (The power cut for real: done by the maintainer on 2026-12-28, no error and the original file still in its place. What 0.4.0 left: closed, no installation of it remains.)

### Checked at every change

- The workflow (`.github/workflows/ci.yml`) runs on every pull request merged with `main`: layout, lint, types, the tests of the interface and of the Rust, clippy, the window's first file (600 kB at most) and the budgets at 10,000 books. On a Mac and on Ubuntu, the Rust and the budgets, at each push to `main` only.
- Before each release, by hand, on Windows: `scripts/window-run.mjs time` (the budgets in the window) and `pages` (every page and every gesture, each with its picture, a book organized and one sent to an e-reader among them; it passed whole on a bookcase too, in session 60). `words` when words or styles changed: every page, dialog and message in the 17 languages, in a browser over a dev server (the journal, "Every language looked at").
- Left for after 1.0: one helper for what some sixty commands repeat in `lib.rs`; the longest functions cut (`arbitrate`, the AZW3 writer). They change nothing a user sees and could break what works.

### Fast at any size

The budgets, at 100,000 made-up books on the maintainer's computer. The figures are 0.8.0's (2026-12-14; the journal, "Version 0.8.0", has the whole series beside 0.7.0's). **On 2027-01-01 `main` at `8db0f2fe` held every one that `window-run time` and `memory` measure**, at 1,000 and at 100,000 books, beside 0.9.3 (the journal, "`main` against 0.9.3: the times and the memory"): the head 717 ms, the covers 927, a letter 43, a word 19, its echo 16, a book marked read 32; the page's process 55 MB, the program 78, the group 584 at rest.

| What | Budget | 0.8.0 | |
|---|--:|--:|---|
| The start, to the page's head / to the first covers | 1 s / 1.5 s | 0.50 / 0.64 s | holds |
| A search answered by the index, whatever is typed | 50 ms | 43 ms at most | holds |
| One letter typed, to its list drawn | 200 ms | 285 ms | holds since session 43: 71 to 75 ms (the first letter is no longer waited for) |
| A word's last key, to its list drawn | 250 ms | 167 ms | holds; 28 to 30 ms since session 43, whose run no longer counts its own 150 ms after the last key |
| Each letter shown in the box | 33 ms | 12 ms | holds |
| A book marked read, to its mark drawn | 100 ms | 104 ms | holds since 0.9.1; 64 to 77 ms in 0.9.2, 35 to 66 in 0.9.3 |
| A book changed, its gesture noted | 20 ms | 5.6 ms | holds |
| A page of series, authors or tags | 50 ms | 32 ms at most | holds |
| The wall grouped / the first time after a change | 50 ms | 17 / 49 to 71 ms | holds, but the first time |
| The wall and the table scrolled, frames over 50 ms late | none | none | holds |
| The page's process, once open | 150 MB | 48 MB | holds |
| The program, the Rust side, once open | 100 MB (new) | 394 MB; 51 MB since session 44, 60 MB after a first reading | holds since session 44 |
| The program and WebView2, the whole wall scrolled (the Task Manager's group; `window-run memory`) | 700 MB at rest, thirty seconds after a gesture (new; "at rest" the maintainer's choice of 2026-12-22) | 953 MB at 1,000 books, 1,178 at 10,000 (1,560 seen on the real library of 1,846) | holds since session 46b on a 1× screen: 445 and 632 MB; 605 at 1,000 books on a 2× screen (the real library there: 798, the maintainer's Task Manager; 834.6 on the first 0.9.0 built here, 2026-12-20, over the budget); on a 2× screen the sharp covers of session 54 add some 60 MB at the wall's end and 100 back at its top, at 1,000 books each looked at, nearly nothing scrolled through fast; **since session 59 on the 2× screen too**: 418 MB at 1,000 books, 468 at 10,000, each screen looked at (measured without the copies DevTools kept of every cover, which had swollen the figures since session 46b; the real library: the maintainer's word). **In a window as large as the laptop's screen (session 68), at rest yes, 387 to 471 MB; for a moment no**: up to 732 in light oak and 759 to 796 in The Grid (0.9.1 and 0.9.2 alike; 0.9.3: up to 728 and 767), given back within 30 s |
| The folder read for the first time: the wall shown | 4 min | 2.4 min | holds |
| … every cover made too | 4 min | 7.0 min | does not; see below |
| The reading after an update | no longer than the first | 1.1 times | does not, by 47 s (accepted, 2026-12-28); `main`, 2027-01-01: the wall after 143 and 153 s, for 74 and 125 s the first time |

- **The window's group on a dense screen** holds its budget, which is at rest (thirty seconds after a gesture: the maintainer's answer of 2026-12-22 to the audit's question 3; the peak is said in the notes of 1.0), on the made-up libraries; not at its highest: up to 796 MB for a moment as the wall scrolls, the GPU process's, in 0.9.0, 0.9.1, 0.9.2 and 0.9.3 alike (session 72: 383 MB at rest in light, 425 in light oak, 466 in The Grid; session 75h, on 0.9.3: 342, 392 and 430, its highest 591, 728 and 767). The maintainer read 1,123 and 934 MB on their library with a build that kept every theme's textures, since mended: they say what it is now.
- A book marked read holds: 64 to 73 ms in light in 0.9.2, 68 to 77 in light oak; 35 to 39 and 52 to 66 in 0.9.3. In light oak 0.9.3 is a little slower to answer a letter (46 → 60 ms at 100,000 books, its echo in the box 15 → 23), within its budgets; light is not (session 75h). The wall grouped is over its own the first time after a change; it was not timed for 0.9.1 nor 0.9.2, `window-run time` not doing it.
- **At 10,000 books, on the three systems**, the seventeen ceilings of the workflow hold for 0.9.2 and 0.9.3; the figures side by side are in the journal, "Version 0.9.2, built here" and "Version 0.9.3, built here".
- **The first reading's budget, to decide.** The wall is shown, and can be used, in 2.4 minutes; the covers come after. Proposed: the budget is the wall shown, and no session is spent on the rest before 1.0. **Said by the maintainer on 2026-12-28**: the budget is the wall shown, which holds; the covers' 7.0 minutes are said in the notes, as are the 47 s over after an update, accepted.
- The first frame has the theme's colours and not its textures, nor the size of the interface: they come with the script.

### With the announcement (carried over)

- The trademark filed (INPI, word mark ARMARIUS, classes 9 and 42).

## Version 1.0: everyday use

Version 1.0 makes four promises: no book is lost and every failure is said; 100,000 books feel like 1,000; an everyday thing takes one gesture; it runs on Windows, macOS and Linux, tried for real on each. The steps that lead to it, each one a version:

| Version | The step | |
|---|---|---|
| 0.6 | Nothing is lost, everything is said | published 2026-12-07 |
| 0.7 | Fast at 100,000 | published 2026-12-11 |
| 0.8 | Everyday gestures | published 2026-12-15 |
| 0.9 | Beautiful, and for everyone (with 0.8.1, never published on its own) | published 2026-12-20 |
| 0.9.1 | Finished: what 0.9.0 leaves where people look, themes ready made, the woods drawn again | done 2026-12-21, never published on its own: 0.9.2 holds it |
| 0.9.2 | Three systems: Linux built, the window seen on WebKit, the Mac measured | built and measured 2026-12-21, never published on its own: 0.9.3 holds it |
| **0.9.3** | **What the review before the freeze found** (75a to 75g) | published 2026-12-22, on the three systems, Linux as a trial |
| 1.0 | Tried by others, said plainly, published | sessions 73 to 76, and the testers' weeks |

What serves none of the four promises waits for 1.x. Three things are drawn anew before 1.0, all in 0.9.1: an e-reader's books (65), themes ready made (T) and the bookcase's woods under one light (W); from 0.9.2 on, nothing: only faults and the three systems.

This is way C of three the audit weighed ("Three ways, weighed"), chosen by the maintainer on 2026-12-20. Some twenty sessions; the long part is not theirs but the testers' weeks, which begin the day the call is sent.

### Version 0.9.3: published on 2026-12-22

Built, measured and tried on 2026-12-22 (sessions 75h and 75i), with all that 0.9.1 and 0.9.2 held and the faults the review of 2026-12-21 found (75a to 75g), and published by the maintainer the same day at 15:03 UTC, on Windows, the Mac and, as a trial, Linux. "From here nothing new is drawn" was written then and did not hold: books sent by mail, the connector, "You might like", then six fields of work entered `main` after it, each on the maintainer's word. Whether the six fields are in 1.0 is line A9 of the [check-list](CHECKLIST-1.0.md).

### Version 1.0: tried by others, said plainly

1. **A review before the freeze** (73): what the window is allowed, the code written since 0.8, every picture of the run.
2. **What the testers found** (75), one session a list.
3. **Published** (76) when: the run passes whole; every budget holds, on the Mac and on Linux too; on each system someone other than the maintainer has installed it, used it a week and updated it; five testers at least have written back and their faults that lose, hide or misname a book are closed; seven days have passed on the last 0.9 without one more. **On 2026-12-28 the maintainer lifted two of these**: 1.0 goes out with the two testers who have written back, and Linux as a trial, nobody having used it for a week on a computer of their own; both are said in the notes. Google's review of the sign-in, which it waited for, passed on 2026-12-31. What is left, line by line: [CHECKLIST-1.0.md](CHECKLIST-1.0.md), in French.

### What only the maintainer can do

None needs a session; most can begin today (the audit, "What only the maintainer can do").

- **Done**: 0.9.3 published (2026-12-22), on the merge commit of pull request 155, with GitHub's two settings for the tag and the signing; two testers have written back; someone other than the maintainer has used it a week and updated it on Windows and on a Mac, where the disk image was opened too. **Left**: a computer with Linux, either file.
- Decided on 2026-12-27 and 28: the first reading's budget is the wall shown; the bookcase's titles stay under the cover, a label on the wood to be tried after 1.0. (Decided on 2026-12-21: the themes are The Grid, Night City (named Neon City since 2026-12-22), the light terminal and Grimoire, the reading room taken out; the bookcase's light stays at the upper left.)
- Narrator on five pages and Windows' contrast theme, once more: done by 2026-12-28, before the design audit changed the names said, the order of the keyboard and the outlines.
- Done or said not done before 1.0: a USB stick with "move", two computers and a sync tool, a real Kindle by its cable. (The power cut is done, and a book sent by mail was received on a real Kindle.)
- The trademark filed (INPI, word mark ARMARIUS, classes 9 and 42); the website brought up to date with it.

### Noted by the maintainer on 2026-12-19

Three points for after 0.9. Where each goes, in the way chosen on 2026-12-20:

1. **What is on the reader, seen**: in 0.9.1, session 65. It is an everyday gesture and it is drawn on the Library's table.
2. **More themes ready made**: done on 2026-12-21 (session T): Printout, Neon quarter, Lines of light, Grimoire, Under the lamp. Two were drawn again the same day, each as a dress for the whole window: Lines of light, now The Grid, and Neon quarter, named Night City by the maintainer; Printout is now the light terminal, and Under the lamp is taken out (session 68).
3. **A connector for an assistant (MCP)**, to organize books and to make a theme to measure: begun on 2026-12-22, on the maintainer's word (see "A connector for an assistant" below). It is a new field of work; it is not a door into every command: no tool of it writes the library.

### macOS and Linux

- macOS: built, signed with Alder'Hand's Developer ID and notarized at each release since 0.5.0, one application for Apple silicon and Intel; the Rust is tested on a Mac at every push to `main`. A tester has used 0.9.3 on a Mac for a week, opened its disk image and updated it. The budgets are measured there too, and the release workflow starts the application on another Mac: the cover engine, "Open with", the menu and its keys (71). Left: most of the ten things only a Mac in someone's hands can show (the [journal](JOURNAL.md), "The Mac, measured and whole"; the check-list, I3 to I8).
- Linux: built by the release workflow, an AppImage and a `.deb`, each started there on Ubuntu; the Rust tests and the budgets run on Ubuntu at every push to `main`. The cover engine, "Open with", the update and the bin are tried there too (70). The maintainer started the AppImage on Omarchy in a virtual machine (2026-12-28); nobody has started it on a computer of their own: what only a person can try is in the audit, under "70". It is out as a trial since 0.9.3. ARM computers: not built.
- The interface on WebKit, which is not the engine it was drawn on: pictured on Linux in the workflow and put right (69, done); what the review of 2026-12-21 still saw there (the table's heads, a chosen part of Settings, the shortcuts, a column on Safari) put right in 75f. Nobody has looked at it on a computer of their own.
- To try on each, by someone who uses it: a library opened in place, organizing, reading, converting, a reader plugged in and ejected, an update from one version to the next.

### To try in the application's window

Tried by the maintainer by 2026-12-28: Alt+Left, the mouse's side buttons and the menu key; the folder watched (the recycle bin, a folder moved out and back, a network share, a disk unplugged); a book converted, read on a real reader. What entered `main` since 0.9.3 and waits for a hand is in the [check-list](CHECKLIST-1.0.md), blocks F, M, N and O. Not tried: the folder watched on a Mac.

### The design audit of 2026-12-30

[DESIGN-AUDIT.md](DESIGN-AUDIT.md): eight lots, the maintainer's answers in it. All eight are done, and their leftovers; what waits is in [CHECKLIST-1.0.md](CHECKLIST-1.0.md), section N.

### Before it is called 1.0

- **Other people.** One person uses Armarius every day and one has a Mac. Some ten testers whose libraries are unlike the maintainer's (see "How the work is ordered", 3), five at least who have written back: each fault real use found so far, no reading and no test had found.
- **The update seen working** by the updater itself: on Windows it was, from 0.8.0 to 0.9.0 (2026-12-20), and on a tester's Mac (said on 2026-12-27); on Linux in the workflow only, for both files (2026-12-21).
- **The 17 languages** read by someone who speaks them: English and French are; Settings says of the fifteen others that no speaker has read them yet, until one has.
- **Said where a user reads it**: which systems, which e-readers and which languages were tried, and which were not (74).
- What "What only the maintainer can do" lists above, done or said as not done.

## Books sent by mail (done 2026-12-22, tried with real accounts)

On the maintainer's word, from a tester's note (a Kindle his Mac does not see by USB), and before 1.0 is published: what it is and what was decided is in [MAIL.md](MAIL.md); the sessions are in the [audit](AUDIT.md), "The sessions of the mail account".

- Done: **M1**, the mail account and the sending, in the Rust; **M2**, the same in the window; **M3**, the two joined, tried in the application's own window on a mail server of the computer's, and said in the README.
- Tried by the maintainer by 2026-12-28: a real account with a password made for one application, a book received on a real Kindle, an address not approved at Amazon, a provider that refuses. Left: a PocketBook, and books near the sizes Gmail takes (the check-list, G5, G8 and G11).
- After 1.0: Proton's Bridge, refused until then (MAIL.md, "Left for the maintainer"). GMX's and WEB.DE's own switch is said under the form since 2026-12-28. Signing in without a password (Gmail, Outlook.com) has its own section, next.

## Signing in to the mailbox without a password (started 2026-12-23)

On the maintainer's word: Gmail is among the mailboxes most used, and the password made for one application is the hard step of setting the mail account up; Outlook.com and Hotmail take no password at all. What was read at Google and at Microsoft, the decisions and the contract are in [MAIL.md](MAIL.md), "Signing in without a password"; the sessions are in the [audit](AUDIT.md), "The sessions of the mail sign-in".

- **What it is**: "Sign in with Google" and "Sign in with Microsoft" beside the password. The browser opens on the provider's page, the user says yes there, and Armarius is given leave to send, never to read. Google's way is Gmail's own API; Microsoft's is the SMTP that exists, signed in with a token. The sign-in itself is the one written for Hardcover.
- **The sessions**: **M4**, in the Rust, **M5**, in the window, then **M6**, the two joined, tried in the application's window against stand-ins of the two providers, and said in the README: all done (2026-12-23). Nothing shows in a build that has no identifier, so no release changes until one is put in.
- **The maintainer's, beside the sessions**: Armarius registered at Microsoft (no review: the first to work) and at Google; each identifier put in the source; for Google, the website's privacy page, then the review (a reason, a video, "up to 10 days"). MAIL.md has the page's lines, the reason and the video step by step, ready to be used. **All done**: Google's review passed on 2026-12-31, and its warning screen no longer shows.
- **To be said by the maintainer** (MAIL.md has the seven): whose accounts hold the registrations; work and school accounts at Microsoft, left out for now. Those on Google's review are closed: it passed.
- **Tried by the maintainer**: a real sign-in at Google and at Microsoft, a book received that way from each. Left: the leave taken back at the provider, and signing out with no network (the check-list, G9 and G10).
- **Left out**: several accounts; a leave to read the mailbox, which nothing here needs.

## A connector for an assistant (started 2026-12-22)

On the maintainer's word: an assistant the user already has (Claude first, then the others that run on the computer, then a model on the computer) works with Armarius through MCP. Off until turned on; it proposes, the user validates in the window; no tool writes the library. What it is, what was read of each assistant, the decisions and the tools are in [CONNECTOR.md](CONNECTOR.md); the sessions are in the [audit](AUDIT.md), "The sessions of the connector".

- **The door** (C1 to C3, then CR, its review): `Armarius --mcp`, the switch in Settings, the library read. After it, Claude Desktop reads the library. C1 to C3 are done (2026-12-23), tried with a client of our own, then with Claude Code (measured on 2026-12-23) and Claude Desktop (the maintainer, by 2026-12-28); the others are left (CONNECTOR.md, "What only hands can do").
- **"To organize"** (C4 to C7, C15, C16): the engine takes an assistant's guess before the sources and its words after them, marked as its own; the user's rules (a series' other names, tags kept) as settings, with or without an assistant; a large saga put in order as a whole, from what several sources list and what the assistant read, shown as one list and kept in one gesture; then measured on books whose right card is known, the engine alone beside the engine with an assistant. C4 to C7, C15 and C16 are done (2026-12-23): an assistant proposes, the review screen shows it, and a bench measures it, with a script in the assistant's place and once with Claude Code. The maintainer's word: it may not go faster, it should come out better. **What the connector is held to**, on the same books: more of them right whole than by the engine alone, no field worse, under 6,000 characters read a book. A change to the tools' words gives the two series; a real assistant is measured on twenty books first, on the maintainer's word.
- **A theme to measure** (C8, C9): the assistant tries a theme, sees the window wear it, tries again; then what a theme's file can say, grown, by the maintainer's eye. C8 and C9 are done (2026-12-24).
- **What the review asked for** (CR1 to CR3, done 2026-12-23): a card's file is the book's own, what is read is said to be read, and the relay is tried on the three systems. The guide says what the README does of what an assistant can be made to do: its page is written (`docs/guide-assistant.json`, C10), to be published in `armarius-site`.
- **The other assistants** (C10 to C12): each one that runs on the computer is said, and Claude Desktop has one file to open (C10, done on 2026-12-23; the real assistants are left to hands); a model on the computer (C12). HTTP on the computer is not built (C11). A plugin for Claude's directory is ready (`plugins/armarius`, 2027-01-01): the directory lists a server on the computer only inside a plugin, and only for a Verified organization, which is the maintainer's to ask for (check-list, H10).
- **The layout** (C13, C14): what the window keeps of the user's setup under one description, saved and brought back as a file; then tried by an assistant.
- Said by the maintainer on 2026-12-22 (CONNECTOR.md, "Said by the maintainer"): into `main` now; the books an assistant settled accepted by a gesture of their own; a book's first lines given to it; a theme to measure as proposed; the websites' assistants not built. Still theirs: C9's pictures, any run that spends with a real assistant, and each real assistant, which only hands can try.
- **"You might like"** (D1 to D3, done 2026-12-26, its two tools reviewed the same day): under "Missing books", books the library does not have, proposed by the assistant from what the library holds, checked by Armarius against its sources, with the shops' links (those that pay Armarius first) and "Not for me". The sessions are in the audit, "The sessions of "You might like"".
- Not built: an assistant that lives on a website (it asks for a public address); a model called by Armarius itself; TasteDive as a second source of "You might like" (tried on 2026-12-31, the journal: about half of the titles that are not English are not known or are taken for other books, and a proposal has no author).
- **To do, later** (the maintainer's note of 2026-12-25): the assistant inside Armarius, called with the user's own key (and a model on the computer), so that "To organize", a theme and "You might like" start from a button of the window. Weighed that day and not built now: a model paid by Armarius for every user is not the maintainer's to pay, and a key asks the user for an account at the model's maker. The tools of the connector are what such an assistant would be given.

## After 1.0: everyday use, carried on

Set after version 1.0 on 2026-12-06: none of this is needed for its four promises. The third point the maintainer noted on 2026-12-19, a connector for an assistant, was begun on 2026-12-22 (see above).

### The to-do list after 1.0 (the maintainer's note of 2026-12-30)

What is left once the six fields are in `main`, in eight lines, as the maintainer noted it, and a ninth noted on 2027-01-02. Each line is said in full further down, in the section named; nothing here is in a session yet. A line is ticked when its last thing is done, and the lines of this page that are not in this list stay where they are.

- [ ] **Adding**: a watched "inbox" folder, a new format proposed for a book the library has, a book under DRM noted "owned at…", reading positions and annotations from calibre. ("Adding")
- [ ] **The table**: columns to reorder, the publisher as a column. ("Acting on several books, the rest")
- [ ] **Missing books**: a notification when a new volume appears, more sources, affiliate programmes, a list of DRM-free publishers per country. ("Missing books, buying, organizing")
- [ ] **Converting**: MOBI 6, a converted copy made again when its source changes. ("Converting and sources, the rest"; "Missing books, buying, organizing")
- [ ] **Sources**: the national catalogues after the BnF, OPAC SBN, the DNB, the BNE and the Biblioteka Narodowa: the others, in the order of "Sources by language".
- [ ] **E-readers to try**: a Kindle, a Boox, a Nook, a Supernote, a tolino, a PocketBook or Vivlio, a Bookeen, a Sony reader. ("E-readers still to try")
- [ ] **Out to notes**: Obsidian, Logseq, then Readwise, Joplin, Notion. ("From readers, and out to notes")
- [ ] **Reading aloud**: a voice worth listening to, that costs nothing to use. ("In the reader")
- [ ] **Later**: audiobooks and Audiobookshelf, public libraries (Libby, PNB), a gallery of themes, translations on Weblate ("Later: opening up"); the assistant inside Armarius with the user's own key ("A connector for an assistant", "To do, later").

### Missing books, buying, organizing (carried over)

Carried over since 0.5 and set here on 2026-12-20, proposed: none is in a session before 1.0.

- A notification when a new volume appears; more sources for the watch.
- A book that holds several volumes and that no source knows under the title owned: said by the user, in "Organize this series".
- Affiliate programmes, labelled, that can be turned off, with the disclosure shown first; a longer, sourced list of DRM-free publishers, per country.
- "To organize": a "simulate" step before writing, the user's own rules (series names, tags) as settings (with the connector: sessions C4 and C6), a whole cycle renumbered at once (with the connector: sessions C15 and C16).
- Wikidata asked online when organizing, for a book not in English that no source put in a series (the maintainer's yes of 2026-12-31, K14 of the check-list). With it: the rule that tells a publisher's collection from a series (5 of the 18 series of the trial were collections), and a trial on real books in Portuguese. No first title of a translation is taken from it, and no file of it is published on armarius.app (the journal, "Wikidata and Wikipedia as a file on armarius.app").
- A converted copy made again when its source or the card changes.
- Covers: an estimate of the time left, how many are worked on at once, one process for a whole batch, a smaller engine.

### Adding

- A watched "inbox" folder (Downloads, or one chosen): new book files are identified and proposed, never moved unasked.
- A new format of a book the library has is proposed to be attached to it.
- A book locked by DRM (Apple Books, Kindle, Adobe) is recorded as "owned at…" with a link.
- From calibre: reading positions and annotations.

### Acting on several books, the rest

- In Omarchy's theme, the search box's words whole in every language at the column's width: in French they are cut by a letter (2026-12-28; the journal, "The menu's column keeps its width").
- In a window made as small as it can be, 400 by 300 (2026-12-28; the journal, "The window made as small as one column of covers"): the wall is one cover a screen, where a list (a small cover and its title on a line) would show ten; the bar of the books chosen takes three rows, 141 points of the 300; a message covers a third of the page.
- In the table: columns to reorder, the publisher as a column.
- The catalogue out as a file: the books shown, with the columns shown, as CSV, and as a list to print (2026-12-28).

### E-readers still to try

Version 1.0 says which readers were tried and which were not, and does not wait for them.

Only a Kobo (as a disk) and an Android phone (MTP, over Windows) have been used with Armarius so far.

- On the real device: a Kindle as a disk and over MTP (sending, its cover pictures, its page numbers), a Boox, the latest Nook, a Supernote, a tolino, a PocketBook or Vivlio, a Bookeen, a Sony reader; KOReader on a real reader; the eject button.
- On macOS (the system's `ptpcamerad` can hold an MTP device) and Linux (its rules and the file manager's hold are said since session 70, tried on a made-up device only).
- Not handled yet: the old Sony readers (PRS-300 to 950), the cover thumbnails the first Nook wants, a Kindle's cover picture for KFX files, calibre's other ways of making page numbers.

### Converting and sources, the rest

- MOBI 6 for old Kindles. (PDF to CBZ for comics: done 2026-12-07; the pages that are not a picture alone are drawn since 2026-12-23, see the journal. CBR to CBZ, the same pictures in a zip: done 2026-12-23.)
- Other national catalogues after the BnF, OPAC SBN, the DNB, the BNE and the Biblioteka Narodowa (see "Sources by language").
- Comics and manga: the details a comic keeps in its own file (`ComicInfo.xml`) read when it is added, and sources of their own, each one's terms checked first (2026-12-28). "To organize" is made for novels today.
- Non-fiction: a DOI as an identifier, Crossref asked by it, and the books shown exported as BibTeX (2026-12-28).
- A damaged EPUB said to be so, and mended in a copy, the file as it was kept (2026-12-28). To decide: an editor of a book's text, as calibre and Sigil have; proposed as not built.

### Getting Armarius

- Through each system's own way of installing: winget on Windows, Homebrew on a Mac, Flatpak and the AUR on Linux (2026-12-28).
- ARM computers: Windows on ARM and Linux on ARM, neither built today (2026-12-28).

## Version 1.x: reading

**(begun 2026-12-28)**: the reader in [READER.md](READER.md), the whole library's text in [TEXT.md](TEXT.md), a reading life in [READING-LIFE.md](READING-LIFE.md).

### In the reader

- The dictionary asks Wiktionary (2026-12-29, session RD5). Left for later: a dictionary kept on the computer (StarDict files); a form of a word followed to the word ("went" says "past of go", and stops there).
- Reading aloud with a voice worth listening to (the maintainer's word of 2027-01-02, after a chapter heard: it works, the page follows, and the system's French voice is hard to bear). To study before anything is built: a speech model that runs on the reader's own computer and costs nothing to use (Piper and Kokoro are two to look at), its licence and that of its voices, the languages it has, what it weighs and whether it comes with Armarius or is fetched on the reader's word, and how long after a page is turned it starts to speak.
- (CBR: read since 2026-12-24, its pictures given to the engine as a zip made in memory; see [CONVERSION.md](CONVERSION.md).) Comics: the files a Mac leaves beside the pictures (`__MACOSX`), which the engine counts as pages; a wide picture that already holds two pages, shown alone.
- A picture a book keeps elsewhere on the internet, fetched on the reader's word, for that book. Never in 1.0: such a picture is not fetched, so a few books show one picture less (the review of 2026-12-21, question 6; the journal, "What a book asks").

### From readers, and out to notes

- Highlights and notes made on a Kobo (its database) and in KOReader (its files) land in the same list; progress from readers other than Kobo and KOReader.
- Out to Obsidian: one Markdown note per book in the vault's folder, updated between markers. The same for Logseq and any folder of Markdown; then by demand Readwise, Joplin, Notion.

## Version 2: everywhere

**(begun 2026-12-28)**: the home network in [NETWORK.md](NETWORK.md); the merges, people and phones in [EVERYWHERE.md](EVERYWHERE.md). WebDAV, S3 and SFTP are not begun.

- **Armarius carries the folder itself.** WebDAV, S3-compatible storage and SFTP, with rclone as an optional engine. (Two versions of one file are put together since EV1, whatever tool carries them; two folders of one book, after a title changed on one computer, are still the user's to settle.)
- **On the home network.** All of it is written and was run with callers played by a script (see the journal). To be seen: a real reading application, a phone, KOReader, and a Kobo, whose sync stays "a trial" until then.
- **Without the cable.** Each family its own way: a Kobo's Dropbox or Google Drive folder; PocketBook's and Vivlio's cloud; the OPDS catalogue for Boox and KOReader. (By mail, from the user's own mail account, to a Kindle's or a PocketBook's address: done on 2026-12-22, see "Books sent by mail" above.) To study: KOReader's own progress sync, and Kobo's sync as other libraries answer it.
- **Phones and tablets.** No application for 1.0 (the maintainer, 2026-12-31); it comes after. It is to talk to the computer over HTTPS, trusting the certificate a QR code of the window gives it (NETWORK.md, decision 5), and "Your books, for Armarius on a phone" is then on again from the start. (The Rust compiles for Android and takes its books from a computer when it is run on one, and the window fits a hand, see the journal; nothing was started on a phone. Before an application: Android's "Back", which leaves Armarius instead of closing the book, and the long press on an iPhone.) What a phone changed sent back to the computer: its places, its notes, what was read. A phone's keys in Android's own store. The same application on Android and iOS, reading on the e-ink paper of the desktop reader; a KOReader plugin for e-ink readers.
- **A family.** Each person their own reading, ratings and shelves in the same library (each reader already has its owner and its colour).

## Later: opening up

- **Every action is a tool**, used by the interface, by an assistant through MCP (begun on 2026-12-22 with what proposes and never writes: [CONNECTOR.md](CONNECTOR.md)), or by an agent with the user's own key. An AI of the user's choice, on their computer or with their key, may propose what the sources leave bare, search by meaning, or say what to read next among the books owned. It proposes, the user validates; a book's text is never sent without the user's word.
- Audiobooks, and Audiobookshelf; public libraries (Libby, PNB).
- A gallery of themes made by others.
- To decide (2026-12-28): whether the connector stands in the place of the plugins calibre has, or Armarius gets extensions of its own.
- Articles of the web and feeds made into an EPUB, as calibre's "Fetch news" does (2026-12-28).
- Translations on Weblate, reviewed by native speakers.

## All along: making it yours

Themes, the bookcase, wallpapers, the accent, the size of covers and of the interface are there. Still to come:

- **The bookcase**: its light, from the upper left since session W, or from behind the reader (drawn once, to decide); a painted back with the relief and the sheen of paint; the two uprights kept on every page and the shelves on the Library page only, every width checked so that nothing runs over the wood. Perhaps, on the wooden shelves, the place of the title left to the user (noted by the maintainer, 2026-12-19): under the cover, before the board, as since session 53 (the handsomer, but the book seems to float above the shelf), or on a label on the front of the board (the book stands on the shelf, the title on one line).
- **The bookcase, after calibre's** (2026-12-28; the journal, "The bookcase beside calibre's"):
  - To study: the books by their spines, beside the covers and not in their place, for a large library; as thick as the book is long, the cover drawn out under the pointer. A book's card keeps no number of pages today, only the size of each file.
- **The accent**: colours that go with each leather and each paint.
- **Light and dark**: the two plain themes made more elegant and more inviting.
- **Themes**: a better prompt for "Make your own with your AI" (the themes it gives are not handsome yet; with the connector, session C8), typefaces for the interface, seasonal themes offered and never forced, the application's icon matching the theme.
- **Wallpapers**: the crop's frame with the keyboard; a wall photographed at an angle straightened.
- **Layout** (each a key of the one description of session C13, once it is there): what a cover shows under it (title, author, series, rating, progress, format); which entries the menu has and in what order; the blocks of the home page; a view for each shelf (wall or table, order, columns).
- **Shortcuts** changed by the user.

## Sources by language

- Everywhere: Wikidata, Wikipedia, Google Books, Open Library, Apple Books (the store of the book's language), ISFDB for science fiction, fantasy and horror.
- National and community sources first when the language is known. Done: BnF (French), OPAC SBN (Italian), Deutsche Nationalbibliothek (German), Biblioteca Nacional de España (Spanish), Biblioteka Narodowa (Polish). The other languages were surveyed on 2026-12-30, door by door: [CATALOGUES.md](CATALOGUES.md). Next, in this order: KB (Dutch), the National Library of Korea, FantLab (Russian). To ask first: the National Library of Israel, Bangumi (Chinese). Nothing good for Portuguese, Turkish and Arabic: Wikidata asked when organizing. noosfere for French science fiction, once its terms are checked.
- Sources marked `verify` in `src/metadata/sources.ts` have their access terms checked before they are wired in.

## What Armarius will not do

- No server of ours, no account, no analytics.
- Nothing written without the user's consent; nothing sent to a service the user did not set up.
- It never sells books: the purchase happens in the store.
- Amazon only through its official API, never scraped.
- It never needs an AI.
