// @vitest-environment jsdom
// The whole window, as one uses it: drawn from `<App />` alone, with only Tauri stood in for
// (`testing/backend.ts`), clicked and typed in. Nothing here reads how `App.tsx` is built inside,
// so these tests hold when its parts move into modules of their own.
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { answer, questionAsked } from "./testing/question";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import type { Book, ReadingProgress } from "./types";

// (no test of the window asks a command that would send it every book: session 26 of the audit)
afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

/** Opens the window on the library and waits for its wall. */
async function open(backend = new Backend()) {
  backend.install();
  const user = userEvent.setup();
  const drawn = render(<App />);
  await screen.findByText(/^\d+ books · /);
  return { backend, user, ...drawn };
}

/** A cover of the wall, found as one reads it: by its title. */
function cover(title: string): HTMLElement {
  // (its name is what it shows: the mark "Read" on the cover of a book read, the title, the line under it)
  return screen.getByRole("button", { name: new RegExp(`^(Read)?${title}(?!\\d)`) });
}

function heading(): string {
  return screen.getAllByRole("heading", { level: 1 })[0].textContent ?? "";
}

/** The answer of a check of the series that begins: the Rust side says it is under way first. */
function checking(backend: Backend) {
  return () => {
    void backend.emit("releases", { kind: "progress", done: 0, total: 5, current: "" });
    return true;
  };
}

/** The one place for what is being done, at the bottom of the menu. */
function underWay(): HTMLElement {
  return screen.getByRole("region", { name: "Under way" });
}

function nav(name: string): HTMLElement {
  return within(screen.getByRole("navigation", { name: "Main navigation" })).getByRole("button", { name: new RegExp(`^${name}\\b`) });
}

function search(): HTMLInputElement {
  return screen.getByRole("searchbox", { name: "Search" }) as HTMLInputElement;
}

type User = ReturnType<typeof userEvent.setup>;

/** The library in this order, from the head's one menu of orders. */
async function orderBy(user: User, order: string) {
  await user.click(screen.getByRole("button", { name: /^Sort by:/ }));
  await user.click(screen.getByRole("menuitemradio", { name: order }));
}

/** The books read alone, from "Filters" (opened, then closed again). */
async function onlyRead(user: User) {
  await user.click(screen.getByRole("button", { name: /^Filters/ }));
  await user.click(within(screen.getByRole("dialog", { name: "Filters" })).getByRole("button", { name: "Read" }));
  await user.click(screen.getByRole("button", { name: /^Filters/ }));
}

/** Alt+Left, or Alt+Right: back and forward. */
async function travel(user: ReturnType<typeof userEvent.setup>, back = true) {
  await user.keyboard(back ? "{Alt>}{ArrowLeft}{/Alt}" : "{Alt>}{ArrowRight}{/Alt}");
}

describe("the window opens", () => {
  it("on the wall of the library, asked once", async () => {
    const { backend } = await open();
    expect(heading()).toBe("Library");
    expect(cover("Book 001")).toBeTruthy();
    expect(backend.asked("get_library")).toHaveLength(1);
  });

  it("with the library's head and its wall, empty, before the library has come; then the books, the library asked once", async () => {
    const backend = new Backend();
    const answer = backend.hold("get_library");
    backend.install();
    const { container } = render(<App />);
    await waitFor(() => expect(backend.asked("get_library")).toHaveLength(1));
    // the head is drawn, and the wall's rows, holding nothing yet
    expect(heading()).toBe("Library");
    expect(screen.getByRole("button", { name: /^Add books/ })).toHaveProperty("disabled", true);
    // (as many as the page shows under its head)
    const wall = container.querySelector<HTMLElement>(".empty-wall");
    expect(parseFloat(wall?.style.height ?? "")).toBeGreaterThan(0);
    expect(wall?.querySelectorAll(".cover-row").length).toBeGreaterThan(1);
    expect(container.querySelector(".book-card")).toBeNull();
    // the release watch's results wait for the library: they are measured against the same reading
    expect(backend.asked("get_releases")).toHaveLength(0);
    await answer();
    expect(await screen.findByText(/^\d+ books · /)).toBeTruthy();
    expect(container.querySelector(".empty-wall")).toBeNull();
    expect(cover("Book 001")).toBeTruthy();
    await waitFor(() => expect(backend.asked("check_releases")).toHaveLength(1));
    // (the results asked once, then the check; the library itself sends no book, session 26)
    expect(backend.asked("get_releases")).toEqual([{}]);
    expect(backend.asked("get_library")).toEqual([{}]);
    // the books changing (thumbnails made, a book marked read) start no other check of the series
    await act(() => backend.emit("thumbnails-made", { done: 25, total: 60 }));
    await act(() => backend.emit("library-changed", { whole: false, books: [{ ...backend.books[1], read: "read" }], gone: [] }));
    expect(backend.asked("check_releases")).toHaveLength(1);
    // a book of a series the library did not have: that series is due, and checked at once
    await act(() => backend.emit("library-changed", { whole: false, books: [{ ...backend.books[1], series: "The Glass Isles", seriesIndex: 1 }], gone: [] }));
    await waitFor(() => expect(backend.asked("check_releases")).toHaveLength(2));
    expect(backend.asked("get_library")).toHaveLength(1);
    expect(backend.asked("get_releases")).toHaveLength(1);
  });

  it("showing how far the first reading of the folder has gone, then the books, then what failed", async () => {
    const backend = new Backend();
    let answer: (view: unknown) => void = () => {};
    backend.answer("get_library", () => new Promise((done) => (answer = done)));
    backend.install();
    render(<App />);
    await waitFor(() => expect(backend.asked("get_library")).toHaveLength(1));
    await act(() => backend.emit("library-reading", { step: "cards", done: 10, total: 24 }));
    // (with what is being done, at the bottom of the menu)
    expect(await within(underWay()).findByText("Reading the books’ details: 10 of 24")).toBeTruthy();
    // the reading failed after the index held these books: they are shown, and the failure said
    // where the folder's state is, beside "Read the folder again"
    await act(async () => answer({ ...backend.view(), readingFailed: { code: "io", detail: "D:/Books/Ada Lark: access denied" } }));
    expect(await screen.findByText(/^\d+ books · /)).toBeTruthy();
    expect(within(underWay()).getByText(/access denied/)).toBeTruthy();
    expect(within(underWay()).getByRole("button", { name: "Read the folder again" })).toBeTruthy();
    expect(screen.queryByText(/Reading the books’ details/)).toBeNull();
  });

  it("saying what the first reading after an update is doing at every step, the writing of the index included", async () => {
    const backend = new Backend();
    let answer: (view: unknown) => void = () => {};
    backend.answer("get_library", () => new Promise((done) => (answer = done)));
    backend.install();
    render(<App />);
    await waitFor(() => expect(backend.asked("get_library")).toHaveLength(1));
    const bar = () => within(underWay()).getByRole("progressbar", { name: "Reading the library folder" }).getAttribute("value");
    // each step as `scan_in_steps` tells it, in its order: what is said, and how far the bar is
    // (none for the steps that have no count)
    const steps: [ReadingProgress, string, number | null][] = [
      [{ step: "opening", done: 0, total: 0 }, "Opening the library’s index…", null],
      [{ step: "folders", done: 1200, total: 4500 }, "Looking through the authors’ folders: 1,200 of 4,500", 1200 / 4500],
      [{ step: "books", done: 0, total: 10000 }, "Reading the library folder again after the update: 10,000 books found…", null],
      [{ step: "cards", done: 2500, total: 10000 }, "Reading the books’ details: 2,500 of 10,000", 0.25],
      [{ step: "writing", done: 7500, total: 10000 }, "Writing the index: 7,500 of 10,000", 0.75],
      [{ step: "order", done: 0, total: 0 }, "Putting the index in order: titles, authors, series…", null],
    ];
    for (const [progress, said, part] of steps) {
      await act(() => backend.emit("library-reading", progress));
      expect(within(underWay()).getByText(said)).toBeTruthy();
      if (part === null) expect(bar()).toBeNull();
      else expect(Number(bar())).toBeCloseTo(part);
      // (where the library will be, the same line throughout)
      expect(screen.getAllByText("Armarius is reading your library folder. Its progress is shown at the bottom of the menu.").length).toBeGreaterThan(0);
    }
    await act(async () => answer(backend.view()));
    expect(await screen.findByText(/^\d+ books · /)).toBeTruthy();
    expect(screen.queryByText(/Putting the index in order/)).toBeNull();
  });

  it("saying so when the index could not be opened and was rebuilt from the folder", async () => {
    const backend = new Backend();
    backend.view = () => ({
      folder: "D:/Books",
      folderReachable: true,
      importedAt: 1,
      thumbsDir: "D:/Data/thumbs",
      books: backend.books.length,
      loadMs: 1,
      indexRemade: { code: "indexRemade", detail: "index.damaged-20261208T101010Z.db" },
      watch: { watched: true },
    });
    await open(backend);
    expect(await screen.findByText(/^\d+ books · /)).toBeTruthy();
    expect(within(underWay()).getByText(/index of the library could not be opened.*“index\.damaged-20261208T101010Z\.db”.*rebuilt from the folder/)).toBeTruthy();
  });
});

