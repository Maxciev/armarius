// @vitest-environment jsdom
// What the folder's page shows of what the last reading found, beyond what `FolderPage.test.tsx`
// does through the whole window (session 75a of the audit): the files of the books a taking in
// could not take in, named until Armarius takes them in by itself; and its two main buttons
// dressed as the others, where Safari drew them as the system's grey squares.
import "../testing/window";
import { describe, expect, it } from "vitest";
import { render, screen, within } from "@testing-library/react";
import "../i18n";
import { FolderFound } from "./FolderFound";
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
    const head = await screen.findByRole("heading", { name: "2 books could not be taken in:" });
    const list = head.nextElementSibling as HTMLElement;
    expect(within(list).getByText("held.epub")).toBeTruthy();
    expect(within(list).getByText("to read/later/Eric.azw3")).toBeTruthy();
  });

  it("names none when none was left, and an older answer without the list is read as none", async () => {
    open(undefined);
    await screen.findByRole("heading", { name: "What the last reading found" });
    expect(screen.queryByText(/could not be taken in/)).toBeNull();
  });

  it("dresses “Keep both changes” and “Add it as a book” as the main buttons they are", async () => {
    open([]);
    const both = await screen.findByRole("button", { name: "Keep both changes" });
    expect(both.className).toBe("primary");
    expect(screen.getByRole("button", { name: "Add it as a book" }).className).toBe("primary");
    // and every button of the page has a kind
    for (const button of screen.getAllByRole("button")) expect(button.className, button.textContent ?? "").toMatch(/\b(primary|secondary)\b/);
  });
});
