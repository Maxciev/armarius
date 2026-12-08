import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";
// @ts-expect-error type error without @types/node package
import process from "node:process";
// @ts-expect-error type error without @types/node package
import { cpSync, existsSync, readFileSync, rmSync, statSync } from "node:fs";
// @ts-expect-error type error without @types/node package
import { join, normalize } from "node:path";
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

/**
 * What pdf.js fetches as it reads a PDF (see `src/vendor/foliate-js/pdf.js`): the character maps
 * of Chinese, Japanese and Korean fonts, the fourteen standard fonts a PDF may use without
 * holding them, and the decoders of JPEG 2000 and JBIG2 pictures and of colour profiles. Served
 * at `/pdfjs/` from the `pdfjs-dist` package while developing, copied there in a build.
 */
const PDFJS_PARTS = ["cmaps", "standard_fonts", "wasm"];
const PDFJS_DIR = "node_modules/pdfjs-dist";
const PDFJS_TYPES: Record<string, string> = { ".bcmap": "application/octet-stream", ".pfb": "application/octet-stream", ".ttf": "font/ttf", ".wasm": "application/wasm", ".js": "text/javascript" };
const pdfjsParts: Plugin = {
  name: "pdfjs-parts",
  configureServer(server) {
    server.middlewares.use("/pdfjs", (req, res, next) => {
      const path = normalize(decodeURIComponent((req.url ?? "").split("?")[0])).replace(/^[\\/]+/, "");
      const file = join(PDFJS_DIR, path);
      if (!PDFJS_PARTS.includes(path.split(/[\\/]/)[0]) || path.includes("..") || !existsSync(file) || !statSync(file).isFile()) return next();
      const ext = path.slice(path.lastIndexOf("."));
      res.setHeader("Content-Type", PDFJS_TYPES[ext] ?? "application/octet-stream");
      res.end(readFileSync(file));
    });
  },
  closeBundle() {
    if (!existsSync("dist")) return;
    for (const part of PDFJS_PARTS) cpSync(join(PDFJS_DIR, part), join("dist/pdfjs", part), { recursive: true });
  },
};

// https://vite.dev/config/
export default defineConfig(() => ({
  plugins: [react(), noTestData, pdfjsParts],

  // The window's first file (React, the library's pages, English) is under 600 kB: the other
  // languages and the pages seldom opened are files of their own (see `src/i18n.ts`, `src/App.tsx`).
  // A build whose first file grows past it says so. (pdf.js, read with a PDF only, is under it too.)
  build: { chunkSizeWarningLimit: 600 },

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
