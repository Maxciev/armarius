// @vitest-environment jsdom
// Books sent from the E-reader page (session 67 of the audit): a reader plugged in while the page
// is open and found by itself, books sent to it, the sending stopped, the reader unplugged in the
// middle. Drawn whole on the stand-in for Tauri (`testing/backend.ts`): what the Rust side answers
// is made up here, as `device.rs` answers it (tested there on folders); no real e-reader is
// written to. What the page shows of a reader's books is held by `readerBooks.test.tsx`, the
// sending from the Library's bar by `sendConvertDrag.test.tsx`.
import "./testing/window";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { answer, questionAsked } from "./testing/question";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import type { ReaderDevice, SendReport } from "./types";
import type { ReaderBook } from "./readers";

const KOBO: ReaderDevice = {
  root: "E:\\",
  transport: "disk",
  key: "kobo-1",
  name: "Kobo Libra 2",
  profile: "kobo",
  recognised: "auto",
  formats: ["KEPUB", "EPUB", "PDF"],
  booksFolder: "",
  firmware: null,
  freeBytes: 1e10,
  totalBytes: 3e10,
  onDevice: [],
};

/** What the page does every few seconds (`setInterval`), kept so that a test does it when it wants to. */
let everyFew: Map<unknown, () => void>;
beforeEach(() => {
  everyFew = new Map();
  const [set, clear] = [window.setInterval.bind(window), window.clearInterval.bind(window)];
  vi.spyOn(window, "setInterval").mockImplementation(((run: () => void, ms?: number, ...more: unknown[]) => {
    const timer = set(run, ms, ...more);
    if (ms === 5000) everyFew.set(timer, run);
    return timer;
  }) as typeof window.setInterval);
  vi.spyOn(window, "clearInterval").mockImplementation(((timer?: number) => {
    everyFew.delete(timer);
    clear(timer);
  }) as typeof window.clearInterval);
});

