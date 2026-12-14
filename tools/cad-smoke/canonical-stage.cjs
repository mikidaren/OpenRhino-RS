// Run the same exact-model workbench fixture suite against one served build.
// A stage can be repeated without re-running the other cases after interruption.
const { spawnSync } = require("node:child_process");
const { mkdirSync, openSync, closeSync, appendFileSync } = require("node:fs");
const { join } = require("node:path");
const cases = {
  migrate: { MIGRATE_ONLY: "1" },
  holes: { HOLES_ONLY: "1" },
  split: { SPLIT_ONLY: "1" },
  normal: { NORMAL_ONLY: "1", LIVE_DRAG: "1" },
  collapse: { NORMAL_ONLY: "1", LIVE_DRAG: "1", COLLAPSE_ONLY: "1" },
};
const [port, logDir, ...selected] = process.argv.slice(2);
if (!/^\d{1,5}$/.test(port || "") || Number(port) < 1 || Number(port) > 65535 ||
    !logDir || selected.some(name => !Object.hasOwn(cases, name))) {
  throw Error("Usage: node tools/cad-smoke/canonical-stage.cjs <live-port> <log-dir> [migrate holes split normal collapse]");
}
mkdirSync(logDir, { recursive: true });
const env = { ...process.env };
for (const key of Object.keys(env)) {
  if (key.endsWith("_ONLY") || key === "LIVE_DRAG") delete env[key];
}
let status = 0;
for (const name of new Set(selected.length ? selected : Object.keys(cases))) {
  const path = join(logDir, name + ".log");
  const out = openSync(path, "w");
  const start = Date.now();
  try {
    const child = spawnSync(process.execPath, [join(__dirname, "exact-box.cjs"), port], {
      env: { ...env, ...cases[name] },
      stdio: ["ignore", out, out],
      timeout: 180_000,
    });
    const outcome = child.status === 0 && !child.error ? "PASS" : "FAIL";
    const result = { case: name, outcome, elapsedMs: Date.now() - start, signal: child.signal, error: child.error?.message };
    appendFileSync(join(logDir, "results.jsonl"), JSON.stringify(result) + "\n");
    console.log(outcome, name, path);
    if (outcome !== "PASS") status = 1;
  } finally {
    closeSync(out);
  }
}
process.exitCode = status;
