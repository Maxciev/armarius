import { describe, expect, it } from "vitest";
import { LISTS } from "./dress";
import { READY_MADE_FILES } from "./readyMade";
import { FORMAT, RULES, themeFormat, themePrompt, themeSchema, type Key } from "./themeFormat";
import { CONTRAST_CHECKS, readThemeFile, type ThemeFile } from "./themes";

type Tree = Record<string, unknown>;
const at = (of: unknown, path: string): unknown => path.split(".").reduce<unknown>((value, name) => (value as Tree | undefined)?.[name], of);
function put(of: Tree, path: string, value: unknown): Tree {
  const [first, second] = path.split(".");
  return second === undefined ? { ...of, [first]: value } : { ...of, [first]: { ...(of[first] as Tree | undefined), [second]: value } };
}

/** The colours of a theme that holds, the others any colour. */
const HOLDS = READY_MADE_FILES.neon as unknown as Tree;
const anyValue = ({ at: path, takes }: Key): unknown => {
  if (path.startsWith("darkColumn.")) return path.endsWith("Ink") ? "#ffffff" : "#000000";
  switch (takes.kind) {
    case "colour":
      return at(HOLDS, path) ?? "#102030";
    case "one":
      return takes.of[takes.of.length - 1];
    case "yesNo":
      // (a bookcase takes the place of the furniture)
      return path !== "bookcase";
    case "number":
      return (takes.from + takes.to) / 2;
    case "three":
      return [1, 2, 3];
    case "text":
      return "Every key";
    case "exactly":
      return takes.value;
  }
};
/** A file that gives every key there is, and holds. */
const EVERY = FORMAT.filter((key) => key.at !== "colors.surfaceInk" && key.at !== "colors.surfaceAccent").reduce<Tree>((file, key) => put(file, key.at, anyValue(key)), {});

/** The keys `readThemeFile` looks at in a file, as it reads one. */
function keysRead(file: Tree): Set<string> {
  const read = new Set<string>();
  const watched = (of: object, path: string): object =>
    new Proxy(of, {
      get(target, name) {
        const value = Reflect.get(target, name) as unknown;
        if (typeof name !== "string") return value;
        const here = path ? `${path}.${name}` : name;
        if (value && typeof value === "object" && !Array.isArray(value)) return watched(value, here);
        read.add(here);
        return value;
      },
    });
  readThemeFile(watched(file, ""));
  return read;
}

const taken = (file: unknown): ThemeFile => {
  const read = readThemeFile(file);
  if (!("theme" in read)) throw new Error(JSON.stringify(read.problems));
  return read.theme;
};

describe("the format of a theme, as it is said", () => {
  it("says every key the reader looks at, and no other", () => {
    // ("dark" is written in every file, and worked out from the ground whatever it says)
    expect([...keysRead(EVERY), "dark"].sort()).toEqual(FORMAT.map((key) => key.at).sort());
    for (const dark of [true, false]) expect(taken({ ...EVERY, dark }).dark).toBe(true);
  });

  it("says every value the reader takes, and none it refuses", () => {
    for (const { at: path, takes } of FORMAT) {
      if (takes.kind !== "one") continue;
      // (a value of the drawing whose name says it all is not said again)
      if (!(path in LISTS)) expect(Object.keys(takes.means).sort(), path).toEqual([...takes.of].sort());
      for (const value of Object.keys(takes.means)) expect(takes.of, path).toContain(value);
      for (const value of takes.of) expect(at(taken(put(EVERY, path, value)), path), `${path} ${value}`).toBe(value);
      expect(at(taken(put(EVERY, path, "nonsense")), path), path).not.toBe("nonsense");
    }
  });

  it("says the bounds the reader keeps to", () => {
    for (const { at: path, takes } of FORMAT) {
      if (takes.kind === "number") {
        expect(at(taken(put(EVERY, path, takes.from - 1)), path), path).toBe(takes.from);
        expect(at(taken(put(EVERY, path, takes.to + 1)), path), path).toBe(takes.to);
      }
      if (takes.kind === "three") expect(at(taken(put(EVERY, path, [-5, 7, 900])), path), path).toEqual([takes.from, 7, takes.to]);
      if (takes.kind === "text") expect(at(taken(put(EVERY, path, "x".repeat(200))), path), path).toHaveLength(takes.most);
    }
  });

  it("says which keys a file cannot do without", () => {
    for (const { at: path, needed } of FORMAT) {
      const without = JSON.parse(JSON.stringify(put(EVERY, path, undefined))) as unknown;
      expect("theme" in readThemeFile(without), path).toBe(!needed);
    }
  });

  it("says every contrast that is checked, with its figure", () => {
    expect(CONTRAST_CHECKS).toHaveLength(6);
    for (const { min } of CONTRAST_CHECKS) expect(RULES[0]).toContain(` ${min}:1`);
    expect(RULES[0]).not.toContain("undefined");
  });

  it("is the same in the schema and in the text to copy", () => {
    const schema = themeSchema() as unknown as Tree;
    const prompt = themePrompt("a rosewood desk");
    expect(prompt).toContain("The theme I want: a rosewood desk");
    expect(prompt).not.toMatch(/undefined|\[object/);
    for (const { at: path, takes, says, needed } of FORMAT) {
      const [first, second] = path.split(".");
      const part = at(schema, `properties.${first}`) as Tree;
      const one = (second ? at(part, `properties.${second}`) : part) as Tree;
      expect(one, path).toBeTruthy();
      expect(String(one.description), path).toContain(says);
      expect((second ? part.required : schema.required) as string[] | undefined, path).toEqual(needed ? expect.arrayContaining([second ?? first]) : expect.not.arrayContaining([second ?? first]));
      expect(prompt, path).toContain(`"${second ?? first}":`);
      if (takes.kind === "one")
        for (const value of takes.of) {
          expect(one.enum, path).toContain(value);
          expect(prompt, `${path} ${value}`).toContain(takes.means[value] ? `"${value}": ${takes.means[value]}` : `"${value}"`);
        }
    }
    for (const rule of RULES) expect(prompt).toContain(rule);
    // (the skeleton is JSON as it stands: what an assistant copies parses)
    const skeleton = prompt.slice(prompt.indexOf("\n{\n"), prompt.indexOf("\n}\n") + 2);
    expect(Object.keys(JSON.parse(skeleton) as Tree)).toEqual(Object.keys(schema.properties as Tree));
  });

  it("gives examples, each one that is taken whole, in one answer of a fair length", () => {
    const { examples, ...said } = themeFormat();
    expect(examples).toHaveLength(4);
    // (whatever the case a colour is written in)
    const low = (of: unknown) => JSON.parse(JSON.stringify(of).toLowerCase()) as object;
    for (const example of examples) expect(low(taken(example))).toMatchObject(low(example));
    expect(JSON.stringify({ ...said, examples }).length).toBeLessThan(19_000);
    // (an assistant's own words: nothing but plain letters)
    // eslint-disable-next-line no-control-regex
    expect(JSON.stringify(said)).toMatch(/^[\x00-\x7f]*$/);
  });
});
