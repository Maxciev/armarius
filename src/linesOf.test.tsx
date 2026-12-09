// @vitest-environment jsdom
// What holds the reading tabs is the whole window: it is drawn again when a tab's line comes or
// changes, not at each line the wall asks while it scrolls (session 25).
import "./testing/window";
import { describe, expect, it } from "vitest";
import { act, renderHook } from "@testing-library/react";
import { Lines, useLinesOf } from "./lines";
import { madeUpBooks } from "./testing/backend";
import type { Book } from "./types";

const BOOKS = madeUpBooks(40);
const TABS = [3, 7];

describe("the lines of some books", () => {
  it("draw again for their own lines, not for others", async () => {
    const lines = new Lines(async (ids) => BOOKS.filter((b) => ids.includes(b.id)));
    let drawn = 0;
    const { result } = renderHook(() => {
      drawn += 1;
      return useLinesOf(lines, TABS);
    });
    await act(async () => lines.need(TABS, "tabs"));
    expect([...result.current.keys()]).toEqual(TABS);
    const after = drawn;
    // the wall asks twenty lines, and one of them changes
    await act(async () =>
      lines.need(
        BOOKS.slice(10, 30).map((b) => b.id),
        "wall",
      ),
    );
    await act(async () => lines.put([{ ...BOOKS[12], read: "read" } as Book]));
    expect(drawn).toBe(after);
    // a tab's book marked read: drawn again, with its new line
    await act(async () => lines.put([{ ...BOOKS[2], read: "read" } as Book]));
    expect(drawn).toBe(after + 1);
    expect(result.current.get(3)?.read).toBe("read");
  });
});
