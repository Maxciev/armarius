// @vitest-environment jsdom
// The EPUBs here are made for the tests, file by file, and read by foliate-js's own EPUB reader,
// as the reading tab reads them.
import { describe, expect, it } from "vitest";
import { EPUB } from "./vendor/foliate-js/epub.js";
import { documentKind, fixedSize, madeOfPages, readAsPages } from "./pageBook";

const XHTML = "application/xhtml+xml";
const parse = (text: string) => new DOMParser().parseFromString(text, XHTML);

/** A document of the spine: its head and its body. */
const xhtml = (head: string, body: string) => `<?xml version="1.0" encoding="utf-8"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>p</title>${head}</head><body>${body}</body></html>`;

/** A page as calibre writes a Kindle comic's: its size, its picture, and the zones the Kindle zooms into. */
const comicPage = (n: number) =>
  xhtml(
    '<meta name="viewport" content="width=1988, height=1528"/>',
    `<div class="fs"><div><img src="../images/page${n}.jpg" class="singlePage" alt=""/></div>` +
      `<div id="p${n}-magTargetParent" class="target-mag-parent"><div class="target-mag-lb"></div><div id="p${n}-magTarget" class="target-mag"><img src="../images/page${n}.jpg" alt=""/></div></div>` +
      `<a class="app-amzn-magnify" data-app-amzn-magnify='{"targetId":"p${n}-magTarget", "ordinal":1}'></a></div>`,
  );

/** A chapter of a novel. */
const chapter = (n: number) => xhtml("", `<h1>Chapter ${n}</h1>${"<p>The wind blew over the white sand, and the riders went on.</p>".repeat(20)}`);

/** An illustration of a novel, on a page of its own (calibre gives such pages a size too). */
const plate = (n: number) => xhtml('<meta name="viewport" content="width=600, height=800"/>', `<div><img src="../images/plate${n}.jpg" alt="The map"/></div>`);

/** An EPUB of these documents, in this order, whose package says nothing of its layout. */
async function epub(docs: string[], rendition = ""): Promise<EPUB> {
  const files = new Map<string, string>();
  files.set(
    "META-INF/container.xml",
    '<?xml version="1.0"?><container xmlns="urn:oasis:names:tc:opendocument:xmlns:container" version="1.0"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>',
  );
  const items = docs.map((_, i) => `<item id="d${i}" href="text/d${i}.xhtml" media-type="${XHTML}"/>`).join("");
  const spine = docs.map((_, i) => `<itemref idref="d${i}"/>`).join("");
  files.set(
    "OEBPS/content.opf",
    `<?xml version="1.0" encoding="utf-8"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">x</dc:identifier><dc:title>White Sand</dc:title><dc:language>en</dc:language>${rendition}</metadata><manifest>${items}</manifest><spine>${spine}</spine></package>`,
  );
  docs.forEach((doc, i) => files.set(`OEBPS/text/d${i}.xhtml`, doc));
  return new EPUB({ loadText: (name) => files.get(name) ?? null, loadBlob: () => null, getSize: (name) => files.get(name)?.length ?? 0 }).init();
}

describe("an EPUB made of pages", () => {
  it("reads the size a page gives itself", () => {
    expect(fixedSize(parse(comicPage(1)))).toEqual({ width: 1988, height: 1528 });
    expect(fixedSize(parse(xhtml('<meta name="viewport" content="width=device-width, initial-scale=1"/>', "")))).toBeNull();
    expect(fixedSize(parse(xhtml('<meta name="viewport" content="width=800"/>', "")))).toBeNull();
    expect(fixedSize(parse(chapter(1)))).toBeNull();
  });

  it("tells a page from a chapter and from a picture without a size", () => {
    expect(documentKind(parse(comicPage(1)))).toBe("page");
    expect(documentKind(parse(chapter(1)))).toBe("other");
    expect(documentKind(parse(xhtml("", '<div><img src="cover.jpg" alt="Cover"/></div>')))).toBe("picture");
    // a page with a size but text on it
    expect(documentKind(parse(xhtml('<meta name="viewport" content="width=600, height=800"/>', "<p>Words that make a page of a book of text.</p>")))).toBe("other");
    // a size and nothing to see
    expect(documentKind(parse(xhtml('<meta name="viewport" content="width=600, height=800"/>', "<div></div>")))).toBe("other");
  });

  it("wants pages, and nothing but pages and pictures", () => {
    expect(madeOfPages(["picture", "page", "page", "page"])).toBe(true);
    expect(madeOfPages(["page"])).toBe(false);
    expect(madeOfPages(["page", "page", "other"])).toBe(false);
    expect(madeOfPages(["picture", "picture", "page", "page"])).toBe(false);
  });

  it("reads a comic that does not say it is one as pages, one a screen", async () => {
    const cover = xhtml(
      "",
      '<div><svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 1988 1528"><image width="1988" height="1528" xlink:href="../images/cover.jpg"/></svg></div>',
    );
    const book = await epub([cover, ...[1, 2, 3, 4, 5].map(comicPage)]);
    expect(book.rendition?.layout).toBeUndefined();
    expect(await readAsPages(book)).toBe(true);
    expect(book.rendition).toMatchObject({ layout: "pre-paginated", spread: "none" });
  });

  it("reads an AZW3 of pictures so too, whatever parts of it hold nothing", async () => {
    const page = async () => parse(comicPage(1));
    const book = { rendition: { layout: "reflowable" }, sections: [{ createDocument: page }, { linear: "no" }, { createDocument: page }] };
    expect(await readAsPages(book)).toBe(true);
    expect(book.rendition).toEqual({ layout: "pre-paginated", spread: "none" });
    expect(await readAsPages({ sections: [{ createDocument: page }, {}, { createDocument: page }] })).toBe(false);
  });

  it("leaves a novel with pictures as it is", async () => {
    const book = await epub([plate(0), chapter(1), plate(1), chapter(2), plate(2), chapter(3)]);
    expect(await readAsPages(book)).toBe(false);
    expect(book.rendition?.layout).toBeUndefined();
    // all its plates first, its text after: still a novel
    const platesFirst = await epub([plate(0), plate(1), plate(2), chapter(1)]);
    expect(await readAsPages(platesFirst)).toBe(false);
    expect(platesFirst.rendition?.layout).toBeUndefined();
  });

  it("keeps what a book says of itself", async () => {
    const fixed = await epub([1, 2, 3].map(comicPage), '<meta property="rendition:layout">pre-paginated</meta><meta property="rendition:spread">landscape</meta>');
    expect(await readAsPages(fixed)).toBe(false);
    expect(fixed.rendition).toMatchObject({ layout: "pre-paginated", spread: "landscape" });
    const paired = await epub([1, 2, 3].map(comicPage), '<meta property="rendition:spread">landscape</meta>');
    expect(await readAsPages(paired)).toBe(true);
    expect(paired.rendition).toMatchObject({ layout: "pre-paginated", spread: "landscape" });
  });
});
