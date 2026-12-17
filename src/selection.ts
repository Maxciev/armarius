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

/**
 * Where a run of boxes ticked with Shift starts, what was ticked before it and whether it ticks or
 * takes out: a second Shift and a click (or arrow) redraws the run from there, so it grows and
 * shrinks. `made` is what the last run left: once what is ticked is no longer that (a box ticked
 * alone, the list cleared, books sent), a new run starts from what is ticked now.
 */
export interface Run {
  anchor: number | null;
  base: ReadonlySet<number> | null;
  made: ReadonlySet<number> | null;
  on: boolean;
}

export const NO_RUN: Run = { anchor: null, base: null, made: null, on: true };

/**
 * A box of a list ticked (the e-reader's books to send, the books to organize): alone, or with
 * `run` (Shift held) every line from the last one clicked to this one, in the order shown, lines
 * not drawn yet included, as `ranged` does on the wall. The run is ticked, or taken out when the
 * line clicked was ticked; with `keys` (Shift and the arrows) it does what was done to the line it
 * starts from. Lines that `can` refuses (a reader cannot take them) are passed over.
 */
export function ticked(
  ids: ReadonlySet<number>,
  run: Run,
  order: readonly number[],
  id: number,
  more: { run?: boolean; keys?: boolean; from?: number | null; can?: (id: number) => boolean } = {},
): { ids: Set<number>; run: Run } {
  const can = more.can ?? (() => true);
  if (!more.run) {
    const next = new Set(ids);
    if (!next.delete(id) && can(id)) next.add(id);
    return { ids: next, run: { anchor: id, base: null, made: null, on: next.has(id) } };
  }
  const start = [run.anchor, more.from].find((x): x is number => x != null && order.includes(x)) ?? id;
  const [a, b] = [order.indexOf(start), order.indexOf(id)];
  if (b < 0) return { ids: new Set(ids), run };
  const going = run.made === ids && run.base !== null;
  const base = going ? run.base! : ids;
  const on = going ? run.on : more.keys ? run.anchor === null || ids.has(start) : !ids.has(id);
  const next = new Set(base);
  for (const one of order.slice(Math.min(a, b), Math.max(a, b) + 1)) {
    if (!on) next.delete(one);
    else if (can(one)) next.add(one);
  }
  return { ids: next, run: { anchor: start, base, made: next, on } };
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
