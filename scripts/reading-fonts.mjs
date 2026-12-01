// Writes src/readingFonts.ts: the typefaces offered for reading books, as @font-face data taken
// from their @fontsource packages (regular, italic, bold, bold italic; the scripts the interface
// languages need). Run it again after adding a typeface or updating the packages:
//   node scripts/reading-fonts.mjs
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

/** Package, and the family name its CSS declares. */
const FONTS = [
  ["eb-garamond", "EB Garamond"],
  ["libre-baskerville", "Libre Baskerville"],
  ["libre-caslon-text", "Libre Caslon Text"],
  ["crimson-pro", "Crimson Pro"],
  ["source-serif-4", "Source Serif 4"],
  ["literata", "Literata"],
  ["atkinson-hyperlegible-next", "Atkinson Hyperlegible Next"],
];
const STYLES = ["400", "400-italic", "700", "700-italic"];
const SUBSETS = new Set(["latin", "latin-ext", "cyrillic", "cyrillic-ext", "greek", "greek-ext"]);

const imports = [];
const faces = [];
for (const [pkg, family] of FONTS) {
  for (const style of STYLES) {
    let css;
    try {
      css = readFileSync(join("node_modules", "@fontsource", pkg, `${style}.css`), "utf8");
    } catch {
      continue; // (Libre Caslon Text has no bold italic)
    }
    for (const block of css.split("@font-face").slice(1)) {
      const file = /url\(\.\/files\/([^)]+\.woff2)\)/.exec(block)?.[1];
      const range = /unicode-range:\s*([^;]+);/.exec(block)?.[1];
      const weight = /font-weight:\s*(\d+)/.exec(block)?.[1];
      const italic = /font-style:\s*italic/.test(block);
      const subset = file && file.slice(pkg.length + 1).replace(/-\d{3}-(normal|italic)\.woff2$/, "");
      if (!file || !range || !weight || !SUBSETS.has(subset)) continue;
      const name = `f${imports.length}`;
      imports.push(`import ${name} from "@fontsource/${pkg}/files/${file}?url";`);
      faces.push(`  [${JSON.stringify(family)}, ${weight}, ${italic}, ${JSON.stringify(range.trim())}, ${name}],`);
    }
  }
}

writeFileSync(
  join("src", "readingFonts.ts"),
  `// Written by scripts/reading-fonts.mjs: do not edit by hand.
// The typefaces offered for reading books (SIL Open Font License 1.1, see their packages).
${imports.join("\n")}

/** Family, weight, italic, unicode-range, file. */
export const READING_FONT_FACES: [string, number, boolean, string, string][] = [
${faces.join("\n")}
];
`,
);
console.log(`${faces.length} faces from ${FONTS.length} typefaces`);
