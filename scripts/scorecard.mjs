// Says, week by week, how the work goes through: the pull requests merged into main and how long
// each stayed open, those that take another back, what the workflow "CI" said of main, and what
// waits for somebody in docs/CHECKLIST-1.0.md.
//
//   node scripts/scorecard.mjs           the last four weeks
//   node scripts/scorecard.mjs 8         the last eight
//   node scripts/scorecard.mjs --json    the same figures, for a program
//
// It reads GitHub through `gh` and writes nothing. A figure it could not read is said
// "unavailable", never 0. It is run by hand: nothing in the workflows waits for it.
//
// What its figures are, and are not:
// - a week starts on Monday at 00:00 UTC, and the last one is not over;
// - "open" is from the pull request's creation to its merge, the wait for the checks included;
// - a revert is known by its title ("Revert ...") or by the line GitHub writes in its text; one
//   made by hand under another title is not seen;
// - of main, a run of "CI" is a verdict when it ended green, or red with a job that failed or ran
//   out of time. A run stopped by the next merge says nothing, and neither does one GitHub calls
//   failed whose jobs were only stopped (the Mac job, when GitHub had no Mac to lend: 51 of the 76
//   "failed" runs of the four weeks to 2026-12-31). "Run again" counts every run that needed a second attempt,
//   whatever the cause: a test that fails now and then, or GitHub without a runner;
// - "turned red" is a red verdict that follows a green one, and its hours end at the next green.
//   The job that failed is named: `checks` and `budgets` were green on the pull request, and
//   `linux` and `linux-budgets` run on main alone.

