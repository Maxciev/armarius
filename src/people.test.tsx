// @vitest-environment jsdom
// The people of a library in the window (docs/EVERYWHERE.md, decisions 6 to 9): nothing of it with
// one; someone added, chosen at the foot of the menu, whose marks are their own; an e-reader's
// person; someone removed. The Rust side is stood in for.
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import { emit } from "@tauri-apps/api/event";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, takeInstalled } from "./testing/backend";
import { FIRST, atWindow, isShared, ownerOf, personColour, readersNamed, type Person } from "./people";
import { READER_COLORS, type KnownReader } from "./readers";

afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
  localStorage.clear();
});

const reader = (key: string, owner: string | null = null, person?: string): KnownReader => ({
  key,
  name: `Reader ${key}`,
  profile: "kobo",
  seenAt: "",
  books: [],
  owner,
  ...(person ? { person } : {}),
});
const ADA: Person = { id: FIRST, name: "Ada", colour: null };
const ZOE: Person = { id: "person-1", name: "Zoé", colour: "#111111" };

/** The library open; `people`: those there beside its first, who is called Ada then. */
async function open(people: string[] = [], change: (backend: Backend) => void = () => {}) {
  const backend = new Backend();
  if (people.length) backend.people.answer("person_change", { id: FIRST, change: { name: "Ada" } });
  for (const name of people) backend.people.answer("person_add", { name });
  change(backend);
  backend.install();
  const user = userEvent.setup();
  render(<App />);
  await screen.findByText(/^\d+ books · /);
  const menu = within(screen.getByRole("navigation", { name: "Main navigation" }));
  const settings = async (part: string) => {
    await user.click(menu.getByRole("button", { name: /^Settings\b/ }));
    await user.click(within(await screen.findByRole("navigation", { name: "Settings" })).getByRole("button", { name: part }));
  };
  const sit = async (name: string) => {
    await user.click(await menu.findByRole("button", { name: /^Who is reading\?/ }));
    await user.click(await screen.findByRole("menuitemcheckbox", { name }));
  };
  return { backend, user, menu, settings, sit };
}
const readMarks = () => document.querySelectorAll("main .read-mark").length;

describe("one person", () => {
  it("shows nothing of it but the way to add another", async () => {
    const { backend, menu, settings } = await open();
    await waitFor(() => expect(backend.asked("people").length).toBeGreaterThan(0));
    expect(menu.queryByRole("button", { name: /Who is reading/ })).toBeNull();
    await settings("People");
    expect(await screen.findByText(/^Does someone else read from this library\?/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: /^Remove/ })).toBeNull();
    expect(menu.queryByRole("button", { name: /Who is reading/ })).toBeNull();
  });

  it("is given a name with the second, who is then at the foot of the menu", async () => {
    const { backend, user, menu, settings } = await open();
    await settings("People");
    const add = await screen.findByRole("button", { name: "Add" });
    await user.type(screen.getByRole("textbox", { name: "First name of who joins" }), "Zoé");
    expect(add).toHaveProperty("disabled", true);
    await user.type(screen.getByRole("textbox", { name: "First name of who has read here so far" }), "Ada");
    await user.click(add);
    await waitFor(() => expect(backend.people.people.map((p) => p.name)).toEqual(["Ada", "Zoé"]));
    expect((await menu.findByRole("button", { name: /^Who is reading\?/ })).textContent).toContain("Ada");
    // (one name a person, said and nothing added)
    await user.type(await screen.findByRole("textbox", { name: "First name of who joins" }), "zoe");
    await user.click(screen.getByRole("button", { name: "Add" }));
    expect((await screen.findAllByText(/already called Zoé/)).length).toBeGreaterThan(0);
    expect(backend.people.people).toHaveLength(2);
  });
});

