// Armarius timed in its own window: the application built for release, started on a made-up
// library, driven through WebView2's debugging port. Windows only: WebKit, the window of macOS,
// has no such port.
//
// What it depends on: Node 24 (its own WebSocket and fetch speak to the port), the Rust toolchain
// and pnpm, as for building Armarius. No package is added.
//
//   node scripts/window-run.mjs build
//       Builds the application for release (`tauri build --no-bundle`), under an identifier of its
//       own, app.armarius.window-run: an Armarius started for release hands itself over to one
//       already running (the single-instance plugin, which finds it by its identifier), and
//       would give the run to the reader's own window. Nothing else differs from the release.
//       The program is src-tauri/target/release/Armarius.exe; the next ordinary build replaces it.
//
//   node scripts/window-run.mjs prepare --work <folder> [--books 1000,10000,100000] [--small-covers]
//       For each size, a made-up library (examples/make_library.rs, covers of the size and weight
//       of real ones unless --small-covers), and its data folder made by examples/measure.rs, whose
//       table is kept beside it (measure-<books>.md): the index, the thumbnails, the library named.
//       The series are not checked on the internet (Settings › watch "off"): the first opening of
//       a library checks every series due, and a made-up one has thousands.
//       <work> is a folder made for it, nested (never a new folder at a disk's root): at 100,000
//       books it holds some 80 GB with real covers.
//
//   node scripts/window-run.mjs time --work <folder> [--books 1000,10000,100000] [--runs 5] [--trace <folder>] [--group series|author|tag|year]
//       Starts the application <runs> times on each library and times, each time:
//       - from the start of the program to the page's head drawn, to the first cover, and to every
//         cover of the first screen drawn; when the page itself began to load;
//       - the bytes the window is sent until then, by the commands (get_library first), the
//         application's own files, and the thumbnails;
//       - the memory held once open: the program and its WebView2 processes (private working set),
//         and the page's JavaScript heap;
//       - one letter typed in the search, and a word typed key by key (150 ms between keys), to
//         the list drawn, and each key to its letter shown in the box;
//       - a book marked read (a cover chosen, "Mark as read") to its mark drawn on the wall, and
//         to the end of the last long task it set going; then marked unread again;
//       - a scroll down the wall, then down the table (the table drawn from its button first): the
//         frames that missed the screen's refresh, and the longest; the frames drawn over 50 ms
//         late, and of those the ones where the page itself worked over 50 ms. A frame can be late
//         with the page doing nothing: when the GPU is slow to take frames (on 2026-12-10, frames of
//         0.1 to 0.5 s were seen, the page idle, while the processor was busy with other work: see
//         docs/JOURNAL.md). The run marks a book read and unread in the library's folder itself.
//       - the screen the window was on (its refresh, pixel ratio, size) and the GPU drawing it:
//         compare only starts on the same screen.
//       The table of figures (median, and the smallest and largest of the runs) is written to
//       <work>/window-<date>.md, with every value in window-<date>.json.
//       With --group, every start opens on the wall grouped that way (session 35): its scroll is
//       the wall grouped's, its heads included; without it the wall is not grouped.
//       With --trace, the wall's scroll of each start is traced (every process: the page, the
//       GPU's, the browser's) into <folder>/wall-<books>-<start>-<attempt>.json, some 150 MB
//       each, for DevTools' performance panel ("Load profile").
//       With --home, three books are open in the reader (the first start, not timed, opens them;
//       the data folder's reading.json is put back as it was at the end): Armarius opens on its
//       home page, and only the start is timed, to the home page's covers (written to
//       <work>/window-home-<date>.md).
//
//   node scripts/window-run.mjs pages --work <folder> [--books 1000] [--out <folder>]
//       The run through the whole application, for a release: every page opened one after the
//       other, and a picture kept of each (PNG, in <out>, by default <work>/pages-<date>).
//
// Common options: --app <Armarius.exe> (default: the one `build` makes), --port N (9232).
//
// While it runs, the window must stay on the screen, uncovered: a hidden WebView2 slows its
// frames down. Use nothing else on the computer, as for any measure. The libraries and the work
// folder are not removed: remove <work> when done.

import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const TAURI = join(ROOT, "src-tauri");
const IDENTIFIER = "app.armarius.window-run";
const DEFAULT_APP = join(TAURI, "target", "release", "Armarius.exe");

// ---------------------------------------------------------------- Arguments

function parse(argv) {
  const [command, ...rest] = argv;
  const options = {};
  for (let i = 0; i < rest.length; i++) {
    const name = rest[i];
    if (!name.startsWith("--")) usage(`unexpected "${name}"`);
    const key = name.slice(2);
    if (key === "small-covers" || key === "home") options[key] = true;
    else if (i + 1 < rest.length) options[key] = rest[++i];
    else usage(`${name} needs a value`);
  }
  return { command, options };
}

function usage(why) {
  if (why) console.error(why);
  console.error("usage: node scripts/window-run.mjs build | prepare | time | pages  (the head of this file says how)");
  process.exit(2);
}

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

function run(program, args, options = {}) {
  console.log(`> ${[program, ...args].join(" ")}`);
  const out = spawnSync(program, args, {
    stdio: options.capture ? ["ignore", "pipe", "inherit"] : "inherit",
    encoding: "utf8",
    shell: options.shell ?? false,
    cwd: options.cwd ?? ROOT,
    env: { ...process.env, ...options.env },
  });
  if (out.status !== 0) {
    console.error(`${program} failed (${out.status ?? out.error})`);
    process.exit(1);
  }
  return out.stdout;
}

const sizesOf = (options, fallback) => (options.books ?? fallback).split(",").map((n) => Number(n.replace(/[_\s]/g, "")));

const today = () => new Date().toISOString().slice(0, 10);

// ---------------------------------------------------------------- build and prepare

function build() {
  const config = join(TAURI, "target", "window-run.tauri.json");
  mkdirSync(dirname(config), { recursive: true });
  writeFileSync(config, JSON.stringify({ identifier: IDENTIFIER }));
  // (pnpm is a .cmd on Windows, run through the shell: one line, the path quoted)
  run(`pnpm tauri build --no-bundle --config "${config}"`, [], { shell: true });
  console.log(`built: ${DEFAULT_APP}`);
}

