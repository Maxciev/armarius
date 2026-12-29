// A small EPUB made by a test, file by file, and read by the engine's own code (no zip, no frame).

import { EPUB } from "../vendor/foliate-js/epub.js";
import type { FoliateBook } from "../vendor/foliate-js/view.js";

const XHTML = "application/xhtml+xml";
/** A page of the book. */
export const page = (body: string) =>
  `<?xml version="1.0" encoding="utf-8"?><html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><head><title>lamp</title><style>.lamp { color: red }</style></head><body>${body}</body></html>`;

/** An EPUB of these documents, whose contents are those lines ("address|name"). */
export async function epub(docs: string[], contents: string[]): Promise<FoliateBook> {
  const files = new Map<string, string>([
    [
      "META-INF/container.xml",
      '<?xml version="1.0"?><container xmlns="urn:oasis:names:tc:opendocument:xmlns:container" version="1.0"><rootfiles><rootfile full-path="c.opf" media-type="application/oebps-package+xml"/></rootfiles></container>',
    ],
    [
      "c.opf",
      `<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">x</dc:identifier><dc:title>Made up</dc:title><dc:language>fr</dc:language></metadata><manifest><item id="n" href="n.xhtml" media-type="${XHTML}" properties="nav"/>${docs.map((_, i) => `<item id="d${i}" href="d${i}.xhtml" media-type="${XHTML}"/>`).join("")}</manifest><spine>${docs.map((_, i) => `<itemref idref="d${i}"/>`).join("")}</spine></package>`,
    ],
    [
      "n.xhtml",
      page(
        `<nav epub:type="toc"><ol>${contents
          .map((line) => line.split("|"))
          .map(([href, name]) => `<li><a href="${href}">${name}</a></li>`)
          .join("")}</ol></nav>`,
      ),
    ],
    ...docs.map((doc, i): [string, string] => [`d${i}.xhtml`, page(doc)]),
  ]);
  return new EPUB({ loadText: (name) => files.get(name) ?? null, loadBlob: () => null, getSize: (name) => files.get(name)?.length ?? 0 }).init();
}
