import { describe, expect, it } from "vitest";

import { safariSession, tooSlowToStart } from "./safari-session.mjs";

// (as safaridriver said it on 2026-12-29, runs 52529462734 and 52569020135)
const SLOW =
  "POST /session: session not created Could not create a session: The session timed out while connecting to a Safari instance. The following asynchronous operation timed out: Finding or launching a compatible local Safari and waiting for its RWIApplication to appear and become ready.";

/** `open` answering with these, one after the other: an error is thrown. */
function answering(...answers) {
  const open = async () => {
    open.asked++;
    const answer = answers.shift();
    if (answer instanceof Error) throw answer;
    return answer;
  };
  open.asked = 0;
  return open;
}

function log() {
  const lines = [];
  let time = 0;
  return { lines, options: { say: (line) => lines.push(line), state: () => "load: 9.1", now: () => (time += 33_500) } };
}

describe("the session Safari is asked for", () => {
  it("is asked for once when Safari is ready", async () => {
    const open = answering("a session");
    const { lines, options } = log();
    expect(await safariSession(open, options)).toBe("a session");
    expect(open.asked).toBe(1);
    expect(lines).toEqual(["Safari gave a session in 33.5 s"]);
  });

  it("is asked for once more when Safari was too slow to start, and the log says so", async () => {
    const open = answering(new Error(SLOW), "a session");
    const { lines, options } = log();
    expect(await safariSession(open, options)).toBe("a session");
    expect(open.asked).toBe(2);
    expect(lines[0]).toMatch(/^::warning::Safari was not ready after 33\.5 s, before any page was opened/);
    expect(lines[0]).toContain(SLOW);
    expect(lines[1]).toBe("load: 9.1");
    expect(lines[2]).toMatch(/the second time it was asked$/);
  });

  it("fails when Safari is too slow twice", async () => {
    const open = answering(new Error(SLOW), new Error(SLOW), "a session");
    await expect(safariSession(open, log().options)).rejects.toThrow("timed out while connecting");
    expect(open.asked).toBe(2);
  });

  it("fails at once for anything else", async () => {
    for (const message of [
      "POST /session: session not created Could not create a session: You must enable the 'Allow Remote Automation' option in Safari's Developer menu to control Safari via WebDriver.",
      "POST /session/1/url: timeout The page took too long to load: timed out while connecting to a Safari instance",
      "in the page: the note of #call-said was not shown",
      "fetch failed",
    ]) {
      const open = answering(new Error(message), "a session");
      await expect(safariSession(open, log().options)).rejects.toThrow(message);
      expect(open.asked).toBe(1);
      expect(tooSlowToStart(new Error(message))).toBe(false);
    }
  });
});
