// @vitest-environment jsdom
// What the folder's page shows of what the last reading found, beyond what `FolderPage.test.tsx`
// does through the whole window (session 75a of the audit): the files of the books a taking in
// could not take in, named until Armarius takes them in by itself; and its two main buttons
// dressed as the others, where Safari drew them as the system's grey squares.
import "../testing/window";
import { describe, expect, it } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "../i18n";
import i18n from "i18next";
import { askPeople } from "../people";
import { FolderFound, Value, cardLabel } from "./FolderFound";
import { tellFields } from "../ownFields";
import { Backend } from "../testing/backend";
import { foundStandIn } from "../devFound";
import type { Found } from "../types";

function open(left: unknown[] | undefined) {
  const found = foundStandIn();
  new Backend().answer("library_found", () => ({ ...(found.answer("library_found", {}) as Found), ...(left ? { left } : {}) })).install();
  render(<FolderFound readings={0} onChanged={() => {}} onBinned={() => {}} />);
}

describe("the folder's page", () => {
  it("names the files a taking in could not take in, where they are", async () => {
    open([
      { path: "held.epub", size: 2048, modified: Date.UTC(2026, 11, 21, 10) },
      { path: "to read/later/Eric.azw3", size: 1024, modified: Date.UTC(2026, 11, 21, 10) },
    ]);
    // (files, not books, with a heading of their own: it borrowed "could not be taken in" until 75g)
    const head = await screen.findByRole("heading", { name: "2 files could not be added yet:" });
    const list = head.nextElementSibling as HTMLElement;
    expect(within(list).getByText("held.epub")).toBeTruthy();
    expect(within(list).getByText("to read/later/Eric.azw3")).toBeTruthy();
    expect(list.nextElementSibling?.textContent).toBe("Armarius adds them automatically as soon as it can.");
  });

  it("names none when none was left, and an older answer without the list is read as none", async () => {
    open(undefined);
    await screen.findByRole("heading", { name: "Found when the folder was last read" });
    expect(screen.queryByText(/could not be added/)).toBeNull();
  });

  it("names a folder whose card has another book's identifier, with the one that is shown", async () => {
    open([]);
    const head = await screen.findByRole("heading", { name: "Folders that contain the details of another book: 1" });
    const list = head.nextElementSibling?.nextElementSibling as HTMLElement;
    expect(within(list).getByText("Terry Pratchett/Mort - Copy")).toBeTruthy();
    expect(list.textContent).toContain("The one shown is in Terry Pratchett/Mort.");
  });

  it("dresses “Keep both changes” and “Add it as a book” as the main buttons they are", async () => {
    open([]);
    const both = await screen.findByRole("button", { name: "Keep both changes" });
    expect(both.className).toBe("primary");
    expect(screen.getByRole("button", { name: "Add it as a book" }).className).toBe("primary");
    // and every button of the page has a kind
    for (const button of screen.getAllByRole("button")) expect(button.className, button.textContent ?? "").toMatch(/\b(primary|secondary)\b/);
  });

  it("says that two versions of the list of one's own fields lose none of them, whichever is kept", async () => {
    const seen = (path: string) => ({ path, size: 900, modified: Date.UTC(2026, 11, 28, 10) });
    const asked: unknown[] = [];
    const copy = ".armarius/fields.sync-conflict-20261228-100000-ABCDEFG.json";
    const conflict = { copy: seen(copy), of: "other", original: seen(".armarius/fields.json"), book: null, fields: [], same: 0, copyUnreadable: false, originalUnreadable: false };
    new Backend()
      .answer("library_found", () => ({ conflicts: [conflict], unfinished: [], unreadable: [], copies: [], left: [] }))
      .answer("library_settle_conflict", (args) => {
        asked.push(args);
        return { changed: { books: [], gone: [], whole: false }, gone: "systemBin" };
      })
      .install();
    render(<FolderFound readings={0} onChanged={() => {}} onBinned={() => {}} />);
    const one = await screen.findByRole("article", { name: "Two versions of the list of your own fields" });
    expect(one.textContent).toContain("the fields that only the other has are added to it");
    await userEvent.setup().click(within(one).getByRole("button", { name: "Keep that one" }));
    expect(asked).toEqual([{ copy, keep: "copy", picks: {} }]);
  });

  it("says whose marks two versions are of, and asks who there is again once one is chosen", async () => {
    const seen = (path: string) => ({ path, size: 900, modified: Date.UTC(2026, 11, 28, 10) });
    const folder = ".armarius/people/person-1";
    const conflict = {
      copy: seen(`${folder}/marks (conflicted copy).json`),
      of: "other",
      original: seen(`${folder}/marks.json`),
      book: null,
      fields: [],
      same: 0,
      copyUnreadable: false,
      originalUnreadable: false,
    };
    const backend = new Backend()
      .answer("library_found", () => ({ conflicts: [conflict], unfinished: [], unreadable: [], copies: [], left: [] }))
      .answer("library_settle_conflict", () => ({ changed: { books: [], gone: [], whole: true }, gone: "systemBin" }));
    backend.people.answer("person_add", { name: "Zoé" });
    backend.install();
    await askPeople();
    render(<FolderFound readings={0} onChanged={() => {}} onBinned={() => {}} />);
    expect(await screen.findByText("Zoé")).toBeTruthy();
    const before = backend.asked("people").length;
    await userEvent.setup().click(screen.getByRole("button", { name: "Keep that one" }));
    await waitFor(() => expect(backend.asked("people")).toHaveLength(before + 1));
  });

  it("says a field of the user's own by its name and in its words, where two cards differ", () => {
    tellFields([
      { id: "f-00000001", name: "Bought at", kind: "text" },
      { id: "f-00000002", name: "Lent", kind: "yesNo" },
    ]);
    const label = (name: string) => cardLabel(i18n.t.bind(i18n), name);
    // (a field removed since is not said by its number)
    expect(["fields.f-00000001", "fields.f-99999999", "tags"].map(label)).toEqual(["Bought at", "A field this library no longer has", "Tags"]);
    render(
      <>
        <Value name="fields.f-00000001" value="Paris" />
        <Value name="fields.f-00000002" value={false} />
        <Value name="fields.f-00000002" value={null} />
      </>,
    );
    expect([...document.querySelectorAll("span")].map((span) => span.textContent)).toEqual(["Paris", "No", "none"]);
  });
});