describe("the thumbnails made after the library opens", () => {
  it("a cover without its thumbnail yet shows its title, and its thumbnail once it is made", async () => {
    const { backend } = await open();
    const img = () => cover("Book 001").querySelector("img");
    const before = img()?.getAttribute("src");
    expect(before).toMatch(/thumb-1\.jpg/);
    // (the file is not there yet: the page cannot load it)
    fireEvent.error(img()!);
    expect(img()).toBeNull();
    expect(cover("Book 001").querySelector(".cover-missing")?.textContent).toBe("Book 001");
    // a part of the thumbnails is made: the cover asks again, at another address
    await act(() => backend.emit("thumbnails-made", { done: 25, total: 60 }));
    expect(img()?.getAttribute("src")).toMatch(/thumb-1\.jpg/);
    expect(img()?.getAttribute("src")).not.toBe(before);
  });
});

describe("going from page to page and back", () => {
  it("back and forward go over the pages visited, in order", async () => {
    const { user } = await open();
    await user.click(nav("Series"));
    expect(heading()).toBe("Series");
    await user.click(screen.getByRole("button", { name: /^The Salt Roads/ }));
    expect(heading()).toBe("The Salt Roads");
    await travel(user);
    expect(heading()).toBe("Series");
    await travel(user);
    expect(heading()).toBe("Library");
    await travel(user, false);
    expect(heading()).toBe("Series");
  });

  it("going back gives the search with its filters, as it was left", async () => {
    const { user } = await open();
    await user.type(search(), "Lark");
    await onlyRead(user);
    await waitFor(() => expect(screen.getByText(/^\d+ books? for/)).toBeTruthy());
    const shown = screen.getByText(/^\d+ books? for/).textContent;
    await user.click(nav("Authors"));
    expect(heading()).toBe("Authors");
    await travel(user);
    expect(heading()).toBe("Library");
    expect(search().value).toBe("Lark");
    await user.click(screen.getByRole("button", { name: /^Filters/ }));
    expect(within(screen.getByRole("dialog", { name: "Filters" })).getByRole("button", { name: "Read", pressed: true })).toBeTruthy();
    await waitFor(() => expect(screen.getByText(/^\d+ books? for/).textContent).toBe(shown));
  });

  it("going back never closes a book whose card is being typed in", async () => {
    // (the audit, "Everyday gestures": one click of the thumb and what was typed was gone)
    const { user } = await open();
    await user.click(cover("Book 003"));
    await user.click(await screen.findByRole("button", { name: "Edit" }));
    const title = screen.getByRole("textbox", { name: /Title/ });
    await user.clear(title);
    await user.type(title, "A title being typed");

    await travel(user);
    await user.keyboard("{BrowserBack}");
    await user.keyboard("{Escape}");
    // (Escape is "Cancel", which asks first: lot A of the design audit)
    await user.click(await screen.findByRole("button", { name: "Keep editing" }));
    await act(async () => {
      window.dispatchEvent(new MouseEvent("mousedown", { button: 3 }));
      window.dispatchEvent(new MouseEvent("mouseup", { button: 3 }));
    });
    expect((screen.getByRole("textbox", { name: /Title/ }) as HTMLInputElement).value).toBe("A title being typed");

    // once the card is put away, back leaves the book
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    await travel(user);
    await waitFor(() => expect(screen.queryByRole("button", { name: "Edit" })).toBeNull());
    expect(heading()).toBe("Library");
  });
});

describe("the search", () => {
  it("marks the list as awaited until its answer comes, and nothing acts on the list before", async () => {
    // (the audit: "Put the books shown on a shelf" could put the books of the search before)
    const { backend, user, container } = await open();
    const release = backend.hold("library_ask");
    await user.type(search(), "Clara Moss");
    expect(await screen.findByText("Searching…")).toBeTruthy();
    expect(container.querySelector(".cover-grid")?.getAttribute("aria-busy")).toBe("true");
    // Ctrl+A waits for the answer: no book of the list before is chosen
    await user.click(document.body);
    await user.keyboard("{Control>}a{/Control}");
    expect(screen.queryByRole("toolbar", { name: "Selected books" })).toBeNull();

    await act(release);
    await waitFor(() => expect(screen.queryByText("Searching…")).toBeNull());
    expect(container.querySelector(".cover-grid")?.getAttribute("aria-busy")).toBeNull();
    const clara = backend.books.filter((b) => b.authors[0] === "Clara Moss");
    expect(container.querySelectorAll(".book-card")).toHaveLength(clara.length);
  });

  it("asks the first letter at once, and a word typed while it is out once, after it", async () => {
    // (session 43: the first letter waited 200 ms before it was asked)
    const { backend, user } = await open();
    const before = backend.asked("library_ask").length;
    const release = backend.hold("library_ask");
    await user.type(search(), "lanterns");
    const queries = () =>
      backend
        .asked("library_ask")
        .slice(before)
        .map((args) => (args.question as { query: string }).query);
    expect(queries()).toEqual(["l"]);
    await act(release);
    await waitFor(() => expect(screen.getByText(/^\d+ books? for/)).toBeTruthy());
    expect(queries()).toEqual(["l", "lanterns"]);
  });
});

describe("the wall grouped", () => {
  /** The heads of the groups as read, each its name and how many books (the head kept at the top is not read twice). */
  const heads = () => screen.getAllByRole("heading", { level: 2 }).map((h) => h.textContent?.replace(/^[▾▸◂]/, ""));

  async function groupBy(user: User, by: string) {
    await user.click(screen.getByRole("button", { name: /^Group by/ }));
    await user.click(screen.getByRole("menuitemradio", { name: by }));
  }

  it("by series: each series with how many books, then the books with none, last; a group longer than a shelf folds", async () => {
    const { user, backend } = await open();
    await groupBy(user, "Series");
    await waitFor(() => expect(heads()).toEqual(["Lanterns4", "The Salt Roads4", "No series16"]));
    expect(backend.asked("library_groups").slice(-1)[0]).toMatchObject({ by: "series" });
    expect(screen.getByRole("button", { name: "Group by: Series" })).toBeTruthy();
    expect(cover("Book 004")).toBeTruthy();

    // (a group that holds on a shelf has a name, and nothing to fold)
    expect(screen.queryByRole("button", { name: /^Lanterns/ })).toBeNull();
    const long = () => screen.getByRole("button", { name: /^No series/ });
    await user.click(long());
    expect(long().getAttribute("aria-expanded")).toBe("false");
    expect(screen.queryByRole("button", { name: /^Book 001/ })).toBeNull();
    expect(cover("Book 004")).toBeTruthy();
    await user.click(long());
    expect(cover("Book 001")).toBeTruthy();
  });

  it("by tag: a book with two tags is drawn in both; the table is not grouped", async () => {
    const books = madeUpBooks(6);
    books[0].tags = ["fantasy", "history"];
    const { user } = await open(new Backend(books));
    await groupBy(user, "Tag");
    await waitFor(() => expect(heads()).toEqual(["fantasy2", "history3", "mystery", "poetry"]));
    expect(screen.getAllByRole("button", { name: /^(Read)?Book 001(?!\d)/ })).toHaveLength(2);
    expect(screen.getByText(/^6 books · /)).toBeTruthy();

    await user.click(screen.getByRole("radio", { name: "Table" }));
    // (off rather than gone: the buttons beside it stay where they were)
    expect((screen.getByRole("button", { name: "Group by: Tag" }) as HTMLButtonElement).disabled).toBe(true);
    expect(screen.queryAllByRole("heading", { level: 2 })).toEqual([]);
  });

  it("one order for the wall and the table, each both ways", async () => {
    const { user } = await open();
    await orderBy(user, "Title");
    await user.click(screen.getByRole("button", { name: /^Sort by:/ }));
    await user.click(screen.getByRole("menuitemradio", { name: "Z to A" }));
    expect(screen.getByRole("button", { name: /^Sort by: Title, Z to A/ })).toBeTruthy();
    await user.click(screen.getByRole("radio", { name: "Table" }));
    expect(screen.getByRole("button", { name: /^Sort by: Title, Z to A/ })).toBeTruthy();
    expect(screen.getByRole("columnheader", { name: /Title/ }).getAttribute("aria-sort")).toBe("descending");
  });
});

