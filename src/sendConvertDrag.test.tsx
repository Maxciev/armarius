// @vitest-environment jsdom
// Sent, converted, dragged (session 38 of the audit): the books chosen sent to the e-reader plugged
// in and converted into a format, from the bar and the right-click menu; books dragged onto a shelf
// or onto the reader in the menu's column. Drawn whole on the stand-in for Tauri
// (`testing/backend.ts`). The conversion of real files, one after the other, is the Rust side's:
// tested in `convert/mod.rs`. No real e-reader is tried here.
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import type { ReaderDevice } from "./types";
import { allowDragging } from "./dragging";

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

function withShelf(backend = new Backend(madeUpBooks(24))) {
  backend.shelves = [{ id: "shelf-1", name: "Summer", search: null, pinned: true, books: [], created: "2026-12-12T00:00:00Z" }];
  return backend;
}

async function open(backend = withShelf()) {
  backend.install();
  const user = userEvent.setup();
  render(<App />);
  await screen.findByText(/^\d+ books · /);
  // (in the order of titles: the head's one menu of orders)
  await user.click(screen.getByRole("button", { name: /^Sort by:/ }));
  await user.click(screen.getByRole("menuitemradio", { name: "Title" }));
  return { backend, user };
}

function cover(title: string): HTMLElement {
  return screen.getByRole("button", { name: new RegExp(`^(Read)?${title}(?!\\d)`) });
}

/** Chooses the books from `first` to `last`, as shown. */
async function choose(user: ReturnType<typeof userEvent.setup>, first: string, last: string) {
  await user.keyboard("{Control>}");
  await user.click(cover(first));
  await user.keyboard("{/Control}{Shift>}");
  await user.click(cover(last));
  await user.keyboard("{/Shift}");
}

const bar = () => screen.getByRole("toolbar", { name: "Books chosen" });
const menuColumn = () => screen.getByRole("navigation", { name: "Main navigation" });
/** The pinned shelf in the menu's column. */
const shelfEntry = () => within(menuColumn()).getByRole("button", { name: /^Summer/ });
const readerEntry = () => within(menuColumn()).getByRole("button", { name: "E-reader" });

/** What the system's drag carries, as jsdom has none. */
function carrier() {
  const data = new Map<string, string>();
  return {
    data,
    effectAllowed: "",
    dropEffect: "",
    setData: (kind: string, value: string) => data.set(kind, value),
    getData: (kind: string) => data.get(kind) ?? "",
    setDragImage: () => {},
    types: [] as string[],
  };
}

/** Drags from `from` and drops on `to`, as the system does: each step its event. */
function dragOnto(from: HTMLElement, to: HTMLElement) {
  const dataTransfer = carrier();
  fireEvent.dragStart(from, { dataTransfer });
  fireEvent.dragEnter(to, { dataTransfer });
  fireEvent.dragOver(to, { dataTransfer });
  fireEvent.drop(to, { dataTransfer });
  fireEvent.dragEnd(from, { dataTransfer });
  return dataTransfer;
}

async function said(words: RegExp): Promise<HTMLElement> {
  let found: HTMLElement | undefined;
  await waitFor(() => {
    found = screen.getAllByRole("status").find((s) => words.test(s.textContent ?? ""));
    expect(found).toBeTruthy();
  });
  return found!;
}

