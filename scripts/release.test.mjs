// scripts/release.mjs, run as the maintainer runs it, in a child process: the release's notes
// (session 64 of the audit), written once in src/whatIsNew.json and refused when the version has
// none; and what `publish` takes from GitHub (session 75e), the run of the tag and no other.
// Nothing here builds, publishes or changes a file of the repository, nor asks the real GitHub: a
// stand-in answers for gh. The update key of a publication tried to its end is made for the test
// and thrown away with its folder; the real one is never read.
//
// Run by `pnpm test` (vitest) and by `node --test scripts/release.test.mjs` alike.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const vitest = process.env.VITEST ? await import("vitest") : null;
const runner = vitest ?? (await import("node:test"));
const { describe } = runner;
const afterAll = vitest ? vitest.afterAll : runner.after;
/** A test, given `ms` to finish. */
const it = (name, fn, ms = 20_000) => (vitest ? vitest.it(name, fn, ms) : runner.it(name, { timeout: ms }, fn));

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const SCRIPT = join(ROOT, "scripts", "release.mjs");
const work = mkdtempSync(join(tmpdir(), "armarius-release-test-"));
afterAll(() => rmSync(work, { recursive: true, force: true }));

/** release.mjs with these arguments: its exit code and what it said. The update key is not given. */
function release(args, extraEnv = {}) {
  const env = { ...process.env };
  delete env.TAURI_SIGNING_PRIVATE_KEY;
  delete env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD;
  delete env.ARMARIUS_GH_STANDIN;
  const run = spawnSync(process.execPath, [SCRIPT, ...args], { cwd: ROOT, env: { ...env, ...extraEnv }, encoding: "utf8" });
  return { code: run.status, said: `${run.stdout}${run.stderr}` };
}

let files = 0;
/** A notes file of its own, for one test. */
function notesFile(notes) {
  const file = join(work, `notes-${++files}.json`);
  writeFileSync(file, typeof notes === "string" ? notes : JSON.stringify(notes));
  return file;
}
/** An empty website, as publish asks for one. */
function newSite() {
  const site = join(work, `site-${++files}`);
  mkdirSync(site, { recursive: true });
  writeFileSync(join(site, "build.mjs"), "");
  return site;
}

const THREE = ["One.", "Two.", "Three."];
const TROIS = ["Un.", "Deux.", "Trois."];

/** The files prepare writes the version into, as they are now. */
function versionFiles() {
  return ["package.json", "src-tauri/tauri.conf.json", "src-tauri/Cargo.toml", "src-tauri/Cargo.lock"].map((f) => readFileSync(join(ROOT, f), "utf8"));
}

describe("release.mjs, the notes", () => {
  it("prepare refuses a version with no notes, and changes no file", () => {
    const before = versionFiles();
    const { code, said } = release(["prepare", "9.9.9"]);
    assert.equal(code, 1);
    assert.match(said, /no notes for 9\.9\.9 in src[\\/]whatIsNew\.json/);
    assert.deepEqual(versionFiles(), before);
  });

  it("publish refuses a version with no notes before anything else is asked (the key, GitHub)", () => {
    const { code, said } = release(["publish", "9.9.9", "--only", "macos", "--site", newSite()]);
    assert.equal(code, 1);
    assert.match(said, /no notes for 9\.9\.9/);
    assert.doesNotMatch(said, /password|signing key|gh /);
  });

  it("publishes one system when asked, Linux among them, and no other name", () => {
    const site = newSite();
    // (it goes past the system's name, and stops at the notes, before the key and GitHub)
    assert.match(release(["publish", "9.9.9", "--only", "linux", "--site", site]).said, /no notes for 9\.9\.9/);
    const { code, said } = release(["publish", "9.9.9", "--only", "beos", "--site", site]);
    assert.equal(code, 1);
    assert.match(said, /--only takes windows or macos or linux/);
  });

  it("refuses --notes: the notes are written once", () => {
    const { code, said } = release(["publish", "0.9.0", "--notes", "What changed"]);
    assert.equal(code, 1);
    assert.match(said, /--notes is gone/);
  });

  it("gives latest.json the English lines, one a line", () => {
    const { code, said } = release(["notes", "1.2.3", "--notes-file", notesFile({ "1.2.3": { en: THREE, fr: TROIS } })]);
    assert.equal(code, 0);
    assert.equal(said.trim(), "One.\nTwo.\nThree.");
  });

  it("gives 0.9.0 the lines it was published with", () => {
    const { code, said } = release(["notes", "0.9.0"]);
    assert.equal(code, 0);
    const written = JSON.parse(readFileSync(join(ROOT, "src", "whatIsNew.json"), "utf8"))["0.9.0"];
    assert.equal(said.trim(), written.en.join("\n"));
    assert.match(said, /^Beautiful, and for everyone/);
  });

  for (const [what, of, why] of [
    ["no French lines", { en: THREE }, /no "fr" lines/],
    ["two lines", { en: THREE.slice(0, 2), fr: TROIS.slice(0, 2) }, /2 English lines: 3 to 8/],
    ["nine lines", { en: [...THREE, ...THREE, ...THREE], fr: [...TROIS, ...TROIS, ...TROIS] }, /9 English lines: 3 to 8/],
    ["fewer lines in a language", { en: THREE, fr: TROIS, de: ["Eins."] }, /"de" has not as many lines/],
    ["an empty line", { en: ["One.", " ", "Three."], fr: TROIS }, /"en" has an empty line/],
  ]) {
    it(`refuses notes with ${what}`, () => {
      const { code, said } = release(["notes", "1.2.3", "--notes-file", notesFile({ "1.2.3": of })]);
      assert.equal(code, 1);
      assert.match(said, why);
    });
  }

  it("refuses a notes file it cannot read", () => {
    const { code, said } = release(["notes", "1.2.3", "--notes-file", notesFile("{ not json")]);
    assert.equal(code, 1);
    assert.match(said, /could not be read/);
  });
});

