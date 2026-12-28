// @vitest-environment jsdom
// A page of tags (session 36 of the audit), drawn whole on the stand-in for Tauri
// (`testing/backend.ts`), which answers the list as `tag_list` does and renames as `rename_tag`
// does (`tagsLocally`, `tagsRenamed` in `questions.ts`). One write a book, a Stop between two, the
// order of the index's keys and the renaming taken back on the cards are the Rust side's: tested in
// `folder/find.rs` and `folder/undo.rs`.
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import { tagsLocally, tagsRenamed } from "./questions";

afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

/** The window on 24 books, their tags in turn fantasy, history, poetry, mystery: 6 books each. */
async function open() {
  const backend = new Backend(madeUpBooks(24));
  backend.install();
  const user = userEvent.setup();
  render(<App />);
  await screen.findByText(/^\d+ books · /);
  await user.click(within(screen.getByRole("navigation")).getByRole("button", { name: /^Tags/ }));
  await screen.findByRole("heading", { name: "Tags" });
  await screen.findByText("4 tags");
  return { backend, user };
}

const card = (name: string) => screen.getByRole("button", { name: new RegExp(`^${name}\\d+ books?$`) });
const cards = () => [...document.querySelectorAll<HTMLElement>(".series-card[data-card] .series-name")].map((e) => e.textContent);
const dialog = () => screen.getByRole("dialog");
const tagsOf = (backend: Backend) => backend.books.map((b) => b.tags.join());

describe("the list of tags", () => {
  it("is counted, searched and ordered as the index does", () => {
    const books = madeUpBooks(8);
    books[0] = { ...books[0], tags: ["fantasy", "Epic"] };
    const names = (query: string, order: "name" | "size") => tagsLocally(books, { query, order, from: 0 }).rows.map((r) => [r.name, r.books]);
    expect(names("", "size")).toEqual([
      ["fantasy", 2],
      ["history", 2],
      ["mystery", 2],
      ["poetry", 2],
      ["Epic", 1],
    ]);
    expect(names("", "name")[0]).toEqual(["Epic", 1]);
    expect(names("ist", "name")).toEqual([["history", 2]]);
    expect(tagsLocally(books, { query: "", order: "size", from: 1, count: 2 })).toMatchObject({ total: 5, rows: [{ name: "history" }, { name: "mystery" }] });
    // the new name in the old one's place; one that the book has already is not given twice
    expect(tagsRenamed(["Epic", "fantasy", "Humour"], "fantasy", "Fantasy")).toEqual(["Epic", "Fantasy", "Humour"]);
    expect(tagsRenamed(["Epic", "fantasy", "Humour"], "Epic", "Humour")).toEqual(["fantasy", "Humour"]);
    expect(tagsRenamed(["Epic"], "fantasy", "Fantasy")).toBeNull();
  });
});

describe("the Tags page", () => {
  it("shows each tag with its books, the largest first, and finds them by name", async () => {
    const { user, backend } = await open();
    await waitFor(() => expect(cards()).toEqual(["fantasy", "history", "mystery", "poetry"]));
    expect(card("history").textContent).toContain("6 books");
    expect(within(screen.getByRole("navigation")).getByRole("button", { name: /^Tags/ }).textContent).toBe("Tags 4");
    await user.click(screen.getByRole("radio", { name: "Name" }));
    await waitFor(() => expect(backend.asked("library_tags").some((a) => (a as { question: { order: string } }).question.order === "name")).toBe(true));
    await user.type(screen.getByRole("searchbox"), "hist");
    await screen.findByText("1 tag for “hist”");
    await waitFor(() => expect(cards()).toEqual(["history"]));
  });

  it("opens a tag as the Library filtered on it", async () => {
    const { user, backend } = await open();
    await waitFor(() => expect(cards()).toContain("history"));
    await user.click(card("history"));
    await screen.findByRole("heading", { name: "Library" });
    await waitFor(() => {
      const asked = backend.asked("library_ask") as { question: { query: string; filters: { tags?: string[] } } }[];
      expect(asked[asked.length - 1].question).toMatchObject({ query: "", filters: { tags: ["history"] } });
    });
  });

  it("renames a tag with F2, says how many books will change, and Ctrl+Z takes it all back in one key", async () => {
    const { user, backend } = await open();
    const before = tagsOf(backend);
    await waitFor(() => expect(cards()).toContain("poetry"));
    card("poetry").focus();
    await user.keyboard("{F2}");
    await screen.findByRole("dialog");
    expect(within(dialog()).getByRole("heading").textContent).toBe("Rename the tag “poetry”");
    const name = within(dialog()).getByRole("textbox", { name: "New name" });
    // the same name: nothing to do
    expect(within(dialog()).getByRole("button", { name: "Rename" }).hasAttribute("disabled")).toBe(true);
    await user.clear(name);
    await user.type(name, "  Verse ");
    await waitFor(() => expect(within(dialog()).getByRole("status").textContent).toBe("6 books will change"));
    await user.click(within(dialog()).getByRole("button", { name: "Rename" }));

    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(backend.asked("tag_rename")).toEqual([{ from: "poetry", to: "Verse" }]);
    await waitFor(() => expect(tagsOf(backend).filter((t) => t === "Verse")).toHaveLength(6));
    expect(tagsOf(backend).includes("poetry")).toBe(false);
    await waitFor(() => expect(screen.getAllByRole("status").some((s) => s.textContent?.includes("Tag renamed “Verse”: 6 books"))).toBe(true));
    await waitFor(() => expect(cards()).toContain("Verse"));

    await user.keyboard("{Control>}z{/Control}");
    await waitFor(() => expect(tagsOf(backend)).toEqual(before));
    expect(backend.asked("gesture_turn")).toEqual([{ back: true, number: null }]);
  });

  it("makes two tags one from the card's menu, saying so before it writes", async () => {
    const { user, backend } = await open();
    await waitFor(() => expect(cards()).toContain("mystery"));
    await user.pointer({ keys: "[MouseRight]", target: card("mystery") });
    await user.click(await screen.findByRole("menuitem", { name: /^Rename…/ }));
    await screen.findByRole("dialog");
    const name = within(dialog()).getByRole("textbox", { name: "New name" });
    await user.clear(name);
    await user.type(name, "fantasy");
    await waitFor(() => expect(within(dialog()).getByRole("status").textContent).toBe("“fantasy” is already the tag of 6 books: the two tags will be merged. 6 books will change."));
    await user.click(within(dialog()).getByRole("button", { name: "Merge" }));
    await waitFor(() => expect(tagsOf(backend).filter((t) => t === "fantasy")).toHaveLength(12));
    await screen.findByText("3 tags");
  });

  it("leaves everything as it was when the dialog is closed with Escape", async () => {
    const { user, backend } = await open();
    await waitFor(() => expect(cards()).toContain("history"));
    card("history").focus();
    await user.keyboard("{F2}");
    await screen.findByRole("dialog");
    await user.keyboard("x{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(backend.asked("tag_rename")).toEqual([]);
  });
});
