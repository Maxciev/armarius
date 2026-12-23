// @vitest-environment jsdom
// The order of a saga (`src/order.ts`): what each list says of a book's place, reckoned on the
// order it puts the books in and not on its numbers, and the number the user types.
import { beforeAll, describe, expect, it } from "vitest";
import i18n from "i18next";
import "./i18n";
import { agreement, choiceAt, isToLookAt, orderLines, type OrderLine } from "./order";
import { EMPTY_CHOICE, type Decision, type ReviewBatch } from "./sorting";
import { madeUpBooks, madeUpOrder } from "./testing/backend";

const t = i18n.t.bind(i18n);
beforeAll(() => i18n.changeLanguage("en"));

const lines = (batch: ReviewBatch) => orderLines(t, batch, batch.order!);
/** The books that a list puts elsewhere, by their number. */
const elsewhere = (all: OrderLine[]) => all.filter((l) => agreement(l).elsewhere).map((l) => l.d.id);
const listed = (d: Decision, source: string) => d.places!.find((p) => p.source === source)!;

describe("what the lists say of an order", () => {
  it("agrees with a list that numbers other works too, and with one that numbers each sub-series", () => {
    const all = lines(madeUpOrder(madeUpBooks(12)));
    expect(all.map((l) => l.place)).toEqual([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
    // (ISFDB says 1 again for the 7th, the first of its part; Hardcover says 21 for it)
    expect(all[6].said.map((s) => [s.list.source, s.place, s.part, s.says])).toEqual([
      ["isfdb", 1, "Harpers", "same"],
      ["hardcover", 21, null, "same"],
      ["wikidata", null, null, "none"],
    ]);
    expect(elsewhere(all)).toEqual([]);
    expect(agreement(all[6])).toEqual({ same: 2, elsewhere: 0 });
  });

  it("names the one book a list moves, not those it passes over, and after which it has it", () => {
    const batch = madeUpOrder(madeUpBooks(12));
    const [, , third, , , , , , , tenth] = batch.batch.books;
    // the third put after the tenth, the tenth's own place unchanged
    listed(third, "hardcover").place = listed(tenth, "hardcover").place! + 1;
    const all = lines(batch);
    expect(elsewhere(all)).toEqual([3]);
    expect(all[2].said[1]).toMatchObject({ says: "elsewhere", after: "Book 010" });
    // and one put before all of them
    listed(tenth, "hardcover").place = 0;
    expect(lines(batch)[9].said[1]).toMatchObject({ says: "elsewhere", after: null });
  });

  it("does not hold the story's own order against the order of publication", () => {
    const batch = madeUpOrder(madeUpBooks(6));
    batch.order!.lists[1].numbers = "story";
    for (const d of batch.batch.books) listed(d, "hardcover").place = 7 - d.id;
    const all = lines(batch);
    expect(all[0].said[1].says).toBe("another");
    expect(elsewhere(all)).toEqual([]);
    // (an order that follows a list is compared with any)
    batch.order!.numbers = "listed";
    expect(elsewhere(lines(batch)).length).toBe(6);
  });

  it("counts both of two neighbours a list has the other way round", () => {
    const batch = madeUpOrder(madeUpBooks(8));
    const [, , third, fourth] = batch.batch.books;
    listed(third, "hardcover").place = 12;
    listed(fourth, "hardcover").place = 9;
    expect(elsewhere(lines(batch))).toEqual([3, 4]);
  });

  it("takes a list's word for no book when it numbers nothing, and says a book no list has", () => {
    const batch = madeUpOrder(madeUpBooks(4));
    batch.order!.lists[1].numbers = "none";
    batch.batch.books[1].places = [];
    const all = lines(batch);
    expect(all[0].said.map((s) => s.says)).toEqual(["same", "none", "none"]);
    expect(all[1].said).toEqual([]);
    expect(isToLookAt(all[1])).toBe(false);
  });
});

describe("the lines of an order", () => {
  it("follow the number the user types, those without one last, and say who shares one", () => {
    const batch = madeUpOrder(madeUpBooks(6));
    const [first, second] = batch.batch.books;
    batch.choices["1"] = choiceAt(batch.order!, first, EMPTY_CHOICE, 4.5);
    batch.choices["2"] = choiceAt(batch.order!, second, EMPTY_CHOICE, null);
    batch.choices["3"] = choiceAt(batch.order!, batch.batch.books[2], EMPTY_CHOICE, 6);
    const all = lines(batch);
    expect(all.map((l) => l.d.id)).toEqual([4, 1, 5, 3, 6, 2]);
    expect(all[1]).toMatchObject({ place: 4.5, typed: true, proposed: 1 });
    expect(all[3].beside).toEqual(["Book 006"]);
    // the first is now after the fourth: against the list of the whole; the one that numbers each
    // sub-series has nothing to say, the fourth being of the other
    expect(agreement(all[1])).toEqual({ same: 1, elsewhere: 1 });
    expect(batch.choices["1"].own).toEqual({ cycle: { name: "Pern", index: 4.5 } });
    // the number proposed typed again is no longer the user's; what else they typed stays
    const typed = { ...EMPTY_CHOICE, own: { cycle: { name: "Pern", index: 9 }, title: "Mine" } };
    expect(choiceAt(batch.order!, first, typed, 1).own).toEqual({ title: "Mine" });
  });

  it("say what each book has now: its number, its number when the saga was its series, another cycle", () => {
    const batch = madeUpOrder(madeUpBooks(4));
    const [a, b, c, d] = batch.batch.books;
    Object.assign(a.current, { cycle: "pern", cycleIndex: 7, series: "Dragonriders", seriesIndex: 1 });
    Object.assign(b.current, { series: "Pern", seriesIndex: 3 });
    Object.assign(c.current, { cycle: "Elsewhere", cycleIndex: 2, series: "Dragons", seriesIndex: 8 });
    Object.assign(d.current, { series: null, seriesIndex: null });
    const all = lines(batch);
    expect(all.map((l) => l.before)).toEqual([
      { place: 7, other: "" },
      { place: 3, other: "" },
      { place: null, other: "Elsewhere #2" },
      { place: null, other: "" },
    ]);
    // a series that is left for another is said; the saga itself, said by its number, is not
    expect(all.map((l) => [l.part, l.partBefore])).toEqual([
      ["Dragonriders #1", null],
      ["Dragonriders #2", null],
      ["Harpers #1", "Dragons #8"],
      ["Harpers #2", null],
    ]);
  });

  it("place a saga kept as the books' series, without a sub-series", () => {
    const batch = madeUpOrder(madeUpBooks(3));
    batch.order!.field = "series";
    batch.batch.books.forEach((d, n) => Object.assign(d.proposed, { series: "Pern", seriesIndex: 3 - n, cycle: null, cycleIndex: null }));
    const all = lines(batch);
    expect(all.map((l) => [l.d.id, l.place, l.part])).toEqual([
      [3, 1, ""],
      [2, 2, ""],
      [1, 3, ""],
    ]);
    expect(choiceAt(batch.order!, all[0].d, EMPTY_CHOICE, 8).own).toEqual({ series: { name: "Pern", index: 8 } });
  });

  it("leave out what the user left out, and what is no longer in the library: neither says anything of the others", () => {
    const batch = madeUpOrder(madeUpBooks(5));
    listed(batch.batch.books[1], "hardcover").place = 99;
    batch.choices["2"] = { ...EMPTY_CHOICE, status: "skipped" };
    batch.inLibrary = { "1": 1, "2": 2, "3": 3, "4": 4 };
    const all = lines(batch);
    expect(all.map((l) => [l.out, l.gone])).toEqual([
      [false, false],
      [true, false],
      [false, false],
      [false, false],
      [true, true],
    ]);
    expect(elsewhere(all)).toEqual([]);
    expect(all[1].said).toEqual([]);
  });
});
