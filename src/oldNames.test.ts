import { describe, expect, it } from "vitest";
import { moveOldKeys } from "./oldNames";

function memory(entries: Record<string, string>): Storage {
  const map = new Map(Object.entries(entries));
  return {
    get length() {
      return map.size;
    },
    key: (i: number) => [...map.keys()][i] ?? null,
    getItem: (k: string) => map.get(k) ?? null,
    setItem: (k: string, v: string) => void map.set(k, v),
    removeItem: (k: string) => void map.delete(k),
    clear: () => map.clear(),
  };
}

describe("moveOldKeys", () => {
  it("moves the choices kept under the old name, and keeps one already made under the new", () => {
    const storage = memory({
      "librarian.language": "fr",
      "librarian.table.columns": "[1,2]",
      "librarian.theme": "dark",
      "armarius.theme": "light",
      "other.key": "x",
    });
    moveOldKeys(storage);
    const all = Object.fromEntries(Array.from({ length: storage.length }, (_, i) => storage.key(i)!).map((k) => [k, storage.getItem(k)]));
    expect(all).toEqual({ "armarius.language": "fr", "armarius.table.columns": "[1,2]", "armarius.theme": "light", "other.key": "x" });
  });
});
