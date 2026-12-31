// How the Library's head lays out what it holds: its title, its controls (the view, the order,
// "Group by", the filters) and "Add books…". Beside the title while all of it fits there, or on a
// row of their own under it; the same whatever is shown, the wall or the table, a search or none:
// it goes by what each part is wide, and each keeps its width (lot D of `docs/DESIGN-AUDIT.md`).
//
// In a low window (`SHORT_UP_TO`) a row is worth more than a name: "Group by" goes in a "⋯", "Add
// books…" is a "+", then the order goes in the "⋯" too, before the controls take a second row.
// Elsewhere they take it first, and fold only where even a row of their own is too short. Last, in
// the narrowest window with the interface enlarged, the view goes in the "⋯" as well.

/** What is measured of the head, in CSS pixels: each part as wide as when it is drawn whole. */
export interface HeadMeasure {
  /** The window is low: one row is kept as long as it can be. */
  low: boolean;
  /** The room the head has across. */
  room: number;
  /** The space between the title, the controls and "Add books…". */
  gap: number;
  /** The space between two controls. */
  between: number;
  title: number;
  view: number;
  order: number;
  group: number;
  filters: number;
  add: number;
  /** The "⋯" that holds what is folded, and the "+" that stands for "Add books…". */
  more: number;
  plus: number;
}

export interface HeadLayout {
  /** The controls beside the title (1), or on a row under it (2). */
  rows: 1 | 2;
  /** What is in the "⋯": nothing (there is none), "Group by", the order too, or the view too. */
  fold: 0 | 1 | 2 | 3;
  /** "Add books…" is a "+". */
  plus: boolean;
  /** Even folded the controls are too long for their row: they go on several. */
  wrapped: boolean;
}

/** Everything whole, beside the title: what is drawn first, and measured. */
export const WHOLE: HeadLayout = { rows: 1, fold: 0, plus: false, wrapped: false };

/** The width of controls on one row. */
export function lineWidth(widths: number[], gap: number): number {
  return widths.reduce((sum, w) => sum + w, 0) + gap * Math.max(0, widths.length - 1);
}

type Form = Omit<HeadLayout, "wrapped">;
const one = (fold: Form["fold"], plus = false): Form => ({ rows: 1, fold, plus });
const two = (fold: Form["fold"], plus = false): Form => ({ rows: 2, fold, plus });
/** The forms, the one liked best first: the first that fits is drawn. */
const TALL = [one(0), two(0), two(1), two(2), two(2, true), two(3, true)];
const LOW = [one(0), one(1), one(1, true), one(2, true), two(0), two(0, true), two(1, true), two(2, true), two(3, true)];

/** A scroll bar's width, at the most. */
const SCROLL_BAR = 20;

/**
 * The room to lay out for: that of the layout in force when no more than a scroll bar's width was
 * gained since. A shorter head may be what took the bar away: laid out for the room it left, the
 * head would be higher, bring the bar back, and so on without end.
 */
export function settledRoom(room: number, before: number | null): number {
  return before !== null && room > before && room <= before + SCROLL_BAR ? before : room;
}

/** The first form that fits the room there is. */
export function headLayout(m: HeadMeasure): HeadLayout {
  const parts = [m.title, m.view, m.order, m.group, m.filters, m.add];
  // (nothing is laid out, as in the tests' window, where every box is as wide as the window)
  if (parts.every((width) => width >= m.room)) return WHOLE;
  const fits = (width: number) => width <= m.room + 1;
  const forms = m.low ? LOW : TALL;
  for (const form of forms) {
    const controls = lineWidth([...(form.fold < 3 ? [m.view] : []), ...(form.fold < 2 ? [m.order] : []), form.fold ? m.more : m.group, m.filters], m.between);
    const add = form.plus ? m.plus : m.add;
    if (form.rows === 1 ? fits(lineWidth([m.title, controls, add], m.gap)) : fits(controls) && fits(lineWidth([m.title, add], m.gap))) return { ...form, wrapped: false };
  }
  return { ...forms[forms.length - 1], wrapped: true };
}
