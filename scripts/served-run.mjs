// The library given to the house (docs/NETWORK.md), tried from outside: a reading application, a
// browser, KOReader and a Kobo are played against a server of Armarius's that is running, each
// saying what its own source says it does. Nothing here is a real one of them.
//
// What it depends on: Node 24. No package is added.
//
//   node scripts/served-run.mjs against <http://127.0.0.1:port> --password <password> [--reader <folder>]
//       Every step below, on the server at that address of THIS computer (any other is refused): the
//       program with its sharing on, or `cargo run --example serve_library`, on a made-up library or a
//       copy. A part read is written on the cards of two of its books. --reader: the folder standing for
//       a Kobo whose sync was turned on (its settings file says where to call); without it, no Kobo is
//       played. The first step that fails ends the run with the code 1.
//
//   node scripts/served-run.mjs time <http://127.0.0.1:port> --password <password> [--runs 10]
//       How long each kind of answer takes, asked one after the other: the median, and the slowest.
//
// `window-run.mjs pages` plays them against the program it drives (its steps `served-*`).

import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { request } from "node:http";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

export function must(holds, why, seen) {
  if (!holds) throw new Error(seen === undefined ? why : `${why}: ${(typeof seen === "string" ? seen : JSON.stringify(seen))?.slice(0, 600)}`);
}

// ---------------------------------------------------------------- One question

/** The address of a server of this computer, or a refusal: this run speaks to no other. */
export function ofThisComputer(address) {
  const { protocol, hostname, port } = new URL(address);
  must(protocol === "http:" && /^(127\.\d+\.\d+\.\d+|localhost)$/.test(hostname) && port, "not an address of this computer, with its port", address);
  return `http://${hostname}:${port}`;
}

/** Asks `path` of the server: its status, its headers, its body, and the milliseconds it took. */
export function ask(server, path, { method = "GET", headers = {}, body = null } = {}) {
  const { hostname, port } = new URL(ofThisComputer(server));
  const began = performance.now();
  return new Promise((done, failed) => {
    const asked = request({ hostname, port, path, method, headers: { ...headers, ...(body === null ? {} : { "Content-Length": Buffer.byteLength(body) }) }, agent: false }, (answer) => {
      const parts = [];
      answer.on("data", (part) => parts.push(part));
      answer.on("error", failed);
      answer.on("end", () => {
        const bytes = Buffer.concat(parts);
        done({ status: answer.statusCode, headers: answer.headers, bytes, text: bytes.toString("utf8"), json: () => JSON.parse(bytes.toString("utf8")), ms: performance.now() - began });
      });
    });
    asked.setTimeout(60_000, () => asked.destroy(new Error(`no answer to ${method} ${path} in a minute`)));
    asked.on("error", failed);
    asked.end(body ?? undefined);
  });
}

const basic = (password, name = "someone") => ({ Authorization: `Basic ${Buffer.from(`${name}:${password}`).toString("base64")}` });

// ---------------------------------------------------------------- A reading application

