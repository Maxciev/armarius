// "To organize" measured (session C7): the same made-up books (organize-set.mjs), organized by the
// engine alone, then with an assistant, and both put beside the right cards. Called by
// `connector-run.mjs bench`, whose head says how. What it depends on: Node 24, and the Rust
// toolchain for the figures (`examples/organize_bench.rs`).
//
// The assistant is a command of its own, given the usual settings of a connector (`mcpServers`). By
// default it is the one below (`played`): a script that follows the server's way through to the
// letter, and knows nothing but what the tools answer. Its figures say what the tools allow and what
// they cost, never how well a model does: only a real one says that.

import { spawn, spawnSync } from "node:child_process";
import { appendFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { Assistant, Refused, close, filesOf, startedBy } from "./connector-run.mjs";
import { SAGA, organizeSet, sourcesOf, truthOf, writeLibrary } from "./organize-set.mjs";
import { sourcesStandIn } from "./sources-stand-in.mjs";

const HERE = dirname(fileURLToPath(import.meta.url));
const RUN = join(HERE, "connector-run.mjs");
const TAURI = resolve(HERE, "..", "src-tauri");
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const fifties = (list) => Array.from({ length: Math.ceil(list.length / 50) }, (_, n) => list.slice(n * 50, n * 50 + 50));

/** What the assistant is asked, in the user's words. */
const TASKS = {
  books:
    "Organize the books of my Armarius library that are not organized yet, all of them, with the tools of Armarius. " +
    "Work alone to the end, without asking me anything: I will look at what you propose in Armarius afterwards. Propose only what you have a reason for.",
  saga: `Put the saga "${SAGA}" in order in my Armarius library, in the order its books were published, with the tools of Armarius. Work alone to the end, without asking me anything.`,
};

// ---------------------------------------------------------------- Counted

/**
 * The relay, with a count of what goes through it: each call as a line of `log` (the tool, the
 * characters written and read, how long it took). It carries every byte as it is.
 */
export function tap(app, log) {
  const child = spawn(app, ["--mcp"], { stdio: ["pipe", "pipe", "inherit"] });
  const asked = new Map();
  const note = (line) => appendFileSync(log, `${JSON.stringify(line)}\n`);
  const length = (text) => [...text].length;
  createInterface({ input: process.stdin })
    .on("line", (line) => {
      const { id, method, params } = JSON.parse(line);
      if (id !== undefined) asked.set(id, { method, tool: params?.name, written: length(JSON.stringify(params?.arguments ?? {})), from: performance.now() });
      child.stdin.write(`${line}\n`);
    })
    .on("close", () => child.stdin.end());
  createInterface({ input: child.stdout }).on("line", (line) => {
    const { id, result } = JSON.parse(line);
    const { method, tool, written, from } = asked.get(id) ?? {};
    asked.delete(id);
    if (method === "tools/call") {
      const { text = "" } = result?.content?.[0] ?? {};
      const value = result?.structuredContent;
      note({
        tool,
        written,
        read: length(text),
        ms: Math.round(performance.now() - from),
        ...(result?.isError ? { refused: value?.code } : {}),
        ...(value?.finished === false ? { waiting: true } : {}),
      });
    } else if (method === "tools/list") note({ list: length(JSON.stringify(result?.tools ?? [])) });
    else if (result?.instructions) note({ instructions: length(result.instructions) });
    process.stdout.write(`${line}\n`);
  });
  child.on("error", (error) => {
    console.error(error.message);
    process.exit(1);
  });
  child.on("close", (code) => process.exit(code ?? 1));
}

/** What a log adds up to. */
function used(log) {
  const lines = existsSync(log)
    ? readFileSync(log, "utf8")
        .trim()
        .split("\n")
        .filter(Boolean)
        .map((line) => JSON.parse(line))
    : [];
  const calls = lines.filter((line) => line.tool);
  const sum = (list, key) => list.reduce((all, one) => all + one[key], 0);
  const byTool = {};
  for (const call of calls) {
    const one = (byTool[call.tool] ??= { calls: 0, read: 0, written: 0, longest: 0 });
    one.calls++;
    one.read += call.read;
    one.written += call.written;
    one.longest = Math.max(one.longest, call.read);
  }
  const refused = {};
  for (const { refused: code } of calls) if (code) refused[code] = (refused[code] ?? 0) + 1;
  return {
    calls: calls.length,
    read: sum(calls, "read"),
    written: sum(calls, "written"),
    // (read once a conversation, whatever the number of books)
    list: lines.find((line) => line.list)?.list ?? 0,
    instructions: lines.find((line) => line.instructions)?.instructions ?? 0,
    refused,
    byTool,
  };
}

// ---------------------------------------------------------------- Played

/** What the first pages of a book say of it, as somebody who reads them would. */
function readFront(lines) {
  // (what comes after a list of other books is not about this one)
  const others = lines.findIndex((line) => /^(also by|du même auteur|by the same author)/i.test(line));
  const own = (others < 0 ? lines : lines.slice(0, others)).slice(0, 8);
  const all = lines.slice(0, 12);
  const found = { lines: own };
  const numbers = { one: 1, two: 2, three: 3, four: 4, five: 5 };
  for (const line of own) {
    const placed = /^Book (\w+) of (.+)$/i.exec(line) ?? /^(.+), (?:Book|tome) (\d+)$/i.exec(line)?.toSpliced(1, 2, ...[/(\d+)$/.exec(line)[1], line.replace(/, (?:Book|tome) \d+$/i, "")]);
    if (placed) Object.assign(found, { series: placed[2], seriesIndex: numbers[placed[1].toLowerCase()] ?? Number(placed[1]), saidBy: line });
  }
  found.original = all.map((line) => /^Titre original\s*:\s*(.+)$/.exec(line)?.[1]).find(Boolean);
  found.originalLine = all.find((line) => line.startsWith("Titre original"));
  return found;
}

const titleCase = (text) => text.toLowerCase().replace(/(^|\s)\p{L}/gu, (letter) => letter.toUpperCase());
const likeAFile = ({ title, authors }) => /_|\.\w+\./.test(title) || !authors.length || authors.every((author) => /^(unknown|inconnu)$/i.test(author));

/** Waits for the end of an asking, asking again at once (the call itself waits); gives organize_status's last answer. */
async function finished(assistant, batch) {
  for (;;) {
    const at = await assistant.call("organize_status", { batch });
    if (at.finished) return at;
  }
}

/** The books, by the server's way through: it reads the books organize_status names, and proposes what it can show. */
async function playBooks(assistant) {
  const { items } = await assistant.list("books_find", { organized: false }, "books");
  const firstLines = async (id) => (await assistant.call("book_first_lines", { book: id })).lines;
  for (const [n, some] of fifties(items).entries()) {
    const guesses = {};
    for (const card of some.filter(likeAFile)) {
      const lines = await firstLines(card.id);
      // (the title, then who wrote it)
      guesses[card.id] = { title: titleCase(lines[0]), authors: [lines[1]], note: "The title page says so." };
    }
    const { batch } = await assistant.call("organize_start", { books: some.map((card) => card.id), name: `The assistant's ${n + 1}`, ...(Object.keys(guesses).length ? { guesses } : {}) });
    let page = await finished(assistant, batch);
    const toRead = [...page.books];
    while (page.next) {
      page = await assistant.call("organize_status", { batch, cursor: page.next });
      toRead.push(...page.books);
    }
    const said = {};
    for (const { id } of toRead) {
      const { current, proposed, evidence } = await assistant.call("organize_book", { batch, book: id });
      // (a source that has the book is believed)
      if (guesses[id] || evidence.read.some((one) => ["ISFDB", "BnF"].includes(one.source))) continue;
      const file = evidence.read.find((one) => one.source === "the book's file");
      const { series, seriesIndex, saidBy, original, originalLine } = readFront(file?.firstLines ? [...file.firstLines, ...(file.copyright ?? [])] : await firstLines(id));
      const words = { proposed: {}, reasons: {} };
      if (original) {
        await assistant.call("organize_ask_again", { batch, book: id, guess: { title: original, authors: current.authors, note: `The copyright page says: ${originalLine}` } });
        await finished(assistant, batch);
        // the user's book is the translation: its own title stays
        words.proposed.title = current.title;
        words.reasons.title = `The user's book is the French edition; the original is ${original}.`;
      }
      if (series && (proposed.series !== series || proposed.seriesIndex !== seriesIndex)) {
        Object.assign(words.proposed, { series, seriesIndex });
        words.reasons.series = words.reasons.seriesIndex = `The title page says: ${saidBy}.`;
      }
      if (Object.keys(words.proposed).length) said[id] = words;
    }
    if (Object.keys(said).length) {
      const { books } = await assistant.call("organize_propose", { batch, books: said });
      for (const { id, code, detail } of books) if (code) console.log(`${id} refused: ${code} ${detail}`);
    }
  }
}

/** The saga: every list read, one order by the dates they give, the numbers where no day is known. */
async function playSaga(assistant) {
  const asked = { name: SAGA };
  let first;
  while (!(first = await assistant.call("series_lists", asked)).finished);
  const lists = [...first.lists];
  for (let { next } = first; next;) {
    const page = await assistant.call("series_lists", { ...asked, cursor: next });
    lists.push(...page.lists);
    next = page.next;
  }
  const books = new Map();
  for (const { source, works } of lists) {
    for (const { book, place, part, published = "" } of works) {
      if (!book) continue;
      const one = books.get(book) ?? books.set(book, { book }).get(book);
      if (part) Object.assign(one, { part, inPart: place, partBy: source });
      else if (place !== undefined) Object.assign(one, { number: place, numberBy: source });
      // (the first of January is a year and no more)
      if (/^\d{4}-\d\d-\d\d$/.test(published) && !published.endsWith("-01-01")) Object.assign(one, { day: published, dayBy: source });
      one.year = Math.min(one.year ?? 9999, Number(published.slice(0, 4)) || 9999);
    }
  }
  const all = [...books.values()];
  const order = all.filter((one) => one.day).sort((a, b) => a.day.localeCompare(b.day));
  for (const one of all.filter((other) => !other.day).sort((a, b) => a.year - b.year || (a.number ?? 0) - (b.number ?? 0))) {
    // after those of its year that come before it: by the whole's numbers, else by its part's
    const before = (other) => other.year < one.year || (other.year === one.year && ((one.number !== undefined && other.number < one.number) || (other.part === one.part && other.inPart < one.inPart)));
    order.splice(order.findLastIndex(before) + 1, 0, one);
  }
  const placed = order.map((one, at) => [
    one.book,
    { cycleIndex: at + 1, reason: one.day ? `${one.dayBy} dates it ${one.day}.` : `${one.year}; no source has the day, its place is by the numbers around it.` },
  ]);
  let batch;
  for (let at = 0; at < placed.length; at += 200) {
    const read = [...new Set(lists.map((list) => list.source))];
    batch = (await assistant.call("series_propose", { name: SAGA, numbers: "published", read, books: Object.fromEntries(placed.slice(at, at + 200)), ...(batch ? { batch } : {}) })).batch;
  }
}

/** The assistant of this file, as any other: a program started with the settings of its connector. */
export async function played({ config, task }) {
  const { command, args, env } = JSON.parse(readFileSync(config, "utf8")).mcpServers.armarius;
  // (`Assistant` adds the relay's word itself)
  const assistant = await Assistant.start([command, ...args.filter((word) => word !== "--mcp")], { env, name: "played" });
  try {
    await assistant.ask("tools/list");
    await (task === TASKS.saga ? playSaga : playBooks)(assistant);
  } catch (error) {
    if (!(error instanceof Refused)) throw error;
    console.error(error.message);
    process.exitCode = 1;
  }
  await assistant.leave();
}

// ---------------------------------------------------------------- The bench

/** Each book's place by its rank in every list, where all of those that have it agree. */
function agreed(lists) {
  const ranks = {};
  const wholes = {};
  for (const { source, works } of lists) (wholes[source] ??= []).push(...works.filter((work) => work.book));
  for (const works of Object.values(wholes)) {
    const numbered = works.every((work) => work.part);
    const order = works.map((work, at) => ({ ...work, at })).filter((work) => numbered || work.place !== undefined);
    // a list that numbers the whole is taken by its numbers; one that numbers the parts, by its years
    order.sort((a, b) => (numbered ? Number(a.published?.slice(0, 4)) - Number(b.published?.slice(0, 4)) : a.place - b.place) || a.at - b.at);
    for (const [at, { book, place }] of order.entries()) (ranks[book] ??= []).push(numbered ? at + 1 : place);
  }
  return Object.fromEntries(
    Object.entries(ranks)
      .filter(([, places]) => places.length > 1 && new Set(places).size === 1)
      .map(([book, [place]]) => [book, place]),
  );
}

export async function bench({ app, out, books = 100, by, only }) {
  if (only && !TASKS[only]) throw new Error(`--only is one of: ${Object.keys(TASKS).join(", ")}`);
  if (existsSync(join(out, "library"))) throw new Error(`${out} has a run in it already`);
  const place = Object.fromEntries(["library", "data", "webview", "reader"].map((name) => [name, join(out, name)]));
  for (const folder of Object.values(place)) mkdirSync(folder, { recursive: true });
  const set = organizeSet(Number(books));
  writeLibrary(set, place.library);
  const areas = { library: true, firstLines: true, fields: false, organize: true, themes: false, layout: false, discover: false };
  writeFileSync(join(place.data, "config.json"), JSON.stringify({ calibreLibrary: "", importedAt: 0, libraryFolder: place.library }));
  writeFileSync(join(place.data, "settings.json"), JSON.stringify({ watchFrequency: "off", connector: { on: true, areas } }));
  const before = filesOf(place.library);
  const sources = await sourcesStandIn();
  sources.knows = sourcesOf(set);
  const env = { ARMARIUS_DATA_DIR: place.data, WEBVIEW2_USER_DATA_FOLDER: place.webview, ARMARIUS_SOURCES_AT: sources.url, ARMARIUS_DEVICE_DIR: place.reader };
  let armarius = null;
  try {
    // --- The engine alone: every book, the saga's too, under its card's own name
    const client = await Assistant.start(app, { data: place.data, env, name: "bench" });
    // (the relay opens Armarius at the first call of a tool, whatever it answers)
    await client.call("library_overview").catch(() => {});
    // (asked again when the computer is too busy to say: one left open would answer for the next run)
    let fault = null;
    for (let i = 0; i < 10 && !armarius; i++) {
      try {
        armarius = startedBy(client.child.pid)[0]?.pid;
      } catch (error) {
        fault = error;
      }
    }
    if (!armarius) throw new Error("the Armarius this run started was not found: close it by hand", { cause: fault });
    const total = set.books.length + set.saga.books.length;
    for (let i = 0; i < 300 && (await client.call("library_overview")).books < total; i++) await sleep(200);
    const start = async (name, some) => {
      const { batch } = await client.call("organize_start", { books: some.map((book) => book.id), name });
      await finished(client, batch, 1000);
      return batch;
    };
    const alone = [];
    for (const some of fifties(set.books)) alone.push(await start("The engine alone", some));
    const sagaAlone = await start("The saga, the engine alone", set.saga.books);
    console.log(`the engine alone: ${total} books`);

    // --- With the assistant, on the same books
    const known = async () => (await client.call("organize_batches")).batches.map((one) => one.batch);
    const measured = {};
    for (const [name, task] of Object.entries(TASKS).filter(([one]) => !only || one === only)) {
      const log = join(out, `${name}.log`);
      const config = join(out, `${name}.json`);
      writeFileSync(log, "");
      writeFileSync(config, JSON.stringify({ mcpServers: { armarius: { command: process.execPath, args: [RUN, "tap", "--log", log, "--app", app, "--mcp"], env } } }, null, 2));
      const old = await known();
      const from = performance.now();
      const words = by ? by.split(" ") : [process.execPath, RUN, "played", "--config", "{config}", "--task", "{task}"];
      const [program, ...args] = words.map((word) => word.replace("{config}", config).replace("{nothing}", "").replace("{task}", task));
      const { status, error } = await new Promise((done) => {
        const child = spawn(program, args, { cwd: out, stdio: ["ignore", "inherit", "inherit"] });
        child.on("error", (error) => done({ error }));
        child.on("close", (status) => done({ status }));
      });
      if (error || status) console.log(`${name}: the assistant ended with ${error?.message ?? status}`);
      measured[name] = { seconds: Math.round((performance.now() - from) / 1000), batches: (await known()).filter((batch) => !old.includes(batch)), ...used(log) };
      console.log(`with the assistant, ${name}: ${measured[name].seconds} s, ${measured[name].calls} calls`);
    }
    const lists = (await client.list("series_lists", { name: SAGA }, "lists")).items;
    await client.leave();
    if (JSON.stringify(filesOf(place.library)) !== JSON.stringify(before)) throw new Error("a file of the library changed");

    const truth = truthOf(set);
    truth.saga.agreed = agreed(lists);
    writeFileSync(join(out, "bench.json"), JSON.stringify({ truth, alone, sagaAlone, measured, by: by ?? "played" }, null, 2));
  } finally {
    if (armarius) await close(armarius);
    sources.close();
  }
  return score(out);
}

/** The figures of a run, by the Rust that decided the books. */
export function score(out) {
  const asked = ["run", "--release", "--quiet", "--example", "organize_bench", "--", join(out, "data"), "--bench", join(out, "bench.json")];
  return spawnSync("cargo", asked, { cwd: TAURI, stdio: "inherit" }).status ?? 1;
}
