import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
// @ts-expect-error type error without @types/node package
import process from "node:process";
// @ts-expect-error type error without @types/node package
import { rmSync } from "node:fs";
const host = process.env.TAURI_DEV_HOST;

/**
 * `public/dev/` holds a developer's own test library (see `src/devMock.ts`). Vite copies the
 * whole `public` folder into a build: this removes that copy, so that no build ever carries it.
 */
const noTestData = {
  name: "no-test-data",
  apply: "build" as const,
  closeBundle() {
    rmSync("dist/dev", { recursive: true, force: true });
  },
};

// https://vite.dev/config/
export default defineConfig(() => ({
  plugins: [react(), noTestData],

  // Vite options tailored for Tauri development and only applied in `tauri dev` or `tauri build`
  //
  // 1. prevent Vite from obscuring rust errors
  clearScreen: false,
  // 2. tauri expects a fixed port, fail if that port is not available
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      // 3. tell Vite to ignore watching `src-tauri`
      ignored: ["**/src-tauri/**"],
    },
  },
}));
