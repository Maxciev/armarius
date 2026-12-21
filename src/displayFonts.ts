// The typefaces for display a theme may write its titles and its interface in, beside those the
// reader ships (`readingPage.ts`): their files are read only once a theme that has them is worn
// (`theme.ts`, `bringFaces`). All are under the Open Font Licence (`scripts/licences.mjs`). They
// draw Latin letters only: every other script keeps the typeface named after them (`themes.ts`).

import chakra400 from "@fontsource/chakra-petch/files/chakra-petch-latin-400-normal.woff2?url";
import chakra400Ext from "@fontsource/chakra-petch/files/chakra-petch-latin-ext-400-normal.woff2?url";
import chakra400Viet from "@fontsource/chakra-petch/files/chakra-petch-vietnamese-400-normal.woff2?url";
import chakra600 from "@fontsource/chakra-petch/files/chakra-petch-latin-600-normal.woff2?url";
import chakra600Ext from "@fontsource/chakra-petch/files/chakra-petch-latin-ext-600-normal.woff2?url";
import chakra600Viet from "@fontsource/chakra-petch/files/chakra-petch-vietnamese-600-normal.woff2?url";
import chakra700 from "@fontsource/chakra-petch/files/chakra-petch-latin-700-normal.woff2?url";
import chakra700Ext from "@fontsource/chakra-petch/files/chakra-petch-latin-ext-700-normal.woff2?url";
import chakra700Viet from "@fontsource/chakra-petch/files/chakra-petch-vietnamese-700-normal.woff2?url";
import michroma from "@fontsource/michroma/files/michroma-latin-400-normal.woff2?url";
import michromaExt from "@fontsource/michroma/files/michroma-latin-ext-400-normal.woff2?url";
import oxanium from "@fontsource/oxanium/files/oxanium-latin-400-normal.woff2?url";
import oxaniumExt from "@fontsource/oxanium/files/oxanium-latin-ext-400-normal.woff2?url";
import oxaniumBold from "@fontsource/oxanium/files/oxanium-latin-600-normal.woff2?url";
import oxaniumBoldExt from "@fontsource/oxanium/files/oxanium-latin-ext-600-normal.woff2?url";

const LATIN = "U+0000-00FF,U+0131,U+0152-0153,U+02BB-02BC,U+02C6,U+02DA,U+02DC,U+0304,U+0308,U+0329,U+2000-206F,U+20AC,U+2122,U+2191,U+2193,U+2212,U+2215,U+FEFF,U+FFFD";
const LATIN_EXT = "U+0100-02BA,U+02BD-02C5,U+02C7-02CC,U+02CE-02D7,U+02DD-02FF,U+0304,U+0308,U+0329,U+1D00-1DBF,U+1E00-1E9F,U+1EF2-1EFF,U+2020,U+20A0-20AB,U+20AD-20C0,U+2113,U+2C60-2C7F,U+A720-A7FF";
const VIETNAMESE = "U+02D7,U+0303,U+0331,U+0E01-0E5B,U+200C-200D,U+25CC";

/** Each file: its family, its weight, the letters it draws, its address. */
const FILES: [string, number, string, string][] = [
  ["Chakra Petch", 400, VIETNAMESE, chakra400Viet],
  ["Chakra Petch", 400, LATIN_EXT, chakra400Ext],
  ["Chakra Petch", 400, LATIN, chakra400],
  ["Chakra Petch", 600, VIETNAMESE, chakra600Viet],
  ["Chakra Petch", 600, LATIN_EXT, chakra600Ext],
  ["Chakra Petch", 600, LATIN, chakra600],
  ["Chakra Petch", 700, VIETNAMESE, chakra700Viet],
  ["Chakra Petch", 700, LATIN_EXT, chakra700Ext],
  ["Chakra Petch", 700, LATIN, chakra700],
  ["Michroma", 400, LATIN, michroma],
  ["Michroma", 400, LATIN_EXT, michromaExt],
  ["Oxanium", 400, LATIN, oxanium],
  ["Oxanium", 400, LATIN_EXT, oxaniumExt],
  ["Oxanium", 600, LATIN, oxaniumBold],
  ["Oxanium", 600, LATIN_EXT, oxaniumBoldExt],
];

/** The @font-face rules of these families, those of them that are here. */
export function displayFaces(families: string[]): string {
  return FILES.filter(([family]) => families.includes(family))
    .map(([family, weight, range, url]) => `@font-face { font-family: "${family}"; font-weight: ${weight}; font-display: swap; src: url("${url}") format("woff2"); unicode-range: ${range}; }`)
    .join("\n");
}
