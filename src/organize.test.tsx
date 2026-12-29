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
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, madeUpBatch, madeUpBooks, takeInstalled } from "./testing/backend";
import type { ReviewBatch } from "./sorting";
import type { Book } from "./types";

afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

const menuColumn = () => screen.getByRole("navigation", { name: "Main navigation" });
const boxes = () => [...document.querySelectorAll<HTMLInputElement>(".reader-list input[type=checkbox]")];
const ticked = () => boxes().filter((b) => b.checked);
const queue = () => screen.getByRole("complementary", { name: "Books in the batch" });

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
    expect(organize.textContent).toContain("12 books in your library have not been organized yet.");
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

  it("names what two books share, and lists the same text under “Duplicates” once it was compared", async () => {
    const backend = new Backend(madeUpBooks(6));
    const twin = (book: Book) => ({ book, files: [{ format: "EPUB", size: 1e6 }], hasDescription: false });
    const [larger, smaller, unnamed, first, second] = backend.books;
    let compared = false;
    let apart = false;
    backend.answer("overlaps_find", () => {
      compared = true;
      return {
        wholes: [
          {
            book: larger,
            parts: [
              { book: smaller, share: 0.9, ofWhole: 0.4, sameText: false, names: ["Runaround", "Liar!"] },
              { book: unnamed, share: 0.5, ofWhole: 0.2, sameText: false, names: [] },
            ],
          },
          { book: first, parts: [{ book: second, share: 1, ofWhole: 0.98, sameText: true, names: [] }] },
        ],
        compared: 6,
        skipped: 0,
      };
    });
    backend.answer("duplicates_find", () => (compared && !apart ? [{ books: [twin(first), twin(second)], reasons: ["sameText"], cautions: ["textTitlesDiffer"], keep: first.id, keepWhy: [] }] : []));
    backend.answer("duplicates_apart", () => {
      apart = true;
      return null;
    });
    const user = await openPage(backend);
    expect(screen.queryByRole("heading", { name: "Duplicates" })).toBeNull();

    await user.click(await screen.findByRole("button", { name: "Compare the text of my books" }));
    // the two that are the same text are a duplicate like the others, and the page says so
    const duplicates = (await screen.findByRole("heading", { name: "Duplicates" })).closest("section")!;
    expect(within(duplicates).getByText(/Same text/)).toBeTruthy();
    expect(within(duplicates).getByText(/^The same text is under two titles/)).toBeTruthy();
    const overlaps = screen.getByRole("heading", { name: "Books found in others" }).closest("section")!;
    const parts = [...overlaps.querySelectorAll<HTMLElement>(".overlap-parts li")];
    expect(parts).toHaveLength(3);
    expect(parts[0].textContent).toContain("Parts found there: Runaround · Liar!");
    expect(parts[1].textContent).not.toContain("Parts found there");
    expect(parts.map((part) => part.textContent?.includes("These two are also listed under “Duplicates”"))).toEqual([false, false, true]);

    // not to be shown together: "Duplicates" no longer lists them either
    await user.click(within(parts[2]).getByRole("button", { name: "Do not show these two together" }));
    expect(backend.asked("duplicates_apart")).toEqual([{ ids: [first.id, second.id] }]);
    await waitFor(() => expect(screen.queryByRole("heading", { name: "Duplicates" })).toBeNull());
  });

  it("says when every book is organized, and offers nothing to do", async () => {
    const backend = new Backend(madeUpBooks(6).map((b): Book => ({ ...b, organized: true })));
    await openPage(backend);
    expect(await screen.findByText("Every book in your library has been organized.")).toBeTruthy();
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
    await click(screen.getAllByRole("button", { name: "Write 50 accepted books" })[0]);
    await waitFor(() => expect(backend.asked("sort_apply")).toHaveLength(1));
    expect(clicks).toBeLessThanOrEqual(5);
    expect(
      backend.books
        .filter((b) => b.organized)
        .map((b) => b.id)
        .sort((a, b) => a - b),
    ).toEqual([...asked].sort((a, b) => a - b));

    // the page says it can be taken back, where it was done, and takes it back
    const said = await screen.findByText("50 books written into your library. Their earlier details and covers are kept: this can be undone.");
    await user.click(within(said.closest(".banner") as HTMLElement).getByRole("button", { name: "Undo for 50 books" }));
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
    await user.click(screen.getAllByRole("button", { name: "Write 50 accepted books" })[0]);
    const notNoted = (await screen.findByText("1 book was written into your library, but the batch still shows it as accepted:")).closest(".banner") as HTMLElement;
    expect(notNoted.textContent).toContain("Book 001 — Written, but not recorded in the batch: choices.json: access denied");
    expect(notNoted.textContent).not.toContain("Book 002");
    const notWritten = screen.getByText("1 book could not be written and stays accepted:").closest(".banner") as HTMLElement;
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
    await user.click(within(screen.getByRole("toolbar", { name: "Selected books" })).getByRole("button", { name: "Organize…" }));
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

// The review before the freeze of 1.0 (session R2 of the audit): a batch opened over another kept
// the state of the first, and "Write" or "Accept the certain" left out what was typed on screen.
describe("what is on the screen is what is written (session R2)", () => {
  const titleBox = () => screen.getByRole<HTMLTextAreaElement>("textbox", { name: "Title" });
  const head = () => screen.getByRole("heading", { level: 2 }).textContent;
  const pressed = (name: string | RegExp) => screen.getAllByRole("button", { name })[0];
  const saved = (backend: Backend) => backend.asked("sort_set_choice") as { id: string; book: number; choice: { status: string; own?: { title?: string } } }[];

  /** The window on the batch the sources made of `count` books; `change` alters it first. */
  async function collected(count: number, change: (batch: ReviewBatch) => void = () => {}) {
    const backend = new Backend(madeUpBooks(count));
    backend.answer("sort_collect", (args) => {
      const batch = madeUpBatch(
        String(args.name),
        [...(args.books as number[])].sort((a, b) => a - b).map((id) => backend.books.find((b) => b.id === id)!),
      );
      change(batch);
      return (backend.batch = batch);
    });
    const user = await openPage(backend);
    await user.click(await screen.findByRole("button", { name: "Organize…" }));
    await user.click(await screen.findByRole("button", { name: /^Search the sources for/ }));
    await screen.findByRole("complementary", { name: "Books in the batch" });
    return { backend, user };
  }
  /** Another batch of the same books, opened from the palette over what the page shows. */
  async function openOther(backend: Backend, user: ReturnType<typeof userEvent.setup>) {
    backend.answer("plugin:dialog|open", () => "D:/Batches/two");
    backend.answer("sort_open_batch", () => (backend.batch = { ...madeUpBatch("The second", backend.books.slice(0, 3)), id: "batch-2" }));
    await user.keyboard("{Control>}k{/Control}");
    await user.click(await screen.findByRole("option", { name: /Open a batch folder…/ }));
    await screen.findByRole("heading", { level: 1, name: "The second" });
  }
  async function typeTitle(user: ReturnType<typeof userEvent.setup>, text: string) {
    await user.click(screen.getByRole("radio", { name: "Title · My choice" }));
    fireEvent.change(titleBox(), { target: { value: text } });
  }
  /** The first of two books validated, and opened again: its choice saved can be changed, then written. */
  async function validated() {
    const { backend, user } = await collected(2);
    await user.click(pressed("Accept this book"));
    await screen.findByText("1 accepted");
    await user.click(within(queue()).getByRole("radio", { name: "All" }));
    await user.click(within(queue()).getByRole("button", { name: /Book 001/ }));
    await screen.findByRole("button", { name: "Save my choices" });
    return { backend, user };
  }
  /** The first two books have a date to check: they are not certain. */
  const doubtful = (batch: ReviewBatch) => {
    for (const d of batch.batch.books.slice(0, 2)) d.flags = [{ code: "hcDateDiffers", params: { year: "1990", hcYear: "1991" } }];
  };

  it("a batch opened over another has nothing of what was said of the first", async () => {
    const { backend, user } = await collected(3);
    await user.click(pressed("Accept the 3 certain books"));
    await user.click((await screen.findAllByRole("button", { name: "Write 3 accepted books" }))[0]);
    await screen.findByRole("button", { name: "Undo for 3 books" });
    await openOther(backend, user);
    expect(screen.queryByText(/^3 books written into your library/)).toBeNull();
    expect(screen.queryByRole("button", { name: /^Undo for/ })).toBeNull();
  });

  it("a batch opened over another has nothing of what was typed, chosen or filtered in the first", async () => {
    const { backend, user } = await collected(3);
    await user.click(within(queue()).getByRole("radio", { name: "All" }));
    await user.click(within(queue()).getAllByRole("button", { name: /Book 00/ })[1]);
    await typeTitle(user, "Typed in the first");
    await openOther(backend, user);
    expect(screen.queryByText("Typed in the first")).toBeNull();
    expect(screen.queryByRole("textbox", { name: "Title" })).toBeNull();
    expect(within(queue()).getByRole("radio", { name: "To check" }).getAttribute("aria-checked")).toBe("true");
    expect(
      within(queue())
        .getAllByRole("button", { name: /Book 00/ })[0]
        .getAttribute("aria-current"),
    ).toBe("true");
    await user.click(pressed("Accept this book"));
    await waitFor(() => expect(saved(backend)).toHaveLength(1));
    expect(saved(backend)[0]).toMatchObject({ id: "batch-2", choice: { status: "validated", own: {} } });
  });

  it("a search of the sources that ends over a batch opens its own afresh", async () => {
    const backend = new Backend(madeUpBooks(3));
    const user = await openPage(backend);
    await user.click(await screen.findByRole("button", { name: "Organize…" }));
    const answer = backend.hold("sort_collect");
    await user.click(await screen.findByRole("button", { name: /^Search the sources for/ }));
    await openOther(backend, user);
    await typeTitle(user, "Typed in the first");
    await answer();
    await waitFor(() => expect(screen.queryByRole("heading", { level: 1, name: "The second" })).toBeNull());
    await screen.findByRole("complementary", { name: "Books in the batch" });
    expect(screen.queryByText("Typed in the first")).toBeNull();
    expect(screen.queryByRole("textbox", { name: "Title" })).toBeNull();
  });

  it("“Write” writes the title typed in the open book, validated before", async () => {
    const { backend, user } = await validated();
    await typeTitle(user, "Typed after");
    await user.click(pressed("Write 1 accepted book"));
    await screen.findByText(/^1 book written into your library/);
    expect(saved(backend)).toHaveLength(2);
    expect(saved(backend)[1]).toMatchObject({ book: 1, choice: { status: "validated", own: { title: "Typed after" } } });
    expect(backend.batch!.choices["1"]).toMatchObject({ status: "applied", own: { title: "Typed after" } });
  });

  it("“Write” saves nothing again when nothing was typed since", async () => {
    const { backend, user } = await validated();
    await typeTitle(user, "Typed before");
    await user.click(pressed("Save my choices"));
    await waitFor(() => expect(saved(backend)).toHaveLength(2));
    await user.click(pressed("Write 1 accepted book"));
    await screen.findByText(/^1 book written into your library/);
    expect(saved(backend)).toHaveLength(2);
  });

  it("“Write” stops on a value typed that is wrong, and brings to it", async () => {
    const { backend, user } = await validated();
    await typeTitle(user, " ");
    pressed("Write 1 accepted book").focus();
    await user.click(pressed("Write 1 accepted book"));
    expect(document.activeElement).toBe(titleBox());
    expect(screen.getByText("A value typed under “My choice” needs correcting before you can accept the book.")).toBeTruthy();
    expect(backend.asked("sort_apply")).toEqual([]);
  });

  it("“Write” writes nothing when what was typed is not saved", async () => {
    const { backend, user } = await validated();
    await typeTitle(user, "Typed after");
    // the assistant changed the book on the disk, and the window was not told yet
    backend.batch!.revisions = { "1": 1 };
    await user.click(pressed("Write 1 accepted book"));
    expect(await screen.findByText(/^Not saved: the assistant has just changed/)).toBeTruthy();
    expect(backend.asked("sort_apply")).toEqual([]);
    expect(titleBox().value).toBe("Typed after");
  });

  it("“Write” leaves a book still to check, and what is typed in it stays on the screen", async () => {
    const { backend, user } = await collected(3, doubtful);
    await user.click(pressed("Accept the 1 certain book"));
    await screen.findAllByRole("button", { name: "Write 1 accepted book" });
    await typeTitle(user, "Typed in a doubtful one");
    await user.click(pressed("Write 1 accepted book"));
    await screen.findByText(/^1 book written into your library/);
    expect(titleBox().value).toBe("Typed in a doubtful one");
    expect(saved(backend)).toHaveLength(1);
  });

  it("“Accept the certain” takes what is typed in the open book when it is one of them", async () => {
    const { backend, user } = await collected(2);
    await typeTitle(user, "Typed in a certain one");
    await user.click(pressed("Accept the 2 certain books"));
    await screen.findByText("2 accepted");
    expect(backend.batch!.choices["1"]).toMatchObject({ status: "validated", own: { title: "Typed in a certain one" } });
    expect(backend.batch!.choices["2"]).toMatchObject({ status: "validated" });
    expect(backend.batch!.choices["2"].own ?? {}).toEqual({});
  });

  it("“Accept the certain” stops on a value typed that is wrong, and brings to it", async () => {
    const { backend, user } = await collected(2);
    await typeTitle(user, "");
    await user.click(pressed("Accept the 2 certain books"));
    expect(document.activeElement).toBe(titleBox());
    expect(saved(backend)).toEqual([]);
  });

  it("“Accept the certain” stays on a doubtful book in which something is typed", async () => {
    const { backend, user } = await collected(4, doubtful);
    await user.click(within(queue()).getByRole("button", { name: /Book 002/ }));
    await typeTitle(user, "Typed in a doubtful one");
    await user.click(pressed("Accept the 2 certain books"));
    await screen.findByText("2 accepted");
    await waitFor(() => expect(screen.queryByRole("button", { name: /^Accept the/ })).toBeNull());
    expect(head()).toBe("Typed in a doubtful one");
    expect(titleBox().value).toBe("Typed in a doubtful one");
    expect(saved(backend).map((a) => a.book)).toEqual([3, 4]);
  });
});
