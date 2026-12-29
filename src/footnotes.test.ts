// @vitest-environment jsdom
// Which links call a note, and which note they call (session RD4 of the audit), in EPUBs made here
// and read by the engine's own code. What is drawn of it is in `readerFootnote.test.tsx`; a note
// that misbehaves, in `scripts/hostile-books.test.mjs`.
import "./testing/window";
import { describe, expect, it } from "vitest";
import { callOf, noteOf, type Piece } from "./reader/footnotes";
import { epub } from "./testing/epub";
import { makeFB2 } from "./vendor/foliate-js/fb2.js";
import type { View } from "./vendor/foliate-js/view.js";

const flat = (pieces: readonly Piece[]): string => pieces.map((piece) => (typeof piece === "string" ? piece : `<${piece.tag}>${flat(piece.pieces)}`)).join("");

/** The note called by the first link of the first page (or the one named), a page after another; null for a link to be followed. */
async function called(docs: string[], link = "a") {
  const book = await epub(docs, ["d0.xhtml|One"]);
  const view = { book, renderer: { getContents: () => [] } } as unknown as View;
  const section = book.sections[0] as (typeof book.sections)[0] & { resolveHref: (href: string) => string };
  const a = (await section.createDocument!()).querySelector(link)!;
  const call = callOf(a);
  return call && (await noteOf(view, a, section.resolveHref(a.getAttribute("href")!), call));
}
const words = async (docs: string[], link?: string) => {
  const note = await called(docs, link);
  return note && flat(note.pieces).replace(/\s+/g, " ").trim();
};

describe("a call to a note", () => {
  const link = (html: string) => new DOMParser().parseFromString(`<body>${html}</body>`, "text/html").querySelector("a")!;
  it.each([
    ['<a epub:type="noteref" href="#n">see the note</a>', { mark: "see the note", said: true }],
    ['<a role="doc-noteref" href="#n">1</a>', { mark: "1", said: true }],
    ['<sup epub:type="noteref"><a href="#n">1</a></sup>', { mark: "1", said: true }],
    ['<a href="#n"><sup>[12]</sup></a>', { mark: "12", said: false }],
    ['<a href="#n">¹²</a>', { mark: "12", said: false }],
    ['<a href="#n">(iv)</a>', { mark: "iv", said: false }],
    ['<a href="#n">**</a>', { mark: "**", said: false }],
    ['<a href="#n">Note 3.</a>', { mark: "3", said: false }],
    ['<a href="#n">Chapter 3</a>', null],
    ['<a href="#n"></a>', null],
    ['<a epub:type="backlink" href="#r">1</a>', null],
    ['<a role="doc-backlink" href="#r">↩</a>', null],
  ])("%s", (html, call) => expect(callOf(link(html))).toEqual(call));
});