function libraryPlace(work, books) {
  const base = join(resolve(work), String(books));
  return { base, library: join(base, "library"), measure: join(base, "measure"), data: join(base, "measure", "data"), webview: join(base, "webview") };
}

function prepare(options) {
  if (!options.work) usage("--work is needed");
  for (const books of sizesOf(options, "1000,10000,100000")) {
    const place = libraryPlace(options.work, books);
    if (existsSync(join(place.library, "armarius.json"))) {
      console.log(`${books} books: the library is there already (${place.library})`);
    } else {
      mkdirSync(place.base, { recursive: true });
      run("cargo", ["run", "--release", "--example", "make_library", "--", place.library, String(books), ...(options["small-covers"] ? [] : ["--real-covers"])], { cwd: TAURI });
    }
    const table = run("cargo", ["run", "--release", "--example", "measure", "--", place.library, place.measure, "--only", "fast", "--runs", "5"], { cwd: TAURI, capture: true });
    writeFileSync(join(place.base, `measure-${books}.md`), table);
    console.log(table);
    // the series are not checked on the internet at the opening (a made-up library has thousands)
    const settingsFile = join(place.data, "settings.json");
    const settings = existsSync(settingsFile) ? JSON.parse(readFileSync(settingsFile, "utf8")) : {};
    writeFileSync(settingsFile, JSON.stringify({ ...settings, watchFrequency: "off" }, null, 2));
  }
}

// ---------------------------------------------------------------- The debugging port

/** One connection to the browser of WebView2; pages are reached through their session. */
class Port {
  constructor(url) {
    this.socket = new WebSocket(url);
    this.next = 1;
    this.waiting = new Map();
    this.listeners = [];
    this.opened = new Promise((done, failed) => {
      this.socket.addEventListener("open", () => done());
      this.socket.addEventListener("error", () => failed(new Error(`the debugging port refused ${url}`)));
    });
    this.socket.addEventListener("message", (event) => {
      const message = JSON.parse(event.data);
      if (message.id !== undefined) {
        const waiter = this.waiting.get(message.id);
        this.waiting.delete(message.id);
        if (message.error) waiter?.failed(new Error(`${waiter.method}: ${message.error.message}`));
        else waiter?.done(message.result);
      } else {
        for (const listener of this.listeners) listener(message);
      }
    });
  }

  send(method, params = {}, sessionId) {
    const id = this.next++;
    this.socket.send(JSON.stringify({ id, method, params, ...(sessionId ? { sessionId } : {}) }));
    return new Promise((done, failed) => this.waiting.set(id, { done, failed, method }));
  }

  on(listener) {
    this.listeners.push(listener);
  }

  close() {
    this.socket.close();
  }
}

/** The page of the window, once attached: commands, evaluations and input. */
class Page {
  constructor(port, sessionId) {
    this.port = port;
    this.sessionId = sessionId;
  }

  send(method, params) {
    return this.port.send(method, params, this.sessionId);
  }

  /** Runs `expression` in the page and gives its value (awaited when it is a promise). */
  async eval(expression, timeout = 600_000) {
    const answer = await this.send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true, timeout });
    if (answer.exceptionDetails) throw new Error(`in the page: ${answer.exceptionDetails.exception?.description ?? answer.exceptionDetails.text}`);
    return answer.result.value;
  }

  async click(x, y, modifiers = 0, button = "left") {
    await this.send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y, modifiers });
    await this.send("Input.dispatchMouseEvent", { type: "mousePressed", x, y, modifiers, button, clickCount: 1 });
    await this.send("Input.dispatchMouseEvent", { type: "mouseReleased", x, y, modifiers, button, clickCount: 1 });
  }

  /** Clicks the middle of the first element `selector` finds; false when there is none. */
  async clickOn(selector, modifiers = 0, button = "left") {
    const at = await this.eval(
      `(() => { const e = document.querySelector(${JSON.stringify(selector)}); if (!e) return null; e.scrollIntoView({ block: "nearest" }); const r = e.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()`,
    );
    if (!at) return false;
    await this.click(at[0], at[1], modifiers, button);
    return true;
  }

  async key(key, { modifiers = 0, commands } = {}) {
    const named = { Backspace: [8, "Backspace"], Escape: [27, "Escape"], Enter: [13, "Enter"], PageDown: [34, "PageDown"] };
    const [code, codeName] = named[key] ?? [key.toUpperCase().charCodeAt(0), /[a-z]/i.test(key) ? `Key${key.toUpperCase()}` : ""];
    const text = named[key] || modifiers ? undefined : key;
    await this.send("Input.dispatchKeyEvent", {
      type: "keyDown",
      key,
      code: codeName,
      windowsVirtualKeyCode: code,
      nativeVirtualKeyCode: code,
      modifiers,
      text,
      unmodifiedText: text,
      ...(commands ? { commands } : {}),
    });
    await this.send("Input.dispatchKeyEvent", { type: "keyUp", key, code: codeName, windowsVirtualKeyCode: code, nativeVirtualKeyCode: code, modifiers });
  }
}

/** The wall's grouping at every start (`--group`), or none. */
let GROUP = null;

