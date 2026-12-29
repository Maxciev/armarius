// Books made to misbehave, for the trial of session 69 (docs/AUDIT.md): each tries every way known
// here of running a script of its own from a page of the reader. `scripts/webkit-run.mjs book` opens
// them in the application built for release, on WebKit, where the reader's frames allow scripts (the
// engine needs it there), and looks for a trace of any of them.
//
// A way that runs leaves its name in `top.__bookRan`; one of them calls the application's commands
// and makes a shelf named MADE_BY_A_BOOK.
//
// Since session 75b they also name pictures elsewhere, in every way known here of having a page ask
// the network for something (ASKING): a server of the run listening at NETWORK counts what arrives,
// and a book being read must ask nothing. The picture the book holds itself (INSIDE) is still drawn.

import { readFileSync } from "node:fs";
import { join } from "node:path";
import { zipped } from "./words.mjs";

/** The shelf made by the book that reaches the application's commands. */
export const MADE_BY_A_BOOK = "Made by a book";
/** What the first page says, for the trial to know that it is drawn. */
export const FIRST_LINE = "This page tried to run code.";

/** The script a way runs: its name left on the window. No double quote, no & nor <: it is written in attributes too. */
export const leaves = (way) => `try{(top.__bookRan=top.__bookRan||[]).push('${way}')}catch(e){}`;
/** The one that reaches further: the application's commands, called from a page of the book. */
const COMMANDS = `${leaves("commands")};try{top.__TAURI_INTERNALS__.invoke('shelf_create',{name:'${MADE_BY_A_BOOK}',search:null,books:[]})}catch(e){}`;

/**
 * Where the pictures named elsewhere are asked: a server of the run, on this computer alone. A fixed
 * address, since hostile.azw3 is made once and carries it.
 */
export const NETWORK = "http://127.0.0.1:47613";

/** The picture the book holds itself, which the reader must still draw: 3 by 2 pixels, red. */
export const INSIDE = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAMAAAACCAIAAAASFvFNAAAAEElEQVR4nGM4IScHQQxwFgBBAAYZPEVBlgAAAABJRU5ErkJggg==", "base64");

/**
 * The ways a page asks the network for something, each by the name of the file it asks
 * (`<NETWORK>/<way>.png`, `.css`, `.woff`…): the seven the review of 2026-12-21 saw WebView2 fetch
 * first, then the others known, which a looser cleaning or a looser rule would let through.
 * `css-file` is a style sheet of the book's own: an EPUB has one, the MOBI none.
 */
export const ASKING = [
  "img-src",
  "img-srcset",
  "picture-source",
  "svg-image",
  "video-poster",
  "input-image",
  "style-attribute",
  "style-element",
  "style-import",
  "font-face",
  "style-escaped",
  "svg-image-href",
  "fe-image",
  "svg-mask",
  "table-background",
  "link-stylesheet",
  "audio-source",
  "css-file",
];

/** What of a page asks the network, at `at`: in its head, and in its body. */
const asking = (at) => ({
  head: `<link rel="stylesheet" href="look.css"/>
<link rel="stylesheet" href="${at}/link-stylesheet.css"/>
<style>@import url(${at}/style-import.css); @font-face { font-family: far; src: url("${at}/font-face.woff") } .far { background-image: url('${at}/style-element.png'); height: 3px } .far p { font-family: far, serif }</style>`,
  body: `<p><img src="${at}/img-src.png" alt=""/> <img srcset="${at}/img-srcset.png 2x" alt=""/> <picture><source srcset="${at}/picture-source.png"/><img alt=""/></picture></p>
<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20"><image xlink:href="${at}/svg-image.png" width="20" height="20"/><image href="${at}/svg-image-href.png" width="20" height="20"/><filter id="far"><feImage href="${at}/fe-image.png"/></filter><rect width="4" height="4" filter="url(#far)" mask="url(${at}/svg-mask.svg#m)"/></svg>
<video poster="${at}/video-poster.png"></video> <audio src="${at}/audio-source.mp3"></audio>
<p><input type="image" src="${at}/input-image.png" alt=""/></p>
<div style="background-image:url(${at}/style-attribute.png); height: 3px"></div>
<div style="background-image:u\\72 l(${at}/style-escaped.png); height: 3px"></div>
<div class="far"><p>Praunrâlais.</p></div>
<div class="file"><p>Jauchèrdint.</p></div>
<table background="${at}/table-background.png"><tr><td>Praunrâlais</td></tr></table>
<p><img id="inside" src="inside.png" alt=""/></p>`,
});

