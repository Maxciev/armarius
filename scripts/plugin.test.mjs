// @vitest-environment node
// The plugin for Claude's directory (plugins/armarius): the one program it holds, which starts the
// Armarius that said where it is, and its files as the directory asks for them
// (claude.com/docs/plugins/pre-submission-checklist, read on 2027-01-01).
import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import { carry, dataFolder, plan, said } from "../plugins/armarius/server.mjs";

const PLUGIN = "plugins/armarius";
const SERVER = join(PLUGIN, "server.mjs");

let folder;
beforeAll(() => (folder = mkdtempSync(join(tmpdir(), "armarius-plugin-"))));
afterAll(() => rmSync(folder, { recursive: true, force: true }));

describe("where Armarius says it is", () => {
  it("is read in the data folder, found as Armarius finds it", () => {
    expect(dataFolder("win32", { APPDATA: "C:\\Users\\ada\\AppData\\Roaming" }, "C:\\Users\\ada")).toBe("C:\\Users\\ada\\AppData\\Roaming\\app.armarius");
    // started with a handful of variables, as an assistant may start it
    expect(dataFolder("win32", {}, "C:\\Users\\ada")).toBe("C:\\Users\\ada\\AppData\\Roaming\\app.armarius");
    expect(dataFolder("darwin", {}, "/Users/ada")).toBe("/Users/ada/Library/Application Support/app.armarius");
    expect(dataFolder("linux", {}, "/home/ada")).toBe("/home/ada/.local/share/app.armarius");
    expect(dataFolder("linux", { XDG_DATA_HOME: "/data" }, "/home/ada")).toBe("/data/app.armarius");
    expect(dataFolder("linux", { XDG_DATA_HOME: "not/whole" }, "/home/ada")).toBe("/home/ada/.local/share/app.armarius");
    expect(dataFolder("linux", { ARMARIUS_DATA_DIR: "/a trial" }, "/home/ada")).toBe("/a trial");
  });

  it("is a whole path, or nothing", () => {
    // as Armarius writes it (`hosts::tell_where`)
    expect(said("win32", '{"program":"C:\\\\Program Files\\\\Armarius\\\\Armarius.exe"}')).toBe("C:\\Program Files\\Armarius\\Armarius.exe");
    expect(said("darwin", '{"program":"/Applications/Armarius.app/Contents/MacOS/Armarius"}')).toBe("/Applications/Armarius.app/Contents/MacOS/Armarius");
    expect(said("linux", '{"program":"/home/ada/Armarius.AppImage"}')).toBe("/home/ada/Armarius.AppImage");
    // a name the system would look for where it pleases, another thing than a text, a file cut short
    for (const nothing of [
      '{"program":"Armarius"}',
      '{"program":"./Armarius"}',
      '{"program":["/usr/bin/Armarius"]}',
      '{"program":""}',
      "{}",
      "null",
      '"/usr/bin/Armarius"',
      '{"program":"/usr/bin/Arm',
      "",
    ]) {
      expect(said("linux", nothing), nothing).toBeNull();
    }
    expect(said("linux", '{"program":"C:\\\\Armarius.exe"}')).toBeNull();
    expect(said("win32", '{"program":"Armarius.exe"}')).toBeNull();
  });
});

