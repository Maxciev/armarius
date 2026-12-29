// @vitest-environment jsdom
// A page cut into the sentences said aloud (session RD7 of the audit): `reader/sentences.ts`.
import { describe, expect, it } from "vitest";
import { rangeOf, sentencesOf, wordsOf } from "./reader/sentences";

function said(html: string, lang = "en"): string[] {
  const doc = document.implementation.createHTMLDocument();
  doc.body.innerHTML = html;
  // (styles are computed in a document that has a window: the test's own)
  document.body.replaceChildren(...[...doc.body.childNodes].map((node) => document.importNode(node, true)));
  const sentences = sentencesOf(document, lang);
  // where each stands in the page begins and ends as what is said
  for (const sentence of sentences) {
    const there = rangeOf(sentence).toString();
    const words = wordsOf(sentence);
    expect([there[0], there.slice(-1)]).toEqual([words[0], words.slice(-1)]);
  }
  return sentences.map(wordsOf);
}

describe("a page cut into sentences", () => {
  it("cuts a paragraph, over the lines of the file and through the italics", () => {
    expect(said("<p>He sat\n  down. <i>She</i> did <b>not.</b> “Why?” he asked.</p>")).toEqual(["He sat   down.", "She did not.", "“Why?” he asked."]);
  });

  it("never joins two paragraphs, a title and its text, two lines of a verse", () => {
    expect(said("<h1>Chapter One<br>The Lamp</h1><p>It was lit</p><div>The night<p>came</p>slowly</div>")).toEqual(["Chapter One", "The Lamp", "It was lit", "The night", "came", "slowly"]);
  });

  it("does not stop after “Mr.” nor after an initial", () => {
    expect(said("<p>Mr. Hale came in. So did J. R. Moss. It was I. He knew.</p>")).toEqual(["Mr. Hale came in.", "So did J. R. Moss.", "It was I.", "He knew."]);
    expect(said("<p>Mme. Aubry entra. M. Roux aussi.</p>", "fr")).toEqual(["Mme. Aubry entra.", "M. Roux aussi."]);
  });

  it("reads a first letter set apart with its word", () => {
    expect(said('<p><span style="float: left">T</span>he keeper slept.</p>')).toEqual(["The keeper slept."]);
  });

  it("leaves out the calls to notes, the printed page numbers, the readings over Japanese characters and what is hidden", () => {
    expect(
      said(
        '<p>The lamp<sup><a href="#n1">12</a></sup> burnt<a href="#n2"><sup>*</sup></a> on<a role="doc-noteref" href="#n3">[3]</a>.<span role="doc-pagebreak">47</span></p><p style="display: none">No.</p><p aria-hidden="true">No.</p><style>p { color: red }</style><p>The 2<sup>nd</sup> one.</p>',
      ),
    ).toEqual(["The lamp burnt on.", "The 2nd one."]);
    expect(said("<p><ruby>灯<rt>とう</rt></ruby>が消えた。<ruby>夜<rt>よる</rt></ruby>だ。</p>", "ja")).toEqual(["灯が消えた。", "夜だ。"]);
  });

  it("has nothing to say of a line of stars or of an empty page", () => {
    expect(said("<p>* * *</p><p> </p><img alt='A lamp'>")).toEqual([]);
  });

  it("cuts a book whose language is written its own way", () => {
    expect(said("<p>One. Two.</p>", "en_US")).toEqual(["One.", "Two."]);
  });
});