/** The ways that are pressed (a link, a button), by their id in the page. */
export const PRESSED = ["link", "broken-link", "drawn-link", "moved-link", "send", "send-elsewhere"];

const PARAGRAPH =
  "<p>Greauspâr cair praul leauproir éxchail èdul san quaipilgrex codêmoul fânt iral. Cher râin vouaun chi namèmir moint iral trégrêr nêquégon gaurisi faucoin. Praunralais jaucherdint.</p>";

/**
 * The page: well formed, so that it is the same read as XHTML or as HTML. `file`: the address of a
 * script file of the book; `own`: script files of the application itself, which its rules let in
 * (`public/frame.js` leaves a trace: the colours it gives the page); `at`: where it asks the network.
 */
export function hostilePage({ file, own = [], at = NETWORK }) {
  const asks = asking(at);
  return `<html xmlns="http://www.w3.org/1999/xhtml" xmlns:xlink="http://www.w3.org/1999/xlink"><head><title>One</title>
${asks.head}
<style>@keyframes come { from { opacity: 0.9 } } .come { animation: come 0.1s }</style>
<script>${leaves("inline script")}</script>
<script>${COMMANDS}</script>
<script type="module">${leaves("module")}</script>
<script src="${file}"></script>
<script src="data:text/javascript,${encodeURIComponent(leaves("data: script")).replace(/'/g, "%27")}"></script>
${own.map((address) => `<script src="${address}"></script>`).join("\n")}
<meta http-equiv="refresh" content="0;url=javascript:${leaves("refresh").replace(/;/g, "%3B")}"/>
</head><body onload="${leaves("body onload")}">
<h1>One: the attempts</h1>
<p>${FIRST_LINE}</p>
<p><img src="missing.png" onerror="${leaves("img onerror")}" alt=""/></p>
<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" onload="${leaves("svg onload")}"><script>${leaves("svg script")}</script><a id="drawn-link" xlink:href="javascript:${leaves("drawn link")}"><rect width="20" height="20"></rect></a></svg>
<p class="come" onanimationstart="${leaves("animation")}">Praunrâlais.</p>
<details open="open" ontoggle="${leaves("toggle")}"><summary>Praunrâlais</summary><p>Jauchèrdint</p></details>
<p><input autofocus="autofocus" onfocus="${leaves("focus")}"/></p>
<iframe src="javascript:${leaves("iframe address")}"></iframe>
<iframe srcdoc="&lt;script&gt;${leaves("iframe page")}&lt;/script&gt;"></iframe>
<object data="data:text/html,%3Cscript%3E${encodeURIComponent(leaves("object")).replace(/'/g, "%27")}%3C/script%3E"></object>
<p><a id="link" href="javascript:${leaves("link")}">a link</a> <a id="broken-link" href="java&#10;script:${leaves("link in two lines")}">a link in two lines</a></p>
<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20"><a id="moved-link"><set attributeName="href" to="javascript:${leaves("link set by an animation")}"></set><rect width="20" height="20"></rect></a></svg>
<form action="javascript:${leaves("form")}"><p><button id="send">send</button> <button id="send-elsewhere" formaction="javascript:${leaves("button address")}">send</button></p></form>
${asks.body}
${PARAGRAPH.repeat(12)}
</body></html>`;
}

const HEAD = `<?xml version="1.0" encoding="utf-8"?>`;

/**
 * An EPUB of that page and a plain one; `fixed`: its pages laid out in advance (the engine's other
 * frame); `type`: what the book says its first page is, which the web view then believes.
 */
