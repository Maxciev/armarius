// @vitest-environment jsdom
// The stand-ins answer the questions of version 0.7 as the index does. `testing/questions.json`
// holds questions and the index's answers to them, written by the Rust side's test
// (`the_stand_ins_are_given_the_index_answers` in `src-tauri/src/folder/find.rs`), which checks the
// index against the same file: one list of questions and answers, checked on both sides.

import { afterEach, describe, expect, it } from "vitest";
import { clearMocks } from "@tauri-apps/api/mocks";
import { invoke } from "@tauri-apps/api/core";
import made from "./testing/questions.json";
import { Backend } from "./testing/backend";
import {
  askedBytes,
  askLocally,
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
import { findLocally } from "./finding";
import { sortBooks, type SortKey } from "./library";
import { sortForTable, type TableColumn } from "./table";
import type { Book } from "./types";
import type { KnownReader } from "./readers";

const books = made.books as unknown as Book[];
const readers = made.readers as unknown as KnownReader[];
const asked = made.asked as unknown as { question: Question; ids: number[] }[];
const series = made.series as unknown as { question: GroupQuestion; answer: Listed<SeriesLine> }[];
const authors = made.authors as unknown as { question: GroupQuestion; answer: Listed<AuthorLine> }[];
const lines = made.lines as unknown as { ids: number[]; lines: Line[] }[];

afterEach(() => clearMocks());

describe("the stand-ins answer as the index", () => {
  it("has questions of every kind to answer", () => {
    expect(books.length).toBe(11);
    expect(asked.length).toBeGreaterThan(70);
    expect(series.length).toBe(22);
    expect(authors.length).toBe(22);
    expect(lines.length).toBe(3);
  });

  it("the books of a list, in order", () => {
    for (const { question, ids } of asked) {
      expect({ question, ids: askLocally(books, readers, question, made.now).ids }).toEqual({ question, ids });
    }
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

  it("refuses a layout it does not know", () => {
    const bytes = askedBytes({ ids: [1], ranked: false, corrected: [] });
    new DataView(bytes).setUint32(0, 2, true);
    expect(() => readAsked(bytes)).toThrow(/layout 2/);
  });
});

describe("the index's orders against the window's today", () => {
  // the same books, found by the plain search, then ordered as the window's pages order them
  // (`sortBooks` for the wall, `sortForTable` for the table) and as the index does: where they
  // differ, it is in what breaks a tie (see the journal, "Columns and a key of order")
  const ids = (list: Book[]) => list.map((b) => b.id);
  const byIndex = (order: Question["order"], descending: boolean) => askLocally(books, readers, { query: "", filters: {}, order, descending, relevance: false }).ids;

  it("the wall's orders are the index's", () => {
    const wall: [SortKey, Question["order"], boolean][] = [
      ["added", "added", true],
      ["title", "title", false],
      ["author", "author", false],
      ["pubdate", "published", false],
    ];
    for (const [key, order, descending] of wall) expect([key, byIndex(order, descending)]).toEqual([key, ids(sortBooks(books, key))]);
  });

  it("the table's orders are the index's, but for the ties listed", () => {
    const table: [TableColumn, Question["order"]][] = [
      ["title", "title"],
      ["authors", "author"],
      ["published", "published"],
      ["added", "added"],
      ["series", "series"],
      ["cycle", "cycle"],
      ["rating", "rating"],
    ];
    const differ: string[] = [];
    for (const [column, order] of table) {
      for (const descending of [false, true]) {
        const window = ids(sortForTable(books, { column, descending }, "en"));
        if (JSON.stringify(window) !== JSON.stringify(byIndex(order, descending))) differ.push(`${column}${descending ? " down" : ""}`);
      }
    }
    // the table ties "added" by title (the index by number, newest first as the wall), and puts a
    // cycle's books with no number last (the index first)
    expect(differ).toEqual(["added", "added down", "cycle", "cycle down"]);
    // and the books are the same
    for (const [column, order] of table) expect([...byIndex(order, false)].sort()).toEqual(ids(sortForTable(books, { column, descending: false }, "en")).sort());
    expect(findLocally(books, "", {}).length).toBe(books.length);
  });
});
