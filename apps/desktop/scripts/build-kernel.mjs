// Default desktop/web build of the locked Rust kernel. Never use an old loader.
import { execFileSync } from "node:child_process";
import {
  mkdirSync, mkdtempSync, readdirSync, readFileSync, renameSync, rmSync,
} from "node:fs";
import { fileURLToPath, pathToFileURL } from "node:url";
import { join } from "node:path";

const crate = fileURLToPath(new URL("../../../crates/tomo-kernel-wasm/", import.meta.url));
const out = fileURLToPath(new URL("../src/api/generated/", import.meta.url));
const dist = fileURLToPath(new URL("../dist/assets/", import.meta.url));
const target = "wasm32-unknown-unknown";
const build = join(crate, "target");
const wasm = join(build, target, "release/tomo_kernel_wasm.wasm");
const files = ["prism.js", "prism_bg.wasm"];

async function generatedKernel(dir, bytes) {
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
    console.log("Compiled and verified Rust kernel WASM");
  } catch (error) {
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
