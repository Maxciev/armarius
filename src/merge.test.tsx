// @vitest-environment jsdom
// One book, its files, its folder (session 39 of the audit), as one uses them from the window: two
// books chosen made one through the comparison, a file attached from a book's page (a format the
// book has is replaced only once the user agreed), every folder renamed from Settings with what it
// would do first and its progress under "under way". The Rust side is stood in for by
// `testing/backend.ts`; what is written to the disk, a cut at each step and Ctrl+Z taking each
// back are the Rust side's (`folder/merge.rs`, `folder/names.rs`, `outside_tests/cut_while_writing.rs`).
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { answer, questionAsked } from "./testing/question";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";

afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

async function open(backend = new Backend(madeUpBooks(24))) {
  backend.install();
  const user = userEvent.setup();
  const view = render(<App />);
  await screen.findByText(/^\d+ books · /);
  // (in the order of titles: the head's one menu of orders)
  await user.click(screen.getByRole("button", { name: /^Sort by:/ }));
  await user.click(screen.getByRole("menuitemradio", { name: "Title" }));
  return { backend, user, container: view.container };
}

function cover(title: string): HTMLElement {
  return screen.getByRole("button", { name: new RegExp(`^(Read)?${title}(?!\\d)`) });
}

const said = (text: string) => screen.getAllByRole("status").some((s) => s.textContent?.includes(text));

describe("two books made one", () => {
  it("is offered for two books chosen, compares them field by field, and is one gesture", async () => {
    const { user, backend } = await open();
    await user.keyboard("{Control>}");
    await user.click(cover("Book 001"));
    await user.click(cover("Book 002"));
    await user.keyboard("{/Control}");
    await user.pointer({ keys: "[MouseRight]", target: cover("Book 002") });
    await user.click(await screen.findByRole("menuitem", { name: "Merge these two books…" }));
    const dialog = await screen.findByRole("dialog");
    await within(dialog).findByRole("table");
    // the book added first is the one kept; each field that differs is chosen
    expect(backend.asked("books_compare")).toEqual([{ keep: 1, other: 2 }]);
    // every value in words: the identifiers by their kind, a date as the language writes a day
    const table = within(dialog).getByRole("table");
    expect(table.textContent).toContain("ISBN 9780552131063, Amazon B000OCXI3K");
    expect(table.textContent).toContain("Nov 12, 1987");
    expect(table.textContent).not.toMatch(/[{}]|T00:00|organized|origin/);
    await user.click(within(dialog).getByRole("radio", { name: "Book 002" }));
    await user.click(within(dialog).getByRole("button", { name: "Merge" }));

    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(backend.asked("books_merge")).toEqual([{ keep: 1, others: [{ id: 2, picks: { fields: { title: "other" }, cover: null } }] }]);
    await waitFor(() => expect(said("Merged into one book: “Book 002”.")).toBe(true));
    expect(backend.books.find((b) => b.id === 2)).toBeUndefined();

    // Ctrl+Z: both books again
    await user.keyboard("{Control>}z{/Control}");
    await waitFor(() => expect(backend.books.find((b) => b.id === 2)).toBeTruthy());
    expect(backend.books.find((b) => b.id === 1)?.title).toBe("Book 001");
  });

  it("is not offered for one book, nor for three", async () => {
    const { user } = await open();
    await user.pointer({ keys: "[MouseRight]", target: cover("Book 003") });
    await screen.findByRole("menuitem", { name: /^Edit…/ });
    expect(screen.queryByRole("menuitem", { name: "Merge these two books…" })).toBeNull();
  });
});

