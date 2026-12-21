// @vitest-environment jsdom
// What an e-reader holds, seen (session 65 of the audit, the maintainer's first point of
// 2026-12-19): the E-reader page shows every book of the reader as the Library's table shows its
// books, all of them or those the library does not have; several are chosen as everywhere else,
// then added to the library or removed from the reader. Removing cannot be taken back: the
// question says how many and that the library does not have them, and nothing is removed before
// it is answered yes. Drawn whole on the stand-in for Tauri (`testing/backend.ts`): the reader is
// made up, no real e-reader is read or written to here.
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { answer, questionAsked } from "./testing/question";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import { ReaderBooks } from "./components/ReaderBooks";
import type { Book, ReaderDevice } from "./types";
import type { ReaderBook } from "./readers";

afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

const KOBO: ReaderDevice = {
  root: "E:\\",
  transport: "disk",
  key: "kobo-1",
  name: "Kobo Libra 2",
  profile: "kobo",
  recognised: "auto",
  formats: ["KEPUB", "EPUB", "PDF"],
  booksFolder: "",
  firmware: null,
  freeBytes: 1e10,
  totalBytes: 3e10,
  onDevice: [],
};

/** A book of the library, as the reader holds it. */
function held(book: Book): ReaderBook {
  return {
    path: `${book.authors[0]}/${book.title}.kepub.epub`,
    title: book.title,
    authors: book.authors,
    book: book.id,
    source: "armarius",
    read: null,
    outdated: [],
    series: book.series,
    seriesIndex: book.series ? book.seriesIndex : null,
    format: "KEPUB",
    size: 400_000 + book.id,
  };
}

/** A book the library does not have: "Stranger 01" to "Stranger 11", by Zoe Quill. */
function stranger(n: number): ReaderBook {
  const title = `Stranger ${String(n).padStart(2, "0")}`;
  return {
    path: `Zoe Quill/${title}.epub`,
    title,
    authors: ["Zoe Quill"],
    book: null,
    source: "other",
    read: null,
    outdated: [],
    series: "Far Shores",
    seriesIndex: n,
    format: "EPUB",
    size: 1_000_000 * n,
  };
}

/**
 * A library of 739 books and a Kobo of 750: the 739, and 11 the library does not have. Adding
 * books from it makes them the library's: the reader read again ties them to their new numbers.
 */
function plugged(writable = true) {
  const backend = new Backend(madeUpBooks(739));
  backend.plugged = [KOBO];
  let shelf: ReaderBook[] = [...backend.books.map(held), ...Array.from({ length: 11 }, (_, n) => stranger(n + 1))];
  backend.answer("device_shelf", () => ({ books: shelf, markedRead: [], latestFirmware: null, marked: [], writable }));
  backend.answer("device_add_books", (args) => {
    const paths = args.paths as string[];
    const books = paths.map((path, n): Book => {
      const was = shelf.find((b) => b.path === path)!;
      return { ...madeUpBooks(1)[0], id: 1000 + n, title: was.title, sort: was.title, authors: was.authors, series: null, path: `Zoe Quill/${was.title}`, thumb: null };
    });
    backend.books = [...backend.books, ...books];
    shelf = shelf.map((b) => {
      const added = books.find((book) => book.title === b.title);
      return added ? { ...b, book: added.id } : b;
    });
    return { report: { added: books.map((b) => b.id), duplicates: [], failed: [], ignored: 0, moved: 0, left: [], books }, missing: [] };
  });
  backend.answer("device_remove_books", (args) => {
    const paths = args.paths as string[];
    shelf = shelf.filter((b) => !paths.includes(b.path));
    return { removed: paths, failed: [] };
  });
  return backend;
}

const menuColumn = () => screen.getByRole("navigation", { name: "Main navigation" });
const section = () => screen.getByRole("region", { name: "On the e-reader" });

/** The rows of the reader's table drawn, top to bottom. */
function rows(): HTMLElement[] {
  return [...section().querySelectorAll<HTMLElement>(".book-table-row")].sort((a, b) => Number(a.getAttribute("aria-rowindex")) - Number(b.getAttribute("aria-rowindex")));
}
const cells = (row: HTMLElement) =>
  within(row)
    .getAllByRole("cell")
    .map((cell) => cell.textContent ?? "");
const chosen = () => rows().filter((row) => row.getAttribute("aria-selected") === "true");

async function openReader(backend = plugged()) {
  backend.install();
  const user = userEvent.setup();
  render(<App />);
  await screen.findByText(/^\d+ books · /);
  await user.click(within(menuColumn()).getByRole("button", { name: "E-reader" }));
  await screen.findByRole("heading", { name: "On the e-reader" });
  return { backend, user };
}

