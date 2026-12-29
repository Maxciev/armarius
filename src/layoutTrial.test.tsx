// @vitest-environment jsdom
// A layout tried by an assistant (session C14 of docs/AUDIT.md), as the Rust side asks for it: read
// with its bounds, worn on a page of made-up books without being kept, refused with its bounds, the
// window given back as it was, and kept by the user's press alone, then taken back.
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { emit } from "@tauri-apps/api/event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, takeInstalled } from "./testing/backend";
import { dropLayout } from "./layoutTools";
import { MADE_UP, madeUpGroups, madeUpIn } from "./madeUpBooks";
import { READY_MADE_FILES } from "./readyMade";
import { wearSettings } from "./setup";
import { dropTried } from "./themeTools";
import { SETTINGS, layoutSchema, layoutValues, schemaOf, windowSettings, type SettingName, type WindowSettings } from "./windowSettings";

afterEach(async () => {
  act(() => void (dropLayout() || dropTried()));
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
  localStorage.clear();
  act(() => wearSettings({}));
});

type Tried = { ok: boolean; problems: unknown[]; changed: string[]; notSeen: string[] };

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
  const attempt = async (values: unknown) => (await ask("layoutTry", { values })).ok as Tried;
  return { backend, user, ask, attempt };
}
/** What is written on <html> (less the day and the version: see `themeTrial.test.tsx`), what is kept on this device, and the settings. */
const look = () => {
  const { attributes, style } = document.documentElement;
  const values = [...style].filter((name) => name !== "--stamp").map((name) => `${name}: ${style.getPropertyValue(name)}`);
  return { html: [...values, ...[...attributes].filter((a) => a.name !== "style").map((a) => `${a.name}=${a.value}`)].sort(), kept: { ...localStorage }, settings: windowSettings() };
};
const page = () => screen.findByRole("dialog", { name: "Layout tried" });
const heads = (shown: HTMLElement) => [...shown.querySelectorAll(".book-table-head .ellipsis")].map((e) => e.textContent);
const FEWER: WindowSettings["columns"] = SETTINGS.columns.usual.filter((column) => !["cycle", "cycleIndex", "formats"].includes(column));

