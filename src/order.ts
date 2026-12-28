// The order of a saga (docs/CONNECTOR.md, decision 13): the lines of its list, each book at the
// place proposed or at the one the user typed, and what the sources' lists say of it.
//
// A list is compared by the order it puts the books in, never number against number: a list counts
// the works the library does not have, and one that numbers each sub-series starts again at 1. The
// books a list puts elsewhere are those to move, as few as can be, for the rest to follow each other
// as proposed: one book moved from the 3rd place to the 40th is one line, not thirty-seven.

import { choiceOf, seriesText, SAID_ONLY, type BookChoice, type Decision, type ListPlace, type Message, type OrderList, type OwnValues, type ReviewBatch, type SagaOrder } from "./sorting";
import type { TFunction } from "i18next";

/** What one list says of a book, beside the place it has here. */
export interface Said {
  list: OrderList;
  place: number | null;
  part: string | null;
  /**
   * "same": it follows the others as here; "elsewhere": it does not, and `after` is the book the
   * list has before it (null: none); "another": its numbers follow another order (the story's,
   * where this one is the publication's); "none": the list has it without a number.
   */
  says: "same" | "elsewhere" | "another" | "none";
  after: string | null;
}

export interface OrderLine {
  d: Decision;
  choice: BookChoice;
  /** The number it takes: the one typed by the user, else the one proposed. */
  place: number | null;
  /** The user typed the number, in place of `proposed`. */
  typed: boolean;
  proposed: number | null;
  /** Left out by the user, or no longer in the library: it is not written. */
  out: boolean;
  gone: boolean;
  /** The sub-series it is proposed in ("" for none), and the series it leaves for it, if any. */
  part: string;
  partBefore: string | null;
  /** Its place now: a number of this saga, or its place in another series, in words. */
  before: { place: number | null; other: string };
  said: Said[];
  /** The titles of the other books that take the same number. */
  beside: string[];
  /** The engine's other alerts. */
  alerts: Message[];
}

const sameName = (a: string | null | undefined, b: string) => !!a && a.localeCompare(b, undefined, { sensitivity: "base" }) === 0;

/** The place a book takes: what the user typed for it, else what is proposed. */
export function placeOf(order: SagaOrder, d: Decision, choice: BookChoice): Pick<OrderLine, "place" | "typed" | "proposed"> {
  const own = choice.own?.[order.field];
  const proposed = (order.field === "cycle" ? d.proposed.cycleIndex : d.proposed.seriesIndex) ?? null;
  return { place: own ? own.index : proposed, typed: !!own, proposed };
}

/** The choice with another number for the book, or with the one proposed when it is the same. */
export function choiceAt(order: SagaOrder, d: Decision, choice: BookChoice, place: number | null): BookChoice {
  const own: OwnValues = { ...choice.own };
  delete own[order.field];
  if (place !== placeOf(order, d, choice).proposed) own[order.field] = { name: d.proposed[order.field] ?? order.name, index: place };
  return { ...choice, own };
}

/**
 * Which of `values` stay where they are however the fewest are moved for none to go down: those in
 * every longest run that never goes down. Two neighbours the other way round: neither, since either
 * may be the one to move.
 */
function follows(values: number[]): boolean[] {
  // the longest run that ends at each value, and the one that starts there
  const upTo = values.map(() => 1);
  const from = values.map(() => 1);
  for (let i = 0; i < values.length; i++) for (let j = 0; j < i; j++) if (values[j] <= values[i]) upTo[i] = Math.max(upTo[i], upTo[j] + 1);
  for (let i = values.length - 1; i >= 0; i--) for (let j = i + 1; j < values.length; j++) if (values[j] >= values[i]) from[i] = Math.max(from[i], from[j] + 1);
  const longest = Math.max(0, ...upTo);
  // (in one of them; and in all of them when no other can hold its rank)
  const rank = upTo.map((n, i) => (n + from[i] - 1 === longest ? n : 0));
  return rank.map((n) => n > 0 && rank.filter((other) => other === n).length === 1);
}

