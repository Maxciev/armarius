// @vitest-environment jsdom
// "You might like" (docs/CONNECTOR.md), at the foot of "Missing books": its three states, the
// request copied, the books an assistant proposed, where to buy one, and taking them out. No
// assistant is there: Tauri is stood in for.
import "./testing/window";
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, takeInstalled } from "./testing/backend";
import { CONNECTOR_OFF } from "./connector";
import { discoverPrompt } from "./discover";
import { LANGUAGES } from "./languages";
import { errorMessage } from "./library";
import { saidNow } from "./messages";
import type { ConnectorSettings, ReleaseStore, Suggestion } from "./types";

afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

const ON: ConnectorSettings = { on: true, areas: { ...CONNECTOR_OFF.areas, discover: true } };
const CLAUDE = { name: "Claude Desktop", version: "1.9.2", since: 0 };
const WAR: Suggestion = {
  id: "s1",
  title: "The Lightkeepers’ War",
  authors: ["Maren Oduya"],
  series: "Lower Estuary",
  seriesIndex: 2,
  language: "fre",
  published: 2014,
  publisher: "Tor Books",
  isbn: "9780000000001",
  reason: "The same estuary, a century earlier. <b>https://somewhere.example</b>",
  because: [
    { id: 3, title: "Book 003" },
    { id: 5, title: "Book 005" },
  ],
  by: "Claude Desktop",
  at: 0,
  source: "Open Library",
};
const ALONE: Suggestion = { id: "s2", title: "A Winter Without Tides", authors: ["Ines Corbeau"], reason: "Short.", because: [], by: "", at: 0, source: "ISFDB" };

function backendWith({ connector = ON, hosts = [CLAUDE], suggestions = [WAR, ALONE], checking = 0 } = {}) {
  const backend = new Backend();
  backend.connector = connector;
  backend.connected = { hosts, calls: [] };
  backend.discovered = { checking, suggestions };
  return backend;
}

async function open(backend: Backend) {
  backend.install();
  const user = userEvent.setup();
  render(<App />);
  await screen.findByText(/^\d+ books · /);
  await user.click(within(screen.getByRole("navigation", { name: "Main navigation" })).getByRole("button", { name: /^Missing books\b/ }));
  const box = await screen.findByRole("region", { name: "You might like" });
  return { user, box };
}

const row = async (box: HTMLElement, title: string) => (await within(box).findByText(title)).closest("li")!;
const titles = (box: HTMLElement) => [...box.querySelectorAll(".volume-title")].map((title) => title.textContent);

