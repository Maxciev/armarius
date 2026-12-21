// @vitest-environment jsdom
// Files dropped on the window (session 75d of the audit, point 1): a book's page takes the files
// dropped on it and attaches them to its book; a file dropped on the book being read, over that
// page, is added to the library as anywhere else, not attached to the book whose page lies under
// the reader. The system's drop is Tauri's own events, sent here as the Rust side sends them.
//
// jsdom lays nothing out: every element is as large as the window (`testing/window.ts`), so the
// book's page is "under" every point, as it is under the reader in the window. What lies on top
// at a point is what the browser's hit test says (`elementFromPoint`), given here.
import "./testing/window";
import { afterEach, describe, expect, it, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { mockWindows } from "@tauri-apps/api/mocks";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, takeInstalled } from "./testing/backend";

vi.mock("./vendor/foliate-js/view.js", () => ({
  makeBook: async () => ({ toc: [{ label: "One", href: "one.xhtml" }], dir: "ltr", sections: [] }),
}));

/** `<foliate-view>`, as little of it as `BookReader` needs to show a book. */
class FakeView extends HTMLElement {
  renderer = Object.assign(new EventTarget(), { setAttribute() {}, setStyles() {}, pages: 10, page: 1 });
  history = Object.assign(new EventTarget(), { canGoBack: false, back() {} });
  isFixedLayout = false;
  lastLocation: unknown = null;
  async open() {}
  async init() {
    this.dispatchEvent(new CustomEvent("relocate", { detail: { fraction: 0, cfi: "epubcfi(/6/2)", tocItem: { label: "One", href: "one.xhtml" } } }));
  }
  async goToFraction() {}
  async goTo() {}
  async next() {}
  async prev() {}
  close() {}
}
if (!customElements.get("foliate-view")) customElements.define("foliate-view", FakeView);

const hitTest = Object.getOwnPropertyDescriptor(document, "elementFromPoint");

afterEach(() => {
  if (hitTest) Object.defineProperty(document, "elementFromPoint", hitTest);
  else delete (document as { elementFromPoint?: unknown }).elementFromPoint;
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

/** What the browser finds on top at any point of the window. */
function onTop(element: () => Element | null) {
  Object.defineProperty(document, "elementFromPoint", { configurable: true, value: () => element() });
}

/** The window, Book 003's page open in it; the system's drops reach it (`mockWindows`). */
async function bookPage() {
  const backend = new Backend();
  backend.answer("book_file", () => new ArrayBuffer(8));
  backend.answer("library_add_look", () => ({ books: 1, folders: 0 }));
  backend.install();
  mockWindows("main");
  const user = userEvent.setup();
  const { container } = render(<App />);
  await screen.findByText(/^\d+ books · /);
  await user.click(screen.getByRole("button", { name: /^(Read)?Book 003(?!\d)/ }));
  const page = await waitFor(() => {
    const found = container.querySelector<HTMLElement>(".book-layer .book-page");
    expect(found).toBeTruthy();
    return found!;
  });
  await within(page).findByRole("heading", { name: "Book 003" });
  return { backend, user, container, page };
}

/** A file dropped at the middle of the window, as the system drops it: entering, over, dropped. */
async function drop(backend: Backend, paths: string[]) {
  const position = { x: 500, y: 350 };
  await backend.emit("tauri://drag-enter", { paths, position });
  await backend.emit("tauri://drag-over", { position });
  await backend.emit("tauri://drag-drop", { paths, position });
}

describe("a file dropped", () => {
  it("on a book's page is attached to its book", async () => {
    const { backend, page } = await bookPage();
    onTop(() => page.querySelector("h1, h2") ?? page);
    await drop(backend, ["D:/New/Book 003.pdf"]);
    await waitFor(() => expect(backend.asked("book_attach")).toEqual([{ id: 3, path: "D:/New/Book 003.pdf", replace: false }]));
    expect(backend.asked("library_add_look")).toEqual([]);
  });

  it("on the book being read is added to the library, not attached to the book whose page lies under the reader", async () => {
    const { backend, user, container, page } = await bookPage();
    await user.click(within(page).getByRole("button", { name: "Read" }));
    const layer = await waitFor(() => {
      const shown = container.querySelector<HTMLElement>(".reading-layer:not([data-away])");
      expect(shown).toBeTruthy();
      return shown!;
    });
    await within(layer).findByRole("button", { name: "Next page" });
    // the book's page is still there, under the reader
    expect(page.isConnected).toBe(true);
    onTop(() => layer.querySelector("foliate-view"));
    await drop(backend, ["D:/New/Another book.epub"]);
    await waitFor(() => expect(backend.asked("library_add_look")).toEqual([{ paths: ["D:/New/Another book.epub"] }]));
    expect(backend.asked("book_attach")).toEqual([]);
    // nothing asked to replace the file of the book being read
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });
});
