import { describe, expect, it } from "vitest";
import { nextIndex } from "./keys";

describe("the arrows on the wall", () => {
  // 10 books in 4 columns:  0 1 2 3 / 4 5 6 7 / 8 9
  const on = (key: string, at: number, more = {}) => nextIndex(key, at, 10, 4, more);

  it("moves along a row and from one row to the next", () => {
    expect(on("ArrowRight", 0)).toBe(1);
    expect(on("ArrowRight", 3)).toBe(4);
    expect(on("ArrowLeft", 4)).toBe(3);
    expect(on("ArrowDown", 1)).toBe(5);
    expect(on("ArrowUp", 5)).toBe(1);
  });

  it("stops at the ends", () => {
    expect(on("ArrowLeft", 0)).toBeNull();
    expect(on("ArrowRight", 9)).toBeNull();
    expect(on("ArrowUp", 2)).toBeNull();
    expect(on("ArrowDown", 9)).toBeNull();
  });

  it("goes down onto the last book when the last row is short", () => {
    expect(on("ArrowDown", 6)).toBe(9);
    expect(on("ArrowDown", 4)).toBe(8);
  });

  it("turns left and right round where text runs from the right", () => {
    expect(on("ArrowLeft", 0, { rtl: true })).toBe(1);
    expect(on("ArrowRight", 1, { rtl: true })).toBe(0);
  });

  it("goes to the ends of the row, or of the wall with Ctrl", () => {
    expect(on("Home", 6)).toBe(4);
    expect(on("End", 4)).toBe(7);
    expect(on("End", 8)).toBe(9);
    expect(on("Home", 6, { ctrl: true })).toBe(0);
    expect(on("End", 1, { ctrl: true })).toBe(9);
  });

  it("moves by a window's worth of rows, staying in its column", () => {
    expect(on("PageDown", 1, { page: 2 })).toBe(9);
    expect(on("PageUp", 9, { page: 2 })).toBe(1);
    expect(on("PageUp", 6, { page: 5 })).toBe(2);
  });

  it("leaves other keys alone, and an empty wall", () => {
    expect(on("a", 0)).toBeNull();
    expect(nextIndex("ArrowDown", 0, 0, 4)).toBeNull();
  });
});

describe("the arrows in the table", () => {
  const on = (key: string, at: number, more = {}) => nextIndex(key, at, 30, 1, more);

  it("moves up and down, and to both ends", () => {
    expect(on("ArrowDown", 0)).toBe(1);
    expect(on("ArrowUp", 0)).toBeNull();
    expect(on("End", 3)).toBe(29);
    expect(on("Home", 3)).toBe(0);
    expect(on("PageDown", 3, { page: 10 })).toBe(13);
    expect(on("PageUp", 3, { page: 10 })).toBe(0);
  });
});