describe("a layout tried", () => {
  it("is read, tried with smaller covers and three columns less, seen, asked to be kept, kept by the user's press alone, and taken back", async () => {
    const { ask, attempt, user } = await open();
    expect((await ask("layoutGet")).ok).toEqual({ values: layoutValues(), schema: layoutSchema() });
    const before = look();
    expect(await attempt({ density: "small", columns: FEWER, view: "wall" })).toMatchObject({ ok: true, problems: [], changed: ["density", "columns"], notSeen: [] });
    const shown = await page();
    // both are seen: the wall, and the table under it, without its three columns
    expect(shown.querySelectorAll(".cover-row .book-card").length).toBeGreaterThan(0);
    expect(heads(shown)).toEqual(["Title", "Authors", "Series", "Series no.", "First published"]);
    expect(document.documentElement.dataset.density).toBe("small");
    // said in words, as a press would change them
    expect(
      within(within(shown).getByRole("list", { name: "What it changes" }))
        .getAllByRole("listitem")
        .map((e) => e.textContent),
    ).toEqual(["Covers: Small", "Columns: − Cycle, Cycle no., Formats"]);
    // the assistant's word keeps nothing, however often it is given
    const asks = "The assistant asks whether to keep it. It is kept only if you press the button.";
    expect(shown.textContent).not.toContain(asks);
    for (let i = 0; i < 3; i++) expect((await ask("layoutKeep")).ok).toEqual({ waiting: true });
    expect(shown.textContent).toContain(asks);
    expect({ kept: { ...localStorage }, settings: windowSettings() }).toEqual({ kept: before.kept, settings: before.settings });
    expect((await ask("layoutGet")).ok).toMatchObject({ values: { density: "medium" }, trying: { density: "small", columns: FEWER } });

    await user.click(within(shown).getByRole("button", { name: "Keep this layout" }));
    await waitFor(() => expect(document.querySelector(".specimen")).toBeNull());
    expect(windowSettings()).toEqual({ ...before.settings, density: "small", columns: FEWER });
    expect(document.documentElement.dataset.density).toBe("small");
    const after = (await ask("layoutGet")).ok as { values: Partial<WindowSettings>; trying?: unknown };
    expect([after.values.columns, after.trying]).toEqual([FEWER, undefined]);
    expect((await ask("layoutKeep")).error).toEqual({ code: "connectorNoTrial", detail: "it was kept" });
    await screen.findByText("The new layout is kept.");
    await user.click(screen.getByRole("button", { name: "Undo" }));
    expect(windowSettings()).toEqual(before.settings);
    expect(document.documentElement.dataset.density).toBeUndefined();
  });

  it("is refused with its bounds when one value is out of them, and leaves the one tried before it", async () => {
    const { attempt } = await open();
    await attempt({ density: "large" });
    expect(await attempt({ density: "small", size: 110, colour: "x".repeat(500), columns: ["title", "title"] })).toMatchObject({
      ok: false,
      changed: [],
      problems: [
        { key: "size", wanted: schemaOf("size"), got: 110 },
        { key: "colour", got: `${"x".repeat(120)}…` },
        { key: "columns", wanted: schemaOf("columns"), got: ["title", "title"] },
      ],
    });
    expect((await page()).textContent).toContain("Covers: Large");
    for (const nothing of [undefined, null, "large", ["large"], 3]) expect((await attempt(nothing)).ok).toBe(false);
  });

  it("changes nothing that is kept, not even the frame of the next opening, and dropped gives back the window there was", async () => {
    const { ask, attempt, user } = await open();
    act(() => wearSettings({ theme: "terminal", accent: "blue" }));
    await waitFor(() => expect(document.documentElement.style.getPropertyValue("--bg-texture")).not.toBe(""));
    const before = look();
    const library = document.querySelector("main.content")!.textContent!;
    const everything: Partial<WindowSettings> = {
      ...{ density: "xlarge", accent: "teal", evening: "always", shelves: true, size: 130, highContrast: true, view: "table", order: "published", descending: false },
      ...{ group: "author", columns: ["title", "tags"], widths: { title: 300 }, readerColumns: ["title"], seriesOrder: "name", opening: "home" },
    };
    for (const drop of [
      async () => void (await user.click(within(await page()).getByRole("button", { name: "Drop it" }))),
      async () => void (await user.keyboard("{Escape}")),
      async () => expect(await ask("layoutDrop")).toEqual({ ok: { dropped: true } }),
      async () => expect(await ask("layoutDrop", { left: true })).toEqual({ ok: { dropped: true } }),
    ]) {
      const tried = await attempt(everything);
      expect(tried.changed).toEqual(Object.keys(everything));
      // (the terminal says itself whether there are shelves)
      expect(tried.notSeen).toEqual(["shelves", "readerColumns", "seriesOrder", "opening"]);
      expect((await page()).contains(document.activeElement)).toBe(true);
      expect(document.documentElement.dataset).toMatchObject({ density: "xlarge", accent: "teal", evening: "on", contrast: "high" });
      // (pictured as large as it is tried: only a theme's picture is put back at the usual size)
      expect((await ask("picture")).ok).toMatchObject({ zoom: 1 });
      expect({ kept: { ...localStorage }, settings: windowSettings() }).toEqual({ kept: before.kept, settings: before.settings });
      await drop();
      await waitFor(() => expect(document.querySelector(".specimen")).toBeNull());
      expect(look()).toEqual(before);
      expect(document.querySelector("main.content")!.textContent).toBe(library);
    }
    expect(await ask("layoutDrop")).toEqual({ ok: { dropped: false } });
    expect((await ask("layoutKeep")).error).toEqual({ code: "connectorNoTrial", detail: "the assistant that tried it was gone" });
  });

  it("shows nothing of the library, and asks nothing of it", async () => {
    const { ask, attempt, backend } = await open();
    const titles = [...document.querySelectorAll(".book-title")].map((e) => e.textContent!);
    expect(titles.length).toBeGreaterThan(3);
    // (the library's own covers, drawn just before, may ask for sharper ones meanwhile)
    await waitFor(() => expect(backend.asked("covers_sharp").length).toBeGreaterThan(0));
    const calls = backend.calls.length;
    for (const values of [{}, { view: "table", group: "tag" }, { group: "year", widths: { title: 5 } }]) {
      expect((await attempt(values)).ok).toBe(true);
      const shown = await page();
      await ask("picture");
      for (const title of titles) expect(shown.textContent).not.toContain(title);
      for (const img of shown.querySelectorAll("img")) expect(img.src).toMatch(/^data:image\/svg\+xml,/);
    }
    expect(new Set(backend.calls.slice(calls).map((call) => call.cmd))).toEqual(new Set(["connector_answer"]));
  });

  it("takes the place of a theme tried, and a theme the place of a layout: one thing is tried at a time", async () => {
    const { ask, attempt } = await open();
    act(() => wearSettings({}));
    const before = look();
    await ask("themeTry", { file: READY_MADE_FILES.neon });
    await ask("themeKeep");
    await attempt({ density: "large" });
    const shown = await page();
    expect(document.documentElement.dataset.skin).toBeUndefined();
    // (the theme was asked for, the layout was not)
    expect(shown.textContent).not.toContain("The assistant asks");
    expect((await ask("themeKeep")).error).toEqual({ code: "connectorNoTrial", detail: "something else was tried in its place" });
    expect((await ask("themeDrop", { left: true })).ok).toEqual({ dropped: false });
    await ask("themeTry", { file: READY_MADE_FILES.neon });
    await screen.findByRole("dialog", { name: "Theme tried: Neon City" });
    expect(document.documentElement.dataset.density).toBeUndefined();
    expect((await ask("layoutKeep")).error?.detail).toBe("something else was tried in its place");
    await ask("themeDrop");
    await waitFor(() => expect(look()).toEqual(before));
  });
});

