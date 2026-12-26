// @vitest-environment jsdom
// An assistant's words on the review screen, and the user's rules (session C6 of the audit,
// docs/CONNECTOR.md): a value it proposed says so with its reason, a book it spoke of has its mark,
// the page takes a book's new state with the user's place and what they typed kept, the books it
// settled are accepted by a gesture of their own, and the rules are the user's, those it proposes
// waiting for their word. Drawn whole on the stand-in for Tauri (`testing/backend.ts`).
import "./testing/window";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import i18n from "i18next";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, madeUpBatch, madeUpBooks, takeInstalled } from "./testing/backend";
import { droppedAlerts, fieldRows, isCertain, isSettled, renderSource, type Decision } from "./sorting";

afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

const word = (reason: string) => ({ code: "assistant", params: { reason } });
const settledBy = (note: string, dropped?: string[]) => ({ code: "aiPlacement", params: dropped ? { note, dropped } : { note } });
const menuColumn = () => screen.getByRole("navigation", { name: "Main navigation" });
const queue = () => screen.getByRole("complementary", { name: "Books of the batch" });
const line = (n: number) => within(queue()).getByRole("button", { name: new RegExp(`Book 00${n}`) });
const accepted = (backend: Backend) => backend.asked("sort_set_choice").map((a) => a.book);
/** A series and its number typed in a book's "My choice". */
const seriesBox = () => screen.getByRole<HTMLTextAreaElement>("textbox", { name: "Series" });

let backend: Backend;

/** The window on a batch of five books: 1 certain, 2 and 3 settled by the assistant, 4 with another alert beside, 5 in doubt without it. */
async function openBatch(prepare?: (books: Decision[]) => void) {
  backend = new Backend(madeUpBooks(5));
  const batch = madeUpBatch("Mine", backend.books);
  prepare?.(batch.batch.books);
  const [, second, third, fourth, fifth] = batch.batch.books;
  second.sources = { title: [{ code: "isfdb" }, word("As its first page has it.")], series: [word("The back cover says so.")] };
  second.flags = [settledBy("The back cover says so.", ["hcRank", "noGenre"])];
  third.flags = [settledBy("")];
  fourth.flags = [{ code: "omnibus" }, settledBy("Two novels.")];
  fifth.flags = [{ code: "omnibus" }];
  backend.batch = batch;
  backend.answer("sort_batches", () => [{ id: "batch-1", name: "Mine", source: "app", openedAt: 1, books: 5, validated: 0, applied: 0, flagged: 4 }]);
  backend.install();
  const user = userEvent.setup();
  render(<App />);
  await screen.findByText(/^\d+ books · /);
  await user.click(within(menuColumn()).getByRole("button", { name: /^To organize/ }));
  await user.click(await screen.findByRole("button", { name: "Open" }));
  await screen.findByRole("heading", { level: 1, name: "Mine" });
  return user;
}

