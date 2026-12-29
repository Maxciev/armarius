// @vitest-environment jsdom
// A note found again by its text, in a file of the same book that is not the one it was made in
// (docs/READER.md, decision 3): `reader/findNote.ts`, on pages read as the engine reads them.
import { describe, expect, it } from "vitest";
import { around, findIn, lettersIn, lettersOf, partsNear, stillThere, wordless } from "./reader/findNote";

const page = (body: string) =>
  new DOMParser().parseFromString(`<html xmlns="http://www.w3.org/1999/xhtml"><head><title>Not a word of the page</title></head><body>${body}</body></html>`, "application/xhtml+xml");
const found = (body: string, note: Partial<{ text: string; before: string; after: string }>) => {
  const range = findIn(lettersOf(page(body)), { text: "", before: "", after: "", ...note });
  return range && { text: range.toString(), ...around(range) };
};

describe("the letters of a text", () => {
  it("are its letters and figures alone, small and capital the same", () => {
    expect(lettersIn("“L’Été — 1984!”")).toBe("lété1984");
    expect(lettersIn("ΟΔΟΣ")).toBe(lettersIn("οδος"));
    // (a letter whose small form is two)
    const letters = lettersOf(page("<p>İzmir, 𝐀 b</p>"));
    expect(letters.text).toHaveLength(letters.at.length);
  });
  it("are not those of the page's title, nor of a script", () => {
    expect(lettersOf(page("<p>One</p><script>two</script><style>three</style>")).text).toBe("one");
  });
});

describe("a passage looked for in a page", () => {
  it("is found through other quotes, dashes, spaces and tags, whole", () => {
    expect(found("<p>He said: “The lamp—the <i>old</i> one—stood\n on the sill.” Then he left.</p>", { text: "the lamp - the old one - stood on the sill" })).toMatchObject({
      text: "The lamp—the old one—stood\n on the sill",
      before: "He said: “",
      after: ".” Then he left.",
    });
  });
  it("is the one of several that has the same words around it", () => {
    const body = "<p>First, the lamp stood there. Nobody saw.</p><p>Later, the lamp stood there. Everybody saw.</p>";
    expect(found(body, { text: "the lamp stood there", before: "Later, ", after: ". Everybody saw." })?.after).toBe(". Everybody saw.");
    expect(found(body, { text: "the lamp stood there", before: "First, ", after: ". Nobody saw." })?.before).toBe("First, ");
  });
  it("is not a word that happens to be there: a short passage needs what was around it", () => {
    expect(found("<p>The lamp was new.</p>", { text: "lamp", before: "beside the green ", after: " that had never been lit" })).toBeNull();
    expect(found("<p>beside the green lamp that had never been lit</p>", { text: "lamp", before: "beside the green ", after: " that had never been lit" })?.text).toBe("lamp");
  });
  it("is found by its two ends when it is long and a word of it was put right", () => {
    const text = "It was a dark and stormy nigth when the boat came back to the quay with nobody aboard";
    expect(found(`<p>Then. ${text.replace("nigth", "night")}. So.</p>`, { text })?.text).toBe(text.replace("nigth", "night"));
    expect(found("<p>It was a dark and stormy morning, and that was all there was of it on that day of the year.</p>", { text })).toBeNull();
  });
  it("without a passage (a bookmark) is the point between what was before and after it", () => {
    const body = "<p>The boat came back to the quay.</p><p>Nobody was aboard that night.</p>";
    expect(found(body, { before: "came back to the quay.", after: "Nobody was aboard" })).toMatchObject({ text: "", after: "Nobody was aboard that night." });
    // the start of a page whose chapter before ended otherwise
    expect(found(body, { before: "some other end", after: "Nobody was aboard that night" })?.after).toBe("Nobody was aboard that night.");
    expect(found(body, { before: "some other end", after: "Nobody" })).toBeNull();
  });
});

describe("a place", () => {
  it("is still the note's when it reads the same; a bookmark, when one of its sides does", () => {
    const doc = page("<p>The lamp stood on the sill.</p>");
    const range = doc.createRange();
    const text = doc.querySelector("p")!.firstChild!;
    range.setStart(text, 4);
    range.setEnd(text, 8);
    expect(stillThere(range, { text: "Lamp", before: "", after: "" })).toBe(true);
    expect(stillThere(range, { text: "lamb", before: "", after: "" })).toBe(false);
    range.collapse(true);
    expect(stillThere(range, { text: "", before: "The ", after: "something else" })).toBe(true);
    expect(stillThere(range, { text: "", before: "A ", after: "something else" })).toBe(false);
  });
  it("says what is around it, forty characters at most, and how far in its page it is", () => {
    const doc = page(`<p>${"a".repeat(100)}</p><p>${"b".repeat(100)}</p>`);
    const range = doc.createRange();
    range.selectNodeContents(doc.querySelectorAll("p")[1]);
    range.collapse(true);
    expect(around(range)).toEqual({ before: "a".repeat(40), after: "b".repeat(40), part: expect.closeTo(0.5, 2) });
  });
  it("of a page with no text at all is known by nothing else", () => {
    expect(wordless({ text: "", before: " ", after: "" })).toBe(true);
    expect(wordless({ text: "", before: "", after: "word" })).toBe(false);
  });
});

describe("the parts of the book looked in", () => {
  it("are those near the note's, the nearest first, and at least the one on each side", () => {
    const starts = Array.from({ length: 11 }, (_, n) => n / 10);
    expect(partsNear(starts, 0.54)).toEqual([5, 4, 6]);
    expect(partsNear([0, 0.01, 0.02, 0.03, 0.5, 1], 0.015)).toEqual([1, 0, 2, 3]);
    expect(partsNear([0, 1], 0.4)).toEqual([0]);
    expect(partsNear([], 0.4)).toEqual([]);
  });
});
