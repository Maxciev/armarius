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

/**
 * Asked again before each press on the E-reader page that sends, adds or removes (session 75c of the
 * audit): the readers Armarius finds (`devices`), the devices it offers apart (`devices_other`) and
 * the reader the page shows (`shown`, its root) must be the run's own folder alone. Throws, so that
 * nothing is pressed, otherwise. The menu's guard above held at one moment only: the page falls back
 * on the first reader found, and was pressed with no second look.
 */
export function readerAlone({ devices, others, shown }, reader) {
  const strangers = [...devices.filter((d) => d.root !== reader), ...others];
  if (strangers.length) throw new Error(`another e-reader is plugged in (${strangers.map((d) => d.name || d.root).join(", ")}): nothing was pressed; unplug it`);
  if (!devices.length) throw new Error("the run's own folder is not found as the e-reader: nothing was pressed");
  if (shown !== reader) throw new Error(`the E-reader page shows ${shown ?? "no reader"}, not the run's own folder: nothing was pressed`);
  return reader;
}
