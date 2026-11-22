// Mode d'essai, en développement seulement : quand l'interface tourne dans un navigateur
// ordinaire (sans Tauri), elle lit public/dev/library.json et public/dev/thumbs/.
// Ces fichiers ne sont pas versionnés (voir .gitignore).

type Internals = {
  invoke: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;
  convertFileSrc: (path: string) => string;
  transformCallback: (cb: unknown) => number;
  unregisterCallback: (id: number) => void;
};

export function installDevMock() {
  const w = window as unknown as { __TAURI_INTERNALS__?: Internals };
  if (w.__TAURI_INTERNALS__) return;
  let next = 1;
  w.__TAURI_INTERNALS__ = {
    async invoke(cmd) {
      if (cmd === "get_library") {
        const res = await fetch("/dev/library.json");
        if (!res.ok) return null;
        const books = await res.json();
        return { calibreLibrary: "(essai) bibliothèque de démonstration", importedAt: 0, thumbsDir: "/dev/thumbs", books, loadMs: 0 };
      }
      if (cmd.startsWith("plugin:event|")) return next++;
      throw new Error(`Commande indisponible hors de l'application : ${cmd}`);
    },
    convertFileSrc: (path) => `/dev/thumbs/${path.split(/[\\/]/).pop()}`,
    transformCallback: () => next++,
    unregisterCallback: () => {},
  };
}