/** What the page is given before its own script runs: marks of what is drawn, and helpers. */
function probe(group) {
  /* global window, document, requestAnimationFrame */
  const W = (window.__windowRun = { marks: {}, longTasks: [], longFrames: [], keys: [], echoes: [] });
  // every start opens on the wall: the window remembers the table from one opening to the next,
  // and a run stopped while on the table would leave it there
  window.localStorage.removeItem("armarius.library.view");
  // grouped as asked, or not grouped (the window remembers its grouping too)
  if (group) window.localStorage.setItem("armarius.library.group", group);
  else window.localStorage.removeItem("armarius.library.group");
  /** In a frame's callback: the moment that frame has been drawn (the task after its painting). */
  const drawnNow = () =>
    new Promise((done) => {
      const channel = new MessageChannel();
      channel.port1.onmessage = () => done(performance.now());
      channel.port2.postMessage(0);
    });
  /** Waits for `test` to hold in a frame, and gives the moment that frame was drawn. */
  W.drawnWhen = (test, timeout = 120_000) =>
    new Promise((done, failed) => {
      const started = performance.now();
      const frame = () => {
        let held;
        try {
          held = test();
        } catch {
          held = false;
        }
        if (held) drawnNow().then(done);
        else if (performance.now() - started > timeout) failed(new Error("not drawn in time"));
        else requestAnimationFrame(frame);
      };
      requestAnimationFrame(frame);
    });
  try {
    new PerformanceObserver((list) => list.getEntries().forEach((e) => W.longTasks.push([e.startTime, e.duration]))).observe({ type: "longtask", buffered: true });
  } catch {
    W.noLongTasks = true;
  }
  // a frame drawn over 50 ms after the page first needed it (a "long animation frame"). Its length
  // is the page's work (scripts, style, layout) and its wait for the screen to take a frame: when
  // the screen is slow to take frames, the page waits with nothing to do, and the frame is long all
  // the same. So each is kept with the page's own work in it: its scripts, and its drawing from
  // `renderStart` on (requestAnimationFrame, style, layout, painting's preparation).
  try {
    new PerformanceObserver((list) =>
      list.getEntries().forEach((e) => {
        const render = e.renderStart ? e.startTime + e.duration - e.renderStart : 0;
        const scripts = (e.scripts ?? []).reduce((sum, script) => sum + script.duration, 0);
        W.longFrames.push([e.startTime, e.duration, render, scripts + render]);
      }),
    ).observe({
      type: "long-animation-frame",
      buffered: true,
    });
  } catch {
    W.noLongFrames = true;
  }
  /** The covers of the wall on the screen. */
  W.coversOnScreen = () => {
    const scroller = document.querySelector("main.content");
    if (!scroller) return [];
    const box = scroller.getBoundingClientRect();
    return [...document.querySelectorAll(".cover-grid .book-card .cover img")].filter((img) => {
      const r = img.getBoundingClientRect();
      return r.width > 0 && r.bottom > box.top && r.top < box.bottom;
    });
  };
  W.drawnWhen(() => document.querySelector("header.page-head")).then((t) => (W.marks.head = t));
  // (and whether those covers were the home page's: a start that opens on it must not draw the wall first)
  W.drawnWhen(() => W.coversOnScreen().some((img) => img.complete && img.naturalWidth > 0)).then((t) => {
    W.marks.firstCover = t;
    W.marks.firstOnHome = !!document.querySelector(".home-shelves");
  });
  W.drawnWhen(() => {
    const covers = W.coversOnScreen();
    W.marks.coversCount = covers.length;
    return covers.length > 0 && covers.every((img) => img.complete);
  }).then((t) => (W.marks.covers = t));
  // the keys typed, and each one's letter shown in the box
  document.addEventListener(
    "keydown",
    (e) => {
      W.keys.push(e.timeStamp);
      const input = e.target;
      if (input?.tagName === "INPUT" && e.key.length === 1 && !e.ctrlKey && !e.altKey && !e.metaKey) {
        const at = e.timeStamp;
        const expected = input.value + e.key;
        const echoes = W.echoes;
        W.drawnWhen(() => input.value === expected, 10_000).then(
          (t) => echoes.push(t - at),
          () => echoes.push(Infinity),
        );
      }
    },
    true,
  );
  document.addEventListener("click", (e) => (W.lastClick = e.timeStamp), true);
  // a window hidden or minimized draws no frame: a start where it happened is not kept
  W.hidden = document.hidden;
  document.addEventListener("visibilitychange", () => (W.hidden ||= document.hidden));
  /** The frames drawn while `W.recording` holds: their times. */
  W.record = () => {
    W.frames = [];
    W.recording = true;
    const frame = (t) => {
      W.frames.push(t);
      if (W.recording) requestAnimationFrame(frame);
    };
    requestAnimationFrame(frame);
  };
  W.stop = () => {
    W.recording = false;
    const gaps = W.frames.slice(1).map((t, i) => t - W.frames[i]);
    return gaps;
  };
}

/** Starts the application and attaches to its page before the page's own script runs. */
/** The application started last, stopped if the run ends on a failure. */
let running = null;
process.on("exit", () => running && spawnSync("taskkill", ["/PID", String(running.pid), "/T", "/F"], { stdio: "ignore" }));

async function start(app, place, port) {
  const started = Date.now();
  const child = spawn(app, [], {
    env: {
      ...process.env,
      ARMARIUS_DATA_DIR: place.data,
      WEBVIEW2_USER_DATA_FOLDER: place.webview,
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}`,
    },
    stdio: "ignore",
  });
  running = child;
  let exited = null;
  child.on("exit", (code) => (exited = code ?? "killed"));
  let version = null;
  while (!version) {
    if (exited !== null) throw new Error(`Armarius stopped at once (${exited}): is another one running with the identifier ${IDENTIFIER}?`);
    if (Date.now() - started > 60_000) throw new Error(`no debugging port on ${port} after a minute: WebView2 did not take WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`);
    try {
      version = await (await fetch(`http://127.0.0.1:${port}/json/version`)).json();
    } catch {
      await sleep(5);
    }
  }
  const portOpened = Date.now();
  const browser = new Port(version.webSocketDebuggerUrl);
  await browser.opened;
  const network = new Map();
  const outside = new Set();
  const errors = [];
  const attached = new Promise((done) => {
    browser.on(async (message) => {
      if (message.method === "Target.attachedToTarget" && message.params.targetInfo.type === "page") {
        const page = new Page(browser, message.params.sessionId);
        const url = message.params.targetInfo.url;
        // sent at once, in this order: the page navigates some 100 ms after it is attached, and
        // the probe must be there before (it is only given to a page whose Page domain is on)
        await Promise.all([
          page.send("Page.enable"),
          page.send("Page.addScriptToEvaluateOnNewDocument", { source: `(${probe.toString()})(${JSON.stringify(GROUP)})` }),
          page.send("Network.enable"),
          page.send("Runtime.enable"),
          page.send("Emulation.setFocusEmulationEnabled", { enabled: true }),
          page.send("Runtime.runIfWaitingForDebugger"),
        ]);
        await page.send("Page.bringToFront").catch(() => {});
        done({ page, lateUrl: url.startsWith("http") ? url : null });
      }
      const p = message.params ?? {};
      if (message.method === "Network.requestWillBeSent") {
        network.set(p.requestId, { url: p.request.url, bytes: 0 });
        const host = new URL(p.request.url).hostname;
        if (!/(^|\.)localhost$/.test(host) && !p.request.url.startsWith("data:") && !p.request.url.startsWith("blob:")) outside.add(host);
      } else if (message.method === "Network.dataReceived" && network.has(p.requestId)) {
        network.get(p.requestId).bytes += p.dataLength;
      } else if (message.method === "Network.loadingFinished" && network.has(p.requestId)) {
        const request = network.get(p.requestId);
        request.encoded = p.encodedDataLength;
        request.done = true;
      } else if (message.method === "Runtime.exceptionThrown") {
        errors.push(p.exceptionDetails?.exception?.description ?? p.exceptionDetails?.text);
      } else if (message.method === "Runtime.consoleAPICalled" && p.type === "error") {
        errors.push(p.args?.map((a) => a.value ?? a.description).join(" "));
      }
    });
  });
  await browser.send("Target.setAutoAttach", { autoAttach: true, waitForDebuggerOnStart: true, flatten: true });
  const { page, lateUrl } = await attached;
  return { child, browser, page, started, portOpened, network, outside, errors, lateUrl, exited: () => exited };
}

