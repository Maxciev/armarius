// The check of scripts/scorecard.mjs: its weeks, its figures, what it says when GitHub does not
// answer, and that every choice the checklist leaves to the maintainer is ready for one word.
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { DECISION, isRevert, median, monday, ninthTenth, pullsOf, render, report, runsOf, turnedRed, verdict, waiting, weeksTo } from "./scorecard.mjs";

const at = (text) => new Date(`${text}Z`);
const pull = (number, createdAt, mergedAt, title = `Change ${number}`, body = "") => ({ number, title, body, createdAt: `${createdAt}Z`, mergedAt: `${mergedAt}Z` });
const ran = (createdAt, conclusion, more = {}) => ({
  status: "completed",
  conclusion,
  attempt: 1,
  createdAt: `${createdAt}Z`,
  updatedAt: `${createdAt.slice(0, 11)}${String(Number(createdAt.slice(11, 13)) + 1).padStart(2, "0")}${createdAt.slice(13)}Z`,
  headSha: `${createdAt.replace(/\D/g, "")}abcdef`,
  displayTitle: `Merge at ${createdAt}`,
  ...more,
});

describe("the weeks", () => {
  it("start on Monday at 00:00 UTC", () => {
    // 2026-12-31 is a Thursday
    expect(monday(at("2026-12-31T23:59:59")).toISOString()).toBe("2026-12-28T00:00:00.000Z");
    expect(monday(at("2026-12-28T00:00:00")).toISOString()).toBe("2026-12-28T00:00:00.000Z");
    expect(monday(at("2026-12-27T23:59:59")).toISOString()).toBe("2026-12-21T00:00:00.000Z");
  });

  it("are given the oldest first, the last one holding today", () => {
    const weeks = weeksTo(at("2026-12-31T10:00:00"), 3);
    expect(weeks.map((week) => week.from.toISOString().slice(0, 10))).toEqual(["2026-12-14", "2026-12-21", "2026-12-28"]);
    expect(weeks[2].to.toISOString()).toBe("2027-01-04T00:00:00.000Z");
  });
});

describe("the figures", () => {
  it("gives the middle value and the one nine in ten are under, and nothing of nothing", () => {
    expect(median([3, 1, 2])).toBe(2);
    expect(median([4, 1, 2, 3])).toBe(2.5);
    expect(median([])).toBeNull();
    expect(ninthTenth([1, 2, 3, 4, 5, 6, 7, 8, 9, 10])).toBe(9);
    expect(ninthTenth([5])).toBe(5);
    expect(ninthTenth([])).toBeNull();
  });

  it("knows a revert by its title or by GitHub's line, not by a word in a sentence", () => {
    expect(isRevert({ title: 'Revert "The wall by author"' })).toBe(true);
    expect(isRevert({ title: "The wall again", body: "Some words.\n\nThis reverts commit 0123456789abcdef0123456789abcdef01234567." })).toBe(true);
    expect(isRevert({ title: "The wall again", body: "Reverts Maxciev/armarius#120" })).toBe(true);
    expect(isRevert({ title: "Undo reverts the last change", body: "It reverts #12 in words only, and this reverts commit nothing." })).toBe(false);
    expect(isRevert({ title: "No text", body: null })).toBe(false);
  });

  it("counts the pull requests of a week by the day they were merged", () => {
    const week = weeksTo(at("2026-12-31T10:00:00"), 1)[0];
    const pulls = [
      pull(1, "2026-12-27T22:00:00", "2026-12-28T00:00:00"), // two hours, merged at the first second of the week
      pull(2, "2026-12-29T10:00:00", "2026-12-29T10:30:00"),
      pull(3, "2026-12-30T10:00:00", "2026-12-30T11:00:00", 'Revert "Change 2"'),
      pull(4, "2026-12-20T10:00:00", "2026-12-27T23:59:59"), // the week before
    ];
    expect(pullsOf(pulls, week)).toEqual({ merged: 3, medianHours: 1, ninthTenthHours: 2, reverts: [3] });
    expect(pullsOf([], week)).toEqual({ merged: 0, medianHours: null, ninthTenthHours: null, reverts: [] });
  });
});