describe("several people", () => {
  it("each has their own marks, and finds them again", async () => {
    const { backend, sit, menu } = await open(["Zoé"]);
    await waitFor(() => expect(readMarks()).toBeGreaterThan(0));
    const adas = readMarks();
    await sit("Zoé");
    await waitFor(() => expect(readMarks()).toBe(0));
    expect(backend.people.person).toBe("person-1");
    expect((await menu.findByRole("button", { name: /^Who is reading\?/ })).textContent).toContain("Zoé");
    await sit("Ada");
    await waitFor(() => expect(readMarks()).toBe(adas));
    // the library's first is said as no one, as the settings keep it
    expect(backend.asked("set_person").map((args) => args.id)).toEqual(["person-1", null]);
  });

  it("does not change them under a card being edited", async () => {
    const { backend, user, sit } = await open(["Zoé"]);
    await user.click(await screen.findByRole("button", { name: /^Book 002/ }));
    await user.click(await screen.findByRole("button", { name: "Edit" }));
    await screen.findByRole("textbox", { name: "Title" });
    await sit("Zoé");
    expect((await screen.findAllByText(/details are being edited/)).length).toBeGreaterThan(0);
    expect(backend.asked("set_person")).toEqual([]);
  });

  it("someone removed elsewhere while at the window here: who reads can be said again", async () => {
    const { backend, menu, sit } = await open(["Zoé"]);
    await sit("Zoé");
    await waitFor(() => expect(backend.people.person).toBe("person-1"));
    backend.people.people = backend.people.people.slice(0, 1);
    await emit("people-changed", null);
    await waitFor(() => expect(menu.getByRole("button", { name: /^Who is reading\?/ }).textContent).toContain("Ada"));
    await sit("Ada");
    await waitFor(() => expect(menu.queryByRole("button", { name: /^Who is reading\?/ })).toBeNull());
    expect(backend.people.person).toBeNull();
  });

  it("someone is given another name and a colour, then removed once asked", async () => {
    const { backend, user, settings, sit, menu } = await open(["Zoé"]);
    await sit("Zoé");
    await settings("People");
    const line = within((await screen.findByRole("button", { name: "Remove Zoé" })).closest("li")!);
    expect(line.getByText("At this computer")).toBeTruthy();
    await user.click(line.getByRole("radio", { name: "Colour 3" }));
    const name = line.getByRole("textbox", { name: "First name" });
    await user.clear(name);
    await user.type(name, "Zélie{Enter}");
    await waitFor(() => expect(backend.people.people[1]).toEqual({ id: "person-1", name: "Zélie", colour: READER_COLORS[2] }));
    await user.click(screen.getByRole("button", { name: "Remove Zélie" }));
    const asked = within(await screen.findByRole("dialog"));
    expect(asked.getByText(/kept in the library’s folder/)).toBeTruthy();
    expect(backend.people.people).toHaveLength(2);
    await user.click(asked.getByRole("button", { name: "Remove" }));
    await waitFor(() => expect(backend.people.people).toHaveLength(1));
    await waitFor(() => expect(menu.queryByRole("button", { name: /^Who is reading\?/ })).toBeNull());
    expect(backend.people.person).toBeNull();
  });
});

describe("an e-reader's person", () => {
  it("is one of the people, once there are several", async () => {
    const { backend, user, settings } = await open(["Zoé"], (backend) => {
      backend.readers = [reader("a", "zoe"), reader("b", null, "gone")];
    });
    await settings("E-readers");
    const [a, b] = await screen.findAllByRole<HTMLSelectElement>("combobox", { name: "Belongs to" });
    expect([a.selectedOptions[0].text, b.selectedOptions[0].text]).toEqual(["Zoé", "Someone who is no longer here"]);
    await user.selectOptions(b, "Ada");
    await waitFor(() => expect(backend.readers[1]).toMatchObject({ person: FIRST, owner: "Ada" }));
  });

  it("is said before someone who has its first name is added, with what a synced shelf loses", async () => {
    const { backend, user, settings } = await open(["Léa"], (backend) => {
      backend.readers = [{ ...reader("a", "Zoé"), sync: { on: true, shelf: "to-read", asked: null } }];
    });
    await settings("People");
    const type = async () => {
      await user.type(await screen.findByRole("textbox", { name: "First name of who joins" }), "zoe");
      await user.click(screen.getByRole("button", { name: "Add" }));
      return within(await screen.findByRole("dialog"));
    };
    let asked = await type();
    expect(asked.getByText(/make this theirs: Reader a/)).toBeTruthy();
    expect(asked.getByText(/other books may leave the e-reader/)).toBeTruthy();
    await user.click(asked.getByRole("button", { name: "Cancel" }));
    expect(backend.asked("person_add")).toEqual([]);
    await user.clear(screen.getByRole("textbox", { name: "First name of who joins" }));
    asked = await type();
    await user.click(asked.getByRole("button", { name: "Add" }));
    await waitFor(() => expect(backend.people.people).toHaveLength(3));
  });
});

it("this computer is given a name, and the system's again when it is left empty", async () => {
  const { backend, user, settings } = await open();
  await settings("My library");
  const name = await screen.findByRole<HTMLInputElement>("textbox", { name: "Name of this computer" });
  expect(name.value).toBe("Desk");
  await user.clear(name);
  await user.type(name, "Kitchen{Enter}");
  await waitFor(() => expect(backend.computer).toBe("Kitchen"));
  await user.clear(name);
  await user.tab();
  await waitFor(() => expect(name.value).toBe("Desk"));
});

it("who a reader is, and who is at the window", () => {
  const all = [ADA, ZOE];
  expect([ownerOf(all, reader("a")), ownerOf(all, reader("a", "ZOE")), ownerOf(all, reader("a", "Max")), ownerOf(all, reader("a", "Zoé", FIRST)), ownerOf(all, reader("a", "Zoé", "gone"))]).toEqual([
    FIRST,
    "person-1",
    FIRST,
    FIRST,
    null,
  ]);
  expect(readersNamed([reader("a", "zoé"), reader("b", "Zoé", "person-9"), reader("c")], " Zoe ").map((r) => r.key)).toEqual(["a"]);
  expect([atWindow(all, null).name, atWindow(all, "person-1").name, atWindow(all, "gone").name]).toEqual(["Ada", "Zoé", "Ada"]);
  expect([isShared([ADA], null), isShared([ADA], "gone"), isShared(all, null)]).toEqual([false, true, true]);
  expect([personColour(all, FIRST), personColour(all, "person-1")]).toEqual([READER_COLORS[0], "#111111"]);
});
