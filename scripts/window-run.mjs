// Armarius timed in its own window: the application built for release, started on a made-up
// library, driven through WebView2's debugging port. Windows only: WebKit, the window of macOS,
// has no such port.
//
// What it depends on: Node 24 (its own WebSocket and fetch speak to the port), the Rust toolchain
// and pnpm, as for building Armarius. No package is added.
//
//   node scripts/window-run.mjs build [--identifier <id>]
//       Builds the application for release (`tauri build --no-bundle`), under an identifier of its
//       own, app.armarius.window-run: an Armarius started for release hands itself over to one
//       already running (the single-instance plugin, which finds it by its identifier), and
//       would give the run to the reader's own window. Nothing else differs from the release.
//       --identifier gives another (a second run beside the first, from another worktree).
//       The program is src-tauri/target/release/Armarius.exe; the next ordinary build replaces it.
//
//   node scripts/window-run.mjs prepare --work <folder> [--books 1000,10000,100000] [--small-covers] [--words N]
//       For each size, a made-up library (examples/make_library.rs, covers of the size and weight
//       of real ones unless --small-covers), and its data folder made by examples/measure.rs, whose
//       table is kept beside it (measure-<books>.md): the index, the thumbnails, the library named.
//       The series are not checked on the internet (Settings › watch "off"): the first opening of
//       a library checks every series due, and a made-up one has thousands.
//       With --words, every book holds an EPUB of about N words (60000: a novel's), for the search
//       in the text (docs/TEXT.md).
//       <work> is a folder made for it, nested (never a new folder at a disk's root): at 100,000
//       books it holds some 80 GB with real covers.
//
//   node scripts/window-run.mjs time --work <folder> [--books 1000,10000,100000] [--runs 5] [--trace <folder>] [--group series|author|tag|year] [--theme <t>] [--text] [--only-pages]
//       Starts the application <runs> times on each library and times, each time:
//       - from the start of the program to the page's head drawn, to the first cover, and to every
//         cover of the first screen drawn; when the page itself began to load;
//       - the bytes the window is sent until then, by the commands (get_library first), the
//         application's own files, and the thumbnails;
//       - the memory held once open: the program and its WebView2 processes (private working set),
//         and the page's JavaScript heap;
//       - one letter typed in the search, and a word typed key by key (150 ms between keys), to
//         the list drawn, and each key to its letter shown in the box;
//       - a book marked read (a cover chosen, "Mark as read") to its mark drawn on the wall, and
//         to the end of the last long task it set going; then marked unread again;
//       - Series then the Library opened from the menu, a book's page opened from its cover and
//         left by Escape: each to what it shows drawn; then the bar of the books chosen, a dialog
//         and a message, come and gone, with the frames of the half second after each;
//       - a scroll down the wall, then down the table (the table drawn from its button first): the
//         frames that missed the screen's refresh, and the longest; the frames drawn over 50 ms
//         late, and of those the ones where the page itself worked over 50 ms. A frame can be late
//         with the page doing nothing: when the GPU is slow to take frames (on 2026-12-10, frames of
//         0.1 to 0.5 s were seen, the page idle, while the processor was busy with other work: see
//         docs/JOURNAL.md). The run marks a book read and unread in the library's folder itself.
//       - the screen the window was on (its refresh, pixel ratio, size) and the GPU drawing it:
//         compare only starts on the same screen.
//       The table of figures (median, and the smallest and largest of the runs) is written to
//       <work>/window-<date>.md, with every value in window-<date>.json.
//       With --group, every start opens on the wall grouped that way (session 35): its scroll is
//       the wall grouped's, its heads included; without it the wall is not grouped. With --theme
//       (as for `pages`: light, dark, oak or a theme's own name), every start opens in that theme
//       (session 60: the frames of the light oak against the light theme's).
//       With --trace, the wall's scroll of each start is traced (every process: the page, the
//       GPU's, the browser's) into <folder>/wall-<books>-<start>-<attempt>.json, some 150 MB
//       each, for DevTools' performance panel ("Load profile").
//       With --only-pages, the start, the pages opened and what comes and goes over them (a book's
//       page, the bar of the books chosen, a dialog, a message) are timed, not the search, the
//       marks nor the scrolls: half a minute a start, so that two builds are timed turn about.
//       With --at <x,y>, the window is moved there once its first screen is drawn (another screen,
//       another scale): the start is timed where it opened, the rest where it was moved to.
//       With --home, three books are open in the reader (the first start, not timed, opens them;
//       the data folder's reading.json is put back as it was at the end): Armarius opens on its
//       home page, and only the start is timed, to the home page's covers (written to
//       <work>/window-home-<date>.md).
//       With --text, on libraries made with --words: the index of the text is made during the first
//       start, not timed (it stays in the data folder), then a word is typed key by key in "In the
//       text" at each start, from its last key to the books found drawn. Compare the other figures
//       only with a run that had --text too: the index is open.
//
//   node scripts/window-run.mjs pages --work <folder> --from <libraries> [--books 1000] [--book <epub>] [--attach <file>] [--out <folder>] [--skip <step,…>] [--only <step,…>] [--theme <t>] [--size <w>x<h>] [--keep]
//       What a person does at each release, in the application built for release (session 40).
//       The made-up library <from>/<books> (as `prepare` makes it: library/ and measure/data/) is
//       first copied into <work>/pages-<date>/, with its data folder and a new WebView2 folder:
//       <from> is only read, and the copy is removed at the end (see "What a run leaves"). Twelve of its folders are renamed "Title (900+n)",
//       as calibre names them, for the renaming. Then, one after the other, each with its picture
//       (PNG, in <out>, by default the copy's folder):
//       - every page opened (the wall, a cover's menu, the palette, the table, a book, home, series,
//         authors, shelves, missing books, to sort, the reader, settings to their end);
//       - a book added: <book> (default public/dev/books/sample.epub) dropped on the wall, as the
//         system drops a file (Tauri's own drag-drop events, sent through the backend);
//       - five books chosen (Ctrl and Shift and a click), E, a tag added to the five; Ctrl+Z takes
//         it away, Ctrl+Shift+Z gives it back, Ctrl+Z again: each checked in the index;
//       - the first tag of the page of tags renamed from its card's menu, then Ctrl+Z (its books
//         asked of the index by the tag, before and after);
//       - the wall grouped by series, by author, by tag, by year, then not grouped; home;
//       - fields of one's own (docs/OWN-FIELDS.md), the steps `fields-*` (scripts/fields-steps.mjs): one of
//         each kind made in Settings; a book's filled in its form, five books' at once and taken back; as
//         columns of the table, its order, a filter, a word of the search; one removed, then back by Ctrl+Z;
//         calibre's columns brought in from a `metadata.db` the run puts beside the copy, one of each
//         kind, and taken back; two versions of fields.json put together by themselves; an assistant told of them by name;
//       - a reading life (docs/READING-LIFE.md), the steps `life-*` (scripts/life-steps.mjs), once the book
//         added is read: a book marked read, rated and given its day, taken back and done again; "To
//         read" ordered; a book set aside; the book added read to its end, its time noted; "My reading"
//         and its goals; a made-up Goodreads export brought in, then taken back; the shelves of a
//         stand-in for Hardcover brought in, then told what is read here (scripts/hardcover-stand-in.mjs);
//         a second person added, at the window, whose marks are her own, then removed;
//         this computer named in Settings, then given the system's name again;
//       - the reader (docs/READER.md), the steps `reader-*` (scripts/reader-steps.mjs), on two books the run
//         makes: a word looked for and gone to; a note beside its call; a word defined by the stand-in,
//         asked only once the dictionary is on; a passage highlighted with the mouse, its note, its
//         removal and "Undo", each looked for in notes.json; a bookmark, the panel, the count on the
//         book's page; notes.json changed by another program; a typeface chosen in the computer's list;
//         chapters scrolled with the wheel; the page read aloud (with no sound); the page another
//         computer reached; a comic on two pages from right to left;
//       - a cover on a white page, the step `cover-margins` (scripts/cover-steps.mjs): a made-up one in the place of a
//         book's own, "Change the cover" opened, its empty margins offered to be taken away; the offer is looked
//         at, not taken (its engine is downloaded), and the book's cover put back;
//       - a shelf made and a book put on it, through the cover's menu; then, with the mouse, a
//         cover dragged onto it, then three books chosen (Ctrl, Shift and a click) dragged onto it:
//         the picture under the pointer and the shelf marked are checked before the button is let
//         go, the books on the shelf and the "Undo" after (session 45);
//       - two books made one; <attach> (default public/dev/books/sample.azw3) dropped on the book
//         added, to attach it; that book converted (KEPUB, else AZW3, MOBI, PDF); read, three
//         pages turned; every folder renamed Author/Title, checked on disk, then Ctrl+Z, checked;
//       - a book organized (session 60): from its cover's menu, the sources asked, validated,
//         written, then taken back, each checked in the index. The sources are stood in for by a
//         server of the run on this computer (Armarius started with ARMARIUS_SOURCES_AT): Open
//         Library finds the book, first published in 1901, the others nothing; the run looks for
//         that date written, then for the book as it was;
//       - a book sent to an e-reader: a folder of the copy standing for a Kobo (ARMARIUS_DEVICE_DIR,
//         its folder ".kobo"), the book sent from its cover's menu, its file looked for there, then
//         the E-reader page;
//       - books sent by mail (docs/MAIL.md): every message goes to a mail server of the run on this
//         computer (Armarius started with ARMARIUS_MAIL_AT), from a made-up account to a made-up
//         address, never to a provider. The account typed, saved and tried in Settings › E-readers;
//         a Kindle added by hand with its address; the book added sent from its cover's menu, the
//         message received holding its file whole; a book that has only an FB2 converted first; its
//         PDF alone sent from that file's own menu; two books sent and stopped after the first; a
//         book whose sending the server never confirms, said apart; then the account removed (its
//         made-up password leaves the system's store). These steps write on no e-reader;
//       - the mail account signed in to without a password (docs/MAIL.md, "Signing in without a
//         password"): Google and Microsoft are stood in for by the run (scripts/mail-providers-
//         stand-in.mjs), no browser is opened, and the run follows the provider's page by itself.
//         At Google: a sign-in stopped, then one gone through, the account tried, a book sent
//         through Gmail and received whole, the leave taken back (said, and the way back to the
//         sign-in), signed out and Google told; at Microsoft: signed in, tried, signed out;
//       - an assistant connected (docs/CONNECTOR.md): the connector turned on in Settings ›
//         Assistant, a client of the run's own (scripts/connector-run.mjs) that reads the library
//         through it as an assistant does, in both revisions of the protocol, each call then shown
//         in Settings; a book's first lines refused once their switch is off; a saga's order
//         proposed on the lists the run's server gives, seen in the window, kept but for one book,
//         then taken back; one theme tried after the other, a thousand asked for at once, while the
//         bar of the page they are seen on turns everything off; turned on again, everything turned off
//         by its button: the assistant is cut off, and the next one refused;
//       - the library given to the house (docs/NETWORK.md), the steps `served-*` (scripts/served-steps.mjs):
//         in Settings › Sharing a password chosen (one too short refused) and sharing turned on, Armarius
//         listening on 127.0.0.1 alone (ARMARIUS_SERVE_AT) whatever reach is chosen; then the players of
//         scripts/served-run.mjs: a reading application, a browser, two KOReaders; the run's own Kobo told
//         to sync with a shelf, played, its settings file put back as it was; who called, shown; turned off,
//         nothing answers any more;
//       - "You might like" (docs/CONNECTOR.md), the steps `discover-*`: the box off, its switch
//         turned on, the request copied (kept by the run, not put on the computer's clipboard); an
//         assistant of the run's proposes books, the sources stood in for: those they know shown
//         one after the other with their reason, an invented one never; "Where to buy", the shops in
//         their order (none is opened), still open once the last book is found; "Because you have"
//         opening the library's book; a book proposed then added to the library, "Not for me",
//         "Forget these", each then refused or not when it is proposed again.
//       - the search in the text (docs/TEXT.md), the steps `text-*`, only on a library made with
//         --words: the index made from its page; a word typed there, the books found counted against
//         the files on the disk, read by the run; a place found opened in the reader, the page where
//         that book was left kept, and gone back to; the Library's line, which leads to the same
//         words; the index removed in Settings, its file gone.
//       What the program asks of the sources goes to that server for the whole run; the check for
//       an update (the updater plugin, its own client) still asks armarius.app.
//       The first step that fails takes the picture FAILED-<step>, writes why, and ends the run with
//       the code 1. --skip names steps not to run (a fault already known), each said in run.md; --only
//       runs the steps it names alone (`connector-on,discover-*`). A question asked before something that cannot be taken back is answered yes.
//       --theme light|dark|oak (or any theme's own name, "compose:walnut:green") opens every start
//       in that theme; --size 900x600 makes the window that many CSS pixels inside once open
//       (session 57: the pictures of a release in the three looks and at the smallest size).
//       <out>/run.md lists the steps, their times and what each found, the questions answered, the
//       messages still shown at the end and the page's errors.
//
//   node scripts/window-run.mjs adopt --work <folder> [--runs 3]
//       A folder of books never opened (<folder>/books, made by the example adopt_time) taken in
//       at the first opening, <runs> times: from the click on "Use this folder", the time to the
//       first book drawn and to the end (session N3 of the audit). See `adopt` below.
//
//   node scripts/window-run.mjs first --work <folder> [--from <libraries>] [--books 200] [--calibre <library>] [--out <folder>] [--keep]
//       The first minute (session 52 of the audit), as on a computer that never had Armarius: an
//       empty data folder each time, three starts. From the made-up library <from>/1000/library
//       (only read), a calibre library and a folder of loose book files of <books> books are made
//       in <out> (by default <work>/first-<date>); each start takes a copy in: the calibre library,
//       proposed because calibre's settings name it (CALIBRE_CONFIG_DIRECTORY, a folder of the
//       run's), then the loose files and an empty folder, chosen in the system's dialog (answered
//       in the page). Each time: the clicks from the first screen to the wall (the folder, “Use
//       this folder”), then to the end (what was taken in, read and closed; the theme, asked in its
//       place), the first book drawn and the end of the taking in after “Use this folder”, a picture
//       at each step; <out>/first.md. An empty folder has nothing to tell: the theme is asked at once.
//       The calibre library has a column of each kind: those that can come in are ticked, and each must
//       be a field after, with as many books. --calibre <library>: a calibre library made otherwise (by
//       calibre itself), copied. More clicks than these, two things asked at once, or a step that never
//       comes, ends the run with the code 1.
//
//   node scripts/window-run.mjs memory --work <folder> [--books 1000] [--runs 3] [--step 150] [--dump 1] [--at <x,y>] [--size 1440x860] [--themes] [--no-sharp] [--gc] [--theme <t>]
//       What the program and its WebView2 processes hold (private working sets: the Task
//       Manager's "Memory" of the group Armarius is their sum) once open, once the whole wall
//       was scrolled to its end a screen at a time, each screen's covers drawn before the next
//       (every cover drawn once, as a person looking through the library), back at its top, and
//       30 s later; by process: the program, WebView2's GPU process, the page's. Written to
//       <work>/memory-<date>.md and .json. On a copy: nothing is written in the library.
//       With --dump, Chromium's own account of each process once open and at the end, by
//       allocator (memory-infra: cc, partition_alloc, blink_gc, gpu, skia…; DUMP_DEPTH=2 or 3 for
//       their parts). --at moves the window to that point of the screen once open, as `drag` does
//       (the covers of a 2× screen are drawn twice as large each way). (Version 0.8.1: 1,560 MB after the wall of 1,846 books, most of it the GPU's
//       cache of covers drawn, which `time` measures only once open.)
//       --step 1500 looks at each screen 1.5 s (session 59's measure: each screen's covers made sharp).
//       The highest the group reached on the way is said too, read about once a second (session 68:
//       the Task Manager looked at while the wall moves says that figure, not the one at rest).
//       --size makes the window that many CSS pixels inside, as `pages` does.
//       --themes looks first at every theme of Settings › Look and every material of the bookcase,
//       one after the other, then comes back to the first and to the wall (session 68: what each
//       leaves behind is held while the wall scrolls).
//       The page's Network domain stays off: on, DevTools keeps the body of every cover loaded in the
//       page's process, which a person's window does not (session 59: it was most of what the page's
//       process seemed to gain since session 46b). --no-sharp: no sharp cover asked (`covers_sharp`
//       answers nothing). --gc: 30 s later, the page's garbage collected (V8's and Blink's), and
//       measured again: what is only garbage not yet collected goes, what something holds stays.
//       --theme, as for `time`: a bookcase's textures weigh in the group too (session W).
//
//   node scripts/window-run.mjs sharp --work <folder> [--books 1000] [--at <x,y>]
//       Sharp covers (session 54): at each size of Settings (the wall's density), then a screen
//       further down, the page left still until its covers are made sharp, every cover in sight is
//       measured: how tall it is drawn, in pixels of the screen, and how tall the picture drawn in
//       it is. Written to <work>/sharp-<date>.md. --at moves the window there first (a 2× screen:
//       at 1× every cover is drawn from its first thumbnail). The density is put back to
//       "medium" at the end.
//
//   node scripts/window-run.mjs drag --work <folder> [--books 1000] [--at <x,y>] [--device pen]
//       A cover, then three books chosen, dragged onto a shelf of the menu's column with the
//       system's own mouse (SendInput: through the system and the window's messages, as a hand's
//       mouse, not the debugging port's), the button held over the shelf a moment: the picture and
//       the shelf marked are checked, then the books on the shelf, and what the page saw of the
//       pointer is written. The shelf "Dragged by the system's mouse" is made in <work>'s library
//       (a copy). --at moves the window to that point of the screen first (another screen, another
//       scale). --device pen: a pen injected as the system's own (InjectSyntheticPointerInput),
//       whose contact the cover pressed captures. The mouse is the computer's own while it runs,
//       some ten seconds: touch nothing. A press is refused where Armarius's window is not under
//       the point.
//
//   node scripts/window-run.mjs guide --work <folder> --lang en|fr|de|es [--only first,calibre,reader,mail,read,folder] [--out <folder>] [--drive L]
//       The gestures the website's guide tells (session 74), each made as its page tells it and
//       checked on the disk, on two dozen books made up for it (readable titles, covers drawn: the
//       pictures are public); its pictures, light and dark, in <out> (default <work>/pictures) and
//       what was found in <work>/guide-<lang>.md. The part `calibre` needs calibre installed (its
//       `calibredb`, with a settings folder of the run's). See scripts/guide.mjs.
//
//   node scripts/window-run.mjs words --url <address of `pnpm dev`> --work <folder> [--from <libraries>] [--langs ar,he] [--only <states>] [--again no] [--pictures ar,he,ja,ru] [--theme <t>] [--ways <file>] [--workers 10]
//       Every language looked at (session 62), in a headless Edge on the browser's stand-in for the
//       Rust side: every control pressed once, each page, menu, dialog and message it opens looked
//       at in each of the 17 languages, at 1,280 by 820 and at 900 by 600. Listed: a text cut where
//       nothing says it, one that runs out of its box, two one over the other, a word cut in two, a
//       string still in English, a {{…}} left bare, a line of Arabic or Hebrew set to the left; and
//       the interface's strings never seen on the way. Before looking, the run finds a made-up fault
//       of each kind, or stops. Without a library in public/dev, one is made from <from>/1000/library,
//       which is only read. The states found are kept in <work>/ways.json (removed to press
//       everything again), so that a run after a correction only looks. Written to <out>/words.md
//       and words.json. See scripts/words.mjs.
//
//   node scripts/window-run.mjs words --work <folder> --from <libraries> [--out <folder>] [--langs ar,he] [--pictures ar,he] [--keep]
//       The same look in the application's own window, on a copy of <from>/1000: each language
//       chosen in Settings › Language, then every page, menu and dialog that changes nothing.
//
//   node scripts/window-run.mjs look --work <folder> [--from <libraries>] [--out <folder>] [--themes light,dark,oak] [--theme-files <a theme's file>,…] [--sizes 1280x820,900x600] [--langs en] [--only <states>] [--keep]
//       The pictures WebKit's are put beside (session 69): the pages, the menus and a book being read,
//       each at that size at one pixel to one, whatever the screen, on a copy of <from>/1000. The same
//       tour as `scripts/webkit-run.mjs look` takes on Linux: a picture has the same name in both.
//
// Common options: --app <Armarius.exe> (default: the one `build` makes), --port N (9232),
// --browser-args "<arguments>" added to WebView2's after the debugging port (to try one),
// --lang <code> (one of src/locales/: en, fr, de, ar, he, ja…) every start in that language, as
// Settings › Language keeps it (session 60, for session 62's run of every language).
//
// Two runs at once on one computer (two sessions): each its own --port, its own --work, and its
// own build, made with `build --identifier <id>` (the single-instance plugin would hand the second
// start to the first window), given by --app.
//
// While it runs, the window must stay on the screen, uncovered: a hidden WebView2 slows its
// frames down. Use nothing else on the computer, as for any measure.
//
// What a run leaves. `pages`, `first`, `look` and `words` (in the window) work on a copy of a made-up
// library, 0.7 GB at 1,000 books, and remove it when they ended well: the folders `library`, `data`
// and `webview` of the run's own folder (of `first`: `sources`, `calibre`, `loose` and `empty`, the
// folders it made and what each start left). The pictures, the tables, the logs and everything else
// stay. With --keep the copy stays. It stays too when the run did not end well (a step that failed, an
// error, a page `look` or `words` did not reach), and the run says where it is, to be looked at. Only
// what the run made in its own folder is ever removed (scripts/run-copy.mjs): a run whose folder is in
// <from>, or that finds a folder of the copy there already, stops before it copies anything.
// `prepare`, `time`, `memory`, `drag`, `sharp`, `adopt` and `guide` remove no library: what they made
// or were given in <work> stays, to be removed when done.

import { spawn, spawnSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, renameSync, rmSync, statSync, writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { basename, dirname, extname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { Assistant, theme } from "./connector-run.mjs";
import { coverSteps } from "./cover-steps.mjs";
import { CAN_COME, calibreBeside, columnsInto, fieldSteps, fieldsToAssistant } from "./fields-steps.mjs";
import { guide } from "./guide.mjs";
import { lifeSteps } from "./life-steps.mjs";
import { servedSteps } from "./served-steps.mjs";
import { lookInWebView2 } from "./look.mjs";
import { providersStandIn } from "./mail-providers-stand-in.mjs";
import { epubDifferences, mailStandIn, unzipped } from "./mail-stand-in.mjs";
import { ownReader } from "./own-reader.mjs";
import { readerSteps } from "./reader-steps.mjs";
import { COPIED_FIRST, runCopy } from "./run-copy.mjs";
import { sourcesStandIn } from "./sources-stand-in.mjs";
import { hardcoverStandIn } from "./hardcover-stand-in.mjs";
import { wordsInBrowser, wordsInWindow } from "./words.mjs";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const TAURI = join(ROOT, "src-tauri");
const IDENTIFIER = "app.armarius.window-run";
const DEFAULT_APP = join(TAURI, "target", "release", "Armarius.exe");
/** The names `pages --theme` takes for the looks a release is seen in (any other is given to the window as it is). */
const THEMES = { light: "light", dark: "dark", oak: "compose:oak:same" };

// ---------------------------------------------------------------- Arguments

function parse(argv) {
  const [command, ...rest] = argv;
  const options = {};
  for (let i = 0; i < rest.length; i++) {
    const name = rest[i];
    if (!name.startsWith("--")) usage(`unexpected "${name}"`);
    const key = name.slice(2);
    if (
      key === "small-covers" ||
      key === "home" ||
      key === "no-sharp" ||
      key === "gc" ||
      key === "text" ||
      key === "only-pages" ||
      key === "keep" ||
      (key === "themes" && (rest[i + 1] ?? "--").startsWith("--"))
    )
      options[key] = true;
    else if (i + 1 < rest.length) options[key] = rest[++i];
    else usage(`${name} needs a value`);
  }
  return { command, options };
}

function usage(why) {
  if (why) console.error(why);
  console.error("usage: node scripts/window-run.mjs build | prepare | time | pages | adopt | first | memory | drag | sharp | guide | words | look  (the head of this file says how)");
  process.exit(2);
}

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

function run(program, args, options = {}) {
  console.log(`> ${[program, ...args].join(" ")}`);
  const out = spawnSync(program, args, {
    stdio: options.capture ? ["ignore", "pipe", "inherit"] : "inherit",
    encoding: "utf8",
    shell: options.shell ?? false,
    cwd: options.cwd ?? ROOT,
    env: { ...process.env, ...options.env },
  });
  if (out.status !== 0) {
    console.error(`${program} failed (${out.status ?? out.error})`);
    process.exit(1);
  }
  return out.stdout;
}

const sizesOf = (options, fallback) => (options.books ?? fallback).split(",").map((n) => Number(n.replace(/[_\s]/g, "")));

const today = () => new Date().toISOString().slice(0, 10);

// ---------------------------------------------------------------- build and prepare

function build(options) {
  const config = join(TAURI, "target", "window-run.tauri.json");
  mkdirSync(dirname(config), { recursive: true });
  writeFileSync(config, JSON.stringify({ identifier: options.identifier ?? IDENTIFIER }));
  // (pnpm is a .cmd on Windows, run through the shell: one line, the path quoted)
  run(`pnpm tauri build --no-bundle --config "${config}"`, [], { shell: true });
  console.log(`built: ${DEFAULT_APP}`);
}

function libraryPlace(work, books) {
  const base = join(resolve(work), String(books));
  return { base, library: join(base, "library"), measure: join(base, "measure"), data: join(base, "measure", "data"), webview: join(base, "webview") };
}

/** What a run that makes a copy only reads: the made-up library, and every one beside it when --from names them. */
const onlyRead = (options, books) => [libraryPlace(options.from ?? options.work, books).base, ...(options.from ? [resolve(options.from)] : [])];

function prepare(options) {
  if (!options.work) usage("--work is needed");
  for (const books of sizesOf(options, "1000,10000,100000")) {
    const place = libraryPlace(options.work, books);
    if (existsSync(join(place.library, "armarius.json"))) {
      console.log(`${books} books: the library is there already (${place.library})`);
    } else {
      mkdirSync(place.base, { recursive: true });
      run(
        "cargo",
        [
          "run",
          "--release",
          "--example",
          "make_library",
          "--",
          place.library,
          String(books),
          ...(options["small-covers"] ? [] : ["--real-covers"]),
          ...(options.words ? ["--words", options.words] : []),
        ],
        { cwd: TAURI },
      );
    }
    const table = run("cargo", ["run", "--release", "--example", "measure", "--", place.library, place.measure, "--only", "fast", "--runs", "5"], { cwd: TAURI, capture: true });
    writeFileSync(join(place.base, `measure-${books}.md`), table);
    console.log(table);
    // the series are not checked on the internet at the opening (a made-up library has thousands)
    const settingsFile = join(place.data, "settings.json");
    const settings = existsSync(settingsFile) ? JSON.parse(readFileSync(settingsFile, "utf8")) : {};
    writeFileSync(settingsFile, JSON.stringify({ ...settings, watchFrequency: "off" }, null, 2));
  }
}

// ---------------------------------------------------------------- The debugging port

/** One connection to the browser of WebView2; pages are reached through their session. */
class Port {
  constructor(url) {
    this.socket = new WebSocket(url);
    this.next = 1;
    this.waiting = new Map();
    this.listeners = [];
    this.opened = new Promise((done, failed) => {
      this.socket.addEventListener("open", () => done());
      this.socket.addEventListener("error", () => failed(new Error(`the debugging port refused ${url}`)));
    });
    this.socket.addEventListener("message", (event) => {
      const message = JSON.parse(event.data);
      if (message.id !== undefined) {
        const waiter = this.waiting.get(message.id);
        this.waiting.delete(message.id);
        if (message.error) waiter?.failed(new Error(`${waiter.method}: ${message.error.message}`));
        else waiter?.done(message.result);
      } else {
        for (const listener of this.listeners) listener(message);
      }
    });
  }

  send(method, params = {}, sessionId) {
    const id = this.next++;
    this.socket.send(JSON.stringify({ id, method, params, ...(sessionId ? { sessionId } : {}) }));
    return new Promise((done, failed) => this.waiting.set(id, { done, failed, method }));
  }

  on(listener) {
    this.listeners.push(listener);
  }

  close() {
    this.socket.close();
  }
}

/** The page of the window, once attached: commands, evaluations and input. */
class Page {
  constructor(port, sessionId) {
    this.port = port;
    this.sessionId = sessionId;
  }

  send(method, params) {
    return this.port.send(method, params, this.sessionId);
  }

  /** Runs `expression` in the page and gives its value (awaited when it is a promise). */
  async eval(expression, timeout = 600_000) {
    const answer = await this.send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true, timeout });
    if (answer.exceptionDetails) throw new Error(`in the page: ${answer.exceptionDetails.exception?.description ?? answer.exceptionDetails.text}`);
    return answer.result.value;
  }

  async click(x, y, modifiers = 0, button = "left") {
    await this.send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y, modifiers });
    await this.send("Input.dispatchMouseEvent", { type: "mousePressed", x, y, modifiers, button, clickCount: 1 });
    await this.send("Input.dispatchMouseEvent", { type: "mouseReleased", x, y, modifiers, button, clickCount: 1 });
  }

  /**
   * The mouse pressed at `from`, moved to `to` in small steps with its button held, and let go
   * there, as a hand drags (the page's own drag, made with the pointer's events: `dragging.ts`).
   * `during` runs before the button is let go, the pointer over `to`.
   */
  async drag(from, to, during = null) {
    const held = { button: "left", buttons: 1 };
    await this.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: from[0], y: from[1] });
    await this.send("Input.dispatchMouseEvent", { type: "mousePressed", x: from[0], y: from[1], clickCount: 1, ...held });
    const steps = 16;
    for (let i = 1; i <= steps; i++) {
      const x = from[0] + ((to[0] - from[0]) * i) / steps;
      const y = from[1] + ((to[1] - from[1]) * i) / steps;
      await this.send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y, ...held });
      await new Promise((done) => setTimeout(done, 16));
    }
    if (during) await during();
    await this.send("Input.dispatchMouseEvent", { type: "mouseReleased", x: to[0], y: to[1], clickCount: 1, ...held });
  }

  /**
   * Clicks the middle of the first element `selector` finds, scrolled into view, and to the middle
   * of the view when something lies over that point (at 900 by 600 the bar of the books chosen
   * covered the cover the Shift+click aimed at); false when there is none.
   */
  /** A window as narrow as a hand has its menu in a bar (EV5): "Menu", or "Search", pressed first for what is behind them. */
  async inHand(selector) {
    if (!/^\.(sidebar|search)\b/.test(selector)) return;
    const entry = selector.startsWith(".sidebar") ? '.sidebar.hand:not(.open) [data-hand="menu"]' : '.sidebar.hand:not(.open, .typing) [data-hand="search"]';
    const at = await this.eval(
      `(() => { const r = document.querySelector(${JSON.stringify(entry)})?.getBoundingClientRect(); return r?.width ? [r.left + r.width / 2, r.top + r.height / 2] : null; })()`,
    );
    if (!at) return;
    await this.click(at[0], at[1]);
    await sleep(300);
  }

  async clickOn(selector, modifiers = 0, button = "left") {
    await this.inHand(selector);
    const at = await this.eval(
      `(() => { const e = document.querySelector(${JSON.stringify(selector)}); if (!e) return null; e.scrollIntoView({ block: "nearest" }); let r = e.getBoundingClientRect(); if (!e.contains(document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2))) { e.scrollIntoView({ block: "center", behavior: "instant" }); r = e.getBoundingClientRect(); } return [r.left + r.width / 2, r.top + r.height / 2]; })()`,
    );
    if (!at) return false;
    await this.click(at[0], at[1], modifiers, button);
    return true;
  }

  async key(key, { modifiers = 0, commands } = {}) {
    const named = { Backspace: [8, "Backspace"], Escape: [27, "Escape"], Enter: [13, "Enter"], PageDown: [34, "PageDown"], ArrowLeft: [37, "ArrowLeft"], ArrowRight: [39, "ArrowRight"] };
    const [code, codeName] = named[key] ?? [key.toUpperCase().charCodeAt(0), /[a-z]/i.test(key) ? `Key${key.toUpperCase()}` : ""];
    const text = named[key] || modifiers ? undefined : key;
    await this.send("Input.dispatchKeyEvent", {
      type: "keyDown",
      key,
      code: codeName,
      windowsVirtualKeyCode: code,
      nativeVirtualKeyCode: code,
      modifiers,
      text,
      unmodifiedText: text,
      ...(commands ? { commands } : {}),
    });
    await this.send("Input.dispatchKeyEvent", { type: "keyUp", key, code: codeName, windowsVirtualKeyCode: code, nativeVirtualKeyCode: code, modifiers });
  }
}

/** The wall's grouping at every start (`--group`), or none. */
let GROUP = null;
/** Where `time` moves the window once open (--at), or null. */
let AT = null;
/** Whether `time` measures only the pages opened and what comes and goes over them (--only-pages). */
let ONLY_PAGES = false;
/** The theme every start opens in (`pages --theme`), or null: the one the data folder's window kept. */
let THEME = null;
/** `memory --no-sharp`: the page asks for no sharp cover (session 59's trial, with them and without). */
let NO_SHARP = false;
/**
 * Whether the page's Network domain is on (the bytes and hosts of `time`). `memory` turns it off:
 * with it on, DevTools keeps the body of every response for `Network.getResponseBody`, every cover
 * the wall loads among them, in the page's own process (partition_alloc's "buffer", some 40 kB a
 * cover, up to some 200 MB), which a person's window, no DevTools attached, does not (session 59).
 */
