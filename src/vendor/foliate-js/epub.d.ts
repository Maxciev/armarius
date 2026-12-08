// The part of foliate-js's EPUB reader (see README.md in this folder) that Armarius's tests use, typed.

import type { FoliateBook } from "./view.js";

export interface EpubLoader {
  loadText: (name: string) => string | null | Promise<string | null>;
  loadBlob: (name: string) => Blob | null | Promise<Blob | null>;
  getSize: (name: string) => number;
  sha1?: (data: Uint8Array) => Promise<Uint8Array>;
}

export class EPUB implements FoliateBook {
  constructor(loader: EpubLoader);
  init(): Promise<this>;
  sections: FoliateBook["sections"];
  rendition?: FoliateBook["rendition"];
}
