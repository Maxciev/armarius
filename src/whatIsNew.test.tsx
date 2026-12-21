// @vitest-environment jsdom
// "What is new" (session 64 of the audit): the first start after an update shows the version's
// lines once, where the messages are, and never at a first installation; they are read again in
// Settings › About. A data folder left by 0.9.0 is a library and no version written as seen:
// 0.9.0 wrote none.
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import i18n from "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, takeInstalled } from "./testing/backend";
import { compareVersions, isUpdate, linesFor, SEEN_KEY, type Notes } from "./whatIsNew";
import notes from "./whatIsNew.json";

afterEach(async () => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
  localStorage.clear();
  await i18n.changeLanguage("en");
});

const VERSION = "0.9.0";
const FIRST_LINE = (notes as Notes)[VERSION].en[0];

/** Armarius started at `version`, on a library (`library`: false, a computer that never had one). */
async function start(version: string, library = true) {
  const backend = new Backend();
  backend.answer("app_info", () => ({ version, updates: false }));
  if (!library) backend.answer("get_library", () => null);
  backend.install();
  const drawn = render(<App />);
  // (the version and the library asked and answered: the start has decided)
  await waitFor(() => {
    expect(backend.asked("app_info")).toHaveLength(1);
    expect(backend.asked("get_library")).toHaveLength(1);
    expect(localStorage.getItem(SEEN_KEY)).toBe(version);
  });
  return { backend, ...drawn };
}

function card(): HTMLElement | null {
  return screen.queryByRole("region", { name: `What is new in Armarius ${VERSION}` });
}

describe("What is new", () => {
  it("shows the lines once after an update from 0.9.0, then not at the next start", async () => {
    const first = await start(VERSION);
    const shown = await screen.findByRole("region", { name: `What is new in Armarius ${VERSION}` });
    const lines = within(shown).getAllByRole("listitem");
    expect(lines.map((li) => li.textContent)).toEqual((notes as Notes)[VERSION].en);
    expect(lines.length).toBeGreaterThanOrEqual(3);
    expect(lines.length).toBeLessThanOrEqual(8);
    // in the messages' place, at the bottom of the page
    expect(shown.closest(".said-place")).not.toBeNull();
    first.unmount();

    await start(VERSION);
    // (the notes are read once the start decided: give them the time to come, had they to)
    await new Promise((settled) => setTimeout(settled, 50));
    expect(card()).toBeNull();
  });

  it("is closed by its cross, and stays closed", async () => {
    const user = userEvent.setup();
    await start(VERSION);
    const shown = await screen.findByRole("region", { name: `What is new in Armarius ${VERSION}` });
    await user.click(within(shown).getByRole("button", { name: "Close" }));
    expect(card()).toBeNull();
  });

  it("shows nothing at a first installation, nor once a library is chosen", async () => {
    const first = await start(VERSION, false);
    await new Promise((settled) => setTimeout(settled, 50));
    expect(card()).toBeNull();
    first.unmount();
    await start(VERSION);
    await new Promise((settled) => setTimeout(settled, 50));
    expect(card()).toBeNull();
  });

  it("shows the lines of the version come after the one seen last", async () => {
    localStorage.setItem(SEEN_KEY, "0.8.0");
    await start(VERSION);
    expect(await screen.findByText(FIRST_LINE)).toBeTruthy();
  });

  it("reads them again in Settings › About", async () => {
    localStorage.setItem(SEEN_KEY, VERSION);
    const user = userEvent.setup();
    await start(VERSION);
    await user.click(within(screen.getByRole("navigation", { name: "Main navigation" })).getByRole("button", { name: /^Settings\b/ }));
    // (the page is read when it is first asked for: over a second on a slow computer)
    const parts = await screen.findByRole("navigation", { name: "Settings" }, { timeout: 4000 });
    await user.click(within(parts).getByRole("button", { name: "About" }));
    const again = await screen.findByRole("button", { name: `What is new in version ${VERSION}` });
    expect(again.getAttribute("aria-expanded")).toBe("false");
    expect(screen.queryByText(FIRST_LINE)).toBeNull();
    await user.click(again);
    expect(again.getAttribute("aria-expanded")).toBe("true");
    expect(screen.getByText(FIRST_LINE)).toBeTruthy();
  });

  it("shows French lines in French, the English ones in a language that has none yet", async () => {
    await i18n.changeLanguage("fr");
    await start(VERSION);
    expect(await screen.findByText((notes as Notes)[VERSION].fr[0])).toBeTruthy();
  });
});

describe("What is new, its rules", () => {
  it("knows an update from a first start", () => {
    expect(isUpdate(null, "0.9.1", true)).toBe(true);
    expect(isUpdate(null, "0.9.1", false)).toBe(false);
    expect(isUpdate("0.9.0", "0.9.1", false)).toBe(true);
    expect(isUpdate("0.9.1", "0.9.1", true)).toBe(false);
    // an older version started again says nothing
    expect(isUpdate("0.9.2", "0.9.1", true)).toBe(false);
  });

  it("orders versions by their numbers", () => {
    expect(compareVersions("0.9.10", "0.9.9")).toBe(1);
    expect(compareVersions("1.0.0", "0.9.9")).toBe(1);
    expect(compareVersions("0.9.0", "0.9.0")).toBe(0);
  });

  it("takes a language's own lines, else the English ones", () => {
    const some: Notes = { "1.0.0": { en: ["One", "Two", "Three"], fr: ["Un", "Deux", "Trois"] } };
    expect(linesFor(some, "1.0.0", "fr")).toEqual(["Un", "Deux", "Trois"]);
    expect(linesFor(some, "1.0.0", "de")).toEqual(["One", "Two", "Three"]);
    expect(linesFor(some, "1.0.0", "pt-BR")).toEqual(["One", "Two", "Three"]);
    expect(linesFor(some, "0.1.0", "en")).toBeNull();
  });

  it("holds, for each version, three to eight English lines, and as many in each other language", () => {
    for (const [version, byLanguage] of Object.entries(notes as Notes)) {
      expect(version).toMatch(/^\d+\.\d+\.\d+$/);
      expect(byLanguage.en.length).toBeGreaterThanOrEqual(3);
      expect(byLanguage.en.length).toBeLessThanOrEqual(8);
      for (const lines of Object.values(byLanguage)) {
        expect(lines).toHaveLength(byLanguage.en.length);
        for (const line of lines) expect(line.trim()).toBe(line);
      }
    }
  });
});
