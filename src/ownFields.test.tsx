// @vitest-environment jsdom
// Fields of one's own in the window (docs/OWN-FIELDS.md, session OF2), drawn from `<App />` on the
// stand-in for Tauri: a field made in Settings and shown as a column, a value typed in each kind on
// a book's page, the filters by each, several books given a value, a field removed, calibre's
// columns ticked and brought. What the Rust side writes is tested there.
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import { answer, questionAsked } from "./testing/question";
import type { FieldKind } from "./ownFields";
import { windowSetting } from "./windowSettings";

type User = ReturnType<typeof userEvent.setup>;

afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

const KINDS: [name: string, kind: FieldKind, choices?: string[]][] = [
  ["Bought at", "text"],
  ["Pages", "number"],
  ["Bought on", "date"],
  ["Lent", "yesNo"],
  ["Moods", "list"],
  ["Kept in", "choice", ["Hall", "Attic"]],
];

/** A library of eight books with a field of each kind, the first three books filled in. */
function filled(): { backend: Backend; id: (name: string) => string } {
  const backend = new Backend(madeUpBooks(8));
  for (const [name, kind, choices] of KINDS) backend.own.create(name, kind, choices ?? null);
  const id = (name: string) => backend.own.fields().find((field) => field.name === name)!.id;
  const give = (n: number, values: Record<string, string | number | boolean | string[]>) => {
    backend.books[n] = { ...backend.books[n], fields: Object.fromEntries(Object.entries(values).map(([name, value]) => [id(name), value])) };
  };
  give(0, { "Bought at": "Paris", Pages: 320, "Bought on": "2026-11-05", Lent: true, Moods: ["calm", "funny"], "Kept in": "Hall" });
  give(1, { "Bought at": "Lyon", Pages: 90, "Bought on": "2025-01-31", Lent: false, Moods: ["sad"], "Kept in": "Attic" });
  give(2, { "Bought at": "Paris" });
  return { backend, id };
}

async function open(backend: Backend) {
  backend.install();
  const user = userEvent.setup();
  render(<App />);
  await screen.findByText(/^\d+ books · /);
  return { backend, user };
}

async function sortBy(user: User, name: string) {
  await user.click(screen.getByRole("button", { name: /^Sort by:/ }));
  await user.click(screen.getByRole("menuitemradio", { name }));
}

async function myLibrary(user: User) {
  await user.click(screen.getByRole("button", { name: "Settings" }));
  await user.click(await screen.findByRole("button", { name: "My library" }));
  return screen.findByRole("region", { name: "Fields of your own" });
}
const toLibrary = (user: User) => user.click(within(screen.getByRole("navigation", { name: "Main navigation" })).getByRole("button", { name: /^Library\b/ }));

const cover = (title: string) => screen.getByRole("button", { name: new RegExp(`^(Read)?${title}(?!\\d)`) });
/** The books on the wall. */
const onWall = () =>
  screen
    .getAllByRole("button", { name: /^(Read)?Book \d{3}/ })
    .map((card) => /Book \d{3}/.exec(card.getAttribute("aria-label") ?? card.textContent ?? "")![0])
    .sort();

const rows = () => [...document.querySelectorAll<HTMLElement>(".book-table-row")].sort((a, b) => Number(a.getAttribute("aria-rowindex")) - Number(b.getAttribute("aria-rowindex")));
const heads = () => screen.getAllByRole("columnheader").map((head) => (head.textContent ?? "").replace(/[▲▼↑↓\s]+$/u, ""));
const column = (name: string) => rows().map((row) => within(row).getAllByRole("cell")[heads().indexOf(name)].textContent);

