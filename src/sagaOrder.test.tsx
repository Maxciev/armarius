// @vitest-environment jsdom
// The order of a saga on the review screen (session C16 of the audit, docs/CONNECTOR.md, decision
// 13): one list in the order proposed, a line opened on what each list says, a number typed over
// the proposed one, a book left out, the whole kept in one gesture and taken back, and the saga
// forgotten in Settings. Drawn whole on the stand-in for Tauri (`testing/backend.ts`), against the
// contract session C15 builds.
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, madeUpBooks, madeUpOrder, takeInstalled } from "./testing/backend";
import type { ReviewBatch } from "./sorting";

afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

const menuColumn = () => screen.getByRole("navigation", { name: "Main navigation" });
const list = () => screen.getByRole("region", { name: "The books in this order" });
/** The titles of the list, from its top, by their numbers alone ("Book 003" → 3). */
const inOrder = () =>
  within(list())
    .getAllByRole("rowheader")
    .map((cell) => Number(/Book (\d+)/.exec(cell.textContent!)![1]));
const row = (n: number) =>
  within(list())
    .getByRole("button", { name: new RegExp(`^Book 00${n}`) })
    .closest("tr")!;
const cells = (n: number) => [...row(n).children].slice(1).map((cell) => cell.textContent);
const opened = () => list().querySelector<HTMLElement>(".order-more")!;
const press = (name: string | RegExp) => screen.getByRole("button", { name });

let backend: Backend;

/** The window on an order of six books; `change` alters what the assistant proposed first. */
async function openOrder(change: (batch: ReviewBatch) => void = () => {}) {
  backend = new Backend(madeUpBooks(6));
  backend.batch = madeUpOrder(backend.books);
  change(backend.batch);
  backend.answer("sort_batches", () => [{ id: "batch-1", name: "Pern", source: "app", openedAt: 1, books: 6, validated: 0, applied: 0, flagged: 6, kind: "order" }]);
  backend.install();
  const user = userEvent.setup();
  render(<App />);
  await screen.findByText(/^\d+ books · /);
  await user.click(within(menuColumn()).getByRole("button", { name: /^To organize/ }));
  expect((await screen.findByText(/^A saga’s order · 6 books · opened/)).textContent).not.toContain("validated");
  await user.click(await screen.findByRole("button", { name: "Open" }));
  await screen.findByRole("heading", { level: 1, name: "Pern" });
  return user;
}
/** One list has the second book after the fifth. */
const differs = (batch: ReviewBatch) => void (batch.batch.books[1].places![1].place = 16);

describe("the order of a saga, as one list", () => {
  it("is drawn in the order proposed, with what each book has now and whether the lists agree", async () => {
    await openOrder((batch) => {
      // proposed in another order than the batch holds them
      batch.batch.books.reverse();
      batch.batch.books[1].places![1].place = 1;
      Object.assign(batch.batch.books[5].current, { cycle: "Pern", cycleIndex: 9 });
      Object.assign(batch.batch.books[4].current, { series: "Dragons", seriesIndex: 2 });
    });
    expect(screen.getByText("In the order the books were published")).toBeTruthy();
    expect(inOrder()).toEqual([1, 2, 3, 4, 5, 6]);
    expect(cells(1)).toEqual(["1", "Book 001Ada Lark", "Dragonriders #1before: The Salt Roads #1", "9", "2 lists agree"]);
    expect(cells(2)).toEqual(["2", "Book 002Bruno Vale", "Dragonriders #2before: Dragons #2", "—", "2 lists agree"]);
    expect(cells(5)[4]).toBe("1 list differs");
    // what it read: words, and no link to press
    const read = screen.getByRole("region", { name: "What the assistant read" });
    expect(
      within(read)
        .getAllByRole("listitem")
        .map((li) => li.textContent),
    ).toEqual(["ISFDB", "https://books.example/pern"]);
    expect(within(read).queryByRole("link")).toBeNull();
    expect(document.body.textContent).not.toMatch(/aiPlacement|order\.[a-z]/);
  });

  it("opens a line on what each list says and why, and keeps the lines where they differ", async () => {
    const user = await openOrder(differs);
    expect(opened()).toBeNull();
    await user.click(screen.getByRole("radio", { name: "Only where the lists differ (1)" }));
    expect(inOrder()).toEqual([2]);
    await user.click(within(row(2)).getByRole("button"));
    expect(within(row(2)).getByRole("button").getAttribute("aria-expanded")).toBe("true");
    const more = within(opened());
    expect(more.getByText("Why Book 002.")).toBeTruthy();
    expect(
      within(more.getByRole("list", { name: "What each list says" }))
        .getAllByRole("listitem")
        .map((li) => li.textContent),
    ).toEqual(["ISFDB Dragonriders2The same order as here", "Hardcover Pern16Puts it after “Book 005”", "Wikidata Pern—Lists it without a number"]);
    await user.click(within(row(2)).getByRole("button"));
    expect(opened()).toBeNull();
    await user.click(screen.getByRole("radio", { name: "All" }));
    expect(inOrder()).toEqual([1, 2, 3, 4, 5, 6]);
  });

  it("offers nothing to filter when the lists agree everywhere", async () => {
    await openOrder();
    expect(screen.getByRole<HTMLButtonElement>("radio", { name: "Only where the lists differ (0)" }).disabled).toBe(true);
  });
});

