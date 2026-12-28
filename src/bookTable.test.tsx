// @vitest-environment jsdom
// The table's rows (session 40 of the audit), drawn from `<App />` on the stand-in for Tauri: each
// row is its own book's line, in the order the index gives, a column's head orders them both
// ways, a row is chosen as a cover is, and opens its book.
import { WINDOW } from "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import { windowSetting } from "./windowSettings";

afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

type User = ReturnType<typeof userEvent.setup>;

/** Opens the window on the library, ordered by title, and shows the table. */
async function openTable(backend = new Backend()) {
  backend.install();
  const user = userEvent.setup();
  render(<App />);
  await screen.findByText(/^\d+ books · /);
  await user.click(screen.getByRole("button", { name: /^Sort by:/ }));
  await user.click(screen.getByRole("menuitemradio", { name: "Title" }));
  await user.click(screen.getByRole("radio", { name: "Table" }));
  await waitFor(() => expect(rows().length).toBeGreaterThan(0));
  return { backend, user };
}

/** The rows drawn with their book (not those still awaiting it), top to bottom. */
function rows(): HTMLElement[] {
  return [...document.querySelectorAll<HTMLElement>(".book-table-row")].sort((a, b) => Number(a.getAttribute("aria-rowindex")) - Number(b.getAttribute("aria-rowindex")));
}

/** A row's cells, as read. */
function cells(row: HTMLElement): string[] {
  return within(row)
    .getAllByRole("cell")
    .map((cell) => cell.textContent ?? "");
}

/** The cells of the column named, row after row. */
function column(name: string): string[] {
  const heads = screen.getAllByRole("columnheader").map((head) => head.textContent ?? "");
  const at = heads.findIndex((head) => head.startsWith(name));
  expect(at).toBeGreaterThanOrEqual(0);
  return rows().map((row) => cells(row)[at]);
}

async function chooseWith(user: User, key: "Control" | "Shift", row: HTMLElement) {
  await user.keyboard(`{${key}>}`);
  await user.click(row);
  await user.keyboard(`{/${key}}`);
}

