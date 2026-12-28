// @vitest-environment jsdom
// The books chosen, the covers, "My choice" (session N2 of the audit, the maintainer's points 5 to
// 9 on 0.8.0): "Organize…" is a button of the bar of the books chosen; organizing books chosen
// elsewhere goes straight to their batch, with its Stop; "Change the cover…" stands by the cover
// and what it finds takes the focus; a cover, the book's own or one of its reserve, is deleted and
// Ctrl+Z brings it back; "My choice" shows a long title and a series' number whole. Drawn whole on
// the stand-in for Tauri (`testing/backend.ts`); where a deleted cover goes on the disk, and how it
// comes back, is the Rust side's (`folder/undo.rs`).
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";

afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

/** The window on the library, in the order of titles. */
async function open(backend = new Backend(madeUpBooks(24))) {
  backend.install();
  // what the sources hold of a book's cover: nothing, said at once
  backend.answer("book_cover_search", () => ({ covers: [], recommended: null, current: { w: 600, h: 900 }, warnings: [] }));
  const user = userEvent.setup();
  render(<App />);
  await screen.findByText(/^\d+ books · /);
  await user.click(screen.getByRole("button", { name: /^Sort by:/ }));
  await user.click(screen.getByRole("menuitemradio", { name: "Title" }));
  return { backend, user };
}

const cover = (title: string) => screen.getByRole("button", { name: new RegExp(`^(Read)?${title}(?!\\d)`) });

async function openBook(title: string, backend?: Backend) {
  const opened = await open(backend);
  await opened.user.click(cover(title));
  await screen.findByRole("heading", { level: 1, name: title });
  return opened;
}

const idOf = (backend: Backend, title: string) => backend.books.find((b) => b.title === title)!.id;

/** "Organize this book…", in the menu "⋯" of a book's page (session 49). */
async function organizeFromPage(user: ReturnType<typeof userEvent.setup>) {
  await user.click(within(document.querySelector<HTMLElement>(".book-side")!).getByRole("button", { name: "More actions" }));
  await user.click(await screen.findByRole("menuitem", { name: "Organize this book…" }));
}

describe("the books chosen, organized", () => {
  it("has “Organize…” in the bar, which asks the sources about them at once", async () => {
    const { backend, user } = await open();
    const asked = backend.hold("sort_collect");
    await user.keyboard("{Control>}");
    await user.click(cover("Book 003"));
    await user.click(cover("Book 005"));
    await user.keyboard("{/Control}");
    const bar = screen.getByRole("toolbar", { name: "Selected books" });
    await user.click(within(bar).getByRole("button", { name: "Organize…" }));
    // no page that chooses books: the sources are asked, with the progress and the Stop
    await waitFor(() => expect(backend.asked("sort_collect")).toHaveLength(1));
    expect((backend.asked("sort_collect")[0].books as number[]).sort()).toEqual([idOf(backend, "Book 003"), idOf(backend, "Book 005")].sort());
    expect(screen.getByRole("button", { name: "Stop" })).toBeTruthy();
    expect(screen.queryByRole("heading", { name: "Books to organize" })).toBeNull();
    await asked();
    // the batch, its two books to check
    expect(await screen.findByText("2 books")).toBeTruthy();
    expect(screen.getAllByRole("button", { name: /Book 00[35]/ }).length).toBeGreaterThanOrEqual(2);
  });

  it("from a book's page goes straight to the batch; stopped, it shows the book ticked", async () => {
    const { backend, user } = await openBook("Book 007");
    let refuse: (why: unknown) => void = () => {};
    backend.answer("sort_collect", () => new Promise((_, no) => (refuse = no)));
    backend.answer("cancel_sort_collect", () => {
      refuse({ code: "cancelled", detail: "" });
      return null;
    });
    await organizeFromPage(user);
    await waitFor(() => expect(backend.asked("sort_collect")).toEqual([{ name: "Book 007", books: [idOf(backend, "Book 007")] }]));
    expect(screen.getByRole("heading", { level: 1, name: "Book 007" })).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Stop" }));
    expect(backend.asked("cancel_sort_collect")).toHaveLength(1);
    // the page that chooses books, the book ticked, to be asked about again
    expect(await screen.findByRole("heading", { name: "Books to organize" })).toBeTruthy();
    expect(screen.getByRole("alert").textContent).toContain("Stopped.");
    await waitFor(() => expect(screen.getByRole("checkbox", { name: /Book 007/ })).toHaveProperty("checked", true));
    expect(screen.getByRole("button", { name: "Search the sources for 1 book" })).toHaveProperty("disabled", false);
  });
});

