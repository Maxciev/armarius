// @vitest-environment jsdom
// "My setup" (session C13 of docs/AUDIT.md): the window's look and layout saved from one device and
// brought to another gives the same window, themes and wallpapers included; a file that is not
// one changes nothing; what this version does not know is left out, and said.
import "./testing/window";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import App from "./App";
import "./testing/pages";
import { Backend, takeInstalled } from "./testing/backend";
import { addCustomTheme, storedCustomThemes } from "./customThemes";
import { saidNow } from "./messages";
import { bringSetup, readSetup, setupText, wearSettings } from "./setup";
import { readThemeFile, type ThemeFile } from "./themes";
import { keepWallpaper, keptWallpapers, removeWallpaper, wallpaperImage } from "./wallpapers";
import { SETTINGS, SETTING_NAMES, windowSettings, type WindowSettings } from "./windowSettings";

// jsdom has no database: the wallpapers' images are kept in a list, asked as the page asks the real one
const images = new Map<string, Blob>();
function database() {
  const answered = (result: unknown) => {
    const request = { result } as { result: unknown; onsuccess?: () => void };
    queueMicrotask(() => request.onsuccess?.());
    return request;
  };
  const store = {
    get: (id: string) => ({ result: images.get(id) }),
    put: (image: Blob, id: string) => ({ result: void images.set(id, image) }),
    delete: (id: string) => ({ result: void images.delete(id) }),
  };
  const transaction = () => {
    const made = { objectStore: () => store } as { objectStore: () => typeof store; oncomplete?: () => void };
    queueMicrotask(() => made.oncomplete?.());
    return made;
  };
  return { open: () => answered({ transaction, close: () => {} }) };
}

beforeEach(() => {
  vi.stubGlobal("indexedDB", database());
  URL.createObjectURL = () => "blob:made-up";
  URL.revokeObjectURL = () => {};
});
afterEach(async () => {
  for (const w of keptWallpapers()) await removeWallpaper(w.id);
  images.clear();
  vi.unstubAllGlobals();
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
  localStorage.clear();
  act(() => wearSettings({}));
});

const colors = {
  bg: "#ffffff",
  surface: "#ffffff",
  surface2: "#ffffff",
  sidebar: "#ffffff",
  sidebarInk: "#000000",
  ink: "#000000",
  muted: "#333333",
  line: "#dddddd",
  lineStrong: "#bbbbbb",
  accent: "#003366",
  accentInk: "#ffffff",
};
const theme = (name: string): ThemeFile => (readThemeFile({ armariusTheme: 1, name, colors }) as { theme: ThemeFile }).theme;
const picture = (bytes: string) => new Blob([bytes], { type: "image/webp" });

const CHOSEN: Partial<WindowSettings> = {
  density: "small",
  accent: "burgundy",
  evening: "scheduled",
  eveningFrom: "20:00",
  view: "table",
  order: "title",
  descending: false,
  group: "series",
  columns: ["title", "authors", "rating"],
  widths: { title: 300, rating: 80 },
  seriesOrder: "name",
  opening: "library",
};

/** Another computer: nothing kept there. */
async function elsewhere() {
  for (const w of keptWallpapers()) await removeWallpaper(w.id);
  localStorage.clear();
  wearSettings({});
  expect(windowSettings()).toEqual(Object.fromEntries(SETTING_NAMES.map((name) => [name, SETTINGS[name].usual])));
}

