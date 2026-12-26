import { execFileSync } from "node:child_process";
import { resolve } from "node:path";

const cwd = resolve("../../crates/tomo-render-gpu");
const target = resolve(cwd, "target");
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
    "public/tomo-render",
    "--out-name",
    "tomo_render",
    resolve(target, "wasm32-unknown-unknown/release/tomo_render_gpu.wasm"),
  ],
  { stdio: "inherit" },
);
