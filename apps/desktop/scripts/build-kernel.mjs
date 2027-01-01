// Default desktop/web build of the locked Rust kernel. Never use an old loader.
import { execFileSync } from "node:child_process";
import {
  existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, renameSync, rmSync,
} from "node:fs";
import { fileURLToPath, pathToFileURL } from "node:url";
import { join } from "node:path";
import { computeWasmFingerprint, readStamp, writeStamp } from "./wasmFingerprint.mjs";

const repoRoot = fileURLToPath(new URL("../../../", import.meta.url));
const stampPath = fileURLToPath(new URL("../.wasm-cache/kernel.stamp.json", import.meta.url));

const crate = fileURLToPath(new URL("../../../crates/tomo-kernel-wasm/", import.meta.url));
const out = fileURLToPath(new URL("../src/api/generated/", import.meta.url));
const dist = fileURLToPath(new URL("../dist/assets/", import.meta.url));
const target = "wasm32-unknown-unknown";
const build = join(crate, "target");
const wasm = join(build, target, "release/tomo_kernel_wasm.wasm");
const files = ["prism.js", "prism_bg.wasm"];
const maxKernelBytes = 25 * 1024 * 1024;

function verifySessionV2(glue) {
  if (typeof glue.session_command_v2 !== "function") {
    throw Error("Generated Rust WASM is missing the session_command_v2 export");
  }
  const documentId = "build-probe-session-v2";
  const entityId = "build-probe-v2";
  const placement = {
    origin: { x: 0, y: 0, z: 0 },
    x_axis: { x: 1, y: 0, z: 0 },
    y_axis: { x: 0, y: 1, z: 0 },
    normal: { x: 0, y: 0, z: 1 },
  };
  const send = request => JSON.parse(glue.session_command_v2(JSON.stringify({
    protocolVersion: 2, documentId, ...request,
  })));
  const opened = send({ op: "open" });
  const created = send({ op: "execute", expectedRevision: 0,
    command: { type: "box", id: entityId, placement, width: 1, depth: 2, height: 3 } });
  const read = send({ op: "read", expectedRevision: 1, chordTolerance: 0.001 });
  const closed = send({ op: "close", expectedRevision: 1 });
  const same = (reply, op, revision) => reply?.ok === true && reply.protocolVersion === 2 &&
    reply.documentId === documentId && reply.result?.op === op && reply.revision === revision;
  const view = read.result?.views?.[0];
  if (!same(opened, "open", 0) || !same(created, "execute", 1) ||
      !same(read, "read", 1) || !same(closed, "close", 1) ||
      created.result.reply?.base_revision !== 0 || created.result.reply?.revision !== 1 ||
      read.result.undoDepth !== 1 || read.result.redoDepth !== 0 || read.result.views.length !== 1 ||
      view?.entityId !== entityId || view.display?.kind !== "body" || view.display.status !== "ready" ||
      view.display.indices?.length !== 36 || view.display.triangleFaceIds?.length !== 12 ||
      view.display.edgeSegmentIds?.length !== 12) {
    throw Error("Generated Rust WASM did not retain the exact v2 Box and its topology in the session");
  }
}

