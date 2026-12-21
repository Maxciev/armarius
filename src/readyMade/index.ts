// The five themes shipped with Armarius beside light, dark and the terminal (session T). Each is a
// file in the format a theme is imported in, and read as one: what it does, a theme made by someone
// else can do. Their names, on screen, are in the 17 languages (`theme.ready` in `src/locales/`).

import { readThemeFile, type ThemeFile } from "../themes";
import printout from "./printout.json";
import neon from "./neon-quarter.json";
import lines from "./lines-of-light.json";
import grimoire from "./grimoire.json";
import lamp from "./under-the-lamp.json";

const FILES = { printout, neon, lines, grimoire, lamp };
export type ReadyMade = keyof typeof FILES;
/** In the order Settings shows them. */
export const READY_MADE_ORDER = Object.keys(FILES) as ReadyMade[];

/** The five files as they were written, before they are read as an import is. */
export const READY_MADE_FILES: Record<ReadyMade, unknown> = FILES;

const read = new Map<ReadyMade, ThemeFile>();

export function isReadyMade(value: string): value is ReadyMade {
  return (READY_MADE_ORDER as string[]).includes(value);
}

/** A theme ready made, read when it is first asked for. */
export function readyMade(id: ReadyMade): ThemeFile {
  let theme = read.get(id);
  if (!theme) {
    const got = readThemeFile(FILES[id]);
    // (`readyMade.test.ts` holds that none is refused)
    if ("problems" in got) throw new Error(`the theme ${id} is refused: ${JSON.stringify(got.problems)}`);
    read.set(id, (theme = got.theme));
  }
  return theme;
}