describe("the wall with a choice", () => {
  it("Ctrl and Shift with a click choose books, Escape lets them go", async () => {
    const { user } = await open();
    await orderBy(user, "Title");
    await user.keyboard("{Control>}");
    await user.click(cover("Book 002"));
    await user.keyboard("{/Control}");
    expect(screen.getByRole("toolbar", { name: "Selected books" })).toBeTruthy();
    expect(screen.getByText("1 book selected")).toBeTruthy();
    await user.keyboard("{Shift>}");
    await user.click(cover("Book 006"));
    await user.keyboard("{/Shift}");
    expect(screen.getByText("5 books selected")).toBeTruthy();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("toolbar", { name: "Selected books" })).toBeNull();
  });

  it("a click with Shift, or Ctrl, chooses and never selects the words of the covers", async () => {
    // (session 57: at 900 px, a Shift+click with no book chosen stretched a selection of words
    // over four cards instead of choosing them; the press itself is what a browser selects with)
    const { user } = await open();
    await orderBy(user, "Title");
    const card = cover("Book 004");
    // the press of a choosing click is kept from the browser, and the focus is on the cover
    expect(fireEvent.mouseDown(card, { button: 0, shiftKey: true })).toBe(false);
    expect(document.activeElement).toBe(card);
    expect(fireEvent.mouseDown(card, { button: 0, ctrlKey: true })).toBe(false);
    // a plain press, and the right button, are left as they are
    expect(fireEvent.mouseDown(card, { button: 0 })).toBe(true);
    expect(fireEvent.mouseDown(card, { button: 2, shiftKey: true })).toBe(true);
    // with no book chosen, Shift and a click choose the book
    await user.keyboard("{Shift>}");
    await user.click(card);
    await user.keyboard("{/Shift}");
    expect(screen.getByText("1 book selected")).toBeTruthy();
    expect(document.getSelection()?.toString()).toBe("");
  });

  it("marks every book chosen in one command, which the bar can stop", async () => {
    // (the audit, "Everyday gestures": two commands per book, 40,000 for 20,000 books, and no way to stop)
    const { user, backend } = await open();
    await orderBy(user, "Title");
    await user.keyboard("{Control>}");
    for (const title of ["Book 002", "Book 003", "Book 004"]) await user.click(cover(title));
    await user.keyboard("{/Control}");
    const release = backend.hold("books_to_each");
    await user.click(within(screen.getByRole("toolbar", { name: "Selected books" })).getByRole("button", { name: "Mark as read" }));

    expect(backend.asked("books_to_each")).toEqual([{ books: [2, 3, 4].map((id) => ({ id, uuid: `uuid-${id}` })), what: "read" }]);
    await act(() => backend.emit("books-each", [1, 3]));
    expect(await screen.findByText("1 of 3…")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Stop" }));
    expect(backend.asked("cancel_books_to_each")).toHaveLength(1);
    await act(release);
    await waitFor(() => expect(within(cover("Book 004")).getByLabelText("Read")).toBeTruthy());
    expect(backend.asked("get_library")).toHaveLength(1);
  });

  it("a filter takes the books it hides out of the choice", async () => {
    // (decided on 2026-12-03: an action on several books never reaches a book one cannot see)
    const { user, backend } = await open();
    await user.keyboard("{Control>}");
    await user.click(document.querySelector<HTMLElement>(".book-card")!);
    await user.keyboard("{/Control}");
    await user.click(document.body);
    await user.keyboard("{Control>}a{/Control}");
    expect(screen.getByText(`${backend.books.length} books selected`)).toBeTruthy();
    await onlyRead(user);
    const read = backend.books.filter((b) => b.read === "read").length;
    await waitFor(() => expect(screen.getByText(`${read} books selected`)).toBeTruthy());
  });

  it("Escape under the filters closes them, and leaves the choice", async () => {
    const { user } = await open();
    await user.keyboard("{Control>}");
    await user.click(document.querySelector<HTMLElement>(".book-card")!);
    await user.keyboard("{/Control}");
    await user.click(screen.getByRole("button", { name: /^Filters/ }));
    expect(screen.getByRole("dialog")).toBeTruthy();
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(screen.getByText("1 book selected")).toBeTruthy();
  });

  it("a book removed where the disk has no recycle bin is said to be in the library's bin", async () => {
    // (session 15: on a network share or a USB stick, the book goes to `.armarius/bin`, and the window says so)
    const backend = new Backend();
    backend.noRecycleBin = true;
    const { user } = await open(backend);
    await orderBy(user, "Title");
    await user.pointer({ keys: "[MouseRight]", target: cover("Book 005") });
    await user.click(await screen.findByRole("menuitem", { name: /^Remove from the library/ }));
    // (the user says yes to the question)
    await answer(user, "Remove");
    expect(await screen.findByText(/“Book 005” could not be moved to the recycle bin.*\.armarius\/bin/)).toBeTruthy();
    // (the recycle bin, which did not take it, is not named as where it went)
    expect(screen.queryByText(/was removed from your library/)).toBeNull();
    expect(backend.asked("books_to_each")).toEqual([{ books: [{ id: 5, uuid: "uuid-5" }], what: "remove" }]);
  });

  it("one book marked read changes that book, and the library is not asked again", async () => {
    // (the audit: one book marked read read the whole library again, 432 s at 100,000 books)
    const { user, backend } = await open(new Backend(madeUpBooks(24).map((b) => ({ ...b, read: undefined }))));
    await orderBy(user, "Title");
    await user.pointer({ keys: "[MouseRight]", target: cover("Book 005") });
    await user.click(await screen.findByRole("menuitem", { name: "Mark as read" }));
    await waitFor(() => expect(within(cover("Book 005")).getByLabelText("Read")).toBeTruthy());
    expect(backend.asked("books_to_each")).toEqual([{ books: [{ id: 5, uuid: "uuid-5" }], what: "read" }]);
    expect(backend.asked("get_library")).toHaveLength(1);
    expect(within(cover("Book 006")).queryByLabelText("Read")).toBeNull();
  });
});

describe("a shelf", () => {
  it("is made from the books chosen, holds them, and a book is taken off it from its menu", async () => {
    const { user, backend } = await open();
    await orderBy(user, "Title");
    await user.keyboard("{Control>}");
    await user.click(cover("Book 001"));
    await user.click(cover("Book 002"));
    await user.keyboard("{/Control}");
    const bar = screen.getByRole("toolbar", { name: "Selected books" });
    await user.click(within(bar).getByRole("button", { name: /^Shelves/ }));
    await user.click(await screen.findByRole("button", { name: "New shelf…" }));
    await user.type(screen.getByRole("textbox", { name: "Name of the shelf" }), "Summer{Enter}");
    await waitFor(() => expect(backend.shelves.map((s) => [s.name, s.books])).toEqual([["Summer", [1, 2]]]));

    await user.keyboard("{Escape}");
    await user.click(await screen.findByRole("button", { name: /^Summer/ }));
    expect(heading()).toBe("Summer");
    expect(document.querySelectorAll(".book-card")).toHaveLength(2);
    await user.pointer({ keys: "[MouseRight]", target: cover("Book 002") });
    await user.click(await screen.findByRole("menuitem", { name: "Take off “Summer”" }));
    await waitFor(() => expect(document.querySelectorAll(".book-card")).toHaveLength(1));
    expect(backend.asked("shelf_put").slice(-1)[0]).toMatchObject({ books: [2], on: false });
  });
});