// ---------- publish, and the run it takes ----------

/**
 * A stand-in for gh: it answers from a world written as JSON (the tags, the runs of the release
 * workflow, what each kept), and writes each question it was asked in <world>.asked.
 */
const STAND_IN = `
import { appendFileSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
const worldFile = process.env.ARMARIUS_GH_WORLD;
const world = JSON.parse(readFileSync(worldFile, "utf8"));
const args = process.argv.slice(2);
appendFileSync(worldFile + ".asked", JSON.stringify(args) + "\\n");
const option = (name) => (args.includes(name) ? args[args.indexOf(name) + 1] : undefined);
const no = (said) => { process.stderr.write(said + "\\n"); process.exit(1); };
const runOf = (id) => world.runs.find((r) => String(r.databaseId) === String(id)) ?? no("HTTP 404: Not Found (run " + id + ")");
let m;
if (args[0] === "run" && args[1] === "list") {
  const runs = world.runs.filter((r) => r.headBranch === option("--branch") && (!option("--event") || r.event === option("--event")));
  console.log(JSON.stringify(runs.slice(0, Number(option("--limit") ?? 20)).map((r) => ({ databaseId: r.databaseId }))));
} else if (args[0] === "run" && args[1] === "view") {
  const run = runOf(args[2]);
  console.log(JSON.stringify(Object.fromEntries(option("--json").split(",").map((f) => [f, run[f]]))));
} else if (args[0] === "api" && (m = /^repos\\/\\{owner\\}\\/\\{repo\\}\\/commits\\/refs\\/tags\\/(.+)$/.exec(args[1]))) {
  if (!world.tags[m[1]]) no("No commit found for SHA: refs/tags/" + m[1] + " (HTTP 422)");
  console.log(world.tags[m[1]]);
} else if (args[0] === "api" && (m = /^repos\\/\\{owner\\}\\/\\{repo\\}\\/actions\\/runs\\/(\\d+)\\/artifacts$/.exec(args[1]))) {
  console.log(Object.keys(runOf(m[1]).kept).join("\\n"));
} else if (args[0] === "run" && args[1] === "download") {
  const files = runOf(args[2]).kept[option("--name")] ?? no("no artifact named " + option("--name"));
  for (const [name, text] of Object.entries(files)) {
    mkdirSync(dirname(join(option("--dir"), name)), { recursive: true });
    writeFileSync(join(option("--dir"), name), text);
  }
} else no("the stand-in does not know: gh " + args.join(" "));
`;

