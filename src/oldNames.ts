// The builds named Librarian kept the interface's choices (language, theme, columns, view) under
// "librarian.*" keys: they are moved once to "armarius.*", before anything reads them. A choice
// already made under the new name is kept.

const OLD = "librarian.";
const NEW = "armarius.";

export function moveOldKeys(storage: Storage): void {
  const old: string[] = [];
  for (let i = 0; i < storage.length; i++) {
    const key = storage.key(i);
    if (key?.startsWith(OLD)) old.push(key);
  }
  for (const key of old) {
    const value = storage.getItem(key);
    const now = NEW + key.slice(OLD.length);
    if (value !== null && storage.getItem(now) === null) storage.setItem(now, value);
    storage.removeItem(key);
  }
}

try {
  moveOldKeys(localStorage);
} catch {
  // no storage: nothing to move
}