function verifyCurveLengthV2(glue) {
  const p = (x, y, z = 0) => ({ x, y, z });
  const id = "c";
  const placement = {
    origin: p(3, 4, 5), x_axis: p(1, 0, 0), y_axis: p(0, 0, 1), normal: p(0, -1, 0),
  };
  const line = (start, end) => ({ type: "line", id, start, end });
  const polyline = closed => ({ type: "polyline", id, closed, points: [p(0, 0), p(3, 0), p(3, 4)] });
  const nurbs = (controls, degree, knots) => ({ type: "nurbs_curve", id, degree, knots, controls, closed: false });
  const weighted = [[0, 0, 0, 2], [3, 0, 0, 3], [3, 4, 0, 5]];
  const quarter = [[2, 0, 0, 1], [2, 2, 0, Math.SQRT1_2], [0, 2, 0, 1]];
  const cases = [
    ["line", line(p(0, 0), p(3, 4)), 5],
    ["3d-line", line(p(10, 20, 31), p(13, 24, 43)), 13],
    ["tilted-circle", { type: "circle", id, placement, radius: 2 }, 4 * Math.PI],
    ["tilted-arc", { type: "arc", id, placement, radius: 2, angles: { min: 0, max: Math.PI / 2 } }, Math.PI],
    ["open-polyline", polyline(false), 7],
    ["closed-polyline", polyline(true), 12],
    ["tilted-rectangle", { type: "rectangle", id, placement, width: 3, height: 4 }, 14],
    ["weighted-L", nurbs(weighted, 1, [2, 2, 3, 7, 7]), 7],
    ["weighted-L-reversed", nurbs([...weighted].reverse(), 1, [2, 2, 6, 7, 7]), 7],
    ["rational-quarter", nurbs(quarter, 2, [2, 2, 2, 7, 7, 7]), Math.PI, 1e-9],
    ["rational-quarter-reversed", nurbs([...quarter].reverse(), 2, [2, 2, 2, 7, 7, 7]), Math.PI, 1e-9],
  ];
  for (const [name, command, expected, tolerance = 0] of cases) {
    const documentId = `build-probe-length-${name}`;
    const send = (op, fields = {}) => JSON.parse(glue.session_command_v2(JSON.stringify({
      protocolVersion: 2, documentId, op, ...fields,
    })));
    const same = (reply, op, revision) => reply?.ok === true && reply.protocolVersion === 2 &&
      reply.documentId === documentId && reply.result?.op === op && reply.revision === revision;
    const opened = send("open");
    if (!same(opened, "open", 0)) throw Error(`CurveLength WASM smoke ${name}: could not open probe`);
    const created = send("execute", { expectedRevision: 0, command });
    if (!same(created, "execute", 1)) throw Error(`CurveLength WASM smoke ${name}: ${JSON.stringify(created)}`);
    const checkpoint = () => send("checkpoint", { expectedRevision: 1 });
    const measure = expectedRevision => send("measure_curve_length", { expectedRevision, entityId: id });
    const before = checkpoint();
    const actual = measure(1);
    const stale = measure(0);
    const after = checkpoint();
    const closed = send("close", { expectedRevision: 1 });
    const metres = actual.result?.metres;
    if (!same(actual, "measure_curve_length", 1) || !Number.isFinite(metres) ||
        Math.abs(metres - expected) > tolerance) {
      throw Error(`CurveLength WASM smoke ${name}: wanted ${expected} m, received ${JSON.stringify(actual)}`);
    }
    if (!same(before, "checkpoint", 1) || !same(after, "checkpoint", 1) ||
        typeof before.result.archive !== "string" || !before.result.archive ||
        before.result.archive !== after.result.archive ||
        stale.ok !== false || stale.error?.code !== "staleRevision" || stale.revision !== 1 ||
        !same(closed, "close", 1)) {
      throw Error(`CurveLength WASM smoke ${name}: measurement did not preserve checkpoint bytes and revision`);
    }
  }
  console.log("Verified Rust WASM CurveLength: 7 analytic / 4 authored NURBS, read-only checkpoint parity");
}