/** Waits until the page holds the application, not the blank page WebView2 begins with. */
async function untilLoaded(page) {
  for (let i = 0; i < 6000; i++) {
    const href = await page.eval(`location.href`).catch(() => "");
    if (href.startsWith("http")) return;
    await sleep(10);
  }
  throw new Error("the page never loaded the application");
}

async function stop(session) {
  session.browser.close();
  const pid = session.child.pid;
  // as the window's close button does (WM_CLOSE), then by force
  spawnSync("taskkill", ["/PID", String(pid)], { stdio: "ignore" });
  for (let i = 0; i < 150 && session.exited() === null; i++) await sleep(100);
  if (session.exited() === null) spawnSync("taskkill", ["/PID", String(pid), "/T", "/F"], { stdio: "ignore" });
  for (let i = 0; i < 50 && session.exited() === null; i++) await sleep(100);
  await sleep(1500);
}

/** The private working set of the program and of every process under it (WebView2's), in bytes. */
function memoryOf(pid) {
  const script = `
$all = Get-CimInstance Win32_Process | Select-Object ProcessId,ParentProcessId,Name,CommandLine
$perf = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process | Select-Object IDProcess,WorkingSetPrivate
@{ all = $all; perf = $perf } | ConvertTo-Json -Depth 3 -Compress`;
  const out = spawnSync("powershell", ["-NoProfile", "-Command", script], { encoding: "utf8", maxBuffer: 64 * 1024 * 1024 });
  const { all, perf } = JSON.parse(out.stdout);
  const tree = new Set([pid]);
  for (let grew = true; grew;) {
    grew = false;
    for (const p of all) if (tree.has(p.ParentProcessId) && !tree.has(p.ProcessId)) grew = tree.add(p.ProcessId) && true;
  }
  const own = new Map(perf.map((p) => [p.IDProcess, Number(p.WorkingSetPrivate)]));
  const line = new Map(all.map((p) => [p.ProcessId, p.CommandLine ?? ""]));
  let program = 0;
  let webview = 0;
  // WebView2's processes by kind: browser (no --type), renderer (the page), gpu-process, utility…
  const kinds = {};
  for (const id of tree) {
    const bytes = own.get(id) ?? 0;
    if (id === pid) program += bytes;
    else {
      webview += bytes;
      const kind = /--type=([\w-]+)/.exec(line.get(id))?.[1] ?? "browser";
      kinds[kind] = (kinds[kind] ?? 0) + bytes;
    }
  }
  return { program, webview, kinds, processes: tree.size };
}

// ---------------------------------------------------------------- One timed start

const W = "window.__windowRun";

/** The text under the page's title, which says what the list shows. */
const HEAD_TEXT = `document.querySelector("header.page-head p[aria-live]")?.textContent ?? ""`;

async function typeAndWait(page, query, before, gap) {
  await page.eval(`(${W}.keys = [], ${W}.echoes = [], 0)`);
  for (const letter of query) {
    await page.key(letter);
    if (gap) await sleep(gap);
  }
  // the list for the whole word: no list awaited, and the line under the title changed
  const drawn = await page.eval(
    `${W}.drawnWhen(() => document.querySelector(".search input")?.value === ${JSON.stringify(query)} && !document.querySelector("[data-awaited]") && (${HEAD_TEXT}) !== ${JSON.stringify(before)} && (${HEAD_TEXT}).includes(${JSON.stringify(query)}))`,
  );
  await sleep(300);
  const { keys, echoes } = await page.eval(`({ keys: ${W}.keys, echoes: ${W}.echoes })`);
  return { drawn: drawn - keys[keys.length - 1], fromFirst: drawn - keys[0], echoWorst: Math.max(...echoes) };
}

async function clearSearch(page, before) {
  await page.clickOn(".search input");
  await page.key("a", { modifiers: 2, commands: ["selectAll"] });
  await page.key("Backspace");
  await page.eval(`${W}.drawnWhen(() => !document.querySelector("[data-awaited]") && (${HEAD_TEXT}) === ${JSON.stringify(before)})`);
  await sleep(500);
}

/**
 * Scrolls the page down by `distance` pixels at `speed` pixels a second; the frames' intervals.
 * With `trace`, the scroll is traced (see `tracer`).
 */
async function scrollDown(page, distance, speed, trace = null) {
  await page.eval(`(document.querySelector("main.content").scrollTop = 0, 0)`);
  await sleep(800);
  const at = await page.eval(`(() => { const r = document.querySelector("main.content").getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height * 0.6]; })()`);
  const [tasksBefore, framesBefore] = await page.eval(`[${W}.longTasks.length, ${W}.longFrames.length]`);
  const tracing = trace ? await trace.begin() : null;
  await page.eval(`(${W}.record(), 0)`);
  await page.send("Input.synthesizeScrollGesture", { x: at[0], y: at[1], yDistance: -distance, speed, gestureSourceType: "mouse", preventFling: true });
  await sleep(300);
  const gaps = await page.eval(`${W}.stop()`);
  if (tracing) await trace.end(tracing);
  const reached = await page.eval(`document.querySelector("main.content").scrollTop`);
  const tasks = await page.eval(`${W}.longTasks.slice(${tasksBefore})`);
  const frames = await page.eval(`${W}.longFrames.slice(${framesBefore})`);
  // the page's own work in each long frame: its scripts and its drawing, or the long tasks run in
  // it if they took longer (work that is not a script: a garbage collection, a decoding)
  const workOf = ([start, length, , work]) => {
    const inFrame = tasks.filter(([at, taskLength]) => at < start + length && at + taskLength > start).reduce((sum, [, taskLength]) => sum + taskLength, 0);
    return Math.max(work ?? 0, inFrame);
  };
  const work = frames.map(workOf);
  return {
    gaps,
    reached,
    longTasks: tasks.length,
    longestTask: Math.max(0, ...tasks.map(([, length]) => length)),
    longFrames: frames.length,
    longestLongFrame: Math.max(0, ...frames.map(([, length]) => length)),
    workFrames: work.filter((w) => w > 50).length,
    longestWork: Math.max(0, ...work),
  };
}

