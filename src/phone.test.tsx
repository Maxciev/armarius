// @vitest-environment jsdom
// The window on a phone (session EV5): it knows that it is on one, and shows nothing of what a
// phone does not have. The commands left out of a phone are read in `lib.rs` itself, so that one
// left out later is looked for here too.
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import { AGENTS, onAgent } from "./testing/phone";
import { onPhone } from "./phone";

let back = () => {};
afterEach(() => {
  back();
  back = () => {};
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

/** The commands a phone does not have: those under `#[cfg(desktop)]` in the list of `lib.rs`. */
const LEFT_OUT = (() => {
  const lib = readFileSync(resolve("src-tauri/src/lib.rs"), "utf8");
  const list = lib.slice(lib.indexOf(".invoke_handler(faults::guarded(tauri::generate_handler!["));
  return [...list.slice(0, list.indexOf("])")).matchAll(/#\[cfg\(desktop\)\]\s*([\w:]+)/g)].map(([, name]) => name.split("::").pop()!);
})();

describe("what the window is on", () => {
  it("is a phone or a tablet by what the web view says; an iPad says it is a Mac, and has fingers", () => {
    expect(onPhone(AGENTS.android, 5)).toBe(true);
    expect(onPhone(AGENTS.iPhone, 5)).toBe(true);
    expect(onPhone(AGENTS.mac, 5)).toBe(true);
    expect(onPhone(AGENTS.mac, 0)).toBe(false);
    // (a computer's screen that is touched is no phone)
    expect(onPhone(AGENTS.windows, 10)).toBe(false);
    expect(onPhone(AGENTS.linux, 10)).toBe(false);
  });
});

async function open() {
  const backend = new Backend(madeUpBooks(12));
  backend.install();
  const user = userEvent.setup();
  const { container } = render(<App />);
  await screen.findByText(/^\d+ books · /);
  return { backend, user, container, nav: screen.getByRole("navigation", { name: "Main navigation" }) };
}

const PAGES = ["Home", "Series", "Authors", "Tags", "In the text", "My reading", "Shelves", "Missing books", "To organize", "Settings"];

describe("on a phone", () => {
  it("no page asks for a command a phone does not have, nor does a book's page or its menu", async () => {
    // (the list was found: 39 of them when it was written)
    expect(LEFT_OUT.length).toBeGreaterThan(30);
    expect(LEFT_OUT).toEqual(expect.arrayContaining(["devices", "enhance_queue", "connector_state", "served_state", "library_adopt"]));
    back = onAgent(AGENTS.android);
    const { backend, user, nav, container } = await open();
    expect(document.documentElement.hasAttribute("data-phone")).toBe(true);
    for (const page of PAGES) {
      await user.click(within(nav).getByRole("button", { name: new RegExp(`^${page}`) }));
      await act(async () => {});
    }
    const parts = [...container.querySelectorAll<HTMLElement>(".settings-parts button")];
    expect(parts.map((part) => part.textContent)).toEqual(["Look", "My library", "E-readers", "People", "Sources", "Language and opening", "About"]);
    for (const part of parts) {
      await user.click(part);
      await act(async () => {});
    }
    // (its shop updates it; no folder of a phone is opened)
    expect(screen.queryByRole("button", { name: "Check for updates" })).toBeNull();

    await user.click(within(nav).getByRole("button", { name: /^Library/ }));
    const card = await waitFor(() => container.querySelector<HTMLElement>(".book-card")!);
    await act(async () => void fireEvent.contextMenu(card));
    const menu = await screen.findByRole("menu");
    expect(within(menu).queryByText("Sharpen this cover")).toBeNull();
    expect(within(menu).queryByText(/folder/)).toBeNull();
    await user.keyboard("{Escape}");
    await user.click(card);
    await screen.findByRole("button", { name: "Back" });
    await act(async () => {});
    expect(within(nav).queryByRole("button", { name: /^E-reader/ })).toBeNull();
    const asked = new Set(backend.calls.map((call) => call.cmd));
    expect(LEFT_OUT.filter((cmd) => asked.has(cmd))).toEqual([]);
  });

  it("once a book is chosen, a tap chooses the others, as no key can be held", async () => {
    back = onAgent(AGENTS.android);
    const { user, container } = await open();
    const card = (n: number) => container.querySelectorAll<HTMLElement>(".book-card")[n];
    await act(async () => void fireEvent.contextMenu(card(0)));
    await user.click(await screen.findByRole("menuitem", { name: /^Select this book/ }));
    await user.click(card(1));
    expect(container.querySelectorAll(".book-card[data-chosen]")).toHaveLength(2);
    expect(container.querySelector(".book-layer")).toBeNull();
    // and tapped again, they are let go of; none left, a tap opens
    await user.click(card(1));
    await user.click(card(0));
    expect(container.querySelectorAll(".book-card[data-chosen]")).toHaveLength(0);
    await user.click(card(0));
    await screen.findByRole("button", { name: "Back" });
  });
});

describe("on a computer", () => {
  it("nothing is left out: the e-reader, every part of Settings, the book's folder", async () => {
    back = onAgent(AGENTS.windows);
    const { user, nav, container } = await open();
    expect(document.documentElement.hasAttribute("data-phone")).toBe(false);
    expect(document.documentElement.hasAttribute("data-finger")).toBe(false);
    expect(within(nav).getByRole("button", { name: /^E-reader/ })).toBeTruthy();
    const card = container.querySelector<HTMLElement>(".book-card")!;
    await act(async () => void fireEvent.contextMenu(card));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getByText("Sharpen this cover")).toBeTruthy();
    expect(within(menu).getByText("Show the book’s folder")).toBeTruthy();
    await user.keyboard("{Escape}");
    await user.click(within(nav).getByRole("button", { name: /^Settings/ }));
    expect(container.querySelectorAll(".settings-parts button")).toHaveLength(9);
  });
});