describe("an order corrected, then kept", () => {
  it("moves a line to the number typed, keeps the place of the keyboard, and gives the proposed one back", async () => {
    const user = await openOrder();
    await user.click(within(row(2)).getByRole("button"));
    const number = () => within(opened()).getByRole<HTMLInputElement>("textbox", { name: "Its number" });
    expect(number().value).toBe("2");
    await user.clear(number());
    await user.type(number(), "two{Enter}");
    expect(within(opened()).getByText("A number, such as 6 or 2.5")).toBeTruthy();
    expect(backend.asked("sort_set_choice")).toEqual([]);
    await user.clear(number());
    await user.type(number(), "4,5{Enter}");
    await waitFor(() => expect(inOrder()).toEqual([1, 3, 4, 2, 5, 6]));
    expect(backend.asked("sort_set_choice")).toMatchObject([{ book: 2, revision: 0, choice: { status: "pending", own: { cycle: { name: "Pern", index: 4.5 } } } }]);
    expect(cells(2)[0]).toBe("4.5");
    expect(document.activeElement).toBe(within(row(2)).getByRole("button"));
    await user.click(within(opened()).getByRole("button", { name: "Back to 2" }));
    await waitFor(() => expect(inOrder()).toEqual([1, 2, 3, 4, 5, 6]));
    expect(backend.batch!.choices["2"].own).toEqual({});
  });

  it("writes the whole but the book left out, takes it back, and notes the saga", async () => {
    const user = await openOrder();
    expect(screen.getByText(/^Nothing is written into your library until you press “Keep this order”/)).toBeTruthy();
    await user.click(screen.getByRole("checkbox", { name: "Include “Book 003” in this order" }));
    expect(await screen.findByText("1 left out")).toBeTruthy();
    expect(cells(3)[4]).toBe("Left out");
    expect(backend.asked("sort_apply")).toEqual([]);
    await user.click(press("Keep this order"));
    expect(await screen.findByText(/^5 books written into your library/)).toBeTruthy();
    expect(backend.asked("sort_apply")).toEqual([{ id: "batch-1" }]);
    const status = () => Object.fromEntries(Object.entries(backend.batch!.choices).map(([id, c]) => [id, c.status]));
    expect(status()).toEqual({ "1": "applied", "2": "applied", "3": "skipped", "4": "applied", "5": "applied", "6": "applied" });
    expect(backend.rules.sagas).toEqual({ Pern: { numbers: "published", read: ["ISFDB", "https://books.example/pern"] } });
    // (written: the numbers are the cards', changed there)
    expect(screen.queryByRole("button", { name: "Keep this order" })).toBeNull();
    expect(screen.getByRole<HTMLInputElement>("checkbox", { name: "Include “Book 001” in this order" }).disabled).toBe(true);

    await user.click(press("Take the 5 books back"));
    expect(await screen.findByText("5 books put back as they were.")).toBeTruthy();
    expect(status()).toEqual({ "1": "pending", "2": "pending", "3": "skipped", "4": "pending", "5": "pending", "6": "pending" });
    expect(backend.rules.sagas).toEqual({});
    expect(press("Keep this order")).toBeTruthy();
  });

  it("writes nothing when the assistant changed a book before its turn, says it, and writes at the next press", async () => {
    const user = await openOrder();
    // changed on the disk, and the window not told yet
    backend.batch!.revisions = { "4": 1 };
    await user.click(press("Keep this order"));
    expect(await screen.findByText(/^1 book is left to check/)).toBeTruthy();
    expect(backend.asked("sort_apply")).toEqual([]);
    await user.click(press("Keep this order"));
    expect(await screen.findByText(/^6 books written into your library/)).toBeTruthy();
  });

  it("follows the assistant's words, with the number typed and the book left out kept", async () => {
    const user = await openOrder();
    await user.click(screen.getByRole("checkbox", { name: "Include “Book 006” in this order" }));
    await user.click(within(row(1)).getByRole("button"));
    const number = within(opened()).getByRole("textbox", { name: "Its number" });
    await user.clear(number);
    await user.type(number, "2.5{Enter}");
    await waitFor(() => expect(inOrder()).toEqual([2, 1, 3, 4, 5, 6]));
    expect(screen.queryByText(/^The assistant has just changed this order/)).toBeNull();
    await backend.assistantSays(5, (d) => void (d.proposed.cycleIndex = 0));
    await waitFor(() => expect(inOrder()).toEqual([5, 2, 1, 3, 4, 6]));
    expect(screen.getByText(/^The assistant has just changed this order\./)).toBeTruthy();
    expect(screen.getByText("1 left out")).toBeTruthy();
  });

  it("does not save on what is no longer proposed: the line says so", async () => {
    const user = await openOrder();
    backend.batch!.revisions = { "2": 1 };
    await user.click(screen.getByRole("checkbox", { name: "Include “Book 002” in this order" }));
    expect(await within(row(2)).findByText(/^Not saved: the assistant has just changed/)).toBeTruthy();
    expect(screen.getByRole<HTMLInputElement>("checkbox", { name: "Include “Book 002” in this order" }).checked).toBe(true);
  });
});

