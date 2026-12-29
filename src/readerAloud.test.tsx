// @vitest-environment jsdom
// "Read aloud" (session RD7 of the audit), on the stand-ins of the engine and of the system's voices.
//
// - Its button is there when a voice of this computer speaks the book's language; when none does,
//   "Display" says so. A voice that sends the text elsewhere is not offered.
// - The sentences of the page shown are said in order, each marked; the page turns with the voice;
//   the next chapter is taken up, one with no text passed; at the end of the book it stops.
// - Paused, nothing is said; it goes on at the same sentence. The sentence after, the one before.
// - A page turned by hand is read from.
// - The voice and the speed chosen are kept with the look, and lay no page out again.
// - Closed, or the book left for another tab, everything stops.
import "./testing/window";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import { BookReader } from "./components/BookReader";
import "./testing/pages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import { engine, layPage, resetEngine, viewOf, type FakeView } from "./testing/foliate";
import { installSpeech, speech, voice } from "./testing/voices";
import { DEFAULT_LOOK, readLook, type ReadingLook } from "./reading";
import { saidNow } from "./messages";

vi.mock("./vendor/foliate-js/view.js", async () => (await import("./testing/foliate")).engineModule);

const ARIA = voice("Microsoft Aria - English (United States)", "en-US");
const RYAN = voice("Microsoft Ryan - English (United Kingdom)", "en-GB");
const HORTENSE = voice("Hortense", "fr-FR", { default: true });

let system: ReturnType<typeof installSpeech> | null = null;
beforeEach(resetEngine);
afterEach(() => {
  cleanup();
  system?.remove();
  system = null;
  takeInstalled();
});

/** Two pages of a chapter: the second begins at "Three". */
const CHAPTER = "<p>One is here. Two is there.</p><p>Three is far, very far. Four.</p>";
const marks = { words: "" };

/** A chapter laid out, with what is drawn over it, and what shows of it: from one paragraph's letter to another's. */
function lay(view: FakeView, html: string, index = 0) {
  const doc = layPage(view, html, index);
  const overlayer = { add: (_: string, range: Range) => void (marks.words = range.toString()), remove: () => void (marks.words = "") };
  view.renderer.getContents = () => [{ index, doc, overlayer }];
  return doc;
}
function show(view: FakeView, doc: Document, [from, start]: [number, number], [to, end]: [number, number], reason = "page") {
  const range = doc.createRange();
  const text = (n: number) => doc.querySelectorAll("p")[n].firstChild!;
  range.setStart(text(from), start);
  range.setEnd(text(to), end);
  view.lastLocation = { fraction: 0.5, range };
  view.renderer.dispatchEvent(new CustomEvent("relocate", { detail: { index: 0, reason } }));
}
const firstPage = (view: FakeView, doc: Document) => show(view, doc, [0, 0], [0, 26]);
const secondPage = (view: FakeView, doc: Document) => show(view, doc, [1, 0], [1, 29]);

async function reading({ voices = [ARIA, RYAN], format = "EPUB", languages = ["eng"] }: { voices?: SpeechSynthesisVoice[] | null; format?: string; languages?: string[] } = {}) {
  if (voices) system = installSpeech(voices);
  const backend = new Backend();
  backend.answer("book_file", () => new ArrayBuffer(8));
  backend.install();
  const user = userEvent.setup();
  const nothing = () => {};
  const looks: ReadingLook[] = [];
  const book = { ...madeUpBooks()[2], languages };
  const drawn = (shown: boolean, look: ReadingLook) => (
    <BookReader
      {...{ book, format, place: { format, cfi: "epubcfi(/6/40)", fraction: 0.4 }, start: null, look, wide: false, shown }}
      onLook={(next) => {
        looks.push(next);
        rerender(drawn(shown, next));
      }}
      onArrived={nothing}
      onPlace={nothing}
      onBookChanged={nothing}
      onWide={nothing}
      onClose={nothing}
    />
  );
  const { container, rerender, unmount } = render(drawn(true, DEFAULT_LOOK));
  await screen.findByRole("button", { name: "Next page" });
  const view = viewOf(container);
  Object.assign(view, { book: { sections: [{}, {}, {}, { linear: "no" }] } });
  return { user, view, looks, unmount, leave: () => rerender(drawn(false, DEFAULT_LOOK)) };
}
const strip = () => screen.getByRole("group", { name: "Read aloud" });
const press = (name: string) => fireEvent.click(within(strip()).getByRole("button", { name }));
const moved = () => act(async () => new Promise((done) => setTimeout(done, 0)));
/** Reading from the first page of a chapter of two. */
async function aloud(options?: Parameters<typeof reading>[0]) {
  const opened = await reading(options);
  const doc = lay(opened.view, CHAPTER);
  firstPage(opened.view, doc);
  fireEvent.click(await screen.findByRole("button", { name: "Read aloud" }));
  await waitFor(() => expect(speech.now).not.toBeNull());
  return { ...opened, doc };
}

