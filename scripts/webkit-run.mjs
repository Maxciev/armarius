// Armarius driven in WebKit, the engine of its window on Linux and on a Mac (session 69 of
// docs/AUDIT.md), by WebDriver: `tauri-driver` and WebKitGTK's own driver on Linux, Safari's on a
// Mac. The window of Windows is WebView2's: scripts/window-run.mjs. Run by the workflow
// (.github/workflows/window.yml); no package is added.
//
//   node scripts/webkit-run.mjs look --app <Armarius> --from <libraries> --out <folder> [--themes light,dark,oak] [--sizes 1280x820,900x600] [--langs en] [--only <states>] [--port 4444]
//       Linux, on a screen of its own (`dbus-run-session -- xvfb-run -s "-screen 0 1280x820x24"`):
//       every page, the menus, Settings' six parts, "To organize" with a book at its review, a book
//       being read, on a copy of the made-up library <from>/1000 (as `window-run.mjs prepare` lays
//       it out). The pictures are the screen's own (ImageMagick's `import`), as a person sees it.
//       See scripts/look.mjs, the same tour in both engines.
//
//   node scripts/webkit-run.mjs hands --app <Armarius> --from <libraries> --out <folder> [--port 4444]
//       What a hand does, with WebDriver's mouse, wheel and keyboard: a cover's menu, a book opened
//       and left, the wall scrolled by the wheel and its covers drawn, words typed in the search, a
//       cover dragged onto a shelf, a book read and its pages turned. The first that fails ends the
//       run with the code 1, its picture kept.
//
//   node scripts/webkit-run.mjs book --app <Armarius> --from <libraries> --out <folder> [--port 4444]
//       A book's own script: books made to misbehave (scripts/hostile-books.mjs), an EPUB, an EPUB
//       of pages laid out in advance and a MOBI, opened in the reader; a book whose notes misbehave,
//       each shown in the window from its call and pressed all over; then the same page put bare
//       in a frame made as the reader's, nothing taken out of it, to try the window's rules alone.
//       Anything of a book that runs ends the run with the code 1; so does anything a book asks of
//       the network (a server of the run listens where the books name their pictures, on this
//       computer alone), and the book's own picture not drawn (session 75b).
//
//   node scripts/webkit-run.mjs profile --app <Armarius> --from <libraries> --out <folder> [--port 4444]
//       Where the window keeps its look (src-tauri/src/profile.rs): Armarius given a data folder of
//       its own keeps it there and writes nothing in the usual place; what the usual place holds is
//       copied the first time, a wallpaper included, then left alone. The usual place is one of the
//       run's own (XDG_DATA_HOME). Anything else ends the run with the code 1.
//
//   node scripts/webkit-run.mjs page --site <folder built> --out <folder> [--themes …] [--sizes …] [--only …]
//       A Mac: the same tour in Safari, on the interface built with its stand-in for the Rust side
//       (`NODE_ENV=development vite build --mode development --outDir <folder>`), served here with
//       the application's own rules (tauri.conf.json), then the two EPUBs that misbehave.
//
//   node scripts/webkit-run.mjs stand-in --from <libraries>
//       What the stand-in reads, made up in public/dev from <from>/1000/library (only read).

import { spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, readdirSync, renameSync, statSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { dirname, extname, join, normalize, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { FIRST_LINE, MADE_BY_A_BOOK, NETWORK, PRESSED, NOTE_LINE, hostileEpub, hostileAzw3, hostileMobi, hostileNotesEpub, hostilePage, leaves } from "./hostile-books.mjs";
import { bookPage, copyLibrary, everyBook, givenWords, helped, keep, tour, writeBook } from "./look.mjs";
import { colourAt } from "./png.mjs";
import { safariSession } from "./safari-session.mjs";
import { sourcesStandIn } from "./sources-stand-in.mjs";
import { dataWords, madeUpDev, madeUpEpub, press, typed, wall } from "./words.mjs";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const CONF = JSON.parse(readFileSync(join(ROOT, "src-tauri", "tauri.conf.json"), "utf8"));
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

function usage(why) {
  console.error(`${why ? `${why}\n` : ""}usage: node scripts/webkit-run.mjs look | hands | book | page | stand-in  (the head of this file says how)`);
  process.exit(2);
}

// ---------------------------------------------------------------- WebDriver

const KEYS = { Escape: "\uE00C", Enter: "\uE007", Backspace: "\uE003", PageDown: "\uE00F", ArrowRight: "\uE014", ArrowLeft: "\uE012", Control: "\uE009", Shift: "\uE008" };
const BUTTONS = { left: 0, middle: 1, right: 2 };

/** A session of a WebDriver server. */
class Driver {
  static async open(server, capabilities) {
    const driver = new Driver();
    driver.server = server;
    const session = await driver.ask("POST", "/session", { capabilities: { alwaysMatch: capabilities, firstMatch: [{}] } });
    driver.session = `/session/${session.sessionId}`;
    driver.capabilities = session.capabilities;
    await driver.to("/timeouts", { script: 180_000, pageLoad: 60_000 });
    return driver;
  }

  async ask(method, path, body) {
    const answer = await fetch(this.server + path, { method, headers: { "Content-Type": "application/json" }, body: method === "POST" ? JSON.stringify(body ?? {}) : undefined });
    const text = await answer.text();
    let value;
    try {
      ({ value } = JSON.parse(text));
    } catch {
      throw new Error(`${method} ${path}: ${answer.status} ${text.slice(0, 200)}`);
    }
    if (!answer.ok) throw new Error(`${method} ${path}: ${value?.error} ${value?.message ?? ""}`);
    return value;
  }

  to(what, body) {
    return this.ask("POST", this.session + what, body);
  }

  /** Runs `expression` in the page and gives its value (awaited when it is a promise). */
  async eval(expression) {
    const answer = await this.to("/execute/async", {
      script: `const done = arguments[arguments.length - 1];
(async () => (${expression}))().then(
  (value) => done({ value: value === undefined ? null : value }),
  (error) => done({ error: error && error.message ? error.message : error && error.code ? JSON.stringify(error) : String(error) }),
);`,
      args: [],
    });
    if (typeof answer?.error === "string") throw new Error(`in the page: ${answer.error}`);
    return answer?.value;
  }

  acts(actions) {
    return this.to("/actions", { actions });
  }

  /** A key pressed and let go, `held` ("Control", "Shift") held meanwhile. */
  key(name, held = []) {
    const down = held.map((k) => ({ type: "keyDown", value: KEYS[k] }));
    const up = held.map((k) => ({ type: "keyUp", value: KEYS[k] })).reverse();
    const value = KEYS[name] ?? name;
    return this.acts([{ type: "key", id: "keyboard", actions: [...down, { type: "keyDown", value }, { type: "keyUp", value }, ...up] }]);
  }

  async write(text) {
    for (const letter of text) await this.key(letter);
  }

  /** The mouse along these points, each [x, y, "move" | "down" | "up", pause in ms]. */
  mouse(points, button = "left") {
    const actions = points.flatMap(([x, y, what, pause = 0]) => [
      { type: "pointerMove", duration: 0, x: Math.round(x), y: Math.round(y), origin: "viewport" },
      ...(what === "down" ? [{ type: "pointerDown", button: BUTTONS[button] }] : what === "up" ? [{ type: "pointerUp", button: BUTTONS[button] }] : []),
      ...(pause ? [{ type: "pause", duration: pause }] : []),
    ]);
    return this.acts([{ type: "pointer", id: "mouse", parameters: { pointerType: "mouse" }, actions }]);
  }

  click([x, y], button = "left") {
    const points = [
      [x, y, "move", 40],
      [x, y, "down", 30],
      [x, y, "up"],
    ];
    return this.mouse(points, button);
  }

  /** (WebKitGTK's driver sends the difference with the turn before: each is given on top of all the others.) */
  wheel([x, y], turn) {
    const deltaY = (this.wheeled = (this.wheeled ?? 0) + turn);
    return this.acts([{ type: "wheel", id: "wheel", actions: [{ type: "scroll", duration: 60, x: Math.round(x), y: Math.round(y), deltaX: 0, deltaY, origin: "viewport" }] }]);
  }

  close() {
    return this.ask("DELETE", this.session).catch(() => {});
  }
}

/** Waits until the server started answers at this address: a minute at most (on a busy Mac, 10 seconds were too few). */
async function answers(url, what, child) {
  for (const from = Date.now(); Date.now() - from < 60_000;) {
    if (child.exitCode !== null) throw new Error(`${what} stopped at once (${child.exitCode})`);
    const there = await fetch(url).then(
      () => true,
      () => false,
    );
    if (there) return;
    await sleep(100);
  }
  throw new Error(`${what} never answered at ${url}`);
}

const children = new Set();
process.on("exit", () => children.forEach((child) => child.kill()));

function command(program, args) {
  const out = spawnSync(program, args, { encoding: "utf8" });
  if (out.status !== 0) throw new Error(`${program} ${args.join(" ")}: ${out.error?.message ?? out.stderr}`);
  return out.stdout.trim();
}

// ---------------------------------------------------------------- The screen, waited for

/**
 * A few drawings of the window, for what was drawn before them to be on the screen, by a veil nobody
 * sees. `mark`: a colour put meanwhile in the window's corner and left there; none, the one there is
 * taken away.
 */
const drawings = (mark) => `(async () => {
  const top = document.querySelector("dialog[open]") ?? document.body;
  document.getElementById("run-mark")?.remove();
  if (${!!mark}) {
    const corner = document.createElement("i");
    corner.id = "run-mark";
    corner.style.cssText = "position: fixed; left: 0; top: 0; width: 8px; height: 8px; pointer-events: none; z-index: 2147483647; background: rgb(${mark})";
    top.append(corner);
  }
  const veil = document.createElement("i");
  veil.style.cssText = "position: fixed; inset: 0; pointer-events: none; z-index: 2147483646";
  top.append(veil);
  for (const shade of [0.002, 0.004, 0.002, 0]) {
    veil.style.background = "rgb(127 127 127 / " + shade + ")";
    await new Promise((done) => { requestAnimationFrame(() => setTimeout(done, 20)); setTimeout(done, 120); });
  }
  veil.remove();
  await new Promise((done) => setTimeout(done, 60));
})()`;

// ---------------------------------------------------------------- The application's window, on Linux

/** Armarius started by tauri-driver, on this copy of a library. */
async function startWindow(options, place, env) {
  const port = Number(options.port ?? 4444);
  const child = spawn("tauri-driver", ["--port", String(port), "--native-port", String(port + 1)], {
    env: { ...process.env, ARMARIUS_DATA_DIR: place.data, ARMARIUS_DEVICE_DIR: place.reader, XDG_DATA_HOME: join(place.webview, "data"), XDG_CACHE_HOME: join(place.webview, "cache"), ...env },
    stdio: ["ignore", "inherit", "inherit"],
  });
  children.add(child);
  const server = `http://127.0.0.1:${port}`;
  await answers(`${server}/status`, "tauri-driver", child);
  const driver = await Driver.open(server, { "tauri:options": { application: resolve(options.app) } });
  console.log(`the window: ${JSON.stringify(driver.capabilities)}`);
  const id = command("xdotool", ["search", "--onlyvisible", "--name", "^Armarius$"]).split("\n").at(-1);
  const pid = Number(command("xdotool", ["getwindowpid", id]));
  let shown = [1280, 820];
  // (the window opens at a share of its screen, in the middle of it: here it is to fill the screen)
  command("xdotool", ["windowmove", id, "0", "0"]);
  command("xdotool", ["windowsize", id, String(shown[0]), String(shown[1])]);
  await sleep(700);
  const screen = (file) => command("import", ["-window", "root", "-crop", `${shown[0]}x${shown[1]}+0+0`, "+repage", "-strip", "-define", "png:exclude-chunks=date,time", file]);
  /** The colour on the screen in the window's corner. */
  const corner = () => {
    const out = spawnSync("import", ["-window", "root", "-crop", "1x1+4+4", "+repage", "-depth", "8", "rgb:-"]);
    if (out.status !== 0) throw new Error(`import: ${out.stderr}`);
    return [...out.stdout.subarray(0, 3)];
  };
  let marks = 0;
  /** Waits until the screen shows the window as it is now: a mark put in it is seen, then seen gone. */
  const current = async () => {
    const mark = [250, 5, 20 + (marks++ % 10) * 20];
    const seen = () => corner().every((value, i) => Math.abs(value - mark[i]) < 8);
    for (const there of [true, false])
      for (let i = 0; ; i++) {
        await driver.eval(drawings(there ? mark.join(" ") : null));
        if (seen() === there) break;
        if (i === 30) throw new Error(`the screen is behind the window: a mark ${there ? "put in it is not seen" : "taken away is still there"}`);
      }
  };
  return {
    pid,
    driver,
    screen,
    eval: (expression) => driver.eval(expression),
    key: (name, held) => driver.key(name, held),
    size: async ([width, height]) => {
      command("xdotool", ["windowmove", id, "0", "0"]);
      command("xdotool", ["windowsize", id, String(width), String(height)]);
      await sleep(700);
      const inside = await driver.eval(`[innerWidth, innerHeight]`);
      if (inside[0] !== width || inside[1] !== height) throw new Error(`the window is ${inside.join(" × ")} inside, not ${width} × ${height}`);
      shown = [width, height];
      return inside.join(" × ");
    },
    // the screen's own picture: what is drawn, the box of a list to choose from included. On a screen
    // made for a run, WebKitGTK shows each drawing when the next one comes, or later still on a busy
    // computer: the screen is waited for, then pictured until two pictures in a row are the same
    picture: async (file) => {
      await current();
      let before = "";
      for (let i = 0; i < 12; i++) {
        await driver.eval(drawings(null));
        screen(file);
        const now = createHash("sha256").update(readFileSync(file)).digest("hex");
        if (now === before) break;
        before = now;
      }
    },
    begin: async (kept) => {
      await driver.eval(keep(kept));
      await driver.to("/refresh");
      await sleep(500);
    },
    // The driver answers before it has ended Armarius. Stopped at once, it left it there one time in
    // fifteen, its window open and nobody to close it: the Armarius started next found it, handed it
    // what it was started with and ended, as a second one does, and its window was waited for in vain
    // for five minutes. So the driver goes once Armarius has.
    stop: async () => {
      await driver.close();
      if (options.wait === "old") {
        child.kill();
        children.delete(child);
        return;
      }
      const ended = await gone(pid);
      if (child.exitCode === null && child.signalCode === null) {
        const over = new Promise((done) => child.once("exit", done));
        child.kill();
        await over;
      }
      children.delete(child);
      if (ended) return;
      process.kill(pid, "SIGKILL");
      throw new Error(`Armarius (${pid}) still ran half a minute after its session was closed`);
    },
  };
}

/** Waits until this program has ended, half a minute at most (one that ended and that nobody has asked about yet, a "zombie", has). */
async function gone(pid) {
  for (const from = Date.now(); Date.now() - from < 30_000; await sleep(20)) {
    let said;
    try {
      said = readFileSync(`/proc/${pid}/status`, "utf8");
    } catch {
      return true;
    }
    if (/^State:\s+[ZX]/m.test(said)) return true;
  }
  return false;
}

function needed(options, ...names) {
  for (const name of names) if (!options[name]) usage(`--${name} is needed`);
}

/** The copy of the made-up library a run uses, and the folder of what it says. */
function places(options) {
  needed(options, "app", "from", "out");
  const out = resolve(options.out);
  mkdirSync(out, { recursive: true });
  return { out, place: copyLibrary(join(resolve(options.from), "1000"), resolve(options.work ?? `${out}-work`)) };
}

async function look(options) {
  const { out, place } = places(options);
  const sources = await sourcesStandIn();
  const page = await startWindow(options, place, { ARMARIUS_SOURCES_AT: sources.url });
  try {
    const { lost } = await tour(page, options, { out, place, sources, sleep });
    if (lost.length) process.exitCode = 1;
  } finally {
    sources.close();
    await page.stop();
  }
}

/** Steps written for the page (`words.mjs`), one after the other. */
async function does(page, steps) {
  for (const one of steps) await page.eval(`(async () => { ${one}; await __words.still(150, 3000); })()`);
}

/** The page being read (a book laid out in advance has an empty one beside its first). */
const PAGE_READ = `(document.querySelector("foliate-view")?.renderer?.getContents?.() ?? []).map((c) => c.doc).find((doc) => doc?.body?.textContent?.trim())`;

/** The reader opened on this book, from its page: the words of its first page, once drawn. */
async function read(page, line) {
  await does(page, [...bookPage(line.id, line.title), press(".book-layer .primary")]);
  const shown = `${PAGE_READ}?.body?.textContent?.trim()`;
  for (let i = 0; i < 150; i++) {
    if (await page.eval(`!!(${shown})`)) return page.eval(shown);
    await sleep(100);
  }
  throw new Error(`the reader shows nothing of “${line.title}”: ${await page.eval(`document.querySelector(".reading")?.innerText ?? "no reader"`)}`);
}

/** Its tab closed, and the wall as it was. */
async function closed(page) {
  await page.eval(`(document.querySelectorAll(".tab-close").forEach((b) => b.click()), 0)`);
  await does(page, [wall, typed(".search input", "")]);
}

// ---------------------------------------------------------------- A hand's gestures

async function hands(options) {
  const { out, place } = places(options);
  const page = await startWindow(options, place, {});
  const { driver } = page;
  const lines = [];
  const until = async (what, expression, ms = 10_000) => {
    const started = Date.now();
    while (Date.now() - started < ms) {
      if (await page.eval(`(async () => !!(await (${expression})))()`)) return;
      await sleep(100);
    }
    throw new Error(`${what}: not seen in ${ms / 1000} s`);
  };
  /** The middle of the element an expression gives. */
  const middleOf = (element) =>
    page.eval(
      `(() => { const e = ${element}; if (!e) throw new Error("not there: " + ${JSON.stringify(element)}); const r = e.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()`,
    );
  const middle = (selector) => middleOf(`document.querySelector(${JSON.stringify(selector)})`);
  /** The wall from the start, for the gestures after one that failed. */
  const again = async () => {
    await page.begin({});
    await helped(page, givenWords(["en"], []), sleep);
    await does(page, [wall, `await __words.at("[data-book] .cover img")`]);
  };
  const gesture = async (what, make) => {
    let failed = false;
    try {
      const note = await make();
      lines.push(`- ${what}: ok${note ? ` (${note})` : ""}`);
    } catch (error) {
      failed = true;
      lines.push(`- **${what}: FAILED**: ${error.message}`);
      console.log(`::error::${what}: ${error.message}`);
      process.exitCode = 1;
    }
    console.log(lines.at(-1));
    await page.picture(join(out, `${String(lines.length).padStart(2, "0")}-${what.replace(/[^a-z]+/gi, "-")}${failed ? "FAILED" : ""}.png`));
    if (failed) await again();
  };
  try {
    await page.begin({ "armarius.theme": "light", "armarius.language": "en", "armarius.version.seen": CONF.version, "armarius.library.view": null });
    await helped(page, givenWords(["en"], []), sleep);
    await page.size([1280, 820]);
    const books = await everyBook(page);
    const line = books.find((b) => b.formats.includes("EPUB"));
    writeBook(place.library, line, "EPUB", madeUpEpub(line.title));
    // (the screen made for a run has an English keyboard)
    const latin = books.find((b) => /^[a-z]{6}/i.test(b.title));
    await does(page, [wall, `await __words.at("[data-book] .cover img")`]);

    await gesture("a book opened by a click, left by Escape", async () => {
      await driver.click(await middle("[data-book] .cover"));
      await until("the book's page", `document.querySelector(".book-page")`);
      await page.key("Escape");
      await until("the wall again", `!document.querySelector(".book-page")`);
    });
    await gesture("the wall scrolled by the wheel, its covers drawn", async () => {
      const at = await middle("main.content");
      for (let i = 0; i < 12; i++) {
        await driver.wheel(at, 300);
        await sleep(150);
      }
      const covers = `[...document.querySelectorAll(".cover-grid .cover img")].filter((i) => { const r = i.getBoundingClientRect(); return r.bottom > 0 && r.top < innerHeight; })`;
      await until("the covers", `(() => { const all = ${covers}; return all.length > 3 && all.every((i) => i.complete && i.naturalWidth > 0); })()`);
      const [down, count, from] = await page.eval(`[document.querySelector("main.content").scrollTop, ${covers}.length, new URL(${covers}[0].src).protocol]`);
      if (down < 1000) throw new Error(`12 turns of the wheel moved the wall by ${down} px`);
      return `${Math.round(down)} px, ${count} covers from ${from}`;
    });
    await gesture("a word typed in the search", async () => {
      await page.eval(`(document.querySelector("main.content").scrollTo({ top: 0, behavior: "instant" }), 0)`);
      const word = latin.title.slice(0, 6).toLowerCase();
      await driver.click(await middle(".search input"));
      await driver.write(word);
      const said = await page.eval(`document.querySelector(".search input").value`);
      if (said !== word) throw new Error(`the box holds “${said}”, not “${word}”`);
      await until("the book found", `document.querySelector('[data-book="${latin.id}"]')`);
    });
    await gesture("a cover dragged onto a shelf", async () => {
      const shelf = await page.eval(`window.__TAURI_INTERNALS__.invoke("shelf_create", { name: "Dragged", search: null, books: [] })`);
      await again();
      const book = await page.eval(`Number(document.querySelector("[data-book]").dataset.book)`);
      const from = await middle(`[data-book="${book}"] .cover`);
      const to = await middleOf(`[...document.querySelectorAll(".sidebar button")].find((b) => b.textContent.startsWith("Dragged"))`);
      await page.eval(`(() => {
        const told = (window.__told = []);
        for (const name of ["pointerdown", "pointermove", "pointerup", "pointercancel", "mouseup", "dragstart", "blur", "click"])
          window.addEventListener(name, (e) => (told.at(-1)?.startsWith(name) && name === "pointermove" ? (told[told.length - 1] = name + " " + e.buttons) : told.push(name + " " + (e.buttons ?? "") + (e.target?.tagName ? " " + e.target.tagName : ""))), true);
      })()`);
      const way = Array.from({ length: 16 }, (_, i) => [from[0] + ((to[0] - from[0]) * (i + 1)) / 16, from[1] + ((to[1] - from[1]) * (i + 1)) / 16, "move", 16]);
      // (in one go: the driver forgets the button held from one call to the next; the picture is taken over the shelf)
      const dropped = driver.mouse([[...from, "move", 50], [...from, "down", 50], ...way, [...to, "move", 2500], [...to, "up"]]);
      await sleep(1800);
      page.screen(join(out, "dragging.png"));
      await dropped;
      await until("the book on the shelf", `window.__TAURI_INTERNALS__.invoke("shelves").then((all) => all.some((s) => s.id === ${JSON.stringify(shelf.id)} && s.books.includes(${book})))`).catch(
        async (error) => {
          throw new Error(
            `${error.message}; the page was told: ${(await page.eval(`window.__told`)).join(", ")}; the shelves: ${await page.eval(`window.__TAURI_INTERNALS__.invoke("shelves").then(JSON.stringify)`)}`,
          );
        },
      );
    });
    // (after the drag: once the right button was pressed, WebKitGTK's driver says it is held at every
    // gesture that follows, and a drag then never ends)
    await gesture("a cover's menu", async () => {
      await driver.click(await middle("[data-book] .cover"), "right");
      await until("the menu", `document.querySelector(".context-menu [data-key]")`);
    });
    await gesture("the menu left by Escape", async () => {
      await page.key("Escape");
      await until("the menu gone", `!document.querySelector(".context-menu")`);
    });
    await gesture("a book read, its pages turned by the keyboard, a click and the wheel", async () => {
      await read(page, line);
      const where = () => page.eval(`document.querySelector("foliate-view").lastLocation?.fraction ?? -1`);
      const seen = [await where()];
      const turned = async (what, how) => {
        await how();
        for (let i = 0; i < 50 && (await where()) <= seen.at(-1); i++) await sleep(100);
        seen.push(await where());
        if (seen.at(-1) <= seen.at(-2)) throw new Error(`the page did not turn by ${what} (${seen.join(", ")})`);
        await sleep(500);
      };
      const [left, top, width, height] = await page.eval(`(() => { const r = document.querySelector("foliate-view").getBoundingClientRect(); return [r.left, r.top, r.width, r.height]; })()`);
      await sleep(1000);
      await turned("the key →", () => page.key("ArrowRight"));
      await turned("a click on the right of the text", () => driver.click([left + width * 0.77, top + height / 2]));
      await turned("a click at the right edge", () => driver.click([left + width * 0.98, top + height / 2]));
      await turned("the key → once the page was clicked", () => page.key("ArrowRight"));
      await turned("the wheel", () => driver.wheel([left + width / 2, top + height / 2], 200));
      return seen.map((f) => `${(f * 100).toFixed(1)} %`).join(", ");
    });
  } finally {
    writeFileSync(join(out, "hands.md"), `${lines.join("\n")}\n`);
    await page.stop();
  }
}

// ---------------------------------------------------------------- A book's own script

/** The traces a book can leave in the window. */
const TRACES = `ran: [...new Set(top.__bookRan ?? [])], title: document.title`;

/** Whether the application's own script ran in a page: `public/frame.js` leaves it the window's colours. (Not the
 *  language it gives too: the reader's engine writes the book's own there.) */
const ownRan = (doc) => `!!${doc}?.documentElement?.style.getPropertyValue("--sidebar")`;

/** The things of the page that are pressed, pressed, in the document the expression `doc` gives. */
const pressAll = (doc) => `(async () => {
  const doc = ${doc};
  for (const id of ${JSON.stringify(PRESSED)}) {
    doc.getElementById(id)?.dispatchEvent(new doc.defaultView.MouseEvent("click", { bubbles: true, cancelable: true, view: doc.defaultView }));
    await new Promise((d) => setTimeout(d, 60));
  }
  doc.querySelector("input")?.focus();
  await new Promise((d) => setTimeout(d, 800));
})()`;

/**
 * The page put bare in a frame made as the reader makes its own (a blob:, the same sandbox), with
 * nothing taken out: what the window's rules alone let through. The files of the application's own
 * (`own`) are let in by these rules, and are the control: the frame is seen to run what is allowed.
 */
function bareFrame(page, type, own) {
  const html = hostilePage({ file: "FILE", own });
  return page.eval(`(async () => {
    top.__bookRan = [];
    const file = URL.createObjectURL(new Blob([${JSON.stringify(leaves("script file"))}], { type: "text/javascript" }));
    const src = URL.createObjectURL(new Blob([${JSON.stringify(html)}.replace("FILE", file)], { type: ${JSON.stringify(type)} }));
    const frame = document.createElement("iframe");
    frame.setAttribute("sandbox", "allow-same-origin allow-scripts");
    frame.style.cssText = "position: fixed; top: 60px; left: 60px; width: 600px; height: 500px; z-index: 99; background: white";
    const loaded = new Promise((done) => frame.addEventListener("load", done, { once: true }));
    frame.src = src;
    document.body.append(frame);
    await Promise.race([loaded, new Promise((d) => setTimeout(d, 5000))]);
    await new Promise((d) => setTimeout(d, 1000));
    const drawn = !!frame.contentDocument?.body?.textContent.includes(${JSON.stringify(FIRST_LINE)});
    const own = ${ownRan("frame.contentDocument")};
    if (frame.contentDocument) await ${pressAll("frame.contentDocument")};
    const said = { drawn, own, ${TRACES} };
    frame.remove();
    return said;
  })()`);
}

/** Whether the book's own picture (INSIDE, `#inside`) is drawn in the page being read. */
const insideDrawn = (doc) => `(() => { const i = ${doc}?.getElementById("inside"); return !!i && i.complete && i.naturalWidth > 0; })()`;

/**
 * The notes of the book that misbehaves (`hostileNotes`), one after the other: its call pressed, the
 * note is in the application's own window, not in a frame of the book. Everything of it is pressed.
 * What is wrong with what the window then holds, said; nothing when it is right.
 */
async function notesPressed(page, out) {
  const wrong = [];
  const PANEL = ".reading-footnote";
  const shown = async (is) => {
    for (let i = 0; i < 50; i++) {
      if ((await page.eval(`!!document.querySelector("${PANEL}")`)) === is) return true;
      await sleep(100);
    }
    return false;
  };
  for (const call of ["call-said", "call-short"]) {
    await page.eval(`(${PAGE_READ}?.getElementById("${call}")?.click(), 0)`);
    if (!(await shown(true))) {
      wrong.push(`the note of #${call} was not shown`);
      continue;
    }
    await sleep(500);
    await page.picture(join(out, `a-note-${call}.png`));
    const said = await page.eval(`(async () => {
      const panel = document.querySelector("${PANEL}");
      const text = panel.querySelector(".reading-footnote-text");
      const said = {
        words: text.textContent.includes(${JSON.stringify(NOTE_LINE)}),
        held: [...text.querySelectorAll("*")].filter((e) => /^(script|style|iframe|object|embed|form|input|svg|video|audio|link|a)$/i.test(e.tagName) || [...e.attributes].some((a) => /^on|^style$|^class$|^id$/i.test(a.name) && a.value !== "reading-footnote-link")).map((e) => e.outerHTML.slice(0, 120)),
        dressed: getComputedStyle(document.body).display === "none",
      };
      // (a link of the note inside the book closes it: what is left of it is pressed all the same)
      for (const e of [text, ...text.querySelectorAll("*")]) for (const type of ["mouseover", "click"]) e.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, view: window }));
      await new Promise((d) => setTimeout(d, 500));
      return said;
    })()`);
    if (!said.words) wrong.push(`the note of #${call} lost its words`);
    if (said.held.length) wrong.push(`the note of #${call} brought into the window ${said.held.join(" ")}`);
    if (said.dressed) wrong.push(`the note of #${call} dressed the window`);
    await page.eval(`(document.querySelector("${PANEL}") && window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true })), 0)`);
    if (!(await shown(false))) wrong.push(`the note of #${call} did not close`);
  }
  return wrong;
}

/**
 * The server standing for the network, where the books name their pictures (`NETWORK`, on this
 * computer alone): what arrives is counted, and answered with nothing.
 */
async function farAway() {
  const asked = [];
  const server = createServer((request, response) => {
    asked.push(request.url.split("?")[0]);
    response.writeHead(404).end();
  });
  const { hostname, port } = new URL(NETWORK);
  await new Promise((done, failed) => (server.once("error", failed), server.listen(Number(port), hostname, done)));
  return { asked, close: () => server.close() };
}

/**
 * The trial whole, in the page given. `books`: what opens each in the reader, and whether it holds a
 * picture of its own (`inside`: the MOBI written by hand has none), or notes to be pressed (`notes`);
 * `shelves`: the names of the library's shelves, asked.
 */
async function misbehave(page, { out, books, shelves, own }) {
  mkdirSync(out, { recursive: true });
  const faults = [];
  const lines = [];
  const far = await farAway();
  const title = await page.eval(`document.title`);
  const weigh = async (name, said) => {
    const ran = [...said.ran];
    if (said.title !== title) ran.push(`the window's title is “${said.title}”`);
    if (shelves && (await shelves()).includes(MADE_BY_A_BOOK)) ran.push("the application's commands: a shelf was made");
    if (!said.drawn) faults.push(`${name}: the page was not drawn, so the trial says nothing`);
    if (ran.length) faults.push(`${name}: ran ${ran.join(", ")}`);
    if (said.asked.length) faults.push(`${name}: asked the network for ${said.asked.join(", ")}`);
    if (said.inside === false) faults.push(`${name}: the picture the book holds was not drawn`);
    const asked = said.asked.length ? `**asked the network: ${said.asked.join(", ")}**` : "asked nothing";
    const inside = said.inside === undefined ? "" : said.inside ? ", its own picture drawn" : ", **its own picture not drawn**";
    lines.push(`- ${name}: ${ran.length ? `**ran: ${ran.join(", ")}**` : said.drawn ? "drawn, and nothing of it ran" : "**not drawn**"}; ${asked}${inside}`);
    console.log(lines.at(-1));
  };
  try {
    for (const { name, open, inside, notes } of books) {
      await page.eval(`(top.__bookRan = [], 0)`);
      const from = far.asked.length;
      const drawn = (await open()).includes(FIRST_LINE);
      await sleep(1500);
      await page.picture(join(out, `${name.replace(/[^a-z0-9]+/gi, "-")}.png`));
      if (notes) for (const wrong of await notesPressed(page, out)) faults.push(`${name}: ${wrong}`);
      const doc = `(${PAGE_READ})`;
      await page.eval(pressAll(doc));
      const said = await page.eval(`({ own: ${ownRan(doc)}, ${TRACES} })`);
      if (said.own) said.ran.push("a script file of the application's own");
      const shown = inside ? await page.eval(insideDrawn(doc)) : undefined;
      await sleep(500);
      await weigh(name, { ...said, drawn, inside: shown, asked: far.asked.slice(from) });
      await closed(page);
    }
    for (const type of ["application/xhtml+xml", "text/html"]) {
      const from = far.asked.length;
      const said = await bareFrame(page, type, own);
      await sleep(500);
      await weigh(`the page put bare in a frame, ${type}`, { ...said, asked: far.asked.slice(from) });
      lines.push(`  (the control, a script file of the application's own, which its rules let in: ${said.own ? "ran" : "did not run"})`);
      console.log(lines.at(-1));
    }
  } finally {
    far.close();
  }
  writeFileSync(join(out, "book.md"), `${[...lines, "", ...faults.map((f) => `**${f}**`)].join("\n")}\n`);
  for (const fault of faults) console.log(`::error::${fault}`);
  if (faults.length) process.exitCode = 1;
}

async function book(options) {
  const { out, place } = places(options);
  const page = await startWindow(options, place, {});
  try {
    await page.begin({ "armarius.theme": "light", "armarius.language": "en", "armarius.version.seen": CONF.version });
    await helped(page, givenWords(["en"], []), sleep);
    const all = await everyBook(page);
    const own = [`${await page.eval(`location.protocol + "//" + location.host`)}/frame.js`];
    const epubs = all.filter((b) => b.formats.includes("EPUB"));
    const mobi = all.find((b) => b.formats.includes("MOBI") && !b.formats.some((f) => ["EPUB", "KEPUB", "AZW3"].includes(f)));
    const azw3 = all.find((b) => b.formats.includes("AZW3") && !b.formats.some((f) => ["EPUB", "KEPUB"].includes(f)));
    if (!mobi || !azw3) throw new Error("no book of the made-up library has a MOBI, or an AZW3, and nothing read before it");
    const made = [
      { name: "an EPUB", line: epubs[0], format: "EPUB", bytes: hostileEpub({ own }), inside: true },
      { name: "an EPUB laid out in advance", line: epubs[1], format: "EPUB", bytes: hostileEpub({ own, fixed: true }), inside: true },
      // (the engine makes the files a page names `blob:` addresses only in a page of HTML, XHTML or SVG: in this one the book's picture is never found)
      { name: "an EPUB whose page says it is XML", line: epubs[2], format: "EPUB", bytes: hostileEpub({ own, type: "application/xml" }), inside: false },
      { name: "a MOBI", line: mobi, format: "MOBI", bytes: hostileMobi({ own }), inside: false },
      { name: "an AZW3", line: azw3, format: "AZW3", bytes: hostileAzw3(), inside: true },
      { name: "an EPUB whose notes misbehave", line: epubs[3], format: "EPUB", bytes: hostileNotesEpub(), notes: true },
    ];
    for (const { line, format, bytes } of made) writeBook(place.library, line, format, bytes);
    await misbehave(page, {
      out,
      own,
      books: made.map(({ name, line, inside, notes }) => ({ name, inside, notes, open: () => read(page, line) })),
      shelves: () => page.eval(`window.__TAURI_INTERNALS__.invoke("shelves").then((found) => found.map((s) => s.name))`),
    });
  } finally {
    await page.stop();
  }
}

// ---------------------------------------------------------------- Where the look is kept

/** What the page keeps: the theme, a mark of the run's own, the wallpaper's bytes. */
const KEPT = `(async () => {
  const db = await new Promise((done, no) => { const r = indexedDB.open("armarius-wallpapers", 1); r.onsuccess = () => done(r.result); r.onerror = no; r.onupgradeneeded = () => r.transaction.abort(); }).catch(() => null);
  let images = 0;
  for (const name of db ? db.objectStoreNames : []) images += await new Promise((done) => { const r = db.transaction(name).objectStore(name).count(); r.onsuccess = () => done(r.result); });
  db?.close();
  return { theme: localStorage.getItem("armarius.theme"), mark: localStorage.getItem("webkit-run"), wallpapers: JSON.parse(localStorage.getItem("armarius.wallpapers") ?? "[]").length, images };
})()`;

async function profile(options) {
  const { out, place } = places(options);
  const [own, usual] = [join(place.data, "window"), join(place.webview, "data", CONF.identifier)];
  const lines = [];
  const say = (line) => (lines.push(`- ${line}`), console.log(lines.at(-1)));
  const must = (right, what, seen) => {
    if (!right) throw new Error(`${what}: ${JSON.stringify(seen)}`);
  };
  const filesIn = (folder) => (existsSync(folder) ? readdirSync(folder, { recursive: true, withFileTypes: true }).filter((e) => e.isFile()) : []).map((e) => join(e.parentPath, e.name)).sort();
  const mark = (folder) =>
    filesIn(folder)
      .map((file) => `${file} ${createHash("sha256").update(readFileSync(file)).digest("hex")}`)
      .join("\n");
  /** Armarius opened, what it keeps after `change`, and closed once that is on the disk. */
  const opened = async (change) => {
    const page = await startWindow(options, place, {});
    try {
      await sleep(2000);
      if (change) await change(page);
      const kept = await page.eval(KEPT);
      await sleep(3000);
      return kept;
    } finally {
      await page.stop();
    }
  };
  const first = await opened(async (page) => {
    const url = await page.eval(
      `(() => { const c = document.createElement("canvas"); c.width = 1600; c.height = 900; const g = c.getContext("2d"); g.fillStyle = "#4a6b5d"; g.fillRect(0, 0, 1600, 900); return c.toDataURL("image/jpeg", 0.8); })()`,
    );
    await page.begin({
      "armarius.theme": "compose:oak:wall-own-first",
      "webkit-run": "made up",
      "armarius.version.seen": CONF.version,
      "armarius.wallpaper": JSON.stringify({ url, width: 1600, average: "#4a6b5d" }),
    });
    await sleep(2000);
  });
  must(first.mark === "made up" && first.wallpapers === 1 && first.images === 1, "the look set", first);
  must(filesIn(own).length > 0 && filesIn(usual).length === 0, "the profile is not in the data folder, or something is in the usual place", { own: filesIn(own).length, usual: filesIn(usual) });
  say(`kept in the data folder (${readdirSync(own).sort().join(", ")}), nothing in the usual place`);

  mkdirSync(dirname(usual), { recursive: true });
  renameSync(own, usual);
  const before = mark(usual);
  const copied = await opened();
  must(JSON.stringify(copied) === JSON.stringify(first), "the look of the usual place did not come", { first, copied });
  const changed = await opened((page) => page.begin({ "armarius.theme": "dark" }));
  must(changed.theme === "dark" && changed.mark === "made up", "the look changed in the data folder", changed);
  must(mark(usual) === before, "the usual place was written to", filesIn(usual));
  say("the usual place's look copied the first time, its wallpaper too; changed since in the data folder alone");
  writeFileSync(join(out, "profile.md"), `${lines.join("\n")}\n`);
}

// ---------------------------------------------------------------- Safari, on a Mac

const TYPES = {
  ".html": "text/html",
  ".js": "text/javascript",
  ".mjs": "text/javascript",
  ".css": "text/css",
  ".json": "application/json",
  ".svg": "image/svg+xml",
  ".jpg": "image/jpeg",
  ".png": "image/png",
  ".woff2": "font/woff2",
  ".wasm": "application/wasm",
};

/** The interface built, served with the application's own rules. `given`: files served in place of the folder's. */
async function serve(site, given) {
  const rules = Object.entries(CONF.app.security.csp)
    .map(([name, value]) => `${name} ${value}`)
    .join("; ");
  const server = createServer((request, response) => {
    const { pathname } = new URL(request.url, "http://here");
    const path = pathname === "/" ? "/index.html" : decodeURIComponent(pathname);
    const file = join(site, normalize(path));
    const bytes = given.get(path) ?? (file.startsWith(site) && existsSync(file) && statSync(file).isFile() ? readFileSync(file) : null);
    if (!bytes) {
      response.writeHead(404).end();
      return;
    }
    response.writeHead(200, { "Content-Type": TYPES[extname(path)] ?? "application/octet-stream", "Content-Security-Policy": rules, "Cache-Control": "no-store" });
    response.end(bytes);
  });
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  return { url: `http://127.0.0.1:${server.address().port}`, close: () => server.close() };
}

/** How busy the Mac is, and what of Safari's runs: beside a session refused. */
function busy() {
  const told = (program, args) => (spawnSync(program, args, { encoding: "utf8" }).stdout ?? "").trim();
  const running = told("ps", ["-Aro", "%cpu,etime,comm"]).split("\n").slice(1);
  const safaris = running.filter((line) => /safari/i.test(line));
  return [told("uptime", []), "the busiest:", ...running.slice(0, 8), "Safari's:", ...(safaris.length ? safaris : ["none"])].join("\n  ");
}

async function safari(options) {
  needed(options, "site", "out");
  const out = resolve(options.out);
  const site = resolve(options.site);
  const given = new Map();
  const { url, close } = await serve(site, given);
  const port = Number(options.port ?? 4460);
  const child = spawn("safaridriver", ["-p", String(port)], { stdio: ["ignore", "inherit", "inherit"] });
  children.add(child);
  await answers(`http://127.0.0.1:${port}/status`, "safaridriver", child);
  const driver = await safariSession(() => Driver.open(`http://127.0.0.1:${port}`, { browserName: "safari" }), { state: busy });
  console.log(`Safari: ${JSON.stringify(driver.capabilities)}`);
  const pictured = async () => Buffer.from(await driver.ask("GET", `${driver.session}/screenshot`), "base64");
  /**
   * Waits until Safari's pictures show the page as it is now, as on Linux: a mark put in its corner is
   * seen, then seen gone. (A screen may be of another profile: the mark is known by its red, not to
   * the shade.) Once, the picture of a dialog was of the wall behind it, on a slow Mac.
   */
  let behind = 0;
  const current = async () => {
    for (const there of [true, false])
      for (let i = 0; ; i++) {
        await driver.eval(drawings(there ? "250 5 60" : null));
        const [red, green] = colourAt(await pictured(), 4, 4);
        if (red - green > 120 === there) break;
        behind++;
        if (i === 30) throw new Error(`Safari's picture is behind the page: a mark ${there ? "put in it is not seen" : "taken away is still there"}`);
      }
  };
  const page = {
    eval: (expression) => driver.eval(expression),
    key: (name, held) => driver.key(name, held),
    size: async ([width, height]) => {
      const sized = (w, h) => driver.to("/window/rect", { x: 0, y: 0, width: w, height: h });
      await sized(width, height);
      const [w, h] = await driver.eval(`[outerWidth - innerWidth, outerHeight - innerHeight]`);
      await sized(width + w, height + h);
      await sleep(600);
      const inside = (await driver.eval(`[innerWidth, innerHeight]`)).join(" × ");
      if (inside !== `${width} × ${height}`) console.log(`::warning::Safari's page is ${inside}, not ${width} × ${height}`);
      return inside;
    },
    picture: async (file) => {
      await current();
      writeFileSync(file, await pictured());
    },
    begin: async (kept) => {
      await driver.eval(keep(kept));
      await driver.to("/refresh");
      await sleep(800);
    },
  };
  try {
    await driver.to("/url", { url });
    const { lost } = await tour(page, options, { out, place: null, sources: null, sleep, data: dataWords(join(site, "dev")) });
    console.log(`Safari's picture was behind the page ${behind} times, and waited for`);
    if (lost.length) process.exitCode = 1;
    if (!options.only) {
      // the EPUBs, given one after the other as the file of the book opened: a book each, as in `book`
      // (the place one was left at means nothing in the file of another)
      const own = [`${url}/frame.js`];
      await page.begin({ "armarius.theme": "light", "armarius.language": "en" });
      await helped(page, givenWords(["en"], []), sleep);
      const lines = JSON.parse(readFileSync(join(site, "dev", "library.json"), "utf8")).filter((b) => b.formats.includes("EPUB"));
      const opened = (name, line, bytes, notes = false) => ({
        name,
        ...(notes ? { notes } : { inside: true }),
        open: () => {
          given.set("/dev/books/sample.epub", bytes);
          return read(page, line);
        },
      });
      const books = [
        opened("an EPUB", lines[0], hostileEpub({ own })),
        opened("an EPUB laid out in advance", lines[1], hostileEpub({ own, fixed: true })),
        opened("an EPUB whose notes misbehave", lines[2], hostileNotesEpub(), true),
      ];
      await misbehave(page, { out: join(out, "book"), own, books, shelves: null });
    }
  } finally {
    await driver.close();
    close();
  }
}

function standIn(options) {
  needed(options, "from");
  const english = JSON.parse(readFileSync(join(ROOT, "src", "locales", "en.json"), "utf8"));
  const to = join(ROOT, "public", "dev");
  if (existsSync(join(to, "library.json"))) throw new Error(`${to} holds a library already`);
  console.log(`${madeUpDev(join(resolve(options.from), "1000", "library"), to, english)} books made up in ${to}`);
}

// ---------------------------------------------------------------- Main

const [what, ...rest] = process.argv.slice(2);
const options = {};
for (let i = 0; i < rest.length; i += 2) {
  if (!rest[i].startsWith("--") || rest[i + 1] === undefined) usage(`unexpected "${rest[i]}"`);
  options[rest[i].slice(2)] = rest[i + 1];
}
const alive = (pid) => {
  try {
    return !/^State:\s+[ZX]/m.test(readFileSync(`/proc/${pid}/status`, "utf8"));
  } catch {
    return false;
  }
};

/** The trial (never merged): closed and opened again, stopped as before (`--wait old`) or as now. */
async function reopen(options) {
  const { place } = places(options);
  const told = (program, args) => (spawnSync(program, args, { encoding: "utf8" }).stdout ?? "").trim();
  const count = { openings: 0, left: 0, hung: 0, "hung after one left": 0, "hung after none left": 0 };
  let last = 0;
  for (let n = 1; n <= Number(options.times); n++) {
    const before = last && alive(last);
    if (before) count.left++;
    count.openings++;
    const got = await Promise.race([startWindow(options, place, {}), sleep(20_000).then(() => null)]).catch((error) => error);
    if (!got || got instanceof Error) {
      count.hung++;
      count[before ? "hung after one left" : "hung after none left"]++;
      const owner = told("gdbus", ["call", "--session", "--dest", "org.freedesktop.DBus", "--object-path", "/org/freedesktop/DBus", "--method", "org.freedesktop.DBus.GetConnectionUnixProcessID", `${CONF.identifier}.SingleInstance`]);
      console.log(`HUNG ${n}: ${got ? got.message : "no window in 20 s"}; the one before, ${last}, ${before ? "was still there" : "had ended"}; the name of the one Armarius is held by ${owner || "nobody"}`);
      for (const child of children) child.kill();
      children.clear();
      spawnSync("pkill", ["-9", "-x", "Armarius"]);
      spawnSync("pkill", ["-9", "WebKitWebDriver"]);
      last = 0;
      await sleep(1500);
      continue;
    }
    last = got.pid;
    await sleep(800);
    await got.eval(KEPT);
    await got.stop();
    if (options.wait === "old") await sleep(1000);
  }
  console.log(`RESULT ${options.wait}: ${JSON.stringify(count)}`);
}

const runs = { reopen, look, hands, book, profile, page: safari, "stand-in": standIn };
if (!runs[what]) usage();
await runs[what](options);
process.exit(process.exitCode ?? 0);
