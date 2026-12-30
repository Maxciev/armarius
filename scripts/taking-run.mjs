// Two Armarius on this computer: one gives a made-up library, the other takes its books from it as a
// phone does (docs/NETWORK.md, "Another Armarius"). Both are the application itself, each in its own
// window and on a data folder of its own; nothing leaves 127.0.0.1. Windows only, as `window-run.mjs`.
//
//   node scripts/taking-run.mjs --gives <Armarius.exe> --takes <Armarius.exe> --library <made-up library> --work <folder> [--pictures]
//
// The two programs are two builds of one commit under two identifiers (two of one identifier are one
// program: the second hands itself over to the first):
//
//   node scripts/window-run.mjs build --identifier app.armarius.gives     (then copy the .exe away)
//   node scripts/window-run.mjs build --identifier app.armarius.takes
//
// The library is one of `make_library`'s, of books long enough for the line to be cut in the middle of
// one (`make_library <folder> 60 --words 120000`); it is copied into <work> before anything else. Between the
// two stands a line that this run cuts: a file comes in pieces, and the computer goes away for a
// while. At each step what the phone holds is compared, byte for byte, with what the computer has.
// The phone's page is 400 by 600; with --pictures, its first minute is taken in light, dark and the
// light oak bookcase, in English and in German (<work>/pictures). The two passwords the run puts in
// Windows's store of passwords are taken out at the end.

import { spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { connect, createServer } from "node:net";
import { join, relative, resolve, sep } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { parseArgs } from "node:util";

const { values: given } = parseArgs({
  options: { gives: { type: "string" }, takes: { type: "string" }, library: { type: "string" }, work: { type: "string" }, pictures: { type: "boolean" } },
});
if (!given.gives || !given.takes || !given.library || !given.work) {
  console.error("usage: node scripts/taking-run.mjs --gives <exe> --takes <exe> --library <made-up library> --work <folder> [--pictures]");
  process.exit(2);
}
const WORK = resolve(given.work);
const PASSWORD = "a lantern";
const [SERVED, CUT] = [8391, 8392];
const LOOKS = { light: "light", dark: "dark", oak: "compose:oak:same" };

function must(held, why) {
  if (!held) throw new Error(why);
}

// ---------------------------------------------------------------- An Armarius, driven

const running = new Set();
const stopAll = () => {
  for (const pid of running) spawnSync("taskkill", ["/PID", String(pid), "/T", "/F"], { stdio: "ignore" });
};
process.on("exit", stopAll);

class Armarius {
  /** Starts one; `env` on top of this run's. */
  static async start(app, name, port, env = {}) {
    const data = join(WORK, name, "data");
    mkdirSync(data, { recursive: true });
    const settings = join(data, "settings.json");
    // (nothing is asked of the internet)
    if (!existsSync(settings)) writeFileSync(settings, JSON.stringify({ watchFrequency: "off" }));
    const child = spawn(app, [], {
      env: { ...process.env, ARMARIUS_DATA_DIR: data, WEBVIEW2_USER_DATA_FOLDER: join(WORK, name, "webview"), WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}`, ...env },
      stdio: "ignore",
    });
    running.add(child.pid);
    const one = Object.assign(new Armarius(), { child, data, ended: new Promise((done) => child.on("exit", done)) });
    await one.attach(port);
    return one;
  }

  async attach(port) {
    let page;
    for (let i = 0; i < 300 && !page; i++) {
      await sleep(200);
      const pages = await fetch(`http://127.0.0.1:${port}/json/list`).then(
        (r) => r.json(),
        () => [],
      );
      page = pages.find((p) => p.type === "page" && p.url.startsWith("http"));
    }
    must(page, `no window on the port ${port}`);
    this.socket = new WebSocket(page.webSocketDebuggerUrl);
    this.waiting = new Map();
    this.socket.addEventListener("message", ({ data }) => {
      const { id, result, error } = JSON.parse(data);
      const waiter = this.waiting.get(id);
      this.waiting.delete(id);
      if (error) waiter?.failed(new Error(error.message));
      else waiter?.done(result);
    });
    await new Promise((done, failed) => {
      this.socket.addEventListener("open", done);
      this.socket.addEventListener("error", () => failed(new Error("the window refused")));
    });
    await this.until(`document.querySelector("main h1")`, "the window's first page");
  }

  send(method, params = {}) {
    const id = (this.last = (this.last ?? 0) + 1);
    this.socket.send(JSON.stringify({ id, method, params }));
    return new Promise((done, failed) => this.waiting.set(id, { done, failed }));
  }

  async eval(expression) {
    const { result, exceptionDetails } = await this.send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true, userGesture: true });
    if (exceptionDetails) throw new Error(`in the page: ${exceptionDetails.exception?.description ?? JSON.stringify(exceptionDetails.exception?.value ?? exceptionDetails.text)}`);
    return result.value;
  }

  invoke(command, args = {}) {
    return this.eval(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(command)}, ${JSON.stringify(args)})`);
  }

  async until(expression, what, seconds = 60) {
    for (const end = Date.now() + seconds * 1000; Date.now() < end; await sleep(50)) if (await this.eval(`(async () => !!(await (${expression})))()`).catch(() => false)) return;
    throw new Error(`${what}: not there after ${seconds} s; the page says: ${await this.eval(`document.body.innerText.slice(0, 1500)`).catch(() => "nothing")}`);
  }

  /** Writes into a field as a keyboard does. */
  async type(selector, text) {
    await this.eval(`(() => { const e = document.querySelector(${JSON.stringify(selector)}); e.focus(); e.select(); })()`);
    await this.send("Input.insertText", { text });
  }

  async click(selector) {
    await this.until(`document.querySelector(${JSON.stringify(selector)})?.disabled === false`, selector);
    await this.eval(`document.querySelector(${JSON.stringify(selector)}).click()`);
  }

  async size(width, height) {
    await this.send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 2, mobile: false });
  }

  async picture(name) {
    await sleep(500);
    const { data } = await this.send("Page.captureScreenshot", { format: "png" });
    mkdirSync(join(WORK, "pictures"), { recursive: true });
    writeFileSync(join(WORK, "pictures", `${name}.png`), Buffer.from(data, "base64"));
  }

  /** The window drawn again in this theme and this language. */
  async wears(theme, language) {
    await this.eval(`(localStorage.setItem("armarius.theme", ${JSON.stringify(LOOKS[theme])}), localStorage.setItem("armarius.language", ${JSON.stringify(language)}), location.reload())`);
    await sleep(1500);
    await this.until(`document.querySelector("main h1")`, "the window drawn again");
  }

  /** As the system ends it: at once, in the middle of whatever it does. */
  async kill() {
    this.socket.close();
    spawnSync("taskkill", ["/PID", String(this.child.pid), "/T", "/F"], { stdio: "ignore" });
    await this.ended;
    running.delete(this.child.pid);
    await sleep(1500);
  }

  /** The books of its library: { id, title, percent… } by number. */
  async books() {
    return this.invoke("library_lines", { ids: Array.from({ length: 200 }, (_, n) => n + 1) });
  }
}

// ---------------------------------------------------------------- The line between the two

/** The line, as it is now: after how many bytes an answer is cut (null: never), and whether it leads anywhere. */
const line = { cutsAt: null, open: true, asked: 0, cut: 0 };

function standBetween() {
  const server = createServer((caller) => {
    caller.on("error", () => {});
    if (!line.open) return caller.destroy();
    line.asked += 1;
    const there = connect(SERVED, "127.0.0.1");
    there.on("error", () => caller.destroy());
    caller.pipe(there);
    let sent = 0;
    there.on("data", (piece) => {
      if (!line.open) return void (caller.destroy(), there.destroy());
      const left = line.cutsAt === null ? piece.length : line.cutsAt - sent;
      sent += piece.length;
      caller.write(left < piece.length ? piece.subarray(0, left) : piece);
      if (left < piece.length) {
        line.cut += 1;
        caller.end();
        there.destroy();
      }
    });
    there.on("end", () => caller.end());
    caller.on("close", () => there.destroy());
  });
  return new Promise((done) => server.listen(CUT, "127.0.0.1", () => done(server)));
}

// ---------------------------------------------------------------- What is on the disk

const print = (file) => createHash("sha256").update(readFileSync(file)).digest("hex");
const cardOf = (dir) => JSON.parse(readFileSync(join(dir, "book.json"), "utf8"));

/** Every file under a folder, with its print. */
function filesOf(folder) {
  const all = readdirSync(folder, { recursive: true, withFileTypes: true }).filter((entry) => entry.isFile());
  return new Map(all.map((entry) => [relative(folder, join(entry.parentPath, entry.name)), print(join(entry.parentPath, entry.name))]));
}

/** The folders of a library's books, by the identity on their card. */
function booksIn(library) {
  const cards = readdirSync(library, { recursive: true, withFileTypes: true }).filter((entry) => entry.isFile() && entry.name === "book.json" && !entry.parentPath.includes(".armarius"));
  return new Map(cards.map((entry) => [cardOf(entry.parentPath).id, entry.parentPath]));
}

/** The books whose title was changed on one side: their files have other names there. */
const retitled = new Set();

/** A book's files and its cover, by their names (not its card, nor what is kept of it as it was). */
const namesIn = (dir) =>
  readdirSync(dir, { withFileTypes: true })
    .flatMap((entry) => (entry.isFile() && entry.name !== "book.json" ? [entry.name] : []))
    .sort();

/** What the phone has of these books is what the computer has: each file and each cover, byte for byte. */
function same(theirs, mine, ids) {
  let files = 0;
  for (const id of ids) {
    const [there, here] = [theirs.get(id), mine.get(id)];
    must(here, `the book ${id} is not there`);
    const names = namesIn(there);
    if (retitled.has(id)) {
      const prints = (dir) =>
        namesIn(dir)
          .map((name) => print(join(dir, name)))
          .sort()
          .join();
      must(prints(here) === prints(there), `${here}: other files than the computer's: ${namesIn(here)}`);
      files += names.length;
      continue;
    }
    must(namesIn(here).join("/") === names.join("/"), `${here}: ${namesIn(here)}, and there: ${names}`);
    for (const name of names) must(print(join(there, name)) === print(join(here, name)), `${join(here, name)} is another file`);
    must(cardOf(here).title === cardOf(there).title, `${here}: another title`);
    files += names.length;
  }
  return files;
}

