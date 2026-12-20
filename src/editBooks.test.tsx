// @vitest-environment jsdom
// Several books edited at once (session 34 of the audit): the dialog of the books chosen, drawn
// whole on the stand-in for Tauri (`testing/backend.ts`), which writes the change as the Rust side
// does (`applied` in `editBooks.ts`). One write a book, a Stop between two, and the half done taken
// back in one Ctrl+Z are the Rust side's: tested in `folder/undo.rs`.
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import { NO_CHANGE, applied, tagCounts, unchanged } from "./editBooks";

afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

async function open(backend = new Backend(madeUpBooks(24))) {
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

const dialog = () => screen.getByRole("dialog");

describe("the change of several books", () => {
  it("writes what the dialog says, in the books' order, and leaves the rest", () => {
    const [a, b] = madeUpBooks(2);
    const change = { ...NO_CHANGE, tagsAdded: ["classics", " fantasy "], tagsRemoved: ["history"], series: { name: " The  Moons ", start: 4 }, rating: 3 };
    expect(applied(a, change, 0)).toMatchObject({ tags: ["fantasy", "classics"], series: "The Moons", seriesIndex: 4, rating: 6, authors: a.authors, languages: a.languages });
    expect(applied(b, change, 1)).toMatchObject({ tags: ["classics", "fantasy"], seriesIndex: 5 });
    expect(unchanged(a, { ...NO_CHANGE, tagsAdded: ["fantasy"] }, 0)).toBe(true);
    expect(unchanged(a, { ...NO_CHANGE, publisher: "Corgi" }, 0)).toBe(false);
    expect(tagCounts([a, b, a])).toEqual([
      { tag: "fantasy", count: 2 },
      { tag: "history", count: 1 },
    ]);
  });
});

describe("the dialog of the books chosen", () => {
  it("opens from the bar with the books' tags and how many have each, says what will change, and is one gesture", async () => {
    const { user, backend } = await open();
    await choose(user, "Book 001", "Book 008");
    await user.click(within(screen.getByRole("toolbar", { name: "Books chosen" })).getByRole("button", { name: "Edit…" }));
    // (the dialog is a file of its own: its first drawing waits for it)
    await screen.findByRole("dialog");
    expect(within(dialog()).getByRole("heading").textContent).toBe("Edit 8 books");
    // each of the four tags is on two of the eight books
    await user.click(within(dialog()).getByRole("button", { name: "fantasy, 2 books" }));
    await user.type(within(dialog()).getByRole("textbox", { name: "Add a tag" }), "classics{Enter}");
    expect(within(dialog()).getByRole("status").textContent).toBe("8 books will change: Tags");
    await user.click(within(dialog()).getByRole("button", { name: "Change 8 books" }));

    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    const [asked] = backend.asked("books_edit") as { books: { id: number }[]; change: Record<string, unknown> }[];
    expect(asked.books.map((b) => b.id)).toEqual([1, 2, 3, 4, 5, 6, 7, 8]);
    // a field left alone is not sent
    expect(asked.change).toEqual({ ...NO_CHANGE, tagsAdded: ["classics"], tagsRemoved: ["fantasy"] });
    const tagged = () => backend.books.slice(0, 8).map((b) => b.tags.join());
    expect(tagged()).toEqual(["classics", "history,classics", "poetry,classics", "mystery,classics", "classics", "history,classics", "poetry,classics", "mystery,classics"]);
    await waitFor(() => expect(screen.getAllByRole("status").some((s) => s.textContent?.includes("Edited: 8 books"))).toBe(true));

    await user.keyboard("{Control>}z{/Control}");
    await waitFor(() => expect(tagged()).toEqual(["fantasy", "history", "poetry", "mystery", "fantasy", "history", "poetry", "mystery"]));
    expect(backend.asked("gesture_turn")).toEqual([{ back: true, number: null }]);
  });

  it("opens with E, numbers a series from a start, and sends nothing else", async () => {
    const { user, backend } = await open();
    await choose(user, "Book 002", "Book 004");
    await user.keyboard("e");
    await screen.findByRole("dialog");
    expect(within(dialog()).getByRole("heading").textContent).toBe("Edit 3 books");
    await user.type(within(dialog()).getByRole("textbox", { name: "Series" }), "The Moons");
    const number = within(dialog()).getByRole("textbox", { name: "Number" });
    await user.clear(number);
    await user.type(number, "4");
    expect(within(dialog()).getByRole("status").textContent).toBe("3 books will change: Series");
    await user.click(within(dialog()).getByRole("button", { name: "Change 3 books" }));
    await waitFor(() => expect(backend.asked("books_edit")).toHaveLength(1));
    expect((backend.asked("books_edit")[0] as { change: unknown }).change).toEqual({ ...NO_CHANGE, series: { name: "The Moons", start: 4 } });
    expect(backend.books.slice(1, 4).map((b) => [b.series, b.seriesIndex])).toEqual([
      ["The Moons", 4],
      ["The Moons", 5],
      ["The Moons", 6],
    ]);
  });

  it("opens from the right-click menu for the book pointed at; Escape closes it and writes nothing", async () => {
    const { user, backend } = await open();
    await user.pointer({ keys: "[MouseRight]", target: cover("Book 005") });
    await user.click(await screen.findByRole("menuitem", { name: /^Edit…/ }));
    await screen.findByRole("dialog");
    expect(within(dialog()).getByRole("heading").textContent).toBe("Edit “Book 005”");
    // nothing changed yet: nothing to write
    expect(
      within(dialog())
        .getByRole("button", { name: /^Change/ })
        .hasAttribute("disabled"),
    ).toBe(true);
    await user.click(within(dialog()).getByRole("radio", { name: "5 stars" }));
    expect(within(dialog()).getByRole("status").textContent).toBe("1 book will change: My rating");
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(backend.asked("books_edit")).toEqual([]);
  });

  it("applies with Enter in a field, and the key opens no book", async () => {
    const { user, backend } = await open();
    await choose(user, "Book 001", "Book 002");
    await user.keyboard("e");
    await screen.findByRole("dialog");
    await user.type(within(dialog()).getByRole("textbox", { name: "Add a tag" }), "classics{Enter}{Enter}");
    await waitFor(() => expect(backend.asked("books_edit")).toHaveLength(1));
    await new Promise((settled) => setTimeout(settled, 10));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.getByRole("toolbar", { name: "Books chosen" })).toBeTruthy();
    expect(backend.asked("book_details")).toEqual([]);
  });

  it("says so when every book is like that already", async () => {
    const { user } = await open();
    await choose(user, "Book 001", "Book 002");
    await user.keyboard("e");
    await screen.findByRole("dialog");
    await user.click(within(dialog()).getByRole("radio", { name: "No rating" }));
    expect(within(dialog()).getByRole("status").textContent).toBe("Every book is like this already");
    expect(
      within(dialog())
        .getByRole("button", { name: /^Change/ })
        .hasAttribute("disabled"),
    ).toBe(true);
  });

  it("sets the rating by the five stars of a book's page, with No change and No rating beside them", async () => {
    const { user } = await open();
    await choose(user, "Book 001", "Book 003");
    await user.keyboard("e");
    await screen.findByRole("dialog");
    const rating = within(dialog()).getByRole("radiogroup", { name: "My rating" });
    const radios = within(rating).getAllByRole("radio");
    // one way to set it, as on a book's page: no row of chips of stars
    expect(radios.map((r) => r.getAttribute("aria-label") ?? r.textContent)).toEqual(["No change", "1 star", "2 stars", "3 stars", "4 stars", "5 stars", "No rating"]);
    expect(within(rating).getByRole("radio", { name: "No change" }).getAttribute("aria-checked")).toBe("true");
    await user.click(within(rating).getByRole("radio", { name: "4 stars" }));
    expect(within(rating).getByRole("radio", { name: "4 stars" }).getAttribute("aria-checked")).toBe("true");
    expect(within(dialog()).getByRole("status").textContent).toBe("3 books will change: My rating");
    // and back to leaving it alone
    await user.click(within(rating).getByRole("radio", { name: "No change" }));
    expect(within(dialog()).getByRole("status").textContent?.trim()).toBe("");
  });

  it("shows a long edit under way, with a Stop", async () => {
    const { user, backend } = await open();
    await choose(user, "Book 001", "Book 008");
    await user.keyboard("e");
    await screen.findByRole("dialog");
    await user.click(within(dialog()).getByRole("radio", { name: "3 stars" }));
    const release = backend.hold("books_edit");
    await user.click(within(dialog()).getByRole("button", { name: "Change 8 books" }));
    await act(() => backend.emit("books-each", [120, 300]));
    expect(await screen.findByText("Editing books")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Stop: Editing books" }));
    expect(backend.asked("cancel_books_to_each")).toHaveLength(1);
    await act(release);
    await waitFor(() => expect(screen.queryByText("Editing books")).toBeNull());
  });
});
