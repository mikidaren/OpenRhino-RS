#!/usr/bin/env node
/**
 * TOMO3D zero-dependency architecture, bundle & WASM kernel benchmark runner.
 *
 * Usage:
 *   node tools/benchmark/run.mjs          # Fast metrics + WASM micro-benchmark (if built)
 *   node tools/benchmark/run.mjs --json   # Machine-readable JSON output
 *   node tools/benchmark/run.mjs --full   # Also time cargo test, desktop build & vitest
 */
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { execFileSync } from "node:child_process";
import { performance } from "node:perf_hooks";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { gzipSync } from "node:zlib";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, "..", "..");
const args = new Set(process.argv.slice(2));
const jsonMode = args.has("--json");
const fullMode = args.has("--full");

function countLines(relPath) {
  const full = path.join(repoRoot, relPath);
  if (!existsSync(full)) return null;
  return readFileSync(full, "utf8").split(/\r?\n/).length;
}

function countFiles(relDir, ext) {
  const full = path.join(repoRoot, relDir);
  if (!existsSync(full)) return null;
  let total = 0;
  const stack = [full];
  while (stack.length > 0) {
    const dir = stack.pop();
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
      const next = path.join(dir, entry.name);
      if (entry.isDirectory()) stack.push(next);
      else if (!ext || entry.name.endsWith(ext)) total += 1;
    }
  }
  return total;
}

function fileSizes(absPath) {
  const bytes = readFileSync(absPath);
  return {
    file: path.basename(absPath),
    rawKB: Number((bytes.length / 1024).toFixed(2)),
    gzipKB: Number((gzipSync(bytes).length / 1024).toFixed(2)),
  };
}

function findMatchingAsset(dir, regex) {
  if (!existsSync(dir)) return null;
  const match = readdirSync(dir).find((name) => regex.test(name));
  return match ? path.join(dir, match) : null;
}

function collectArchitecture() {
  const legacyPaths = [
    "apps/desktop/src/core/geometry/localOps.ts",
    "apps/desktop/src/core/geometry/meshBuilders.ts",
    "apps/desktop/src/core/geometry/meshCsg.ts",
    "apps/desktop/src/core/geometry/gapFillR67.ts",
    "apps/desktop/src/core/geometry/gapFillR68.ts",
    "apps/desktop/src/core/blueprint/localEval.ts",
  ];
  const legacyTotalLines = legacyPaths.reduce((sum, p) => sum + (countLines(p) ?? 0), 0);

  return {
    appTsxLines: countLines("apps/desktop/src/App.tsx"),
    viewport3DTsxLines: countLines("apps/desktop/src/components/Viewport3D.tsx"),
    legacyTsGeometryLines: legacyTotalLines,
    rhinoDirFiles: countFiles("apps/desktop/src/app/rhino"),
    brepV2RustFiles: countFiles("crates/tomo-nurbs/src/brep/v2", ".rs"),
    brepV2BooleanFiles: countFiles("crates/tomo-nurbs/src/brep/v2/boolean", ".rs"),
    brepV2FilletFiles: countFiles("crates/tomo-nurbs/src/brep/v2/fillet", ".rs"),
    wasmCrateRustFiles: countFiles("crates/tomo-kernel-wasm/src", ".rs"),
  };
}

function collectBundleFootprint() {
  const genWasm = path.join(repoRoot, "apps/desktop/src/api/generated/prism_bg.wasm");
  const distAssets = path.join(repoRoot, "apps/desktop/dist/assets");
  const out = {};

  if (existsSync(genWasm) && statSync(genWasm).isFile()) {
    out.wasm = fileSizes(genWasm);
  }
  const indexJs = findMatchingAsset(distAssets, /^index-.*\.js$/);
  if (indexJs) out.entryJs = fileSizes(indexJs);
  const vpJs = findMatchingAsset(distAssets, /^Viewport3D-.*\.js$/);
  if (vpJs) out.viewportJs = fileSizes(vpJs);
  const threeJs = findMatchingAsset(distAssets, /^three-vendor-.*\.js$/);
  if (threeJs) out.threeVendorJs = fileSizes(threeJs);

  return out;
}

