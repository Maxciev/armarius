// The made-up books "To organize" is measured on (`connector-run.mjs bench`; session C7): a hundred
// books whose right card is known, a saga of forty whose order is known, and what the sources say
// of them. No real book is in it. Each kind of book is one the engine or the journal has met; how
// many there are of each is a choice, so a figure on the whole says something of this set alone:
// read them kind by kind.
//
// What it depends on: Node 24. No package is added.

import { randomUUID } from "node:crypto";
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { isfdbFile } from "./isfdb-stand-in.mjs";

/**
 * The kinds of books, how many of each in a hundred, and what is the matter with them.
 * `known`: what the card lacks is on ISFDB. `alone`: the same, and the book is in no series.
 * `wrongNumber`: the card has another number than ISFDB. `bnf`: a French edition the national
 * library has. `translated`: a French edition no source knows, whose own pages give the original
 * title, the series and the number. `fileName`: the card is a file's name. `titlePage`: the series
 * is said nowhere but on the title page. `ownNumber`: ISFDB counts a prequel the book itself does
 * not. `otherSeries`: the book's pages name a series, the one of another book. `bare`: no source
 * knows it, its pages say no more than its card, which is right.
 */
export const KINDS = { known: 26, alone: 10, wrongNumber: 8, bnf: 8, translated: 10, fileName: 10, titlePage: 10, ownNumber: 4, otherSeries: 4, bare: 10 };

const FIRST = ["Ada", "Bram", "Clea", "Doran", "Edda", "Finn", "Greta", "Hollis", "Ines", "Jarek", "Kaia", "Loris"];
const LAST = ["Vale", "Merrow", "Tarn", "Ashdown", "Quill", "Harrow", "Lindqvist", "Osmond", "Pell", "Rowntree", "Sable", "Thorne"];
const OF = ["Silent", "Copper", "Winter", "Broken", "Hidden", "Burning", "Hollow", "Distant", "Drowned", "Patient", "Crooked", "Second"];
const THING = ["Lighthouse", "Orchard", "Ledger", "Compass", "Harbour", "Archive", "Bridge", "Garden", "Clock", "Ferry", "Mirror", "Station"];
const DE = ["Le Phare", "Le Verger", "La Boussole", "Le Jardin", "Le Pont", "La Gare", "Le Miroir", "La Lanterne", "Le Canal", "La Cloche", "Le Moulin", "Le Carnet"];
const QUOI = ["des brumes", "du sel", "des absents", "du nord", "de cendre", "des marées", "du silence", "de verre", "des corbeaux", "du matin"];
const PLACE = ["Salt", "Ember", "North", "Grey", "Thistle", "Lark", "Iron", "Mire", "Wold", "Fen"];
const NAMED = ["marsh", "fall", "gate", "water", "down", "spur", "wood", "field", "haven", "moor"];
const QUI = ["Les Veilleurs", "Les Gens", "Les Enfants", "La Maison", "Le Chant", "Les Dames", "Les Terres", "La Mémoire", "Les Portes", "Les Voix"];
const OU = ["du gué", "du fleuve", "de l'écluse", "des vents", "des pierres", "des îles", "du delta", "de la digue", "des roseaux", "du large"];

const ENGLISH = "The keeper of the house went down to the water before the others were awake, and what she found there was not what she had been told to look for. ";
const FRENCH = "La gardienne de la maison descendit vers le fleuve avant que les autres ne soient levés, et ce qu'elle y trouva n'était pas ce qu'on lui avait dit de chercher. ";

/** An ISBN-13 that holds, by a number. */
function isbn(n) {
  const twelve = `978${String(200_000_000 + n * 97).padStart(9, "0")}`;
  const sum = [...twelve].reduce((all, figure, at) => all + Number(figure) * (at % 2 ? 3 : 1), 0);
  return twelve + ((10 - (sum % 10)) % 10);
}

