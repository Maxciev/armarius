// What ESLint checks in the interface: `pnpm lint`, run by the workflow.
//
// The recommended rules of JavaScript and of TypeScript (without the type-aware ones), of React's
// hooks (with the rules that come from the React Compiler) and of accessibility. Nothing is turned
// off here: a rule a line cannot follow is turned off on that line, with the reason after `--`.
// Prettier lays the code out (`prettier.config.js`); no rule here is about layout.
import js from "@eslint/js";
import tseslint from "typescript-eslint";
import reactHooks from "eslint-plugin-react-hooks";
import jsxA11y from "eslint-plugin-jsx-a11y";
import globals from "globals";

export default tseslint.config(
  {
    // Not ours, not written by hand, or not the interface: the vendored reader (foliate-js), the
    // typefaces' list written by scripts/reading-fonts.mjs, the builds, and the Rust side.
    ignores: ["dist/", "src-tauri/", "src/vendor/", "src/readingFonts.ts", "public/"],
  },
  {
    linterOptions: { reportUnusedDisableDirectives: "error" },
  },
  js.configs.recommended,
  tseslint.configs.recommended,
  {
    rules: {
      // the code's own way of saying a name is not used: `_`, a parameter whose type is all that
      // matters, or what a rest leaves out (`const { title: _, ...rest } = card`)
      "@typescript-eslint/no-unused-vars": ["error", { argsIgnorePattern: "^_", ignoreRestSiblings: true }],
    },
  },
  {
    files: ["src/**/*.{js,ts,tsx}"],
    extends: [reactHooks.configs.flat["recommended-latest"], jsxA11y.flatConfigs.recommended],
    languageOptions: { globals: globals.browser },
  },
  {
    // The tools run by Node: the build's settings, the scripts, and the program of the plugin.
    files: ["*.{js,ts}", "scripts/**/*.mjs", "plugins/**/*.mjs"],
    languageOptions: { globals: globals.node },
  },
);
