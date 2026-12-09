// @vitest-environment jsdom
// "My library" in Settings, as one uses it from the window: what the last reading of the folder
// found (a conflict copy of a card, a book's folder with no card), the line in the messages that
// leads there, the library's own bin. The Rust side is stood in for by `testing/backend.ts`, its
// answers for this page by the made-up state of `devFound.ts` (the one the browser shows).
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, takeInstalled } from "./testing/backend";
import { foundStandIn } from "./devFound";

// (no command that would send the window every book: session 26 of the audit)
afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

const COMMANDS = [
  "library_found",
  "library_settle_conflict",
  "library_take_away",
  "library_add_left",
  "library_bin_list",
  "library_bin_put_back",
  "library_bin_empty",
  "library_history_kept",
  "library_history_set",
];

/** Opens the window with the made-up findings, and waits for the wall. */
async function open() {
  const backend = new Backend();
  const found = foundStandIn();
  for (const cmd of COMMANDS) backend.answer(cmd, (args) => found.answer(cmd, args));
  backend.install();
  const user = userEvent.setup();
  render(<App />);
  await screen.findByText(/^\d+ books · /);
  return { backend, user };
}

/** An item of the page, found by its heading. */
function item(heading: string | RegExp): HTMLElement {
  return screen.getByRole("article", { name: heading });
}

