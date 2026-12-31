// @vitest-environment jsdom
// Settings › Assistant and the window's side of the connector (docs/CONNECTOR.md): turned on and
// off, each area switched, what is given to each assistant, the day's calls as they come, the mark
// in the sidebar, and the bridge that answers what the Rust side asks. No assistant is there: Tauri
// is stood in for.
import "./testing/window";
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { emit } from "@tauri-apps/api/event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, takeInstalled } from "./testing/backend";
import { CONNECTOR_OFF } from "./connector";
import { saidNow } from "./messages";
import { errorMessage } from "./library";
import type { ConnectorSettings, ConnectorState } from "./types";

afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
  localStorage.clear();
});

const ON: ConnectorSettings = { ...CONNECTOR_OFF, on: true };
/** Ten in the morning today: the window drops the calls of the day before. */
const today = (minutes: number) => Math.floor(new Date().setHours(10, minutes, 0, 0) / 1000);
const CLAUDE = { name: "Claude Desktop", version: "1.9.2", since: today(0) };

const menu = () => screen.getByRole("navigation", { name: "Main navigation" });

async function open(backend = new Backend()) {
  backend.install();
  const user = userEvent.setup();
  render(<App />);
  await screen.findByText(/^\d+ books · /);
  return { backend, user };
}

async function openPart(backend = new Backend()) {
  const { user } = await open(backend);
  await user.click(within(menu()).getByRole("button", { name: /^Settings\b/ }));
  await user.click(within(await screen.findByRole("navigation", { name: "Settings" })).getByRole("button", { name: "Assistant" }));
  await screen.findByRole("region", { name: "Assistant" });
  return { backend, user };
}

const on = (connected: Partial<ConnectorState> = {}) => {
  const backend = new Backend();
  backend.connector = ON;
  backend.connected = { hosts: [], calls: [], ...connected };
  return backend;
};
const theSwitch = () => screen.getByRole<HTMLInputElement>("checkbox", { name: "Let an assistant work with Armarius" });
const area = (name: string) => within(screen.getByRole("list", { name: "What it may do" })).getByRole<HTMLInputElement>("checkbox", { name });
const calls = () =>
  within(screen.getByRole("list", { name: "Asked today" }))
    .getAllByRole("listitem")
    .map((li) => li.textContent);
const say = (event: string, payload: unknown) => act(() => emit(event, payload));

