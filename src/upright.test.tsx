// @vitest-environment jsdom
// What stands on a bookcase stops short of its right upright (2026-12-28: the last cover of each row
// stood 10 pixels over it, the wall alone having been forgotten). The page has no layout here: the
// stylesheet is read for the room it keeps, and the walls for the room they take.
import "./testing/window";
import { WINDOW } from "./testing/window";
import { readFileSync, readdirSync } from "node:fs";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { render } from "@testing-library/react";
import { useRef } from "react";
import { mockConvertFileSrc } from "@tauri-apps/api/mocks";
import { CoverGrid, EmptyWall, measure } from "./components/CoverGrid";
import { GroupedWall } from "./components/GroupedWall";
import { COVER_WIDTH } from "./design";
import { heldLines } from "./lines";
import { NOTHING } from "./selection";
import { madeUpBooks } from "./testing/backend";
import type { LibraryView } from "./types";

// (from the repository, where the tests run: under jsdom this file has no address of its own)
const folder = "src/styles/";
const CSS = readdirSync(folder)
  .map((file) => readFileSync(folder + file, "utf8"))
  .join("\n")
  .replace(/\/\*[\s\S]*?\*\//g, "")
  .replace(/\s+/g, " ");

const BOOKS = madeUpBooks(40);
const IDS = BOOKS.map((b) => b.id);
const LIB: LibraryView = { folder: "D:/Books", folderReachable: true, importedAt: 1, thumbsDir: "D:/Data/thumbs", books: BOOKS.length, loadMs: 1 };
const HELD = heldLines(BOOKS);

function Walls() {
  const scrollRef = useRef<HTMLElement>(null);
  const books = { lib: LIB, lines: HELD, scrollRef, onOpen: () => {}, selection: NOTHING, onSelection: () => {} };
  return (
    <main ref={scrollRef}>
      <CoverGrid {...books} ids={IDS} />
      <GroupedWall {...books} by="author" grouped={{ groups: [{ name: "Somebody", count: IDS.length }], ids: IDS, books: IDS.length, ranked: false, corrected: [] }} />
      <EmptyWall />
    </main>
  );
}

describe("what stands on a bookcase, clear of its right upright", () => {
  let room: HTMLStyleElement;
  beforeEach(() => {
    mockConvertFileSrc("windows");
    room = document.head.appendChild(document.createElement("style"));
  });
  afterEach(() => room.remove());

  /** How tall each wall's covers are, one row of each. */
  const heights = (container: HTMLElement) => [...container.querySelectorAll(".cover-grid")].map((wall) => wall.querySelector<HTMLElement>(".cover-row")!.style.getPropertyValue("--cover-height"));
  const tall = (width: number) => `${Math.round(measure(width, COVER_WIDTH.medium, false).cardWidth * 1.5)}px`;

  it("counts the room a wall keeps at its end out of its covers' width: the wall, grouped, empty", () => {
    room.textContent = ".cover-grid { padding-right: 22px; }";
    const { container } = render(<Walls />);
    expect(tall(WINDOW.width - 22)).not.toBe(tall(WINDOW.width));
    expect(heights(container)).toEqual([0, 0, 0].map(() => tall(WINDOW.width - 22)));
  });

  it("gives the covers the whole width where nothing is kept", () => {
    const { container } = render(<Walls />);
    expect(heights(container)).toEqual([0, 0, 0].map(() => tall(WINDOW.width)));
  });

  it("keeps that room for the wall, its rows and its groups' heads, on wood and on metal", () => {
    const rule = /([^{}]*)\{ padding-inline-end: var\(--case-clear\); \}/.exec(CSS)?.[1] ?? "";
    expect(rule).toContain('[data-furniture="wood"]');
    expect(rule).toContain('[data-furniture="metal"]');
    expect(rule).toMatch(/\.cover-grid\.shelves[^,{ ]*[,)]/);
    expect(rule).toMatch(/> :is\(\.cover-row, \.wall-group-row\)/);
  });

  it("says once how wide it is", () => {
    // (spelled five times until then, and forgotten for the wall)
    expect(CSS.split("var(--case-depth) + var(--upright) - var(--case-pad)")).toHaveLength(2);
  });
});