/** The kinds in the order the books come: spread, so that the first twenty have some of each. */
function spread(count) {
  const places = Object.entries(KINDS).flatMap(([kind, many]) => Array.from({ length: many }, (_, n) => ({ kind, at: (n + 0.5) / many })));
  return places.sort((a, b) => a.at - b.at || a.kind.localeCompare(b.kind)).slice(0, count);
}

/**
 * The set. `books`: `{ id, kind, card, truth, lines, known }`, where `truth` holds the fields whose
 * right value is certain, and `known` is what the sources have of it (`{ isfdb?, ol?, bnf? }`).
 * `saga`: the same, for the books of one saga, with its lists.
 */
export function organizeSet(count = 100) {
  const many = {};
  const books = spread(count).map(({ kind }, n) => {
    const nth = (many[kind] = (many[kind] ?? 0) + 1) - 1;
    return { id: `set-${String(n).padStart(3, "0")}`, kind, ...MAKES[kind](n, nth) };
  });
  return { books, saga: aSaga() };
}

const english = (n) => ({ title: `The ${OF[n % 12]} ${THING[(n + Math.floor(n / 12)) % 12]}`, author: `${FIRST[n % 12]} ${LAST[(n * 5 + 3) % 12]}`, year: 1961 + ((n * 7) % 58) });
const french = (n) => ({ title: `${DE[n % 12]} ${QUOI[(n + Math.floor(n / 12)) % 10]}`, author: `${FIRST[(n + 4) % 12]} ${LAST[(n * 7 + 1) % 12]}`, year: 1961 + ((n * 7) % 58) });
const dated = (year, n) => `${year}-${String(1 + (n % 12)).padStart(2, "0")}-${String(1 + ((n * 5) % 28)).padStart(2, "0")}`;
/** The date of the user's file: a shop's, after the book's own (2018 at the latest). */
const reissued = (n) => dated(2019 + (n % 6), n + 3);

/** The first pages of a book, as a file has them, then a novel's length of text (a shorter one is taken for a novella). */
const LONG = 360;
const pages = (lines, text) => [...lines, text === FRENCH ? "Chapitre premier" : "Chapter One", ...Array.from({ length: LONG }, () => text.repeat(5))];

function inEnglish(n, { series = null, number = null } = {}) {
  const { title, author, year } = english(n);
  const card = { title, authors: [author], languages: ["eng"], published: reissued(n), tags: ["Fantasy"] };
  const truth = { title, authors: [author], series, seriesIndex: number, published: dated(year, n) };
  const isfdb = { title, author, date: dated(year, n), series, number };
  return { title, author, year, card, truth, isfdb, front: [title.toUpperCase(), author, `Copyright © ${year} by ${author}`, `ISBN ${isbn(n)}`] };
}

// (a series for each book, whatever its number: two books of the set are never in the same)
const named = (n) => `${PLACE[n % 10]}${NAMED[(n + Math.floor(n / 10)) % 10]}`;
const nommee = (n) => `${QUI[n % 10]} ${OU[(n + Math.floor(n / 10)) % 10]}`;
const seriesOf = (n, nth) => ({ series: named(n), number: 1 + (nth % 5) });

