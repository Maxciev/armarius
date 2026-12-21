// Sharp covers. A cover's first thumbnail is 360 pixels tall: on a screen of 2× the usual size
// draws it some 400 pixels tall, and every size above it more, so the covers are soft there. A
// cover drawn taller than its thumbnail asks for a sharp one (`covers_sharp`, see `library.rs`),
// once the page has stopped moving and only for the covers it shows: nothing is asked while the
// wall scrolls. The sharp picture is decoded before it takes the first one's place: the cover
// sharpens, it never flashes empty.

import { useEffect, useState, type RefObject } from "react";
import { convertFileSrc, invoke } from "@tauri-apps/api/core";

/** The first thumbnail's height (`THUMB_HEIGHT` in `library.rs`). */
export const PLAIN_HEIGHT = 360;
/** How long the page stays still before the covers it shows are made sharp. */
const STILL_MS = 250;

/** What `covers_sharp` answers for a book (`library::Sharp`). */
interface Sharp {
  id: number;
  /** 0: the cover allows nothing sharper; null: not made (a later question came first). */
  height: number | null;
  path: string | null;
}

/** What is known of a cover, by its first thumbnail's address: the sharp one's, and how tall. */
interface Known {
  height: number;
  url: string | null;
  /** As tall as the cover allows: no taller one is asked for. */
  utmost: boolean;
}

/** A cover drawn: its box, its book, its first thumbnail, and how to show a sharp picture in its place. */
interface Drawn {
  box: HTMLElement;
  id: number;
  plain: string;
  /** The sharp picture it shows, or null: its first thumbnail. */
  shown: string | null;
  show: (url: string | null) => void;
}

const drawn = new Set<Drawn>();
const known = new Map<string, Known>();
/** How many times a cover's sharp picture was lost, its file gone (`sharpLost`), by its first thumbnail's address. */
const lost = new Map<string, number>();
let still: ReturnType<typeof setTimeout> | undefined;
let listening = false;

/**
 * The sharp picture's address: its file's, with the first one's version (a cover changed asks
 * again), and how many times it was lost (one made anew is not the one that failed).
 */
export function sharpUrl(plain: string, path: string, height: number): string {
  const version = plain.includes("?") ? plain.slice(plain.indexOf("?") + 1) : "";
  const again = lost.get(plain);
  return `${convertFileSrc(path)}?${version ? `${version}&` : ""}${again ? `r=${again}&` : ""}h=${height}`;
}

/** How tall a box is drawn, in pixels of the screen. */
function pixelsTall(box: HTMLElement): number {
  return Math.ceil(box.offsetHeight * (window.devicePixelRatio || 1));
}

/** Whether a box is in the window, in part at least. */
function inSight(box: HTMLElement): boolean {
  if (!box.isConnected) return false;
  const r = box.getBoundingClientRect();
  return r.height > 0 && r.bottom > 0 && r.right > 0 && r.top < window.innerHeight && r.left < window.innerWidth;
}

/** Decodes a picture before it is shown. False when it cannot be. */
async function decoded(url: string): Promise<boolean> {
  const img = new Image();
  img.src = url;
  try {
    await img.decode();
    return true;
  } catch {
    return false;
  }
}

/** Asks again once the page is still. */
function later() {
  clearTimeout(still);
  still = setTimeout(() => void sharpen(), STILL_MS);
}

function listen() {
  if (listening) return;
  listening = true;
  // (any scroll of the page, the wall's or another's; a window resized, or moved to another screen)
  document.addEventListener("scroll", later, { capture: true, passive: true });
  window.addEventListener("resize", later);
}

/**
 * Makes sharp the covers in sight that are drawn taller than their first thumbnail, and gives the
 * first one back to those now drawn no taller. Exported for the tests.
 */
export async function sharpen(): Promise<void> {
  const asks = new Map<number, { height: number; plain: string }>();
  for (const card of drawn) {
    if (!inSight(card.box)) continue;
    const tall = pixelsTall(card.box);
    if (tall <= PLAIN_HEIGHT) {
      card.show(null);
      continue;
    }
    const k = known.get(card.plain);
    if (k && (k.height >= tall || k.utmost)) {
      // (decoded first: a cover that showed its first thumbnail sharpens, it does not flash; one
      // that cannot be decoded any more has lost its file, and is asked for again)
      if (k.url && card.shown !== k.url) void decoded(k.url).then((ok) => (ok ? card.show(k.url) : sharpLost(card.plain, k.url!)));
      else if (!k.url) card.show(null);
      continue;
    }
    asks.set(card.id, { height: tall, plain: card.plain });
  }
  if (!asks.size) return;
  let answers: Sharp[];
  try {
    answers = await invoke<Sharp[]>("covers_sharp", { asks: [...asks].map(([id, a]) => ({ id, height: a.height })) });
  } catch {
    return;
  }
  // (no answer to read: a window that does not make them)
  if (!Array.isArray(answers)) return;
  await Promise.all(
    answers.map(async (answer) => {
      const asked = asks.get(answer.id);
      if (!asked || answer.height === null) return;
      const url = answer.height > 0 && answer.path ? sharpUrl(asked.plain, answer.path, answer.height) : null;
      if (url && !(await decoded(url))) return;
      known.set(asked.plain, { height: url ? answer.height : 0, url, utmost: answer.height < asked.height });
      for (const card of drawn) if (card.plain === asked.plain && pixelsTall(card.box) > PLAIN_HEIGHT) card.show(url);
    }),
  );
}

/**
 * A sharp picture that cannot be shown: its file is gone (the sharp thumbnails are kept within a
 * limit on the disk, those not seen for longest going first, and the wall of 10,000 books looked
 * through takes more than it). Its covers show their first thumbnail, and it is asked for again
 * once the page is still: the window makes it anew, under an address of its own (the one that
 * failed is not taken from the browser's memory). False when it is not the one known (nothing done).
 */
export function sharpLost(plain: string, url: string): boolean {
  if (known.get(plain)?.url !== url) return false;
  known.delete(plain);
  lost.set(plain, (lost.get(plain) ?? 0) + 1);
  for (const card of drawn) if (card.plain === plain) card.show(null);
  later();
  return true;
}

/** Forgets every sharp picture known, and every cover drawn: for the tests. */
export function forgetSharp() {
  drawn.clear();
  known.clear();
  lost.clear();
  clearTimeout(still);
}

/**
 * The sharp picture to show in a cover's place, once there is one: null until then, and while the
 * cover is drawn no taller than its first thumbnail. `box` is the cover's box; `plain`, its first
 * thumbnail's address.
 */
export function useSharp(box: RefObject<HTMLElement | null>, id: number, plain: string | null): string | null {
  // (a cover made sharp already, drawn again as the wall scrolls back, comes sharp at once: its
  // first thumbnail is not decoded again beside it)
  const [sharp, setSharp] = useState<{ plain: string | null; url: string | null }>(() => ({ plain, url: plain ? (known.get(plain)?.url ?? null) : null }));
  useEffect(() => {
    const el = box.current;
    if (!el || !plain) return;
    listen();
    const card: Drawn = {
      box: el,
      id,
      plain,
      shown: known.get(plain)?.url ?? null,
      show: (url) => {
        card.shown = url;
        setSharp((now) => (now.plain === plain && now.url === url ? now : { plain, url }));
      },
    };
    drawn.add(card);
    later();
    return () => {
      drawn.delete(card);
    };
  }, [box, id, plain]);
  // (a first thumbnail changed, its cover with it: the sharp one of the old cover is not shown)
  return sharp.plain === plain ? sharp.url : plain ? (known.get(plain)?.url ?? null) : null;
}
