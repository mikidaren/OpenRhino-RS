import { canonicalBoxOptIn } from "./scripts/canonical-box-opt-in";
import { existsSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

const prism = process.env.VITE_PRISM_WASM === "1";
const canonical = process.env.VITE_CANONICAL_KERNEL === "1";
const canonicalArchiveRead = process.env.VITE_CANONICAL_ARCHIVE_READ === "1";
const canonicalInstalled = canonical || canonicalArchiveRead;
const handles = process.env.VITE_CANONICAL_HANDLES === "1";
const liveDrag = process.env.VITE_EXACT_LIVE_DRAG === "1";
if (liveDrag && !handles) throw Error("VITE_EXACT_LIVE_DRAG=1 requires VITE_CANONICAL_HANDLES=1");
if (handles && !canonical) throw Error("VITE_CANONICAL_HANDLES=1 requires VITE_CANONICAL_KERNEL=1");
const generated = resolve(__dirname, "src/api/generated");
if ((prism || canonicalInstalled) && !["prism.js", "prism_bg.wasm"].every(file => existsSync(resolve(generated, file)))) {
  throw Error("Kernel opt-in needs node scripts/build-kernel.mjs before Vite");
}

if (handles && !readFileSync(resolve(generated, "prism.js"), "utf8").includes("export class KernelSession")) {
  throw Error("Run VITE_CANONICAL_HANDLES=1 node scripts/build-kernel.mjs before Vite");
}

export default defineConfig(({command}) => ({
  // A test/developer loopback capability only, even in an opted-in build environment.
  define: {
    __TOMO_CANONICAL_BOX_OPT_IN__: JSON.stringify(canonicalBoxOptIn(command,process.env)),
    __NATIVE_3DM_BOX_DEV__: JSON.stringify(command==="serve" && canonical && process.env.VITE_NATIVE_3DM_BOX_DEV==="1"),
    __EXACT_STEP__: JSON.stringify(canonical && process.env.VITE_EXACT_STEP === "1"),
    __EXACT_LIVE_DRAG__: JSON.stringify(liveDrag), __CANONICAL_HANDLES__: JSON.stringify(handles), __CANONICAL_KERNEL__: JSON.stringify(canonical),
    __CANONICAL_ARCHIVE_READ__: JSON.stringify(canonicalArchiveRead), __PRISM_WASM__: JSON.stringify(prism) },
  resolve: { alias: {
    "tomo-handles-wasm": handles ? resolve(generated, "prism.js") : resolve(__dirname, "src/api/prismDisabled.ts"),
    "tomo-body-wasm": canonicalInstalled ? resolve(generated, "prism.js") : resolve(__dirname, "src/api/prismDisabled.ts"),
    "tomo-prism-wasm": prism ? resolve(generated, "prism.js") : resolve(__dirname, "src/api/prismDisabled.ts"),
  } },
  base: process.env.VITE_BASE_URL || "/",
  // Worker call sites use type:"module"; preserve lazy worker chunks as ESM.
  worker: { format: "es" },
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
}));