describe("what the plugin starts", () => {
  const DATA = "C:\\Users\\ada\\AppData\\Roaming\\app.armarius";
  const WHERE = `${DATA}\\connector.json`;
  const PROGRAM = "D:\\Books\\Armarius\\Armarius.exe";
  const HERE = JSON.stringify({ program: PROGRAM });
  const of = (env, files) => plan({ platform: "win32", env, home: "C:\\Users\\ada", exists: (path) => path in files, read: (path) => files[path] || null });

  it("starts the Armarius that said where it is, wherever that is", () => {
    expect(of({}, { [DATA]: "", [WHERE]: HERE, [PROGRAM]: "" })).toEqual({ program: PROGRAM });
  });

  it("starts nothing of an Armarius that said nothing: one from before the connector would open its window", () => {
    // installed where its installer puts it, its settings saying the connector is on: not enough
    const old = {
      [DATA]: "",
      [`${DATA}\\settings.json`]: '{"connector": {"on": true}}',
      "C:\\Users\\ada\\AppData\\Local\\Armarius\\Armarius.exe": "",
      "C:\\Program Files\\Armarius\\Armarius.exe": "",
    };
    expect(of({ LOCALAPPDATA: "C:\\Users\\ada\\AppData\\Local", ProgramFiles: "C:\\Program Files" }, old)).toMatchObject({ code: "connectorOff", why: expect.stringContaining("Settings, Assistant") });
    expect(of({}, { [DATA]: "", [WHERE]: "{", [PROGRAM]: "" })).toMatchObject({ code: "connectorOff" });
  });

  it("says that Armarius is not there, and where to get it", () => {
    expect(of({}, {})).toMatchObject({ code: "connectorNoProgram", why: expect.stringContaining("https://armarius.app") });
    // moved or removed since it said where it was
    expect(of({}, { [DATA]: "", [WHERE]: HERE })).toMatchObject({ code: "connectorNoProgram", why: expect.stringContaining(PROGRAM) });
  });

  it("reads the data folder Armarius was told of", () => {
    const told = { ARMARIUS_DATA_DIR: "D:\\a trial" };
    expect(of(told, { [DATA]: "", [WHERE]: HERE, [PROGRAM]: "" })).toMatchObject({ code: "connectorNoProgram" });
    expect(of(told, { "D:\\a trial": "", "D:\\a trial\\connector.json": HERE, [PROGRAM]: "" })).toEqual({ program: PROGRAM });
  });
});

describe("the program as an assistant starts it", () => {
  // the data folder is the test's own: an Armarius of this computer is neither found nor started
  const data = () => join(folder, "data");
  const started = () =>
    spawnSync(process.execPath, [SERVER], { env: { PATH: process.env.PATH, SystemRoot: process.env.SystemRoot, ARMARIUS_DATA_DIR: data() }, input: "", encoding: "utf8", timeout: 20_000 });
  const where = (program) => writeFileSync(join(data(), "connector.json"), JSON.stringify({ program }));

  it("says in one line that Armarius was never there, and ends with 1", () => {
    const ended = started();
    expect([ended.status, ended.stdout]).toEqual([1, ""]);
    expect(ended.stderr).toMatch(/^connectorNoProgram: Armarius was not found on this computer: .*\n$/);
  });

  it("says in one line that the connector is off, and starts nothing", () => {
    mkdirSync(data());
    const ended = started();
    expect([ended.status, ended.stdout]).toEqual([1, ""]);
    expect(ended.stderr).toMatch(/^connectorOff: .*Settings, Assistant\n$/);
  });

  it("says in one line that Armarius is no longer where it was", () => {
    where(join(folder, "gone", "Armarius.exe"));
    const ended = started();
    expect([ended.status, ended.stdout]).toEqual([1, ""]);
    expect(ended.stderr).toMatch(/^connectorNoProgram: Armarius is no longer at .*Armarius\.exe: open it once from where it is now\n$/);
  });

  it("starts the program with --mcp, and ends as it ends", () => {
    // Node stands for Armarius. It knows no `--mcp`: it says so and ends with 9, which shows what
    // it was started with
    where(process.execPath);
    const ended = started();
    expect(ended.stderr).toContain("--mcp");
    expect(ended.status).toBe(9);
  });
});

