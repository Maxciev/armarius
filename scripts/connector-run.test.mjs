// @vitest-environment node
// The client of scripts/connector-run.mjs, against a program of the test's own standing for
// `Armarius --mcp`: what it writes in each revision, and what it takes for a fault.
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterAll, afterEach, beforeAll, describe, expect, it } from "vitest";
import { Assistant, Refused, startedBy } from "./connector-run.mjs";

const PROGRAM = `
const lines = require("node:readline").createInterface({ input: process.stdin });
const heard = [];
const say = (message) => process.stdout.write(JSON.stringify(message) + "\\n");
const value = (structuredContent, more = {}) => ({ content: [{ type: "text", text: JSON.stringify(structuredContent) }], structuredContent, ...more });
lines.on("line", (line) => {
  const { id, method, params } = JSON.parse(line);
  heard.push({ method, meta: params?._meta });
  if (id === undefined) return;
  const answers = {
    heard: () => value({ heard }),
    list: ({ cursor }) => value(cursor ? { books: [3] } : { books: [1, 2], next: "more" }),
    no: () => value({ code: "connectorAreaOff", detail: "library", message: "Ask the user." }, { isError: true }),
    other: () => ({ content: [{ type: "text", text: "{}" }], structuredContent: { not: "the same" } }),
    leave: () => process.exit(3),
  };
  if (method !== "tools/call") return say({ jsonrpc: "2.0", id, result: { hello: method } });
  say({ jsonrpc: "2.0", id, result: answers[params.name](params.arguments) });
});
lines.on("close", () => { process.stderr.write("bye\\n"); });
`;

let folder;
let program;
let assistant;
beforeAll(() => {
  folder = mkdtempSync(join(tmpdir(), "armarius-client-"));
  program = join(folder, "program.cjs");
  writeFileSync(program, PROGRAM);
});
afterEach(() => assistant?.child.kill());
afterAll(() => rmSync(folder, { recursive: true, force: true }));

const start = async (revision) => (assistant = await Assistant.start([process.execPath, program], { revision, name: "the test" }));

describe("the client of the runs", () => {
  it("says its version in each request in the revision of today, and opens with initialize in the one before", async () => {
    await start();
    const today = (await assistant.call("heard")).heard;
    expect(today.map((message) => message.method)).toEqual(["server/discover", "tools/call"]);
    expect(today[1].meta).toEqual({
      "io.modelcontextprotocol/protocolVersion": "2026-07-28",
      "io.modelcontextprotocol/clientInfo": { name: "the test", version: "1" },
      "io.modelcontextprotocol/clientCapabilities": {},
    });
    assistant.child.kill();
    await start("2025-11-25");
    const before = (await assistant.call("heard")).heard;
    expect(before.map((message) => message.method)).toEqual(["initialize", "notifications/initialized", "tools/call"]);
    expect(before[2].meta).toBeUndefined();
  });

  it("reads a list to its end, and tells a refusal from an answer", async () => {
    await start();
    expect(await assistant.list("list", {}, "books")).toEqual({ items: [1, 2, 3], pages: 2 });
    expect(await assistant.refusal("no")).toBe("connectorAreaOff: library");
    await expect(assistant.call("no")).rejects.toBeInstanceOf(Refused);
    await expect(assistant.refusal("list")).rejects.toThrow("list {} answered");
    await expect(assistant.call("other")).rejects.toThrow("the text is not the value");
  });

  it("says that the relay ended rather than wait for its answer", async () => {
    await start();
    await expect(assistant.call("leave")).rejects.toThrow("the relay ended (3) before it answered tools/call");
  });
});

describe("the programs a program started", () => {
  const windows = process.platform === "win32";
  // (PowerShell takes up to five seconds to answer on a busy computer)
  const slow = 60_000;

  it(
    "are named by the system, and none is an answer",
    async () => {
      await start();
      expect(startedBy(process.pid)).toContainEqual({ pid: assistant.child.pid, name: expect.any(String) });
      expect(startedBy(assistant.child.pid)).toEqual([]);
    },
    slow,
  );

  it("are not those of an ended one whose number Windows gave again", () => {
    // (vctip.exe, left by the build: its parent had the number 12 before the relay)
    const relay = "12 4 2026-12-29T08:15:40.1000000Z Armarius.exe";
    const left = "6540 12 2026-12-29T08:07:02.3000000Z vctip.exe";
    const its = "31 12 2026-12-29T08:15:41.0000000Z Armarius.exe";
    const said = (...lines) => ({ status: 0, stdout: [...lines, "asked", ""].join("\r\n"), stderr: "" });
    expect(startedBy(12, said(relay, left), true)).toEqual([]);
    expect(startedBy(12, said(left, its, relay), true)).toEqual([{ pid: 31, name: "Armarius.exe" }]);
    // (the relay ended: nothing says when it began, and what it left is closed all the same)
    expect(startedBy(12, said(its), true)).toEqual([{ pid: 31, name: "Armarius.exe" }]);
  });

  it("are not taken for none when the system could not say", () => {
    // (an answer of nothing at all: docs/JOURNAL.md, 2026-12-29)
    expect(() => startedBy(12, { status: 0, stdout: "", stderr: "" })).toThrow(/could not say which programs 12 started \(0\): it said nothing/);
    expect(() => startedBy(12, { status: 1, stdout: "", stderr: "Quota violation\n" })).toThrow("(1): Quota violation");
    expect(() => startedBy(12, { status: null, signal: null, stdout: null, stderr: null, error: new Error("spawnSync ENOENT") })).toThrow("spawnSync ENOENT");
  });

  it.runIf(windows)(
    "are asked so that a failure of PowerShell's own is heard",
    () => {
      expect(() => startedBy("x y")).toThrow(/^PowerShell could not say which programs x y started \(1\): \S/);
    },
    slow,
  );
});