describe("what CI said of main", () => {
  it("takes a run for a verdict only when it ended green, or red with a job that failed", () => {
    expect(verdict(ran("2026-12-29T10:00:00", "success"))).toBe("success");
    expect(verdict(ran("2026-12-29T10:00:00", "failure", { failedJobs: ["checks"] }))).toBe("failure");
    // its jobs could not be asked for: it stays red, as GitHub says
    expect(verdict(ran("2026-12-29T10:00:00", "failure"))).toBe("failure");
    // GitHub had no Mac to lend: the job was stopped, and nothing failed
    expect(verdict(ran("2026-12-29T10:00:00", "failure", { failedJobs: [] }))).toBeNull();
    expect(verdict(ran("2026-12-29T10:00:00", "cancelled"))).toBeNull();
    expect(verdict({ ...ran("2026-12-29T10:00:00", null), status: "in_progress" })).toBeNull();
  });

  const runs = [
    ran("2026-12-29T16:00:00", "success", { attempt: 2 }),
    ran("2026-12-29T10:00:00", "success"),
    ran("2026-12-29T12:00:00", "failure", { failedJobs: ["checks"] }),
    ran("2026-12-29T13:00:00", "cancelled"),
    ran("2026-12-29T14:00:00", "failure", { failedJobs: ["checks", "linux"] }),
    ran("2026-12-29T15:00:00", "failure", { failedJobs: [] }),
    ran("2026-12-30T10:00:00", "failure", { failedJobs: ["linux"] }),
  ];

  it("says each time main turned red, once, with the hours until the next green", () => {
    expect(turnedRed(runs)).toEqual([
      // known red at 13:00, green again at 17:00
      { at: "2026-12-29T12:00:00Z", sha: "20261229120000abcdef", title: "Merge at 2026-12-29T12:00:00", jobs: ["checks"], hours: 4 },
      { at: "2026-12-30T10:00:00Z", sha: "20261230100000abcdef", title: "Merge at 2026-12-30T10:00:00", jobs: ["linux"], hours: null },
    ]);
    expect(turnedRed([])).toEqual([]);
  });

  it("counts a week", () => {
    const week = weeksTo(at("2026-12-31T10:00:00"), 1)[0];
    expect(runsOf(runs, week)).toEqual({ green: 2, red: 3, noVerdict: 2, ranAgain: 1, turnedRed: 2 });
  });
});

describe("what waits", () => {
  const text = [
    "## A. À décider",
    "- [x] **A1 [M]** Fait.",
    `- [ ] **A9 [M]** ${DECISION} La 1.0 sort-elle avec eux ? **Recommandé :** oui. **Si oui :** une session mesure \`main\`.`,
    `- [ ] **F16 [M]** ${DECISION} Un assistant lit-il vos champs ? **Recommandé :** non.`,
    "- [ ] **D1 [M]** Installée par-dessus : « Quoi de neuf » une fois.",
    "- [ ] **C7 [S]** `window-run pages` en entier.",
    "- [ ] **B7 [T]** Les 15 langues sans lecteur.",
    "Une phrase qui cite - [ ] **Z1 [M]** au milieu.",
  ].join("\n");

  it("counts the open lines by who can tick them, and names the choices", () => {
    expect(waiting(text)).toEqual({ maintainer: ["A9", "F16", "D1"], session: ["C7"], tester: ["B7"], decisions: ["A9", "F16"], unready: ["F16"] });
  });

  // CLAUDE.md, "What waits for the maintainer": a choice is answered in one word
  it("finds every choice of the real checklist with what is recommended and what a yes sets off", () => {
    const real = waiting(readFileSync("docs/CHECKLIST-1.0.md", "utf8"));
    expect(real.maintainer.length).toBeGreaterThan(0);
    expect(real.unready).toEqual([]);
  });
});

describe("the report", () => {
  const now = at("2026-12-31T10:00:00");

  it("says unavailable, never 0, of what could not be read", () => {
    const found = report({ pulls: null, runs: null, checklist: null, now, count: 2 });
    expect(found.weeks).toEqual([
      { from: "2026-12-21", pulls: null, main: null },
      { from: "2026-12-28", pulls: null, main: null },
    ]);
    expect(found.turnedRed).toBeNull();
    expect(found.waiting).toBeNull();
    const words = render(found);
    expect(words.match(/unavailable/g)).toHaveLength(2 * 4 + 2 * 5 + 1);
    for (const line of words.split("\n").filter((each) => /^2026-/.test(each))) expect(line).toMatch(/^\S+(\s+unavailable)+$/);
  });

  it("writes what it read", () => {
    const pulls = [pull(7, "2026-12-29T10:00:00", "2026-12-29T10:30:00"), pull(8, "2026-12-22T10:00:00", "2026-12-22T13:00:00", 'Revert "Change 5"')];
    const runs = [ran("2026-12-29T10:00:00", "success"), ran("2026-12-29T12:00:00", "failure", { failedJobs: ["checks"] })];
    const checklist = `- [ ] **A9 [M]** ${DECISION} Avec eux ? **Recommandé :** oui. **Si oui :** une session mesure.\n- [ ] **C7 [S]** La tournée.`;
    const words = render(report({ pulls, runs, checklist, now, count: 2 }));
    expect(words).toContain("2026-12-21       1         3.0 h              3.0 h   1 (#8)");
    expect(words).toContain("2026-12-28       1         0.5 h              0.5 h        0");
    expect(words).toContain("2026-12-28      1    1           1          0           0");
    expect(words).toContain("2026-12-29  2026122  checks; no green verdict since  (Merge at 2026-12-29T12:00:00)");
    expect(words).toContain("the maintainer: 1 line, 1 of them a choice: A9");
    expect(words).not.toContain("does not say what is recommended");
    expect(words).not.toContain("Incomplete");
  });

  it("says when GitHub gave as many lines as it was asked for", () => {
    const pulls = Array.from({ length: 1000 }, (_, index) => pull(index + 1, "2026-12-29T10:00:00", "2026-12-29T10:30:00"));
    expect(render(report({ pulls, runs: [], checklist: "", now, count: 1 }))).toContain("Incomplete: GitHub was asked for 1000 pull requests at most");
  });
});