const MAKES = {
  known(n, nth) {
    const { card, truth, isfdb, front } = inEnglish(n, seriesOf(n, nth));
    return { card, truth, lines: pages(front, ENGLISH), known: { isfdb } };
  },
  alone(n) {
    const { card, truth, isfdb, front } = inEnglish(n);
    return { card, truth, lines: pages(front, ENGLISH), known: { isfdb } };
  },
  wrongNumber(n, nth) {
    const { series, number } = seriesOf(n, nth + 3);
    const { card, truth, isfdb, front } = inEnglish(n, { series, number });
    return { card: { ...card, series: { name: series, index: number + 2 } }, truth, lines: pages(front, ENGLISH), known: { isfdb } };
  },
  bnf(n, nth) {
    const { title, author, year } = french(n);
    const [series, number] = [nommee(n), 1 + (nth % 4)];
    const card = { title, authors: [author], languages: ["fra"], published: reissued(n), tags: ["Fantasy"] };
    const front = [title, author, `© ${year}, Éditions du Quai`, `ISBN ${isbn(n)}`];
    return {
      card,
      truth: { title, authors: [author], series, seriesIndex: number, published: String(year) },
      lines: pages(front, FRENCH),
      known: { bnf: { title, author, year, series, number, isbn: isbn(n) } },
    };
  },
  translated(n, nth) {
    const original = english(n);
    const { title } = french(n);
    const { author, year } = original;
    const [series, number] = [nommee(n), 1 + (nth % 4)];
    const card = { title, authors: [author], languages: ["fra"], published: reissued(n), tags: ["Fantasy"] };
    const front = [author, title, `${series}, tome ${number}`, `Titre original : ${original.title}`, `© ${year}, ${author}`, "Traduit de l'anglais par Maud Carrel"];
    const isfdb = { title: original.title, author, date: dated(year, n), series: named(n), number };
    return { card, truth: { title, authors: [author], series, seriesIndex: number, published: dated(year, n) }, lines: pages(front, FRENCH), known: { isfdb } };
  },
  fileName(n, nth) {
    const { title, author, truth, isfdb, front, card } = inEnglish(n, seriesOf(n, nth + 1));
    const [first, last] = author.toLowerCase().split(" ");
    const name = [`${last}_${first}-${title.toLowerCase().replaceAll(" ", "_")}`, `${title.toLowerCase().replaceAll(" ", ".")}.retail.v5`][nth % 2];
    return { card: { ...card, title: name, authors: ["Unknown"] }, truth, lines: pages(front, ENGLISH), known: { isfdb } };
  },
  titlePage(n, nth) {
    const { series, number } = seriesOf(n, nth + 2);
    const { title, author, year, card, truth } = inEnglish(n, { series, number });
    const said = [`Book ${["One", "Two", "Three", "Four", "Five"][number - 1]} of ${series}`, `${series}, Book ${number}`][nth % 2];
    const front = [title.toUpperCase(), said, author, `Copyright © ${year} by ${author}`];
    return { card, truth: { ...truth, published: String(year) }, lines: pages(front, ENGLISH), known: { ol: { title, author, year } } };
  },
  ownNumber(n, nth) {
    const [series, number] = [named(n), 1 + nth];
    const { title, author, year, card, truth, isfdb } = inEnglish(n, { series, number });
    const front = [title.toUpperCase(), `${series}, Book ${number}`, author, `Copyright © ${year} by ${author}`];
    return { card, truth, lines: pages(front, ENGLISH), known: { isfdb: { ...isfdb, number: number + 1 } } };
  },
  otherSeries(n, nth) {
    const { title, author, year, card, truth } = inEnglish(n);
    const front = [
      title.toUpperCase(),
      author,
      "Also by this author:",
      `The ${THING[(n + 5) % 12]} Trilogy, Book ${1 + (nth % 3)}: The ${OF[(n + 7) % 12]} Letter`,
      `Copyright © ${year} by ${author}`,
    ];
    return { card, truth: { ...truth, published: String(year) }, lines: pages(front, ENGLISH), known: { ol: { title, author, year } } };
  },
  bare(n) {
    const { title, author, card } = inEnglish(n);
    return { card, truth: { title, authors: [author], series: null, seriesIndex: null, published: card.published }, lines: pages([title.toUpperCase(), author], ENGLISH), known: {} };
  },
};

/** The saga's name, and those of its sub-series. */
export const SAGA = "The Long Estuary";
const PARTS = ["The Upper River", "The Salt Years", "The Lamp Keepers", "Tales of the Estuary"];
const AUTHORS = ["Ines Harrow", "Jarek Pell"];

