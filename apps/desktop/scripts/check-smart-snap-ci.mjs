// Gate the accepted module contract without certifying unsupported Smart Snap cases.
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { evaluateSmartSnapReport } from "./smart-snap-ci-policy.mjs";

function main(args) {
  const [mode] = args;
  if (args.length !== 1 || (mode !== "--baseline" && mode !== "--strict"))
    throw Error("Usage: node scripts/check-smart-snap-ci.mjs --baseline|--strict");
  const probe = fileURLToPath(new URL("./probe-smart-snap.mjs", import.meta.url));
  const cwd = fileURLToPath(new URL("../", import.meta.url));
  // Run the current worktree's real probe. No POSIX shell or Windows npm shim.
  const run = spawnSync(process.execPath, [probe], { cwd, encoding: "utf8", timeout: 60_000 });
  if (run.stderr) process.stderr.write(run.stderr);
  if (run.error) throw run.error;
  if (run.status !== 0) throw Error("Smart Snap probe process did not complete successfully.");
  const result = evaluateSmartSnapReport(JSON.parse(run.stdout), mode);
  for (const name of result.open) {
    console.warn("OPEN (non-blocking known miss): " + name);
    if (process.env.GITHUB_ACTIONS === "true")
      console.log("::warning title=Smart Snap open case::Known non-blocking miss: " + name);
  }
  for (const name of result.blocked)
    console.error("FAILED (blocking): " + name);
  console.log("Smart Snap " + mode + " gate: " + result.passed + "/" + result.total +
    " observed passes, " + result.open.length + " known misses, " + result.blocked.length + " blockers.");
  if (result.open.length)
    console.log("This baseline does not certify full Smart Snap support; --strict blocks every miss.");
  if (result.blocked.length) process.exitCode = 1;
}

try { main(process.argv.slice(2)); }
catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