async function generatedKernel(dir, bytes) {
  if (bytes.length >= maxKernelBytes) {
    throw Error(`Generated Rust kernel WASM is ${bytes.length} bytes; must be below 25 MiB`);
  }
  const glue = await import(pathToFileURL(join(dir, files[0])).href);
  await glue.default({ module_or_path: bytes });
  if (typeof glue.session_command !== "function") {
    throw Error("Generated Rust WASM is missing the session_command export");
  }
  const documentId = "build-probe-session";
  const command = { op: "createBox", shellId: "build-probe", dims: [1, 2, 3] };
  const send = request => JSON.parse(glue.session_command(JSON.stringify({
    protocolVersion: 1, documentId, ...request,
  })));
  const opened = send({ op: "open" });
  const created = send({ op: "apply", expectedRevision: 0, command });
  const read = send({ op: "read" });
  const closed = send({ op: "close", expectedRevision: 1 });
  const sameDocument = reply => reply?.ok === true && reply.protocolVersion === 1 && reply.documentId === documentId;
  if (![opened, created, read, closed].every(sameDocument) ||
      opened.revision !== 0 || opened.bodies?.length !== 0 ||
      created.revision !== 1 || read.revision !== 1 || read.bodies?.length !== 1 ||
      JSON.stringify(created.bodies) !== JSON.stringify(read.bodies) ||
      read.bodies[0].body?.format !== "tomo.brep/1" ||
      read.bodies[0].body.shell?.id !== command.shellId ||
      read.bodies[0].display?.volume !== 6 || closed.revision !== 1 || closed.bodies?.length !== 0) {
    throw Error("Generated Rust WASM did not retain the exact createBox result in its session");
  }
  verifySessionV2(glue);
  verifyCurveLengthV2(glue);
  // A shared prototype must stay shared when projected outside a document.
  const source = readFileSync(join(crate, "tests/fixtures/asset-table.step"), "utf8");
  const table = JSON.parse(glue.project_step_asset_v1(source));
  const children = table.nodes?.[table.roots?.[0]]?.children;
  if (table.meshes?.length !== 2 || children?.length !== 5 ||
      children[1][0] !== children[4][0] || Math.abs(children[4][1][12] - 0.706) > 1e-9) {
    throw Error("STEP asset projection lost a part, placement or shared prototype");
  }
  return glue;
}

async function verifyDist() {
  const expected = readFileSync(join(out, files[1]));
  const entries = readdirSync(dist);
  const assets = entries.filter(name => /^prism_bg-.*\.wasm$/.test(name));
  if (assets.length !== 1) throw Error("Vite did not bundle one freshly compiled Rust kernel WASM");
  const bundled = readFileSync(join(dist, assets[0]));
  if (!bundled.equals(expected)) throw Error("Bundled Rust kernel WASM differs from the fresh build");
  await generatedKernel(out, bundled);

  const workers = entries.filter(name => /^kernelSession\.worker-.*\.js$/.test(name));
  if (workers.length !== 1) throw Error("Vite did not bundle the production kernel session Worker");
  const worker = readFileSync(join(dist, workers[0]), "utf8");
  if (!worker.includes(assets[0]) || !worker.includes("session_command")) {
    throw Error("Production kernel session Worker does not bind the bundled Rust session WASM");
  }
  console.log("Verified exact Rust kernel and session Worker:", assets[0], workers[0]);
}