/**
 * A trace of what every process of WebView2 did (the page, the GPU's, the browser's), saved as a
 * file DevTools' performance panel opens ("Load profile"): `begin` before, `end` after.
 */
function tracer(browser, folder, name) {
  return {
    async begin() {
      const events = [];
      let complete;
      const done = new Promise((resolved) => (complete = resolved));
      browser.on((message) => {
        if (message.method === "Tracing.dataCollected") events.push(...message.params.value);
        else if (message.method === "Tracing.tracingComplete") complete();
      });
      const categories = [
        "devtools.timeline",
        "disabled-by-default-devtools.timeline",
        "disabled-by-default-devtools.timeline.frame",
        "v8.execute",
        "blink.user_timing",
        "toplevel",
        "latencyInfo",
        "input",
        "benchmark",
        "cc",
        "gpu",
        "viz",
      ];
      await browser.send("Tracing.start", { transferMode: "ReportEvents", traceConfig: { includedCategories: categories } });
      return { events, done };
    },
    async end({ events, done }) {
      await browser.send("Tracing.end");
      await done;
      mkdirSync(folder, { recursive: true });
      const file = join(folder, `${name}.json`);
      writeFileSync(file, JSON.stringify({ traceEvents: events }));
      console.log(`\n  trace: ${file}`);
    },
  };
}

function framesOf(gaps, refresh) {
  // a frame that missed the screen's refresh: an interval longer than one refresh and a half
  const long = gaps.filter((g) => g > refresh * 1.5);
  const missed = long.reduce((n, g) => n + Math.round(g / refresh) - 1, 0);
  // and one longer than a refresh of a screen at 60 Hz, whatever this screen's
  const over16 = gaps.filter((g) => g > 1000 / 60 + 1).length;
  return { frames: gaps.length, long: long.length, missed, over16, longest: Math.max(0, ...gaps) };
}

/**
 * Opens three books in the reader, as if they were being read (the books added last, at a place
 * each): the next start opens on the home page. Through the page's own commands, in the data
 * folder the run was given.
 */
async function openThreeBooks(page) {
  const opened = await page.eval(`(async () => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    const bytes = await invoke("library_ask", { question: { query: "", filters: {}, order: "added", descending: true, relevance: false } });
    const ids = Array.from(new Uint32Array(bytes, 12, 3));
    const books = await invoke("library_lines", { ids });
    const tabs = books.map((b) => b.uuid).filter(Boolean);
    await invoke("reading_save_tabs", { tabs, active: null });
    for (const [i, uuid] of tabs.entries()) await invoke("reading_save_place", { book: uuid, place: { format: "EPUB", fraction: 0.2 * (i + 1), at: "" } });
    return tabs.length;
  })()`);
  if (opened !== 3) throw new Error(`three books could not be opened in the reader (${opened})`);
}