describe("Settings › My library, “Fields of your own”", () => {
  it("makes a field, which the table then offers as a column and orders by", async () => {
    const { backend, user } = await open(new Backend(madeUpBooks(8)));
    const part = await myLibrary(user);
    const add = within(part).getByRole<HTMLButtonElement>("button", { name: "Add" });
    expect(add.disabled).toBe(true);
    await user.type(within(part).getByRole("textbox", { name: "Name" }), "  Bought   at ");
    await user.click(add);
    await within(part).findByText("Bought at");
    expect(backend.asked("field_create")).toEqual([{ name: "Bought at", kind: "text", choices: null }]);
    const [{ id }] = backend.own.fields();

    // the same name, as the search box hears it, is refused before it is asked
    await user.type(within(part).getByRole("textbox", { name: "Name" }), "bought AT");
    expect(within(part).getByText("There is already a field called “Bought at”.")).toBeTruthy();
    expect(within(part).getByRole<HTMLButtonElement>("button", { name: "Add" }).disabled).toBe(true);

    backend.books[4] = { ...backend.books[4], fields: { [id]: "Paris" } };
    backend.books[6] = { ...backend.books[6], fields: { [id]: "Lyon" } };
    await act(() => backend.emit("library-changed", { whole: false, books: [backend.books[4], backend.books[6]], gone: [] }));
    await toLibrary(user);
    await user.click(await screen.findByRole("radio", { name: "Table" }));
    await waitFor(() => expect(rows().length).toBeGreaterThan(0));
    expect(heads()).not.toContain("Bought at");
    await user.click(document.querySelector(".table-columns summary")!);
    await user.click(within(document.querySelector<HTMLElement>(".table-columns-list")!).getByRole("checkbox", { name: "Bought at" }));
    expect(windowSetting("columns")).toContain(`field:${id}`);
    await sortBy(user, "Bought at");
    await waitFor(() => expect(column("Bought at").slice(0, 3)).toEqual(["Lyon", "Paris", ""]));
    // its head turns the order round; what is not filled in stays last
    await user.click(within(screen.getByRole("columnheader", { name: /Bought at/ })).getByRole("button", { name: /Bought at/ }));
    await waitFor(() => expect(column("Bought at").slice(0, 3)).toEqual(["Paris", "Lyon", ""]));
  });

  it("makes a choice with its values and a number shown as stars, renames, and puts them in order", async () => {
    const { backend, user } = await open(new Backend(madeUpBooks(3)));
    const part = await myLibrary(user);
    const name = () => within(part).getByRole("textbox", { name: "Name" });
    await user.type(name(), "Kept in");
    await user.selectOptions(within(part).getByRole("combobox", { name: "Kind" }), "Choice");
    // a choice with nothing to choose is not made
    expect(within(part).getByRole<HTMLButtonElement>("button", { name: "Add" }).disabled).toBe(true);
    await user.type(within(part).getByRole("textbox", { name: /^Values to choose among/ }), "Hall, Attic,");
    await user.click(within(part).getByRole("button", { name: "Add" }));
    await within(part).findByText("Kept in");
    await user.type(name(), "Suspense");
    await user.selectOptions(within(part).getByRole("combobox", { name: "Kind" }), "Number");
    await user.click(within(part).getByRole("checkbox", { name: /^Show as stars/ }));
    await user.click(within(part).getByRole("button", { name: "Add" }));
    await waitFor(() =>
      expect(backend.own.fields().map((f) => [f.name, f.kind, f.choices ?? null, !!f.stars])).toEqual([
        ["Kept in", "choice", ["Hall", "Attic"], false],
        ["Suspense", "number", null, true],
      ]),
    );

    await user.click(await within(part).findByRole("button", { name: "Move up · Suspense" }));
    await waitFor(() => expect(backend.own.fields().map((f) => f.name)).toEqual(["Suspense", "Kept in"]));
    await user.click(within(part).getByRole("button", { name: "Move down · Suspense" }));
    await waitFor(() => expect(backend.own.fields().map((f) => f.name)).toEqual(["Kept in", "Suspense"]));

    await user.click(within(part).getByRole("button", { name: "Change · Kept in" }));
    // (its kind is not to be changed)
    expect(within(part).queryByRole("combobox")).toBeNull();
    await user.clear(name());
    await user.type(name(), "Room");
    await user.click(within(part).getByRole("button", { name: "Save" }));
    await within(part).findByText("Room");
  });

  it("removes a field once the question is answered, which says how many books have something in it", async () => {
    const { backend, id } = filled();
    localStorage.setItem("armarius.table.columns", JSON.stringify(["title", `field:${id("Bought at")}`]));
    localStorage.setItem("armarius.library.order", JSON.stringify({ order: `field:${id("Bought at")}`, descending: false }));
    const { user } = await open(backend);
    const part = await myLibrary(user);
    const remove = () => user.click(within(part).getByRole("button", { name: "Remove · Bought at" }));
    await remove();
    expect((await questionAsked()).says).toContain("What it holds (3 books) is no longer shown, but stays written beside the books.");
    await answer(user, "Cancel");
    expect(backend.asked("field_remove")).toEqual([]);
    await remove();
    await answer(user, "Remove");
    await waitFor(() => expect(within(part).queryByText("Bought at")).toBeNull());
    expect(backend.books[0].fields).toBeTruthy();
    // neither the table nor the order names it any more
    await toLibrary(user);
    await user.click(await screen.findByRole("radio", { name: "Table" }));
    await waitFor(() => expect(heads()).toEqual(["Title"]));
    expect(screen.getByRole("button", { name: /^Sort by:/ }).textContent).toContain("Recently added");
    // Ctrl+Z brings it back, with its column and the order
    await user.keyboard("{Control>}z{/Control}");
    await waitFor(() => expect(heads()).toEqual(["Title", "Bought at"]));
    expect(screen.getByRole("button", { name: /^Sort by:/ }).textContent).toContain("Bought at");
    await waitFor(() => expect(screen.getAllByRole("status").some((s) => s.textContent?.includes("Undone — Field removed: “Bought at”"))).toBe(true));
  });

  it("is not offered by a Rust side that has no fields", async () => {
    const backend = new Backend(madeUpBooks(3));
    backend.answer("fields", () => {
      throw new Error("no such command");
    });
    const { user } = await open(backend);
    await user.click(screen.getByRole("button", { name: "Settings" }));
    await user.click(await screen.findByRole("button", { name: "My library" }));
    await screen.findByRole("heading", { name: "My library" });
    expect(screen.queryByRole("region", { name: "Fields of your own" })).toBeNull();
  });
});

