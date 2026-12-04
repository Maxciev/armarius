// @vitest-environment jsdom
// The wall of covers: it draws the rows that can be seen, keeps one cover for Tab whatever is
// scrolled, and choosing a book draws again only the covers whose choice changed (session 7:
// a cover is memoized, and the wall's handlers stay the same object).
import "../testing/window";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useRef, useState } from "react";
import { mockConvertFileSrc } from "@tauri-apps/api/mocks";
import { CoverGrid } from "./CoverGrid";
import { NOTHING, type Selection } from "../selection";
import { madeUpBooks } from "../testing/backend";
import type { LibraryView } from "../types";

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
const LIB: LibraryView = { kind: "folder", calibreLibrary: "", folder: "D:/Books", folderReachable: true, importedAt: 1, thumbsDir: "D:/Data/thumbs", books: BOOKS, loadMs: 1 };

function Wall({ opened = [] as number[] }) {
  const scrollRef = useRef<HTMLElement>(null);
  const [selection, setSelection] = useState<Selection>(NOTHING);
  return (
    <main ref={scrollRef}>
      <CoverGrid lib={LIB} books={BOOKS} scrollRef={scrollRef} onOpen={(book) => opened.push(book.id)} selection={selection} onSelection={setSelection} />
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
});