describe("the connector", () => {
  it("is off until it is turned on, says what it is, and asks nothing while it is off", async () => {
    const { backend, user } = await openPart();
    const part = screen.getByRole("region", { name: "Assistant" });
    expect(part.textContent).toMatch(/It proposes, you decide/);
    expect(part.textContent).toMatch(/It is off until you turn it on/);
    // (what a book says may steer it: which switch to turn off, by its name)
    expect(part.textContent).toMatch(/may try to steer the assistant.*the web, your files.*turn off “Read a book’s first lines”/);
    expect(theSwitch().checked).toBe(false);
    expect(area("Read the library").disabled).toBe(true);
    expect(screen.queryByRole("region", { name: "Connect an assistant" })).toBeNull();
    expect(backend.asked("connector_state")).toEqual([]);
    expect(backend.asked("connector_host")).toEqual([]);

    await user.click(theSwitch());
    await waitFor(() => expect(backend.asked("set_connector")).toEqual([{ connector: { on: true, areas: CONNECTOR_OFF.areas } }]));
    await screen.findByRole("region", { name: "Connect an assistant" });
    expect(await screen.findByText("No assistant is connected.")).toBeTruthy();
    expect(area("Read the library").disabled).toBe(false);

    await user.click(theSwitch());
    await waitFor(() => expect(backend.connector.on).toBe(false));
    await waitFor(() => expect(screen.queryByRole("region", { name: "Connect an assistant" })).toBeNull());
  });

  it("has a switch for each area: the first lines on with it, with why they are read and where they go", async () => {
    const { backend, user } = await openPart(on());
    const names = {
      library: "Read the library",
      firstLines: "Read a book’s first lines",
      fields: "Read what your own fields hold",
      organize: "Organize books",
      discover: "Propose books to read",
      themes: "Make themes",
      layout: "Arrange the window",
    };
    expect(Object.values(names).map((name) => area(name).checked)).toEqual([true, true, false, false, false, false, false]);
    const why = document.getElementById(area(names.firstLines).getAttribute("aria-describedby")!)!;
    expect(why.textContent).toMatch(/check that the file is the right book.*go to the assistant’s maker/);
    const held = document.getElementById(area(names.fields).getAttribute("aria-describedby")!)!;
    expect(held.textContent).toMatch(/What you wrote in them.*goes to the assistant’s maker.*off, the assistant sees at most the names/);
    for (const [key, name] of Object.entries(names)) {
      const before = backend.connector;
      await user.click(area(name));
      const switched = { ...before, areas: { ...before.areas, [key]: !before.areas[key as keyof typeof names] } };
      await waitFor(() => expect(backend.connector).toEqual(switched));
      await waitFor(() => expect(area(name).checked).toBe(switched.areas[key as keyof typeof names]));
    }
  });

  it("says that proposing books needs the library read, while that is off", async () => {
    const backend = on();
    backend.connector = { ...ON, areas: { ...ON.areas, discover: true } };
    const { user } = await openPart(backend);
    const said = () => screen.queryByText(/^This needs “Read the library”/);
    expect(said()).toBeNull();
    await user.click(area("Read the library"));
    await waitFor(() => expect(said()).not.toBeNull());
    await user.click(area("Propose books to read"));
    await waitFor(() => expect(said()).toBeNull());
  });

  it("two switches pressed at once are both kept", async () => {
    const backend = on();
    const { user } = await openPart(backend);
    const waiting: (() => void)[] = [];
    const saved = (connector: unknown) => ({ keysInVault: true, watchFrequency: "weekly", preferredStore: null, mail: null, hasMailPassword: false, connector });
    backend.answer("set_connector", (args) => new Promise((done) => waiting.push(() => done(saved(args.connector)))));
    await user.click(area("Make themes"));
    await user.click(area("Organize books"));
    expect(backend.asked("set_connector")[1]).toEqual({ connector: { on: true, areas: { ...ON.areas, themes: true, organize: true } } });
    await act(async () => waiting.forEach((go) => go()));
    await waitFor(() => expect([area("Make themes").checked, area("Organize books").checked]).toEqual([true, true]));
  });

  it("not saved, is said, and the switch stays as it was", async () => {
    const backend = new Backend().answer("set_connector", () => {
      throw { code: "io", detail: "disk full" };
    });
    const { user } = await openPart(backend);
    await user.click(theSwitch());
    await waitFor(() => expect(document.querySelector(".toast")).toBeTruthy());
    expect(theSwitch().checked).toBe(false);
  });

  it("on and out of reach, is said", async () => {
    await openPart(on().answer("connector_state", () => ({ listening: false, hosts: [], calls: [] })));
    expect(await screen.findByText(/The connector is on, but no assistant can reach it\. Turn it off/)).toBeTruthy();
  });

  it("out of reach because another program holds its place, is said", async () => {
    await openPart(on().answer("connector_state", () => ({ listening: false, taken: true, hosts: [], calls: [] })));
    expect(await screen.findByText(/another program on this computer has taken its place/)).toBeTruthy();
  });
});

