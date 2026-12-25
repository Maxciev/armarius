// Development-only (see devMock.ts): "You might like" in a plain browser. ?discover in the address:
// books an assistant proposed, made up, the last of them checked four seconds after the page asks.

import type { Book, Discovered, Suggestion } from "./types";

const LONG =
  "You have the six books of the Salt Roads and marked every one as read: this is the same estuary a century earlier, told by the keepers of the lights, by an author the same readers follow. It is slower, closer to a chronicle than to an adventure, and the harbour war is seen from the losing side, at some length.";

const MADE_UP: (Omit<Suggestion, "because"> & { from: number[] })[] = [
  {
    id: "s1",
    title: "The Lightkeepers’ War",
    authors: ["Maren Oduya"],
    series: "Chronicles of the Lower Estuary",
    seriesIndex: 1,
    language: "en",
    published: 2014,
    publisher: "Tor Books",
    isbn: null,
    reason: LONG,
    by: "Claude Desktop",
    at: 0,
    source: "ISFDB",
    from: [0, 1, 2],
  },
  {
    id: "s2",
    title: "Un hiver sans marée",
    authors: ["Ines Corbeau", "Paul Delmas"],
    language: "fre",
    published: 2019,
    publisher: "Le Bélial'",
    isbn: null,
    reason: "A short novel on the same silence as the one you gave five stars.",
    by: "Claude Desktop",
    at: 0,
    source: "Open Library",
    from: [3],
  },
  {
    id: "s3",
    title: "Salt, Rope and Paper: A Short History of Harbour Libraries",
    authors: ["T. H. Vance"],
    language: "en",
    published: "1998",
    reason: "Most of your essays are about the sea or about books: this one is about both.",
    by: "",
    at: 0,
    source: "Open Library",
    from: [4, 5],
  },
];

export function discoverStandIn(library: () => Promise<Book[]>, changed: () => void) {
  const asked = new URLSearchParams(location.search).has("discover");
  let now: Discovered | null = null;
  /** (the page asks twice at its first drawing: the books are made once) */
  let beginning: Promise<Discovered> | null = null;
  const begin = async (): Promise<Discovered> => {
    const books = await library();
    const made = MADE_UP.map(({ from, ...one }): Suggestion => ({ ...one, because: from.flatMap((n) => (books[n] ? [{ id: books[n].id, title: books[n].title }] : [])) }));
    setTimeout(() => {
      if (now) now = { checking: 0, suggestions: [...now.suggestions, made[2]] };
      changed();
    }, 4000);
    return { checking: 1, suggestions: made.slice(0, 2) };
  };
  return {
    answers: (cmd: string) => cmd.startsWith("discover_"),
    async answer(cmd: string, args?: Record<string, unknown>): Promise<Discovered> {
      const first = await (beginning ??= asked ? begin() : Promise.resolve({ checking: 0, suggestions: [] }));
      now ??= first;
      if (cmd === "discover_not_for_me") now = { ...now, suggestions: now.suggestions.filter((one) => one.id !== args?.id) };
      if (cmd === "discover_forget") now = { ...now, suggestions: [] };
      return structuredClone(now);
    },
  };
}
