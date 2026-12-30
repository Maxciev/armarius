import { describe, expect, it } from "vitest";
import { COMMAS, namesOf, offered, restOf, typedAt } from "./completing";

const names = namesOf(
  [
    ["Warhammer 40,000", 90],
    ["Warhammer", 12],
    ["The Black Company", 10],
    ["War of the Worlds", 3],
    ["Chronicles of the Black Company", 2],
    ["Élégie", 1],
  ].map(([value, books]) => ({ value: value as string, books: books as number })),
);
const values = (typed: string, taken?: string[]) => offered(names, typed, taken).names.map((n) => n.value);

describe("the names offered for what is typed", () => {
  it("goes on with the shorter of two names one of which begins the other, then with the longer", () => {
    expect(offered(names, "war").ahead).toBe(true);
    expect(values("war")).toEqual(["Warhammer", "Warhammer 40,000", "War of the Worlds"]);
    expect(values("warhammer ")[0]).toBe("Warhammer 40,000");
    expect(offered(names, "warhammer ").ahead).toBe(true);
  });

  it("goes on with the name the most books carry", () => {
    expect(values("w")[0]).toBe("Warhammer");
    expect(values("war o")).toEqual(["War of the Worlds"]);
  });

  it("writes nothing ahead of a known name, whatever its capitals: it may be one being put right", () => {
    expect(offered(names, "Warhammer").ahead).toBe(false);
    expect(values("Warhammer")).toEqual(["Warhammer 40,000"]);
    expect(offered(names, "WARHAMMER").ahead).toBe(false);
    expect(values("WARHAMMER")[0]).toBe("Warhammer");
  });

  it("finds a name by its words further on, and writes nothing ahead for it", () => {
    expect(offered(names, "black com")).toMatchObject({ ahead: false });
    expect(values("black com")).toEqual(["The Black Company", "Chronicles of the Black Company"]);
    expect(values("chronicle of")).toEqual(["Chronicles of the Black Company"]);
  });

  it("offers nothing for an empty box, nor a name the box has already", () => {
    expect(values("")).toEqual([]);
    expect(values("  ")).toEqual([]);
    expect(values("war", ["Warhammer"])).not.toContain("Warhammer");
  });
});

describe("the rest of a name", () => {
  it("begins after the letters typed, accents and capitals aside", () => {
    expect(restOf("Élégie", "ele")).toBe("gie");
    expect(restOf("E\u0301le\u0301gie", "éle")).toBe("gie");
    expect(restOf("Warhammer 40,000", "warhammer ")).toBe("40,000");
    expect(restOf("Warhammer", "hammer")).toBeNull();
  });
});

describe("the name being typed, in a box that holds several", () => {
  it("is the one the caret ends", () => {
    expect(typedAt("Fantasy, hum", 12, COMMAS)).toEqual({ from: 9, typed: "hum", others: ["Fantasy"] });
    expect(typedAt("Fan, Humour", 3, COMMAS)).toEqual({ from: 0, typed: "Fan", others: ["Humour"] });
    expect(typedAt("Terry Pratchett\nNeil", 20, /\n/)).toEqual({ from: 16, typed: "Neil", others: ["Terry Pratchett"] });
  });

  it("is none when the caret is inside a name", () => {
    expect(typedAt("Fantasy", 3, COMMAS)).toBeNull();
    expect(typedAt("Discworld", 4)).toBeNull();
  });
});
