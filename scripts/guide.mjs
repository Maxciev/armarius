// The gestures the guide tells (armarius.app/guide, session 74 of the audit), made one after the
// other in the application's own window, each as the page tells it, each checked on the disk, and
// the guide's pictures taken on the way. `node scripts/window-run.mjs guide …` runs it.
//
// - `first`: a folder of loose book files taken as the library; a book looked for, marked read,
//   added, organized (the sources stood in for by a server of the run), taken back.
// - `calibre`: a library made by calibre itself (`calibredb`), with columns of its own, taken in;
//   calibre's files compared byte for byte; then what calibre reads of it afterwards.
// - `reader`: a folder standing for a Kobo; books sent, added, removed. Never a real e-reader: the
//   run stops when another one is there, and never presses "Eject" (which would ask Windows to
//   eject the disk the folder is on).
// - `mail`: a mail account set up, a Kindle added by its address, a book sent to it. Every message
//   goes to a mail server of the run (`mail-stand-in.mjs`): nothing leaves the computer.
// - `read`: a book read in Armarius: a passage highlighted, a note, a bookmark, a word looked for.
// - `folder`: what is on the disk after all that; a book removed and brought back; the library's
//   own bin, on the same folder reached as a network share.
//
// Every picture is taken twice, light and dark: the theme follows the system, whose choice the
// debugging port gives.

import { spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join, relative, resolve } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { fileName, makeBooks } from "./guide-books.mjs";
import { mailStandIn } from "./mail-stand-in.mjs";
import { ownReader, readerAlone } from "./own-reader.mjs";
import { hands } from "./reader-steps.mjs";

const EDGE = "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe";
const CALIBREDB = "C:/Program Files/Calibre2/calibredb.exe";
const W = "window.__windowRun";

/** Every file under `folder`, its path with `/`. */
const filesOf = (folder) =>
  existsSync(folder)
    ? readdirSync(folder, { recursive: true, withFileTypes: true })
        .filter((e) => e.isFile())
        .map((e) => relative(folder, join(e.parentPath, e.name)).replaceAll("\\", "/"))
        .sort()
    : [];
const sha = (file) => createHash("sha256").update(readFileSync(file)).digest("hex");
const sums = (folder) => Object.fromEntries(filesOf(folder).map((f) => [f, sha(join(folder, f))]));
const readCard = (folder) => JSON.parse(readFileSync(join(folder, "book.json"), "utf8"));

function must(held, why) {
  if (!held) throw new Error(why);
}

/** A page of a headless Edge, to draw the covers in. */
async function coverPainter(work, port, { Port, Page, sleep }) {
  const browser = spawn(EDGE, [`--remote-debugging-port=${port}`, `--user-data-dir=${join(work, "edge")}`, "--headless=new", "--no-first-run", "about:blank"], { stdio: "ignore" });
  let version;
  for (let i = 0; !version && i < 300; i++)
    version = await fetch(`http://127.0.0.1:${port}/json/version`).then(
      (r) => r.json(),
      () => sleep(50),
    );
  must(version, "Edge opened no debugging port");
  const link = new Port(version.webSocketDebuggerUrl);
  await link.opened;
  const { targetId } = await link.send("Target.createTarget", { url: "about:blank" });
  const { sessionId } = await link.send("Target.attachToTarget", { targetId, flatten: true });
  const page = new Page(link, sessionId);
  await page.send("Emulation.setDeviceMetricsOverride", { width: 800, height: 1200, deviceScaleFactor: 1, mobile: false });
  const { frameTree } = await page.send("Page.getFrameTree");
  return {
    draw: async (html) => {
      await page.send("Page.setDocumentContent", { frameId: frameTree.frame.id, html });
      await sleep(60);
      return Buffer.from((await page.send("Page.captureScreenshot", { format: "jpeg", quality: 90 })).data, "base64");
    },
    close: () => {
      link.close();
      spawnSync("taskkill", ["/PID", String(browser.pid), "/T", "/F"], { stdio: "ignore" });
    },
  };
}

