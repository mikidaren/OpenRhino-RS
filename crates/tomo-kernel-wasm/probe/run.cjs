// Run in the crate directory. Synthetic fixture and loopback-only browser.
const assert = require("node:assert/strict");
const { execFileSync } = require("node:child_process");
const { chromium } = require("playwright-core");
const { resolve } = require("node:path");
const url = "http://127.0.0.1:18906/";

async function probe(browser) {
  const args = ["--locked", "--release", "--features", "session-probe"];
  const seed = execFileSync("cargo", ["run", ...args, "--example", "session_seed"],
    { maxBuffer: 16000000, encoding: "utf8" });
  execFileSync("cargo", ["build", ...args, "--lib", "--target", "wasm32-unknown-unknown"]);
  execFileSync("wasm-bindgen", ["--target", "web", "--out-dir", "target/session", "--out-name", "kernel",
    "target/wasm32-unknown-unknown/release/tomo_kernel_wasm.wasm"]);
  const page = await browser.newPage();
  await page.route("**/*", route => {
    const u = route.request().url();
    if (u === url) return route.fulfill({ body: "<!doctype html>", contentType: "text/html" });
    for (const file of ["worker.mjs", "kernel.js", "kernel_bg.wasm"]) {
      if (u === url + file) return route.fulfill({
        path: resolve(file === "worker.mjs" ? "probe" : "target/session", file),
        contentType: file.endsWith(".wasm") ? "application/wasm" : "text/javascript",
      });
    }
    return route.abort();
  });
  await page.goto(url);
  const result = await page.evaluate(async seed => {
    let w, id = 0;
    const receive = () => new Promise((res, rej) => {
      w.onmessage = e => res(e.data);
      w.onerror = e => rej(Error(e.message));
    });
    async function ask(op, fields = {}) {
      w.postMessage({ protocolVersion: 1, unit: "m", id: ++id, op, ...fields });
      const r = await receive();
      if (r.id !== id || r.protocolVersion !== 1) throw Error("unexpected response");
      if (r.mesh) r.detached = (await receive()).detached;
      return r;
    }
    async function start(snapshot) {
      w?.terminate();
      w = new Worker("./worker.mjs", { type: "module" });
      if (await receive() !== "ready") throw Error("no worker");
      return (await ask("open", { snapshot })).handles;
    }
    const save = async () => (await ask("snapshot")).snapshot;
    const owners = await start(seed);
    const initial = await save();
    const target = { handle: owners[0].handle, faceId: "slab/face/z+", distance: -0.05 };
    const box = { handle: owners[499].handle, faceId: "box499/face/z+", distance: -1 };
    const times = [];
    let boxBytes;
    const size = obj => new TextEncoder().encode(JSON.stringify(obj)).length;
    for (let n = 0; n < 120; n++) {
      const start = performance.now();
      const preview = await ask("preview", box);
      if (preview.volume !== 48 || preview.handle !== box.handle) throw Error("wrong box");
      if (n >= 20) times.push(performance.now() - start);
      if (n === 119) {
        const { mesh, detached, ...metadata } = preview;
        boxBytes = {
          inputJson: size({ protocolVersion: 1, unit: "m", id, op: "preview", ...box }),
          metadataJson: size(metadata), buffers: Object.values(mesh).reduce((s,v) => s + v.byteLength, 0),
        };
      }
    }
    times.sort((a,b) => a-b);
    const a = await ask("preview", target);
    const during = await save();
    const b = await ask("preview", target);
    const stale = await ask("commit", { lease: a.lease });
    await ask("cancel", { lease: b.lease });
    const cancelled = await ask("commit", { lease: b.lease });
    const afterCancel = await save();
    const invalid = await ask("preview", { ...target, distance: -0.2 });
    const c = await ask("preview", target);
    // Mock host CAS, not app integration: a worker receipt alone cannot publish.
    const host = { doc: {}, rev: 0, snapshot: initial };
    function accept(base, receipt) {
      if (!receipt.ok || base.doc !== host.doc || base.rev !== host.rev) {
        w.terminate();
        return false;
      }
      const bodies = JSON.parse(host.snapshot);
      if (receipt.body.shell.id !== bodies[0].shell.id) throw Error("wrong shell");
      bodies[0] = receipt.body;
      host.snapshot = JSON.stringify(bodies);
      host.rev++;
      return true;
    }
    const base = { ...host };
    const receipt = await ask("commit", { lease: c.lease });
    if (!accept(base, receipt)) throw Error("missing host commit");
    const repeated = await ask("commit", { lease: c.lease });
    const old = await ask("preview", target);
    const snapshot = host.snapshot;
    const confirmed = await save();
    const pending = await ask("preview", { ...target, handle: receipt.handle });
    const fresh = await start(snapshot);
    const orphan = await ask("commit", { lease: pending.lease });
    const obsolete = await ask("preview", { ...target, handle: receipt.handle });
    const reopened = await save();
    const next = await ask("preview", { ...target, handle: fresh[0].handle });
    const staleBase = { ...host };
    const inflight = ask("commit", { lease: next.lease });
    host.rev++; // unrelated host edit before a successful worker ACK
    const late = await inflight;
    if (!late.ok || accept(staleBase, late)) throw Error("stale publication");
    const recovered = await start(host.snapshot);
    const discarded = await ask("preview", { ...target, handle: late.handle });
    const retry = await ask("preview", { ...target, handle: recovered[0].handle });
    const rolledBack = JSON.stringify(JSON.parse(await save())) === snapshot;
    w.terminate();
    return {
      boxBytes, rolledBack, discarded: discarded.error, retryVolume: retry.volume,
      boxRoundtripMs: [times[49],times[94]], rejection: invalid.error,
      owners: owners.length, detached: c.detached, bytes: Object.values(c.mesh).map(a => a.byteLength),
      typed: c.mesh.positions instanceof Float32Array && c.mesh.indices instanceof Uint32Array,
      mapped: c.triangleFaceIds.length === c.mesh.indices.length / 3,
      volumes: [c.volume, next.volume], noMutation: initial === during && initial === afterCancel,
      rejected: [stale, cancelled, repeated, old, orphan, obsolete].map(r => r.error),
      onlyTarget: JSON.stringify(JSON.parse(confirmed)) === snapshot,
      restored: JSON.stringify(JSON.parse(reopened)) === snapshot,
      clean: !snapshot.includes(receipt.handle) && !snapshot.includes(c.lease),
    };
  }, seed);
  console.log(result);
  assert.equal(result.owners, 500);
  assert.ok(result.rolledBack && Math.abs(result.retryVolume - 2.2) < 1e-12);
  assert.equal(result.discarded, "staleHandle");
  assert.equal(result.rejection, "wouldCollapse");
  assert.deepEqual(result.detached, [0,0,0,0]);
  assert.ok(result.bytes.every(b => b > 0) && result.typed && result.mapped);
  assert.ok(result.noMutation && result.onlyTarget && result.restored && result.clean);
  assert.ok(Math.abs(result.volumes[0] - 3.3) < 1e-12 && Math.abs(result.volumes[1] - 2.2) < 1e-12);
  assert.deepEqual(result.rejected, ["staleLease","staleLease","staleLease","staleHandle","staleLease","staleHandle"]);
}

(async () => {
  const browser = await chromium.launch({ executablePath: process.env.CAD_CHROMIUM });
  try { await probe(browser); } finally { await browser.close(); }
})().catch(e => { console.error(e); process.exitCode = 1; });
