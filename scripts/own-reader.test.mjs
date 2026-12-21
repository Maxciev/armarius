// @vitest-environment node
import { describe, expect, it } from "vitest";
import { ownReader, readerAlone } from "./own-reader.mjs";

const OWN = "D:\\runs\\pages\\reader";
const own = { key: `send-${OWN}`, label: "Send to Kobo" };
const plugged = { key: "send-H:\\", label: "Send to Kobo Libra 2" };

describe("a run's book sent to its own folder only", () => {
  it("presses the folder's place when it is alone", () => {
    expect(ownReader([own], OWN)).toBe(own.key);
  });

  it("sends nothing when an e-reader is plugged in, before the folder or after it", () => {
    expect(() => ownReader([plugged, own], OWN)).toThrow("Kobo Libra 2");
    expect(() => ownReader([own, plugged], OWN)).toThrow("nothing was sent");
    expect(() => ownReader([plugged], OWN)).toThrow("nothing was sent");
  });

  it("sends nothing when no place is offered", () => {
    expect(() => ownReader([], OWN)).toThrow("nothing was sent");
  });
});

describe("the E-reader page pressed only on the run's own folder", () => {
  const folder = { root: OWN, name: "Kobo" };
  const real = { root: "H:\\", name: "Kobo Libra 2" };

  it("lets the press go when the folder is the only reader, and the one shown", () => {
    expect(readerAlone({ devices: [folder], others: [], shown: OWN }, OWN)).toBe(OWN);
  });

  it("presses nothing when another reader is found, offered apart, or shown", () => {
    expect(() => readerAlone({ devices: [folder, real], others: [], shown: OWN }, OWN)).toThrow("Kobo Libra 2");
    expect(() => readerAlone({ devices: [folder], others: [{ root: "D:\\", name: "DATA" }], shown: OWN }, OWN)).toThrow("DATA");
    expect(() => readerAlone({ devices: [folder], others: [], shown: "H:\\" }, OWN)).toThrow("nothing was pressed");
    expect(() => readerAlone({ devices: [folder], others: [], shown: null }, OWN)).toThrow("shows no reader");
    expect(() => readerAlone({ devices: [], others: [], shown: null }, OWN)).toThrow("nothing was pressed");
  });
});
