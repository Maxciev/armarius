import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Book } from "./types";
import {
  NO_READER,
  SearchLine,
  TYPING_WAIT,
  asking,
  asksIndexOnly,
  facetsLocally,
  filterCount,
  findLocally,
  pieces,
  sameSearch,
  shelfToUpdate,
  staysWithShelf,
  tidy,
  toggled,
  type Shelf,
} from "./finding";

let next = 1;
function book(title: string, more: Partial<Book> = {}): Book {
  return {
    id: next++,
    title,
    sort: title,
    authors: ["Terry Pratchett"],
    authorSort: "Pratchett, Terry",
    series: null,
    seriesIndex: 1,
    customSeries: [],
    tags: [],
    languages: ["eng"],
    formats: ["EPUB"],
    pubdate: null,
    added: null,
    rating: null,
    hasCover: true,
    hasComments: false,
    path: "",
    uuid: null,
    ...more,
  };
}

const NOW = Date.parse("2026-12-02T12:00:00Z");
const mort = book("Mort", { series: "Discworld", tags: ["Fantasy", "Humour"], pubdate: "1987-11-12", rating: 10, read: "read", organized: true, added: "2026-11-30T10:00:00Z" });
const dispossessed = book("Les Dépossédés", {
  authors: ["Ursula K. Le Guin"],
  tags: ["Science Fiction"],
  languages: ["fra"],
  pubdate: "1974-05-01",
  rating: 8,
  read: "reading",
  added: "2026-06-01T10:00:00Z",
});
const hobbit = book("The Hobbit", { authors: ["J.R.R. Tolkien"], tags: ["Fantasy"], formats: ["EPUB", "PDF"], pubdate: "1937-09-21", added: "2025-01-01T10:00:00Z" });
const heart = book("Le Cœur cousu", { authors: ["Carole Martinez"], languages: [], pubdate: "2007-02-01", rating: 6 });
const books = [mort, dispossessed, hobbit, heart];
const titles = (query: string, filters = {}, readers: Parameters<typeof findLocally>[3] = []) => findLocally(books, query, filters, readers, NOW).map((id) => books.find((b) => b.id === id)!.title);

describe("what is typed", () => {
  it("is cut in words, words kept together, fields and words left out", () => {
    expect(pieces('le guin tag:"science fiction" -vampire rating:4+')).toEqual([
      { negate: false, field: null, value: "le", together: false },
      { negate: false, field: null, value: "guin", together: false },
      { negate: false, field: "tag", value: "science fiction", together: true },
      { negate: true, field: null, value: "vampire", together: false },
      { negate: false, field: "rating", value: "4+", together: false },
    ]);
    expect(pieces("«le guin» -author:tolkien")).toEqual([
      { negate: false, field: null, value: "le guin", together: true },
      { negate: true, field: "author", value: "tolkien", together: false },
    ]);
    expect(pieces("   ")).toEqual([]);
  });
});

