// @vitest-environment jsdom
// What was read, brought from Babelio's file (Settings › My library), drawn on the stand-in for
// Tauri. Reading the file, finding the books and writing the cards are the Rust side's: tested in
// `folder/readings.rs` and `folder/undo.rs`.
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import type { ReadingFound, ReadingsLook } from "./types";

afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

const FILE = "C:/Users/me/Downloads/Biblio_export1.csv";

async function open(seen: (online: boolean, backend: Backend) => ReadingsLook) {
  const backend = new Backend(madeUpBooks(6).map((b) => ({ ...b, read: undefined })));
  backend.answer("plugin:dialog|open", () => FILE);
  backend.answer("readings_look", (args) => seen(!!args.online, backend));
  backend.install();
  const user = userEvent.setup();
  render(<App />);
  await user.click(await screen.findByRole("button", { name: "Settings" }));
  await user.click(await screen.findByRole("button", { name: "My library" }));
  await user.click(await screen.findByRole("button", { name: "Choose the exported file…" }));
  return { backend, user };
}

const found = (backend: Backend, id: number, more: Partial<ReadingFound> = {}): ReadingFound => {
  const book = backend.books.find((b) => b.id === id)!;
  return { id, uuid: book.uuid ?? "", title: book.title, authors: book.authors, status: "read", rating: null, by: "title", sure: true, from: [book.title], ...more };
};
const nothing: ReadingsLook = { lines: 4, found: [], same: 0, missing: [], askable: 0, unanswered: false, stopped: false };
const ticked = () =>
  within(screen.getByRole("region", { name: "Reading history from Babelio" }))
    .getAllByRole<HTMLInputElement>("checkbox")
    .map((box) => box.checked);

describe("the readings kept on Babelio", () => {
  it("are shown first, asked of the BnF on the user's word, then written as one gesture", async () => {
    const { user, backend } = await open((online, backend) => ({
      ...nothing,
      found: [found(backend, 1, { rating: 4.5 }), found(backend, 2, { sure: false }), ...(online ? [found(backend, 3, { status: "reading", by: "original", from: ["Un titre (1/2)"] })] : [])],
      missing: online ? [] : [{ title: "Un titre (1/2)", author: "Durand Zoé" }],
      askable: online ? 0 : 1,
    }));
    await screen.findByText("In the file: 4 books. New for your library: 2 books.");
    // the one that is not sure is not chosen; nothing is written, and nothing asked outside
    expect(ticked()).toEqual([true, false]);
    expect(backend.asked("readings_look")).toEqual([{ path: FILE, online: false }]);
    expect(backend.asked("readings_bring")).toEqual([]);

    const release = backend.hold("readings_look");
    await user.click(screen.getByRole("button", { name: "Search by original title" }));
    await act(() => backend.emit("readings-look", [0, 1]));
    await user.click(await screen.findByRole("button", { name: "Stop: Asking the BnF for the original titles" }));
    expect(backend.asked("cancel_readings_look")).toHaveLength(1);
    await act(release);
    await screen.findByText(/found by its original title/);
    expect(ticked()).toEqual([true, false, true]);
    expect(screen.queryByRole("button", { name: "Search by original title" })).toBeNull();

    await user.click(screen.getByRole("button", { name: "Import 2 books" }));
    await waitFor(() => expect(screen.getAllByRole("status").some((s) => s.textContent?.includes("Reading history imported from Babelio: 2 books"))).toBe(true));
    expect((backend.asked("readings_bring")[0] as { books: unknown[] }).books).toEqual([
      { id: 1, uuid: backend.books[0].uuid, status: "read", rating: 4.5 },
      { id: 3, uuid: backend.books[2].uuid, status: "reading", rating: null },
    ]);
    expect(backend.books.map((b) => b.read)).toEqual(["read", undefined, "reading", undefined, undefined, undefined]);

    await user.keyboard("{Control>}z{/Control}");
    await waitFor(() => expect(backend.books.every((b) => b.read === undefined)).toBe(true));
  });

  it("chooses a book that was to check once the BnF makes it sure, and keeps out the one left out", async () => {
    const { user } = await open((online, backend) => ({
      ...nothing,
      found: [found(backend, 1), found(backend, 2, online ? { by: "original" } : { sure: false }), found(backend, 3, { sure: false })],
      askable: online ? 0 : 1,
    }));
    await screen.findByText("In the file: 4 books. New for your library: 3 books.");
    expect(ticked()).toEqual([true, false, false]);
    await user.click(screen.getAllByRole("checkbox")[0]);
    await user.click(screen.getByRole("button", { name: "Search by original title" }));
    await screen.findByText(/found by its original title/);
    expect(ticked()).toEqual([false, true, false]);
  });

  it("says a file that is not one, and a file with nothing new", async () => {
    let wrong = true;
    const { user } = await open(() => {
      if (wrong) throw { code: "notReadings", detail: FILE };
      return nothing;
    });
    expect((await screen.findByRole("alert")).textContent).toContain(`This file is not an export from Babelio: ${FILE}`);
    wrong = false;
    await user.click(screen.getByRole("button", { name: "Choose the exported file…" }));
    await screen.findByText("The file says nothing new about your library.");
    expect(screen.queryByRole("button", { name: /^Import/ })).toBeNull();
  });
});
