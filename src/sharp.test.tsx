// @vitest-environment jsdom
// Sharp covers (sharp.ts): a cover drawn taller than its first thumbnail asks for a sharp one,
// once the page is still and only when in sight, and shows it once decoded.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render } from "@testing-library/react";
import { clearMocks, mockConvertFileSrc, mockIPC } from "@tauri-apps/api/mocks";
import { BookCard } from "./components/BookCard";
import "./i18n";
import { forgetSharp, sharpen, sharpUrl } from "./sharp";
import type { Book } from "./types";

const book = { id: 7, title: "Rocannon's World", authors: ["Ursula K. Le Guin"], hasCover: true, thumb: "card-7.jpg", customSeries: [] } as unknown as Book;
const PLAIN = "http://asset.localhost/thumbs/card-7.jpg?v=1-0";

/** The Rust side: what it was asked, and its answers by book (a height, or null: not made). */
function backend(height: (asked: number) => number | null) {
  const asked: { id: number; height: number }[][] = [];
  mockIPC((cmd, payload) => {
    if (cmd !== "covers_sharp") return undefined;
    const asks = (payload as { asks: { id: number; height: number }[] }).asks;
    asked.push(asks);
    return asks.map((a) => {
      const h = height(a.height);
      return { id: a.id, height: h, path: h ? `C:\\data\\thumbs\\sharp\\card-${a.id}.jpg` : null };
    });
  });
  return asked;
}

/** A window of `ratio` pixels of the screen to one of the page, where covers are `tall` high and in sight or not. */
function screen(ratio: number, tall: number, inSight = true) {
  Object.defineProperty(window, "devicePixelRatio", { configurable: true, value: ratio });
  vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockReturnValue(tall);
  const top = inSight ? 10 : 5000;
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockReturnValue({ top, bottom: top + tall, left: 10, right: 150, height: tall, width: 140, x: 10, y: top, toJSON: () => ({}) });
}

const img = (container: HTMLElement) => container.querySelector("img")!.getAttribute("src");

beforeEach(() => {
  mockConvertFileSrc("windows");
  // (jsdom decodes nothing: every picture is taken as decoded)
  Object.defineProperty(HTMLImageElement.prototype, "decode", { configurable: true, value: () => Promise.resolve() });
});