import { execFile, execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";
import { promisify } from "node:util";

const run = promisify(execFile);

const DAY = 86_400_000;
const WEEK = 7 * DAY;
const HOUR = 3_600_000;
/** The most `gh` is asked for at once: a window that reaches it is said incomplete. */
export const LIMIT = 1000;
const CHECKLIST = "docs/CHECKLIST-1.0.md";
/** What a line of the checklist starts with when the maintainer has to choose (CLAUDE.md, "What waits for the maintainer"). */
export const DECISION = "**À décider.**";
/** What such a line says besides its question. */
export const DECISION_PARTS = ["**Recommandé :**", "**Si oui :**"];

/** The Monday, at 00:00 UTC, of the week `date` is in. */
export function monday(date) {
  const day = Date.UTC(date.getUTCFullYear(), date.getUTCMonth(), date.getUTCDate());
  return new Date(day - ((date.getUTCDay() + 6) % 7) * DAY);
}

/** The last `count` weeks, the oldest first; the last one holds `now`. */
export function weeksTo(now, count) {
  const last = monday(now).getTime();
  return Array.from({ length: count }, (_, index) => {
    const from = last - (count - 1 - index) * WEEK;
    return { from: new Date(from), to: new Date(from + WEEK) };
  });
}

const sorted = (values) => [...values].sort((a, b) => a - b);

/** The middle value, or `null` of nothing. */
export function median(values) {
  if (!values.length) return null;
  const order = sorted(values);
  const half = order.length >> 1;
  return order.length % 2 ? order[half] : (order[half - 1] + order[half]) / 2;
}

/** The value nine in ten are at or under, or `null` of nothing. */
export function ninthTenth(values) {
  if (!values.length) return null;
  return sorted(values)[Math.ceil(values.length * 0.9) - 1];
}

/** Whether a pull request takes another back: its title, or the line GitHub writes in its text. */
export function isRevert({ title = "", body = "" }) {
  return /^revert\b/i.test(title.trim()) || /^This reverts commit [0-9a-f]{7,40}/m.test(body ?? "") || /^Reverts (\S+\/\S+)?#\d+/m.test(body ?? "");
}

const within = (iso, { from, to }) => {
  const at = Date.parse(iso);
  return at >= from.getTime() && at < to.getTime();
};

/** The pull requests merged in a week: how many, how long open (hours), and those that take another back. */
export function pullsOf(pulls, week) {
  const mine = pulls.filter((pull) => within(pull.mergedAt, week));
  const hours = mine.map((pull) => (Date.parse(pull.mergedAt) - Date.parse(pull.createdAt)) / HOUR);
  return {
    merged: mine.length,
    medianHours: median(hours),
    ninthTenthHours: ninthTenth(hours),
    reverts: mine
      .filter(isRevert)
      .map((pull) => pull.number)
      .sort((a, b) => a - b),
  };
}

/**
 * What a run says of main: "success", "failure" or `null`. `failedJobs` holds the names of its
 * jobs that failed or ran out of time, when they were asked for: with none, the run was only stopped.
 */
export function verdict(run) {
  if (run.status !== "completed") return null;
  if (run.conclusion === "success") return "success";
  if (run.conclusion !== "failure") return null;
  return Array.isArray(run.failedJobs) && !run.failedJobs.length ? null : "failure";
}
const byStart = (runs) => [...runs].sort((a, b) => Date.parse(a.createdAt) - Date.parse(b.createdAt));

/**
 * Each time main turned red: the first red verdict after a green one (or the first of the window),
 * with the hours until the next green verdict, `null` while it is still red.
 */
export function turnedRed(runs) {
  const verdicts = byStart(runs).filter(verdict);
  const turns = [];
  let open = null;
  for (const run of verdicts) {
    if (verdict(run) === "failure") {
      if (!open) {
        open = { at: run.createdAt, sha: run.headSha, title: run.displayTitle, jobs: run.failedJobs ?? null, knownAt: run.updatedAt, hours: null };
        turns.push(open);
      }
    } else if (open) {
      open.hours = Math.max(0, (Date.parse(run.updatedAt) - Date.parse(open.knownAt)) / HOUR);
      open = null;
    }
  }
  return turns.map(({ at, sha, title, jobs, hours }) => ({ at, sha, title, jobs, hours }));
}

/** What "CI" said of main in a week. */
export function runsOf(runs, week, turns = turnedRed(runs)) {
  const mine = runs.filter((run) => within(run.createdAt, week));
  return {
    green: mine.filter((run) => verdict(run) === "success").length,
    red: mine.filter((run) => verdict(run) === "failure").length,
    noVerdict: mine.filter((run) => !verdict(run)).length,
    ranAgain: mine.filter((run) => (run.attempt ?? 1) > 1).length,
    turnedRed: turns.filter((turn) => within(turn.at, week)).length,
  };
}

/** The open lines of the checklist by who can tick them, and those where the maintainer has to choose. */
export function waiting(text) {
  const open = { M: [], S: [], T: [] };
  const decisions = [];
  const unready = [];
  for (const line of text.split(/\r?\n/)) {
    const found = /^- \[ \] \*\*(\S+) \[([MST])\]\*\*(.*)$/.exec(line);
    if (!found) continue;
    const [, id, who, rest] = found;
    open[who].push(id);
    if (who !== "M" || !rest.includes(DECISION)) continue;
    decisions.push(id);
    if (!DECISION_PARTS.every((part) => rest.includes(part))) unready.push(id);
  }
  return { maintainer: open.M, session: open.S, tester: open.T, decisions, unready };
}

/** The whole report: `pulls`, `runs` or `checklist` is `null` when it could not be read. */
export function report({ pulls, runs, checklist, now, count = 4 }) {
  const turns = runs ? turnedRed(runs) : null;
  const since = weeksTo(now, count)[0].from;
  return {
    to: now.toISOString(),
    weeks: weeksTo(now, count).map((week) => ({
      from: week.from.toISOString().slice(0, 10),
      pulls: pulls ? pullsOf(pulls, week) : null,
      main: runs ? runsOf(runs, week, turns) : null,
    })),
    turnedRed: turns ? turns.filter((turn) => Date.parse(turn.at) >= since.getTime()) : null,
    // (a list as long as what was asked for may have lost its oldest lines)
    incomplete: [pulls?.length >= LIMIT && "pull requests", runs?.length >= LIMIT && "runs"].filter(Boolean),
    waiting: checklist === null ? null : waiting(checklist),
  };
}

const NONE = "unavailable";
const hours = (value) => (value === null ? "-" : `${value.toFixed(1)} h`);

function table(rows) {
  const widths = rows[0].map((_, column) => Math.max(...rows.map((row) => String(row[column]).length)));
  return rows.map((row) => row.map((cell, column) => (column ? String(cell).padStart(widths[column]) : String(cell).padEnd(widths[column]))).join("  ")).join("\n");
}

/** The report in words. */
export function render(found) {
  const out = [`Armarius, ${found.weeks.length} weeks to ${found.to.slice(0, 10)} (UTC; a week starts on Monday, and the last one is not over)`, ""];

  out.push("Pull requests merged into main");
  out.push(
    table([
      ["week of", "merged", "open: median", "nine in ten under", "reverts"],
      ...found.weeks.map(({ from, pulls }) =>
        pulls
          ? [
              from,
              pulls.merged,
              hours(pulls.medianHours),
              hours(pulls.ninthTenthHours),
              pulls.reverts.length ? `${pulls.reverts.length} (${pulls.reverts.map((number) => `#${number}`).join(", ")})` : 0,
            ]
          : [from, NONE, NONE, NONE, NONE],
      ),
    ]),
  );

  out.push("", 'What the workflow "CI" said of main');
  out.push(
    table([
      ["week of", "green", "red", "turned red", "run again", "no verdict"],
      ...found.weeks.map(({ from, main }) => (main ? [from, main.green, main.red, main.turnedRed, main.ranAgain, main.noVerdict] : [from, NONE, NONE, NONE, NONE, NONE])),
    ]),
  );
  for (const turn of found.turnedRed ?? []) {
    const jobs = turn.jobs ? turn.jobs.join(", ") : `its jobs: ${NONE}`;
    const until = turn.hours === null ? "no green verdict since" : `green again ${hours(turn.hours)} later`;
    out.push(`  ${turn.at.slice(0, 10)}  ${turn.sha.slice(0, 7)}  ${jobs}; ${until}  (${turn.title})`);
  }
  if (found.incomplete.length) out.push("", `Incomplete: GitHub was asked for ${LIMIT} ${found.incomplete.join(" and ")} at most, and gave as many. The oldest weeks may lack some.`);

  out.push("", `What waits (${CHECKLIST})`);
  if (!found.waiting) out.push(`  ${NONE}`);
  else {
    const { maintainer, session, tester, decisions, unready } = found.waiting;
    const lines = (ids) => `${ids.length} ${ids.length === 1 ? "line" : "lines"}`;
    out.push(`  the maintainer: ${lines(maintainer)}, ${decisions.length} of them a choice${decisions.length ? `: ${decisions.join(", ")}` : ""}`);
    if (unready.length) out.push(`  a choice that does not say what is recommended, or what a yes sets off: ${unready.join(", ")}`);
    out.push(`  a session: ${lines(session)}`, `  a tester: ${lines(tester)}`);
  }
  return out.join("\n");
}

/** What `gh` answers, or `null` when it could not be asked. */
async function gh(...args) {
  try {
    return JSON.parse((await run("gh", args, { encoding: "utf8", maxBuffer: 256 * 1024 * 1024 })).stdout);
  } catch (error) {
    console.error(
      `gh ${args.slice(0, 2).join(" ")}: ${
        String(error.stderr || error.message)
          .trim()
          .split(/\r?\n/)[0]
      }`,
    );
    return null;
  }
}

/** Writes in each run GitHub calls failed the names of its jobs that failed or ran out of time, eight runs at a time. */
async function withFailedJobs(runs) {
  const red = runs.filter((each) => each.conclusion === "failure");
  for (let start = 0; start < red.length; start += 8) {
    await Promise.all(
      red.slice(start, start + 8).map(async (each) => {
        const found = await gh("run", "view", String(each.databaseId), "--json", "jobs");
        // (not known: the run stays red, as GitHub says)
        if (found) each.failedJobs = found.jobs.filter((job) => job.conclusion === "failure" || job.conclusion === "timed_out").map((job) => job.name);
      }),
    );
  }
}

async function main() {
  const args = process.argv.slice(2);
  const count = Number(args.find((arg) => /^\d+$/.test(arg)) ?? 4);
  if (!(count >= 1 && count <= 52)) {
    console.error("The number of weeks is between 1 and 52.");
    process.exit(1);
  }
  const now = new Date();
  const since = weeksTo(now, count)[0].from.toISOString().slice(0, 10);
  const pulls = await gh("pr", "list", "--state", "merged", "--base", "main", "--limit", String(LIMIT), "--search", `merged:>=${since}`, "--json", "number,title,body,createdAt,mergedAt");
  // (the week before too: whether the first red verdict of the window follows a green one)
  const before = new Date(Date.parse(since) - WEEK).toISOString().slice(0, 10);
  const fields = "databaseId,attempt,conclusion,status,createdAt,updatedAt,headSha,displayTitle";
  const runs = await gh("run", "list", "--branch", "main", "--workflow", "ci.yml", "--event", "push", "--limit", String(LIMIT), "--created", `>=${before}`, "--json", fields);
  let checklist = null;
  try {
    const root = execFileSync("git", ["rev-parse", "--show-toplevel"], { encoding: "utf8" }).trim();
    checklist = readFileSync(`${root}/${CHECKLIST}`, "utf8");
  } catch {
    // (said "unavailable" by the report)
  }
  if (runs) await withFailedJobs(runs);
  const found = report({ pulls, runs, checklist, now, count });
  console.log(args.includes("--json") ? JSON.stringify(found, null, 2) : render(found));
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) await main();
