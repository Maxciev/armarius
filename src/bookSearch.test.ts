// @vitest-environment jsdom
// The engine's own search (foliate-js, with what Armarius changed in it), on small EPUBs made here
// file by file, and on the text of a PDF's page as pdf.js answers it (session RD2 of the audit).
import "./testing/window";
import { beforeAll, describe, expect, it } from "vitest";
import { EPUB } from "./vendor/foliate-js/epub.js";
import { textDocument } from "./vendor/foliate-js/pdf-text.js";
import type { FoliateBook, View } from "./vendor/foliate-js/view.js";
import { drawFound } from "./reader/marks";
import { atOrAfter, byChapter, searchBook, type Asked, type Place } from "./reader/searchBook";

beforeAll(async () => {
  await import("./vendor/foliate-js/view.js");
});

const XHTML = "application/xhtml+xml";
const page = (body: string) =>
  `<?xml version="1.0" encoding="utf-8"?><html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><head><title>lamp</title><style>.lamp { color: red }</style></head><body>${body}</body></html>`;

/** An EPUB of these documents, whose contents are those lines ("address|name"). */
async function epub(docs: string[], contents: string[]): Promise<FoliateBook> {
  const files = new Map<string, string>([
    [
      "META-INF/container.xml",
      '<?xml version="1.0"?><container xmlns="urn:oasis:names:tc:opendocument:xmlns:container" version="1.0"><rootfiles><rootfile full-path="c.opf" media-type="application/oebps-package+xml"/></rootfiles></container>',
    ],
    [
      "c.opf",
      `<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">x</dc:identifier><dc:title>Made up</dc:title><dc:language>fr</dc:language></metadata><manifest><item id="n" href="n.xhtml" media-type="${XHTML}" properties="nav"/>${docs.map((_, i) => `<item id="d${i}" href="d${i}.xhtml" media-type="${XHTML}"/>`).join("")}</manifest><spine>${docs.map((_, i) => `<itemref idref="d${i}"/>`).join("")}</spine></package>`,
    ],
    [
      "n.xhtml",
      page(
        `<nav epub:type="toc"><ol>${contents
          .map((line) => line.split("|"))
          .map(([href, name]) => `<li><a href="${href}">${name}</a></li>`)
          .join("")}</ol></nav>`,
      ),
    ],
    ...docs.map((doc, i): [string, string] => [`d${i}.xhtml`, page(doc)]),
  ]);
  return new EPUB({ loadText: (name) => files.get(name) ?? null, loadBlob: () => null, getSize: (name) => files.get(name)?.length ?? 0 }).init();
}

async function open(book: FoliateBook): Promise<View> {
  const view = document.createElement("foliate-view") as View;
  await view.open(book);
  return view;
}

const plain: Asked = { words: "", whole: false, capitals: false };
async function search(view: View, asked: Partial<Asked>): Promise<Place[]> {
  const answer = await searchBook(view, { ...plain, ...asked }, drawFound, { onProgress: () => {}, stopped: () => false });
  return answer!.places;
}
const words = (places: Place[]) => places.map(({ pre, match, post }) => `${pre}[${match}]${post}`);