describe("a book's covers", () => {
  it("“Change the cover…” stands by the cover, and what it finds takes the focus", async () => {
    const { user } = await openBook("Book 002");
    const side = document.querySelector(".book-page .book-side")!;
    const change = within(side as HTMLElement).getByRole("button", { name: "Change the cover…" });
    // right under the cover, before "Read" and the rest of the column
    const read = within(side as HTMLElement).getByRole("button", { name: "Read" });
    expect(change.compareDocumentPosition(read) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(change.previousElementSibling?.className).toContain("cover-zoom");
    await user.click(change);
    const heading = await screen.findByRole("heading", { level: 2, name: "Cover" });
    await waitFor(() => expect(document.activeElement).toBe(heading));
    expect(await screen.findByText("No cover found online for this book.")).toBeTruthy();
  });

  it("deletes one of the reserve, then the book's own, and Ctrl+Z brings it back", async () => {
    const backend = new Backend(madeUpBooks(24));
    const id = idOf(backend, "Book 002");
    backend.spares.set(id, ["extras/cover-reserve.jpg", "extras/cover-reserve-2.jpg"]);
    // (sharpening is offered for the cover the book has, as the Rust side answers)
    backend.answer("book_enhance_status", () => {
      const has = backend.books.find((b) => b.id === id)!.hasCover;
      return { supported: true, installed: true, downloadBytes: 0, cover: has ? { w: 600, h: 900 } : null, small: has, blurry: false, margins: false, engine: has };
    });
    const { user } = await openBook("Book 002", backend);
    // (the reserve, and deleting the cover, are with what changes it: session 49)
    await user.click(screen.getByRole("button", { name: "Change the cover…" }));
    const spares = await screen.findByRole("heading", { name: "Covers in reserve" });
    const box = spares.parentElement!;
    await waitFor(() => expect(within(box).getAllByRole("button", { name: /^Delete · / })).toHaveLength(2));
    await user.click(within(box).getByRole("button", { name: "Delete · 401 × 600" }));
    expect(backend.asked("book_delete_cover")).toEqual([{ id, spare: "extras/cover-reserve-2.jpg" }]);
    await waitFor(() => expect(within(box).getAllByRole("button", { name: /^Delete · / })).toHaveLength(1));
    expect(backend.spares.get(id)).toEqual(["extras/cover-reserve.jpg"]);

    // the book's own: none taken from the reserve in its place
    await user.click(screen.getByRole("button", { name: "Delete the cover" }));
    expect(backend.asked("book_delete_cover")[1]).toEqual({ id, spare: null });
    expect(await screen.findByText("Cover deleted: “Book 002”")).toBeTruthy();
    await waitFor(() => expect(screen.queryByRole("button", { name: "Delete the cover" })).toBeNull());
    expect(backend.books.find((b) => b.id === id)!.hasCover).toBe(false);
    expect(backend.asked("book_use_spare")).toEqual([]);
    await waitFor(() => expect(screen.queryByRole("button", { name: "Sharpen this cover" })).toBeNull());

    await user.keyboard("{Control>}z{/Control}");
    await waitFor(() => expect(backend.books.find((b) => b.id === id)!.hasCover).toBe(true));
    expect(await screen.findByRole("button", { name: "Delete the cover" })).toBeTruthy();
    // the cover that is back can be sharpened again
    expect(await screen.findByRole("button", { name: "Sharpen this cover" })).toBeTruthy();
  });
});

describe("the covers of a book being organized", () => {
  it("deletes one of the reserve and the book's own without leaving the page, and Ctrl+Z brings it back", async () => {
    const backend = new Backend(madeUpBooks(24));
    const id = idOf(backend, "Book 004");
    backend.spares.set(id, ["extras/cover-reserve.jpg", "extras/cover-reserve-2.jpg"]);
    // (sharpening is offered for the cover the book has, as the Rust side answers)
    backend.answer("book_enhance_status", () => {
      const has = backend.books.find((b) => b.id === id)!.hasCover;
      return { supported: true, installed: true, downloadBytes: 0, cover: has ? { w: 600, h: 900 } : null, small: has, blurry: false, margins: false, engine: has };
    });
    const { user } = await openBook("Book 004", backend);
    await organizeFromPage(user);
    const covers = await screen.findByRole("radiogroup", { name: "Cover" });
    await user.click(await within(covers).findByRole("button", { name: "Delete · 401 × 600" }));
    expect(backend.asked("book_delete_cover")).toEqual([{ id, spare: "extras/cover-reserve-2.jpg" }]);
    await waitFor(() => expect(within(covers).getAllByRole("button", { name: /^Delete · / })).toHaveLength(1));
    expect(await screen.findByText("Cover deleted: “Book 004”", { exact: false })).toBeTruthy();

    // the book's own: none taken from the reserve in its place, and its size is no longer said
    await user.click(within(covers).getByRole("button", { name: "Delete the cover" }));
    expect(backend.asked("book_delete_cover")[1]).toEqual({ id, spare: null });
    await waitFor(() => expect(within(covers).queryByRole("button", { name: "Delete the cover" })).toBeNull());
    await waitFor(() => expect(within(covers).queryByText(/600 × 900/)).toBeNull());
    expect(backend.asked("book_use_spare")).toEqual([]);
    await waitFor(() => expect(screen.queryByRole("button", { name: "Sharpen this cover" })).toBeNull());

    await user.keyboard("{Control>}z{/Control}");
    expect(await within(covers).findByRole("button", { name: "Delete the cover" })).toBeTruthy();
    expect(await within(covers).findByText(/600 × 900/)).toBeTruthy();
    expect(await screen.findByRole("button", { name: "Sharpen this cover" })).toBeTruthy();
  });
});

describe("“My choice”", () => {
  it("shows a title of 120 letters and the number 12.5 whole", async () => {
    const { user } = await openBook("Book 004");
    await organizeFromPage(user);
    const own = await screen.findByRole("radio", { name: "Title · My choice" });
    await user.click(own);
    const title = screen.getByRole("textbox", { name: "Title" }) as HTMLTextAreaElement;
    // in sight and with the focus, to be typed in at once
    await waitFor(() => expect(document.activeElement).toBe(title));
    // a box of several lines: the title is read whole, however long
    expect(title.tagName).toBe("TEXTAREA");
    expect(title.value).toHaveLength(120);
    // Enter adds no line: the value stays one line
    await user.click(title);
    await user.keyboard("{End}{Enter}!");
    expect(title.value).toHaveLength(121);
    expect(title.value).not.toContain("\n");

    await user.click(screen.getByRole("radio", { name: "Series · My choice" }));
    const series = screen.getByRole("textbox", { name: "Series" }) as HTMLTextAreaElement;
    expect(series.tagName).toBe("TEXTAREA");
    expect(series.value).toBe("The Salt Roads");
    expect((screen.getByRole("textbox", { name: "Series · Number" }) as HTMLInputElement).value).toBe("12.5");
  });
});
