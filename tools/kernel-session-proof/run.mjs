import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { once } from "node:events";
import { access, readFile, readdir, writeFile } from "node:fs/promises";
import { createServer } from "node:http";
import { createRequire } from "node:module";
import { basename, extname, resolve, sep } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { compare, replay } from "./replay.mjs";

const local = (path) => fileURLToPath(new URL(path, import.meta.url));
const dist = resolve(process.env.TOMO_PROOF_DIST || local("../../apps/desktop/dist/"));
const wasmPath = process.env.TOMO_PROOF_WASM ||
  local("../../apps/desktop/src/api/generated/prism_bg.wasm");
const nativeBin = process.argv[2] || local(
  "./native/target/debug/tomo715-native-host-replay" + (process.platform === "win32" ? ".exe" : ""),
);
await access(nativeBin);
const require = createRequire(import.meta.url);
const { chromium } = require(process.env.TOMO_PROOF_PLAYWRIGHT || "playwright-core");
const assetNames = await readdir(resolve(dist, "assets"));
const workerName = only(assetNames.filter((name) => /^kernelSession\.worker-.*\.js$/.test(name)));
const wasmName = only(assetNames.filter((name) => /^prism_bg-.*\.wasm$/.test(name)));
const expectedWasm = sha(await readFile(wasmPath));
assert.equal(sha(await readFile(resolve(dist, "assets", wasmName))), expectedWasm,
  "standard dist does not contain the freshly generated Rust WASM");
const workerUrl = "/assets/" + workerName;

function only(rows) {
  assert.equal(rows.length, 1, "expected exactly one standard production asset: " + rows.join(", "));
  return rows[0];
}
function sha(data) { return createHash("sha256").update(data).digest("hex"); }
function deadline(work, label, ms = 15_000) {
  let timer;
  return Promise.race([work, new Promise((_, reject) => {
    timer = setTimeout(() => reject(new Error(label + " timed out")), ms);
  })]).finally(() => clearTimeout(timer));
}

const loads = [];
let phase = "wire";
const server = createServer(async (req, res) => {
  try {
    const { pathname } = new URL(req.url, "http://127.0.0.1");
    if (pathname === "/__p0_proof") return res.writeHead(200, {
      "Content-Type": "text/html", "Cache-Control": "no-store",
    }).end("<!doctype html><title>P0 Worker replay</title>");
    const file = resolve(dist, "." + (pathname === "/" ? "/index.html" : pathname));
    if (!file.startsWith(dist + sep)) return res.writeHead(403).end();
    const data = await readFile(file);
    if (basename(file) === wasmName) {
      loads.push({ phase, asset: wasmName, sha256: sha(data) });
      if (phase === "blocked") return res.writeHead(503).end("P0 injected WASM absence");
    }
    const mime = { ".html": "text/html", ".js": "text/javascript",
      ".css": "text/css", ".wasm": "application/wasm" };
    res.writeHead(200, { "Content-Type": mime[extname(file)] ||
      "application/octet-stream", "Cache-Control": "no-store" }).end(data);
  } catch {
    res.writeHead(404).end();
  }
});
server.listen(0, "127.0.0.1");
await once(server, "listening");
const origin = `http://127.0.0.1:${server.address().port}`;

let native, nativeOut;
function restartNative() {
  native?.kill();
  native = spawn(nativeBin, [], { stdio: ["pipe", "pipe", "inherit"] });
  nativeOut = createInterface({ input: native.stdout })[Symbol.asyncIterator]();
}
async function sendNative(raw) {
  native.stdin.write(raw + "\n");
  const item = await deadline(nativeOut.next(), "native receipt");
  assert.ok(!item.done, "Tauri host leaf exited before sending a reply");
  return item.value;
}
async function newContext(browser) {
  const context = await browser.newContext();
  await context.route("**/*", (route) => route.request().url().startsWith(origin + "/")
    ? route.continue() : route.abort());
  return context;
}
function track(page, phase) {
  page.on("worker", (worker) => workers.push({ phase, asset: new URL(worker.url()).pathname }));
  page.on("pageerror", (e) => pageErrors.push({ phase, message: e.message }));
}
const workers = [], pageErrors = [];

let browser;
try {
  restartNative();
  const nativeRows = await replay(sendNative, restartNative);
  browser = await chromium.launch({
    executablePath: process.env.TOMO_PROOF_CHROMIUM || undefined,
    args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"],
  });
  const wire = await newContext(browser);
  const wirePage = await wire.newPage();
  track(wirePage, "wire");
  async function restartWorker() {
    await wirePage.goto(origin + "/__p0_proof");
    await wirePage.evaluate((url) => {
      const worker = new Worker(url, { type: "module" });
      let id = 0;
      globalThis.sendP0 = (input) => new Promise((resolve, reject) => {
        const key = ++id;
        const receive = ({ data }) => {
          if (data?.id !== key) return;
          worker.removeEventListener("message", receive);
          if (typeof data.output === "string") resolve(data.output);
          else reject(new Error(data.transportError || "invalidKernelReply"));
        };
        worker.addEventListener("message", receive);
        worker.postMessage({ id: key, input });
      });
    }, workerUrl);
  }
  await restartWorker();
  const workerRows = await replay((raw) => deadline(
    wirePage.evaluate((input) => globalThis.sendP0(input), raw), "actual dist Worker receipt",
  ), restartWorker);
  const parity = compare(nativeRows, workerRows);
  await wire.close();

  const smoke = {};
  for (phase of ["healthy", "blocked"]) {
    const context = await newContext(browser);
    const page = await context.newPage();
    track(page, phase);
    await page.goto(origin + "/");
    const main = page.locator("main.workspace");
    await main.waitFor({ timeout: 15_000 });
    if (phase === "healthy") {
      await page.locator('main[data-kernel-session-revision="0"]').waitFor({ timeout: 15_000 });
      smoke.healthy = { revision: await main.getAttribute("data-kernel-session-revision") };
    } else {
      const notice = page.getByText(/Rust kernel unavailable\. Exact authoring is closed\. kernelUnavailable/).first();
      await notice.waitFor({ timeout: 15_000 });
      const revision = await main.getAttribute("data-kernel-session-revision");
      assert.equal(revision, null, "missing Rust WASM must not publish a session revision");
      smoke.blocked = { revision, notice: await notice.textContent() };
    }
    await context.close();
  }
  for (const [name, count] of [["wire", 2], ["healthy", 1], ["blocked", 1]]) {
    assert.equal(loads.filter((item) => item.phase === name).length, count, "WASM loads in " + name);
    assert.equal(workers.filter((item) => item.phase === name && item.asset === workerUrl).length,
      count, "production Workers in " + name);
  }
  assert.ok(loads.every((item) => item.sha256 === expectedWasm));
  assert.deepEqual(pageErrors, []);
  const summary = { parity, smoke, loads, workers, pageErrors };
  if (process.env.TOMO_PROOF_OUTPUT) await writeFile(process.env.TOMO_PROOF_OUTPUT,
    JSON.stringify({ ...summary, nativeRows, workerRows }, null, 2) + "\n");
  console.log(JSON.stringify(summary, null, 2));
} finally {
  native?.kill();
  await browser?.close();
  await new Promise((done) => server.close(done));
}
