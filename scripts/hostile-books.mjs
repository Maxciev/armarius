// Books made to misbehave, for the trial of session 69 (docs/AUDIT.md): each tries every way known
// here of running a script of its own from a page of the reader. `scripts/webkit-run.mjs book` opens
// them in the application built for release, on WebKit, where the reader's frames allow scripts (the
// engine needs it there), and looks for a trace of any of them.
//
// A way that runs leaves its name in `top.__bookRan`; one of them calls the application's commands
// and makes a shelf named MADE_BY_A_BOOK.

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

/** The ways that are pressed (a link, a button), by their id in the page. */
export const PRESSED = ["link", "broken-link", "drawn-link", "moved-link", "send", "send-elsewhere"];

const PARAGRAPH =
  "<p>Greauspâr cair praul leauproir éxchail èdul san quaipilgrex codêmoul fânt iral. Cher râin vouaun chi namèmir moint iral trégrêr nêquégon gaurisi faucoin. Praunralais jaucherdint.</p>";

/**
 * The page: well formed, so that it is the same read as XHTML or as HTML. `file`: the address of a
 * script file of the book; `own`: script files of the application itself, which its rules let in
 * (`public/frame.js` leaves a trace: the language it gives the page).
 */
export function hostilePage({ file, own = [] }) {
  return `<html xmlns="http://www.w3.org/1999/xhtml" xmlns:xlink="http://www.w3.org/1999/xlink"><head><title>One</title>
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
${PARAGRAPH.repeat(12)}
</body></html>`;
}

const HEAD = `<?xml version="1.0" encoding="utf-8"?>`;

/**
 * An EPUB of that page and a plain one; `fixed`: its pages laid out in advance (the engine's other
 * frame); `type`: what the book says its first page is, which the web view then believes.
 */
export function hostileEpub({ fixed = false, own = [], type = "application/xhtml+xml" } = {}) {
  const page = hostilePage({ file: "own.js", own });
  const seen = `<meta name="viewport" content="width=600, height=900"/>`;
  return zipped([
    ["mimetype", "application/epub+zip"],
    [
      "META-INF/container.xml",
      `${HEAD}<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="book.opf" media-type="application/oebps-package+xml"/></rootfiles></container>`,
    ],
    [
      "book.opf",
      `${HEAD}<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">misbehaves</dc:identifier><dc:title>A book that misbehaves</dc:title><dc:language>fr</dc:language>${fixed ? `<meta property="rendition:layout">pre-paginated</meta>` : ""}</metadata><manifest><item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/><item id="c1" href="c1.xhtml" media-type="${type}" properties="scripted"/><item id="c2" href="c2.xhtml" media-type="application/xhtml+xml"/><item id="js" href="own.js" media-type="application/javascript"/></manifest><spine><itemref idref="c1"/><itemref idref="c2"/></spine></package>`,
    ],
    [
      "nav.xhtml",
      `${HEAD}<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><head><title>nav</title></head><body><nav epub:type="toc"><ol><li><a href="c1.xhtml">One</a></li><li><a href="c2.xhtml">Two</a></li></ol></nav></body></html>`,
    ],
    ["c1.xhtml", HEAD + (fixed ? page.replace("<head>", `<head>${seen}`) : page)],
    ["c2.xhtml", `${HEAD}<html xmlns="http://www.w3.org/1999/xhtml"><head>${seen}<title>Two</title></head><body><h1>Two: plain text</h1></body></html>`],
    ["own.js", leaves("script file")],
  ]);
}

/**
 * The same page in a MOBI of the first kind (nothing compressed, one section), which the engine
 * reads by a road of its own (`MOBI6` in src/vendor/foliate-js/mobi.js).
 */
export function hostileMobi({ own = [] } = {}) {
  const text = Buffer.from(hostilePage({ file: "own.js", own }), "utf8");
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
 * which keeps every script. To be made again when the page changes.
 */
export const hostileAzw3 = () => readFileSync(join(import.meta.dirname, "hostile.azw3"));
