// Development-only test mode: when the interface runs in a regular browser
// (without Tauri), it reads public/dev/library.json, public/dev/releases.json and
// public/dev/thumbs/. These files are never committed (see .gitignore).

type Internals = {
  invoke: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;
  convertFileSrc: (path: string) => string;
  transformCallback: (cb: unknown) => number;
  unregisterCallback: (id: number) => void;
};

async function readJson(path: string): Promise<unknown | null> {
  const res = await fetch(path);
  return res.ok ? res.json() : null;
}

export function installDevMock() {
  const w = window as unknown as { __TAURI_INTERNALS__?: Internals; __TAURI_EVENT_PLUGIN_INTERNALS__?: unknown };
  if (w.__TAURI_INTERNALS__) return;
  w.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
  let next = 1;
  const settings = { hasHardcoverToken: false, hardcoverTokenFromEnv: false, watchFrequency: "weekly", preferredStore: null as string | null };
  w.__TAURI_INTERNALS__ = {
    async invoke(cmd, args) {
      switch (cmd) {
        case "get_library": {
          const books = await readJson("/dev/library.json");
          if (!books) return null;
          return { calibreLibrary: "(test) demo library", importedAt: 0, thumbsDir: "/dev/thumbs", books, loadMs: 0 };
        }
        case "get_releases":
          return (await readJson("/dev/releases.json")) ?? { units: {}, lastRun: null };
        case "get_settings":
          return { ...settings };
        case "set_watch_frequency":
          settings.watchFrequency = String(args?.frequency);
          return { ...settings };
        case "set_hardcover_token":
          settings.hasHardcoverToken = !!args?.token;
          return { ...settings };
        case "set_preferred_store":
          settings.preferredStore = (args?.store as string | null) ?? null;
          return { ...settings };
        case "apple_offer":
          // The browser test mode cannot reach Apple: pretend the book was not found.
          return null;
        case "check_releases":
        case "cancel_releases":
          return false;
      }
      if (cmd.startsWith("plugin:event|")) return next++;
      throw { code: "internal", detail: `command not available outside the app: ${cmd}` };
    },
    convertFileSrc: (path) => `/dev/thumbs/${path.split(/[\\/]/).pop()}`,
    transformCallback: () => next++,
    unregisterCallback: () => {},
  };
}
