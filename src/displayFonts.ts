// The typefaces for display a theme may write its titles and its interface in, beside those the
// reader ships (`readingPage.ts`): their files are read only once a theme that has them is worn
// (`theme.ts`, `bringFaces`). All are under the Open Font Licence (`scripts/licences.mjs`). They
// draw Latin letters only, JetBrains Mono Cyrillic too: every other script keeps the typeface named
// after them (`themes.ts`).

import chakra400 from "@fontsource/chakra-petch/files/chakra-petch-latin-400-normal.woff2?url";
import chakra400Ext from "@fontsource/chakra-petch/files/chakra-petch-latin-ext-400-normal.woff2?url";
import chakra400Viet from "@fontsource/chakra-petch/files/chakra-petch-vietnamese-400-normal.woff2?url";
import chakra600 from "@fontsource/chakra-petch/files/chakra-petch-latin-600-normal.woff2?url";
import chakra600Ext from "@fontsource/chakra-petch/files/chakra-petch-latin-ext-600-normal.woff2?url";
import chakra600Viet from "@fontsource/chakra-petch/files/chakra-petch-vietnamese-600-normal.woff2?url";
import chakra700 from "@fontsource/chakra-petch/files/chakra-petch-latin-700-normal.woff2?url";
import chakra700Ext from "@fontsource/chakra-petch/files/chakra-petch-latin-ext-700-normal.woff2?url";
import chakra700Viet from "@fontsource/chakra-petch/files/chakra-petch-vietnamese-700-normal.woff2?url";
import jetbrains400 from "@fontsource/jetbrains-mono/files/jetbrains-mono-latin-400-normal.woff2?url";
import jetbrains400Ext from "@fontsource/jetbrains-mono/files/jetbrains-mono-latin-ext-400-normal.woff2?url";
import jetbrains400Cyr from "@fontsource/jetbrains-mono/files/jetbrains-mono-cyrillic-400-normal.woff2?url";
import jetbrains400CyrExt from "@fontsource/jetbrains-mono/files/jetbrains-mono-cyrillic-ext-400-normal.woff2?url";
import jetbrains700 from "@fontsource/jetbrains-mono/files/jetbrains-mono-latin-700-normal.woff2?url";
import jetbrains700Ext from "@fontsource/jetbrains-mono/files/jetbrains-mono-latin-ext-700-normal.woff2?url";
import jetbrains700Cyr from "@fontsource/jetbrains-mono/files/jetbrains-mono-cyrillic-700-normal.woff2?url";
import jetbrains700CyrExt from "@fontsource/jetbrains-mono/files/jetbrains-mono-cyrillic-ext-700-normal.woff2?url";
import michroma from "@fontsource/michroma/files/michroma-latin-400-normal.woff2?url";
import michromaExt from "@fontsource/michroma/files/michroma-latin-ext-400-normal.woff2?url";
import oxanium from "@fontsource/oxanium/files/oxanium-latin-400-normal.woff2?url";
import oxaniumExt from "@fontsource/oxanium/files/oxanium-latin-ext-400-normal.woff2?url";
import oxaniumBold from "@fontsource/oxanium/files/oxanium-latin-600-normal.woff2?url";
import oxaniumBoldExt from "@fontsource/oxanium/files/oxanium-latin-ext-600-normal.woff2?url";

const LATIN = "U+0000-00FF,U+0131,U+0152-0153,U+02BB-02BC,U+02C6,U+02DA,U+02DC,U+0304,U+0308,U+0329,U+2000-206F,U+20AC,U+2122,U+2191,U+2193,U+2212,U+2215,U+FEFF,U+FFFD";
const LATIN_EXT = "U+0100-02BA,U+02BD-02C5,U+02C7-02CC,U+02CE-02D7,U+02DD-02FF,U+0304,U+0308,U+0329,U+1D00-1DBF,U+1E00-1E9F,U+1EF2-1EFF,U+2020,U+20A0-20AB,U+20AD-20C0,U+2113,U+2C60-2C7F,U+A720-A7FF";
const VIETNAMESE = "U+02D7,U+0303,U+0331,U+0E01-0E5B,U+200C-200D,U+25CC";
const CYRILLIC = "U+0301,U+0400-045F,U+0490-0491,U+04B0-04B1,U+2116";
const CYRILLIC_EXT = "U+0460-052F,U+1C80-1C8A,U+20B4,U+2DE0-2DFF,U+A640-A69F,U+FE2E-FE2F";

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
  // (600, asked for by the buttons and the titles, is drawn by the 700)
  ["JetBrains Mono", 400, CYRILLIC_EXT, jetbrains400CyrExt],
  ["JetBrains Mono", 400, CYRILLIC, jetbrains400Cyr],
  ["JetBrains Mono", 400, LATIN_EXT, jetbrains400Ext],
  ["JetBrains Mono", 400, LATIN, jetbrains400],
  ["JetBrains Mono", 700, CYRILLIC_EXT, jetbrains700CyrExt],
  ["JetBrains Mono", 700, CYRILLIC, jetbrains700Cyr],
  ["JetBrains Mono", 700, LATIN_EXT, jetbrains700Ext],
  ["JetBrains Mono", 700, LATIN, jetbrains700],
];

/** The @font-face rules of these families, those of them that are here. */
export function displayFaces(families: string[]): string {
  return FILES.filter(([family]) => families.includes(family))
    .map(([family, weight, range, url]) => `@font-face { font-family: "${family}"; font-weight: ${weight}; font-display: swap; src: url("${url}") format("woff2"); unicode-range: ${range}; }`)
    .join("\n");
}