describe("connecting an assistant", () => {
  it("shows what to copy for each, Claude Desktop first, and copies it", async () => {
    const { backend, user } = await openPart(on());
    const copied = vi.spyOn(navigator.clipboard, "writeText");
    const region = await screen.findByRole("region", { name: "Connect an assistant" });
    const choices = within(region).getAllByRole("radio");
    expect(choices.map((c) => c.textContent)).toEqual(["Claude Desktop", "Claude Code", "ChatGPT, Codex", "Gemini CLI", "Grok Build", "LM Studio", "Jan", "Another assistant"]);
    expect(choices[0].getAttribute("aria-checked")).toBe("true");
    const kinds = ["claudeDesktop", "claudeCode", "codex", "geminiCli", "grok", "lmStudio", "jan", "other"];
    for (const [n, kind] of kinds.entries()) {
      await user.click(choices[n]);
      await waitFor(() => expect(backend.asked("connector_host").slice(-1)).toEqual([{ kind }]));
      if (["codex", "jan", "other"].includes(kind)) {
        // a form: its three fields, each copied by itself
        expect(await within(region).findByText("C:\\Armarius\\Armarius.exe")).toBeTruthy();
        expect(within(region).getByText("--mcp")).toBeTruthy();
        await user.click(within(region).getByRole("button", { name: "Copy", description: "Command" }));
        expect(copied).toHaveBeenLastCalledWith("C:\\Armarius\\Armarius.exe");
      } else {
        expect(await within(region).findByText(`paste for ${kind}`)).toBeTruthy();
        await user.click(within(region).getByRole("button", { name: "Copy" }));
        expect(copied).toHaveBeenLastCalledWith(`paste for ${kind}`);
      }
      expect(await within(region).findByRole("button", { name: "Copied" })).toBeTruthy();
    }
    // the program is named by one name in a sentence, whatever its button says
    await user.click(choices[2]);
    expect(region.textContent).toMatch(/In ChatGPT, open/);
  });

  it("says, for a line run in a terminal, how one is opened and what it answers, to somebody who never opened one", async () => {
    const { user } = await openPart(on());
    const region = await screen.findByRole("region", { name: "Connect an assistant" });
    expect(within(region).queryByRole("list")).toBeNull();
    for (const [name, command] of [
      ["Claude Code", "claude"],
      ["Gemini CLI", "gemini"],
      ["Grok Build", "grok"],
    ]) {
      await user.click(within(region).getByRole("radio", { name }));
      const steps = within(await within(region).findByRole("list")).getAllByRole("listitem");
      expect(steps.map((step) => step.textContent)).toEqual([
        expect.stringMatching(/^Open a terminal: press the Windows key, type “Terminal”, then press Enter\./),
        expect.stringMatching(/^Press Copy under the line below, click in the terminal’s window, paste with Ctrl\+V/),
        expect.stringMatching(new RegExp(`close it, then start ${name} again\\. If it answers that “.?${command}.?” is not found or not recognized, ${name} is not installed`)),
      ]);
      expect(region.textContent).toMatch(new RegExp(`^.*${name} is connected by one line, run once in a terminal`));
    }
    // a file or a form has no such steps
    await user.click(within(region).getByRole("radio", { name: "Jan" }));
    await waitFor(() => expect(within(region).queryByRole("list")).toBeNull());
  });

  it("says where Claude Desktop takes it, its file, and that it must be opened again", async () => {
    await openPart(on());
    const region = await screen.findByRole("region", { name: "Connect an assistant" });
    expect(await within(region).findByText("C:\\Settings\\claude_desktop_config.json")).toBeTruthy();
    expect(region.textContent).toMatch(/Settings › Developer › Edit Config/);
    expect(region.textContent).toMatch(/Then quit Claude Desktop completely, and open it again\./);
  });

  it("makes one file for Claude Desktop where the user says, and shows it", async () => {
    const { backend, user } = await openPart(on());
    const region = await screen.findByRole("region", { name: "Connect an assistant" });
    const make = await within(region).findByRole("button", { name: "Make the file…" });
    expect(region.textContent).toMatch(/asks before it installs it/);
    // a double click opens nothing where Claude Desktop is a Windows package: the file is dragged
    expect(region.textContent).toMatch(/in Claude Desktop, open .?Settings › Extensions.? and drag the file into that window/);
    // the dialog closed without an answer: nothing is made, nothing is said
    backend.answer("plugin:dialog|save", () => null);
    await user.click(make);
    await waitFor(() => expect(make).toHaveProperty("disabled", false));
    expect([backend.asked("connector_bundle").length, saidNow().length]).toEqual([0, 0]);
    backend.answer("plugin:dialog|save", () => "C:/Users/me/Armarius.mcpb").answer("plugin:opener|reveal_item_in_dir", () => null);
    await user.click(make);
    await waitFor(() =>
      expect(saidNow()[0]).toMatchObject({
        text: expect.stringMatching(/^The file is made\. In Claude Desktop, open .?Settings › Extensions.? and drag it into the window\.$/),
        about: "C:/Users/me/Armarius.mcpb",
        failed: false,
      }),
    );
    expect(backend.asked("connector_bundle")).toEqual([{ path: "C:/Users/me/Armarius.mcpb" }]);
    await user.click(screen.getByRole("button", { name: "Show the file" }));
    await waitFor(() => expect(backend.asked("plugin:opener|reveal_item_in_dir")).toEqual([{ paths: ["C:/Users/me/Armarius.mcpb"] }]));
    // no other has one
    await user.click(within(region).getByRole("radio", { name: "LM Studio" }));
    await within(region).findByText("paste for lmStudio");
    expect(within(region).queryByRole("button", { name: "Make the file…" })).toBeNull();
  });

  it("on a Mac that runs Armarius from a temporary place, gives nothing to copy and says what to do", async () => {
    await openPart(on().answer("connector_host", () => ({ command: "/private/x", args: ["--mcp"], file: null, text: "paste", bundle: true, fleeting: true })));
    const region = await screen.findByRole("region", { name: "Connect an assistant" });
    expect(await within(region).findByText(/move it to the Applications folder and open it from there/)).toBeTruthy();
    expect(within(region).queryByRole("button")).toBeNull();
    expect(region.textContent).not.toMatch(/private|paste/);
  });
});

