// Diagnosis: the run's own question, "which programs did this one start?", put again and again.
import { spawn } from "node:child_process";
import { startedBy } from "./connector-run.mjs";
const log = console.log;
const child = spawn(process.execPath, ["-e", "require('child_process').spawn(process.execPath,['-e','setTimeout(()=>{},9e5)']);setTimeout(()=>{},9e5)"], { stdio: "ignore" });
await new Promise((go) => setTimeout(go, 2000));
const [times, wrong, until] = [[], [], performance.now() + 240_000];
while (performance.now() < until) {
  const lines = [];
  console.log = (...words) => lines.push(words.join(" "));
  const from = performance.now();
  const found = startedBy(child.pid);
  console.log = log;
  times.push(Math.round(performance.now() - from));
  if (found.length !== 1 || lines.length > 1) wrong.push([times.length, times.at(-1), found, lines]);
}
times.sort((a, b) => a - b);
log(`asked ${times.length} times: ${times[0]} to ${times.at(-1)} ms, median ${times[times.length >> 1]}; not one program: ${wrong.length}`);
for (const one of wrong) log(JSON.stringify(one));
process.exit(0);