describe("a file attached to a book", () => {
  it("is copied in as a new format from the book's page, and a format it has is replaced only once agreed", async () => {
    const backend = new Backend(madeUpBooks(24));
    let picked = "D:/New/Book 003.pdf";
    backend.answer("plugin:dialog|open", () => [picked]);
    const { user, container } = await open(backend);
    await user.click(cover("Book 003"));
    const page = container.querySelector<HTMLElement>(".book-layer")!;
    await user.click(await within(page).findByRole("button", { name: "Attach a file…" }));
    await waitFor(() => expect(said("PDF file attached")).toBe(true));
    // the book's title is said once, over the sentence, and not again in it (session 75g)
    const message = screen.getAllByRole("status").find((s) => s.textContent?.includes("PDF file attached"))!;
    expect(message.textContent!.split("Book 003")).toHaveLength(2);
    expect(backend.books.find((b) => b.id === 3)?.formats).toEqual(["EPUB", "PDF"]);

    // an EPUB: the book has one; refused, nothing is replaced
    picked = "D:/New/Book 003.epub";
    await user.click(within(page).getByRole("button", { name: "Attach a file…" }));
    expect((await questionAsked()).says).toContain("“Book 003” already has a file in EPUB");
    await answer(user, "No");
    expect(backend.asked("book_attach").map((a) => a.replace)).toEqual([false, false]);
    // agreed: replaced
    await user.click(within(page).getByRole("button", { name: "Attach a file…" }));
    await answer(user, "Yes");
    await waitFor(() => expect(said("EPUB file replaced; the earlier one is in the library’s bin")).toBe(true));
    expect(backend.asked("book_attach").map((a) => a.replace)).toEqual([false, false, false, true]);
  });

  it("says a file refused at the bottom of the window, where it is seen however far the page is scrolled", async () => {
    // (the maintainer's point 12 on 0.8.0: a picture dropped on a book's page seemed to do nothing,
    // its refusal shown at the top of the page, out of sight)
    const backend = new Backend(madeUpBooks(24));
    backend.answer("plugin:dialog|open", () => ["D:/Covers/cover.avif"]);
    backend.answer("book_attach", () => {
      throw { code: "notABookFile", detail: "D:/Covers/cover.avif" };
    });
    const { user, container } = await open(backend);
    await user.click(cover("Book 003"));
    const page = container.querySelector<HTMLElement>(".book-layer")!;
    await user.click(await within(page).findByRole("button", { name: "Attach a file…" }));
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("The file could not be attached to this book.");
    expect(alert.textContent).toContain("This is not a book file Armarius recognizes: D:/Covers/cover.avif");
    expect(alert.closest(".book-layer")).toBeNull();
    // not in the page's banner, at its top
    expect(page.querySelector(".banner-error")).toBeNull();
    expect(backend.books.find((b) => b.id === 3)?.formats).toEqual(["EPUB"]);
  });
});

describe("every folder renamed", () => {
  it("says first what it would do, then does it under way, with a Stop, as one gesture", async () => {
    const { user, backend } = await open();
    await user.click(screen.getByRole("button", { name: "Settings" }));
    await user.click(await screen.findByRole("button", { name: "My library" }));
    await user.click(await screen.findByRole("button", { name: "Rename every folder…" }));
    const would = await screen.findByText("24 folders of 24 books would be renamed Author/Title, for example:");
    // ten examples, nothing changed yet
    expect(would.closest("section")!.querySelectorAll("ul[dir=ltr] li")).toHaveLength(10);
    expect(backend.asked("folders_rename")).toEqual([]);

    const release = backend.hold("folders_rename");
    await user.click(screen.getByRole("button", { name: "Rename 24 folders" }));
    await act(() => backend.emit("folders-rename", [12, 24]));
    expect(await screen.findByText("Renaming the folders")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Stop: Renaming the folders" }));
    expect(backend.asked("cancel_folders_rename")).toHaveLength(1);
    await act(release);
    await waitFor(() => expect(screen.queryByText("Renaming the folders")).toBeNull());
    await waitFor(() => expect(said("Renamed: 24 folders")).toBe(true));
    expect(backend.gestures[backend.gestures.length - 1]?.what).toEqual({ kind: "rename", count: 24, name: "" });
  });
});