describe("the box “You might like”", () => {
  it.each([
    ["the connector", CONNECTOR_OFF],
    ["its area", { ...CONNECTOR_OFF, on: true }],
  ])("with %s off, says what it is and leads to Settings; the books proposed stay", async (_, connector) => {
    const { user, box } = await open(backendWith({ connector }));
    expect(await within(box).findByText(/It is off\. To use it, let an assistant work with Armarius, then turn on “Propose books to read”/)).toBeTruthy();
    expect(within(box).queryByRole("button", { name: "Copy the request" })).toBeNull();
    await row(box, WAR.title);
    await user.click(within(box).getByRole("button", { name: "Settings › Assistant" }));
    expect(await screen.findByRole("region", { name: "Assistant" })).toBeTruthy();
  });

  it("on and nobody connected, says how to connect one; the books proposed stay", async () => {
    const { box } = await open(backendWith({ hosts: [] }));
    expect(await within(box).findByText(/No assistant is connected\. The settings explain how/)).toBeTruthy();
    expect(within(box).getByRole("button", { name: "Settings › Assistant" })).toBeTruthy();
    expect(within(box).queryByRole("button", { name: "Copy the request" })).toBeNull();
    await row(box, WAR.title);
  });

  it("with an assistant connected, copies the request, whether or not the watch checked anything", async () => {
    const { user, box } = await open(backendWith({ suggestions: [] }));
    const copied = vi.spyOn(navigator.clipboard, "writeText");
    await user.click(await within(box).findByRole("button", { name: "Copy the request" }));
    expect(copied).toHaveBeenCalledWith(discoverPrompt("en"));
    expect(await within(box).findByRole("button", { name: "Request copied" })).toBeTruthy();
    expect(within(box).queryByRole("button", { name: "Settings › Assistant" })).toBeNull();
    expect(within(box).queryByRole("button", { name: "Forget these" })).toBeNull();
  });

  it("draws a book with its facts, the assistant’s reason as text, and the library’s books it comes from", async () => {
    const { user, box } = await open(backendWith());
    const war = await row(box, WAR.title);
    expect(war.textContent).toContain("Maren Oduya · Lower Estuary 2 · 2014 · Tor Books");
    expect(war.textContent).toContain(WAR.reason);
    expect(war.querySelector("b, a")).toBeNull();
    expect(war.textContent).toContain("Proposed by Claude Desktop · Found on Open Library");
    expect(war.textContent).toContain("Because you have: Book 003 · Book 005");
    const alone = await row(box, ALONE.title);
    expect(alone.textContent).toContain("Proposed by your assistant · Found on ISFDB");
    expect(alone.textContent).not.toContain("Because you have");
    await user.click(within(war).getByRole("button", { name: "Book 005" }));
    await waitFor(() => expect(document.querySelector(".book-page h1")?.textContent).toContain("Book 005"));
  });

  it("asks the shops by the book’s own authors, language and publisher, and nothing of a series", async () => {
    const backend = backendWith().answer("apple_offer", () => null);
    const { user, box } = await open(backend);
    const war = await row(box, WAR.title);
    await user.click(within(war).getByRole("button", { name: "Where to buy" }));
    await waitFor(() => expect(backend.asked("apple_offer")).toEqual(["fr", "us"].map((storefront) => ({ title: WAR.title, authors: ["Maren Oduya"], storefront }))));
    const stores = [...war.querySelectorAll(".store-name")].map((store) => store.textContent);
    // (the language is French; Cultura pays Armarius)
    expect(stores).toEqual(["Cultura", "Kobo", "Fnac", "Leslibraires.fr", "Google Play Books", "Amazon Kindle"]);
    expect(war.textContent).toContain("Tor Books sells its ebooks without DRM");
    expect(war.textContent).toContain("Some links are affiliate links");
  });

  it("“Not for me” takes the book out, says so, and keeps the keyboard in the box", async () => {
    const backend = backendWith();
    const { user, box } = await open(backend);
    await user.click(within(await row(box, WAR.title)).getByRole("button", { name: "Not for me" }));
    await waitFor(() => expect(titles(box)).toEqual([ALONE.title]));
    expect(backend.asked("discover_not_for_me")).toEqual([{ id: "s1" }]);
    expect(saidNow()[0].text).toBe("“The Lightkeepers’ War” will not be proposed again.");
    expect(document.activeElement?.textContent).toBe("You might like");
  });

  it("“Not for me” that fails is said, and the book stays", async () => {
    const backend = backendWith().answer("discover_not_for_me", () => {
      throw { code: "io", detail: "disk full" };
    });
    const { user, box } = await open(backend);
    await user.click(within(await row(box, WAR.title)).getByRole("button", { name: "Not for me" }));
    await waitFor(() => expect(saidNow()[0]?.text).toBe("The list of books proposed could not be changed."));
    expect(titles(box)).toEqual([WAR.title, ALONE.title]);
  });

  it("“Forget these” asks first, then empties the list", async () => {
    const backend = backendWith();
    const { user, box } = await open(backend);
    await row(box, WAR.title);
    await user.click(within(box).getByRole("button", { name: "Forget these" }));
    const dialog = await screen.findByRole("dialog", { name: /Forget all the books proposed here/ });
    expect(backend.asked("discover_forget")).toEqual([]);
    await user.click(within(dialog).getByRole("button", { name: "Forget these" }));
    await waitFor(() => expect(titles(box)).toEqual([]));
    expect(backend.asked("discover_forget")).toEqual([{}]);
  });

  it("is drawn again when the Rust side says the list changed", async () => {
    const backend = backendWith({ suggestions: [], checking: 2 });
    const { box } = await open(backend);
    const checked = await within(box).findByText("Being checked: 2");
    expect(checked.parentElement?.textContent).toBe("Being checked: 2 · This can take some minutes.");
    backend.discovered = { checking: 0, suggestions: [ALONE] };
    await act(() => backend.emit("discover-changed", null));
    await row(box, ALONE.title);
    expect(within(box).queryByText(/Being checked/)).toBeNull();
  });

  it("keeps what is open, and the keyboard, while only the number being checked changes", async () => {
    const backend = backendWith({ checking: 3 }).answer("apple_offer", () => null);
    const { user, box } = await open(backend);
    const war = await row(box, WAR.title);
    await user.click(within(war).getByRole("button", { name: "Where to buy" }));
    await waitFor(() => expect(war.querySelectorAll(".store-name").length).toBe(6));
    const store = war.querySelector(".store-name");
    // (each answer is read anew: other objects, the same book)
    for (const checking of [2, 1]) {
      backend.discovered = { checking, suggestions: [WAR, ALONE] };
      await act(() => backend.emit("discover-changed", null));
      await within(box).findByText(`Being checked: ${checking}`);
    }
    // a book found comes first, above the one that is open
    backend.discovered = { checking: 0, suggestions: [{ ...ALONE, id: "s3", title: "Found Last" }, WAR, ALONE] };
    await act(() => backend.emit("discover-changed", null));
    await row(box, "Found Last");
    expect(war.isConnected && war.querySelector(".store-name") === store).toBe(true);
    expect(document.activeElement).toBe(within(war).getByRole("button", { name: "Close" }));
    expect(backend.asked("apple_offer").length).toBe(2);
  });

  it("offers Apple’s store of the book’s language, then the American one, each with its price", async () => {
    const offers: Record<string, unknown> = {
      fr: { store: "apple", title: WAR.title, url: "https://books.apple.com/fr/book/id1", formattedPrice: "9,99 €" },
      us: { store: "apple", title: WAR.title, url: "https://books.apple.com/us/book/id1", formattedPrice: "$11.99" },
    };
    const backend = backendWith().answer("apple_offer", (args) => offers[String(args?.storefront)]);
    const { user, box } = await open(backend);
    const war = await row(box, WAR.title);
    await user.click(within(war).getByRole("button", { name: "Where to buy" }));
    await waitFor(() => expect(war.textContent).not.toContain("Looking on Apple Books"));
    const apple = [...war.querySelectorAll(".store")].map((store) => store.textContent).filter((text) => text?.includes("Apple"));
    expect(apple).toEqual([expect.stringMatching(/^Apple Books \(FR\).*9,99 €/), expect.stringMatching(/^Apple Books \(US\).*\$11\.99/)]);
  });

  it("offers the American store alone when the other does not have the book, or does not answer", async () => {
    const backend = backendWith().answer("apple_offer", (args) => {
      if (args?.storefront !== "us") throw new Error("no answer");
      return { store: "apple", title: WAR.title, url: "https://books.apple.com/us/book/id1", formattedPrice: null };
    });
    const { user, box } = await open(backend);
    const war = await row(box, WAR.title);
    await user.click(within(war).getByRole("button", { name: "Where to buy" }));
    await waitFor(() => expect(war.textContent).not.toContain("Looking on Apple Books"));
    const names = [...war.querySelectorAll(".store-name")].map((store) => store.textContent);
    expect(names.filter((name) => name?.includes("Apple"))).toEqual(["Apple Books (US)"]);
  });

  it("writes a year before our era whole", async () => {
    const { box } = await open(backendWith({ suggestions: [{ ...ALONE, published: -1200 }] }));
    expect((await row(box, ALONE.title)).textContent).toContain("Ines Corbeau · -1200");
  });

  it("a list that cannot be read is said once", async () => {
    const backend = backendWith().answer("discover_list", () => {
      throw { code: "io", detail: "no" };
    });
    await open(backend);
    await waitFor(() => expect(saidNow().length).toBe(1));
    await act(() => backend.emit("discover-changed", null));
    expect(saidNow().map((said) => said.text)).toEqual(["The books proposed could not be read."]);
  });

  it("shows only the books the page’s search names", async () => {
    const { user, box } = await open(backendWith());
    await row(box, WAR.title);
    await user.type(document.querySelector<HTMLInputElement>(".search input")!, "corbeau");
    await waitFor(() => expect(titles(box)).toEqual([ALONE.title]));
  });
});

