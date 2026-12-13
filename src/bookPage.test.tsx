// @vitest-environment jsdom
// A book's page (session 40 of the audit), drawn from `<App />` on the stand-in for Tauri: opened
// from its cover, it says what its card holds and its files; it is marked read from there, and
// Ctrl+Z takes the mark back; its author and its series open their own pages; Escape goes back
// to the wall.
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";

afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

/** Opens the window on the library, ordered by title, then the page of the book `title`. */
async function openBook(title: string, backend = new Backend(madeUpBooks(24))) {
  backend.install();
  const user = userEvent.setup();
  render(<App />);
  await screen.findByText(/^\d+ books · /);
  await user.click(screen.getByRole("button", { name: /^Sort by:/ }));
  await user.click(screen.getByRole("menuitemradio", { name: "Title" }));
  await user.click(await screen.findByRole("button", { name: new RegExp(`^(Read)?${title}(?!\\d)`) }));
  await screen.findByRole("heading", { level: 1, name: title });
  return { backend, user };
}

/** The facts of the page, as read: each term with what it says. */
function facts(): Record<string, string> {
  const list = document.querySelector(".book-page .book-facts")!;
  const out: Record<string, string> = {};
  for (const term of list.querySelectorAll("dt")) out[term.textContent ?? ""] = (term.nextElementSibling?.textContent ?? "").trim();
  return out;
}

describe("a book's page", () => {
  it("says what the card holds, and its files", async () => {
    // Book 004: Dmitri Ash, the fourth of "Lanterns"… as madeUpBooks makes it
    const { backend } = await openBook("Book 004");
    const book = backend.books.find((b) => b.title === "Book 004")!;
    expect(screen.getByRole("button", { name: book.authors[0] })).toBeTruthy();
    const said = facts();
    expect(said.Series).toContain(book.series!);
    expect(said.Series).toContain(String(book.seriesIndex));
    expect(said.Files).toMatch(/^EPUB · /);
    expect(said.Files).toContain("Attach a file…");
    expect(screen.getByText(book.tags[0])).toBeTruthy();
    expect(screen.getByRole("button", { name: "Read" })).toBeTruthy();
    // the page asked the book's own details, by its number: not the library
    expect(backend.asked("book_details").map((args) => args.id)).toContain(book.id);
  });

  it("marks the book read, says so with Undo, and Ctrl+Z takes the mark back", async () => {
    const { backend, user } = await openBook("Book 002");
    const book = backend.books.find((b) => b.title === "Book 002")!;
    expect(book.read).toBeUndefined();
    await user.click(screen.getByRole("button", { name: "Mark as read" }));
    await waitFor(() => expect(backend.asked("book_set_read")).toEqual([{ id: book.id, read: true }]));
    expect(await screen.findByRole("button", { name: "Mark as not read" })).toBeTruthy();
    await waitFor(() => expect(facts()["Reading"]).toMatch(/Read/));
    // the message at the bottom of the page says what was done, with its Undo
    expect(await within(document.querySelector<HTMLElement>(".said-place")!).findByRole("button", { name: "Undo" })).toBeTruthy();

    await user.click(document.body);
    await user.keyboard("{Control>}z{/Control}");
    await waitFor(() => expect(backend.books.find((b) => b.id === book.id)!.read).toBeUndefined());
    expect(await screen.findByRole("button", { name: "Mark as read" })).toBeTruthy();
  });

  it("opens its author's books, and its series' page", async () => {
    const { backend, user } = await openBook("Book 004");
    const book = backend.books.find((b) => b.title === "Book 004")!;
    await user.click(screen.getByRole("button", { name: book.authors[0] }));
    expect(await screen.findByRole("heading", { level: 1, name: book.authors[0] })).toBeTruthy();
    cleanup();
    const again = await openBook("Book 004");
    await again.user.click(within(document.querySelector<HTMLElement>(".book-facts")!).getByRole("button", { name: new RegExp(book.series!) }));
    expect(await screen.findByRole("heading", { level: 1, name: book.series! })).toBeTruthy();
  });

  it("Escape goes back to the wall", async () => {
    const { user } = await openBook("Book 004");
    await user.keyboard("{Escape}");
    expect(await screen.findByRole("heading", { level: 1, name: "Library" })).toBeTruthy();
    expect(screen.getByRole("button", { name: /^Book 004(?!\d)/ })).toBeTruthy();
  });
});
