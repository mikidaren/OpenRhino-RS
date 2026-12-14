// Explicit opt-in. From apps/desktop: node scripts/build-kernel.mjs
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { join } from "node:path";
import { rmSync } from "node:fs";

const cwd = fileURLToPath(new URL("../../../tools/kernel-smoke/", import.meta.url));
const out = fileURLToPath(new URL("../src/api/generated/", import.meta.url));
const target = "wasm32-unknown-unknown";
const build = join(cwd, "target");
const options = { cwd, stdio: "inherit" };
for (const file of ["prism.js", "prism_bg.wasm"]) rmSync(join(out, file), { force: true });
execFileSync("cargo", ["build", "--locked", "--release", "--lib", "--features", "app",
  "--target", target, "--target-dir", build], options);
execFileSync("wasm-bindgen", ["--target", "web", "--out-dir", out, "--out-name", "prism",
  "--no-typescript", join(build, target, "release/kernel_smoke.wasm")], options);
