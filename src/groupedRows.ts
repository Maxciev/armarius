// How the groups of the wall stand on its shelves, and where the arrows lead there. The small ones
// (those a shelf can hold) one after the other on the same shelf, none cut in two and none moved to
// fill a gap; a longer one on shelves of its own. For the wall (`components/GroupedWall.tsx`) and
// for the page where a layout is tried (`components/SpecimenLibrary.tsx`).

import { nextIndex } from "./keys";

/** Books of one group, side by side on a shelf: `from` is the first one's place in the answer, `col` where it stands, `span` how many covers wide its name can be. */
export interface Run {
  group: number;
  from: number;
  count: number;
  col: number;
  span: number;
}

/** The names over a shelf; `small`: of groups that hold on it (a longer group's name is alone, and folds it). */
export interface HeadRow {
  head: true;
  small: boolean;
  runs: Run[];
}

/** A shelf: the books shown from the `at`th, and its place among the rows. */
export interface Shelf {
  head: false;
  small: boolean;
  runs: Run[];
  at: number;
  count: number;
  row: number;
}

export type WallRow = HeadRow | Shelf;

/**
 * The rows of the wall grouped, `cols` covers to a shelf: names, then books. `counts` is how many
 * books each group has, in order. Also the shelves alone, and the row of each group's name. A
 * group that holds on a shelf does not fold: it would give back one cover's room.
 */
export function shelveGroups(counts: readonly number[], cols: number, folded: (group: number) => boolean) {
  const rows: WallRow[] = [];
  const shelves: Shelf[] = [];
  const heads: number[] = [];
  let shown = 0;
  const stand = (runs: Run[], small: boolean, count: number) => {
    const shelf: Shelf = { head: false, small, runs, at: shown, count, row: rows.length };
    rows.push(shelf);
    shelves.push(shelf);
    shown += count;
    return shelf;
  };
  // the shelf of small groups that may have room left
  let last: Shelf | null = null;
  let from = 0;
  counts.forEach((count, group) => {
    if (count <= cols) {
      if (last && last.count + count <= cols) {
        const before = last.runs[last.runs.length - 1];
        before.span = last.count - before.col;
        last.runs.push({ group, from, count, col: last.count, span: cols - last.count });
        last.count += count;
        shown += count;
      } else {
        // (the names over a shelf are those of the books on it)
        const runs = [{ group, from, count, col: 0, span: cols }];
        rows.push({ head: true, small: true, runs });
        last = stand(runs, true, count);
      }
      heads.push(last.row - 1);
    } else {
      last = null;
      heads.push(rows.length);
      rows.push({ head: true, small: false, runs: [{ group, from, count, col: 0, span: cols }] });
      if (!folded(group))
        for (let done = 0; done < count; done += cols) {
          const some = Math.min(cols, count - done);
          stand([{ group, from: from + done, count: some, col: 0, span: cols }], false, some);
        }
    }
    from += count;
  });
  return { rows, shelves, heads };
}

/** The shelf the `at`th book shown stands on. */
export function shelfAt(shelves: readonly Shelf[], at: number): number {
  let low = 0;
  let high = shelves.length - 1;
  while (low < high) {
    const middle = (low + high + 1) >> 1;
    if (shelves[middle].at <= at) low = middle;
    else high = middle - 1;
  }
  return low;
}

/** As `nextIndex`, on shelves that do not all hold as many books: up and down lead to the book just above and just below, or to the shelf's last. */
export function alongShelves(key: string, at: number, shelves: readonly Shelf[], more: { page?: number; rtl?: boolean; ctrl?: boolean } = {}): number | null {
  if (!shelves.length) return null;
  const lastShelf = shelves.length - 1;
  const end = shelves[lastShelf].at + shelves[lastShelf].count;
  const on = shelfAt(shelves, at);
  const page = Math.max(1, more.page ?? 1);
  const move = { ArrowDown: 1, ArrowUp: -1, PageDown: page, PageUp: -page }[key];
  let to: number;
  if (move !== undefined) {
    const shelf = shelves[Math.max(0, Math.min(lastShelf, on + move))];
    // (a page down from the last shelf: onto the last book, as on the wall)
    to = key === "PageDown" && on === lastShelf ? end - 1 : shelf.at + Math.min(at - shelves[on].at, shelf.count - 1);
  } else if (key === "Home" && !more.ctrl) to = shelves[on].at;
  else if (key === "End" && !more.ctrl) to = shelves[on].at + shelves[on].count - 1;
  else return nextIndex(key, at, end, 1, more);
  return to === at ? null : to;
}