describe("books dragged onto a shelf", () => {
  it("three books chosen go on the shelf they are dropped on, said with Undo, and Ctrl+Z takes them off", async () => {
    const { user, backend } = await open();
    await choose(user, "Book 001", "Book 003");
    const dataTransfer = carrier();
    fireEvent.dragStart(cover("Book 002"), { dataTransfer });
    // while they are dragged the column shows where they can go: the shelf made by hand; no reader is plugged in
    expect(menuColumn().classList.contains("dropping")).toBe(true);
    expect(shelfEntry().hasAttribute("data-drop")).toBe(true);
    expect(readerEntry().hasAttribute("data-drop")).toBe(false);
    expect(dataTransfer.data.get("application/x-armarius-books")).toBe("1,2,3");
    // (no text: a field the books are dropped on takes nothing)
    expect(dataTransfer.data.has("text/plain")).toBe(false);
    fireEvent.dragEnter(shelfEntry(), { dataTransfer });
    expect(shelfEntry().dataset.drop).toBe("over");
    fireEvent.dragOver(shelfEntry(), { dataTransfer });
    fireEvent.drop(shelfEntry(), { dataTransfer });

    await waitFor(() => expect(backend.shelves[0].books).toEqual([1, 2, 3]));
    expect(backend.asked("shelf_put")).toEqual([{ id: "shelf-1", books: [1, 2, 3], on: true }]);
    const message = await said(/Put on “Summer”\./);
    expect(within(message.closest(".toast") ?? message).getByRole("button", { name: "Undo" })).toBeTruthy();
    // the drag is over: the column is as it was
    await waitFor(() => expect(menuColumn().classList.contains("dropping")).toBe(false));
    expect(shelfEntry().hasAttribute("data-drop")).toBe(false);

    await user.keyboard("{Control>}z{/Control}");
    await waitFor(() => expect(backend.shelves[0].books).toEqual([]));
  });

  it("a book not chosen goes alone; books already there are said so, and nothing is put", async () => {
    const { user, backend } = await open();
    await choose(user, "Book 001", "Book 003");
    dragOnto(cover("Book 005"), shelfEntry());
    await waitFor(() => expect(backend.shelves[0].books).toEqual([5]));
    await said(/Put on “Summer”\./);

    dragOnto(cover("Book 005"), shelfEntry());
    await said(/Already on “Summer”\./);
    expect(backend.asked("shelf_put")).toHaveLength(1);
  });

  it("a smart shelf takes no book dropped on it", async () => {
    const backend = withShelf();
    backend.shelves[0] = { ...backend.shelves[0], search: { query: "Lark", filters: {} } };
    const { user } = await open(backend);
    await choose(user, "Book 001", "Book 002");
    fireEvent.dragStart(cover("Book 001"), { dataTransfer: carrier() });
    expect(shelfEntry().hasAttribute("data-drop")).toBe(false);
    fireEvent.drop(shelfEntry(), { dataTransfer: carrier() });
    expect(backend.asked("shelf_put")).toEqual([]);
  });

  it("in the application's window no cover nor row can be dragged", async () => {
    // (Tauri takes the window's drops: a book dragged there fell nowhere, `dragging.ts`; the
    // right-click menu's "Shelves" puts it on a shelf)
    allowDragging(false);
    try {
      const { user, backend } = await open();
      expect(cover("Book 001").hasAttribute("draggable")).toBe(false);
      const dataTransfer = carrier();
      fireEvent.dragStart(cover("Book 001"), { dataTransfer });
      expect(menuColumn().classList.contains("dropping")).toBe(false);
      expect(shelfEntry().hasAttribute("data-drop")).toBe(false);
      expect(dataTransfer.data.size).toBe(0);
      fireEvent.drop(shelfEntry(), { dataTransfer });
      expect(backend.asked("shelf_put")).toEqual([]);
      await user.click(screen.getByRole("radio", { name: "Table" }));
      const rows = await screen.findAllByRole("row");
      expect(rows.length).toBeGreaterThan(1);
      expect(rows.some((row) => row.hasAttribute("draggable"))).toBe(false);
    } finally {
      allowDragging(true);
    }
  });
});

