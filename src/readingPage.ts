// How the pages of a book are drawn in the reader: the typefaces' rules and the styles given to
// every page. A file of its own, read with the reader only (see `reader/useEngine.ts`): the
// list of the typefaces' files it holds (readingFonts.ts) is long, and the window's first file
// does without it.

import { FONT_FACES, type Margins, type Paper, type ReadingLook, type Spacing } from "./reading";
import { CHINESE_FONT_FACES, READING_FONT_FACES } from "./readingFonts";
import { hasTypeface } from "./typefaces";

/** The typefaces' @font-face rules (or those of some families only), with addresses that hold inside a book's own pages too. */
export function fontFaces(base = typeof location === "undefined" ? "http://localhost/" : location.href, families?: string[]): string {
  return [...READING_FONT_FACES, ...CHINESE_FONT_FACES]
    .filter(([family]) => !families || families.includes(family))
    .map(
      ([family, weight, italic, range, url]) =>
        `@font-face { font-family: "${family}"; font-style: ${italic ? "italic" : "normal"}; font-weight: ${weight}; font-display: swap; src: url("${new URL(url, base).href}") format("woff2"); unicode-range: ${range}; }`,
    )
    .join("\n");
}

// ---------------------------------------------------------------- The page

/**
 * The white around the text, as the engine lays it out: `gap` is the space between two columns,
 * half of it at each side of the page; `margin`, above and under the text; `line`, the longest
 * line, in pixels for each percent of the size of the text (so that a line holds about as many
 * words at every size). Wide margins also shorten the line, as a printed page's do.
 */
export const MARGIN_LAYOUT: Record<Margins, { gap: string; margin: string; line: number }> = {
  narrow: { gap: "3%", margin: "24px", line: 6.2 },
  usual: { gap: "6%", margin: "40px", line: 5.6 },
  wide: { gap: "10%", margin: "64px", line: 4.8 },
};

/** The height of a line of a paragraph, in times the size of its letters. */
export const LINE_HEIGHT: Record<Spacing, number> = { tight: 1.35, usual: 1.55, loose: 1.8 };

/** Ink and paper, as an e-ink screen shows them: never pure black on pure white. */
export const PAPER_INK: Record<Paper, { ink: string; link: string; scheme: "light" | "dark" }> = {
  eink: { ink: "#22211f", link: "#22211f", scheme: "light" },
  cream: { ink: "#33291b", link: "#33291b", scheme: "light" },
  night: { ink: "#b9b5ab", link: "#b9b5ab", scheme: "dark" },
};

const SERIF = `"Literata", "Bookerly", "Sitka Text", "Iowan Old Style", "Palatino Linotype", "Book Antiqua", Georgia, serif`;

/** The families a page's rules name: the Chinese ones are two hundred rules, given to the pages they are chosen for only. */
const WESTERN = [...new Set(READING_FONT_FACES.map(([family]) => family))];
const familiesOf = ({ font }: ReadingLook) => (font === "song" ? [...WESTERN, "Noto Serif SC"] : font === "wenkai" ? [...WESTERN, "LXGW WenKai"] : WESTERN);

/** The typeface to impose, as a style names it; none for the book's own, which is also what is shown for one the computer does not have. */
export function faceOf({ font, ownFont }: ReadingLook): string | null {
  if (font === "book") return null;
  if (font !== "own") return FONT_FACES[font].stack;
  return ownFont && hasTypeface(ownFont) ? `"${ownFont}", ${SERIF}` : null;
}

/**
 * The styles given to every page of a book. One ink for all the text and no background of the
 * book's own (the paper is Armarius's, behind the page, and shows through it: see `.reading-stage`
 * in the styles), as on an e-ink screen; pictures keep their colours.
 */
export function pageStyles(look: ReadingLook): string {
  const { ink, link, scheme } = PAPER_INK[look.paper];
  const face = faceOf(look);
  const impose = (family: string, of = "") => `body${of}, body *${of}:not(pre, code, kbd, samp, tt, math, math *) { font-family: ${family} !important; }`;
  // (the “Song” face has quotes and an apostrophe as wide as a Chinese character, right in Chinese only: “Don’ t”)
  const forced = !face ? "" : look.font === "song" ? `${impose(`"Literata", ${face}`)}\n    ${impose(face, ":lang(zh)")}` : impose(face);
  return `
    @namespace epub "http://www.idpf.org/2007/ops";
    ${fontFaces(undefined, familiesOf(look))}
    html {
      color-scheme: ${scheme};
      color: ${ink} !important;
      background: none !important;
      font-family: ${SERIF};
      font-size: ${look.size}% !important;
      text-rendering: optimizeLegibility;
      -webkit-font-smoothing: antialiased;
      font-kerning: normal;
      font-variant-ligatures: common-ligatures;
      overflow-wrap: break-word;
      ${look.justify ? "" : "--armarius-justify: start;"}
    }
    body { background: none !important; }
    body, body *:not(svg, svg *, img) { color: inherit !important; background-color: transparent !important; text-shadow: none !important; }
    body * { border-color: currentColor !important; }
    a:any-link { color: ${link} !important; text-decoration: underline; text-decoration-thickness: from-font; text-underline-offset: 0.15em; }
    ${forced}
    p, li, blockquote, dd {
      line-height: ${LINE_HEIGHT[look.spacing]};
      text-align: ${look.justify ? "justify" : "start"};
      -webkit-hyphens: ${look.justify ? "auto" : "manual"};
      hyphens: ${look.justify ? "auto" : "manual"};
      hyphenate-limit-chars: 6 3 3;
      widows: 2;
      orphans: 2;
    }
    [align="left"] { text-align: left; }
    [align="right"] { text-align: right; }
    [align="center"] { text-align: center; }
    [align="justify"] { text-align: ${look.justify ? "justify" : "start"}; }
    pre { white-space: pre-wrap !important; }
    ${look.paper === "night" ? "img, svg, video { filter: brightness(0.82); }" : ""}
    ::selection { background: ${look.paper === "night" ? "rgba(185, 181, 171, 0.3)" : "rgba(34, 33, 31, 0.18)"}; }
    aside[epub|type~="endnote"], aside[epub|type~="footnote"], aside[epub|type~="note"], aside[epub|type~="rearnote"] { display: none; }
  `;
}