describe("what an assistant said, in words", () => {
  const t = i18n.t.bind(i18n);
  const decision = (change: Partial<Decision>): Decision => ({ ...madeUpBatch("x", madeUpBooks(1)).batch.books[0], ...change });

  it("names each source once, and gives each reason once, a series' number alone included", () => {
    const both = fieldRows(t, decision({ sources: { series: [{ code: "isfdb" }, word("A"), word("B")], seriesIndex: [{ code: "isfdb" }, word("B")] } }));
    expect(both.find((r) => r.key === "series")).toMatchObject({ source: "ISFDB + Assistant", reasons: ["A", "B"] });
    const number = fieldRows(t, decision({ sources: { cycle: [{ code: "isfdb" }], cycleIndex: [word("Between the two.")] } }));
    expect(number.find((r) => r.key === "cycle")).toMatchObject({ source: "ISFDB + Assistant", reasons: ["Between the two."] });
    // where no assistant spoke, what was said before
    const none = fieldRows(t, decision({ sources: { series: [{ code: "isfdb" }], seriesIndex: [{ code: "hardcover" }] } }));
    expect(none.find((r) => r.key === "series")).toMatchObject({ source: "ISFDB", reasons: [] });
    expect(renderSource(t, [word("A reason")])).toBe("Assistant");
  });

  it("names the alerts set aside, by what they are about when their numbers are gone", () => {
    expect(droppedAlerts(t, settledBy("x", ["hcDateDiffers", "wikiDateDiffers", "hcRank", "omnibus"]))).toEqual([
      "First published: to check",
      "Series: to check",
      "This file is an omnibus (several novels).",
    ]);
    expect(droppedAlerts(t, settledBy("x"))).toEqual([]);
  });

  it("keeps the certain and the settled apart", () => {
    const batch = madeUpBatch("x", madeUpBooks(1));
    const [d] = batch.batch.books;
    const as = (change: Partial<Decision>) => [isCertain(batch, { ...d, ...change }), isSettled(batch, { ...d, ...change })];
    expect(as({ flags: [] })).toEqual([true, false]);
    expect(as({ flags: [settledBy("x"), { code: "noSummary" }] })).toEqual([false, true]);
    expect(as({ flags: [settledBy("x"), { code: "hcRank" }] })).toEqual([false, false]);
    const titleQuestion = { reason: { code: "titleVariants" }, options: [], decided: false };
    expect(as({ flags: [settledBy("x")], titleQuestion })).toEqual([false, false]);
  });
});

