import { spawnSync } from "node:child_process";
import { mkdirSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { join } from "node:path";

const root = fileURLToPath(new URL("../../../", import.meta.url));
const targetDir = join(root, "target", "browser-nurbs");
const output = join(root, "apps", "desktop", "public", "nurbs");
const target = "wasm32-unknown-unknown";

function run(command, args) {
  const result = spawnSync(command, args, { cwd: root, stdio: "inherit" });
  if (result.error) throw result.error;
  if (result.status !== 0) process.exit(result.status ?? 1);
}

run("cargo", ["build", "-p", "openrhino-nurbs-web", "--target", target, "--release", "--target-dir", targetDir]);
mkdirSync(output, { recursive: true });
run("wasm-bindgen", [
  join(targetDir, target, "release", "openrhino_nurbs_web.wasm"),
  "--target", "web", "--out-dir", output, "--out-name", "loft", "--no-typescript"
]);
