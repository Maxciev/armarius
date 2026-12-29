// The made-up library an assistant is shown (`components/Specimen.tsx`): no book of it exists, and
// its covers are drawn here. A picture of a page that holds these, and nothing else, says nothing
// of the user's own library. Nothing here asks the Rust side for anything.

import { isFieldColumn } from "./ownFields";
import type { BuiltInOrder, Grouping, Order } from "./questions";
import type { Book } from "./types";

type Drawn = "sun" | "stripes" | "hills" | "rings" | "tower" | "leaf" | "grid" | "wave";

export interface MadeUp extends Book {
  /** The cover, as an address that holds it whole. */
  cover: string;
  chosen?: boolean;
}

/** The covers' grounds and what is drawn on them: covers of every colour, as in a library. */
const COLOURS: [ground: string, mark: string][] = [
  ["#e8dcc0", "#b8432f"],
  ["#1f3a5f", "#e9b44c"],
  ["#f4f3ef", "#3a4a52"],
  ["#7a1f2b", "#f0d9a8"],
  ["#f2b632", "#27353b"],
  ["#1e4a3a", "#a9d18e"],
  ["#101318", "#4fd0e0"],
  ["#c9dfe8", "#1d5c86"],
  ["#5b3a6e", "#f3c9d8"],
  ["#d9d2c5", "#2f5d50"],
  ["#c4552d", "#fbe9cf"],
  ["#2b2b2b", "#d9a441"],
];
const DRAWN: Record<Drawn, string> = {
  sun: '<circle cx="60" cy="94" r="28"/><path d="M0 128h120v4H0zM0 138h120v2H0z"/>',
  stripes: '<path d="M0 80h120v10H0zM0 102h120v10H0zM0 124h120v10H0z"/>',
  hills: '<path d="M0 140 38 78l24 36 20-26 38 52v40H0z"/>',
  rings: '<g fill="none" stroke-width="4"><circle cx="60" cy="96" r="12"/><circle cx="60" cy="96" r="25"/><circle cx="60" cy="96" r="38"/></g>',
  tower: '<path d="M51 72h18l6 84H45zM40 156h40v6H40z"/>',
  leaf: '<path d="M60 56c30 22 30 66 0 100-30-34-30-78 0-100z"/>',
  grid: '<g fill="none" stroke-width="1.5"><path d="M0 90h120M0 104h120M0 122h120M0 146h120M60 90 20 180M60 90v90M60 90l40 90M60 90-20 180M60 90l80 90"/></g>',
  wave: '<g fill="none" stroke-width="5"><path d="M-10 88q17-18 35 0t35 0 35 0 35 0M-10 108q17-18 35 0t35 0 35 0 35 0M-10 128q17-18 35 0t35 0 35 0 35 0"/></g>',
};

/** A cover drawn for a made-up book: its title over a plain figure. */
function coverOf(title: string, author: string, [ground, mark]: [string, string], drawn: Drawn): string {
  const lines = title.split(" ").reduce<string[]>((made, word) => {
    const last = made[made.length - 1];
    if (last !== undefined && `${last} ${word}`.length <= 13) made[made.length - 1] = `${last} ${word}`;
    else made.push(word);
    return made;
  }, []);
  const text = lines.map((line, i) => `<text x="60" y="${40 + i * 14}">${line}</text>`).join("");
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 180" width="240" height="360"><rect width="120" height="180" fill="${ground}"/><g fill="${mark}" stroke="${mark}" stroke-width="0">${DRAWN[drawn]}</g><g fill="${mark}" font-family="Georgia,serif" text-anchor="middle"><g font-size="12" font-weight="700">${text}</g><text x="60" y="173" font-size="7.5">${author}</text></g></svg>`;
  return `data:image/svg+xml,${encodeURIComponent(svg)}`;
}

