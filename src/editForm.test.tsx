// @vitest-environment jsdom
// The form of one book ("Edit" on its page), with the keyboard alone (lot A of docs/DESIGN-AUDIT.md):
// opened on its title, left by Escape, which asks first when something was typed; what keeps it
// from being saved is said beside the box; what is done with the book waits while it is edited; a
// screen reader has the form's landmark and its heading. Its buttons in sight at the foot are the
// stylesheet's: read here, looked at in the preview.
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { answer, questionAsked } from "./testing/question";
import { rulesOf, stylesheet } from "./testing/stylesheet";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import type { ReaderDevice } from "./types";

afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

const KOBO: ReaderDevice = {
  root: "E:\\",
  transport: "disk",
  key: "kobo-1",
  name: "Kobo Libra 2",
  profile: "kobo",
  recognised: "auto",
  formats: ["KEPUB", "EPUB", "PDF"],
  booksFolder: "",
  firmware: null,
  freeBytes: 1e10,
  totalBytes: 3e10,
  onDevice: [],
};

const TITLE = "Book 003";
const layer = () => document.querySelector<HTMLElement>(".book-layer")!;
const form = () => layer().querySelector("form");
const box = (name: string | RegExp) => within(form()!).getByRole<HTMLInputElement>("textbox", { name });
const button = (name: string | RegExp) => within(layer()).getByRole<HTMLButtonElement>("button", { name });

/** The page of "Book 003", its form open by the keyboard. */
async function editing(backend = new Backend(madeUpBooks(24))) {
  backend.install();
  const user = userEvent.setup();
  render(<App />);
  await screen.findByText(/^\d+ books? · /);
  await user.click(await screen.findByRole("button", { name: new RegExp(`^(Read)?${TITLE}(?!\\d)`) }));
  await screen.findByRole("heading", { level: 1, name: TITLE });
  button("Edit").focus();
  await user.keyboard("{Enter}");
  await waitFor(() => expect(form()).toBeTruthy());
  return { backend, user };
}

describe("the form of a book, by the keyboard", () => {
  it("opens on its title; Escape puts it away when nothing was typed, back on “Edit”", async () => {
    const { user } = await editing();
    expect(document.activeElement).toBe(box("Title"));
    await user.keyboard("{Escape}");
    await waitFor(() => expect(form()).toBeNull());
    // (the form alone: the book's page is still there, and the next Escape leaves it)
    expect(document.activeElement).toBe(button("Edit"));
    await user.keyboard("{Escape}");
    await waitFor(() => expect(layer()).toBeNull());
  });

  it("asks before what was typed is lost: kept, the keyboard back in the box; else put away", async () => {
    const { user, backend } = await editing();
    await user.type(box("Title"), " bis");
    await user.keyboard("{Escape}");
    expect(await questionAsked()).toEqual({ says: "Leave without saving? What you typed will be lost.", buttons: ["Keep editing", "Don’t save"] });
    // (Escape again is a no, and nothing else)
    await user.keyboard("{Escape}");
    await waitFor(() => expect(document.querySelector(".confirming")).toBeNull());
    expect(box("Title").value).toBe(`${TITLE} bis`);
    await waitFor(() => expect(document.activeElement).toBe(box("Title")));

    await user.keyboard("{Escape}");
    await answer(user, "Don’t save");
    await waitFor(() => expect(form()).toBeNull());
    await waitFor(() => expect(document.activeElement).toBe(button("Edit")));
    expect(screen.getByRole("heading", { level: 1, name: TITLE })).toBeTruthy();
    expect(backend.asked("book_update")).toEqual([]);
  });

  it("Escape is heard wherever the keyboard is on the page", async () => {
    const { user } = await editing();
    (document.activeElement as HTMLElement).blur();
    await user.keyboard("{Escape}");
    await waitFor(() => expect(form()).toBeNull());
    expect(layer()).toBeTruthy();
  });

  it("“Back” asks too before what was typed is lost", async () => {
    const { user } = await editing();
    await user.type(box("Title"), " bis");
    await user.click(within(layer()).getByRole("button", { name: /Back/ }));
    await answer(user, "Keep editing");
    expect(box("Title").value).toBe(`${TITLE} bis`);
    await user.click(within(layer()).getByRole("button", { name: /Back/ }));
    await answer(user, "Don’t save");
    await waitFor(() => expect(layer()).toBeNull());
  });

  it("keeps “Save” and “Cancel” in sight at its foot, and what has the keyboard out from under them", () => {
    const rules = rulesOf(stylesheet());
    const foot = rules.find((rule) => rule.selector === ".panel > .book-form-foot");
    expect(foot?.decls.position).toBe("sticky");
    expect(foot?.decls.bottom).toBeTruthy();
    expect(rules.find((rule) => rule.selector.includes(".book-layer:has(.book-form-foot)"))?.decls["scroll-padding-bottom"]).toBeTruthy();
  });
});

