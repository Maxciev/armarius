// @vitest-environment jsdom
// The room kept under a page's last row (`footRoom.ts`).
import { expect, it } from "vitest";
import { footRoom } from "./footRoom";

it("is what is covered, as far up as the highest thing, and a little more; none when nothing is", () => {
  expect(footRoom(600, [])).toBe(0);
  expect(footRoom(600, [526])).toBe(86);
  // a message above the bar of the books chosen
  expect(footRoom(600, [526, 430.5])).toBe(182);
  expect(footRoom(600, [600])).toBe(0);
});