describe("a setup saved, and brought to another device", () => {
  it("gives the same settings, every one of them", async () => {
    wearSettings({ ...CHOSEN, theme: "compose:oak:green" });
    const [there, file] = [windowSettings(), await setupText()];
    await elsewhere();
    const { before, left } = await bringSetup(readSetup(file)!);
    expect([windowSettings(), left]).toEqual([there, 0]);
    // it shows at once
    expect([document.documentElement.dataset.skin, document.documentElement.dataset.density]).toEqual(["compose:oak:green", "small"]);
    // and can be taken back
    wearSettings(before);
    expect(windowSettings()).toEqual(before);
    expect([document.documentElement.dataset.skin, document.documentElement.dataset.density]).toEqual([undefined, undefined]);
  });

  it("brings the themes imported, worn under the name they have there, and keeps none twice", async () => {
    addCustomTheme(theme("Paper"));
    const ink = addCustomTheme(theme("Ink"));
    wearSettings({ theme: `custom:${ink}` });
    const file = await setupText();
    await elsewhere();
    // (a theme of one's own there stays)
    addCustomTheme(theme("Mine"));
    await bringSetup(readSetup(file)!);
    await bringSetup(readSetup(file)!);
    expect(storedCustomThemes().map((t) => t.file.name)).toEqual(["Mine", "Paper", "Ink"]);
    expect(new Set(storedCustomThemes().map((t) => t.id)).size).toBe(3);
    expect(windowSettings().theme).toBe(`custom:${storedCustomThemes()[2].id}`);
  });

  it("brings the wallpapers with their images, the one that lines the bookcase hung again", async () => {
    await keepWallpaper(picture("fern"), { name: "Fern", width: 200, average: "#445533" });
    const hung = await keepWallpaper(picture("rose"), { name: "Rose", width: 0, average: "#aa5566", cover: true });
    wearSettings({ theme: `compose:oak:wall-own-${hung!.id}` });
    const file = await setupText();
    await elsewhere();
    expect((await bringSetup(readSetup(file)!)).left).toBe(0);
    await bringSetup(readSetup(file)!);
    const here = keptWallpapers();
    expect(here.map(({ name, width, average, cover }) => [name, width, average, cover])).toEqual([
      ["Fern", 200, "#445533", undefined],
      ["Rose", 0, "#aa5566", true],
    ]);
    expect(windowSettings().theme).toBe(`compose:oak:wall-own-${here[1].id}`);
    const image = (await wallpaperImage(here[1].id))!;
    expect([image.type, image.size]).toEqual(["image/webp", 4]);
  });

  it("keeps two wallpapers as two when both come within one millisecond", async () => {
    // (the clock stopped; chance gives the same thing each time, as it once could)
    const stopped = [vi.spyOn(Date, "now").mockReturnValue(1_795_500_000_000), vi.spyOn(Math, "random").mockReturnValue(0.5)];
    try {
      // both asked for before either is kept
      const [fern, rose] = await Promise.all([
        keepWallpaper(picture("fern"), { name: "Fern", width: 200, average: "#445533" }),
        keepWallpaper(picture("the rose"), { name: "Rose", width: 0, average: "#aa5566", cover: true }),
      ]);
      expect(fern!.id).not.toBe(rose!.id);
      expect([(await wallpaperImage(fern!.id))!.size, (await wallpaperImage(rose!.id))!.size]).toEqual([4, 8]);
      // brought from a file: one after the other
      const file = await setupText();
      await elsewhere();
      await bringSetup(readSetup(file)!);
      const here = keptWallpapers();
      expect(here.map((w) => w.name)).toEqual(["Fern", "Rose"]);
      expect(await Promise.all(here.map(async (w) => (await wallpaperImage(w.id))!.size))).toEqual([4, 8]);
    } finally {
      for (const spy of stopped) spy.mockRestore();
    }
  });

  it("holds nothing but the look and the layout", async () => {
    localStorage.setItem("armarius.language", "fr");
    localStorage.setItem("armarius.library.filters", '{"read":"unread"}');
    const file = JSON.parse(await setupText());
    expect(Object.keys(file)).toEqual(["armariusSetup", "settings", "themes", "wallpapers"]);
    expect(Object.keys(file.settings).sort()).toEqual([...SETTING_NAMES].sort());
  });
});

describe("a file that comes from anywhere", () => {
  it("is not a setup: nothing is read of it", () => {
    for (const text of ["", "{", "[]", "null", '{"armariusTheme":1}', '{"armariusSetup":2,"settings":{}}', '{"armariusSetup":1}', '{"armariusSetup":1,"settings":[]}'])
      expect([text, readSetup(text)]).toEqual([text, null]);
  });

  it("is brought as far as it is understood, and what is left out is counted", async () => {
    wearSettings({ density: "large", view: "table" });
    const setup = readSetup(
      JSON.stringify({
        armariusSetup: 1,
        settings: { density: "enormous", accent: "teal", columns: ["title", "later"], covers: "round", theme: "custom:nowhere" },
        themes: [{ id: "bad", file: { armariusTheme: 1, name: "No colours" } }, "x"],
        wallpapers: [
          { id: "a", name: "A page", width: 10, average: "#112233", image: "data:text/html;base64,PGI+" },
          { id: "b", name: "Afar", width: 10, average: "#112233", image: "https://nowhere.invalid/x.png" },
          { id: "c", name: "Odd", width: 10, average: "url(x)", image: "data:image/png;base64,AAAA" },
        ],
      }),
    )!;
    const { left } = await bringSetup(setup);
    // the density, the key not known, the theme named, the theme and the three wallpapers that are none
    expect(left).toBe(7);
    expect(windowSettings()).toMatchObject({ density: "large", accent: "teal", columns: ["title"], view: "table", theme: "system" });
    expect([storedCustomThemes(), keptWallpapers()]).toEqual([[], []]);
  });
});

