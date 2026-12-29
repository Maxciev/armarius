// @vitest-environment jsdom
// What a book being read may ask of the network: nothing (session 75b, docs/AUDIT.md). The review of
// 2026-12-21 had WebView2 fetch seven pictures an EPUB's page named elsewhere, while it was read:
// whoever made the book learnt when it was opened, and from where. Each way is taken out of the page
// before the reader shows it; the book's own pictures, by then `blob:` addresses, and its links stay.
// And a cover page made by calibre, which asks to be stretched to the page, keeps its proportions.
import { describe, expect, it } from "vitest";
import { cleanMarkup, guardBook } from "./bookGuard.js";

const FAR = "far.example";
const AT = `https://${FAR}`;
const page = (body: string, head = "") =>
  `<html xmlns="http://www.w3.org/1999/xhtml" xmlns:xlink="http://www.w3.org/1999/xlink"><head><title>One</title>${head}</head><body>${body}<p>Words.</p></body></html>`;
const svg = (inside: string, more = "") => `<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" ${more}>${inside}</svg>`;

/** Each way a page can have a picture, a sheet, a sound or a typeface asked of the network. */
const WAYS: [string, string, string?][] = [
  // the seven the review saw fetched
  ["a picture", `<img src="${AT}/a.png" alt=""/>`],
  ["a picture's other sizes", `<img srcset="${AT}/a.png 2x, ${AT}/b.png 3x" alt=""/>`],
  ["a picture's source", `<picture><source srcset="${AT}/a.png"/><img alt=""/></picture>`],
  ["a drawing's picture", svg(`<image xlink:href="${AT}/a.png" width="2" height="2"/>`)],
  ["a film's poster", `<video poster="${AT}/a.png"></video>`],
  ["a button that is a picture", `<input type="image" src="${AT}/a.png" alt=""/>`],
  ["a style given to one element", `<div style="background-image: url(${AT}/a.png)"></div>`],
  // the others known
  ["a style of the page", "", `<style>p { background: url("${AT}/a.png") }</style>`],
  ["a sheet imported", "", `<style>@import "${AT}/a.css"; @import url(${AT}/b.css) screen;</style>`],
  ["a typeface", "", `<style>@font-face { font-family: far; src: url('${AT}/a.woff') format("woff") }</style>`],
  ["an address written with escapes", `<div style="background-image: u\\72 l(${AT}/a.png)"></div>`],
  ["an address's scheme written with escapes", `<div style="background-image: url(h\\74tps://${FAR}/a.png)"></div>`],
  ["a picture among several sizes", "", `<style>p { background-image: image-set("${AT}/a.png" 1x, "${AT}/b.png" 2x) }</style>`],
  ["a drawing's picture, the newer way", svg(`<image href="${AT}/a.png" width="2" height="2"/>`)],
  ["a drawing's filter", svg(`<filter id="f"><feImage href="${AT}/a.png"/></filter><rect width="2" height="2" filter="url(#f)"/>`)],
  ["a drawing's mask", svg(`<rect width="2" height="2" mask="url(${AT}/m.svg#m)"/>`)],
  ["a drawing used from elsewhere", svg(`<use href="${AT}/d.svg#d"/>`)],
  ["a table's ground", `<table background="${AT}/a.png"><tr><td>x</td></tr></table>`],
  ["a sheet linked", "", `<link rel="stylesheet" href="${AT}/a.css"/>`],
  ["a sound", `<audio src="${AT}/a.mp3"></audio>`],
  ["a film", `<video><source src="${AT}/a.mp4"/><track src="${AT}/a.vtt"/></video>`],
  ["a link that tells where it was followed", `<a href="#two" ping="${AT}/p">two</a>`],
  ["an address without a scheme", `<img src="//${FAR}/a.png" alt=""/>`],
  ["an address of the plain web", `<img src="http://${FAR}/a.png" alt=""/>`],
  ["an address with spaces and a line end in it", `<img src=" ht&#10;tps://${FAR}/a.png" alt=""/>`],
];