describe("a book's page", () => {
  it("says what is filled in; the form writes a value of each kind, and only what changed", async () => {
    const { backend, id } = filled();
    const { user } = await open(backend);
    await sortBy(user, "Title");
    // (saved, the form closes the page: it is opened again)
    const openBook = async () => user.dblClick(await screen.findByRole("button", { name: /^(Read)?Book 001/ }));
    await openBook();
    const said = async () => [...(await screen.findByRole("heading", { level: 1, name: "Book 001" })).closest("header")!.querySelectorAll(".book-own > div")].map((line) => line.textContent);
    await waitFor(async () => expect(await said()).toEqual(["Bought atParis", "Pages320", "Bought onNov 5, 2026", "LentYes", "Moodscalm, funny", "Kept inHall"]));

    await user.click(screen.getByRole("button", { name: "Edit" }));
    const retype = async (name: string, text: string) => {
      const box = await screen.findByRole("textbox", { name });
      await user.clear(box);
      if (text) await user.type(box, text);
    };
    await retype("Bought at", "");
    // a number that is none is not sent: the form waits
    await retype("Pages", "many");
    expect(screen.getByText("This is not a number.")).toBeTruthy();
    expect(screen.getByRole<HTMLInputElement>("textbox", { name: "Pages" }).validity.valid).toBe(false);
    await retype("Pages", "321,5");
    fireEvent.change(screen.getByLabelText("Bought on"), { target: { value: "2026-12-01" } });
    await user.selectOptions(screen.getByRole("combobox", { name: "Lent" }), "No");
    await retype("Moods", "sad, calm");
    await user.selectOptions(screen.getByRole("combobox", { name: "Kept in" }), "Attic");
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(backend.asked("book_update")).toHaveLength(1));
    const { edit } = backend.asked("book_update")[0] as { edit: { fields: unknown } };
    expect(edit.fields).toEqual({ [id("Bought at")]: null, [id("Pages")]: 321.5, [id("Bought on")]: "2026-12-01", [id("Lent")]: false, [id("Moods")]: ["sad", "calm"], [id("Kept in")]: "Attic" });
    await openBook();
    await waitFor(async () => expect(await said()).toEqual(["Pages321.5", "Bought onDec 1, 2026", "LentNo", "Moodssad, calm", "Kept inAttic"]));

    // the form opened and saved with nothing changed names no field
    await user.click(screen.getByRole("button", { name: "Edit" }));
    await screen.findByRole("textbox", { name: "Pages" });
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(backend.asked("book_update")).toHaveLength(2));
    expect((backend.asked("book_update")[1] as { edit: { fields: unknown } }).edit.fields).toEqual({});
  });
});

