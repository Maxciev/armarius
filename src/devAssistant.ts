// Development-only (see devMock.ts): an assistant's words, made up, so that the review screen and
// the rules of "My library" can be looked at in a plain browser. The rules are always there to
// change; ?assistant in the address: an assistant spoke of the batch's first books and proposed two
// rules; ?assistant=speaks: it also speaks again of the first book, eight seconds after the batch
// is opened; ?assistant=order: the batch is the order of a saga, of the library's first 80 books.

import type { Decision, ListPlace, Message, ReviewBatch } from "./sorting";
import type { Book, OrganizeRules, RuleWaiting } from "./types";

const word = (reason: string): Message => ({ code: "assistant", params: { reason } });
const LONG =
  "The title page of the file names this author, and the copyright page gives the first edition under the same name. The three editions the sources found under the other name are reprints of 1998, 2004 and 2011, whose covers carry a pen name that the publisher dropped later; the card follows the first edition, as the other books of this author in the library do.";

/** What it says of the first books, each a case of its own: a value of its own, one a source found
 * too, a number alone, alerts set aside, one it leaves in doubt, and tags, which are the book's
 * whole list, a summary and an ISBN that are another book's. */
const SPOKEN: ((d: Decision) => void)[] = [
  (d) => {
    Object.assign(d.proposed, { series: "The Salt Roads", seriesIndex: 4 });
    d.sources.series = [word("The back cover says “the fourth book of the Salt Roads”."), word("The publisher’s list gives the same number.")];
    d.sources.title = [{ code: "isfdb" }, word("The file’s first page has the title written this way.")];
    d.flags = [{ code: "aiPlacement", params: { note: "The fourth of seven, by the publisher’s own list.", dropped: ["hcRank", "hcDateDiffers", "noGenre"] } }];
  },
  (d) => {
    d.proposed.authors = ["Ines Corbeau"];
    d.sources.authors = [word(LONG)];
    d.flags = [{ code: "aiPlacement", params: { note: LONG } }];
  },
  (d) => {
    d.proposed.cycle = "The Northern Estuary";
    d.proposed.cycleIndex = 2;
    d.sources.cycle = [{ code: "isfdb" }];
    d.sources.cycleIndex = [word("It is set between the first book and the third.")];
    d.flags = [{ code: "hcDateDiffers", params: { year: "1990", hcYear: "1991" } }, { code: "omnibus" }, { code: "aiPlacement", params: { note: "It is set between the first book and the third." } }];
  },
  (d) => {
    // two tags added, one taken away, and the one never replaced kept
    d.current.tags = ["Fantasy", "To keep"];
    d.proposed.tags = ["Science Fiction", "Space Opera", "To keep"];
    d.tagsReplace = true;
    d.sources.tags = [word("The publisher files the whole series under science fiction.")];
    d.flags = [{ code: "aiPlacement", params: { note: "The publisher files the whole series under science fiction." } }];
  },
  (d) => {
    d.current.commentsLen = 640;
    Object.assign(d.proposed, { commentsHtml: null, summaryRemoved: true, identifiersRemoved: { isbn: "9780306406157" } });
    d.sources.comments = [word("It tells of a whaler in the southern ice: this book has no ship. No source has a summary of it.")];
    d.sources.identifiers = [word("The number is that of a treatise on whaling; the copyright page gives none.")];
    d.flags = [{ code: "noSummary" }, { code: "aiPlacement", params: { note: "The summary and the ISBN are another book’s." } }];
  },
];

const SAGA = "The Chronicle of the Tides";
const PARTS = ["The First Tide", "The Harbour Wars", "The Long Ebb"];

/**
 * An order for eighty books: three sub-series of a saga of 120 works, a list that numbers each
 * sub-series by itself, one that numbers the whole and differs in six places, one of the story's
 * own order, and one that numbers nothing.
 */
