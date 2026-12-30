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
import { FIRST, atWindow, isShared, ownerOf, personColour, type Person } from "./people";
import { READER_COLORS, letterOn, type KnownReader } from "./readers";
import { PersonDot } from "./components/WhoReads";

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
  const whose = () => screen.findAllByRole<HTMLSelectElement>("combobox", { name: "Belongs to" });
  const shown = async () => (await whose()).map((select) => select.selectedOptions[0].text);

  it("is one of the people, once there are several; nobody's until it is said", async () => {
    const { backend, user, settings } = await open(["Zoé"], (backend) => {
      backend.readers = [reader("a", null, "person-1"), reader("b", null, "gone"), reader("c", "zoe")];
    });
    await settings("E-readers");
    expect(await shown()).toEqual(["Zoé", "Someone who is no longer here", "No one yet"]);
    expect(screen.getAllByText(/^Nothing read on it is marked until/)).toHaveLength(2);
    await user.selectOptions((await whose())[1], "Ada");
    await waitFor(() => expect(backend.readers[1]).toMatchObject({ person: FIRST, owner: "Ada" }));
    await waitFor(async () => expect(await shown()).toEqual(["Zoé", "Ada", "No one yet"]));
  });

  it("is asked with the second person: the first's, unless it is said otherwise", async () => {
    const { backend, user, settings } = await open([], (backend) => {
      backend.readers = [reader("a"), { ...reader("b", "zoe"), sync: { on: true, shelf: "to-read", asked: null } }, reader("c")];
    });
    await settings("People");
    expect(screen.queryByRole("group", { name: "Whose are the e-readers?" })).toBeNull();
    await user.type(await screen.findByRole("textbox", { name: "First name of who has read here so far" }), "Ada");
    await user.type(screen.getByRole("textbox", { name: "First name of who joins" }), "Zoé");
    const asked = within(await screen.findByRole("group", { name: "Whose are the e-readers?" }));
    const [a, b, c] = ["Reader a", "Reader b · zoe", "Reader c"].map((name) => asked.getByRole<HTMLSelectElement>("combobox", { name }));
    // (the one that has her first name already is proposed as hers, with what its shelf loses)
    expect([a, b, c].map((select) => select.selectedOptions[0].text)).toEqual(["Ada", "Zoé", "Ada"]);
    expect(asked.getByText(/other books may leave the e-reader/)).toBeTruthy();
    await user.selectOptions(b, "Ada");
    expect(asked.queryByText(/other books may leave the e-reader/)).toBeNull();
    await user.selectOptions(c, "Zoé");
    await user.click(screen.getByRole("button", { name: "Add" }));
    await waitFor(() =>
      expect(backend.readers.map((r) => [r.person, r.owner])).toEqual([
        [FIRST, "Ada"],
        [FIRST, "Ada"],
        ["person-1", "Zoé"],
      ]),
    );
    // nobody's are they never: those of the first are said before the second is there
    const said = backend.calls.map((call) => call.cmd).filter((cmd) => /^(person_|reader_set_person)/.test(cmd));
    expect(said).toEqual(["person_change", "reader_set_person", "reader_set_person", "person_add", "reader_set_person"]);
    // (with a third, those that are someone's are not asked about)
    await waitFor(() => expect(screen.queryByRole("group", { name: "Whose are the e-readers?" })).toBeNull());
    await user.type(screen.getByRole("textbox", { name: "First name of who joins" }), "Léa");
    expect(screen.queryByRole("group", { name: "Whose are the e-readers?" })).toBeNull();
  });

  it("that has the name of yet another is left as it is, for them", async () => {
    const { backend, user, settings } = await open([], (backend) => {
      backend.readers = [reader("a", "Ada"), reader("b"), reader("c", "Léa")];
    });
    await settings("People");
    await user.type(await screen.findByRole("textbox", { name: "First name of who has read here so far" }), "Ada");
    await user.type(screen.getByRole("textbox", { name: "First name of who joins" }), "Zoé");
    const asked = within(await screen.findByRole("group", { name: "Whose are the e-readers?" }));
    expect(asked.getByRole<HTMLSelectElement>("combobox", { name: "Reader c · Léa" }).selectedOptions[0].text).toBe("No one yet");
    expect(asked.getAllByText(/^Nothing read on it is marked until/)).toHaveLength(1);
    await user.click(screen.getByRole("button", { name: "Add" }));
    await waitFor(() => expect(backend.people.people).toHaveLength(2));
    expect(backend.readers.map((r) => [r.person ?? null, r.owner])).toEqual([
      [FIRST, "Ada"],
      [FIRST, "Ada"],
      [null, "Léa"],
    ]);
    // (she is added, and it is hers)
    await waitFor(() => expect(screen.getByRole("textbox", { name: "First name of who joins" })).toHaveProperty("value", ""));
    await user.type(screen.getByRole("textbox", { name: "First name of who joins" }), "Léa");
    expect((await screen.findByRole<HTMLSelectElement>("combobox", { name: "Reader c · Léa" })).selectedOptions[0].text).toBe("Léa");
    await user.click(screen.getByRole("button", { name: "Add" }));
    await waitFor(() => expect(backend.readers[2]).toMatchObject({ person: "person-2", owner: "Léa" }));
  });

  it("chosen for someone removed before the other is added: asked again, the page still there", async () => {
    const { user, settings } = await open(["Zoé"], (backend) => {
      backend.readers = [{ ...reader("a"), sync: { on: true, shelf: "to-read", asked: null } }];
    });
    await settings("People");
    await user.type(await screen.findByRole("textbox", { name: "First name of who joins" }), "Léa");
    await user.selectOptions(await screen.findByRole("combobox", { name: "Reader a" }), "Zoé");
    await user.click(screen.getByRole("button", { name: "Remove Zoé" }));
    await user.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Remove" }));
    await waitFor(() => expect(screen.queryByRole("button", { name: "Remove Zoé" })).toBeNull());
    expect(screen.getByRole("textbox", { name: "First name of who joins" })).toHaveProperty("value", "Léa");
    expect(screen.getByRole<HTMLSelectElement>("combobox", { name: "Reader a" }).selectedOptions[0].text).not.toBe("Zoé");
  });

  it("changed on a Kobo that syncs a shelf: asked first, with what leaves it", async () => {
    const { backend, user, settings } = await open(["Zoé"], (backend) => {
      backend.readers = [{ ...reader("a", "Ada", FIRST), sync: { on: true, shelf: "to-read", asked: null } }];
    });
    await settings("E-readers");
    await user.selectOptions((await whose())[0], "Zoé");
    let asked = within(await screen.findByRole("dialog"));
    expect(asked.getByText(/other books may leave the e-reader/)).toBeTruthy();
    await user.click(asked.getByRole("button", { name: "Cancel" }));
    expect(backend.readers[0].person).toBe(FIRST);
    expect(await shown()).toEqual(["Ada"]);
    await user.selectOptions((await whose())[0], "Zoé");
    asked = within(await screen.findByRole("dialog"));
    await user.click(asked.getByRole("button", { name: "Give it to Zoé" }));
    await waitFor(() => expect(backend.readers[0].person).toBe("person-1"));
  });

  it("is still asked when the first is alone again", async () => {
    const { backend, user, settings } = await open(["Zoé"], (backend) => {
      backend.readers = [reader("a", "Zoé", "person-1")];
    });
    await settings("People");
    await user.click(await screen.findByRole("button", { name: "Remove Zoé" }));
    await user.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Remove" }));
    await waitFor(() => expect(backend.people.people).toHaveLength(1));
    await settings("E-readers");
    expect(await shown()).toEqual(["Someone who is no longer here"]);
    await user.selectOptions((await whose())[0], "Ada");
    // (one person, and nothing left to ask: its first name is typed, as before)
    expect(await screen.findByRole("textbox", { name: "Belongs to" })).toHaveProperty("value", "Ada");
  });
});