let NETWORK = true;
/** The language every start opens in (`--lang`, one of src/locales/), or null: the one the window kept, else the system's. */
let LANG = null;
/** The version being run (`tauri.conf.json`), marked as seen before the page reads it. */
const VERSION = JSON.parse(readFileSync(join(ROOT, "src-tauri", "tauri.conf.json"), "utf8")).version ?? null;

/** What the page is given before its own script runs: marks of what is drawn, and helpers. */
function probe(group, theme, lang, version, noSharp) {
  /* global window, document, requestAnimationFrame */
  const W = (window.__windowRun = { marks: {}, longTasks: [], longFrames: [], keys: [], echoes: [] });
  // every start opens on the wall: the window remembers the table from one opening to the next,
  // and a run stopped while on the table would leave it there
  window.localStorage.removeItem("armarius.library.view");
  // grouped as asked, or not grouped (the window remembers its grouping too)
  if (group) window.localStorage.setItem("armarius.library.group", group);
  else window.localStorage.removeItem("armarius.library.group");
  // the theme asked for the run (`pages --theme`), before the page reads it
  if (theme) window.localStorage.setItem("armarius.theme", theme);
  // and the language asked (`--lang`), as Settings › Language keeps it
  if (lang) window.localStorage.setItem("armarius.language", lang);
  // this version already seen: a run's fresh WebView2 folder beside a library would otherwise
  // count as an update, and "What is new" would open over the wall (`whatIsNew.ts`)
  if (version) window.localStorage.setItem("armarius.version.seen", version);
  // no sharp cover asked (`memory --no-sharp`): `covers_sharp` answers nothing, as in a window that
  // makes none. Wrapped once Tauri's own script has set its bridge, before the page's script runs
  if (noSharp) {
    const wrap = () => {
      const bridge = window.__TAURI_INTERNALS__;
      if (!bridge?.invoke) return void setTimeout(wrap, 0);
      const invoke = bridge.invoke.bind(bridge);
      bridge.invoke = (command, args, options) => (command === "covers_sharp" ? Promise.resolve([]) : invoke(command, args, options));
    };
    wrap();
  }
  /** In a frame's callback: the moment that frame has been drawn (the task after its painting). */
  const drawnNow = () =>
    new Promise((done) => {
      const channel = new MessageChannel();
      channel.port1.onmessage = () => done(performance.now());
      channel.port2.postMessage(0);
    });
  // (what a wait that fails says: where the last clicks fell, whether the window lost the keyboard
  // since, which closes a menu, and what is written)
  const did = [];
  const noted = (what) => did.push(`${Math.round(performance.now())} ${what}`) > 12 && did.shift();
  const short = (e) => `${e?.tagName?.toLowerCase()}.${e?.className?.baseVal ?? e?.className} "${(e?.textContent ?? "").trim().slice(0, 40)}"`;
  window.addEventListener("click", (e) => noted(`click on ${short(e.target)}`), true);
  window.addEventListener("blur", (e) => e.target === window && noted("the window lost the keyboard"), true);
  window.addEventListener("focus", (e) => e.target === window && noted("the window has the keyboard"), true);
  W.lately = () =>
    `now ${Math.round(performance.now())}; ${did.join("; ")}; open: ${[...document.querySelectorAll('[role="dialog"], [role="menu"], main h1')].map((e) => short(e)).join(", ")}; written: ${[
      ...document.querySelectorAll('[role="alert"], [role="status"]'),
    ]
      .map((e) => e.textContent.trim())
      .filter(Boolean)
      .join(" | ")
      .slice(0, 300)}`;
  /** Waits for `test` to hold in a frame, and gives the moment that frame was drawn. */
  W.drawnWhen = (test, timeout = 120_000) =>
    new Promise((done, failed) => {
      const started = performance.now();
      const frame = () => {
        let held;
        try {
          held = test();
        } catch {
          held = false;
        }
        if (held) drawnNow().then(done);
        else if (performance.now() - started > timeout) failed(new Error(`not drawn in time: ${String(test).slice(0, 200)}; ${W.lately()}`));
        else requestAnimationFrame(frame);
      };
      requestAnimationFrame(frame);
    });
  try {
    new PerformanceObserver((list) => list.getEntries().forEach((e) => W.longTasks.push([e.startTime, e.duration]))).observe({ type: "longtask", buffered: true });
  } catch {
    W.noLongTasks = true;
  }
  // a frame drawn over 50 ms after the page first needed it (a "long animation frame"). Its length
  // is the page's work (scripts, style, layout) and its wait for the screen to take a frame: when
  // the screen is slow to take frames, the page waits with nothing to do, and the frame is long all
  // the same. So each is kept with the page's own work in it: its scripts, and its drawing from
  // `renderStart` on (requestAnimationFrame, style, layout, painting's preparation).
  try {
    new PerformanceObserver((list) =>
      list.getEntries().forEach((e) => {
        const render = e.renderStart ? e.startTime + e.duration - e.renderStart : 0;
        const scripts = (e.scripts ?? []).reduce((sum, script) => sum + script.duration, 0);
        W.longFrames.push([e.startTime, e.duration, render, scripts + render]);
      }),
    ).observe({
      type: "long-animation-frame",
      buffered: true,
    });
  } catch {
    W.noLongFrames = true;
  }
  /** The covers of the wall on the screen. */
  W.coversOnScreen = () => {
    const scroller = document.querySelector("main.content");
    if (!scroller) return [];
    const box = scroller.getBoundingClientRect();
    return [...document.querySelectorAll(".cover-grid .book-card .cover img")].filter((img) => {
      const r = img.getBoundingClientRect();
      return r.width > 0 && r.bottom > box.top && r.top < box.bottom;
    });
  };
  W.drawnWhen(() => document.querySelector("header.page-head")).then((t) => (W.marks.head = t));
  // (and whether those covers were the home page's: a start that opens on it must not draw the wall first)
  W.drawnWhen(() => W.coversOnScreen().some((img) => img.complete && img.naturalWidth > 0)).then((t) => {
    W.marks.firstCover = t;
    W.marks.firstOnHome = !!document.querySelector(".home-shelves");
  });
  W.drawnWhen(() => {
    const covers = W.coversOnScreen();
    W.marks.coversCount = covers.length;
    return covers.length > 0 && covers.every((img) => img.complete);
  }).then((t) => (W.marks.covers = t));
  // the keys typed, and each one's letter shown in the box
  document.addEventListener(
    "keydown",
    (e) => {
      W.keys.push(e.timeStamp);
      const input = e.target;
      if (input?.tagName === "INPUT" && e.key.length === 1 && !e.ctrlKey && !e.altKey && !e.metaKey) {
        const at = e.timeStamp;
        const expected = input.value + e.key;
        const echoes = W.echoes;
        W.drawnWhen(() => input.value === expected, 10_000).then(
          (t) => echoes.push(t - at),
          () => echoes.push(Infinity),
        );
      }
    },
    true,
  );
  document.addEventListener("click", (e) => (W.lastClick = e.timeStamp), true);
  // a window hidden or minimized draws no frame: a start where it happened is not kept
  W.hidden = document.hidden;
  document.addEventListener("visibilitychange", () => (W.hidden ||= document.hidden));
  /** The frames drawn while `W.recording` holds: their times. */
  W.record = () => {
    W.frames = [];
    W.recording = true;
    const frame = (t) => {
      W.frames.push(t);
      if (W.recording) requestAnimationFrame(frame);
    };
    requestAnimationFrame(frame);
  };
  W.stop = () => {
    W.recording = false;
    const gaps = W.frames.slice(1).map((t, i) => t - W.frames[i]);
    return gaps;
  };
}

/** Starts the application and attaches to its page before the page's own script runs. */
/** The application started last, stopped if the run ends on a failure. */
let running = null;
/** Arguments added to WebView2's, after the debugging port (`--browser-args`, to try one). */
let BROWSER_ARGS = "";
process.on("exit", () => running && spawnSync("taskkill", ["/PID", String(running.pid), "/T", "/F"], { stdio: "ignore" }));

async function start(app, place, port) {
  const started = Date.now();
  const child = spawn(app, [], {
    env: {
      ...process.env,
      ...place.env,
      ARMARIUS_DATA_DIR: place.data,
      WEBVIEW2_USER_DATA_FOLDER: place.webview,
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: [`--remote-debugging-port=${port}`, BROWSER_ARGS, place.args].filter(Boolean).join(" "),
    },
    stdio: "ignore",
  });
  running = child;
  let exited = null;
  child.on("exit", (code) => (exited = code ?? "killed"));
  let version = null;
  while (!version) {
    if (exited !== null) throw new Error(`Armarius stopped at once (${exited}): is another one running with the identifier ${IDENTIFIER}?`);
    if (Date.now() - started > 60_000) throw new Error(`no debugging port on ${port} after a minute: WebView2 did not take WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`);
    try {
      version = await (await fetch(`http://127.0.0.1:${port}/json/version`)).json();
    } catch {
      await sleep(5);
    }
  }
  const portOpened = Date.now();
  const browser = new Port(version.webSocketDebuggerUrl);
  await browser.opened;
  const network = new Map();
  const outside = new Set();
  const errors = [];
  const attached = new Promise((done) => {
    browser.on(async (message) => {
      if (message.method === "Target.attachedToTarget" && message.params.targetInfo.type === "page") {
        const page = new Page(browser, message.params.sessionId);
        const url = message.params.targetInfo.url;
        // sent at once, in this order: the page navigates some 100 ms after it is attached, and
        // the probe must be there before (it is only given to a page whose Page domain is on)
        await Promise.all([
          page.send("Page.enable"),
          page.send("Page.addScriptToEvaluateOnNewDocument", {
            source: `(${probe.toString()})(${JSON.stringify(GROUP)}, ${JSON.stringify(THEME)}, ${JSON.stringify(LANG)}, ${JSON.stringify(VERSION)}, ${NO_SHARP})`,
          }),
          NETWORK ? page.send("Network.enable") : null,
          page.send("Runtime.enable"),
          page.send("Emulation.setFocusEmulationEnabled", { enabled: true }),
          page.send("Runtime.runIfWaitingForDebugger"),
        ]);
        await page.send("Page.bringToFront").catch(() => {});
        done({ page, lateUrl: url.startsWith("http") ? url : null, targetId: message.params.targetInfo.targetId });
      }
      const p = message.params ?? {};
      if (message.method === "Network.requestWillBeSent") {
        network.set(p.requestId, { url: p.request.url, bytes: 0 });
        const host = new URL(p.request.url).hostname;
        if (!/(^|\.)localhost$/.test(host) && !p.request.url.startsWith("data:") && !p.request.url.startsWith("blob:")) outside.add(host);
      } else if (message.method === "Network.dataReceived" && network.has(p.requestId)) {
        network.get(p.requestId).bytes += p.dataLength;
      } else if (message.method === "Network.loadingFinished" && network.has(p.requestId)) {
        const request = network.get(p.requestId);
        request.encoded = p.encodedDataLength;
        request.done = true;
      } else if (message.method === "Runtime.exceptionThrown") {
        errors.push(p.exceptionDetails?.exception?.description ?? p.exceptionDetails?.text);
      } else if (message.method === "Runtime.consoleAPICalled" && p.type === "error") {
        errors.push(p.args?.map((a) => a.value ?? a.description).join(" "));
      }
    });
  });
  await browser.send("Target.setAutoAttach", { autoAttach: true, waitForDebuggerOnStart: true, flatten: true });
  const { page, lateUrl, targetId } = await attached;
  return { child, browser, page, port, targetId, started, portOpened, network, outside, errors, lateUrl, exited: () => exited };
}

/** Waits until the page holds the application, not the blank page WebView2 begins with. */
async function untilLoaded(page) {
  for (let i = 0; i < 6000; i++) {
    const href = await page.eval(`location.href`).catch(() => "");
    if (href.startsWith("http")) return;
    await sleep(10);
  }
  throw new Error("the page never loaded the application");
}

async function stop(session) {
  session.browser.close();
  session.shots?.port?.close();
  const pid = session.child.pid;
  // as the window's close button does (WM_CLOSE), then by force
  spawnSync("taskkill", ["/PID", String(pid)], { stdio: "ignore" });
  for (let i = 0; i < 150 && session.exited() === null; i++) await sleep(100);
  if (session.exited() === null) spawnSync("taskkill", ["/PID", String(pid), "/T", "/F"], { stdio: "ignore" });
  for (let i = 0; i < 50 && session.exited() === null; i++) await sleep(100);
  await sleep(1500);
}

/** The private working set of the program and of every process under it (WebView2's), in bytes. */
function memoryOf(pid) {
  const script = `
$all = Get-CimInstance Win32_Process | Select-Object ProcessId,ParentProcessId,Name,CommandLine
$perf = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process | Select-Object IDProcess,WorkingSetPrivate
@{ all = $all; perf = $perf } | ConvertTo-Json -Depth 3 -Compress`;
  const out = spawnSync("powershell", ["-NoProfile", "-Command", script], { encoding: "utf8", maxBuffer: 64 * 1024 * 1024 });
  const { all, perf } = JSON.parse(out.stdout);
  const tree = new Set([pid]);
  for (let grew = true; grew;) {
    grew = false;
    for (const p of all) if (tree.has(p.ParentProcessId) && !tree.has(p.ProcessId)) grew = tree.add(p.ProcessId) && true;
  }
  const own = new Map(perf.map((p) => [p.IDProcess, Number(p.WorkingSetPrivate)]));
  const line = new Map(all.map((p) => [p.ProcessId, p.CommandLine ?? ""]));
  let program = 0;
  let webview = 0;
  // WebView2's processes by kind: browser (no --type), renderer (the page), gpu-process, utility…
  const kinds = {};
  for (const id of tree) {
    const bytes = own.get(id) ?? 0;
    if (id === pid) program += bytes;
    else {
      webview += bytes;
      const kind = /--type=([\w-]+)/.exec(line.get(id))?.[1] ?? "browser";
      kinds[kind] = (kinds[kind] ?? 0) + bytes;
    }
  }
  return { program, webview, kinds, processes: tree.size, ids: [...tree] };
}

/** Reads what the group holds about once a second until told to stop; gives the highest, by process kind. */
function watchMemory({ ids }, pid) {
  const script = `
$ids = @(${ids.join(",")})
while ($true) {
  $m = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process | Where-Object { $ids -contains $_.IDProcess } | ForEach-Object { "$($_.IDProcess):$($_.WorkingSetPrivate)" }
  $m -join " "
  Start-Sleep -Milliseconds 400
}`;
  const child = spawn("powershell", ["-NoProfile", "-Command", script], { stdio: ["ignore", "pipe", "ignore"] });
  let said = "";
  child.stdout.on("data", (d) => (said += d));
  return () => {
    child.kill();
    const reads = said
      .split(/\r?\n/)
      .slice(0, -1)
      .map((line) => line.split(" ").map((x) => x.split(":").map(Number)))
      .map((each) => ({
        all: each.reduce((sum, [, bytes]) => sum + bytes, 0),
        program: each.find(([id]) => id === pid)?.[1] ?? 0,
        largest: Math.max(...each.filter(([id]) => id !== pid).map(([, bytes]) => bytes)),
      }));
    return { reads: reads.length, highest: reads.reduce((a, b) => (b.all > a.all ? b : a), { all: 0, program: 0, largest: 0 }) };
  };
}

// ---------------------------------------------------------------- One timed start

const W = "window.__windowRun";

/** The text under the page's title, which says what the list shows. */
const HEAD_TEXT = `document.querySelector("header.page-head p[aria-live]")?.textContent ?? ""`;

/** The line under a page's title, once the text of the books was searched for `query`: how many hold it. */
const TEXT_SAID = (query) => `!document.querySelector(".text-books[data-awaited]") && (${HEAD_TEXT}).includes(${JSON.stringify(query)}) && document.querySelector(".text-books .text-place")`;

/**
 * A word of six letters or more, all of them a to z, from the middle of a book's text: the files of
 * the library are read by the run, not asked of the program. Null when the library has no text.
 */
function wordOfTheText(library) {
  for (const file of epubsOf(library)) {
    // (a library made without text has files of a few bytes, which are no EPUB)
    if (statSync(file).size < 1000) continue;
    const words = textOf(file).split(/[^\p{L}\p{M}\p{N}]+/u);
    const word = words.slice(words.length >> 1).find((w) => /^[a-z]{6,}$/.test(w));
    if (words.length > 5000 && word) return word;
  }
  return null;
}

/** Every EPUB of a library's folder, one after the other. */
function* epubsOf(folder) {
  for (const entry of readdirSync(folder, { withFileTypes: true })) {
    if (entry.isDirectory() && !entry.name.startsWith(".")) yield* epubsOf(join(folder, entry.name));
    else if (/(?<!\.kepub)\.epub$/i.test(entry.name)) yield join(folder, entry.name);
  }
}

/** The text of an EPUB's chapters, tags left out, in its files' order. */
function textOf(file) {
  let text = "";
  for (const [name, bytes] of unzipped(readFileSync(file))) if (/\.x?html?$/i.test(name)) text += ` ${bytes.toString("utf8").replace(/<head[\s\S]*?<\/head>|<[^>]*>/g, " ")}`;
  return text;
}

async function typeAndWait(page, query, before, gap) {
  await page.eval(`(${W}.keys = [], ${W}.echoes = [], 0)`);
  // (session 43: watched from before the first key, so that the wait after the last key is not counted)
  await page.eval(
    `(${W}.wordDrawn = ${W}.drawnWhen(() => document.querySelector(".search input")?.value === ${JSON.stringify(query)} && !document.querySelector("[data-awaited]") && (${HEAD_TEXT}) !== ${JSON.stringify(before)} && (${HEAD_TEXT}).includes(${JSON.stringify(query)})), 0)`,
  );
  for (const letter of query) {
    await page.key(letter);
    if (gap) await sleep(gap);
  }
  // the list for the whole word: no list awaited, and the line under the title changed
  const drawn = await page.eval(`${W}.wordDrawn`);
  await sleep(300);
  const { keys, echoes } = await page.eval(`({ keys: ${W}.keys, echoes: ${W}.echoes })`);
  return { drawn: drawn - keys[keys.length - 1], fromFirst: drawn - keys[0], echoWorst: Math.max(...echoes) };
}

async function clearSearch(page, before) {
  await page.clickOn(".search input");
  await page.key("a", { modifiers: 2, commands: ["selectAll"] });
  await page.key("Backspace");
  await page.eval(`${W}.drawnWhen(() => !document.querySelector("[data-awaited]") && (${HEAD_TEXT}) === ${JSON.stringify(before)})`);
  await sleep(500);
}

/**
 * Scrolls the page down by `distance` pixels at `speed` pixels a second; the frames' intervals.
 * With `trace`, the scroll is traced (see `tracer`).
 */
async function scrollDown(page, distance, speed, trace = null) {
  await page.eval(`(document.querySelector("main.content").scrollTop = 0, 0)`);
  await sleep(800);
  const at = await page.eval(`(() => { const r = document.querySelector("main.content").getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height * 0.6]; })()`);
  const [tasksBefore, framesBefore] = await page.eval(`[${W}.longTasks.length, ${W}.longFrames.length]`);
  const tracing = trace ? await trace.begin() : null;
  await page.eval(`(${W}.record(), 0)`);
  await page.send("Input.synthesizeScrollGesture", { x: at[0], y: at[1], yDistance: -distance, speed, gestureSourceType: "mouse", preventFling: true });
  await sleep(300);
  const gaps = await page.eval(`${W}.stop()`);
  if (tracing) await trace.end(tracing);
  const reached = await page.eval(`document.querySelector("main.content").scrollTop`);
  const tasks = await page.eval(`${W}.longTasks.slice(${tasksBefore})`);
  const frames = await page.eval(`${W}.longFrames.slice(${framesBefore})`);
  // the page's own work in each long frame: its scripts and its drawing, or the long tasks run in
  // it if they took longer (work that is not a script: a garbage collection, a decoding)
  const workOf = ([start, length, , work]) => {
    const inFrame = tasks.filter(([at, taskLength]) => at < start + length && at + taskLength > start).reduce((sum, [, taskLength]) => sum + taskLength, 0);
    return Math.max(work ?? 0, inFrame);
  };
  const work = frames.map(workOf);
  return {
    gaps,
    reached,
    longTasks: tasks.length,
    longestTask: Math.max(0, ...tasks.map(([, length]) => length)),
    longFrames: frames.length,
    longestLongFrame: Math.max(0, ...frames.map(([, length]) => length)),
    workFrames: work.filter((w) => w > 50).length,
    longestWork: Math.max(0, ...work),
  };
}

/**
 * A trace of what every process of WebView2 did (the page, the GPU's, the browser's), saved as a
 * file DevTools' performance panel opens ("Load profile"): `begin` before, `end` after.
 */
function tracer(browser, folder, name) {
  return {
    async begin() {
      const events = [];
      let complete;
      const done = new Promise((resolved) => (complete = resolved));
      browser.on((message) => {
        if (message.method === "Tracing.dataCollected") events.push(...message.params.value);
        else if (message.method === "Tracing.tracingComplete") complete();
      });
      const categories = [
        "devtools.timeline",
        "disabled-by-default-devtools.timeline",
        "disabled-by-default-devtools.timeline.frame",
        "v8.execute",
        "blink.user_timing",
        "toplevel",
        "latencyInfo",
        "input",
        "benchmark",
        "cc",
        "gpu",
        "viz",
      ];
      await browser.send("Tracing.start", { transferMode: "ReportEvents", traceConfig: { includedCategories: categories } });
      return { events, done };
    },
    async end({ events, done }) {
      await browser.send("Tracing.end");
      await done;
      mkdirSync(folder, { recursive: true });
      const file = join(folder, `${name}.json`);
      writeFileSync(file, JSON.stringify({ traceEvents: events }));
      console.log(`\n  trace: ${file}`);
    },
  };
}

function framesOf(gaps, refresh) {
  // a frame that missed the screen's refresh: an interval longer than one refresh and a half
  const long = gaps.filter((g) => g > refresh * 1.5);
  const missed = long.reduce((n, g) => n + Math.round(g / refresh) - 1, 0);
  // and one longer than a refresh of a screen at 60 Hz, whatever this screen's
  const over16 = gaps.filter((g) => g > 1000 / 60 + 1).length;
  return { frames: gaps.length, long: long.length, missed, over16, longest: Math.max(0, ...gaps) };
}

/**
 * Opens three books in the reader, as if they were being read (the books added last, at a place
 * each): the next start opens on the home page. Through the page's own commands, in the data
 * folder the run was given.
 */
async function openThreeBooks(page) {
  const opened = await page.eval(`(async () => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    const bytes = await invoke("library_ask", { question: { query: "", filters: {}, order: "added", descending: true, relevance: false } });
    const ids = Array.from(new Uint32Array(bytes, 12, 3));
    const books = await invoke("library_lines", { ids });
    const tabs = books.map((b) => b.uuid).filter(Boolean);
    await invoke("reading_save_tabs", { tabs, active: null });
    for (const [i, uuid] of tabs.entries()) await invoke("reading_save_place", { book: uuid, place: { format: "EPUB", fraction: 0.2 * (i + 1), at: "" } });
    return tabs.length;
  })()`);
  if (opened !== 3) throw new Error(`three books could not be opened in the reader (${opened})`);
}

/** The index of the library's text made whole, as the button of its page asks it. */
async function indexTheText(page) {
  const made = await page.eval(`(async () => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    if (!(await invoke("text_index")).on) await invoke("set_text_index", { on: true });
    for (;;) {
      const index = await invoke("text_index");
      if (index.state === "ready") return index;
      await new Promise((done) => setTimeout(done, 500));
    }
  })()`);
  console.log(`  the text's index: ${made.done} books, ${(made.bytes / 1e6).toFixed(1)} MB`);
}

/**
 * A page opened from the menu, and a book's page opened from its cover then left by Escape, to what
 * each shows drawn (session 56: the focus moved and the movement make nothing wait); then what comes
 * and goes over the page (lot H of the design audit). With each, the frames of the half second after
 * it, while what moves moves: those that missed the screen's refresh, and the longest; `rest`: when
 * nothing of a book's page moves any more.
 */
async function pagesOpened(page, out) {
  out.moves = {};
  const opened = async (press, drawn, name = null) => {
    await page.eval(`(${W}.lastClick = 0, ${W}.keys.length = 0, 0)`);
    await press();
    // (the frames are counted from the one that shows it: the work before it is in its own time)
    const when = await page.eval(
      `${W}.drawnWhen(() => ${drawn}).then((t) => (${W}.record(), (${W}.rest = ${W}.drawnWhen(() => !document.querySelector(".book-layer")?.getAnimations({ subtree: true }).length)), t))`,
    );
    const from = await page.eval(`${W}.lastClick || ${W}.keys[0]`);
    await sleep(500);
    const rest = await page.eval(`${W}.rest`);
    const { long, longest } = framesOf(await page.eval(`${W}.stop()`), out.refresh);
    await sleep(300);
    if (name) (out.moves[name] ??= []).push({ drawn: when - from, rest: rest - from, long, longest });
    return when - from;
  };
  // (the menu's entries by their sign; a build before session 56, by their place: home, library, series)
  await page.eval(
    `(["home", "library", "series"].forEach((name, at) => { const e = document.querySelector('.sidebar [data-page="' + name + '"]') ?? document.querySelectorAll(".sidebar .nav-item")[at]; e?.setAttribute("data-run-page", name); }), 0)`,
  );
  out.pageSeries = await opened(() => page.clickOn('[data-run-page="series"]'), `document.querySelector("main.content .group-grid .series-card .series-name")`);
  out.pageLibrary = await opened(() => page.clickOn('[data-run-page="library"]'), `${W}.coversOnScreen().some((img) => img.complete && img.naturalWidth > 0)`);
  // the first cover (the figure followed since session 56), then four others of the first screen
  const covers = await page.eval(`[...document.querySelectorAll(".cover-grid .book-card")].slice(0, 5).map((card) => card.dataset.book)`);
  for (const [at, id] of covers.entries()) {
    const there = await opened(() => page.clickOn(`[data-book="${id}"] .cover`), `document.querySelector(".book-layer h1")`, at ? "book" : "firstBook");
    const left = await opened(() => page.key("Escape"), `!document.querySelector(".book-layer") && document.querySelector('.cover-grid [data-book="${id}"]')`, "bookLeft");
    if (!at) [out.bookPage, out.bookLeft] = [there, left];
  }
  // the bar of the books chosen, the dialog that edits them (E) and its veil, the message that says
  // the book marked read: each come, then gone (what fades away is no longer one of them); the
  // book is marked as it was by Ctrl+Z
  const gone = (what) => `![...document.querySelectorAll('${what}')].some((e) => !e.closest(".leaving"))`;
  const id = await page.eval(`[...document.querySelectorAll(".cover-grid .book-card")].find((card) => !card.querySelector(".read-mark"))?.dataset.book`);
  await opened(() => page.clickOn(`[data-book="${id}"] .cover`, 2), `document.querySelector(".selection-bar")`, "bar");
  await opened(() => page.key("e"), `document.querySelector('.veil [role="dialog"]')`, "dialog");
  await opened(() => page.key("Escape"), gone('.veil [role="dialog"]'), "dialogGone");
  await page.eval(`(document.querySelectorAll(".said-place > .toast > .toast-close").forEach((cross) => cross.click()), 0)`);
  await sleep(500);
  await page.eval(`([...document.querySelectorAll(".selection-bar button.secondary:not(.danger)")].find((b) => !b.title).dataset.runRead = "", 0)`);
  await opened(() => page.clickOn("[data-run-read]"), `document.querySelector(".said-place > .toast")`, "message");
  await opened(() => page.key("Escape"), gone(".selection-bar"), "barGone");
  await page.key("z", { modifiers: 2 });
  await page.eval(`${W}.drawnWhen(() => !document.querySelector('[data-book="${id}"] .read-mark'))`);
  await sleep(1000);
  await opened(() => page.clickOn(".said-place > .toast > .toast-close"), gone(".said-place > .toast"), "messageGone");
}

/**
 * `trace`: { folder, name }, to trace the wall's scroll. `home`: the start opens on the home page,
 * and only it is timed. `inText`: a word of the books' text, looked for on the page "In the text".
 */
async function timedStart(app, place, port, trace = null, home = false, inText = null) {
  const s = await start(app, place, port);
  const { page } = s;
  await untilLoaded(page);
  if (s.lateUrl || !(await page.eval(`!!window.__windowRun`))) throw new Error(`the page began before the probe was given to it (${s.lateUrl ?? "attached too late"}): its start cannot be timed`);
  const out = { portAfter: s.portOpened - s.started };
  // the start: the page's marks, in the page's own clock, from the program's start
  const marks = await page.eval(`${W}.drawnWhen(() => ${W}.marks.head && ${W}.marks.covers && ${W}.marks.firstCover).then(() => ({ origin: performance.timeOrigin, ...${W}.marks }))`);
  const since = (t) => marks.origin + t - s.started;
  out.pageBegins = marks.origin - s.started;
  out.head = since(marks.head);
  out.firstCover = since(marks.firstCover);
  out.covers = since(marks.covers);
  out.coversCount = marks.coversCount;
  // what the window was sent until every cover of the first screen was drawn
  await sleep(2000);
  const sent = { commands: 0, library: 0, files: 0, thumbs: 0, other: 0, requests: 0 };
  for (const r of s.network.values()) {
    const bytes = Math.max(r.bytes, r.encoded ?? 0);
    const url = new URL(r.url);
    sent.requests++;
    if (url.hostname === "ipc.localhost") {
      sent.commands += bytes;
      if (url.pathname === "/get_library") sent.library = Math.max(sent.library, bytes);
    } else if (url.hostname === "tauri.localhost") sent.files += bytes;
    else if (url.hostname === "asset.localhost") sent.thumbs += bytes;
    else sent.other += bytes;
  }
  out.sent = sent;
  // the library: asked, answered to its last byte, then shown (the first cover drawn: since
  // version 0.7 the page's head comes before the library), in the page's own timings (the port says nothing of a command's answer before it has come whole)
  const asked = await page.eval(`performance.getEntriesByType("resource").filter((e) => e.name.includes("ipc.localhost/get_library")).map((e) => [e.startTime, e.responseEnd])[0] ?? null`);
  if (asked) {
    out.libraryAsked = marks.origin + asked[0] - s.started;
    out.libraryAnswer = asked[1] - asked[0];
    out.libraryShown = marks.firstCover - asked[1];
  }
  out.outside = [...s.outside];
  if (AT) await onScreen(s, page, AT);
  // the memory, once open and quiet
  await sleep(3000);
  const memory = memoryOf(s.child.pid);
  await page.send("Performance.enable");
  const metrics = Object.fromEntries((await page.send("Performance.getMetrics")).metrics.map((m) => [m.name, m.value]));
  out.memory = { ...memory, jsHeap: metrics.JSHeapUsedSize };
  // the screen's own refresh, measured while nothing happens
  await page.eval(`(${W}.record(), 0)`);
  await sleep(1500);
  const idle = (await page.eval(`${W}.stop()`)).sort((a, b) => a - b);
  out.refresh = idle[Math.floor(idle.length / 2)];
  // the screen the window is on, and the GPU that draws it: a scroll's frames depend on them, and
  // starts on different screens are not to be compared (a computer's own screen at 120 Hz, drawn
  // by one GPU, and a screen plugged in, drawn by the other, do not take frames alike)
  const [dpr, width, height] = await page.eval(`[devicePixelRatio, screen.width, screen.height]`);
  const gpu = await s.browser.send("SystemInfo.getInfo").then(
    (info) => info.gpu?.auxAttributes?.glRenderer ?? info.gpu?.devices?.[0]?.deviceString ?? "?",
    () => "?",
  );
  out.screen = { refresh: out.refresh, dpr, width, height, gpu };
  if (home) {
    if (!marks.firstOnHome || !(await page.eval(`!!document.querySelector(".home-shelves")`))) throw new Error("Armarius did not open on its home page, or drew the wall before it");
    out.homeRows = await page.eval(`document.querySelectorAll(".home-row").length`);
    out.errors = s.errors;
    out.hidden = await page.eval(`${W}.hidden`);
    await stop(s);
    return out;
  }

  if (ONLY_PAGES) {
    await pagesOpened(page, out);
    out.errors = s.errors;
    out.hidden = await page.eval(`${W}.hidden`);
    await stop(s);
    return out;
  }

  // a word of a title on the screen, of six letters or more; its first letter
  const word = await page.eval(`(() => {
    for (const title of document.querySelectorAll(".cover-grid .book-title")) {
      const w = title.textContent.toLowerCase().split(/\\s+/).find((w) => /^[a-z]{6,}$/.test(w));
      if (w) return w;
    }
    return null;
  })()`);
  if (!word) throw new Error("no word of six letters in the titles on the screen");
  out.word = word;
  const before = await page.eval(HEAD_TEXT);
  await page.clickOn(".search input");
  await sleep(300);
  out.letter = await typeAndWait(page, word[0], before, 0);
  await clearSearch(page, before);
  await page.clickOn(".search input");
  await sleep(300);
  out.typed = await typeAndWait(page, word, before, 150);
  await clearSearch(page, before);

  // a book marked read: a cover of the first rows not read, chosen, then "Mark as read"
  const id = await page.eval(
    `(() => { const card = [...document.querySelectorAll(".cover-grid .book-card")].find((c) => !c.querySelector(".read-mark")); return card ? card.dataset.book : null; })()`,
  );
  await page.clickOn(`[data-book="${id}"] .cover`, 2);
  await page.eval(`${W}.drawnWhen(() => document.querySelector(".selection-bar"))`);
  await sleep(500);
  const marked = async (read) => {
    const long = await page.eval(`${W}.longTasks.length`);
    // "Mark as read": the bar's first plain button with no title ("Edit…", first since session 34,
    // and "⋯" have one); "Mark as unread", in the bar's "⋯" since session 38
    if (read) {
      await page.eval(
        `(() => { const plain = [...document.querySelectorAll(".selection-bar button.secondary:not(.danger)")].filter((b) => !b.title); document.querySelector("[data-run-read]")?.removeAttribute("data-run-read"); plain[0].dataset.runRead = ""; return 0; })()`,
      );
      await page.clickOn("[data-run-read]");
    } else {
      await page.clickOn(".selection-bar button[aria-haspopup='menu'][title]");
      await page.eval(`${W}.drawnWhen(() => document.querySelector('.context-menu [data-key="markUnread"]'))`);
      // (the menu finds its place once it is drawn: clicked 35 ms after it was asked, its entry was no
      // longer where it had been read, and "Edit…" was pressed instead)
      await sleep(400);
      await page.clickOn('.context-menu [data-key="markUnread"]');
    }
    const drawn = await page.eval(`${W}.drawnWhen(() => ${read ? "" : "!"}document.querySelector('[data-book="${id}"] .read-mark'))`);
    await sleep(2000);
    const { click, tasks } = await page.eval(`({ click: ${W}.lastClick, tasks: ${W}.longTasks.slice(${long}) })`);
    const busyUntil = Math.max(drawn, ...tasks.map(([at, length]) => at + length));
    return { drawn: drawn - click, busy: busyUntil - click, longTasks: tasks.length, longest: Math.max(0, ...tasks.map(([, length]) => length)) };
  };
  out.markRead = await marked(true);
  out.markUnread = await marked(false);
  await page.key("Escape");
  await sleep(800);

  // the wall scrolled, then the table
  const distance = 20_000;
  const speed = 4_000;
  const wall = await scrollDown(page, distance, speed, trace && tracer(s.browser, trace.folder, trace.name));
  out.wallScroll = { ...framesOf(wall.gaps, out.refresh), ...wall, gaps: undefined };
  await page.eval(`(${W}.lastClick = 0, 0)`);
  await page.clickOn(`.head-actions [role="radiogroup"] button:nth-of-type(2)`);
  const tableDrawn = await page.eval(`${W}.drawnWhen(() => document.querySelector(".book-table .book-table-row"))`);
  out.tableShown = tableDrawn - (await page.eval(`${W}.lastClick`));
  await sleep(1000);
  const table = await scrollDown(page, distance, speed);
  out.tableScroll = { ...framesOf(table.gaps, out.refresh), ...table, gaps: undefined };
  await page.clickOn(`.head-actions [role="radiogroup"] button:nth-of-type(1)`);
  await page.eval(`${W}.drawnWhen(() => document.querySelector(".cover-grid"))`);
  await sleep(500);

  await pagesOpened(page, out);
  if (inText) {
    // (typed as a hand does, 150 ms between keys: what is timed is what is waited for after the last)
    await page.eval(`(document.activeElement?.blur?.(), 0)`);
    await page.key("F", { modifiers: 2 | 8 });
    await page.eval(`${W}.drawnWhen(() => document.querySelector("#text-box") === document.activeElement)`);
    await page.eval(`(${W}.keys = [], ${W}.echoes = [], ${W}.inText = ${W}.drawnWhen(() => ${TEXT_SAID(inText)}), 0)`);
    for (const letter of inText) {
      await page.key(letter);
      await sleep(150);
    }
    const drawn = await page.eval(`${W}.inText`);
    const { keys, echoes } = await page.eval(`({ keys: ${W}.keys, echoes: ${W}.echoes })`);
    out.text = { word: inText, drawn: drawn - keys[keys.length - 1], echoWorst: Math.max(...echoes), said: await page.eval(HEAD_TEXT) };
  }
  out.errors = s.errors;
  out.hidden = await page.eval(`${W}.hidden`);
  await stop(s);
  return out;
}

