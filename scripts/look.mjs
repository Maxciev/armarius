// The window looked at, page after page, in both engines (session 69 of docs/AUDIT.md): the same
// states, opened the same way, each with its picture under the same name, in WebView2
// (`window-run.mjs look`, Windows) and in WebKit (`webkit-run.mjs look`, Linux; `webkit-run.mjs
// page`, Safari on a Mac), so that each can be put beside the other. At each state the words are
// looked at too, as session 62 does (`words.mjs`): the typeface of the interface is the system's,
// wider on Linux than on Windows, and a word cut there is cut nowhere else.
//
// What drives the window is given (`page`): eval(expression), key(name, options), picture(file),
// size([w, h]), and begin(kept), which opens the page again with these things kept in its storage.

import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { basename, dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { runCopy } from "./run-copy.mjs";
import { sourcesStandIn } from "./sources-stand-in.mjs";
import { BEGINNINGS, SIZES, englishLeft, flat, gathered, libraryWords, lookAtWords, madeUpEpub, menuOf, page as sign, part, press, reported, typed, wall } from "./words.mjs";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const VERSION = JSON.parse(readFileSync(join(ROOT, "src-tauri", "tauri.conf.json"), "utf8")).version;

/** The themes a release is looked at in, by the name `--themes` takes. */
export const LOOKS = { light: "light", dark: "dark", oak: "compose:oak:same" };

/** The menu's list of the wall or the table, by its place in the choice of the two. */
const drawnAs = (n) => press(`.head-actions [role="radiogroup"] button:nth-of-type(${n})`);
const begins = (name) => BEGINNINGS.find((b) => b.name === name).does;

/** The pages that ask for what they show, waited for: their title comes first. */
const CARDS = `await __words.at("[data-card]")`;
const PANEL = `await __words.at("main.content .panel")`;
/** The themes in small, whose materials come a moment later, the last one's last. */
const SAMPLES = `await __words.at('.looks .theme-card:nth-last-of-type(2) .theme-sample > [style*="url("]')`;

/** The review of a batch: its list of books, which comes once the sources have answered. */
const REVIEWED = `await __words.at(".sort-queue .queue-item")`;

/** A dialog opens with a movement of its own, and the table and the review fill once they are there. */
const DIALOG = '[role="dialog"]';

/**
 * What is looked at: a name, what opens it, whether it is taller than the window (`tall`), what it
 * leaves behind to put back (`after`), and what its picture has to show, or the state is not opened
 * (`shows`: a page once passed for looked at while its picture was of the one before it).
 */
const STATES = [
  { name: "wall", does: [wall, drawnAs(1)] },
  { name: "wall-menu", does: [wall, menuOf("[data-book] .cover")] },
  { name: "wall-chosen", does: begins("chosen") },
  { name: "table", does: [wall, drawnAs(2), `await __words.at(".book-table-row")`], shows: ".book-table-row", after: [drawnAs(1)] },
  { name: "book", does: begins("book"), tall: true },
  { name: "edit-several", does: begins("edit-several"), shows: DIALOG },
  { name: "merge", does: begins("merge"), shows: DIALOG },
  { name: "palette", does: begins("palette") },
  { name: "home", does: [sign("home"), `await __words.at(".home-row")`] },
  { name: "series", does: [...begins("series"), CARDS] },
  { name: "series-one", does: begins("series-one") },
  { name: "authors", does: [...begins("authors"), CARDS] },
  { name: "author-one", does: begins("author-one") },
  { name: "tags", does: [...begins("tags"), CARDS] },
  { name: "shelves", does: begins("shelves") },
  { name: "missing", does: [...begins("missing"), `await __words.at("main.content .watch-bar, main.content .panel")`] },
  { name: "organize", does: [sign("organize"), `await __words.at(".sort-tasks")`], tall: true },
  // (the batch made at the start of the tour; the stand-in of a browser makes one of its own, half a
  // second a book: it is waited for, else the picture is of the page that asks the sources)
  {
    name: "review",
    does: [sign("organize"), `(await __words.at(".batch-row button")).click()`, REVIEWED],
    stands: [...begins("batch"), REVIEWED],
    shows: ".sort-queue .queue-item",
    tall: true,
  },
  { name: "reader", does: [...begins("reader"), PANEL], tall: true },
  ...[1, 2, 3, 4, 5, 6, 7, 8].map((n) => ({ name: `settings-${n}`, does: [sign("settings"), part(n), PANEL, ...(n === 1 ? [SAMPLES] : [])], tall: true })),
];
/** The book being read, opened last: its tab stays over the pages until it is closed. */
const READING = ["reading", "reading-contents", "reading-look"];

/** Waits until what moves in the page has come to its end, three seconds at most (what turns for ever is not waited for). */
const MOVED = `(async () => {
  const moving = () => document.getAnimations().some((a) => a.playState === "running" && Number.isFinite(a.effect?.getComputedTiming().endTime));
  for (const from = performance.now(); moving() && performance.now() - from < 3000;) await new Promise((d) => setTimeout(d, 30));
})()`;
/** Whether one of these is in the window, and seen. */
const seen = (selector) => `[...document.querySelectorAll(${JSON.stringify(selector)})].some((e) => {
  const box = e.getBoundingClientRect();
  return box.width > 0 && box.height > 0 && box.top < innerHeight && box.bottom > 0 && e.checkVisibility({ opacityProperty: true, visibilityProperty: true });
})`;

/** Opens the page of the book numbered `id`, found by its title, whatever the wall shows. */
export const bookPage = (id, title) => [wall, typed(".search input", title), press(`[data-book="${id}"]`), `await __words.at(".book-page")`];
const nothingSearched = [wall, typed(".search input", "")];

/** The lines of every book, from the index, the last added first. */
export const everyBook = (page) =>
  page.eval(`(async () => {
    const { invoke } = window.__TAURI_INTERNALS__;
    const given = await invoke("library_ask", { question: { query: "", filters: {}, order: "added", descending: true, relevance: false } });
    const bytes = given instanceof ArrayBuffer ? given : new Uint8Array(given).buffer;
    const count = new DataView(bytes).getUint32(4, true);
    return (await invoke("library_lines", { ids: [...new Uint32Array(bytes, 12, count)] })).map(({ id, title, formats, path, languages }) => ({ id, title, formats, path, languages }));
  })()`);

/** The file of a made-up book, a few bytes standing for one, written over by `bytes`. */
export function writeBook(library, line, format, bytes) {
  const folder = join(library, line.path);
  const file = readdirSync(folder).find((f) => f.toLowerCase().endsWith(`.${format.toLowerCase()}`));
  if (!file) throw new Error(`no ${format} in ${folder}`);
  writeFileSync(join(folder, file), bytes);
}

/** A copy of <libraries>/<books> (as `window-run.mjs prepare` makes it, only read) for a run to use. */
export function copyLibrary(from, out) {
  const place = { library: join(out, "library"), data: join(out, "data"), webview: join(out, "webview") };
  if (existsSync(place.library)) throw new Error(`${out} is there already: the run makes its copy of the library in a new folder`);
  if (!existsSync(join(from, "measure", "data", "config.json"))) throw new Error(`no made-up library in ${from}`);
  mkdirSync(out, { recursive: true });
  cpSync(join(from, "library"), place.library, { recursive: true });
  cpSync(join(from, "measure", "data"), place.data, { recursive: true });
  // (a folder standing for a Kobo, for the page of the e-reader; nothing is sent to it)
  place.reader = join(out, "reader");
  mkdirSync(join(place.reader, ".kobo"), { recursive: true });
  const config = JSON.parse(readFileSync(join(place.data, "config.json"), "utf8"));
  writeFileSync(join(place.data, "config.json"), JSON.stringify({ ...config, libraryFolder: place.library }, null, 2));
  return place;
}

/** What `lookAtWords` is given for these languages: the library's own words set apart. */
export function givenWords(langs, data) {
  const read = (code) => JSON.parse(readFileSync(join(ROOT, "src", "locales", `${code}.json`), "utf8"));
  const en = read("en");
  return {
    data,
    long: data.filter((d) => d.length > 7),
    keys: flat(en).map(([key]) => key),
    english: Object.fromEntries(langs.filter((l) => l !== "en").map((l) => [l, englishLeft(en, read(l))])),
  };
}

/** The helpers of `words.mjs` in the page, once it has drawn its column. */
export async function helped(page, given, sleep) {
  for (let i = 0; i < 300; i++) {
    if (await page.eval(`!!document.querySelector('.sidebar [data-page="library"]:not(:disabled)')`).catch(() => false)) break;
    await sleep(100);
  }
  await page.eval(`(${lookAtWords.toString()})(${JSON.stringify(given)}), 0`);
}

/**
 * The declarations and the selectors of the window's own styles this engine does not know, once
 * each. In the page.
 */
function unknownStyles() {
  /* global document, CSS */
  return Promise.all([...document.styleSheets].filter((s) => s.href).map((s) => fetch(s.href).then((r) => r.text()))).then((all) => {
    const css = all.join("\n").replace(/\/\*[^]*?\*\//g, "");
    const found = new Set();
    // cut at { } ; outside quotes and brackets
    let piece = "";
    let quote = "";
    let depth = 0;
    // (a typeface's own block is not a rule: `CSS.supports` knows none of its words)
    let face = false;
    /** A list of selectors cut at its commas, those inside brackets left alone. */
    const each = (list) => {
      const out = [""];
      let deep = 0;
      for (const c of list) {
        if ("([".includes(c)) deep++;
        if (")]".includes(c)) deep--;
        if (c === "," && !deep) out.push("");
        else out[out.length - 1] += c;
      }
      return out.map((one) => one.trim());
    };
    const said = (end) => {
      const text = piece.trim();
      piece = "";
      if (face) {
        face = end !== "}";
        return;
      }
      if (!text) return;
      if (end === "{") {
        face = text.startsWith("@font-face");
        if (text.startsWith("@")) return;
        for (const one of each(text)) if (!/^(from|to|[\d.]+%)$/.test(one) && !CSS.supports(`selector(${one})`)) found.add(`selector ${one}`);
        return;
      }
      const [, name, value] = text.match(/^([-\w]+)\s*:\s*([^]*)$/) ?? [];
      if (!name || name.startsWith("--")) return;
      const plain = value.replace(/!important$/, "").trim();
      if (!CSS.supports(name, plain)) found.add(`${name}: ${plain.slice(0, 90)}`);
    };
    for (const c of css) {
      if (quote) {
        if (c === quote) quote = "";
      } else if (c === '"' || c === "'") quote = c;
      else if (c === "(") depth++;
      else if (c === ")") depth--;
      else if (!depth && (c === "{" || c === "}" || c === ";")) {
        said(c);
        continue;
      }
      piece += c;
    }
    return [...found].sort();
  });
}

/**
 * The tour. `options`: themes, theme-files, sizes, langs, only (as the command line gives them); `place.library`
 * the copy of the made-up library, none in a browser, whose stand-in's words are `data`. Pictures
 * <out>/<theme>-<size>[-<language>]/<state>.png; what the words show and what the engine does not
 * know, <out>/look.md.
 */
export async function tour(page, options, { out, place, sources, sleep, data = null, errors = [] }) {
  // (a theme's own file: kept among the user's, and named after it)
  const made = (options["theme-files"]?.split(",") ?? []).map((path) => ({ id: basename(path, ".json"), file: JSON.parse(readFileSync(path, "utf8")) }));
  const themes = [...(options.themes ?? (made.length ? "" : "light,dark,oak")).split(",").filter(Boolean), ...made.map((m) => m.id)];
  const sizes = options.sizes ? options.sizes.split(",").map((s) => s.split("x").map(Number)) : SIZES;
  const langs = (options.langs ?? "en").split(",");
  const only = options.only ? new RegExp(options.only) : null;
  const states = STATES.filter((s) => !only || only.test(s.name));
  const reading = READING.filter((name) => !only || only.test(name));
  const given = givenWords(langs, data ?? libraryWords(place.library));
  mkdirSync(out, { recursive: true });
  const findings = [];
  const lost = [];
  const seconds = Date.now();
  let pictures = 0;
  const step = async (code) => {
    await page.eval(`(async () => { ${code}; await __words.still(150, 4000); })()`);
  };
  const leave = async () => {
    for (let i = 0; i < 3; i++) {
      await page.key("Escape");
      await sleep(40);
    }
  };
  const begin = async (theme, lang) => {
    const worn = made.some((m) => m.id === theme) ? `custom:${theme}` : (LOOKS[theme] ?? theme);
    await page.begin({
      ...(made.length ? { "armarius.customThemes": JSON.stringify(made) } : {}),
      "armarius.theme": worn,
      "armarius.language": lang,
      "armarius.version.seen": VERSION,
      "armarius.library.view": null,
      "armarius.library.group": null,
    });
    await helped(page, given, sleep);
  };

  await begin(themes[0], langs[0]);
  const engine = await page.eval(`navigator.userAgent`);
  const unknown = await page.eval(`(${unknownStyles.toString()})()`);
  console.log(`${engine}\nnot known here: ${unknown.join(" | ") || "nothing"}`);

  // a book to read, and one brought to the review of "To organize" by the sources' stand-in
  let read = null;
  if (place) {
    const books = await everyBook(page);
    read = books.find((b) => b.formats.includes("EPUB"));
    writeBook(place.library, read, "EPUB", madeUpEpub(read.title));
    if (sources && states.some((s) => s.name === "review")) {
      const sorted = books.find((b) => b.id !== read.id && b.languages.some((l) => l.startsWith("en")));
      await step([...bookPage(sorted.id, sorted.title).slice(0, 2), `await __words.at('[data-book="${sorted.id}"] .cover')`].join(";"));
      await step(menuOf(`[data-book="${sorted.id}"] .cover`));
      await step(press('.context-menu [data-key="organize"]'));
      const waited = Date.now();
      while (!(await page.eval(`!!document.querySelector(".sort-queue .queue-item")`))) {
        if (Date.now() - waited > 120_000) {
          lost.push(`the review: the book was not brought to it in two minutes (${sources.asked.length} requests)`);
          break;
        }
        await sleep(500);
      }
    }
  }

  for (const lang of langs)
    for (const theme of lang === langs[0] ? themes : themes.slice(0, 1)) {
      await begin(theme, lang);
      for (const size of sizes) {
        const said = await page.size(size);
        // (the batch of the size before would still be open in a browser's stand-in)
        if (!place && size !== sizes[0]) await begin(theme, lang);
        const folder = join(out, `${theme}-${size.join("x")}${lang === "en" ? "" : `-${lang}`}`);
        mkdirSync(folder, { recursive: true });
        console.log(`${folder}: ${said} CSS pixels, ${Math.round((Date.now() - seconds) / 1000)} s`);
        const looked = async (name, shows) => {
          await page.eval(MOVED);
          await page.eval(`__words.frame()`);
          for (const f of await page.eval(`__words.look(${JSON.stringify(lang)})`)) findings.push({ ...f, lang, size: size.join("x"), state: name });
          await page.picture(join(folder, `${name}.png`));
          if (shows && !(await page.eval(seen(shows)))) throw new Error(`its picture does not show it: ${shows}`);
          pictures++;
        };
        const opened = async (name, does, more = async () => {}, shows = null) => {
          try {
            for (const one of does) await step(one);
            // the covers in sight, drawn
            await page.eval(
              `(async () => { for (let i = 0; i < 60; i++) { if ([...document.images].every((e) => e.complete || e.getBoundingClientRect().top > innerHeight)) break; await new Promise((d) => setTimeout(d, 50)); } await __words.still(250, 2000); })()`,
            );
            await looked(name, shows);
            await more();
          } catch (error) {
            lost.push(`${name} (${theme}, ${lang}, ${size.join("x")}): ${error.message.slice(0, 200)}`);
            // (said at once too: the list is written at the end, which a browser that went away does not reach)
            console.log(`not opened: ${lost.at(-1)}`);
            await page.picture(join(folder, `${name}-LOST.png`)).catch(() => {});
          }
        };
        for (const state of states) {
          const more = async () => {
            if (state.tall)
              for (let screen = 2; screen <= 6; screen++) {
                const end = await page.eval(
                  `(() => { const m = document.querySelector(".book-layer") ?? document.querySelector("main.content"); const before = m.scrollTop; m.scrollTop += m.clientHeight * 0.9; return Math.abs(m.scrollTop - before) < 4; })()`,
                );
                if (end) break;
                await sleep(300);
                await looked(`${state.name}-${screen}`);
              }
            for (const one of state.after ?? []) await step(one);
          };
          await opened(state.name, (place ? null : state.stands) ?? state.does, more, state.shows);
          await leave();
        }
        if (reading.length) {
          await opened("reading", [
            ...(read ? bookPage(read.id, read.title) : begins("book")),
            press(".book-layer .primary"),
            `await __words.at("foliate-view"); for (let i = 0; i < 100 && !document.querySelector("foliate-view").lastLocation; i++) await new Promise((d) => setTimeout(d, 50))`,
          ]);
          // (its two panels: the contents, the look of the pages)
          await opened("reading-contents", [press(".reading-bar .reading-tools:first-child button[aria-pressed]")]);
          await opened("reading-look", [press(".reading-bar .reading-tools:last-child button[aria-pressed]")]);
          await step(`document.querySelectorAll(".tab-close").forEach((b) => b.click())`).catch(() => {});
          if (read) for (const one of nothingSearched) await step(one).catch(() => {});
          await leave();
        }
      }
    }
  const lines = gathered(findings);
  const report = [
    `# The window looked at, ${new Date().toISOString()}`,
    "",
    engine,
    "",
    `${pictures} pictures. Not opened: ${lost.length ? lost.join(" / ") : "none"}.`,
    "",
    `Of the window's styles, not known to this engine: ${unknown.length ? unknown.map((u) => `\`${u}\``).join(", ") : "nothing"}.`,
    "",
    reported(lines, { langs, sizes, states: states.length + reading.length, seconds: (Date.now() - seconds) / 1000, never: [], lost, errors, said: 0 }),
  ].join("\n");
  writeFileSync(join(out, "look.md"), `${report}\n`);
  writeFileSync(join(out, "look.json"), JSON.stringify({ engine, unknown, lost, lines }, null, 1));
  console.log(`\n${report}\nwritten: ${join(out, "look.md")}`);
  return { lost, lines, unknown };
}

/** The tour in WebView2, through its debugging port: `window-run.mjs look`. */
export async function lookInWebView2(options, { start, stop, untilLoaded, libraryPlace, read, sleep, app, port }) {
  const out = resolve(options.out ?? join(options.work, "look"));
  // (what an earlier run wrote is not written over)
  if (existsSync(join(out, "look.md"))) throw new Error(`${out} holds a run already: give --out <a new folder>`);
  const made = runCopy(out, { read, keep: options.keep });
  const place = copyLibrary(libraryPlace(options.from ?? options.work, 1000).base, out);
  const sources = await sourcesStandIn();
  // (the colours as the styles say them, and not through this screen's profile: WebKit's pictures are so)
  const s = await start(app, { ...place, args: "--force-color-profile=srgb", env: { ARMARIUS_SOURCES_AT: sources.url, ARMARIUS_DEVICE_DIR: place.reader } }, port);
  const { page } = s;
  const driven = {
    eval: (expression) => page.eval(expression),
    key: (name) => page.key(name),
    size: async ([width, height]) => {
      await page.send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false });
      await sleep(600);
      return page.eval(`[innerWidth, innerHeight].join(" × ")`);
    },
    picture: async (file) => writeFileSync(file, Buffer.from((await page.send("Page.captureScreenshot", { format: "png" })).data, "base64")),
    begin: async (kept) => {
      await page.eval(keep(kept));
      await page.send("Page.reload");
      await sleep(800);
      await untilLoaded(page);
    },
  };
  let looked;
  try {
    await untilLoaded(page);
    looked = await tour(driven, options, { out, place, sources, sleep, errors: s.errors });
  } finally {
    sources.close();
    await stop(s);
  }
  if (!looked.lost.length) made.ended();
  return looked;
}

/** Keeps these in the page's storage (null: taken out of it). */
export const keep = (kept) => `(Object.entries(${JSON.stringify(kept)}).forEach(([k, v]) => (v === null ? localStorage.removeItem(k) : localStorage.setItem(k, v))), 0)`;
