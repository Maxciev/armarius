// How the interface is laid out: `pnpm format` writes it, `pnpm format:check` (the workflow) checks it.
//
// Chosen from the code as it was written before Prettier came (2026-12-03), so that formatting it
// moved as few lines as an honest setting allows (the journal, "Formatted and linted", has the
// figures for the other settings tried). The same width as the Rust's (src-tauri/rustfmt.toml):
// lines ran long, 7 % of them past 100 columns and 0.6 % past 200. Everything else is Prettier's
// own default, which is what the code already did (double quotes, semicolons, trailing commas,
// parentheses around an arrow's one parameter).
//
// The line endings are left as they are found ("auto"): git's autocrlf gives CRLF in a Windows
// working tree, LF elsewhere, and the repository stores LF either way.
export default {
  printWidth: 200,
  endOfLine: "auto",
};