// (the review before the freeze of 1.0, session R2: the number typed and not confirmed was left out)
describe("“Keep this order” with a number typed and not confirmed", () => {
  const number = () => within(opened()).getByRole<HTMLInputElement>("textbox", { name: "Its number" });
  const typeNumber = async (user: Awaited<ReturnType<typeof openOrder>>, book: number, text: string) => {
    await user.click(within(row(book)).getByRole("button"));
    await user.clear(number());
    if (text) await user.type(number(), text);
  };

  it("keeps the number typed", async () => {
    const user = await openOrder();
    await typeNumber(user, 4, "5,5");
    await user.click(press("Keep this order"));
    expect(await screen.findByText(/^6 books written into your library/)).toBeTruthy();
    expect(backend.asked("sort_set_choice").filter((a) => a.book === 4)).toMatchObject([{ choice: { status: "validated", own: { cycle: { name: "Pern", index: 5.5 } } } }]);
    expect(backend.batch!.choices["4"]).toMatchObject({ status: "applied", own: { cycle: { index: 5.5 } } });
    expect(inOrder()).toEqual([1, 2, 3, 5, 4, 6]);
  });

  it("stops on one that is wrong, says so and brings to it", async () => {
    const user = await openOrder();
    await typeNumber(user, 4, "five");
    await user.click(press("Keep this order"));
    expect(within(opened()).getByText("A number, such as 6 or 2.5")).toBeTruthy();
    expect(document.activeElement).toBe(number());
    expect(backend.asked("sort_set_choice")).toEqual([]);
    expect(backend.asked("sort_apply")).toEqual([]);
  });

  it("does not stop on one typed for a book left out", async () => {
    const user = await openOrder();
    await user.click(screen.getByRole("checkbox", { name: "Include “Book 004” in this order" }));
    await screen.findByText("1 left out");
    await typeNumber(user, 4, "five");
    await user.click(press("Keep this order"));
    expect(await screen.findByText(/^5 books written into your library/)).toBeTruthy();
    expect(backend.batch!.choices["4"].status).toBe("skipped");
  });

  it("writes nothing when the number could not be saved, on a book accepted before too", async () => {
    const user = await openOrder();
    // accepted once, and not written
    backend.answer("sort_apply", () => {
      throw { code: "libraryNotFound", detail: "D:/Library" };
    });
    await user.click(press("Keep this order"));
    await waitFor(() => expect(backend.asked("sort_apply")).toHaveLength(1));
    await waitFor(() => expect(press("Keep this order")).toHaveProperty("disabled", false));
    await typeNumber(user, 4, "5.5");
    backend.answer("sort_set_choice", () => {
      throw { code: "io", detail: "choices.json: access denied" };
    });
    await user.click(press("Keep this order"));
    await waitFor(() => expect(backend.asked("sort_set_choice").filter((a) => a.book === 4)).toHaveLength(2));
    await waitFor(() => expect(press("Keep this order")).toHaveProperty("disabled", false));
    expect(backend.asked("sort_apply")).toHaveLength(1);
    expect(number().value).toBe("5.5");
  });
});

describe("the sagas whose order is kept, in Settings › My library", () => {
  it("are listed with their order, and forgotten one by one", async () => {
    backend = new Backend(madeUpBooks(3));
    const read = ["ISFDB"];
    backend.rules = { seriesAliases: { Roads: "The Salt Roads" }, tagsProtected: ["Signed"], sagas: { Pern: { numbers: "story", read }, Dune: { numbers: "published", read } } };
    backend.install();
    const user = userEvent.setup();
    render(<App />);
    await screen.findByText(/^\d+ books · /);
    await user.click(within(menuColumn()).getByRole("button", { name: "Settings" }));
    await user.click(await screen.findByRole("button", { name: "My library" }));
    const kept = await screen.findByRole("list", { name: "Sagas whose order you kept" });
    expect(
      within(kept)
        .getAllByRole("listitem")
        .map((li) => li.textContent),
    ).toEqual(["DuneIn the order the books were publishedForget", "PernIn the order of the storyForget"]);
    await user.click(within(kept).getByRole("button", { name: "Forget · Pern" }));
    await waitFor(() => expect(backend.rules).toEqual({ seriesAliases: { Roads: "The Salt Roads" }, tagsProtected: ["Signed"], sagas: { Dune: { numbers: "published", read } } }));
    await user.click(within(kept).getByRole("button", { name: "Forget · Dune" }));
    await waitFor(() => expect(screen.queryByText("Sagas whose order you kept")).toBeNull());
    expect(backend.rules.sagas).toEqual({});
  });
});