async function runWasmMicroBench(iterations = 20) {
  const genDir = path.join(repoRoot, "apps/desktop/src/api/generated");
  const gluePath = path.join(genDir, "prism.js");
  const wasmPath = path.join(genDir, "prism_bg.wasm");
  if (!existsSync(gluePath) || !existsSync(wasmPath)) {
    return { skipped: true, reason: "Run `npm --prefix apps/desktop run build` to build WASM first." };
  }

  const glue = await import(pathToFileURL(gluePath).href);
  const bytes = readFileSync(wasmPath);
  const tInit = performance.now();
  await glue.default({ module_or_path: bytes });
  const initMs = Number((performance.now() - tInit).toFixed(2));

  if (typeof glue.session_command_v2 !== "function") {
    return { skipped: true, reason: "Generated prism.js is missing session_command_v2 export." };
  }

  const placement = {
    origin: { x: 0, y: 0, z: 0 },
    x_axis: { x: 1, y: 0, z: 0 },
    y_axis: { x: 0, y: 1, z: 0 },
    normal: { x: 0, y: 0, z: 1 },
  };
  const send = (documentId, req) => {
    const reply = JSON.parse(glue.session_command_v2(JSON.stringify({ protocolVersion: 2, documentId, ...req })));
    if (!reply?.ok) throw new Error(`session_command_v2 failed: ${JSON.stringify(reply)}`);
    return reply;
  };

  let totalOps = 0;
  const t0 = performance.now();
  for (let i = 0; i < iterations; i += 1) {
    const docId = `bench-v2-${i}`;
    send(docId, { op: "open" });
    send(docId, {
      op: "execute",
      expectedRevision: 0,
      command: { type: "box", id: `box-${i}`, placement, width: 4, depth: 3, height: 2 },
    });
    send(docId, { op: "read", expectedRevision: 1, chordTolerance: 0.001 });
    send(docId, { op: "undo", expectedRevision: 1 });
    send(docId, { op: "redo", expectedRevision: 0 });
    send(docId, { op: "close", expectedRevision: 1 });
    totalOps += 6;
  }
  const totalMs = Number((performance.now() - t0).toFixed(2));
  return {
    skipped: false,
    initMs,
    iterations,
    totalOps,
    totalMs,
    avgMsPerOp: Number((totalMs / totalOps).toFixed(3)),
    opsPerSec: Math.round((totalOps * 1000) / Math.max(totalMs, 0.01)),
  };
}

function timedCommand(label, cmd, cmdArgs, cwd) {
  const t0 = performance.now();
  try {
    execFileSync(cmd, cmdArgs, { cwd, stdio: "inherit", shell: process.platform === "win32" });
    return { label, ok: true, durationSec: Number(((performance.now() - t0) / 1000).toFixed(2)) };
  } catch (err) {
    return { label, ok: false, durationSec: Number(((performance.now() - t0) / 1000).toFixed(2)), error: err.message };
  }
}

async function main() {
  const report = {
    generatedAt: new Date().toISOString(),
    architecture: collectArchitecture(),
    bundle: collectBundleFootprint(),
    wasmBench: await runWasmMicroBench(20),
    suites: [],
  };

  if (fullMode) {
    report.suites.push(
      timedCommand("cargo test --workspace --exclude tomo-desktop", "cargo", ["test", "--workspace", "--exclude", "tomo-desktop"], repoRoot),
      timedCommand("npm --prefix apps/desktop run build", "npm", ["--prefix", "apps/desktop", "run", "build"], repoRoot),
      timedCommand("npm --prefix apps/desktop test", "npm", ["--prefix", "apps/desktop", "test"], repoRoot),
    );
  }

  if (jsonMode) {
    console.log(JSON.stringify(report, null, 2));
    return;
  }

  console.log("# TOMO3D Benchmark Report");
  console.log("");
  console.log("## 1. Architecture Metrics");
  console.log("| Metric | Value |");
  console.log("| --- | ---: |");
  for (const [k, v] of Object.entries(report.architecture)) {
    console.log(`| ${k} | ${v ?? "N/A"} |`);
  }

  console.log("");
  console.log("## 2. Bundle & WASM Footprint");
  const bundleEntries = Object.entries(report.bundle);
  if (bundleEntries.length === 0) {
    console.log("- Skipped (no built artifacts found; run `npm --prefix apps/desktop run build`).");
  } else {
    console.log("| Artifact | File | Raw (kB) | Gzip (kB) |");
    console.log("| --- | --- | ---: | ---: |");
    for (const [key, info] of bundleEntries) {
      console.log(`| ${key} | \`${info.file}\` | ${info.rawKB} | ${info.gzipKB} |`);
    }
  }

  console.log("");
  console.log("## 3. Rust WASM `session_command_v2` Micro-Benchmark");
  if (report.wasmBench.skipped) {
    console.log(`- Skipped: ${report.wasmBench.reason}`);
  } else {
    const b = report.wasmBench;
    console.log(`- WASM init: **${b.initMs} ms**`);
    console.log(`- Cycles: **${b.iterations}** (${b.totalOps} ops: open → box → read → undo → redo → close)`);
    console.log(`- Total: **${b.totalMs} ms** | Avg: **${b.avgMsPerOp} ms/op** | Throughput: **${b.opsPerSec} ops/s**`);
  }

  if (report.suites.length > 0) {
    console.log("");
    console.log("## 4. Full Suite Timings");
    console.log("| Suite | Status | Duration (s) |");
    console.log("| --- | :---: | ---: |");
    for (const s of report.suites) {
      console.log(`| \`${s.label}\` | ${s.ok ? "PASS" : "FAIL"} | ${s.durationSec} |`);
    }
  }
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
