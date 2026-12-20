// How the Library's head lays out its controls (the view, the order, "Group by", the filters,
// "Add books…"): on one line while they fit in the head; then with "Group by" in a "⋯" (session 55);
// then, when even that line is too long for the head (a narrow window at a text size of 115 or
// 130 %, long words), on two rows rather than past the page's edge, where they made the page scroll
// sideways (the maintainer's trial of 0.9.0, 2026-12-20).

/** What is measured of the line, in CSS pixels. */
export interface HeadMeasure {
  /** The line, drawn on one row, reaches past the head (meaningful only while it is on one row). */
  overflows: boolean;
  /** It is drawn on two rows now. */
  wrapped: boolean;
  /** Each control's width, in order. */
  widths: number[];
  /** The space between two controls. */
  gap: number;
  /** The room the head gives the line. */
  room: number;
  /** "Group by" as drawn now: whole ("away" when the line overflows) or folded ("more"); none in the table. */
  group: { at: number; fold: "away" | "more" } | null;
  /** How wide "Group by" was when last seen whole. */
  wide: number;
}

/** How the line should be drawn: "Group by" folded or not, and on two rows or one. */
export interface HeadLayout {
  folded: boolean;
  wrapped: boolean;
}

/** The width of the line on one row. */
export function lineWidth(widths: number[], gap: number): number {
  return widths.reduce((sum, w) => sum + w, 0) + gap * Math.max(0, widths.length - 1);
}

/**
 * The layout the measures ask for, one step at a time: each change is drawn, then measured again.
 * Going narrower: "Group by" folds, then the line wraps. Going wider: the line comes back on one
 * row when it fits there, then "Group by" unfolds when the line with it, as wide as it was last
 * seen, fits.
 */
export function headLayout({ overflows, wrapped, widths, gap, room, group, wide }: HeadMeasure): HeadLayout {
  const folded = group?.fold === "more";
  const fits = (width: number) => width <= room + 1;
  const line = lineWidth(widths, gap);
  if (group?.fold === "more" && fits(line - widths[group.at] + wide)) return { folded: false, wrapped: false };
  if (wrapped) {
    if (fits(line)) return { folded, wrapped: false };
    // (on two rows with "Group by" whole, the table left for the wall: it folds first)
    if (group?.fold === "away") return { folded: true, wrapped: false };
    return { folded, wrapped: true };
  }
  if (!overflows) return { folded, wrapped: false };
  if (group?.fold === "away") return { folded: true, wrapped: false };
  return { folded, wrapped: true };
}
