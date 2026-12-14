import { existsSync } from "node:fs";
import { resolve } from "node:path";
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

const prism = process.env.VITE_PRISM_WASM === "1";
const generated = resolve(__dirname, "src/api/generated");
if (prism && !["prism.js", "prism_bg.wasm"].every(file => existsSync(resolve(generated, file)))) {
  throw Error("VITE_PRISM_WASM=1 needs node scripts/build-kernel.mjs before Vite");
}

export default defineConfig({
  define: { __PRISM_WASM__: JSON.stringify(prism) },
  resolve: { alias: {
    "tomo-prism-wasm": prism ? resolve(generated, "prism.js") : resolve(__dirname, "src/api/prismDisabled.ts"),
  } },
  base: process.env.VITE_BASE_URL || "/",
  plugins: [react()],
  build: {
    chunkSizeWarningLimit: 700,
    rollupOptions: {
      output: {
        manualChunks(id) {
          const normalized = id.replace(/\\/g, "/");

          if (/\/node_modules\/(three)(\/|$)/.test(normalized)) {
            return "three-vendor";
          }
          if (
            /\/node_modules\/(react|react-dom|scheduler|lucide-react)(\/|$)/.test(
              normalized,
            )
          ) {
            return "react-vendor";
          }
          // App source chunks are deliberately NOT force-split: blueprint,
          // geometry, api, rhino and viewport modules import each other, and
          // forcing them into separate manual chunks produced a Rollup
          // circular-chunk warning. Let Rollup chunk-naturally instead.
        },
      },
    },
  },
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },
});