export async function guide(options, tools) {
  const { start, stop, untilLoaded, sizeWindow, sleep, wordsOf, helpers, sourcesStandIn, app, port, lang } = tools;
  const work = resolve(options.work);
  const here = join(work, lang);
  const out = resolve(options.out ?? join(work, "pictures"));
  const only = options.only ? new Set(options.only.split(",")) : null;
  const words = wordsOf(lang);
  const said = [];
  const note = (line) => {
    said.push(line);
    console.log(`  ${line}`);
  };
  mkdirSync(out, { recursive: true });

  // ---- The made-up books, once
  const booksFile = join(here, "books.json");
  if (!existsSync(booksFile)) {
    mkdirSync(here, { recursive: true });
    const painter = await coverPainter(here, port + 5, tools);
    try {
      writeFileSync(booksFile, JSON.stringify(await makeBooks(lang, join(here, "made"), painter.draw), null, 2));
    } finally {
      painter.close();
    }
  }
  const all = JSON.parse(readFileSync(booksFile, "utf8"));
  const [late, stranger] = [all.at(-2), all.at(-1)];
  const mine = all.slice(0, -2);

  // The folder shown in the window: `<drive>:\<name>`, a drive standing for the run's folder, so
  // that a picture shows a path a person could have.
  const drive = `${options.drive ?? "L"}:`;
  const shown = join(here, "drive");
  mkdirSync(shown, { recursive: true });
  spawnSync("subst", [drive, "/D"], { stdio: "ignore" });
  must(!existsSync(`${drive}\\`), `the drive ${drive} is taken: give another with --drive`);
  must(spawnSync("subst", [drive, shown], { stdio: "ignore" }).status === 0, `the drive ${drive} could not be made`);

  /** One start of the application on `data`, and what the run does in it. */
  const session = async (data, env, run) => {
    mkdirSync(data, { recursive: true });
    if (!existsSync(join(data, "settings.json"))) writeFileSync(join(data, "settings.json"), JSON.stringify({ watchFrequency: "off" }));
    const nothing = join(here, "no-calibre");
    mkdirSync(nothing, { recursive: true });
    const s = await start(app, { data, webview: `${data}-webview`, env: { CALIBRE_CONFIG_DIRECTORY: nothing, ...env } }, port);
    const { page } = s;
    const until = async (expression, why, timeout = 20_000) => {
      const from = Date.now();
      while (Date.now() - from < timeout) {
        if (await page.eval(`(async () => !!(await (${expression})))()`).catch(() => false)) return;
        await sleep(80);
      }
      throw new Error(`${why ?? expression}; the page shows: ${await page.eval(`document.querySelector("main")?.innerText.slice(0, 500)`).catch(() => "?")}`);
    };
    const shade = (value) => page.send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value }] });
    const press = async (selector, key = null, { modifiers = 0, button = "left", values = null } = {}) => {
      const like = key
        ? values
          ? `^${words
              .text(key)
              .replace(/\{\{(\w+)[^}]*\}\}/g, (_, v) => values[v] ?? ".+?")
              .replace(/[()?.…]/g, "\\$&")}`
          : words.like(key)
        : null;
      const find = `${W}.find(${JSON.stringify(selector)}, ${JSON.stringify(like)})`;
      await until(find, `nothing to press: ${selector}${key ? ` “${words.text(key)}”` : ""}`);
      const at = await page.eval(`${W}.at(${find})`);
      await page.click(at[0], at[1], modifiers, button);
      await sleep(250);
    };
    /** "Edit" on a book's page, pressed until its form is open: the button waits, disabled, while the page is still busy. */
    const edit = async () => {
      for (let i = 0; i < 40; i++) {
        await until(`(() => { const b = document.querySelector(".book-edit"); return b && !b.disabled; })()`, "no Edit to press");
        await press(".book-edit", null);
        if (await page.eval(`!!document.querySelector(".book-form input")`)) return;
        await sleep(250);
      }
      throw new Error("Edit opened no form");
    };
    /** The picture `name` of what `selectors` find (their box, `pad` around), light and dark. */
    const picture = async (name, selectors, { pad = 14, tall = Infinity } = {}) => {
      await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: 2, y: 2 });
      const { sizes } = existsSync(join(out, "sizes.json")) ? { sizes: JSON.parse(readFileSync(join(out, "sizes.json"), "utf8")) } : { sizes: {} };
      for (const theme of ["light", "dark"]) {
        await shade(theme);
        await sleep(700);
        const box = await page.eval(`(async () => {
          for (let i = 0; i < 40 && ![...document.querySelectorAll("img")].every((i) => i.complete); i++) await new Promise((done) => setTimeout(done, 50));
          const boxes = ${JSON.stringify([selectors].flat())}.flatMap((s) => [...document.querySelectorAll(s)]).map((e) => e.getBoundingClientRect()).filter((r) => r.width && r.height);
          if (!boxes.length) return null;
          const l = Math.max(0, Math.min(...boxes.map((r) => r.left)) - ${pad}), t = Math.max(0, Math.min(...boxes.map((r) => r.top)) - ${pad});
          const r = Math.min(innerWidth, Math.max(...boxes.map((r) => r.right)) + ${pad}), b = Math.min(innerHeight, Math.max(...boxes.map((r) => r.bottom)) + ${pad}, t + ${tall === Infinity ? 1e6 : tall});
          return { x: Math.floor(l), y: Math.floor(t), width: Math.ceil(r - l), height: Math.ceil(b - t), dpr: devicePixelRatio };
        })()`);
        must(box, `nothing to picture for ${name}: ${selectors}`);
        // (WebView2 never answers when asked for a picture of a box with no height)
        must(box.width > 0 && box.height > 0, `out of the window, scroll to it first: ${name}`);
        const { dpr, ...clip } = box;
        for (const [suffix, by] of [
          ["", 1],
          ["@2", 2],
        ]) {
          const { data } = await page.send("Page.captureScreenshot", { format: "webp", quality: 84, clip: { ...clip, scale: by / dpr } });
          writeFileSync(join(out, `${lang}-${theme}-${name}${suffix}.webp`), Buffer.from(data, "base64"));
        }
        sizes[`${lang}-${name}`] = [clip.width, clip.height];
      }
      writeFileSync(join(out, "sizes.json"), JSON.stringify(sizes, null, 2));
      await shade("light");
      console.log(`  picture ${name}`);
    };
    /** What the system's dialog would answer, given to the page's next question to it. */
    const willChoose = (value) =>
      page.eval(`(() => {
        window.__chosen = ${JSON.stringify(value)};
        if (window.__asked) return;
        window.__asked = window.fetch.bind(window);
        window.fetch = (url, init) => String(url).includes("plugin%3Adialog%7Copen")
          ? Promise.resolve(new Response(JSON.stringify(window.__chosen), { headers: { "Content-Type": "application/json", "Tauri-Response": "ok" } }))
          : window.__asked(url, init);
      })()`);
    const books = () => page.eval(`${W}.wall().length ? ${W}.lines(${W}.wall()) : []`);
    const named = async (title) => {
      const found = (await books()).find((b) => b.title === title);
      must(found, `“${title}” is not on the wall`);
      return found;
    };
    const nav = (key) => press(".sidebar .nav-item", key);
    const part = async (key) => {
      await page.clickOn(".sidebar .settings-entry");
      await press(".settings-parts button", `settings.parts.${key}`);
      await sleep(500);
    };
    const menu = async (id, key) => {
      await page.eval(`(document.querySelector('[data-book="${id}"] .cover').scrollIntoView({ block: "center" }), 0)`);
      await sleep(500);
      await page.clickOn(`[data-book="${id}"] .cover`, 0, "right");
      await until(`document.querySelector(".context-menu")`, "no menu on the cover");
      if (key) await page.clickOn(`.context-menu [data-key="${key}"]`);
      await sleep(300);
    };
    const quiet = () => page.eval(`(document.querySelectorAll(".said-place .toast-close, .whats-new button").forEach((b) => b.click()), 0)`);
    const undo = async () => {
      await page.eval(`(document.activeElement?.blur?.(), 0)`);
      await page.key("z", { modifiers: 2 });
    };
    try {
      await untilLoaded(page);
      await page.eval(`${W}.drawnWhen(() => document.querySelector("main"))`);
      await sizeWindow(s, page, [1180, 800]);
      await page.eval(`(${helpers.toString()})(), 0`);
      await sleep(600);
      await run({ page, until, press, edit, picture, willChoose, books, named, nav, part, menu, quiet, undo, s });
      if (s.errors.length) note(`errors in the page: ${s.errors.join(" | ")}`);
    } catch (e) {
      const { data: seen } = await page.send("Page.captureScreenshot", { format: "png" }).catch(() => ({ data: "" }));
      writeFileSync(join(work, `FAILED-${lang}.png`), Buffer.from(seen, "base64"));
      throw e;
    } finally {
      await stop(s);
    }
  };

  /** Only the folders of the run are shown among those proposed: the others are this computer's own. */
  const onlyOurs = (page) =>
    page.eval(
      `document.querySelectorAll(".proposed li").forEach((li) => { if (!li.textContent.includes(${JSON.stringify(`${drive}\\`)})) li.remove(); }), document.querySelectorAll(".proposed").forEach((ul) => { if (!ul.children.length) ul.remove(); }), 0`,
    );

  const folderName = { en: "Books", fr: "Livres", de: "Bücher", es: "Libros" }[lang];
  const library = join(shown, folderName);
  const seen = `${drive}\\${folderName}`;
  const data = join(here, "data-first");
  // `reader`, `mail`, `read` and `folder` begin with the library as `first` left it, whichever of them ran before
  const kept = join(here, "after-first");
  const keep = (from, name) => {
    rmSync(join(kept, name), { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
    cpSync(from, join(kept, name), { recursive: true, preserveTimestamps: true });
  };
  const asFirstLeftIt = () => {
    must(existsSync(join(kept, "data")), "run `first` before `reader`, `mail`, `read` and `folder`");
    for (const [name, to] of [
      ["library", library],
      ["data", data],
    ]) {
      rmSync(to, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
      cpSync(join(kept, name), to, { recursive: true, preserveTimestamps: true });
    }
  };
  const step = async (name, run) => {
    if (only && !only.has(name)) return;
    const from = Date.now();
    console.log(`${lang}: ${name}`);
    await run();
    note(`${name}: ${Math.round((Date.now() - from) / 1000)} s`);
  };

  try {
    // ================================================================ Your first library
    await step("first", async () => {
      for (const old of [library, data, `${data}-webview`, join(shown, "Downloads")]) rmSync(old, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
      mkdirSync(library, { recursive: true });
      // as people keep them: some by author, some loose
      mine.forEach((b, i) => {
        const to = i % 3 === 0 ? join(library, b.author) : library;
        mkdirSync(to, { recursive: true });
        cpSync(b.file, join(to, fileName(b)));
      });
      // (a .txt file would be a book to Armarius)
      writeFileSync(join(library, "reading list.xlsx"), "not a book");
      const downloads = join(shown, "Downloads");
      mkdirSync(downloads, { recursive: true });
      cpSync(late.file, join(downloads, fileName(late)));
      const beekeeper = mine[11];
      const sources = await sourcesStandIn((title) => (title === beekeeper.title ? { first_publish_year: 2012, subject: ["Historical fiction", "Fiction"] } : {}));
      await session(data, { ARMARIUS_SOURCES_AT: sources.url }, async (w) => {
        const { page, until, press, picture } = w;
        await until(`document.querySelector(".chooser .folder-actions button")`, "no first page");
        await sleep(1200);
        await onlyOurs(page);
        await picture("first-welcome", "main.content > *", { pad: 20 });
        await w.willChoose(seen);
        await page.clickOn(".chooser .folder-actions button:last-child");
        await until(`document.querySelector(".folder-plan")`, "no plan");
        await picture("first-plan", [".folder-plan", ".chooser .folder-actions"]);
        await press(".folder-actions button.primary", "welcome.use");
        await until(`document.querySelector(".add-result")`, "the taking in did not end", 60_000);
        await sleep(1500);
        await picture("first-ready", ".add-result");
        note(`taken in: ${await page.eval(`document.querySelector(".add-result p").textContent`)}`);
        const left = filesOf(library).filter((f) => !f.startsWith("."));
        must(left.includes("reading list.xlsx"), "the file that is no book was moved");
        must(left.filter((f) => f.endsWith("/book.json")).length === mine.length, `cards: ${left.length}`);
        must(
          left.filter((f) => f.endsWith(".epub")).every((f) => f.split("/").length === 3),
          "a book is not in a folder of its own",
        );
        // (what was taken in is read and closed first, then the theme is asked in its place)
        await press(".add-result button", "add.close");
        await until(`document.querySelector(".first-look")`, "no question of the theme");
        await sleep(1500);
        await picture("first-theme", ".first-look");
        await press(".first-look button", "add.close");
        await w.quiet();
        await sleep(800);
        await picture("first-wall", "body", { pad: 0 });

        // a book looked for
        await page.clickOn(".sidebar .search input, .search input");
        // (the words of a made-up title are not in the system's dictionary: no red line under them)
        await page.eval(`(document.querySelector(".search input").spellcheck = false, 0)`);
        await page.send("Input.insertText", { text: { en: "lamplighters", fr: "allumeurs", de: "Laternenanzünder", es: "faroleros" }[lang] });
        await until(`${W}.wall().length === 5`, "the search did not find the five volumes");
        await picture("first-search", "body", { pad: 0, tall: 520 });
        await page.key("Escape");
        await page.eval(
          `(() => { const i = document.querySelector(".search input"); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(i, ""); i.dispatchEvent(new Event("input", { bubbles: true })); })()`,
        );
        await until(`${W}.wall().length > 10`, "the wall did not come back");

        // a book's page, marked read
        const map = await w.named(mine[5].title);
        await page.clickOn(`[data-book="${map.id}"] .cover`);
        await until(`document.querySelector(".book-page")`, "no page of the book");
        await sleep(900);
        await picture("first-book", ".book-page", { tall: 640 });
        await press(".book-page button", "book.markRead");
        await until(`${W}.find(".book-page button", ${JSON.stringify(words.like("book.markUnread"))})`, "not marked read");
        await page.key("Escape");
        await w.quiet();

        // a book added with the button
        await until(`document.querySelector(".cover-grid .book-card")`, "no wall");
        await w.willChoose([`${drive}\\Downloads\\${fileName(late)}`]);
        await press(".head-add button", "add.button");
        await until(`document.querySelector(".said-place .toast")`, "nothing said after the adding");
        await sleep(700);
        must(!existsSync(join(downloads, fileName(late))), "the file added is still in Downloads");
        note(`added: ${(await page.eval(`${W}.toasts()`)).join(" / ")}`);
        note(
          `the message: ${await page.eval(`(() => { const e = document.querySelector(".said-place .said-body"); return e.scrollHeight + " px in " + e.clientHeight + ", at " + devicePixelRatio; })()`)}`,
        );
        await picture("first-added", ".said-place");
        must((await w.named(late.title)).title === late.title, "the book added is not on the wall");
        await w.quiet();

        // a book organized: asked, looked at, validated, written, taken back by its own button (Ctrl+Z
        // does not know this gesture: it takes back the one before, the book marked read)
        const bees = await w.named(beekeeper.title);
        await w.menu(bees.id, "organize");
        const reviewed = `${W}.find("main.content button", ${JSON.stringify(words.like("sort.validate"))})`;
        await until(reviewed, "no review", 120_000);
        await sleep(800);
        await page.eval(`(document.querySelector(".changes-scroll").closest("section").scrollIntoView({ block: "start" }), 0)`);
        await picture("first-organize", "main.content section:has(> .changes-scroll)", { tall: 640 });
        await press("main.content button", "sort.validate");
        await press("main.content button", "sort.apply_one");
        await until(`${W}.find("main.content button", ${JSON.stringify(words.like("sort.takeBack_one"))})`, "not written", 60_000);
        const after = (await page.eval(`${W}.lines([${bees.id}])`))[0];
        note(`organized: ${bees.pubdate} → ${after.pubdate}; tags ${bees.tags} → ${after.tags}`);
        must(after.pubdate?.startsWith("2012"), "the date found was not written");
        await picture("first-written", "main.content .banner-ok");
        await press("main.content button", "sort.takeBack_one");
        await until(`${W}.lines([${bees.id}]).then((l) => l[0].pubdate === ${JSON.stringify(bees.pubdate)})`, "the book organized was not taken back");
        await w.nav("nav.library");
        await until(`document.querySelector(".cover-grid .book-card")`, "no wall");
        await w.quiet();
        await w.undo();
        await until(`${W}.lines([${map.id}]).then((l) => l[0].read !== "read")`, "Ctrl+Z did not take the mark back");
        await until(`document.querySelector(".said-place .toast")`, "nothing said of the undoing");
        await sleep(400);
        note(`undone: ${(await page.eval(`${W}.toasts()`)).join(" / ")}`);
        await picture("first-undo", ".said-place");
      }).finally(() => sources.close());
      keep(library, "library");
      keep(data, "data");
    });

    // ================================================================ Coming from calibre
    await step("calibre", async () => {
      const calibre = join(shown, "Calibre Library");
      const settings = join(here, "calibre-settings");
      const dataC = join(here, "data-calibre");
      for (const old of [calibre, settings, dataC, `${dataC}-webview`]) rmSync(old, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
      mkdirSync(calibre, { recursive: true });
      mkdirSync(settings, { recursive: true });
      // (calibre's own settings folder is left alone: every call has the run's)
      const db = (...args) => {
        const done = spawnSync(CALIBREDB, [...args, "--with-library", calibre], { encoding: "utf8", env: { ...process.env, CALIBRE_CONFIG_DIRECTORY: settings } });
        must(done.status === 0, `calibredb ${args[0]}: ${done.stderr}`);
        return done.stdout;
      };
      db("add", ...mine.map((b) => b.file));
      const columns = {
        en: ["Shelves", "Read on", "Owned on paper", "Cycle"],
        fr: ["Étagères", "Lu le", "Sur papier", "Cycle"],
        de: ["Regale", "Gelesen am", "Auf Papier", "Zyklus"],
        es: ["Estantes", "Leído el", "En papel", "Ciclo"],
      }[lang];
      db("add_custom_column", "--is-multiple", "shelf", columns[0], "text");
      db("add_custom_column", "readon", columns[1], "datetime");
      db("add_custom_column", "paper", columns[2], "bool");
      db("add_custom_column", "cycle", columns[3], "series");
      const ids = JSON.parse(db("list", "--for-machine", "--fields", "title"));
      const idOf = (b) => ids.find((x) => x.title === b.title).id;
      db("set_custom", "shelf", String(idOf(mine[0])), { en: "Living room", fr: "Salon", de: "Wohnzimmer", es: "Salón" }[lang]);
      db("set_custom", "readon", String(idOf(mine[1])), "2025-08-14");
      db("set_custom", "paper", String(idOf(mine[5])), "true");
      db("set_custom", "cycle", String(idOf(mine[0])), { en: "The Harbour [1]", fr: "Le Port [1]", de: "Der Hafen [1]", es: "El puerto [1]" }[lang]);
      db("set_metadata", String(idOf(mine[0])), "--field", "rating:4");
      // (the library's place, as calibre writes it in its settings)
      const global = join(settings, "global.py.json");
      const written = existsSync(global) ? JSON.parse(readFileSync(global, "utf8")) : {};
      writeFileSync(global, JSON.stringify({ ...written, library_path: `${drive}\\Calibre Library` }));
      const before = sums(calibre);
      await session(dataC, { CALIBRE_CONFIG_DIRECTORY: settings }, async (w) => {
        const { page, until, press, picture } = w;
        await until(`document.querySelector(".proposed li")`, "the calibre library was not proposed");
        await sleep(1000);
        await onlyOurs(page);
        await picture("calibre-proposed", ["main.content h1, main.content h2", ".proposed"], { pad: 18 });
        await page.clickOn(".proposed .proposed-folder");
        await until(`document.querySelector(".folder-plan")`, "no plan");
        await onlyOurs(page);
        // (in the longer languages the two buttons are under the window's edge)
        await page.eval(`(() => { const e = document.querySelector(".chooser .folder-actions"); e.style.scrollMarginBottom = "24px"; e.scrollIntoView({ block: "end" }); return 0; })()`);
        await sleep(300);
        await picture("calibre-plan", [".proposed", ".folder-plan", ".chooser .folder-actions"]);
        note(`plan: ${await page.eval(`document.querySelector(".folder-plan").innerText.replace(/\\s*\\n+\\s*/g, " | ")`)}`);
        await press(".folder-actions button.primary", "welcome.use");
        await until(`document.querySelector(".add-result")`, "the taking in did not end", 60_000);
        // a theme chosen, as the first minute asks (then the system's again, for the pictures)
        await press(".add-result button", "add.close");
        await until(`document.querySelector(".first-look .theme-card")`, "no question of the theme");
        await page.clickOn(".first-look .theme-card:nth-child(2)");
        await until(`localStorage.getItem("armarius.theme") === "dark"`, "the theme was not taken");
        await w.part("look");
        await press(".settings button", "theme.system").catch(() => {});
        await page.eval(`(localStorage.removeItem("armarius.theme"), 0)`);

        // calibre's own files, and every book's: as they were
        const now = sums(calibre);
        const changed = Object.keys(before).filter((f) => now[f] !== before[f]);
        const fresh = Object.keys(now).filter((f) => !(f in before));
        must(!changed.length, `files of the calibre library changed: ${changed}`);
        must(
          fresh.every((f) => /\/book\.json$|^armarius\.json$|^\.armarius\//.test(f)),
          `files added: ${fresh.filter((f) => !/\/book\.json$/.test(f))}`,
        );
        note(
          `calibre's ${Object.keys(before).length} files unchanged; ${fresh.length} added (${fresh.filter((f) => !f.endsWith("/book.json")).join(", ")} and ${fresh.filter((f) => f.endsWith("/book.json")).length} cards)`,
        );
        const card = readCard(
          join(
            calibre,
            readdirSync(join(calibre, PERRIGAN))
              .map((d) => join(PERRIGAN, d))
              .find((d) => readCard(join(calibre, d)).title === mine[0].title),
          ),
        );
        note(
          `the card of “${card.title}”: ${JSON.stringify({ series: card.series, cycle: card.cycle, rating: card.rating, tags: card.tags, publisher: card.publisher, published: card.published, identifiers: card.identifiers, summary: !!card.description })}`,
        );
      });
      await session(dataC, { CALIBRE_CONFIG_DIRECTORY: settings }, async (w) => {
        const { page, until, press, edit, picture } = w;
        await until(`document.querySelector(".sidebar .settings-entry")`, "no menu");
        await w.part("library");
        await until(`document.querySelector(".settings.folder .folder-path")`, "no part of the library");
        await sleep(700);
        await picture("calibre-settings", [".settings.folder > h2", ".settings.folder > p:nth-of-type(-n+3)"]);
        // a title corrected in Armarius: its folder takes the new name
        await w.nav("nav.library");
        await until(`document.querySelector(".cover-grid .book-card")`, "no wall");
        const book = await w.named(mine[14].title);
        await page.clickOn(`[data-book="${book.id}"] .cover`);
        await edit();
        const to = { en: "The Silent Observatory", fr: "L’Observatoire muet", de: "Die stumme Sternwarte", es: "El observatorio mudo" }[lang];
        await page.eval(`(() => { const i = [...document.querySelectorAll(".book-form input")].find((i) => i.value === ${JSON.stringify(book.title)}); i.focus(); i.select(); })()`);
        await page.send("Input.insertText", { text: to });
        await press(".book-form button", "book.save");
        await until(`${W}.lines([${book.id}]).then((l) => l[0].title === ${JSON.stringify(to)})`, "the title was not saved");
        await sleep(600);
      });
      must(sha(join(calibre, "metadata.db")) === before["metadata.db"], "metadata.db changed after an edit");
      note(`after a title corrected, metadata.db is the same; the folders of ${QUELLS}: ${readdirSync(join(calibre, QUELLS)).join(", ")}`);
      // going back: what calibre itself reads of the folder now, on a copy (it may write in it)
      const back = join(here, "back");
      rmSync(back, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
      cpSync(calibre, back, { recursive: true });
      const say = (...args) => {
        const done = spawnSync(CALIBREDB, [...args, "--with-library", back], { encoding: "utf8", env: { ...process.env, CALIBRE_CONFIG_DIRECTORY: settings } });
        return (done.stdout + done.stderr).trim();
      };
      const listed = JSON.parse(say("list", "--for-machine", "--fields", "title,*shelf,*readon,*paper,series,formats"));
      note(
        `calibre lists ${listed.length} books, its columns with their values: ${JSON.stringify(listed.filter((b) => b["*shelf"]?.length || b["*paper"] || b["*readon"]).map(({ formats, ...b }) => ({ ...b, files: formats?.length })))}`,
      );
      note(`the book whose title was corrected: ${JSON.stringify(listed.find((b) => b.title === mine[14].title))}`);
      note(`calibre's check of the library: ${say("check_library").replace(/\s*\n\s*/g, " | ")}`);
    });

    // ================================================================ An e-reader
    await step("reader", async () => {
      asFirstLeftIt();
      const reader = join(shown, "Kobo");
      const plugged = `${drive}\\Kobo`;
      rmSync(reader, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
      mkdirSync(join(reader, ".kobo"), { recursive: true });
      // what the reader holds already: a book the library does not have, and one it has, finished
      const [finished] = mine.slice(8, 9);
      for (const b of [stranger, finished]) cpSync(b.file, join(reader, fileName(b)));
      const kobo = new DatabaseSync(join(reader, ".kobo", "KoboReader.sqlite"));
      kobo.exec(
        "CREATE TABLE content (ContentID TEXT, ContentType INTEGER, Title TEXT, Attribution TEXT, Description TEXT, ReadStatus INTEGER, ___PercentRead INTEGER, DateLastRead TEXT, FirstTimeReading TEXT, Series TEXT, SeriesNumber TEXT, SeriesID TEXT, SeriesNumberFloat REAL, ___FileSize INTEGER, ImageId TEXT, BookID TEXT)",
      );
      const row = kobo.prepare(
        "INSERT INTO content (ContentID, ContentType, Title, Attribution, Description, ReadStatus, ___PercentRead, DateLastRead, Series, SeriesNumber, ___FileSize) VALUES (?, 6, ?, ?, 'x', ?, ?, ?, ?, ?, 1)",
      );
      row.run(`file:///mnt/onboard/${fileName(stranger)}`, stranger.title, stranger.author, 0, 0, null, null, null);
      row.run(`file:///mnt/onboard/${fileName(finished)}`, finished.title, finished.author, 2, 100, "2026-12-18T20:00:00Z", finished.series.name, String(finished.series.index));
      kobo.close();
      await session(data, { ARMARIUS_DEVICE_DIR: plugged }, async (w) => {
        const { page, until, press, picture } = w;
        await until(`document.querySelector(".cover-grid .book-card, .home-shelves")`, "no page");
        await w.nav("nav.library");
        await until(`document.querySelector(".cover-grid .book-card")`, "no wall");
        await w.quiet();
        // sent from the cover's menu
        const first = await w.named(mine[0].title);
        await w.menu(first.id);
        await until(`document.querySelector('.context-menu [data-key^="send-"]')`, "the menu offers no reader");
        const places = await page.eval(`[...document.querySelectorAll('.context-menu [data-key^="send-"]')].map((b) => ({ key: b.dataset.key, label: b.textContent }))`);
        const place = ownReader(places, plugged);
        // asked again before each press of the E-reader page that sends, adds or removes: the page
        // falls back on the first reader found, and Armarius must find the run's folder alone
        const alone = async () =>
          readerAlone(
            await page.eval(
              `(async () => ({ devices: await ${W}.invoke("devices"), others: await ${W}.invoke("devices_other"), shown: document.querySelector('main.content .reader-facts > li > span[dir="ltr"]')?.textContent ?? null }))()`,
            ),
            plugged,
          );
        await picture("reader-menu", [`[data-book="${first.id}"]`, ".context-menu"], { pad: 16 });
        await press(`.context-menu [data-key="${place.replace(/[\\"]/g, "\\$&")}"]`);
        // (Armarius writes a small file of its own on the reader, armarius.json; each file it writes
        // there, that one and the books, is first written whole under a name ending in ".part",
        // `durable.rs`, which the run once counted as a book: the count is taken when none is left
        // and it has stayed the same three times)
        const own = () => filesOf(reader).filter((f) => !f.startsWith(".kobo") && !f.endsWith("armarius.json") && !f.endsWith(".part"));
        const writing = () => filesOf(reader).some((f) => f.endsWith(".part"));
        const sent = async (n) => {
          for (let i = 0, steady = 0; i < 300 && steady < 3; i++) {
            // (a Kobo is sent a KEPUB: the question of the conversion is answered yes, as the page says)
            await page.eval(`document.querySelector(".confirming [data-yes]")?.click(), 0`);
            await sleep(200);
            steady = own().length === n && !writing() ? steady + 1 : 0;
          }
          must(own().length === n, `the reader holds ${own().join(", ")}`);
        };
        await sent(3);
        await sleep(1200);
        note(`sent from the cover: ${(await page.eval(`${W}.toasts()`)).join(" / ")}`);
        await w.quiet();
        await w.nav("nav.reader");
        await until(`document.querySelector(".reader-books .book-table-row")`, "no table of the reader's books");
        await sleep(1200);
        note(
          `the page says: ${await page.eval(`[...document.querySelectorAll("main.content .banner, main.content .section-head p, main.content > section:first-of-type p")].map((p) => p.textContent).join(" | ")`)}`,
        );
        await picture("reader-page", ["main.content > header", "main.content > section:nth-of-type(1)", ".reader-books"], { pad: 10 });
        // two books chosen in "Books to send"
        for (const b of mine.slice(1, 3)) {
          const n = await page.eval(`[...document.querySelectorAll(".reader-list li")].findIndex((li) => li.textContent.includes(${JSON.stringify(b.title)}))`);
          must(n >= 0, `“${b.title}” is not in the list`);
          await page.clickOn(`.reader-list li:nth-child(${n + 1}) input, .reader-list li:nth-child(${n + 1}) button, .reader-list li:nth-child(${n + 1}) label`);
          await sleep(200);
        }
        await page.eval(`(document.querySelector(".reader-pick .reader-actions").scrollIntoView({ block: "end" }), 0)`);
        await picture("reader-send", ".reader-pick", { pad: 10, tall: 640 });
        await alone();
        await press(".reader-pick button.primary", null);
        await sent(5);
        await sleep(1500);
        note(`sent from the page: ${(await page.eval(`[...document.querySelectorAll("main.content .banner")].map((b) => b.textContent)`)).join(" / ")}; the reader holds ${own().join(", ")}`);
        // the book the library does not have, added
        await press(".reader-books .chip", "readerBooks.strangers");
        await sleep(300);
        await page.clickOn(".reader-books .book-table-row");
        await sleep(300);
        await picture("reader-stranger", ".reader-books");
        await alone();
        await press(".reader-books button", "readerBooks.add_one");
        await until(`document.querySelector(".reader-books .banner-ok")`, "not added");
        note(`added from the reader: ${await page.eval(`document.querySelector(".reader-books .banner").textContent`)}`);
        must(own().length === 5, "the file left the reader");
        // then removed from the reader
        await press(".reader-books .chip", "readerBooks.all");
        await sleep(300);
        const row = `[...document.querySelectorAll(".reader-books .book-table-row")].find((r) => r.textContent.includes(${JSON.stringify(stranger.title)}))`;
        await until(row, "the book added is not in the reader's list");
        await page.eval(`(${row}.id = "guide-row", 0)`);
        await press(".reader-books .link", "reader.clear").catch(() => {});
        await page.clickOn("#guide-row");
        await sleep(300);
        await alone();
        await press(".reader-books button.danger", null);
        await until(`document.querySelector(".confirming")`, "no question before the removal");
        await picture("reader-remove", ".confirming", { pad: 24 });
        await alone();
        await page.clickOn(".confirming [data-yes]");
        for (let i = 0; i < 100 && own().length > 4; i++) await sleep(100);
        must(!own().includes(fileName(stranger)), "still on the reader");
        note(`removed; the reader holds ${own().join(", ")}`);
        await w.nav("nav.library");
        await until(`document.querySelector(".cover-grid .book-card")`, "no wall");
        must((await w.named(stranger.title)).title, "not in the library");
        const done = await w.named(finished.title);
        note(`“${finished.title}”, finished on the reader: ${done.read}`);
        must(done.read === "read", "the book finished on the reader is not marked read");
      });
    });

    // ================================================================ A book sent by mail
    await step("mail", async () => {
      asFirstLeftIt();
      const server = await mailStandIn();
      const KINDLE = "someone@kindle.com";
      await session(data, { ARMARIUS_MAIL_AT: server.at }, async (w) => {
        const { page, until, press, picture } = w;
        const PART = 'section[aria-labelledby="t-mail"]';
        const fill = async (selector, text) => {
          must(await page.clickOn(selector), `no field ${selector}`);
          await page.key("a", { modifiers: 2, commands: ["selectAll"] });
          await page.send("Input.insertText", { text });
          await sleep(200);
        };
        const toPart = (block) => page.eval(`(document.querySelector('${PART}').scrollIntoView({ block: "${block}" }), 0)`);
        const said = async (key) => {
          await until(`${W}.find(".said-place .toast", ${JSON.stringify(words.like(key).slice(1))})`, `no message “${words.text(key)}”`, 30_000);
          await sleep(400);
        };
        await until(`document.querySelector(".sidebar .settings-entry")`, "no menu");
        await w.quiet();
        await w.part("readers");
        await until(`document.querySelector("#t-mail")`, "no part “By e-mail”");
        // an address of Gmail's: its sign-in is offered, and a password
        await fill(`${PART} input[type="email"]`, "someone@gmail.com");
        await toPart("end");
        await sleep(300);
        await picture("mail-google", PART);
        // one of GMX's: what it asks for first; saved, tried
        const address = { en: "someone@gmx.com", fr: "someone@gmx.fr", de: "someone@gmx.net", es: "someone@gmx.com" }[lang];
        await fill(`${PART} input[type="email"]`, address);
        await fill(`${PART} input[type="password"]`, "a-made-up-password");
        await toPart("end");
        await sleep(300);
        await picture("mail-gmx", PART);
        await press(`${PART} button[type="submit"]`);
        await said("mail.works");
        must(server.messages.length === 1 && server.messages[0].to.join() === address, "the trial did not come to the run's server");
        note(`account tried: ${(await page.eval(`${W}.toasts()`)).join(" / ")}`);
        await w.quiet();
        // a Kindle, by its address
        await press("main.content button", "mail.addReader");
        const form = 'form.mail-form:has(input[placeholder="someone@kindle.com"])';
        await fill(`${form} input[type="email"]`, KINDLE);
        await page.eval(`(document.activeElement.blur(), document.querySelector(${JSON.stringify(form)}).scrollIntoView({ block: "center" }), 0)`);
        await sleep(300);
        await page.eval(`(document.querySelector(${JSON.stringify(form)}).closest("section").dataset.run = "readers", 0)`);
        await picture("mail-kindle", 'section[data-run="readers"]');
        await press(`${form} button[type="submit"]`);
        await until(`${W}.invoke("readers_known").then((rs) => rs.some((r) => r.address === "${KINDLE}"))`, "the Kindle was not added");
        const { key } = (await page.eval(`${W}.invoke("readers_known")`)).find((r) => r.address === KINDLE);
        // the book sent from its cover's menu
        await w.nav("nav.library");
        await until(`document.querySelector(".cover-grid .book-card")`, "no wall");
        await w.quiet();
        const book = await w.named(mine[5].title);
        await w.menu(book.id);
        must(await page.eval(`!!document.querySelector('.context-menu [data-key="send-${key}"]')`), "the menu does not offer the Kindle");
        await picture("mail-menu", [`[data-book="${book.id}"]`, ".context-menu"], { pad: 16 });
        await press(`.context-menu [data-key="send-${key}"]`);
        await said("mail.sent_one");
        const message = server.messages.at(-1);
        must(server.messages.length === 2 && message.to.join() === KINDLE && /\.epub$/.test(message.file?.name), "the book did not come to the run's server");
        note(`sent: “${message.subject}”, ${message.file.name}; said: ${(await page.eval(`${W}.toasts()`)).join(" / ")}`);
        await picture("mail-sent", ".said-place");
        // (nothing of it stays: the password was in the system's own store)
        await w.quiet();
        await w.part("readers");
        await press(`${PART} button`, "settings.remove");
        await until(`${W}.invoke("get_settings").then((s) => s.mail === null && !s.hasMailPassword)`, "the account is still kept");
      }).finally(() => server.close());
    });

    // ================================================================ A book read
    await step("read", async () => {
      asFirstLeftIt();
      const { story, title } = mine[0];
      const LAYER = ".reading-layer:not([data-away])";
      const R = "window.__reader";
      await session(data, {}, async (w) => {
        const { page, until, press, picture } = w;
        await until(`document.querySelector(".sidebar .settings-entry")`, "no menu");
        await w.nav("nav.library");
        await until(`document.querySelector(".cover-grid .book-card")`, "no wall");
        await w.quiet();
        await page.eval(`(${hands.toString()})(), 0`);
        const book = await w.named(title);
        const folder = join(
          library,
          mine[0].author,
          readdirSync(join(library, mine[0].author)).find((d) => readCard(join(library, mine[0].author, d)).title === title),
        );
        const kept = () => (existsSync(join(folder, "notes.json")) ? JSON.parse(readFileSync(join(folder, "notes.json"), "utf8")).notes : []);
        const held = async (is, why) => {
          for (let i = 0; i < 100 && !is(kept()); i++) await sleep(100);
          must(is(kept()), `${why}: ${JSON.stringify(kept())}`);
        };
        await page.clickOn(`[data-book="${book.id}"] .cover`);
        // (the cover travels to its place: a press too soon opens its picture)
        await until(`document.querySelector(".book-page .book-read button")`, "no page of the book");
        await sleep(900);
        await press(".book-page .book-read button", null);
        await until(`${R}.view()?.lastLocation && ${R}.text().trim()`, "the reader shows nothing", 30_000);
        await sleep(900);
        /** The mouse drawn over these words, from their first letter to their last; the pages turned up to them. */
        const over = async (passage) => {
          for (let i = 0; i < 10 && !(await page.eval(`${R}.seen(${JSON.stringify(passage)})`)); i++) {
            await page.key("PageDown");
            await sleep(700);
          }
          const boxes = await page.eval(`${R}.seen(${JSON.stringify(passage)})`);
          must(boxes, `“${passage}” is not on the page`);
          const [first, last] = [boxes[0], boxes.at(-1)];
          await page.drag([first.left + 1, (first.top + first.bottom) / 2], [last.right - 1, (last.top + last.bottom) / 2]);
          await until(`document.querySelector("${LAYER} .reading-passage button")`, "no bar beside the passage");
          await sleep(400);
        };
        await over(story.marked);
        await picture("read-passage", `${LAYER}`, { pad: 0 });
        await page.clickOn(`${LAYER} .reading-passage .reading-swatch-yellow`);
        await held((all) => all.length === 1, "the highlight");
        // a note, on other words
        await over(story.noted);
        await press(`${LAYER} .reading-passage button`, "reader.notes.write");
        await until(`document.querySelector("${LAYER} .reading-note-box textarea")`, "no box for the note");
        await page.clickOn(`${LAYER} .reading-note-box textarea`);
        const thought = { en: "The boat comes back in volume 3.", fr: "Le bateau revient dans le tome 3.", de: "Das Boot kommt in Band 3 wieder.", es: "El barco vuelve en el tomo 3." }[lang];
        await page.send("Input.insertText", { text: thought });
        await held((all) => all.some((one) => one.words === thought), "the note");
        await sleep(400);
        await picture("read-note", `${LAYER}`, { pad: 0 });
        await page.key("Escape");
        await page.key("b", { modifiers: 2 });
        await held((all) => all.length === 3, "the bookmark");
        await w.quiet();
        await page.key("N", { modifiers: 2 | 8 });
        await until(`document.querySelectorAll("${LAYER} .reading-notes .reading-noted").length === 3`, "the panel does not have the three");
        await sleep(500);
        await picture("read-notes", `${LAYER}`, { pad: 0 });
        note(
          `notes.json: ${kept()
            .map((one) => one.kind)
            .join(", ")}`,
        );
        await page.key("N", { modifiers: 2 | 8 });
        await sleep(300);
        // a word looked for
        await page.key("f", { modifiers: 2 });
        await until(`document.activeElement?.matches?.("${LAYER} .reading-search input")`, "no search");
        await page.send("Input.insertText", { text: { en: "bell", fr: "cloche", de: "Glocke", es: "campan" }[lang] });
        await page.key("Enter");
        await until(`document.querySelectorAll("${LAYER} .reading-search-place").length > 3`, "nothing found");
        await sleep(700);
        await picture("read-search", `${LAYER}`, { pad: 0 });
        await press(`${LAYER} .reading-search-close`, null);
        // how it is shown
        await press(`${LAYER} .reading-bar button`, "reading.look");
        await until(`document.querySelector("${LAYER} .reading-look")`, "no panel of the display");
        await sleep(500);
        await picture("read-look", `${LAYER}`, { pad: 0 });
      });
    });

    // ================================================================ What the folder holds
    await step("folder", async () => {
      asFirstLeftIt();
      // by its real address: Windows notes in the recycle bin where the drive of the pictures
      // leads, and Armarius would look for the book under the drive's own letter
      const settings = join(data, "config.json");
      writeFileSync(settings, JSON.stringify({ ...JSON.parse(readFileSync(settings, "utf8")), libraryFolder: library }, null, 2));
      let folder;
      await session(data, {}, async (w) => {
        const { page, until, press, edit, picture } = w;
        await until(`document.querySelector(".sidebar .settings-entry")`, "no menu");
        await w.nav("nav.library");
        await until(`document.querySelector(".cover-grid .book-card")`, "no wall");
        await w.quiet();
        // a book edited by hand: its earlier card kept; undone from its page
        const orchard = await w.named(mine[12].title);
        await page.clickOn(`[data-book="${orchard.id}"] .cover`);
        await edit();
        await page.eval(`(() => { const i = [...document.querySelectorAll(".book-form input")].find((i) => i.value === ${JSON.stringify(mine[12].tags.join(", "))}); i.focus(); i.select(); })()`);
        await page.send("Input.insertText", { text: `${mine[12].tags.join(", ")}, ${{ en: "Autumn", fr: "Automne", de: "Herbst", es: "Otoño" }[lang]}` });
        await press(".book-form button", "book.save");
        await until(`${W}.lines([${orchard.id}]).then((l) => l[0].tags.length === 2)`, "the tag was not saved");
        await sleep(500);
        folder = join(
          library,
          mine[12].author,
          readdirSync(join(library, mine[12].author)).find((d) => readCard(join(library, mine[12].author, d)).title === mine[12].title),
        );
        note(`the book's folder ${relative(library, folder)}: ${filesOf(folder).join(", ")}`);
        must(
          filesOf(folder).some((f) => /^history\/.*-book\.json$/.test(f)),
          "no earlier card kept",
        );
        // removed, then brought back
        await page.key("Escape");
        await until(`document.querySelector(".cover-grid .book-card")`, "no wall");
        await w.quiet();
        await w.menu(orchard.id, "remove");
        await until(`document.querySelector(".confirming")`, "no question before the removal");
        await picture("folder-remove", ".confirming", { pad: 24 });
        await page.clickOn(".confirming [data-yes]");
        for (let i = 0; i < 100 && existsSync(folder); i++) await sleep(100);
        must(!existsSync(folder), "the folder is still there");
        await sleep(600);
        note(`removed: ${(await page.eval(`${W}.toasts()`)).join(" / ")}`);
      });
      // Armarius closed, opened again: Ctrl+Z still knows it
      await session(data, {}, async (w) => {
        const { page, until, picture } = w;
        await until(`document.querySelector(".sidebar .settings-entry")`, "no menu");
        await w.nav("nav.library");
        await until(`document.querySelector(".cover-grid .book-card")`, "no wall");
        await w.quiet();
        await w.undo();
        for (let i = 0; i < 600 && !existsSync(join(folder, "book.json")); i++) await sleep(100);
        must(existsSync(join(folder, "book.json")), "Ctrl+Z did not bring the book back");
        note(`closed, opened again, brought back by Ctrl+Z: ${filesOf(folder).join(", ")}`);
        await w.part("library");
        await w.quiet();
        await until(`document.querySelector(".history-kept")`, "no earlier versions in Settings");
        await page.eval(`(document.querySelector(".history-kept").scrollIntoView({ block: "center" }), 0)`);
        await picture("folder-history", ".found:has(.history-kept)");
      });
      writeFileSync(join(work, `tree-${lang}.txt`), `${filesOf(library).join("\n")}\n`);

      // the same library reached as a network share: a disk with no recycle bin
      const shared = join(here, "share", folderName);
      const dataS = join(here, "data-share");
      for (const old of [join(here, "share"), dataS, `${dataS}-webview`]) rmSync(old, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
      cpSync(library, shared, { recursive: true });
      const unc = `\\\\localhost\\${shared[0]}$${shared.slice(2)}`;
      must(existsSync(unc), `no share at ${unc}`);
      await session(dataS, {}, async (w) => {
        const { page, until, press, picture } = w;
        await until(`document.querySelector(".chooser .folder-actions button")`, "no first page");
        await w.willChoose(unc);
        await page.clickOn(".chooser .folder-actions button:last-child");
        await press(".folder-actions button.primary", "welcome.use");
        await until(`document.querySelector(".cover-grid .book-card")`, "no wall", 60_000);
        await sleep(1500);
        await until(`document.querySelector(".add-result")`, "the taking in did not end", 60_000);
        await press(".add-result button", "add.close");
        await press(".first-look button", "add.close");
        await w.quiet();
        const bell = await w.named(mine[21].title);
        await w.menu(bell.id, "remove");
        await until(`document.querySelector(".confirming")`, "no question before the removal");
        await page.clickOn(".confirming [data-yes]");
        const bin = join(shared, ".armarius", "bin");
        for (let i = 0; i < 100 && !filesOf(bin).length; i++) await sleep(100);
        note(`on a share, the library's bin holds: ${filesOf(bin).join(", ")}; said: ${(await page.eval(`${W}.toasts()`)).join(" / ")}`);
        must(filesOf(bin).length, "the library's bin is empty");
        await w.quiet();
        await w.part("library");
        await until(`document.querySelector(".bin-item")`, "the bin's list is empty");
        await page.eval(`(document.querySelector(".bin-item").scrollIntoView({ block: "center" }), 0)`);
        await picture("folder-bin", ".found:has(.bin-item)");
        await press(".bin-item button", "bin.putBackNamed", { values: { name: mine[21].title } });
        await until(`!document.querySelector(".bin-item")`, "not put back");
        note(`put back: ${(await page.eval(`${W}.toasts()`)).join(" / ")}`);
        must(!filesOf(bin).some((f) => f.endsWith("book.json")), "the book is still in the bin");
      });
    });
  } finally {
    spawnSync("subst", [drive, "/D"], { stdio: "ignore" });
    writeFileSync(join(work, `guide-${lang}${only ? `-${[...only].join("-")}` : ""}.md`), `# The guide's gestures, ${lang}, ${new Date().toISOString()}\n\n${said.map((l) => `- ${l}`).join("\n")}\n`);
  }
}

const PERRIGAN = "Maud Perrigan";
const QUELLS = "Tomas Quell";
