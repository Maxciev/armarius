# The design of the window, audited (December 2026)

What a walk through every screen of Armarius found, on 28 and 29 December 2026: what holds, what does not, and the corrections, gathered in eight lots a session can take one by one. Nothing was corrected during the audit. The website had its own audit the days before (repository `armarius-site`, pull requests 11 to 14).

**In one paragraph.** The window is quiet, consistent from page to page and from theme to theme, and it stands up to hard data: on 122 screens fed with the worst books we could make, it never overflowed. It scores 26 of 40 on the ten usual questions of ease of use. What costs it most is in four places: a secondary button looks like a plain word; the form that edits a book has no way out by the keyboard and turns its "Save" off without saying why; the reader traps the Tab key; the reading tabs become unreadable at eight books. One fault touches a promise the code makes: with the system asking for less movement, a book's page still opens with its animation.

## The frame

Agreed with the maintainer before the first capture.

- **Not questioned**: the paper and deep green palette, Literata for the titles, a theme that dresses the whole window. Grimoire was neither judged nor touched.
- **Judged as a working tool**: finding one's way, dense lists, the keyboard, messages and errors.
- **Themes**: light and dark in full; the light oak bookcase and the light Terminal in full; Neon City, The Grid and Omarchy for legibility, and the first two for movement.
- **Sizes**: 1,280 by 820 (the window's default), 1,440 by 900, 1,920 by 1,080, 900 by 600 (the smallest). French in full; English and German on the key screens.
- **Out**: Linux, the sending by mail, Google's sign-in. No real library and no real e-reader was touched.

## How it was done, and where its proof stops

- **Everything was seen in the preview** (`pnpm dev`, port 1420, the stand-in of `src/devMock.ts`), in headless Chrome driven by Playwright: the same engine as WebView2. **Nothing was tried in the real window**, on a Mac, on Linux, with a screen reader, or with Windows' own contrast themes.
- **Captures**: 13 runs of about 38 screens (themes, sizes, languages), first launch and empty library.
- **Measures**: contrast read from the pixels of every run of text; sizes of text and of targets; a walk by the Tab key with the focus mark looked for in the pixels; axe-core 4.14.1 on 30 screens; the detectors of `impeccable` 0.1.56.
- **Critique**: the ten heuristics of Nielsen, scored 0 to 4, read for a tool one works in.
- **Solidity**: a made-up library of 1,877 books (173 hard ones: a title of 370 characters, a file name as title, 34 authors, 64 tags, 11 formats, Arabic, Japanese, Thai, a word of 63 letters, no cover, a cover that fails, a series of 151 volumes), given to the preview by the test browser, so nothing was written in the repository. Also one book, no book, and 20,000 books.
- **Movement**: every animation and transition recorded as it starts, over 30 gestures, in four settings; the opening of a book played 20 times slower.
- **Version**: captured on `main` at `89f8ad4` (0.9.3). `main` moved by 129 merges in the two days (the reader was rewritten). On 29 December, 25 facts behind the findings were tried again on `main` at `32f941d`: all stand but one, said at its line (A4). The findings not marked "again on `32f941d`" were seen at `89f8ad4` only. On 30 December, when this page was merged, `main` was at `23052a93`, 282 commits further: **a session that takes a lot looks at each of its findings on `main` before it changes anything**, and says which no longer stand.
- **The marks**: `[seen]` was read in the code, `[measured]` was counted or timed, `[thought]` is a conclusion nothing has shown yet.
- The pictures and the scripts are in the session's scratch folder, not in the repository.

## The scores

| Question | Score (0 to 4) | Why |
| --- | --- | --- |
| 1. One knows what the program is doing | 3 | Progress in the menu, counts, the wall dimmed while an answer is awaited. The sidebar stays on "Bibliothèque" while reading. |
| 2. The user's words | 3 | Plain words everywhere. A raw system detail in one message (`too many folders for inotify`). |
| 3. Control and a way out | 2 | The edit form and the reader (lot A). |
| 4. Consistency | 2 | What is a button (lot B); two rules for two lists of covers (C7). |
| 5. Errors prevented | 3 | Removal names the book and says where its files go; an entry that is off says why. |
| 6. Seen rather than remembered | 3 | Shortcuts shown in the menus. The palette knows pages, not actions. |
| 7. Efficient for the one who knows | 3 | The wall by the arrows, the menu, Ctrl+K. |
| 8. Sober | 3 | Covers lead. The working pages are sparse and boxed (lot F, done since). |
| 9. Getting out of an error | 2 | The form says nothing of what is wrong (A2). |
| 10. Help | 2 | The shortcuts are listed in one place, at the foot of Settings › About. |
| **Total** | **26 of 40** | |

Contrast: 23 runs of text of 1,827 are under WCAG AA in the light theme (1.3%), 21 in dark, 25 in oak, 21 in the light Terminal; nearly all are the five things of lot E. Text: nine sizes, all from named values; 68% of the characters at 14 px, 18% at 12 px. Targets: 140 controls of 1,061 are under 24 px on one side.

## What holds, and should be kept

- The covers lead and everything around them stays quiet; the same shell in every theme.
- The wall is one stop of the keyboard, moved in by the arrows; the menu of a book takes the focus and gives it back; every stop shows its mark (7:1 to 18:1).
- The counts in the menu, the e-readers' dots on the covers with their legend, the cycle chips, the dashed missing volume, the filters with their counts.
- Removal: the dialog names the book, says its files go to the computer's bin, puts the keyboard on "Annuler" and closes on Escape.
- Hard data: no overflow of the window on 122 screens; `<`, `&`, `**` and emoji shown as written; Arabic titles aligned right; a cover that fails falls back to the drawn one; plurals right at one book; German holds at 900 px.
- With 20,000 books the wall, the table and the lists draw about 500 elements: only what shows.
- Movement: two named values (`--move`, `--move-late`), 150 ms everywhere, no `transition: all`, no layout property animated in the plain themes; the palette and the reader's pages do not animate, as a gesture repeated all day should not.

## The findings, in eight lots

Severity: **P1** stops or misleads; **P2** slows; **P3** is finish. The lots are cut so that two of them seldom touch the same file; where they do, the second merged takes `main` in.

### Lot A. The edit form, and the way out of the reader

| | | Finding | Correction |
| --- | --- | --- | --- |
| A1 | P1 | **The edit form has no way out by the keyboard.** Escape does nothing; opening it leaves the keyboard on the page's body; "Enregistrer" and "Annuler" are at 1,411 px in a window of 820, the 19th stop. `[measured, again on 32f941d]` | Escape is "Annuler" (asking first when something changed); the keyboard on "Titre" as the form opens; the two buttons kept in sight at the foot. |
| A2 | P1 | **"Enregistrer" turns off without a word** when the title is empty or the date is not a date ("hier"): no message, no mark on the field. `[measured, again on 32f941d]` | Say which field and why, beside it (`aria-invalid`, a line read by a screen reader). |
| A3 | P2 | "Lire", "Marquer comme lu", "Envoyer sur…" stay live beside the form; two fields are both labelled "Numéro". `[measured, again on 32f941d]` | The side's actions off while editing; "Numéro dans la série", "Numéro dans le cycle" (17 languages). |
| A4 | P1 | **Leaving the reader.** At `89f8ad4` no key left it. On `32f941d` Alt+Left does `[measured]`; Escape still does not, and the reader's list of shortcuts (new in `keys.ts`) has no line for it. | **Decided**: Escape does not leave the reader (it already closes a panel, a note and the whole screen). Ctrl+W closes the book's tab; that key and Alt+Left are written in the reader's list of shortcuts. |
| A5 | P1 | **In the reader, Tab leaves the book**, crosses the menu (16 stops), then walks 15 or more controls of the book's page hidden under the reader: `.book-layer` is not inert. `[measured, again on 32f941d]` | `inert` on what the reader covers. |
| A6 | P2 | Closing the palette by Escape leaves the keyboard on the body, not where it was. `[measured, again on 32f941d]` | Give the focus back. |
| A7 | P3 | The form and the reader sit outside `main`, with no `h1` of their own (axe: `region`, `page-has-heading-one`). | A landmark and a heading for each. |

**Done on 2026-12-30** (the journal has the detail).

- A1, A2, A3, A5, A7 held on `main`, and are put right as the table says. "Annuler" pressed puts the form away at once; Escape and "Retour" ask first when something was typed. `[seen in the preview]`
- A4: Ctrl+W closes the book shown and never the window, tried with real keys in the application's window on Windows; ⌘W on a Mac is `[thought]`. Alt+Left did not work once the page of the book had been clicked: it does now.
- A6 did not hold in the published application: only a development build lost the keyboard (React mounts everything twice there). Put right there too.
- axe no longer names `region` nor `page-has-heading-one` for the form; for the reader, one `region` is left: the strip of the reading tabs (lot C's file).
- Left: a rating's five stars go 10 px past the form in a window of 400.

### Lot B. What is a button

A theme's look: its pictures are shown to the maintainer before anything is committed.

| | | Finding | Correction |
| --- | --- | --- | --- |
| B1 | P1 | **A secondary button is a bold word with no edge** in light, dark, oak and Terminal: "Modifier", "Changer la couverture…", "Joindre un fichier…", "Marquer comme lu", "Envoyer sur…", the reader's bar, seven in a row in the selection bar, "Éjecter la liseuse". By design (`04-controls.css:223`, `--quiet-edge` is set by the dressed themes only). `[seen; borders transparent measured on 32f941d]` | **Decided**: the ground the chips and the "…" button already have (6% of the ink, `04-controls.css:115-120`) and the theme's edge (`--line-strong` as `--quiet-edge`) in the four plain themes. The ground alone is seen in dark (1.16:1 off the page) and not in light (1.13:1); darker, at 10%, it made the words hard to read for the maintainer. |
| B2 | P1 | **Off is a dashed edge** (`04-controls.css:233-242`): the same mark as a missing volume, and a dashed box reads "drop here". `[seen]` | Off by a fainter ink and ground, no dashes. |
| B3 | P2 | **Nothing answers a press**: `:active` is written in no sheet. `[measured: 0 rules, again on 32f941d]` | `transform: scale(0.97)` on `:active` for `.primary`, `.secondary`, `.chip`, in `--move`. |
| B4 | P2 | Small links are 17 px high ("Astuces de recherche" on every page, "Retour", "Voir sur Wikidata", "Relire la liseuse"); `button.link` 19 to 20 px. `[measured]` | 24 px of height to press, the text unchanged. |
| B5 | P3 | A status pill ("40 livres possédés") has a button's shape; "Où l'acheter" and "Voir sur Wikidata", side by side, have two looks; the messages' three bare buttons; "Ouvrir son dossier" does not say whose. `[seen on the captures]` | One look for a link, one for a status. |
| B6 | P3 | 12 px (`--text-s`: the line under a title, a count, a badge) carries 18% of the characters on screen, 29% in Omarchy. `[measured]` | **Decided**: 13 px. `--text-s` and `--text-m` are then one size (six sizes of text, not seven); a line that is cut is cut two letters sooner ("Amber…" becomes "Amb…" under a cover). |

**Done on 2026-12-30**, once the maintainer had said yes to the pictures (the figures are in the [journal](JOURNAL.md), "What is a button, and whole covers"). Every finding still stood on `main`.

- B1: 6% of the ink and `--line-strong` in light, dark, the bookcases and both Terminals. Omarchy, The Grid and Neon City keep their own; Neon City gives its quiet buttons no edge, and they stay bare words. Grimoire's are left as they were.
- B2: no dashes on what is off, in the menus too. B3: as written above, still with less movement.
- B4: 25 px, the words where they were.
- B5: a state has one size; "Where to buy" is a link, with the sign of what unfolds; the messages' button names the error log, in the 17 languages.
- B6: six sizes of text. In light, no line is cut that was not, in French and in German, at 1,280 and at 400 px. **In Omarchy, whose letters are all of one width, 13 of the wall's 30 lines under a title are cut at 1,280 px, for 2 before**; in no other theme is there one more.
- B2, B3, B4 and B6 hold in every theme, Grimoire included.
- Not tried: the real window, a Mac, Linux, the bookcases other than oak and walnut one by one.

### Lot C. Long titles and large numbers

The maintainer's answers of 29 December are in it.

| | | Finding | Correction |
| --- | --- | --- | --- |
| C1 | P1 | **Reading tabs, eight books open**: widths of 220, 70, 38, 26, 36, 18, 45, 16 px at 900 px; the percent and the cross overlap, the last tab is cut by the edge (861 px in 840). The same from the sixth tab at 1,280 px. `[measured, again on 32f941d]` | **Decided**: the strip scrolls, with an arrow at each end, as Firefox does. One smallest width for every tab; the percent goes first. |
| C2 | P2 | The strip's close crosses are 22 by 22 px and are not tabs inside a `tablist` (axe, critical); the first tab is named "Bibliothèque" whatever page it shows; the menu keeps "Bibliothèque" lit while reading. `[measured, again on 32f941d]` | The crosses out of the `tablist`'s children; the tab named after its page; the menu's mark off while a book is shown. |
| C3 | P2 | **Drawn cover** (no cover, or one that fails): a long title is centred and cut at both ends, its beginning not shown; a name without a space is cut left and right. `[measured]` | From the top, a set number of lines, `overflow-wrap: anywhere`. |
| C4 | P2 | **List of series**: a long name takes five lines and stretches its whole row of cards (380 px for 250). `[measured]` | Two lines, the whole name on hover. |
| C5 | P2 | **Tables**: 52 cells cut on the first screen, none with a way to read the rest; "Titre" is 190 px of 940. Each column's handle is a Tab stop with no value (axe, critical) and a weak mark (1.75 to 2.65:1); each header sits 3 to 6 px off its cells. `[measured, cells and handles again on 32f941d]` | The whole text on hover; a wider "Titre"; handles moved by the arrows, with their value, or out of the Tab order; headers on their cells. |
| C6 | P2 | **Many authors, many tags** on the book's page: 34 authors are seven lines and 34 stops, a comma begins a line; 64 tags are 11 rows. `[measured]` | **Decided**: every author is shown on the book's page (30 December, in place of "the first six" of the 29th): the page is where the detail is read. No comma begins a line. The tags keep the answer of the 29th: the first six, then "58 others", which unfolds. |
| C7 | P2 | **The series' strip** on the book's page: each volume is a Tab stop (151 for a long series), while the wall is one stop. The book shown is the last of 17 rows. `[measured]` | **Decided**: all volumes stay. One stop and the arrows, as the wall; the volume shown brought in sight. |
| C8 | P2 | **The wall cuts every cover to one shape**: a wide or square cover loses its sides. `[measured]` | **Decided**: show them whole (a theme's look: pictures first). |
| C9 | P3 | A title of one long word is cut without "…" under its cover; "Reprendre la lecture (0 %)" wraps in its button; volume numbers are written as quantities ("3 199", "1 000,25"); from right to left, "n° 1" comes before an Arabic series' name. `[measured]` | Each at its line. |
| C10 | P3 | No limit of length on the title, the authors, the series, the tags of the form. `[measured: maxLength -1, again on 32f941d]` | **Decided: no limit.** A very long title or name is rare, and right when it is there; the book's page is where the whole of it is read. C3, C4, C5 and C9 keep the other pages from breaking. |

A title of 370 characters is 11 lines on the book's page: **decided**, it runs on, as today.

**Done on 2026-12-30** (the journal, "Long titles and large numbers"), all but C8. Every finding still stood on `main`.

- C1, C2: every book's tab is 156 px at the least, an arrow at each end, no overlap; the list holds tabs alone, the first is named after its page, the menu lights nothing under a book.
- C3, C4: the drawn cover begins at the top, four lines; a series' name has two lines, the whole under the pointer.
- C5: a cut cell says the whole under the pointer; "Title" 233 px of 940 for 200; each handle says its value; heads 0 px off their cells. The weak mark of the handles is left (contrasts are lot E's).
- C6, C7: every author, no comma begins a line; six tags, then "58 others"; 151 volumes in one stop of Tab and a box of three rows, on the volume shown.
- C9: "…" after a long word; "3199"; "n° 1" after an Arabic name; the button's words shortened in seven languages.
- C8, done the same day with lot B, after the maintainer's yes on its pictures: a wide or a square cover is lower than its place, a tall one narrower, all whole and standing on the same line.

### Lot D. What moves under the hand, and the small window

| | | Finding | Correction |
| --- | --- | --- | --- |
| D1 | P2 | **Once a book has been opened, the tabs push every page down 38 px** (the title from 42 to 80 px). `[measured, again on 32f941d]` | The room kept from the start, or the strip over the page's head. |
| D2 | P2 | Switching Covers and Table moves the switch itself (137 px at 1,440) because "Grouper par" leaves; a search takes 22 px off the head. At 1,280 px, the default, the head's controls wrap on a second row in one view and not in the other. `[measured at 89f8ad4]` | "Grouper par" off rather than gone; the head's height held. |
| D3 | P2 | **900 by 600**: the library's head takes 200 of 600 px; with the interface at 130%, 330 px, less than one cover shows, and "À organiser" and "Liseuse" leave the menu's sight under a fade. On the book's page "Envoyer sur…" is under the edge. `[measured]` | A head of one row in a low window (the reader's bar already does it); the menu scrolls with a bar. |
| D4 | P2 | The selection bar covers the last row of covers; the message of the start stays over the foot of the lists from page to page until closed. `[seen on the captures]` | Room under the last row while either shows. |

**Done on 2026-12-30** (the figures at eight sizes are in the [journal](JOURNAL.md), "What moves under the hand, and the small window"):

- D1: the tabs stand in the page's own margin, 36 px high: the title moves by 0 px for 38. Room kept above them would have cost 38 px of 600, book open or not.
- D2: "Group by" is off with the table; the switch moves by 0 px, the head keeps its height from one view to the other and in a search.
- D3: under 720 px high the head is one row, 67 px for 143 (194 at 130%), its controls folding into "⋯" and "+". The menu fits at 600 px; at 130% it scrolls. "Send to…" ends at 496 px of 600.
- D4: room under the last row while the bar or a message is over it.
- **Not as written**: the menu had its bar (the audit's tool hid it); "Send to…" was 23 px above the edge, under the message; the selection bar covered covers in narrow windows only; 330 px was the preview's zoom, 194 the web view's.
- Not tried: the real window, a Mac, Linux, Grimoire.

### Lot E. Debts of accessibility

Small, and mostly in the sheets.

| | | Finding | Correction |
| --- | --- | --- | --- |
| E1 | P1 | **Less movement is not obeyed.** With the system asking for less, a book's page still plays `book-open` `[measured, again on 32f941d]`. `02-base.css:301-305` turns it off, `13-messages.css:104`, read later with the same weight, turns it on again `[seen]`. The test (`systemAsks.test.tsx:65-75`) looks for the words in the sheet, not for what wins. The 3 px rise of a cover is not turned off either. | The rule beside the animation; a test that reads the style in force. |
| E2 | P2 | **Placeholder of the search fields on Windows**: the rule that colours it sits in the block for WebKit only (`02-base.css:68-78`), so it keeps Chrome's grey: 4.50:1 in light, 3.65:1 in dark. `[measured, grey again on 32f941d]` | The rule out of the block. |
| E3 | P2 | The letter in an e-reader's dot: 4.1:1 on the orange (11 px, white). The time of a message: 4.39 in light, 3.49 in oak. Oak: the palette's chosen line, 3.2 to 3.9:1. Light Terminal: muted text on the darker stripe, 4.04 to 4.49:1. `[measured]` | A darker orange or a dark letter; the time without its opacity; a lighter ground for the chosen line; the stripe lighter. |
| E4 | P2 | The menu's list holds a `li` with the role of a separator (axe, serious, every screen) `[again on 32f941d]`; the theme composer's chips are a `label` with the role `radio` around an input (axe, serious); the filters begin at `h3`. | A separator outside the list's items; a plain input and its label; `h2`. |
| E5 | P2 | The search field's mark is a change of 1 px in a border's colour (`outline: none` on the input). 16 stops of the menu come before the page, with no way to jump. | A ring as elsewhere; a "go to the page" link, first stop. |
| E6 | P3 | Stars of the rating, 23 by 22 px; `summary` lines, 20 px; the search's input, 22 px high. Five empty stars read as a rating of zero. | 24 px; "Pas de note" said by the stars themselves. |

**Done on 2026-12-30** (the figures are in the [journal](JOURNAL.md), "The debts of accessibility"):

- E1, E2, E4, E5 and E6 as written above. The Grid's flicker was not touched.
- E3: the orange stays, its letter is black; the message's time without its opacity (and its details, 3.75 to 1 in oak); on the palette's chosen line the small words take the line's ink, its ground is not changed.
- **No longer stood**: the light Terminal's muted text on the darker stripe. Of all the pages' text none on a stripe is under 4.5 to 1; the stripes were left as they are.
- Tests read the style in force, in every theme.
- Not tried: a screen reader, Windows' contrast themes, a Mac, Linux, the real window.

### Lot F. The working pages

| | | Finding | Correction |
| --- | --- | --- | --- |
| F1 | P2 | **Sparse and boxed**: "Livres manquants" shows three lines of content in 900 px; on "Liseuse" the table of books starts at 694 of 900 px; "À organiser" shows one pair of duplicates; a panel inside a panel on 6 screens. `[measured at 89f8ad4]` | One level of panel; headings of the text's size; the table higher. |
| F2 | P2 | Lines of 143 characters on "À organiser" and "Liseuse" at 1,280 px, longer at 1,920, where every page stretches to the full width. `[measured]` | A greatest width for running text (about 75 characters). |
| F3 | P2 | **The e-reader's panel**: six lines in five looks; a firmware to update and a phone taken for a reader weigh the same as the path. `[seen on the captures]` | What asks for a gesture first and marked; the rest in one look. |
| F4 | P3 | The book's page at 1,440 px and more: the right half is empty and "Modifier" is alone in its far corner; "Fichiers" and "Résumé" are smaller than what they head. | "Modifier" with the other actions. |
| F5 | P3 | Missing books: the number's square is brown for "Nouveautés" and green for "À paraître", unexplained. Series, Authors and Tags share one card: only the title says which page it is. | A legend; a sign of its own for each page. |

**Done on 2026-12-30** (the figures are in the [journal](JOURNAL.md), "The working pages"). Every finding still stood on `main`; the e-reader's table began lower than written, at 959 px.

- F1: no box in a panel on Missing books, To organize and E-reader, nor in where to buy and the books found in others. At 1,280 by 900: 6 missing volumes in sight for 3, 6 rows of the e-reader's table for 0, one pair of duplicates whole for none.
- F2: running text stops at 64 zeros' width, 77 to 85 characters, for 145 at 1,280 px and 243 at 1,920. Tables, lists and the wall keep the page's width.
- F3: what asks for a gesture comes first, a line each, all marked alike; the rest is one list.
- F4: "Edit" is under "Send to…"; "Files" and "Summary" are at 14 px in the full ink; from 1,400 px the files and the series stand at the right.
- F5: each list says what its edge means, in the 17 languages; Series, Authors and Tags bear the menu's sign, on the title and on each card.
- **Not as written**: the titles of these panels are at 16 px, not at the text's 14, where they could not be told from the titles inside them. In Settings, the text to copy for a theme is still a box in a panel.
- Not tried: the real window, a real e-reader, a Mac, Linux, Grimoire.

### Lot G. The first look, the palette, the help

| | | Finding | Correction |
| --- | --- | --- | --- |
| G1 | P2 | **The first look** after the folder is read: the question of the theme, a green box "Votre bibliothèque est prête" and a message that says it again. The menu is live before a folder is chosen. The welcome is five paragraphs. `[seen on the captures]` | One thing at a time: the library, then the theme. |
| G2 | P2 | **Empty library**: Home is its title alone `[measured, again on 32f941d]`; the library shows its sort, its groups, its filters and the e-readers' legend for 0 books. | A sentence and "Ajouter des livres…" on Home; the head's controls when there are books. |
| G3 | P2 | **The palette** promises "une action" and holds none on a book, and no theme: "conv" answers "Rien ne correspond." `[measured, again on 32f941d]` | The actions of the book open or chosen; the themes. |
| G4 | P2 | The shortcuts are listed at the foot of Settings › About only. | A key that shows them ("?"), and the palette. |
| G5 | P3 | Settings › Look: the furniture's composer shows about 25 chips at once under four labels of 12 px. | Folded by part. |

**Done on 2026-12-30** (the [journal](JOURNAL.md), "The first look, the palette, the help"):

- G1: the library is said ready once; its box closed, the theme is asked. "Shelves" and "To organize" wait for the folder as the rest did. The welcome is two short sentences; the word on online copies is said where a library is begun in an empty folder.
- G2: a sentence and "Add books…" on Home; no sort, group, filter nor legend for 0 books.
- G3: the actions of the book open, of those chosen, or of the one the keyboard is on, by the way of their buttons (removing asks, and comes last); with no book, named and off. The themes.
- G4: "?" shows the list over the page, also over a book being read; it says its own key. The palette opens it too.
- G5: folded by part, the one in use open; a folded part shows its colours.
- All five still stood; before a folder, only "Shelves" and "To organize" were live, with Settings, which stays.
- Not tried: a first start in the real window, a Mac, Linux, a screen reader, Grimoire.

### Lot H. Movement

Each addition is to be timed in the window built for release: a page fading in was tried and cost a frame there (the journal, 2026-12-20).

| | | Finding | Correction |
| --- | --- | --- | --- |
| H1 | P2 | **The Grid**: its flicker (0.28 s) plays on every menu, the filters, the sort and the palette opened by Ctrl+K; what opens tens of times a day is unreadable for about 170 ms. The theme's own note says "once, as a page opens" (`themeFormat.ts:115`). `[measured]` | **Decided: kept as it is**, on menus and the palette too. The note of `themeFormat.ts:115` is put right to say where it plays. |
| H2 | P3 | The Grid: the light along the title's rule animates `inset-inline-start` for 1.1 s at each page (`20-grid.css:367-376`). `[seen]` | `transform: translateX`. |
| H3 | P3 | `--move` is `ease` for what comes in. `[seen]` | A named value for entrances, `cubic-bezier(0.23, 1, 0.32, 1)`; `ease` stays for the pointer. |
| H4 | P3 | Played slowly, a book's page does not grow from its cover: it fades in over the wall, both seen at once, and the cover lands elsewhere. `[measured]` | **Decided**: the cover travels from its place on the wall to its place on the page (`transform` on that one picture, the page coming in around it), if it costs nothing: "a book's page from its cover" is timed in the window built for release before and after (42 to 46 ms on `main`, the journal, 2026-12-20). If it costs a frame, the page fades in and the arithmetic of its origin goes. `[thought: one picture moved by a transform is the compositor's work; not timed]` |
| H5 | P3 | What could move and does not: the message that goes by itself after 15 s; a dialog and its veil; the selection bar. | Opacity in and out; the bar from below. 150 ms each. |

Left as decided: Enter on a cover plays the same 150 ms as the mouse (the sheet says why: nothing waits for it). Nothing in the application turns a theme's movement off; the system's setting does.

**Done on 2026-12-30** (the [journal](JOURNAL.md), "Movement"). Every finding still stood on `main`.

- H1: the note says where the flicker plays. H2: moved by `translateX`, drawn alike in both directions of writing. H3: `--enter`.
- H4: the cover travels, by the mouse and by Enter; without a cover in sight, the page fades in. In the window built for release, the title is drawn 39.7 ms after the click, for 41.1 on `main`: it stays. The movement ends some 20 ms later than on `main`.
- H5: a message, a dialog and its veil, the bar: in and out, 150 ms. 5 ms at the most, less than a frame. The viewer of a cover and "What is new" stay without.
- None of it plays when the system asks for less movement.
- Not tried: a Mac, Linux, a screen at 60 Hz, 100,000 books.

### Leftovers of the lots

What the lots named under "Left" and did not fix.

**Done on 2026-12-31**, all seven (the [journal](JOURNAL.md), "The leftovers of the design audit"). All seven still stood on `main` at `2924486f`.

1. **Lot A, the edit form.** A number of the series or of the cycle that is none is said beside its box, and nothing is sent. The menu and the search box ask before what was typed is lost. The five stars stay in the form at 400 px (52 px past it in Russian, 0 now). axe reports nothing in the reader at 1,280 and 400 px: the strip of the tabs is a landmark.
2. **Lot C, the columns' handles**: 3.17 to 1 at the least in every theme, for 1.26.
3. **Lot D, the small window.** At 400 by 600 and 130 %, the controls hold on one row (head 180 px high, now 118 to 126): the view goes in the "⋯" last. "Continue" says less where it has no room: the title moves by 0 px in the 17 languages, for 50 in ten of them.
4. **Lot E, light oak**: the series' names are at 5.25 to 1 at the least (3.28), the titles at 4.62 (4.29). **Left**: in the light cherry bookcase the titles are at 4.21, already in black; its shelves' shadow would have to be lighter.
5. **Lot F**: the text to copy for a theme stands between two lines, on the panel's ground.
6. **Lot H, the selection bar**: 30 px above the menu in The Grid, for 30 under it; Omarchy had the same fault (32 under, 28 above now).
7. **Lot B, Omarchy's line under a title**: 13 px kept, its letters closer (-0.045em). On the preview's wall 185 of 480 lines are cut, for 455. Not in Arabic, whose letters join: its lines are cut as before.

## Decided by the maintainer (29 December 2026)

1. The wall shows its covers whole (C8).
2. A very long title runs on, on the book's page.
3. The series' strip keeps all its volumes (C7).
4. Many tags on the book's page: the first six, then the others, which unfold (C6). For the authors, see 30 December.
5. Many reading tabs: a scroll with arrows (C1).

## Decided by the maintainer (30 December 2026)

On pictures of each choice, today and changed (the change injected in the preview, nothing written in the code).

1. **B1**: for the secondary buttons, the chips' ground of 6% and the theme's edge. A ground of 10% without an edge was shown and read badly.
2. **A4**: Escape does not leave the reader; Ctrl+W does, and the list of shortcuts says so.
3. **C10**: no limit of length; the book's page shows a long title and long names whole.
4. **H1**: The Grid's flicker stays as it is.
5. **H4**: the cover travels; its cost is timed in the window built for release, and the fade alone is kept if it costs a frame.
6. 13 px for the smallest running text (B6).
7. **C6**: every author is shown on the book's page.

## Decided by the maintainer (31 December 2026)

On pictures of today's line and of two others: under a cover, in Omarchy, 13 px with the letters closer, and not 12 px (leftover 7).

## Open, for the maintainer

Nothing. The six questions of the report were answered on 30 December, the leftover of lot B on 31 December.

## Not tried

- The real window: feel, frames lost, the drag of a book onto a shelf, the system's dialogs.
- 100,000 books: the preview's page fell (its stand-in reads the file of 56 MB again at each request; that says nothing of the engine). To be tried in the window, on a made-up library.
- A long summary, HTML in a summary, a long publisher: the stand-in writes them itself.
- The hard books in English, in German, in dark and in oak. Long names of e-readers and of shelves.
- A screen reader; Windows' contrast themes; the application's own "Contraste renforcé".
- Grimoire. Omarchy beyond legibility.
- The new pages of `32f941d` ("Dans le texte", "Mes lectures"), the reader's new panels (search, notes, reading aloud): not captured, not judged.
