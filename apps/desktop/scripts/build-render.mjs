import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, rmSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { computeWasmFingerprint, readStamp, writeStamp } from "./wasmFingerprint.mjs";

const repoRoot = fileURLToPath(new URL("../../../", import.meta.url));
const outDir = fileURLToPath(new URL("../public/tomo-render/", import.meta.url));
const stampPath = fileURLToPath(new URL("../.wasm-cache/render.stamp.json", import.meta.url));
const cwd = resolve(repoRoot, "crates/tomo-render-gpu");
const target = resolve(cwd, "target");
const force = process.argv.includes("--force") || process.env.TOMO_FORCE_WASM_BUILD === "1";

const fingerprint = computeWasmFingerprint({
  rootDir: repoRoot,
  files: [
    "crates/tomo-render-gpu/Cargo.toml",
    "crates/tomo-render-gpu/Cargo.lock",
    "apps/desktop/scripts/build-render.mjs",
    "apps/desktop/scripts/wasmFingerprint.mjs",
  ],
  dirs: ["crates/tomo-render-gpu/src"],
  extra: { bindgenVersion: "0.2.130", target: "wasm32-unknown-unknown" },
});

const outputs = ["tomo_render.js", "tomo_render_bg.wasm"];
if (!force && outputs.every(name => existsSync(join(outDir, name))) &&
    readStamp(stampPath)?.sha256 === fingerprint.sha256) {
  console.log("Reusing up-to-date Rust render WASM (inputs unchanged; pass --force to rebuild)");
} else {
  mkdirSync(outDir, { recursive: true });
  try {
    execFileSync(
      "cargo",
      ["build", "--release", "--locked", "--target", "wasm32-unknown-unknown", "--target-dir", target],
      { cwd, stdio: "inherit" },
    );
    execFileSync(
      "wasm-bindgen",
      [
        "--target",
        "web",
        "--out-dir",
        outDir,
        "--out-name",
        "tomo_render",
        resolve(target, "wasm32-unknown-unknown/release/tomo_render_gpu.wasm"),
      ],
      { stdio: "inherit" },
    );
    writeStamp(stampPath, { sha256: fingerprint.sha256, fileCount: fingerprint.fileCount });
  } catch (error) {
    rmSync(stampPath, { force: true });
    throw error;
  }
}
