import { describe, expect, it } from "vitest";
import { inOrder } from "./inOrder";

describe("inOrder", () => {
  it("starts each call once the one before is answered, in the order asked", async () => {
    const line = inOrder();
    const seen: string[] = [];
    const slow = (name: string, ms: number) => () =>
      new Promise<string>((done) => {
        seen.push(`start ${name}`);
        setTimeout(() => {
          seen.push(`end ${name}`);
          done(name);
        }, ms);
      });
    const answers = await Promise.all([line(slow("a", 30)), line(slow("b", 1)), line(slow("c", 10))]);
    expect(answers).toEqual(["a", "b", "c"]);
    expect(seen).toEqual(["start a", "end a", "start b", "end b", "start c", "end c"]);
  });

  it("goes on after a call that failed, and gives each its own answer", async () => {
    const line = inOrder();
    const failed = line(() => Promise.reject(new Error("disk full")));
    const after = line(() => Promise.resolve(2));
    await expect(failed).rejects.toThrow("disk full");
    await expect(after).resolves.toBe(2);
  });
});