describe("a smart shelf", () => {
  it("offers to take the search changed, only while it is still the search opened from the shelf", async () => {
    // (the audit, "Finding": the offer stayed for any search, and one click replaced the shelf's own)
    const backend = new Backend();
    backend.shelves.push({ id: "shelf-1", name: "Lark's", search: { query: "Lark", filters: {} }, pinned: true, books: [], created: "2026-12-01T00:00:00Z" });
    const { user } = await open(backend);
    const offer = "Update “Lark's” with this search";
    // (a search is kept as a shelf at the foot of "Filters")
    const shelvesMenu = async () => {
      await user.click(screen.getByRole("button", { name: /^Filters/ }));
      return screen.getByRole("dialog", { name: "Filters" });
    };

    await user.click(await within(screen.getByRole("navigation", { name: "Main navigation" })).findByRole("button", { name: /^Lark's/ }));
    await user.click(screen.getByRole("button", { name: "Change the search" }));
    expect(heading()).toBe("Library");
    expect(search().value).toBe("Lark");
    expect(within(await shelvesMenu()).queryByRole("button", { name: offer })).toBeNull();
    await user.keyboard("{Escape}");

    await user.type(search(), " Moss");
    expect(within(await shelvesMenu()).getByRole("button", { name: offer })).toBeTruthy();
    await user.keyboard("{Escape}");

    // another search typed from nothing is not the shelf's any more
    await user.clear(search());
    await user.type(search(), "Vale");
    expect(within(await shelvesMenu()).queryByRole("button", { name: offer })).toBeNull();
    expect(backend.asked("shelf_change")).toHaveLength(0);
  });
});

describe("the reader's frame", () => {
  it("opens a book in a tab over the library, goes back to the library and closes the tab", async () => {
    const backend = new Backend();
    // (the reading engine itself is not drawn by jsdom: the book's file is refused, and the frame is what is tried)
    backend.answer("book_file", () => Promise.reject({ code: "bookFileMissing", detail: "EPUB" }));
    const { user, container } = await open(backend);
    await orderBy(user, "Title");
    await user.click(cover("Book 003"));
    await user.click(await within(container.querySelector<HTMLElement>(".book-layer")!).findByRole("button", { name: "Read" }));

    const tabs = await screen.findByRole("tablist", { name: "Open books" });
    expect(within(tabs).getByRole("tab", { name: "Book 003", selected: true })).toBeTruthy();
    expect(container.querySelector("main.content")?.hasAttribute("inert")).toBe(true);
    expect(backend.asked("reading_save_tabs").slice(-1)[0]).toEqual({ tabs: ["uuid-3"], active: "uuid-3" });
    await waitFor(() => expect(backend.asked("book_file")).toEqual([{ id: 3, format: "EPUB" }]));

    expect(container.querySelector(".reading-layer")).toBeTruthy();

    // the library's tab shows the page the book was opened from, its own page here; the book
    // stays open behind it, unseen (see `bookReader.test.tsx`)
    await user.click(within(tabs).getByRole("tab", { name: "Library" }));
    expect(container.querySelector(".reading-layer")?.hasAttribute("data-away")).toBe(true);
    expect(within(container.querySelector<HTMLElement>(".book-layer")!).getByRole("button", { name: "Edit" })).toBeTruthy();
    expect(within(tabs).getByRole("tab", { name: "Book 003", selected: false })).toBeTruthy();

    await user.click(screen.getByRole("button", { name: "Close “Book 003”" }));
    expect(screen.queryByRole("tablist", { name: "Open books" })).toBeNull();
    expect(backend.asked("reading_save_tabs").slice(-1)[0]).toEqual({ tabs: [], active: null });
    await user.keyboard("{Escape}");
    await waitFor(() => expect(container.querySelector("main.content")?.hasAttribute("inert")).toBe(false));
  });

  it("finds the books left open when the window is opened again", async () => {
    const backend = new Backend().answer("reading_memory", () => ({ tabs: ["uuid-7", "uuid-9"], active: null }));
    backend.install();
    render(<App />);
    // (books being read: Armarius opens on the home page, see `home.test.tsx`)
    expect(await screen.findByRole("heading", { level: 1, name: "Home" })).toBeTruthy();
    const tabs = await screen.findByRole("tablist", { name: "Open books" });
    expect(
      within(tabs)
        .getAllByRole("tab")
        .map((tab) => tab.textContent),
    ).toEqual(["Home", "Book 007", "Book 009"]);
    expect(within(tabs).getByRole("tab", { name: "Home", selected: true })).toBeTruthy();
  });
});

describe("what happened, in one list", () => {
  /** The failure said at the top of the page (the page may say others of its own). */
  async function alertSaying(words: RegExp): Promise<HTMLElement> {
    let found: HTMLElement | undefined;
    await waitFor(() => {
      found = screen.getAllByRole("alert").find((alert) => words.test(alert.textContent ?? ""));
      expect(found).toBeTruthy();
    });
    return found!;
  }

  /** Opens the list of every message, from the button at the bottom of the menu. */
  async function messages(user: ReturnType<typeof userEvent.setup>): Promise<HTMLElement> {
    await user.click(nav("Messages"));
    return screen.findByRole("region", { name: "Messages" });
  }

  it("a save that fails in the reader is said once, not at each change, and stays in the list", async () => {
    // (the audit: the reading's place, tabs and look were not saved without a word)
    const backend = new Backend();
    backend.answer("book_file", () => Promise.reject({ code: "bookFileMissing", detail: "EPUB" }));
    backend.answer("reading_save_look", () => Promise.reject({ code: "io", detail: "disk full" }));
    const { user, container } = await open(backend);
    await orderBy(user, "Title");
    await user.click(cover("Book 003"));
    await user.click(await within(container.querySelector<HTMLElement>(".book-layer")!).findByRole("button", { name: "Read" }));
    const reader = container.querySelector<HTMLElement>(".reading-layer")!;
    await user.click(await within(reader).findByRole("button", { name: "Display" }));
    await user.click(within(reader).getByRole("radio", { name: "Night" }));
    expect((await alertSaying(/The display settings of the page were not saved/)).textContent).toMatch(/disk full/);
    await user.click(within(reader).getByRole("radio", { name: "Cream" }));
    await waitFor(() => expect(backend.asked("reading_save_look")).toHaveLength(2));

    const list = await messages(user);
    expect(within(list).getAllByText(/The display settings of the page were not saved/)).toHaveLength(1);
    expect(within(list).getByText(/disk full/)).toBeTruthy();
    // (each with its time)
    expect(within(list).getAllByRole("listitem")[0].querySelector("time")).toBeTruthy();
  });

  it("a stop that fails is said, with what the system said", async () => {
    const backend = new Backend();
    backend.answer("check_releases", checking(backend));
    backend.answer("cancel_releases", () => Promise.reject({ code: "io", detail: "the watch did not answer" }));
    const { user } = await open(backend);
    await user.click(nav("Missing books"));
    await user.click(await within(underWay()).findByRole("button", { name: "Stop: Checking for new releases" }));
    expect((await alertSaying(/The release watch could not be stopped/)).textContent).toMatch(/the watch did not answer/);
    const list = await messages(user);
    expect(within(list).getByText(/The release watch could not be stopped/)).toBeTruthy();
  });

  it("the Missing books page not checked yet says so once (session 61)", async () => {
    const { user } = await open(new Backend());
    await user.click(nav("Missing books"));
    expect(await screen.findByText("Your series have not been checked yet.")).toBeTruthy();
    expect(screen.queryByText("Not checked yet.")).toBeNull();
  });

  it("the journal of faults is copied from the list, and shown in its folder", async () => {
    const journal = "2026-12-07 10:22:01Z 0.6.0 panic: the watch made to harm at src/lib.rs:1 (main)\n";
    const backend = new Backend();
    backend.answer("check_releases", checking(backend));
    // (a command that panics answers with the code "panic": said, and pointed to the journal)
    backend.answer("cancel_releases", () => Promise.reject({ code: "panic", detail: "cancel_releases: the watch made to harm" }));
    backend.answer("faults_text", () => journal);
    backend.answer("open_faults_folder", () => null);
    const { user } = await open(backend);
    await user.click(nav("Missing books"));
    await user.click(await within(underWay()).findByRole("button", { name: "Stop: Checking for new releases" }));
    expect((await alertSaying(/The release watch could not be stopped/)).textContent).toMatch(
      /Armarius ran into an internal error: cancel_releases: the watch made to harm\. It is recorded in the error log/,
    );

    const list = await messages(user);
    await user.click(within(list).getByRole("button", { name: "Copy the error log" }));
    expect(await within(list).findByText(/The error log is copied/)).toBeTruthy();
    expect(await navigator.clipboard.readText()).toBe(journal);
    await user.click(within(list).getByRole("button", { name: "Open the error log’s folder" }));
    expect(backend.asked("open_faults_folder")).toHaveLength(1);
    // nothing in it: said, and nothing copied
    backend.answer("faults_text", () => "");
    await navigator.clipboard.writeText("before");
    await user.click(within(list).getByRole("button", { name: "Copy the error log" }));
    expect(await within(list).findByText(/The error log is empty/)).toBeTruthy();
    expect(await navigator.clipboard.readText()).toBe("before");
  });

  it("shelves that cannot be read are said, not shown as none without a word", async () => {
    const backend = new Backend();
    backend.answer("shelves", () => Promise.reject({ code: "io", detail: "shelves folder locked" }));
    const { user } = await open(backend);
    expect((await alertSaying(/The shelves could not be read/)).textContent).toMatch(/shelves folder locked/);
    const list = await messages(user);
    expect(within(list).getByText(/The shelves could not be read/)).toBeTruthy();
  });

  it("two messages one after the other are both kept: the newest shows, the one before is in the list", async () => {
    const { user } = await open();
    await user.click(nav("Shelves"));
    const name = () => screen.getByRole("textbox", { name: "Name of the shelf" });
    await user.type(name(), "Summer{Enter}");
    await screen.findByText("Shelf “Summer” created.");
    await user.type(name(), "Winter{Enter}");
    await screen.findByText("Shelf “Winter” created.");
    // the newest is at the top of the page, alone
    expect(screen.queryByText("Shelf “Summer” created.")).toBeNull();

    const list = await messages(user);
    const said = within(list)
      .getAllByRole("listitem")
      .map((item) => item.querySelector(".said-text")?.textContent);
    expect(said).toEqual(["Shelf “Winter” created.", "Shelf “Summer” created."]);
    // reached by the keyboard: the list has it on open, and Escape gives it back to the button
    expect(document.activeElement?.textContent).toBe("Messages");
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("region", { name: "Messages" })).toBeNull());
    expect(document.activeElement).toBe(nav("Messages"));
  });

  it("books added are said once, with what to do next; files to name are said at the top alone", async () => {
    // (session 57 saw "1 book added…" twice: a banner at the head of every page until closed, and the message)
    const backend = new Backend();
    backend.answer("plugin:dialog|open", () => ["D:/New/a.epub", "D:/New/b.epub"]);
    backend.answer("library_add_look", () => ({ books: 2, folders: 0 }));
    backend.answer("library_add", () => ({ added: [1, 2], duplicates: [], failed: [], ignored: 0, moved: 2, left: [], books: backend.books.slice(0, 2) }));
    const { user, container } = await open(backend);
    await user.click(screen.getByRole("button", { name: "Add books…" }));
    await waitFor(() => expect(container.querySelector(".toast .said-text")?.textContent).toMatch(/^2 books added to your library\. Each original file is now in your library/));
    // no banner at the head of the page
    expect(container.querySelector(".add-result")).toBeNull();
    // "Organize these books", from the message: the two asked about in "To organize", at once
    await user.click(within(container.querySelector<HTMLElement>(".toast")!).getByRole("button", { name: "Organize these books" }));
    await waitFor(() => expect(backend.asked("sort_collect")).toHaveLength(1));
    expect(backend.asked("sort_collect")[0].books).toEqual([1, 2]);
    expect(container.querySelector(".toast")).toBeNull();

    // a file already there: the banner names it, and the message is in the list, not shown twice
    backend.answer("library_add", () => ({
      added: [3],
      duplicates: [{ file: "D:/New/b.epub", detail: "Book 002" }],
      failed: [],
      ignored: 0,
      moved: 1,
      left: [],
      books: backend.books.slice(2, 3),
    }));
    await user.click(nav("Library"));
    await user.click(screen.getByRole("button", { name: "Add books…" }));
    const banner = await waitFor(() => container.querySelector<HTMLElement>(".add-result")!);
    expect(banner.textContent).toMatch(/1 book added to your library/);
    expect(banner.textContent).toMatch(/b\.epub\u2069: already there as “\u2068Book 002\u2069”/);
    expect(container.querySelector(".toast")).toBeNull();
    const list = await messages(user);
    expect(within(list).getByText("1 book added to your library.")).toBeTruthy();
  });

  it("the question before a whole folder is added says what will become of the books where they are", async () => {
    // (it said "removed from where they are now" for the folder of an e-reader, which keeps its books)
    const backend = new Backend();
    backend.answer("plugin:dialog|open", () => ["H:/Pratchett"]);
    const { user } = await open(backend);
    const question = async (staying: number) => {
      backend.answer("library_add_look", () => ({ books: 1200, folders: 1, staying }));
      await user.click(screen.getByRole("button", { name: "Add books…" }));
      const { says } = await questionAsked();
      await answer(user, "No");
      return says;
    };
    expect(await question(0)).toBe("1,200 books found. They will be moved into your library, each filed in its place, and removed from where they are now. Continue?");
    expect(await question(1200)).toBe("1,200 books found. They will be copied into your library, each filed in its place, and will also stay where they are now. Continue?");
    expect(await question(30)).toBe(
      "1,200 books found. They will be copied into your library, each filed in its place. Then removed from where they are now: 1,170. Left where they are: 30. Continue?",
    );
    expect(backend.asked("library_add")).toEqual([]);
  });

  it("a message said on another page leaves the bottom of the page when a book is shown to be read", async () => {
    // (session 57: "The KEPUB file was added to the book" stayed over the reader, on its foot)
    const { user, container } = await open();
    await user.click(nav("Shelves"));
    await user.type(screen.getByRole("textbox", { name: "Name of the shelf" }), "Summer{Enter}");
    await screen.findByText("Shelf “Summer” created.");
    await user.click(nav("Library"));
    await orderBy(user, "Title");
    await user.click(cover("Book 003"));
    expect(screen.getByText("Shelf “Summer” created.")).toBeTruthy();
    await user.click(await within(container.querySelector<HTMLElement>(".book-layer")!).findByRole("button", { name: "Read" }));
    await waitFor(() => expect(container.querySelector(".reading-layer:not([data-away])")).toBeTruthy());
    await waitFor(() => expect(container.querySelector(".toast")).toBeNull());
    const list = await messages(user);
    expect(within(list).getByText("Shelf “Summer” created.")).toBeTruthy();
  });

  it("“Put on” is not said for a book the index does not know", async () => {
    // (the audit, "Finding": a book the index does not know was said to be put on the shelf all the same)
    const backend = new Backend();
    backend.shelves.push({ id: "shelf-1", name: "Summer", search: null, pinned: true, books: [], created: "2026-12-01T00:00:00Z" });
    // (the index knows none of the books asked: the shelf comes back as it was)
    backend.answer("shelf_put", () => ({ ...backend.shelves[0], books: [] }));
    const { user } = await open(backend);
    await orderBy(user, "Title");
    await user.keyboard("{Control>}");
    await user.click(cover("Book 001"));
    await user.keyboard("{/Control}");
    const bar = screen.getByRole("toolbar", { name: "Selected books" });
    await user.click(within(bar).getByRole("button", { name: /^Shelves/ }));
    await user.click(await screen.findByRole("checkbox", { name: "Summer" }));
    await alertSaying(/not put on “Summer”/);
    expect(screen.queryByText("Put on “Summer”.")).toBeNull();
  });
});

describe("what is being done, in one place", () => {
  const scanned = { books: 24, added: 1, updated: 2, removed: 0, unreadable: [], duplicates: [], conflicts: [], unfinished: [], thumbsMade: 0, thumbsLeft: 0, seconds: 1 };

  it("an adding and a reading of the folder together are both there, each with how far it is, and nothing in the page", async () => {
    const backend = new Backend();
    backend.answer("plugin:dialog|open", () => ["D:/New/a.epub", "D:/New/b.epub", "D:/New/c.epub"]);
    backend.answer("library_add_look", () => ({ books: 3, folders: 0 }));
    backend.answer("library_add", () => ({ added: [1, 2, 3], duplicates: [], failed: [], ignored: 0, moved: 3, left: [], books: backend.books.slice(0, 3) }));
    backend.answer("rescan_library", () => ({ view: backend.view(), report: scanned }));
    const readDone = backend.hold("rescan_library");
    const addDone = backend.hold("library_add");
    const { user, container } = await open(backend);

    // the folder read again by hand (from the palette: a folder watched as it should be says
    // nothing in the menu), shown at once in the one place, before the Rust side says how far it
    // is (before, nothing showed until it ended)
    await user.keyboard("{Control>}k{/Control}");
    await user.click(await screen.findByRole("option", { name: /Read the folder again/ }));
    expect(within(underWay()).getByText("Reading the library folder")).toBeTruthy();
    expect(within(underWay()).getByRole("progressbar", { name: "Reading the library folder" }).getAttribute("value")).toBeNull();
    // then its bar moves as the opening's does ("library-reading", sent by `rescan_library`)
    await act(() => backend.emit("library-reading", { step: "cards", done: 6, total: 24 }));
    expect(within(underWay()).getByText("Reading the books’ details: 6 of 24")).toBeTruthy();
    expect(Number(within(underWay()).getByRole("progressbar", { name: "Reading the library folder" }).getAttribute("value"))).toBeCloseTo(6 / 24);

    await user.click(screen.getByRole("button", { name: "Add books…" }));
    await waitFor(() => expect(backend.asked("library_add")).toHaveLength(1));
    await act(() => backend.emit("library-add", [1, 3]));

    // both, in the order they began, as a list; the adding with how far it is
    const place = underWay();
    expect(within(place).getByRole("heading", { name: /Under way/ }).textContent).toMatch(/2/);
    const works = within(place)
      .getAllByRole("listitem")
      .map((item) => item.querySelector(".work-what")?.textContent);
    expect(works).toEqual(["Reading the library folder", "Adding books"]);
    expect(within(place).getByText("1 of 3")).toBeTruthy();
    expect(Number(within(place).getByRole("progressbar", { name: "Adding books" }).getAttribute("value"))).toBeCloseTo(1 / 3);
    // neither can be stopped on the Rust side: no Stop is offered
    expect(within(place).queryByRole("button", { name: /^Stop/ })).toBeNull();
    // no strip in the page's flow
    const page = container.querySelector("main")!;
    expect(page.querySelector("progress, .import-bar")).toBeNull();
    // read out by their names, not at each step
    const told = place.querySelector("[aria-live]")!;
    expect(told.textContent).toBe("Under way: Reading the library folder, Adding books");
    await act(() => backend.emit("library-add", [2, 3]));
    expect(told.textContent).toBe("Under way: Reading the library folder, Adding books");

    // each ends, and leaves its outcome in the list of messages
    await act(() => addDone());
    await waitFor(() => expect(within(underWay()).queryByText("Adding books")).toBeNull());
    expect(within(underWay()).getByText("Reading the library folder")).toBeTruthy();
    await act(() => readDone());
    await waitFor(() => expect(within(underWay()).queryByText("Reading the library folder")).toBeNull());
    await user.click(nav("Messages"));
    const list = await screen.findByRole("region", { name: "Messages" });
    const said = within(list)
      .getAllByRole("listitem")
      .map((item) => item.querySelector(".said-text")?.textContent);
    expect(said).toEqual([
      "24 books in the folder. Added: 1, changed: 2, removed: 0.",
      "3 books added to your library. Each original file is now in your library, in its place, and no longer where it was. A copy stays in the computer’s recycle bin, when the disk has one.",
    ]);
  });

  it("a work stopped there is stopped, and says how it ended", async () => {
    const backend = new Backend();
    backend.answer("check_releases", checking(backend));
    backend.answer("cancel_releases", () => true);
    const { user } = await open(backend);
    const place = underWay();
    expect(await within(place).findByText("Checking for new releases")).toBeTruthy();
    await act(() => backend.emit("releases", { kind: "progress", done: 2, total: 5, current: "Lanterns" }));
    expect(within(place).getByText("2 of 5")).toBeTruthy();
    expect(within(place).getByText("Lanterns")).toBeTruthy();

    // from any page: here, a book's series
    await user.click(nav("Series"));
    await user.click(within(underWay()).getByRole("button", { name: "Stop: Checking for new releases" }));
    expect(backend.asked("cancel_releases")).toHaveLength(1);
    expect(within(underWay()).getByRole("button", { name: "Stopping…: Checking for new releases" })).toHaveProperty("disabled", true);

    // the Rust side stops and says so: the work goes, and nothing more is said
    await act(() => backend.emit("releases", { kind: "done", summary: { startedAt: 1, finishedAt: 2, checked: 2, notFound: 0, errors: 0, cancelled: true } }));
    await waitFor(() => expect(within(underWay()).queryByText("Checking for new releases")).toBeNull());
    // (stopped by the reader: nothing more to say)
    expect(screen.queryByText(/2 checked/)).toBeNull();
  });

  it("a folder taken in shows its books as they come, after those shown, writes nothing meanwhile, and stops (session N3 of the audit)", async () => {
    // a calibre library of 24 books, chosen at the first opening
    const all = madeUpBooks(24);
    const backend = new Backend([]);
    backend.answer("get_library", () => null);
    backend.answer("plugin:dialog|open", () => "D:/Calibre Library");
    backend.answer("library_inspect", () => ({ target: "D:/Calibre Library", kind: "calibre", books: 24, files: 30, bytes: 1e8, toMove: 0 }));
    let adopted: (report: unknown) => void = () => {};
    backend.answer("library_adopt", () => new Promise((done) => (adopted = done)));
    backend.answer("cancel_library_adopt", () => null);
    backend.install();
    const user = userEvent.setup();
    render(<App />);
    await user.click(await screen.findByRole("button", { name: "Choose the folder…" }));
    await user.click(await screen.findByRole("button", { name: "Use this folder" }));
    await waitFor(() => expect(backend.asked("library_adopt")).toHaveLength(1));

    // the library is sent before its first card is written: the page goes to the Library
    await act(() => backend.emit("library-adopt", { step: "cards", done: 0, total: 24 }));
    await act(() => backend.emit("library-adopt-view", { ...backend.view(), books: 0, takingIn: true }));
    expect(await screen.findByRole("heading", { level: 1, name: /Library/ })).toBeTruthy();
    // the books come as their cards are written, those first read first
    const came = async (books: Book[], done: number) => {
      backend.books.push(...books);
      await act(() => backend.emit("library-changed", { whole: false, books, gone: [] }));
      await act(() => backend.emit("library-adopt", { step: "cards", done, total: 24 }));
    };
    await came(all.slice(0, 6), 6);
    await waitFor(() => expect(screen.getAllByRole("button", { name: /^(Read)?Book 00\d/ })).toHaveLength(6));
    const shown = () => screen.getAllByRole("button", { name: /^(Read)?Book \d{3}/ }).map((b) => b.getAttribute("aria-label") ?? b.textContent ?? "");
    const first = shown();
    // the next ones go after them, though the order chosen (most recently added) would put
    // some before: nothing moves under the pointer
    await came(all.slice(6, 12), 12);
    await waitFor(() => expect(shown()).toHaveLength(12));
    expect(shown().slice(0, 6)).toEqual(first);
    // how far it is, and its Stop, are at the bottom of the menu
    expect(within(underWay()).getByText("Books listed: 12 of 24")).toBeTruthy();

    // a book can be opened and read; what would write in the folder waits, its buttons drawn so
    await user.click(cover("Book 003"));
    expect(await screen.findByRole("button", { name: "Read" })).toHaveProperty("disabled", false);
    expect(screen.getByRole("button", { name: "Edit" })).toHaveProperty("disabled", true);
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("button", { name: "Edit" })).toBeNull());

    // stopped: what was taken in stays, the order chosen applied once, and how to go on is said
    await user.click(within(underWay()).getByRole("button", { name: "Stop: Setting up a library" }));
    expect(backend.asked("cancel_library_adopt")).toHaveLength(1);
    await act(async () =>
      adopted({ kind: "calibre", books: 12, kept: 0, moved: 0, missingFiles: [], failed: [], duplicates: [], cancelled: true, seconds: 3, view: { ...backend.view(), takenInPart: true } }),
    );
    await waitFor(() => expect(within(underWay()).queryByText("Setting up a library")).toBeNull());
    expect(screen.getAllByText("Stopped. Nothing is lost: choose the same folder again to continue.").length).toBeGreaterThan(0);
    const ordered = backend.books.slice().sort((a, b) => (b.added ?? "").localeCompare(a.added ?? "") || b.id - a.id);
    await waitFor(() => expect(shown()[0]).toMatch(new RegExp(ordered[0].title)));
    // the books can be written again
    await user.click(cover("Book 003"));
    expect(await screen.findByRole("button", { name: "Edit" })).toHaveProperty("disabled", false);
  });

  it("with the watch on request, the start shows no check of the series and no message", async () => {
    // (the audit, point 7 of session 28: "0 checked · 0 not found · 0 errors" over the page's
    // title, and "Checking for new releases" with its Stop for good, at every start)
    const backend = new Backend();
    // nothing is due: the check is over before the command answers, as on the Rust side
    backend.answer("check_releases", async () => {
      await backend.emit("releases", { kind: "done", summary: { startedAt: 1, finishedAt: 1, checked: 0, notFound: 0, errors: 0, cancelled: false, found: 0 } });
      return true;
    });
    const { container } = await open(backend);
    await waitFor(() => expect(backend.asked("check_releases")).toHaveLength(1));
    // (the window takes the command's answer in)
    await act(() => new Promise((settled) => setTimeout(settled, 0)));
    expect(within(underWay()).queryByText("Checking for new releases")).toBeNull();
    expect(container.querySelector(".said-place")?.childElementCount).toBe(0);
    expect(within(screen.getByRole("navigation", { name: "Main navigation" })).queryByRole("button", { name: /^Messages/ })).toBeNull();
  });

  it("a check that found nothing new says nothing; one that found books says how many, at the bottom of the page", async () => {
    const backend = new Backend();
    backend.answer("check_releases", checking(backend));
    const { container } = await open(backend);
    expect(await within(underWay()).findByText("Checking for new releases")).toBeTruthy();
    const summary = { startedAt: 1, finishedAt: 2, checked: 5, notFound: 1, errors: 0, cancelled: false, found: 0 };
    await act(() => backend.emit("releases", { kind: "done", summary }));
    await waitFor(() => expect(within(underWay()).queryByText("Checking for new releases")).toBeNull());
    expect(container.querySelector(".said-place")?.childElementCount).toBe(0);

    await act(() => backend.emit("releases", { kind: "progress", done: 0, total: 5, current: "Lanterns" }));
    await act(() => backend.emit("releases", { kind: "done", summary: { ...summary, found: 3 } }));
    const said = await within(container.querySelector<HTMLElement>(".said-place")!).findByRole("status");
    expect(said.textContent).toMatch(/New books in your series: 3/);
    // a series that could not be checked is said with them
    await act(() => backend.emit("releases", { kind: "done", summary: { ...summary, errors: 2 } }));
    expect(await screen.findByText("5 checked · 1 not found · 2 failed")).toBeTruthy();
  });

  it("the folder: nothing said while it is watched; when it is not, why, with “Read the folder again” beside it", async () => {
    const backend = new Backend();
    backend.view = () => ({ folder: "D:/Books", folderReachable: true, importedAt: 1, thumbsDir: "D:/Data/thumbs", books: backend.books.length, loadMs: 1, watch: { watched: true } });
    backend.answer("rescan_library", () => ({ view: backend.view(), report: scanned }));
    const { user } = await open(backend);
    // watched as it should be: nothing to say, so nothing in the menu
    expect(within(underWay()).queryByRole("status")).toBeNull();
    expect(within(underWay()).queryByRole("button", { name: "Read the folder again" })).toBeNull();

    // the system stops watching it: said where it was, and read out
    await act(() => backend.emit("library-watch", { watched: false, notWatched: { code: "watchRefused", detail: "too many folders" } }));
    const place = underWay();
    // (its own line is read out when it changes)
    expect(within(place).getByRole("status").textContent).toMatch(/cannot be watched.*too many folders/);

    // reading it again by hand: from the keyboard, beside the state
    within(place).getByRole("button", { name: "Read the folder again" }).focus();
    await user.keyboard("{Enter}");
    await waitFor(() => expect(backend.asked("rescan_library")).toHaveLength(1));
  });

  it("a conversion goes on when the book's page is closed, and can be stopped from another page", async () => {
    const backend = new Backend();
    backend.answer("convert_offers", () => [["EPUB", "AZW3"]]);
    let refuse: (error: unknown) => void = () => {};
    backend.answer("convert_book", () => new Promise((_, no) => (refuse = no)));
    backend.answer("cancel_convert", () => {
      refuse({ code: "cancelled", detail: "" });
      return null;
    });
    const { user, container } = await open(backend);
    await orderBy(user, "Title");
    await user.click(cover("Book 003"));
    const book = container.querySelector<HTMLElement>(".book-layer")!;
    // (in the menu of the file it is made from: session 49)
    await user.click(await within(book).findByRole("button", { name: "More actions · EPUB" }));
    await user.click(await screen.findByRole("menuitem", { name: "Convert to AZW3" }));
    await act(() => backend.emit("book-convert", [3, 40]));
    expect(within(underWay()).getByText("Converting to AZW3")).toBeTruthy();
    expect(within(underWay()).getByText("Book 003")).toBeTruthy();
    expect(within(underWay()).getByText("40%")).toBeTruthy();

    // the book's page is left: the conversion is still there, and stopped from the Series page
    await user.keyboard("{Escape}");
    await user.click(nav("Series"));
    await user.click(within(underWay()).getByRole("button", { name: "Stop: Converting to AZW3" }));
    expect(backend.asked("cancel_convert")).toHaveLength(1);
    await waitFor(() => expect(screen.queryByRole("region", { name: "Under way" })?.textContent ?? "").not.toMatch(/Converting/));
    // (stopped by hand: nothing failed, and nothing is said as failed)
    expect(screen.queryByRole("alert")).toBeNull();
  });
});