describe("reading aloud: when it is offered", () => {
  it("has its button once a voice of this computer speaks the language of the book", async () => {
    const { user } = await reading({ voices: [HORTENSE, voice("Online", "en-US", { localService: false })] });
    await user.click(screen.getByRole("button", { name: "Display" }));
    await screen.findByText("Reading aloud: this computer has no voice for this language (English). Voices are added in the system’s settings.");
    expect(screen.queryByRole("button", { name: "Read aloud" })).toBeNull();
    // one is added in the system's settings
    act(() => system!.change([HORTENSE, ARIA]));
    await screen.findByRole("button", { name: "Read aloud" });
    expect(screen.queryByText(/this computer has no voice/)).toBeNull();
  });

  it("says that there is none on a system whose web engine has no speech", async () => {
    const { user } = await reading({ voices: null });
    await user.click(screen.getByRole("button", { name: "Display" }));
    await screen.findByText("Reading aloud: not on this system, whose web engine has no speech.");
    expect(screen.queryByRole("button", { name: "Read aloud" })).toBeNull();
  });

  it("is not for a book of pages, and says nothing of it there", async () => {
    engine.fixed = true;
    const { user } = await reading({ format: "PDF" });
    await user.click(screen.getByRole("button", { name: "Display" }));
    await moved();
    expect(screen.queryByRole("button", { name: "Read aloud" })).toBeNull();
    expect(screen.queryByText(/Reading aloud/)).toBeNull();
  });

  it("reads with the voice of the reader's own country, or of the one where the language is spoken the most", async () => {
    await aloud({ voices: [RYAN, voice("Zoe", "en-AU", { default: true }), ARIA] });
    expect(speech.now!.voice).toBe(ARIA);
    expect(within(strip()).getByRole("combobox", { name: "Voice" })).toHaveProperty("value", ARIA.voiceURI);
    expect(
      within(strip())
        .getAllByRole("option")
        .map((option) => option.textContent)
        .slice(0, 3),
    ).toEqual(["Ryan (United Kingdom)", "Zoe (Australia)", "Aria (United States)"]);
  });
});