describe("the list of people away", () => {
  it("is not begun again by putting back someone it does not name, when it goes away meanwhile", async () => {
    const { backend, user, settings } = await open(["Zoé"], (backend) => {
      backend.people.leftOut = [{ id: "person-9", name: "", colour: null }];
    });
    await settings("People");
    await screen.findByRole("button", { name: "Put them in the list" });
    backend.people.isAway = true;
    await user.click(screen.getByRole("button", { name: "Put them in the list" }));
    // (it is refused, and the list is said to be away)
    expect(await screen.findByRole("button", { name: "Look again" })).toBeTruthy();
    expect(backend.people.isAway).toBe(true);
    expect(backend.people.people).toHaveLength(2);
  });

  it("someone it does not name, whose marks are there, is put back in it", async () => {
    const { backend, user, settings } = await open(["Zoé"], (backend) => {
      backend.people.leftOut = [{ id: "person-9", name: "", colour: null }];
    });
    await settings("People");
    expect(await screen.findByText(/^Someone who has read here is not in this list/)).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Put them in the list" }));
    await waitFor(() => expect(screen.queryByText(/^Someone who has read here is not in this list/)).toBeNull());
    expect(screen.queryByRole("dialog")).toBeNull();
    // someone without a name could not be brought back once removed: a name first
    expect(screen.getAllByRole("button", { name: /^Remove / })).toHaveLength(1);
    const names = screen.getAllByRole("textbox", { name: "First name" });
    await user.type(names[2], "Léa{Enter}");
    expect(await screen.findByRole("button", { name: "Remove Léa" })).toBeTruthy();
    expect(backend.people.people[2].name).toBe("Léa");
  });

  it("is said, and is begun again once the user says that it is lost", async () => {
    const { backend, user, settings } = await open(["Zoé"], (backend) => {
      backend.readers = [reader("a", "Zoé", "person-1")];
      backend.people.isAway = true;
    });
    await settings("E-readers");
    expect(await screen.findByText(/^The list of people is not there/)).toBeTruthy();
    expect(screen.queryByRole("combobox", { name: "Belongs to" })).toBeNull();
    await settings("People");
    expect(screen.queryByRole("button", { name: "Add" })).toBeNull();
    // it may come back by itself
    await user.click(await screen.findByRole("button", { name: "Look again" }));
    await user.click(screen.getByRole("button", { name: /^Begin the list again/ }));
    const asked = within(await screen.findByRole("dialog"));
    await user.click(asked.getByRole("button", { name: "Cancel" }));
    expect(backend.asked("people_begin_again")).toEqual([]);
    await user.click(screen.getByRole("button", { name: /^Begin the list again/ }));
    await user.click(within(await screen.findByRole("dialog")).getByRole("button", { name: /^Begin the list again/ }));
    expect(await screen.findByRole("button", { name: "Remove Zoé" })).toBeTruthy();
    await settings("E-readers");
    expect(await screen.findByRole("combobox", { name: "Belongs to" })).toHaveProperty("value", "person-1");
  });
});