/** `trace`: { folder, name }, to trace the wall's scroll. `home`: the start opens on the home page, and only it is timed. */
async function timedStart(app, place, port, trace = null, home = false) {
  const s = await start(app, place, port);
  const { page } = s;
  await untilLoaded(page);
  if (s.lateUrl || !(await page.eval(`!!window.__windowRun`))) throw new Error(`the page began before the probe was given to it (${s.lateUrl ?? "attached too late"}): its start cannot be timed`);
  const out = { portAfter: s.portOpened - s.started };
  // the start: the page's marks, in the page's own clock, from the program's start
  const marks = await page.eval(`${W}.drawnWhen(() => ${W}.marks.head && ${W}.marks.covers && ${W}.marks.firstCover).then(() => ({ origin: performance.timeOrigin, ...${W}.marks }))`);
  const since = (t) => marks.origin + t - s.started;
  out.pageBegins = marks.origin - s.started;
  out.head = since(marks.head);
  out.firstCover = since(marks.firstCover);
  out.covers = since(marks.covers);
  out.coversCount = marks.coversCount;
  // what the window was sent until every cover of the first screen was drawn
  await sleep(2000);
  const sent = { commands: 0, library: 0, files: 0, thumbs: 0, other: 0, requests: 0 };
  for (const r of s.network.values()) {
    const bytes = Math.max(r.bytes, r.encoded ?? 0);
    const url = new URL(r.url);
    sent.requests++;
    if (url.hostname === "ipc.localhost") {
      sent.commands += bytes;
      if (url.pathname === "/get_library") sent.library = Math.max(sent.library, bytes);
    } else if (url.hostname === "tauri.localhost") sent.files += bytes;
    else if (url.hostname === "asset.localhost") sent.thumbs += bytes;
    else sent.other += bytes;
  }
  out.sent = sent;
  // the library: asked, answered to its last byte, then shown (the first cover drawn: since
  // version 0.7 the page's head comes before the library), in the page's own timings (the port says nothing of a command's answer before it has come whole)
  const asked = await page.eval(`performance.getEntriesByType("resource").filter((e) => e.name.includes("ipc.localhost/get_library")).map((e) => [e.startTime, e.responseEnd])[0] ?? null`);
  if (asked) {
    out.libraryAsked = marks.origin + asked[0] - s.started;
    out.libraryAnswer = asked[1] - asked[0];
    out.libraryShown = marks.firstCover - asked[1];
  }
  out.outside = [...s.outside];
  // the memory, once open and quiet
  await sleep(3000);
  const memory = memoryOf(s.child.pid);
  await page.send("Performance.enable");
  const metrics = Object.fromEntries((await page.send("Performance.getMetrics")).metrics.map((m) => [m.name, m.value]));
  out.memory = { ...memory, jsHeap: metrics.JSHeapUsedSize };
  // the screen's own refresh, measured while nothing happens
  await page.eval(`(${W}.record(), 0)`);
  await sleep(1500);
  const idle = (await page.eval(`${W}.stop()`)).sort((a, b) => a - b);
  out.refresh = idle[Math.floor(idle.length / 2)];
  // the screen the window is on, and the GPU that draws it: a scroll's frames depend on them, and
  // starts on different screens are not to be compared (a computer's own screen at 120 Hz, drawn
  // by one GPU, and a screen plugged in, drawn by the other, do not take frames alike)
  const [dpr, width, height] = await page.eval(`[devicePixelRatio, screen.width, screen.height]`);
  const gpu = await s.browser.send("SystemInfo.getInfo").then(
    (info) => info.gpu?.auxAttributes?.glRenderer ?? info.gpu?.devices?.[0]?.deviceString ?? "?",
    () => "?",
  );
  out.screen = { refresh: out.refresh, dpr, width, height, gpu };
  if (home) {
    if (!marks.firstOnHome || !(await page.eval(`!!document.querySelector(".home-shelves")`))) throw new Error("Armarius did not open on its home page, or drew the wall before it");
    out.homeRows = await page.eval(`document.querySelectorAll(".home-row").length`);
    out.errors = s.errors;
    out.hidden = await page.eval(`${W}.hidden`);
    await stop(s);
    return out;
  }

  // a word of a title on the screen, of six letters or more; its first letter
  const word = await page.eval(`(() => {
    for (const title of document.querySelectorAll(".cover-grid .book-title")) {
      const w = title.textContent.toLowerCase().split(/\\s+/).find((w) => /^[a-z]{6,}$/.test(w));
      if (w) return w;
    }
    return null;
  })()`);
  if (!word) throw new Error("no word of six letters in the titles on the screen");
  out.word = word;
  const before = await page.eval(HEAD_TEXT);
  await page.clickOn(".search input");
  await sleep(300);
  out.letter = await typeAndWait(page, word[0], before, 0);
  await clearSearch(page, before);
  await page.clickOn(".search input");
  await sleep(300);
  out.typed = await typeAndWait(page, word, before, 150);
  await clearSearch(page, before);

  // a book marked read: a cover of the first rows not read, chosen, then "Mark as read"
  const id = await page.eval(
    `(() => { const card = [...document.querySelectorAll(".cover-grid .book-card")].find((c) => !c.querySelector(".read-mark")); return card ? card.dataset.book : null; })()`,
  );
  await page.clickOn(`[data-book="${id}"] .cover`, 2);
  await page.eval(`${W}.drawnWhen(() => document.querySelector(".selection-bar"))`);
  await sleep(500);
  const marked = async (read) => {
    const long = await page.eval(`${W}.longTasks.length`);
    // "Mark as read": the bar's first plain button with no title ("Edit…", first since session 34,
    // and "⋯" have one); "Mark as not read", in the bar's "⋯" since session 38
    if (read) {
      await page.eval(
        `(() => { const plain = [...document.querySelectorAll(".selection-bar button.secondary:not(.danger)")].filter((b) => !b.title); document.querySelector("[data-run-read]")?.removeAttribute("data-run-read"); plain[0].dataset.runRead = ""; return 0; })()`,
      );
      await page.clickOn("[data-run-read]");
    } else {
      await page.clickOn(".selection-bar button[aria-haspopup='menu'][title]");
      await page.eval(`${W}.drawnWhen(() => document.querySelector('.context-menu [data-key="markUnread"]'))`);
      await page.clickOn('.context-menu [data-key="markUnread"]');
    }
    const drawn = await page.eval(`${W}.drawnWhen(() => ${read ? "" : "!"}document.querySelector('[data-book="${id}"] .read-mark'))`);
    await sleep(2000);
    const { click, tasks } = await page.eval(`({ click: ${W}.lastClick, tasks: ${W}.longTasks.slice(${long}) })`);
    const busyUntil = Math.max(drawn, ...tasks.map(([at, length]) => at + length));
    return { drawn: drawn - click, busy: busyUntil - click, longTasks: tasks.length, longest: Math.max(0, ...tasks.map(([, length]) => length)) };
  };
  out.markRead = await marked(true);
  out.markUnread = await marked(false);
  await page.key("Escape");
  await sleep(800);

  // the wall scrolled, then the table
  const distance = 20_000;
  const speed = 4_000;
  const wall = await scrollDown(page, distance, speed, trace && tracer(s.browser, trace.folder, trace.name));
  out.wallScroll = { ...framesOf(wall.gaps, out.refresh), ...wall, gaps: undefined };
  await page.eval(`(${W}.lastClick = 0, 0)`);
  await page.clickOn(`.head-actions [role="radiogroup"] button:nth-of-type(2)`);
  const tableDrawn = await page.eval(`${W}.drawnWhen(() => document.querySelector(".book-table .book-table-row"))`);
  out.tableShown = tableDrawn - (await page.eval(`${W}.lastClick`));
  await sleep(1000);
  const table = await scrollDown(page, distance, speed);
  out.tableScroll = { ...framesOf(table.gaps, out.refresh), ...table, gaps: undefined };
  await page.clickOn(`.head-actions [role="radiogroup"] button:nth-of-type(1)`);
  await page.eval(`${W}.drawnWhen(() => document.querySelector(".cover-grid"))`);
  await sleep(500);
  out.errors = s.errors;
  out.hidden = await page.eval(`${W}.hidden`);
  await stop(s);
  return out;
}

// ---------------------------------------------------------------- The table

const ms = (v) => (v >= 10_000 ? `${(v / 1000).toFixed(1)} s` : v >= 100 ? `${Math.round(v)} ms` : `${v.toFixed(1)} ms`);
const count = (v) => `${Math.round(v)}`;
const mb = (v) => `${(v / 1e6).toFixed(1)} MB`;
const median = (values) => {
  const sorted = [...values].sort((a, b) => a - b);
  const n = sorted.length;
  return n % 2 ? sorted[(n - 1) / 2] : (sorted[n / 2 - 1] + sorted[n / 2]) / 2;
};

