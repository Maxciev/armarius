// @vitest-environment jsdom
// The reader's dictionary (session RD5 of the audit), on the stand-in of the engine and a made-up
// dictionary (`dictionaryLocally.ts`): nobody is asked. What Wiktionary's pages say, and that
// nothing is asked while the setting is off, is tested in the Rust (`dictionary.rs`,
// `commands/reader.rs`).
//
// - "Define" is offered for one to three words, whether or not the program keeps notes.
// - Its panel shows the meanings and the page they come from; a word nobody knows, a source that
//   does not answer (asked again), and the way to the setting while it is off.
// - It closes by Escape, the cross and another page; the focus goes back to the page.
// - Settings › Sources turns it on and off.
import "./testing/window";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { openUrl } from "@tauri-apps/plugin-opener";
import "./i18n";
import App from "./App";
import { BookReader } from "./components/BookReader";
import "./testing/pages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import { layPage, resetEngine, viewOf } from "./testing/foliate";
import { canBeDefined, languageOf, whereTheDictionaryIsSet } from "./reader/wordAsked";
import { DEFAULT_LOOK } from "./reading";

vi.mock("./vendor/foliate-js/view.js", async () => (await import("./testing/foliate")).engineModule);
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn(async () => {}), openPath: vi.fn(async () => {}), revealItemInDir: vi.fn(async () => {}) }));

beforeEach(resetEngine);
afterEach(() => {
  takeInstalled();
  vi.clearAllMocks();
});

const PAGE = `<p>Lamp by the window, and nobody to light it.</p><p lang="la">lux aeterna</p><p>zzz</p>`;

/** Book 003 open in the reader, the notes unknown to the program. */
async function reading({ on = true, format = "EPUB" } = {}) {
  const backend = new Backend();
  backend.dictionary.on = on;
  backend.notes.on = false;
  backend.answer("book_file", () => new ArrayBuffer(8));
  backend.install();
  const nothing = () => {};
  const { container } = render(
    <BookReader
      {...{ book: { ...madeUpBooks()[2], languages: ["en"] }, format, place: null, start: null, look: DEFAULT_LOOK, wide: false, shown: true }}
      onArrived={nothing}
      onLook={nothing}
      onPlace={nothing}
      onBookChanged={nothing}
      onWide={nothing}
      onClose={nothing}
    />,
  );
  await screen.findByRole("button", { name: "Next page" });
  const view = viewOf(container);
  const doc = layPage(view, PAGE);
  /** Selects the first letters of a paragraph, as the mouse does. */
  const select = async (paragraph: number, letters: number) => {
    const text = doc.querySelectorAll("p")[paragraph].firstChild!;
    const { Range } = doc.defaultView as unknown as typeof globalThis;
    Range.prototype.getClientRects = () => [{ left: 40, top: 300, right: 240, bottom: 320 }] as unknown as DOMRectList;
    doc.dispatchEvent(new Event("pointerdown"));
    await act(async () => {
      doc.getSelection()!.setBaseAndExtent(text, 0, text, letters);
      doc.dispatchEvent(new Event("selectionchange"));
      doc.dispatchEvent(new Event("pointerup"));
    });
  };
  const user = userEvent.setup();
  const define = async (paragraph: number, letters: number) => {
    await select(paragraph, letters);
    await user.click(await screen.findByRole("button", { name: "Define" }));
    return screen.findByRole("dialog", { name: "Meaning" });
  };
  return { backend, user, container, view, doc, select, define };
}

const panel = () => screen.queryByRole("dialog", { name: "Meaning" });
const settled = () => act(() => new Promise((done) => setTimeout(done, 400)));

