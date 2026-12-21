// TEMPORARY: the site in Safari, seen by the driver and by the screen
import { spawn, spawnSync } from "node:child_process";
import { createServer } from "node:http";
import { existsSync, mkdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { extname, join } from "node:path";
const [site, out] = process.argv.slice(2);
mkdirSync(out, { recursive: true });
const sleep = (ms) => new Promise((d) => setTimeout(d, ms));
const T = { ".html": "text/html", ".js": "text/javascript", ".mjs": "text/javascript", ".css": "text/css", ".json": "application/json", ".svg": "image/svg+xml", ".jpg": "image/jpeg", ".png": "image/png", ".woff2": "font/woff2", ".wasm": "application/wasm" };
createServer((q, r) => {
  const p = new URL(q.url, "http://h").pathname; const f = join(site, p === "/" ? "index.html" : decodeURIComponent(p));
  if (!existsSync(f) || !statSync(f).isFile()) return r.writeHead(404).end();
  r.writeHead(200, { "Content-Type": T[extname(f)] ?? "application/octet-stream" }).end(readFileSync(f));
}).listen(8123);
const base = "http://127.0.0.1:4470";
spawn("safaridriver", ["-p", "4470"], { stdio: "inherit" });
await sleep(2000);
const ask = async (method, path, body) => (await (await fetch(base + path, { method, body: method === "POST" ? JSON.stringify(body ?? {}) : undefined })).json()).value;
const { sessionId, capabilities } = await ask("POST", "/session", { capabilities: { alwaysMatch: { browserName: "safari" } } });
console.log("visible Safari", capabilities.browserVersion);
const S = `/session/${sessionId}`;
const js = (script) => ask("POST", `${S}/execute/sync`, { script, args: [] });
const look = async (name) => {
  console.log("visible", name, JSON.stringify(await js(`const r=(s)=>{const e=document.querySelector(s);if(!e)return null;const b=e.getBoundingClientRect();return [b.x,b.y,b.width,b.height,getComputedStyle(e).opacity,getComputedStyle(e).visibility].join(" ")};
   return {vis:document.visibilityState,inner:[innerWidth,innerHeight],scroll:[scrollX,scrollY,document.body.scrollTop,document.getElementById("root").scrollTop],heights:[document.documentElement.scrollHeight,document.body.scrollHeight],app:r(".app"),main:r("main.content"),side:r(".sidebar, aside, nav"),parts:document.querySelectorAll(".settings-parts li").length,kids:[...document.body.children].map(e=>e.tagName+"."+e.className+" "+e.getBoundingClientRect().top),top:(document.elementFromPoint(300,300)||{}).className,text:document.body.innerText.slice(0,120)}`)));
  writeFileSync(`${out}/${name}-driver.png`, Buffer.from(await ask("GET", `${S}/screenshot`), "base64"));
  spawnSync("screencapture", ["-x", `${out}/${name}-screen.png`]);
};
await ask("POST", `${S}/window/rect`, { x: 0, y: 0, width: 1280, height: 900 });
await ask("POST", `${S}/url`, { url: "http://127.0.0.1:8123/" }); await sleep(4000);
await look("1-first");
await js(`localStorage.setItem("armarius.theme","dark")`); await ask("POST", `${S}/refresh`); await sleep(3000); await look("2-dark-again");
await js(`document.querySelector('[data-key="settings"], .sidebar-foot button, nav button:last-of-type')?.click()`); await sleep(1500); await look("3-settings");
await js(`document.documentElement.style.background="red"`); await sleep(500); await look("4-red");
await ask("DELETE", S);
process.exit(0);
