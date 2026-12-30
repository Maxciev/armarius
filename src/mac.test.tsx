// @vitest-environment jsdom
// What a Mac shows and does otherwise (session 71 of the audit): ⌘ where Windows says Ctrl, in the
// list of the shortcuts, the palette and every sentence of the seventeen languages; the menu at the
// top of its screen. And Windows as it was, held beside it: each thing is looked at on both.
import "./testing/window";
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import i18n from "./i18n";
import en from "./locales/en.json";
import App from "./App";
import "./testing/pages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import { Shortcuts } from "./components/Shortcuts";
import { chord } from "./keys";
import { macWords, onMac, wheelZooms } from "./mac";
import { macMenus } from "./macMenu";
import { LANGUAGES } from "./languages";

const MAC = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)";
const WINDOWS = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36 Edg/143.0.0.0";
const LINUX = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15";

/** The window on that system: what it says of itself, and its words as `i18n.ts` gives them there. */
function system(agent: string) {
  vi.spyOn(navigator, "userAgent", "get").mockReturnValue(agent);
  i18n.addResourceBundle("en", "translation", onMac() ? macWords(en) : en, true, true);
}

afterEach(() => {
  vi.restoreAllMocks();
  i18n.addResourceBundle("en", "translation", en, true, true);
  takeInstalled();
});

/** The list of shortcuts as it is read: each line's keys, then what they do. */
function listed(): string[] {
  const { container, unmount } = render(<Shortcuts />);
  const lines = [...container.querySelectorAll("dl > div")].map((line) => `${line.querySelector("dt")!.textContent}: ${line.querySelector("dd")!.textContent}`);
  lines.push(container.querySelector("p")!.textContent!);
  unmount();
  return lines;
}

