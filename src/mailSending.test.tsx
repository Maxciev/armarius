// @vitest-environment jsdom
// Books sent by e-mail (docs/MAIL.md): from the right-click menu, the bar of the books chosen, the
// table and the book's page, to a reader that has an address and is not plugged in; one file from
// its menu; what is asked, what is under way, what is said. Drawn whole on the stand-in for Tauri:
// no mail leaves from a test, and every address is made up.
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { answer, questionAsked } from "./testing/question";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import type { KnownReader } from "./readers";
import type { ReaderDevice, SendReport } from "./types";

afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
  localStorage.clear();
});

const KINDLE: KnownReader = {
  key: "kindle-1",
  name: "Kindle",
  profile: "kindle",
  seenAt: "2026-12-01T10:00:00Z",
  books: [],
  owner: "Ada",
  address: "someone@kindle.com",
  mailFormats: ["EPUB", "PDF"],
};
const TO_ADA = "Send by e-mail to Ada’s Kindle";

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

/** A library whose mail account is set up, and a Kindle that has an address, not plugged in. */
function library() {
  const backend = new Backend(madeUpBooks(12));
  backend.readers = [KINDLE];
  backend.mail = { address: "someone@example.com", host: "smtp.example.com", port: 465, security: "tls", username: "someone@example.com", signIn: null };
  backend.hasMailPassword = true;
  return backend;
}

async function open(backend = library()) {
  backend.install();
  const user = userEvent.setup();
  render(<App />);
  await screen.findByText(/^\d+ books? · /);
  await user.click(screen.getByRole("button", { name: /^Sort by:/ }));
  await user.click(screen.getByRole("menuitemradio", { name: "Title" }));
  return { backend, user };
}

type User = ReturnType<typeof userEvent.setup>;
const cover = (title: string) => screen.getByRole("button", { name: new RegExp(`^(Read)?${title}(?!\\d)`) });
const bar = () => screen.getByRole("toolbar", { name: "Selected books" });
const rightClick = (user: User, on: HTMLElement) => user.pointer({ keys: "[MouseRight]", target: on });
const choose = async (user: User, ...titles: string[]) => {
  await user.keyboard("{Control>}");
  for (const title of titles) await user.click(cover(title));
  await user.keyboard("{/Control}");
};
const openBook = async (user: User, title: string) => {
  await user.click(cover(title));
  await screen.findByRole("heading", { level: 1, name: title });
};
const books = (backend: Backend) => backend.asked("mail_send").map((asked) => asked.books);
/** The line of the sending, at the bottom of the menu. */
const line = () => screen.queryByText("Sending by e-mail")?.closest<HTMLElement>("li") ?? null;
/** What was said, each message whole. */
const said = () => [...document.querySelectorAll<HTMLElement>(".toast")];
const saying = async (words: RegExp) => {
  await waitFor(() => expect(said().map((s) => s.textContent)).toEqual(expect.arrayContaining([expect.stringMatching(words)])));
  return said().find((s) => words.test(s.textContent ?? ""))!;
};
const report = (sent: number[], more: Partial<SendReport> = {}): SendReport => ({ sent, bytes: sent.length * 1e6, noFormat: [], converted: [], drawnPages: 0, failed: [], cancelled: false, ...more });

