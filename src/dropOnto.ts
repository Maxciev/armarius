// Files dropped on a part of the window that takes them itself, not added to the library: a
// book's page, where a file dropped is attached to the book (session 39 of the audit).
//
// The window's own drop (`useAdding.ts`) asks here first, with where the files are. The part
// takes them only where it is the one seen: the book's page stays laid out under the book being
// read, and a file dropped on the reader is added to the library (session 75d of the audit).

/** The part that takes them: the element it is drawn in, and what it does with them. */
export interface DropTaker {
  at: () => Element | null;
  /** The files are over it (true), or left it (false). */
  over: (over: boolean) => void;
  take: (paths: string[]) => void;
}

let taker: DropTaker | null = null;

/** Takes the files dropped on this part, until the function given back is called. */
export function takeDrops(next: DropTaker): () => void {
  taker = next;
  return () => {
    if (taker === next) {
      taker.over(false);
      taker = null;
    }
  };
}

/**
 * Whether a point of the window (in the system's pixels, as Tauri gives it) is on the part that
 * takes the files, and that part is what is seen there: not under the reader, a dialog or anything
 * else drawn over it (the browser's own hit test, which passes over what is `inert`).
 */
function inside(position: { x: number; y: number } | undefined): boolean {
  const element = taker?.at();
  if (!element || !position) return false;
  const rect = element.getBoundingClientRect();
  const [x, y] = [position.x / devicePixelRatio, position.y / devicePixelRatio];
  if (!(x >= rect.left && x <= rect.right && y >= rect.top && y <= rect.bottom)) return false;
  // (a page that lays nothing out has no hit test: the rectangle alone is all there is)
  if (typeof document.elementFromPoint !== "function") return true;
  const top = document.elementFromPoint(x, y);
  return !!top && element.contains(top);
}

/** Files are over the window at this point: true when a part takes them there (the window does not offer to add them). */
export function dropOver(position: { x: number; y: number } | undefined): boolean {
  const on = inside(position);
  taker?.over(on);
  return on;
}

/** Files dropped at this point: true when a part took them. */
export function dropTaken(paths: string[], position: { x: number; y: number } | undefined): boolean {
  if (!taker || !inside(position)) {
    taker?.over(false);
    return false;
  }
  taker.over(false);
  taker.take(paths);
  return true;
}

/** The files left the window. */
export function dropLeft(): void {
  taker?.over(false);
}