// ---------------------------------------------------------------- The table

const ms = (v) => (v >= 10_000 ? `${(v / 1000).toFixed(1)} s` : v >= 100 ? `${Math.round(v)} ms` : `${v.toFixed(1)} ms`);
const count = (v) => `${Math.round(v)}`;
const mb = (v) => `${(v / 1e6).toFixed(1)} MB`;
const median = (values) => {
  const sorted = [...values].sort((a, b) => a - b);
  const n = sorted.length;
  return n % 2 ? sorted[(n - 1) / 2] : (sorted[n / 2 - 1] + sorted[n / 2]) / 2;
};

/** Each line of the table: its name, and how to read its value from one start. */
const LINES = [
  ["From the start to the page beginning to load", (r) => r.pageBegins, ms],
  ["… to the library asked (`get_library`)", (r) => r.libraryAsked, ms],
  ["… the library's answer, from the question to its last byte", (r) => r.libraryAnswer, ms],
  ["… the library shown: from its last byte to the first cover drawn", (r) => r.libraryShown, ms],
  ["From the start to the page's head drawn", (r) => r.head, ms],
  ["… to the first cover drawn", (r) => r.firstCover, ms],
  ["… to every cover of the first screen drawn", (r) => r.covers, ms],
  ["Sent at the opening: the commands' answers", (r) => r.sent.commands, mb],
  ["… of which `get_library`", (r) => r.sent.library, mb],
  ["… the application's own files", (r) => r.sent.files, mb],
  ["… the thumbnails", (r) => r.sent.thumbs, mb],
  ["Memory once open: the program (private working set)", (r) => r.memory.program, mb],
  ["… WebView2's processes, in all", (r) => r.memory.webview, mb],
  ["… … the page's process (renderer)", (r) => r.memory.kinds?.renderer, mb],
  ["… … the page's JavaScript heap (part of the renderer's)", (r) => r.memory.jsHeap, mb],
  ["One letter typed, to the list drawn", (r) => r.letter.drawn, ms],
  ["A word typed key by key, from its last key to the list drawn", (r) => r.typed.drawn, ms],
  ["… the slowest key to its letter shown in the box", (r) => Math.max(r.letter.echoWorst, r.typed.echoWorst), ms],
  ["A book marked read, to its mark drawn", (r) => r.markRead.drawn, ms],
  ["… to the end of the last long task it set going", (r) => r.markRead.busy, ms],
  ["… marked unread again, to its mark gone", (r) => r.markUnread.drawn, ms],
  ["Wall scrolled (20,000 px at 4,000 px/s): frames longer than 16.7 ms", (r) => r.wallScroll.over16, count],
  ["… frames that missed the screen's refresh", (r) => r.wallScroll.long, count],
  ["… the longest frame", (r) => r.wallScroll.longest, ms],
  ["… frames drawn over 50 ms after the page needed them (its work, and its wait for the screen)", (r) => r.wallScroll.longFrames, count],
  ["… … of which the page's own work passed 50 ms (scripts, style, layout, long tasks)", (r) => r.wallScroll.workFrames, count],
  ["The table drawn, from its button", (r) => r.tableShown, ms],
  ["Series opened from the menu, to its first card drawn", (r) => r.pageSeries, ms],
  ["The Library opened from the menu, to a cover drawn", (r) => r.pageLibrary, ms],
  ["A book's page, from the click on its cover to its title drawn", (r) => r.bookPage, ms],
  ["… left by Escape, to the wall drawn", (r) => r.bookLeft, ms],
  ["… opened, to the end of its movement (the median of five)", (r) => median([...r.moves.firstBook, ...r.moves.book].map((m) => m.rest)), ms],
  ...[
    ["The page of a book opened after the first (the median of four)", "book"],
    ["A book's page left (the median of five)", "bookLeft"],
    ["The bar of the books chosen come", "bar"],
    ["… gone", "barGone"],
    ["The dialog of the books chosen come", "dialog"],
    ["… gone", "dialogGone"],
    ["The message that says a book marked read come", "message"],
    ["… gone", "messageGone"],
  ].flatMap(([name, key]) => [
    [name, (r) => median(r.moves[key].map((m) => m.drawn)), ms],
    ["… the frames of the half second after that missed the screen's refresh", (r) => median(r.moves[key].map((m) => m.long)), count],
    ["… the longest of them", (r) => Math.max(...r.moves[key].map((m) => m.longest)), ms],
  ]),
  ["In the text: a word typed key by key, from its last key to the books found drawn", (r) => r.text.drawn, ms],
  ["… the slowest key to its letter shown in the box", (r) => r.text.echoWorst, ms],
  ["Table scrolled the same way: frames longer than 16.7 ms", (r) => r.tableScroll.over16, count],
  ["… frames that missed the screen's refresh", (r) => r.tableScroll.long, count],
  ["… the longest frame", (r) => r.tableScroll.longest, ms],
  ["… frames drawn over 50 ms after the page needed them (its work, and its wait for the screen)", (r) => r.tableScroll.longFrames, count],
  ["… … of which the page's own work passed 50 ms (scripts, style, layout, long tasks)", (r) => r.tableScroll.workFrames, count],
];

function tableOf(results) {
  const sizes = Object.keys(results);
  const lines = [`| Median (smallest–largest) | ${sizes.map((n) => `${Number(n).toLocaleString("en")} books`).join(" | ")} |`, `|---|${sizes.map(() => "--:").join("|")}|`];
  for (const [name, read, show] of LINES) {
    const cells = sizes.map((n) => {
      // (a start on the home page measures only the start: the rest reads as nothing)
      const values = results[n]
        .map((r) => {
          try {
            return read(r);
          } catch {
            return NaN;
          }
        })
        .filter((v) => Number.isFinite(v));
      if (!values.length) return "—";
      return `${show(median(values))} (${show(Math.min(...values))}–${show(Math.max(...values))})`;
    });
    if (cells.some((cell) => cell !== "—")) lines.push(`| ${name} | ${cells.join(" | ")} |`);
  }
  return lines.join("\n");
}

/** The screens the starts ran on, each once, with how many starts. */
function screensOf(results) {
  const seen = new Map();
  for (const r of Object.values(results).flat()) {
    const s = r.screen;
    // (the refresh measured wavers by a few tenths of a millisecond: screens are told apart by their
    // rate rounded to 5 Hz)
    const key = s ? `${Math.round(1000 / s.refresh / 5) * 5} Hz, ${s.dpr}×, ${s.width}×${s.height}; ${s.gpu}` : "not noted";
    seen.set(key, (seen.get(key) ?? 0) + 1);
  }
  const list = [...seen].map(([key, n]) => `${key} (${n} start${n > 1 ? "s" : ""})`).join(" / ");
  return seen.size > 1 ? `${list}. **More than one screen: the starts are not to be compared with each other**` : list;
}

async function time(options) {
  if (!options.work) usage("--work is needed");
  const app = resolve(options.app ?? DEFAULT_APP);
  const port = Number(options.port ?? 9232);
  const runs = Number(options.runs ?? 5);
  if (options.group && !["series", "author", "tag", "year"].includes(options.group)) usage(`--group: series, author, tag or year, not "${options.group}"`);
  GROUP = options.group ?? null;
  AT = options.at ? options.at.split(",").map(Number) : null;
  THEME = options.theme ? (THEMES[options.theme] ?? options.theme) : null;
  ONLY_PAGES = !!options["only-pages"];
  const home = !!options.home;
  const results = {};
  const notes = [];
  for (const books of sizesOf(options, "1000,10000,100000")) {
    const place = libraryPlace(options.work, books);
    if (!existsSync(join(place.data, "config.json"))) usage(`no data folder for ${books} books: run "prepare" first`);
    // what was being read, put back once the starts on the home page are done
    const readingFile = join(place.data, "reading.json");
    const readingBefore = home && existsSync(readingFile) ? readFileSync(readingFile) : null;
    // one start not timed: WebView2 makes its folder, and the files are in the system's cache
    console.log(`${books} books: a first start, not timed`);
    const first = await start(app, place, port);
    await untilLoaded(first.page);
    await first.page.eval(`${W}.drawnWhen(() => ${W}.marks.covers)`);
    if (home) await openThreeBooks(first.page);
    const inText = options.text ? wordOfTheText(place.library) : null;
    if (options.text && !inText) usage(`the library of ${books} books holds no text: run "prepare" with --words`);
    if (inText) await indexTheText(first.page);
    await sleep(2000);
    await stop(first);
    results[books] = [];
    for (let i = 1; i <= runs; i++) {
      process.stdout.write(`${books} books: start ${i} of ${runs}… `);
      let result = null;
      for (let attempt = 1; !result && attempt <= 3; attempt++) {
        try {
          result = await timedStart(app, place, port, options.trace ? { folder: resolve(options.trace), name: `wall-${books}-${i}-${attempt}` } : null, home, inText);
          if (result.hidden) throw new Error("the window was hidden or minimized during the start");
        } catch (error) {
          result = null;
          console.log(`failed (${error.message})${attempt < 3 ? ", started again" : ""}`);
          notes.push(`${books} books, start ${i}, attempt ${attempt}: ${error.message}`);
          if (running) spawnSync("taskkill", ["/PID", String(running.pid), "/T", "/F"], { stdio: "ignore" });
          await sleep(3000);
        }
      }
      if (!result) throw new Error(`${books} books, start ${i}: three attempts failed`);
      results[books].push(result);
      if (home) console.log(`head ${ms(result.head)}, first cover ${ms(result.firstCover)}, covers ${ms(result.covers)}, ${result.homeRows} rows`);
      else if (ONLY_PAGES) console.log(`head ${ms(result.head)}, a book's page ${result.moves.book.map((m) => ms(m.drawn)).join(", ")}`);
      else console.log(`head ${ms(result.head)}, covers ${ms(result.covers)}, letter ${ms(result.letter.drawn)}, word ${ms(result.typed.drawn)}, read ${ms(result.markRead.drawn)}`);
      if (result.outside.length) notes.push(`${books} books, start ${i}: asked outside: ${result.outside.join(", ")}`);
      if (result.errors.length) notes.push(`${books} books, start ${i}: errors in the page: ${result.errors.join(" / ")}`);
    }
    if (home) {
      if (readingBefore) writeFileSync(readingFile, readingBefore);
      else rmSync(readingFile, { force: true });
    }
  }
  const table = tableOf(results);
  const refresh = Object.values(results)
    .flat()
    .map((r) => r.refresh);
  const head = [
    `Armarius in its window, ${today()}: ${app}${THEME ? `, theme ${THEME}` : ""}, ${runs} timed starts at each size after one not timed${home ? ", opening on its home page (three books being read): only the start is timed, the covers being the home page's" : ""}.`,
    `The screen refreshed every ${median(refresh).toFixed(1)} ms; a frame "missed the refresh" when it took more than one refresh and a half.`,
    `Screens (refresh rate, pixel ratio, size; GPU): ${screensOf(results)}.`,
    ...(ONLY_PAGES
      ? []
      : [
          `Words searched: ${Object.entries(results)
            .map(([n, rs]) => `${n}: ${[...new Set(rs.map((r) => r.word))].join(", ")}`)
            .join("; ")}.`,
        ]),
    ...(options.text
      ? [
          `In the text: ${Object.entries(results)
            .map(([n, rs]) => `${n}: ${[...new Set(rs.map((r) => r.text.said))].join(" / ")}`)
            .join("; ")}.`,
        ]
      : []),
  ];
  const text = [...head, "", table, "", ...notes].join("\n");
  console.log(`\n${text}`);
  const stem = join(resolve(options.work), `window-${home ? "home-" : ""}${today()}${GROUP ? `-${GROUP}` : ""}${options.theme ? `-${options.theme.replace(/[^a-z0-9]+/gi, "-")}` : ""}`);
  writeFileSync(`${stem}.md`, `${text}\n`);
  writeFileSync(`${stem}.json`, JSON.stringify(results, null, 2));
  console.log(`\nwritten: ${stem}.md and .json`);
}

// ---------------------------------------------------------------- Every page, and the gestures of a release

/**
 * The words of the window, in its language, from its own files (`src/locales`): the run finds a
 * button by what it says, in whatever language the window speaks. A key the language lacks is
 * English's, as the window does.
 */
function wordsOf(language) {
  const read = (name) => {
    const file = join(ROOT, "src", "locales", `${name}.json`);
    if (!existsSync(file)) return {};
    const flat = {};
    const walk = (node, prefix) => {
      for (const [key, value] of Object.entries(node)) {
        if (value && typeof value === "object") walk(value, `${prefix}${key}.`);
        else flat[`${prefix}${key}`] = String(value);
      }
    };
    walk(JSON.parse(readFileSync(file, "utf8")), "");
    return flat;
  };
  const english = read("en");
  const own = language && language !== "en" ? read(language) : {};
  /** The text of a key, as written (its {{values}} left in). */
  const text = (key) => {
    for (const k of [key, `${key}_other`, `${key}_one`]) {
      if (own[k] !== undefined) return own[k];
      if (english[k] !== undefined) return english[k];
    }
    throw new Error(`no words for "${key}" in the window's files`);
  };
  /** A pattern for a text that begins with the key's words, its {{values}} matching anything. */
  const like = (key) =>
    `^${text(key)
      .replace(/[.*+?^${}()|[\]\\]/g, "\\$&")
      .replace(/\\\{\\\{[^}]*\\\}\\\}/g, ".+?")}`;
  return { text, like };
}

/**
 * What the page is given once loaded, for the gestures: the program's commands asked directly
 * (to check what a gesture did, from the index), and files dropped onto the window as the system
 * drops them: Tauri's own event, sent through the program to the page, which takes it as it takes
 * a file dragged from the Explorer.
 */
function helpers() {
  const W = window.__windowRun;
  const internals = window.__TAURI_INTERNALS__;
  W.invoke = (cmd, args) => internals.invoke(cmd, args);
  /** Files dropped at (x, y) of the page: the system's drag entering, moving, then dropped. */
  W.drop = async (paths, x, y) => {
    const target = { kind: "Webview", label: internals.metadata?.currentWebview?.label ?? "main" };
    const position = { x: Math.round(x * window.devicePixelRatio), y: Math.round(y * window.devicePixelRatio) };
    const send = (event, payload) => internals.invoke("plugin:event|emit_to", { target, event, payload });
    await send("tauri://drag-enter", { paths, position });
    await new Promise((done) => setTimeout(done, 150));
    await send("tauri://drag-over", { position });
    await new Promise((done) => setTimeout(done, 300));
    await send("tauri://drag-drop", { paths, position });
  };
  /** What an element says: its label, its title, or its text. */
  const said = (e) => (e.getAttribute("aria-label") || e.textContent || e.getAttribute("title") || "").replace(/\s+/g, " ").trim();
  /** The first element of `selector`, drawn, whose words match `pattern` (anywhere when no pattern). */
  W.find = (selector, pattern, within) => {
    const scope = within ? document.querySelector(within) : document;
    if (!scope) return null;
    const re = pattern ? new RegExp(pattern, "u") : null;
    return (
      [...scope.querySelectorAll(selector)].find((e) => {
        const r = e.getBoundingClientRect();
        return r.width > 0 && r.height > 0 && (!re || re.test(said(e)) || re.test((e.getAttribute("title") || "").trim()));
      }) ?? null
    );
  };
  /** Where to click an element: its middle, once scrolled to the middle of the view (at its
   *  edge, a message at the foot of the page can lie over it and take the click). */
  W.at = (e) => {
    e.scrollIntoView({ block: "center", behavior: "instant" });
    const r = e.getBoundingClientRect();
    return [r.left + r.width / 2, r.top + r.height / 2];
  };
  /** The numbers of the books the wall shows, in its order. */
  W.wall = () => [...document.querySelectorAll(".cover-grid .book-card[data-book]")].map((c) => Number(c.dataset.book));
  /** How many books the library holds, from the index. */
  W.count = async () => new DataView(await W.invoke("library_ask", { question: { query: "", filters: {}, order: "added", descending: true, relevance: false } })).getUint32(4, true);
  /** The lines of these books, from the index. */
  W.lines = (ids) => W.invoke("library_lines", { ids });
  /** The messages shown at the bottom of the page. */
  W.toasts = () => [...document.querySelectorAll(".said-place .toast")].map((e) => e.innerText.replace(/\s+/g, " ").trim());
}

/**
 * The run through the whole application, for a release: every page, then the gestures of a
 * release, on a copy of a made-up library. Each step checks what it did, through the window and
 * the index; the first that fails stops the run with the code 1, its picture kept.
 */
/** A port nothing uses, as the system gives one. */
const freePort = () =>
  new Promise((done, failed) => {
    const asked = createServer();
    asked.on("error", failed);
    asked.listen(0, "127.0.0.1", () => {
      const { port } = asked.address();
      asked.close(() => done(port));
    });
  });

