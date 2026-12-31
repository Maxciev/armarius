// The reader (docs/READER.md) in the application's own window: the steps `reader-*` of
// `window-run.mjs pages`. The books are made up here: an EPUB of four chapters with its notes, and a
// comic of eight drawn pages that its own details say to read from right to left. What a step did is
// looked for where it is kept (`notes.json`, `reading.json`, the settings, what the dictionary's
// stand-in was asked), never in what the page says alone. A voice that reads aloud is made silent.

import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { madeUpComic, zipped } from "./words.mjs";

const TITLE = "The Lanterns of Ardent Quay";
const COMIC = "Eight Drawn Pages";
/** The word looked for, and asked of the dictionary. */
const WORD = "lantern";
/** The passage highlighted: on the first page of the second chapter. */
const PASSAGE = "nobody had asked the harbour what it wanted";
const FOOTNOTE = "The register of the quay counts forty-one of them, and one that is only painted on a door.";

const LINES = [
  "The boats came in late that evening, one behind the other, and the water kept their lights a little longer than the boats did.",
  "She had counted the steps of the quay so often that her feet knew the ninth one was missing before her eyes did.",
  "There was bread on the table, a map under the bread, and under the map a letter that both of them pretended not to see.",
  "When the wind turned, every rope on the harbour front said the same word, and the old men looked up from their cards.",
  "He wrote the date at the top of the page, crossed it out, and wrote the name of the ship instead.",
  "By the time the bell rang the street was empty, except for a dog who seemed to be waiting for the second bell.",
  "Nothing in the house was locked, and that was the first thing the visitors remembered afterwards.",
  "The painter said that grey was a colour like any other, and then used up all of it on the sky.",
];
/** The text of a chapter, by paragraphs: no two are the same. */
const paragraphs = (n) =>
  Array.from({ length: 16 }, (_, p) => {
    const some = [0, 1, 2, 3].map((k) => LINES[(n * 3 + p * 5 + k * (1 + (p % 3))) % LINES.length]).join(" ");
    const more = p === 0 ? ` In the ${["first", "second", "third", "fourth"][n - 1]} winter ${PASSAGE}, and so it answered by itself.` : p % 6 === 2 ? ` Somebody had left a ${WORD} on the wall.` : "";
    return `${p === 0 ? "" : `Page after page, at the turn ${n * 100 + p}: `}${some}${more}`;
  });
/** How often the word is in the book. */
const TIMES = [1, 2, 3, 4].flatMap(paragraphs).filter((text) => text.includes(` ${WORD} `)).length;

const HEAD = `<?xml version="1.0" encoding="utf-8"?><html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops" xml:lang="en">`;

/** The book; `language`, what its details say it is written in. */
function book(title = TITLE, language = "en") {
  const chapters = [1, 2, 3, 4];
  const page = (n) => {
    const [first, ...others] = paragraphs(n);
    const call = n === 1 ? `<p>Every door of the quay has its lamp. <a id="call" epub:type="noteref" href="#n1">1</a></p>` : "";
    const note = n === 1 ? `<aside id="n1" epub:type="footnote"><p>${FOOTNOTE}</p></aside>` : "";
    return `${HEAD}<head><title>${n}</title></head><body><h1>Chapter ${n}</h1>${call}<p>${first}</p>${others.map((text) => `<p>${text}</p>`).join("")}${note}</body></html>`;
  };
  return zipped([
    ["mimetype", "application/epub+zip"],
    [
      "META-INF/container.xml",
      `<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="book.opf" media-type="application/oebps-package+xml"/></rootfiles></container>`,
    ],
    [
      "book.opf",
      `<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">reader-steps-${language}</dc:identifier><dc:title>${title}</dc:title><dc:creator>Ida Marlow</dc:creator><dc:language>${language}</dc:language></metadata><manifest><item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>${chapters.map((n) => `<item id="c${n}" href="c${n}.xhtml" media-type="application/xhtml+xml"/>`).join("")}</manifest><spine>${chapters.map((n) => `<itemref idref="c${n}"/>`).join("")}</spine></package>`,
    ],
    ["nav.xhtml", `${HEAD}<head><title>nav</title></head><body><nav epub:type="toc"><ol>${chapters.map((n) => `<li><a href="c${n}.xhtml">Chapter ${n}</a></li>`).join("")}</ol></nav></body></html>`],
    ...chapters.map((n) => [`c${n}.xhtml`, page(n)]),
  ]);
}

