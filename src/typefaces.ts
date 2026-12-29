// Whether the computer has a typeface of that name.
//
// `document.fonts.check` cannot be asked: it answers yes for a name no typeface has, there being
// nothing to load for it (seen on 2026-12-29 in Edge 159, the engine of the window on Windows). A
// few letters are measured instead, in that typeface with another to fall back on: they are as
// wide as in the other alone, whichever it is, only when it is the other that is drawn.

const SAMPLE = "mmMwWilL10@&éßQgあ";
const OTHERS = ["monospace", "serif", "sans-serif"];

let pen: CanvasRenderingContext2D | null | undefined;

/** `name` as `typefaceName` gives it. Yes when nothing can be measured: the style names others after it. */
export function hasTypeface(name: string): boolean {
  if (pen === undefined) pen = document.createElement("canvas").getContext("2d");
  if (!pen) return true;
  const wide = (font: string) => {
    pen!.font = `72px ${font}`;
    return pen!.measureText(SAMPLE).width;
  };
  return OTHERS.some((other) => wide(`"${name}", ${other}`) !== wide(other));
}