describe("the filters", () => {
  it("have a part for each field, by its kind", async () => {
    const { backend, id } = filled();
    const { user } = await open(backend);
    await user.click(await screen.findByRole("button", { name: /^Filters/ }));
    const part = async (name: string) => (await screen.findByRole("heading", { level: 3, name })).closest("section")!;
    const clear = async () => {
      await user.click(screen.getByRole("button", { name: "Clear all" }));
      await waitFor(() => expect(onWall()).toHaveLength(8));
    };
    const shows = (...books: number[]) => waitFor(() => expect(onWall()).toEqual(books.map((n) => `Book 00${n}`)));

    await user.click(within(await part("Bought at")).getByRole("checkbox", { name: /Paris/ }));
    await shows(1, 3);
    expect(screen.getByRole("button", { name: "Remove the filter: Bought at: Paris" })).toBeTruthy();
    await clear();
    await user.click(within(await part("Moods")).getByRole("checkbox", { name: /sad/ }));
    await shows(2);
    await clear();
    await user.click(within(await part("Kept in")).getByRole("button", { name: "Filled in" }));
    await shows(1, 2);
    await clear();
    await user.click(within(await part("Lent")).getByRole("button", { name: /^No\b/ }));
    await shows(2);
    await clear();
    fireEvent.change(within(await part("Pages")).getByRole("spinbutton", { name: "From" }), { target: { value: "100" } });
    await shows(1);
    await clear();
    fireEvent.change(within(await part("Bought on")).getByLabelText("To"), { target: { value: "2025-12-31" } });
    await shows(2);

    // the field gone (removed elsewhere), its filter goes with it
    backend.own.remove(id("Bought on"));
    await act(() => backend.emit("fields-changed", null));
    await waitFor(() => expect(onWall()).toHaveLength(8));
  });
});

