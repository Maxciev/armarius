// Development-only (see devMock.ts): what a reading of the folder found that is no book, and the
// library's own bin, made up so that "My library" in Settings has something to show and settle in
// a plain browser. ?nothingfound in the address: the reading found nothing, the bin is empty.

import type { Binned, Conflict, Found, Gone, Unfinished } from "./types";

const DAY = 24 * 3600 * 1000;
const at = (daysAgo: number) => Date.parse("2026-12-07T10:00:00Z") - daysAgo * DAY;

/** A card's conflict: this device changed the title and the summary, the other the tags, the rating and the summary too. */
function cardConflict(): Conflict {
  return {
    copy: { path: "Brandon Sanderson/The Final Empire (2)/book (Maxime's conflicted copy 2026-12-06).json", size: 2140, modified: at(1) },
    of: "card",
    original: { path: "Brandon Sanderson/The Final Empire (2)/book.json", size: 2087, modified: at(2) },
    book: "Brandon Sanderson/The Final Empire (2)",
    fields: [
      { name: "title", original: "Mistborn: The Final Empire", copy: "The Final Empire", changedBy: "original" },
      { name: "sortTitle", original: "Mistborn: The Final Empire", copy: "Final Empire, The", changedBy: "original" },
      { name: "tags", original: ["Epic Fantasy", "Fantasy", "Magic"], copy: ["Epic Fantasy", "Fantasy", "Magic", "Heist"], changedBy: "copy" },
      {
        name: "description",
        original: "<p>For a thousand years the ash fell and no flowers bloomed.</p>",
        copy: "<p>In a world where ash falls from the sky, a street thief learns she is a Mistborn.</p>",
        changedBy: null,
      },
      { name: "rating", original: 5, copy: 4, changedBy: null },
      { name: "reading", copy: { status: "read", date: "2026-12-05" }, changedBy: "copy" },
    ],
    same: 11,
    copyUnreadable: false,
    originalUnreadable: false,
  };
}

function made(): { conflicts: Conflict[]; unfinished: Unfinished[]; unreadable: string[]; copies: Found["copies"]; bin: Binned[] } {
  return {
    conflicts: [
      cardConflict(),
      {
        copy: { path: "Brandon Sanderson/The Well of Ascension (4)/cover-LAPTOP.jpg", size: 184_220, modified: at(3) },
        of: "cover",
        original: { path: "Brandon Sanderson/The Well of Ascension (4)/cover.jpg", size: 96_512, modified: at(9) },
        book: "Brandon Sanderson/The Well of Ascension (4)",
        fields: [],
        same: 0,
        copyUnreadable: false,
        originalUnreadable: false,
      },
      {
        copy: { path: "Brandon Sanderson/The Bands of Mourning (3)/The Bands of Mourning - Brandon Sanderson.sync-conflict-20261205-091512-KQ3D.epub", size: 1_402_311, modified: at(2) },
        of: "bookFile",
        original: { path: "Brandon Sanderson/The Bands of Mourning (3)/The Bands of Mourning - Brandon Sanderson.epub", size: 1_398_004, modified: at(40) },
        book: "Brandon Sanderson/The Bands of Mourning (3)",
        fields: [],
        same: 0,
        copyUnreadable: false,
        originalUnreadable: false,
      },
    ],
    unfinished: [
      {
        path: "Brandon Sanderson/The Final Empire (2)/history/20261206T101500Z-book.json.4412-9.part",
        folder: false,
        file: { path: "Brandon Sanderson/The Final Empire (2)/history/20261206T101500Z-book.json.4412-9.part", size: 1024, modified: at(1) },
        becomes: "Brandon Sanderson/The Final Empire (2)/history/20261206T101500Z-book.json",
        becomesWhat: "history",
        wholeThere: true,
        holds: [],
        addable: false,
      },
      {
        path: "Terry Pratchett/Sourcery/",
        folder: true,
        file: null,
        becomes: null,
        becomesWhat: null,
        wholeThere: false,
        holds: [
          { path: "Terry Pratchett/Sourcery/Sourcery - Terry Pratchett.epub", size: 402_118, modified: at(4) },
          { path: "Terry Pratchett/Sourcery/cover.jpg.5120-3.part", size: 8192, modified: at(4) },
        ],
        addable: true,
      },
    ],
    unreadable: ["Ursula K. Le Guin/The Lathe of Heaven"],
    copies: [{ folder: "Terry Pratchett/Mort - Copy", of: "Terry Pratchett/Mort" }],
    bin: [
      { entry: "20261205T183000Z-1a2b3c4d", kind: "book", name: "Mort", from: "Terry Pratchett/Mort", binned: "2026-12-05T18:30:00Z", why: "this disk has no recycle bin", size: 612_004 },
      { entry: "20261204T090000Z-5e6f7a8b", kind: "book", name: "Eric", from: "Terry Pratchett/Eric", binned: "2026-12-04T09:00:00Z", why: "this disk has no recycle bin", size: 380_552 },
      { entry: "20261203T120000Z-9c0d1e2f", kind: "shelf", name: "Holidays", from: ".armarius/shelves/holidays.json", binned: "2026-12-03T12:00:00Z", why: "this disk has no recycle bin", size: 412 },
    ],
  };
}

