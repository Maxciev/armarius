// The stylesheet's sizes of text, roundings, spaces and transitions are its named values
// (App.css, "The named values"): this counts those that are not, and finds none.

import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

const css = readFileSync(resolve(__dirname, "App.css"), "utf8").replace(/\/\*[\s\S]*?\*\//g, "");

/** Every declaration of these properties, as "property: value" (a value over several lines made one). */
function declarations(property: RegExp): string[] {
  const found: string[] = [];
  for (const match of css.matchAll(/(?:^|[;{\s])([a-z-]+)\s*:\s*([^;{}]+);/g)) {
    if (property.test(match[1])) found.push(`${match[1]}: ${match[2].replace(/\s+/g, " ").trim()}`);
  }
  return found;
}

/** The values of a declaration that are not named, nor one of the words or zeros allowed. */
function unnamed(value: string, allowed: RegExp): string[] {
  // var(--x) and calc(...) are taken out first: what is left is plain values
  const rest = value.replace(/var\(--[a-z0-9-]+\)/g, " ").replace(/calc\([^)]*\)/g, " ");
  return rest.split(/[\s/,]+/).filter((part) => part && !allowed.test(part));
}

describe("the named values of the stylesheet", () => {
  it("counts what is not named", () => {
    expect(unnamed(" 12px var(--space-4) calc(100% - 3px) 0", /^0$/)).toEqual(["12px"]);
  });

  it("has them at its head", () => {
    for (const name of ["--text-xs", "--text", "--title-page", "--radius-s", "--radius-m", "--radius-l", "--space-4", "--move", "--move-late", "--font-ui"]) {
      expect(css, name).toMatch(new RegExp(`${name}:`));
    }
  });

  it("gives every size of text a named value", () => {
    const sizes = declarations(/^font-size$/).filter((d) => unnamed(d.slice("font-size:".length), /^(inherit)$/).length > 0);
    expect(sizes).toEqual([]);
    // the shorthand: a size in it is a named value too
    const shorthands = declarations(/^font$/).filter((d) => d !== "font: inherit" && /\d(px|rem|em)\b/.test(d));
    expect(shorthands).toEqual([]);
  });

  it("gives every rounding a named value", () => {
    const radii = declarations(/^border(-[a-z]+)*-radius$/).filter((d) => unnamed(d.split(":")[1], /^(0|inherit)$/).length > 0);
    expect(radii).toEqual([]);
  });

  it("takes the spaces from the scale (a hairline, a zero, auto, a share of the window and what pushes outward aside)", () => {
    const spaces = declarations(/^(padding|margin|gap|row-gap|column-gap)(-[a-z]+)*$/).filter(
      (d) => unnamed(d.split(":")[1], /^(0|1px|auto|inherit|[0-9.]+(vh|vw|%)|-[0-9.]+(px|rem|em))$/).length > 0,
    );
    expect(spaces).toEqual([]);
  });

  it("moves in one of its two transitions", () => {
    const moves = declarations(/^transition$/).filter((d) => d !== "transition: none" && !/var\(--move(-late)?\)/.test(d));
    expect(moves).toEqual([]);
  });
});
