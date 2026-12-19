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

/** The mouse at (x, y), its main button held (or not, `buttons` 0): what each of the pointer's events carries. */
function mouse(x: number, y: number, buttons = 1) {
  return { pointerId: 1, pointerType: "mouse", isPrimary: true, button: 0, buttons, clientX: x, clientY: y };
}

/** Presses `from` and moves the pointer far enough for a drag to begin (it is still held). */
function grab(from: HTMLElement) {
  fireEvent.pointerDown(from, mouse(100, 100));
  fireEvent.pointerMove(from, mouse(103, 101));
  fireEvent.pointerMove(from, mouse(120, 110));
}

/** Drags from `from` and lets go over `to`, as the mouse does: each step its event. */
function dragOnto(from: HTMLElement, to: HTMLElement) {
  grab(from);
  fireEvent.pointerMove(to, mouse(20, 300));
  fireEvent.pointerUp(to, mouse(20, 300, 0));
}

/** The picture under the pointer while books are dragged. */
const picture = () => document.querySelector<HTMLElement>(".drag-picture");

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
    // a press alone is not a drag: nothing is marked until the pointer has moved a few pixels
    fireEvent.pointerDown(cover("Book 002"), mouse(100, 100));
    fireEvent.pointerMove(cover("Book 002"), mouse(102, 101));
    expect(menuColumn().classList.contains("dropping")).toBe(false);
    expect(picture()).toBeNull();
    fireEvent.pointerMove(cover("Book 002"), mouse(120, 110));
    // while they are dragged the column shows where they can go: the shelf made by hand; no reader is plugged in
    expect(menuColumn().classList.contains("dropping")).toBe(true);
    expect(shelfEntry().hasAttribute("data-drop")).toBe(true);
    expect(readerEntry().hasAttribute("data-drop")).toBe(false);
    // a picture follows the pointer, with the number of books
    expect(picture()?.textContent).toBe("3 books");
    expect(picture()?.style.transform).toBe("translate(120px, 110px)");
    fireEvent.pointerMove(shelfEntry(), mouse(20, 300));
    expect(shelfEntry().dataset.drop).toBe("over");
    expect(picture()?.style.transform).toBe("translate(20px, 300px)");
    fireEvent.pointerUp(shelfEntry(), mouse(20, 300, 0));
    // the click that follows the button let go is the drag's: the shelf's page is not opened
    fireEvent.click(shelfEntry());
    expect(shelfEntry().classList.contains("active")).toBe(false);

    await waitFor(() => expect(backend.shelves[0].books).toEqual([1, 2, 3]));
    expect(backend.asked("shelf_put")).toEqual([{ id: "shelf-1", books: [1, 2, 3], on: true }]);
    const message = await said(/Put on “Summer”\./);
    expect(within(message.closest(".toast") ?? message).getByRole("button", { name: "Undo" })).toBeTruthy();
    // the drag is over: the column is as it was, the picture gone
    await waitFor(() => expect(menuColumn().classList.contains("dropping")).toBe(false));
    expect(shelfEntry().hasAttribute("data-drop")).toBe(false);
    expect(picture()).toBeNull();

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

  it("a pointer captured by the cover pressed (a pen's) still drops on the shelf it is over", async () => {
    const { backend } = await open();
    // every event of a captured pointer goes to the cover pressed: where it is says what is under it
    const at = document.elementFromPoint;
    document.elementFromPoint = (x: number, y: number) => (x === 20 && y === 300 ? shelfEntry() : cover("Book 004"));
    try {
      const pressed = cover("Book 004");
      fireEvent.pointerDown(pressed, { ...mouse(100, 100), pointerType: "pen" });
      fireEvent.pointerMove(pressed, { ...mouse(120, 110), pointerType: "pen" });
      fireEvent.pointerMove(pressed, { ...mouse(20, 300), pointerType: "pen" });
      expect(shelfEntry().dataset.drop).toBe("over");
      fireEvent.pointerUp(pressed, { ...mouse(20, 300, 0), pointerType: "pen" });
    } finally {
      document.elementFromPoint = at;
    }
    await waitFor(() => expect(backend.shelves[0].books).toEqual([4]));
    await said(/Put on “Summer”\./);
  });

  it("a smart shelf takes no book dropped on it, and says why", async () => {
    const backend = withShelf();
    backend.shelves[0] = { ...backend.shelves[0], search: { query: "Lark", filters: {} } };
    const { user } = await open(backend);
    await choose(user, "Book 001", "Book 002");
    grab(cover("Book 001"));
    expect(menuColumn().classList.contains("dropping")).toBe(true);
    expect(shelfEntry().hasAttribute("data-drop")).toBe(false);
    fireEvent.pointerMove(shelfEntry(), mouse(20, 300));
    fireEvent.pointerUp(shelfEntry(), mouse(20, 300, 0));
    // (let go there in silence, a drop looked like a fault: version 0.8.1 tried on 2026-12-18)
    await said(/“Summer” is a smart shelf: it holds what its search finds/);
    expect(backend.asked("shelf_put")).toEqual([]);
  });

  it('books let go on "Shelves" are offered the shelves made by hand, there', async () => {
    const backend = withShelf();
    backend.shelves.push({ id: "shelf-2", name: "Winter", search: null, pinned: false, books: [], created: "2026-12-12T00:00:00Z" });
    const { user } = await open(backend);
    const all = within(menuColumn()).getByRole("button", { name: /^Shelves/ });
    grab(cover("Book 006"));
    // marked as a place to drop on, as the shelves are
    expect(all.hasAttribute("data-drop")).toBe(true);
    fireEvent.pointerMove(all, mouse(20, 250));
    expect(all.dataset.drop).toBe("over");
    fireEvent.pointerUp(all, mouse(20, 250, 0));
    fireEvent.click(all);
    // the shelves page is not opened: the shelves are offered, the one not in the menu too
    const menu = await screen.findByRole("menu");
    expect(
      within(menu)
        .getAllByRole("menuitemcheckbox")
        .map((item) => item.textContent),
    ).toEqual(["Summer", "Winter"]);
    await user.click(within(menu).getByRole("menuitemcheckbox", { name: "Winter" }));
    await waitFor(() => expect(backend.shelves[1].books).toEqual([6]));
    await said(/Put on “Winter”./);
  });

  it("Escape gives the drag up: nothing is put, the books chosen stay chosen", async () => {
    const { user, backend } = await open();
    await choose(user, "Book 001", "Book 003");
    grab(cover("Book 002"));
    fireEvent.pointerMove(shelfEntry(), mouse(20, 300));
    expect(shelfEntry().dataset.drop).toBe("over");
    await user.keyboard("{Escape}");
    expect(menuColumn().classList.contains("dropping")).toBe(false);
    expect(picture()).toBeNull();
    expect(shelfEntry().dataset.drop).toBeFalsy();
    fireEvent.pointerUp(shelfEntry(), mouse(20, 300, 0));
    expect(backend.asked("shelf_put")).toEqual([]);
    // (Escape gave up the drag alone: the bar of the three books chosen is still there)
    expect(within(bar()).getByText(/3 books chosen/)).toBeTruthy();
  });

  it("a click stays a click: Ctrl and Shift still choose, a click opens the book", async () => {
    const { user } = await open();
    await choose(user, "Book 001", "Book 004");
    expect(within(bar()).getByText(/4 books chosen/)).toBeTruthy();
    expect(menuColumn().classList.contains("dropping")).toBe(false);
    // (the hand trembling during a click does not make it a drag)
    fireEvent.pointerDown(cover("Book 006"), mouse(100, 100));
    fireEvent.pointerMove(cover("Book 006"), mouse(102, 102));
    fireEvent.pointerUp(cover("Book 006"), mouse(102, 102, 0));
    expect(menuColumn().classList.contains("dropping")).toBe(false);
    await user.click(cover("Book 006"));
    await screen.findByRole("heading", { name: "Book 006" });
  });

  it("a row of the table is dragged as a cover is", async () => {
    const { user, backend } = await open();
    await user.click(screen.getByRole("radio", { name: "Table" }));
    const row = (await screen.findAllByRole("row")).find((r) => /Book 007/.test(r.textContent ?? ""))!;
    grab(row);
    expect(picture()?.textContent).toMatch(/Book 007/);
    fireEvent.pointerMove(shelfEntry(), mouse(20, 300));
    fireEvent.pointerUp(shelfEntry(), mouse(20, 300, 0));
    await waitFor(() => expect(backend.shelves[0].books).toEqual([7]));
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
    grab(cover("Book 001"));
    await waitFor(() => expect(readerEntry().hasAttribute("data-drop")).toBe(true));
    fireEvent.pointerMove(readerEntry(), mouse(20, 400));
    fireEvent.pointerUp(readerEntry(), mouse(20, 400, 0));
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