// ---------------------------------------------------------------- The run

const said = [];
async function step(what, run) {
  const began = Date.now();
  const more = await run();
  said.push(`- ${what}${more ? `: ${more}` : ""} (${((Date.now() - began) / 1000).toFixed(1)} s)`);
  console.log(said.at(-1));
}

// (what is there is removed, when it is a run's own and holds nothing this one needs)
const MARK = join(WORK, "taking-run");
must(!existsSync(WORK) || readdirSync(WORK).length === 0 || existsSync(MARK), `${WORK} is not a folder of this run: give one that is empty`);
for (const needed of [given.gives, given.takes, given.library]) must(!`${resolve(needed)}${sep}`.startsWith(`${WORK}${sep}`), `${needed} is in ${WORK}, which is emptied`);
rmSync(WORK, { recursive: true, force: true });
mkdirSync(WORK, { recursive: true });
writeFileSync(MARK, "");
mkdirSync(join(WORK, "gives", "data"), { recursive: true });
const library = join(WORK, "library");
cpSync(resolve(given.library), library, { recursive: true });
writeFileSync(join(WORK, "gives", "data", "config.json"), JSON.stringify({ calibreLibrary: "", importedAt: 0, libraryFolder: library }));

let phone;
const AS_PHONE = { ARMARIUS_AS_PHONE: "1" };
const between = await standBetween();
const address = `127.0.0.1:${CUT}`;
const ADDRESS = `.taking-form input[type="text"]`;
const WORD = `.taking-form input[type="password"]`;
const look = async (word) => {
  await phone.type(ADDRESS, address);
  await phone.type(WORD, word);
  await phone.click(`.taking-form button[type="submit"]`);
};
const taken = join(WORK, "takes", "data", "library");
const waits = join(WORK, "takes", "data", "taking");

