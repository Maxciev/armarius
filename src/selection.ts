// The books chosen on the wall or in the table: Ctrl and Shift with a click, Ctrl+A, the keyboard.

export interface Selection {
  ids: ReadonlySet<number>;
  /** Where a range starts: the book last chosen alone. */
  anchor: number | null;
}

export const NOTHING: Selection = { ids: new Set(), anchor: null };

/** Ctrl and a click: the book joins those chosen, or leaves them. */
export function toggled(selection: Selection, id: number): Selection {
  const ids = new Set(selection.ids);
  if (!ids.delete(id)) ids.add(id);
  return { ids, anchor: id };
}

/**
 * Shift and a click: every book from where the range starts to this one, in the order shown.
 * The range starts at the book last chosen alone, or at `from` (the book the keyboard was on)
 * when none was. With `keep` (Ctrl held too) the range is added to what was chosen.
 */
export function ranged(selection: Selection, order: readonly number[], id: number, more: { from?: number | null; keep?: boolean } = {}): Selection {
  const start = [selection.anchor, more.from].find((x): x is number => x != null && order.includes(x)) ?? id;
  const [a, b] = [order.indexOf(start), order.indexOf(id)];
  if (b < 0) return selection;
  const ids = new Set(more.keep ? selection.ids : []);
  for (const one of order.slice(Math.min(a, b), Math.max(a, b) + 1)) ids.add(one);
  return { ids, anchor: start };
}

/** Ctrl+A: every book shown. */
export function allOf(order: readonly number[]): Selection {
  return { ids: new Set(order), anchor: null };
}

/** The selection without the books that are no longer shown (removed, filtered out). */
export function among(selection: Selection, shown: ReadonlySet<number>): Selection {
  if ([...selection.ids].every((id) => shown.has(id))) return selection;
  const ids = new Set([...selection.ids].filter((id) => shown.has(id)));
  return { ids, anchor: selection.anchor !== null && shown.has(selection.anchor) ? selection.anchor : null };
}

/**
 * What an action asked on one book applies to: all the books chosen when it is one of them,
 * that book alone otherwise (as in a file manager).
 */
export function targets(selection: Selection, id: number): number[] {
  return selection.ids.has(id) ? [...selection.ids] : [id];
}