describe("the engine's search in an EPUB", () => {
  it("finds the words part after part, each with its chapter, and a place that leads to them", async () => {
    const book = await epub(
      ['<h1>One</h1><p>The Lamp stood.</p><h2 id="b">Two</h2><p>No <i>lamp</i> here.</p>', "<h1>Three</h1><p>Rain.</p>", "<h1>Four</h1><p>A lamp again.</p>"],
      ["d0.xhtml|One", "d0.xhtml#b|Two", "d1.xhtml|Three", "d2.xhtml|Four"],
    );
    const view = await open(book);
    const places = await search(view, { words: "lamp" });
    // (nothing of the title or of the styles, which are not on the page; the words around go through the italics)
    expect(byChapter(places).map(({ name, first, places }) => [name, first, ...words(places)])).toEqual([
      ["One", 0, "One The [Lamp] stood. Two No lamp here."],
      ["Two", 1, "One The Lamp stood. Two No [lamp] here."],
      ["Four", 2, "Four A [lamp] again."],
    ]);
    for (const { cfi, index, match } of places) {
      const at = view.resolveCFI(cfi);
      expect(at.index).toBe(index);
      expect(String(at.anchor!(await book.sections[index].createDocument!()))).toBe(match);
    }
    // in the order of the book
    expect(places.map((place) => atOrAfter(place, places[1].cfi))).toEqual([false, true, true]);
    expect(atOrAfter(places[0], view.getCFI(0))).toBe(true);
    expect(atOrAfter(places[1], view.getCFI(1))).toBe(false);
  });

  it("takes no account of accents, capitals and the shape of an apostrophe; a place over several pieces is whole", async () => {
    const view = await open(await epub(["<p>À <b>l’ÉT</b>é, dit-elle.</p>"], ["d0.xhtml|Un"]));
    expect(words(await search(view, { words: "l'ete" }))).toEqual(["À [l’ÉTé], dit-elle."]);
    expect(await search(view, { words: "l'été", capitals: true })).toEqual([]);
    expect(await search(view, { words: "l'ÉTé", capitals: true })).toHaveLength(1);
  });

  it("finds whole words: after an apostrophe, not inside another; and in Japanese, by its own words", async () => {
    const view = await open(await epub(["<p>L’été, c’étéait.</p><p>Été</p>", "<p>雨の<ruby>漢<rt>かん</rt>字<rt>じ</rt></ruby>。</p>"], ["d0.xhtml|Un"]));
    expect(await search(view, { words: "été" })).toHaveLength(3);
    expect(words(await search(view, { words: "été", whole: true }))).toEqual(["L’[été], c’étéait. Été", "L’été, c’étéait. [Été] "].map((line) => line.trim()));
    // the reading over the characters does not cut the word
    expect(await search(view, { words: "漢字" })).toHaveLength(1);
  });

  it("leaves out the notes the page hides", async () => {
    const view = await open(await epub(['<p>A lamp.</p><aside epub:type="footnote"><p>A lamp of oil.</p></aside><aside><p>A lamp aside.</p></aside>'], ["d0.xhtml|One"]));
    expect(words(await search(view, { words: "lamp of" }))).toEqual([]);
    expect(await search(view, { words: "lamp" })).toHaveLength(2);
  });

  it("stops when it is told to", async () => {
    const view = await open(
      await epub(
        Array.from({ length: 5 }, () => "<p>A lamp.</p>"),
        ["d0.xhtml|One"],
      ),
    );
    let asked = 0;
    expect(await searchBook(view, { ...plain, words: "lamp" }, drawFound, { onProgress: () => {}, stopped: () => (asked += 1) > 3 })).toBeNull();
    expect(asked).toBe(4);
  });
});

describe("the text of a PDF's page", () => {
  const items = [{ str: "The lamp" }, { str: " " }, { str: "stood", hasEOL: true }, { str: "", hasEOL: true }, { type: "beginMarkedContent" }, { str: "on the sill" }] as {
    str?: string;
    hasEOL?: boolean;
  }[];

  it("is laid as the page shown is, with a space at the end of a line", () => {
    const doc = textDocument(items);
    const layer = doc.querySelector("body > #canvas + .textLayer")!;
    expect([...layer.children].map((child) => child.localName)).toEqual(["span", "span", "span", "br", "br", "span"]);
    expect(layer.textContent).toBe("The lamp stood\n\non the sill");
  });

  it("is found by the engine's search, over two lines, at a place of the page shown", async () => {
    const view = await open({ rendition: { layout: "pre-paginated" }, sections: [{ id: 0, size: 1000, createDocument: async () => textDocument(items) }] });
    const [place] = await search(view, { words: "lamp stood on" });
    expect(words([place])).toEqual(["The [lamp stood on] the sill"]);
    expect([place.index, place.chapter]).toEqual([0, ""]);
    // the page shown, as pdf.js lays its text: no space at the end of its lines
    const shown = document.implementation.createHTMLDocument("");
    shown.body.innerHTML =
      '<div id="canvas"><img></div><div class="textLayer"><span>The lamp</span><span> </span><span>stood</span><br role="presentation"><br role="presentation"><span>on the sill</span></div>';
    expect(String(view.resolveCFI(place.cfi).anchor!(shown))).toBe("lamp stoodon");
  });
});
