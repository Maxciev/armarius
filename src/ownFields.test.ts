// @vitest-environment jsdom
// Fields of one's own (docs/OWN-FIELDS.md, session OF2), away from what draws them: what is typed
// in each kind and what it says, the filters and the search by a field, the order by one, the
// table's columns opened to them, and what the window keeps of a library it does not show.
import { afterEach, describe, expect, it } from "vitest";
import { NO_CHANGE, applied, unchanged } from "./editBooks";
import { filterCount, findLocally, tidy } from "./finding";
import { layoutSaid } from "./layoutWords";
import "./i18n";
import i18n from "i18next";
import {
  askedAs,
  draftedChanges,
  draftsOf,
  fieldText,
  filterSaid,
  isFieldColumn,
  manyChanges,
  nameAsked,
  tellFields,
  typedOf,
  valueTyped,
  withFieldFilter,
  withValues,
  type Field,
  type FieldKind,
  type FieldValues,
} from "./ownFields";
import { ownAnswers } from "./ownFieldsLocally";
import { askLocally } from "./questions";
import { TABLE_COLUMNS, fitting, libraryTable, orderOfColumn, type TableColumn } from "./table";
import { madeUpBooks } from "./testing/backend";
import { layoutFields, layoutGiven, layoutSchema, layoutValues, schemaOf, windowSettings } from "./windowSettings";

const field = (n: number, name: string, kind: FieldKind, more: Partial<Field> = {}): Field => ({ id: `f-0000000${n}`, name, kind, ...more });
const BOUGHT = field(1, "Bought at", "text");
const PAGES = field(2, "Pages", "number");
const ON = field(3, "Bought on", "date");
const LENT = field(4, "Lent", "yesNo");
const MOODS = field(5, "Moods", "list");
const SHELF = field(6, "Kept in", "choice", { choices: ["Hall", "Attic"] });
const ALL = [BOUGHT, PAGES, ON, LENT, MOODS, SHELF];
const words = { yes: "Yes", no: "No", language: "en" };

afterEach(() => {
  tellFields(undefined);
  localStorage.clear();
});

describe("what is typed", () => {
  it("becomes a value of the field's kind, nothing when emptied, and is refused when it is not one", () => {
    expect(valueTyped("text", "  Paris ")).toBe("Paris");
    expect(valueTyped("text", "x".repeat(2001))).toBeUndefined();
    expect(["320", "3,5", "1 200", "many"].map((typed) => valueTyped("number", typed))).toEqual([320, 3.5, 1200, undefined]);
    // (fifteen digits are kept: a library card's number is refused rather than changed)
    expect(["123456789012345", "1234567890123456", "0.12345678901234567"].map((typed) => valueTyped("number", typed))).toEqual([123456789012345, undefined, 0.123456789012346]);
    expect(["2026-11-05", "2026-02-30", "yesterday"].map((typed) => valueTyped("date", typed))).toEqual(["2026-11-05", undefined, undefined]);
    expect(["yes", "no", ""].map((typed) => valueTyped("yesNo", typed))).toEqual([true, false, null]);
    expect(valueTyped("list", "calm, , funny,calm、sad")).toEqual(["calm", "funny", "sad"]);
    expect(valueTyped("list", Array.from({ length: 51 }, (_, n) => n).join())).toBeUndefined();
    for (const { kind } of ALL) expect([kind, valueTyped(kind, "  ")]).toEqual([kind, null]);
  });

  it("comes back in the box as it was, and a box left alone sends nothing", () => {
    const values: FieldValues = { [BOUGHT.id]: "Paris", [PAGES.id]: 3.5, [ON.id]: "2026-11-05", [LENT.id]: false, [MOODS.id]: ["calm", "funny"], [SHELF.id]: "Hall" };
    for (const { id, kind } of ALL) expect(valueTyped(kind, typedOf(kind, values[id]))).toEqual(values[id]);
    const drafts = draftsOf(ALL, values);
    expect(draftedChanges(ALL, values, drafts)).toEqual({});
    expect(draftedChanges(ALL, values, { ...drafts, [PAGES.id]: "320", [BOUGHT.id]: "" })).toEqual({ [PAGES.id]: 320, [BOUGHT.id]: null });
    // several books: what is not named is left alone, what is empty is emptied
    expect(manyChanges(ALL, { [LENT.id]: "yes", [MOODS.id]: "" })).toEqual({ [LENT.id]: true, [MOODS.id]: null });
  });

  it("is written on a book as the Rust side writes it, and a book that has it already is not written", () => {
    const [book] = madeUpBooks(1);
    const change = { ...NO_CHANGE, fields: { [BOUGHT.id]: "Paris" } };
    const written = applied(book, change, 0);
    expect(written.fields).toEqual({ [BOUGHT.id]: "Paris" });
    expect([unchanged(book, change, 0), unchanged(written, change, 0)]).toEqual([false, true]);
    expect(withValues(written.fields, { [BOUGHT.id]: null })).toBeUndefined();
  });
});