describe("an assistant's words on the review screen", () => {
  it("shows its values with its reasons, its mark in the list, and what it set aside", async () => {
    const user = await openBatch();
    expect(line(2).textContent).toContain("Assistant");
    expect(line(4).textContent).toMatch(/Assistant1 alert$/);
    expect(line(1).textContent).not.toContain("Assistant");
    expect(line(5).textContent).toMatch(/[^t]1 alert$/);

    await user.click(line(2));
    const row = (name: string) => screen.getByRole("rowheader", { name }).closest("tr")!;
    expect(row("Series").querySelector(".change-source")!.textContent).toBe("Source Assistant");
    expect(row("Series").nextElementSibling!.textContent).toBe("AssistantThe back cover says so.");
    expect(row("Title").querySelector(".change-source")!.textContent).toBe("Source ISFDB + Assistant");
    const alerts = screen.getByRole("region", { name: "To check" });
    expect(alerts.textContent).toContain("Settled by the assistant: The back cover says so.");
    expect(
      within(alerts)
        .getAllByRole("listitem")
        .slice(1)
        .map((li) => li.textContent),
    ).toEqual(["Series: to check", "No genre found in the sources: choose the tags."]);
    // (no code left to read, whatever was said)
    expect(document.body.textContent).not.toMatch(/aiPlacement|hcRank|noGenre|\bassistant\b\s*\+/);

    await user.click(line(3));
    expect(screen.getByRole("region", { name: "To check" }).textContent).toContain("Settled by the assistant.");
  });

  it("shows the tags its list adds and those it takes away, and for the sources' the tags added alone", async () => {
    const user = await openBatch(([, , third, , fifth]) => {
      // an assistant's list takes the place of the book's own, but for the tag never replaced
      third.current.tags = ["Fantasy", "To keep"];
      third.proposed.tags = ["Science Fiction", "Warhammer 40K", "To keep"];
      third.tagsReplace = true;
      third.sources = { ...third.sources, tags: [word("Its publisher files it so.")] };
      // the sources' tags are added to the book's own
      fifth.current.tags = ["Fantasy"];
      fifth.proposed.tags = ["Science Fiction"];
    });
    const row = (name: string) => screen.getByRole("rowheader", { name }).closest("tr")!;
    const changes = () => [...row("Tags").querySelectorAll(".tags-change")].map((line) => line.textContent);
    await user.click(line(3));
    expect(row("Tags").querySelector(".col-proposed bdi")!.textContent).toBe("Science Fiction, Warhammer 40K, To keep");
    expect(changes()).toEqual(["added: Science Fiction, Warhammer 40K", "removed: Fantasy"]);
    await user.click(line(5));
    expect(row("Tags").querySelector(".col-proposed bdi")!.textContent).toBe("Fantasy, Science Fiction");
    expect(changes()).toEqual(["added: Science Fiction"]);
  });

  it("shows a summary and an ISBN it says are another book's, each refused by itself", async () => {
    const user = await openBatch(([, , third]) => {
      third.current.commentsLen = 640;
      third.proposed.summaryRemoved = true;
      third.proposed.identifiersRemoved = { isbn: "9780306406157" };
      third.sources = { ...third.sources, comments: [word("It tells of a whaler.")], identifiers: [word("It is a treatise's.")] };
    });
    const row = (name: string) => screen.getByRole("rowheader", { name }).closest("tr")!;
    await user.click(line(1));
    expect(screen.queryByRole("rowheader", { name: "Identifiers" })).toBeNull();
    await user.click(line(3));
    expect(row("Summary").querySelector(".col-proposed bdi")!.textContent).toBe("—");
    expect(row("Summary").nextElementSibling!.textContent).toBe("AssistantIt tells of a whaler.");
    expect(row("Identifiers").querySelector(".col-current bdi")!.textContent).toBe("ISBN 9780306406157");
    expect(row("Identifiers").querySelector(".col-proposed bdi")!.textContent).toBe("—");
    expect(row("Identifiers").nextElementSibling!.textContent).toBe("AssistantIt is a treatise's.");
    // (no identifier is typed here)
    expect(within(row("Identifiers")).getAllByRole("radio")).toHaveLength(2);
    await user.click(within(row("Identifiers")).getByRole("radio", { name: /Current|Now|current/ }));
    await user.click(screen.getByRole("button", { name: /^Validate|^Accept$/ }));
    await waitFor(() => expect(backend.batch!.choices["3"]).toMatchObject({ status: "validated", refused: ["identifiers"] }));
  });

  it("accepts the books it settled by a gesture apart from the certain ones", async () => {
    const user = await openBatch();
    await user.click(screen.getByRole("button", { name: "Accept the 1 certain book" }));
    await waitFor(() => expect(accepted(backend)).toEqual([1]));
    await user.click(await screen.findByRole("button", { name: "Accept the 2 books the assistant settled" }));
    await waitFor(() => expect(accepted(backend)).toEqual([1, 2, 3]));
    expect(await screen.findByText("3 validated")).toBeTruthy();
    expect(screen.queryByRole("button", { name: /^Accept the/ })).toBeNull();
    expect(backend.asked("sort_apply")).toEqual([]);
  });

  it("leaves to check a book changed before its turn came, and says it", async () => {
    const user = await openBatch();
    // changed on the disk, and the window not told yet
    backend.batch!.revisions = { "3": 1 };
    await user.click(screen.getByRole("button", { name: "Accept the 2 books the assistant settled" }));
    expect(await screen.findByText("1 book is left to check: the assistant has just changed what is proposed for it.")).toBeTruthy();
    expect(backend.batch!.choices["2"].status).toBe("validated");
    expect(backend.batch!.choices["3"]).toBeUndefined();
    expect(screen.getByRole("button", { name: "Accept the 1 book the assistant settled" })).toBeTruthy();
  });
});