/** Title, author, series and number, year, tags, colours (of `COLOURS`), figure; the newest added first. */
const ROWS: [string, string, string, number, string, number, Drawn][] = [
  ["The Salt Orchard", "Ines Varga", "Tidelands 1", 1998, "Fantasy", 0, "sun"],
  ["A Map of Quiet Rooms", "Tobias Renn", "", 2011, "Novel", 1, "rings"],
  ["Nine Winters", "Oda Brekke", "Tidelands 2", 2001, "Fantasy", 2, "hills"],
  ["The Brass Meridian", "Callum Osei", "", 1974, "Science fiction", 3, "tower"],
  ["Low Tide, High Street", "Mirela Dunn", "", 2019, "Crime", 4, "stripes"],
  ["Fern and Iron", "Yusuf Adair", "The Greenwrights 3", 2007, "Fantasy", 5, "leaf"],
  ["Signals from Below", "Hanne Lisk", "", 1986, "Science fiction", 6, "grid"],
  ["The Long Swell", "Piet Marlow", "", 1963, "Novel", 7, "wave"],
  ["Orchard of Glass", "Ines Varga", "Tidelands 3", 2004, "Fantasy", 8, "leaf"],
  ["The Clerk of Small Hours", "Mirela Dunn", "Harbour Street 1", 2014, "Crime", 11, "tower"],
  ["Ash and Barley", "Yusuf Adair", "The Greenwrights 1", 2003, "Fantasy", 9, "hills"],
  ["Eleven Lighthouses", "Piet Marlow", "", 1968, "Novel, Travel", 10, "tower"],
  ["The Quiet Engine", "Callum Osei", "Meridians 2", 1979, "Science fiction", 1, "grid"],
  ["Salt on the Stair", "Mirela Dunn", "Harbour Street 2", 2016, "Crime", 2, "stripes"],
  ["The Greenwright's Daughter", "Yusuf Adair", "The Greenwrights 2", 2005, "Fantasy", 5, "sun"],
  ["A Winter Ledger", "Oda Brekke", "", 1995, "Essays", 7, "rings"],
  ["Paper Harbours", "Tobias Renn", "", 2008, "Novel, Travel", 4, "wave"],
  ["The Second Moonrise", "Hanne Lisk", "Far Stations 1", 1981, "Science fiction", 8, "sun"],
  ["Copper Weather", "Callum Osei", "", 1983, "Novel", 10, "hills"],
  ["The Reed Cutters", "Ines Varga", "", 1991, "Novel", 9, "stripes"],
  ["Seven Doors North", "Oda Brekke", "", 2009, "Fantasy", 3, "rings"],
  ["Field Notes on Fog", "Lena Sorrel", "", 2017, "Essays", 2, "wave"],
  ["The Hollow Quay", "Mirela Dunn", "Harbour Street 3", 2018, "Crime", 6, "tower"],
  ["Stations of Dust", "Hanne Lisk", "Far Stations 2", 1984, "Science fiction", 0, "grid"],
  ["The Bell Under Water", "Piet Marlow", "", 1971, "Novel", 1, "wave"],
  ["Thistle and Lamp", "Yusuf Adair", "The Greenwrights 4", 2010, "Fantasy", 8, "leaf"],
  ["A Short Life of Rivers", "Lena Sorrel", "", 2012, "Essays, Travel", 7, "hills"],
  ["The Glass Meridian", "Callum Osei", "Meridians 3", 1982, "Science fiction", 11, "sun"],
  ["The Cartographer's Aunt", "Tobias Renn", "", 2015, "Novel", 9, "tower"],
  ["Night Ferry", "Mirela Dunn", "Harbour Street 4", 2021, "Crime", 1, "stripes"],
  ["The Last Station", "Hanne Lisk", "Far Stations 3", 1989, "Science fiction", 3, "rings"],
  ["Bread and Tides", "Ines Varga", "", 2006, "Essays", 0, "wave"],
  ["The Winter Road", "Oda Brekke", "", 1999, "Travel", 5, "hills"],
  ["Four Rooms Facing East", "Lena Sorrel", "", 2020, "Novel", 10, "grid"],
  ["The Meridian Line", "Callum Osei", "Meridians 1", 1976, "Science fiction", 4, "rings"],
  ["Rust Garden", "Yusuf Adair", "", 2013, "Fantasy", 11, "leaf"],
  ["The Harbour Clock", "Piet Marlow", "", 1959, "Novel", 2, "sun"],
  ["Underfoot", "Lena Sorrel", "", 2022, "Essays", 5, "stripes"],
  ["The Keeper of Keys", "Tobias Renn", "", 2002, "Crime", 6, "rings"],
  ["Lanterns at Low Water", "Ines Varga", "Tidelands 4", 2009, "Fantasy", 3, "wave"],
];
/** The series that are part of a larger one: its name, and the number it starts from there. */
const CYCLES: Record<string, [string, number]> = { Tidelands: ["The Estuary", 0], "Harbour Street": ["The Estuary", 4] };

