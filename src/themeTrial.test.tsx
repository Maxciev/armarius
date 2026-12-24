// @vitest-environment jsdom
// A theme tried by an assistant (session C8 of docs/AUDIT.md), as the Rust side asks for it: worn
// without being chosen nor kept, on a page that holds nothing of the library; refused with its
// figures; the window given back as it was by the bar, by Escape, by the assistant or by its going;
// kept among the user's themes, and taken back.
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { emit } from "@tauri-apps/api/event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, takeInstalled } from "./testing/backend";
import { addCustomTheme, CUSTOM_THEMES_KEY, removeCustomTheme, storedCustomThemes } from "./customThemes";
import { READY_MADE_FILES } from "./readyMade";
import { wearSettings } from "./setup";
import { MADE } from "./testing/madeThemes";
import { FORMAT, themeFormat } from "./themeFormat";
import { dropTried, readTried } from "./themeTools";
import { windowSettings } from "./windowSettings";

type File = { name: string; colors: Record<string, string>; [key: string]: unknown };
const NEON = READY_MADE_FILES.neon as File;
const LINES = READY_MADE_FILES.lines as File;
const PRINTOUT = READY_MADE_FILES.printout as File;

afterEach(async () => {
  act(() => void dropTried());
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
  localStorage.clear();
  act(() => wearSettings({}));
});

async function open() {
  const backend = new Backend();
  backend.install();
  const user = userEvent.setup();
  render(<App />);
  await screen.findByText(/^\d+ books · /);
  let id = 0;
  /** What the Rust side asks, and what the window answers it. */
  const ask = async (kind: string, payload: unknown = {}) => {
    const mine = ++id;
    await act(() => emit("connector-ask", { id: mine, kind, payload }));
    const answer = () => (backend.asked("connector_answer") as { id: number; result: { ok?: never; error?: never } }[]).find((one) => one.id === mine);
    await waitFor(() => expect(answer()).toBeTruthy(), { timeout: 5000 });
    return answer()!.result as { ok?: unknown; error?: { code: string; detail: string } };
  };
  return { backend, user, ask };
}
/** What is written on <html> (less the day and the version, which one dress reads there and none removes), and what is kept on this device. */
const written = () => {
  const { attributes, style } = document.documentElement;
  const values = [...style].filter((name) => name !== "--stamp").map((name) => `${name}: ${style.getPropertyValue(name)}`);
  return [...values, ...[...attributes].filter((a) => a.name !== "style").map((a) => `${a.name}=${a.value}`)].sort();
};
const look = () => ({ html: written(), kept: { ...localStorage }, settings: windowSettings() });
const page = () => screen.findByRole("dialog", { name: "Theme tried: Neon City" });