async function pages(options) {
  if (!options.work) usage("--work is needed");
  const app = resolve(options.app ?? DEFAULT_APP);
  const port = Number(options.port ?? 9232);
  const books = sizesOf(options, "1000")[0];
  const from = libraryPlace(options.from ?? options.work, books);
  if (!existsSync(join(from.data, "config.json"))) usage(`no data folder for ${books} books in ${options.from ?? options.work}: run "prepare --books ${books}" first`);
  const book = resolve(options.book ?? join(ROOT, "public", "dev", "books", "sample.epub"));
  const attached = resolve(options.attach ?? join(ROOT, "public", "dev", "books", "sample.azw3"));
  for (const file of [book, attached]) if (!existsSync(file)) usage(`no file ${file}: give --book <an EPUB> and --attach <a file of another format>`);
  THEME = options.theme ? (THEMES[options.theme] ?? options.theme) : null;
  const size = options.size ? options.size.split(/[x×,]/).map(Number) : null;
  if (size && (size.length !== 2 || size.some((v) => !(v > 0)))) usage("--size is <width>x<height>, in CSS pixels: 900x600");
  const stamp = new Date().toISOString().slice(0, 19).replace(/[-:]/g, "").replace("T", "-");
  const out = resolve(options.out ?? join(options.work, `pages-${stamp}`));
  if (existsSync(out)) usage(`${out} is there already: the run makes its copy of the library in a new folder`);

  // The copy: the library, its data folder (the index, the thumbnails) and a new folder for
  // WebView2. The made-up library is only read; everything the gestures change is the copy's.
  const copy = { library: join(out, "library"), data: join(out, "data"), webview: join(out, "webview") };
  const made = runCopy(out, { read: onlyRead(options, books), keep: options.keep });
  console.log(`copying ${from.library} into ${out}…`);
  mkdirSync(out, { recursive: true });
  cpSync(from.library, copy.library, { recursive: true });
  cpSync(from.data, copy.data, { recursive: true });
  const config = JSON.parse(readFileSync(join(copy.data, "config.json"), "utf8"));
  writeFileSync(join(copy.data, "config.json"), JSON.stringify({ ...config, libraryFolder: copy.library }, null, 2));
  rmSync(join(copy.data, "gestures"), { recursive: true, force: true });
  rmSync(join(copy.data, "reading.json"), { force: true });
  // (a store preferred, as Settings keeps it: "Where to buy" lists it first)
  const settingsFile = join(copy.data, "settings.json");
  writeFileSync(settingsFile, JSON.stringify({ ...(existsSync(settingsFile) ? JSON.parse(readFileSync(settingsFile, "utf8")) : {}), preferredStore: "kobo" }, null, 2));
  // the files the gestures add, copied: adding a book moves its file into the library
  const inbox = join(out, "inbox");
  mkdirSync(inbox, { recursive: true });
  const bookCopy = join(inbox, basename(book));
  const attachCopy = join(inbox, basename(attached));
  cpSync(book, bookCopy);
  cpSync(attached, attachCopy);
  // A dozen folders numbered as calibre numbers them (`Title (12)`), for the renaming to name
  // `Author/Title` again: the made-up library's are named so already. Moved while Armarius is
  // closed; its opening reads the folders again only when it has no index of them (or an earlier
  // version's), so the copy starts without one.
  for (const name of ["index.db", "index.db-shm", "index.db-wal"]) rmSync(join(copy.data, name), { force: true });
  const numbered = [];
  for (const author of readdirSync(copy.library, { withFileTypes: true })) {
    if (numbered.length >= 12) break;
    if (!author.isDirectory()) continue;
    const titles = readdirSync(join(copy.library, author.name), { withFileTypes: true }).filter((d) => d.isDirectory());
    if (!titles.length) continue;
    const title = titles[0].name;
    const number = 900 + numbered.length;
    renameSync(join(copy.library, author.name, title), join(copy.library, author.name, `${title} (${number})`));
    numbered.push({ author: author.name, title, numbered: `${title} (${number})` });
  }
  // calibre's own database beside the books, as in a library that came from it, with a column of
  // each kind (session OF3): forty of the books whose card says a number of calibre's have a value
  const theirs = [];
  let calibreId = null;
  for (const author of readdirSync(copy.library, { withFileTypes: true })) {
    if (!author.isDirectory() || theirs.length >= 40) continue;
    for (const title of readdirSync(join(copy.library, author.name))) {
      const card = join(copy.library, author.name, title, "book.json");
      const origin = existsSync(card) && theirs.length < 40 ? JSON.parse(readFileSync(card, "utf8")).origin?.calibre : null;
      if (origin) theirs.push(origin.id);
      calibreId ??= origin?.library ?? null;
    }
  }
  if (theirs.length) await calibreBeside(copy.library, calibreId, theirs);
  const numberedNow = () => numbered.filter((n) => existsSync(join(copy.library, n.author, n.numbered))).length;

  // the sources stood in for by a server of the run, and a folder standing for an e-reader (a
  // Kobo: its folder ".kobo"), for the two gestures of session 60
  const sources = await sourcesStandIn();
  const reader = join(out, "reader");
  mkdirSync(join(reader, ".kobo"), { recursive: true });
  // and a mail server of the run, which takes every message Armarius sends
  const mail = await mailStandIn();
  // and the two providers one signs in at without a password, with identifiers of the run's
  const [GMAIL, OUTLOOK] = ["someone@gmail.com", "someone@outlook.com"];
  const ids = { google: "window-run-google", microsoft: "window-run-microsoft" };
  const providers = providersStandIn(ids, { google: GMAIL, microsoft: OUTLOOK });
  // and a member's shelves at Hardcover, opened by a key of the run's
  const HARDCOVER_KEY = "window-run-key";
  const hardcover = hardcoverStandIn(HARDCOVER_KEY);
  const takes = (...asked) => providers.takes(...asked) || hardcover.takes(...asked);
  sources.takes = takes;
  // and a port of this computer alone for the library given to the house (docs/NETWORK.md)
  const servedAt = `127.0.0.1:${await freePort()}`;
  const env = {
    ARMARIUS_SERVE_AT: servedAt,
    ARMARIUS_SOURCES_AT: sources.url,
    ARMARIUS_DEVICE_DIR: reader,
    ARMARIUS_MAIL_AT: mail.at,
    ARMARIUS_GOOGLE_CLIENT_ID: ids.google,
    ARMARIUS_MICROSOFT_CLIENT_ID: ids.microsoft,
  };
  const place = { data: copy.data, webview: copy.webview, env };
  // (looked for before the run adds its own books, which hold some whatever the library is)
  const inText = wordOfTheText(copy.library);
  const s = await start(app, place, port);
  const { page } = s;
  await untilLoaded(page);
  await page.eval(`${W}.drawnWhen(() => ${W}.marks.covers)`);
  const laidOut = size ? await sizeWindow(s, page, size) : await page.eval(`[innerWidth, innerHeight].join(" × ")`);
  console.log(`the window: ${laidOut} CSS pixels, theme ${THEME ?? "as the data folder kept it"}`);
  await sleep(1500);
  await page.eval(`(${helpers.toString()})(), 0`);
  const words = wordsOf(await page.eval(`document.documentElement.lang`));

  let n = 0;
  let printed = 0;
  const kept = [];
  const picture = async (name) => {
    await sleep(900);
    await page.eval(`${W}.drawnWhen(() => true)`);
    const file = join(out, `${String(++n).padStart(2, "0")}-${name}.png`);
    // (on a bookcase the debugging port gives no picture: the window's own then, see `windowShot`)
    if ((await windowShot(s, file)) === "window") printed++;
    const bytes = readFileSync(file);
    kept.push(file);
    console.log(`  ${file}`);
    return bytes;
  };
  /** Waits until `expression` (in the page, awaited) is true; false after `timeout`. */
  const until = async (expression, timeout = 15_000) => {
    const started = Date.now();
    let looked = Date.now();
    while (Date.now() - started < timeout) {
      if (await page.eval(`(async () => !!(await (${expression})))()`).catch(() => false)) return true;
      if (Date.now() - looked > 2000) {
        await answerDialogs();
        looked = Date.now();
      }
      await sleep(150);
    }
    return false;
  };
  /**
   * A question the program asks in a box of the system (Yes or No: the page waits for it) is not
   * the page's, and the debugging port cannot reach it: it is read and answered by its first
   * button (Yes, OK) through Windows' UI Automation, and noted.
   */
  const dialogs = [];
  const answerDialogs = async () => {
    // (since the window draws its questions itself, `Confirming.tsx`, its yes pressed there; the
    // system's box is left for a window that draws nothing)
    const own = await page
      .eval(
        `(() => { const box = document.querySelector(".confirming"); if (!box) return null; const yes = box.querySelector("[data-yes]"); const said = { text: [...box.querySelectorAll("h2, p")].map((p) => p.textContent).join(" "), pressed: yes.textContent, buttons: [...box.querySelectorAll("button")].map((b) => b.textContent).join(" / ") }; yes.click(); return said; })()`,
      )
      .catch(() => null);
    if (own) {
      dialogs.push(own);
      console.log(`\n  a question of the window, answered "${own.pressed}" (${own.buttons}): ${own.text}`);
      return;
    }
    const script = `
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$A = [System.Windows.Automation.AutomationElement]
$own = New-Object System.Windows.Automation.PropertyCondition($A::ProcessIdProperty, ${s.child.pid})
$out = @()
foreach ($w in $A::RootElement.FindAll([System.Windows.Automation.TreeScope]::Children, $own)) {
  if ($w.Current.ClassName -ne '#32770') { continue }
  $texts = $w.FindAll([System.Windows.Automation.TreeScope]::Descendants, (New-Object System.Windows.Automation.PropertyCondition($A::ControlTypeProperty, [System.Windows.Automation.ControlType]::Text))) | ForEach-Object { $_.Current.Name }
  $buttons = @($w.FindAll([System.Windows.Automation.TreeScope]::Descendants, (New-Object System.Windows.Automation.PropertyCondition($A::ControlTypeProperty, [System.Windows.Automation.ControlType]::Button))))
  if ($buttons.Count -eq 0) { continue }
  $first = $buttons[0]
  $first.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
  $out += @{ text = ($texts -join ' '); pressed = $first.Current.Name; buttons = ($buttons | ForEach-Object { $_.Current.Name }) -join ' / ' }
}
ConvertTo-Json -Compress @($out)`;
    const answer = spawnSync("powershell", ["-NoProfile", "-Command", script], { encoding: "utf8" });
    try {
      const found = JSON.parse(answer.stdout || "[]");
      for (const d of [].concat(found ?? [])) {
        dialogs.push(d);
        console.log(`\n  a question of the system, answered "${d.pressed}" (${d.buttons}): ${d.text}`);
      }
    } catch {
      // nothing readable: no box
    }
  };
  /** Clicks the first element of `selector` saying `key`'s words (any element of it with no key). */
  const press = async (selector, key = null, { button = "left", modifiers = 0, within = null, words: pattern = null } = {}) => {
    const like = pattern ?? (key ? words.like(key) : null);
    await page.inHand(selector);
    const where = () =>
      page.eval(
        `(() => { const e = ${W}.find(${JSON.stringify(selector)}, ${JSON.stringify(like)}, ${JSON.stringify(within)}); if (!e) return null; const at = ${W}.at(e); const there = document.elementFromPoint(at[0], at[1]); return [at[0], at[1], !!there && (e.contains(there) || there.contains(e))]; })()`,
      );
    let at = await where();
    // (once it stands still and nothing passes over it, two seconds at most: a book's page comes with its
    // cover flying to its place, and a click made meanwhile opened the cover)
    for (let i = 0; at && i < 40; i++) {
      await sleep(50);
      const now = await where();
      if (!now) break;
      const still = now[2] && now[0] === at[0] && now[1] === at[1];
      at = now;
      if (still) break;
    }
    if (!at) throw new Error(`nothing to click: ${selector}${key ? ` saying "${words.text(key)}"` : ""}`);
    await page.click(at[0], at[1], modifiers, button);
    await sleep(300);
  };
  const typeText = async (text) => {
    await page.send("Input.insertText", { text });
    await sleep(200);
  };
  const ctrl = 2;
  const shift = 8;
  /** Ctrl+Z (or Ctrl+Shift+Z) on the page, no text being typed. */
  const undoKey = async (again = false) => {
    await page.eval(`(document.activeElement?.blur?.(), 0)`);
    await page.key("z", { modifiers: ctrl | (again ? shift : 0) });
  };
  const nav = async (key) => press(".sidebar .nav-item, .sidebar .nav button", key);
  const toLibrary = async () => {
    await page.key("Escape");
    await nav("nav.library");
    if (!(await until(`document.querySelector(".cover-grid .book-card")`))) throw new Error("the Library's wall was not drawn");
    await sleep(500);
  };
  /**
   * Opens a cover's menu and chooses `key` in it. The cover is scrolled to first, and the click is
   * made once the scroll is over (where the cover then stands).
   */
  const coverMenu = async (book, key) => {
    await page.eval(`(document.querySelector('[data-book="${book}"] .cover').scrollIntoView({ block: "nearest" }), 0)`);
    await sleep(700);
    await page.clickOn(`[data-book="${book}"] .cover`, 0, "right");
    if (!(await until(`document.querySelector('.context-menu [data-key="${key}"]')`, 5000)))
      throw new Error(`the cover's menu has no "${key}": ${await page.eval(`[...document.querySelectorAll(".context-menu button")].map((b) => b.dataset.key).join(", ") || "no menu"`)}`);
    await press(`.context-menu [data-key="${key}"]`);
  };
  const tagsOf = (ids) => page.eval(`${W}.lines(${JSON.stringify(ids)}).then((ls) => ls.map((l) => l.tags ?? []))`);

  const done = [];
  let failed = null;
  // (steps given up by `--skip`, by their names: said in the run's list, not run)
  const named = (list) => (list ?? "").split(",").filter(Boolean);
  const skipped = new Set(named(options.skip));
  // (`--only`: those steps alone, or those whose names begin so: `discover-*`)
  const only = named(options.only);
  const chosenStep = (name) => !only.length || only.some((one) => (one.endsWith("*") ? name.startsWith(one.slice(0, -1)) : name === one));
  // (`always`: what puts the window back for the steps after it is not one to choose or to skip)
  const step = async (name, what, run, { always = false } = {}) => {
    if (failed || !(always || chosenStep(name))) return;
    if (skipped.has(name) && !always) {
      done.push({ name, what, ms: 0, note: "skipped (--skip)" });
      console.log(`${name}: ${what}… skipped (--skip)`);
      return;
    }
    process.stdout.write(`${name}: ${what}… `);
    const started = Date.now();
    try {
      const note = await run();
      done.push({ name, what, ms: Date.now() - started, note: note ?? "" });
      console.log(`ok${note ? ` (${note})` : ""}`);
    } catch (error) {
      failed = { name, what, error: error.message };
      console.log(`FAILED: ${error.message}`);
      await picture(`FAILED-${name}`).catch(() => {});
    }
  };

  // ---- Every page, a picture of each (the tour 0.7.0 had)
  await step("pages", "every page opened, a picture of each", async () => {
    await toLibrary();
    await picture("library-wall");
    await page.clickOn(".cover-grid .book-card .cover", 0, "right");
    await picture("library-cover-menu");
    await page.key("Escape");
    await page.key("k", { modifiers: ctrl });
    await picture("palette");
    await page.key("Escape");
    await page.clickOn(`.head-actions [role="radiogroup"] button:nth-of-type(2)`);
    if (!(await until(`document.querySelector(".book-table .book-table-row")`))) throw new Error("the table was not drawn");
    await picture("library-table");
    await page.clickOn(`.head-actions [role="radiogroup"] button:nth-of-type(1)`);
    await page.clickOn(".cover-grid .book-card .cover");
    if (!(await until(`document.querySelector(".book-page")`))) throw new Error("a book's page was not drawn");
    await picture("book");
    await page.key("Escape");
    await toLibrary();
    const items = await page.eval(`[...document.querySelectorAll(".sidebar .nav > li")].map((li) => li.querySelector("button")?.textContent.trim() ?? "")`);
    const slug = (text) =>
      text
        .normalize("NFD")
        .replace(/\p{M}/gu, "")
        .replace(/[\d\s,.]+$/, "")
        .toLowerCase()
        .replace(/[^a-z0-9]+/g, "-")
        .replace(/^-|-$/g, "");
    const libraryText = words.text("nav.library");
    for (let i = 1; i <= items.length; i++) {
      if (!items[i - 1] || items[i - 1].startsWith(libraryText)) continue;
      if (!(await page.clickOn(`.sidebar .nav > li:nth-child(${i}) > button.nav-item, .sidebar .nav > li:nth-child(${i}) button`))) continue;
      const name = slug(items[i - 1]) || `page-${i}`;
      await picture(name);
      if (await page.clickOn("main.content .series-card")) await picture(`${name}-one`);
    }
    await page.clickOn(".sidebar .settings-entry");
    await sleep(500);
    // each of Settings' parts (session 50), each to its end
    const parts = await page.eval(`document.querySelectorAll(".settings-parts button").length`);
    for (let part = 1; part <= Math.max(parts, 1); part++) {
      if (parts) await page.clickOn(`.settings-parts li:nth-child(${part}) button`);
      await sleep(400);
      await page.eval(`(document.querySelector("main.content").scrollTop = 0, 0)`);
      for (let screen = 1; screen <= 6; screen++) {
        await picture(`settings-${part}-${screen}`);
        const end = await page.eval(`(() => { const m = document.querySelector("main.content"); const before = m.scrollTop; m.scrollTop += m.clientHeight * 0.9; return m.scrollTop === before; })()`);
        if (end) break;
      }
    }
    return `${kept.length} pictures`;
  });

  // ---- The gestures
  await step("home", "the home page", async () => {
    await nav("nav.home");
    if (!(await until(`document.querySelector(".home-shelves .home-row")`))) throw new Error("the home page drew no row");
    await picture("gesture-home");
    return `${await page.eval(`document.querySelectorAll(".home-row").length`)} rows`;
  });

  let before = 0;
  let added = null;
  let addedNote = "";
  let flicker = "";
  await step("add", "a book added: its file dropped onto the wall", async () => {
    await toLibrary();
    before = await page.eval(`${W}.count()`);
    const all = `${W}.invoke("library_ask", { question: { query: "", filters: {}, order: "added", descending: true, relevance: false } }).then((bytes) => [...new Uint32Array(bytes, 12, new DataView(bytes).getUint32(4, true))])`;
    const held = new Set(await page.eval(all));
    const at = await page.eval(`${W}.at(document.querySelector("main.content"))`);
    await page.eval(`${W}.drop([${JSON.stringify(bookCopy)}], ${at[0]}, ${at[1]})`);
    // what the index and the wall say, every 100 ms for 8 s after the drop: each change noted
    const seen = [];
    const watched = Date.now();
    while (Date.now() - watched < 8000) {
      const [count, first] = await page.eval(`Promise.all([${W}.count(), ${W}.wall()[0]])`);
      const t = ((Date.now() - watched) / 1000).toFixed(1);
      if (!seen.length || seen.at(-1)[1] !== count || seen.at(-1)[2] !== first) seen.push([t, count, first]);
      await sleep(100);
    }
    flicker = seen.map(([t, c, f]) => `${t} s: ${c} books, the wall's first ${f}`).join("; ");
    if (!(await until(`${W}.count().then((n) => n === ${before + 1})`, 60_000))) throw new Error(`the library still holds ${await page.eval(`${W}.count()`)} books, not ${before + 1} (${flicker})`);
    // the book the index holds now and did not before
    const now = await page.eval(all);
    const fresh = now.filter((id) => !held.has(id));
    if (fresh.length !== 1)
      throw new Error(
        `the index holds ${fresh.length} books it did not hold before (after the drop: ${flicker}; ${held.size} numbers before, ${now.length} now, ${now.length - new Set(now).size} twice; the wall's first: ${JSON.stringify(await page.eval(`${W}.lines([${W}.wall()[0]]).then((l) => [l[0].id, l[0].title, l[0].added])`))}; the index's first: ${JSON.stringify(await page.eval(`${W}.lines([${now[0]}]).then((l) => [l[0].id, l[0].title, l[0].added])`))})`,
      );
    added = await page.eval(`${W}.lines([${fresh[0]}]).then((l) => l[0])`);
    if (!added?.formats?.includes("EPUB")) throw new Error(`the book added has no EPUB (${added?.title}, ${added?.formats})`);
    // the window shows the books added first; the index's order of adding, its place in it
    const place = now.indexOf(fresh[0]);
    if (!(await until(`${W}.wall()[0] === ${fresh[0]}`))) throw new Error(`the wall does not show the book added first (${await page.eval(`${W}.wall()[0]`)} against ${fresh[0]})`);
    addedNote = `place ${place + 1} in the index's order "added, newest first"`;
    await picture("gesture-added");
    await page.key("Escape");
    return `“${added.title}”, ${before + 1} books; ${addedNote}; after the drop: ${flicker}`;
  });

  let chosen = [];
  const TAG = "run-forty";
  await step("edit", "five books chosen, then edited at once (E): a tag added", async () => {
    await page.eval(`(document.querySelectorAll(".said-place .toast-close").forEach((b) => b.click()), 0)`);
    chosen = (await page.eval(`${W}.wall()`)).slice(1, 6);
    if (chosen.length < 5) throw new Error("fewer than six books on the wall");
    await page.clickOn(`[data-book="${chosen[0]}"] .cover`, ctrl);
    await page.clickOn(`[data-book="${chosen[4]}"] .cover`, shift);
    if (!(await until(`document.querySelector(".selection-bar .selection-count")?.textContent.includes("5")`)))
      throw new Error(`the bar of the books chosen does not say 5: "${await page.eval(`document.querySelector(".selection-bar")?.textContent ?? "no bar"`)}"`);
    await picture("gesture-chosen");
    await page.eval(`(document.activeElement?.blur?.(), 0)`);
    await page.key("e");
    if (!(await until(`document.querySelector('[role="dialog"]')`))) throw new Error("the key E opened no dialog");
    await press(`[role="dialog"] input`, "editMany.addTag");
    await typeText(TAG);
    await page.key("Enter");
    await picture("gesture-edit-dialog");
    await press(`[role="dialog"] button`, "editMany.apply");
    if (!(await until(`${W}.lines(${JSON.stringify(chosen)}).then((ls) => ls.length === 5 && ls.every((l) => (l.tags ?? []).includes(${JSON.stringify(TAG)})))`, 30_000)))
      throw new Error(`the five books do not all have the tag: ${JSON.stringify(await tagsOf(chosen))}`);
    if (!(await until(`${W}.find(".said-place .toast button", ${JSON.stringify(words.like("gesture.undo"))})`))) throw new Error("no message with “Undo” after the edit");
    await picture("gesture-edited");
  });

  await step("undo", "Ctrl+Z takes the edit back, Ctrl+Shift+Z does it again, Ctrl+Z once more", async () => {
    await page.key("Escape");
    await undoKey();
    if (!(await until(`${W}.lines(${JSON.stringify(chosen)}).then((ls) => ls.every((l) => !(l.tags ?? []).includes(${JSON.stringify(TAG)})))`, 30_000)))
      throw new Error(`Ctrl+Z left the tag on the books: ${JSON.stringify(await tagsOf(chosen))}`);
    await picture("gesture-undone");
    await undoKey(true);
    if (!(await until(`${W}.lines(${JSON.stringify(chosen)}).then((ls) => ls.every((l) => (l.tags ?? []).includes(${JSON.stringify(TAG)})))`, 30_000)))
      throw new Error(`Ctrl+Shift+Z did not give the tag back: ${JSON.stringify(await tagsOf(chosen))}`);
    await undoKey();
    if (!(await until(`${W}.lines(${JSON.stringify(chosen)}).then((ls) => ls.every((l) => !(l.tags ?? []).includes(${JSON.stringify(TAG)})))`, 30_000)))
      throw new Error(`the second Ctrl+Z left the tag on the books: ${JSON.stringify(await tagsOf(chosen))}`);
  });

  // a tag renamed (session 36): the first tag of the page of tags, from its card's menu, then
  // Ctrl+Z; each checked in the index (its books asked by the tag, before and after)
  await step("tag-renamed", "a tag renamed from the page of tags, then taken back by Ctrl+Z", async () => {
    await page.eval(`(document.querySelectorAll(".said-place .toast-close").forEach((b) => b.click()), 0)`);
    await page.key("Escape");
    await nav("nav.tags");
    if (!(await until(`document.querySelector(".group-grid .series-card .series-name")`))) throw new Error("the page of tags was not drawn");
    await sleep(700);
    const from = await page.eval(`document.querySelector(".group-grid .series-card .series-name").textContent.trim()`);
    const to = `${from} (run 40)`;
    const tagged = (name) =>
      `${W}.invoke("library_ask", { question: { query: "", filters: { tags: [${JSON.stringify(name)}] }, order: "added", descending: true, relevance: false } }).then((b) => new DataView(b).getUint32(4, true))`;
    const books = await page.eval(tagged(from));
    const numberedBefore = numberedNow();
    if (!books) throw new Error(`the index has no book tagged “${from}”`);
    await page.clickOn(".group-grid .series-card", 0, "right");
    if (!(await until(`document.querySelector('.context-menu [data-key="rename"]')`, 5000))) throw new Error("the tag's menu has no “rename”");
    await press('.context-menu [data-key="rename"]');
    if (!(await until(`document.querySelector(".rename-tag input")`, 5000))) throw new Error("the dialog of a tag renamed was not drawn");
    await page.eval(`(document.querySelector(".rename-tag input").select(), 0)`);
    await typeText(to);
    if (!(await until(`!document.querySelector(".rename-tag button[type=submit]").disabled`, 20_000))) throw new Error("the dialog never said what the renaming would do");
    await picture("gesture-tag-rename-dialog");
    await press(".rename-tag button[type=submit]");
    if (!(await until(`Promise.all([${tagged(from)}, ${tagged(to)}]).then(([a, b]) => a === 0 && b === ${books})`, 120_000)))
      throw new Error(`the tag was not renamed on its ${books} books: ${JSON.stringify(await page.eval(`Promise.all([${tagged(from)}, ${tagged(to)}])`))}`);
    await picture("gesture-tag-renamed");
    await undoKey();
    if (!(await until(`Promise.all([${tagged(from)}, ${tagged(to)}]).then(([a, b]) => a === ${books} && b === 0)`, 120_000)))
      throw new Error(`Ctrl+Z did not give the tag its name back: ${JSON.stringify(await page.eval(`Promise.all([${tagged(from)}, ${tagged(to)}])`))}`);
    await picture("gesture-tag-rename-undone");
    await toLibrary();
    // a card written gives its folder the name it calls for (`apply::tidy`): a folder numbered as
    // calibre numbers it loses its number, and Ctrl+Z does not give it back (docs/JOURNAL.md, session 40)
    const lost = numberedBefore - numberedNow();
    return `“${from}”, ${books} books, renamed “${to}” and back${lost ? `; ${lost} of its books' folders numbered as calibre does lost their number, not given back by Ctrl+Z` : ""}`;
  });

  // "Group by", or the head's "⋯" it folds into when the line is too narrow for it (session 55: at
  // 900 by 600), named "More actions: Group by", and "More actions: Added, latest first, Group by"
  // in a theme whose letters are wider (The Grid), where the order has gone into it too
  const groupButton = `^(?:${words.like("selection.more").slice(1)}: (?:.*, )?)?${words.like("library.groupBy").slice(1)}`;
  const groupChoices = `[role="group"][aria-label="${words.text("library.groupBy")}"]`;
  const GROUP_KEYS = { series: "sort.fields.series", author: "library.sort.author", tag: "library.group.tag", year: "library.group.year" };
  for (const [by, key] of Object.entries(GROUP_KEYS)) {
    await step(`group-${by}`, `the wall grouped by ${by}`, async () => {
      await page.eval(`(document.querySelectorAll(".said-place .toast-close").forEach((b) => b.click()), 0)`);
      await press(".page-head .head-actions button", null, { words: groupButton });
      await press(`[role="menuitemradio"]`, key, { within: groupChoices });
      if (!(await until(`document.querySelectorAll(".wall-group-head .group-name").length > 0 && ${W}.coversOnScreen().length > 0`, 30_000))) throw new Error("no group's head on the wall");
      const first = await page.eval(`document.querySelector(".wall-group-head .group-name")?.textContent`);
      await picture(`gesture-grouped-${by}`);
      return `first group “${first}”`;
    });
  }
  await step("group-off", "the wall no longer grouped", async () => {
    await press(".page-head .head-actions button", null, { words: groupButton });
    await press(`[role="menuitemradio"]`, "library.group.off", { within: groupChoices });
    if (!(await until(`!document.querySelector(".wall-group-head") && document.querySelector(".cover-grid .book-card")`))) throw new Error("the wall is still grouped");
  });

  const SHELF = "Run of session 40";
  let dragged = null;
  // ---- Fields of one's own (docs/OWN-FIELDS.md; scripts/fields-steps.mjs)
  await fieldSteps({ W, page, step, press, until, picture, typeText, undoKey, toLibrary, words, copy, calibre: theirs.length, ctrl, shift });

  await step("shelf", "a shelf made, in the menu", async () => {
    await nav("shelves.title");
    await press(`input`, "shelves.name");
    await typeText(SHELF);
    await press("main.content form button", "shelves.create");
    if (!(await until(`${W}.invoke("shelves").then((all) => all.some((s) => s.name === ${JSON.stringify(SHELF)}))`))) throw new Error("the shelf was not made");
    const pinned = await page.eval(`${W}.invoke("shelves").then((all) => all.find((s) => s.name === ${JSON.stringify(SHELF)}).pinned)`);
    if (!pinned) await press(".shelf-list li .shelf-actions button", "shelves.pinned");
    if (!(await until(`${W}.find(".sidebar .nav-shelf", ${JSON.stringify(SHELF)})`))) throw new Error("the shelf is not in the menu");
    await picture("gesture-shelf");
  });

  // The book goes on the shelf by the way the keyboard has, the cover's menu; then by the mouse,
  // a cover dragged onto the shelf, then three books chosen (session 45: the drag is the page's
  // own, made with the pointer's events, which the debugging port's mouse gives as a hand does).
  await step("shelve", "a book put on the shelf from its cover's menu", async () => {
    await toLibrary();
    dragged = (await page.eval(`${W}.wall()`))[6];
    await coverMenu(dragged, "shelves");
    if (!(await until(`${W}.find(".context-menu [role^=menuitem]", ${JSON.stringify(SHELF)})`))) throw new Error("the list of shelves did not open");
    await picture("gesture-shelve-menu");
    await press(".context-menu [role^=menuitem]", null, { words: SHELF });
    const onShelf = `${W}.invoke("shelves").then((all) => all.find((s) => s.name === ${JSON.stringify(SHELF)}).books.length)`;
    if (!(await until(`${onShelf}.then((n) => n === 1)`))) throw new Error(`the shelf holds ${await page.eval(onShelf)} books, not 1`);
    await page.key("Escape");
    await picture("gesture-shelved");
  });

  const onShelf = `${W}.invoke("shelves").then((all) => all.find((s) => s.name === ${JSON.stringify(SHELF)}).books)`;
  /**
   * Drags the cover of `book` onto the shelf in the menu with the mouse; checks, the button still
   * held, the picture under the pointer (`count` books) and the shelf marked as the place to drop.
   */
  const dragToShelf = async (book, count, name) => {
    await page.eval(`(document.querySelectorAll(".said-place .toast-close").forEach((b) => b.click()), 0)`);
    await page.eval(`(document.querySelector('[data-book="${book}"] .cover').scrollIntoView({ block: "center", behavior: "instant" }), 0)`);
    // (the cover's place read once the scroll is over)
    await sleep(700);
    const from = await page.eval(`(() => { const r = document.querySelector('[data-book="${book}"] .cover').getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()`);
    const to = await page.eval(`${W}.at(${W}.find(".sidebar .nav-shelf", ${JSON.stringify(SHELF)}))`);
    let seen = null;
    // (what gives a drag up while the button is held, `dragging.ts`: another program brought to the
    // front, or the computer's own mouse moved over the window, its button not held. The picture
    // below may take ten seconds, and a person may be at the computer: session 68)
    await page.eval(`(() => {
      const gaveUp = (window.__gaveUp = []);
      const note = (e) => { if (e.type !== "pointermove" || !(e.buttons & 1)) gaveUp.push(e.type + (e.type === "pointermove" ? " with no button held at " + Math.round(e.clientX) + "," + Math.round(e.clientY) : "")); };
      window.__noteGaveUp?.();
      for (const type of ["blur", "pointercancel", "pointermove"]) window.addEventListener(type, note, true);
      window.__noteGaveUp = () => { for (const type of ["blur", "pointercancel", "pointermove"]) window.removeEventListener(type, note, true); };
    })()`);
    let gaveUp = "";
    await page.drag(from, to, async () => {
      await page.eval(`(window.__gaveUp.length = 0, 0)`);
      seen = await page.eval(
        `({ picture: document.querySelector(".drag-picture")?.textContent ?? null, image: !!document.querySelector(".drag-picture img"), over: ${W}.find(".sidebar .nav-shelf", ${JSON.stringify(SHELF)})?.dataset.drop ?? null, dropping: !!document.querySelector(".sidebar.dropping") })`,
      );
      await picture(name);
      gaveUp = await page.eval(
        `(window.__noteGaveUp(), document.querySelector(".drag-picture") ? "" : \`; the drag was given up while the button was held, before it was let go: \${[...new Set(window.__gaveUp)].slice(0, 4).join("; ") || "nothing seen"}\`)`,
      );
    });
    if (!seen.dropping) throw new Error("while the cover was dragged, the menu's column showed no place to drop on");
    if (!seen.image) throw new Error("no picture of the cover under the pointer");
    if (seen.over !== "over") throw new Error(`the shelf under the pointer is not marked (data-drop: ${JSON.stringify(seen.over)})`);
    if (count > 1 && !new RegExp(`\\b${count}\\b`).test(seen.picture ?? "")) throw new Error(`the picture under the pointer does not say ${count} books: ${JSON.stringify(seen.picture)}`);
    if (!(await until(`!document.querySelector(".drag-picture") && !document.querySelector(".sidebar.dropping")`, 5000)))
      throw new Error("the picture or the places to drop on stayed once the books were dropped");
    if (!(await until(`${W}.find(".said-place .toast button", ${JSON.stringify(words.like("gesture.undo"))})`))) throw new Error(`no message with “Undo” after the drop${gaveUp}`);
    return seen;
  };

  await step("drag", "a cover dragged onto the shelf with the mouse", async () => {
    await toLibrary();
    const book = (await page.eval(`${W}.wall()`))[7];
    await dragToShelf(book, 1, "gesture-drag");
    if (!(await until(`${onShelf}.then((b) => b.length === 2 && b.includes(${book}))`))) throw new Error(`the shelf holds ${JSON.stringify(await page.eval(onShelf))}, not ${dragged} and ${book}`);
    // a click after the drag stays the page's: the book was not opened by the button let go
    if (await page.eval(`!!document.querySelector(".book-page")`)) throw new Error("the button let go over the shelf opened a book");
    await picture("gesture-dragged");
    return `book ${book}`;
  });

  await step("drag-three", "three books chosen (Ctrl, then Shift and a click), dragged onto the shelf with the mouse", async () => {
    const wall = await page.eval(`${W}.wall()`);
    const three = wall.slice(10, 13);
    await page.clickOn(`[data-book="${three[0]}"] .cover`, ctrl);
    await page.clickOn(`[data-book="${three[2]}"] .cover`, shift);
    if (!(await until(`document.querySelector(".selection-bar .selection-count")?.textContent.includes("3")`)))
      throw new Error(`the bar of the books chosen does not say 3: "${await page.eval(`document.querySelector(".selection-bar")?.textContent ?? "no bar"`)}"`);
    const seen = await dragToShelf(three[1], 3, "gesture-drag-three");
    if (!(await until(`${onShelf}.then((b) => b.length === 5 && ${JSON.stringify(three)}.every((id) => b.includes(id)))`)))
      throw new Error(`the shelf holds ${JSON.stringify(await page.eval(onShelf))}, not the three books too`);
    // (the books chosen stay chosen once dropped)
    if (!(await page.eval(`document.querySelector(".selection-bar .selection-count")?.textContent.includes("3")`))) throw new Error("the three books are no longer chosen after the drop");
    await picture("gesture-dragged-three");
    await page.key("Escape");
    return `books ${three.join(", ")}; under the pointer “${seen.picture}”`;
  });

  let merged = null;
  await step("merge", "two books chosen, made one", async () => {
    await page.key("Escape");
    await page.eval(`(document.querySelectorAll(".said-place .toast-close").forEach((b) => b.click()), 0)`);
    const wall = await page.eval(`${W}.wall()`);
    merged = [wall[8], wall[9]];
    const countBefore = await page.eval(`${W}.count()`);
    await page.clickOn(`[data-book="${merged[0]}"] .cover`, ctrl);
    await page.clickOn(`[data-book="${merged[1]}"] .cover`, ctrl);
    await coverMenu(merged[1], "merge");
    if (!(await until(`document.querySelector('[role="dialog"].merge-books, .merge-books[role="dialog"]')`, 20_000))) throw new Error("the dialog of two books made one was not drawn");
    if (!(await until(`!document.querySelector('[role="dialog"].merge-books button[type=submit]')?.disabled`, 20_000))) throw new Error("the two books were not compared");
    await picture("gesture-merge-dialog");
    await press(`[role="dialog"] button`, "merge.apply");
    if (!(await until(`${W}.count().then((n) => n === ${countBefore - 1})`, 90_000))) throw new Error(`the library holds ${await page.eval(`${W}.count()`)} books, not ${countBefore - 1}`);
    await sleep(500);
    await picture("gesture-merged");
    return `${countBefore - 1} books`;
  });

  await step("attach", "a file attached to the book added: dropped onto its page", async () => {
    await page.key("Escape");
    await page.eval(`(document.querySelectorAll(".said-place .toast-close").forEach((b) => b.click()), 0)`);
    await page.clickOn(`[data-book="${added.id}"] .cover`);
    if (!(await until(`document.querySelector(".book-page")`))) throw new Error("the book's page was not drawn");
    await sleep(800);
    const at = await page.eval(`${W}.at(document.querySelector(".book-page .book-main"))`);
    await page.eval(`${W}.drop([${JSON.stringify(attachCopy)}], ${at[0]}, ${at[1]})`);
    const format = extname(attached).slice(1).toUpperCase();
    if (!(await until(`${W}.lines([${added.id}]).then((l) => l[0]?.formats?.includes(${JSON.stringify(format)}))`, 30_000)))
      throw new Error(`the book has no ${format}: ${JSON.stringify(await page.eval(`${W}.lines([${added.id}]).then((l) => l[0]?.formats)`))}`);
    await picture("gesture-attached");
    return format;
  });

  await step("convert", "the book added converted, from its page", async () => {
    const has = await page.eval(`${W}.lines([${added.id}]).then((l) => l[0].formats)`);
    // (since session 49 a format is converted from its file's "⋯" on the book's page: its menu
    // offers "Convert to …", one entry a format)
    const from = has.includes("EPUB") ? "EPUB" : has[0];
    const more = await page.eval(
      `(() => { const row = [...document.querySelectorAll(".book-page .book-file")].find((r) => r.querySelector(".book-file-format")?.textContent.trim() === ${JSON.stringify(from)}); const b = row?.querySelector(".book-more"); return b ? ${W}.at(b) : null; })()`,
    );
    if (!more) throw new Error(`no "⋯" beside the ${from} file on the book's page`);
    await page.click(more[0], more[1]);
    await sleep(400);
    const offered = await page.eval(`[...document.querySelectorAll(".context-menu button[data-key^='convert-']")].filter((b) => !b.disabled).map((b) => b.dataset.key.slice(8))`);
    const to = ["KEPUB", "AZW3", "MOBI", "PDF"].find((f) => offered.includes(f) && !has.includes(f)) ?? offered.find((f) => !has.includes(f));
    if (!to) throw new Error(`no format to convert into (offered: ${offered.join(", ")}; the book has ${has.join(", ")})`);
    await picture("gesture-convert-offered");
    await press(`.context-menu button[data-key="convert-${to}"]`);
    if (!(await until(`${W}.lines([${added.id}]).then((l) => l[0]?.formats?.includes(${JSON.stringify(to)}))`, 180_000))) throw new Error(`the book has no ${to} after three minutes`);
    await sleep(800);
    await picture("gesture-converted");
    return `into ${to}`;
  });

  await step("read", "the book added read, a page turned", async () => {
    await press(".book-page .book-read button");
    if (!(await until(`document.querySelector(".reading-turn-right") || document.querySelector(".reading-note[role=alert]")`, 30_000))) throw new Error("the reader did not open the book");
    if (await page.eval(`!!document.querySelector(".reading-note[role=alert]")`))
      throw new Error(`the reader failed: ${await page.eval(`document.querySelector(".reading-note[role=alert]").textContent`)}`);
    await sleep(1500);
    const first = await picture("gesture-reading");
    let turned = false;
    for (let i = 0; i < 3 && !turned; i++) {
      await press(".reading-turn-right");
      await sleep(1200);
      const next = await picture(`gesture-read-turn-${i + 1}`);
      turned = !next.equals(first);
    }
    if (!turned) throw new Error("the page shown did not change after turning it");
    await picture("gesture-read-page-turned");
  });

  // ---- A reading life (docs/READING-LIFE.md; scripts/life-steps.mjs)
  await page.key("Escape");
  await lifeSteps({ W, page, step, press, until, picture, undoKey, toLibrary, nav, coverMenu, words, copy, sleep, book: () => added.id, hardcover, key: HARDCOVER_KEY });

  // ---- The reader (docs/READER.md; scripts/reader-steps.mjs)
  await readerSteps({ W, page, step, press, until, picture, typeText, toLibrary, words, copy, sources, out, sleep });

  // ---- A cover on a white page: what is offered where covers are chosen
  await coverSteps({ W, page, step, press, until, picture, toLibrary, words, copy });

  await step("rename", "every folder renamed Author/Title (Settings, My library), then taken back by Ctrl+Z", async () => {
    await page.key("Escape");
    await toLibrary();
    await page.clickOn(".sidebar .settings-entry");
    // (Settings in parts since session 50: the renaming is in "My library")
    await press(".settings-parts button", "settings.parts.library");
    // the folders still numbered: an earlier write of a card takes the number away (the tag renamed)
    const still = numbered.filter((n) => existsSync(join(copy.library, n.author, n.numbered)));
    if (!still.length) throw new Error("no folder numbered as calibre numbers them is left to rename");
    const stillNumbered = () => still.filter((n) => existsSync(join(copy.library, n.author, n.numbered))).length;
    const stillPlain = () => still.filter((n) => existsSync(join(copy.library, n.author, n.title))).length;
    await press("main.content button", "rename.open");
    if (!(await until(`${W}.find("main.content button", ${JSON.stringify(words.like("rename.apply"))}) || ${W}.find("main.content p", ${JSON.stringify(words.like("rename.nothing"))})`, 60_000)))
      throw new Error("the renaming showed no plan");
    await picture("gesture-rename-plan");
    // The button pressed at its place, as a hand presses it (sessions 46 and 57 saw this press do
    // nothing once in three, and clicked the button from the page instead): what the page received
    // is noted, and a press that set nothing going is said, with it.
    const applyLike = JSON.stringify(words.like("rename.apply"));
    await page.eval(
      `(${W}.received = [], ["pointerdown", "mousedown", "pointerup", "mouseup", "click"].forEach((type) => document.addEventListener(type, (e) => ${W}.received.push(type + " on " + (e.target.closest?.("button")?.textContent.trim().slice(0, 30) || e.target.tagName)), { capture: true, once: true })), 0)`,
    );
    await press("main.content button", "rename.apply");
    const renaming = Date.now();
    // (the renaming says it is under way at once: its button is disabled, the bar of work below)
    const started = await until(`!${W}.find("main.content button", ${applyLike}) || ${W}.find("main.content button", ${applyLike}).disabled`, 5000);
    if (!started && stillPlain() === 0)
      throw new Error(`the press on “${words.text("rename.apply")}” set nothing going; the page received: ${(await page.eval(`${W}.received.join(", ")`)) || "nothing"}`);
    const received = await page.eval(`${W}.received.join(", ")`);
    while (stillPlain() !== still.length && Date.now() - renaming < 120_000) {
      await answerDialogs();
      await sleep(300);
    }
    if (!(await until(`${W}.find(".said-place .toast", ${JSON.stringify(words.like("gesture.rename"))})`, 30_000)))
      throw new Error(`no message "${words.text("gesture.rename")}" after the renaming (shown: ${JSON.stringify(await page.eval(`${W}.toasts()`))})`);
    if (stillPlain() !== still.length) throw new Error(`${stillPlain()} of the ${still.length} numbered folders are named Author/Title after the renaming`);
    await picture("gesture-renamed");
    await undoKey();
    const back = Date.now();
    while (stillNumbered() !== still.length && Date.now() - back < 60_000) await sleep(300);
    if (stillNumbered() !== still.length) throw new Error(`Ctrl+Z put back ${stillNumbered()} of the ${still.length} numbered folders`);
    await sleep(1000);
    await picture("gesture-rename-undone");
    return `${still.length} folders, back${still.length < numbered.length ? ` (${numbered.length - still.length} of the ${numbered.length} numbered at the start had lost their number before)` : ""}; the press: ${received}`;
  });

  // A book organized (session 60): from its cover's menu to the sources asked (the run's server
  // standing for them), validated, written, then taken back; what the index says of it checked
  // at each step. A book of the wall in English, so that Open Library's year is taken.
  const fieldsOf = (l) => ({
    title: l.title,
    authors: l.authors,
    series: l.series,
    seriesIndex: l.seriesIndex,
    tags: l.tags,
    languages: l.languages,
    pubdate: l.pubdate?.slice(0, 10) ?? null,
    comments: l.hasComments,
  });
  const differences = (a, b) => Object.keys(a).filter((k) => JSON.stringify(a[k]) !== JSON.stringify(b[k]));
  await step("organize", "a book organized: the sources asked (a server of the run standing for them), validated, written, then taken back", async () => {
    await page.key("Escape");
    await toLibrary();
    await page.eval(`(document.querySelectorAll(".said-place .toast-close").forEach((b) => b.click()), 0)`);
    const wall = await page.eval(`${W}.wall()`);
    const lines = await page.eval(`${W}.lines(${JSON.stringify(wall.slice(0, 60))})`);
    const book = lines.find((l) => l.id !== added?.id && !merged?.includes(l.id) && l.languages?.some((x) => /^en/.test(x)) && !l.pubdate?.startsWith("1901")) ?? lines[20];
    const before = fieldsOf(book);
    sources.asked.length = 0;
    await coverMenu(book.id, "organize");
    // a book chosen before coming is asked about at once (`SortCollect`, `direct`): the button
    // "Search the sources for 1 book" is pressed only if the page offers it instead
    const reviewed = `${W}.find("main.content button", ${JSON.stringify(words.like("sort.validate"))}) || ${W}.find("main.content button", ${JSON.stringify(words.like("sort.acceptCertain_one"))})`;
    const offer = `${W}.find("main.content button.primary", ${JSON.stringify(words.like("collect.start_one"))})`;
    await until(`!!(${reviewed}) || !!(${offer}) || !!document.querySelector("main.content progress")`, 15_000);
    if (await page.eval(`!(${reviewed}) && !!(${offer})`)) await press("main.content button.primary", "collect.start_one");
    // the sources asked, one service at a time with each one's pause: some ten seconds
    if (!(await until(reviewed, 180_000))) throw new Error(`the book was not brought to the review (the server was asked: ${sources.asked.join(", ") || "nothing"})`);
    if (!sources.asked.length) throw new Error("the review came with no source asked: the sources were not stood in for");
    await picture("gesture-organize-review");
    const certain = await page.eval(`!!${W}.find("main.content button", ${JSON.stringify(words.like("sort.acceptCertain_one"))})`);
    await press("main.content button", certain ? "sort.acceptCertain_one" : "sort.validate");
    if (!(await until(`${W}.find("main.content button", ${JSON.stringify(words.like("sort.apply_one"))})`))) throw new Error("no “Write 1 accepted book” once the book was accepted");
    await press("main.content button", "sort.apply_one");
    if (!(await until(`${W}.find("main.content button", ${JSON.stringify(words.like("sort.takeBack_one"))})`, 60_000))) throw new Error("no “Undo for 1 book” once the book was written");
    const written = fieldsOf(await page.eval(`${W}.lines([${book.id}]).then((l) => l[0])`));
    const changed = differences(before, written);
    if (written.pubdate !== "1901-01-01")
      throw new Error(`the date Open Library gave was not written: ${JSON.stringify(written.pubdate)} (was ${JSON.stringify(before.pubdate)}; changed: ${changed.join(", ") || "nothing"})`);
    await picture("gesture-organized");
    await press("main.content button", "sort.takeBack_one");
    const back = `${W}.lines([${book.id}]).then((l) => JSON.stringify((${fieldsOf.toString()})(l[0])) === ${JSON.stringify(JSON.stringify(before))})`;
    if (!(await until(back, 60_000)))
      throw new Error(`the book is not as it was once taken back: ${differences(before, fieldsOf(await page.eval(`${W}.lines([${book.id}]).then((l) => l[0])`))).join(", ")} differ`);
    await picture("gesture-organize-taken-back");
    const hosts = [...new Set(sources.asked.map((a) => a.split("/")[0]))];
    return `“${book.title}”: ${sources.asked.length} requests to the server (${hosts.join(", ")}); ${certain ? "certain, accepted" : "validated"}; written: ${changed.map((k) => `${k} ${JSON.stringify(before[k])} → ${JSON.stringify(written[k])}`).join(", ")}; taken back`;
  });

  // A book sent to an e-reader (session 60): a folder standing for a Kobo, given to Armarius as
  // the reader plugged in (ARMARIUS_DEVICE_DIR); the book sent from its cover's menu, its file
  // looked for in the folder, then the E-reader page.
  const filesIn = (folder) =>
    existsSync(folder)
      ? readdirSync(folder, { recursive: true, withFileTypes: true })
          .filter((e) => e.isFile())
          .map((e) => join(e.parentPath ?? e.path, e.name))
      : [];
  await step("send", "a book sent to an e-reader made from a folder", async () => {
    await page.key("Escape");
    await toLibrary();
    await page.eval(`(document.querySelectorAll(".said-place .toast-close").forEach((b) => b.click()), 0)`);
    const wall = await page.eval(`${W}.wall()`);
    const lines = await page.eval(`${W}.lines(${JSON.stringify(wall.slice(0, 40))})`);
    // the book added by the run, a real EPUB converted to KEPUB by then (the made-up library's
    // files are a few bytes standing for a book): what a Kobo is sent is then made for it
    const own = added ? await page.eval(`${W}.lines([${added.id}]).then((l) => l[0])`) : null;
    const book =
      (own && (await page.eval(`!!document.querySelector('[data-book="${own.id}"] .cover')`)) ? own : null) ??
      lines.find((l) => l.formats?.includes("EPUB") && l.id !== added?.id) ??
      lines.find((l) => l.formats?.length);
    if (!book) throw new Error("no book of the wall has a file to send");
    const held = new Set(filesIn(reader));
    await page.eval(`(document.querySelector('[data-book="${book.id}"] .cover').scrollIntoView({ block: "nearest" }), 0)`);
    await sleep(700);
    await page.clickOn(`[data-book="${book.id}"] .cover`, 0, "right");
    if (!(await until(`document.querySelector('.context-menu [data-key^="send-"]')`, 10_000)))
      throw new Error(`the cover's menu offers no reader to send to: ${await page.eval(`[...document.querySelectorAll(".context-menu button")].map((b) => b.dataset.key).join(", ") || "no menu"`)}`);
    await picture("gesture-send-menu");
    // (the run's own folder, or nothing: an e-reader really plugged in is in this menu too)
    const places = await page.eval(`[...document.querySelectorAll('.context-menu [data-key^="send-"]')].map((b) => ({ key: b.dataset.key, label: b.textContent }))`);
    const place = ownReader(places, reader);
    await press(`.context-menu [data-key="${place.replace(/[\\"]/g, "\\$&")}"]`);
    // (not a file still being written, under its name ending in ".part": `durable.rs`)
    const sent = () => filesIn(reader).filter((f) => !held.has(f) && !f.includes(`${join(reader, ".kobo")}`) && !f.endsWith(".part"));
    const waited = Date.now();
    while (!sent().length && Date.now() - waited < 120_000) {
      await answerDialogs();
      await sleep(500);
    }
    if (!sent().length) throw new Error(`no file came into the reader's folder in two minutes (messages: ${JSON.stringify(await page.eval(`${W}.toasts()`))})`);
    await sleep(1500);
    await picture("gesture-sent");
    await nav("nav.reader");
    // the page counts what the reader holds (its list below is of the books not on it yet)
    const holds = words.text("reader.holds_one").replace("{{n}}", "1").replace("{{mine}}", "1");
    if (!(await until(`document.querySelector("main.content")?.textContent.includes(${JSON.stringify(holds)})`, 30_000)))
      throw new Error(`the E-reader page does not say “${holds}”: ${await page.eval(`document.querySelector("main.content")?.textContent.slice(0, 300)`)}`);
    await picture("gesture-sent-reader");
    const size = sent().reduce((n, f) => n + statSync(f).size, 0);
    return `“${book.title}” (${book.formats.join(", ")}; ${Math.round(size / 1024)} kB sent) → ${sent()
      .map((f) => f.slice(reader.length + 1))
      .join(", ")}`;
  });

  // ---- Books sent by mail (docs/MAIL.md, session M3), to the run's own mail server

  const FROM = "someone@example.com";
  const TO = "someone@kindle.com";
  const PASSWORD = "a-made-up-password";
  const clearSaid = () => page.eval(`(document.querySelectorAll(".said-place .toast-close").forEach((b) => b.click()), 0)`);
  /** Waits for a message at the foot of the page that begins with `key`'s words; gives it. */
  const saidThat = async (key, timeout = 30_000) => {
    const toast = `${W}.find(".said-place .toast", ${JSON.stringify(words.like(key).slice(1))})`;
    if (!(await until(`!!(${toast})`, timeout))) throw new Error(`no message “${words.text(key)}” (shown: ${JSON.stringify(await page.eval(`${W}.toasts()`))})`);
    return page.eval(`${toast}.innerText.replace(/\\s+/g, " ").trim()`);
  };
  /** Waits for the server to have `count` messages. */
  const received = async (count, timeout = 60_000) => {
    const waited = Date.now();
    while (mail.messages.length < count && Date.now() - waited < timeout) {
      await answerDialogs();
      await sleep(200);
    }
    if (mail.messages.length !== count) throw new Error(`the mail server has ${mail.messages.length} messages, not ${count} (said: ${JSON.stringify(await page.eval(`${W}.toasts()`))})`);
    return mail.messages.at(-1);
  };
  /** What is typed in a field, in place of what it held. */
  const fill = async (selector, text) => {
    if (!(await page.clickOn(selector))) throw new Error(`no field ${selector}`);
    await page.key("a", { modifiers: ctrl, commands: ["selectAll"] });
    await typeText(text);
  };
  const toMailSettings = async () => {
    await page.key("Escape");
    await toLibrary();
    await clearSaid();
    await page.clickOn(".sidebar .settings-entry");
    if (!(await until(`document.querySelector(".settings-parts button")`))) throw new Error("the settings were not drawn");
    await press(".settings-parts button", "settings.parts.readers");
    if (!(await until(`document.querySelector("#t-mail")`))) throw new Error("Settings › E-readers has no part “By e-mail”");
  };
  /** A book's file as the library holds it. */
  const keptFile = async (id, format) => {
    const details = await page.eval(`${W}.invoke("book_details", { id: ${id} })`);
    const file = details.files.find((f) => f.format === format);
    if (!file) throw new Error(`the book has no ${format}: ${details.files.map((f) => f.format).join(", ")}`);
    return readFileSync(join(details.folder, file.name));
  };
  /** What must hold of a message that carried a book to the Kindle. */
  const addressed = (message, title, from = FROM) => {
    if (message.from !== from || message.to.join() !== TO || message.subject !== title) throw new Error(`the message is not the one asked: ${message.from} → ${message.to}: “${message.subject}”`);
    if (!message.file) throw new Error("the message carries no file");
  };
  /** An EPUB that left holds every page of the library's: its card's details alone may differ. */
  const wholeEpub = async (message, id) => {
    if (!/\.epub$/.test(message.file.name)) throw new Error(`the file attached is ${message.file.name}, not an EPUB`);
    const differ = epubDifferences(await keptFile(id, "EPUB"), message.file.bytes);
    const pages = differ.filter((name) => !/\.opf$|\.(jpe?g|png)$|cover|toc|nav/i.test(name));
    if (pages.length) throw new Error(`the EPUB received is not the library's: ${pages.join(", ")} differ`);
    return `${Math.round(message.file.bytes.length / 1024)} kB${differ.length ? `, the card's details written in (${differ.join(", ")})` : ", as the library has it"}`;
  };
  /** The key of the Kindle written to by mail, and its entry in a cover's menu: that one is pressed, no other. */
  let kindle = null;
  const byMail = () => `send-${kindle}`;
  /** A file dropped on the wall: the number of the book it makes. */
  const dropped = async (file) => {
    const newest = `${W}.invoke("library_ask", { question: { query: "", filters: {}, order: "added", descending: true, relevance: false } }).then((bytes) => [...new Uint32Array(bytes, 12, new DataView(bytes).getUint32(4, true))])`;
    const held = new Set(await page.eval(newest));
    const at = await page.eval(`${W}.at(document.querySelector("main.content"))`);
    await page.eval(`${W}.drop([${JSON.stringify(file)}], ${at[0]}, ${at[1]})`);
    if (!(await until(`${W}.count().then((n) => n === ${held.size + 1})`, 60_000))) throw new Error(`${basename(file)} dropped on the wall made no book`);
    return (await page.eval(newest)).find((id) => !held.has(id));
  };

  await step("mail-account", "a mail account typed, saved and tried (Settings › E-readers)", async () => {
    await toMailSettings();
    const part = 'section[aria-labelledby="t-mail"]';
    await fill(`${part} input[type="email"]`, FROM);
    // (left, the field of an address of no provider known asks for its server)
    await page.eval(`(document.activeElement.blur(), 0)`);
    if (!(await until(`document.querySelector('${part} input[placeholder="smtp.example.com"]')`, 5000))) throw new Error("no field for the server of a provider that is not in the list");
    await fill(`${part} input[placeholder="smtp.example.com"]`, "smtp.example.com");
    await fill(`${part} input[type="password"]`, PASSWORD);
    await picture("mail-account-typed");
    await press(`${part} button[type="submit"]`);
    const message = await received(1);
    await saidThat("mail.works");
    await picture("mail-account-tried");
    if (message.from !== FROM || message.to.join() !== FROM || message.file) throw new Error(`the check is not a message from the account to itself: ${message.from} → ${message.to}`);
    const settings = await page.eval(`${W}.invoke("get_settings")`);
    const account = { address: FROM, host: "smtp.example.com", port: 465, security: "tls", username: FROM };
    if (JSON.stringify(settings.mail, Object.keys(account)) !== JSON.stringify(account) || settings.hasMailPassword !== true) throw new Error(`the account kept is ${JSON.stringify(settings.mail)}`);
    if (JSON.stringify(settings).includes(PASSWORD)) throw new Error("the password came back to the window");
    const written = filesIn(copy.data).filter((file) => /\.json$/.test(file) && readFileSync(file, "utf8").includes(PASSWORD));
    if (settings.keysInVault && written.length) throw new Error(`the password is written in ${written.join(", ")}`);
    return `“${message.subject}” to itself; the password ${settings.keysInVault ? "in the system's store alone" : "in the settings' file (no store)"}`;
  });

  await step("mail-reader", "a Kindle added by hand, with its address", async () => {
    await press("main.content button", "mail.addReader");
    const form = 'form.mail-form:has(input[placeholder="someone@kindle.com"])';
    await fill(`${form} input[type="text"]`, "Kindle Scribe");
    await fill(`${form} input[type="email"]`, TO);
    await picture("mail-reader-typed");
    await press(`${form} button[type="submit"]`);
    if (!(await until(`${W}.invoke("readers_known").then((rs) => rs.some((r) => r.address === ${JSON.stringify(TO)}))`)))
      throw new Error(`no reader with that address: ${JSON.stringify(await page.eval(`${W}.toasts()`))}`);
    const known = (await page.eval(`${W}.invoke("readers_known")`)).find((r) => r.address === TO);
    kindle = known.key;
    if (!known.key.startsWith("mail:") || known.name !== "Kindle Scribe" || known.profile !== "kindle" || known.mailFormats[0] !== "EPUB")
      throw new Error(`the reader kept is ${JSON.stringify(known)}`);
    await until(`!document.querySelector(${JSON.stringify(form)})`, 5000);
    await page.eval(`(document.querySelector(".reader-colors li:last-child").scrollIntoView({ block: "center" }), 0)`);
    await picture("mail-reader-added");
    return `it takes ${known.mailFormats.join(", ")}`;
  });

  await step("mail-send", "the book added sent by mail, from its cover's menu", async () => {
    if (!added) throw new Error("no book was added by the run (the step add)");
    await toLibrary();
    await clearSaid();
    const before = mail.messages.length;
    await page.eval(`(document.querySelector('[data-book="${added.id}"] .cover').scrollIntoView({ block: "nearest" }), 0)`);
    await sleep(700);
    await page.clickOn(`[data-book="${added.id}"] .cover`, 0, "right");
    if (!(await until(`document.querySelector('.context-menu [data-key="${byMail()}"]')`, 5000))) throw new Error("the cover's menu does not offer the Kindle");
    await picture("mail-send-menu");
    // (the server takes its time: the line under way is seen, with its Stop)
    mail.wait = 5000;
    await press(`.context-menu [data-key="${byMail()}"]`);
    // (in a narrow window the column shows the bar alone, its words and its Stop once pressed)
    const line = `!!document.querySelector(".under-way .work-stop") && new RegExp(${JSON.stringify(words.like("work.mailing"))}).test(document.querySelector(".under-way .work-what").textContent.trim())`;
    const shown = await until(line, 4000);
    await picture("mail-under-way");
    mail.wait = 0;
    const message = await received(before + 1);
    if (!shown) throw new Error("nothing was shown under way while the book was sent");
    const title = (await page.eval(`${W}.lines([${added.id}])`))[0].title;
    addressed(message, title);
    const told = await saidThat("mail.sent_one");
    await picture("mail-sent");
    if (!(await until(`${W}.invoke("readers_known").then((rs) => rs.find((r) => r.key === ${JSON.stringify(kindle)}).books.includes(${added.id}))`)))
      throw new Error("the library does not remember the book sent to that reader");
    if (!(await until(`document.querySelector('[data-book="${added.id}"] .reader-dot, [data-book="${added.id}"] [class*="dot"]')`, 10_000)))
      throw new Error("the book's cover shows no dot for that reader");
    return `${message.file.name}, ${await wholeEpub(message, added.id)}; said: “${told}”`;
  });

  // A book of the run's own, that has nothing a Kindle takes by mail (its card comes from its name)
  const LETTERS = "The Lamp by the Harbour";
  const fb2 = join(inbox, `${LETTERS} - Ada Example.fb2`);
  // (kept here too: a book added leaves the inbox, and `discover-added` makes its own from this one)
  const lampText = `<?xml version="1.0" encoding="utf-8"?><FictionBook xmlns="http://www.gribuser.ru/xml/fictionbook/2.0"><description><title-info><genre>prose</genre><author><first-name>Ada</first-name><last-name>Example</last-name></author><book-title>${LETTERS}</book-title><lang>en</lang></title-info></description><body>${[1, 2, 3].map((n) => `<section><title><p>Chapter ${n}</p></title>${"<p>The lamp was lit every evening, and the boats came in one after the other.</p>".repeat(40)}</section>`).join("")}</body></FictionBook>`;
  writeFileSync(fb2, lampText);
  let lamp = null;
  await step("mail-convert", "a book that has only an FB2 sent by mail: converted first, once asked", async () => {
    await toLibrary();
    await clearSaid();
    lamp = await dropped(fb2);
    const has = await page.eval(`${W}.lines([${lamp}]).then((l) => l[0].formats)`);
    if (has.join() !== "FB2") throw new Error(`the book has ${has.join(", ")}, not an FB2 alone`);
    if (!(await until(`document.querySelector('[data-book="${lamp}"] .cover')`))) throw new Error("the wall does not show the book");
    const before = mail.messages.length;
    await coverMenu(lamp, byMail());
    if (!(await until(`document.querySelector(".confirming")`, 1900))) throw new Error("no question before the conversion");
    await picture("mail-convert-asked");
    const message = await received(before + 1, 180_000);
    addressed(message, LETTERS);
    await saidThat("mail.sent_one");
    await picture("mail-converted-sent");
    const now = await page.eval(`${W}.lines([${lamp}]).then((l) => l[0].formats)`);
    if (!now.includes("EPUB")) throw new Error(`the library did not keep the EPUB made: ${now.join(", ")}`);
    return `FB2 → ${message.file.name}, ${await wholeEpub(message, lamp)}`;
  });

  const pdf = join(inbox, "lamp.pdf");
  writeFileSync(
    pdf,
    "%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 420 595]>>endobj\ntrailer<</Root 1 0 R>>\n%%EOF\n",
  );
  await step("mail-one-file", "one file sent by mail from its own menu, on the book's page", async () => {
    if (!lamp) throw new Error("the book of the step mail-convert is needed");
    await toLibrary();
    await clearSaid();
    await page.clickOn(`[data-book="${lamp}"] .cover`);
    if (!(await until(`document.querySelector(".book-page")`))) throw new Error("the book's page was not drawn");
    await sleep(800);
    const at = await page.eval(`${W}.at(document.querySelector(".book-page .book-main"))`);
    await page.eval(`${W}.drop([${JSON.stringify(pdf)}], ${at[0]}, ${at[1]})`);
    const more = (format) =>
      `(() => { const row = [...document.querySelectorAll(".book-page .book-file")].find((r) => r.querySelector(".book-file-format")?.textContent.trim() === "${format}"); const b = row?.querySelector(".book-more"); return b ? ${W}.at(b) : null; })()`;
    if (!(await until(more("PDF"), 30_000))) throw new Error("the PDF was not attached");
    await clearSaid();
    const offered = async (format) => {
      const at = await page.eval(more(format));
      await page.click(at[0], at[1]);
      await sleep(400);
      return page.eval(`[...document.querySelectorAll(".context-menu [data-key^='mail-']")].map((b) => b.dataset.key)`);
    };
    // (a Kindle takes no FB2 by mail: that file's menu does not offer it)
    if ((await offered("FB2")).length) throw new Error("the FB2 is offered to a Kindle by mail");
    await page.key("Escape");
    if (!(await page.eval(`!!document.querySelector(".book-page")`))) throw new Error("Escape closed the page with the menu");
    if ((await offered("PDF")).join() !== `mail-${kindle}`) throw new Error("the PDF's menu does not offer the Kindle");
    await picture("mail-one-file-menu");
    const before = mail.messages.length;
    await press(`.context-menu [data-key="mail-${kindle}"]`);
    const message = await received(before + 1);
    addressed(message, LETTERS);
    await saidThat("mail.sent_one");
    await picture("mail-one-file-sent");
    if (!/\.pdf$/.test(message.file.name) || !message.file.bytes.equals(await keptFile(lamp, "PDF")))
      throw new Error(`the file received is not the PDF, byte for byte: ${message.file.name}, ${message.file.bytes.length} bytes`);
    return `${message.file.name}, the same ${message.file.bytes.length} bytes, though the book has an EPUB`;
  });

  await step("mail-stop", "two books chosen sent by mail, stopped after the first", async () => {
    await page.key("Escape");
    await toLibrary();
    await clearSaid();
    const before = mail.messages.length;
    await page.clickOn(`[data-book="${lamp}"] .cover`, ctrl);
    await page.clickOn(`[data-book="${added.id}"] .cover`, ctrl);
    if (!(await until(`document.querySelector(".selection-bar .selection-count")?.textContent.includes("2")`))) throw new Error("the bar of the books chosen does not say 2");
    await picture("mail-chosen");
    // (one place to send to: the button sends; several: it opens their list)
    await press(".selection-bar button", null, { words: `${words.like("menu.sendTo")}|${words.like("menu.mailTo")}` });
    if (await until(`document.querySelector(".context-menu")`, 1500)) {
      await picture("mail-chosen-places");
      mail.wait = 6000;
      await press(`.context-menu [data-key="${kindle}"]`);
    } else mail.wait = 6000;
    const stop = `document.querySelector(".under-way .work-stop")`;
    if (!(await until(`!!(${stop})`, 3500))) throw new Error("no Stop beside the sending under way");
    if (!(await page.eval(`!!${stop}.offsetWidth`))) {
      await page.clickOn(".under-way-open");
      if (!(await until(`!!${stop}?.offsetWidth`, 1500))) throw new Error("the narrow column does not open on what is under way");
      await sleep(300);
      await picture("mail-under-way-opened");
    }
    const at = await page.eval(`${W}.at(${stop})`);
    await page.click(at[0], at[1]);
    await saidThat("mail.cancelled");
    mail.wait = 0;
    await sleep(1500);
    await picture("mail-stopped");
    if (mail.messages.length !== before + 1) throw new Error(`${mail.messages.length - before} books left, not the first alone`);
    await page.key("Escape");
    return `“${mail.messages.at(-1).subject}” left, the other did not`;
  });

  await step("mail-unsure", "a message the server takes whole and never confirms: said apart", async () => {
    await toLibrary();
    await clearSaid();
    const before = mail.messages.length;
    mail.next = "hang up";
    await coverMenu(added.id, byMail());
    const told = await saidThat("mail.unsure");
    await picture("mail-unsure");
    if (mail.messages.length !== before || mail.unanswered.length !== 1) throw new Error("the server was not given the message once, or it was sent again");
    return `said: “${told}”`;
  });

  await step("mail-reader-page", "the E-reader page once the folder is unplugged: the Kindle and its books", async () => {
    renameSync(reader, `${reader}-unplugged`);
    await nav("nav.reader");
    const known = await until(`document.querySelector(".reader-known")?.textContent.includes(${JSON.stringify(TO)})`, 20_000);
    await picture("mail-reader-page");
    if (known) return page.eval(`[...document.querySelectorAll(".reader-known li")].find((li) => li.textContent.includes(${JSON.stringify(TO)})).innerText.replace(/\\s+/g, " ").trim()`);
    throw new Error("the page does not list the Kindle");
  });

  await step("mail-removed", "the mail account removed", async () => {
    await toMailSettings();
    await press('section[aria-labelledby="t-mail"] button', "settings.remove");
    if (!(await until(`${W}.invoke("get_settings").then((s) => s.mail === null && s.hasMailPassword === false)`))) throw new Error("the account is still kept");
    await picture("mail-removed");
  });

  // ---- Signed in without a password (docs/MAIL.md, session M6), at a Google and a Microsoft of the run's

  const MAIL_PART = 'section[aria-labelledby="t-mail"]';
  const settingsNow = () => page.eval(`${W}.invoke("get_settings")`);
  /** A picture of the mail account's part, whole: it is the last of the page, under the readers. */
  const partPicture = async (name) => {
    await page.eval(`(document.querySelector('${MAIL_PART}').scrollIntoView({ block: "end" }), 0)`);
    await picture(name);
  };
  const partSays = async (key, values = {}, timeout = 15_000) => {
    const said = Object.entries(values).reduce((text, [name, value]) => text.replaceAll(`{{${name}}}`, value), words.text(key));
    // (the marks that isolate a value in a text read from right to left are not the words')
    if (!(await until(`document.querySelector('${MAIL_PART}')?.textContent.replace(/[\\u2066-\\u2069]/g, "").includes(${JSON.stringify(said)})`, timeout)))
      throw new Error(`“By e-mail” does not say “${said}”: ${await page.eval(`document.querySelector('${MAIL_PART}')?.innerText`)}`);
  };
  /** The address of the provider's page, as the window is given it: a run opens no browser. */
  let listened = false;
  const pageGiven = async () => {
    if (!(await until(`!!${W}.signInAt`, 10_000))) throw new Error(`no address was given for the provider's page (said: ${JSON.stringify(await page.eval(`${W}.toasts()`))})`);
    return page.eval(`${W}.signInAt`);
  };
  /** Presses a provider's button, and waits to be waited for. */
  const askSignIn = async (provider) => {
    if (!listened)
      await page.eval(
        `(() => { const i = window.__TAURI_INTERNALS__; return i.invoke("plugin:event|listen", { event: "mail-sign-in", target: { kind: "Any" }, handler: i.transformCallback((e) => { ${W}.signInAt = e.payload; }) }).then(() => 0); })()`,
      );
    listened = true;
    await page.eval(`(${W}.signInAt = null, 0)`);
    await press(`${MAIL_PART} .sign-in-${provider}`);
    await partSays("settings.signInWaiting");
  };
  /** The user, in their browser: says yes on the provider's page, and is told so by Armarius's own. */
  const sayYes = async () => {
    const told = await providers.follow(await pageGiven());
    if (!told.includes(words.text("settings.signInDone"))) throw new Error(`the page the user came back to says: ${told}`);
  };
  /** Signed in at a provider, as the settings the window is given say it, and nothing of the leave in them nor in a file. */
  const signedInAs = async (provider, account) => {
    if (!(await until(`${W}.invoke("get_settings").then((s) => s.mail?.signIn === "${provider}" && s.hasMailSession)`)))
      throw new Error(`not signed in: ${JSON.stringify((await settingsNow()).mail)}`);
    await partSays("mail.signedInWith", { provider: { google: "Google", microsoft: "Microsoft" }[provider] });
    const settings = await settingsNow();
    if (JSON.stringify(settings.mail, Object.keys(account)) !== JSON.stringify(account) || settings.hasMailPassword) throw new Error(`the account kept is ${JSON.stringify(settings.mail)}`);
    const tokens = providers.leaves.flatMap((leave) => leave.tokens.flatMap((token) => [token.access, token.refresh]));
    const holds = (text) => tokens.some((token) => text.includes(`"${token}"`));
    if (holds(JSON.stringify(settings))) throw new Error("the leave came to the window");
    const written = filesIn(copy.data).filter((file) => /\.json$/.test(file) && holds(readFileSync(file, "utf8")));
    if (settings.keysInVault && written.length) throw new Error(`the leave is written in ${written.join(", ")}`);
    return settings.keysInVault ? "the leave in the system's store alone" : "the leave in the settings' file (no store)";
  };
  /** Waits for Gmail to have `count` messages. */
  const gmailed = async (count) => {
    const waited = Date.now();
    while (providers.messages.length < count && Date.now() - waited < 60_000) await sleep(200);
    if (providers.messages.length !== count) throw new Error(`Gmail has ${providers.messages.length} messages, not ${count} (said: ${JSON.stringify(await page.eval(`${W}.toasts()`))})`);
    return providers.messages.at(-1);
  };
  const noFault = () => {
    if (providers.faults.length) throw new Error(`asked as the providers do not take it: ${providers.faults.join("; ")}`);
  };
  const signOut = async (name) => {
    await press(`${MAIL_PART} button`, "settings.signOut");
    if (!(await until(`${W}.invoke("get_settings").then((s) => s.mail === null && !s.hasMailSession && !s.hasMailPassword)`))) throw new Error("the account is still kept");
    if (!(await until(`!!document.querySelector('${MAIL_PART} input[type="email"]')`))) throw new Error("the form is not back once signed out");
    await partPicture(name);
    noFault();
  };

  await step("mail-google", "signed in at Google without a password, stopped a first time", async () => {
    await toMailSettings();
    await fill(`${MAIL_PART} input[type="email"]`, GMAIL);
    if (await page.eval(`!!document.querySelector('${MAIL_PART} .sign-in-microsoft')`)) throw new Error("Microsoft's button is there for an address of Gmail's");
    await partPicture("mail-google-offered");
    await askSignIn("google");
    await pageGiven();
    await partPicture("mail-google-waiting");
    await press(`${MAIL_PART} button`, "folder.stop");
    if (!(await until(`!!document.querySelector('${MAIL_PART} .sign-in-google')`))) throw new Error("the button is not back once stopped");
    if ((await settingsNow()).mail) throw new Error("an account was kept though the sign-in was stopped");
    if (await page.eval(`document.querySelector('${MAIL_PART} input[type="email"]').value !== ${JSON.stringify(GMAIL)}`)) throw new Error("what was typed is gone once stopped");
    await askSignIn("google");
    await sayYes();
    const kept = await signedInAs("google", { address: GMAIL, host: "smtp.gmail.com", port: 465, security: "tls", username: GMAIL });
    await partPicture("mail-google-signed-in");
    await press(`${MAIL_PART} button`, "mail.check");
    const message = await gmailed(1);
    await saidThat("mail.works");
    await partPicture("mail-google-tried");
    if (message.from !== GMAIL || message.to.join() !== GMAIL || message.file) throw new Error(`the check is not a message from the account to itself: ${message.from} → ${message.to}`);
    noFault();
    return `${kept}; tried: “${message.subject}” to itself`;
  });

  await step("mail-google-send", "the book added sent through Gmail, from its cover's menu", async () => {
    if (!added || !kindle) throw new Error("the book of the step add and the Kindle of the step mail-reader are needed");
    await toLibrary();
    await clearSaid();
    const before = mail.messages.length;
    await coverMenu(added.id, byMail());
    const message = await gmailed(2);
    const told = await saidThat("mail.sent_one");
    await picture("mail-google-sent");
    addressed(message, (await page.eval(`${W}.lines([${added.id}])`))[0].title, GMAIL);
    if (mail.messages.length !== before) throw new Error("the message went to the mail server too");
    noFault();
    return `${message.file.name}, ${await wholeEpub(message, added.id)}; said: “${told}”`;
  });

  await step("mail-google-lost", "the leave taken back at Google: said, and the way back to the sign-in", async () => {
    await toLibrary();
    await clearSaid();
    providers.endLeaves();
    await coverMenu(added.id, byMail());
    const told = await saidThat("mail.failed");
    await picture("mail-google-lost");
    if (providers.messages.length !== 2) throw new Error("a message left with a leave taken back");
    const settings = await settingsNow();
    if (settings.hasMailSession || settings.mail?.signIn !== "google") throw new Error(`the settings do not say the leave is over: ${JSON.stringify([settings.mail, settings.hasMailSession])}`);
    await press(".said-place .toast button:not(.toast-close)", null, { words: words.like("settings.title") });
    await partSays("mail.signInEnded", { provider: "Google", address: GMAIL });
    await picture("mail-google-way-back");
    await partPicture("mail-google-sign-in-again");
    await askSignIn("google");
    await sayYes();
    await signedInAs("google", { address: GMAIL });
    await toLibrary();
    await clearSaid();
    await coverMenu(added.id, byMail());
    await gmailed(3);
    await saidThat("mail.sent_one");
    noFault();
    return `said: “${told}”; signed in again, the book leaves`;
  });

  await step("mail-google-out", "signed out: the account removed, and Google told", async () => {
    await toMailSettings();
    await signOut("mail-google-signed-out");
    if (providers.leaves.some((leave) => leave.live)) throw new Error("Google was not told that the leave is over");
  });

  await step("mail-microsoft", "signed in at Microsoft without a password, tried, then signed out", async () => {
    await toMailSettings();
    await fill(`${MAIL_PART} input[type="email"]`, OUTLOOK);
    if (await page.eval(`!!document.querySelector('${MAIL_PART} .sign-in-google, ${MAIL_PART} input[type="password"]')`)) throw new Error("Outlook.com is offered Google's button, or a password");
    await partPicture("mail-microsoft-offered");
    await askSignIn("microsoft");
    await sayYes();
    const kept = await signedInAs("microsoft", { address: OUTLOOK, host: "smtp-mail.outlook.com", port: 587, security: "starttls", username: OUTLOOK });
    await partPicture("mail-microsoft-signed-in");
    // (its messages go to the run's mail server, which has no sign-in: the token is tried in the Rust's tests)
    const before = mail.messages.length;
    await press(`${MAIL_PART} button`, "mail.check");
    const message = await received(before + 1);
    await saidThat("mail.works");
    await partPicture("mail-microsoft-tried");
    if (message.from !== OUTLOOK || message.to.join() !== OUTLOOK) throw new Error(`the check is not a message from the account to itself: ${message.from} → ${message.to}`);
    await clearSaid();
    await signOut("mail-microsoft-signed-out");
    return `${kept}; tried: “${message.subject}” to itself`;
  });

  // ---- An assistant (docs/CONNECTOR.md): a client of the run's own, on the copy's data folder

  const assistants = [];
  /** An assistant that starts `Armarius --mcp`, as the real ones do. */
  const assistant = async (name, revision) => {
    const one = await Assistant.start(app, { ...assistantHow, name, version: "1.0", revision });
    assistants.push(one);
    return one;
  };
  const assistantHow = { data: copy.data, env: { WEBVIEW2_USER_DATA_FOLDER: copy.webview } };
  const connectorNow = () => page.eval(`${W}.invoke("get_settings").then((s) => s.connector)`);
  const toAssistant = async () => {
    await page.key("Escape");
    await toLibrary();
    await clearSaid();
    await page.clickOn(".sidebar .settings-entry");
    if (!(await until(`document.querySelector(".settings-parts button")`))) throw new Error("the settings were not drawn");
    await press(".settings-parts button", "settings.parts.assistant");
    if (!(await until(`document.querySelector("#t-assistant")`))) throw new Error("Settings › Assistant was not drawn");
  };
  /** Presses the switch of an area, by its words: its place in the list changes with each area more. */
  const tick = (area) => press(".connector-areas label", `connector.areas.${area}`);
  /** The lines of "Asked today", the newest first. */
  const askedToday = () => page.eval(`[...document.querySelectorAll(".connector-calls li")].map((li) => li.innerText.replace(/\\s+/g, " ").trim())`);
  /** The end of the part, where what is asked is shown. */
  const toItsEnd = () => page.eval(`(document.querySelector(".connector-calls li:last-child, #t-calls").scrollIntoView({ block: "center" }), 0)`);

  await step("connector-on", "the connector turned on (Settings › Assistant)", async () => {
    const refused = new Assistant(app, assistantHow);
    const end = await refused.leave();
    if (end.code !== 1 || !end.said.startsWith("connectorOff:")) throw new Error(`an assistant was not refused while the connector is off: ${JSON.stringify(end)}`);
    await toAssistant();
    if ((await connectorNow()).on) throw new Error("the connector is on before it is turned on");
    await picture("connector-off");
    await page.clickOn(".connector-switch input");
    if (!(await until(`${W}.invoke("connector_state").then((s) => s.listening)`))) throw new Error("nothing listens once it is turned on");
    const { on, areas } = await connectorNow();
    if (!on || !areas.library || !areas.firstLines || areas.fields || areas.organize || areas.discover || areas.themes || areas.layout)
      throw new Error(`turned on, it allows ${JSON.stringify(areas)}`);
    if (!(await until(`document.querySelector(".connector-copy pre")?.textContent.includes("--mcp")`, 5000))) throw new Error("what to give Claude Desktop is not shown");
    await picture("connector-on");
    const given = JSON.parse(await page.eval(`document.querySelector(".connector-copy pre").textContent`)).mcpServers.armarius;
    if (resolve(given.command) !== app || given.args.join() !== ["--mcp", "--data-dir", copy.data].join())
      throw new Error(`what is given to Claude Desktop does not start this Armarius: ${JSON.stringify(given)}`);
    // the one file for Claude Desktop, asked for by its command (its button opens the system's dialog)
    const file = await page.eval(`${W}.invoke("connector_bundle", { path: ${JSON.stringify(join(out, "Armarius.mcpb"))} })`);
    const inside = unzipped(readFileSync(file));
    const { manifest_version, icon, server } = JSON.parse(inside.get("manifest.json"));
    if (manifest_version !== "0.3" || !inside.get(icon)?.length || !inside.get(server.entry_point)?.length || JSON.stringify(server.mcp_config) !== JSON.stringify({ ...given, env: {} }))
      throw new Error(`the file for Claude Desktop does not name this Armarius: ${JSON.stringify(server)}`);
  });

  await step("connector-read", "the library read by two assistants, each call shown in Settings", async () => {
    const [today, before] = [await assistant("The run's assistant"), await assistant("An older one", "2025-11-25")];
    const count = await page.eval(`${W}.count()`);
    const overview = await today.call("library_overview");
    if (overview.books !== count) throw new Error(`the assistant reads ${overview.books} books, the window ${count}`);
    const first = await today.call("books_find", {});
    if (first.books.length !== 25 || first.total !== count || !first.next) throw new Error(`a page of ${first.books.length} books of ${first.total}`);
    const title = (await page.eval(`${W}.lines([${added.id}])`))[0].title;
    const found = (await before.call("books_find", { text: `title:"${title}"` })).books[0];
    if (found?.title !== title) throw new Error(`the book added, “${title}”, was not found: ${JSON.stringify(found)}`);
    const card = await before.call("book_get", { book: found.id });
    if (card.title !== title || JSON.stringify(card).includes("sha256")) throw new Error(`its card: ${JSON.stringify(card).slice(0, 300)}`);
    const { lines } = await before.call("book_first_lines", { book: found.id });
    if (!lines.length) throw new Error("no first line of the book added");
    if (!(await until(`document.querySelectorAll(".connector-calls li").length === 5 && document.querySelectorAll(".connector-hosts li").length === 2`, 5000)))
      throw new Error(`Settings shows ${JSON.stringify(await askedToday())}`);
    const shown = await askedToday();
    if (!shown[0].includes(words.text("connector.tools.book_first_lines")) || !shown[0].includes(title.slice(0, 20))) throw new Error(`the newest call shown is “${shown[0]}”`);
    if (!(await page.eval(`document.querySelector(".under-way")?.textContent.includes("The run's assistant") || !!document.querySelector(".under-way .connector-dot")`)))
      throw new Error("the sidebar does not say that an assistant is connected");
    await toItsEnd();
    await picture("connector-asked");
    // one of the switches turned off counts from the next call
    await tick("firstLines");
    if (!(await until(`${W}.invoke("get_settings").then((s) => !s.connector.areas.firstLines)`))) throw new Error("the switch of the first lines was not kept");
    const refusal = await before.refusal("book_first_lines", { book: found.id });
    if (refusal !== "connectorAreaOff: firstLines") throw new Error(`the first lines turned off: ${refusal}`);
    if (!(await until(`document.querySelector(".connector-calls li:first-child .connector-refused")`, 5000))) throw new Error("the refusal is not shown");
    await before.leave();
    if (!(await until(`document.querySelectorAll(".connector-hosts li").length === 1`, 5000))) throw new Error("the assistant that left is still shown");
    await toItsEnd();
    await picture("connector-refused");
    return shown.reverse().join("; ");
  });

  await step("fields-assistant", "the assistant told of the user's own fields by their names, and a column of one tried", async () => {
    if (!(await page.eval(`${W}.invoke("fields").then((all) => all.some((f) => f.name === "Page count"))`))) return "no field made in this run (fields-made): nothing to say";
    return fieldsToAssistant({ W, page, tick, until, picture, assistant: assistants[0] ?? (await assistant("The run's assistant")) });
  });

  await step("connector-saga", "a saga's order proposed by an assistant on two lists that differ, seen in the window, kept but for one book, then taken back", async () => {
    await page.eval(`(document.querySelector("main.content").scrollTop = 0, 0)`);
    await tick("organize");
    if (!(await until(`${W}.invoke("get_settings").then((s) => s.connector.areas.organize)`))) throw new Error("the switch of “To organize” was not kept");
    const [one] = assistants;
    // forty-eight books of the library, each of its own title
    const books = [];
    for (let cursor; books.length < 48;) {
      const found = await one.call("books_find", { ...(cursor ? { cursor } : {}) });
      books.push(...found.books.filter((b) => b.authors.length && !books.some((other) => other.title === b.title)));
      if (!(cursor = found.next)) break;
    }
    books.length = Math.min(books.length, 48);
    const swapped = { 6: 8, 7: 7, 20: 22, 21: 21 };
    sources.saga = {
      name: "The Run's Saga",
      author: "",
      works: books.map((b, n) => ({ title: b.title, author: b.authors[0], isfdb: n + 1, wikidata: swapped[n] ?? n + 1, year: 1950 + n })),
    };
    // (ISFDB's file is looked for once a day: a check made before the saga was given found none)
    rmSync(join(place.data, "isfdb", "looked"), { force: true });
    let lists;
    do lists = await one.call("series_lists", { name: sources.saga.name, mine: true });
    while (!lists.finished);
    const counts = lists.lists.map((list) => `${list.source} ${list.works.length}`).join(", ");
    if (lists.failed.length || counts !== `isfdb ${books.length}, wikidata ${books.length}`) throw new Error(`the lists: ${counts}; failed: ${lists.failed.join()}`);
    const placed = Object.fromEntries(books.map((b, n) => [b.id, { cycleIndex: n + 1, reason: n in swapped ? "ISFDB puts it here, Wikidata one place away." : "Both lists put it here." }]));
    const placeOf = async (id) => {
      const { series, cycle } = await one.call("book_get", { book: id });
      return JSON.stringify([series ?? null, cycle ?? null]);
    };
    const before = [];
    for (const b of books) before.push(await placeOf(b.id));
    const { taken, refused } = await one.call("series_propose", { name: sources.saga.name, numbers: "story", read: ["ISFDB", "Wikidata", "https://books.example/the-runs-saga"], books: placed });
    if (taken !== books.length) throw new Error(`${taken} books taken of ${books.length}: ${JSON.stringify(refused).slice(0, 300)}`);

    await page.key("Escape");
    await nav("nav.toSort");
    const row = `[...document.querySelectorAll(".batch-row")].find((r) => r.textContent.includes(${JSON.stringify(sources.saga.name)}))`;
    if (!(await until(`${row}?.textContent.includes(${JSON.stringify(words.text("order.inList"))})`))) throw new Error("the order is not among the batches");
    await page.eval(`(${row}.querySelector("button").click(), 0)`);
    if (!(await until(`document.querySelectorAll(".order-list tbody").length === ${books.length}`))) throw new Error("the order was not drawn");
    await sleep(700);
    await picture("connector-saga");
    await page.eval(`(document.querySelectorAll(".order-panel .chip")[1].click(), 0)`);
    if (!(await until(`document.querySelectorAll(".order-list tbody").length === 4`))) throw new Error("the four books the lists disagree on are not the ones shown");
    await page.eval(`(document.querySelector(".order-list tbody .order-book").click(), 0)`);
    await sleep(500);
    await picture("connector-saga-differ");
    await page.eval(`(document.querySelectorAll(".order-panel .chip")[0].click(), 0)`);
    // the last one left out, the rest kept
    await page.eval(`(document.querySelector(".order-list tbody:last-child .order-tick input").click(), 0)`);
    if (!(await until(`document.querySelector(".order-list tbody:last-child")?.classList.contains("out")`))) throw new Error("the last book was not left out");
    for (let n = 0; n < books.length; n++) if ((await placeOf(books[n].id)) !== before[n]) throw new Error("the library changed before “Keep this order”");
    await press("main.content button.primary", "order.keep");
    if (!(await until(`document.querySelector(".sort-written")`, 120_000))) throw new Error("the order was not written");
    await picture("connector-saga-kept");
    for (let n = 0; n < books.length; n++) {
      const { cycle } = await one.call("book_get", { book: books[n].id });
      const last = n === books.length - 1;
      if (last ? (await placeOf(books[n].id)) !== before[n] : cycle?.name !== sources.saga.name || cycle.index !== n + 1)
        throw new Error(`“${books[n].title}” has ${JSON.stringify(cycle)} once the order is kept`);
    }
    const kept = async () => JSON.stringify((await one.call("rules_get")).sagas ?? []);
    if ((await kept()) !== JSON.stringify([{ name: sources.saga.name, numbers: "story" }])) throw new Error(`the sagas kept: ${await kept()}`);
    await page.eval(`(document.querySelector(".sort-write-actions .secondary").click(), 0)`);
    if (!(await until(`!document.querySelector(".sort-written") && !document.querySelector(".order-list .order-tick input:disabled")`, 120_000))) throw new Error("the order was not taken back");
    for (let n = 0; n < books.length; n++) if ((await placeOf(books[n].id)) !== before[n]) throw new Error(`“${books[n].title}” is not as it was once taken back`);
    if ((await kept()) !== "[]") throw new Error(`a saga is still kept: ${await kept()}`);
    await picture("connector-saga-taken-back");
    sources.saga = null;
    await toAssistant();
    return `the lists: ${counts}; ${books.length - 1} books written, and as they were once taken back`;
  });

  // ---- "You might like" (docs/CONNECTOR.md), at the foot of "Missing books"

  const WRITER = "Mira Sol";
  const FAR = "The Far Lighthouse";
  const WINTER = "Un hiver sans marée";
  const ROPE = "Salt Rope and Paper";
  const SLOW = "The Slow Tide";
  const NOBODY = "The Book Nobody Wrote";
  let reader1 = null;
  /** The library's books the suggestions come from. */
  let mine = [];
  const suggestion = (title, reason, more = {}) => ({ title, authors: [WRITER], reason, because: mine.map((b) => b.id), ...more });
  const BOX = ".discover";
  const rowOf = (title) => `[...document.querySelectorAll("${BOX} li.volume")].find((li) => li.querySelector(".volume-title").textContent === ${JSON.stringify(title)})`;
  /** The titles the box shows, in its order. */
  const boxed = () => page.eval(`[...document.querySelectorAll("${BOX} .volume-title")].map((e) => e.textContent)`);
  const boxSays = (text) => `document.querySelector("${BOX}")?.textContent.includes(${JSON.stringify(text)})`;
  const checkingSaid = (n) => words.text("discover.checking").replace("{{n}}", n);
  /** Presses, in a book's row, the button that says `key`'s words (or a text). */
  const pressIn = async (title, key, text = words.text(key)) => {
    const at = await page.eval(
      `(() => { const e = [...(${rowOf(title)}?.querySelectorAll("button") ?? [])].find((b) => b.textContent === ${JSON.stringify(text)}); return e ? ${W}.at(e) : null; })()`,
    );
    if (!at) throw new Error(`“${title}” has no button “${text}”: the box shows ${JSON.stringify(await boxed())}`);
    await page.click(at[0], at[1]);
    await sleep(300);
  };
  const toBox = async () => {
    await page.key("Escape");
    await nav("nav.missing");
    if (!(await until(`document.querySelector("${BOX}")`))) throw new Error("“You might like” is not at the foot of “Missing books”");
  };
  /** A picture with `what` (the box, by default) at the top of the page. */
  const boxPicture = async (name, what = `document.querySelector("${BOX}")`) => {
    await page.eval(`(${what}.scrollIntoView({ block: "start", behavior: "instant" }), 0)`);
    await picture(name);
  };
  /** What `discover_get` says once nothing is being checked. */
  const allChecked = async () => {
    for (let i = 0; i < 20; i++) {
      const got = await reader1.call("discover_get");
      if (!got.checking) return got;
    }
    throw new Error("the check of the suggestions does not end");
  };
  /** Proposes one book again: the code it is refused with, or "taken". */
  const again = async (title) => {
    const said = await reader1.call("discover_propose", { books: [suggestion(title, "Proposed once more.")] });
    return said.refused[0]?.code ?? "taken";
  };

  await step("discover-off", "“You might like” off: what it is, and the way to its switch; then on, with an assistant: the request copied", async () => {
    await toLibrary();
    await clearSaid();
    await toBox();
    if (!(await until(boxSays(words.text("discover.off").replace("{{area}}", words.text("connector.areas.discover")))))) throw new Error("the box does not say that it is off");
    await boxPicture("discover-off");
    await press(`${BOX} .discover-ask button`);
    if (!(await until(`document.querySelector(".connector-areas")`))) throw new Error("the button does not lead to Settings › Assistant");
    await tick("discover");
    if (!(await until(`${W}.invoke("get_settings").then((s) => s.connector.areas.discover)`))) throw new Error("the switch was not kept");
    reader1 = await assistant("The run's assistant");
    // (it is connected once it has called: the relay opens nothing before)
    const { books: some } = await reader1.call("books_find", {});
    // (a book is proposed with its authors: not the comic of `reader-comic`, which has none)
    mine = some.filter((b, n) => b.authors?.length && some.findIndex((other) => other.title === b.title) === n).slice(0, 2);
    if (mine.length < 2) throw new Error(`fewer than two books with an author among ${some.length}`);
    await toBox();
    // (what is copied is kept by the page: the clipboard is the computer's own)
    await page.eval(`(navigator.clipboard.writeText = async (text) => { ${W}.copied = text; }, 0)`);
    if (!(await until(`document.querySelector("${BOX} .discover-ask .primary")`))) throw new Error("no request to copy, with an assistant connected");
    await boxPicture("discover-request");
    await press(`${BOX} .discover-ask .primary`, "discover.copy");
    const text = await page.eval(`${W}.copied`);
    if (!["library_overview", "books_find", "discover_get", "discover_propose", "minutes"].every((word) => text?.includes(word))) throw new Error(`the request copied: ${text}`);
    if (!(await until(boxSays(words.text("discover.copied")), 3000))) throw new Error("the button does not say that the request is copied");
  });

  /** The answers of a source held until they are let go, for a check seen under way. */
  let held = [];
  const letGo = () => {
    const all = held;
    held = null;
    for (const [request, response] of all) sources.answer(request, response);
  };

  await step("discover-proposed", "books proposed by an assistant: those a source knows shown with their reason, one after the other; an invented one never", async () => {
    const works = { [FAR]: ["OL71W", 1987, "Tor Books"], [WINTER]: ["OL72W", 2019, "Le Phare"], [ROPE]: ["OL73W", 1998, "Harbour Press"], [SLOW]: ["OL74W", 2011, "Harbour Press"] };
    sources.knows = (host, path, url) => {
      if (host !== "openlibrary.org") return undefined;
      const title = url.searchParams.get("title");
      if (path === "/search.json") {
        const work = works[title];
        return { json: { docs: work ? [{ key: `/works/${work[0]}`, title, author_name: [WRITER], first_publish_year: work[1] }] : [] } };
      }
      const [of, work] = Object.entries(works).find(([, [key]]) => path.includes(key)) ?? [];
      const languages = [{ key: `/languages/${of === WINTER ? "fre" : "eng"}` }];
      return work && { json: { entries: [{ title: of, languages, isbn_13: ["9780306406157"], publishers: [work[2]], publish_date: String(work[1]) }] } };
    };
    sources.takes = (request, response, host, path, url) => {
      if (held && host === "openlibrary.org" && url.searchParams.get("title") === SLOW) return !!held.push([request, response]);
      return providers.takes(request, response, host, path, url);
    };
    const reason =
      "The same coast as the two books above, a century earlier, told by the keepers of the light: slower, closer to a chronicle than to an adventure, by an author the same readers follow.";
    const said = await reader1.call("discover_propose", {
      books: [
        { ...suggestion(mine[0].title, "You have it already."), authors: mine[0].authors },
        suggestion(FAR, reason, { series: "The Lighthouses", seriesIndex: 2, language: "en" }),
        suggestion(NOBODY, "It does not exist.", { language: "en" }),
        suggestion(WINTER, "A short novel on the same silence.", { language: "fr" }),
        suggestion(ROPE, "Most of your essays are about the sea or about books: this one is about both.", { language: "en" }),
        suggestion(SLOW, "For the evenings when the others are read.", { language: "en" }),
      ],
    });
    if (said.taken !== 5 || said.refused.length !== 1 || said.refused[0].code !== "discoverOwned") throw new Error(`proposed: ${JSON.stringify(said)}`);
    if (!(await until(`document.querySelectorAll("${BOX} li.volume").length === 3 && ${boxSays(checkingSaid(1))}`, 60_000)))
      throw new Error(`the box shows ${JSON.stringify(await boxed())}: ${await page.eval(`document.querySelector("${BOX}").innerText`)}`);
    if (!(await page.eval(boxSays(words.text("discover.slow"))))) throw new Error("the box does not say that the check can take some minutes");
    const order = await boxed();
    if (order.join() !== [ROPE, WINTER, FAR].join()) throw new Error(`the newest is not first: ${order.join(", ")}`);
    const far = await page.eval(`${rowOf(FAR)}.innerText.replace(/[\\u2066-\\u2069]/g, "")`);
    for (const part of [WRITER, "The Lighthouses 2", "1987", "Tor Books", reason, "The run's assistant", "Open Library", words.text("discover.because"), ...mine.map((b) => b.title)])
      if (!far.includes(part)) throw new Error(`“${FAR}” does not say “${part}”: ${far}`);
    await boxPicture("discover-checking");
    return `${order.length} shown, one being checked; at once: ${said.refused[0].code}`;
  });

  await step("discover-buy", "“Where to buy” a book proposed: the store preferred, those that pay, then the files; still open once the last book is found", async () => {
    const shops = {};
    for (const title of [WINTER, ROPE]) {
      await pressIn(title, "buy.open");
      const looking = JSON.stringify(words.text("buy.lookingApple"));
      if (!(await until(`${rowOf(title)}.querySelectorAll(".store-name").length && !${rowOf(title)}.textContent.includes(${looking})`))) throw new Error("the shops were not drawn");
      const list = await page.eval(
        `[...${rowOf(title)}.querySelectorAll(".stores .store")].map((li) => ({ name: li.querySelector(".store-name").textContent, pays: !!li.querySelector(".badge-affiliate"), says: li.querySelector(".store-meta").textContent }))`,
      );
      const inApp = ["buy.staysInKindle", "buy.staysInApple", "buy.staysInApp"].map((key) => new RegExp(words.like(key).slice(1), "u"));
      const ranks = list.map(({ name, pays, says }) => (name === "Kobo" ? 0 : pays ? 1 : inApp.some((app) => app.test(says)) ? 3 : 2));
      if (ranks.join() !== [...ranks].sort().join() || new Set(ranks).size !== 4) throw new Error(`the shops' order: ${list.map(({ name }, n) => `${name} (${ranks[n]})`).join(", ")}`);
      shops[title] = list.map(({ name }) => name).join(", ");
      await boxPicture(title === ROPE ? "discover-buy" : "discover-buy-french", rowOf(title));
      if (title === WINTER) await pressIn(title, "buy.close");
    }
    // the last book found while the panel is open: nothing of it is drawn anew
    await page.eval(`(${W}.panel = ${rowOf(ROPE)}.querySelector(".buy-panel"), 0)`);
    letGo();
    if (!(await until(`document.querySelectorAll("${BOX} li.volume").length === 4`, 60_000))) throw new Error("the last book did not come");
    if (!(await until(`!${boxSays(checkingSaid(1))} && !${boxSays(words.text("discover.slow"))}`, 3000))) throw new Error("the box still says that a book is being checked");
    if (!(await page.eval(`${W}.panel.isConnected && ${rowOf(ROPE)}.contains(${W}.panel)`))) throw new Error("the panel open was lost when the list changed");
    if ((await boxed())[0] !== SLOW) throw new Error("the last book found is not first");
    await boxPicture("discover-all");
    await pressIn(ROPE, "buy.close");
    const got = await allChecked();
    if (got.refused.length !== 1 || got.refused[0].title !== NOBODY || got.refused[0].code !== "discoverUnknown") throw new Error(`refused by the check: ${JSON.stringify(got.refused)}`);
    return Object.entries(shops)
      .map(([title, list]) => `${title}: ${list}`)
      .join("; ");
  });

  await step("discover-because", "“Because you have” opens the library's book", async () => {
    for (const { title } of mine) {
      await pressIn(FAR, null, title);
      if (!(await until(`document.querySelector(".book-page h1")?.textContent.includes(${JSON.stringify(title)})`)))
        throw new Error(`“${title}” did not open: ${await page.eval(`document.querySelector(".book-page h1")?.textContent`)}`);
      await toBox();
    }
    return mine.map((b) => b.title).join(", ");
  });

  await step("discover-added", "a book proposed, then added to the library, leaves the list", async () => {
    const file = join(inbox, `${FAR} - ${WRITER}.fb2`);
    writeFileSync(file, lampText.replaceAll(LETTERS, FAR).replace("<first-name>Ada</first-name><last-name>Example</last-name>", "<first-name>Mira</first-name><last-name>Sol</last-name>"));
    if (!(await boxed()).includes(FAR)) throw new Error("it is not proposed before it is added");
    await dropped(file);
    // (a book added is shown on the wall, once it is there: a page opened before that is left for it)
    if (!(await until(`[...document.querySelectorAll('.cover-grid .book-card')].some((card) => card.textContent.includes(${JSON.stringify(FAR)}))`, 30_000)))
      throw new Error("the book added is not shown on the wall");
    await toBox();
    if (!(await until(`document.querySelectorAll("${BOX} li.volume").length === 3 && !${rowOf(FAR)}`, 30_000))) throw new Error(`the box shows ${(await boxed()).join(", ")}`);
    const code = await again(FAR);
    if (code !== "discoverOwned") throw new Error(`proposed again: ${code}`);
    return `left: ${(await boxed()).join(", ")}; proposed again: ${code}`;
  });

  await step("discover-not-for-me", "“Not for me”: the book leaves the list, and is refused when it is proposed again", async () => {
    await clearSaid();
    await pressIn(WINTER, "discover.notForMe");
    if (!(await until(`!${rowOf(WINTER)}`))) throw new Error("it is still proposed");
    if (!(await page.eval(`document.activeElement?.id === "t-discover"`))) throw new Error("the keyboard left the box");
    await boxPicture("discover-not-for-me");
    const code = await again(WINTER);
    if (code !== "discoverNotForMe") throw new Error(`proposed again: ${code}`);
    return `proposed again: ${code}`;
  });

  await step("discover-forget", "“Forget these”: asked first, the list empty; what was “not for me” still refused, the others not", async () => {
    await press(`${BOX} .panel-head button`, "discover.forget");
    if (!(await until(`document.querySelector(".confirming")`, 1900))) throw new Error("no question before the list is emptied");
    if (!(await boxed()).length) throw new Error("the list was emptied before the answer");
    await picture("discover-forget-asked");
    await page.clickOn(".confirming [data-yes]");
    if (!(await until(`!document.querySelector("${BOX} li.volume")`))) throw new Error("the list is not empty");
    const codes = [await again(WINTER), await again(ROPE)];
    if (codes.join() !== "discoverNotForMe,taken") throw new Error(`proposed again: ${codes.join()}`);
    await allChecked();
    if (!(await until(`!!${rowOf(ROPE)}`))) throw new Error("a book proposed after the list was emptied is not shown");
    await toAssistant();
    await toItsEnd();
    await picture("discover-asked");
    await page.eval(`(document.querySelector("main.content").scrollTop = 0, 0)`);
    return `proposed again: ${codes.join(", ")}`;
  });
  sources.knows = null;
  sources.takes = takes;

  await step("connector-trials", "themes tried one after the other, a thousand at once: another assistant is answered, and the bar's button turns everything off", async () => {
    await tick("themes");
    if (!(await until(`${W}.invoke("get_settings").then((s) => s.connector.areas.themes)`))) throw new Error("the switch of the themes was not kept");
    const flooding = await assistant("The one that floods", "2026-07-28");
    const other = assistants[0];
    let [refused, done, going] = [0, 0, true];
    const again = async (n) => {
      while (going) {
        const answer = await flooding.send("tools/call", { name: "theme_try", arguments: { file: theme(`Flood ${n}`) } }).catch(() => null);
        if (!answer) return;
        if (answer.result?.isError) refused++;
        else done++;
        n += 1000;
        await sleep(500);
      }
    };
    const flood = Array.from({ length: 1000 }, (_, n) => again(n));
    try {
      let longest = 0;
      for (let n = 0; n < 8; n++) {
        const from = performance.now();
        await other.call("library_overview");
        longest = Math.max(longest, performance.now() - from);
        await sleep(1000);
      }
      if (longest > 1000) throw new Error(`the other assistant waited ${Math.round(longest)} ms`);
      if (!(await until(`document.querySelector(".specimen-bar")`, 10_000))) throw new Error("no theme is being tried");
      await picture("connector-trials");
      const from = performance.now();
      await press(".specimen-bar button", "connector.stop");
      if (!(await until(`${W}.invoke("get_settings").then((s) => !s.connector.on)`, 5000))) throw new Error("the connector is still on");
      const took = Math.round(performance.now() - from);
      // (the relays stay with their assistants, and say it)
      going = false;
      const off = await other.refusal("library_overview");
      if (!off.startsWith("connectorOff")) throw new Error(`everything turned off, a call is answered: ${off}`);
      await flooding.leave();
      if (!(await until(`!document.querySelector(".specimen")`, 5000))) throw new Error("the window still wears a trial");
      await sleep(3000);
      if (await page.eval(`!!document.querySelector(".specimen")`)) throw new Error("a trial came after everything was turned off");
      // (on again, for the button of Settings)
      await page.clickOn(".connector-switch input");
      if (!(await until(`${W}.invoke("connector_state").then((s) => s.listening)`))) throw new Error("nothing listens once it is turned on again");
      await assistant("The run's assistant", "2026-07-28").then((back) => back.call("library_overview"));
      return `${done} tried, ${refused} refused at once; the other answered within ${Math.round(longest)} ms; all off ${took} ms after the press`;
    } finally {
      going = false;
      await Promise.all(flood);
    }
  });

  await step("connector-stopped", "everything turned off by its button: the assistant cut off, the next one refused", async () => {
    await press('section[aria-labelledby="t-asked"] button', "connector.stop");
    const last = assistants.at(-1);
    const off = await last.refusal("library_overview");
    if (!/^connector(Off|Closed)/.test(off) || !last.said.includes("closed the connection")) throw new Error(`the assistant was not cut off: ${off}, ${last.said}`);
    if ((await connectorNow()).on) throw new Error("the connector is still on");
    const next = await new Assistant(app, assistantHow).leave();
    if (next.code !== 1 || !next.said.startsWith("connectorOff:")) throw new Error(`the next assistant was not refused: ${JSON.stringify(next)}`);
    if (!(await until(`!document.querySelector(".connector-hosts") && document.querySelectorAll(".connector-calls li").length >= 6`, 5000)))
      throw new Error("what was asked today did not stay, or the assistant is still shown");
    await page.eval(`(document.querySelector("main.content").scrollTop = 0, 0)`);
    await picture("connector-stopped");
    return next.said;
  });
  for (const one of assistants) one.child.kill();

  // ---- The library given to the house (docs/NETWORK.md; scripts/served-steps.mjs)
  await servedSteps({ W, page, step, press, until, picture, toLibrary, fill, words, copy, server: `http://${servedAt}`, reader, book: () => added });

  // ---- In the text (docs/TEXT.md), on a library whose books hold some
  const textStep = (name, what, run) => (inText ? step(name, what, run) : undefined);
  const textNow = () => page.eval(`${W}.invoke("text_index")`);
  /** How many books hold a word that begins so, from their files: accents and capitals left out, as the index does. */
  const holding = (word) => {
    const begun = new RegExp(`(?<![\\p{L}\\p{M}\\p{N}])${word}`, "u");
    const books = new Set();
    for (const file of epubsOf(copy.library)) if (!books.has(dirname(file)) && begun.test(textOf(file).normalize("NFKD").replace(/\p{M}/gu, "").toLowerCase())) books.add(dirname(file));
    return books.size;
  };
  const totalSaid = async () => Number((await page.eval(HEAD_TEXT)).replace(/[\s,.\u202f]/g, "").match(/\d+/)?.[0]);
  const readBar = `.reading-layer:not([data-away])`;
  const percentRead = async () => Number((await page.eval(`document.querySelector("${readBar} .reading-percent")?.textContent ?? ""`)).match(/(\d+)\s?%/)?.[1]);
  /** A book opened in the reader and laid out: its percentage shown. */
  const untilRead = async () => {
    if (!(await until(`/\\d/.test(document.querySelector("${readBar} .reading-percent")?.textContent ?? "")`, 30_000))) throw new Error("the reader did not open the book");
    await sleep(1500);
  };
  const toText = async () => {
    // (no Escape: it would empty the page's own box)
    await nav("text.title");
    if (!(await until(`document.querySelector("#text-box")`))) throw new Error('the box of "In the text" was not drawn');
  };

  await textStep("text-made", "the index of the books' text made, from its page", async () => {
    await toLibrary();
    await nav("text.title");
    if (!(await until(`document.querySelector(".text-offer button.primary")`))) throw new Error("the index was not offered");
    const offered = await textNow();
    if (offered.on || !offered.books || !offered.guessBytes) throw new Error(`before it is made: ${JSON.stringify(offered)}`);
    await picture("text-offered");
    const began = Date.now();
    await press(".text-offer button.primary", "text.make");
    if (!(await until(`document.querySelector(".text-making progress")`, 5000))) throw new Error("its making is not shown");
    if (await until(`document.querySelector(".text-making progress").value > 0`, 60_000)) await picture("text-making");
    if (!(await until(`${W}.invoke("text_index").then((i) => i.state === "ready")`, 600_000))) throw new Error(`not made after ten minutes: ${JSON.stringify(await textNow())}`);
    const seconds = (Date.now() - began) / 1000;
    if (!(await until(`!document.querySelector(".text-making")`, 5000))) throw new Error("made, it is still shown being made");
    const made = await textNow();
    // (a book whose only text is a format the run made up a few bytes of can fail: said, not hidden)
    if (made.done !== made.books || !made.bytes) throw new Error(`made: ${JSON.stringify(made)}`);
    return `${made.done} books, ${made.failed} not read, ${(made.bytes / 1e6).toFixed(1)} MB in ${seconds.toFixed(1)} s; ${(offered.guessBytes / 1e6).toFixed(1)} MB and ${offered.guessSeconds} s were announced`;
  });

  await textStep("text-found", "a word typed, the books that hold it counted from their files", async () => {
    await toText();
    await page.clickOn("#text-box");
    for (const letter of inText) await page.key(letter);
    if (!(await until(TEXT_SAID(inText)))) throw new Error(`"${inText}" was not found: ${await page.eval(HEAD_TEXT)}`);
    const [said, held] = [await totalSaid(), holding(inText)];
    if (said !== held) throw new Error(`"${inText}": the page says ${said} books, their files ${held}`);
    const marks = await page.eval(`[...document.querySelectorAll(".text-place mark")].map((m) => m.textContent)`);
    const wrong = marks.filter((m) => !m.normalize("NFKD").replace(/\p{M}/gu, "").toLowerCase().startsWith(inText));
    if (wrong.length) throw new Error(`marked, and not what was looked for: ${wrong.join(", ")}`);
    await sleep(800);
    await picture("text-found");
    return `"${inText}": ${said} books, ${marks.length} places shown`;
  });

  // (the page under the books being read: the first tab, which has that page's name)
  const FIRST_TAB = `.tabs-list .tab:first-child [role="tab"]`;
  await textStep("text-opened", "a place found opened in the reader, the page where the book was left kept", async () => {
    await toText();
    if (!(await until(`document.querySelector(".text-books .text-place")`))) throw new Error("what was found is not there any more");
    // the first book found is read some pages from its own page, then left
    const id = Number(await page.eval(`document.querySelector(".text-book:has(button.text-place) [data-book]").dataset.book`));
    const { uuid, title } = (await page.eval(`${W}.lines([${id}])`))[0];
    const keptNow = () => page.eval(`${W}.invoke("reading_memory").then((m) => m.places[${JSON.stringify(uuid)}] ?? null)`);
    await page.clickOn(`.text-book [data-book="${id}"]`);
    if (!(await until(`document.querySelector(".book-page .book-read button")`))) throw new Error("the book's page was not drawn");
    await press(".book-page .book-read button");
    await untilRead();
    for (let i = 0; i < 4; i++) {
      await press(`${readBar} .reading-turn-right`);
      await sleep(700);
    }
    const left = await keptNow();
    if (!left?.cfi) throw new Error(`the page reached is not kept: ${JSON.stringify(left)}`);
    // the place found farthest in the book, among those shown
    await press(FIRST_TAB);
    await toText();
    const chosen = await page.eval(`(() => {
      const all = [...document.querySelectorAll('.text-book:has([data-book="${id}"]) button.text-place')].map((b) => ({ b, far: Number(b.querySelector(".text-place-where .muted").textContent.match(/\\d+/)[0]) }));
      const one = all.sort((x, y) => y.far - x.far)[0];
      document.querySelectorAll("[data-run-place]").forEach((e) => e.removeAttribute("data-run-place"));
      one.b.dataset.runPlace = "";
      return { far: one.far, name: one.b.querySelector("bdi")?.textContent ?? null, words: one.b.querySelector("mark").textContent, around: one.b.querySelector(".text-place-words").textContent };
    })()`);
    await page.clickOn("[data-run-place]");
    await untilRead();
    // the reader's own search opens with the words, at the first of them from there on
    const here = `${readBar} .reading-search-place[aria-current]`;
    if (!(await until(`document.querySelector("${here}")`, 30_000)))
      throw new Error(`“${chosen.words}” was not found in the reader: ${await page.eval(`document.querySelector("${readBar} .reading-search-state")?.textContent ?? "no search"`)}`);
    await sleep(800);
    await picture("text-opened");
    const plain = (text) => text.replace(/[\s…]+/g, " ").trim();
    const [at, seen] = [
      await percentRead(),
      await page.eval(
        `(() => { const e = document.querySelector("${here}"); return { chapter: e.closest("section").querySelector("h3").textContent, words: e.querySelector("mark").textContent, line: e.textContent }; })()`,
      ),
    ];
    if (seen.words !== chosen.words) throw new Error(`opened at “${seen.words}”, not at “${chosen.words}”`);
    if (chosen.name && seen.chapter !== chosen.name) throw new Error(`opened in "${seen.chapter}", not in "${chosen.name}"`);
    // (the same place: the few letters before the word are those the page "In the text" showed)
    const before = plain(chosen.around.slice(0, chosen.around.indexOf(chosen.words))).slice(-12);
    if (!plain(seen.line).includes(before)) throw new Error(`opened at “${plain(seen.line)}”, not where “${plain(chosen.around)}” was shown`);
    if (at < chosen.far - 1) throw new Error(`the place at ${chosen.far} % was opened at ${at} %`);
    await press(`${readBar} .reading-search-close`);
    // some pages around it: the page where the book was left is still the one kept, and leads back
    for (let i = 0; i < 2; i++) {
      await press(`${readBar} .reading-turn-right`);
      await sleep(700);
    }
    const after = await keptNow();
    if (JSON.stringify(after) !== JSON.stringify(left)) throw new Error(`the page where the book was left was replaced: ${JSON.stringify(left)}, then ${JSON.stringify(after)}`);
    const back = `${W}.find("${readBar} button", ${JSON.stringify(words.like("reading.back"))})`;
    for (let i = 0; i < 6 && (await percentRead()) !== Math.round(left.fraction * 100); i++) {
      if (!(await page.eval(`!!(${back})`))) break;
      await press(`${readBar} button`, "reading.back");
      await sleep(900);
    }
    if ((await percentRead()) !== Math.round(left.fraction * 100)) throw new Error(`"${words.text("reading.back")}" led to ${await percentRead()} %, not to ${Math.round(left.fraction * 100)} %`);
    await picture("text-back-where-left");
    return `“${title}”: “${chosen.words}” in ${chosen.name ?? "a part with no name"}, ${chosen.far} %, shown at ${at} %; left at ${Math.round(left.fraction * 100)} %`;
  });

  await textStep("text-line", "the Library's line, which leads to the same words", async () => {
    await press(FIRST_TAB).catch(() => {});
    await toLibrary();
    await page.clickOn(".search input");
    await page.key("a", { modifiers: ctrl, commands: ["selectAll"] });
    for (const letter of inText) await page.key(letter);
    if (!(await until(`${W}.find("header.page-head button.link", ${JSON.stringify(words.like("text.also"))})`))) throw new Error("the Library does not say how many books hold the word in their text");
    // (a narrow window: the column opened for its search is over the line, its head closes it)
    if (await page.eval(`!!document.querySelector('.brand-button[aria-expanded="true"]')`)) {
      await press(".brand-button");
      await sleep(400);
    }
    await picture("text-line");
    await press("header.page-head button.link", "text.also");
    if (!(await until(`document.querySelector("#text-box")?.value === ${JSON.stringify(inText)} && ${TEXT_SAID(inText)}`))) throw new Error("the line did not lead to the same words");
    return `${await totalSaid()} books`;
  });

  await textStep("text-removed", "the index removed (Settings, My library): its file gone, the page offers it again", async () => {
    const files = () => ["text.db", "text.db-wal", "text.db-shm"].filter((name) => existsSync(join(copy.data, name)));
    if (!files().includes("text.db")) throw new Error("no file of the index in the data folder");
    await page.clickOn(".sidebar .settings-entry");
    if (!(await until(`document.querySelector(".settings-parts button")`))) throw new Error("the settings were not drawn");
    await press(".settings-parts button", "settings.parts.library");
    if (!(await until(`document.querySelector('section[aria-labelledby="t-text-index"] button.danger')`))) throw new Error("the index is not in Settings");
    await page.eval(`(document.querySelector('section[aria-labelledby="t-text-index"]').scrollIntoView({ block: "center" }), 0)`);
    await picture("text-settings");
    await press('section[aria-labelledby="t-text-index"] button.danger', "text.remove");
    if (!(await until(`${W}.invoke("text_index").then((i) => !i.on)`))) throw new Error("the index is still on");
    for (let i = 0; i < 50 && files().length; i++) await sleep(100);
    if (files().length) throw new Error(`still in the data folder: ${files().join(", ")}`);
    await nav("text.title");
    if (!(await until(`document.querySelector(".text-offer button.primary")`))) throw new Error("the page does not offer it again");
  });

  // (whatever failed before: the made-up password and the key of the stand-in for Hardcover do not stay in
  // the system's store, where the next run in a folder of the same name would find them)
  await page.eval(`${W}.invoke("set_mail_account", { account: null, password: null }).then(() => 0)`).catch(() => {});
  await page.eval(`${W}.invoke("set_hardcover_token", { token: null }).then(() => 0)`).catch(() => {});

  // ---- What the run saw, written beside the pictures
  const toasts = await page.eval(`${W}.toasts()`).catch(() => []);
  await stop(s);
  sources.close();
  mail.close();
  const report = [
    `# window-run pages, ${new Date().toISOString()}`,
    "",
    `${app}, on a copy of ${from.library} (${books} books): ${out}.`,
    `The window: ${laidOut} CSS pixels; the theme: ${THEME ?? "as the data folder kept it"}.`,
    "",
    ...done.map((d) => `- ${d.name}: ${d.what}, ${(d.ms / 1000).toFixed(1)} s${d.note ? ` (${d.note})` : ""}`),
    ...(failed ? [`- **${failed.name}: FAILED**, ${failed.what}: ${failed.error}`] : []),
    "",
    `Questions of the system, answered by the run: ${dialogs.length ? dialogs.map((d) => `"${d.text}" → ${d.pressed}`).join("; ") : "none"}.`,
    `Messages still shown at the end: ${toasts.length ? toasts.join(" / ") : "none"}.`,
    `Errors in the page: ${s.errors.length ? s.errors.join(" / ") : "none"}.`,
    `${kept.length} pictures${printed ? `, ${printed} of them taken by PrintWindow (the debugging port gave none in time: see \`windowShot\`)` : ""}.`,
  ].join("\n");
  writeFileSync(join(out, "run.md"), `${report}\n`);
  console.log(`\n${report}\nwritten: ${join(out, "run.md")}`);
  if (failed) {
    console.error(`\nThe run FAILED at "${failed.name}": ${failed.error}`);
    process.exit(1);
  }
  made.ended();
}

// ---------------------------------------------------------------- A folder taken in

/**
 * A folder of books never opened taken in at the first opening (session N3 of the audit): the
 * folder made by `cargo run --release --example adopt_time -- prepare`, cleared before each run as
 * that example clears it (its cards, `armarius.json`, `.armarius/`), opened with a new data folder
 * and a new WebView2 folder. The system's folder picker is answered by the page (the dialog's
 * command gives the folder), then "Use this folder" is clicked: from that click, the time to the
 * first book drawn on the wall and to the end (what was done said). Then the window is closed.
 */
async function adopt(options) {
  if (!options.work) usage("--work is needed");
  const app = resolve(options.app ?? DEFAULT_APP);
  const port = Number(options.port ?? 9232);
  const runs = Number(options.runs ?? 3);
  const folder = resolve(options.work, "books");
  // (the example's mark is a book file too, a TXT: taken in, it is moved into Unknown/adopt-time;
  // it is put back before each run, so that each finds the folder as it was made)
  const moved = join(folder, "Unknown", "adopt-time");
  const putBack = () => {
    if (!existsSync(join(moved, "adopt-time.txt"))) return;
    renameSync(join(moved, "adopt-time.txt"), join(folder, "adopt-time.txt"));
    rmSync(moved, { recursive: true, force: true });
    if (!readdirSync(join(folder, "Unknown")).length) rmSync(join(folder, "Unknown"), { recursive: true });
  };
  putBack();
  if (!existsSync(join(folder, "adopt-time.txt"))) usage(`${folder} was not made by the example adopt_time: nothing is cleared nor taken in`);
  const clear = (dir) => {
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
      const path = join(dir, entry.name);
      if (entry.isDirectory()) clear(path);
      else if (entry.name === "book.json") rmSync(path);
    }
  };
  const results = [];
  for (let n = 1; n <= runs; n++) {
    putBack();
    clear(folder);
    rmSync(join(folder, "armarius.json"), { force: true });
    rmSync(join(folder, ".armarius"), { recursive: true, force: true });
    const place = { data: join(resolve(options.work), "window-data"), webview: join(resolve(options.work), "window-webview") };
    rmSync(place.data, { recursive: true, force: true });
    rmSync(place.webview, { recursive: true, force: true });
    mkdirSync(place.data, { recursive: true });
    writeFileSync(join(place.data, "settings.json"), JSON.stringify({ watchFrequency: "off" }));
    const s = await start(app, place, port);
    const { page } = s;
    await untilLoaded(page);
    const until = async (expression, timeout = 600_000) => {
      const started = Date.now();
      while (Date.now() - started < timeout) {
        if (await page.eval(`!!(${expression})`).catch(() => false)) return true;
        await sleep(50);
      }
      const shown = await page.eval(`document.querySelector("main")?.innerText.slice(0, 300)`).catch(() => "?");
      throw new Error(`never: ${expression}; the page shows: ${shown}`);
    };
    await until(`document.querySelector(".folder-actions button")`, 60_000);
    // the folder picker of the system, answered in the page: the window's `invoke` cannot be
    // replaced, but its call is a request to ipc.localhost, made by the page's `fetch`
    await page.eval(`(() => {
      const fetched = window.fetch.bind(window);
      window.fetch = (url, init) =>
        String(url).includes("plugin%3Adialog%7Copen")
          ? Promise.resolve(new Response(JSON.stringify(${JSON.stringify(folder)}), { headers: { "Content-Type": "application/json", "Tauri-Response": "ok" } }))
          : fetched(url, init);
    })()`);
    await page.eval(`document.querySelector(".folder-actions button").click()`);
    await until(`document.querySelector(".folder-plan") && document.querySelector(".folder-actions button.primary")`, 120_000);
    // what is drawn, timed in the page from the click
    await page.eval(`(() => {
      const t = (window.__adopt = { first: null, end: null, clicked: null });
      const look = () => {
        if (t.clicked === null) return;
        const now = performance.now() - t.clicked;
        if (t.first === null && document.querySelector(".book-card")) t.first = now;
        if (t.end === null && document.querySelector(".add-result")) t.end = now;
      };
      new MutationObserver(look).observe(document.body, { subtree: true, childList: true });
      document.querySelector(".folder-actions button.primary").addEventListener("click", () => (t.clicked = performance.now()), { capture: true });
    })()`);
    await page.clickOn(".folder-actions button.primary");
    await until(`window.__adopt.end !== null`);
    const t = await page.eval(`window.__adopt`);
    const counted = await page.eval(`document.querySelector(".add-result")?.textContent ?? ""`);
    // (ADOPT_DEBUG: the window's calls after the click, when asked and how long they took)
    if (process.env.ADOPT_DEBUG)
      console.log(
        await page.eval(`performance.getEntriesByType("resource").filter((e) => e.startTime > window.__adopt.clicked && e.name.includes("ipc.localhost")).slice(0, 60)
          .map((e) => decodeURIComponent(e.name.split("/").pop()) + " " + Math.round(e.startTime - window.__adopt.clicked) + "+" + Math.round(e.duration)).join("\\n")`),
      );
    console.log(`run ${n}: first book drawn ${(t.first / 1000).toFixed(2)} s after the click, the end ${(t.end / 1000).toFixed(2)} s: ${counted.slice(0, 80)}`);
    results.push(t);
    if (s.errors.length) console.log(`  the page's errors: ${s.errors.join(" | ")}`);
    await stop(s);
  }
  const median = (values) => values.sort((a, b) => a - b)[Math.floor(values.length / 2)];
  console.log(`median of ${runs}: first book drawn ${(median(results.map((r) => r.first)) / 1000).toFixed(2)} s, the end ${(median(results.map((r) => r.end)) / 1000).toFixed(2)} s`);
}