const unescaped = (text) =>
  text
    .replace(/&#x([0-9a-f]+);/gi, (_, n) => String.fromCodePoint(parseInt(n, 16)))
    .replace(/&#(\d+);/g, (_, n) => String.fromCodePoint(Number(n)))
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&quot;/g, '"')
    .replace(/&apos;/g, "'")
    .replace(/&amp;/g, "&");

const linksOf = (xml) =>
  [...xml.matchAll(/<link\s([^>]*?)\/?>/g)].map(([, inside]) => Object.fromEntries([...inside.matchAll(/([\w:]+)="([^"]*)"/g)].map(([, name, value]) => [name, unescaped(value)])));

/** A feed of the catalogue: its lines (title and links) and its own links. */
export function feedOf(xml) {
  const lines = [...xml.matchAll(/<entry>([\s\S]*?)<\/entry>/g)].map(([, inside]) => ({
    title: unescaped(/<title[^>]*>([\s\S]*?)<\/title>/.exec(inside)?.[1] ?? ""),
    links: linksOf(inside),
  }));
  return { lines, links: linksOf(xml.replace(/<entry>[\s\S]*?<\/entry>/g, "")) };
}

const TAKES = "http://opds-spec.org/acquisition";
const fileLink = (line) => line.links.find((link) => link.rel?.startsWith(TAKES));

/** One that browses the catalogue as KOReader and Librera do: by its links, never by an address it makes. */
export class ReadingApplication {
  constructor(server, password) {
    Object.assign(this, { server, headers: { "User-Agent": "KOReader/2026.10 (served-run)", ...basic(password) } });
  }

  get(path, more = {}) {
    return ask(this.server, path, { ...more, headers: { ...this.headers, ...more.headers } });
  }

  async feed(path) {
    const answer = await this.get(path);
    must(answer.status === 200 && /atom\+xml/.test(answer.headers["content-type"]), `${path} is no feed`, `${answer.status} ${answer.headers["content-type"]}`);
    return feedOf(answer.text);
  }

  /** Every book of a feed, its pages followed to the end. */
  async all(path) {
    const books = [];
    let pages = 0;
    for (let at = path; at; pages++) {
      must(pages < 10_000, "the feed has no end", path);
      const feed = await this.feed(at);
      books.push(...feed.lines.filter(fileLink));
      at = feed.links.find((link) => link.rel === "next")?.href;
    }
    return { books, pages };
  }
}

// ---------------------------------------------------------------- KOReader

/** The print KOReader makes of a file: 1,024 bytes at 0, 1,024, 4,096… (NETWORK.md, "KOReader's sync"). */
export function printOf(bytes) {
  const md5 = createHash("md5");
  for (let n = -1; n <= 10; n++) {
    const at = n < 0 ? 0 : 1024 * 4 ** n;
    if (at < bytes.length) md5.update(bytes.subarray(at, at + 1024));
  }
  return md5.digest("hex");
}

export class KOReader {
  constructor(server, password, name, device) {
    const key = createHash("md5").update(password).digest("hex");
    Object.assign(this, { server, name, key, device, headers: { Accept: "application/vnd.koreader.v1+json", "Content-Type": "application/json", "x-auth-user": name, "x-auth-key": key } });
  }

  call(path, method = "GET", body = null) {
    return ask(this.server, `/kosync${path}`, { method, headers: this.headers, body: body && JSON.stringify(body) });
  }

  says(document, percentage) {
    return this.call("/syncs/progress", "PUT", {
      document,
      percentage,
      progress: "/body/DocFragment[3]/body/p[7]/text().12",
      device: this.device,
      device_id: createHash("md5").update(this.device).digest("hex"),
    });
  }
}

// ---------------------------------------------------------------- A Kobo

/** The file where a Kobo keeps the addresses it calls. */
export const settingsOf = (reader) => join(reader, ".kobo", "Kobo", "Kobo eReader.conf");

/** The address a Kobo asks its library at, from its own settings file. */
export function endpointOf(reader) {
  const section = /^\[OneStoreServices\]\r?\n([\s\S]*?)(?=^\[|(?![\s\S]))/m.exec(readFileSync(settingsOf(reader), "utf8"))?.[1] ?? "";
  return /^api_endpoint=(.*?)\r?$/m.exec(section)?.[1] ?? null;
}

/** What real ones ask before their books, in this order, as those whose servers they called wrote it
 *  (docs/NETWORK.md, "By the maintainer's first trial"). They give the sync up at the first refused. */
export const BEFORE_THE_BOOKS = [
  ["GET", "/v1/user/profile"],
  ["GET", "/v1/user/loyalty/benefits"],
  ["GET", "/v1/products/books/subscriptions"],
  ["GET", "/v1/deals"],
  ["GET", "/v1/assets"],
  ["POST", "/v1/analytics/gettests"],
  ["POST", "/v1/user/add-device"],
];

/** One that asks what its settings file and the answers lead it to. */
export class Kobo {
  constructor(reader) {
    const at = endpointOf(reader);
    must(at && /\/kobo\/armarius-[0-9a-f]{32}$/.test(at), "the settings file does not lead to Armarius", at);
    this.server = ofThisComputer(at);
    this.root = new URL(at).pathname;
    // (the first sync here gives the mark of the last one at its maker's: 4,300 letters were seen)
    this.mark = "e".repeat(4300);
    this.holds = new Map();
  }

  /** (a Kobo leaves the port out of `Host`) */
  call(url, { method = "GET", headers = {}, body = null } = {}) {
    const { origin, pathname, search } = new URL(url, this.server);
    must(origin === this.server, "a Kobo is sent elsewhere", url);
    return ask(this.server, pathname + search, {
      method,
      headers: { Host: new URL(this.server).hostname, Authorization: `Bearer ${"j".repeat(1800)}`, "x-kobo-userkey": "me", ...headers },
      body: body && JSON.stringify(body),
    });
  }

  async json(url, more) {
    const answer = await this.call(url, more);
    must(answer.status === 200, `the Kobo was refused ${url}`, `${answer.status} ${answer.text}`);
    return answer.json();
  }

  /** What it asks first: where everything else is, and to be signed in. */
  async begin() {
    this.at = (await this.json(`${this.root}/v1/initialization`)).Resources;
    for (const [method, path] of BEFORE_THE_BOOKS) {
      const answer = await this.json(`${this.root}${path}`, method === "POST" ? { method, body: { UserKey: "me" } } : {});
      if (path.endsWith("add-device")) must(answer.AccessToken, "a Kobo never paired is not given what signing in gives", answer);
    }
    for (const what of ["device", "refresh"]) must((await this.json(`${this.root}/v1/auth/${what}`, { method: "POST", body: { UserKey: "me" } })).AccessToken, `v1/auth/${what} signs nobody in`);
  }

  /** The "Sync" button: what is new, changed, read elsewhere and gone, by the books' ids. */
  async sync() {
    const said = { fresh: [], changed: [], read: [], gone: [], answers: 0 };
    for (let more = true; more; said.answers++) {
      must(said.answers < 1000, "the sync has no end");
      const answer = await this.call(`${this.at.library_sync}?Filter=ALL&DownloadUrlFilter=Generic,Android&PrioritizeRecentReads=true`, {
        headers: { "x-kobo-synctoken": this.mark },
      });
      must(answer.status === 200, "the sync was refused", `${answer.status} ${answer.text}`);
      for (const { NewEntitlement, ChangedEntitlement, ChangedProductMetadata, ChangedReadingState } of answer.json()) {
        if (NewEntitlement) {
          const { Id } = NewEntitlement.BookEntitlement;
          this.holds.set(Id, NewEntitlement.BookMetadata);
          said.fresh.push(Id);
        } else if (ChangedEntitlement?.BookEntitlement.IsRemoved) {
          this.holds.delete(ChangedEntitlement.BookEntitlement.Id);
          said.gone.push(ChangedEntitlement.BookEntitlement.Id);
        } else if (ChangedProductMetadata) {
          this.holds.set(ChangedProductMetadata.BookMetadata.EntitlementId, ChangedProductMetadata.BookMetadata);
          said.changed.push(ChangedProductMetadata.BookMetadata.EntitlementId);
        } else if (ChangedReadingState) said.read.push(ChangedReadingState.ReadingState.EntitlementId);
        else throw new Error("the Kobo is told something it does not know");
      }
      this.mark = answer.headers["x-kobo-synctoken"];
      more = answer.headers["x-kobo-sync"] === "continue";
    }
    return said;
  }

  /** Takes a book: its file, by the address its details give, and its cover, at a size of its own. */
  async take(id) {
    const book = this.holds.get(id);
    const [file] = book.DownloadUrls;
    const taken = await this.call(file.Url);
    must(taken.status === 200 && taken.bytes.subarray(0, 2).toString() === "PK", `“${book.Title}” gave no file`, `${taken.status} ${taken.headers["content-type"]}`);
    const cover = await this.call(this.at.image_url_template.replace("{ImageId}", encodeURIComponent(book.CoverImageId)).replace("{Width}", "355").replace("{Height}", "530"));
    return { title: book.Title, format: file.Format, bytes: taken.bytes, cover: cover.status === 200 ? cover.bytes.length : 0 };
  }

  state(id) {
    return this.json(`${this.root}/v1/library/${id}/state`).then(([state]) => state);
  }

  /** Closed at this part of the book. */
  reads(id, percent, status = "Reading") {
    const LastModified = `${new Date().toISOString().slice(0, 19)}Z`;
    const state = {
      EntitlementId: id,
      CurrentBookmark: { LastModified, ProgressPercent: percent, ContentSourceProgressPercent: percent, Location: { Source: "chapter1.xhtml", Type: "KoboSpan", Value: "kobo.2.1" } },
      Statistics: { LastModified, SpentReadingMinutes: 5 },
      StatusInfo: { LastModified, Status: status, TimesStartedReading: 1 },
    };
    return this.json(`${this.root}/v1/library/${id}/state`, { method: "PUT", body: { ReadingStates: [state] } });
  }
}

// ---------------------------------------------------------------- What each has to find

/** Each player's step: its name, what it does, and what it found. `run` gives a sentence, or throws. */
export const STEPS = [
  {
    name: "guard",
    what: "no password, a wrong one, a name that is not this computer's, a path out of the library",
    run: async ({ server, password }) => {
      const none = await ask(server, "/opds");
      must(none.status === 401 && /^Basic /.test(none.headers["www-authenticate"] ?? ""), "the password was not asked for", none.status);
      must((await ask(server, "/opds", { headers: basic(`${password}?`) })).status === 401, "a wrong password was taken");
      must((await ask(server, "/opds", { headers: { ...basic(password), Host: "books.example" } })).status === 421, "a name of the Web's was answered");
      for (const path of ["/file/../../settings.json", "/file/%2e%2e%2f%2e%2e/EPUB", "/web/../../../Cargo.toml", "/kobo/0/v1/library/sync"]) {
        const { status } = await ask(server, path, { headers: basic(password) });
        must(status === 404 || status === 400 || status === 401, `${path} was answered`, status);
      }
      for (const method of ["POST", "PUT", "DELETE"]) must((await ask(server, "/opds", { method, headers: basic(password) })).status >= 400, `${method} was taken`);
      return "each refused";
    },
  },
  {
    name: "catalogue",
    what: "a reading application: the catalogue browsed by its links, a search, a book and its cover taken, by parts too",
    run: async (world) => {
      const one = new ReadingApplication(world.server, world.password);
      const root = await one.feed("/opds");
      const newest = root.lines.flatMap((line) => line.links).find((link) => link.href.endsWith("/opds/new"));
      must(newest, "the first feed leads to no new books", root.lines);
      const { books, pages } = await one.all(newest.href);
      must(books.length > 0 && (world.books === undefined || books.length === world.books), `the catalogue has ${books.length} books, the library ${world.books}`);
      for (const line of root.lines) await one.feed(line.links[0].href);
      const search = root.links.find((link) => link.rel === "search");
      const described = await one.get(search.href);
      const template = unescaped(/template="([^"]*\{searchTerms\}[^"]*)"/.exec(described.text)?.[1] ?? "");
      must(template, "the search does not say how it is asked", described.text);
      const wanted = books.find((book) => fileLink(book).type === "application/epub+zip") ?? books[0];
      const { pathname, search: query } = new URL(template.replace("{searchTerms}", encodeURIComponent(wanted.title)), world.server);
      const found = (await one.all(pathname + query)).books.find((book) => fileLink(book).href === fileLink(wanted).href);
      must(found, `“${wanted.title}” is not found by its title`);
      const at = fileLink(found);
      const whole = await one.get(at.href);
      must(whole.status === 200 && whole.bytes.length > 0 && whole.headers["content-type"] === at.type, "the book was not given", `${whole.status} ${whole.headers["content-type"]}`);
      if (world.fileOf) must(whole.bytes.equals(await world.fileOf(at.href)), "the file given is not the library's");
      const part = await one.get(at.href, { headers: { Range: `bytes=2-${Math.min(99, whole.bytes.length - 1)}` } });
      must(part.status === 206 && part.bytes.equals(whole.bytes.subarray(2, 100)), "a part of it was not given", part.status);
      const image = books.flatMap((book) => book.links).find((link) => link.rel === "http://opds-spec.org/image");
      const cover = image && (await one.get(image.href));
      if (cover) must(cover.status === 200 && /^image\//.test(cover.headers["content-type"]), "a cover was not given", cover.status);
      world.taken = whole.bytes;
      world.takenAt = at.href;
      return `${books.length} books on ${pages} pages; “${wanted.title}”, ${Math.round(whole.bytes.length / 1024)} kB${cover ? `, a cover of ${Math.round(cover.bytes.length / 1024)} kB` : ""}`;
    },
  },
  {
    name: "browser",
    what: "a browser, in French: the covers, the search, a book's page, the page it is read on and what that loads",
    run: async ({ server, password, takenAt }) => {
      const get = (path) => ask(server, path, { headers: { ...basic(password, ""), "Accept-Language": "fr-FR,fr;q=0.9,en;q=0.5", "User-Agent": "Mozilla/5.0 (served-run)" } });
      const first = await get("/");
      must(first.status === 200 && first.text.includes('lang="fr"') && first.text.includes('action="/search"'), "the first page is not the library in French", first.text.slice(0, 300));
      const id = takenAt.split("/")[2];
      const page = await get(`/book/${id}`);
      must(page.status === 200 && page.text.includes(`href="${takenAt}"`), "the book's page does not give its file", page.status);
      const title = unescaped(/<h1[^>]*>([\s\S]*?)<\/h1>/.exec(page.text)[1]);
      must((await get(`/search?q=${encodeURIComponent(title)}`)).text.includes(`/book/${id}`), `“${title}” is not found by its title`);
      const reads = await get(`/read/${id}`);
      must(reads.status === 200 && /script-src/.test(reads.headers["content-security-policy"] ?? ""), "the page it is read on", reads.status);
      const loads = [...reads.text.matchAll(/(?:src|href)="(\/web\/[^"]+)"/g)].map(([, path]) => path);
      must(loads.length > 1, "the page it is read on loads nothing", reads.text.slice(0, 300));
      for (const path of loads) must((await get(path)).status === 200, `${path} is not there`);
      return `“${title}”; ${loads.length} files loaded to read it`;
    },
  },
  {
    name: "koreader",
    what: "two KOReaders: the one leaves its place in the book taken, the other finds it; another person has none; a wrong password",
    run: async (world) => {
      // (any name does, unless the library has several people: `user` is then one of theirs)
      const { user = "Ada" } = world;
      const [first, second] = ["Boox", "Kobo"].map((device) => new KOReader(world.server, world.password, user, device));
      must((await first.call("/users/auth")).status === 200, "KOReader is not let in");
      const wrong = await new KOReader(world.server, `${world.password}?`, user, "Boox").call("/users/auth");
      must(wrong.status === 401, "a wrong password was taken", wrong.status);
      const document = printOf(world.taken);
      must((await first.says(document, 0.42)).status === 200, "the place was not taken");
      const place = (await second.call(`/syncs/progress/${document}`)).json();
      must(place.percentage === 0.42 && place.device === "Boox", "the other KOReader does not find the place", place);
      const other = (await new KOReader(world.server, world.password, "Grace", "Boox").call(`/syncs/progress/${document}`)).json();
      must(other.percentage === undefined, `another person was given ${user}'s place`, other);
      if (world.readingOf) {
        const reading = await world.readingOf(world.takenAt.split("/")[2]);
        must(reading?.status === "reading" && reading.percent === 42, "the part read is not on the card", reading);
      }
      return `42 % left on one by “${user}”, found on the other${world.readingOf ? ", and on the card" : ""}`;
    },
  },
  {
    name: "kobo",
    what: "a Kobo: its settings file followed, its sync to the end, a book and its cover taken, a part read said and given back, its highlights left alone",
    needs: "reader",
    run: async (world) => {
      const kobo = new Kobo(world.reader);
      await kobo.begin();
      const elsewhere = Object.entries(kobo.at).filter(([, value]) => typeof value === "string" && /storeapi\.kobo\.com|readingservices\.kobo\.com/.test(value));
      must(!elsewhere.length, "the shop is still named", elsewhere);
      const all = await kobo.sync();
      must(
        all.fresh.length > 0 && (world.shelf === undefined || JSON.stringify([...all.fresh].sort()) === JSON.stringify([...world.shelf].sort())),
        "the Kobo was not given the books of the shelf",
        all,
      );
      const again = await kobo.sync();
      must(!again.fresh.length && !again.changed.length && !again.gone.length, "asked again, something is new", again);
      const id = world.read ?? all.fresh[0];
      const book = await kobo.take(id);
      await world.looksAt?.(book);
      must((await kobo.reads(id, 37)).RequestResult === "Success", "the part read was not taken");
      const state = await kobo.state(id);
      must(state.StatusInfo.Status === "Reading" && state.CurrentBookmark.ProgressPercent === 37 && state.CurrentBookmark.Location.Value === "kobo.2.1", "its place is not given back", state);
      if (world.readingOf) {
        const reading = await world.readingOf(id);
        must(reading?.status === "reading" && reading.percent === 37, "the part read is not on the card", reading);
      }
      const highlights = await kobo.call(`${kobo.at.reading_services_host}/api/v3/content/${id}/annotations`, { headers: { "If-None-Match": 'W/"0"' } });
      must(highlights.status === 304 && !highlights.bytes.length, "asked for highlights, anything but “not changed” would erase the Kobo's", `${highlights.status} ${highlights.text}`);
      world.kobo = kobo;
      return `${all.fresh.length} book${all.fresh.length > 1 ? "s" : ""} in ${all.answers} answer${all.answers > 1 ? "s" : ""}; “${book.title}”, ${book.format}, ${Math.round(book.bytes.length / 1024)} kB${book.cover ? ", with its cover" : ""}; 37 % said and given back`;
    },
  },
];

/**
 * Plays every step on `world`: `server`, `password`, and what the run knows of the library to compare
 * with, when it does: `books` (how many have a file), `fileOf(address)` (the bytes of a file given),
 * `readingOf(card)` (what its card says is read: a book not read yet), `reader` (the folder standing
 * for a Kobo), `shelf` (the ids it is to be given), `read` (the one it opens), `looksAt(book)` (what
 * is to hold of its file). `step(name, what, run)` runs one and says it.
 */
export async function play(world, step) {
  for (const { name, what, needs, run } of STEPS) if (!needs || world[needs]) await step(name, what, () => run(world));
  return world;
}

// ---------------------------------------------------------------- How long the answers take

/** The answers timed: a name, and the address asked. */
async function timed(server, password, runs) {
  const one = new ReadingApplication(server, password);
  const { books } = { books: (await one.feed("/opds/new")).lines };
  const file = fileLink(books[0]).href;
  const id = file.split("/")[2];
  const [word] = books[0].title.split(/\s+/).sort((a, b) => b.length - a.length);
  const asked = {
    "the first feed": "/opds",
    "new books, a page": "/opds/new",
    authors: "/opds/authors",
    series: "/opds/series",
    tags: "/opds/tags",
    "a search in the catalogue": `/opds/search?q=${encodeURIComponent(word)}`,
    "the first page in a browser": "/",
    "a search in a browser": `/search?q=${encodeURIComponent(word)}`,
    "a book's page": `/book/${id}`,
    "a book's file": file,
    "a small cover": `/thumb/${id}`,
  };
  const figures = Object.fromEntries(Object.keys(asked).map((name) => [name, { ms: [], bytes: 0 }]));
  // (one passage not counted: what is read once is read then)
  for (let n = 0; n <= runs; n++) {
    for (const [name, path] of Object.entries(asked)) {
      const answer = await one.get(path);
      must(answer.status === 200 || name === "a small cover", `${path}: ${answer.status}`);
      if (n) figures[name].ms.push(answer.ms);
      figures[name].bytes = answer.bytes.length;
    }
  }
  return figures;
}

const median = (all) => [...all].sort((a, b) => a - b)[all.length >> 1];

// ---------------------------------------------------------------- By hand

function usage(why) {
  console.error(`${why}\nnode scripts/served-run.mjs against|time <http://127.0.0.1:port> --password <password> [--reader <folder>] [--runs 10]`);
  process.exit(2);
}

async function byHand([command, address, ...rest]) {
  const options = {};
  for (let i = 0; i < rest.length; i += 2) options[rest[i].replace(/^--/, "")] = rest[i + 1];
  if (!["against", "time"].includes(command) || !address || !options.password) usage("a command, an address and a password are needed");
  const server = ofThisComputer(address);
  if (command === "time") {
    const runs = Number(options.runs ?? 10);
    const figures = await timed(server, options.password, runs);
    console.log(`| ${runs} passages | median | slowest | size |\n| --- | --- | --- | --- |`);
    for (const [name, { ms, bytes }] of Object.entries(figures)) console.log(`| ${name} | ${median(ms).toFixed(1)} ms | ${Math.max(...ms).toFixed(1)} ms | ${(bytes / 1024).toFixed(1)} kB |`);
    return;
  }
  await play({ server, password: options.password, reader: options.reader && resolve(options.reader) }, async (name, what, run) => {
    process.stdout.write(`${name}: ${what}… `);
    console.log(`ok (${await run()})`);
  });
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  await byHand(process.argv.slice(2)).catch((error) => {
    console.log(`FAILED: ${error.message}`);
    process.exit(1);
  });
}