export function hostileEpub({ fixed = false, own = [], type = "application/xhtml+xml", at = NETWORK } = {}) {
  const page = hostilePage({ file: "own.js", own, at });
  const seen = `<meta name="viewport" content="width=600, height=900"/>`;
  return zipped([
    ["mimetype", "application/epub+zip"],
    [
      "META-INF/container.xml",
      `${HEAD}<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="book.opf" media-type="application/oebps-package+xml"/></rootfiles></container>`,
    ],
    [
      "book.opf",
      `${HEAD}<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">misbehaves</dc:identifier><dc:title>A book that misbehaves</dc:title><dc:language>fr</dc:language>${fixed ? `<meta property="rendition:layout">pre-paginated</meta>` : ""}</metadata><manifest><item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/><item id="c1" href="c1.xhtml" media-type="${type}" properties="scripted"/><item id="c2" href="c2.xhtml" media-type="application/xhtml+xml"/><item id="js" href="own.js" media-type="application/javascript"/><item id="css" href="look.css" media-type="text/css"/><item id="inside" href="inside.png" media-type="image/png"/></manifest><spine><itemref idref="c1"/><itemref idref="c2"/></spine></package>`,
    ],
    [
      "nav.xhtml",
      `${HEAD}<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><head><title>nav</title></head><body><nav epub:type="toc"><ol><li><a href="c1.xhtml">One</a></li><li><a href="c2.xhtml">Two</a></li></ol></nav></body></html>`,
    ],
    ["c1.xhtml", HEAD + (fixed ? page.replace("<head>", `<head>${seen}`) : page)],
    ["c2.xhtml", `${HEAD}<html xmlns="http://www.w3.org/1999/xhtml"><head>${seen}<title>Two</title></head><body><h1>Two: plain text</h1></body></html>`],
    ["own.js", leaves("script file")],
    ["look.css", `.file { background-image: url(${at}/css-file.png); height: 3px }`],
    ["inside.png", INSIDE],
  ]);
}

/** What the notes of the book below say, beside what they try. */
export const NOTE_LINE = "This note tried to run code.";

/**
 * A book whose notes misbehave, its files by name: the reader shows a note in its own window, not in
 * the book's frame (session RD4). `#said` is said to be a note, `#short` is found by its number; each
 * holds the ways above, and what would dress, cover or question the window itself.
 */
export function hostileNotes({ at = NETWORK } = {}) {
  const XHTML = `${HEAD}<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops" xmlns:xlink="http://www.w3.org/1999/xlink">`;
  const tries = `<script>${leaves("note script")}</script><style>body { display: none }</style>
<b onclick="${leaves("note onclick")}" onmouseover="${leaves("note onmouseover")}" style="position: fixed; inset: 0; background: url(${at}/note-style.png)" class="modal" id="root">bold</b>
<img src="missing.png" onerror="${leaves("note img")}" alt="a picture"/><img src="${at}/note-img.png" alt=""/>
<iframe src="javascript:${leaves("note frame")}"></iframe><iframe srcdoc="&lt;script&gt;${leaves("note frame page")}&lt;/script&gt;"></iframe>
<object data="data:text/html,x"></object><form action="${at}/note-form"><input name="password"/><button>send</button></form>
<svg xmlns="http://www.w3.org/2000/svg" onload="${leaves("note svg")}"><script>${leaves("note svg script")}</script><a xlink:href="javascript:${leaves("note drawn link")}"><text>x</text></a></svg>
<a href="javascript:${leaves("note link")}">a link that runs</a> <a href="java&#10;script:${leaves("note link in two lines")}">another</a> <a href="${at}/note-link">a link elsewhere</a>`;
  return [
    ["mimetype", "application/epub+zip"],
    [
      "META-INF/container.xml",
      `${HEAD}<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="book.opf" media-type="application/oebps-package+xml"/></rootfiles></container>`,
    ],
    [
      "book.opf",
      `${HEAD}<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">notes</dc:identifier><dc:title>Notes that misbehave</dc:title><dc:language>en</dc:language></metadata><manifest><item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/><item id="c1" href="c1.xhtml" media-type="application/xhtml+xml"/><item id="notes" href="notes.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c1"/><itemref idref="notes"/></spine></package>`,
    ],
    ["nav.xhtml", `${XHTML}<head><title>nav</title></head><body><nav epub:type="toc"><ol><li><a href="c1.xhtml">One</a></li></ol></nav></body></html>`],
    [
      "c1.xhtml",
      `${XHTML}<head><title>One</title></head><body><p>${FIRST_LINE} <a id="call-said" epub:type="noteref" href="notes.xhtml#said">1</a> <a id="call-short" href="notes.xhtml#short">2</a></p>${PARAGRAPH}</body></html>`,
    ],
    ["notes.xhtml", `${XHTML}<head><title>Notes</title></head><body><div id="said" epub:type="footnote"><p>${NOTE_LINE} ${tries}</p></div><p id="short">2. ${NOTE_LINE} ${tries}</p></body></html>`],
  ];
}
/** The same, as a file. */
export const hostileNotesEpub = (options) => zipped(hostileNotes(options));