/** Each line of the table: its name, and how to read its value from one start. */
const LINES = [
  ["From the start to the page beginning to load", (r) => r.pageBegins, ms],
  ["… to the library asked (`get_library`)", (r) => r.libraryAsked, ms],
  ["… the library's answer, from the question to its last byte", (r) => r.libraryAnswer, ms],
  ["… the library shown: from its last byte to the first cover drawn", (r) => r.libraryShown, ms],
  ["From the start to the page's head drawn", (r) => r.head, ms],
  ["… to the first cover drawn", (r) => r.firstCover, ms],
  ["… to every cover of the first screen drawn", (r) => r.covers, ms],
  ["Sent at the opening: the commands' answers", (r) => r.sent.commands, mb],
  ["… of which `get_library`", (r) => r.sent.library, mb],
  ["… the application's own files", (r) => r.sent.files, mb],
  ["… the thumbnails", (r) => r.sent.thumbs, mb],
  ["Memory once open: the program (private working set)", (r) => r.memory.program, mb],
  ["… WebView2's processes, in all", (r) => r.memory.webview, mb],
  ["… … the page's process (renderer)", (r) => r.memory.kinds?.renderer, mb],
  ["… … the page's JavaScript heap (part of the renderer's)", (r) => r.memory.jsHeap, mb],
  ["One letter typed, to the list drawn", (r) => r.letter.drawn, ms],
  ["A word typed key by key, from its last key to the list drawn", (r) => r.typed.drawn, ms],
  ["… the slowest key to its letter shown in the box", (r) => Math.max(r.letter.echoWorst, r.typed.echoWorst), ms],
  ["A book marked read, to its mark drawn", (r) => r.markRead.drawn, ms],
  ["… to the end of the last long task it set going", (r) => r.markRead.busy, ms],
  ["… marked unread again, to its mark gone", (r) => r.markUnread.drawn, ms],
  ["Wall scrolled (20,000 px at 4,000 px/s): frames longer than 16.7 ms", (r) => r.wallScroll.over16, count],
  ["… frames that missed the screen's refresh", (r) => r.wallScroll.long, count],
  ["… the longest frame", (r) => r.wallScroll.longest, ms],
  ["… frames drawn over 50 ms after the page needed them (its work, and its wait for the screen)", (r) => r.wallScroll.longFrames, count],
  ["… … of which the page's own work passed 50 ms (scripts, style, layout, long tasks)", (r) => r.wallScroll.workFrames, count],
  ["The table drawn, from its button", (r) => r.tableShown, ms],
  ["Table scrolled the same way: frames longer than 16.7 ms", (r) => r.tableScroll.over16, count],
  ["… frames that missed the screen's refresh", (r) => r.tableScroll.long, count],
  ["… the longest frame", (r) => r.tableScroll.longest, ms],
  ["… frames drawn over 50 ms after the page needed them (its work, and its wait for the screen)", (r) => r.tableScroll.longFrames, count],
  ["… … of which the page's own work passed 50 ms (scripts, style, layout, long tasks)", (r) => r.tableScroll.workFrames, count],
];

function tableOf(results) {
  const sizes = Object.keys(results);
  const lines = [`| Median (smallest–largest) | ${sizes.map((n) => `${Number(n).toLocaleString("en")} books`).join(" | ")} |`, `|---|${sizes.map(() => "--:").join("|")}|`];
  for (const [name, read, show] of LINES) {
    const cells = sizes.map((n) => {
      // (a start on the home page measures only the start: the rest reads as nothing)
      const values = results[n]
        .map((r) => {
          try {
            return read(r);
          } catch {
            return NaN;
          }
        })
        .filter((v) => Number.isFinite(v));
      if (!values.length) return "—";
      return `${show(median(values))} (${show(Math.min(...values))}–${show(Math.max(...values))})`;
    });
    lines.push(`| ${name} | ${cells.join(" | ")} |`);
  }
  return lines.join("\n");
}

/** The screens the starts ran on, each once, with how many starts. */
function screensOf(results) {
  const seen = new Map();
  for (const r of Object.values(results).flat()) {
    const s = r.screen;
    // (the refresh measured wavers by a few tenths of a millisecond: screens are told apart by their
    // rate rounded to 5 Hz)
    const key = s ? `${Math.round(1000 / s.refresh / 5) * 5} Hz, ${s.dpr}×, ${s.width}×${s.height}; ${s.gpu}` : "not noted";
    seen.set(key, (seen.get(key) ?? 0) + 1);
  }
  const list = [...seen].map(([key, n]) => `${key} (${n} start${n > 1 ? "s" : ""})`).join(" / ");
  return seen.size > 1 ? `${list}. **More than one screen: the starts are not to be compared with each other**` : list;
}