afterEach(() => {
  vi.restoreAllMocks();
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

/** Five seconds later: the page looks for the readers again. */
async function lookedAgain() {
  expect(everyFew.size).toBeGreaterThan(0);
  await act(async () => {
    for (const run of everyFew.values()) run();
    await new Promise((settled) => setTimeout(settled, 0));
  });
}

/** A library of 12 books, and a Kobo that holds the first two of them, not plugged in yet. */
function library() {
  const backend = new Backend(madeUpBooks(12));
  const books = backend.books.slice(0, 2).map((book): ReaderBook => ({
    path: `${book.title}.kepub.epub`,
    title: book.title,
    authors: book.authors,
    book: book.id,
    source: "armarius",
    read: null,
    outdated: [],
    series: null,
    seriesIndex: null,
    format: "KEPUB",
    size: 400_000,
  }));
  return backend.answer("device_shelf", () => ({ books, markedRead: [], latestFirmware: null, marked: [], writable: true }));
}

/** What `device_send` answers: the books given sent, 1 MB each, and what else is said. */
function sent(books: number[], more: Partial<SendReport> = {}): SendReport {
  return { sent: books, bytes: books.length * 1e6, noFormat: [], converted: [], drawnPages: 0, failed: [], cancelled: false, ...more };
}

const menuColumn = () => screen.getByRole("navigation", { name: "Main navigation" });
const toSend = () => screen.getByRole("region", { name: "Books to send" });
const box = (title: string) => within(toSend()).getByRole<HTMLInputElement>("checkbox", { name: new RegExp(`^${title}`) });
const boxes = () => within(toSend()).queryAllByRole<HTMLInputElement>("checkbox");
const ticked = () =>
  boxes()
    .filter((b) => b.checked)
    .map((b) => /Book \d+/.exec(b.closest("label")!.textContent!)![0])
    .sort();
const sendButton = () => within(toSend()).getByRole<HTMLButtonElement>("button", { name: /^Send \d+ books?$/ });
/** The line of the sending, at the bottom of the menu. */
const line = () => screen.queryByText("Sending to the e-reader")?.closest<HTMLElement>("li") ?? null;
/** The banner that says how the sending ended, on the page. */
const banner = () => document.querySelector<HTMLElement>(".add-result");
const said = () => [...document.querySelectorAll(".toast")].map((toast) => toast.textContent);

/** The E-reader page open, no reader plugged in. */
async function openPage(backend = library()) {
  backend.install();
  const user = userEvent.setup();
  render(<App />);
  await screen.findByText(/^\d+ books · /);
  await user.click(within(menuColumn()).getByRole("button", { name: "E-reader" }));
  await screen.findByRole("button", { name: "Search again" });
  return { backend, user };
}

/** The reader plugged in, and what it holds read. */
async function plugIn(backend: Backend) {
  backend.plugged = [KOBO];
  await lookedAgain();
  await screen.findByText(/^On the e-reader: \d+ books?, /);
  await waitFor(() => expect(boxes().length).toBeGreaterThan(0));
}

/** The reader plugged in, three books ticked and "Send" pressed: the sending is held until the function returned is called. */
async function sendThree(answer: () => SendReport | Promise<SendReport>) {
  const { backend, user } = await openPage();
  await plugIn(backend);
  backend.answer("device_send", answer);
  const ended = backend.hold("device_send");
  for (const title of ["Book 003", "Book 004", "Book 005"]) await user.click(box(title));
  await user.click(sendButton());
  await waitFor(() => expect(line()).toBeTruthy());
  return { backend, user, ended };
}

describe("books sent from the E-reader page", () => {
  it("a reader plugged in is found by itself; the books ticked are sent, how far it is shown, and are on it then", async () => {
    const { backend, user, ended } = await sendThree(() => sent([3, 4, 5]));
    expect(screen.getByRole("heading", { name: "Kobo Libra 2" })).toBeTruthy();
    expect(screen.getByText("On the e-reader: 2 books, 2 of them from your library.")).toBeTruthy();
    // the two it holds are not offered; the three ticked are asked for, once, to the reader found
    expect(boxes()).toHaveLength(10);
    expect(backend.asked("device_send")).toEqual([{ root: "E:\\", books: [3, 4, 5], convert: false, convertPages: false }]);

    // how far it is, at the bottom of the menu
    await act(() => backend.emit("device-send", [1, 3, "Book 004"]));
    expect(line()!.textContent).toContain("Kobo Libra 2");
    expect(line()!.textContent).toContain("Sending 2 of 3: Book 004");
    expect(within(line()!).getByRole<HTMLProgressElement>("progressbar").value).toBeCloseTo(1 / 3);
    // meanwhile nothing else is asked of the reader
    expect(sendButton().disabled).toBe(true);
    expect(boxes().every((b) => b.disabled)).toBe(true);
    expect(screen.getByRole<HTMLButtonElement>("button", { name: "Eject the e-reader" }).disabled).toBe(true);
    expect(banner()).toBeNull();

    await ended();
    await waitFor(() => expect(banner()?.textContent).toContain("3 books sent (3 MB)."));
    expect(line()).toBeNull();
    expect(said().join()).toContain("3 books sent (3 MB).");
    // the reader still there: to be ejected before it is unplugged
    expect(banner()!.textContent).toContain("Before unplugging, eject the e-reader with the button above.");
    // they are on the reader now: counted there, no longer offered nor ticked
    expect(screen.getByText("On the e-reader: 5 books, 5 of them from your library.")).toBeTruthy();
    expect(boxes()).toHaveLength(7);
    expect(ticked()).toEqual([]);
    expect(sendButton().textContent).toBe("Send 0 books");
    expect(sendButton().disabled).toBe(true);
    // all of the library's, those on the reader marked so
    await user.click(within(toSend()).getByRole("radio", { name: "All" }));
    await waitFor(() => expect(boxes()).toHaveLength(12));
    expect(within(toSend()).getAllByText("On the e-reader")).toHaveLength(5);
  });

  it("stopped, what was sent stays sent and the others stay ticked, to be sent again", async () => {
    const { backend, user, ended } = await sendThree(() => sent([3], { cancelled: true }));
    await act(() => backend.emit("device-send", [1, 3, "Book 004"]));
    await user.click(within(line()!).getByRole("button", { name: "Stop: Sending to the e-reader" }));
    // asked of the Rust side once; it ends at the book it is at, and the line says it is stopping
    const stopping = within(line()!).getByRole<HTMLButtonElement>("button", { name: "Stopping…: Sending to the e-reader" });
    expect(stopping.disabled).toBe(true);
    await user.click(stopping);
    expect(backend.asked("cancel_device_send")).toHaveLength(1);
    expect(banner()).toBeNull();

    await ended();
    await waitFor(() => expect(banner()?.textContent).toContain("Stopped. Books already sent stay on the e-reader."));
    expect(banner()!.textContent).toContain("1 book sent (1 MB).");
    // (and at the bottom of the window, for who left the page)
    expect(said().join()).toContain("Stopped. Books already sent stay on the e-reader.");
    expect(line()).toBeNull();
    expect(ticked()).toEqual(["Book 004", "Book 005"]);
    expect(boxes()).toHaveLength(9);

    // sent again: the two that were not
    backend.answer("device_send", () => sent([4, 5]));
    await user.click(sendButton());
    await waitFor(() => expect(banner()?.textContent).toContain("2 books sent (2 MB)."));
    expect(banner()!.textContent).not.toContain("Stopped.");
    expect(backend.asked("device_send").map((asked) => asked.books)).toEqual([
      [3, 4, 5],
      [4, 5],
    ]);
  });

  it("a comic that is only a PDF: what the pages of a CBZ lose is said in the question, and once it is sent", async () => {
    const backend = library();
    backend.answer("convert_plans", () => [{ book: 3, title: "Book 003", kind: "convert", from: "PDF", to: "KEPUB", why: "pages", instead: "CBZ" }]);
    backend.answer("device_send", () => sent([3], { converted: [3], drawnPages: 1 }));
    const { user } = await openPage(backend);
    await plugIn(backend);
    await user.click(box("Book 003"));
    await user.click(sendButton());
    const question = await questionAsked();
    expect(question.says).toContain("it becomes a CBZ instead");
    expect(question.says).toContain("The pages become images: their text can no longer be selected or searched. The PDF is kept beside the CBZ.");
    await answer(
      user,
      question.buttons.find((name) => name.includes("KEPUB"))!,
    );
    await waitFor(() => expect(backend.asked("device_send")).toEqual([{ root: "E:\\", books: [3], convert: false, convertPages: true }]));
    const lost = "1 page was rendered as an image: any text on it can no longer be selected or searched.";
    await waitFor(() => expect(banner()?.textContent).toContain(lost));
    expect(said().join()).toContain(`1 book sent (1 MB). ${lost}`);
  });

  it("a stop the Rust side refuses is said, and can be asked again", async () => {
    const { backend, user, ended } = await sendThree(() => sent([3, 4, 5]));
    backend.answer("cancel_device_send", () => {
      throw { code: "internal", detail: "no answer" };
    });
    await user.click(within(line()!).getByRole("button", { name: /^Stop:/ }));
    await waitFor(() => expect(said().join()).toContain("Sending to the e-reader could not be stopped."));
    expect(within(line()!).getByRole<HTMLButtonElement>("button", { name: /^Stop:/ }).disabled).toBe(false);
    await ended();
    await waitFor(() => expect(line()).toBeNull());
  });

  it("unplugged in the middle: the page says the reader is gone and which book did not go; plugged in again, the others can be sent", async () => {
    // (as `device.rs` answers: the first sent, the second failed, and nothing tried after it)
    const { backend, user, ended } = await sendThree(() => sent([3], { failed: [{ book: 4, title: "Book 004", code: "readerWrite", detail: "E:\\Book 004.epub" }] }));
    backend.plugged = [];
    await lookedAgain();
    // no reader any more, but the sending has not ended yet: its line stays
    await screen.findByRole("button", { name: "Search again" });
    expect(screen.queryByRole("region", { name: "Books to send" })).toBeNull();
    expect(screen.queryByRole("heading", { name: "On the e-reader" })).toBeNull();
    expect(line()).toBeTruthy();

    await ended();
    await waitFor(() => expect(banner()?.textContent).toContain("1 book could not be sent:"));
    expect(banner()!.classList.contains("banner-error")).toBe(true);
    expect(within(banner()!).getByRole("listitem").textContent).toBe("Book 004 — A file could not be written on the e-reader: E:\\Book 004.epub");
    expect(banner()!.textContent).toContain("1 book sent (1 MB).");
    // a reader gone is not to be ejected before it is unplugged (session 73): what the copies carry is said alone
    expect(banner()!.textContent).toContain("The copies sent carry the title, authors, series and cover from your library.");
    expect(banner()!.textContent).not.toContain("eject");
    expect(said().join()).toContain("Books not sent to the e-reader: 1.");
    expect(line()).toBeNull();

    // plugged in again: what it holds is read again, not taken from before, and the two books left are still ticked
    expect(backend.asked("device_shelf")).toHaveLength(1);
    await plugIn(backend);
    expect(backend.asked("device_shelf")).toHaveLength(2);
    expect(banner()).toBeNull();
    expect(ticked()).toEqual(["Book 004", "Book 005"]);
    backend.answer("device_send", () => sent([4, 5]));
    await user.click(sendButton());
    await waitFor(() => expect(banner()?.textContent).toContain("2 books sent (2 MB)."));
    expect(backend.asked("device_send").slice(-1)[0].books).toEqual([4, 5]);
  });

  it("a disk of the computer used as an e-reader on the user's word: nothing to eject, nor to eject before unplugging, and its use can be stopped", async () => {
    // (session 75c: such a disk is a reader only once the user said so; `device.rs` answers `fixed`)
    const { backend, user } = await openPage();
    backend.plugged = [{ ...KOBO, root: "D:\\", key: "1234ABCD-DATA", name: "Kindle", profile: "kindle", fixed: true }];
    await lookedAgain();
    await screen.findByText(/^On the e-reader: \d+ books?, /);
    expect(screen.queryByRole("button", { name: "Eject the e-reader" })).toBeNull();
    backend.answer("device_send", () => sent([3]));
    await user.click(box("Book 003"));
    await user.click(sendButton());
    await waitFor(() => expect(banner()?.textContent).toContain("1 book sent (1 MB)."));
    expect(banner()!.textContent).not.toContain("eject");
    backend.answer("device_allow", () => null);
    await user.click(screen.getByRole("button", { name: "Stop using it as an e-reader" }));
    await waitFor(() => expect(backend.asked("device_allow")).toEqual([{ key: "1234ABCD-DATA", allowed: false }]));
  });

  it("a disk of the computer with an e-reader's folders is said to be a disk, not a phone (session 75g)", async () => {
    const backend = library();
    backend.answer("devices_other", () => [
      { ...KOBO, root: "Q:\\", key: "disk-q", name: "Data", profile: "kindle", recognised: "none", fixed: true },
      { ...KOBO, root: "", transport: "mtp", key: "phone", name: "Pixel 8", profile: "generic", recognised: "none" },
    ]);
    await openPage(backend);
    expect(await screen.findByText(/“Data” is a disk of this computer, but it contains an e-reader’s folders\./)).toBeTruthy();
    expect(screen.getByText(/“Pixel 8” is plugged in, but nothing says it is an e-reader: probably a phone or a tablet\./)).toBeTruthy();
  });

  it("a reader gone before the first book: the sending is said not to have worked, nothing is counted as sent", async () => {
    const { backend, ended } = await sendThree(() => Promise.reject({ code: "readerGone", detail: "E:\\" }));
    backend.plugged = [];
    await ended();
    await waitFor(() => expect(said().join()).toContain("Sending to the e-reader did not work."));
    expect(said().join()).toContain("The e-reader is no longer there: E:\\");
    expect(line()).toBeNull();
    expect(banner()).toBeNull();
    // (the page looks for the reader by itself once the sending ended)
    await screen.findByRole("button", { name: "Search again" });
    await plugIn(backend);
    expect(ticked()).toEqual(["Book 003", "Book 004", "Book 005"]);
  });
});