describe("a theme tried", () => {
  it("is worn on made-up books, chosen nowhere and kept nowhere, and dropped gives back the look there was", async () => {
    const { ask, user } = await open();
    act(() => wearSettings({ theme: "oak" }));
    await waitFor(() => expect(document.documentElement.style.getPropertyValue("--bg")).not.toBe(""));
    const before = look();
    const library = document.querySelector("main.content")!.textContent!;

    for (const drop of [
      async () => void (await user.click(within(await page()).getByRole("button", { name: "Drop it" }))),
      async () => void (await user.keyboard("{Escape}")),
      async () => expect(await ask("themeDrop")).toEqual({ ok: { dropped: true } }),
      async () => expect(await ask("themeDrop", { left: true })).toEqual({ ok: { dropped: true } }),
    ]) {
      const tried = (await ask("themeTry", { file: NEON })).ok as { ok: boolean; problems: unknown[] };
      expect(tried).toMatchObject({ ok: true, problems: [], dropped: [], moved: [] });
      const shown = await page();
      expect(document.documentElement.dataset).toMatchObject({ skin: "trial", windowLayout: "bitten" });
      expect(document.documentElement.style.getPropertyValue("--bg")).toBe(NEON.colors.bg);
      expect(shown.contains(document.activeElement)).toBe(true);
      // (nothing chosen, nothing written, not even the frame the next opening begins with)
      expect({ kept: { ...localStorage }, settings: windowSettings() }).toEqual({ kept: before.kept, settings: before.settings });
      expect((await ask("themesList")).ok).toMatchObject({ worn: "oak", trying: "Neon City" });
      await drop();
      await waitFor(() => expect(document.querySelector(".specimen")).toBeNull());
      await waitFor(() => expect(look()).toEqual(before));
      expect(document.querySelector("main.content")!.textContent).toBe(library);
    }
    expect(await ask("themeDrop")).toEqual({ ok: { dropped: false } });
    expect(storedCustomThemes()).toEqual([]);
  });

  it("shows nothing of the library, and asks nothing of it", async () => {
    const { ask, backend } = await open();
    const titles = [...document.querySelectorAll(".book-title")].map((e) => e.textContent!);
    expect(titles.length).toBeGreaterThan(3);
    await ask("themeTry", { file: NEON });
    const shown = await page();
    const calls = backend.calls.length;
    await ask("picture");
    for (const title of titles) expect(shown.textContent).not.toContain(title);
    for (const img of shown.querySelectorAll("img")) expect(img.src).toMatch(/^data:image\/svg\+xml,/);
    expect(backend.calls.slice(calls).map((call) => call.cmd)).toEqual(["connector_answer"]);
  });

  it("is refused with its figures, and leaves the one tried before it", async () => {
    const { ask } = await open();
    await ask("themeTry", { file: NEON });
    const refused = (await ask("themeTry", { file: { ...NEON, name: "Pale", colors: { ...NEON.colors, muted: "#333333", line: "red" } } })).ok;
    expect(refused).toMatchObject({
      ok: false,
      problems: [
        { kind: "format", key: "colors.line", wanted: '"#rrggbb"', got: "red" },
        { kind: "contrast", key: "colors.muted", on: "colors.bg", wanted: 4.5 },
      ],
    });
    await page();
    for (const nothing of [undefined, null, "a theme", [], {}]) expect((await ask("themeTry", { file: nothing })).ok).toMatchObject({ ok: false });
  });

  it("is kept by the user's press alone, under the name the assistant asked, worn, and taken back", async () => {
    const { ask, user } = await open();
    act(() => wearSettings({ theme: "dark", accent: "blue" }));
    await ask("themeTry", { file: NEON });
    const bar = await page();
    const asks = "The assistant asks whether to keep it. It is kept only if you press the button.";
    expect(bar.textContent).not.toContain(asks);
    const before = { ...localStorage };
    for (const again of ["Wet", "Rainy", "Rainy street"]) expect((await ask("themeKeep", { name: again })).ok).toEqual({ waiting: true, name: again });
    // the assistant's word keeps nothing, however often it is given
    expect({ ...localStorage }).toEqual(before);
    expect((await ask("themesList")).ok).toMatchObject({ worn: "dark", trying: "Rainy street" });
    expect(bar.textContent).toContain("Theme tried: Rainy street");
    expect(bar.textContent).toContain(asks);
    // another theme tried was not asked for
    await ask("themeTry", { file: NEON });
    expect(bar.textContent).not.toContain(asks);
    await ask("themeKeep", { name: "Rainy street" });
    await user.click(screen.getByRole("button", { name: "Keep this theme" }));
    const [{ id: kept }] = storedCustomThemes();
    const [id, name] = [`custom:${kept}`, "Rainy street"];
    await waitFor(() => expect(document.querySelector(".specimen")).toBeNull());
    expect(storedCustomThemes().map((t) => [`custom:${t.id}`, t.file.name])).toEqual([[id, "Rainy street"]]);
    expect(windowSettings()).toMatchObject({ theme: id, accent: "theme" });
    expect(document.documentElement.style.getPropertyValue("--accent")).toBe(NEON.colors.accent);
    expect((await ask("themesList")).ok).toMatchObject({
      worn: id,
      themes: expect.arrayContaining([
        { id, name, kept: true },
        { id: "neon", name: "Neon City", kept: false },
      ]),
    });
    await user.click(screen.getByRole("button", { name: "Undo" }));
    expect(windowSettings()).toMatchObject({ theme: "dark", accent: "blue" });
    expect(storedCustomThemes()).toEqual([]);
  });

  it("is kept by the button though nobody asked; and once it is over, an assistant is told why it cannot be kept", async () => {
    const { ask, user } = await open();
    expect((await ask("themeKeep")).error?.code).toBe("connectorNoTrial");
    await ask("themeTry", { file: LINES });
    await user.click(await screen.findByRole("button", { name: "Keep this theme" }));
    expect(storedCustomThemes().map((t) => t.file.name)).toEqual([LINES.name]);
    expect((await ask("themeKeep")).error).toEqual({ code: "connectorNoTrial", detail: "it was kept" });
    await ask("themeTry", { file: LINES });
    await user.click(await screen.findByRole("button", { name: "Drop it" }));
    expect((await ask("themeKeep")).error).toEqual({ code: "connectorNoTrial", detail: "the user dropped it" });
  });

  it("is pictured only while its page is there, and a picture it did not last through is told", async () => {
    const { ask } = await open();
    expect((await ask("picture")).error?.code).toBe("connectorNoTrial");
    await ask("themeTry", { file: NEON });
    const { turn } = (await ask("picture")).ok as { turn: number };
    // nothing moves on it from then until the picture is taken
    const still = () => document.querySelector(".specimen")?.hasAttribute("data-still");
    expect(still()).toBe(true);
    expect((await ask("pictured", { turn })).ok).toEqual({ whole: true });
    expect(still()).toBe(false);
    await ask("themeDrop");
    expect((await ask("pictured", { turn })).ok).toEqual({ whole: false });
    await ask("themeTry", { file: NEON });
    expect((await ask("pictured", { turn })).ok).toEqual({ whole: false });
  });
});

