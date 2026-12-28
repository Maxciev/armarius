// @vitest-environment jsdom
// "To organize" (session 51 of the audit): the page begins with what can be done, one line and
// one button each, and shows nothing at nought; "Organize…" proposes the next fifty books never
// organized; the certain are accepted in one gesture, the doubtful seen one by one with the
// keyboard; from the page to fifty books written is five clicks at most when nothing is doubtful,
// and what was written is taken back from where it was said. "Open a batch folder…" is in the
// palette alone. Drawn whole on the stand-in for Tauri (`testing/backend.ts`); what writing a
// batch and taking it back do on the disk is the Rust side's (`folder/apply.rs`).
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, madeUpBatch, madeUpBooks, takeInstalled } from "./testing/backend";
import type { Book } from "./types";

afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

const menuColumn = () => screen.getByRole("navigation", { name: "Main navigation" });
const boxes = () => [...document.querySelectorAll<HTMLInputElement>(".reader-list input[type=checkbox]")];
const ticked = () => boxes().filter((b) => b.checked);
const queue = () => screen.getByRole("complementary", { name: "Books of the batch" });

/** The window on "To organize". */
async function openPage(backend: Backend) {
  backend.install();
  const user = userEvent.setup();
  render(<App />);
  await screen.findByText(/^\d+ books · /);
  await user.click(within(menuColumn()).getByRole("button", { name: /^To organize/ }));
  await screen.findByRole("heading", { level: 1, name: "To organize" });
  return user;
}