describe("what a field says", () => {
  it("is in the language shown", () => {
    expect(fieldText(PAGES, 1200.5, { ...words, language: "de" })).toBe("1200,5");
    expect(fieldText(ON, "2026-11-05", words)).toBe("Nov 5, 2026");
    expect(fieldText(ON, "2026-11-05", { ...words, language: "fr" })).toBe("5 nov. 2026");
    expect(fieldText(LENT, false, words)).toBe("No");
    expect(fieldText(MOODS, ["calm", "sad"], words)).toBe("calm, sad");
    expect(fieldText({ kind: "number", stars: true }, 4, words)).toBe("★★★★");
    expect(fieldText(BOUGHT, undefined, words)).toBe("");
    // a value of another kind (a card written by hand) is not shown as if it were one
    expect(fieldText(PAGES, "many", words)).toBe("");
  });
});

describe("asked", () => {
  const values: (FieldValues | undefined)[] = [
    { [BOUGHT.id]: "Paris, Gibert", [PAGES.id]: 320, [ON.id]: "2026-11-05", [LENT.id]: true, [MOODS.id]: ["calm", "funny"], [SHELF.id]: "Hall" },
    { [BOUGHT.id]: "Lyon", [PAGES.id]: 90, [ON.id]: "2025-01-31", [LENT.id]: false, [MOODS.id]: ["sad"], [SHELF.id]: "Attic" },
    undefined,
  ];
  const books = madeUpBooks(3).map((book, n) => (values[n] ? { ...book, fields: values[n] } : book));
  const own = ownAnswers(ALL);
  const now = Date.parse("2026-12-28T12:00:00Z");
  const found = (query: string, filters = {}) => findLocally(books, query, filters, [], now, own).sort();

  it("by a filter of each kind", () => {
    const by = (id: string, filter: object) => found("", { fields: { [id]: filter } });
    expect(by(BOUGHT.id, { is: ["Lyon"] })).toEqual([2]);
    expect(by(MOODS.id, { is: ["funny", "sad"] })).toEqual([1, 2]);
    expect(by(SHELF.id, { is: ["Hall"] })).toEqual([1]);
    expect(by(PAGES.id, { from: 90, to: 320 })).toEqual([1, 2]);
    expect(by(PAGES.id, { from: 91 })).toEqual([1]);
    expect(by(ON.id, { to: "2025-12-31" })).toEqual([2]);
    expect(by(LENT.id, { yes: true })).toEqual([1]);
    expect(by(LENT.id, { yes: false })).toEqual([2]);
    expect(by(LENT.id, { filled: false })).toEqual([3]);
    // a field the library does not have finds nothing: it is not left out as if nothing were asked
    expect(by("f-99999999", { filled: true })).toEqual([]);
  });

  it("by its name in the search box, with a # before a name that is one of Armarius's words", () => {
    expect(askedAs(BOUGHT)).toBe("boughtat");
    expect(askedAs({ name: "Âge" })).toBe("age");
    expect(askedAs({ name: "Title" })).toBe("#title");
    expect(found("boughtat:paris")).toEqual([1]);
    expect(found("pages:>300")).toEqual([1]);
    expect(found("lent:yes")).toEqual([1]);
    expect(found("boughton:2025")).toEqual([2]);
    expect(found("lyon")).toEqual([2]);
    expect(nameAsked("Bought at")).toBe(nameAsked("bought AT "));
  });

  it("an empty filter is no filter, and two said in another order are the same search", () => {
    expect(tidy({ fields: { [BOUGHT.id]: { is: [] }, [PAGES.id]: {} } })).toEqual({});
    const a = withFieldFilter(withFieldFilter(undefined, PAGES.id, { from: 3 }), BOUGHT.id, { is: ["Lyon"] });
    const b = withFieldFilter(withFieldFilter(undefined, BOUGHT.id, { is: ["Lyon"] }), PAGES.id, { from: 3 });
    expect(JSON.stringify(a)).toBe(JSON.stringify(b));
    expect(filterCount({ fields: a })).toBe(2);
    expect(withFieldFilter(a, PAGES.id, undefined)).toEqual({ [BOUGHT.id]: { is: ["Lyon"] } });
  });

  it("each filter is said, and taken away one value at a time", () => {
    const all = { ...words, filled: "Filled in", notFilled: "Empty" };
    expect(filterSaid(BOUGHT, { is: ["Lyon", "Paris"] }, all)).toEqual([
      { said: "Bought at: Lyon", without: { is: ["Paris"] } },
      { said: "Bought at: Paris", without: { is: ["Lyon"] } },
    ]);
    const said = (one: Field, filter: Parameters<typeof filterSaid>[1]) => filterSaid(one, filter, all).map((s) => s.said);
    expect(said(PAGES, { from: 90, to: 320 })).toEqual(["Pages: 90 – 320"]);
    expect(said(ON, { from: "2026-01-01" })).toEqual(["Bought on: ≥ Jan 1, 2026"]);
    expect(said(LENT, { yes: false })).toEqual(["Lent: No"]);
    expect(said(SHELF, { filled: false })).toEqual(["Kept in: Empty"]);
    // the colon as the language writes it: a space before it in French, a wide one in Chinese
    expect(filterSaid(SHELF, { is: ["Attic"] }, { ...all, language: "fr" })[0].said).toBe("Kept in\u00a0: Attic");
    expect(filterSaid(SHELF, { is: ["Attic"] }, { ...all, language: "zh-Hans" })[0].said).toBe("Kept in：Attic");
  });

  it("orders the books, those not filled last both ways", () => {
    const order = (one: Field, descending: boolean) => askLocally(books, [], { query: "", filters: {}, order: `field:${one.id}`, descending, relevance: false, language: "en" }, undefined, own).ids;
    expect([order(PAGES, false), order(PAGES, true)]).toEqual([
      [2, 1, 3],
      [1, 2, 3],
    ]);
    expect([order(BOUGHT, false), order(ON, true)]).toEqual([
      [2, 1, 3],
      [1, 2, 3],
    ]);
  });
});