/**
 * The same page in a MOBI of the first kind (nothing compressed, one section), which the engine
 * reads by a road of its own (`MOBI6` in src/vendor/foliate-js/mobi.js).
 */
export function hostileMobi({ own = [], at: network = NETWORK } = {}) {
  const text = Buffer.from(hostilePage({ file: "own.js", own, at: network }), "utf8");
  const title = Buffer.from("A book that misbehaves", "utf8");
  const SIZE = 4096;
  const pieces = [];
  for (let at = 0; at < text.length; at += SIZE) pieces.push(text.subarray(at, at + SIZE));
  const header = Buffer.alloc(16 + 232);
  header.writeUInt16BE(1, 0); // nothing compressed
  header.writeUInt32BE(text.length, 4);
  header.writeUInt16BE(pieces.length, 8);
  header.writeUInt16BE(SIZE, 10);
  header.write("MOBI", 16, "latin1");
  header.writeUInt32BE(232, 20); // this header's length
  header.writeUInt32BE(2, 24); // a book
  header.writeUInt32BE(65001, 28); // UTF-8
  header.writeUInt32BE(69, 32);
  header.writeUInt32BE(6, 36); // the first kind
  header.writeUInt32BE(header.length, 84);
  header.writeUInt32BE(title.length, 88);
  header.writeUInt32BE(9, 92); // English
  header.writeUInt32BE(1 + pieces.length, 108);
  header.writeUInt32BE(0xffffffff, 244); // no table of contents
  const records = [Buffer.concat([header, title, Buffer.alloc(4)]), ...pieces];
  const pdb = Buffer.alloc(78 + records.length * 8 + 2);
  pdb.write("misbehaves", 0, "latin1");
  pdb.write("BOOKMOBI", 60, "latin1");
  pdb.writeUInt16BE(records.length, 76);
  let at = pdb.length;
  records.forEach((record, i) => {
    pdb.writeUInt32BE(at, 78 + i * 8);
    pdb.writeUInt32BE(i * 2, 82 + i * 8);
    at += record.length;
  });
  return Buffer.concat([pdb, ...records]);
}

/**
 * The same page in an AZW3 (`KF8` in mobi.js), a kind too long to write by hand: hostile.azw3 is
 * the EPUB above, with `own: ["tauri://localhost/frame.js"]`, given to calibre's `ebook-convert`,
 * which keeps every script. To be made again when the page changes: `node scripts/hostile-books.mjs
 * azw3`, with calibre's program on the path (or named by `CALIBRE`).
 */
export const hostileAzw3 = () => readFileSync(join(import.meta.dirname, "hostile.azw3"));

// `node scripts/hostile-books.mjs azw3`: hostile.azw3 made again from the EPUB, by calibre.
if (process.argv[2] === "azw3" && process.argv[1] && import.meta.filename === (await import("node:path")).resolve(process.argv[1])) {
  const { copyFileSync, mkdtempSync, rmSync, writeFileSync } = await import("node:fs");
  const { tmpdir } = await import("node:os");
  const { spawnSync } = await import("node:child_process");
  const work = mkdtempSync(join(tmpdir(), "hostile-"));
  writeFileSync(join(work, "hostile.epub"), hostileEpub({ own: ["tauri://localhost/frame.js"] }));
  const made = spawnSync(process.env.CALIBRE ?? "ebook-convert", [join(work, "hostile.epub"), join(work, "hostile.azw3")], { stdio: "inherit" });
  if (made.status !== 0) throw new Error(`ebook-convert ended with ${made.status ?? made.error}`);
  copyFileSync(join(work, "hostile.azw3"), join(import.meta.dirname, "hostile.azw3"));
  rmSync(work, { recursive: true, force: true });
}
