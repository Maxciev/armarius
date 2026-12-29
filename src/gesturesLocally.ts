// The journal of gestures (`folder/undo.rs`) without the Rust side: what the two stand-ins
// (`devMock.ts`, `testing/backend.ts`) share of it.

interface Kept {
  number: number;
  what: { kind: string };
  ids: number[];
  done: boolean;
}

/**
 * Kinds whose way back does not look at the whole card. (The Rust side refuses an attached file the
 * card no longer names, another having taken its place; the stand-ins hold no files to tell it by.)
 */
const APART = ["shelfOn", "shelfOff", "attach"];

/**
 * Whether the gesture cannot be turned now, asked for by the button of its message: another on one
 * of its books comes first (one made since and still done, to take it back; one made before and
 * still taken back, to do it again). The card is not as the gesture left it: it is refused, and
 * keeps its turn. (The Rust side refuses the book, and turns the others; here, the whole gesture.)
 */
export function notItsTurn(gestures: Kept[], gesture: Kept, back: boolean): boolean {
  const first = (g: Kept) => g.done === back && (back ? g.number > gesture.number : g.number < gesture.number);
  return !APART.includes(gesture.what.kind) && gestures.some((g) => first(g) && !APART.includes(g.what.kind) && g.ids.some((id) => gesture.ids.includes(id)));
}
