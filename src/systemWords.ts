// The system's bin in its own words (session 75g of the audit): Windows has a "recycle bin", a
// Mac a "Trash", Linux's desktops a "Trash" too, and each language has its words for the three.
// The seventeen files are written with Windows's word; this is, for each language, what that word
// becomes on the two other systems. One place for the three: whoever writes a sentence with the
// system's bin in it, in a file's own words for Windows, has nothing to do for a Mac or Linux.
//
// Only the sentences whose English says "recycle bin" are turned: the library's own bin, which
// some languages call by the same word, keeps its name. `systemWords.test.ts` holds every one of
// them, in the seventeen languages, on the three systems. (The words are those the systems
// themselves use in each language, as far as they are known here: Finder's, and GNOME's and
// KDE's; no speaker read the fifteen languages other than English and French.)

import { onMac } from "./mac";

export type System = "windows" | "mac" | "linux";

/** The system the window is on, by what its engine says of itself. */
export function systemOf(agent = navigator.userAgent): System {
  if (onMac(agent)) return "mac";
  return /Linux|X11/.test(agent) && !/Android/.test(agent) ? "linux" : "windows";
}

/** A word of Windows's and what it becomes, in the order given (the longer forms first). */
type Rule = [RegExp, string];

interface BinWords {
  /** Windows's word, in every form a sentence has it: none is left on a system that has rules. */
  windows: RegExp;
  mac?: Rule[];
  linux?: Rule[];
}

/** The languages whose words differ from Windows's on a Mac or on Linux; the others say the same on the three. */
export const BIN_WORDS: Record<string, BinWords> = {
  en: { windows: /recycle bin/i, mac: [[/recycle bin/g, "Trash"]], linux: [[/recycle bin/g, "Trash"]] },
  es: { windows: /reciclaje/i, mac: [[/papelera de reciclaje/g, "Papelera"]], linux: [[/papelera de reciclaje/g, "papelera"]] },
  nl: {
    windows: /prullenbak/i,
    mac: [
      [/prullenbak/g, "prullenmand"],
      [/Prullenbak/g, "Prullenmand"],
    ],
  },
  tr: {
    windows: /geri dönüşüm/i,
    // (the suffix follows the last vowel: Kutusu’na, Sepeti’ne)
    mac: [
      [/Geri Dönüşüm Kutusu’na/g, "Çöp Sepeti’ne"],
      [/Geri Dönüşüm Kutusu’nda/g, "Çöp Sepeti’nde"],
      [/Geri Dönüşüm Kutusu’ndan/g, "Çöp Sepeti’nden"],
      [/Geri Dönüşüm Kutusu’nun/g, "Çöp Sepeti’nin"],
      [/Geri Dönüşüm Kutusu/g, "Çöp Sepeti"],
      [/geri dönüşüm kutusu/g, "çöp sepeti"],
    ],
    linux: [
      [/Geri Dönüşüm Kutusu/g, "Çöp Kutusu"],
      [/geri dönüşüm kutusu/g, "çöp kutusu"],
    ],
  },
  ja: { windows: /ごみ箱/, mac: [[/ごみ箱/g, "ゴミ箱"]], linux: [[/ごみ箱/g, "ゴミ箱"]] },
  "zh-Hans": { windows: /回收站/, mac: [[/回收站/g, "废纸篓"]] },
  "zh-Hant": { windows: /資源回收筒/, mac: [[/資源回收筒/g, "垃圾桶"]], linux: [[/資源回收筒/g, "垃圾桶"]] },
  ar: {
    windows: /محذوفات/,
    mac: [
      [/سلة المحذوفات/g, "سلة المهملات"],
      [/سلة محذوفات/g, "سلة مهملات"],
    ],
    linux: [
      [/سلة المحذوفات/g, "سلة المهملات"],
      [/سلة محذوفات/g, "سلة مهملات"],
    ],
  },
  he: {
    windows: /מי?חזור|אין סל /,
    // (a Mac's is "פח": "לפח", "בפח", "הפח"; GNOME's "פח האשפה")
    mac: [
      [/לסל המיחזור/g, "לפח"],
      [/בסל המיחזור/g, "בפח"],
      [/סל המיחזור/g, "הפח"],
      [/סל מי?חזור/g, "פח"],
      [/אין סל /g, "אין פח "],
    ],
    linux: [
      [/סל המיחזור/g, "פח האשפה"],
      [/סל מי?חזור/g, "פח אשפה"],
      [/אין סל /g, "אין פח "],
    ],
  },
  uk: {
    windows: /кошик/i,
    // (the two words decline alike: кошика, смітника)
    linux: [
      [/Кошик/g, "Смітник"],
      [/кошик/g, "смітник"],
    ],
  },
};

const PLURAL = /_(zero|one|two|few|many|other)$/;

type Words = string | { [name: string]: Words };

/** Whether the sentence of that key, in English, is of the system's bin. */
function ofTheSystemsBin(english: Words, path: string[]): boolean {
  const at = (key: string[]): Words | undefined => key.reduce<Words | undefined>((tree, name) => (tree && typeof tree === "object" ? tree[name] : undefined), english);
  const last = path[path.length - 1];
  const base = path.slice(0, -1);
  const said = at(path) ?? at([...base, last.replace(PLURAL, "_other")]) ?? at([...base, last.replace(PLURAL, "_one")]);
  return typeof said === "string" && /recycle bin/.test(said);
}

/**
 * The words of a language (`words`, a file of `src/locales/`) as the system says them: on a Mac
 * and on Linux, the bin of the sentences whose English (`english`) says "recycle bin" is that
 * system's. On Windows, and in a language whose words are the same, they are as they are.
 */
export function binWords<T>(words: T, english: unknown, language: string, system: System = systemOf()): T {
  const rules = system === "windows" ? undefined : BIN_WORDS[language]?.[system];
  if (!rules) return words;
  const turned = (word: Words, path: string[]): Words =>
    typeof word === "string"
      ? ofTheSystemsBin(english as Words, path)
        ? rules.reduce((said, [from, to]) => said.replace(from, to), word)
        : word
      : Object.fromEntries(Object.entries(word).map(([name, inside]) => [name, turned(inside, [...path, name])]));
  return turned(words as Words, []) as T;
}