describe("the plain search, without the index", () => {
  it("finds words wherever they are, without accents or capitals", () => {
    expect(titles("depossedes")).toEqual(["Les Dépossédés"]);
    expect(titles("pratchett disc")).toEqual(["Mort"]);
    expect(titles("coeur")).toEqual(["Le Cœur cousu"]);
    expect(titles("fantasy")).toEqual(["Mort", "The Hobbit"]);
    expect(titles("pdf")).toEqual(["The Hobbit"]);
    expect(titles("fantasy -tolkien")).toEqual(["Mort"]);
    expect(titles("nothing")).toEqual([]);
  });

  it("finds a name typed joined or apart, as the index does", () => {
    const lavinia = book("Lavinia", { authors: ["Ursula K. LeGuin"], series: "Dragon Lance" });
    const all = [...books, lavinia];
    const found = (query: string) => findLocally(all, query, {}, [], NOW).map((id) => all.find((b) => b.id === id)!.title);
    for (const query of ["leguin", "le guin", "LeGuin", "k leguin", "Le-Guin", "author:leguin", "author:le-guin"]) expect(found(query), query).toEqual(["Les Dépossédés", "Lavinia"]);
    expect(found('"le guin"')).toEqual(["Les Dépossédés"]);
    expect(found("dragonlance")).toEqual(["Lavinia"]);
    expect(found("series:dragonlance")).toEqual(["Lavinia"]);
    expect(found("jrr")).toEqual(["The Hobbit"]);
    expect(found("-leguin")).toEqual(["Mort", "The Hobbit", "Le Cœur cousu"]);
  });

  it("finds by field", () => {
    expect(titles("tag:fantasy")).toEqual(["Mort", "The Hobbit"]);
    expect(titles("-tag:fantasy")).toEqual(["Les Dépossédés", "Le Cœur cousu"]);
    expect(titles('author:"le guin"')).toEqual(["Les Dépossédés"]);
    expect(titles("series:disc")).toEqual(["Mort"]);
    expect(titles("format:pdf")).toEqual(["The Hobbit"]);
    expect(titles("lang:fr")).toEqual(["Les Dépossédés"]);
    expect(titles("lang:none")).toEqual(["Le Cœur cousu"]);
    expect(titles("rating:4+")).toEqual(["Mort", "Les Dépossédés"]);
    expect(titles("rating:3")).toEqual(["Le Cœur cousu"]);
    expect(titles("rating:none")).toEqual(["The Hobbit"]);
    expect(titles("read:yes")).toEqual(["Mort"]);
    expect(titles("read:reading")).toEqual(["Les Dépossédés"]);
    expect(titles("read:no")).toEqual(["Les Dépossédés", "The Hobbit", "Le Cœur cousu"]);
    expect(titles("year:1970..1990")).toEqual(["Mort", "Les Dépossédés"]);
    expect(titles("year:<1950")).toEqual(["The Hobbit"]);
    expect(titles("organized:yes")).toEqual(["Mort"]);
    // a field that is not one is words like the others
    expect(titles("mort:x")).toEqual([]);
  });

  it("adds the filters up", () => {
    expect(titles("", { tags: ["Fantasy"] })).toEqual(["Mort", "The Hobbit"]);
    expect(titles("", { tags: ["Fantasy", "Humour"] })).toEqual(["Mort"]);
    expect(titles("", { tags: ["Fantasy"], formats: ["PDF"] })).toEqual(["The Hobbit"]);
    expect(titles("", { read: "unread", rating: 3 })).toEqual(["Les Dépossédés", "Le Cœur cousu"]);
    expect(titles("", { rating: 0 })).toEqual(["The Hobbit"]);
    expect(titles("", { languages: ["fr", "und"] })).toEqual(["Les Dépossédés", "Le Cœur cousu"]);
    expect(titles("", { yearFrom: 1970, yearTo: 1990 })).toEqual(["Mort", "Les Dépossédés"]);
    expect(titles("", { addedDays: 7 })).toEqual(["Mort"]);
    expect(titles("", { organized: false })).toEqual(["Les Dépossédés", "The Hobbit", "Le Cœur cousu"]);
    expect(titles("hobbit", { tags: ["Humour"] })).toEqual([]);
  });

  it("finds a word anywhere in a name, as the search did before the index", () => {
    expect(titles("olkien")).toEqual(["The Hobbit"]);
    expect(titles("ossed")).toEqual(["Les Dépossédés"]);
    expect(titles("author:guin")).toEqual(["Les Dépossédés"]);
    // words kept together are found together
    expect(titles("guin le")).toEqual(["Les Dépossédés"]);
    expect(titles('"guin le"')).toEqual([]);
    expect(titles('"le guin"')).toEqual(["Les Dépossédés"]);
  });

  it("answers what a book's line can say, and finds nothing for what only the index knows", () => {
    // the publisher filter is not left out: no book is known to be from that publisher
    expect(titles("", { publishers: ["Gollancz"] })).toEqual([]);
    expect(titles("mort", { publishers: ["Gollancz"] })).toEqual([]);
    expect(titles("publisher:gollancz")).toEqual([]);
    expect(titles("isbn:9780552131063")).toEqual([]);
    expect(titles("summary:death")).toEqual([]);
    // and the page says why
    expect(asksIndexOnly("", { publishers: ["Gollancz"] })).toBe(true);
    expect(asksIndexOnly("mort isbn:978", {})).toBe(true);
    expect(asksIndexOnly("mort tag:fantasy", { publishers: [] })).toBe(false);
    // "added:", which the line does say
    expect(titles("added:7d")).toEqual(["Mort"]);
    expect(titles("added:2026-06")).toEqual(["Les Dépossédés"]);
    expect(titles("added:2025")).toEqual(["The Hobbit"]);
  });

  it("knows what is on which e-reader", () => {
    const readers = [
      { key: "kobo", name: "Kobo", profile: "kobo", seenAt: "", books: [mort.id, hobbit.id] },
      { key: "kindle", name: "Kindle", profile: "kindle", seenAt: "", books: [hobbit.id] },
    ];
    expect(titles("", { reader: "kobo" }, readers)).toEqual(["Mort", "The Hobbit"]);
    expect(titles("", { reader: "kindle" }, readers)).toEqual(["The Hobbit"]);
    expect(titles("", { reader: NO_READER }, readers)).toEqual(["Les Dépossédés", "Le Cœur cousu"]);
  });
});

