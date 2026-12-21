// Where a run of the window may send a book: the folder it made to stand for an e-reader, and nowhere
// else. An e-reader really plugged in is offered by the same menu, before it: two runs of session 68
// sent it their book (docs/JOURNAL.md, "Version 0.9.1, built here").

/**
 * The place to press in a cover's menu to send the book to `reader`, the run's own folder, among the
 * menu's places to send to (`key`: "send-" and the reader's root, as `src/menus.ts` writes it).
 * Throws, so that nothing is sent, when another e-reader is there or the folder is not.
 */
export function ownReader(offered, reader) {
  const others = offered.filter((o) => o.key !== `send-${reader}`);
  if (others.length) throw new Error(`another e-reader is plugged in (${others.map((o) => o.label).join(", ")}): nothing was sent; unplug it, or --skip send`);
  if (!offered.length) throw new Error("the cover's menu does not offer the run's own folder: nothing was sent");
  return offered[0].key;
}