describe("a book changed under the user's eyes", () => {
  it("takes the new proposal, with the user's place and what they typed kept", async () => {
    const user = await openBatch();
    await user.click(line(4));
    await user.click(screen.getByRole("radio", { name: "Series · My choice" }));
    await user.clear(seriesBox());
    await user.type(seriesBox(), "Typed by me");
    await backend.assistantSays(4, (d) => {
      d.proposed.title = "Another title";
      d.sources.title = [word("The spine.")];
    });
    expect((await screen.findAllByText("Another title")).length).toBeGreaterThan(1);
    expect(screen.getByText("The spine.")).toBeTruthy();
    expect(seriesBox().value).toBe("Typed by me");
    expect(
      within(queue())
        .getByRole("button", { name: /Another title/ })
        .getAttribute("aria-current"),
    ).toBe("true");
    expect(screen.getByText(/^The assistant has just changed what is proposed for this book\./)).toBeTruthy();

    // seen: the choice is saved on the proposal it was made on
    await user.click(screen.getByRole("button", { name: "Validate this book" }));
    await waitFor(() => expect(backend.batch!.choices["4"]?.status).toBe("validated"));
    expect(backend.asked("sort_set_choice").slice(-1)[0]).toMatchObject({ book: 4, revision: 1, choice: { own: { series: { name: "Typed by me" } } } });
  });

  it("does not save a choice made on what is no longer proposed: it says so, and the next press saves", async () => {
    const user = await openBatch();
    await user.click(line(5));
    await user.click(screen.getByRole("radio", { name: "Series · My choice" }));
    await user.clear(seriesBox());
    await user.type(seriesBox(), "Typed by me");
    // decided again on the disk; the window learns it by the refusal
    backend.batch!.revisions = { "5": 2 };
    await user.click(screen.getByRole("button", { name: "Validate this book" }));
    expect(await screen.findByText(/^Not saved: the assistant has just changed/)).toBeTruthy();
    expect(backend.batch!.choices["5"]).toBeUndefined();
    expect(seriesBox().value).toBe("Typed by me");
    await user.click(screen.getByRole("button", { name: "Validate this book" }));
    await waitFor(() => expect(backend.batch!.choices["5"]?.status).toBe("validated"));
    expect(backend.asked("sort_set_choice").map((a) => a.revision)).toEqual([0, 2]);
  });

  it("is to check again when it was accepted, and asks for the batch once for many books", async () => {
    const user = await openBatch();
    await user.click(screen.getByRole("button", { name: "Accept the 2 books the assistant settled" }));
    expect(await screen.findByText("2 validated")).toBeTruthy();
    const before = backend.asked("sort_batch").length;
    await Promise.all([2, 3, 4, 5].map((n) => backend.assistantSays(n, (d) => void (d.proposed.seriesIndex = 9))));
    expect(await screen.findByText("0 validated")).toBeTruthy();
    // (the first, and one for all those said while it was read)
    expect(backend.asked("sort_batch").length - before).toBeLessThanOrEqual(2);
  });

  it("does not open again a batch the user left", async () => {
    const user = await openBatch();
    const answer = backend.hold("sort_batch");
    await backend.assistantSays(2, (d) => void (d.proposed.title = "Later"));
    await user.click(screen.getByRole("button", { name: "All batches" }));
    await screen.findByRole("heading", { level: 1, name: "To organize" });
    await answer();
    expect(screen.queryByRole("heading", { level: 1, name: "Mine" })).toBeNull();
  });
});