describe("the table's columns", () => {
  const PLACE: TableColumn = `field:${BOUGHT.id}`;
  it("are Armarius's, then the fields; one leaves a narrow table after those every library has", () => {
    const set = libraryTable([BOUGHT, PAGES]);
    expect(set.all).toEqual([...TABLE_COLUMNS, PLACE, `field:${PAGES.id}`]);
    expect(Object.keys(set.room).sort()).toEqual([...set.all].sort());
    const chosen: TableColumn[] = ["title", "authors", "series", "published", PLACE];
    expect(fitting(chosen, 2000, set)).toEqual(chosen);
    // the date of publication goes first, then the field, then the series
    const widths = [600, 500, 400, 300, 250].map((width) => fitting(chosen, width, set));
    for (const shown of widths) {
      if (shown.includes("published")) expect(shown).toContain(PLACE);
      if (shown.includes(PLACE)) expect(shown).toContain("series");
    }
    expect(fitting(chosen, 250, set)).toEqual(["title", "authors"]);
    expect(orderOfColumn(PLACE)).toBe(PLACE);
    expect(isFieldColumn("field:pages")).toBe(false);
  });

  it("a field's column is kept in the window's settings whichever library is open, and said to an assistant only with its own", () => {
    localStorage.setItem("armarius.table.columns", JSON.stringify([PLACE, "title", "field:nonsense", "gone", PLACE]));
    localStorage.setItem("armarius.table.widths", JSON.stringify({ title: 300, [PLACE]: 210 }));
    localStorage.setItem("armarius.library.order", JSON.stringify({ order: PLACE, descending: false }));
    expect(windowSettings()).toMatchObject({ columns: ["title", PLACE], widths: { title: 300, [PLACE]: 210 }, order: PLACE });
    // another library, or a field removed: neither said nor taken
    tellFields([PAGES]);
    expect(layoutValues()).toMatchObject({ columns: ["title"], widths: { title: 300 }, order: "added" });
    expect(layoutGiven({ columns: ["title", PLACE], order: PLACE, widths: { [PLACE]: 200 } }).problems.map((p) => p.key)).toEqual(["columns", "order", "widths"]);
    // its own library: said, with the name the user gave it
    tellFields([BOUGHT]);
    expect(layoutValues()).toMatchObject({ columns: ["title", PLACE], order: PLACE });
    expect(layoutGiven(layoutValues())).toEqual({ values: layoutValues(), problems: [] });
    const { properties } = layoutSchema() as { properties: { columns: { items: { enum: string[] }; description: string } } };
    expect(properties.columns.items.enum).toContain(PLACE);
    // the name is somebody's word: given apart, never among Armarius's own
    expect(layoutFields()).toEqual([{ column: PLACE, name: "Bought at", kind: "text" }]);
    expect(properties.columns.description).toContain("`fields` says their names");
    expect(JSON.stringify([layoutSchema(), layoutGiven({ order: "nothing" }).problems])).not.toContain("Bought at");
    expect((schemaOf("order") as { enum: string[] }).enum).toContain(PLACE);
    localStorage.setItem("armarius.table.columns", JSON.stringify(["title"]));
    expect(layoutSaid(i18n.t.bind(i18n), "en", { columns: ["title", PLACE] })).toEqual(["Columns: + Bought at"]);
  });
});