afterEach(() => {
  cleanup();
  forgetSharp();
  clearMocks();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe("sharp covers", () => {
  it("a cover drawn taller than its thumbnail on a screen of 2× is shown from a sharp picture", async () => {
    const asked = backend(() => 540);
    screen(2, 198);
    const { container } = render(<BookCard src={PLAIN} book={book} />);
    expect(img(container)).toBe(PLAIN);
    await act(sharpen);
    // asked as tall as it is drawn in pixels of the screen
    expect(asked).toEqual([[{ id: 7, height: 396 }]]);
    const sharp = img(container)!;
    expect(sharp).toBe(sharpUrl(PLAIN, "C:\\data\\thumbs\\sharp\\card-7.jpg", 540));
    // (the first one's version kept: a cover changed is asked for again)
    expect(sharp).toMatch(/\?v=1-0&h=540$/);
    // known: drawn again (the wall scrolled back), it comes sharp at once, and is not asked again
    cleanup();
    const again = render(<BookCard src={PLAIN} book={book} />);
    expect(img(again.container)).toBe(sharp);
    await act(sharpen);
    expect(asked).toHaveLength(1);
    expect(img(again.container)).toBe(sharp);
  });

  it("nothing is asked where the thumbnail is tall enough, nor for a cover out of sight", async () => {
    const asked = backend(() => 540);
    screen(1, 300);
    const { container } = render(<BookCard src={PLAIN} book={book} />);
    await act(sharpen);
    expect(img(container)).toBe(PLAIN);
    cleanup();
    screen(2, 198, false);
    render(<BookCard src={PLAIN} book={book} />);
    await act(sharpen);
    expect(asked).toEqual([]);
  });

  it("a cover no taller than its thumbnail is asked once, and keeps its thumbnail", async () => {
    const asked = backend(() => 0);
    screen(2, 198);
    const { container } = render(<BookCard src={PLAIN} book={book} />);
    await act(sharpen);
    await act(sharpen);
    expect(asked).toHaveLength(1);
    expect(img(container)).toBe(PLAIN);
  });

  it("a cover drawn taller later is asked for again; one not made (a later question came first) too", async () => {
    let answer: number | null = null;
    const asked = backend(() => answer);
    screen(2, 198);
    const { container } = render(<BookCard src={PLAIN} book={book} />);
    await act(sharpen);
    expect(img(container)).toBe(PLAIN);
    answer = 540;
    await act(sharpen);
    expect(img(container)).toMatch(/h=540$/);
    // a larger size of Settings
    screen(2, 354);
    answer = 720;
    await act(sharpen);
    expect(asked.map((a) => a[0].height)).toEqual([396, 396, 708]);
    expect(img(container)).toMatch(/h=720$/);
    // a smaller size: the first thumbnail again
    screen(2, 150);
    await act(sharpen);
    expect(img(container)).toBe(PLAIN);
  });

  it("a cover changed shows its new thumbnail, not the sharp picture of the old one", async () => {
    backend(() => 540);
    screen(2, 198);
    const { container, rerender } = render(<BookCard src={PLAIN} book={book} />);
    await act(sharpen);
    expect(img(container)).toMatch(/h=540$/);
    rerender(<BookCard src={`${PLAIN}.1`} book={book} />);
    expect(img(container)).toBe(`${PLAIN}.1`);
  });

  it("a sharp picture whose file is gone is asked for again, and shown under an address of its own", async () => {
    // (session 59: past 10,000 books looked through, the sharp thumbnails of the first are taken
    // off the disk by their limit; back at the top, those covers stayed soft for good)
    const asked = backend(() => 540);
    screen(2, 198);
    render(<BookCard src={PLAIN} book={book} />);
    await act(sharpen);
    const first = sharpUrl(PLAIN, "C:\\data\\thumbs\\sharp\\card-7.jpg", 540);
    cleanup();
    // drawn again (the wall scrolled back): the sharp picture known, at once; its file is gone
    const again = render(<BookCard src={PLAIN} book={book} />);
    expect(img(again.container)).toBe(first);
    fireEvent.error(again.container.querySelector("img")!);
    expect(img(again.container)).toBe(PLAIN);
    await act(sharpen);
    expect(asked).toHaveLength(2);
    expect(img(again.container)).toMatch(/\?v=1-0&r=1&h=540$/);
  });

  it("a sharp picture that cannot be decoded any more is asked for again", async () => {
    const asked = backend(() => 540);
    screen(2, 198);
    const { container } = render(<BookCard src={PLAIN} book={book} />);
    await act(sharpen);
    expect(img(container)).toMatch(/h=540$/);
    // a smaller size of Settings: the first thumbnail; then the usual one, the file gone meanwhile
    screen(2, 150);
    await act(sharpen);
    expect(img(container)).toBe(PLAIN);
    screen(2, 198);
    const decode = vi.fn((url: string) => (url.includes("r=") ? Promise.resolve() : Promise.reject(new Error("gone"))));
    Object.defineProperty(HTMLImageElement.prototype, "decode", {
      configurable: true,
      value(this: HTMLImageElement) {
        return decode(this.src);
      },
    });
    await act(sharpen);
    expect(img(container)).toBe(PLAIN);
    await act(sharpen);
    expect(asked).toHaveLength(2);
    expect(img(container)).toMatch(/r=1&h=540$/);
  });

  it("nothing is asked while the page scrolls: only once it has been still a moment", async () => {
    vi.useFakeTimers();
    const asked = backend(() => 540);
    screen(2, 198);
    render(<BookCard src={PLAIN} book={book} />);
    for (let i = 0; i < 5; i++) {
      document.dispatchEvent(new Event("scroll"));
      await act(() => vi.advanceTimersByTimeAsync(200));
    }
    expect(asked).toEqual([]);
    await act(() => vi.advanceTimersByTimeAsync(100));
    expect(asked).toHaveLength(1);
  });
});