describe("a page of a book", () => {
  it.each(WAYS)("asks nothing by %s once cleaned", (_, body, head) => {
    for (const type of ["application/xhtml+xml", "text/html"]) expect(cleanMarkup(page(body, head ?? ""), type), type).not.toContain(FAR);
  });

  it("loses a sheet of its own that is elsewhere", () => {
    const clean = cleanMarkup(`<?xml-stylesheet type="text/css" href="${AT}/a.css"?>${page("")}`, "application/xhtml+xml");
    expect(clean).not.toContain(FAR);
  });

  it("keeps its own pictures, its links and its words", () => {
    const own = page(
      `<p><img id="one" src="blob:tauri://localhost/1" alt=""/> <img id="two" src="data:image/png;base64,iVBORw0KGgo=" alt=""/> <img id="three" src="images/three.png" srcset="blob:tauri://localhost/3 2x" alt=""/></p>
<div id="ground" style="background-image: url(&quot;blob:tauri://localhost/4&quot;)"></div>
<p><a id="away" href="${AT}/a-page">a page elsewhere</a></p>` + svg(`<image id="drawn" xlink:href="blob:tauri://localhost/5" width="2" height="2"/>`),
      `<style>p { background: url("blob:tauri://localhost/6") }</style>`,
    );
    const doc = new DOMParser().parseFromString(cleanMarkup(own, "application/xhtml+xml"), "application/xhtml+xml");
    expect(doc.getElementById("one")?.getAttribute("src")).toBe("blob:tauri://localhost/1");
    expect(doc.getElementById("two")?.getAttribute("src")).toBe("data:image/png;base64,iVBORw0KGgo=");
    expect(doc.getElementById("three")?.getAttribute("src")).toBe("images/three.png");
    expect(doc.getElementById("three")?.getAttribute("srcset")).toBe("blob:tauri://localhost/3 2x");
    expect(doc.getElementById("ground")?.getAttribute("style")).toContain("blob:tauri://localhost/4");
    expect(doc.getElementById("drawn")?.getAttributeNS("http://www.w3.org/1999/xlink", "href")).toBe("blob:tauri://localhost/5");
    expect(doc.querySelector("style")?.textContent).toContain("blob:tauri://localhost/6");
    // a link goes elsewhere only when it is pressed
    expect(doc.getElementById("away")?.getAttribute("href")).toBe(`${AT}/a-page`);
    expect(doc.body.textContent).toContain("Words.");
  });

  it("is left as it is when it asks nothing", () => {
    const plain = `p { color: red; content: "\\2014" } .x { background: url(blob:tauri://localhost/1) }`;
    expect(cleanMarkup(page("<p>x</p>", `<style>${plain}</style>`), "application/xhtml+xml")).toContain(plain);
  });
});

describe("a style sheet of a book", () => {
  /** What the reader is given of a file the book holds, of this type. */
  async function given(text: string, type: string) {
    const book = { transformTarget: new EventTarget() };
    guardBook(book);
    const detail = { data: Promise.resolve(new Blob([text])) as Promise<string | Blob>, type };
    book.transformTarget.dispatchEvent(new CustomEvent("data", { detail }));
    const data = await detail.data;
    return typeof data === "string" ? data : data.text();
  }

  it("asks nothing once cleaned", async () => {
    const sheet = `@import "${AT}/a.css"; .x { background: url(${AT}/a.png) } @font-face { font-family: f; src: url(${AT}/f.woff) }`;
    expect(await given(sheet, "text/css")).not.toContain(FAR);
  });

  it("keeps the book's own files", async () => {
    const sheet = `.x { background: url("blob:tauri://localhost/1") } @font-face { font-family: f; src: url(blob:tauri://localhost/2) }`;
    expect(await given(sheet, "text/css")).toBe(sheet);
  });
});

describe("a cover page made by calibre", () => {
  // as calibre writes it (its cover.py), the book's every page of this kind
  const cover = (ratio = "none", more = "") =>
    page(
      `<div>${svg(`<image width="600" height="900" xlink:href="blob:tauri://localhost/cover"/>${more}`, `version="1.1" width="100%" height="100%" viewBox="0 0 600 900" preserveAspectRatio="${ratio}"`)}</div>`,
    );
  const ratioOf = (text: string) => new DOMParser().parseFromString(cleanMarkup(text, "application/xhtml+xml"), "application/xhtml+xml").querySelector("svg")?.getAttribute("preserveAspectRatio");

  it("keeps the picture's proportions", () => {
    expect(ratioOf(cover())).toBe("xMidYMid meet");
    expect(ratioOf(cover(" none "))).toBe("xMidYMid meet");
  });

  it("leaves a drawing that is more than one picture as the book asks", () => {
    expect(ratioOf(cover("none", `<rect width="10" height="10"/>`))).toBe("none");
    expect(ratioOf(cover("xMinYMin slice"))).toBe("xMinYMin slice");
  });
});