function orderOf(books: Book[]): ReviewBatch {
  const saga = books.slice(0, 80);
  const perPart = Math.ceil(saga.length / PARTS.length);
  // (the places in the saga, a third of its works not being in the library)
  const at = (n: number) => n + 1 + Math.floor(n / 2);
  const moved: Record<number, number> = { 6: 41, 19: 3, 33: 70, 47: 52, 48: 12, 71: 90 };
  const decisions = saga.map((b, n): Decision => {
    const part = Math.floor(n / perPart);
    const inPart = (n % perPart) + 1;
    const lone = n === 25;
    const places: ListPlace[] = lone
      ? []
      : [
          { source: "isfdb", name: SAGA, place: inPart, part: PARTS[part] },
          { source: "hardcover", name: SAGA, place: moved[n] ?? at(n) },
          ...(n % 4 === 0 ? [{ source: "hardcover", name: `${SAGA} (chronological)`, place: ((n * 7) % 80) + 1 }] : []),
          ...(n % 3 ? [{ source: "wikidata", name: SAGA, place: null }] : []),
        ];
    const reason = moved[n]
      ? "The publisher’s own list and the afterword of the twelfth book both put it here. Hardcover follows the date of the paperback, three years later."
      : lone
        ? "No source lists it: its first page calls it “a tale between the two harbours”."
        : "Its date of first publication, on which the two lists agree.";
    const why = [word(reason)];
    return {
      id: b.id,
      path: b.path,
      current: {
        title: b.title,
        authors: b.authors,
        series: n % 5 === 1 ? null : n % 5 === 2 ? "Tides" : PARTS[part],
        seriesIndex: n % 5 === 1 ? null : inPart,
        cycle: n % 3 === 0 ? SAGA : null,
        cycleIndex: n % 3 === 0 ? (n % 2 ? at(n) : n + 1) : null,
        pubdate: b.pubdate,
        commentsLen: 0,
        cover: null,
        formats: b.formats,
        tags: b.tags,
        languages: b.languages,
      },
      tagsReplace: false,
      kind: null,
      wookieepedia: null,
      wookLinks: [],
      proposed: { title: b.title, authors: b.authors, series: PARTS[part], seriesIndex: inPart, cycle: SAGA, cycleIndex: at(n), pubdate: b.pubdate, commentsHtml: null, languages: b.languages },
      sources: { cycle: why, cycleIndex: why, series: why, seriesIndex: why },
      flags: [{ code: "aiPlacement", params: { note: reason } }],
      notes: [],
      covers: [],
      coverRecommended: null,
      titleQuestion: null,
      places,
    };
  });
  return {
    id: "order-1",
    name: SAGA,
    source: "app",
    openedAt: 0,
    libraryIds: true,
    kind: "order",
    order: {
      name: SAGA,
      field: "cycle",
      numbers: "published",
      read: ["ISFDB, Hardcover, Wikidata", "The publisher’s own order of reading: https://books.example/tides/reading-order", "The afterword of “The Winter Ferry”"],
      lists: [
        { source: "isfdb", name: SAGA, numbers: "published", works: 120 },
        { source: "hardcover", name: SAGA, numbers: "listed", works: 96 },
        { source: "hardcover", name: `${SAGA} (chronological)`, numbers: "story", works: 31 },
        { source: "wikidata", name: SAGA, numbers: "none", works: 118 },
      ],
    },
    batch: { minCoverHeight: 0, cycleColumn: null, books: decisions },
    choices: {},
  };
}

export function assistantStandIn(asked: string | null) {
  let rules: OrganizeRules = { seriesAliases: { "Salt Road Chronicles": "The Salt Roads", "Les Routes du sel": "The Salt Roads" }, tagsProtected: ["To keep", "Holidays"] };
  if (asked !== null) rules.sagas = { "The Northern Estuary": { numbers: "story", read: ["ISFDB"] } };
  let waiting: RuleWaiting[] =
    asked === null
      ? []
      : [
          { id: "w1", rule: { kind: "seriesAlias", from: "Northern Estuary Cycle", to: "The Northern Estuary" }, reason: "Two sources list the same six books under both names." },
          { id: "w2", rule: { kind: "tagProtected", tag: "Signed" }, reason: "" },
        ];
  // (the page asks twice at its first drawing, and the batch is read twice: each has the words)
  const spoken = new WeakSet<ReviewBatch>();
  return {
    /** The order it proposes, of these books; null when it proposes none. */
    order: (books: Book[]) => (asked === "order" ? orderOf(books) : null),
    /** The order written: the saga is among the rules (`sort_apply`). */
    keepOrder(batch: ReviewBatch | null) {
      const order = batch?.order;
      if (order) rules = { ...rules, sagas: { ...rules.sagas, [order.name]: { numbers: order.numbers, read: order.read } } };
    },
    /** The batch with the assistant's words in it, put there once. */
    speak(batch: ReviewBatch | null) {
      if (asked === null || !batch || batch.order || spoken.has(batch)) return;
      spoken.add(batch);
      SPOKEN.forEach((say, n) => {
        const book = batch.batch.books[n];
        if (book) say(book);
      });
    },
    /** It speaks of the first book again; its number, or null when it is not to. */
    speakAgain(batch: ReviewBatch | null): number | null {
      const book = batch?.batch.books[0];
      if (asked !== "speaks" || !batch || !book || batch.revisions) return null;
      Object.assign(book.proposed, { seriesIndex: 5 });
      book.sources.series = [word("The list was wrong by one: a novella stands between the third and this one.")];
      batch.revisions = { [String(book.id)]: 1 };
      return book.id;
    },
    answers: (cmd: string) => cmd.startsWith("rules_"),
    answer(cmd: string, args?: Record<string, unknown>): unknown {
      if (cmd === "rules_waiting") return [...waiting];
      if (cmd === "rules_set") rules = structuredClone(args?.rules) as OrganizeRules;
      if (cmd === "rules_settle") {
        const settled = waiting.find((w) => w.id === args?.id);
        if (!settled) throw { code: "notFound", detail: String(args?.id) };
        waiting = waiting.filter((w) => w !== settled);
        if (args?.keep && settled.rule.kind === "seriesAlias") rules = { ...rules, seriesAliases: { ...rules.seriesAliases, [settled.rule.from]: settled.rule.to } };
        else if (args?.keep && settled.rule.kind === "tagProtected") rules = { ...rules, tagsProtected: [...rules.tagsProtected, settled.rule.tag] };
      }
      return structuredClone(rules);
    },
  };
}