describe("what an assistant asks", () => {
  it("a call appears as its event arrives, newest first, with what was asked and how much was given", async () => {
    const { backend } = await openPart(on({ hosts: [CLAUDE], calls: [{ at: today(1), tool: "library_overview", summary: "", books: 312 }] }));
    const hosts = await screen.findByRole("list", { name: "Assistants connected" });
    expect(hosts.textContent).toMatch(/Claude Desktop.*1\.9\.2 · connected at 10:00/);
    // (a name is the program's own word, and said to be)
    expect(screen.getByText(/A name here is what the program says it is/)).toBeTruthy();
    expect(calls()).toHaveLength(1);
    await say("connector-call", { at: today(2), tool: "books_find", summary: "The Salt Roads", books: 11 });
    await say("connector-call", { at: today(3), tool: "not_known_yet", summary: "", error: "connectorAreaOff" });
    const shown = calls();
    expect(shown).toHaveLength(3);
    // (a tool the window does not know yet is shown by its name)
    expect(shown[0]).toMatch(/not_known_yet.*Refused/);
    expect(shown[1]).toMatch(/Books searched for.*The Salt Roads.*11 books/);
    expect(shown[2]).toMatch(/The library as a whole.*312 books/);
    expect(backend.asked("connector_state").length).toBeGreaterThan(0);
  });

  it("the tools of “To organize” and of a whole series are said in words", async () => {
    await openPart(on({ hosts: [CLAUDE] }));
    await say("connector-call", { at: today(1), tool: "organize_start", summary: "Fifty books", books: 50 });
    await say("connector-call", { at: today(2), tool: "series_lists", summary: "The Estuary", books: 100 });
    await say("connector-call", { at: today(3), tool: "series_propose", summary: "The Estuary", books: 80 });
    expect(calls()).toEqual([
      expect.stringMatching(/A saga’s order proposed.*The Estuary.*80 books/),
      expect.stringMatching(/The sources’ lists for a series.*The Estuary.*100 books/),
      expect.stringMatching(/The sources asked about books.*Fifty books/),
    ]);
  });

  it("a call told while the state is being asked for is neither lost nor shown twice", async () => {
    const early = { at: today(5), tool: "book_get", summary: "Ada", books: 1 };
    const late = { at: today(6), tool: "book_get", summary: "Bea", books: 1 };
    let answer: (state: ConnectorState) => void = () => {};
    const backend = on().answer("connector_state", () => new Promise((done) => (answer = done)));
    await openPart(backend);
    await say("connector-call", early);
    await say("connector-call", late);
    await act(async () => answer({ listening: true, hosts: [CLAUDE], calls: [early] }));
    await screen.findByRole("list", { name: "Assistants connected" });
    expect(calls()).toEqual([expect.stringContaining("Bea"), expect.stringContaining("Ada")]);
  });

  it("a call of the day before, still kept by the Rust side, is not among today's", async () => {
    const yesterday = { at: today(0) - 86_400, tool: "book_get", summary: "Ada", books: 1 };
    await openPart(on({ calls: [yesterday, { ...yesterday, at: today(1), summary: "Bea" }] }));
    await screen.findByText("Bea");
    expect(calls()).toEqual([expect.stringContaining("Bea")]);
  });

  it("shows the last twenty, then all of them", async () => {
    const many = Array.from({ length: 23 }, (_, n) => ({ at: today(n), tool: "book_get", summary: `Book ${n}`, books: 1 }));
    const { user } = await openPart(on({ calls: many }));
    await screen.findByText("Book 22");
    expect(calls()).toHaveLength(20);
    await user.click(screen.getByRole("button", { name: "Show all 23" }));
    expect(calls()).toHaveLength(23);
  });

  it("keeps the last 500 calls, as the Rust side does: the oldest go", async () => {
    const many = Array.from({ length: 499 }, (_, n) => ({ at: today(1), tool: "book_get", summary: `Book ${n}`, books: 1 }));
    const { user } = await openPart(on({ calls: many }));
    await screen.findByText("Book 498");
    for (const n of [499, 500, 501]) await say("connector-call", { at: today(2), tool: "book_get", summary: `Book ${n}`, books: 1 });
    await user.click(screen.getByRole("button", { name: "Show all 500" }));
    expect(calls()).toHaveLength(500);
    expect(calls()[0]).toMatch(/Book 501/);
    expect(calls()[499]).toMatch(/Book 21 book$/);
  });

  it("one button turns it all off at once, and what was asked today stays to be read", async () => {
    const { backend, user } = await openPart(on({ hosts: [CLAUDE], calls: [{ at: today(1), tool: "book_get", summary: "Ada", books: 1 }] }));
    await screen.findByRole("list", { name: "Assistants connected" });
    const held = () => area("Read what your own fields hold");
    await user.click(held());
    await waitFor(() => expect([held().checked, held().disabled]).toEqual([true, false]));
    await user.click(screen.getByRole("button", { name: "Turn everything off" }));
    await waitFor(() => expect(backend.connector).toEqual({ on: false, areas: { ...ON.areas, fields: true } }));
    expect(held().disabled).toBe(true);
    await waitFor(() => expect(screen.queryByRole("list", { name: "Assistants connected" })).toBeNull());
    expect(theSwitch().checked).toBe(false);
    expect(calls()).toEqual([expect.stringContaining("Ada")]);
  });
});

