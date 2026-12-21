// The words of every language (session 62): what the run looks for in the files, and how it says
// what it found. What it looks for in a page needs one drawn: the run itself is given made-up
// faults first, and stops when it misses one (`madeUpFaults`).
import { describe, expect, it } from "vitest";
import { englishLeft, flat, gathered, madeUpFaults, pieces, reported, sameAsEnglish } from "./words.mjs";

const en = {
  nav: { home: "Home", reader: "Kindle" },
  said: { removed: "{{count}} books removed from <b>{{name}}</b> for good" },
  books_one: "{{count}} book",
  books_other: "{{count}} books",
};

describe("the strings of a language", () => {
  it("are read by their key", () => {
    expect(flat(en).map(([key]) => key)).toEqual(["nav.home", "nav.reader", "said.removed", "books_one", "books_other"]);
  });

  it("are cut into what is drawn as it is written", () => {
    expect(pieces(en.said.removed)).toEqual(["books removed from", "for good"]);
    expect(pieces("{{a}} · {{b}}")).toEqual([]);
  });
});

describe("what is left in English", () => {
  it("is looked for in the pieces another language says otherwise", () => {
    const de = { nav: { home: "Start", reader: "Kindle" }, said: { removed: "{{count}} Bücher aus <b>{{name}}</b> entfernt" }, books_one: "{{count}} Buch", books_other: "{{count}} Bücher" };
    const left = englishLeft(en, de);
    expect(left.within).toEqual(["books removed from"]);
    // ("Kindle" is said the same: it is not English left)
    expect(left.whole).toEqual(["Home", "for good", "book", "books"]);
  });

  it("does not count a word the language uses itself", () => {
    const it_ = { nav: { home: "Home", reader: "Kindle" }, said: { removed: "rimossi" }, books_one: "libro", books_other: "libri" };
    expect(englishLeft(en, it_).whole).not.toContain("Home");
    expect(sameAsEnglish(en, it_)).toEqual([
      ["nav.home", "Home"],
      ["nav.reader", "Kindle"],
    ]);
  });

  it("takes the form of many for a form a language does not have", () => {
    const ja = { nav: { home: "ホーム", reader: "Kindle" }, said: { removed: "削除" }, books_other: "{{count}}冊" };
    expect(englishLeft(en, ja).whole).toContain("book");
  });
});

describe("the report", () => {
  const found = { kind: "cut", text: "Bibliothek", where: "button.primary", detail: "9 px", lang: "de" };

  it("says once what shows in several states and at both sizes", () => {
    const lines = gathered([
      { ...found, size: "1280x820", state: "wall" },
      { ...found, size: "900x600", state: "wall" },
      { ...found, size: "900x600", state: "table" },
      { ...found, lang: "fr", size: "900x600", state: "table" },
    ]);
    expect(lines).toHaveLength(2);
    expect(lines[0]).toMatchObject({ sizes: ["1280x820", "900x600"], states: ["wall", "table"] });
  });

  it("says that nothing is listed, and what was never seen", () => {
    const run = {
      langs: ["en", "de"],
      sizes: [
        [1280, 820],
        [900, 600],
      ],
      states: 3,
      seconds: 4,
      never: [["nav.home", "Home"]],
      lost: [],
      errors: [],
      said: 0,
    };
    expect(reported([], run)).toContain("Listed: nothing.");
    expect(reported([], run)).toContain("- nav.home: Home");
    expect(reported(gathered([{ ...found, size: "900x600", state: "wall" }]), run)).toContain("Listed: 1 (cut 1).");
  });
});

it("is given a made-up fault of each kind before it looks", () => {
  expect([...new Set(madeUpFaults.map((f) => f.kind))].sort()).toEqual(["bare", "cut", "english", "letters", "out", "over", "shortened", "side", "sideways", "split"]);
});