// ---------------------------------------------------------------- The first minute

/**
 * A calibre library made from the first `count` books of a made-up library (`make_library`): each
 * book's file and cover in `Author/Title (id)`, as calibre keeps them, and its catalogue
 * (`metadata.db`, the tables Armarius reads). The made-up library is only read.
 */
async function calibreFrom(made, to, count) {
  const { DatabaseSync } = await import("node:sqlite");
  mkdirSync(to, { recursive: true });
  const db = new DatabaseSync(join(to, "metadata.db"));
  db.exec(`CREATE TABLE books (id INTEGER PRIMARY KEY, title TEXT, sort TEXT, author_sort TEXT, series_index REAL, pubdate TEXT, timestamp TEXT, has_cover BOOL, path TEXT, uuid TEXT);
    CREATE TABLE authors (id INTEGER PRIMARY KEY, name TEXT);
    CREATE TABLE books_authors_link (id INTEGER PRIMARY KEY, book INTEGER, author INTEGER);
    CREATE TABLE tags (id INTEGER PRIMARY KEY, name TEXT);
    CREATE TABLE books_tags_link (id INTEGER PRIMARY KEY, book INTEGER, tag INTEGER);
    CREATE TABLE languages (id INTEGER PRIMARY KEY, lang_code TEXT);
    CREATE TABLE books_languages_link (id INTEGER PRIMARY KEY, book INTEGER, lang_code INTEGER, item_order INTEGER);
    CREATE TABLE data (id INTEGER PRIMARY KEY, book INTEGER, format TEXT, uncompressed_size INTEGER, name TEXT);
    CREATE TABLE series (id INTEGER PRIMARY KEY, name TEXT);
    CREATE TABLE books_series_link (id INTEGER PRIMARY KEY, book INTEGER, series INTEGER);
    CREATE TABLE ratings (id INTEGER PRIMARY KEY, rating INTEGER);
    CREATE TABLE books_ratings_link (id INTEGER PRIMARY KEY, book INTEGER, rating INTEGER);
    CREATE TABLE comments (id INTEGER PRIMARY KEY, book INTEGER, text TEXT);
    CREATE TABLE publishers (id INTEGER PRIMARY KEY, name TEXT);
    CREATE TABLE books_publishers_link (id INTEGER PRIMARY KEY, book INTEGER, publisher INTEGER);
    CREATE TABLE identifiers (id INTEGER PRIMARY KEY, book INTEGER, type TEXT, val TEXT);
    CREATE TABLE library_id (id INTEGER PRIMARY KEY, uuid TEXT);
    INSERT INTO library_id (uuid) VALUES ('window-run-first');`);
  const authors = new Map();
  const seriesIds = new Map();
  let id = 0;
  for (const author of readdirSync(made, { withFileTypes: true })
    .filter((d) => d.isDirectory())
    .map((d) => d.name)
    .sort()) {
    for (const title of readdirSync(join(made, author), { withFileTypes: true })
      .filter((d) => d.isDirectory())
      .map((d) => d.name)
      .sort()) {
      if (id >= count) break;
      const from = join(made, author, title);
      const card = JSON.parse(readFileSync(join(from, "book.json"), "utf8"));
      const book = readdirSync(from).find((f) => /\.(epub|azw3|mobi|pdf)$/i.test(f));
      if (!book) continue;
      id++;
      const folder = `${author}/${title} (${id})`;
      mkdirSync(join(to, folder), { recursive: true });
      const name = `${title} - ${author}`;
      cpSync(join(from, book), join(to, folder, `${name}${extname(book)}`));
      const cover = existsSync(join(from, "cover.jpg"));
      if (cover) cpSync(join(from, "cover.jpg"), join(to, folder, "cover.jpg"));
      db.prepare("INSERT INTO books VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)").run(
        id,
        card.title,
        card.sortTitle ?? card.title,
        card.authorSort ?? author,
        card.series?.index ?? 1,
        card.published ? `${card.published}T00:00:00+00:00` : null,
        "2026-01-01 00:00:00+00:00",
        cover ? 1 : 0,
        folder,
        card.id,
      );
      for (const who of card.authors ?? [author]) {
        if (!authors.has(who)) {
          authors.set(who, authors.size + 1);
          db.prepare("INSERT INTO authors VALUES (?, ?)").run(authors.get(who), who);
        }
        db.prepare("INSERT INTO books_authors_link (book, author) VALUES (?, ?)").run(id, authors.get(who));
      }
      if (card.series?.name) {
        if (!seriesIds.has(card.series.name)) {
          seriesIds.set(card.series.name, seriesIds.size + 1);
          db.prepare("INSERT INTO series VALUES (?, ?)").run(seriesIds.get(card.series.name), card.series.name);
        }
        db.prepare("INSERT INTO books_series_link (book, series) VALUES (?, ?)").run(id, seriesIds.get(card.series.name));
      }
      db.prepare("INSERT INTO data (book, format, uncompressed_size, name) VALUES (?, ?, ?, ?)").run(id, extname(book).slice(1).toUpperCase(), readFileSync(join(from, book)).length, name);
    }
  }
  // (a column of each kind calibre has: those that can come are ticked at first, and become fields)
  columnsInto(
    db,
    Array.from({ length: Math.min(40, id) }, (_, n) => n + 1),
  );
  db.close();
  return id;
}

