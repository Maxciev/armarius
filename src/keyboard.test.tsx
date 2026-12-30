// @vitest-environment jsdom
// The window with the keyboard alone (session 56 of the audit): the gestures of the release's run
// (`window-run.mjs pages`, session 40) made without a click, from `<App />` with only Tauri stood
// in for. Tab and Shift+Tab, the arrows, Enter, Space, Escape and the shortcuts; no pointer. And
// where the keyboard is once the page changes: at the page's head, whose title is said, and back
// on the book left.
//
// What the run does that is not here: a file dropped on the wall or on a book's page (the
// system's drag, which no key makes; "Add books…" opens the system's own dialog), a cover dragged
// onto a shelf (the cover's menu does it below), a book converted (its file's menu, as the
// shelf's), and the pages turned in the reader (the engine is not drawn by jsdom: see
// `bookReader.test.tsx`, which turns them by the keys).
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";

afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

type User = ReturnType<typeof userEvent.setup>;

async function open(backend = new Backend(madeUpBooks(24)), strict = false) {
  backend.install();
  const user = userEvent.setup();
  const drawn = render(<App />, { reactStrictMode: strict });
  await screen.findByText(/^\d+ books · /);
  return { backend, user, ...drawn };
}

const focused = () => document.activeElement as HTMLElement;
/** What a screen reader says of the element with the focus: its name, or its words. */
const said = () => (focused().getAttribute("aria-label") || focused().textContent || "").replace(/\s+/g, " ").trim();

/** Tab, as many times as it takes to reach what `wanted` says (150 at most). */
async function tabTo(user: User, wanted: (e: HTMLElement) => boolean, back = false) {
  for (let i = 0; i < 150; i++) {
    if (focused() !== document.body && wanted(focused())) return focused();
    await user.tab({ shift: back });
  }
  throw new Error(`Tab never reached it; the focus is on ${focused().outerHTML.slice(0, 120)}`);
}
const named = (pattern: RegExp) => (e: HTMLElement) => pattern.test((e.getAttribute("aria-label") || e.textContent || "").replace(/\s+/g, " ").trim());
const aCover = (e: HTMLElement) => e.classList.contains("book-card");

/** The menu's page, by Tab and Enter. */
async function page(user: User, name: string) {
  await tabTo(user, (e) => !!e.closest("nav") && named(new RegExp(`^${name}\\b`))(e));
  await user.keyboard("{Enter}");
}

/** Shift+F10: the browser turns it into the menu of what has the focus (jsdom does not). */
async function menuKey(user: User) {
  await user.keyboard("{Shift>}{F10}{/Shift}");
  fireEvent.contextMenu(focused());
  await screen.findByRole("menu");
}

/** Down the menu open to the item named so, then Enter. */
async function pick(user: User, name: RegExp) {
  for (let i = 0; i < 40 && !name.test(said()); i++) await user.keyboard("{ArrowDown}");
  expect(said()).toMatch(name);
  await user.keyboard("{Enter}");
}

const heading = () => screen.getAllByRole("heading", { level: 1 })[0];