describe("books sent by e-mail", () => {
  it("one book from the right-click menu of the wall and of the table, several from the bar, one from its page", async () => {
    const { user, backend } = await open();
    await rightClick(user, cover("Book 004"));
    await user.click(await screen.findByRole("menuitem", { name: TO_ADA }));
    await waitFor(() => expect(backend.asked("mail_send")).toEqual([{ reader: "kindle-1", books: [4], convert: false, convertPages: false, format: null }]));
    expect(backend.asked("mail_plans")).toEqual([{ reader: "kindle-1", books: [4], format: null }]);

    await choose(user, "Book 001", "Book 002");
    await user.click(await within(bar()).findByRole("button", { name: TO_ADA }));
    await waitFor(() => expect(books(backend)).toEqual([[4], [1, 2]]));
    await user.keyboard("{Escape}");

    await user.click(screen.getByRole("radio", { name: "Table" }));
    await rightClick(
      user,
      (await screen.findAllByRole("row")).find((r) => /Book 007/.test(r.textContent ?? ""))!,
    );
    await user.click(await screen.findByRole("menuitem", { name: TO_ADA }));
    await waitFor(() => expect(books(backend)).toEqual([[4], [1, 2], [7]]));
    await user.click(screen.getByRole("radio", { name: "Covers" }));

    await openBook(user, "Book 005");
    await user.click(screen.getByRole("button", { name: TO_ADA }));
    await waitFor(() => expect(books(backend)).toEqual([[4], [1, 2], [7], [5]]));
    // nothing went by the cable, and a sending is not a gesture Ctrl+Z takes back
    expect(backend.asked("device_send")).toEqual([]);
    expect(backend.gestures).toEqual([]);
  });

  it("one file goes from its own menu, named by its format, and only to a reader that takes that format", async () => {
    const backend = library();
    backend.readers = [KINDLE, { ...KINDLE, key: "mail:1", name: "Scribe", owner: null, mailFormats: ["PDF"] }];
    backend.answer("book_details", (args) => ({
      book: backend.books.find((b) => b.id === args.id)!,
      description: null,
      publisher: null,
      identifiers: {},
      files: ["EPUB", "PDF", "AZW3"].map((format) => ({ name: `Book 002.${format.toLowerCase()}`, format, size: 1e6 })),
      sources: {},
      history: 0,
      folder: "D:/Books/Bruno Vale/Book 2",
    }));
    const { user } = await open(backend);
    await openBook(user, "Book 002");
    const files = [...document.querySelectorAll<HTMLElement>(".book-file")];
    const mailed = async (file: RegExp) => {
      const row = files.find((f) => file.test(f.textContent ?? ""))!;
      await user.click(within(row).getAllByRole("button").slice(-1)[0]);
      const found = within(await screen.findByRole("menu"))
        .getAllByRole("menuitem")
        .filter((item) => /by e-mail/.test(item.textContent ?? ""));
      return found;
    };
    expect((await mailed(/AZW3/)).length).toBe(0);
    await user.keyboard("{Escape}");
    expect((await mailed(/EPUB/)).map((i) => i.textContent)).toEqual([TO_ADA]);
    await user.keyboard("{Escape}");
    const pdf = await mailed(/PDF/);
    expect(pdf.map((i) => i.textContent)).toEqual([TO_ADA, "Send by e-mail to Scribe"]);
    await user.click(pdf[1]);
    await waitFor(() => expect(backend.asked("mail_send")).toEqual([{ reader: "mail:1", books: [2], convert: false, convertPages: false, format: "PDF" }]));
    expect(backend.asked("mail_plans")).toEqual([{ reader: "mail:1", books: [2], format: "PDF" }]);
  });

  it("asks before it converts a book the reader does not take", async () => {
    const backend = library().answer("mail_plans", (args) => (args.books as number[]).map((book) => ({ book, title: "Book 004", kind: "convert", from: "AZW3", to: "EPUB", why: "unreadable" })));
    const { user } = await open(backend);
    await rightClick(user, cover("Book 004"));
    await user.click(await screen.findByRole("menuitem", { name: TO_ADA }));
    const asked = await questionAsked();
    expect(asked.says).toMatch(/EPUB/);
    expect(backend.asked("mail_send")).toEqual([]);
    await answer(user, asked.buttons.slice(-1)[0]);
    await waitFor(() => expect(backend.asked("mail_send")).toEqual([{ reader: "kindle-1", books: [4], convert: true, convertPages: false, format: null }]));
  });

  it("offers nothing by e-mail while no reader has an address, and a reader plugged in by its cable alone", async () => {
    const backend = library();
    backend.readers = [{ ...KINDLE, address: null, mailFormats: [] }];
    const { user } = await open(backend);
    await choose(user, "Book 001", "Book 002");
    expect(within(bar()).queryByRole("button", { name: /^Send/ })).toBeNull();
    await rightClick(user, cover("Book 001"));
    await screen.findByRole("menuitem", { name: "Convert to…" });
    expect(screen.queryByRole("menuitem", { name: /^Send/ })).toBeNull();
    await user.keyboard("{Escape}{Escape}");
    await openBook(user, "Book 005");
    expect(screen.queryByRole("button", { name: /^Send/ })).toBeNull();
  });

  it("lists the reader plugged in first, then those written to; one that is both goes by the cable", async () => {
    const backend = library();
    backend.plugged = [KOBO];
    backend.readers = [KINDLE, { key: "kobo-1", name: "Kobo Libra 2", profile: "kobo", seenAt: "2026-12-01T10:00:00Z", books: [], address: "someone.else@example.com", mailFormats: ["EPUB"] }];
    const { user } = await open(backend);
    await choose(user, "Book 001", "Book 002");
    await user.click(await within(bar()).findByRole("button", { name: "Send to …" }));
    const items = within(await screen.findByRole("menu")).getAllByRole("menuitem");
    expect(items.map((i) => i.textContent)).toEqual(["Kobo Libra 2", "Ada’s KindleBy e-mail"]);
    await user.click(items[1]);
    await waitFor(() => expect(books(backend)).toEqual([[1, 2]]));
  });

  // (jsdom lays nothing out: the bar's last button is said to be on a second line while these words are there)
  it("in a bar too narrow for the reader's name, says “Send to …” and lists the one reader", async () => {
    const measured = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "offsetTop")!;
    Object.defineProperty(HTMLElement.prototype, "offsetTop", {
      configurable: true,
      get(this: HTMLElement) {
        return this.matches(".selection-bar > .toast-close") && /Mark as read|Send by e-mail to/.test(this.parentElement!.textContent ?? "") ? 5000 : 0;
      },
    });
    try {
      const { backend, user } = await open();
      await choose(user, "Book 001", "Book 002");
      const send = await within(bar()).findByRole("button", { name: "Send to …" });
      expect(within(bar()).queryByRole("button", { name: "Mark as read" })).toBeNull();
      await user.click(send);
      const items = within(await screen.findByRole("menu")).getAllByRole("menuitem");
      expect(items.map((i) => i.textContent)).toEqual(["Ada’s KindleBy e-mail"]);
      await user.click(items[0]);
      await waitFor(() => expect(books(backend)).toEqual([[1, 2]]));
    } finally {
      Object.defineProperty(HTMLElement.prototype, "offsetTop", measured);
    }
  });
});

