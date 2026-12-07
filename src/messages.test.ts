import { afterEach, describe, expect, it } from "vitest";
import { forgetAll, putAway, saidNow, say, sayAgain, sayFailed } from "./messages";

afterEach(forgetAll);

describe("what is said", () => {
  it("is kept newest first, with its time, what it was about and what to do next", () => {
    const next = { label: "Settings", run: () => {} };
    say("Shelf “Summer” created.", { about: "Summer" });
    sayFailed("The settings could not be read.", { code: "io", detail: "locked" }, { next });
    const [last, first] = saidNow();
    expect(last).toMatchObject({ text: "The settings could not be read.", failed: true, next });
    // (what the system said, in words of the window: see `errorMessage`)
    expect(last.detail).toBeTypeOf("string");
    expect(first).toMatchObject({ text: "Shelf “Summer” created.", about: "Summer", failed: false });
    expect(first.at).toBeLessThanOrEqual(last.at);
  });

  it("a failure that comes again and again is said once, and again once it worked", () => {
    for (let page = 0; page < 5; page++) sayFailed("The place reached in this book was not saved.", undefined, { once: "place" });
    expect(saidNow()).toHaveLength(1);
    sayAgain("place");
    sayFailed("The place reached in this book was not saved.", undefined, { once: "place" });
    expect(saidNow()).toHaveLength(2);
  });

  it("a message put away stays in the list", () => {
    say("Done.");
    putAway();
    expect(saidNow()).toHaveLength(1);
  });

  it("keeps the last hundred", () => {
    for (let n = 0; n < 130; n++) say(`Message ${n}`);
    expect(saidNow()).toHaveLength(100);
    expect(saidNow()[0].text).toBe("Message 129");
  });
});