/** An order of publication and the story's own are two orders: neither says the other is wrong. */
const comparable = (order: SagaOrder, list: OrderList) => list.numbers === "listed" || order.numbers === "listed" || list.numbers === order.numbers;

const byPlace = (a: number | null, b: number | null) => (a === b ? 0 : a === null ? 1 : b === null ? -1 : a - b);

/** The lines of the list, in the order the numbers give (those without one last). */
export function orderLines(t: TFunction, batch: ReviewBatch, order: SagaOrder): OrderLine[] {
  const lines = batch.batch.books.map((d): OrderLine => {
    const choice = choiceOf(batch, d.id);
    const gone = !!batch.inLibrary && batch.inLibrary[String(d.id)] === undefined;
    const c = d.current;
    const inSeries = order.field === "series";
    const before = sameName(c.cycle, order.name)
      ? { place: c.cycleIndex ?? null, other: "" }
      : sameName(c.series, order.name)
        ? { place: c.seriesIndex, other: "" }
        : { place: null, other: inSeries ? seriesText(t, c.series, c.seriesIndex) : seriesText(t, c.cycle, c.cycleIndex) };
    const part = inSeries ? "" : seriesText(t, d.proposed.series, d.proposed.seriesIndex);
    // (the saga itself as its series: its number there is the place it had, said as such)
    const was = inSeries || sameName(c.series, order.name) ? "" : seriesText(t, c.series, c.series ? c.seriesIndex : null);
    return {
      d,
      choice,
      ...placeOf(order, d, choice),
      gone,
      out: gone || choice.status === "skipped",
      part,
      partBefore: was === part || !was ? null : was,
      before,
      said: [],
      beside: [],
      alerts: d.flags.filter((f) => f.code !== "aiPlacement" && !SAID_ONLY.includes(f.code)),
    };
  });
  lines.sort((a, b) => byPlace(a.place, b.place));

  // (a book left out has no place here: it says nothing of the others, and nothing is said of it)
  const kept = lines.filter((line) => !line.out);
  for (const line of kept) if (line.place !== null) line.beside = kept.filter((other) => other !== line && other.place === line.place).map((other) => other.d.proposed.title);

  for (const list of order.lists) {
    const of = (d: Decision): ListPlace[] => (d.places ?? []).filter((p) => p.source === list.source && p.name === list.name);
    const groups = new Map<string, { line: OrderLine; place: number; said: Said }[]>();
    for (const line of kept)
      for (const { place, part } of of(line.d)) {
        const said: Said = { list, place, part: part ?? null, says: "none", after: null };
        line.said.push(said);
        if (place === null || list.numbers === "none") continue;
        said.says = "another";
        if (!comparable(order, list)) continue;
        const group = groups.get(part ?? "") ?? [];
        group.push({ line, place, said });
        groups.set(part ?? "", group);
      }
    for (const group of groups.values()) {
      // (two books of one place here are in no order: the list's own is taken for them)
      group.sort((a, b) => byPlace(a.line.place, b.line.place) || a.place - b.place);
      const follow = follows(group.map((g) => g.place));
      group.forEach((g, i) => {
        g.said.says = follow[i] ? "same" : "elsewhere";
        if (follow[i]) return;
        const sooner = group.filter((o) => o !== g && o.place < g.place).sort((a, b) => b.place - a.place);
        g.said.after = sooner[0]?.line.d.proposed.title ?? null;
      });
    }
  }
  return lines;
}

/** How many of the lists that can be compared put the book here, and how many elsewhere. */
export function agreement(line: OrderLine): { same: number; elsewhere: number } {
  const count = (says: Said["says"]) => line.said.filter((s) => s.says === says).length;
  return { same: count("same"), elsewhere: count("elsewhere") };
}

/** A line to look at: a list puts the book elsewhere, or the engine has a doubt of its own. */
export const isToLookAt = (line: OrderLine): boolean => agreement(line).elsewhere > 0 || line.alerts.length > 0;