/** The book files of the first `count` books of a made-up library, all in one folder, loose. */
function looseFrom(made, to, count) {
  mkdirSync(to, { recursive: true });
  let n = 0;
  for (const author of readdirSync(made, { withFileTypes: true })
    .filter((d) => d.isDirectory())
    .map((d) => d.name)
    .sort()) {
    for (const title of readdirSync(join(made, author), { withFileTypes: true })
      .filter((d) => d.isDirectory())
      .map((d) => d.name)
      .sort()) {
      if (n >= count) return n;
      const book = readdirSync(join(made, author, title)).find((f) => /\.(epub|azw3|mobi|pdf)$/i.test(f));
      if (!book) continue;
      cpSync(join(made, author, title, book), join(to, book));
      n++;
    }
  }
  return n;
}

/**
 * The first minute (session 52 of the audit): Armarius started as on a computer that never had
 * it (an empty data folder, a new WebView2 folder), three times: on a calibre library, which it
 * proposes (calibre's settings name it: CALIBRE_CONFIG_DIRECTORY), on a folder of loose book files
 * and on an empty folder, both chosen in the system's dialog (answered in the page). Each time
 * the clicks are counted, to the wall then to the theme chosen (what was taken in is said first, and
 * closed), and a picture is taken at each step. Written to <out>/first.md.
 */