describe("“Define”", () => {
  it("shows the meanings of the word selected, and the page they come from", async () => {
    const { backend, user, define } = await reading();
    const shown = await define(0, 4);
    await within(shown).findByText(/gives light to a room/);
    expect(backend.asked("define")).toEqual([{ word: "Lamp", language: "en" }]);
    expect(
      within(shown)
        .getAllByRole("heading")
        .map((heading) => heading.textContent),
    ).toEqual(["lampNoun", "lampVerb"]);
    expect(within(shown).getAllByRole("listitem")).toHaveLength(5);
    expect(within(shown).getByText("CC BY-SA 4.0")).toBeTruthy();
    // both parts are of one page: one link
    await user.click(within(shown).getByRole("button", { name: "en.wiktionary.org: lamp" }));
    expect(openUrl).toHaveBeenCalledExactlyOnceWith("https://en.wiktionary.org/wiki/lamp");
  });

  it("asks in the language the page gives those words", async () => {
    const { backend, define } = await reading();
    await define(1, 3);
    await waitFor(() => expect(backend.asked("define")).toEqual([{ word: "lux", language: "la" }]));
  });

  it("is offered for one to three words, and a longer passage shows no empty bar", async () => {
    const { select, backend } = await reading();
    await select(0, 11);
    expect(await screen.findByRole("button", { name: "Define" })).toBeTruthy();
    await select(0, 30);
    await settled();
    expect(screen.queryByRole("button", { name: "Define" })).toBeNull();
    expect(screen.queryByRole("toolbar", { name: /Lamp by/ })).toBeNull();
    expect(backend.asked("define")).toEqual([]);
  });

  it("says that a word is not known", async () => {
    const { define } = await reading();
    const shown = await define(2, 3);
    expect(await within(shown).findByText("Wiktionary does not know this word.")).toBeTruthy();
    expect(within(shown).queryByRole("button", { name: "Ask again" })).toBeNull();
  });

  it("says that the source did not answer, and asks again", async () => {
    const { backend, user, define } = await reading();
    let silent = true;
    backend.answer("define", () => {
      if (silent) throw { code: "network", detail: "Wiktionary: timed out" };
      return backend.dictionary.define("lamp", "en");
    });
    const shown = await define(0, 4);
    expect(await within(shown).findByText("Network error: Wiktionary: timed out")).toBeTruthy();
    silent = false;
    await user.click(within(shown).getByRole("button", { name: "Ask again" }));
    expect(await within(shown).findByText(/gives light to a room/)).toBeTruthy();
    expect(within(shown).queryByRole("button", { name: "Ask again" })).toBeNull();
  });

  it("while it is off, says so and leads to its setting", async () => {
    const { backend, user, define } = await reading({ on: false });
    const go = vi.fn();
    whereTheDictionaryIsSet(go);
    const shown = await define(0, 4);
    expect(await within(shown).findByText(/The dictionary is off/)).toBeTruthy();
    await user.click(within(shown).getByRole("button", { name: "Settings › Sources" }));
    expect(go).toHaveBeenCalledOnce();
    expect(backend.dictionary.asked).toEqual([]);
  });

  it("closes by Escape, by the cross and when the page is turned", async () => {
    const { user, view, define } = await reading();
    await define(0, 4);
    await user.keyboard("{Escape}");
    expect(panel()).toBeNull();
    const shown = await define(0, 4);
    await user.click(within(shown).getByRole("button", { name: "Close" }));
    expect(panel()).toBeNull();
    await define(0, 4);
    await act(async () => void view.dispatchEvent(new CustomEvent("relocate", { detail: { fraction: 0.7, cfi: "epubcfi(/6/70)" } })));
    expect(panel()).toBeNull();
  });
});

describe("what can be defined", () => {
  it("is one to three words", () => {
    for (const text of ["lamp", "l’ampoule", "pomme de terre", "本", "赤い"]) expect(canBeDefined(text), text).toBe(true);
    for (const text of ["", "…", "1984", "one two three four", "吾輩は猫である。名前はまだ無い。", "a".repeat(90)]) expect(canBeDefined(text), text).toBe(false);
  });

  it("is asked in the language of the words, else the book's, else the page's, else the window's", () => {
    const at = (html: string, own = "") => {
      const doc = new DOMParser().parseFromString(`<html${own && ` lang="${own}"`}><body>${html}</body></html>`, "text/html");
      const range = doc.createRange();
      range.selectNodeContents(doc.querySelector("b")!.firstChild!);
      return { doc, range };
    };
    const book = (...languages: string[]) => ({ ...madeUpBooks()[2], languages });
    expect(languageOf(at('<p lang="la"><b>lux</b></p>', "en"), book("fr"), "de")).toBe("la");
    expect(languageOf(at("<p><b>lux</b></p>", "en"), book("fr"), "de")).toMatch(/^fr/);
    expect(languageOf(at("<p><b>書</b></p>", "zh-Hant"), book("zh"), "de")).toBe("zh-Hant");
    expect(languageOf(at("<p><b>lux</b></p>", "en-GB"), book(), "de")).toBe("en-GB");
    expect(languageOf(at("<p><b>lux</b></p>"), book(), "de")).toBe("de");
  });
});

describe("Settings › Sources", () => {
  it("turns the dictionary on and off; it is off as it comes", async () => {
    const backend = new Backend();
    backend.install();
    const user = userEvent.setup();
    render(<App />);
    await user.click(await screen.findByRole("button", { name: "Settings" }));
    await user.click(await screen.findByRole("button", { name: "Sources" }));
    const box = await screen.findByRole<HTMLInputElement>("checkbox", { name: "Look up words in Wiktionary" });
    expect(box.checked).toBe(false);
    await user.click(box);
    await waitFor(() => expect(box.checked).toBe(true));
    await user.click(box);
    await waitFor(() => expect(box.checked).toBe(false));
    expect(backend.asked("set_dictionary")).toEqual([{ on: true }, { on: false }]);
  });
});