describe("what is started", () => {
  it("is given this program's own input and output, and its code is the one given back", () => {
    // (a program of the test's own standing for `Armarius --mcp`: it says again, in capitals, what it is given)
    const echo = 'process.stdin.on("data", (line) => process.stdout.write(String(line).toUpperCase())); process.stdin.on("end", () => process.exit(7));';
    const script = `import { carry } from ${JSON.stringify(new URL("../plugins/armarius/server.mjs", import.meta.url).href)}; process.exitCode = await carry(process.execPath, ["-e", ${JSON.stringify(echo)}]);`;
    const ended = spawnSync(process.execPath, ["--input-type=module", "-e", script], { input: '{"id":1}\n{"id":2}\n', encoding: "utf8", timeout: 20_000 });
    expect(ended.stdout).toBe('{"ID":1}\n{"ID":2}\n');
    expect(ended.status).toBe(7);
  });

  it("says that a program could not be started", async () => {
    const written = [];
    const write = process.stderr.write;
    process.stderr.write = (text) => written.push(text) > 0;
    try {
      expect(await carry(join(folder, "nothing", "Armarius"), ["--mcp"])).toBe(1);
    } finally {
      process.stderr.write = write;
    }
    expect(written.join("")).toMatch(/^io: Armarius could not be started: /);
  });
});

describe("the plugin's files, as the directory asks for them", () => {
  const read = (file) => JSON.parse(readFileSync(file, "utf8"));
  const manifest = read(join(PLUGIN, ".claude-plugin", "plugin.json"));

  it("names the plugin, its maker and its licence", () => {
    expect(manifest.name).toMatch(/^[a-z0-9]([a-z0-9-]{0,62}[a-z0-9])?$/);
    expect(manifest).toMatchObject({ name: "armarius", displayName: "Armarius", license: "GPL-3.0-or-later", author: { name: expect.any(String) } });
    expect(manifest.version).toMatch(/^\d+\.\d+\.\d+$/);
    expect(manifest.description.length).toBeGreaterThan(40);
    expect(existsSync(join(PLUGIN, manifest.icon))).toBe(true);
    // the licence is the repository's own, word for word
    expect(readFileSync(join(PLUGIN, "LICENSE"), "utf8")).toBe(readFileSync("LICENSE", "utf8"));
    // it reaches no host, and says so
    expect(manifest.network).toEqual({ hosts: [] });
    expect(readFileSync(SERVER, "utf8")).not.toMatch(/node:(https?|net|tls|dgram|dns)|fetch\(/);
  });

  it("starts one file of the plugin with plain arguments, and is given nothing else", () => {
    expect(read(join(PLUGIN, ".mcp.json"))).toEqual({ mcpServers: { armarius: { command: "node", args: ["${CLAUDE_PLUGIN_ROOT}/server.mjs"] } } });
    expect(existsSync(SERVER)).toBe(true);
  });

  it("has a page that says what it is, in more than forty words outside its code", () => {
    const page = readFileSync(join(PLUGIN, "README.md"), "utf8");
    expect(page.replace(/```[\s\S]*?```/g, "").split(/\s+/).length).toBeGreaterThan(40);
    // what it says of the program is what the program does, and how it is installed
    for (const word of [
      "connector.json",
      "%APPDATA%\\app.armarius",
      "~/Library/Application Support/app.armarius",
      "~/.local/share/app.armarius",
      "connectorNoProgram",
      "connectorOff",
      "/plugin install armarius --marketplace Maxciev/armarius",
    ]) {
      expect(page, word).toContain(word);
    }
  });

  it("holds text and a picture only, each small enough to be read", () => {
    const files = readdirSync(PLUGIN, { recursive: true }).filter((file) => statSync(join(PLUGIN, file)).isFile());
    expect(files.map((file) => file.replaceAll("\\", "/")).sort()).toEqual([".claude-plugin/plugin.json", ".mcp.json", "LICENSE", "README.md", "icon.png", "server.mjs"]);
    for (const file of files.filter((file) => !file.endsWith(".png"))) {
      expect(statSync(join(PLUGIN, file)).size, file).toBeLessThan(256 * 1024);
    }
  });

  it("is the one plugin of the repository's own list", () => {
    const market = read(join(".claude-plugin", "marketplace.json"));
    expect(market).toMatchObject({ name: "armarius", owner: { name: manifest.author.name } });
    expect(market.plugins).toEqual([{ name: manifest.name, source: `./${PLUGIN}`, description: manifest.description }]);
  });
});