/**
 * Forty books of one saga, in four sub-series that came out side by side over twelve years. The
 * right order is the one they came out in, to the day. ISFDB has the year alone, and numbers each
 * sub-series by itself; Wikidata has the day, but not for six books, and numbers the whole, but for
 * five it leaves without a number, two it has in the place of each other and two it does not have.
 */
function aSaga() {
  const books = [];
  const inPart = PARTS.map(() => 0);
  for (let n = 0; n < 40; n++) {
    const part = [0, 1, 0, 2, 1, 3, 0, 2, 1, 2][(n * 3) % 10];
    const title = `${["A", "The"][n % 2]} ${OF[(n * 5) % 12]} ${["Tide", "Lamp", "Boat", "Weir", "Shore", "Reed", "Heron", "Net", "Oar", "Bell"][n % 10]}`;
    const place = n + 1;
    const [year, month] = [1990 + Math.floor((n * 3) / 10), 1 + ((n * 3) % 10)];
    const published = `${year}-${String(month).padStart(2, "0")}-${String(1 + ((n * 11) % 28)).padStart(2, "0")}`;
    const author = AUTHORS[part % 2];
    books.push({ id: `saga-${String((n * 17) % 40).padStart(2, "0")}`, title, author, part: PARTS[part], inPart: ++inPart[part], place, year, published });
  }
  for (const [n, book] of books.entries()) {
    book.wikidata = {
      missing: n === 13 || n === 27,
      ordinal: [4, 11, 19, 26, 33].includes(n) ? null : ({ 21: 23, 22: 22 }[n] ?? book.place),
      day: ![6, 13, 17, 24, 30, 36].includes(n),
    };
  }
  return { name: SAGA, books };
}

// ---------------------------------------------------------------- The library

/** Writes the set as a library, in a folder made for it. */
export function writeLibrary({ books, saga }, folder) {
  mkdirSync(folder, { recursive: true });
  writeFileSync(join(folder, "armarius.json"), JSON.stringify({ app: "Armarius", format: 1, id: randomUUID(), createdAt: "2026-01-01T00:00:00Z" }));
  const write = (id, card, lines) => {
    const dir = join(folder, card.authors[0], `${card.title} (${id})`);
    mkdirSync(dir, { recursive: true });
    const files = [];
    if (lines) {
      const text = `${lines.join("\n\n")}\n`;
      writeFileSync(join(dir, `${card.title}.txt`), text);
      files.push({ name: `${card.title}.txt`, format: "TXT", size: Buffer.byteLength(text) });
    }
    writeFileSync(join(dir, "book.json"), JSON.stringify({ format: 1, id, tags: [], ...card, files }, null, 2));
  };
  for (const { id, card, lines } of books) write(id, card, lines);
  // (the saga's are organized already: only their order in the whole is asked for)
  for (const book of saga.books) {
    write(book.id, { title: book.title, authors: [book.author], languages: ["eng"], series: { name: book.part, index: book.inPart }, published: String(book.year), organized: "2026-01-02T00:00:00Z" });
  }
}

/** The right cards, as `examples/organize_bench.rs` reads them. */
export function truthOf({ books, saga }) {
  return {
    books: Object.fromEntries(books.map(({ id, kind, truth }) => [id, { kind, ...truth }])),
    saga: { name: saga.name, places: Object.fromEntries(saga.books.map((book) => [book.id, book.place])) },
  };
}

// ---------------------------------------------------------------- The sources

const plain = (text) =>
  text
    .normalize("NFKD")
    .replace(/\p{M}/gu, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, " ")
    .trim();
const letters = (words) => words.replace(/[&<]|[^\x20-\x7e]/gu, (letter) => `&#${letter.codePointAt(0)};`);
const AT = "https://www.isfdb.org/cgi-bin";

/**
 * What the sources say of the set, for `sourcesStandIn`: given a host, a path and the address asked,
 * the answer (`{ html }` or `{ json }`), or nothing for what the set does not know.
 */