describe("an e-reader's books", () => {
  it("shows a reader of 750 books, chooses the 11 the library does not have, adds three and removes eight after the question", async () => {
    const { backend, user } = await openReader();
    // the 750 as a table: the rows in sight drawn, its columns those of the library's table and the reader's own
    const table = within(section()).getByRole("table");
    expect(table.getAttribute("aria-rowcount")).toBe("751");
    expect(rows().length).toBeGreaterThan(10);
    expect(rows().length).toBeLessThan(100);
    expect(
      within(table)
        .getAllByRole("columnheader")
        .map((head) => head.textContent),
    ).toEqual(["Title", "Authors▲", "Series", "Format", "Size", "In the library"]);
    expect(within(section()).getByRole("radio", { name: "All 750" }).getAttribute("aria-checked")).toBe("true");

    // only the 11 the library does not have
    await user.click(within(section()).getByRole("radio", { name: "Not in the library 11" }));
    await waitFor(() => expect(rows()).toHaveLength(11));
    expect(cells(rows()[0])).toEqual(["Stranger 01", "Zoe Quill", "Far Shores #1", "EPUB", "1 MB", "No"]);
    // in the order of a column, both ways
    await user.click(within(table).getByRole("button", { name: "Size" }));
    await user.click(within(table).getByRole("button", { name: "Size" }));
    expect(cells(rows()[0])[0]).toBe("Stranger 11");
    await user.click(within(table).getByRole("button", { name: "Title" }));
    expect(rows().map((row) => cells(row)[0])).toEqual(Array.from({ length: 11 }, (_, n) => `Stranger ${String(n + 1).padStart(2, "0")}`));

    // the 11 chosen as on the library's table: a click, then Shift and a click
    await user.click(rows()[0]);
    await user.keyboard("{Shift>}");
    await user.click(rows()[10]);
    await user.keyboard("{/Shift}");
    expect(chosen()).toHaveLength(11);
    expect(within(section()).getByRole("button", { name: "Add 11 books to the library" })).toBeTruthy();
    expect(within(section()).getByRole("button", { name: "Remove 11 books from the e-reader…" })).toBeTruthy();

    // three added: their files copied, the reader keeps them, the library has them now
    await user.click(within(section()).getByRole("button", { name: "Untick all" }));
    expect(chosen()).toHaveLength(0);
    await user.click(rows()[0]);
    await user.keyboard("{Shift>}{ArrowDown}{ArrowDown}{/Shift}");
    expect(chosen().map((row) => cells(row)[0])).toEqual(["Stranger 01", "Stranger 02", "Stranger 03"]);
    await user.click(within(section()).getByRole("button", { name: "Add 3 books to the library" }));
    await waitFor(() => expect(backend.asked("device_add_books")).toEqual([{ root: "E:\\", paths: ["Zoe Quill/Stranger 01.epub", "Zoe Quill/Stranger 02.epub", "Zoe Quill/Stranger 03.epub"] }]));
    expect(await within(section()).findByText("3 books added to your library.")).toBeTruthy();
    await waitFor(() => expect(within(section()).getByRole("radio", { name: "Not in the library 8" })).toBeTruthy());
    await waitFor(() => expect(rows()).toHaveLength(8));
    expect(within(section()).getByRole("radio", { name: "All 750" })).toBeTruthy();

    // the eight others: the question first, and nothing removed while it is not answered
    await user.click(within(section()).getByRole("button", { name: "Tick the books shown" }));
    expect(chosen()).toHaveLength(8);
    await user.click(within(section()).getByRole("button", { name: "Remove 8 books from the e-reader…" }));
    const asked = await questionAsked();
    expect(asked.buttons).toEqual(["Cancel", "Remove from the e-reader"]);
    expect(asked.says).toBe(
      "Remove these 8 books from Kobo Libra 2? " +
        "The library has none of them: once removed from the e-reader, they are nowhere on this computer. " +
        "An e-reader has no recycle bin: this cannot be undone.",
    );
    expect(backend.asked("device_remove_books")).toEqual([]);
    expect(rows()).toHaveLength(8);
    await answer(user, "Remove from the e-reader");
    await waitFor(() => expect(backend.asked("device_remove_books")).toHaveLength(1));
    expect(backend.asked("device_remove_books")[0]).toEqual({ root: "E:\\", paths: Array.from({ length: 8 }, (_, n) => `Zoe Quill/Stranger ${String(n + 4).padStart(2, "0")}.epub`) });
    expect(await within(section()).findByText("8 books removed from the e-reader.")).toBeTruthy();
    expect(await within(section()).findByText("Every book on this e-reader is in the library.")).toBeTruthy();
    expect(within(section()).getByRole("radio", { name: "All 742" })).toBeTruthy();
  });

  it("removes nothing when the answer is no, and says which of the books chosen the library keeps", async () => {
    const { backend, user } = await openReader();
    // the books the library does not have first; one of them and two of the library's, each by a click
    await user.click(within(section()).getByRole("button", { name: "In the library" }));
    for (const at of [0, 11, 12]) await user.click(rows()[at]);
    expect(chosen().map((row) => [cells(row)[0], cells(row)[5]])).toEqual([
      ["Stranger 01", "No"],
      ["Book 001", "Yes"],
      ["Book 002", "Yes"],
    ]);
    // only the one the library does not have can be added
    expect(within(section()).getByRole("button", { name: "Add 1 book to the library" })).toBeTruthy();
    await user.click(within(section()).getByRole("button", { name: "Remove 3 books from the e-reader…" }));
    expect((await questionAsked()).says).toBe(
      "Remove these 3 books from Kobo Libra 2? " +
        "1 of them is not in the library: once removed from the e-reader, it is nowhere on this computer. The library has the others. " +
        "An e-reader has no recycle bin: this cannot be undone.",
    );
    await answer(user, "Cancel");
    // answered no: nothing asked of the reader, the rows still chosen
    await new Promise((settled) => setTimeout(settled, 50));
    expect(backend.asked("device_remove_books")).toEqual([]);
    expect(chosen()).toHaveLength(3);
  });

  it("removes only the rows shown: the rows a filter hides are neither counted in the question nor removed", async () => {
    // (session 73 reported they stayed ticked; read in session 75c: what is chosen is what is shown)
    const { backend, user } = await openReader();
    await user.click(within(section()).getByRole("button", { name: "Tick the books shown" }));
    expect(within(section()).getByRole("button", { name: "Remove 750 books from the e-reader…" })).toBeTruthy();
    await user.click(within(section()).getByRole("radio", { name: "Not in the library 11" }));
    await waitFor(() => expect(rows()).toHaveLength(11));
    await user.click(within(section()).getByRole("button", { name: "Remove 11 books from the e-reader…" }));
    expect((await questionAsked()).says).toMatch(/^Remove these 11 books from Kobo Libra 2\? The library has none of them/);
    await answer(user, "Remove from the e-reader");
    await waitFor(() => expect(backend.asked("device_remove_books")).toHaveLength(1));
    expect(backend.asked("device_remove_books")[0]).toEqual({ root: "E:\\", paths: Array.from({ length: 11 }, (_, n) => `Zoe Quill/Stranger ${String(n + 1).padStart(2, "0")}.epub`) });
    // the library's 739 are still there, and no longer chosen
    await user.click(within(section()).getByRole("radio", { name: "All 739" }));
    await waitFor(() => expect(rows().length).toBeGreaterThan(10));
    expect(chosen()).toHaveLength(0);
  });

  it("says a reader that cannot be written to instead of offering to remove", async () => {
    await openReader(plugged(false));
    expect(within(section()).getByText("This e-reader cannot be written to: no book can be removed from it.")).toBeTruthy();
    expect(within(section()).queryByRole("button", { name: /from the e-reader…$/ })).toBeNull();
    // adding to the library only reads the reader: still offered
    expect(within(section()).getByRole("button", { name: "Add to the library" })).toBeTruthy();
  });

  it("draws the list of a reader of 5,000 books in under 200 ms", async () => {
    const books = Array.from({ length: 5000 }, (_, n) => (n % 7 === 0 ? stranger(n) : { ...stranger(n), book: n + 1, title: `Book ${String(n).padStart(4, "0")}`, path: `B/${n}.epub` }));
    function Page() {
      return (
        <main className="content">
          <ReaderBooks root="E:\\" readerName="Kobo Libra 2" books={books} writable busy={false} onAdded={() => {}} onRemoved={() => {}} />
        </main>
      );
    }
    const began = performance.now();
    act(() => {
      render(<Page />);
    });
    const drawn = performance.now() - began;
    expect(section().querySelector("[role=table]")?.getAttribute("aria-rowcount")).toBe("5001");
    expect(rows().length).toBeGreaterThan(10);
    expect(drawn).toBeLessThan(200);
    // in another order, as fast
    const user = userEvent.setup();
    const again = performance.now();
    await user.click(within(section()).getByRole("button", { name: "Title" }));
    expect(performance.now() - again).toBeLessThan(200);
    expect(cells(rows()[0])[0]).toBe("Book 0001");
  });
});