describe("the made-up library", () => {
  it("is put in every order and every group there is", () => {
    const titles = (order: WindowSettings["order"], descending = false) => madeUpIn(order, descending).map((book) => book.title);
    for (const order of SETTINGS.order.kind === "one" ? (SETTINGS.order.of as WindowSettings["order"][]) : []) expect(new Set(titles(order)).size).toBe(MADE_UP.length);
    expect(titles("added", true).slice(0, 2)).toEqual(["The Salt Orchard", "A Map of Quiet Rooms"]);
    expect(titles("published")[0]).toBe("The Harbour Clock");
    expect(titles("seriesIndex").slice(-1)).toEqual(titles("seriesIndex", true).slice(-1));
    const names = (by: "series" | "author" | "tag" | "year") => madeUpGroups(madeUpIn("title", false), by).map((group) => group.name);
    expect(names("series").slice(-1)).toEqual([null]);
    expect(names("author").slice(0, 2)).toEqual(["Yusuf Adair", "Oda Brekke"]);
    expect(names("year")[0]).toBe("2022");
    expect(names("tag")).toContain("Travel");
  });

  it("is of books that are nobody's", () => {
    for (const book of MADE_UP) expect(book.id).toBeLessThan(0);
    expect(new Set(MADE_UP.map((book) => book.title)).size).toBe(MADE_UP.length);
  });
});

it("is seen without the user's own wallpaper, which may be a picture of theirs", async () => {
  localStorage.setItem("armarius.wallpapers", JSON.stringify([{ id: "mine", name: "holidays.jpg", width: 0, average: "#4a6b5d", cover: true }]));
  act(() => wearSettings({ theme: "compose:walnut:wall-own-mine" }));
  const { ask, attempt } = await open();
  await attempt({ density: "small" });
  expect((await page()).dataset.plain).toBe("true");
  await ask("layoutDrop");
  act(() => wearSettings({ theme: "compose:walnut:same" }));
  await attempt({ density: "small" });
  expect((await page()).dataset.plain).toBeUndefined();
});

it("every setting of the layout is said in words", async () => {
  const { layoutSaid } = await import("./layoutWords");
  const { default: i18n } = await import("./i18n");
  const other: { [N in Exclude<SettingName, "theme" | "darkColumn">]: WindowSettings[N] } = {
    ...{ density: "small", accent: "teal", evening: "scheduled", eveningFrom: "20:00", eveningTo: "06:00", shelves: true, size: 115, highContrast: true },
    ...{ view: "table", order: "title", descending: false, group: "tag", columns: ["title", "rating"], widths: { title: 2 }, readerColumns: ["title"] },
    ...{ readerWidths: { title: 2 }, seriesOrder: "name", authorsOrder: "size", tagsOrder: "name", opening: "home", askRating: false },
  };
  expect(Object.keys(other)).toEqual(Object.keys(layoutValues()));
  const said = layoutSaid(i18n.getFixedT("en"), "en", other);
  expect(said).toHaveLength(Object.keys(other).length - 3);
  expect(said.join("\n")).not.toMatch(/undefined|\b[a-z]+\.[a-zA-Z]+/);
  expect(said).toEqual(
    expect.arrayContaining([
      "Evening reading: Every evening (08:00 PM – 06:00 AM)",
      "Sort by: Title, A to Z",
      "Columns: + My rating − Authors, Series, Series no., Cycle, Cycle no., First published, Formats",
    ]),
  );
});