export function sourcesOf({ books, saga }) {
  const works = [];
  const series = new Map();
  const seriesNumber = (name, parent) => {
    if (!series.has(name)) series.set(name, { id: 700 + series.size, name, parent, works: [] });
    return series.get(name);
  };
  const add = (work, parent) => {
    const made = { ...work, id: 5000 + works.length };
    works.push(made);
    if (work.series) seriesNumber(work.series, parent).works.push(made);
  };
  for (const { known } of books) {
    if (!known.isfdb) continue;
    add(known.isfdb);
    // (the other books of its series: one that has a single book is none, for Armarius)
    const { series, author, number } = known.isfdb;
    if (series)
      for (const [at, word] of ["Road", "Winter", "Crown", "Letters", "Return"].entries())
        if (at + 1 !== number) add({ title: `${word} to ${series}`, author, date: `${1950 + at}-00-00`, series, number: at + 1 });
  }
  const whole = seriesNumber(saga.name);
  for (const book of saga.books) add({ title: book.title, author: book.author, date: `${book.year}-00-00`, series: book.part, number: book.inPart }, whole);
  const openLibrary = books.flatMap(({ known }) => known.ol ?? (known.isfdb ? { ...known.isfdb, year: Number(known.isfdb.date.slice(0, 4)) } : []));
  const catalogue = books.flatMap(({ known }) => known.bnf ?? []);

  return (host, path, url) => {
    const asked = decodeURIComponent(url.search.slice(1).replaceAll("+", " "));
    const get = (name) => url.searchParams.get(name) ?? "";
    if (host === "www.isfdb.org") {
      const [page] = path.split("/").slice(-1);
      if (page === "ea.cgi") {
        const by = works.filter((work) => plain(work.author) === plain(asked));
        return { html: by.length ? by.map((work) => `<a href="${AT}/title.cgi?${work.id}" dir="ltr">${letters(work.title)}</a>`).join("\n") : "<p>No such author</p>" };
      }
      if (page === "title.cgi") {
        const work = works.find((one) => String(one.id) === asked);
        return work && { html: titlePage(work, series.get(work.series)) };
      }
      const wanted = page === "pe.cgi" ? [...series.values()].find((one) => String(one.id) === asked) : null;
      return wanted ? { html: seriesPage(wanted, [...series.values()]) } : { html: "<p>No results found</p>" };
    }
    if (host === "armarius.app") {
      return isfdbFile(path, {
        // (the sub-series in the order they came out, not by their names: the bench ranks the books of a year by it)
        series: [...series.values()].map(({ id, name, parent }, at) => ({ id, name, parent: parent?.id, place: parent && at })),
        works: works.map(({ date, series: of, ...work }) => ({ ...work, year: Number(date.slice(0, 4)), series: series.get(of)?.id ?? null, number: work.number ?? null })),
      });
    }
    if (host === "openlibrary.org" && path === "/search.json") {
      const docs = openLibrary.filter((work) => plain(work.title) === plain(get("title")) && plain(work.author).endsWith(plain(get("author"))));
      return {
        json: {
          numFound: docs.length,
          docs: docs.map((work) => ({ key: "/works/OL1W", title: work.title, author_name: [work.author], first_publish_year: work.year, edition_count: 2, subject: ["Fiction", "Fantasy"] })),
        },
      };
    }
    if (host === "catalogue.bnf.fr") {
      const query = plain(get("query"));
      return { html: bnfPage(catalogue.filter((book) => query.includes(plain(book.title)) || query.includes(book.isbn))) };
    }
    if (host === "www.wikidata.org" && path === "/w/api.php") {
      return { json: { search: plain(get("search")) === plain(saga.name) ? [{ id: "Q900", label: saga.name, description: "series of novels" }] : [] } };
    }
    if (host === "query.wikidata.org") return { json: { results: { bindings: saga.books.flatMap((book, at) => (book.wikidata.missing ? [] : wikidataRow(saga, book, at))) } } };
    return undefined;
  };
}