describe("the table's rows", () => {
  it("each row is its own book: its title, author, series and number, formats; in the order of the index", async () => {
    const { backend } = await openTable(new Backend(madeUpBooks(24)));
    const heads = screen.getAllByRole("columnheader").map((head) => head.textContent ?? "");
    expect(heads.slice(0, 4).map((h) => h.replace(/[▲▼↑↓\s]+$/u, ""))).toEqual(["Title", "Authors", "Series", "Series no."]);
    expect(column("Title").slice(0, 4)).toEqual(["Book 001", "Book 002", "Book 003", "Book 004"]);
    // each row's cells are its own book's, as the stand-in holds them
    for (const row of rows().slice(0, 8)) {
      const book = backend.books.find((b) => b.id === Number(row.dataset.book))!;
      const [title, author, series, number] = cells(row);
      expect(title).toBe(book.title);
      expect(author).toBe(book.authors.join(", "));
      expect(series).toBe(book.series ?? "");
      expect(number === "" || Number(number) === book.seriesIndex).toBe(true);
      expect(cells(row)[cells(row).length - 1]).toBe(book.formats.join(", "));
    }
    // the table holds the books' numbers and asks the lines of the rows it draws, not of every book
    expect(screen.getByRole("table").getAttribute("aria-rowcount")).toBe("25");
  });

  it("reads each cell its own way: in Arabic, a Latin title too long loses its end, not its beginning", async () => {
    await openTable(new Backend(madeUpBooks(3)));
    const [title, author, series, number] = within(rows()[0]).getAllByRole("cell");
    for (const cell of [title, author, series]) expect(cell.getAttribute("dir")).toBe("auto");
    // (a number has no way of its own: it stays on the side of its column)
    expect(number.getAttribute("dir")).toBeNull();
  });

  it("draws only the rows near the screen, and the lines of a book changed in place", async () => {
    const { backend } = await openTable(new Backend(madeUpBooks(600)));
    expect(rows().length).toBeLessThan(200);
    const asked = backend.asked("library_lines").flatMap((args) => args.ids as number[]);
    expect(new Set(asked).size).toBeLessThan(300);
    const first = rows()[0];
    const id = Number(first.dataset.book);
    const book = backend.books.find((b) => b.id === id)!;
    await backend.emit("library-changed", { whole: false, books: [{ ...book, title: "Book 000 renamed" }], gone: [] });
    await waitFor(() => expect(cells(rows().find((row) => Number(row.dataset.book) === id)!)[0]).toBe("Book 000 renamed"));
  });

  it("a column's head orders the rows, then the other way", async () => {
    const { user } = await openTable(new Backend(madeUpBooks(24)));
    const title = screen.getByRole("columnheader", { name: /Title/ });
    expect(title.getAttribute("aria-sort")).toBe("ascending");
    await user.click(within(title).getByRole("button"));
    await waitFor(() => expect(title.getAttribute("aria-sort")).toBe("descending"));
    await waitFor(() => expect(column("Title").slice(0, 3)).toEqual(["Book 024", "Book 023", "Book 022"]));
    // another column orders by it, and the menu of orders says so
    await user.click(within(screen.getByRole("columnheader", { name: /Author/ })).getByRole("button"));
    await waitFor(() => expect(screen.getByRole("columnheader", { name: /Author/ }).getAttribute("aria-sort")).not.toBe("none"));
    expect(screen.getByRole("button", { name: /^Sort by: Author/ })).toBeTruthy();
    const authors = column("Author");
    expect([...authors].sort((a, b) => a.localeCompare(b))).toEqual(authors);
  });

  it("rows are chosen with Ctrl and Shift as covers are, and a row opens its book", async () => {
    const { user } = await openTable(new Backend(madeUpBooks(24)));
    await chooseWith(user, "Control", rows()[1]);
    expect(rows()[1].getAttribute("aria-selected")).toBe("true");
    await chooseWith(user, "Shift", rows()[4]);
    expect(screen.getByText("4 books selected")).toBeTruthy();
    expect(
      rows()
        .filter((row) => row.getAttribute("aria-selected") === "true")
        .map((row) => cells(row)[0]),
    ).toEqual(["Book 002", "Book 003", "Book 004", "Book 005"]);
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("toolbar", { name: "Selected books" })).toBeNull();
    await user.click(rows()[2]);
    expect(await screen.findByRole("heading", { level: 1, name: "Book 003" })).toBeTruthy();
  });
});

describe("the table in a narrow window (session 55 of the audit)", () => {
  it("shows the columns that fit, the others still chosen; they come back when the table is drawn wider", async () => {
    const usual = WINDOW.width;
    WINDOW.width = 600;
    try {
      const { user } = await openTable(new Backend(madeUpBooks(12)));
      const heads = () => screen.getAllByRole("columnheader").map((head) => (head.textContent ?? "").replace(/[▲▼\s]+$/u, ""));
      expect(heads()).toEqual(["Title", "Authors", "Series", "Series no."]);
      // the columns away are still ticked in the list, in the quieter ink
      await user.click(screen.getByText("Columns"));
      const cycle = screen.getByRole("checkbox", { name: "Cycle" }) as HTMLInputElement;
      expect(cycle.checked).toBe(true);
      expect(cycle.closest("label")?.className).toBe("table-column-away");
      // the same columns, drawn again at a usual width: every one chosen is there
      WINDOW.width = usual;
      await user.click(screen.getByRole("radio", { name: "Covers" }));
      await user.click(screen.getByRole("radio", { name: "Table" }));
      await waitFor(() => expect(heads()).toEqual(["Title", "Authors", "Series", "Series no.", "Cycle", "Cycle no.", "First published", "Formats"]));
    } finally {
      WINDOW.width = usual;
    }
  });

  it("keeps no width when an edge cannot move: the title and the author under their floors", async () => {
    const usual = WINDOW.width;
    // (every cell is as wide as the window here: narrower than the author's floor, 120)
    WINDOW.width = 100;
    try {
      const { user } = await openTable(new Backend(madeUpBooks(12)));
      const edge = document.querySelector<HTMLElement>(".book-table [role=separator]")!;
      edge.focus();
      expect(document.activeElement).toBe(edge);
      await user.keyboard("{ArrowRight}{ArrowLeft}");
      expect(document.activeElement).toBe(edge);
      expect(windowSetting("widths")).toEqual({});
    } finally {
      WINDOW.width = usual;
    }
  });
});