describe("the user's rules, in Settings › My library", () => {
  beforeEach(() => {
    backend = new Backend(madeUpBooks(3));
  });
  const rules = () => screen.getByRole("heading", { level: 3, name: "Your rules for “To organize”" }).closest("section")!;
  async function openRules() {
    backend.install();
    const user = userEvent.setup();
    render(<App />);
    await screen.findByText(/^\d+ books · /);
    await user.click(within(menuColumn()).getByRole("button", { name: "Settings" }));
    await user.click(await screen.findByRole("button", { name: "My library" }));
    await screen.findByRole("heading", { level: 3, name: "Your rules for “To organize”" });
    return user;
  }

  it("adds, changes and removes a series' other name and a tag, and keeps what else the rules hold", async () => {
    // (a saga's order, which a later version keeps with them)
    const sagas = { Pern: { numbers: "story", read: [] } };
    backend.rules = { ...backend.rules, sagas } as typeof backend.rules;
    const user = await openRules();
    const add = () => within(rules()).getAllByRole("button", { name: "Add" });
    expect(add().map((b) => (b as HTMLButtonElement).disabled)).toEqual([true, true]);
    await user.type(screen.getByRole("textbox", { name: "Name found" }), " Salt  Road Chronicles ");
    await user.type(screen.getByRole("textbox", { name: "Name to keep" }), "The Salt Roads");
    await user.click(add()[0]);
    expect(await screen.findByText("“Salt Road Chronicles” is another name of “The Salt Roads”")).toBeTruthy();
    expect(backend.rules).toEqual({ seriesAliases: { "Salt Road Chronicles": "The Salt Roads" }, tagsProtected: [], sagas });

    // a name that another rule keeps is not sent elsewhere
    await user.type(screen.getByRole("textbox", { name: "Name found" }), "The Salt Roads");
    await user.type(screen.getByRole("textbox", { name: "Name to keep" }), "Roads");
    expect(screen.getByText("“The Salt Roads” already has a rule.")).toBeTruthy();
    expect((add()[0] as HTMLButtonElement).disabled).toBe(true);

    await user.click(screen.getByRole("button", { name: "Change · Salt Road Chronicles" }));
    const found = screen.getByRole("textbox", { name: "Name found" });
    await user.clear(found);
    await user.type(found, "Salt Chronicles");
    await user.click(within(rules()).getByRole("button", { name: "Save" }));
    await waitFor(() => expect(backend.rules.seriesAliases).toEqual({ "Salt Chronicles": "The Salt Roads" }));

    await user.type(screen.getByRole("textbox", { name: "Tag" }), "Signed{Enter}");
    await waitFor(() => expect(backend.rules.tagsProtected).toEqual(["Signed"]));
    await user.click(await screen.findByRole("button", { name: "Remove · Signed" }));
    await user.click(await screen.findByRole("button", { name: "Remove · Salt Chronicles" }));
    await waitFor(() => expect(backend.rules).toEqual({ seriesAliases: {}, tagsProtected: [], sagas }));
  });

  it("shows the rules an assistant proposed as they come, each kept or dropped", async () => {
    const user = await openRules();
    expect(screen.queryByText("Proposed by the assistant")).toBeNull();
    backend.rulesWaiting = [
      { id: "a", rule: { kind: "seriesAlias", from: "Roads", to: "The Salt Roads" }, reason: "Both names in one list." },
      { id: "b", rule: { kind: "tagProtected", tag: "Signed" }, reason: "" },
    ];
    await backend.emit("connector-call", { at: 1, tool: "rules_propose", summary: "" });
    expect(await screen.findByText("Both names in one list.")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Keep · “Roads” is another name of “The Salt Roads”" }));
    await waitFor(() => expect(backend.rules.seriesAliases).toEqual({ Roads: "The Salt Roads" }));
    await user.click(screen.getByRole("button", { name: "Drop · The tag “Signed” is never replaced" }));
    await waitFor(() => expect(screen.queryByText("Proposed by the assistant")).toBeNull());
    expect(backend.asked("rules_settle")).toEqual([
      { id: "a", keep: true },
      { id: "b", keep: false },
    ]);
    expect(backend.rules.tagsProtected).toEqual([]);
  });

  it("are said on “To organize” while some wait, and its button leads to them", async () => {
    backend.rulesWaiting = [{ id: "b", rule: { kind: "tagProtected", tag: "Signed" }, reason: "" }];
    backend.install();
    const user = userEvent.setup();
    render(<App />);
    await screen.findByText(/^\d+ books · /);
    await user.click(within(menuColumn()).getByRole("button", { name: /^To organize/ }));
    const waiting = (await screen.findByText("1 rule proposed by the assistant is waiting for your answer.")).closest("li")!;
    await user.click(within(waiting).getByRole("button", { name: "See them" }));
    expect(await screen.findByText("The tag “Signed” is never replaced")).toBeTruthy();
  });

  it("says when they cannot be read or saved, and changes nothing", async () => {
    const user = await openRules();
    backend.answer("rules_set", () => Promise.reject({ code: "libraryUnreachable", detail: "E:/Books" }));
    await user.type(screen.getByRole("textbox", { name: "Tag" }), "Signed{Enter}");
    expect((await screen.findByRole("alert")).textContent).toBe("This rule could not be saved. The library folder cannot be reached: E:/Books");
    expect(screen.getByRole<HTMLInputElement>("textbox", { name: "Tag" }).value).toBe("Signed");
  });
});