describe("the shortcuts, as they are shown", () => {
  it("say Ctrl on Windows and on Linux, as before", () => {
    for (const agent of [WINDOWS, LINUX]) {
      system(agent);
      expect(listed()).toEqual([
        "Ctrl + K: Every page and every action, by name",
        "?: Show this list",
        "Ctrl + F / /: Search",
        "Ctrl + Shift + F: Search in the text of the books",
        "Alt + ←: Back",
        "Alt + →: Forward",
        "Esc: Close, or select no book",
        "Ctrl + Z: Undo the last change",
        "Ctrl + Shift + Z: Redo what was undone",
        "← → ↑ ↓: From one book to the next",
        "Enter: Open the book",
        "Space: Select the book, or deselect it",
        "Shift + ← → ↑ ↓: Select a range of books",
        "Ctrl + A: Select every book shown",
        "Shift + F10: The book’s menu",
        "E: Edit the selected books",
        "Delete: Remove from the library (asked first)",
        "← →: The page on that side",
        "↓ / Space: Next page",
        "↑ / Shift + Space: Previous page",
        "Ctrl + F: Search in the book",
        "Ctrl + Shift + U: Read aloud",
        "Ctrl + 0: The whole page again (comic, PDF)",
        "F11: Full screen",
        "Ctrl + W: Close the book",
        "Alt + ←: Leave the book open and go back to the page it was opened from",
        en.shortcuts.mouse,
      ]);
      expect(en.shortcuts.mouse).toContain("Ctrl and a click");
      expect([chord(i18n.t, "ctrl", "F"), chord(i18n.t, "Alt", "←")]).toEqual(["Ctrl+F", "Alt+←"]);
      expect(i18n.t("settings.design.coversHint", { defaultValue: "" }) + JSON.stringify(i18n.getResourceBundle("en", "translation"))).not.toContain("⌘");
    }
  });

  it("say ⌘ on a Mac, and nothing a Mac does not have", () => {
    system(MAC);
    const lines = listed();
    expect(lines).toContain("⌘ + K: Every page and every action, by name");
    expect(lines).toContain("⌥ + ←: Back");
    expect(lines).toContain("⌘ + Shift + Z: Redo what was undone");
    expect(lines).toContain("⌘ + W: Close the book");
    expect(lines).toContain("⌘ + A: Select every book shown");
    expect(lines).toContain("⌫: Remove from the library (asked first)");
    expect(lines[lines.length - 1]).toContain("⌘ and a click selects a book");
    expect(lines.join("\n")).not.toMatch(/Ctrl|Alt|F10/);
    expect([chord(i18n.t, "ctrl", "F"), chord(i18n.t, "Alt", "←")]).toEqual(["⌘F", "⌥←"]);
  });

  it("say it in the seventeen languages: no sentence keeps a Ctrl on a Mac", () => {
    const folder = join(__dirname, "locales");
    const files = readdirSync(folder).filter((f) => f.endsWith(".json"));
    expect(files).toHaveLength(LANGUAGES.length);
    for (const file of files) {
      const words = JSON.parse(readFileSync(join(folder, file), "utf8")) as typeof en;
      expect(JSON.stringify(words), file).toMatch(/Ctrl|Strg/);
      const mac = macWords(words);
      expect(JSON.stringify(mac), file).not.toMatch(/ctrl"?:? ?\+|Ctrl|Strg/);
      expect(mac.shortcuts.keys.ctrl, file).toBe("⌘");
      // nothing else is touched: the same words, the same names
      expect(JSON.stringify(mac).replace(/⌘/g, ""), file).toBe(JSON.stringify(words).replace(/(?:Ctrl|Strg)\+(?=[A-Z]\b)|Ctrl|Strg/g, ""));
    }
    expect(macWords("Gestoppt. Strg+Z macht es rückgängig.")).toBe("Gestoppt. ⌘Z macht es rückgängig.");
    expect(macWords("멈췄습니다. Ctrl+Z로 되돌립니다. Ctrl+클릭")).toBe("멈췄습니다. ⌘Z로 되돌립니다. ⌘+클릭");
  });
});

/** The window open on 24 books. */
async function open() {
  const backend = new Backend(madeUpBooks(24));
  backend.answer("plugin:app|version", () => "1.2.3");
  backend.install();
  const drawn = render(<App />);
  await screen.findByText(/^\d+ books · /);
  return { backend, user: userEvent.setup(), ...drawn };
}

describe("the keys that differ", () => {
  it("the wheel makes larger with Ctrl everywhere, with ⌘ on a Mac alone", () => {
    const wheel = (held: WheelEventInit) => wheelZooms(new WheelEvent("wheel", held));
    system(WINDOWS);
    expect([wheel({ ctrlKey: true }), wheel({ metaKey: true }), wheel({})]).toEqual([true, false, false]);
    system(MAC);
    expect([wheel({ ctrlKey: true }), wheel({ metaKey: true }), wheel({})]).toEqual([true, true, false]);
  });

  it("⌫ asks to remove the book on a Mac, and does nothing on Windows", async () => {
    for (const [agent, asks] of [
      [WINDOWS, false],
      [MAC, true],
    ] as const) {
      system(agent);
      const { container, unmount } = await open();
      const card = container.querySelector<HTMLElement>(".book-card")!;
      act(() => card.focus());
      fireEvent.keyDown(card, { key: "Backspace" });
      if (asks) await screen.findByRole("dialog");
      else {
        await act(() => new Promise((done) => setTimeout(done, 50)));
        expect(screen.queryByRole("dialog")).toBeNull();
      }
      unmount();
    }
  });

  it("a click with Ctrl chooses a book on Windows; on a Mac it is the menu's, and ⌘ chooses", async () => {
    system(WINDOWS);
    const windows = await open();
    fireEvent.click(windows.container.querySelector(".book-card")!, { ctrlKey: true });
    await waitFor(() => expect(windows.container.querySelectorAll("[data-chosen]")).toHaveLength(1));
    windows.unmount();
    system(MAC);
    const mac = await open();
    fireEvent.click(mac.container.querySelector(".book-card")!, { ctrlKey: true });
    expect(mac.container.querySelectorAll("[data-chosen]")).toHaveLength(0);
    fireEvent.click(mac.container.querySelector(".book-card")!, { metaKey: true });
    await waitFor(() => expect(mac.container.querySelectorAll("[data-chosen]")).toHaveLength(1));
  });
});

describe("the menu at the top of a Mac's screen", () => {
  const texts = (menu: ReturnType<typeof macMenus>[number]) => menu.entries.map((e) => ("text" in e ? e.text : "—"));

  it("has About, Settings… and Quit under Armarius's name, and Edit", () => {
    const [own, edit, ...others] = macMenus(i18n.t, "1.2.3");
    expect([own.name, ...texts(own)]).toEqual(["Armarius", "About Armarius", "—", "Settings…", "—", "Services", "—", "Hide Armarius", "Hide Others", "Show All", "—", "Quit Armarius"]);
    expect([edit.name, ...texts(edit)]).toEqual(["Edit", "Undo", "Redo", "—", "Cut", "Copy", "Paste", "Select All"]);
    expect(others.map((menu) => menu.name)).toEqual(["View", "Window"]);
  });

  it("is put on a Mac, and Settings… opens Settings; nothing is asked for on Windows", async () => {
    let number = 0;
    const made: { text?: string; accelerator?: string; handler?: { onmessage: (id: string) => void } }[] = [];
    const drawn = async (agent: string) => {
      system(agent);
      const backend = new Backend(madeUpBooks(24));
      backend.answer("plugin:app|version", () => "1.2.3");
      backend.answer("plugin:menu|new", (args) => {
        const { options, handler } = args as { options?: { text?: string; accelerator?: string }; handler?: { onmessage: (id: string) => void } };
        made.push({ ...options, handler });
        return [++number, `menu-${number}`];
      });
      backend.answer("plugin:menu|set_as_app_menu", () => null);
      backend.answer("plugin:menu|set_as_windows_menu_for_nsapp", () => null);
      backend.install();
      const { unmount } = render(<App />);
      await screen.findByText(/^\d+ books · /);
      return { backend, unmount };
    };
    const windows = await drawn(WINDOWS);
    await act(() => new Promise((done) => setTimeout(done, 100)));
    expect(windows.backend.calls.filter((call) => call.cmd.startsWith("plugin:menu"))).toEqual([]);
    windows.unmount();

    const mac = await drawn(MAC);
    await waitFor(() => expect(mac.backend.asked("plugin:menu|set_as_app_menu")).toHaveLength(1));
    const settings = made.find((one) => one.text === "Settings…")!;
    expect(settings.accelerator).toBe("Cmd+,");
    act(() => settings.handler!.onmessage("settings"));
    await screen.findByRole("heading", { level: 1, name: "Settings" });
  });
});
