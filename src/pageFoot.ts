// What stands at the foot of a page with buttons, deep inside the page: the bar of a book to
// organize ("Skip", "Accept this book"). A message said at the bottom of the page stands above it
// (`components/Messages.tsx`), as above the bar of the books chosen and the reader's foot, which
// the page holds itself and where the messages find them. A bar inside a page says it is one with
// its `ref`.

const feet = new Set<HTMLElement>();
const watchers = new Set<() => void>();

function tell() {
  for (const watcher of [...watchers]) watcher();
}

/** The `ref` of what stands at the foot of its page: `<div ref={atPageFoot}>`. */
export function atPageFoot(foot: HTMLElement | null): (() => void) | undefined {
  if (!foot) return undefined;
  feet.add(foot);
  tell();
  return () => {
    feet.delete(foot);
    tell();
  };
}

/** What stands at the foot of a page now. */
export function pageFeet(): HTMLElement[] {
  return [...feet];
}

/** Told when one comes or goes; returns how to stop being told. */
export function onPageFeet(told: () => void): () => void {
  watchers.add(told);
  return () => {
    watchers.delete(told);
  };
}
