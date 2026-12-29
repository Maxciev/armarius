// @vitest-environment jsdom
// The stand-ins answer the questions of version 0.7 as the index does. `testing/questions.json`
// holds questions and the index's answers to them, written by the Rust side's test
// (`the_stand_ins_are_given_the_index_answers` in `src-tauri/src/folder/find.rs`), which checks the
// index against the same file: one list of questions and answers, checked on both sides.

import { afterEach, describe, expect, it } from "vitest";
import { clearMocks } from "@tauri-apps/api/mocks";
import { invoke } from "@tauri-apps/api/core";
import made from "./testing/questions.json";
import { Backend, BY_MAIL } from "./testing/backend";
import {
  askedBytes,
  askLocally,
  groupedBytes,
  groupsLocally,
  readGrouped,
  type Grouped,
  type Grouping,
  ORDERS,
  authorsLocally,
  linesLocally,
  readAsked,
  seriesLocally,
  type AuthorLine,
  type GroupQuestion,
  type Line,
  type Listed,
  type Question,
  type SeriesLine,
} from "./questions";
import { TABLE_COLUMNS, TABLE_ORDERS } from "./table";
import type { Book } from "./types";
import type { KnownReader } from "./readers";

const books = made.books as unknown as Book[];
const readers = made.readers as unknown as KnownReader[];
const asked = made.asked as unknown as { question: Question; ids: number[] }[];
const series = made.series as unknown as { question: GroupQuestion; answer: Listed<SeriesLine> }[];
const authors = made.authors as unknown as { question: GroupQuestion; answer: Listed<AuthorLine> }[];
const lines = made.lines as unknown as { ids: number[]; lines: Line[] }[];
const grouped = made.grouped as unknown as { question: Question; by: Grouping; answer: Grouped }[];

afterEach(() => clearMocks());

describe("the stand-ins answer as the index", () => {
  it("has questions of every kind to answer", () => {
    expect(books.length).toBe(14);
    // (three of them in a series without a number there)
    expect(books.filter((b) => b.series && b.seriesIndex === null).length).toBe(3);
    expect(asked.length).toBeGreaterThan(70);
    expect(series.length).toBe(28);
    expect(authors.length).toBe(28);
    expect(lines.length).toBe(3);
    expect(grouped.length).toBe(20);
  });

  // (the Rust side's own answer: a Kindle written to by mail, and a reader that has no address)
  it("a reader has every field the window reads, and takes by mail what the stand-ins say", () => {
    const [kindle, kobo] = ["kindle", "kobo"].map((key) => readers.find((r) => r.key === key));
    expect(kindle).toMatchObject({ address: "someone@kindle.com", mailFormats: BY_MAIL });
    expect(kobo).toMatchObject({ address: null, mailFormats: [] });
    for (const reader of readers) expect(Object.keys(reader).sort()).toEqual(["address", "books", "color", "key", "mailFormats", "name", "owner", "profile", "seenAt", "sync"]);
  });

  it("the books of a list, in order", () => {
    for (const { question, ids } of asked) {
      expect({ question, ids: askLocally(books, readers, question, made.now).ids }).toEqual({ question, ids });
    }
  });

  it("the wall grouped", () => {
    for (const { question, by, answer } of grouped) expect({ question, by, answer: groupsLocally(books, readers, question, by, made.now) }).toEqual({ question, by, answer });
  });

  it("the lines of some books", () => {
    for (const { ids, lines: expected } of lines) expect(linesLocally(books, readers, ids)).toEqual(expected);
  });

  it("the series and the authors", () => {
    // (a series found by a summary: the index reads summaries, the plain search does not)
    for (const { question, answer } of series.filter((s) => s.question.query !== "j tag:fantasy")) expect({ question, answer: seriesLocally(books, question, made.now) }).toEqual({ question, answer });
    for (const { question, answer } of authors) expect({ question, answer: authorsLocally(books, question, made.now) }).toEqual({ question, answer });
  });

  it("through the test stand-in, as the window asks", async () => {
    const backend = new Backend(books);
    backend.readers = readers;
    backend.install();
    const { question, ids } = asked.find((a) => a.question.query === "pratchett" && a.question.order === "author" && a.question.descending)!;
    const bytes = await invoke<ArrayBuffer>("library_ask", { question });
    expect(bytes).toBeInstanceOf(ArrayBuffer);
    expect(readAsked(bytes)).toEqual({ ids, ranked: false, corrected: [] });
    expect(await invoke("library_lines", { ids: lines[1].ids })).toEqual(lines[1].lines);
    expect(await invoke("library_series", { question: series[1].question })).toEqual(series[1].answer);
    expect(await invoke("library_authors", { question: authors[3].question })).toEqual(authors[3].answer);
    expect(backend.asked("library_ask")).toEqual([{ question }]);
  });
});

describe("the answer's bytes", () => {
  it("reads what the Rust side sends", () => {
    // `the_answer_is_sent_as_bytes` in find.rs: 7, 70,000 and 1, in order of relevance
    const sent = new Uint8Array([1, 0, 0, 0, 3, 0, 0, 0, 1, 0, 0, 0, 7, 0, 0, 0, 112, 17, 1, 0, 1, 0, 0, 0]);
    expect(readAsked(sent.buffer)).toEqual({ ids: [7, 70_000, 1], ranked: true, corrected: [] });
    const corrected = new TextEncoder().encode(`[{"typed":"dnue","used":["dune"]}]`);
    const withWords = new Uint8Array(16 + corrected.length);
    withWords.set([1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0]);
    withWords.set(corrected, 16);
    expect(readAsked(withWords.buffer)).toEqual({ ids: [2], ranked: false, corrected: [{ typed: "dnue", used: ["dune"] }] });
  });

  it("is made again as it was read", () => {
    for (const answer of [
      { ids: [], ranked: false, corrected: [] },
      { ids: [3, 1, 2], ranked: true, corrected: [] },
      { ids: Array.from({ length: 100_000 }, (_, n) => n + 1), ranked: false, corrected: [{ typed: "édith", used: ["edith", "editha"] }] },
    ]) {
      const bytes = askedBytes(answer);
      expect(readAsked(bytes)).toEqual(answer);
    }
    expect(askedBytes({ ids: Array.from({ length: 100_000 }, (_, n) => n + 1), ranked: false, corrected: [] }).byteLength).toBe(400_012);
  });

  it("reads the wall grouped as it was made", () => {
    for (const { answer } of grouped) expect(readGrouped(groupedBytes(answer))).toEqual(answer);
    const many: Grouped = {
      groups: [
        { name: "A", count: 2 },
        { name: null, count: 1 },
      ],
      ids: [5, 70_000, 5],
      books: 2,
      ranked: true,
      corrected: [{ typed: "x", used: ["y"] }],
    };
    expect(readGrouped(groupedBytes(many))).toEqual(many);
  });

  it("refuses a layout it does not know", () => {
    const bytes = askedBytes({ ids: [1], ranked: false, corrected: [] });
    new DataView(bytes).setUint32(0, 2, true);
    expect(() => readAsked(bytes)).toThrow(/layout 2/);
  });
});

describe("the index's orders", () => {
  it("orders every column of the table: the window orders nothing itself (session 26)", () => {
    for (const column of TABLE_COLUMNS) expect([column, ORDERS.includes(TABLE_ORDERS[column])]).toEqual([column, true]);
    // and the shelves' and a series' own orders
    for (const order of ["reading", "cycleIndex", "series"] as const) expect(ORDERS).toContain(order);
  });
});
