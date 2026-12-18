// Run with directories containing the generated legacy and v2 prism.js/.wasm pairs.
// This executes the real build gate with fixture (not actual Vite) worker assets.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { test } from "node:test";

const [legacy, current] = [process.env.TOMO_LEGACY_WASM, process.env.TOMO_V2_WASM];
assert(legacy && current, "set TOMO_LEGACY_WASM and TOMO_V2_WASM to actual generated kernel directories");

test("default packaging accepts fresh v2 WASM and rejects v1-only or mismatched bytes", () => {
  const temp = mkdtempSync(join(tmpdir(), "tomo-packaging-proof-"));
  try {
    const app = join(temp, "apps", "desktop");
    const scripts = join(app, "scripts"), assets = join(app, "dist", "assets");
    const generated = join(app, "src", "api", "generated");
    [scripts, assets, generated].forEach(dir => mkdirSync(dir, { recursive: true }));
    writeFileSync(join(app, "package.json"), '{"type":"module"}');
    const script = join(scripts, "build-kernel.mjs");
    copyFileSync(fileURLToPath(new URL("./build-kernel.mjs", import.meta.url)), script);
    const bundle = join(assets, "prism_bg-fixture.wasm");
    writeFileSync(join(assets, "kernelSession.worker-fixture.js"), "session_command prism_bg-fixture.wasm");
    const stage = (source, distSource = source) => {
      for (const file of ["prism.js", "prism_bg.wasm"]) copyFileSync(join(resolve(source), file), join(generated, file));
      copyFileSync(join(resolve(distSource), "prism_bg.wasm"), bundle);
      return spawnSync(process.execPath, [script, "--verify-dist"], { encoding: "utf8" });
    };
    const stale = stage(legacy);
    assert.equal(stale.status, 1, stale.stdout + stale.stderr);
    assert.match(stale.stderr, /missing the session_command_v2 export/);
    const success = stage(current);
    assert.equal(success.status, 0, success.stdout + success.stderr);
    assert.match(success.stdout, /Verified exact Rust kernel and session Worker/);
    const wrongBinary = stage(current, legacy);
    assert.equal(wrongBinary.status, 1, wrongBinary.stdout + wrongBinary.stderr);
    assert.match(wrongBinary.stderr, /differs from the fresh build/);
  } finally {
    rmSync(temp, { recursive: true, force: true });
  }
});