describe("the form left for another page", () => {
  const menu = () => within(screen.getByRole("navigation", { name: "Main navigation" }));

  it("the menu asks before what was typed is lost, and goes there once agreed to", async () => {
    const { user, backend } = await editing();
    await user.type(box("Title"), " bis");
    await user.click(menu().getByRole("button", { name: /^Authors/ }));
    expect(await questionAsked()).toEqual({ says: "Leave without saving? What you typed will be lost.", buttons: ["Keep editing", "Don’t save"] });
    await answer(user, "Keep editing");
    expect(box("Title").value).toBe(`${TITLE} bis`);
    await user.click(menu().getByRole("button", { name: /^Authors/ }));
    await answer(user, "Don’t save");
    expect(await screen.findByRole("heading", { level: 1, name: "Authors" })).toBeTruthy();
    expect(layer()).toBeNull();
    expect(backend.asked("book_update")).toEqual([]);
  });

  it("asks nothing when nothing was typed, nor once it is saved or put away", async () => {
    const { user, backend } = await editing();
    await user.click(menu().getByRole("button", { name: /^Series/ }));
    expect(await screen.findByRole("heading", { level: 1, name: "Series" })).toBeTruthy();
    expect(document.querySelector(".confirming")).toBeNull();

    await user.click(menu().getByRole("button", { name: /^Library/ }));
    await user.click(await screen.findByRole("button", { name: new RegExp(`^(Read)?${TITLE}(?!\\d)`) }));
    await user.click(await screen.findByRole("button", { name: "Edit" }));
    await user.type(box("Title"), " bis");
    await user.click(button("Save"));
    await waitFor(() => expect(backend.asked("book_update")).toHaveLength(1));
    // (saved, the page is left for the one it was opened from: no question then either)
    await waitFor(() => expect(layer()).toBeNull());
    expect(document.querySelector(".confirming")).toBeNull();
  });

  it("words typed in the search box ask too: the form kept, the box holds what it held", async () => {
    const { user } = await editing();
    await user.type(box("Title"), " bis");
    const search = screen.getByRole<HTMLInputElement>("searchbox");
    await user.type(search, "A");
    await answer(user, "Keep editing");
    await waitFor(() => expect(search.value).toBe(""));
    expect(box("Title").value).toBe(`${TITLE} bis`);
    await user.type(search, "A");
    await answer(user, "Don’t save");
    await waitFor(() => expect(layer()).toBeNull());
    expect(search.value).toBe("A");
  });
});

describe("what keeps the form from being saved", () => {
  /** What is said beside a box, as a screen reader has it: described by it. */
  const saidOf = (input: HTMLElement) =>
    (input.getAttribute("aria-describedby") ?? "")
      .split(" ")
      .map((id) => document.getElementById(id)?.textContent ?? "")
      .join(" ");

  it("an empty title is said beside it, and nothing is sent", async () => {
    const { user, backend } = await editing();
    await user.clear(box("Title"));
    expect(button("Save").disabled).toBe(false);
    await user.click(button("Save"));
    expect(box("Title").getAttribute("aria-invalid")).toBe("true");
    expect(saidOf(box("Title"))).toContain("A book needs a title.");
    // (the keyboard is on what is to be put right)
    expect(document.activeElement).toBe(box("Title"));
    expect(backend.asked("book_update")).toEqual([]);

    await user.type(box("Title"), "Found");
    expect(box("Title").hasAttribute("aria-invalid")).toBe(false);
    expect(within(form()!).queryByText("A book needs a title.")).toBeNull();
    await user.keyboard("{Enter}");
    await waitFor(() => expect(backend.asked("book_update")).toHaveLength(1));
  });

  it("a date that is none is said once its box is left, not while it is typed", async () => {
    const { user, backend } = await editing();
    const date = () => box(/^First published/);
    await user.clear(date());
    await user.type(date(), "yesterday");
    expect(date().hasAttribute("aria-invalid")).toBe(false);
    await user.tab();
    expect(date().getAttribute("aria-invalid")).toBe("true");
    expect(saidOf(date())).toContain("This is not a date.");
    // (what a date may be stays said with it)
    expect(saidOf(date())).toContain("A year (1987)");
    await user.click(button("Save"));
    expect(document.activeElement).toBe(date());
    expect(backend.asked("book_update")).toEqual([]);
    for (const good of ["1987", "1987-11", "1987-11-12"]) {
      await user.clear(date());
      await user.type(date(), good);
      expect(date().hasAttribute("aria-invalid"), good).toBe(false);
    }
    await user.click(button("Save"));
    await waitFor(() => expect(backend.asked("book_update")).toHaveLength(1));
  });
});