describe("books sent to the e-reader plugged in", () => {
  it("from the bar, from the right-click menu, and dropped on the reader in the menu's column", async () => {
    const backend = withShelf();
    backend.plugged = [KOBO];
    const { user } = await open(backend);
    await choose(user, "Book 001", "Book 002");
    await user.click(await within(bar()).findByRole("button", { name: "Send to Kobo Libra 2" }));
    await waitFor(() => expect(backend.asked("device_send")).toEqual([{ root: "E:\\", books: [1, 2], convert: false, convertPages: false }]));
    await said(/2 books sent/);
    expect(backend.asked("convert_plans")).toEqual([{ root: "E:\\", books: [1, 2] }]);

    // the right click on a book not chosen: that book alone
    await user.pointer({ keys: "[MouseRight]", target: cover("Book 004") });
    await user.click(await screen.findByRole("menuitem", { name: "Send to Kobo Libra 2" }));
    await waitFor(() => expect(backend.asked("device_send").slice(-1)[0]).toMatchObject({ books: [4] }));

    // dropped on the reader: the books chosen, the reader marked as a place to drop
    const dataTransfer = carrier();
    fireEvent.dragStart(cover("Book 001"), { dataTransfer });
    await waitFor(() => expect(readerEntry().hasAttribute("data-drop")).toBe(true));
    fireEvent.dragOver(readerEntry(), { dataTransfer });
    fireEvent.drop(readerEntry(), { dataTransfer });
    await waitFor(() => expect(backend.asked("device_send").slice(-1)[0]).toMatchObject({ books: [1, 2] }));
    // a sending is not a gesture Ctrl+Z takes back: none is noted
    expect(backend.gestures).toEqual([]);
  });

  it("offers no sending while no reader is plugged in", async () => {
    const { user } = await open();
    await choose(user, "Book 001", "Book 002");
    expect(within(bar()).queryByRole("button", { name: /^Send to/ })).toBeNull();
    await user.pointer({ keys: "[MouseRight]", target: cover("Book 001") });
    await screen.findByRole("menuitem", { name: "Convert to…" });
    expect(screen.queryByRole("menuitem", { name: /^Send to/ })).toBeNull();
  });
});

describe("books converted into a format", () => {
  it('two books chosen, from the bar\'s "⋯": one line under way with its Stop, then said', async () => {
    const { user, backend } = await open();
    await choose(user, "Book 001", "Book 002");
    const release = backend.hold("convert_books");
    // (the bar holds on one line: converting, used less, is in its "⋯")
    expect(within(bar()).queryByRole("button", { name: "Convert to…" })).toBeNull();
    await user.click(within(bar()).getByRole("button", { name: "More actions" }));
    await user.click(await screen.findByRole("menuitem", { name: "Convert to…" }));
    await user.click(await screen.findByRole("menuitem", { name: "AZW3" }));
    await waitFor(() =>
      expect(backend.asked("convert_books")).toEqual([
        {
          books: [
            { id: 1, uuid: "uuid-1" },
            { id: 2, uuid: "uuid-2" },
          ],
          to: "AZW3",
        },
      ]),
    );

    await act(() => backend.emit("books-convert", [1, 2, "Book 002", 50]));
    const line = await screen.findByText("Converting into AZW3");
    const work = line.closest("li") ?? line.parentElement!;
    await waitFor(() => expect(work.textContent).toMatch(/Book 002/));
    expect(work.textContent).toMatch(/2 of 2/);
    expect(within(work).getByRole("button", { name: /Stop/ })).toBeTruthy();
    // (one at a time: another waits for it)
    await user.click(within(bar()).getByRole("button", { name: "More actions" }));
    expect((await screen.findByRole("menuitem", { name: /^Convert to…/ })).hasAttribute("disabled")).toBe(true);
    await user.keyboard("{Escape}");

    await release();
    await said(/2 books converted into AZW3\./);
    await waitFor(() => expect(screen.queryByText("Converting into AZW3")).toBeNull());
    expect(backend.books.slice(0, 2).map((b) => b.formats)).toEqual([
      ["EPUB", "AZW3"],
      ["EPUB", "AZW3"],
    ]);
    // not a gesture Ctrl+Z takes back
    expect(backend.gestures).toEqual([]);
  });

  it("from the right-click menu: a format every book has is greyed, one some have leaves those alone", async () => {
    const books = madeUpBooks(24);
    books[1] = { ...books[1], formats: ["EPUB", "KEPUB"] };
    const { user, backend } = await open(withShelf(new Backend(books)));
    await choose(user, "Book 001", "Book 002");
    await user.pointer({ keys: "[MouseRight]", target: cover("Book 001") });
    await user.click(await screen.findByRole("menuitem", { name: "Convert to…" }));
    expect((await screen.findByRole("menuitem", { name: /^EPUB/ })).hasAttribute("disabled") || screen.getByRole("menuitem", { name: /^EPUB/ }).getAttribute("aria-disabled") === "true").toBe(true);
    await user.click(screen.getByRole("menuitem", { name: "KEPUB" }));
    await said(/1 book converted into KEPUB\./);
    await said(/1 book had a KEPUB file already\./);
    expect(backend.books[0].formats).toEqual(["EPUB", "KEPUB"]);
  });
});