describe("a sending by e-mail under way, and how it ended", () => {
  it("shows how far it is, the book converted, and stops before the next one", async () => {
    const backend = library().answer("mail_send", () => report([1], { cancelled: true }));
    const { user } = await open(backend);
    const ended = backend.hold("mail_send");
    await choose(user, "Book 001", "Book 002");
    await user.click(await within(bar()).findByRole("button", { name: TO_ADA }));
    await waitFor(() => expect(line()).toBeTruthy());
    await act(() => backend.emit("mail-convert", ["Book 001", "EPUB", 40]));
    await waitFor(() => expect(line()!.textContent).toMatch(/Book 001.*EPUB/));
    await act(() => backend.emit("mail-send", [1, 2, "Book 002"]));
    await waitFor(() => expect(line()!.textContent).toMatch(/Book 002/));
    await user.click(within(line()!).getByRole("button", { name: /^Stop/ }));
    await waitFor(() => expect(backend.asked("cancel_mail_send")).toHaveLength(1));
    await act(ended);
    await waitFor(() => expect(line()).toBeNull());
    await saying(/Stopped\. The books already sent by e-mail cannot be recalled\./);
    // the one that had left is said too, in the list of messages
    await user.click(screen.getByRole("button", { name: /^Messages/ }));
    expect((await screen.findByRole("region", { name: "Messages" })).textContent).toMatch(/1 book sent by e-mail \(1 MB\)/);
  });

  it("a second sending is refused in words while one is under way, and the first keeps its line", async () => {
    const { user, backend } = await open();
    const ended = backend.hold("mail_send");
    const send = async (title: string) => {
      await rightClick(user, cover(title));
      await user.click(await screen.findByRole("menuitem", { name: TO_ADA }));
    };
    await send("Book 001");
    await waitFor(() => expect(line()).toBeTruthy());
    await send("Book 002");
    await saying(/Sending by e-mail did not work\..*already in progress/);
    expect(line()).toBeTruthy();
    expect(books(backend)).toEqual([[1]]);
    await act(ended);
    await waitFor(() => expect(line()).toBeNull());
  });

  it('says "sent", never that the reader has it, and once where Amazon\'s approved addresses are', async () => {
    const { user, backend } = await open();
    const send = async (title: string) => {
      await rightClick(user, cover(title));
      await user.click(await screen.findByRole("menuitem", { name: TO_ADA }));
    };
    await send("Book 001");
    const first = await saying(/1 book sent by e-mail.*Amazon delivers only what comes from an address you approved\./);
    expect(
      said()
        .map((s) => s.textContent)
        .join(),
    ).not.toMatch(/on the e-reader/);
    await user.click(within(first).getByRole("button", { name: "Approved addresses" }));
    await waitFor(() => expect(backend.asked("plugin:opener|open_url").map((a) => a.url)).toEqual([expect.stringMatching(/^https:\/\/www\.amazon\.com\//)]));
    await send("Book 002");
    await waitFor(() => expect(books(backend)).toEqual([[1], [2]]));
    await waitFor(() => expect(said().filter((s) => /1 book sent by e-mail \(1 MB\)\.(?! Amazon)/.test(s.textContent ?? "")).length).toBeGreaterThan(0));
  });

  it("names the books not sent, each with its reason", async () => {
    const backend = library().answer("mail_send", () =>
      report([1], { failed: [{ book: 2, title: "Book 002", code: "mailTooLarge", detail: "50000000" }], noFormat: [{ book: 3, title: "Book 003", code: "mailTooLarge", detail: "" }] }),
    );
    const { user } = await open(backend);
    await choose(user, "Book 001", "Book 002", "Book 003");
    await user.click(await within(bar()).findByRole("button", { name: TO_ADA }));
    const message = await saying(/Books not sent by e-mail: 2\./);
    expect(message.textContent).toMatch(/Book 002.*at most 50 MB.*Book 003.*too large to be sent by e-mail: send it with the cable/);
  });

  // (the Rust side stops at a fault of the account: the books left all come back with it)
  it("stopped halfway by the mail account, says why once for all the books left, and leads to the account", async () => {
    const left = [2, 3].map((book) => ({ book, title: `Book 00${book}`, code: "mailRefused", detail: "535 5.7.8 refused" }));
    const { user } = await open(library().answer("mail_send", () => report([1], { failed: left })));
    await choose(user, "Book 001", "Book 002", "Book 003");
    await user.click(await within(bar()).findByRole("button", { name: TO_ADA }));
    const message = await saying(/Books not sent by e-mail: 2\./);
    expect(message.textContent).toMatch(/“Book 002”, “Book 003” \(/);
    expect(message.textContent?.match(/refused this address or this password/g)).toHaveLength(1);
    expect(within(message).getByRole("button", { name: "Settings › E-readers" })).toBeTruthy();
  });

  // (the server had the whole message and said nothing: sent again, the book would come twice)
  it("does not count as not sent a book that may have left, and says it apart, the last", async () => {
    const failed = [
      { book: 2, title: "Book 002", code: "mailUnsure", detail: "timed out" },
      { book: 3, title: "Book 003", code: "mailSilent", detail: "timed out" },
    ];
    const { user } = await open(library().answer("mail_send", () => report([1], { failed })));
    await choose(user, "Book 001", "Book 002", "Book 003");
    await user.click(await within(bar()).findByRole("button", { name: TO_ADA }));
    const message = await saying(/“Book 002” may have been sent by e-mail\./);
    expect(message.textContent).toMatch(/received the whole message but did not confirm it\. Look on the e-reader before sending the book again\./);
    expect(message.textContent).not.toMatch(/not sent|Book 003/);
    await user.click(screen.getByRole("button", { name: /^Messages/ }));
    const list = document.body.textContent ?? "";
    expect(list).toMatch(/Books not sent by e-mail: 1\./);
    expect(list).toMatch(/Book 003” \(The mail server stopped answering/);
  });

  it.each([
    ["mailUnreachable", "", /The mail server cannot be reached\. Check your Internet connection/, true],
    ["mailNotSecure", "", /offers no secure connection.*nothing was sent/, true],
    ["mailRefused", "", /refused this address or this password/, true],
    ["mailSenderRefused", "", /refuses to send from this address/, true],
    ["mailNoAccount", "", /No mail account is set up yet/, true],
    ["mailNoPassword", "", /The password of your mail account is not saved/, true],
    ["mailSignInLost", "", /no longer lets Armarius send: sign in again/, true],
    ["mailSignInUnavailable", "", /cannot sign in to this mail provider/, true],
    ["mailNoAddress", "", /This e-reader has no e-mail address/, false],
    ["mailRecipientRefused", "", /refuses the e-reader’s address/, false],
    ["mailTooLarge", "50000000", /too large to be sent by e-mail \(at most 50 MB\)/, false],
    ["mailTooLarge", "", /too large to be sent by e-mail: send it with the cable/, false],
    ["mailSilent", "", /stopped answering\. Try again/, false],
    ["mailFailed", "554 5.7.1 no", /refused the message: 554 5\.7\.1 no/, false],
    ["alreadyRunning", "", /already in progress/, false],
  ])("says %s (%s) in plain words, and leads to the account when it is the account's", async (code, detail, words, account) => {
    const backend = library().answer("mail_send", () => {
      throw { code, detail };
    });
    const { user } = await open(backend);
    await rightClick(user, cover("Book 004"));
    await user.click(await screen.findByRole("menuitem", { name: TO_ADA }));
    const message = await saying(words);
    expect(message.textContent).not.toMatch(/mail[A-Z]/);
    const next = within(message).queryByRole("button", { name: "Settings › E-readers" });
    expect(!!next).toBe(account);
    if (!next) return;
    await user.click(next);
    expect(await screen.findByRole("heading", { name: "By e-mail" })).toBeTruthy();
  });

  it("with no account yet, leads to where it is set up, and asks nothing of the server", async () => {
    const backend = library();
    backend.mail = null;
    backend.hasMailPassword = false;
    const { user } = await open(backend);
    await rightClick(user, cover("Book 004"));
    await user.click(await screen.findByRole("menuitem", { name: TO_ADA }));
    const heading = await screen.findByRole("heading", { name: "By e-mail" });
    await waitFor(() => expect(document.activeElement).toBe(heading));
    await saying(/No mail account is set up yet: add yours in Settings › E-readers\./);
    expect(backend.asked("mail_plans")).toEqual([]);
    expect(books(backend)).toEqual([]);
  });
});