describe("the mark in the sidebar", () => {
  it("is there while an assistant is connected, and leads to the part", async () => {
    const { user } = await open(on());
    const mark = () => screen.queryByRole("button", { name: /^Connected: / });
    expect(mark()).toBeNull();
    await say("connector-state", { listening: true, hosts: [CLAUDE, { ...CLAUDE, name: "LM Studio" }], calls: [] });
    expect(mark()!.textContent).toBe("Connected: Claude Desktop and LM Studio");
    expect(mark()!.title).toMatch(/what the program says it is/);
    // (the protocol lets an assistant give no name)
    await say("connector-state", { listening: true, hosts: [{ ...CLAUDE, name: "", version: "" }], calls: [] });
    expect(mark()!.textContent).toBe("Connected: Another assistant");
    await user.click(mark()!);
    expect(await screen.findByRole("region", { name: "Assistant" })).toBeTruthy();
    await say("connector-state", { listening: true, hosts: [], calls: [] });
    expect(mark()).toBeNull();
  });
});

describe("the bridge", () => {
  it("answers an unknown kind as unknown, and what cannot be done as why it cannot, whichever page is shown", async () => {
    const { backend } = await open(on());
    await say("connector-ask", { id: 7, kind: "dance", payload: {} });
    await say("connector-ask", { id: 8, kind: "picture", payload: {} });
    await waitFor(() =>
      expect(backend.asked("connector_answer")).toEqual([
        { id: 7, result: { error: { code: "connectorUnknownKind", detail: "dance" } } },
        { id: 8, result: { error: { code: "connectorNoTrial", detail: "nothing was tried" } } },
      ]),
    );
  });
});

describe("what was asked before the page listened", () => {
  const DANCE = { kind: "dance", payload: {} };
  const answered = (backend: { asked: (cmd: string) => unknown[] }) => (backend.asked("connector_answer") as { id: number }[]).map((one) => one.id);

  it("is answered once it does, each question once, and it says so once", async () => {
    let give = (_: unknown) => {};
    const { backend } = await open(on().answer("connector_listening", () => new Promise((done) => (give = done))));
    await waitFor(() => expect(backend.asked("connector_listening")).toEqual([{ page: expect.stringMatching(/./) }]));
    // (one that comes by the event too, the page being told of it both ways)
    await say("connector-ask", { id: 4, ...DANCE });
    await act(async () => give([3, 4].map((id) => ({ id, ...DANCE }))));
    await waitFor(() => expect(answered(backend).sort()).toEqual([3, 4]));
    for (const id of [3, 5]) await say("connector-ask", { id, ...DANCE });
    await waitFor(() => expect(answered(backend).sort()).toEqual([3, 4, 5]));
    expect(backend.asked("connector_listening")).toHaveLength(1);
  });

  it("is said to be listened to whether the connector is on or not, and a Rust side that does not know it changes nothing", async () => {
    const fails = () => {
      throw { code: "internal", detail: "" };
    };
    const { backend } = await open(new Backend().answer("connector_listening", fails));
    await waitFor(() => expect(backend.asked("connector_listening")).toHaveLength(1));
    await say("connector-ask", { id: 6, ...DANCE });
    await waitFor(() => expect(answered(backend)).toEqual([6]));
  });
});

describe("the connector's errors", () => {
  it("say what to do, the area by the name of its switch", () => {
    expect(errorMessage({ code: "connectorOff", detail: "" })).toBe("The connector is off: turn it on in Settings › Assistant.");
    expect(errorMessage({ code: "connectorAreaOff", detail: "firstLines" })).toBe("The assistant may not do this: “Read a book’s first lines” is off in Settings › Assistant.");
    expect(errorMessage({ code: "connectorTooMany", detail: "50" })).toMatch(/at most 50/);
  });
});