/** The made-up state, and the answers to the commands of "My library" that read and change it. */
export function foundStandIn() {
  const nothing = new URLSearchParams(location.search).has("nothingfound");
  const state = nothing ? { conflicts: [], unfinished: [], unreadable: [], copies: [], bin: [] } : made();
  let historyKept = 20;
  const toBin = (path: string, kind: Binned["kind"]): Gone => {
    // (the library of the tests is on a disk without a recycle bin, as a network share)
    const name = path.replace(/\/$/, "").split("/").pop() ?? path;
    state.bin.unshift({
      entry: `20261207T1000${String(state.bin.length).padStart(2, "0")}Z-0000aaaa`,
      kind,
      name,
      from: path.replace(/\/$/, ""),
      binned: "2026-12-07T10:00:00Z",
      why: "this disk has no recycle bin",
      size: 2048,
    });
    return "libraryBin";
  };
  const nothingChanged = { books: [], gone: [], whole: false };
  const answers: Record<string, (args: Record<string, unknown>) => unknown> = {
    library_found: (): Found => ({ conflicts: [...state.conflicts], unfinished: [...state.unfinished], unreadable: [...state.unreadable], copies: [...state.copies] }),
    library_settle_conflict: (args) => {
      const conflict = state.conflicts.find((c) => c.copy.path === args.copy);
      if (!conflict) throw { code: "notAStray", detail: String(args.copy) };
      if (args.keep === "both") {
        const picks = (args.picks ?? {}) as Record<string, string>;
        const open = conflict.fields.filter((f) => f.changedBy === null && !picks[f.name]).map((f) => f.name);
        if (open.length) throw { code: "conflictCrossed", detail: open.join(", ") };
      }
      state.conflicts = state.conflicts.filter((c) => c !== conflict);
      const gone = toBin(args.keep === "copy" && conflict.original ? conflict.original.path : conflict.copy.path, "file");
      return { gone, changed: nothingChanged };
    },
    library_take_away: (args) => {
      const left = state.unfinished.find((u) => u.path === args.path);
      if (!left) throw { code: "notAStray", detail: String(args.path) };
      state.unfinished = state.unfinished.filter((u) => u !== left);
      return { gone: toBin(left.path, left.folder ? "book" : "file"), changed: nothingChanged };
    },
    library_add_left: (args) => {
      const left = state.unfinished.find((u) => u.path === args.folder);
      if (!left?.addable) throw { code: "nothingToAdd", detail: String(args.folder) };
      state.unfinished = state.unfinished.filter((u) => u !== left);
      return { report: { added: [99_999], duplicates: [], failed: [] }, gone: toBin(left.path, "book") };
    },
    library_bin_list: () => [...state.bin],
    library_bin_put_back: (args) => {
      const item = state.bin.find((b) => b.entry === args.entry);
      if (!item) throw { code: "binMissing", detail: String(args.entry) };
      state.bin = state.bin.filter((b) => b !== item);
      return { kind: item.kind, place: item.from, changed: nothingChanged };
    },
    library_bin_empty: (args) => {
      const asked = new Set(args.entries as string[]);
      const before = state.bin.length;
      state.bin = state.bin.filter((b) => !asked.has(b.entry));
      return before - state.bin.length;
    },
    library_history_kept: () => historyKept,
    library_history_set: (args) => {
      historyKept = Math.min(1000, Math.max(1, Number(args.kept)));
      return historyKept;
    },
  };
  return {
    answers(cmd: string): boolean {
      return cmd in answers;
    },
    answer(cmd: string, args: Record<string, unknown> = {}): unknown {
      return answers[cmd](args);
    },
  };
}
