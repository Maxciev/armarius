// The copy of a made-up library a run works on (`window-run.mjs`: `pages`, `first`, `look`,
// `words`): made in the run's own folder, 0.7 GB at 1,000 books, and removed by the run when it
// ended well. On 2026-12-31 the work folders held 310 such copies, 191.5 GB: nothing removed them.
//
// What is removed is only ever a folder the run made itself, by its name, right inside its own
// folder: it was not there when the run began, and the run's folder neither holds nor is in what is
// only read (the made-up libraries). Everything else in the folder stays: the pictures, the tables,
// the logs.

import { existsSync, lstatSync, readdirSync, realpathSync, rmSync } from "node:fs";
import { basename, dirname, join, resolve, sep } from "node:path";

/** The folders of a copy, as `pages`, `look` and `words` make them in the run's folder. */
export const COPIED = ["library", "data", "webview"];
/** Those of `first`: the folders it makes from the library, then one for each start, with its data and its webview. */
export const COPIED_FIRST = ["sources", "calibre", "loose", "empty"];

/** The folder a path leads to, its links followed as far as it exists (the rest as written). */
function truly(path) {
  const full = resolve(path);
  if (existsSync(full)) return realpathSync.native(full);
  return dirname(full) === full ? full : join(truly(dirname(full)), basename(full));
}

/** Whether `path` is `folder` or in it (Windows and the Mac's disks take "W" and "w" for one name). */
function within(path, folder) {
  const [one, other] = [path, folder].map((p) => (p.endsWith(sep) ? p : `${p}${sep}`).toLowerCase());
  return one.startsWith(other);
}

/** Why nothing in `run` may ever be removed, or null: a disk's root, or a folder that holds or is in one only read. */
export function refused(run, read) {
  const folder = truly(run);
  if (dirname(folder) === folder) return `${run} is the root of a disk`;
  for (const one of read) {
    const other = truly(one);
    if (within(folder, other)) return `${run} is in ${one}, which is only read`;
    if (within(other, folder)) return `${run} holds ${one}, which is only read`;
  }
  return null;
}

/**
 * What goes and what stays in a run's folder: `{ goes, stays }`, whole paths, each right inside
 * `run`. `copied` names the folders the run made its copy in; `read`, the folders it only reads.
 * A name that is a path, or a link where the copy should be, is never followed.
 */
export function leaves(run, { copied, read }) {
  const why = refused(run, read);
  if (why) throw new Error(why);
  for (const name of copied) if (!/^[a-z]+$/.test(name)) throw new Error(`"${name}" is not the name of a folder of a copy`);
  const goes = [];
  const stays = [];
  for (const name of readdirSync(run)) {
    const path = join(resolve(run), name);
    (copied.includes(name) && lstatSync(path).isDirectory() ? goes : stays).push(path);
  }
  return { goes, stays };
}

/**
 * Before the copy is made in `run`. Refused when one of its folders is there already: what the run
 * did not make is not its to remove. Then, however the run ends, it says what became of the copy:
 * `ended()`, called when it ended well, removes it (or leaves it, with `keep`); a run that ends
 * without it leaves the copy and says where it is.
 */
export function runCopy(run, { copied = COPIED, read, keep = false }) {
  const why = refused(run, read);
  if (why) throw new Error(`${why}: the run makes its copy of the library in a folder of its own`);
  const there = copied.filter((name) => existsSync(join(run, name)));
  if (there.length) throw new Error(`${run} has a folder "${there[0]}" already: the run makes its copy of the library in a new folder`);
  const failed = () => existsSync(run) && console.error(`the run did not end well: its copy of the library stays in ${resolve(run)}, to be looked at; remove it afterwards`);
  process.once("exit", failed);
  return {
    ended() {
      process.off("exit", failed);
      if (keep) return void console.log(`the copy of the library stays in ${resolve(run)} (--keep): remove it afterwards`);
      const { goes, stays } = leaves(run, { copied, read });
      for (const path of goes) {
        try {
          // (WebView2's last process lets go of its files a moment after the window)
          rmSync(path, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
        } catch (error) {
          console.error(`not removed, remove it by hand: ${path} (${error.message})`);
        }
      }
      console.log(`the copy of the library removed (${goes.map((path) => basename(path)).join(", ")}); ${stays.length} files and folders stay in ${resolve(run)}`);
    },
  };
}