describe("the note called", () => {
  it("is what the book says is one, in the same page or another, by its type or its role", async () => {
    expect(await words(['<p>A.<a epub:type="noteref" href="#n">1</a></p><aside id="n" epub:type="footnote"><p>The note.</p><p>Its end.</p></aside>'])).toBe("<div><p>The note.<p>Its end.");
    expect(
      await words([
        '<p>A.<a role="doc-noteref" href="d1.xhtml#n">1</a></p>',
        '<section role="doc-endnotes"><ol><li id="n" role="doc-endnote"><p>The note.</p></li><li id="m">Another</li></ol></section>',
      ]),
    ).toBe("<div><p>The note.");
    // (said by the call alone: the paragraph it leads to)
    expect(await words(['<p>A.<a epub:type="noteref" href="d1.xhtml#n">*</a></p>', '<p><a id="n"></a>The note.</p><p id="m">Another.</p>'])).toBe("<p>The note.");
  });

  it("is hidden when its page hides it, and only then", async () => {
    expect((await called(['<a epub:type="noteref" href="#n">1</a><aside id="n" epub:type="footnote">The note.</aside>']))!.hidden).toBe(true);
    expect((await called(['<a epub:type="noteref" href="#n">1</a><aside epub:type="note"><p id="n">The note.</p></aside>']))!.hidden).toBe(true);
    expect((await called(['<a epub:type="noteref" href="#n">1</a><div id="n" epub:type="footnote">The note.</div>']))!.hidden).toBe(false);
  });

  it("is found for a short link by its number, where the names or the way back say it is one", async () => {
    // (as Word's pages have it, as calibre's, in a file of notes, with a link back)
    expect(await words(['<p>A.<a href="d1.xhtml#_ftn2">[2]</a></p>', '<p id="_ftn1">[1] One.</p><p id="_ftn2">[2] Two.</p><p>[3] Three.</p>'])).toBe("<p>[2] Two.");
    expect(await words(['<p>A.<a href="d1.xhtml#x2"><sup>2</sup></a></p>', '<div class="notes"><p id="x1">1. One.</p><p id="x2">2. Two.</p><p>and its end.</p><p id="x3">3. Three.</p></div>'])).toBe(
      "<p>2. Two.<p>and its end.",
    );
    expect(await words(['<p>A.<sup id="r2"><a href="d1.xhtml#x2">2</a></sup></p>', '<p><a id="x2" href="d0.xhtml#r2">2</a> Two. <a href="d0.xhtml#r2">↑</a></p>'])).toBe("<p>2 Two.");
    expect(await words(['<p>A.<a id="r" href="#x">a</a></p><p><a id="x"></a><a href="#r">a</a>) The note.</p>'])).toBe("<p>a) The note.");
    expect(await words(['<p>A.<a href="#x">1</a></p><dl class="footnotes"><dt id="x">1</dt><dd>The note.</dd></dl>'])).toBe("<div>1<div>The note.");
    expect(await words(['<p>A.<a href="#x">1</a></p><a id="x"></a><p class="footnote">1 The note.</p>'])).toBe("<p>1 The note.");
    expect(await words(['<p>A.<a href="#x">1</a></p><aside id="x"><p>The note, with no number.</p></aside>'])).toBe("<div><p>The note, with no number.");
  });

  it.each([
    ["a chapter named by its number", '<p><a href="d1.xhtml#c">1</a></p>', '<h2 id="c">1</h2><p>It was late.</p>'],
    ["a chapter in a part of its own", '<p><a href="d1.xhtml#c">1</a></p>', '<section id="c" class="notebook"><h2>1</h2><p>It was late.</p></section>'],
    ["a paragraph of a law", '<p><a href="d1.xhtml#c">12</a></p>', '<p id="c">12. No one may.</p>'],
    ["a year", '<p><a href="d1.xhtml#fn1">1</a></p>', '<p id="fn1">1984 was cold.</p>'],
    ["a word that begins with the letter", '<p><a href="d1.xhtml#fn1">a</a></p>', '<p id="fn1">a man came in.</p>'],
    ["a page, from an index", '<p><a href="d1.xhtml#p12">12</a></p>', '<p><a id="p12"></a>It was late.</p>'],
    ["the text, from its note", '<p id="n">Note <a href="d1.xhtml#r">1</a></p>', '<p>It was late.<sup id="r"><a href="d0.xhtml#n">1</a></sup></p>'],
    ["a whole page", '<p><a epub:type="noteref" href="d1.xhtml">1</a></p>', "<p>1. It was late.</p>"],
    ["a place that is not there", '<p><a epub:type="noteref" href="d1.xhtml#gone">1</a></p>', "<p>1. It was late.</p>"],
    ["a file that is not there", '<p><a epub:type="noteref" href="d9.xhtml#n">1</a></p>', "<p>1. It was late.</p>"],
    ["an empty note", '<p><a epub:type="noteref" href="d1.xhtml#n">1</a></p>', '<div id="n" epub:type="footnote"><p> </p></div>'],
    ["a chapter said to be a note", '<p><a epub:type="noteref" href="d1.xhtml#n">1</a></p>', `<div id="n" epub:type="footnote">${"<p>It was late and the lamp was out.</p>".repeat(1000)}</div>`],
  ])("is none for a link to %s", async (_, from, to) => expect(await called([from, to])).toBeNull());

  it("keeps its shape and its language, and its links to other places of the book alone", async () => {
    const note = (await called([
      '<p>A.<a id="r" epub:type="noteref" href="d1.xhtml#n">1</a></p>',
      `<div id="n" epub:type="footnote" lang="he" dir="rtl"><p class="x" style="color: red"><a href="d0.xhtml#r">1</a> <i>Ibid.</i>, <span lang="la">passim</span>;
        <a href="d0.xhtml#r2">the lamp</a>, <a href="https://example.org/">a site</a>, <img src="p.png" alt="a drawing"/>. <a href="d0.xhtml#r">↩︎</a></p><ul>
        <li>One</li></ul></div>`,
    ]))!;
    expect([note.lang, note.dir]).toEqual(["he", "rtl"]);
    expect(note.pieces).toEqual([
      {
        tag: "div",
        lang: "he",
        dir: "rtl",
        pieces: [
          {
            tag: "p",
            pieces: [
              "1",
              " ",
              { tag: "i", pieces: ["Ibid."] },
              ", ",
              { tag: "span", lang: "la", pieces: ["passim"] },
              expect.stringMatching(/^;\s+$/),
              { tag: "a", href: "d0.xhtml#r2", pieces: ["the lamp"] },
              ", ",
              "a site",
              ", ",
              "a drawing",
              ". ",
            ],
          },
          { tag: "ul", pieces: [{ tag: "li", pieces: ["One"] }] },
        ],
      },
    ]);
  });

  it("called twice, gives its number as a word, whichever call is pressed", async () => {
    const note = (await called(
      ['<p>A.<a id="r" href="d1.xhtml#fn2">2</a> B.<a id="again" href="d1.xhtml#fn2">2</a></p>', '<p id="fn2"><a href="d0.xhtml#r">2</a>. The note. <a href="d0.xhtml#r">↩</a></p>'],
      "#again",
    ))!;
    expect(note.pieces).toEqual([{ tag: "p", pieces: ["2", ". The note. "] }]);
  });

  it("is read however deep its tags go, by its words", async () => {
    expect(await words([`<a epub:type="noteref" href="#n">1</a><div id="n" epub:type="footnote">${"<span>".repeat(900)}Deep.${"</span>".repeat(900)}</div>`])).toMatch(/Deep\.$/);
  });

  it("is that of an FB2 too, whose notes are a part of their own", async () => {
    const book = await makeFB2(
      new Blob([
        `<?xml version="1.0" encoding="utf-8"?><FictionBook xmlns="http://www.gribuser.ru/xml/fictionbook/2.0" xmlns:l="http://www.w3.org/1999/xlink"><description><title-info><book-title>Made up</book-title><lang>ru</lang></title-info></description>
        <body><section><title><p>One</p></title><p>A lamp<a l:href="#n1" type="note">[1]</a>.</p></section></body>
        <body name="notes"><section id="n1"><title><p>1</p></title><p>Of <emphasis>oil</emphasis>.</p></section><section id="n2"><title><p>2</p></title><p>Another.</p></section></body></FictionBook>`,
      ]),
    );
    const view = { book, renderer: { getContents: () => [] } } as unknown as View;
    const a = (await book.sections[0].createDocument!()).querySelector("a")!;
    const note = (await noteOf(view, a, a.getAttribute("href")!, callOf(a)!))!;
    expect(flat(note.pieces).replace(/\s+/g, " ")).toMatch(/1.*Of <em>oil\.$/);
    expect(flat(note.pieces)).not.toContain("Another");
  });
});
