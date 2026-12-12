// Files dropped on a part of the window that takes them itself, not added to the library: a
// book's page, where a file dropped is attached to the book (session 39 of the audit).
//
// The window's own drop (`useAdding.ts`) asks here first, with where the files are.

/** The part that takes them: where it is on the screen, and what it does with them. */
export interface DropTaker {
  at: () => DOMRect | null;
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

/** Whether a point of the window (in the system's pixels, as Tauri gives it) is on the part that takes the files. */
function inside(position: { x: number; y: number } | undefined): boolean {
  const rect = taker?.at();
  if (!rect || !position) return false;
  const [x, y] = [position.x / devicePixelRatio, position.y / devicePixelRatio];
  return x >= rect.left && x <= rect.right && y >= rect.top && y <= rect.bottom;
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