describe("reading aloud", () => {
  it("says the sentences in order, each marked, and turns the page as the voice comes to its end", async () => {
    const { view, doc } = await aloud();
    view.next = async () => {
      engine.turned.push("next");
      secondPage(view, doc);
    };
    expect(speech.said).toEqual(["One is here."]);
    expect(marks.words).toBe("One is here.");
    act(() => speech.end());
    expect(speech.said).toEqual(["One is here.", "Two is there."]);
    expect(marks.words).toBe("Two is there.");
    expect(engine.turned).toEqual([]);
    act(() => speech.end());
    await moved();
    expect(speech.now!.text).toBe("Three is far, very far.");
    expect(engine.turned).toEqual(["next"]);
    // (the page it turned itself is not one turned by hand)
    expect(speech.said).toHaveLength(3);
  });

  it("turns the page in the middle of a sentence, at the word that is on the next one", async () => {
    const { view, doc } = await aloud();
    show(view, doc, [0, 0], [1, 13]);
    view.next = async () => {
      engine.turned.push("next");
      secondPage(view, doc);
    };
    act(() => speech.end());
    act(() => speech.end());
    act(() => speech.word("is"));
    await moved();
    expect(engine.turned).toEqual([]);
    act(() => speech.word("very"));
    await moved();
    expect(engine.turned).toEqual(["next"]);
    expect(speech.now!.text).toBe("Three is far, very far.");
  });

  it("pauses, and goes on at the same sentence; the sentence after, the one before", async () => {
    await aloud();
    act(() => speech.end());
    press("Pause");
    expect(speech.now).toBeNull();
    await moved();
    expect(speech.said).toHaveLength(2);
    press("Play");
    expect(speech.said).toEqual(["One is here.", "Two is there.", "Two is there."]);
    press("Sentence before");
    expect(speech.now!.text).toBe("One is here.");
    press("Next sentence");
    expect(speech.now!.text).toBe("Two is there.");
    // paused, they only move the mark
    press("Pause");
    press("Sentence before");
    expect(speech.now).toBeNull();
    expect(marks.words).toBe("One is here.");
  });

  it("takes up the next chapter, passes the one that has no text, and stops at the end of the book", async () => {
    const { view, doc } = await aloud();
    show(view, doc, [0, 0], [1, 29]);
    const chapters = [CHAPTER, "<img alt='A lamp'>", "<p>Five is last.</p>"];
    let at = 0;
    view.renderer.nextSection = async () => {
      at += 1;
      lay(view, chapters[at], at);
    };
    press("Next sentence");
    press("Next sentence");
    press("Next sentence");
    expect(speech.now!.text).toBe("Four.");
    act(() => speech.end());
    await waitFor(() => expect(speech.now?.text).toBe("Five is last."));
    expect(at).toBe(2);
    expect(marks.words).toBe("Five is last.");
    act(() => speech.end());
    await waitFor(() => within(strip()).getByRole("button", { name: "Play" }));
    // (what is left of the book is not in its order)
    expect(at).toBe(2);
    expect(speech.now).toBeNull();
  });

  it("follows the page again when the engine never says that a chapter was reached", async () => {
    const { view, doc } = await aloud();
    show(view, doc, [0, 0], [1, 29]);
    view.renderer.nextSection = () => new Promise(() => {});
    for (let n = 0; n < 4; n++) press("Next sentence");
    press("Sentence before");
    firstPage(view, doc);
    view.next = async () => {
      engine.turned.push("next");
      secondPage(view, doc);
    };
    await waitFor(() => expect(speech.now!.text).toBe("One is here."));
    press("Next sentence");
    press("Next sentence");
    await moved();
    expect(engine.turned).toEqual(["next"]);
  });

  it("reads from the page turned by hand", async () => {
    const { view, doc } = await aloud();
    secondPage(view, doc);
    await waitFor(() => expect(speech.now?.text).toBe("Three is far, very far."));
    // paused, a page turned is where it goes on
    press("Pause");
    firstPage(view, doc);
    press("Play");
    expect(speech.now!.text).toBe("One is here.");
  });

  it("keeps the voice and the speed chosen, says the sentence again with them, and lays no page out", async () => {
    const { user, looks } = await aloud();
    engine.work = [];
    await user.selectOptions(within(strip()).getByRole("combobox", { name: "Speed" }), "1.5");
    expect(speech.now).toMatchObject({ text: "One is here.", rate: 1.5 });
    await user.selectOptions(within(strip()).getByRole("combobox", { name: "Voice" }), RYAN.voiceURI);
    expect(speech.now).toMatchObject({ text: "One is here.", rate: 1.5, voice: RYAN, lang: "en-GB" });
    expect(looks[looks.length - 1]).toEqual({ ...DEFAULT_LOOK, rate: 1.5, voices: { en: RYAN.voiceURI } });
    expect(readLook(looks[looks.length - 1])).toEqual(looks[looks.length - 1]);
    expect(readLook({ ...DEFAULT_LOOK, rate: 40, voices: { en: 3 } })).toEqual({ ...DEFAULT_LOOK, voices: {} });
    expect(engine.work).toEqual([]);
  });

  it("stops everything when it is closed, and when the book is", async () => {
    const { user, unmount } = await aloud();
    await user.keyboard("{Control>}{Shift>}U{/Shift}{/Control}");
    expect(speech.now).toBeNull();
    expect(marks.words).toBe("");
    expect(screen.queryByRole("group", { name: "Read aloud" })).toBeNull();
    await user.keyboard("{Control>}{Shift>}U{/Shift}{/Control}");
    await waitFor(() => expect(speech.now).not.toBeNull());
    unmount();
    expect(speech.now).toBeNull();
  });

  it("is silent once the book is left for another tab", async () => {
    const { leave } = await aloud();
    leave();
    expect(speech.now).toBeNull();
    await moved();
    expect(speech.said).toHaveLength(1);
  });

  it("says that the voice failed; one stopped from elsewhere is only paused", async () => {
    await aloud();
    act(() => speech.fail("interrupted"));
    within(strip()).getByRole("button", { name: "Play" });
    expect(saidNow()).toEqual([]);
    press("Play");
    act(() => speech.fail("synthesis-failed"));
    expect(saidNow().map(({ text }) => text)).toEqual(["The voice does not answer: reading aloud stopped."]);
    within(strip()).getByRole("button", { name: "Play" });
  });
});