describe("the window shows what it asks", () => {
  // (session 25 of the audit: the wall and the table hold the books' numbers, in the order the index
  // gave them, and ask the lines of what they draw)

  /** The lines asked so far, one number per line. */
  const linesAsked = (backend: Backend) => backend.asked("library_lines").flatMap((args) => args.ids as number[]);

  it("asks the lines of the covers drawn, and chooses with Shift and Ctrl+A by numbers, asking no line", async () => {
    const backend = new Backend(madeUpBooks(600));
    const { user } = await open(backend);
    // the lines of the covers drawn and of a screen ahead, not of the 600 books
    expect(linesAsked(backend).length).toBeGreaterThan(0);
    expect(linesAsked(backend).length).toBeLessThan(200);
    await orderBy(user, "Title");
    await waitFor(() => expect(cover("Book 001")).toBeTruthy());
    const before = linesAsked(backend).length;

    await user.keyboard("{Control>}");
    await user.click(cover("Book 002"));
    await user.keyboard("{/Control}");
    await user.keyboard("{Shift>}");
    await user.click(cover("Book 006"));
    await user.keyboard("{/Shift}");
    expect(screen.getByText("5 books selected")).toBeTruthy();
    await user.click(document.body);
    await user.keyboard("{Control>}a{/Control}");
    expect(screen.getByText("600 books selected")).toBeTruthy();
    expect(linesAsked(backend).length).toBe(before);

    // an action on them all: every book, by its number and its card's id
    await user.click(within(screen.getByRole("toolbar", { name: "Selected books" })).getByRole("button", { name: "Mark as read" }));
    await waitFor(() => expect(backend.asked("books_to_each")).toHaveLength(1));
    const asked = backend.asked("books_to_each")[0].books as { id: number; uuid: string }[];
    expect(asked).toHaveLength(600);
    expect(asked.every((b) => b.uuid === `uuid-${b.id}`)).toBe(true);
  });

  it("a book changed takes its new line, and asks neither the list, nor the library, nor the shelves again", async () => {
    const { backend } = await open();
    await waitFor(() => expect(backend.asked("library_facets")).toHaveLength(1));
    const count = (cmd: string) => backend.asked(cmd).length;
    const before = Object.fromEntries(["library_ask", "library_lines", "get_library", "shelves", "library_series", "library_authors", "library_facets"].map((cmd) => [cmd, count(cmd)]));
    // a title changed: what a filter counts did not change
    const third = backend.books[2];
    await act(() => backend.emit("library-changed", { whole: false, books: [{ ...third, title: "A New Name" }], gone: [] }));
    expect(await screen.findByText("A New Name")).toBeTruthy();
    for (const [cmd, n] of Object.entries(before)) expect([cmd, count(cmd)]).toEqual([cmd, n]);
  });

  it("an event that changes what the filters count asks their lists again", async () => {
    const { backend } = await open();
    await waitFor(() => expect(backend.asked("library_facets")).toHaveLength(1));
    const asks = backend.asked("library_ask").length;
    const second = backend.books[1];
    expect(second.read).toBeUndefined();
    backend.books = backend.books.map((b) => (b.id === second.id ? { ...b, read: "read" } : b));
    await act(() => backend.emit("library-changed", { whole: false, books: [{ ...second, read: "read" }], gone: [] }));
    await waitFor(() => expect(backend.asked("library_facets")).toHaveLength(2));
    // (its mark is on its cover; the list, in the order of the books added, did not move)
    expect(cover("Read" + second.title)).toBeTruthy();
    expect(backend.asked("library_ask")).toHaveLength(asks);
  });

  it("asks words by relevance, in the window's language, and in the order chosen once one is", async () => {
    const { backend, user } = await open();
    const last = () => backend.asked("library_ask").slice(-1)[0].question as { query: string; order: string; relevance: boolean; language: string };
    await user.type(search(), "Lark");
    await waitFor(() => expect(last().query).toBe("Lark"));
    expect(last()).toMatchObject({ relevance: true, language: "en" });
    // (the stand-in ranks nothing: the order is chosen over words whose answer was not ranked)
    await orderBy(user, "Author");
    await waitFor(() => expect(last()).toMatchObject({ query: "Lark", order: "author", relevance: false, language: "en" }));
  });

  it("back finds the place by the book that was at the top, though books came since", async () => {
    const backend = new Backend(madeUpBooks(600));
    const { user, container } = await open(backend);
    const main = container.querySelector<HTMLElement>("main.content")!;
    await act(async () => {
      main.scrollTop = 6000;
    });
    const rowOf = (id: number) => container.querySelector<HTMLElement>(`.book-card[data-book="${id}"]`)?.closest<HTMLElement>(".cover-row");
    const shift = (row: HTMLElement) => Number(/translateY\((-?[\d.]+)px\)/.exec(row.style.transform)?.[1]);
    // the first cover of the row at the top of the page
    const rows = [...container.querySelectorAll<HTMLElement>(".cover-grid .cover-row")].filter((row) => shift(row) <= main.scrollTop);
    const top = rows.sort((a, b) => shift(b) - shift(a))[0];
    const first = Number(top.querySelector<HTMLElement>(".book-card")!.dataset.book);
    const scrolled = main.scrollTop;

    await user.click(nav("Series"));
    expect(heading()).toBe("Series");
    // thirty books come meanwhile, the newest: before the others in the order of the books added
    const added = madeUpBooks(630)
      .slice(600)
      .map((b) => ({ ...b, added: "2026-12-08T00:00:00+00:00" }));
    backend.books = [...backend.books, ...added];
    await act(() => backend.emit("library-changed", { whole: false, books: added, gone: [] }));

    await travel(user);
    expect(heading()).toBe("Library");
    await waitFor(() => expect(rowOf(first)).toBeTruthy());
    // the same book at the top, further down than the pixels left
    expect(main.scrollTop).toBeGreaterThan(scrolled);
    expect(shift(rowOf(first)!)).toBeLessThanOrEqual(main.scrollTop);
    expect(shift(rowOf(first)!) + 400).toBeGreaterThan(main.scrollTop);
  });
});

