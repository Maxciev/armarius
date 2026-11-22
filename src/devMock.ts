// Development-only test mode: when the interface runs in a regular browser
// (without Tauri), it reads public/dev/library.json and public/dev/thumbs/.
// These files are never committed (see .gitignore).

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
        return { calibreLibrary: "(test) demo library", importedAt: 0, thumbsDir: "/dev/thumbs", books, loadMs: 0 };
      }
      if (cmd.startsWith("plugin:event|")) return next++;
      throw { code: "internal", detail: `command not available outside the app: ${cmd}` };
    },
    convertFileSrc: (path) => `/dev/thumbs/${path.split(/[\\/]/).pop()}`,
    transformCallback: () => next++,
    unregisterCallback: () => {},
  };
}
