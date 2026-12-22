// The mail server of a run or a trial, standing for the user's own: it takes every message Armarius
// sends and keeps it, and nothing goes any further. Armarius sends there, in clear and without
// signing in, when it is started with `ARMARIUS_MAIL_AT` set to the server's address
// (docs/MAIL.md, decision 8), an address of this computer and no other.
//
// `window-run.mjs pages` starts one of its own. By hand:
//
//   node scripts/mail-stand-in.mjs --keep <folder>
//
// writes each message taken into <folder> (`1.eml`) with the file it carried, until Ctrl+C.

import { mkdirSync, writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { basename, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { inflateRawSync } from "node:zlib";

const END = Buffer.from("\r\n.\r\n");

/**
 * Starts the server. `messages`: what it took, the oldest first, each as `opened` reads it. `next`,
 * when set, is what it does of the next message, once: "hang up" (the call ended in place of the
 * answer, the message being whole) or a refusal's line ("554 5.7.1 No"); such a message is kept in
 * `unanswered`, not in `messages`. `wait`: how long it takes to accept a message, in milliseconds.
 */
export async function mailStandIn() {
  const server = { at: "", messages: [], unanswered: [], next: null, wait: 0, close: () => listener.close() };
  const listener = createServer((call) => {
    const say = (line) => !call.destroyed && call.write(`${line}\r\n`);
    let waiting = Buffer.alloc(0);
    let from = "";
    let to = [];
    let data = false;
    const taken = (raw) => {
      const next = server.next;
      server.next = null;
      const message = { from, to, ...opened(raw), raw };
      (next ? server.unanswered : server.messages).push(message);
      [from, to] = ["", []];
      if (next === "hang up") call.destroy();
      else setTimeout(() => say(next ?? "250 2.0.0 Taken"), server.wait);
    };
    const heard = (line) => {
      const command = line.split(/[ :]/)[0].toUpperCase();
      const address = /<([^>]*)>/.exec(line)?.[1] ?? "";
      if (command === "EHLO") call.write("250-stand-in\r\n250-8BITMIME\r\n250 SIZE 100000000\r\n");
      else if (command === "MAIL") {
        [from, to] = [address, []];
        say("250 2.1.0 OK");
      } else if (command === "RCPT") {
        to.push(address);
        say("250 2.1.5 OK");
      } else if (command === "DATA") {
        data = true;
        say("354 Go ahead");
      } else if (command === "QUIT") {
        say("221 2.0.0 Bye");
        call.end();
      } else say(["HELO", "NOOP", "RSET"].includes(command) ? "250 2.0.0 OK" : "502 5.5.1 Not known");
    };
    call.on("error", () => {});
    call.on("data", (bytes) => {
      // (the end of a message may be cut between two arrivals: looked for from just before the new one)
      const known = Math.max(0, waiting.length - END.length);
      waiting = Buffer.concat([waiting, bytes]);
      for (let at = known; !call.destroyed; at = 0) {
        const end = waiting.indexOf(data ? END : "\r\n", at);
        if (end < 0) break;
        const whole = waiting.subarray(0, end);
        waiting = waiting.subarray(end + (data ? END.length : 2));
        if (data) {
          data = false;
          // (a line that began with a point was given a second one for the way)
          taken(Buffer.from(whole.toString("latin1").replace(/(^|\r\n)\.\./g, "$1."), "latin1"));
        } else heard(whole.toString("latin1"));
      }
    });
    say("220 stand-in ready");
  });
  await new Promise((done) => listener.listen(0, "127.0.0.1", done));
  server.at = `127.0.0.1:${listener.address().port}`;
  return server;
}

/** The headers of a message or of one of its parts, their names in small letters, and what follows them. */
function parted(text) {
  const end = text.indexOf("\r\n\r\n");
  const lines = text
    .slice(0, end)
    .replace(/\r\n[ \t]+/g, " ")
    .split("\r\n");
  const headers = Object.fromEntries(lines.map((line) => [line.slice(0, line.indexOf(":")).toLowerCase(), line.slice(line.indexOf(":") + 1).trim()]));
  return { headers, body: text.slice(end + 4) };
}

/** A header's words, those written as `=?utf-8?b?…?=` read. */
const words = (value) =>
  value
    .replace(/\?=\s+=\?/g, "?==?")
    .replace(/=\?utf-8\?([bq])\?([^?]*)\?=/gi, (_, how, text) =>
      how.toLowerCase() === "b" ? Buffer.from(text, "base64").toString() : Buffer.from(unquoted(text.replaceAll("_", " ")), "latin1").toString(),
    );

const unquoted = (text) => text.replace(/=\r\n/g, "").replace(/=([0-9A-F]{2})/gi, (_, hex) => String.fromCharCode(parseInt(hex, 16)));

const decoded = ({ headers, body }) => {
  const how = (headers["content-transfer-encoding"] ?? "").toLowerCase();
  return how === "base64" ? Buffer.from(body, "base64") : Buffer.from(how === "quoted-printable" ? unquoted(body) : body, "latin1");
};

/** The name of an attached file: `filename="…"`, or in the standard's pieces (`filename*0*=utf-8''…`). */
function fileName(disposition) {
  const pieces = [...disposition.matchAll(/filename\*(?:(\d+)(\*)?)?=("[^"]*"|[^;]*)/gi)].sort((a, b) => Number(a[1] ?? 0) - Number(b[1] ?? 0));
  if (!pieces.length) return words(/filename="([^"]*)"/i.exec(disposition)?.[1] ?? "");
  const joined = pieces.map((p) => p[3].trim().replace(/^"|"$/g, "")).join("");
  return decodeURIComponent(joined.replace(/^utf-8'[^']*'/i, ""));
}

/** What a message says: its subject, its one line of text, and the file attached (null without one). */
export function opened(raw) {
  const whole = parted(raw.toString("latin1"));
  const boundary = /boundary="?([^";]+)"?/i.exec(whole.headers["content-type"] ?? "")?.[1];
  const parts = boundary
    ? whole.body
        .split(`--${boundary}`)
        .slice(1, -1)
        .map((part) => parted(part.replace(/^\r\n/, "").replace(/\r\n$/, "")))
    : [whole];
  const file = parts.find((part) => /^attachment/i.test(part.headers["content-disposition"] ?? ""));
  const text = parts.find((part) => part !== file);
  return {
    subject: words(whole.headers.subject ?? ""),
    text: text ? decoded(text).toString().trim() : "",
    file: file ? { name: fileName(file.headers["content-disposition"]), kind: file.headers["content-type"], bytes: decoded(file) } : null,
  };
}

/** What a ZIP (an EPUB) holds, by name; throws when it is cut or damaged. */
export function unzipped(bytes) {
  const end = bytes.lastIndexOf(Buffer.from("PK\x05\x06", "latin1"));
  if (end < 0) throw new Error("not a whole ZIP: its end is missing");
  const held = new Map();
  let at = bytes.readUInt32LE(end + 16);
  for (let n = bytes.readUInt16LE(end + 10); n > 0; n--) {
    if (bytes.readUInt32LE(at) !== 0x02014b50) throw new Error("not a whole ZIP: its list is damaged");
    const [how, size, whole] = [bytes.readUInt16LE(at + 10), bytes.readUInt32LE(at + 20), bytes.readUInt32LE(at + 24)];
    const [name, extra, note, from] = [bytes.readUInt16LE(at + 28), bytes.readUInt16LE(at + 30), bytes.readUInt16LE(at + 32), bytes.readUInt32LE(at + 42)];
    const start = from + 30 + bytes.readUInt16LE(from + 26) + bytes.readUInt16LE(from + 28);
    const packed = bytes.subarray(start, start + size);
    const file = how === 0 ? packed : inflateRawSync(packed);
    const called = bytes.toString("utf8", at + 46, at + 46 + name);
    if (file.length !== whole) throw new Error(`not a whole ZIP: ${called} is cut`);
    held.set(called, file);
    at += 46 + name + extra + note;
  }
  return held;
}

/**
 * How an EPUB received differs from the library's own file: the names of what is not the same in
 * the two. The card's details and cover are written into the copy that leaves (`embed::write_copy`),
 * so its package (.opf) and its cover may differ; a chapter may not.
 */
export function epubDifferences(kept, received) {
  const [a, b] = [unzipped(kept), unzipped(received)];
  return [...new Set([...a.keys(), ...b.keys()])].filter((name) => !(a.has(name) && b.has(name) && a.get(name).equals(b.get(name))));
}

// ---------------------------------------------------------------- by hand

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const at = process.argv.indexOf("--keep");
  const folder = at > 0 ? process.argv[at + 1] : null;
  if (!folder) {
    console.error("usage: node scripts/mail-stand-in.mjs --keep <folder>");
    process.exit(2);
  }
  mkdirSync(folder, { recursive: true });
  const server = await mailStandIn();
  console.log(`Start Armarius with ARMARIUS_MAIL_AT=${server.at}; what it sends is kept in ${resolve(folder)}. Ctrl+C ends it.`);
  let written = 0;
  setInterval(() => {
    for (; written < server.messages.length; written++) {
      const { from, to, subject, file, raw } = server.messages[written];
      writeFileSync(join(folder, `${written + 1}.eml`), raw);
      if (file) writeFileSync(join(folder, `${written + 1}-${basename(file.name.replaceAll("\\", "/"))}`), file.bytes);
      console.log(`${written + 1}: ${from} → ${to.join(", ")}: “${subject}”${file ? `, ${file.name}, ${file.bytes.length} bytes` : ""}`);
    }
  }, 300);
}
