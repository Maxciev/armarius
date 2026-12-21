// What a Mac has otherwise than Windows and Linux: the key ⌘ where they have Ctrl, and what follows
// from it. (The application's menu, which a Mac has at the top of the screen, is `macMenu.ts`.)
// On every other system nothing here changes anything: `mac.test.tsx` holds both.

/** The window is on a Mac (its WebKit says "Macintosh", on Apple silicon as on Intel). */
export function onMac(agent = navigator.userAgent): boolean {
  return /Macintosh/.test(agent);
}

/** Ctrl and the wheel, which make larger or smaller: ⌘ too on a Mac, where Ctrl and the wheel may be the system's own zoom. */
export function wheelZooms(e: WheelEvent): boolean {
  return e.ctrlKey || (e.metaKey && onMac());
}

/** The words of the interface as a tree: a string, or more of them by name. */
type Words = string | { [name: string]: Words };

/**
 * The words of a language for a Mac: the key named "Ctrl" ("Strg" on a German keyboard) is ⌘,
 * written as a Mac does ("Ctrl+Z" is ⌘Z). One place for the seventeen languages: whoever writes a
 * sentence with "Ctrl" in it has nothing to do for the Mac.
 */
export function macWords<T>(words: T): T {
  const turned = (word: Words): Words =>
    typeof word === "string"
      ? word.replace(/\b(?:Ctrl|Strg)\+(?=[A-Z]\b)/g, "⌘").replace(/\b(?:Ctrl|Strg)\b/g, "⌘")
      : Object.fromEntries(Object.entries(word).map(([name, inside]) => [name, turned(inside)]));
  return turned(words as Words) as T;
}