const TAG_COMMIT = "1111111aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const MAIN_COMMIT = "2222222bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const VERSION = "1.2.3";
const LINUX_FILES = { [`appimage/Armarius_${VERSION}_amd64.AppImage`]: "an AppImage of the trial", [`deb/Armarius_${VERSION}_amd64.deb`]: "a package of the trial" };
const ALL_JOBS = [
  { name: "windows", conclusion: "success", databaseId: 70 },
  { name: "macos-compile-1", conclusion: "success", databaseId: 71 },
  { name: "macos-compile-2", conclusion: "skipped", databaseId: 72 },
  { name: "macos", conclusion: "success", databaseId: 75 },
  { name: "linux", conclusion: "success", databaseId: 76 },
];
/** The jobs of a run whose Mac part ended so, the others as in ALL_JOBS. */
const macJobs = (conclusions) => ALL_JOBS.map((job) => (job.name in conclusions ? { ...job, conclusion: conclusions[job.name] } : job));
/** A run of the release workflow; by default the one the push of the tag started, finished. */
function aRun(databaseId, of = {}) {
  return {
    databaseId,
    workflowName: "Release",
    status: "completed",
    url: `https://github.com/a/stand-in/actions/runs/${databaseId}`,
    jobs: ALL_JOBS,
    event: "push",
    headBranch: `v${VERSION}`,
    headSha: TAG_COMMIT,
    kept: { "Armarius-signed": {}, "Armarius-macos": {}, "Armarius-linux": LINUX_FILES },
    ...of,
  };
}
/** A run started by hand on main, which the environment "release" lets sign: the review's case. */
const BY_HAND_ON_MAIN = aRun(902, { event: "workflow_dispatch", headBranch: "main", headSha: MAIN_COMMIT });

/** publish 1.2.3 against a world of runs: what it said, what it asked of gh, what the site holds. */
function publishAgainst(world, args, extraEnv = {}) {
  const worldFile = join(work, `world-${++files}.json`);
  writeFileSync(worldFile, JSON.stringify({ tags: { [`v${VERSION}`]: TAG_COMMIT }, ...world }));
  const standIn = join(work, "gh-stand-in.mjs");
  writeFileSync(standIn, STAND_IN);
  const site = newSite();
  const notes = notesFile({ [VERSION]: { en: THREE, fr: TROIS } });
  const result = release(["publish", VERSION, "--site", site, "--notes-file", notes, ...args], { ARMARIUS_GH_STANDIN: standIn, ARMARIUS_GH_WORLD: worldFile, ...extraEnv });
  const asked = existsSync(`${worldFile}.asked`)
    ? readFileSync(`${worldFile}.asked`, "utf8")
        .trim()
        .split("\n")
        .map((line) => JSON.parse(line))
    : [];
  const laidOut = existsSync(join(site, "releases")) ? readdirSync(join(site, "releases"), { recursive: true }).map(String) : [];
  return { ...result, asked, laidOut, site };
}
const downloaded = (asked) => asked.filter((a) => a[0] === "run" && a[1] === "download");