export const MADE_UP: readonly MadeUp[] = ROWS.map(([title, author, series, year, tags, colours, drawn], n) => {
  const [, name = null, number] = /^(.+) (\d+)$/.exec(series) ?? [];
  const cycle = name ? CYCLES[name] : undefined;
  return {
    id: -1 - n,
    title,
    sort: title.replace(/^(The|A) /, ""),
    authors: [author],
    authorSort: author.split(" ").reverse().join(", "),
    series: name,
    seriesIndex: Number(number ?? 1),
    customSeries: cycle ? [{ label: "cycle", name: "Cycle", value: cycle[0], index: cycle[1] + Number(number) }] : [],
    tags: tags.split(", "),
    languages: [n % 7 === 3 ? "fra" : "eng"],
    formats: n % 5 === 1 ? ["PDF"] : n % 6 === 2 ? ["EPUB", "AZW3"] : ["EPUB"],
    pubdate: `${year}-01-01`,
    added: new Date(Date.UTC(2026, 5, 28 - n * 3)).toISOString(),
    rating: n % 3 ? null : 10 - ((n / 3) % 3) * 2,
    hasCover: true,
    hasComments: false,
    path: "",
    uuid: null,
    ...(n === 0 || n === 4 || n % 9 === 8 ? { read: "read" as const } : {}),
    ...(n === 2 ? { chosen: true } : {}),
    cover: coverOf(title, author, COLOURS[colours], drawn),
  };
});

const year = (book: Book) => book.pubdate!.slice(0, 4);

/** What each order looks at; nothing for a book that has none. */
const LOOKS_AT: Record<Exclude<BuiltInOrder, "reading">, (book: Book) => string | number | null> = {
  added: (book) => book.added,
  title: (book) => book.sort,
  author: (book) => book.authorSort,
  published: (book) => book.pubdate,
  series: (book) => book.series && `${book.series} ${book.seriesIndex}`,
  seriesIndex: (book) => book.series && book.seriesIndex,
  cycle: (book) => (book.customSeries[0] ? `${book.customSeries[0].value} ${book.customSeries[0].index}` : null),
  cycleIndex: (book) => book.customSeries[0]?.index ?? null,
  rating: (book) => book.rating,
  languages: (book) => book.languages[0],
  tags: (book) => book.tags.join(", "),
  formats: (book) => book.formats.join(", "),
  finished: (book) => book.finished ?? null,
};

const compare = (a: string | number, b: string | number) => (typeof a === "number" && typeof b === "number" ? a - b : String(a).localeCompare(String(b), "en", { numeric: true }));

/** The made-up books in this order, one way or the other; those it has nothing to look at of, last. */
export function madeUpIn(order: Order, descending: boolean): MadeUp[] {
  // (they have no field of the user's: in the order of those just added)
  const of = LOOKS_AT[order === "reading" ? "series" : isFieldColumn(order) ? "added" : order];
  return [...MADE_UP].sort((a, b) => {
    const [x, y] = [of(a), of(b)];
    if (x === null || y === null) return Number(x === null) - Number(y === null);
    return compare(x, y) * (descending ? -1 : 1);
  });
}

/** Those books by group, as the wall groups them: by name, the latest year first, and the books with none last. */
export function madeUpGroups(books: MadeUp[], by: Grouping): { name: string | null; books: MadeUp[] }[] {
  const named: Record<Grouping, (book: Book) => (string | null)[]> = { series: (b) => [b.series], author: (b) => b.authors, tag: (b) => b.tags, year: (b) => [year(b)] };
  const groups = new Map<string | null, MadeUp[]>();
  for (const book of books) for (const name of named[by](book)) groups.set(name, [...(groups.get(name) ?? []), book]);
  // (an author by the name they are filed under)
  const filed = (group: { name: string | null; books: MadeUp[] }) => (by === "author" ? group.books[0].authorSort : group.name!);
  return [...groups].map(([name, of]) => ({ name, books: of })).sort((a, b) => (a.name === null ? 1 : b.name === null ? -1 : compare(filed(a), filed(b)) * (by === "year" ? -1 : 1)));
}
