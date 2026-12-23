// Development-only (see devMock.ts): an assistant's words, made up, so that the review screen and
// the rules of "My library" can be looked at in a plain browser. The rules are always there to
// change; ?assistant in the address: an assistant spoke of the batch's first books and proposed two
// rules; ?assistant=speaks: it also speaks again of the first book, eight seconds after the batch
// is opened.

import type { Decision, Message, ReviewBatch } from "./sorting";
import type { OrganizeRules, RuleWaiting } from "./types";

const word = (reason: string): Message => ({ code: "assistant", params: { reason } });
const LONG =
  "The title page of the file names this author, and the copyright page gives the first edition under the same name. The three editions the sources found under the other name are reprints of 1998, 2004 and 2011, whose covers carry a pen name that the publisher dropped later; the card follows the first edition, as the other books of this author in the library do.";

/** What it says of the first books, each a case of its own: a value of its own, one a source found
 * too, a number alone, alerts set aside, and one it leaves in doubt. */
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
];

export function assistantStandIn(asked: string | null) {
  let rules: OrganizeRules = { seriesAliases: { "Salt Road Chronicles": "The Salt Roads", "Les Routes du sel": "The Salt Roads" }, tagsProtected: ["To keep", "Holidays"] };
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
    /** The batch with the assistant's words in it, put there once. */
    speak(batch: ReviewBatch | null) {
      if (asked === null || !batch || spoken.has(batch)) return;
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