describe("in Settings › Look", () => {
  async function open() {
    const backend = new Backend().install();
    const user = userEvent.setup();
    render(<App />);
    await screen.findByText(/^\d+ books · /);
    const menu = within(screen.getByRole("navigation", { name: "Main navigation" }));
    const look = async () => {
      await user.click(menu.getByRole("button", { name: /^Settings\b/ }));
      await screen.findByRole("heading", { name: "My setup" });
    };
    return { backend, user, menu, look };
  }
  const picker = () => screen.getByRole("heading", { name: "My setup" }).parentElement!.querySelector<HTMLInputElement>('input[accept=".json,application/json"]')!;

  it("saves the setup where the user says, and says so", async () => {
    const { backend, user, look } = await open();
    backend.answer("plugin:dialog|save", () => "C:/Users/me/setup").answer("setup_save", (args) => `${String(args.path)}.json`);
    await look();
    await user.click(screen.getByRole("radio", { name: "Large" }));
    await user.click(screen.getByRole("button", { name: "Save my setup…" }));
    await waitFor(() => expect(saidNow()[0]).toMatchObject({ text: "Setup saved.", about: "C:/Users/me/setup.json", failed: false }));
    const [args] = backend.asked("setup_save");
    expect(args.path).toBe("C:/Users/me/setup");
    expect(readSetup(String(args.text))!.settings).toEqual({ ...windowSettings(), density: "large" });
    // the dialog closed without an answer: nothing is written, nothing is said
    const said = saidNow().length;
    backend.answer("plugin:dialog|save", () => null);
    await user.click(screen.getByRole("button", { name: "Save my setup…" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Save my setup…" })).toHaveProperty("disabled", false));
    expect([backend.asked("setup_save").length, saidNow().length]).toEqual([1, said]);
  });

  it("brings one back into the window as it is open, and takes it back", async () => {
    const { user, menu, look } = await open();
    await look();
    const file = JSON.stringify({ armariusSetup: 1, settings: { ...windowSettings(), ...CHOSEN, theme: "dark" }, themes: [{ id: "x", file: theme("Paper") }], wallpapers: [] });
    // (the page scrolled down to the button, as tall as Settings are in a window)
    let scrolled = 1200;
    Object.defineProperty(document.querySelector(".content"), "scrollTop", { configurable: true, get: () => scrolled, set: (top: number) => (scrolled = top) });
    await user.upload(picker(), new File([file], "mine.json", { type: "application/json" }));
    await waitFor(() => expect(saidNow()[0]).toMatchObject({ text: "Your setup has been restored.", about: "mine.json" }));
    expect(screen.getByRole("radio", { name: "Small" }).getAttribute("aria-checked")).toBe("true");
    // (Settings stays where it was scrolled to, at the button pressed)
    expect(scrolled).toBe(1200);
    expect(document.documentElement.dataset.theme).toBe("dark");
    // (its theme is among those of "Advanced" at once)
    expect(screen.getByRole("button", { name: "Remove “Paper”", hidden: true })).toBeTruthy();
    // the library, which this window had as a wall by date added, is the table by title, its three columns
    await user.click(menu.getByRole("button", { name: /^Library\b/ }));
    const heads = async () => (await screen.findAllByRole("columnheader")).map((h) => [h.textContent?.replace(/[^A-Za-z ]/g, "").trim(), h.getAttribute("aria-sort")]);
    expect(await heads()).toEqual([
      ["Title", "ascending"],
      ["Authors", expect.anything()],
      ["My rating", expect.anything()],
    ]);
    // "Undo", beside what was said
    act(() => saidNow()[0].next!.run());
    await waitFor(() => expect(screen.queryAllByRole("columnheader")).toEqual([]));
    expect(document.documentElement.dataset.theme).toBeUndefined();
  });

  it("refuses a file that is not a setup, and changes nothing", async () => {
    const { user, look } = await open();
    await look();
    const before = windowSettings();
    await user.upload(picker(), new File(['{"armariusTheme":1}'], "theme.json", { type: "application/json" }));
    await waitFor(() => expect(saidNow()[0]).toMatchObject({ text: "This file is not an Armarius setup.", about: "theme.json", failed: true }));
    expect(windowSettings()).toBe(before);
  });
});