it("who a reader is, and who is at the window", () => {
  const all = [ADA, ZOE];
  // (a first name says nobody: only `person` does)
  const whose = [reader("a"), reader("a", "Zoé", FIRST), reader("a", "Zoé", "person-1"), reader("a", "Zoé", "gone"), { ...reader("a", "Zoé"), nobodys: true }];
  expect(whose.map((one) => ownerOf(all, one))).toEqual([FIRST, FIRST, "person-1", null, null]);
  expect([atWindow(all, null).name, atWindow(all, "person-1").name, atWindow(all, "gone").name]).toEqual(["Ada", "Zoé", "Ada"]);
  expect([isShared([ADA], null), isShared([ADA], "gone"), isShared(all, null)]).toEqual([false, true, true]);
  expect([personColour(all, FIRST), personColour(all, "person-1")]).toEqual([READER_COLORS[0], "#111111"]);
});

it("the initial of a person is in the ink that reads on their colour", () => {
  render(READER_COLORS.map((colour) => <PersonDot key={colour} colour={colour} name="Zoé" />));
  const inks = [...document.querySelectorAll<HTMLElement>(".person-dot")].map((dot) => dot.style.color);
  const written = { "#ffffff": "rgb(255, 255, 255)", "#000000": "rgb(0, 0, 0)" } as Record<string, string>;
  expect(inks).toEqual(READER_COLORS.map((colour) => written[letterOn(colour)]));
  expect(new Set(inks).size).toBe(2);
});