async function buildKernel() {
  const options = { cwd: crate, stdio: "inherit" };
  const bindgenVersion = "0.2.130";
  const features = [
    ...(process.env.VITE_CANONICAL_HANDLES === "1" ? ["handles"] : []),
    ...(process.env.VITE_EXACT_STEP === "1" ? ["planar-step-proof"] : []),
  ];
  const force = process.argv.includes("--force") || process.env.TOMO_FORCE_WASM_BUILD === "1";
  const fingerprint = computeWasmFingerprint({
    rootDir: repoRoot,
    files: [
      "Cargo.toml",
      "crates/tomo-kernel-wasm/Cargo.toml",
      "crates/tomo-kernel-wasm/Cargo.lock",
      "crates/tomo-nurbs/Cargo.toml",
      "crates/tomo-cad/Cargo.toml",
      "crates/tomo-skp/Cargo.toml",
      "crates/tomo-blueprint/Cargo.toml",
      "crates/tomo-geom/Cargo.toml",
      "crates/tomo-dxf-arc/Cargo.toml",
      "crates/tomo-subd/Cargo.toml",
      "apps/desktop/scripts/build-kernel.mjs",
      "apps/desktop/scripts/wasmFingerprint.mjs",
    ],
    dirs: [
      "crates/tomo-kernel-wasm/src",
      "crates/tomo-kernel-wasm/tests/fixtures",
      "crates/tomo-nurbs/src",
      "crates/tomo-cad/src",
      "crates/tomo-skp/src",
      "crates/tomo-blueprint/src",
      "crates/tomo-geom/src",
      "crates/tomo-dxf-arc/src",
      "crates/tomo-subd/src",
    ],
    extra: { bindgenVersion, features, target },
  });
  if (!force && files.every(file => existsSync(join(out, file))) &&
      readStamp(stampPath)?.sha256 === fingerprint.sha256) {
    try {
      const glue = await generatedKernel(out, readFileSync(join(out, files[1])));
      if (typeof glue.prism_command !== "function") throw Error("Missing prism_command export");
      const reply = JSON.parse(glue.body_command(JSON.stringify({
        protocolVersion: 1, unit: "m", op: "createBox", shellId: "build-probe", dims: [1, 2, 3],
      })));
      if (reply.ok !== true || reply.body?.format !== "tomo.brep/1" ||
          reply.body.shell?.id !== "build-probe" || reply.localTopology?.volume !== 6) {
        throw Error("Cached Rust kernel did not pass its exact createBox probe");
      }
      console.log("Reusing verified Rust kernel WASM (inputs unchanged; pass --force to rebuild)");
      return;
    } catch (error) {
      console.warn("Cached Rust kernel verification failed; rebuilding:", error.message);
    }
  }
  mkdirSync(out, { recursive: true });
  for (const file of files) rmSync(join(out, file), { force: true });
  rmSync(wasm, { force: true });
  const stage = mkdtempSync(join(out, ".kernel-build-"));
  try {
    const installed = execFileSync("wasm-bindgen", ["--version"], {
      cwd: crate, encoding: "utf8",
    }).trim();
    if (installed !== "wasm-bindgen " + bindgenVersion) {
      throw Error("Expected wasm-bindgen " + bindgenVersion + ", found " + installed);
    }
    execFileSync("cargo", ["build", "--locked", "--release", "--lib",
      ...(features.length ? ["--features", features.join(",")] : []),
      "--target", target, "--target-dir", build], options);
    execFileSync("wasm-bindgen", ["--target", "web", "--out-dir", stage, "--out-name", "prism",
      "--no-typescript", wasm], options);

    const glue = await generatedKernel(stage, readFileSync(join(stage, files[1])));
    if (typeof glue.prism_command !== "function") throw Error("Missing prism_command export");
    const reply = JSON.parse(glue.body_command(JSON.stringify({
      protocolVersion: 1, unit: "m", op: "createBox", shellId: "build-probe", dims: [1, 2, 3],
    })));
    if (reply.ok !== true || reply.body?.format !== "tomo.brep/1" ||
        reply.body.shell?.id !== "build-probe" || reply.localTopology?.volume !== 6) {
      throw Error("Generated Rust kernel did not pass its exact createBox probe");
    }
    for (const file of files) renameSync(join(stage, file), join(out, file));
    writeStamp(stampPath, { sha256: fingerprint.sha256, fileCount: fingerprint.fileCount });
    console.log("Compiled and verified Rust kernel WASM");
  } catch (error) {
    rmSync(stampPath, { force: true });
    for (const file of files) rmSync(join(out, file), { force: true });
    throw error;
  } finally {
    rmSync(stage, { recursive: true, force: true });
  }
}

try {
  if (process.argv[2] === "--verify-dist") await verifyDist();
  else await buildKernel();
} catch (error) {
  console.error("Rust kernel packaging failed:", error.message);
  console.error("Install the wasm32-unknown-unknown Rust target and wasm-bindgen-cli 0.2.130.");
  process.exitCode = 1;
}
