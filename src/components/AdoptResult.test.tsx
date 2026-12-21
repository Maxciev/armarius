// @vitest-environment jsdom
// What taking a folder as the library says once it is done. "You no longer need the program you
// used to manage it" is said of a calibre library alone: a plain folder of books had no program
// (session 75a of the audit; until then it was said of both).
import "../testing/window";
import { describe, expect, it } from "vitest";
import { render, screen } from "@testing-library/react";
import "../i18n";
import { AdoptResult } from "./AdoptResult";
import type { AdoptReport } from "../types";

const report = (kind: AdoptReport["kind"], more: Partial<AdoptReport> = {}): AdoptReport => ({
  kind,
  books: 2,
  kept: 0,
  moved: 2,
  missingFiles: [],
  failed: [],
  duplicates: [],
  cancelled: false,
  seconds: 1,
  view: null,
  ...more,
});

const PROGRAM = /no longer need the program you used/;

describe("what a taking in says at its end", () => {
  it("says of a calibre library that its program is no longer needed", () => {
    render(<AdoptResult report={report("calibre", { moved: 0 })} onClose={() => {}} onOrganize={() => {}} />);
    expect(screen.getByText(PROGRAM)).toBeTruthy();
  });

  it("says nothing of a program for a plain folder of books", () => {
    render(<AdoptResult report={report("books")} onClose={() => {}} onOrganize={() => {}} />);
    expect(screen.getByText(/Your library is ready: 2 books/)).toBeTruthy();
    expect(screen.queryByText(PROGRAM)).toBeNull();
  });

  it("names, for a folder of books, the file that could not be taken in", () => {
    const failed = [{ book: 0, title: "D:\\Books\\held.epub", detail: "used by another process" }];
    render(<AdoptResult report={report("books", { books: 1, moved: 1, failed })} onClose={() => {}} onOrganize={() => {}} />);
    expect(screen.getByText("1 book could not be taken in:")).toBeTruthy();
    expect(screen.getByText("held.epub")).toBeTruthy();
  });
});