describe("several books", () => {
  it("are given a value, emptied of another, and left alone in the rest", async () => {
    const { backend, id } = filled();
    const { user } = await open(backend);
    await sortBy(user, "Title");
    await user.keyboard("{Control>}");
    await user.click(cover("Book 001"));
    await user.keyboard("{/Control}{Shift>}");
    await user.click(cover("Book 004"));
    await user.keyboard("{/Shift}");
    await user.click(within(screen.getByRole("toolbar", { name: "Selected books" })).getByRole("button", { name: "Edit…" }));
    const dialog = within(await screen.findByRole("dialog"));
    // what they hold now is said behind the box
    expect(dialog.getByRole<HTMLInputElement>("textbox", { name: "Bought at" }).placeholder).not.toBe("");
    await user.type(dialog.getByRole("textbox", { name: "Bought at" }), "Nantes");
    await user.click(dialog.getByRole("button", { name: "None · Pages" }));
    await user.selectOptions(dialog.getByRole("combobox", { name: "Lent" }), "Yes");
    expect(dialog.getByRole("status").textContent).toBe("4 books will change: Bought at, Pages, and Lent");
    await user.click(dialog.getByRole("button", { name: "Change 4 books" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect((backend.asked("books_edit")[0] as { change: { fields: unknown } }).change.fields).toEqual({ [id("Bought at")]: "Nantes", [id("Pages")]: null, [id("Lent")]: true });
    expect(backend.books[0].fields).toEqual({ [id("Bought at")]: "Nantes", [id("Bought on")]: "2026-11-05", [id("Lent")]: true, [id("Moods")]: ["calm", "funny"], [id("Kept in")]: "Hall" });
    expect(backend.books[3].fields).toEqual({ [id("Bought at")]: "Nantes", [id("Lent")]: true });
  });
});

describe("calibre's columns", () => {
  const calibre = (backend: Backend) => {
    backend.own.calibre = [
      { label: "bought", name: "Bought", kind: "text", as: "text", values: { 1: "Paris", 2: "Lyon" } },
      { label: "stars", name: "Suspense", kind: "rating", as: "number", values: { 1: 4 } },
      { label: "never", name: "Never used", kind: "bool", as: "yesNo", values: {} },
      { label: "sum", name: "Worked out", kind: "composite", as: null, values: {} },
    ];
    return backend;
  };

  it("are ticked and brought in from Settings; Ctrl+Z takes them back", async () => {
    const { backend, user } = await open(calibre(new Backend(madeUpBooks(4))));
    await myLibrary(user);
    const part = within(await screen.findByRole("region", { name: "Bring in calibre’s columns" }));
    expect(part.getByText("calibre’s column “Worked out” is not carried over: it stays, untouched, in calibre’s own file.")).toBeTruthy();
    const ticked = () => part.getAllByRole<HTMLInputElement>("checkbox").map((box) => box.checked);
    // one no book has anything in is not proposed
    expect(ticked()).toEqual([true, true, false]);
    await user.click(part.getByRole("button", { name: "Bring in the ticked columns" }));
    await waitFor(() => expect(backend.asked("calibre_columns_bring")).toEqual([{ labels: ["bought", "stars"] }]));
    await within(await screen.findByRole("region", { name: "Fields of your own" })).findByText("Bought");
    expect(backend.own.fields().map((f) => [f.name, f.calibre, !!f.stars])).toEqual([
      ["Bought", "#bought", false],
      ["Suspense", "#stars", true],
    ]);
    await waitFor(() => expect(screen.getAllByRole("status").some((s) => s.textContent?.includes("calibre’s columns brought in: 2 books"))).toBe(true));
    // those brought are not offered again
    await waitFor(() => expect(part.getAllByRole("checkbox")).toHaveLength(1));

    await user.keyboard("{Control>}z{/Control}");
    await waitFor(() => expect(backend.books[0].fields).toBeUndefined());
    await waitFor(() => expect(within(screen.getByRole("region", { name: "Fields of your own" })).queryByText("Bought")).toBeNull());
    await waitFor(() => expect(part.getAllByRole("checkbox")).toHaveLength(3));
  });

  it("are ticked when a calibre library is taken in", async () => {
    const backend = calibre(new Backend(madeUpBooks(4)));
    let library = false;
    backend.answer("get_library", () => (library ? backend.view() : null));
    backend.answer("library_proposed", () => []);
    backend.answer("plugin:dialog|open", () => "C:/Calibre Library");
    backend.answer("library_inspect", () => ({ target: "C:/Calibre Library", kind: "calibre", books: 4, files: 4, bytes: 1, toMove: 0, columns: backend.own.columns() }));
    backend.answer("library_adopt", () => {
      library = true;
      return { kind: "calibre", books: 4, kept: 0, moved: 0, missingFiles: [], failed: [], duplicates: [], cut: 2, seconds: 1, cancelled: false, view: backend.view() };
    });
    backend.install();
    const user = userEvent.setup();
    render(<App />);
    await user.click(await screen.findByRole("button", { name: "Choose the folder…" }));
    await user.click(await screen.findByRole("checkbox", { name: /^Suspense/ }));
    await user.click(screen.getByRole("button", { name: "Use this folder" }));
    await waitFor(() => expect(backend.asked("library_adopt")).toEqual([{ target: "C:/Calibre Library", columns: ["bought"] }]));
    // (what was too long for a field is said, not cut in silence)
    expect(await screen.findByText("Values too long for a field were cut; calibre’s own file still has them whole: 2")).toBeTruthy();
  });
});