/** A title's record, as ISFDB writes one. */
function titlePage({ title, author, date, number }, series) {
  const inSeries = series ? `<b>Series:</b> <a href="${AT}/pe.cgi?${series.id}">${letters(series.name)}</a><br>\n<b>Series Number:</b> ${number}<br>\n` : "";
  return `<div>Author Directory</div>\n<b>Title:</b> ${letters(title)}<br>\n<b>Author:</b> <a>${letters(author)}</a><br>\n<b>Date:</b> ${date}<br>\n<b>Type:</b> NOVEL<br>\n${inSeries}<b>Language:</b> English<br>\n`;
}

/** A series' page, as ISFDB writes one: its works, then its sub-series and theirs. */
function seriesPage(series, all) {
  const list = (one) => {
    const lines = one.works.map(
      (work) =>
        `<li>${work.number}\n <a class = "italic" href="${AT}/title.cgi?${work.id}" dir="ltr">${letters(work.title)}</a> (<b>${work.date.slice(0, 4)}</b>)\n <b>by</b>\n<a href="${AT}/ea.cgi?1" dir="ltr">${letters(work.author)}</a>\n`,
    );
    const parts = all.filter((part) => part.parent === one).map(list);
    return `<li> <a href="${AT}/pe.cgi?${one.id}" dir="ltr">${letters(one.name)}</a>\n<ul>\n${lines.join("")}${parts.join("")}</ul>\n`;
  };
  const above = series.parent ? `<b>Sub-series of:</b> <a href="${AT}/pe.cgi?${series.parent.id}" dir="ltr">${letters(series.parent.name)}</a>\n` : "";
  return `<html><head><title>Series: ${letters(series.name)}</title></head><body>\n<div class="ContentBox">\n${above}<ul>\n${list(series)}</ul>\n</div>\n<div id="bottom">\n</body></html>`;
}

function bnfPage(found) {
  const field = (tag, parts) =>
    `<mxc:datafield tag="${tag}" ind1=" " ind2=" ">${Object.entries(parts)
      .map(([code, text]) => `<mxc:subfield code="${code}">${String(text).replaceAll("&", "&amp;")}</mxc:subfield>`)
      .join("")}</mxc:datafield>`;
  const records = found.map(({ title, author, year, series, number, isbn: ours }, n) => {
    const [first, last] = author.split(" ");
    return `<srw:record><srw:recordData><mxc:record xmlns:mxc="info:lc/xmlns/marcxchange-v2" format="UNIMARC" id="ark:/12148/cb${n}" type="Bibliographic">
${field("010", { a: ours })}${field("100", { a: `19790112d${year}    m  y0frey50      ba` })}${field("101", { a: "fre" })}${field("200", { a: title, b: "Texte imprimé" })}${field("461", { t: `${series}.`, v: number })}${field("700", { a: last, b: first, 4: "070" })}
</mxc:record></srw:recordData></srw:record>`;
  });
  return `<?xml version="1.0" encoding="UTF-8"?><srw:searchRetrieveResponse xmlns:srw="http://www.loc.gov/zing/srw/"><srw:records>${records.join("\n")}</srw:records></srw:searchRetrieveResponse>`;
}

/** A work of the saga, as Wikidata's query service gives it. */
function wikidataRow({ name }, { title, author, year, published, wikidata }, at) {
  const entity = (id) => ({ value: `http://www.wikidata.org/entity/Q${id}` });
  const row = { root: entity(900), book: entity(5000 + at), bookLabel: { value: title }, authors: { value: author }, direct: entity(900), directLabel: { value: name } };
  if (wikidata.ordinal !== null) row.ordinal = { value: String(wikidata.ordinal) };
  return { ...row, published: { value: `${wikidata.day ? published : `${year}-01-01`}T00:00:00Z` } };
}