describe("a number of the form", () => {
  it.each([
    ["Number in the series", "Series"],
    ["Number in the cycle", "Cycle"],
  ])("“%s” that is none is said beside its box, and nothing is sent", async (name) => {
    const { user, backend } = await editing();
    await user.clear(box(name));
    await user.type(box(name), "three");
    // (not while it is typed: once the box is left)
    expect(box(name).hasAttribute("aria-invalid")).toBe(false);
    await user.tab();
    expect(box(name).getAttribute("aria-invalid")).toBe("true");
    expect(document.getElementById(box(name).getAttribute("aria-describedby")!.split(" ")[0])?.textContent).toBe("This is not a number.");
    await user.click(button("Save"));
    expect(document.activeElement).toBe(box(name));
    expect(backend.asked("book_update")).toEqual([]);
    for (const good of ["3", "2.5", "2,5"]) {
      await user.clear(box(name));
      await user.type(box(name), good);
      expect(box(name).hasAttribute("aria-invalid"), good).toBe(false);
    }
    // (none: in the series, without a number)
    await user.clear(box(name));
    expect(box(name).hasAttribute("aria-invalid")).toBe(false);
    await user.click(button("Save"));
    await waitFor(() => expect(backend.asked("book_update")).toHaveLength(1));
  });
});

describe("the page around the form", () => {
  it("what is done with the book waits while it is edited", async () => {
    const backend = new Backend(madeUpBooks(24));
    backend.plugged = [KOBO];
    const { user } = await editing(backend);
    const side = within(layer().querySelector<HTMLElement>(".book-side")!);
    await side.findByRole("button", { name: /Kobo Libra 2/ });
    const live = () =>
      side
        .getAllByRole<HTMLButtonElement>("button")
        .filter((one) => !one.disabled)
        .map((one) => one.getAttribute("aria-label") ?? one.textContent);
    expect(live().filter((name) => name !== "See it larger")).toEqual([]);
    await user.keyboard("{Escape}");
    await waitFor(() => expect(form()).toBeNull());
    expect(live()).toEqual(expect.arrayContaining(["Read", "More actions", "Mark as read", "Send to Kobo Libra 2", "Change the cover…"]));
  });

  it("the two numbers say what they number", async () => {
    await editing();
    expect(box("Number in the series")).toBeTruthy();
    expect(box("Number in the cycle")).toBeTruthy();
    expect(within(form()!).queryAllByRole("textbox", { name: "Number" })).toEqual([]);
  });

  it("the five stars have the form's whole width in a narrow window, as the date and its calendar", async () => {
    await editing();
    const narrow = rulesOf(stylesheet()).filter((rule) => rule.media === "@media (max-width: 699.98px)" && rule.decls["grid-column"] === "1 / -1");
    const across = (element: Element) => narrow.some((rule) => element.matches(rule.selector));
    expect(across(form()!.querySelector(".stars-choice")!.closest(".book-field")!)).toBe(true);
    expect(across(box("Number in the series").closest(".book-field")!)).toBe(false);
  });

  it("the form is in the page's main part, under a heading that names the book", async () => {
    await editing();
    expect(form()!.closest("main")?.closest("[inert]")).toBeNull();
    expect(within(form()!.closest("main")!).getByRole("heading", { level: 1, name: `Edit “${TITLE}”` })).toBeTruthy();
    expect(screen.getByRole("form", { name: `Edit “${TITLE}”` })).toBe(form());
  });
});