async function first(options) {
  if (!options.work) usage("--work is needed");
  const app = resolve(options.app ?? DEFAULT_APP);
  const port = Number(options.port ?? 9232);
  const count = Number(options.books ?? 200);
  const made = join(libraryPlace(options.from ?? options.work, 1000).library);
  if (!existsSync(made)) usage(`no made-up library at ${made}: give --from <libraries> (as \`prepare\` makes them, 1000/library in it)`);
  const stamp = new Date().toISOString().slice(0, 19).replace(/[-:]/g, "").replace("T", "-");
  const out = resolve(options.out ?? join(options.work, `first-${stamp}`));
  if (existsSync(out)) usage(`${out} is there already`);
  const copies = runCopy(out, { copied: COPIED_FIRST, read: [...onlyRead(options, 1000), ...(options.calibre ? [resolve(options.calibre)] : [])], keep: options.keep });
  mkdirSync(out, { recursive: true });
  const sources = { calibre: join(out, "sources", "Calibre Library"), loose: join(out, "sources", "loose"), empty: join(out, "sources", "empty") };
  console.log(`making a calibre library and a folder of loose files from ${made}…`);
  if (options.calibre) cpSync(resolve(options.calibre), sources.calibre, { recursive: true });
  const counted = { calibre: options.calibre ? "its own" : await calibreFrom(made, sources.calibre, count), loose: looseFrom(made, sources.loose, count), empty: 0 };
  mkdirSync(sources.empty, { recursive: true });

  const lines = [
    "# The first minute",
    "",
    `${new Date().toISOString()}, ${app}`,
    "",
    "| Folder | Clicks to the wall | Clicks, the theme chosen | Proposed | First book drawn after “Use this folder” | The end | What the wall shows |",
    "|---|--:|--:|---|--:|--:|---|",
  ];
  const said = [];
  let failed = false;
  for (const kind of ["calibre", "loose", "empty"]) {
    // each run on its own copy: the folder taken in is written to
    const run = join(out, kind);
    const folder = join(run, kind === "calibre" ? "Calibre Library" : kind);
    cpSync(sources[kind], folder, { recursive: true });
    const calibreConfig = join(run, "calibre-settings");
    mkdirSync(calibreConfig, { recursive: true });
    writeFileSync(join(calibreConfig, "global.py.json"), JSON.stringify(kind === "calibre" ? { library_path: folder } : {}));
    const place = { data: join(run, "data"), webview: join(run, "webview"), env: { CALIBRE_CONFIG_DIRECTORY: calibreConfig } };
    mkdirSync(place.data, { recursive: true });
    // (the series of a made-up library are not checked on the internet)
    writeFileSync(join(place.data, "settings.json"), JSON.stringify({ watchFrequency: "off" }));
    const s = await start(app, place, port);
    const { page } = s;
    let n = 0;
    const pictures = [];
    const picture = async (name) => {
      await sleep(700);
      // (taken by the system, the window as it is drawn on the screen: the debugging port's picture
      // waits for a frame the window, on a bookcase, never hands it, while it draws it well)
      const file = join(out, `${kind}-${++n}-${name}.png`);
      try {
        windowPicture(s.child.pid, file);
        console.log(`  ${file}`);
      } catch (e) {
        pictures.push(`${basename(file)} not taken: ${e.message}`);
      }
    };
    const until = async (expression, timeout = 120_000) => {
      const started = Date.now();
      while (Date.now() - started < timeout) {
        if (await page.eval(`!!(${expression})`).catch(() => false)) return;
        await sleep(50);
      }
      const shown = await page.eval(`document.querySelector("main")?.innerText.slice(0, 300)`).catch(() => "?");
      throw new Error(`never: ${expression}; the page shows: ${shown}`);
    };
    let clicks = 0;
    const click = async (selector) => {
      clicks++;
      if (!(await page.clickOn(selector))) throw new Error(`nothing to click: ${selector}`);
    };
    try {
      await untilLoaded(page);
      await until(`document.querySelector(".chooser .folder-actions button")`, 60_000);
      // the proposals come a moment after the page
      await sleep(1500);
      const proposed = await page.eval(`[...document.querySelectorAll(".proposed-folder .proposed-path")].map((e) => e.textContent)`);
      await picture("welcome");
      if (kind === "calibre") {
        const at = proposed.indexOf(folder);
        if (at < 0) throw new Error(`the calibre library was not proposed (${proposed.join(", ") || "nothing"})`);
        // 1. the folder proposed
        await click(`.proposed li:nth-child(${at + 1}) .proposed-folder`);
      } else {
        // the system's dialog, answered in the page (see \`adopt\`)
        await page.eval(`(() => {
          const fetched = window.fetch.bind(window);
          window.fetch = (url, init) =>
            String(url).includes("plugin%3Adialog%7Copen")
              ? Promise.resolve(new Response(JSON.stringify(${JSON.stringify(folder)}), { headers: { "Content-Type": "application/json", "Tauri-Response": "ok" } }))
              : fetched(url, init);
        })()`);
        // 1. "Choose the folder…" (or "Choose another folder…" when folders are proposed)
        await click(`.chooser .folder-actions button:last-child`);
      }
      await until(`document.querySelector(".folder-plan") && document.querySelector(".folder-actions button.primary")`);
      await picture("found");
      // 2. "Use this folder", timed in the page from the click
      await page.eval(`(() => {
        const t = (window.__first = { first: null, end: null, clicked: null, both: false });
        const look = () => {
          if (t.clicked === null) return;
          const now = performance.now() - t.clicked;
          if (t.first === null && document.querySelector(".book-card")) t.first = now;
          const said = document.querySelector(".add-result");
          const asked = document.querySelector(".first-look");
          if (t.end === null && (said || asked)) t.end = now;
          if (said && asked) t.both = true;
        };
        new MutationObserver(look).observe(document.body, { subtree: true, childList: true });
        document.querySelector(".folder-actions button.primary").addEventListener("click", () => (t.clicked = performance.now()), { capture: true });
      })()`);
      await click(".folder-actions button.primary");
      const toTheWall = clicks;
      await until(`window.__first.end !== null`, 600_000);
      if (kind !== "empty") {
        // 3. what was taken in is said, read, then closed (an empty folder has nothing to tell)
        await until(`document.querySelector(".add-result")`, 10_000);
        await picture("taken-in");
        await click(".add-result .add-result-head button");
      }
      // one thing at a time (lot G of docs/DESIGN-AUDIT.md): the theme, in its place
      await until(`document.querySelector(".first-look .theme-card") && !document.querySelector(".add-result")`, 10_000);
      await picture("which-theme");
      // the last: a theme, the terminal, the third (since session 57b the bookcases are composed in
      // Settings; clicked in the page, as the bookcase was: the debugging port's mouse waits for the
      // answer of a frame, which the window, on a bookcase, did not give)
      clicks++;
      if (!(await page.eval(`(() => { const e = document.querySelector(".first-look .theme-card:nth-child(3)"); e?.click(); return !!e; })()`))) throw new Error("no theme to choose");
      await until(`localStorage.getItem("armarius.theme") === "terminal"`, 10_000);
      await picture("the-wall");
      const t = await page.eval(`window.__first`);
      if (toTheWall > 2 || clicks > (kind === "empty" ? 3 : 4)) throw new Error(`${toTheWall} clicks to the wall, ${clicks} with the theme`);
      if (t.both) throw new Error("the theme was asked while what was taken in was still said");
      const wall = await page.eval(
        `document.querySelector(".beginning") ? "“" + document.querySelector(".beginning p").textContent + "”" : document.querySelectorAll(".cover-grid .book-card[data-book]").length + " covers in sight"`,
      );
      const seconds = (ms) => (ms === null ? "—" : `${(ms / 1000).toFixed(2)} s`);
      if (kind === "calibre") {
        // calibre's columns, ticked at first, came in with the books: each that can is a field, and as many books have a value
        const columns = await page.eval(`window.__TAURI_INTERNALS__.invoke("calibre_columns")`);
        const can = columns.filter((c) => c.as);
        const books = await page.eval(`Promise.all(${JSON.stringify(can.map((c) => c.field ?? ""))}.map((id) => window.__TAURI_INTERNALS__.invoke("field_books", { id })))`);
        const short = can.flatMap((c, i) => (c.field && books[i] === c.books ? [] : [`${c.name} (${c.as}): ${books[i]} of ${c.books}`]));
        if (short.length || (!options.calibre && can.length !== CAN_COME)) throw new Error(`calibre's columns that did not come in whole: ${short.join(", ") || `${can.length} of ${CAN_COME}`}`);
        said.push("", `calibre's columns become fields, books with a value: ${can.map((c, i) => `${c.name} (${c.as}) ${books[i]}`).join(", ")}.`);
      }
      lines.push(
        `| ${kind} (${counted[kind]} books) | ${toTheWall} | ${clicks} | ${proposed.length ? proposed.map((p) => (p === folder ? `**${basename(p)}**` : basename(p))).join(", ") : "nothing"} | ${seconds(t.first)} | ${seconds(t.end)} | ${wall} |`,
      );
      console.log(`${kind}: ${toTheWall} clicks to the wall, ${clicks} with the theme; ${wall}`);
    } catch (e) {
      failed = true;
      await picture("FAILED").catch(() => {});
      lines.push(`| ${kind} | — | — | — | — | — | FAILED: ${String(e.message ?? e).replace(/\|/g, "/")} |`);
      console.error(`${kind}: ${e.message ?? e}`);
    }
    if (s.errors.length) lines.push("", `The page's errors (${kind}): ${s.errors.join(" | ")}`, "");
    if (pictures.length) lines.push("", ...pictures.map((p) => `- ${p}`), "");
    await stop(s);
  }
  lines.push(
    ...said,
    "",
    "Clicks counted from the first screen: the folder (proposed, or the system's dialog), “Use this folder”; then what was taken in closed (nothing is said of an empty folder), a theme. The dialog itself is answered in the page.",
  );
  writeFileSync(join(out, "first.md"), `${lines.join("\n")}\n`);
  console.log(`written: ${join(out, "first.md")}`);
  if (failed) process.exit(1);
  copies.ended();
}

// ---------------------------------------------------------------- The system's own mouse