describe("My library shows what the last reading found", () => {
  it("is reached from the line said at the opening, and a conflict of cards is settled with both changes", async () => {
    const { backend, user } = await open();
    // said once the library is open, with the way there
    const see = await screen.findByRole("button", { name: "See them" });
    expect(screen.getByText(/found things to settle \(5\)/)).toBeTruthy();
    await user.click(see);
    const heading = await screen.findByRole("heading", { name: "What the last reading found" });
    await waitFor(() => expect(document.activeElement).toBe(heading));

    // the two cards side by side, field by field, readable as a table
    const card = item("Two versions of the card of “The Final Empire (2)”");
    const table = within(card).getByRole("table", { name: "The two cards of “The Final Empire (2)”, field by field" });
    const title = within(table).getByRole("row", { name: /^Title Mistborn/ });
    expect(within(title).getByText("Mistborn: The Final Empire")).toBeTruthy();
    expect(within(title).getByText("The Final Empire")).toBeTruthy();
    expect(within(title).getByText("this one’s")).toBeTruthy();
    expect(within(within(table).getByRole("row", { name: /^Tags / })).getByText("Epic Fantasy, Fantasy, Magic, Heist")).toBeTruthy();
    // the summary without its markup
    expect(within(table).getByText("For a thousand years the ash fell and no flowers bloomed.")).toBeTruthy();
    expect(within(card).getByText("The other fields are the same in both (11).")).toBeTruthy();

    // both changed the summary and the rating: "keep both" waits for a choice of each
    const both = within(card).getByRole("button", { name: "Keep both changes" }) as HTMLButtonElement;
    expect(both.disabled).toBe(true);
    expect(within(card).getByText(/Both cards changed this: Summary, My rating/)).toBeTruthy();
    await user.click(within(within(card).getByRole("group", { name: "Both changed Summary: keep" })).getByRole("radio", { name: "that one’s" }));
    expect(both.disabled).toBe(true);
    await user.click(within(within(card).getByRole("group", { name: "Both changed My rating: keep" })).getByRole("radio", { name: "this one’s" }));
    expect(both.disabled).toBe(false);
    // each button has its name, in a group named after the conflict
    expect(within(card).getByRole("group", { name: "Two versions of the card of “The Final Empire (2)”" })).toBeTruthy();
    expect(backend.asked("library_settle_conflict")).toEqual([]);
    await user.click(both);
    await waitFor(() =>
      expect(backend.asked("library_settle_conflict")).toEqual([
        { copy: "Brandon Sanderson/The Final Empire (2)/book (Maxime's conflicted copy 2026-12-06).json", keep: "both", picks: { description: "copy", rating: "original" } },
      ]),
    );
    expect(await screen.findByText(/^Both changes kept in the card of “The Final Empire \(2\)”\. The recycle bin did not take what was not kept/)).toBeTruthy();
    await waitFor(() => expect(screen.queryByRole("article", { name: /card of “The Final Empire/ })).toBeNull());
    // the copy is in the library's bin, which is asked again
    expect(await within(screen.getByRole("region", { name: "The library’s own bin" })).findByText("book (Maxime's conflicted copy 2026-12-06).json")).toBeTruthy();

    // a cover: which one stays
    const cover = item("Two versions of the cover of “The Well of Ascension (4)”");
    await user.click(within(cover).getByRole("button", { name: "Keep that one" }));
    await waitFor(() => expect(backend.asked("library_settle_conflict").slice(-1)[0]).toMatchObject({ copy: "Brandon Sanderson/The Well of Ascension (4)/cover-LAPTOP.jpg", keep: "copy" }));
  });

  it("shows a book's folder with no card, what it holds, and adds it as a book", async () => {
    const { backend, user } = await open();
    await user.click(await screen.findByRole("button", { name: "See them" }));
    const folder = await screen.findByRole("article", { name: "A book’s folder with no card: Terry Pratchett/Sourcery" });
    expect(within(folder).getByText("Sourcery - Terry Pratchett.epub")).toBeTruthy();
    expect(within(folder).getByText("cover.jpg.5120-3.part")).toBeTruthy();
    // a half-written entry of history/: what it was to become
    const part = item("Half written: 20261206T101500Z-book.json.4412-9.part");
    expect(within(part).getByText(/It was to become an earlier version kept in the history of Brandon Sanderson\/The Final Empire \(2\)\. That file is there, whole/)).toBeTruthy();
    await user.click(within(folder).getByRole("button", { name: "Add it as a book" }));
    await waitFor(() => expect(backend.asked("library_add_left")).toEqual([{ folder: "Terry Pratchett/Sourcery/" }]));
    expect(await screen.findByText(/^The book of Terry Pratchett\/Sourcery was added to the library\./)).toBeTruthy();
    // the library is asked again, with the book in it
    await waitFor(() => expect(backend.asked("get_library").length).toBeGreaterThan(1));
    await waitFor(() => expect(screen.queryByRole("article", { name: /folder with no card/ })).toBeNull());
    await user.click(within(part).getByRole("button", { name: "Send to the recycle bin" }));
    await waitFor(() => expect(backend.asked("library_take_away")).toEqual([{ path: "Brandon Sanderson/The Final Empire (2)/history/20261206T101500Z-book.json.4412-9.part" }]));
  });

  it("shows the library's bin, puts a book back, and empties it after a question that says how many books go", async () => {
    const { backend, user } = await open();
    await user.click(await screen.findByRole("button", { name: "See them" }));
    const bin = await screen.findByRole("region", { name: "The library’s own bin" });
    expect(await within(bin).findByText("Mort")).toBeTruthy();
    expect(within(bin).getByText("Eric")).toBeTruthy();
    await user.click(within(bin).getByRole("button", { name: "Put back “Mort”" }));
    await waitFor(() => expect(backend.asked("library_bin_put_back")).toEqual([{ entry: "20261205T183000Z-1a2b3c4d" }]));
    expect(await screen.findByText("“Mort” is back, at Terry Pratchett/Mort.")).toBeTruthy();
    await waitFor(() => expect(within(bin).queryByText("Mort")).toBeNull());

    // the question first: nothing goes while it is not answered yes
    let question = "";
    backend.answer("plugin:dialog|message", (args) => {
      question = String(args.message);
      return "No";
    });
    await user.click(within(bin).getByRole("button", { name: "Empty the bin…" }));
    await waitFor(() => expect(question).toBe("Delete for good everything the library’s bin holds? Books: 1, shelves: 1, other files: 0. They cannot be put back afterwards."));
    expect(backend.asked("library_bin_empty")).toEqual([]);
    backend.answer("plugin:dialog|message", () => "Yes");
    await user.click(within(bin).getByRole("button", { name: "Empty the bin…" }));
    // what was shown, and nothing else
    await waitFor(() => expect(backend.asked("library_bin_empty")).toEqual([{ entries: ["20261204T090000Z-5e6f7a8b", "20261203T120000Z-9c0d1e2f"] }]));
    expect(await within(bin).findByText("It holds nothing.")).toBeTruthy();
  });

  it("sets how many earlier versions each book keeps, saying first what a lower number does", async () => {
    const { backend, user } = await open();
    await user.click(await screen.findByRole("button", { name: "See them" }));
    const select = await screen.findByRole("combobox", { name: "Earlier versions kept for each book" });
    expect((select as HTMLSelectElement).value).toBe("20");
    await user.selectOptions(select, "5");
    expect(screen.getByText(/each book’s versions beyond the 5 latest go at its next change, not now/)).toBeTruthy();
    expect(backend.asked("library_history_set")).toEqual([]);
    await user.click(screen.getByRole("button", { name: "Keep 5" }));
    await waitFor(() => expect(backend.asked("library_history_set")).toEqual([{ kept: 5 }]));
    expect(await screen.findByText("Each book now keeps its 5 latest versions.")).toBeTruthy();
  });
});