try {
  const computer = await Armarius.start(given.gives, "gives", 9391, { ARMARIUS_SERVE_AT: `127.0.0.1:${SERVED}` });

  await step("the computer gives its library, with a password and a shelf", async () => {
    // (its first page is drawn before the library is read)
    const all = booksIn(library).size;
    let ids = [];
    for (const end = Date.now() + 60_000; ids.length < all && Date.now() < end; await sleep(200)) ids = (await computer.books()).map((book) => book.id);
    must(all > 10 && ids.length === all, `${ids.length} books of ${all}`);
    await computer.invoke("shelf_create", { name: "The sea", search: null, books: ids.slice(0, 6) });
    const served = { on: true, port: 8380, reach: "computer", catalogue: true, pages: true, koreader: true, armarius: true };
    await computer.invoke("set_served", { served, password: PASSWORD });
    const state = await computer.invoke("served_state");
    must(state.listening, `it does not listen: ${JSON.stringify(state)}`);
    return `${ids.length} books`;
  });
  const before = filesOf(library);

  phone = await Armarius.start(given.takes, "takes", 9392, AS_PHONE);
  await phone.size(400, 600);
  await step("the phone's first page asks for no folder", async () => {
    await phone.wears("light", "en");
    await phone.until(`document.querySelector(${JSON.stringify(ADDRESS)})`, "the address");
    must(!(await phone.eval(`document.querySelector(".chooser")`)), "a folder is asked for");
    if (given.pictures)
      for (const language of ["en", "de"])
        for (const theme of Object.keys(LOOKS)) {
          await phone.wears(theme, language);
          await phone.until(`document.querySelector(${JSON.stringify(ADDRESS)})`, "the address");
          await phone.picture(`1-first-${theme}-${language}`);
          await look(PASSWORD);
          await phone.until(`document.querySelector(".taking-what")`, "what the computer has");
          await phone.eval(`document.querySelectorAll(".taking-what input[type=radio]")[1].click()`);
          await phone.eval(`document.querySelector(".taking > button").scrollIntoView({ block: "end" })`);
          await phone.picture(`2-offer-${theme}-${language}`);
        }
    if (given.pictures) await phone.wears("light", "en");
  });

  await step("a wrong password is said, and nothing is made", async () => {
    await phone.until(`document.querySelector(${JSON.stringify(ADDRESS)})`, "the address");
    await look("not a lantern");
    await phone.until(`document.querySelector(".taking .banner-error")`, "the refusal");
    if (given.pictures) await phone.picture("3-wrong-light-en");
    must(!existsSync(taken), "a library was made");
    return phone.eval(`document.querySelector(".taking .banner-error").textContent`);
  });

  await step("a shelf is taken, over a line cut every 60,000 bytes", async () => {
    line.cutsAt = 60_000;
    await look(PASSWORD);
    await phone.until(`document.querySelector(".taking-what")`, "what the computer has");
    await phone.eval(`document.querySelectorAll(".taking-what input[type=radio]")[1].click()`);
    await phone.until(`document.querySelector(".taking-shelves input")`, "the shelves");
    await phone.eval(`document.querySelector(".taking-shelves input").click()`);
    await phone.click(".taking > button.primary");
    await phone.until(`window.__TAURI_INTERNALS__.invoke("taking_state").then((s) => !!s.from?.last)`, "the shelf taken", 180);
    must(line.cut > 0, "the line was never cut");
    const mine = booksIn(taken);
    must(mine.size === 6, `${mine.size} books`);
    must(!existsSync(waits), "something is left on its way");
    if (given.pictures) await phone.picture("4-wall-light-en");
    return `6 books, ${same(booksIn(library), mine, mine.keys())} files the same, ${line.cut} cuts`;
  });
  line.cutsAt = null;

  await step("one is read on the phone, with the computer away", async () => {
    line.open = false;
    const [first] = await phone.books();
    await phone.invoke("book_mark_reading", { id: first.id, percent: 40 });
    const wall = await phone.eval(`document.querySelectorAll(".cover-grid .book-card img").length`);
    must(wall > 0, "no cover on the wall");
    line.open = true;
    return first.title;
  });

  /** "Update now", in Settings › My library, to its end. */
  const again = async () => {
    const report = await phone.invoke("taking_start", { address, password: null, shelves: (await phone.invoke("taking_state")).from.shelves });
    must(!report.stopped, `not taken to the end: ${JSON.stringify(report)}`);
    return report;
  };

  await step("a title changed on the computer and a part read on the phone are both kept", async () => {
    const [mine] = await phone.books();
    const id = [...booksIn(taken)].find(([, dir]) => cardOf(dir).title === mine.title)[0];
    const theirs = (await computer.books()).find((book) => book.title === mine.title);
    const edit = {
      title: "The lamp put out",
      authors: theirs.authors,
      series: null,
      cycle: null,
      tags: ["sea"],
      languages: ["en"],
      published: null,
      publisher: null,
      description: null,
      rating: 4,
      fields: {},
    };
    await computer.invoke("book_update", { id: theirs.id, edit });
    // (its folder has the new title's name)
    must(cardOf(booksIn(library).get(id)).title === edit.title, "the computer's card is not written");
    const report = await again();
    must(report.changed === 1 && report.taken === 0, JSON.stringify(report));
    const card = cardOf(booksIn(taken).get(id));
    must(card.title === edit.title && card.rating === 4 && card.series === undefined, `the computer's change is not there: ${JSON.stringify(card).slice(0, 400)}`);
    must(JSON.stringify(card).includes("40"), "the part read on the phone is lost");
    const line = (await phone.books()).find((book) => book.title === edit.title);
    must(line, "the phone's wall does not know the new title");
    // (the files do not come again for a name)
    retitled.add(id);
    return report.changed;
  });

  await step("a title changed on the phone renames its files there, and the computer's next change takes none away", async () => {
    const mine = (await phone.books()).find((book) => book.title !== "The lamp put out");
    const [id, was] = [...booksIn(taken)].find(([, dir]) => cardOf(dir).title === mine.title);
    const named = namesIn(was);
    const theirs = (await computer.books()).find((book) => book.title === mine.title);
    // (all the rest as the card has it)
    const edit = (dir, change) => {
      const { title, authors, series = null, cycle = null, tags = [], languages = [], published = null, publisher = null, rating = null } = cardOf(dir);
      return { title, authors, series, cycle, tags, languages, published, publisher, description: null, rating, fields: {}, ...change };
    };
    await phone.invoke("book_update", { id: mine.id, edit: edit(was, { title: "A title of the phone's own" }) });
    retitled.add(id);
    must(namesIn(booksIn(taken).get(id)).join("/") !== named.join("/"), "the edit renamed no file: this step shows nothing");
    for (const rating of [1, 2]) {
      await computer.invoke("book_update", { id: theirs.id, edit: edit(booksIn(library).get(id), { rating }) });
      const report = await again();
      must(report.changed === 1 && report.taken === 0, JSON.stringify(report));
      const dir = booksIn(taken).get(id);
      must(cardOf(dir).title === "A title of the phone's own" && cardOf(dir).rating === rating, "a change is lost");
      must(cardOf(dir).files.length > 0 && cardOf(dir).files.every((file) => existsSync(join(dir, file.name))), "the card names a file that is not there");
      same(booksIn(library), booksIn(taken), [id]);
    }
    return namesIn(booksIn(taken).get(id)).join(", ");
  });

  await step("the whole library is begun, and the phone's program ended in the middle", async () => {
    line.cutsAt = null;
    await phone.eval(`void window.__TAURI_INTERNALS__.invoke("taking_start", ${JSON.stringify({ address, password: null, shelves: null })}).catch(() => {})`);
    await phone.until(`window.__TAURI_INTERNALS__.invoke("library_lines", { ids: Array.from({ length: 200 }, (_, n) => n + 1) }).then((b) => b.length >= 10)`, "ten books");
    await phone.kill();
    const mine = booksIn(taken);
    // (whatever is in the library is whole)
    const theirs = booksIn(library);
    must(mine.size < theirs.size, "it was over before it was ended");
    return `${mine.size} of ${theirs.size} books there, ${same(theirs, mine, mine.keys())} files the same`;
  });

  await step("started again, it takes the rest, and no book twice", async () => {
    phone = await Armarius.start(given.takes, "takes", 9392, AS_PHONE);
    await phone.size(400, 600);
    const began = line.asked;
    const report = await again();
    const [theirs, mine] = [booksIn(library), booksIn(taken)];
    must(mine.size === theirs.size && report.failed.length === 0, `${mine.size} of ${theirs.size}: ${JSON.stringify(report)}`);
    const folders = readdirSync(taken, { recursive: true, withFileTypes: true }).filter((entry) => entry.name === "book.json").length;
    must(folders === theirs.size, `${folders} cards for ${theirs.size} books`);
    must(!existsSync(waits), "something is left on its way");
    return `${report.taken} more, ${same(theirs, mine, theirs.keys())} files the same, ${line.asked - began} questions`;
  });

  await step("nothing more to take: two questions, nothing written", async () => {
    const [began, was] = [line.asked, filesOf(taken)];
    const report = await again();
    must(report.taken === 0 && report.changed === 0, JSON.stringify(report));
    must(JSON.stringify([...filesOf(taken)]) === JSON.stringify([...was]), "something was written");
    return `${line.asked - began} questions`;
  });

  await step("the computer away: it is said, and the books stay", async () => {
    line.open = false;
    const refused = await phone.eval(
      `window.__TAURI_INTERNALS__.invoke("taking_start", ${JSON.stringify({ address, password: null, shelves: null })}).then((report) => JSON.stringify(report), (error) => JSON.stringify(error))`,
    );
    must(refused.includes("takingNotFound"), refused);
    line.open = true;
  });

  await step("Settings › My library says where the books come from", async () => {
    for (const [theme, language] of given.pictures ? Object.keys(LOOKS).flatMap((theme) => ["en", "de"].map((language) => [theme, language])) : [["light", "en"]]) {
      await phone.wears(theme, language);
      if (given.pictures) await phone.picture(`5-wall-${theme}-${language}`);
      await phone.click(".sidebar .settings-entry");
      await phone.click(".settings-parts li:nth-child(2) button");
      await phone.until(`document.querySelector('[aria-labelledby="t-taking"] .folder-actions')`, "where the books come from");
      const text = await phone.eval(`document.querySelector('[aria-labelledby="t-taking"]').textContent`);
      must(text.includes(address), text);
      await phone.eval(`document.querySelector('[aria-labelledby="t-taking"]').scrollIntoView({ block: "start" })`);
      if (given.pictures) await phone.picture(`6-settings-${theme}-${language}`);
    }
  });

  await step("the library given was not touched but by its own Armarius", async () => {
    const after = filesOf(library);
    const changed = [...new Set([...before.keys(), ...after.keys()])].filter((name) => before.get(name) !== after.get(name));
    // (the two books changed on the computer: their cards, what is kept of them as they were, and the
    // names one takes with its new title. No file is another one.)
    const cards = [...booksIn(library).values()].map((dir) => relative(library, join(dir, "book.json")));
    must(cards.filter((name) => before.get(name) !== after.get(name)).length === 2, changed.join("; "));
    const books = (all) =>
      [...all]
        .flatMap(([name, print]) => (/\.(epub|jpg|pdf)$/i.test(name) && !name.includes("history") ? [print] : []))
        .sort()
        .join();
    must(books(before) === books(after), changed.join("; "));
  });
  await phone.invoke("taking_forget");
  must(!JSON.stringify(await phone.invoke("taking_state")).includes("127.0.0.1"), "the computer is not forgotten");
  await computer.invoke("set_served", { served: { on: false, port: 8380, reach: "computer", catalogue: true, pages: true, koreader: true, armarius: true }, password: null });
  writeFileSync(join(WORK, "run.md"), `${said.join("\n")}\n`);
} catch (error) {
  console.error(`\nSTOPPED: ${error.message}`);
  process.exitCode = 1;
} finally {
  stopAll();
  between.close();
  // the passwords this run gave (and no other: the store names each by its data folder)
  const kept = spawnSync("cmdkey", ["/list"], { encoding: "utf8" })
    .stdout.split(/\r?\n/)
    .filter((entry) => entry.toLowerCase().includes(WORK.toLowerCase()));
  // (`cmdkey` takes a name with spaces only as /delete:"…")
  for (const entry of kept) spawnSync("cmdkey", [`/delete:"${entry.slice(entry.indexOf("target=") + "target=".length).trim()}"`], { stdio: "ignore", windowsVerbatimArguments: true });
  process.exit();
}
