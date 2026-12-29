// Diagnosis, never to merge: a relay given the number of a program that ended and left another behind.
import { spawn } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { Assistant, startedBy } from "./connector-run.mjs";
import { startedBy as before } from "./old-run.mjs";
const [app, out] = process.argv.slice(2);
const [data, library] = [join(out, "data"), join(out, "library")];
for (const folder of [data, library]) mkdirSync(folder, { recursive: true });
writeFileSync(join(data, "config.json"), JSON.stringify({ importedAt: 1, libraryFolder: library }));
writeFileSync(join(data, "settings.json"), JSON.stringify({ watchFrequency: "off", connector: { on: true, areas: { library: true } } }));
const gone = new Set();
await Promise.all(Array.from({ length: 150 }, () => new Promise((done) => {
  const parent = spawn("cmd", ["/c", "start /b ping -n 900 127.0.0.1 >nul"], { stdio: "ignore" });
  parent.on("exit", () => { gone.add(parent.pid); done(); });
})));
console.log(`${gone.size} programs ended, each leaving a ping`);
const until = Date.now() + 5 * 60_000;
let [relays, met] = [0, 0];
while (Date.now() < until && met < 5) {
  const some = await Promise.all(Array.from({ length: 10 }, () => Assistant.start(app, { data })));
  for (const relay of some) {
    relays++;
    if (!gone.has(relay.child.pid)) continue;
    met++;
    console.log(`relay ${relays} was given ${relay.child.pid}: before ${JSON.stringify(before(relay.child.pid))}, now ${JSON.stringify(startedBy(relay.child.pid))}`);
  }
  await Promise.all(some.map((relay) => relay.leave()));
}
console.log(`${relays} relays, ${met} with a number given again`);
process.exit(0);
