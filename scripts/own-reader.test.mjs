// @vitest-environment node
import { describe, expect, it } from "vitest";
import { ownReader } from "./own-reader.mjs";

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