describe("the page of “To organize”", () => {
  it("begins with what can be done, one line and one button each, and nothing at nought", async () => {
    const backend = new Backend(madeUpBooks(12));
    backend.smallCovers = [2, 5, 7];
    await openPage(backend);
    await waitFor(() => expect(document.querySelectorAll(".sort-task")).toHaveLength(2));
    const [organize, covers] = [...document.querySelectorAll<HTMLElement>(".sort-task")];
    expect(organize.textContent).toContain("12 books of your library have not been organized yet.");
    expect(
      within(organize)
        .getAllByRole("button")
        .map((b) => b.textContent),
    ).toEqual(["Organize…"]);
    expect(covers.textContent).toContain("3 covers are not in high definition.");
    expect(within(covers).getAllByRole("button")).toHaveLength(1);
    // no book twice: neither its line nor its section; no page of explanations, no batch folder
    expect(screen.queryByRole("heading", { name: "Duplicates" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Open a batch folder…" })).toBeNull();
    expect(screen.queryByText(/prepared outside Armarius/)).toBeNull();
  });

  it("says how many books seem to be there twice, and its button brings their section into sight", async () => {
    const backend = new Backend(madeUpBooks(6));
    const twin = (book: Book) => ({ book, files: [{ format: "EPUB", size: 1e6 }], hasDescription: false });
    backend.answer("duplicates_find", () => [{ books: [twin(backend.books[0]), twin(backend.books[1])], reasons: ["sameTitleAuthor"], cautions: [], keep: 1, keepWhy: [] }]);
    const user = await openPage(backend);
    const line = await waitFor(() => [...document.querySelectorAll<HTMLElement>(".sort-task")].find((l) => l.textContent?.includes("1 duplicate to look at"))!);
    await user.click(within(line).getByRole("button", { name: "See them" }));
    expect(document.activeElement).toBe(screen.getByRole("heading", { name: "Duplicates" }));
  });

  it("says when every book is organized, and offers nothing to do", async () => {
    const backend = new Backend(madeUpBooks(6).map((b): Book => ({ ...b, organized: true })));
    await openPage(backend);
    expect(await screen.findByText("Every book of your library has been organized.")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Organize…" })).toBeNull();
  });

  it("has “Open a batch folder…” in the palette, which opens the batch on this page", async () => {
    const backend = new Backend(madeUpBooks(8));
    backend.answer("plugin:dialog|open", () => "D:/Batches/one");
    backend.answer("sort_open_batch", () => madeUpBatch("From the scripts", backend.books.slice(0, 2)));
    const user = await openPage(backend);
    await user.keyboard("{Control>}k{/Control}");
    await user.click(await screen.findByRole("option", { name: /Open a batch folder…/ }));
    await waitFor(() => expect(backend.asked("sort_open_batch")).toEqual([{ folder: "D:/Batches/one" }]));
    expect(await screen.findByRole("heading", { level: 1, name: "From the scripts" })).toBeTruthy();
  });
});

describe("organizing fifty books", () => {
  it("takes four clicks from the page to fifty books written, and the page takes them back", async () => {
    const backend = new Backend(madeUpBooks(60));
    const user = await openPage(backend);
    let clicks = 0;
    const click = async (element: HTMLElement) => {
      clicks++;
      await user.click(element);
    };

    // 1. "Organize…": the next fifty never organized, ticked
    await click(await screen.findByRole("button", { name: "Organize…" }));
    await screen.findByRole("heading", { name: "Books to organize" });
    await waitFor(() => expect(ticked()).toHaveLength(50));
    // 2. the sources asked about them
    await click(screen.getByRole("button", { name: "Search the sources for 50 books" }));
    await waitFor(() => expect(backend.asked("sort_collect")).toHaveLength(1));
    const asked = backend.asked("sort_collect")[0].books as number[];
    expect(asked).toHaveLength(50);
    // 3. every certain book accepted in one gesture: nothing written yet
    await click(await screen.findByRole("button", { name: "Accept the 50 certain books" }));
    await waitFor(() => expect(backend.asked("sort_set_choice")).toHaveLength(50));
    expect(backend.asked("sort_apply")).toEqual([]);
    expect(backend.books.filter((b) => b.organized)).toEqual([]);
    // 4. written
    await click(screen.getAllByRole("button", { name: "Write 50 validated books" })[0]);
    await waitFor(() => expect(backend.asked("sort_apply")).toHaveLength(1));
    expect(clicks).toBeLessThanOrEqual(5);
    expect(
      backend.books
        .filter((b) => b.organized)
        .map((b) => b.id)
        .sort((a, b) => a - b),
    ).toEqual([...asked].sort((a, b) => a - b));

    // the page says it can be taken back, where it was done, and takes it back
    const said = await screen.findByText("50 books written into your library. Their earlier cards and covers are kept: they can be taken back.");
    await user.click(within(said.closest(".banner") as HTMLElement).getByRole("button", { name: "Take the 50 books back" }));
    expect(await screen.findByText("50 books put back as they were.")).toBeTruthy();
    expect((backend.asked("sort_revert").map((a) => a.book) as number[]).sort((a, b) => a - b)).toEqual([...asked].sort((a, b) => a - b));
    expect(backend.books.filter((b) => b.organized)).toEqual([]);
    expect(backend.books.every((b) => b.title === `Book ${String(b.id).padStart(3, "0")}`)).toBe(true);
    // back to check in the batch: they can be accepted again
    expect(await screen.findByRole("button", { name: "Accept the 50 certain books" })).toBeTruthy();
  });

  // (session 75g of the audit: a book written whose choice the batch could not note was listed
  // among the books "that could not be written", which it was)
  it("says apart the books written whose choice the batch could not note", async () => {
    const backend = new Backend(madeUpBooks(60));
    const user = await openPage(backend);
    await user.click(await screen.findByRole("button", { name: "Organize…" }));
    await waitFor(() => expect(ticked()).toHaveLength(50));
    await user.click(screen.getByRole("button", { name: "Search the sources for 50 books" }));
    await user.click(await screen.findByRole("button", { name: "Accept the 50 certain books" }));
    await waitFor(() => expect(backend.asked("sort_set_choice")).toHaveLength(50));
    backend.answer("sort_apply", () => ({
      applied: [{ book: 1, fields: ["title"], cover: false, folder: "Author/Book 001" }],
      failed: [
        { book: 1, title: "Book 001", code: "choiceNotNoted", detail: "choices.json: access denied" },
        { book: 2, title: "Book 002", code: "bookNotInLibrary", detail: "Book 002" },
        { book: 3, title: "Book 003", code: "changedSince", detail: "title pubdate" },
      ],
    }));
    await user.click(screen.getAllByRole("button", { name: "Write 50 validated books" })[0]);
    const notNoted = (await screen.findByText("1 book was written into your library, but the batch still shows it as validated:")).closest(".banner") as HTMLElement;
    expect(notNoted.textContent).toContain("Book 001 — Written, but not noted in the batch: choices.json: access denied");
    expect(notNoted.textContent).not.toContain("Book 002");
    const notWritten = screen.getByText("1 book could not be written and stays validated:").closest(".banner") as HTMLElement;
    expect(notWritten.textContent).toContain("Book 002");
    expect(notWritten.textContent).not.toContain("Book 001");
    // written too, but for what was changed in the library since the batch was made: its fields named
    expect(notWritten.textContent).not.toContain("Book 003");
    const kept = screen.getByText("Changed since: left as it is.").closest(".banner") as HTMLElement;
    expect(within(kept).getByRole("listitem").textContent).toBe("Book 003 — Title, First published");
  });

  it("accepts only the certain; the doubtful are seen one by one, the keyboard going from one to the next", async () => {
    const backend = new Backend(madeUpBooks(5));
    backend.answer("sort_collect", (args) => {
      const batch = madeUpBatch(
        String(args.name),
        (args.books as number[]).map((id) => backend.books.find((b) => b.id === id)!),
      );
      const [first, second, third] = batch.batch.books;
      // a date to check, a title asked about, an alert that only says no summary was found
      first.flags = [{ code: "hcDateDiffers", params: { year: "1990", hcYear: "1991" } }];
      second.titleQuestion = { reason: { code: "text", params: { text: "Two titles" } }, options: [], decided: false };
      third.flags = [{ code: "noSummary" }];
      backend.batch = batch;
      return batch;
    });
    const user = await openPage(backend);
    await user.click(await screen.findByRole("button", { name: "Organize…" }));
    await waitFor(() => expect(ticked()).toHaveLength(5));
    await user.click(screen.getByRole("button", { name: "Search the sources for 5 books" }));
    await user.click(await screen.findByRole("button", { name: "Accept the 3 certain books" }));
    await waitFor(() => expect(backend.asked("sort_set_choice")).toHaveLength(3));
    const [first, second] = backend.batch!.batch.books;
    expect(backend.asked("sort_set_choice").map((a) => a.book)).not.toContain(first.id);
    expect(backend.asked("sort_set_choice").map((a) => a.book)).not.toContain(second.id);
    expect(screen.queryByRole("button", { name: /^Accept the/ })).toBeNull();

    // the two doubtful left to check, the first of them open
    const items = () => within(queue()).getAllByRole("button", { name: /Book 00/ });
    await waitFor(() => expect(items()).toHaveLength(2));
    expect(items()[0].getAttribute("aria-current")).toBe("true");
    items()[0].focus();
    await user.keyboard("{ArrowDown}");
    expect(items()[1].getAttribute("aria-current")).toBe("true");
    expect(document.activeElement).toBe(items()[1]);
    await user.keyboard("{ArrowUp}");
    expect(items()[0].getAttribute("aria-current")).toBe("true");
    expect(document.activeElement).toBe(items()[0]);
  });
});

describe("the sources asked about a batch, the page left and come back to (session 57b)", () => {
  /** The progress of the asking, as the page shows it: the bar's value and the line under it. */
  const progress = () => {
    const bar = document.querySelector<HTMLProgressElement>(".collect-direct progress");
    return { value: bar?.value ?? null, max: bar?.max ?? null, said: document.querySelector(".collect-direct [role=status]")?.textContent ?? null };
  };

  it("goes on while the Library is shown: coming back shows where it is and the time left, then the batch it ended with", async () => {
    const backend = new Backend(madeUpBooks(12));
    const answer = backend.hold("sort_collect");
    const user = await openPage(backend);
    await user.click(await screen.findByRole("button", { name: "Organize…" }));
    await waitFor(() => expect(ticked()).toHaveLength(12));
    await user.click(screen.getByRole("button", { name: "Search the sources for 12 books" }));
    await waitFor(() => expect(backend.asked("sort_collect")).toHaveLength(1));
    await backend.emit("sort-collect", [4, 12, "Book 004"]);
    await waitFor(() => expect(progress()).toEqual({ value: 4, max: 12, said: "Done: 4 of 12 · Book 004 · Less than a minute left" }));

    // the Library shown: the asking goes on meanwhile
    await user.click(within(menuColumn()).getByRole("button", { name: /^Library/ }));
    await screen.findByRole("heading", { level: 1, name: "Library" });
    expect(document.querySelector(".collect-direct")).toBeNull();
    await backend.emit("sort-collect", [7, 12, "Book 007"]);

    // come back to: where it is now, with the time left and the Stop; not asked a second time
    await user.click(within(menuColumn()).getByRole("button", { name: /^To organize/ }));
    await waitFor(() => expect(progress()).toEqual({ value: 7, max: 12, said: "Done: 7 of 12 · Book 007 · Less than a minute left" }));
    expect(screen.getByRole("heading", { level: 1 }).textContent).toMatch(/^Batch of /);
    expect(screen.getByRole("button", { name: "Stop" })).toBeTruthy();
    expect(backend.asked("sort_collect")).toHaveLength(1);

    // left again; it ends meanwhile: coming back opens the batch it made
    await user.click(within(menuColumn()).getByRole("button", { name: /^Library/ }));
    await screen.findByRole("heading", { level: 1, name: "Library" });
    await answer();
    await user.click(within(menuColumn()).getByRole("button", { name: /^To organize/ }));
    expect(await screen.findByRole("button", { name: "Accept the 12 certain books" })).toBeTruthy();
    expect(document.querySelector(".collect-direct")).toBeNull();
    expect(backend.asked("sort_collect")).toHaveLength(1);
  });

  it("asked from the books chosen elsewhere, is not asked again when the page is come back to", async () => {
    const backend = new Backend(madeUpBooks(6));
    const answer = backend.hold("sort_collect");
    backend.install();
    const user = userEvent.setup();
    render(<App />);
    await screen.findByText(/^\d+ books · /);
    // two books chosen on the wall, organized from the bar of the books chosen
    const cards = await screen.findAllByRole("button", { name: /^(Read)?Book 00\d/ });
    await user.keyboard("{Control>}");
    await user.click(cards[0]);
    await user.click(cards[1]);
    await user.keyboard("{/Control}");
    await user.click(within(screen.getByRole("toolbar", { name: "Books chosen" })).getByRole("button", { name: "Organize…" }));
    await waitFor(() => expect(backend.asked("sort_collect")).toHaveLength(1));
    await waitFor(() => expect(progress().max).toBe(2));

    await user.click(within(menuColumn()).getByRole("button", { name: /^Library/ }));
    await screen.findByRole("heading", { level: 1, name: "Library" });
    await user.click(within(menuColumn()).getByRole("button", { name: /^To organize/ }));
    await waitFor(() => expect(progress().max).toBe(2));
    expect(backend.asked("sort_collect")).toHaveLength(1);
    await answer();
    expect(await screen.findByRole("button", { name: "Accept the 2 certain books" })).toBeTruthy();
    expect(backend.asked("sort_collect")).toHaveLength(1);
  });
});