describe("the codes a suggestion is refused with", () => {
  it.each(["discoverUnknown", "discoverOwned", "discoverNotForMe", "discoverShown", "connectorBadArgument", "connectorEnough", "connectorTooMany", "connectorAreaOff", "bookNotInLibrary"])(
    "%s has its words",
    (code) => {
      expect(errorMessage({ code, detail: "…" })).not.toContain(code);
    },
  );
});

describe("“Where to buy” of a missing volume", () => {
  it("still asks the library for the authors of its series", async () => {
    const now = Date.now() / 1000;
    const volume = { position: 90, title: "The Old Lantern", date: null, year: 2001, url: null, status: "missing", ownedBookId: null, firstSeen: now, extra: false, publisher: null, isbn: null };
    const backend = backendWith().answer("apple_offer", () => null);
    const series = backend.books.find((book) => book.series)!;
    const unit = {
      key: "k",
      series: series.series!,
      cycle: null,
      status: "ok",
      source: "isfdb",
      sourceName: null,
      sourceUrl: null,
      error: null,
      checkedAt: now,
      firstCheckedAt: now,
      byCycle: false,
      volumes: [volume],
    };
    backend.answer("get_releases", () => ({ lastRun: null, units: { k: unit } }) as unknown as ReleaseStore);
    const { user } = await open(backend);
    const line = (await screen.findByText("The Old Lantern")).closest("li")!;
    await user.click(within(line).getByRole("button", { name: "Where to buy" }));
    await waitFor(() => expect(backend.asked("apple_offer").length).toBeGreaterThan(0));
    const asked = backend.asked("apple_offer")[0] as { title: string; authors: string[] };
    expect(asked.title).toBe("The Old Lantern");
    expect(asked.authors).toContain(series.authors[0]);
  });
});

describe("the request", () => {
  it("names the tools in the order they are called, and the language of the window", () => {
    const text = discoverPrompt("fr");
    const at = ["library_overview", "books_find", "discover_get", "discover_propose", "discover_get again"].map((tool) => text.indexOf(tool));
    expect(at).toEqual([...at].sort((a, b) => a - b));
    expect(at.every((n) => n >= 0)).toBe(true);
    expect([...new Set(text.match(/\b[a-z]+_[a-z_]+\b/g))].sort()).toEqual(["books_find", "discover_get", "discover_propose", "library_overview"]);
    // (the check of a book can take most of a minute: an assistant that does not know it proposes again)
    expect(text).toMatch(/can take minutes.* propose nothing again: call discover_get again/);
    expect(text).toContain("in French, 300 characters at most");
    expect(text).toMatch(/no address, no price and no shop/);
  });

  it("names every language of the window in English", () => {
    for (const { code } of LANGUAGES) expect(discoverPrompt(code)).toMatch(/sentences to me, in [A-Z][A-Za-z() ]+, 300/);
  });
});
