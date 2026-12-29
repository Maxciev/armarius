// @vitest-environment jsdom
// The boxes that complete themselves with the names the library knows (`components/NameBox.tsx`),
// in the form of a book's page and in the dialog of several books, drawn from `<App />` on the
// stand-in for Tauri: what is written ahead is the box's only once it is taken.
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";

afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

/** A library of two sagas of Warhammer, and the first book's form, or the dialog of several. */
async function open(where: "form" | "dialog") {
  const books = madeUpBooks(12).map((book, i) => ({
    ...book,
    series: i < 2 ? "Warhammer" : i < 8 ? "Warhammer 40,000" : null,
    seriesIndex: i < 8 ? i + 1 : null,
    tags: i < 6 ? ["Fantasy", "Grimdark"] : ["Humour"],
  }));
  const backend = new Backend(books);
  backend.install();
  const user = userEvent.setup();
  render(<App />);
  await screen.findByText(/^\d+ books · /);
  const cover = screen.getByRole("button", { name: new RegExp(`^(Read)?${books[11].title}(?!\\d)`) });
  if (where === "form") {
    await user.click(cover);
    await user.click(await screen.findByRole("button", { name: "Edit" }));
  } else {
    cover.focus();
    await user.keyboard("e");
    await screen.findByRole("dialog");
  }
  return { backend, user };
}

const box = (name: string) => screen.getByRole<HTMLInputElement>("textbox", { name: new RegExp(`^${name}`) });
const chosen = (field: HTMLInputElement) => field.value.slice(field.selectionStart!, field.selectionEnd!);
const offers = () => [...document.querySelectorAll(".name-list [role=option]")].map((o) => o.firstElementChild!.textContent);

describe("a box that completes itself, in a book's form", () => {
  it("writes the rest of the name ahead, Tab takes it, and a space goes on to the longer name", async () => {
    const { user, backend } = await open("form");
    const series = box("Series");
    await user.click(series);
    await waitFor(() => expect(backend.asked("library_names")).toEqual([{ kind: "series" }]));
    await user.type(series, "war");
    await waitFor(() => expect(series.value).toBe("warhammer"));
    expect(chosen(series)).toBe("hammer");
    expect(offers()).toEqual(["Warhammer", "Warhammer 40,000"]);
    await user.keyboard("{End}");
    // (as the library writes it)
    expect(series.value).toBe("Warhammer");
    expect(offers()).toEqual([]);
    await user.keyboard(" ");
    expect(series.value).toBe("Warhammer 40,000");
    expect(chosen(series)).toBe("40,000");
    await user.tab();
    expect(series.value).toBe("Warhammer 40,000");
    expect(document.activeElement).not.toBe(series);
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(backend.asked("book_update")).toHaveLength(1));
    expect(backend.asked("book_update")[0].edit).toMatchObject({ series: { name: "Warhammer 40,000" } });
  });

  it("types a new name over what is written ahead, and leaves it as typed elsewhere", async () => {
    const { user } = await open("form");
    const series = box("Series");
    await user.click(series);
    await user.type(series, "war");
    await waitFor(() => expect(series.value).toBe("warhammer"));
    await user.keyboard(" and Peace");
    expect(series.value).toBe("war and Peace");
    await user.clear(series);
    await user.type(series, "War");
    expect(series.value).toBe("Warhammer");
    // a click elsewhere takes nothing
    await user.click(box("Title"));
    expect(series.value).toBe("War");
  });

  it("Backspace takes away what is written ahead, and nothing is written back", async () => {
    const { user } = await open("form");
    const series = box("Series");
    await user.click(series);
    await user.type(series, "war");
    await waitFor(() => expect(series.value).toBe("warhammer"));
    await user.keyboard("{Backspace}");
    expect(series.value).toBe("war");
    expect(offers()).toEqual([]);
  });

  it("Escape closes the list and keeps the form; Enter takes a name and sends no form", async () => {
    const { user, backend } = await open("form");
    const series = box("Series");
    await user.click(series);
    await user.type(series, "war");
    await waitFor(() => expect(offers()).toHaveLength(2));
    await user.keyboard("{Escape}");
    expect(series.value).toBe("war");
    expect(offers()).toEqual([]);
    expect(series.isConnected).toBe(true);
    await user.keyboard("h{ArrowDown}{Enter}");
    expect(series.value).toBe("Warhammer 40,000");
    expect(backend.asked("book_update")).toEqual([]);
  });

  it("completes the tag being typed among others, and does not offer one that is there", async () => {
    const { user } = await open("form");
    const tags = box("Tags");
    await user.clear(tags);
    await user.type(tags, "Fantasy, g");
    await waitFor(() => expect(tags.value).toBe("Fantasy, grimdark"));
    await user.keyboard("{Enter}, f");
    expect(tags.value).toBe("Fantasy, Grimdark, f");
    expect(offers()).toEqual([]);
  });

  it("offers nothing while letters are composed, then once they are", async () => {
    const { user } = await open("form");
    const series = box("Series");
    await user.click(series);
    fireEvent.compositionStart(series);
    fireEvent.input(series, { target: { value: "war" }, isComposing: true });
    expect(series.value).toBe("war");
    fireEvent.compositionEnd(series);
    await waitFor(() => expect(series.value).toBe("warhammer"));
  });
});

describe("a box that completes itself, in the dialog of several books", () => {
  it("Escape closes the list and not the dialog, and a tag taken is added at once", async () => {
    const { user } = await open("dialog");
    const dialog = screen.getByRole("dialog");
    const tag = within(dialog).getByRole<HTMLInputElement>("textbox", { name: "Add a tag" });
    await user.type(tag, "gri");
    await waitFor(() => expect(tag.value).toBe("grimdark"));
    await user.keyboard("{Escape}");
    expect(screen.getByRole("dialog")).toBe(dialog);
    await user.keyboard("m{Enter}");
    expect(tag.value).toBe("");
    expect(dialog.querySelector(".edit-tag.added")!.textContent).toContain("Grimdark");
    // a click in the list does the same
    await user.type(tag, "fan");
    await user.click(await screen.findByRole("option", { name: "Fantasy" }));
    expect(dialog.querySelectorAll(".edit-tag.added")).toHaveLength(2);
  });
});