/** What the page is given: where the words of the book are, in the window's own pixels (`guide.mjs` gives it too). */
export function hands() {
  /* global window, document */
  const R = (window.__reader = {});
  R.view = () => document.querySelector(".reading-layer:not([data-away]) foliate-view");
  R.doc = () => R.view()?.renderer?.getContents?.()[0]?.doc;
  R.text = () => R.doc()?.body?.textContent ?? "";
  R.at = () => R.view()?.lastLocation?.fraction ?? null;
  /** The boxes of these words of the chapter shown, the time given; null when they are not in it. */
  R.boxes = (words, nth = 0) => {
    const doc = R.doc();
    if (!doc) return null;
    const walker = doc.createTreeWalker(doc.body, 4);
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      for (let from = node.data.indexOf(words); from >= 0; from = node.data.indexOf(words, from + 1)) {
        if (nth-- > 0) continue;
        const range = doc.createRange();
        range.setStart(node, from);
        range.setEnd(node, from + words.length);
        const frame = doc.defaultView.frameElement.getBoundingClientRect();
        return [...range.getClientRects()].map((r) => ({ left: frame.left + r.left, right: frame.left + r.right, top: frame.top + r.top, bottom: frame.top + r.bottom }));
      }
    }
    return null;
  };
  /** Those boxes, when every one of them is in sight on the page. */
  R.seen = (words, nth) => {
    const stage = document.querySelector(".reading-layer:not([data-away]) .reading-stage").getBoundingClientRect();
    const boxes = R.boxes(words, nth);
    return boxes?.length && boxes.every((b) => b.left >= stage.left && b.right <= stage.right && b.top >= stage.top && b.bottom <= stage.bottom) ? boxes : null;
  };
  /** The highlights drawn over the page, by their colours. */
  R.drawn = () => {
    const over = R.view()?.renderer?.getContents?.()[0]?.overlayer?.element;
    return [...(over?.querySelectorAll("g[style]") ?? [])].map((g) => /--note-(\w+)\)/.exec(g.getAttribute("style"))?.[1]).filter((name) => name && name !== "strength" && name !== "blend");
  };
  /** The pages of a book of pages in sight, from left to right, by their numbers. */
  R.pages = () =>
    (R.view()?.renderer?.getContents?.() ?? [])
      .map(({ doc, index }) => ({ index, box: doc?.defaultView?.frameElement?.getBoundingClientRect() }))
      .filter(({ box }) => box?.width > 1)
      .sort((a, b) => a.box.left - b.box.left)
      .map(({ index }) => index + 1);
}

