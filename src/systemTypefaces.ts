// The typefaces of the computer, by their names, asked of the Rust side (`fonts.rs`) the first time
// a list of them is shown and kept as long as the window is open.

import { invoke } from "@tauri-apps/api/core";
import { typefaceName } from "./reading";

let asked: Promise<string[]> | undefined;

/** In the alphabet's order; none when the system does not say. A name a page could not be told as it is (`typefaceName`) is left out. */
export function systemTypefaces(): Promise<string[]> {
  asked ??= invoke<unknown>("system_fonts").then(
    (names) => (Array.isArray(names) ? names.filter((name): name is string => typeof name === "string" && name !== "" && typefaceName(name) === name) : []),
    () => {
      // (asked again the next time)
      asked = undefined;
      return [];
    },
  );
  return asked;
}

/** For the tests: asked again, as by a window just opened. */
export function forgetTypefaces() {
  asked = undefined;
}
