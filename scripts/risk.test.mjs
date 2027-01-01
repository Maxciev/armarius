// The check of scripts/risk.mjs: what has to be read by someone else, and that its list names
// files that exist.
import { existsSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { atRisk, ZONES } from "./risk.mjs";

describe("what has to be read by someone else", () => {
  it("says the files by zone, and only those", () => {
    expect(atRisk(["src-tauri/src/folder/undo.rs", "src-tauri/src/device/mtp.rs", "src/App.tsx", "docs/JOURNAL.md"])).toEqual({
      "the user's books": ["src-tauri/src/folder/undo.rs"],
      "an e-reader": ["src-tauri/src/device/mtp.rs"],
    });
    expect(atRisk([".github/actions/mac-tools/action.yml"])).toEqual({ "what is published": [".github/actions/mac-tools/action.yml"] });
    // the plugin, which is installed from the repository as it is in `main`
    const plugin = ["plugins/armarius/server.mjs", "plugins/armarius/.mcp.json", ".claude-plugin/marketplace.json"];
    expect(atRisk([...plugin, "scripts/plugin.test.mjs"])).toEqual({ "what is published": plugin });
    // who the library is given to, which file, and what a caller may write
    const served = ["src-tauri/src/served/guard.rs", "src-tauri/src/served/tests/kobo.rs", "src-tauri/src/commands/served.rs"];
    expect(atRisk([...served, "src/served.ts"])).toEqual({ "what the house is given": served });
  });

  it("says nothing of a change that touches no zone", () => {
    expect(atRisk(["src/locales/fr.json", "src-tauri/src/folder/find.rs", ".github/workflows/ci.yml"])).toEqual({});
    expect(atRisk([])).toEqual({});
  });

  // a file renamed or cut in two would otherwise leave its zone without a word
  it("names files that exist", () => {
    const gone = Object.values(ZONES)
      .flat()
      .filter((path) => !existsSync(path));
    expect(gone).toEqual([]);
  });
});