describe("release.mjs publish, the run of the tag", () => {
  it("refuses a run started by hand on main, before the key is asked and anything downloaded", () => {
    const { code, said, asked, laidOut } = publishAgainst({ runs: [aRun(901), BY_HAND_ON_MAIN] }, ["--run", "902"]);
    assert.equal(code, 1, said);
    assert.match(said, /run 902 is not the run of the tag v1\.2\.3/);
    assert.match(said, /started by hand, not by the push of the tag/);
    assert.match(said, /it built main, not the tag v1\.2\.3/);
    assert.match(said, /built the commit 2222222, and the tag v1\.2\.3 is the commit 1111111/);
    assert.doesNotMatch(said, /password|signing key/);
    assert.deepEqual(downloaded(asked), []);
    assert.deepEqual(laidOut, []);
  });

  it("refuses a run of the tag that built another commit (a tag moved since)", () => {
    const { code, said, asked } = publishAgainst({ runs: [aRun(903, { headSha: MAIN_COMMIT })] }, ["--only", "linux", "--run", "903"]);
    assert.equal(code, 1, said);
    assert.match(said, /built the commit 2222222, and the tag v1\.2\.3 is the commit 1111111/);
    assert.doesNotMatch(said, /started by hand|it built main/);
    assert.deepEqual(downloaded(asked), []);
  });

  it("refuses a run started by hand on the tag itself: only its push's run signs on its word", () => {
    const { code, said } = publishAgainst({ runs: [aRun(904, { event: "workflow_dispatch" })] }, ["--only", "linux", "--run", "904"]);
    assert.equal(code, 1, said);
    assert.match(said, /started by hand, not by the push of the tag/);
    assert.doesNotMatch(said, /it built main|the commit/);
  });

  it("takes, without --run, the run the push of the tag started, not the last one", () => {
    // the last run listed for the tag is one started by hand on it: it is passed over
    const world = { runs: [aRun(905, { event: "workflow_dispatch" }), aRun(906, { status: "in_progress" })] };
    const { code, said, asked } = publishAgainst(world, ["--only", "linux"]);
    assert.equal(code, 1, said);
    assert.match(said, /Run 906: the push of the tag v1\.2\.3, commit 1111111/);
    assert.match(said, /the build is not finished \(in_progress\)/);
    const listed = asked.find((a) => a[0] === "run" && a[1] === "list");
    assert.deepEqual([listed[listed.indexOf("--branch") + 1], listed[listed.indexOf("--event") + 1]], ["v1.2.3", "push"]);
  });

  it("when no Mac compiled the program, says to run its first attempt again, which asks for no approval", () => {
    const jobs = macJobs({ "macos-compile-1": "cancelled", "macos-compile-2": "cancelled", macos: "skipped" });
    const { code, said, asked } = publishAgainst({ runs: [aRun(910, { jobs, kept: { "Armarius-signed": {} } })] }, ["--only", "macos", "--run", "910"]);
    assert.equal(code, 1, said);
    assert.match(said, /the Mac application was not made \(skipped\); to make it: gh run rerun 910 --job 71 \(no Mac compiled the program: this asks for no approval/);
    assert.doesNotMatch(said, /--failed|password|signing key/);
    assert.deepEqual(downloaded(asked), []);
  });

  it("when the program was compiled but no Mac made the application, says to run the job macos again, approval and all", () => {
    const jobs = macJobs({ "macos-compile-1": "cancelled", "macos-compile-2": "success", macos: "cancelled" });
    const { code, said, asked } = publishAgainst({ runs: [aRun(911, { jobs, kept: { "Armarius-signed": {}, "Armarius-macos-program-2": {} } })] }, ["--only", "macos", "--run", "911"]);
    assert.equal(code, 1, said);
    assert.match(said, /the Mac application was not made \(cancelled\); to make it: gh run rerun 911 --job 75 \(the program is compiled: this asks for the approval again\)/);
    assert.deepEqual(downloaded(asked), []);
  });

  it("never takes the program compiled for the Mac, nor a Mac application made for trying, for the signed one", () => {
    const kept = { "Armarius-signed": {}, "Armarius-macos-program-1": {}, "Armarius-macos-trial": {} };
    const { code, said, asked } = publishAgainst({ runs: [aRun(912, { kept })] }, ["--only", "macos", "--run", "912"]);
    assert.equal(code, 1, said);
    assert.match(said, /not signed with the Developer ID/);
    assert.deepEqual(downloaded(asked), []);
  });

  it("refuses when the tag is not on GitHub, or the tag has no run of its push", () => {
    let { code, said } = publishAgainst({ tags: {}, runs: [aRun(907)] }, ["--only", "linux", "--run", "907"]);
    assert.equal(code, 1, said);
    assert.match(said, /the tag v1\.2\.3 is not on GitHub .*: push it first/);
    ({ code, said } = publishAgainst({ runs: [BY_HAND_ON_MAIN] }, ["--only", "linux"]));
    assert.equal(code, 1, said);
    assert.match(said, /no run of release\.yml started by the push of the tag v1\.2\.3/);
  });

  it("signs and lays out what the run of the tag built, with a key made for the trial", () => {
    // a key of its own, in a folder of its own, thrown away with it
    const keys = mkdtempSync(join(tmpdir(), "armarius-trial-key-"));
    try {
      const key = join(keys, "trial.key");
      const made = spawnSync("pnpm", ["tauri", "signer", "generate", "--ci", "-w", process.platform === "win32" ? `"${key}"` : key], {
        cwd: ROOT,
        env: { ...process.env, CI: "true" },
        encoding: "utf8",
        shell: process.platform === "win32",
      });
      assert.equal(made.status, 0, `${made.stdout}${made.stderr}`);
      const { code, said, asked, laidOut, site } = publishAgainst({ runs: [BY_HAND_ON_MAIN, aRun(908)] }, ["--only", "linux"], {
        TAURI_SIGNING_PRIVATE_KEY: key,
        TAURI_SIGNING_PRIVATE_KEY_PASSWORD: "",
      });
      assert.equal(code, 0, said);
      assert.match(said, /Run 908: the push of the tag v1\.2\.3, commit 1111111/);
      assert.deepEqual(
        downloaded(asked).map((a) => [a[2], a[a.indexOf("--name") + 1]]),
        [["908", "Armarius-linux"]],
      );
      assert.ok(laidOut.some((f) => f.endsWith("Armarius_1.2.3_amd64.AppImage")) && laidOut.some((f) => f.endsWith("Armarius_1.2.3_amd64.deb")), laidOut.join(", "));
      const latest = JSON.parse(readFileSync(join(site, "releases", "latest.json"), "utf8"));
      assert.equal(latest.version, VERSION);
      assert.ok(
        Object.values(latest.platforms).every((p) => p.signature.length > 100),
        "each file signed for the updater",
      );
    } finally {
      rmSync(keys, { recursive: true, force: true });
    }
  }, 90_000);
});
