// What the plugin starts: it starts the Armarius of this computer as `Armarius --mcp`, on this
// program's own standard input and output. Armarius is the server; this file holds none of its
// tools and answers nothing itself (docs/CONNECTOR.md, "By a plugin").
//
// It reads one file and writes none: `connector.json` in Armarius's data folder, where an Armarius
// whose connector is on says where it is, with its size and the date it was written. It looks in
// no other place, and starts nothing else than the program that file describes: an Armarius from
// before the connector never wrote it, does not know `--mcp`, and would open its window.
//
// What it cannot do is said in one line on its error output, a code then a few words, as
// Armarius's own relay does, and it ends with the code 1.

import { spawn } from "node:child_process";
import { existsSync, readFileSync, statSync } from "node:fs";
import { homedir } from "node:os";
import { posix, win32 } from "node:path";

/// The name of Armarius's data folder, in the system's folder for them (tauri.conf.json).
const IDENTIFIER = "app.armarius";
/// The file of that folder where Armarius says where it is (`hosts::WHERE` in its source).
const WHERE = "connector.json";

const NOT_HERE = "Armarius was not found on this computer: install it from https://armarius.app, then turn the connector on in its Settings, Assistant";
const OFF = "the connector is off, or this Armarius has none yet: open Armarius (on a Mac, once it is in Applications), and turn it on in Settings, Assistant";

/// Armarius's data folder, found as Armarius finds it: the one it was told of, or the system's.
export function dataFolder(platform, env, home) {
  if (env.ARMARIUS_DATA_DIR) return env.ARMARIUS_DATA_DIR;
  if (platform === "win32") return win32.join(env.APPDATA || win32.join(home, "AppData", "Roaming"), IDENTIFIER);
  if (platform === "darwin") return posix.join(home, "Library", "Application Support", IDENTIFIER);
  const told = env.XDG_DATA_HOME;
  return posix.join(told && posix.isAbsolute(told) ? told : posix.join(home, ".local", "share"), IDENTIFIER);
}

/// What Armarius said of itself, or nothing: `{ program, size, modified }`, the program a whole
/// path and no other thing; its size and its date when Armarius could read them. A file that
/// cannot be read says nothing.
export function said(platform, file) {
  try {
    const { program, size, modified } = JSON.parse(file) ?? {};
    const whole = typeof program === "string" && (platform === "win32" ? win32 : posix).isAbsolute(program);
    const marked = Number.isFinite(size) && Number.isFinite(modified);
    return whole ? { program, ...(marked ? { size, modified } : {}) } : null;
  } catch {
    return null;
  }
}

/// What to start, or why nothing is: `{ program }`, or `{ code, why }`. `exists` says whether a
/// file or a folder is there, `read` gives a file's text or nothing, `marks` a file's size and the
/// date it was written, in milliseconds.
export function plan({ platform, env, home, exists, read, marks }) {
  const data = dataFolder(platform, env, home);
  if (!exists(data)) return { code: "connectorNoProgram", why: NOT_HERE };
  const armarius = said(platform, read((platform === "win32" ? win32 : posix).join(data, WHERE)) ?? "");
  if (!armarius) return { code: "connectorOff", why: OFF };
  const { program } = armarius;
  if (!exists(program)) return { code: "connectorNoProgram", why: `Armarius is no longer at ${program}: open it once from where it is now` };
  // (another program at the same place, such as an older Armarius installed over this one)
  const now = armarius.size === undefined ? null : marks(program);
  if (now && (now.size !== armarius.size || Math.abs(now.modified - armarius.modified) > 1)) {
    return { code: "connectorNoProgram", why: `the Armarius at ${program} was replaced since it said where it is: open it once` };
  }
  return { program };
}

/// Starts the program on this one's own input and output, and gives its exit code once it ends.
/// An assistant that ends this program ends that one with it, where the system has a word for it.
export function carry(program, args) {
  return new Promise((resolve) => {
    const failed = (error) => resolve(refuse("io", `Armarius could not be started: ${error.message}`));
    let started;
    try {
      started = spawn(program, args, { stdio: "inherit", windowsHide: true });
    } catch (error) {
      // (a file the system does not take for a program is refused at once, not by an event)
      return failed(error);
    }
    const passOn = (signal) => process.on(signal, () => started.kill(signal));
    ["SIGINT", "SIGTERM", "SIGHUP"].forEach(passOn);
    started.on("error", failed);
    started.on("exit", (code) => resolve(code ?? 1));
  });
}

function refuse(code, why) {
  process.stderr.write(`${code}: ${why}\n`);
  return 1;
}

function text(file) {
  try {
    return readFileSync(file, "utf8");
  } catch {
    return null;
  }
}

function marksOf(file) {
  try {
    const { size, mtimeMs } = statSync(file);
    return { size, modified: Math.floor(mtimeMs) };
  } catch {
    return null;
  }
}

async function main() {
  const found = plan({ platform: process.platform, env: process.env, home: homedir(), exists: existsSync, read: text, marks: marksOf });
  return found.program ? carry(found.program, ["--mcp"]) : refuse(found.code, found.why);
}

// (only when it is the program started, not when a test reads it. Known by the file's name alone:
// the folder a plugin is kept in may be named another way by the system than by the assistant,
// and a comparison of paths that failed would leave a server that starts nothing and says nothing)
if (/(^|[\\/])server\.mjs$/i.test(process.argv[1] ?? "")) {
  process.exitCode = await main();
}
