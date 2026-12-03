import { describe, expect, it } from "vitest";
import { failures } from "./bookActions";
import type { Book } from "./types";

const book = (id: number, title: string) => ({ id, title }) as Book;
const gone = (title: string) => ({ code: "bookNotInLibrary", detail: title });

describe("what is said when books were not all changed", () => {
  it("gives a single book's own failure as it is", () => {
    const error = gone("Dune");
    expect(failures([{ book: book(1, "Dune"), error }], 1)).toBe(error);
  });

  it("names every book that failed, not the first only", () => {
    const said = failures(
      [
        { book: book(1, "Dune"), error: gone("Dune") },
        { book: book(2, "Emma"), error: gone("Emma") },
      ],
      5,
    ) as { code: string; detail: string };
    expect(said.code).toBe("booksFailed");
    expect(said.detail).toContain("“Dune”");
    expect(said.detail).toContain("“Emma”");
  });

  it("counts those past the tenth instead of naming them", () => {
    const failed = Array.from({ length: 13 }, (_, i) => ({ book: book(i, `Book ${i}`), error: gone(`Book ${i}`) }));
    const said = failures(failed, 20) as { detail: string };
    expect(said.detail).toContain("“Book 9”");
    expect(said.detail).not.toContain("“Book 10”");
    expect(said.detail).toContain("(+3)");
  });
});