describe("the window with the keyboard alone", () => {
  it("makes the release run's gestures", async () => {
    const { user, backend, container } = await open();

    // ---- home, then the library: the keyboard at each page's head
    await page(user, "Home");
    await waitFor(() => expect(focused()).toBe(heading()));
    expect(said()).toBe("Home");
    await page(user, "Library");
    await waitFor(() => expect(focused()).toBe(heading()));
    expect(said()).toBe("Library");

    // ---- five books chosen, then edited at once (E): a tag added
    const first = await tabTo(user, aCover);
    const ids = () => [...container.querySelectorAll<HTMLElement>("main.content .book-card[data-book]")].map((c) => Number(c.dataset.book));
    const wall = ids();
    expect(Number(first.dataset.book)).toBe(wall[0]);
    await user.keyboard(" {Shift>}{ArrowRight}{ArrowRight}{ArrowRight}{ArrowRight}{/Shift}");
    expect(within(screen.getByRole("toolbar", { name: "Selected books" })).getByText("5 books selected")).toBeTruthy();
    await user.keyboard("e");
    const edit = await screen.findByRole("dialog", { name: "Edit 5 books" });
    await waitFor(() => expect(focused()).toBe(within(edit).getByRole("textbox", { name: "Add a tag" })));
    await user.keyboard("by-keys{Enter}");
    await tabTo(user, named(/^Change 5 books$/));
    await user.keyboard("{Enter}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    const five = wall.slice(0, 5);
    const tagged = () => backend.books.filter((b) => five.includes(b.id)).every((b) => b.tags.includes("by-keys"));
    const untagged = () => backend.books.filter((b) => five.includes(b.id)).every((b) => !b.tags.includes("by-keys"));
    await waitFor(() => expect(tagged()).toBe(true));
    // the keyboard back where it was before the dialog
    await waitFor(() => expect(aCover(focused())).toBe(true));

    // ---- Ctrl+Z, Ctrl+Shift+Z, Ctrl+Z
    await user.keyboard("{Control>}z{/Control}");
    await waitFor(() => expect(untagged()).toBe(true));
    await user.keyboard("{Control>}{Shift>}z{/Shift}{/Control}");
    await waitFor(() => expect(tagged()).toBe(true));
    await user.keyboard("{Control>}z{/Control}");
    await waitFor(() => expect(untagged()).toBe(true));
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("toolbar", { name: "Selected books" })).toBeNull());

    // ---- a tag renamed from the page of tags (its card's menu), then Ctrl+Z
    await page(user, "Tags");
    await waitFor(() => expect(said()).toBe("Tags"));
    // (one card of the grid is a stop of Tab; the arrows go from card to card)
    await tabTo(user, (e) => e.classList.contains("series-card"));
    for (let i = 0; i < 10 && !/^mystery/.test(said()); i++) await user.keyboard("{ArrowRight}");
    await menuKey(user);
    await pick(user, /^Rename…/);
    const rename = await screen.findByRole("dialog", { name: /mystery/ });
    // the name chosen whole, to be typed over
    expect(focused()).toBe(within(rename).getByRole("textbox", { name: "New name" }));
    await user.keyboard("Whodunit");
    await waitFor(() => expect((within(rename).getByRole("button", { name: "Rename" }) as HTMLButtonElement).disabled).toBe(false));
    await user.keyboard("{Enter}");
    await waitFor(() => expect(backend.asked("tag_rename")).toEqual([{ from: "mystery", to: "Whodunit" }]));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await user.keyboard("{Control>}z{/Control}");
    await waitFor(() => expect(backend.books.some((b) => b.tags.includes("mystery"))).toBe(true));

    // ---- the wall grouped by series, then not
    await page(user, "Library");
    await waitFor(() => expect(said()).toBe("Library"));
    await tabTo(user, named(/^Group by/));
    await user.keyboard("{Enter}");
    await screen.findByRole("menu");
    await pick(user, /^Series$/);
    await waitFor(() => expect(container.querySelector(".wall-group-head")).toBeTruthy());
    await tabTo(user, named(/^Group by/), true);
    await user.keyboard("{Enter}");
    await screen.findByRole("menu");
    await pick(user, /^None$/);
    await waitFor(() => expect(container.querySelector(".wall-group-head")).toBeNull());

    // ---- a shelf made, and a book put on it from its cover's menu
    await page(user, "Shelves");
    await waitFor(() => expect(said()).toBe("Shelves"));
    await tabTo(user, named(/^Name of the shelf$/));
    await user.keyboard("By the keys{Enter}");
    await waitFor(() => expect(backend.shelves.some((s) => s.name === "By the keys")).toBe(true));
    await page(user, "Library");
    await waitFor(() => expect(said()).toBe("Library"));
    const shelved = await tabTo(user, aCover);
    await menuKey(user);
    await pick(user, /^Put on a shelf…/);
    await screen.findByRole("menuitemcheckbox", { name: /By the keys/ });
    await pick(user, /By the keys/);
    await waitFor(() => expect(backend.shelves.find((s) => s.name === "By the keys")?.books).toEqual([Number(shelved.dataset.book)]));
    await user.keyboard("{Escape}");

    // ---- two books made one
    const count = backend.books.length;
    await tabTo(user, aCover);
    await user.keyboard("{ArrowRight}{ArrowRight} {Shift>}{ArrowRight}{/Shift}");
    expect(within(screen.getByRole("toolbar", { name: "Selected books" })).getByText("2 books selected")).toBeTruthy();
    await menuKey(user);
    await pick(user, /^Merge these two books…/);
    const merge = await screen.findByRole("dialog", { name: /^Merge into one book: / });
    // the focus on "Merge" once the two are compared
    await waitFor(() => expect(focused()).toBe(within(merge).getByRole("button", { name: "Merge" })));
    await user.keyboard("{Enter}");
    await waitFor(() => expect(backend.books.length).toBe(count - 1));
    await user.keyboard("{Escape}");

    // ---- a book's page opened by Enter, its title said; left by Escape, back on its cover
    const book = await tabTo(user, aCover);
    const id = book.dataset.book;
    await user.keyboard("{Enter}");
    await waitFor(() => expect(focused().closest(".book-layer")).toBeTruthy());
    expect(focused().tagName).toBe("H1");
    await user.keyboard("{Escape}");
    await waitFor(() => expect(container.querySelector(".book-layer")).toBeNull());
    await waitFor(() => expect(focused().dataset.book).toBe(id));

    // ---- read: the keyboard in the reader, on the book's title; Alt+Left, back on the book's page
    await user.keyboard("{Enter}");
    await waitFor(() => expect(focused().tagName).toBe("H1"));
    await tabTo(user, named(/^Read$/));
    await user.keyboard("{Enter}");
    await screen.findByRole("tablist", { name: "Open books" });
    await waitFor(() => expect(focused().classList.contains("reading-title")).toBe(true));
    await user.keyboard("{Alt>}{ArrowLeft}{/Alt}");
    await waitFor(() => expect(container.querySelector(".reading-layer")?.hasAttribute("data-away")).toBe(true));
    // (the book's page it was read from, under it: at its head)
    await waitFor(() => expect(focused().closest(".book-layer") && focused().tagName).toBe("H1"));

    // ---- every folder renamed Author/Title (Settings, My library), then Ctrl+Z
    await page(user, "Settings");
    await waitFor(() => expect(said()).toBe("Settings"));
    await tabTo(user, named(/^My library$/));
    await user.keyboard("{Enter}");
    // (another part of Settings: the keyboard stays on the list of parts)
    expect(said()).toBe("My library");
    await tabTo(user, named(/^Rename every folder…$/));
    await user.keyboard("{Enter}");
    await tabTo(user, named(/^Rename \d+ folders$/));
    await user.keyboard("{Enter}");
    await waitFor(() => expect(backend.asked("folders_rename")).toHaveLength(1));
    await waitFor(() => expect(backend.gestures[backend.gestures.length - 1]?.what.kind).toBe("rename"));
    await user.keyboard("{Control>}z{/Control}");
    await waitFor(() => expect(backend.asked("gesture_turn").length).toBeGreaterThan(0));
  }, 60_000);
});

