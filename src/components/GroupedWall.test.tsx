// @vitest-environment jsdom
// The wall grouped: the small groups one after the other on a shelf, each one's name over its
// books; a longer one on its own shelves, folded by its head. How they are laid is
// `groupedRows.test.ts`'s; here, what is drawn of it and what the keyboard does with it.
import "../testing/window";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useRef, useState } from "react";
import { mockConvertFileSrc } from "@tauri-apps/api/mocks";
import "../i18n";
import { GroupedWall } from "./GroupedWall";
import { heldLines } from "../lines";
import { NOTHING, type Selection } from "../selection";
import { madeUpBooks } from "../testing/backend";
import type { LibraryView } from "../types";

const BOOKS = madeUpBooks(40);
const LIB: LibraryView = { folder: "D:/Books", folderReachable: true, importedAt: 1, thumbsDir: "D:/Data/thumbs", books: BOOKS.length, loadMs: 1 };
const HELD = heldLines(BOOKS);
const id = (n: number) => BOOKS[n].id;

/** A window of six covers to a shelf. One, two and one book, then eight, then two (one of them in the first group too). */
const GROUPS = [
  { name: "Ash", count: 1 },
  { name: "A name far too long for what it holds", count: 2 },
  { name: null, count: 1 },
  { name: "Long", count: 8 },
  { name: "Oak", count: 2 },
];
const IDS = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 0].map(id);

function Wall() {
  const scrollRef = useRef<HTMLElement>(null);
  const [selection, setSelection] = useState<Selection>(NOTHING);
  return (
    <main ref={scrollRef}>
      <GroupedWall
        lib={LIB}
        lines={HELD}
        scrollRef={scrollRef}
        onOpen={() => {}}
        selection={selection}
        onSelection={setSelection}
        by="author"
        grouped={{ groups: GROUPS, ids: IDS, books: 13, ranked: false, corrected: [] }}
      />
    </main>
  );
}

const shelves = () => [...document.querySelectorAll(".cover-row")].map((row) => [...row.querySelectorAll<HTMLElement>(".book-card")].map((card) => Number(card.dataset.index)));
const focused = () => Number((document.activeElement as HTMLElement).dataset.index);

describe("the wall grouped", () => {
  beforeEach(() => mockConvertFileSrc("windows"));

  it("stands small groups on one shelf, and a longer one on its own", () => {
    render(<Wall />);
    expect(shelves()).toEqual([
      [0, 1, 2, 3],
      [4, 5, 6, 7, 8, 9],
      [10, 11],
      [12, 13],
    ]);
  });

  it("puts each name over its books, whole under the pointer, and tells a screen reader whose they are", () => {
    render(<Wall />);
    const names = screen.getAllByRole("heading");
    // (a book alone is not counted: its name has the room)
    expect(names.map((name) => name.textContent)).toEqual(["Ash", "A name far too long for what it holds2", "No author", "▾Long8", "Oak2"]);
    expect(names.map((name) => name.style.gridColumn)).toEqual(["1 / span 1", "2 / span 2", "4 / span 3", "", "1 / span 6"]);
    expect(within(names[1]).getByTitle("A name far too long for what it holds")).toBeTruthy();
    expect(within(screen.getByRole("group", { name: "Ash" })).getAllByRole("button")).toHaveLength(1);
    expect(within(screen.getByRole("group", { name: "Oak" })).getAllByRole("button")).toHaveLength(2);
  });

  it("folds the long group alone", async () => {
    const user = userEvent.setup();
    render(<Wall />);
    const heads = screen.getAllByRole("button").filter((button) => button.hasAttribute("aria-expanded"));
    expect(heads.map((head) => head.textContent)).toEqual(["▾Long8"]);
    await user.click(heads[0]);
    expect(shelves()).toEqual([
      [0, 1, 2, 3],
      [4, 5],
    ]);
  });

  it("leads the arrows to the book just above or below, or to the shelf's last", async () => {
    const user = userEvent.setup();
    render(<Wall />);
    await user.tab();
    expect(focused()).toBe(0);
    await user.keyboard("{ArrowRight}{ArrowRight}{ArrowDown}");
    await vi.waitFor(() => expect(focused()).toBe(6));
    await user.keyboard("{ArrowDown}");
    await vi.waitFor(() => expect(focused()).toBe(11));
    await user.keyboard("{ArrowDown}");
    await vi.waitFor(() => expect(focused()).toBe(13));
    await user.keyboard("{ArrowUp}{ArrowUp}{ArrowUp}");
    await vi.waitFor(() => expect(focused()).toBe(1));
  });
});