/** The Win32 calls the system's mouse needs, for PowerShell's Add-Type. */
const WIN32 = `
Add-Type -TypeDefinition @"
using System; using System.Runtime.InteropServices;
public static class M {
  [StructLayout(LayoutKind.Sequential)] public struct MI { public int dx, dy; public uint data, flags, time; public IntPtr extra; }
  [StructLayout(LayoutKind.Explicit)] public struct IN { [FieldOffset(0)] public uint type; [FieldOffset(8)] public MI mi; }
  [StructLayout(LayoutKind.Sequential)] public struct P { public int x, y; }
  [StructLayout(LayoutKind.Sequential)] public struct R { public int l, t, r, b; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out R r);
  [DllImport("user32.dll", SetLastError = true)] public static extern uint SendInput(uint n, IN[] i, int size);
  [DllImport("user32.dll")] public static extern int GetSystemMetrics(int i);
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr v);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref P p);
  [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(P p);
  [DllImport("user32.dll")] public static extern IntPtr GetAncestor(IntPtr h, uint flags);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, IntPtr pid);
  [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
  [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint a, uint b, bool on);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int ht, uint flags);
  /** The window brought to the front (the input of the window in front borrowed for it). */
  public static bool Front(IntPtr h) {
    ShowWindow(h, 9);
    uint mine = GetCurrentThreadId(), theirs = GetWindowThreadProcessId(GetForegroundWindow(), IntPtr.Zero);
    if (theirs != mine) AttachThreadInput(mine, theirs, true);
    BringWindowToTop(h); SetForegroundWindow(h);
    if (theirs != mine) AttachThreadInput(mine, theirs, false);
    System.Threading.Thread.Sleep(300);
    return GetForegroundWindow() == h;
  }
  /** Whether the point of the screen is in the window h (or a window inside it: WebView2's). */
  public static bool Inside(IntPtr h, int x, int y) {
    var p = new P(); p.x = x; p.y = y;
    return GetAncestor(WindowFromPoint(p), 2) == h;
  }
  // A pen, injected as the system's own (Windows 10 1809 and later): its contact, unlike a mouse's
  // button, is captured by the element it touches first (the pointer's implicit capture).
  [StructLayout(LayoutKind.Explicit, Size = 128)] public struct PEN {
    [FieldOffset(0)] public uint type;
    [FieldOffset(8)] public uint pointerType; [FieldOffset(12)] public uint pointerId; [FieldOffset(16)] public uint frameId; [FieldOffset(20)] public uint pointerFlags;
    [FieldOffset(32)] public IntPtr hwndTarget; [FieldOffset(40)] public int x; [FieldOffset(44)] public int y;
    [FieldOffset(104)] public uint penFlags; [FieldOffset(108)] public uint penMask; [FieldOffset(112)] public uint pressure;
  }
  [DllImport("user32.dll", SetLastError = true)] public static extern IntPtr CreateSyntheticPointerDevice(uint type, uint count, uint mode);
  [DllImport("user32.dll", SetLastError = true)] public static extern bool InjectSyntheticPointerInput(IntPtr device, PEN[] info, uint count);
  static IntPtr pen = IntPtr.Zero; static uint frame = 0;
  public static void Pen(IntPtr h, int x, int y, string what) {
    if (what == "down" && !Inside(h, x, y)) throw new Exception("the point " + x + "," + y + " is not in Armarius's window: nothing touched");
    if (pen == IntPtr.Zero) pen = CreateSyntheticPointerDevice(3, 1, 1);
    if (pen == IntPtr.Zero) throw new Exception("no pen could be made: " + Marshal.GetLastWin32Error());
    var i = new PEN[1]; i[0].type = 3; i[0].pointerType = 3; i[0].pointerId = 0; i[0].frameId = ++frame;
    // INRANGE 0x2, INCONTACT 0x4, FIRSTBUTTON 0x10, PRIMARY 0x2000, DOWN 0x10000, UPDATE 0x20000, UP 0x40000
    i[0].pointerFlags = what == "down" ? 0x2u | 0x4 | 0x10000 : what == "up" ? 0x2u | 0x40000 : what == "hover" ? 0x2u | 0x20000 : what == "away" ? 0x20000u : 0x2u | 0x4 | 0x20000;
    i[0].x = x; i[0].y = y; i[0].penMask = 1; i[0].pressure = (what == "down" || what == "move") ? 512u : 0u;
    if (!InjectSyntheticPointerInput(pen, i, 1)) throw new Exception("the pen refused: " + Marshal.GetLastWin32Error());
  }
  public static void At(IntPtr h, int x, int y, uint extra) {
    // (a press only where the window is: never on another program; a release anywhere, so that no button stays held)
    if (extra == 0x0002 && !Inside(h, x, y)) throw new Exception("the point " + x + "," + y + " is not in Armarius's window: nothing pressed");
    // (absolute, on the whole desktop: 0 to 65535 across the virtual screen)
    int vx = GetSystemMetrics(76), vy = GetSystemMetrics(77), vw = GetSystemMetrics(78), vh = GetSystemMetrics(79);
    var i = new IN[1]; i[0].type = 0;
    i[0].mi.dx = (int)Math.Round((x - vx) * 65535.0 / (vw - 1)); i[0].mi.dy = (int)Math.Round((y - vy) * 65535.0 / (vh - 1));
    i[0].mi.flags = 0x0001 | 0x8000 | 0x4000 | extra;
    if (SendInput(1, i, Marshal.SizeOf(typeof(IN))) != 1) throw new Exception("SendInput refused: " + Marshal.GetLastWin32Error());
  }
}
"@
[void][M]::SetProcessDpiAwarenessContext([IntPtr]-4)
`;

/**
 * A picture of the window into `file` (PNG), and how it was taken: "port" or "window".
 *
 * The debugging port's own picture (`Page.captureScreenshot`) waits for a frame drawn for it. On a
 * bookcase it never comes (session 60: on a page that draws the wood's pictures, any picture more
 * put in it, a cover dragged in the light theme among them), while the window draws every change
 * and the page does nothing. And while the picture is awaited, the connection that asked for it
 * answers nothing more after a second or so, on any of its sessions: not a press of the mouse, not
 * a question, not a session detached. The run's connection stopped there, at its first picture,
 * every time it ran on a bookcase until 0.9.0. So the picture is asked on a connection of its own
 * to the page, closed if it does not answer in time (which frees the window: a new connection is
 * answered), the next one asked on a new connection and for less long; and the window's picture is
 * taken by the system then (PrintWindow), as drawn.
 */
async function windowShot(s, file) {
  s.shots ??= { port: null, patience: 10_000, hung: 0 };
  const shots = s.shots;
  if (!shots.port) {
    shots.port = new Port(`ws://127.0.0.1:${s.port}/devtools/page/${s.targetId}`);
    await shots.port.opened;
  }
  const shot = await Promise.race([shots.port.send("Page.captureScreenshot", { format: "png" }).catch(() => null), sleep(shots.patience).then(() => null)]);
  if (shot) {
    writeFileSync(file, Buffer.from(shot.data, "base64"));
    shots.patience = 10_000;
    return "port";
  }
  shots.port.close();
  shots.port = null;
  shots.patience = 3000;
  shots.hung++;
  windowPicture(s.child.pid, file);
  return "window";
}

/** The window of the process `pid` as the system draws it (PrintWindow, covered or not), saved as a PNG. */
function windowPicture(pid, file) {
  // (the PowerShell made aware of the screen's scale: else it reads the window's size in pixels of
  // a 1× screen while the window draws in the screen's own, and keeps its top left quarter on a 2×
  // screen, as the pictures of the oak taken this way by session 57 were)
  powershell(`Add-Type -AssemblyName System.Drawing
Add-Type -Name P -Namespace Y -MemberDefinition '[DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f); [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r); [DllImport("user32.dll")] public static extern bool SetProcessDPIAware(); public struct RECT { public int L, T, R, B; }'
[void][Y.P]::SetProcessDPIAware()
$h = (Get-Process -Id ${pid}).MainWindowHandle
$r = New-Object Y.P+RECT; [void][Y.P]::GetClientRect($h, [ref]$r)
$b = New-Object System.Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T)
$g = [System.Drawing.Graphics]::FromImage($b); $dc = $g.GetHdc()
# 1 the client area only, 2 drawn in full (WebView2 included)
$ok = [Y.P]::PrintWindow($h, $dc, 3); $g.ReleaseHdc($dc)
if (-not $ok) { throw "PrintWindow refused" }
$b.Save('${file.replace(/'/g, "''")}', [System.Drawing.Imaging.ImageFormat]::Png)`);
}

function powershell(script) {
  const out = spawnSync("powershell", ["-NoProfile", "-Command", `$ErrorActionPreference = "Stop"\n${WIN32}\n${script}`], { encoding: "utf8" });
  if (out.status !== 0) throw new Error(`the system's mouse: ${out.stderr.trim().split("\n")[0]}`);
  return out.stdout.trim();
}

/**
 * The system's mouse (SendInput, as a hand's mouse comes to the window: through the system and
 * the window's own messages, not through the debugging port), in the window `hwnd`, brought to
 * the front first. `moves` are points of the screen in physical pixels, each [x, y, what], what:
 * "move", "down", "up"; `gap` the milliseconds between two. A press outside the window is
 * refused, so that a window put in front of it by the person is never clicked.
 */
function systemMouse(hwnd, moves, gap = 12) {
  powershell(`$h = [IntPtr]${hwnd}
if (-not [M]::Front($h)) { throw "Armarius's window could not be brought to the front" }
${moves.map(([x, y, what]) => `[M]::At($h, ${Math.round(x)}, ${Math.round(y)}, ${what === "down" ? "0x0002" : what === "up" ? "0x0004" : "0"}); Start-Sleep -Milliseconds ${gap}`).join("\n")}`);
}

/**
 * A pen's stroke, injected as the system's own, in one PowerShell (the pen lives as long as it):
 * hover over the first point, touch, move along `moves`, stay `hold` ms on the last point, lift.
 * Resolves once lifted; `held` resolves when it stays on the last point, to look meanwhile.
 */
function systemPen(hwnd, moves, hold = 1500, gap = 12) {
  const [first, ...rest] = moves;
  const script = `${WIN32}\n$ErrorActionPreference = "Stop"\n$h = [IntPtr]${hwnd}
if (-not [M]::Front($h)) { throw "Armarius's window could not be brought to the front" }
[M]::Pen($h, ${Math.round(first[0])}, ${Math.round(first[1])}, "hover"); Start-Sleep -Milliseconds 100
[M]::Pen($h, ${Math.round(first[0])}, ${Math.round(first[1])}, "down"); Start-Sleep -Milliseconds ${gap}
${rest.map(([x, y]) => `[M]::Pen($h, ${Math.round(x)}, ${Math.round(y)}, "move"); Start-Sleep -Milliseconds ${gap}`).join("\n")}
"held"
${Array.from({ length: Math.ceil(hold / 50) }, () => `[M]::Pen($h, ${Math.round(moves.at(-1)[0])}, ${Math.round(moves.at(-1)[1])}, "move"); Start-Sleep -Milliseconds 50`).join("\n")}
[M]::Pen($h, ${Math.round(moves.at(-1)[0])}, ${Math.round(moves.at(-1)[1])}, "up"); Start-Sleep -Milliseconds 50
[M]::Pen($h, ${Math.round(moves.at(-1)[0])}, ${Math.round(moves.at(-1)[1])}, "away")`;
  const child = spawn("powershell", ["-NoProfile", "-Command", script], { stdio: ["ignore", "pipe", "pipe"] });
  let errors = "";
  child.stderr.on("data", (d) => (errors += d));
  const held = new Promise((done) => child.stdout.on("data", (d) => String(d).includes("held") && done()));
  const lifted = new Promise((done, failed) => child.on("exit", (code) => (code === 0 ? done() : failed(new Error(`the pen: ${errors.trim().split("\n")[0]}`)))));
  return { held: Promise.race([held, lifted]), lifted };
}

/**
 * The window made `width` by `height` CSS pixels inside (`pages --size`): its frame and the
 * screen's scale counted, so that the page is laid out at that size whatever the screen. Gives
 * what the page then says of itself.
 */
async function sizeWindow(session, page, [width, height]) {
  const dpr = await page.eval(`devicePixelRatio`);
  powershell(`$h = (Get-Process -Id ${session.child.pid}).MainWindowHandle
$w = New-Object M+R; $c = New-Object M+R
[void][M]::GetWindowRect($h, [ref]$w); [void][M]::GetClientRect($h, [ref]$c)
$fw = ($w.r - $w.l) - ($c.r - $c.l); $fh = ($w.b - $w.t) - ($c.b - $c.t)
[void][M]::SetWindowPos($h, [IntPtr]::Zero, 0, 0, [int](${width} * ${dpr}) + $fw, [int](${height} * ${dpr}) + $fh, 0x0016)
Start-Sleep -Milliseconds 1200`);
  return page.eval(`[innerWidth, innerHeight].join(" × ")`);
}

/** The window of the program, and where the page's point (x, y), in CSS pixels, is on the screen in physical pixels. */
async function onScreen(session, page, moveTo = null) {
  const [hwnd, left, top] = powershell(`$h = (Get-Process -Id ${session.child.pid}).MainWindowHandle
${moveTo ? `[void][M]::SetWindowPos($h, [IntPtr]::Zero, ${moveTo[0]}, ${moveTo[1]}, 0, 0, 0x0015); Start-Sleep -Milliseconds 1500` : ""}
$p = New-Object M+P
[void][M]::ClientToScreen($h, [ref]$p)
"$($h.ToInt64()) $($p.x) $($p.y)"`)
    .split(/\s+/)
    .map(Number);
  const dpr = await page.eval(`devicePixelRatio`);
  return { hwnd, at: ([x, y]) => [left + x * dpr, top + y * dpr] };
}

/**
 * A cover dragged onto a shelf of the menu's column with the system's own mouse (SendInput), in
 * the application built for release: what a hand does, as near as a program can come (the fault
 * of 0.8.1 the debugging port's mouse did not show). Then three books chosen. The shelf
 * "Dragged by the system's mouse" is made in the library first (it is a copy).
 */
async function drag(options) {
  if (!options.work) usage("--work is needed");
  const app = resolve(options.app ?? DEFAULT_APP);
  const port = Number(options.port ?? 9232);
  const books = sizesOf(options, "1000")[0];
  const place = libraryPlace(options.work, books);
  const s = await start(app, place, port);
  const { page } = s;
  const report = [];
  try {
    await untilLoaded(page);
    await page.eval(`${W}.drawnWhen(() => ${W}.marks.covers)`);
    await page.eval(`(${helpers.toString()})()`);
    const SHELF = "Dragged by the system's mouse";
    const shelf = await page.eval(`${W}.invoke("shelves").then(async (all) => {
      const had = all.find((s) => s.name === ${JSON.stringify(SHELF)});
      const s = had ?? (await ${W}.invoke("shelf_create", { name: ${JSON.stringify(SHELF)}, search: null, books: [] }));
      if (!s.pinned) await ${W}.invoke("shelf_change", { id: s.id, change: { pinned: true } });
      if (s.books.length) await ${W}.invoke("shelf_put", { id: s.id, books: s.books, on: false });
      return s.id;
    })`);
    // the window reads its shelves again when it is shown again: open it anew
    await stop(s);
    const t = await start(app, place, port);
    Object.assign(s, t);
    const p = t.page;
    await untilLoaded(p);
    await p.eval(`${W}.drawnWhen(() => ${W}.marks.covers)`);
    await p.eval(`(${helpers.toString()})()`);
    if (!(await p.eval(`${W}.drawnWhen(() => ${W}.find(".sidebar .nav-shelf", ${JSON.stringify(SHELF)}), 10000).then(() => true, () => false)`))) throw new Error("the shelf is not in the menu");
    const { hwnd, at: screen } = await onScreen(t, p, options.at ? options.at.split(",").map(Number) : null);
    console.log(`the window: ${await p.eval(`[devicePixelRatio, innerWidth, innerHeight].join(" ")`)} (pixel ratio, width, height)`);
    const onShelf = `${W}.invoke("shelves").then((all) => all.find((s) => s.id === ${JSON.stringify(shelf)}).books)`;
    // (what the page saw of the pointer, to say where a drag that fails stopped)
    await p.eval(`(() => {
      const seen = (window.__seen = []);
      for (const type of ["pointerdown", "pointermove", "pointerup", "pointercancel", "gotpointercapture", "lostpointercapture", "mousedown", "mouseup", "click", "dragstart", "selectstart", "blur"])
        window.addEventListener(type, (e) => { const last = seen[seen.length - 1]; if (type === "pointermove" && last?.type === "pointermove") { last.n++; return; } seen.push({ type, n: 1, target: e.target?.className?.toString?.().slice(0, 40) ?? String(e.target), buttons: (e.pointerType ? e.pointerType[0] : "") + e.buttons, at: Math.round(e.timeStamp) }); }, true);
    })()`);
    const one = async (book, count) => {
      await p.eval(`(document.querySelector('[data-book="${book}"] .cover').scrollIntoView({ block: "center", behavior: "instant" }), window.__seen.length = 0, 0)`);
      await sleep(700);
      const from = screen(await p.eval(`(() => { const r = document.querySelector('[data-book="${book}"] .cover').getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()`));
      const to = screen(await p.eval(`${W}.at(${W}.find(".sidebar .nav-shelf", ${JSON.stringify(SHELF)}))`));
      const path = [
        [...from, "move"],
        [...from, "down"],
      ];
      for (let i = 1; i <= 30; i++) path.push([from[0] + ((to[0] - from[0]) * i) / 30, from[1] + ((to[1] - from[1]) * i) / 30, "move"]);
      const look = () =>
        p.eval(
          `({ picture: document.querySelector(".drag-picture")?.textContent ?? null, image: !!document.querySelector(".drag-picture img"), over: ${W}.find(".sidebar .nav-shelf", ${JSON.stringify(SHELF)})?.dataset.drop ?? null, dropping: !!document.querySelector(".sidebar.dropping") })`,
        );
      let held;
      if (options.device === "pen") {
        const stroke = systemPen(
          hwnd,
          path.filter(([, , what]) => what !== "down").map(([x, y]) => [x, y]),
        );
        await stroke.held;
        await sleep(300);
        held = await look();
        await stroke.lifted;
      } else {
        systemMouse(hwnd, path);
        await sleep(200);
        held = await look();
        systemMouse(hwnd, [[...to, "up"]]);
      }
      await sleep(1200);
      const after = await p.eval(onShelf);
      const seen = await p.eval(`window.__seen.map((e) => e.type + (e.n > 1 ? "×" + e.n : "") + "(" + e.target + "," + e.buttons + ")").join(" ")`);
      return { book, count, held, onShelf: after, seen };
    };
    const book = (await p.eval(`${W}.wall()`))[7];
    report.push(await one(book, 1));
    const three = (await p.eval(`${W}.wall()`)).slice(10, 13);
    await p.clickOn(`[data-book="${three[0]}"] .cover`, 2);
    await p.clickOn(`[data-book="${three[2]}"] .cover`, 8);
    report.push(await one(three[1], 3));
    await p.key("Escape");
  } finally {
    await stop(s);
  }
  let failed = false;
  for (const r of report) {
    const dropped = r.count === 1 ? r.onShelf.includes(r.book) : r.onShelf.length >= 4;
    if (!dropped) failed = true;
    console.log(
      `${r.count === 1 ? "a cover" : "three books"} (book ${r.book}): ${dropped ? "DROPPED on the shelf" : "NOT on the shelf"}; held over the shelf: ${JSON.stringify(r.held)}; the shelf holds ${JSON.stringify(r.onShelf)}\n  the page saw: ${r.seen}`,
    );
  }
  if (failed) process.exit(1);
}

// ---------------------------------------------------------------- The memory, the whole wall scrolled

/**
 * What the program and its WebView2 processes hold once open, once the whole wall was scrolled to
 * its end (every cover drawn once, as a person looking through the library), back at its top,
 * and a while later. The Task Manager's "Memory" of Armarius is the sum of these processes'
 * private working sets: it shows them as one group.
 */
/**
 * Chromium's own account of each WebView2 process's memory (memory-infra), by its allocators at
 * their first level (malloc, partition_alloc, blink_gc, v8, discardable, gpu, cc…), in bytes:
 * where a process's memory goes, which its working set does not say.
 */
async function memoryDump(browser) {
  const events = [];
  let complete;
  const done = new Promise((resolved) => (complete = resolved));
  browser.on((message) => {
    if (message.method === "Tracing.dataCollected") events.push(...message.params.value);
    else if (message.method === "Tracing.tracingComplete") complete();
  });
  await browser.send("Tracing.start", {
    transferMode: "ReportEvents",
    traceConfig: { includedCategories: ["disabled-by-default-memory-infra"], memoryDumpConfig: { triggers: [] } },
  });
  await browser.send("Tracing.requestMemoryDump", { levelOfDetail: "detailed" });
  await browser.send("Tracing.end");
  await done;
  const names = {};
  for (const e of events) if (e.ph === "M" && e.name === "process_name") names[e.pid] = e.args.name;
  const out = {};
  for (const e of events) {
    const allocators = e.ph === "v" ? e.args?.dumps?.allocators : null;
    if (!allocators) continue;
    const sizes = (out[`${names[e.pid] ?? "?"} ${e.pid}`] ??= {});
    for (const [name, dump] of Object.entries(allocators)) {
      if (name.split("/").length > Number(process.env.DUMP_DEPTH ?? 1)) continue;
      const size = dump.attrs?.size?.value;
      if (size) sizes[name] = Math.max(sizes[name] ?? 0, parseInt(size, 16));
    }
  }
  return out;
}

/** Settings › Look: each theme, then each material of the bookcase, shown a second; then the theme there was, and the wall. */
async function everyLook(page) {
  const click = (selector, i = 0) => page.eval(`(document.querySelectorAll(${JSON.stringify(selector)})[${i}]?.click(), 0)`);
  const count = (selector) => page.eval(`document.querySelectorAll(${JSON.stringify(selector)}).length`);
  await click(".sidebar .settings-entry");
  await page.eval(`${W}.drawnWhen(() => document.querySelector(".composer .chip.material"))`);
  const cards = ".looks .theme-card";
  const first = await page.eval(`[...document.querySelectorAll("${cards}")].findIndex((c) => c.getAttribute("aria-checked") === "true")`);
  const materials = ".composer button.chip.material";
  let seen = 0;
  for (let i = 0; i < (await count(cards)); i++, seen++) {
    await click(cards, i);
    await sleep(1000);
  }
  // (the first is a wood: the backs that follow are offered on a wood alone)
  const columns = await count(".composer .composer-row:first-of-type button.chip.material");
  const order = [...Array(await count(materials)).keys()].sort((a, b) => (a < columns ? 0 : 1) - (b < columns ? 0 : 1));
  for (const i of [...order.filter((i) => i < columns), 0, ...order.filter((i) => i >= columns)]) {
    await click(materials, i);
    await sleep(1000);
    seen++;
  }
  if (first >= 0) await click(cards, first);
  await sleep(1000);
  await click('.sidebar [data-page="library"], .sidebar .nav > li:nth-child(2) button');
  await page.eval(`${W}.drawnWhen(() => document.querySelector(".cover-grid img")?.complete)`);
  return seen;
}

async function memory(options) {
  if (!options.work) usage("--work is needed");
  const app = resolve(options.app ?? DEFAULT_APP);
  const port = Number(options.port ?? 9232);
  const runs = Number(options.runs ?? 3);
  const step = Number(options.step ?? 150);
  NO_SHARP = !!options["no-sharp"];
  NETWORK = false;
  THEME = options.theme ? (THEMES[options.theme] ?? options.theme) : null;
  const results = {};
  const lines = [];
  for (const books of sizesOf(options, "1000")) {
    const place = libraryPlace(options.work, books);
    if (!existsSync(join(place.data, "config.json"))) usage(`no data folder for ${books} books: run "prepare" first`);
    results[books] = [];
    for (let i = 1; i <= runs; i++) {
      const s = await start(app, place, port);
      const { page } = s;
      await untilLoaded(page);
      await page.eval(`${W}.drawnWhen(() => ${W}.marks.covers)`);
      if (options.at) await onScreen(s, page, options.at.split(",").map(Number));
      if (options.size) await sizeWindow(s, page, options.size.split(/[x×,]/).map(Number));
      await page.send("Performance.enable");
      const at = async (label) => {
        await sleep(3000);
        const m = memoryOf(s.child.pid);
        const metrics = Object.fromEntries((await page.send("Performance.getMetrics")).metrics.map((x) => [x.name, x.value]));
        const [images, sharp] = await page.eval(`(() => { const all = [...document.querySelectorAll(".cover-grid img")]; return [all.length, all.filter((i) => /h=\\d+$/.test(i.src)).length]; })()`);
        return { label, ...m, jsHeap: metrics.JSHeapUsedSize, images, sharp };
      };
      const run = { open: await at("open"), window: await page.eval(`[devicePixelRatio, innerWidth, innerHeight].join(" ")`) };
      if (options.dump) run.open.dump = await memoryDump(s.browser);
      // the wall scrolled to its end a screen at a time, as fast as its covers come
      const scrollTo = async (end) => {
        const started = Date.now();
        for (;;) {
          const [top, height, max] = await page.eval(`(() => { const c = document.querySelector("main.content"); return [c.scrollTop, c.clientHeight, c.scrollHeight - c.clientHeight]; })()`);
          if (end ? top >= max - 1 : top <= 0) break;
          await page.eval(`(document.querySelector("main.content").scrollTop += ${end ? "" : "-"}${Math.round(height * 0.8)}, 0)`);
          await sleep(step);
          // (the covers of the screen drawn before the next: each is decoded once, as for a person)
          await page.eval(`${W}.drawnWhen(() => [...document.querySelectorAll(".cover-grid img")].every((i) => i.complete))`);
          if (Date.now() - started > 45 * 60_000) throw new Error("the wall took over 45 minutes to scroll");
        }
        return Date.now() - started;
      };
      if (options.themes) {
        run.seen = await everyLook(page);
        run.themes = await at("every theme and material seen");
      }
      const watched = watchMemory(run.themes ?? run.open, s.child.pid);
      run.down = await scrollTo(true);
      run.end = await at("end");
      if (options.dump) run.end.dump = await memoryDump(s.browser);
      run.up = await scrollTo(false);
      run.top = await at("top");
      // (the few seconds after it too: the drawings grow once the wall stops)
      run.peak = watched();
      await sleep(27_000);
      run.later = await at("30 s later");
      // (--gc: then a whole collection of the page's garbage, V8's and Blink's: what is only
      // garbage not yet collected is given back, what something still holds is not)
      if (options.gc) {
        await page.send("HeapProfiler.collectGarbage");
        run.gc = await at("after a garbage collection");
        if (options.dump) run.gc.dump = await memoryDump(s.browser);
      }
      results[books].push(run);
      const mb = (b) => (b / 1e6).toFixed(1);
      const one = (r) =>
        `${r.label} (${r.images} covers drawn, ${r.sharp} sharp): program ${mb(r.program)} MB, WebView2 ${mb(r.webview)} (${Object.entries(r.kinds)
          .map(([k, v]) => `${k} ${mb(v)}`)
          .join(", ")}), all ${mb(r.program + r.webview)}, JS heap ${mb(r.jsHeap)}`;
      const { reads, highest } = run.peak;
      const peak = `the highest on the way, of ${reads} readings: all ${mb(highest.all)} MB (program ${mb(highest.program)}, the largest of WebView2's ${mb(highest.largest)})`;
      const text = `${books} books, start ${i} (window ${run.window}: pixel ratio, width, height; down ${(run.down / 1000).toFixed(0)} s, up ${(run.up / 1000).toFixed(0)} s):\n  ${[...[run.open, run.themes, run.end, run.top, run.later, run.gc].filter(Boolean).map(one), peak].join("\n  ")}`;
      console.log(text);
      lines.push(text);
      for (const [when, dumped] of [
        ["the end", run.end.dump],
        ["after the collection", run.gc?.dump],
      ]) {
        if (!dumped) continue;
        const dump = Object.entries(dumped)
          .map(
            ([p, sizes]) =>
              `  ${p}: ${Object.entries(sizes)
                .sort((a, b) => b[1] - a[1])
                .filter(([, v]) => v > 1e6)
                .map(([k, v]) => `${k} ${mb(v)}`)
                .join(", ")}`,
          )
          .join("\n");
        console.log(`  ${when}, by allocator (MB):\n${dump}`);
        lines.push(`  ${when}, by allocator (MB):\n${dump}`);
      }
      if (s.errors.length) lines.push(`  errors in the page: ${s.errors.join(" / ")}`);
      await stop(s);
    }
  }
  const median = (values) => [...values].sort((a, b) => a - b)[Math.floor(values.length / 2)];
  const table = ["| Books | When | The program | WebView2 | … its GPU process | … the page's | All (the Task Manager's group) |", "|---|---|---|---|---|---|---|"];
  for (const [books, rs] of Object.entries(results))
    for (const when of ["open", "themes", "end", "top", "later", "gc"].filter((w) => rs[0][w])) {
      const pick = (f) => `${(median(rs.map((r) => f(r[when]))) / 1e6).toFixed(0)} MB`;
      table.push(
        `| ${books} | ${rs[0][when].label} | ${pick((r) => r.program)} | ${pick((r) => r.webview)} | ${pick((r) => r.kinds["gpu-process"] ?? 0)} | ${pick((r) => r.kinds.renderer ?? 0)} | ${pick((r) => r.program + r.webview)} |`,
      );
    }
  const text = [`Armarius's memory, the wall scrolled to its end and back, ${today()}: ${app}, ${runs} starts at each size (medians; private working sets).`, "", ...table, "", ...lines].join("\n");
  const stem = join(resolve(options.work), `memory-${today()}`);
  writeFileSync(`${stem}.md`, `${text}\n`);
  writeFileSync(`${stem}.json`, JSON.stringify(results, null, 2));
  console.log(`\n${table.join("\n")}\nwritten: ${stem}.md and .json`);
}

/**
 * Sharp covers (session 54): at each size of Settings, every cover in sight drawn from a picture at
 * least as tall as it is drawn, in pixels of the screen, once the page was left still.
 */
async function sharpCheck(options) {
  if (!options.work) usage("--work is needed");
  const app = resolve(options.app ?? DEFAULT_APP);
  const port = Number(options.port ?? 9232);
  const books = sizesOf(options, "1000")[0];
  const place = libraryPlace(options.work, books);
  const s = await start(app, place, port);
  const { page } = s;
  const lines = [];
  const rows = [
    "| Size | Where | Pixel ratio | Covers in sight | Drawn (px of the screen) | From a picture at least as tall | Sharp pictures | Shorter (picture / drawn) |",
    "|---|---|--:|--:|--:|--:|--:|---|",
  ];
  try {
    await untilLoaded(page);
    await page.eval(`${W}.drawnWhen(() => ${W}.marks.covers)`);
    if (options.at) await onScreen(s, page, options.at.split(",").map(Number));
    const measure = () =>
      page.eval(`(() => {
        const dpr = devicePixelRatio;
        const seen = [...document.querySelectorAll(".cover-grid .cover img")].filter((i) => { const r = i.getBoundingClientRect(); return r.bottom > 0 && r.top < innerHeight && i.complete; });
        const each = seen.map((i) => ({ drawn: Math.ceil(i.parentElement.offsetHeight * dpr), natural: i.naturalHeight, sharp: /h=\\d+$/.test(i.src) }));
        return { dpr, each };
      })()`);
    for (const density of ["xsmall", "small", "medium", "large", "xlarge"]) {
      await page.eval(
        `(() => { const k = "armarius.design"; const d = JSON.parse(localStorage.getItem(k) ?? "{}") ?? {}; localStorage.setItem(k, JSON.stringify({ ...d, density: "${density}" })); location.reload(); })()`,
      );
      await sleep(500);
      await untilLoaded(page);
      await page.eval(`${W}.drawnWhen(() => ${W}.marks.covers)`);
      for (const where of ["top", "a screen down"]) {
        if (where !== "top") await page.eval(`(document.querySelector("main.content").scrollTop += document.querySelector("main.content").clientHeight, 0)`);
        // (still: the sharp pictures are asked 250 ms after the last scroll, then made)
        await sleep(4000);
        const { dpr, each } = await measure();
        const tall = each.filter((c) => c.natural >= c.drawn);
        const short = each.filter((c) => c.natural < c.drawn).map((c) => `${c.natural}/${c.drawn}`);
        const drawn = [...new Set(each.map((c) => c.drawn))].join(", ");
        rows.push(`| ${density} | ${where} | ${dpr} | ${each.length} | ${drawn} | ${tall.length} | ${each.filter((c) => c.sharp).length} | ${short.join(" ") || "none"} |`);
        console.log(rows[rows.length - 1]);
      }
    }
    if (s.errors.length) lines.push(`errors in the page: ${s.errors.join(" / ")}`);
  } finally {
    await page
      .eval(`(() => { const k = "armarius.design"; const d = JSON.parse(localStorage.getItem(k) ?? "{}") ?? {}; delete d.density; localStorage.setItem(k, JSON.stringify(d)); })()`)
      .catch(() => {});
    await stop(s);
  }
  const text = [
    `Sharp covers, ${today()}: ${app}, ${books} books. Every cover in sight once the page was left still 4 s; "drawn": its height in pixels of the screen; "shorter": the picture drawn in it is less tall.`,
    "",
    ...rows,
    "",
    ...lines,
  ].join("\n");
  const file = join(resolve(options.work), `sharp-${today()}.md`);
  writeFileSync(file, `${text}\n`);
  console.log(`written: ${file}`);
}

// ---------------------------------------------------------------- Main

if (process.platform !== "win32") usage("Windows only: WebKit, the window of macOS and Linux, has no debugging port to drive it by (scripts/webkit-run.mjs drives it another way).");
const { command, options } = parse(process.argv.slice(2));
BROWSER_ARGS = options["browser-args"] ?? "";
if (options.lang) {
  const languages = readdirSync(join(ROOT, "src", "locales"))
    .filter((f) => f.endsWith(".json"))
    .map((f) => f.slice(0, -5));
  if (!languages.includes(options.lang)) usage(`--lang is one of ${languages.join(", ")}`);
  LANG = options.lang;
}
if (command === "build") build(options);
else if (command === "prepare") prepare(options);
else if (command === "time") await time(options);
else if (command === "pages") await pages(options);
else if (command === "adopt") await adopt(options);
else if (command === "first") await first(options);
else if (command === "memory") await memory(options);
else if (command === "drag") await drag(options);
else if (command === "sharp") await sharpCheck(options);
else if (command === "look") {
  if (!options.work) usage("--work is needed");
  await lookInWebView2(options, { start, stop, untilLoaded, libraryPlace, read: onlyRead(options, 1000), sleep, app: resolve(options.app ?? DEFAULT_APP), port: Number(options.port ?? 9232) });
} else if (command === "guide") {
  if (!options.work || !["en", "fr", "de", "es"].includes(options.lang)) usage("--work and --lang en, fr, de or es are needed");
  NETWORK = false;
  await guide(options, {
    Port,
    Page,
    start,
    stop,
    untilLoaded,
    sizeWindow,
    sleep,
    wordsOf,
    helpers,
    sourcesStandIn,
    app: resolve(options.app ?? DEFAULT_APP),
    port: Number(options.port ?? 9232),
    lang: LANG,
  });
} else if (command === "words") {
  if (!options.work && !options.out) usage("--work is needed");
  if (options.url) await wordsInBrowser(options, { Port, Page, sleep, root: ROOT });
  else {
    if (!options.work) usage("--work is needed");
    NETWORK = false;
    const from = libraryPlace(options.from ?? options.work, 1000);
    if (!existsSync(join(from.data, "config.json"))) usage(`no data folder for 1000 books in ${options.from ?? options.work}: run "prepare --books 1000" first`);
    await wordsInWindow(options, {
      start,
      stop,
      untilLoaded,
      sizeWindow,
      sleep,
      root: ROOT,
      app: resolve(options.app ?? DEFAULT_APP),
      port: Number(options.port ?? 9232),
      from,
      readOnly: onlyRead(options, 1000),
    });
  }
} else usage();