async function time(options) {
  if (!options.work) usage("--work is needed");
  const app = resolve(options.app ?? DEFAULT_APP);
  const port = Number(options.port ?? 9232);
  const runs = Number(options.runs ?? 5);
  if (options.group && !["series", "author", "tag", "year"].includes(options.group)) usage(`--group: series, author, tag or year, not "${options.group}"`);
  GROUP = options.group ?? null;
  const home = !!options.home;
  const results = {};
  const notes = [];
  for (const books of sizesOf(options, "1000,10000,100000")) {
    const place = libraryPlace(options.work, books);
    if (!existsSync(join(place.data, "config.json"))) usage(`no data folder for ${books} books: run "prepare" first`);
    // what was being read, put back once the starts on the home page are done
    const readingFile = join(place.data, "reading.json");
    const readingBefore = home && existsSync(readingFile) ? readFileSync(readingFile) : null;
    // one start not timed: WebView2 makes its folder, and the files are in the system's cache
    console.log(`${books} books: a first start, not timed`);
    const first = await start(app, place, port);
    await untilLoaded(first.page);
    await first.page.eval(`${W}.drawnWhen(() => ${W}.marks.covers)`);
    if (home) await openThreeBooks(first.page);
    await sleep(2000);
    await stop(first);
    results[books] = [];
    for (let i = 1; i <= runs; i++) {
      process.stdout.write(`${books} books: start ${i} of ${runs}… `);
      let result = null;
      for (let attempt = 1; !result && attempt <= 3; attempt++) {
        try {
          result = await timedStart(app, place, port, options.trace ? { folder: resolve(options.trace), name: `wall-${books}-${i}-${attempt}` } : null, home);
          if (result.hidden) throw new Error("the window was hidden or minimized during the start");
        } catch (error) {
          result = null;
          console.log(`failed (${error.message})${attempt < 3 ? ", started again" : ""}`);
          notes.push(`${books} books, start ${i}, attempt ${attempt}: ${error.message}`);
          if (running) spawnSync("taskkill", ["/PID", String(running.pid), "/T", "/F"], { stdio: "ignore" });
          await sleep(3000);
        }
      }
      if (!result) throw new Error(`${books} books, start ${i}: three attempts failed`);
      results[books].push(result);
      if (home) console.log(`head ${ms(result.head)}, first cover ${ms(result.firstCover)}, covers ${ms(result.covers)}, ${result.homeRows} rows`);
      else console.log(`head ${ms(result.head)}, covers ${ms(result.covers)}, letter ${ms(result.letter.drawn)}, word ${ms(result.typed.drawn)}, read ${ms(result.markRead.drawn)}`);
      if (result.outside.length) notes.push(`${books} books, start ${i}: asked outside: ${result.outside.join(", ")}`);
      if (result.errors.length) notes.push(`${books} books, start ${i}: errors in the page: ${result.errors.join(" / ")}`);
    }
    if (home) {
      if (readingBefore) writeFileSync(readingFile, readingBefore);
      else rmSync(readingFile, { force: true });
    }
  }
  const table = tableOf(results);
  const refresh = Object.values(results)
    .flat()
    .map((r) => r.refresh);
  const head = [
    `Armarius in its window, ${today()}: ${app}, ${runs} timed starts at each size after one not timed${home ? ", opening on its home page (three books being read): only the start is timed, the covers being the home page's" : ""}.`,
    `The screen refreshed every ${median(refresh).toFixed(1)} ms; a frame "missed the refresh" when it took more than one refresh and a half.`,
    `Screens (refresh rate, pixel ratio, size; GPU): ${screensOf(results)}.`,
    `Words searched: ${Object.entries(results)
      .map(([n, rs]) => `${n}: ${[...new Set(rs.map((r) => r.word))].join(", ")}`)
      .join("; ")}.`,
  ];
  const text = [...head, "", table, "", ...notes].join("\n");
  console.log(`\n${text}`);
  const stem = join(resolve(options.work), `window-${home ? "home-" : ""}${today()}${GROUP ? `-${GROUP}` : ""}`);
  writeFileSync(`${stem}.md`, `${text}\n`);
  writeFileSync(`${stem}.json`, JSON.stringify(results, null, 2));
  console.log(`\nwritten: ${stem}.md and .json`);
}

// ---------------------------------------------------------------- Every page, a picture of each

async function pages(options) {
  if (!options.work) usage("--work is needed");
  const app = resolve(options.app ?? DEFAULT_APP);
  const port = Number(options.port ?? 9232);
  const books = sizesOf(options, "1000")[0];
  const place = libraryPlace(options.work, books);
  if (!existsSync(join(place.data, "config.json"))) usage(`no data folder for ${books} books: run "prepare --books ${books}" first`);
  const out = resolve(options.out ?? join(options.work, `pages-${today()}`));
  mkdirSync(out, { recursive: true });
  const s = await start(app, place, port);
  const { page } = s;
  await untilLoaded(page);
  await page.eval(`${W}.drawnWhen(() => ${W}.marks.covers)`);
  await sleep(1500);
  let n = 0;
  const kept = [];
  const picture = async (name) => {
    await sleep(900);
    await page.eval(`${W}.drawnWhen(() => true)`);
    const shot = await page.send("Page.captureScreenshot", { format: "png" });
    const file = join(out, `${String(++n).padStart(2, "0")}-${name}.png`);
    writeFileSync(file, Buffer.from(shot.data, "base64"));
    kept.push(file);
    console.log(`  ${file}`);
  };
  // (the menu: the home page, then the Library)
  const LIBRARY = 2;
  const nav = (i) => page.clickOn(`.sidebar .nav > li:nth-child(${i}) > button.nav-item, .sidebar .nav > li:nth-child(${i}) button`);
  const items = await page.eval(`[...document.querySelectorAll(".sidebar .nav > li")].map((li) => li.querySelector("button")?.textContent.trim() ?? "")`);
  const slug = (text) =>
    text
      .normalize("NFD")
      .replace(/\p{M}/gu, "")
      .replace(/[\d\s,.]+$/, "")
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-|-$/g, "");

  // the library: the wall, a cover's menu, the palette, the table, a book's page
  await picture("library-wall");
  await page.clickOn(".cover-grid .book-card .cover", 0, "right");
  await picture("library-cover-menu");
  await page.key("Escape");
  await page.key("k", { modifiers: 2 });
  await picture("palette");
  await page.key("Escape");
  await page.clickOn(`.head-actions [role="radiogroup"] button:nth-of-type(2)`);
  await picture("library-table");
  await page.clickOn(`.head-actions [role="radiogroup"] button:nth-of-type(1)`);
  await page.clickOn(".cover-grid .book-card .cover");
  await picture("book");
  await page.key("Escape");
  await nav(LIBRARY);
  // every other entry of the menu (the home page first), and the first thing each page lists
  for (let i = 1; i <= items.length; i++) {
    if (!items[i - 1] || i === LIBRARY) continue;
    if (!(await nav(i))) continue;
    const name = slug(items[i - 1]) || `page-${i}`;
    await picture(name);
    if (await page.clickOn("main.content .series-card")) await picture(`${name}-one`);
  }
  // Settings, screen after screen
  await page.clickOn(".sidebar .settings-entry");
  await sleep(500);
  for (let screen = 1; screen <= 12; screen++) {
    await picture(`settings-${screen}`);
    const end = await page.eval(`(() => { const m = document.querySelector("main.content"); const before = m.scrollTop; m.scrollTop += m.clientHeight * 0.9; return m.scrollTop === before; })()`);
    if (end) break;
  }
  if (s.errors.length) console.log(`errors in the page: ${s.errors.join(" / ")}`);
  await stop(s);
  console.log(`${kept.length} pictures in ${out}`);
}

// ---------------------------------------------------------------- Main

if (process.platform !== "win32") usage("Windows only: WebKit, the window of macOS and Linux, has no debugging port to drive it by.");
const { command, options } = parse(process.argv.slice(2));
if (command === "build") build();
else if (command === "prepare") prepare(options);
else if (command === "time") await time(options);
else if (command === "pages") await pages(options);
else usage();