/** The steps, in the run's own hands (`kit`: its page, its step, its presses, its pictures). */
export async function readerSteps(kit) {
  const { W, page, step, press, until, picture, typeText, toLibrary, words, copy, sources, out, sleep } = kit;
  const R = "window.__reader";
  const LAYER = ".reading-layer:not([data-away])";
  const [ctrl, shift] = [2, 8];
  const made = join(out, "reader-books");
  /** The books made up here, once added: their numbers. */
  const ids = {};

  const line = (id) => page.eval(`${W}.lines([${id}]).then((l) => l[0])`);
  const clearSaid = () => page.eval(`(document.querySelectorAll(".said-place .toast-close").forEach((b) => b.click()), 0)`);
  const must = async (what, expression, timeout = 15_000) => {
    if (!(await until(expression, timeout))) throw new Error(`${what}: not so after ${timeout / 1000} s`);
  };
  const wheel = async (deltaY, times = 1) => {
    const [x, y] = await page.eval(`${W}.at(document.querySelector(${JSON.stringify(`${LAYER} .reading-page`)}))`);
    for (let i = 0; i < times; i++) {
      await page.send("Input.dispatchMouseEvent", { type: "mouseWheel", x, y, deltaX: 0, deltaY });
      await sleep(60);
    }
  };
  const tool = (key, options) => press(`${LAYER} .reading-bar button`, key, options);
  /** A file dropped on the wall: the number of the book it makes. */
  const added = async (name, bytes) => {
    mkdirSync(made, { recursive: true });
    const file = join(made, name);
    writeFileSync(file, bytes);
    await toLibrary();
    const newest = `${W}.invoke("library_ask", { question: { query: "", filters: {}, order: "added", descending: true, relevance: false } }).then((bytes) => [...new Uint32Array(bytes, 12, new DataView(bytes).getUint32(4, true))])`;
    const held = new Set(await page.eval(newest));
    const at = await page.eval(`${W}.at(document.querySelector("main.content"))`);
    await page.eval(`${W}.drop([${JSON.stringify(file)}], ${at[0]}, ${at[1]})`);
    await must(`${name} dropped on the wall makes a book`, `${W}.count().then((n) => n === ${held.size + 1})`, 60_000);
    return (await page.eval(newest)).find((id) => !held.has(id));
  };
  /** The book opened from its page. */
  const read = async (id) => {
    await page.eval(`(${hands.toString()})(), 0`);
    await toLibrary();
    await must("the book is on the wall", `document.querySelector('[data-book="${id}"] .cover')`);
    await page.clickOn(`[data-book="${id}"] .cover`);
    await must("its page", `document.querySelector(".book-page .book-read button")`);
    await press(".book-page .book-read button");
    await must("the reader shows it", `${R}.view()?.lastLocation && (${R}.text().trim() || ${R}.pages().length)`, 30_000);
    await sleep(700);
  };
  const closed = async () => {
    await page.eval(`(document.querySelectorAll(".tab-close").forEach((b) => b.click()), 0)`);
    await must("every book is closed", `!document.querySelector(".tab-close")`);
    await sleep(500);
  };
  /** The page turned until these words are in sight, and none of them hidden: their boxes. */
  const turnTo = async (what, nth = 0) => {
    for (let i = 0; i < 25; i++) {
      const boxes = await page.eval(`${R}.seen(${JSON.stringify(what)}, ${nth})`);
      if (boxes) return boxes;
      await page.key("PageDown");
      await sleep(500);
    }
    throw new Error(`“${what}” is not seen in the twenty-five pages that follow`);
  };
  /** A chapter opened from the panel "Contents". */
  const chapter = async (n) => {
    await tool("reading.contents");
    await press(`${LAYER} .reading-contents button`, null, { words: `^Chapter ${n}$` });
    await must(`chapter ${n}`, `${R}.text().includes("Chapter ${n}")`);
    await sleep(700);
  };
  /** The mouse drawn over words, from their first letter to their last. */
  const over = async (boxes) => {
    const [first, last] = [boxes[0], boxes.at(-1)];
    await page.drag([first.left + 1, (first.top + first.bottom) / 2], [last.right - 1, (last.top + last.bottom) / 2]);
    await must("a bar beside the passage selected", `document.querySelector("${LAYER} .reading-passage button")`, 5000);
    await sleep(300);
  };
  const doubleClick = async ([box]) => {
    const [x, y] = [(box.left + box.right) / 2, (box.top + box.bottom) / 2];
    // (in the first or the last quarter of the page the first of the two clicks turns it)
    const share = await page.eval(`(() => { const r = document.querySelector("${LAYER} .reading-page").getBoundingClientRect(); return (${x} - r.left) / r.width; })()`);
    if (share < 0.27 || share > 0.73) {
      // (a press only closes the box left open; and drawn over a passage already selected, the mouse would carry it)
      await page.eval(
        `(document.querySelector("${LAYER} .reading-define .reading-footnote-end button:last-child")?.click(), ${R}.view().renderer.getContents().forEach(({ doc }) => doc.getSelection()?.removeAllRanges()), 0)`,
      );
      await sleep(300);
      return over([box]);
    }
    await page.click(x, y);
    for (const type of ["mousePressed", "mouseReleased"]) await page.send("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 2 });
    await must("a bar beside the word selected", `document.querySelector("${LAYER} .reading-passage button")`, 5000);
    await sleep(300);
  };
  const notesFile = async () => join(copy.library, (await line(ids.book)).path, "notes.json");
  const notes = async () => {
    const file = await notesFile();
    return existsSync(file) ? JSON.parse(readFileSync(file, "utf8")).notes : [];
  };
  /** Until the file of the book's notes says this. */
  const kept = async (what, is, timeout = 10_000) => {
    const started = Date.now();
    for (;;) {
      const now = await notes();
      if (is(now)) return now;
      if (Date.now() - started > timeout) throw new Error(`notes.json: ${what} is not so: ${JSON.stringify(now)}`);
      await sleep(200);
    }
  };
  const count = async (n) => {
    const text = words.text("reader.notes.count").replace("{{n}}", String(n));
    if (!(await until(`[...document.querySelectorAll(".book-page button")].some((b) => b.textContent.trim() === ${JSON.stringify(text)})`, 10_000)))
      throw new Error(`the book's page has no button saying “${text}”`);
  };

  await step("reader-open", "a made-up book added and read", async () => {
    ids.book = await added("The Lanterns of Ardent Quay.epub", book());
    await read(ids.book);
    await clearSaid();
    await picture("reader-open");
    return `${await page.eval(`document.querySelectorAll("${LAYER} .reading-bar button").length`)} buttons in the bar`;
  });

  await step("reader-search", "a word looked for with Ctrl+F: every place of it, one gone to", async () => {
    await page.key("f", { modifiers: ctrl });
    await must("the search panel, its box in hand", `document.activeElement?.matches?.("${LAYER} .reading-search input")`, 5000);
    await typeText(WORD);
    await page.key("Enter");
    const places = `document.querySelectorAll("${LAYER} .reading-search-place").length`;
    await must(`${TIMES} places`, `${places} === ${TIMES}`, 20_000);
    await picture("reader-search");
    await page.clickOn(`${LAYER} li:last-child > .reading-search-place`);
    await sleep(1200);
    if (!(await until(`document.querySelector("${LAYER} .reading-search-place[aria-current]") || document.querySelector("${LAYER} .reading-search-at")?.textContent`, 5000)))
      throw new Error("no place is said to be the one shown");
    if (!(await page.eval(`(() => { const n = ${R}.text().split(" ${WORD} ").length - 1; return [...Array(n).keys()].some((nth) => ${R}.seen("${WORD}", nth)); })()`)))
      throw new Error("the page gone to does not show the word");
    await picture("reader-search-place");
    await press(`${LAYER} .reading-search-close`);
    await must("the panel is closed", `!document.querySelector("${LAYER} .reading-search")`, 5000);
    return `${TIMES} places`;
  });

  await step("reader-footnote", "the call of a note pressed: the note beside it", async () => {
    await chapter(1);
    const [call] = await page.eval(
      `(() => { const a = ${R}.doc().getElementById("call"); const f = ${R}.doc().defaultView.frameElement.getBoundingClientRect(); const r = a.getBoundingClientRect(); return [[f.left + r.left + r.width / 2, f.top + r.top + r.height / 2]]; })()`,
    );
    await page.click(call[0], call[1]);
    await must("the note", `document.querySelector("${LAYER} .reading-footnote")?.textContent.includes(${JSON.stringify(FOOTNOTE)})`, 5000);
    await picture("reader-footnote");
    await page.key("Escape");
    await must("Escape closes it", `!document.querySelector("${LAYER} .reading-footnote")`, 5000);
  });

  await step("reader-define", "a word defined: nothing asked while the dictionary is off, the word alone once it is on", async () => {
    const MEANING = "A case that lets light out and keeps the wind away.";
    sources.knows = (host, path) =>
      host === "en.wiktionary.org" && path === `/api/rest_v1/page/definition/${WORD}`
        ? { json: { en: [{ partOfSpeech: "Noun", definitions: [{ definition: MEANING }, { definition: "The room at the top of a lighthouse." }] }] } }
        : undefined;
    const asked = () => sources.asked.filter((one) => one.includes("wiktionary"));
    const before = asked().length;
    try {
      await chapter(1);
      await doubleClick(await turnTo(WORD));
      await press(`${LAYER} .reading-passage button`, "reader.define.action");
      await must("it says that the dictionary is off", `document.querySelector("${LAYER} .reading-define .reading-footnote-end .secondary")`, 5000);
      await sleep(500);
      await picture("reader-define-off");
      if (asked().length !== before) throw new Error(`the dictionary is off, and was asked: ${asked().slice(before).join(", ")}`);
      await press(`${LAYER} .reading-define .reading-footnote-end .secondary`, "nav.settings");
      const box = `document.querySelector('[aria-labelledby="t-dictionary"] input[type=checkbox]')`;
      await must("its setting", box, 5000);
      await sleep(600);
      if (!(await page.eval(`(() => { const r = ${box}.getBoundingClientRect(); return r.top >= 0 && r.bottom <= innerHeight; })()`))) throw new Error("the setting it leads to is out of sight");
      await picture("reader-define-setting");
      await page.clickOn(`[aria-labelledby="t-dictionary"] input[type=checkbox]`);
      await must("the dictionary is on", `${W}.invoke("get_settings").then((s) => s.dictionary)`, 5000);
      await page.clickOn(".tab:last-child .tab-open");
      await must("the book again, at its page", `${R}.seen("${WORD}")`, 5000);
      await sleep(400);
      await doubleClick(await turnTo(WORD));
      await press(`${LAYER} .reading-passage button`, "reader.define.action");
      await must("the meaning", `document.querySelector("${LAYER} .reading-define")?.textContent.includes(${JSON.stringify(MEANING)})`, 20_000);
      await picture("reader-define");
      const now = asked().slice(before);
      if (JSON.stringify(now) !== JSON.stringify([`en.wiktionary.org/api/rest_v1/page/definition/${WORD}`])) throw new Error(`asked of the dictionary: ${now.join(", ")}`);
      await page.key("Escape");
      return `asked: ${now[0]}`;
    } finally {
      sources.knows = null;
    }
  });

  await step("reader-highlight", "a passage highlighted with the mouse, a note written on it, removed, and put back by “Undo”", async () => {
    await clearSaid();
    await chapter(2);
    await over(await turnTo(PASSAGE));
    await picture("reader-passage");
    await page.clickOn(`${LAYER} .reading-passage .reading-swatch-green`);
    const [first] = await kept("the highlight", (all) => all.length === 1 && all[0].kind === "highlight");
    if (first.text !== PASSAGE || first.colour !== "green" || !first.cfi || first.format !== "EPUB" || !/Chapter 2/.test(first.chapter ?? ""))
      throw new Error(`the highlight kept: ${JSON.stringify(first)}`);
    await must("it is drawn", `${R}.drawn().includes("green")`, 5000);
    // pressed, its box opens
    const [box] = await page.eval(`${R}.boxes(${JSON.stringify(PASSAGE)})`);
    await page.click(box.left + 30, (box.top + box.bottom) / 2);
    await must("its box", `document.querySelector("${LAYER} .reading-note-box textarea")`, 5000);
    await page.clickOn(`${LAYER} .reading-note-box textarea`);
    await typeText("The harbour is a character too.");
    await kept("its words", (all) => all[0].words === "The harbour is a character too.");
    await picture("reader-note-box");
    await press(`${LAYER} .reading-note-box button`, "settings.remove");
    await kept("it is removed, and still in the file", (all) => all.length === 1 && all[0].gone);
    await must("it is no longer drawn", `!${R}.drawn().length`, 5000);
    await must("it is said", `${W}.find(".said-place button", ${JSON.stringify(words.like("gesture.undo"))})`, 5000);
    await picture("reader-note-removed");
    await press(".said-place button", "gesture.undo");
    await kept("it is back, with its words", (all) => !all[0].gone && all[0].words === "The harbour is a character too." && all[0].colour === "green");
    await must("it is drawn again", `${R}.drawn().includes("green")`, 5000);
    await clearSaid();
  });

  await step("reader-bookmark", "a bookmark put with Ctrl+B, taken off, put again; the panel “Notes”, and how many the book's page says", async () => {
    await chapter(3);
    const marks = (all) => all.filter((note) => note.kind === "bookmark" && !note.gone).length;
    for (const n of [1, 0, 1]) {
      await page.key("b", { modifiers: ctrl });
      await kept(`${n} bookmark`, (all) => marks(all) === n);
      await sleep(400);
    }
    await clearSaid();
    await page.key("N", { modifiers: ctrl | shift });
    await must("the panel, its two notes", `document.querySelectorAll("${LAYER} .reading-notes .reading-noted").length === 2`, 5000);
    await picture("reader-notes-panel");
    // the first of the list, gone to
    await page.clickOn(`${LAYER} .reading-notes .reading-noted .reading-toc-item`);
    // (the engine has said where it is; closed at once, the book keeps that page)
    await must("the passage of the highlight is gone to", `${R}.view().lastLocation?.tocItem?.label === "Chapter 2" && ${R}.seen(${JSON.stringify(PASSAGE)})`, 5000);
    // and the book closed, its page says two; opened again, the highlight is drawn
    await closed();
    await toLibrary();
    await page.clickOn(`[data-book="${ids.book}"] .cover`);
    await count(2);
    await picture("reader-notes-on-the-page");
    await read(ids.book);
    await must("the highlight is drawn in the book opened again", `${R}.drawn().includes("green")`, 10_000);
  });

  await step("reader-notes-elsewhere", "the book's notes.json changed by another program while it is read: shown", async () => {
    const file = await notesFile();
    const now = JSON.parse(readFileSync(file, "utf8"));
    const highlight = now.notes.find((note) => note.text === PASSAGE);
    const later = new Date(Date.now() + 5000).toISOString().slice(0, 19) + "Z";
    Object.assign(highlight, { colour: "pink", words: "Written on the other computer.", changed: later });
    writeFileSync(file, JSON.stringify(now, null, 2));
    await must("the highlight is drawn in its new colour", `${R}.drawn().includes("pink")`, 30_000);
    await page.key("N", { modifiers: ctrl | shift });
    await must("its new words are in the panel", `document.querySelector("${LAYER} .reading-notes")?.textContent.includes("Written on the other computer.")`, 5000);
    await picture("reader-notes-elsewhere");
    await page.key("Escape");
  });

  await step("reader-other-file", "the book converted into AZW3: its notes found again in that file, its footnote beside its call", async () => {
    await closed();
    await toLibrary();
    await page.clickOn(`[data-book="${ids.book}"] .cover`);
    await must("its page", `document.querySelector(".book-page .book-file .book-more")`);
    await page.clickOn(".book-page .book-file .book-more");
    await sleep(400);
    await press(`.context-menu button[data-key="convert-AZW3"]`);
    await must("the book has an AZW3", `${W}.lines([${ids.book}]).then((l) => l[0].formats.includes("AZW3"))`, 180_000);
    await clearSaid();
    await must("the choice of the file to read", `document.querySelector(".book-page .book-read-in")`);
    await page.clickOn(".book-page .book-read-in");
    await sleep(400);
    await press(`.context-menu button[data-key="read-AZW3"]`);
    await must("the reader shows it", `${R}.view()?.lastLocation && ${R}.text().trim()`, 30_000);
    await sleep(700);
    await chapter(2);
    await must("the highlight is drawn in this file too", `${R}.drawn().includes("pink")`, 10_000);
    await page.key("N", { modifiers: ctrl | shift });
    await must("the panel, its two notes", `document.querySelectorAll("${LAYER} .reading-notes .reading-noted").length === 2`, 5000);
    await sleep(1500);
    if (await page.eval(`document.querySelector("${LAYER} .reading-notes").textContent.includes(${JSON.stringify(words.text("reader.notes.notFound"))})`))
      throw new Error("a note is said not to be in this file");
    await picture("reader-other-file");
    // (gone to: the very words, in sight)
    await page.clickOn(`${LAYER} .reading-notes .reading-noted .reading-toc-item`);
    await must("the passage is gone to", `${R}.seen(${JSON.stringify(PASSAGE)})`, 5000);
    await chapter(1);
    const [call] = await page.eval(
      `(() => { const a = [...${R}.doc().querySelectorAll("a[href]")].find((one) => one.textContent.trim() === "1"); if (!a) return [null]; const f = ${R}.doc().defaultView.frameElement.getBoundingClientRect(); const r = a.getBoundingClientRect(); return [[f.left + r.left + r.width / 2, f.top + r.top + r.height / 2]]; })()`,
    );
    if (!call) throw new Error("the AZW3 has no call of a note");
    await page.click(call[0], call[1]);
    await must("the note", `document.querySelector("${LAYER} .reading-footnote")?.textContent.includes(${JSON.stringify(FOOTNOTE)})`, 5000);
    await picture("reader-other-file-footnote");
    await page.key("Escape");
    // (the steps that follow read the EPUB)
    await closed();
    await toLibrary();
    await page.clickOn(`[data-book="${ids.book}"] .cover`);
    await must("the choice of the file to read, again", `document.querySelector(".book-page .book-read-in")`);
    await page.clickOn(".book-page .book-read-in");
    await sleep(400);
    await press(`.context-menu button[data-key="read-EPUB"]`);
    await must("the EPUB is shown", `${R}.view()?.lastLocation && ${R}.text().trim()`, 30_000);
    await sleep(700);
  });

  await step("reader-typeface", "a typeface of the computer chosen in the list", async () => {
    await tool("reading.look");
    await press(`${LAYER} .reading-look .chip`, "reading.display.ownFont");
    const list = `document.querySelectorAll("${LAYER} .reading-fonts button")`;
    await must("the list of the typefaces", `${list}.length > 20`, 10_000);
    const many = await page.eval(`${list}.length`);
    await picture("reader-typefaces");
    await page.clickOn(`${LAYER} .reading-own-font input`);
    await typeText("georg");
    await must("the list holds those named so", `${list}.length < ${many} && [...${list}].every((b) => /georg/i.test(b.textContent))`, 5000);
    await press(`${LAYER} .reading-fonts button`, null, { words: "^Georgia$" });
    await must("the page is written in it", `/Georgia/.test(${R}.doc().defaultView.getComputedStyle(${R}.doc().querySelector("p")).fontFamily)`, 5000);
    await picture("reader-typeface");
    await press(`${LAYER} .reading-look .chip`, "reading.fonts.book");
    await page.key("Escape");
    return `${many} typefaces`;
  });

  await step("reader-scrolled", "chapters scrolled: the wheel, and the next chapter by another turn of it", async () => {
    await chapter(3);
    await tool("reading.look");
    await press(`${LAYER} .reading-look .chip`, "reading.display.scrolled");
    await page.key("Escape");
    await must("no page is left to turn", `!document.querySelector("${LAYER} .reading-turn")`, 5000);
    const start = `${R}.view().renderer.start`;
    const before = await page.eval(start);
    await wheel(300, 3);
    await sleep(600);
    if (!((await page.eval(start)) > before)) throw new Error("the wheel did not move the chapter");
    await picture("reader-scrolled");
    // to its end, and there: the next only after a rest
    for (let i = 0; i < 60 && (await page.eval(`${R}.text().includes("Chapter 3") && ${R}.view().renderer.viewSize - ${R}.view().renderer.end > 2`)); i++) await wheel(900, 2);
    if (!(await page.eval(`${R}.text().includes("Chapter 3")`))) throw new Error("the wheel ran past the end of the chapter");
    await sleep(800);
    await wheel(120);
    await must("the next chapter", `${R}.text().includes("Chapter 4")`, 5000);
    await sleep(700);
    await picture("reader-scrolled-next");
    await tool("reading.look");
    await press(`${LAYER} .reading-look .chip`, "reading.onePage");
    await page.key("Escape");
    await must("pages again", `document.querySelector("${LAYER} .reading-turn")`, 5000);
  });

  await step("reader-aloud", "the page read aloud, silently, over a highlight", async () => {
    // (the run makes no sound: every sentence is spoken with no volume)
    await page.eval(
      `(() => { if (window.__silent) return; window.__silent = []; const speak = speechSynthesis.speak.bind(speechSynthesis); speechSynthesis.speak = (u) => { u.volume = 0; window.__silent.push(u.text); speak(u); }; })()`,
    );
    // (a system may have no voice for English: the same words, in a book said to be in a language it speaks)
    const spoken = `speechSynthesis.getVoices().filter((voice) => voice.localService).map((voice) => voice.lang.slice(0, 2))`;
    if (!(await until(`${spoken}.length`, 5000))) return "this computer has no voice: not tried";
    const languages = await page.eval(spoken);
    const language = languages.includes("en") ? "en" : languages[0];
    await closed();
    ids.spoken = await added("Read aloud.epub", book("The Lanterns, Read Aloud", language));
    await read(ids.spoken);
    await chapter(2);
    await over(await turnTo(PASSAGE));
    await page.clickOn(`${LAYER} .reading-passage .reading-swatch-yellow`);
    await must("a highlight is drawn", `${R}.drawn().includes("yellow")`, 5000);
    await tool("reading.aloud.name");
    await must("the strip", `document.querySelector("${LAYER} .reading-aloud")`, 5000);
    if (!(await until(`window.__silent.length`, 2000))) await page.clickOn(`${LAYER} .reading-aloud-play`);
    await must("sentences are spoken, one after the other", `window.__silent.length > 1`, 40_000);
    // (the bar has every button it can have: none is out of the window)
    const out = await page.eval(
      `(() => { const bar = document.querySelector("${LAYER} .reading-bar"); const { left, right } = bar.getBoundingClientRect(); return [...bar.querySelectorAll("button")].filter((b) => b.getBoundingClientRect().right > right + 1 || b.getBoundingClientRect().left < left - 1).map((b) => b.textContent); })()`,
    );
    if (out.length) throw new Error(`out of the window: ${out.join(", ")}`);
    await picture("reader-aloud");
    if (!(await page.eval(`${R}.drawn().length`))) throw new Error("the highlight is no longer drawn while the page is read");
    await press(`${LAYER} .reading-aloud button:last-child`);
    await must("it stops", `!document.querySelector("${LAYER} .reading-aloud") && !speechSynthesis.speaking`, 5000);
    const said = await page.eval(`window.__silent.length`);
    await closed();
    return `${said} sentences, by a voice for “${language}”`;
  });

  await step("reader-elsewhere", "a page reached on another computer: the book opens there, says so, and goes back to this one's", async () => {
    await closed();
    await read(ids.book);
    await chapter(2);
    await sleep(1500);
    const here = await page.eval(`${R}.at()`);
    const key = (await line(ids.book)).uuid;
    if (!key) throw new Error("the book has no identity of its own");
    await closed();
    await clearSaid();
    const folder = join(copy.library, ".armarius", "computers", "00000000000000aa");
    mkdirSync(folder, { recursive: true });
    const later = new Date(Date.now() + 5000).toISOString().slice(0, 19) + "Z";
    writeFileSync(join(folder, "computer.json"), JSON.stringify({ id: "00000000000000aa", name: "The attic", system: "linux", seen: later }));
    writeFileSync(join(folder, "places.json"), JSON.stringify({ version: 1, places: { [key]: { format: "EPUB", fraction: 0.8, at: later } } }));
    await must("the place is known", `${W}.invoke("reading_memory").then((m) => m.places[${JSON.stringify(key)}]?.from === "The attic")`, 15_000);
    // (the window hears it from the program, which watches the folder)
    await sleep(6000);
    await read(ids.book);
    const at = await page.eval(`${R}.at()`);
    if (Math.abs(at - 0.8) > 0.05) throw new Error(`opened at ${at}, not at the other computer's 0.8 (this one's is ${here})`);
    await must("it is said, with the computer's name", `document.querySelector(".said-place")?.textContent.includes("The attic")`, 5000);
    await picture("reader-elsewhere");
    await press(".said-place button", "reading.back");
    await must("this computer's page", `Math.abs(${R}.at() - ${here}) < 0.03`, 5000);
    await clearSaid();
    return `from ${at.toFixed(2)} back to ${here.toFixed(2)}`;
  });

  await step("reader-comic", "a comic on two pages, from right to left as its details say", async () => {
    await closed();
    ids.comic = await added("Eight Drawn Pages.cbz", madeUpComic(COMIC));
    await read(ids.comic);
    await tool("reading.look");
    await press(`${LAYER} .reading-look .chip`, "reading.twoPages");
    await picture("reader-comic-display");
    await page.key("Escape");
    // the left arrow goes on, in a book read from right to left
    await page.key("ArrowLeft");
    await must("the second page is on the right of the third", `JSON.stringify(${R}.pages()) === "[3,2]"`, 5000).catch(async (fault) => {
      throw new Error(`${fault.message}; shown: ${JSON.stringify(await page.eval(`${R}.pages()`))}`);
    });
    await picture("reader-comic-two-pages");
    await page.key("ArrowLeft");
    await must("the two that follow", `JSON.stringify(${R}.pages()) === "[5,4]"`, 5000);
    await page.key("ArrowRight");
    await must("and back", `JSON.stringify(${R}.pages()) === "[3,2]"`, 5000);
    await closed();
  });
}