describe("where the keyboard is when the page changes", () => {
  it("at the head of the page come to, its title said; never taken from the search box", async () => {
    const { user } = await open();
    await page(user, "Series");
    await waitFor(() => expect(focused()).toBe(heading()));
    expect(focused().textContent).toBe("Series");
    // the next Tab goes on from the page's head, not from the menu's top
    await user.tab();
    expect(focused().closest("main.content")).toBeTruthy();

    // words typed on a series' page lead to the library: the keyboard stays in the box
    await tabTo(user, (e) => e.classList.contains("series-card"));
    await user.keyboard("{Enter}");
    await waitFor(() => expect(focused()).toBe(heading()));
    expect(focused().textContent).not.toBe("Series");
    const box = screen.getByRole("searchbox", { name: "Search" });
    await act(async () => box.focus());
    await user.keyboard("Book");
    await waitFor(() => expect(heading().textContent).toBe("Library"));
    expect(focused()).toBe(box);
  });

  it("going back, on the book left", async () => {
    const { user, container } = await open();
    await page(user, "Library");
    const book = await tabTo(user, aCover);
    await user.keyboard("{Enter}");
    await waitFor(() => expect(focused().closest(".book-layer")).toBeTruthy());
    await user.keyboard("{Alt>}{ArrowLeft}{/Alt}");
    await waitFor(() => expect(container.querySelector(".book-layer")).toBeNull());
    await waitFor(() => expect(focused().dataset.book).toBe(book.dataset.book));
    // and its cover is marked as come back (the movement, none when the system asks for less)
    expect(focused().hasAttribute("data-back")).toBe(true);
  });

  for (const strict of [false, true])
    it(`the palette put away by Escape, back where it was${strict ? ", drawn twice as in development" : ""}`, async () => {
      const { user } = await open(undefined, strict);
      await page(user, "Library");
      const book = await tabTo(user, aCover);
      await user.keyboard("{Control>}k{/Control}");
      const palette = await screen.findByRole("dialog", { name: "Pages and actions" });
      expect(palette.contains(focused())).toBe(true);
      await user.keyboard("{Escape}");
      await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
      await waitFor(() => expect(focused()).toBe(book));
    });
});