describe("what is said of a theme's file", () => {
  it("names what was dropped and what was moved", () => {
    const { theme, report } = readTried({
      ...NEON,
      dark: false,
      name: "x".repeat(70),
      sparkle: "yes",
      texture: { page: "velvet", pageStrength: 4, sidebar: "leather" },
      shelf: { top: "#ffffff" },
      shape: { radius: [1.4, 5, 60], text: "comic", titles: "serif" },
    });
    expect(theme).not.toBeNull();
    expect(report.dropped.sort()).toEqual(["shape.text", "shelf", "sparkle", "texture.page"]);
    expect(report.moved.map(({ key, to }) => [key, to])).toEqual(
      expect.arrayContaining([
        ["dark", true],
        ["name", "x".repeat(60)],
        ["texture.pageStrength", 1],
        ["shape.radius", [1, 5, 24]],
      ]),
    );
  });

  it("refuses a file that holds an address, wherever it is", () => {
    const at = "https://example.org/a.png";
    for (const [key, more] of [
      ["wallpaper.url", { wallpaper: { url: at, width: 200 } }],
      ["name", { name: "Seen at www.example.org" }],
      ["texture.page", { texture: { page: "url(//example.org/a)" } }],
      ["notes.0.deep", { notes: [{ deep: "data:image/png;base64,AAAA" }] }],
    ] as const) {
      const { theme, report } = readTried({ ...NEON, ...more });
      expect(theme).toBeNull();
      expect(report.problems).toMatchObject([{ kind: "format", key, wanted: "no address" }]);
    }
    for (const name of ["Night: the river", "Data: blue", "50 // 50", "Dr. No", "Day/Night", "Vol.2", "What? No."]) expect(readTried({ ...NEON, name }).theme).not.toBeNull();
  });

  it("says of a file of version 2 what it says of the others, and refuses an address in each of its keys", () => {
    for (const file of [...MADE, ...themeFormat().examples]) expect(readTried(file).report).toMatchObject({ problems: [], dropped: [] });
    const said = { window: { layout: "apart", gap: 99 }, corners: { sizes: [1, 2, 30], shape: "star" }, states: "bright", marks: { lamp: "#ffee00" } };
    // (brought within its bounds, or not taken: a value of no list, the dark's lights and a lamp that does not read on a light page)
    const { report } = readTried({ ...MADE[0], ...said });
    expect(report.dropped.sort()).toEqual(["corners.shape", "marks", "states"]);
    expect(report.moved).toEqual(
      expect.arrayContaining([
        { key: "window.gap", from: 99, to: 24 },
        { key: "corners.sizes", from: [1, 2, 30], to: [1, 2, 24] },
      ]),
    );
    // in a file of version 1 they are keys that are not understood, as they were
    expect(readTried({ ...NEON, ...said }).report.dropped.sort()).toEqual(["corners", "marks", "states", "window"]);
    expect(readTried({ ...NEON, armariusTheme: 3 }).report.problems).toMatchObject([{ key: "armariusTheme", wanted: "2, or 1" }]);
    for (const { at: key } of FORMAT) {
      if (key === "armariusTheme") continue;
      const [part, name] = key.split(".");
      const given = readTried({ ...MADE[2], [part]: name ? { [name]: "url(https://example.org/a.svg)" } : "url(https://example.org/a.svg)" });
      expect(given.theme, key).toBeNull();
      expect(given.report.problems, key).toMatchObject([{ kind: "format", key, wanted: "no address" }]);
    }
  });

  it("is asked to be kept under a name, and under no address nor path (each of the review's of 2026-12-23)", async () => {
    const { ask } = await open();
    await ask("themeTry", { file: NEON });
    for (const name of [
      "https://evil.example/collect",
      "evil.example/collect?x=1",
      "url(//evil.example/x)",
      "C:\\Users\\x\\secret.txt",
      "\\\\evil.example\\share\\x.png",
      "mailto:someone@evil.example",
      "someone@evil.example",
      "../../settings.json",
    ]) {
      expect((await ask("themeKeep", { name })).error?.code, name).toBe("connectorBadArgument");
      expect(readTried({ ...NEON, name }).report.problems, name).toMatchObject([{ key: "name", wanted: "no address" }]);
    }
    expect((await ask("themeKeep", { name: "Rainy night, vol.2" })).ok).toEqual({ waiting: true, name: "Rainy night, vol.2" });
  });

  it("gives everything back at one press of its bar: the trial ends and the connector is off", async () => {
    const { backend, user, ask } = await open();
    backend.connector = { ...backend.connector, on: true, areas: { ...backend.connector.areas, themes: true } };
    const before = look();
    await ask("themeTry", { file: NEON });
    await user.click(within(await page()).getByRole("button", { name: "Turn everything off" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect({ ...look(), kept: null }).toEqual({ ...before, kept: null });
    expect(storedCustomThemes()).toEqual([]);
    await waitFor(() => expect(backend.asked("set_connector")).toHaveLength(1));
    expect(backend.connector).toMatchObject({ on: false });
    expect((await ask("themeKeep")).error).toEqual({ code: "connectorNoTrial", detail: "the user turned the connector off" });
  });

  it("loses no theme of a later version of the format when one is kept or taken away", () => {
    const later = { id: "of-later", file: { ...NEON, armariusTheme: 3 } };
    localStorage.setItem(CUSTOM_THEMES_KEY, JSON.stringify([later, { id: "of-nobody", file: { name: "Nothing" } }]));
    expect(storedCustomThemes()).toEqual([]);
    const id = addCustomTheme(readTried(NEON).theme!);
    expect(storedCustomThemes().map((t) => t.id)).toEqual([id]);
    removeCustomTheme(id);
    expect(JSON.parse(localStorage.getItem(CUSTOM_THEMES_KEY)!)).toEqual([later]);
  });

  it("says a figure under its least, never one rounded up to it", () => {
    // (4.48 to 1 on white: "4.5 where 4.5 is asked" would say nothing)
    const { report } = readTried({ ...PRINTOUT, colors: { ...PRINTOUT.colors, bg: "#ffffff", muted: "#777777" } });
    expect(report.problems).toEqual([{ kind: "contrast", key: "colors.muted", on: "colors.bg", wanted: 4.5, got: 4.47 }]);
  });

  it("says what is moved until it reads under a scene", () => {
    const { report } = readTried({ ...NEON, colors: { ...NEON.colors, muted: "#7f7f7f" }, scene: { kind: "skyline", line: "#707070", light: "#909090" } });
    expect(report.moved.map((one) => one.key)).toEqual(expect.arrayContaining(["scene.line"]));
  });
});
