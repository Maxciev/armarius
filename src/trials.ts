// What an assistant tries on the window (docs/CONNECTOR.md, "A theme" and "The layout"): one thing
// at a time, a theme or a layout, shown on a page of made-up books (`components/Specimen.tsx`) and
// written nowhere. It ends by the user's press on the page's bar, at the assistant's word, or when
// the assistant goes; another trial takes its place. Here is what the two have in common: which is
// on, whether the assistant asks to keep it, how the last of each ended, and the page's picture.
//
// Read with the tools (`windowTools.ts`): nothing of it is in the window's first file.

import { shownDesign } from "./design";
import { tellTrial } from "./theme";

export type Kind = "theme" | "layout";

/** The trial there is, and how the window is given back. */
let current: { kind: Kind; back: () => void } | null = null;
/** How the last trial of each kind ended, for an assistant that would keep it after that. */
const ended: Record<Kind, string> = { theme: "nothing was tried", layout: "nothing was tried" };
/** Whether the assistant asked that what is tried be kept: the bar says it (`watchTrial`). */
let asks = false;
export const keepAsked = (): boolean => asks;
/** Counted up each time the window changes what it shows for a trial: see `pictured`. */
let turn = 0;

/** A trial begins, or changes what it shows; one of the other kind ends. Called before the window wears it. */
export function begin(kind: Kind, back: () => void): void {
  if (current && current.kind !== kind) finish(current.kind, "something else was tried in its place");
  current = { kind, back };
  asks = false;
  turn++;
}

/** The trial of this kind is over, and the window given back as it was; false when there was none. */
export function finish(kind: Kind, why: string): boolean {
  if (current?.kind !== kind) return false;
  const { back } = current;
  current = null;
  ended[kind] = why;
  asks = false;
  turn++;
  back();
  return true;
}

export const noTrial = (kind: Kind) => ({ code: "connectorNoTrial", detail: ended[kind] });

/**
 * An assistant keeps nothing (docs/CONNECTOR.md, decision 5): it asks, and the bar says so; the
 * user's press is what keeps.
 */
export function askToKeep(kind: Kind): void {
  if (current?.kind !== kind) throw noTrial(kind);
  asks = true;
  tellTrial();
}

const frame = () =>
  new Promise<void>((done) => {
    // (a window that is minimized draws no frame)
    const late = setTimeout(done, 100);
    requestAnimationFrame(() => {
      clearTimeout(late);
      done();
    });
  });

/**
 * `picture`: answers once the page that shows the trial is drawn whole, its letters and its
 * materials come; what takes the picture (the Rust side) comes after. Only that page is ever
 * pictured: it holds nothing of the user's library. The trial may end while the picture is being
 * taken, and the window be itself again on it: `pictured` says whether it did, and a picture is
 * thrown away unless the page was there from before it to after it.
 */
async function readyForPicture(): Promise<{ turn: number; zoom: number }> {
  const page = () => document.querySelector<HTMLElement>(".specimen");
  for (let i = 0; i < 40 && current && !page(); i++) await new Promise((done) => setTimeout(done, 50));
  if (!current || !page()) throw noTrial(current?.kind ?? "theme");
  await document.fonts?.ready;
  await Promise.all([...document.querySelectorAll<HTMLImageElement>(".specimen img")].map((img) => img.decode?.().catch(() => {})));
  // (nothing moves meanwhile: a title caught as it flickers would be judged so)
  page()?.setAttribute("data-still", "");
  await frame();
  await frame();
  // (a theme is pictured at the interface's usual size, whatever the user's; a layout at its own, which it may be trying)
  return { turn, zoom: current?.kind === "layout" ? 1 : shownDesign().size / 100 };
}

/** What the bridge asks of the page's picture, by its kind (`connector.ts`). */
export const PICTURE_KINDS: Record<string, (payload: unknown) => unknown> = {
  picture: () => readyForPicture(),
  pictured: (payload) => {
    const page = document.querySelector(".specimen");
    page?.removeAttribute("data-still");
    return { whole: (payload as { turn?: unknown } | null)?.turn === turn && !!page };
  },
};