describe("the filters", () => {
  it("are counted without what is not set", () => {
    expect(tidy({ tags: [], read: undefined, rating: 0, yearFrom: Number.NaN })).toEqual({ rating: 0 });
    expect(filterCount({})).toBe(0);
    expect(filterCount({ tags: ["a", "b"], yearFrom: 1990, yearTo: 1999, organized: false })).toBe(3);
    expect(asking("  ", {})).toBe(false);
    expect(asking("", { rating: 0 })).toBe(true);
    expect(toggled(["a"], "b")).toEqual(["a", "b"]);
    expect(toggled(["a", "b"], "a")).toEqual(["b"]);
  });

  it("make the same search whatever their order", () => {
    expect(sameSearch({ query: " mort ", filters: { tags: ["a"], read: "read" } }, { query: "mort", filters: { read: "read", tags: ["a"], formats: [] } })).toBe(true);
    expect(sameSearch({ query: "mort", filters: {} }, { query: "mort", filters: { rating: 0 } })).toBe(false);
  });

  it("go by what the library holds", () => {
    const facets = facetsLocally(books);
    expect(facets.books).toBe(4);
    expect(facets.tags[0]).toEqual({ value: "Fantasy", books: 2 });
    expect(facets.formats).toEqual([
      { value: "EPUB", books: 4 },
      { value: "PDF", books: 1 },
    ]);
    expect([facets.yearFrom, facets.yearTo, facets.rated, facets.read, facets.reading, facets.organized]).toEqual([1937, 2007, 3, 1, 1, 1]);
  });
});

describe("the smart shelf a search came from", () => {
  const shelf: Shelf = { id: "s1", name: "Fantasy", search: { query: "tag:fantasy", filters: {} }, pinned: true, books: [], created: "" };

  it("is offered an update once its search was changed, not before", () => {
    expect(shelfToUpdate(shelf, { query: "tag:fantasy", filters: {} })).toBeNull();
    expect(shelfToUpdate(shelf, { query: "tag:fantasy", filters: { read: "unread" } })).toBe(shelf);
    expect(shelfToUpdate(null, { query: "mort", filters: {} })).toBeNull();
    expect(shelfToUpdate(shelf, null)).toBeNull();
  });

  it("is the search's no more once the search is emptied or the library left", () => {
    expect(staysWithShelf("library", "tag:fantasy dragon", {})).toBe(true);
    expect(staysWithShelf("library", "", { read: "unread" })).toBe(true);
    expect(staysWithShelf("library", "  ", {})).toBe(false);
    expect(staysWithShelf("series", "tag:fantasy", {})).toBe(false);
    expect(staysWithShelf("userShelf", "tag:fantasy", {})).toBe(false);
  });
});

