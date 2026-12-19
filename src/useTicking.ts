// The boxes of a list ticked one by one or by runs (session N4 of the audit): Shift and a click,
// Shift and the arrows, Shift and Space, as on the library's wall. Used by the e-reader's books to
// send (the list, and the covers side by side) and by the books to organize. A click with Shift
// selects no text: the rows are not selectable (`.reader-row` in `styles/09-readers.css`), a cover's button
// keeps its press.
import { useRef, type Dispatch, type KeyboardEvent, type MouseEvent, type SetStateAction } from "react";
import { NO_RUN, ticked, type Run } from "./selection";

/** The attribute that names a box's book. */
export const BOX = "data-book";
/** The attribute of the element that holds the boxes: the arrows go from one box to the next in it. */
export const BOXES = "data-boxes";

/**
 * `order` is every line of the list in the order shown, drawn or not; `can` says which a run may
 * tick. A box carries `box(id)`; the element holding them `{ [BOXES]: "" }`.
 */
export function useTicking(picked: ReadonlySet<number>, setPicked: Dispatch<SetStateAction<Set<number>>>, order: readonly number[], can: (id: number) => boolean = () => true) {
  const run = useRef<Run>(NO_RUN);
  // Shift held when the box was clicked: a checkbox's change does not say it
  const shift = useRef(false);
  const tick = (id: number, more: { run: boolean; keys?: boolean; from?: number | null }) => {
    const next = ticked(picked, run.current, order, id, { ...more, can });
    run.current = next.run;
    setPicked(next.ids);
  };

  /** The arrows go from box to box; with Shift they draw the run, and Shift and Space ticks it. */
  const onKeyDown = (id: number) => (e: KeyboardEvent<HTMLElement>) => {
    shift.current = false;
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    if (e.key === " " && e.shiftKey) {
      e.preventDefault();
      tick(id, { run: true });
      return;
    }
    const step = ({ ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 } as Record<string, number>)[e.key];
    const list = e.currentTarget.closest(`[${BOXES}]`);
    if (!step || !list) return;
    const boxes = [...list.querySelectorAll<HTMLElement>(`[${BOX}]:not(:disabled)`)];
    const to = boxes[boxes.indexOf(e.currentTarget) + step];
    if (!to) return;
    e.preventDefault();
    to.focus();
    // (from the last line ticked or taken out alone, as on the wall; from here when there is none)
    if (e.shiftKey) tick(Number(to.getAttribute(BOX)), { run: true, keys: true, from: id });
  };

  return {
    /** What a checkbox of the list carries. */
    checkbox: (id: number) => ({
      [BOX]: id,
      // (a click on the line reaches the box with the keys held)
      onClick: (e: MouseEvent) => {
        shift.current = e.shiftKey;
      },
      onChange: () => {
        const withShift = shift.current;
        shift.current = false;
        tick(id, { run: withShift });
      },
      onKeyDown: onKeyDown(id),
    }),
    /** What a button that ticks (a cover) carries. */
    button: (id: number) => ({
      [BOX]: id,
      onMouseDown: (e: MouseEvent) => {
        if (e.shiftKey) e.preventDefault();
      },
      onClick: (e: MouseEvent) => tick(id, { run: e.shiftKey }),
      onKeyDown: onKeyDown(id),
    }),
  };
}
