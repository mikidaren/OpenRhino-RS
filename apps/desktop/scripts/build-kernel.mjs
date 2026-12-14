// Explicit opt-in. From apps/desktop: node scripts/build-kernel.mjs
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { join } from "node:path";
import { rmSync } from "node:fs";

const cwd = fileURLToPath(new URL("../../../crates/tomo-kernel-wasm/", import.meta.url));
const out = fileURLToPath(new URL("../src/api/generated/", import.meta.url));
const target = "wasm32-unknown-unknown";
const build = join(cwd, "target");
const options = { cwd, stdio: "inherit" };

const features = [
  ...(process.env.VITE_CANONICAL_HANDLES === "1" ? ["handles"] : []),
  ...(process.env.VITE_EXACT_STEP === "1" ? ["planar-step-proof"] : []),
];
for (const file of ["prism.js", "prism_bg.wasm"]) rmSync(join(out, file), { force: true });
execFileSync("cargo", ["build", "--locked", "--release", "--lib",
  ...(features.length ? ["--features", features.join(",")] : []),
  "--target", target, "--target-dir", build], options);
execFileSync("wasm-bindgen", ["--target", "web", "--out-dir", out, "--out-name", "prism",
  "--no-typescript", join(build, target, "release/tomo_kernel_wasm.wasm")], options);
