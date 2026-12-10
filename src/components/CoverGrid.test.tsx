// @vitest-environment jsdom
// The wall of covers: it draws the rows that can be seen, keeps one cover for Tab whatever is
// scrolled, and choosing a book draws again only the covers whose choice changed (session 7:
// a cover is memoized, and the wall's handlers stay the same object). Since session 25 it holds the
// books' numbers and asks their lines as they come into view: a line not come yet is a place.
import "../testing/window";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useRef, useState } from "react";
import { mockConvertFileSrc } from "@tauri-apps/api/mocks";
import { CoverGrid } from "./CoverGrid";
import { NOTHING, type Selection } from "../selection";
import { heldLines, Lines, type LineSource } from "../lines";
import { madeUpBooks } from "../testing/backend";
import type { Book, LibraryView } from "../types";

// Which covers are drawn: each drawing of a cover asks its book's cycle once (`BookCard`).
const drawings = vi.hoisted(() => ({ books: [] as number[] }));
vi.mock("../library", async (original) => {
  const real = await original<typeof import("../library")>();
  return {
    ...real,
    cycleOf: (...args: Parameters<typeof real.cycleOf>) => {
      drawings.books.push(args[0].id);
      return real.cycleOf(...args);
    },
  };
});

const BOOKS = madeUpBooks(600);
const LIB: LibraryView = { folder: "D:/Books", folderReachable: true, importedAt: 1, thumbsDir: "D:/Data/thumbs", books: BOOKS.length, loadMs: 1 };

const IDS = BOOKS.map((b) => b.id);
const HELD = heldLines(BOOKS);

function Wall({ opened = [] as number[], lines = HELD as LineSource }) {
  const scrollRef = useRef<HTMLElement>(null);
  const [selection, setSelection] = useState<Selection>(NOTHING);
  return (
    <main ref={scrollRef}>
      <CoverGrid lib={LIB} ids={IDS} lines={lines} scrollRef={scrollRef} onOpen={(book) => opened.push(book.id)} selection={selection} onSelection={setSelection} />
    </main>
  );
}

function covers(): HTMLElement[] {
  return [...document.querySelectorAll<HTMLElement>(".book-card")];
}

describe("the wall of covers", () => {
  // (a cover's thumbnail is a file of the data folder, given to the page by Tauri)
  beforeEach(() => mockConvertFileSrc("windows"));

  it("draws the rows that can be seen, not every book", () => {
    render(<Wall />);
    expect(covers().length).toBeGreaterThan(0);
    expect(covers().length).toBeLessThan(100);
  });

  it("keeps one cover for Tab when the book the keyboard is on is scrolled away", async () => {
    // (the audit, "Everyday gestures": no cover could be reached by Tab once that book was scrolled out)
    const user = userEvent.setup();
    const { container } = render(<Wall />);
    await user.tab();
    await user.keyboard("{Control>}{End}{/Control}");
    await vi.waitFor(() => expect(document.activeElement?.textContent).toMatch(/Book 600/));
    await act(async () => {
      container.querySelector("main")!.scrollTop = 0;
    });
    await vi.waitFor(() => expect(screen.getByText("Book 001")).toBeTruthy());
    expect(covers().filter((cover) => cover.tabIndex === 0)).toHaveLength(1);
  });

  it("chooses with Ctrl, the round mark or the space bar, and opens with a plain click", async () => {
    const opened: number[] = [];
    const user = userEvent.setup();
    render(<Wall opened={opened} />);
    const [first, second, third] = covers();
    await user.keyboard("{Control>}");
    await user.click(first);
    await user.keyboard("{/Control}");
    await user.click(second.querySelector<HTMLElement>("[data-pick]")!);
    third.focus();
    await user.keyboard(" ");
    expect(covers().filter((cover) => cover.dataset.chosen).length).toBe(3);
    expect(opened).toEqual([]);
    await user.click(covers()[4]);
    expect(opened).toEqual([Number(covers()[4].dataset.book)]);
  });

  it("choosing a book draws again that cover, and the one Tab left, alone", async () => {
    const user = userEvent.setup();
    render(<Wall />);
    const [first, , third] = covers();
    expect(covers().length).toBeGreaterThan(10);
    drawings.books = [];
    await user.keyboard("{Control>}");
    await user.click(third);
    await user.keyboard("{/Control}");
    expect(third.dataset.chosen).toBe("true");
    // (the audit, "Everyday gestures": choosing one book drew every cover shown again, at each frame of scrolling too)
    expect(new Set(drawings.books)).toEqual(new Set([Number(third.dataset.book), Number(first.dataset.book)]));
  });

  it("draws a place for a line not come yet, then its cover, and asks only the lines near the screen", async () => {
    const asked: number[][] = [];
    let answer: (books: Book[]) => void = () => {};
    const lines = new Lines((ids) => {
      asked.push(ids);
      return new Promise<Book[]>((resolve) => (answer = resolve));
    });
    render(<Wall lines={lines} />);
    // (the scroll never waits for a line: the place is there at once, a cover's size)
    await vi.waitFor(() => expect(asked.length).toBe(1));
    const places = document.querySelectorAll(".book-place");
    expect(places.length).toBeGreaterThan(0);
    expect(covers()).toHaveLength(0);
    // the lines drawn and a screen ahead, not the 600 books of the list
    expect(asked[0].length).toBeGreaterThanOrEqual(places.length);
    expect(asked[0].length).toBeLessThan(200);
    expect(asked[0][0]).toBe(IDS[0]);
    await act(async () => answer(BOOKS.filter((b) => asked[0].includes(b.id))));
    expect(document.querySelectorAll(".book-place")).toHaveLength(0);
    expect(covers().length).toBe(places.length);
    expect(screen.getByText("Book 001")).toBeTruthy();
  });

  it("scrolling draws the covers that come into view, not those already drawn", async () => {
    const { container } = render(<Wall />);
    const before = new Set(covers().map((cover) => Number(cover.dataset.book)));
    drawings.books = [];
    await act(async () => {
      container.querySelector("main")!.scrollTop = 400;
    });
    await vi.waitFor(() => expect(drawings.books.length).toBeGreaterThan(0));
    expect(drawings.books.filter((id) => before.has(id))).toEqual([]);
  });

  it("does not let the covers take the pointer while it scrolls, and draws none again for it", () => {
    vi.useFakeTimers();
    try {
      const { container } = render(<Wall />);
      const wall = container.querySelector<HTMLElement>(".cover-grid")!;
      const page = container.querySelector("main")!;
      // (the wall drawn may scroll its page once, at once)
      act(() => {
        vi.advanceTimersByTime(200);
      });
      expect(wall.dataset.scrolling).toBeUndefined();
      drawings.books = [];
      // (the page scrolled by a few pixels at a time: no row comes into view, only the mark)
      for (let i = 0; i < 5; i++) {
        act(() => {
          page.dispatchEvent(new Event("scroll"));
        });
        act(() => {
          vi.advanceTimersByTime(100);
        });
        expect(wall.dataset.scrolling).toBe("");
      }
      expect(drawings.books).toEqual([]);
      // a moment after the last scroll, the covers take it again
      act(() => {
        vi.advanceTimersByTime(200);
      });
      expect(wall.dataset.scrolling).toBeUndefined();
    } finally {
      vi.useRealTimers();
    }
  });
});
