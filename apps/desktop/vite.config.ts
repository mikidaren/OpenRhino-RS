import { createHash } from "node:crypto";
import { spawnSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import { defineConfig, normalizePath, type Plugin } from "vite";
import react from "@vitejs/plugin-react";

// Capture the checked-out revision, including GitHub's synthetic PR merge commit.
const revision = spawnSync("git", ["rev-parse", "HEAD"], { cwd: __dirname, encoding: "utf8" });
const commit = revision.status === 0 ? revision.stdout.trim() : process.env.GITHUB_SHA;
const prism = process.env.VITE_PRISM_WASM === "1";
const canonical = process.env.VITE_CANONICAL_KERNEL === "1";
const canonicalArchiveRead = process.env.VITE_CANONICAL_ARCHIVE_READ === "1";
const handles = process.env.VITE_CANONICAL_HANDLES === "1";
const liveDrag = process.env.VITE_EXACT_LIVE_DRAG === "1";
const generated = resolve(__dirname, "src/api/generated");
function kernelAliases(command: "build" | "serve") {
  // Package the real browser kernel without enabling unrelated pilots.
  const packaged = command === "build";
  const legacyHandles = !packaged && handles;
  if (!packaged && liveDrag && !handles) throw Error("VITE_EXACT_LIVE_DRAG=1 requires VITE_CANONICAL_HANDLES=1");
  if (legacyHandles && !canonical) throw Error("VITE_CANONICAL_HANDLES=1 requires VITE_CANONICAL_KERNEL=1");
  const prismInstalled = packaged || prism;
  const canonicalInstalled = packaged || canonical || canonicalArchiveRead;
  const glue = resolve(generated, "prism.js");
  const disabled = resolve(__dirname, "src/api/prismDisabled.ts");
  if ((prismInstalled || canonicalInstalled) && ![glue, resolve(generated, "prism_bg.wasm")].every(path => existsSync(path))) {
    throw Error("Rust kernel WASM is required. Run npm run build (or node scripts/build-kernel.mjs for opt-in development).");
  }
  if (legacyHandles && !readFileSync(glue, "utf8").includes("export class KernelSession")) {
    throw Error("Run VITE_CANONICAL_HANDLES=1 node scripts/build-kernel.mjs before Vite");
  }
  return {
    "tomo-handles-wasm": legacyHandles ? glue : disabled,
    "tomo-body-wasm": canonicalInstalled ? glue : disabled,
    "tomo-prism-wasm": prismInstalled ? glue : disabled,
  };
}

// Vite combines ordinary HTML module scripts into one deferred application
// entry. Emit the small kernel bootstrap independently, so its async script
// can run while React/Three.js are downloading. It claims no CAD document.
function earlyKernelBootstrapV2():Plugin {
  const entry=normalizePath(resolve(__dirname,"src/api/earlyKernelBootstrapV2.ts"));
  let base="/";
  return {
    name:"tomo-early-kernel-bootstrap-v2",
    apply:"build",
    configResolved(config){base=config.base;},
    buildStart(){this.emitFile({type:"chunk",id:entry,name:"early-kernel-bootstrap-v2"});},
    transformIndexHtml:{
      order:"post",
      handler(_html,ctx){
        const chunk=Object.values(ctx.bundle??{}).find(item=>item.type==="chunk"&&item.facadeModuleId===entry);
        if(!chunk)throw Error("Missing exact browser kernel bootstrap chunk");
        return [{tag:"script",attrs:{type:"module",async:true,src:base+chunk.fileName},injectTo:"head-prepend"}];
      },
    },
  };
}

export default defineConfig(({command}) => ({
  // A test/developer loopback capability only, even in an opted-in build environment.
  define: {
    // Digest of the *same actual bytes* bundled into each worker. The cache
    // validates a hit before wasm-bindgen can instantiate it.
    __TOMO_KERNEL_WASM_SHA256__: JSON.stringify(command === "build" && existsSync(resolve(generated, "prism_bg.wasm"))
      ? createHash("sha256").update(readFileSync(resolve(generated, "prism_bg.wasm"))).digest("hex") : ""),
    __TOMO_BUILD_COMMIT__: JSON.stringify(commit && /^[a-f0-9]{40}$/i.test(commit) ? commit : null),
    // A packaged build has Session + validated archive readers, never the
    // older stateless authoring or Handles preview capability.
    __EXACT_LIVE_DRAG__: JSON.stringify(command === "serve" && liveDrag),
    __CANONICAL_HANDLES__: JSON.stringify(command === "serve" && handles),
    __CANONICAL_KERNEL__: JSON.stringify(command === "serve" && canonical),
    __CANONICAL_ARCHIVE_READ__: JSON.stringify(canonicalArchiveRead),
    __PRISM_ARCHIVE_READ__: JSON.stringify(command === "build"),
    __PRISM_WASM__: JSON.stringify(command === "serve" && prism) },
  resolve: { alias: kernelAliases(command) },
  base: process.env.VITE_BASE_URL || "/",
  // Worker call sites use type:"module"; preserve lazy worker chunks as ESM.
  worker: { format: "es" },
  plugins: [react(),earlyKernelBootstrapV2()],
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