describe("each page asks its own question (session 26)", () => {
  /** The lines asked so far, one number per line. */
  const linesAsked = (backend: Backend) => backend.asked("library_lines").flatMap((args) => args.ids as number[]);
  const lastGroup = (backend: Backend, cmd: string) => backend.asked(cmd).slice(-1)[0]?.question as { query: string; from: number; count: number } | undefined;

  it("no command sends every book: not at opening, nor on any page", async () => {
    const backend = new Backend(madeUpBooks(3000)).install();
    const user = userEvent.setup();
    render(<App />);
    // what the library says of itself: how many books it has, not the books
    expect(await screen.findByText(/^3,000 books · /)).toBeTruthy();
    expect(backend.asked("get_library")).toHaveLength(1);
    expect((backend.view() as { books: unknown }).books).toBe(3000);
    for (const page of ["Series", "Authors", "Missing books", "To organize", "E-reader", "Library"]) {
      await user.click(nav(page));
      await act(async () => {
        await new Promise((settled) => setTimeout(settled, 0));
      });
    }
    await user.click(nav("Series"));
    await user.click(await screen.findByRole("button", { name: /^The Salt Roads/ }));
    expect(heading()).toBe("The Salt Roads");
    // (a series' page asks its own books, by their numbers)
    expect(backend.asked("library_ask").some((args) => (args.question as { filters: { series?: string } }).filters.series === "The Salt Roads")).toBe(true);
    await user.click(nav("Authors"));
    // (the authors' order by size is theirs: it was the series' "Largest", "Les plus grandes" in French; 75g)
    expect(screen.getByRole("radio", { name: "Most books" })).toBeTruthy();
    await user.click(await screen.findByRole("button", { name: /^Ada Lark/ }));
    expect(heading()).toBe("Ada Lark");
    expect(backend.asked("library_ask").some((args) => (args.question as { filters: { author?: string }; order: string }).filters.author === "Ada Lark")).toBe(true);
    // no page asked the lines of every book, nor a command that sends them all
    expect(backend.wholeAsked).toEqual([]);
    expect(new Set(linesAsked(backend)).size).toBeLessThan(3000);
    for (const args of backend.asked("library_lines")) expect((args.ids as number[]).length).toBeLessThanOrEqual(500);
  });

  it("the Series and the Authors pages ask a page of rows, and answer tag:fantasy", async () => {
    const { user, backend } = await open();
    await user.click(nav("Series"));
    expect(await screen.findByRole("button", { name: /^Lanterns/ })).toBeTruthy();
    expect(lastGroup(backend, "library_series")).toMatchObject({ query: "", from: 0 });
    expect(lastGroup(backend, "library_series")!.count).toBeLessThan(1000);
    await user.type(screen.getByRole("searchbox"), "tag:fantasy");
    await waitFor(() => expect(lastGroup(backend, "library_series")?.query).toBe("tag:fantasy"));
    // (the books tagged fantasy are of one series and one author)
    await waitFor(() => expect(screen.queryByRole("button", { name: /^Lanterns/ })).toBeNull());
    expect(screen.getByRole("button", { name: /^The Salt Roads/ })).toBeTruthy();

    await user.click(nav("Authors"));
    await user.clear(screen.getByRole("searchbox"));
    expect(await screen.findByRole("button", { name: /^Bruno Vale/ })).toBeTruthy();
    await user.type(screen.getByRole("searchbox"), "tag:fantasy");
    await waitFor(() => expect(lastGroup(backend, "library_authors")?.query).toBe("tag:fantasy"));
    await waitFor(() => expect(screen.queryByRole("button", { name: /^Bruno Vale/ })).toBeNull());
    expect(screen.getByRole("button", { name: /^Ada Lark/ })).toBeTruthy();
  });

  it("the Series page asks again after each of the three events, and only what it shows", async () => {
    const { user, backend } = await open();
    await user.click(nav("Series"));
    expect(await screen.findByRole("button", { name: /^Lanterns/ })).toBeTruthy();
    const asked = () => backend.asked("library_series").length;

    // books changed: a book put in a series the library did not have
    let before = asked();
    const first = backend.books[1];
    const moved = { ...first, series: "The Glass Isles", seriesIndex: 1 };
    backend.books = backend.books.map((b) => (b.id === first.id ? moved : b));
    await act(() => backend.emit("library-changed", { whole: false, books: [moved], gone: [] }));
    await waitFor(() => expect(asked()).toBeGreaterThan(before));
    expect(await screen.findByRole("button", { name: /^The Glass Isles/ })).toBeTruthy();

    // a book changed in what the series are not made of: not asked again
    before = asked();
    const titled = { ...backend.books[2], title: "Another Name" };
    backend.books = backend.books.map((b) => (b.id === titled.id ? titled : b));
    await act(() => backend.emit("library-changed", { whole: false, books: [titled], gone: [] }));
    expect(asked()).toBe(before);

    // books gone: the series that has no book left goes
    before = asked();
    backend.books = backend.books.filter((b) => b.id !== moved.id);
    await act(() => backend.emit("library-changed", { whole: false, books: [], gone: [moved.id] }));
    await waitFor(() => expect(asked()).toBeGreaterThan(before));
    await waitFor(() => expect(screen.queryByRole("button", { name: /^The Glass Isles/ })).toBeNull());

    // the whole library read again: the library, then the series, asked again
    before = asked();
    const libraries = backend.asked("get_library").length;
    await act(() => backend.emit("library-changed", { whole: true, books: [], gone: [] }));
    await waitFor(() => expect(backend.asked("get_library").length).toBeGreaterThan(libraries));
    await waitFor(() => expect(asked()).toBeGreaterThan(before));
  });

  it("a series' page shows the books the index answers for it, and a book changed in it", async () => {
    const { user, backend } = await open();
    await user.click(nav("Series"));
    await user.click(await screen.findByRole("button", { name: /^Lanterns/ }));
    expect(heading()).toBe("Lanterns");
    const question = backend.asked("library_ask").slice(-1)[0].question as { filters: { series?: string }; order: string };
    expect(question).toMatchObject({ filters: { series: "Lanterns" }, order: "series" });
    const one = backend.books.find((b) => b.series === "Lanterns")!;
    expect(await screen.findAllByText(one.title)).not.toHaveLength(0);
    const renamed = { ...one, title: "A Lantern Renamed" };
    backend.books = backend.books.map((b) => (b.id === one.id ? renamed : b));
    await act(() => backend.emit("library-changed", { whole: false, books: [renamed], gone: [] }));
    expect(await screen.findAllByText("A Lantern Renamed")).not.toHaveLength(0);
  });

  it("the choosing of books to organize asks the index for the books not organized, and the lines of the rows shown", async () => {
    const backend = new Backend(madeUpBooks(600).map((b) => ({ ...b, organized: b.id > 450 })));
    const { user } = await open(backend);
    await user.click(nav("To organize"));
    await user.click(await screen.findByRole("button", { name: "Organize…" }));
    // (the books never gone through, the last added first; the lines of the rows shown only)
    await waitFor(() => expect(backend.asked("library_ask").some((args) => (args.question as { filters: { organized?: boolean } }).filters.organized === false)).toBe(true));
    await waitFor(() => expect(screen.getAllByRole("checkbox").length).toBeGreaterThan(10));
    const lines = backend.asked("library_lines").flatMap((args) => args.ids as number[]);
    expect(new Set(lines).size).toBeLessThan(450);
    expect(screen.getAllByRole("checkbox").length).toBeLessThanOrEqual(200);
    // words typed: asked of the index
    await user.type(screen.getByPlaceholderText("Title, author, series, tag, summary…"), "Lark");
    await waitFor(() => expect(backend.asked("library_ask").some((args) => (args.question as { query: string }).query === "Lark")).toBe(true));
  });

  it("an e-reader plugged in marks its finished books read: their lines come with the answer, the library is not asked again", async () => {
    const backend = new Backend();
    const device = {
      root: "E:/",
      transport: "disk",
      key: "K1",
      name: "Kobo",
      profile: "kobo",
      recognised: "auto",
      formats: ["EPUB"],
      booksFolder: "",
      firmware: null,
      freeBytes: null,
      totalBytes: null,
      onDevice: [],
    };
    const second = backend.books[1];
    expect(second.read).toBeUndefined();
    backend
      .answer("devices", () => [device])
      .answer("device_shelf", () => {
        backend.books = backend.books.map((b) => (b.id === second.id ? { ...b, read: "read" } : b));
        return {
          books: [{ path: "E:/a.epub", title: second.title, authors: second.authors, book: second.id, source: "armarius", read: { status: "read", percent: 100, date: null }, outdated: [] }],
          markedRead: [second.id],
          latestFirmware: null,
          marked: [{ ...second, read: "read" }],
        };
      });
    const { user } = await open(backend);
    const libraries = backend.asked("get_library").length;
    await user.click(nav("E-reader"));
    expect(await screen.findByText("1 book finished on the e-reader is now marked as read in your library.")).toBeTruthy();
    expect(backend.asked("get_library")).toHaveLength(libraries);
    await user.click(nav("Library"));
    expect(cover("Read" + second.title)).toBeTruthy();
  });
});
