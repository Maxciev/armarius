// The lines the wall and the table draw (session 25): asked once while out, a screen's worth in
// one question, kept within a number written down, the newest kept; a changed book's line is the
// one its command gave back, with the readers the window already knew.
import { describe, expect, it } from "vitest";
import { LINES_KEPT, Lines } from "./lines";
import { madeUpBooks } from "./testing/backend";
import type { Book } from "./types";

const BOOKS = madeUpBooks(40);

/** Lines asked of a stand-in that answers when told, and what it was asked. */
function asking(kept?: number) {
  const asked: number[][] = [];
  const answers: ((books: Book[]) => void)[] = [];
  const refusals: ((error: unknown) => void)[] = [];
  const lines = new Lines((ids) => {
    asked.push(ids);
    return new Promise<Book[]>((resolve, reject) => {
      answers.push(resolve);
      refusals.push(reject);
    });
  }, kept);
  /** Answers the last question from the made-up books. */
  const answer = async () => {
    answers[answers.length - 1](BOOKS.filter((b) => asked[asked.length - 1].includes(b.id)));
    await Promise.resolve();
    await Promise.resolve();
  };
  return { lines, asked, answer, refusals };
}

const settle = () => new Promise((done) => setTimeout(done, 0));

describe("the lines kept", () => {
  it("keeps 2,000 lines, written down", () => {
    expect(LINES_KEPT).toBe(2000);
  });

  it("asks the lines wanted in one drawing together, and each once while it is out", async () => {
    const { lines, asked, answer } = asking();
    lines.need([1, 2, 3]);
    lines.need([2, 3, 4]);
    await settle();
    expect(asked).toEqual([[1, 2, 3, 4]]);
    lines.need([3, 4]);
    await settle();
    expect(asked).toHaveLength(1);
    await answer();
    expect(lines.get(4)?.title).toBe("Book 004");
    // (there now: not asked again)
    lines.need([1, 4]);
    await settle();
    expect(asked).toHaveLength(1);
  });

  it("keeps no more than its number, the lines wanted last before all", async () => {
    const { lines, answer } = asking(10);
    lines.need(
      BOOKS.slice(0, 10).map((b) => b.id),
      "wall",
    );
    await settle();
    await answer();
    expect(lines.size).toBe(10);
    // the reading tabs want book 1 still; the wall scrolls on to nine others
    lines.need([1], "tabs");
    lines.need(
      BOOKS.slice(20, 29).map((b) => b.id),
      "wall",
    );
    await settle();
    await answer();
    expect(lines.size).toBe(10);
    expect(lines.get(1)).toBeTruthy();
    expect(lines.get(2)).toBeUndefined();
    expect(BOOKS.slice(20, 29).every((b) => lines.get(b.id))).toBe(true);
    // what is wanted now is never let go: past the number, for as long as it is wanted
    lines.need(
      BOOKS.slice(29, 40).map((b) => b.id),
      "wall",
    );
    await settle();
    await answer();
    expect(lines.size).toBe(12);
  });

  it("takes a changed book's line from its command, with the readers it had", async () => {
    const { lines, asked } = asking();
    lines.need([5]);
    await settle();
    // (as library_lines answers: the book and the e-readers that held it)
    const line = { ...BOOKS[4], readers: ["kobo"] } as Book;
    lines.put([line]);
    lines.put([{ ...BOOKS[4], read: "read" }]);
    expect(lines.get(5)).toMatchObject({ read: "read", readers: ["kobo"] });
    expect(asked).toEqual([[5]]);
  });

  it("draws nothing for lines the index cannot give, and asks them again at the next drawing, not at once", async () => {
    const { lines, asked, refusals, answer } = asking();
    const drawn: number[] = [];
    lines.subscribe(() => drawn.push(lines.version()));
    lines.need([7, 8]);
    await settle();
    refusals[0]({ code: "indexBusy" });
    await settle();
    expect(lines.get(7)).toBeUndefined();
    // (no drawing for nothing come: the window does not ask again by itself)
    expect(drawn).toEqual([]);
    expect(asked).toHaveLength(1);
    lines.need([7, 8]);
    await settle();
    expect(asked).toEqual([
      [7, 8],
      [7, 8],
    ]);
    await answer();
    expect(lines.get(7)?.title).toBe("Book 007");
  });

  it("asks every line again when the library changes whole, and drops an answer from before", async () => {
    const { lines, asked, answer } = asking();
    lines.need([1, 2]);
    await settle();
    lines.clear();
    await answer();
    expect(lines.get(1)).toBeUndefined();
    lines.need([1, 2]);
    await settle();
    expect(asked).toEqual([
      [1, 2],
      [1, 2],
    ]);
  });
});
