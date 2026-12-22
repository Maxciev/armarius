// @vitest-environment node
import { connect } from "node:net";
import { deflateRawSync } from "node:zlib";
import { afterEach, describe, expect, it } from "vitest";
import { epubDifferences, mailStandIn, unzipped } from "./mail-stand-in.mjs";

let server;
afterEach(() => server?.close());

/** Speaks to the server: each line said once the answer to the one before came. Gives the answers. */
async function spoken(lines) {
  server ??= await mailStandIn();
  const [host, port] = server.at.split(":");
  const call = connect(Number(port), host);
  const answers = [];
  await new Promise((done) => {
    let heard = "";
    call.on("data", (bytes) => {
      heard += bytes;
      if (!/(^|\r\n)\d{3} [^\r\n]*\r\n$/.test(heard)) return;
      answers.push(heard.trim().split("\r\n").at(-1));
      heard = "";
      const next = lines[answers.length - 1];
      if (next === undefined) call.end();
      else call.write(`${next}\r\n`);
    });
    call.on("close", done);
    call.on("error", () => {});
  });
  return answers;
}

const FILE = Buffer.from(Array.from({ length: 5000 }, (_, n) => (n * 7) % 256));
const LETTER = [
  "From: someone@example.com",
  "To: someone@kindle.com",
  "Subject: =?utf-8?b?w4l0w6k=?=",
  'Content-Type: multipart/mixed; boundary="cut"',
  "",
  "--cut",
  "Content-Type: text/plain; charset=utf-8",
  "Content-Transfer-Encoding: quoted-printable",
  "",
  "=C3=89t=C3=A9, Ada. Sent by=",
  " Armarius.",
  "--cut",
  "Content-Disposition: attachment;",
  " filename*0*=utf-8''Ada%20-%20;",
  " filename*1*=%C3%89t%C3%A9.epub",
  "Content-Type: application/epub+zip",
  "Content-Transfer-Encoding: base64",
  "",
  ...FILE.toString("base64").match(/.{1,76}/g),
  "--cut--",
  "..a line that began with a point",
  ".",
].join("\r\n");
const GIVEN = ["EHLO [127.0.0.1]", "MAIL FROM:<someone@example.com> SIZE=9000", "RCPT TO:<someone@kindle.com>", "DATA", LETTER];

describe("the mail server of the runs", () => {
  it("keeps a message with the file it carried, whole, under its own name", async () => {
    expect((await spoken([...GIVEN, "QUIT"])).map((a) => a.slice(0, 3))).toEqual(["220", "250", "250", "250", "354", "250", "221"]);
    const [message, ...more] = server.messages;
    expect(more).toEqual([]);
    expect(message).toMatchObject({ from: "someone@example.com", to: ["someone@kindle.com"], subject: "Été", text: "Été, Ada. Sent by Armarius." });
    expect(message.file.name).toBe("Ada - Été.epub");
    expect(message.file.bytes.equals(FILE)).toBe(true);
    expect(message.raw.toString().endsWith("\r\n.a line that began with a point")).toBe(true);
  });

  it("refuses the next message, or hangs up on it, once", async () => {
    server = await mailStandIn();
    server.next = "554 5.7.1 No";
    expect((await spoken([...GIVEN, ...GIVEN.slice(1)])).at(-1)).toBe("250 2.0.0 Taken");
    expect([server.messages.length, server.unanswered.length]).toEqual([1, 1]);
    server.next = "hang up";
    expect((await spoken([...GIVEN, "QUIT"])).at(-1)).toBe("354 Go ahead");
    expect(server.unanswered[1].file.bytes.equals(FILE)).toBe(true);
  });

  it("listens to this computer only", async () => {
    server = await mailStandIn();
    expect(server.at).toMatch(/^127\.0\.0\.1:\d+$/);
  });
});

/** A ZIP of these files, packed, without the sums no reader here looks at. */
function zip(files) {
  const [bodies, list] = [[], []];
  let at = 0;
  for (const [name, text] of Object.entries(files)) {
    const packed = deflateRawSync(Buffer.from(text));
    const head = Buffer.alloc(30);
    head.writeUInt32LE(0x04034b50, 0);
    head.writeUInt16LE(name.length, 26);
    const line = Buffer.alloc(46);
    line.writeUInt32LE(0x02014b50, 0);
    line.writeUInt16LE(8, 10);
    line.writeUInt32LE(packed.length, 20);
    line.writeUInt32LE(text.length, 24);
    line.writeUInt16LE(name.length, 28);
    line.writeUInt32LE(at, 42);
    bodies.push(head, Buffer.from(name), packed);
    list.push(line, Buffer.from(name));
    at += 30 + name.length + packed.length;
  }
  const end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0);
  end.writeUInt16LE(Object.keys(files).length, 10);
  end.writeUInt32LE(at, 16);
  return Buffer.concat([...bodies, ...list, end]);
}

describe("an EPUB received beside the library's", () => {
  const kept = { "book.opf": "the publisher's title", "one.xhtml": "the first chapter", "two.xhtml": "the second" };

  it("names what differs, and nothing else", () => {
    expect(epubDifferences(zip(kept), zip(kept))).toEqual([]);
    expect(epubDifferences(zip(kept), zip({ ...kept, "book.opf": "the card's title", "cover.jpg": "a cover" }))).toEqual(["book.opf", "cover.jpg"]);
    expect(epubDifferences(zip(kept), zip({ "book.opf": kept["book.opf"], "one.xhtml": kept["one.xhtml"] }))).toEqual(["two.xhtml"]);
  });

  it("refuses a file that is cut", () => {
    const whole = zip(kept);
    expect(unzipped(whole).get("one.xhtml").toString()).toBe("the first chapter");
    expect(() => unzipped(whole.subarray(0, whole.length - 30))).toThrow("not a whole ZIP");
  });
});