describe("the questions put to the index", () => {
  /** A question whose answer comes when the test says. */
  function index() {
    const asked: { args: string; answer: (ids: number[]) => void; fail: (e: unknown) => void }[] = [];
    const ask = (args: string) =>
      new Promise<number[]>((answer, fail) => {
        asked.push({ args, answer, fail });
      });
    const shown: [string, number[]][] = [];
    const line = new SearchLine<string, number[]>(
      ask,
      (key, ids) => shown.push([key, ids]),
      () => {},
    );
    return { asked, shown, line };
  }
  const settle = () => vi.advanceTimersByTimeAsync(0);

  beforeEach(() => {
    vi.useFakeTimers();
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it("asks the first key at once, then waits for the keys to stop and asks once", async () => {
    const { asked, line } = index();
    line.want("d", "d", true);
    // (session 43: the first letter waited 200 ms, at every size of library)
    expect(asked.map((q) => q.args)).toEqual(["d"]);
    for (const word of ["dr", "dra", "drag", "drago", "dragon"]) {
      await vi.advanceTimersByTimeAsync(TYPING_WAIT / 2);
      line.want(word, word, true);
    }
    asked[0].answer([1]);
    await settle();
    expect(asked.map((q) => q.args)).toEqual(["d"]);
    await vi.advanceTimersByTimeAsync(TYPING_WAIT);
    expect(asked.map((q) => q.args)).toEqual(["d", "dragon"]);
  });

  it("asks at once the first key of words, whatever was asked before", async () => {
    const { asked, line } = index();
    // (each answer in 30 ms: a key after words waits as long)
    const answerLast = async () => {
      await vi.advanceTimersByTimeAsync(30);
      asked[asked.length - 1].answer([]);
      await settle();
    };
    // the list with no words, then a letter typed into the box
    line.want("", "", false, false);
    await answerLast();
    line.want("x", "x", true);
    expect(asked.map((q) => q.args)).toEqual(["", "x"]);
    await answerLast();
    // a key after words waits
    line.want("xy", "xy", true);
    expect(asked).toHaveLength(2);
    expect(line.wait).toBe(30);
    await vi.advanceTimersByTimeAsync(line.wait);
    expect(asked.map((q) => q.args)).toEqual(["", "x", "xy"]);
    await answerLast();
    // the box emptied with a key (waits, as any key after words), then typed into again: the
    // letter replaces what waits, at once
    line.want("", "", true, false);
    await vi.advanceTimersByTimeAsync(10);
    line.want("z", "z", true);
    expect(asked.map((q) => q.args)).toEqual(["", "x", "xy", "z"]);
    await answerLast();
    // after nothing was asked any more (no library), the next letter is a first one too
    line.clear();
    line.want("w", "w", true);
    expect(asked.map((q) => q.args)).toEqual(["", "x", "xy", "z", "w"]);
  });

  it("asks a key typed while the first is out once that one is answered, and only the newest", async () => {
    const { asked, shown, line } = index();
    line.want("d", "d", true);
    await vi.advanceTimersByTimeAsync(10);
    line.want("dr", "dr", true);
    line.want("dra", "dra", true);
    // (no answer yet: the wait is the longest)
    await vi.advanceTimersByTimeAsync(TYPING_WAIT);
    expect(asked.map((q) => q.args)).toEqual(["d"]);
    asked[0].answer([1]);
    await settle();
    expect(asked.map((q) => q.args)).toEqual(["d", "dra"]);
    asked[1].answer([3]);
    await settle();
    expect(shown).toEqual([["dra", [3]]]);
  });

  it("asks a filter at once, without waiting", () => {
    const { asked, line } = index();
    line.want("read", "read", false);
    expect(asked.map((q) => q.args)).toEqual(["read"]);
  });

  it("has one question out at a time, and asks what is wanted once it is answered", async () => {
    const { asked, shown, line } = index();
    line.want("dr", "dr", false);
    line.want("dragon", "dragon", false);
    line.want("dragons", "dragons", false);
    expect(asked.map((q) => q.args)).toEqual(["dr"]);
    asked[0].answer([1, 2, 3]);
    await settle();
    // ("dr" is not what is wanted any more: not shown; "dragon" was never asked)
    expect(shown).toEqual([]);
    expect(asked.map((q) => q.args)).toEqual(["dr", "dragons"]);
    asked[1].answer([2]);
    await settle();
    expect(shown).toEqual([["dragons", [2]]]);
    expect(line.awaiting).toBe(false);
  });

  it("shows an answer to the same question asked again meanwhile, then the last (session N3)", async () => {
    const { asked, shown, line } = index();
    // (the books change faster than an answer comes: the same question, asked again each time)
    line.want("all", "all", false);
    line.want("all", "all", false);
    line.want("all", "all", false);
    asked[0].answer([1]);
    await settle();
    expect(shown).toEqual([["all", [1]]]);
    expect(line.awaiting).toBe(true);
    line.want("all", "all", false);
    asked[1].answer([1, 2]);
    await settle();
    expect(shown).toEqual([
      ["all", [1]],
      ["all", [1, 2]],
    ]);
    asked[2].answer([1, 2, 3]);
    await settle();
    expect(shown[shown.length - 1]).toEqual(["all", [1, 2, 3]]);
    expect(line.awaiting).toBe(false);
  });

  it("never lets a late answer replace a newer one", async () => {
    const { asked, shown, line } = index();
    line.want("a", "a", false);
    asked[0].answer([1]);
    await settle();
    line.want("b", "b", false);
    asked[1].answer([2]);
    await settle();
    // an answer to a question already settled, or to nothing asked now, is dropped
    asked[0].answer([9]);
    line.want("c", "c", false);
    line.clear();
    asked[2].answer([3]);
    await settle();
    expect(shown).toEqual([
      ["a", [1]],
      ["b", [2]],
    ]);
  });

  /** Types a word at `pace` ms a key, each answer coming `takes` ms after its question. */
  async function type(word: string, pace: number, takes: number) {
    const { asked, shown, line } = index();
    const answer = async (ids: number[]) => {
      await vi.advanceTimersByTimeAsync(takes);
      asked[asked.length - 1].answer(ids);
      await settle();
    };
    // a first search, whose answer says how long they take
    line.want("first", "first", false);
    await answer([0]);
    const before = asked.length;
    let answered = before;
    /** Lets `ms` go by, each question asked meanwhile answered `takes` ms later. */
    const pass = async (ms: number) => {
      for (let n = 0; n < ms; n++) {
        await vi.advanceTimersByTimeAsync(1);
        if (asked.length > answered) {
          const question = asked[answered++];
          setTimeout(() => question.answer([answered]), takes);
        }
      }
    };
    for (let n = 1; n <= word.length; n++) {
      line.want(word.slice(0, n), word.slice(0, n), true);
      await pass(pace);
    }
    await pass(TYPING_WAIT + 4 * takes);
    return { asked: asked.slice(before).map((q) => q.args), shown, line };
  }

  it("waits before the first answer as long as it can", () => {
    const { line } = index();
    expect(line.wait).toBe(TYPING_WAIT);
  });

  it("asks each key nearly at once when the answers come fast", async () => {
    const { asked, shown, line } = await type("dragon", 120, 4);
    expect(line.wait).toBeLessThanOrEqual(10);
    // every key asked, and the list follows each one
    expect(asked).toEqual(["d", "dr", "dra", "drag", "drago", "dragon"]);
    expect(shown[shown.length - 1]?.[0]).toBe("dragon");
  });

  it("waits again when the answers are slow, never longer than before", async () => {
    const { asked, shown, line } = await type("stischung", 120, 300);
    expect(line.wait).toBe(TYPING_WAIT);
    // a word of nine letters is one search
    expect(asked).toEqual(["stischung"]);
    expect(shown[shown.length - 1]?.[0]).toBe("stischung");
  });

  it("follows the answers: a slow one counts at once, a quick one by halves", async () => {
    const { asked, line } = index();
    const answerIn = async (ms: number) => {
      line.want("q", "q", false);
      await vi.advanceTimersByTimeAsync(ms);
      asked[asked.length - 1].answer([]);
      await settle();
    };
    // (a key waits as long as an answer takes: session 43 timed twice that in the window, slower)
    await answerIn(5);
    expect(line.wait).toBe(5);
    await answerIn(80);
    expect(line.wait).toBe(80);
    await answerIn(400);
    expect(line.wait).toBe(TYPING_WAIT);
    await answerIn(4);
    // (400 + 4) / 2: still slow
    expect(line.wait).toBe(TYPING_WAIT);
    await answerIn(4);
    await answerIn(4);
    await answerIn(4);
    // 202, 103, 53.5, 28.75: the keys are asked sooner again
    expect(line.wait).toBe(29);
  });

  it("does not count the answers it is told say nothing of words", async () => {
    // (session 25: the list with no words, answered at once, had every key of the next words asked)
    const { asked, line } = index();
    line.want("", "", false, false);
    await vi.advanceTimersByTimeAsync(0);
    asked[0].answer([]);
    await settle();
    expect(line.wait).toBe(TYPING_WAIT);
  });

  it("keeps the answers in order when the keys are asked at once", async () => {
    const { asked, shown, line } = index();
    line.want("first", "first", false);
    await vi.advanceTimersByTimeAsync(2);
    asked[0].answer([0]);
    await settle();
    line.want("d", "d", true);
    await vi.advanceTimersByTimeAsync(line.wait);
    line.want("dr", "dr", true);
    await vi.advanceTimersByTimeAsync(line.wait);
    line.want("dra", "dra", true);
    await vi.advanceTimersByTimeAsync(line.wait);
    // "d" is out: the others wait for it, and only the newest is asked next
    expect(asked.map((q) => q.args)).toEqual(["first", "d"]);
    asked[1].answer([1]);
    await settle();
    expect(asked.map((q) => q.args)).toEqual(["first", "d", "dra"]);
    asked[2].answer([3]);
    await settle();
    expect(shown).toEqual([
      ["first", [0]],
      ["dra", [3]],
    ]);
  });
});
