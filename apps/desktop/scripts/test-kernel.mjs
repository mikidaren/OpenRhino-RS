// Optional, synthetic-only parity of the real Vite bridge and native CLI.
// No UI, application server, Tauri runtime or network is required.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createRequire } from "node:module";
import { resolve } from "node:path";
import { build } from "vite";

const { chromium } = createRequire(import.meta.url)("playwright-core");
const base = "/OpenRhino-RS/";
const origin = "http://127.0.0.1:18499" + base;
const cli = resolve("../../tools/kernel-smoke/target/release/kernel-smoke" + (process.platform === "win32" ? ".exe" : ""));

async function check(page, output, enabled, blocked) {
  let workers = 0, loads = 0;
  page.on("worker", () => workers++);
  await page.route("**/*", route => {
    const url = route.request().url();
    if (url === origin) return route.fulfill({ body: "<!doctype html>", contentType: "text/html" });
    const item = output.find(c => origin + c.fileName === url);
    if (!item) return route.abort();
    const wasm = url.endsWith(".wasm");
    if (wasm) {
      loads++;
      if (blocked) return route.abort();
    }
    return route.fulfill({ body: Buffer.from(item.code ?? item.source),
      contentType: wasm ? "application/wasm" : "text/javascript" });
  });
  await page.goto(origin);
  const rows = await page.evaluate(async name => {
    const { runPrismCommand: run, isPrismKernelEnabled } = await import("./" + name);
    const calls = [];
    async function send(request) {
      const reply = await run(request);
      calls.push([request, reply]);
      return reply;
    }
    const header = { version: 1, unit: "m" };
    const placed = { version: 2, unit: "m" };
    const placement = {
      origin: [100000000.125, -40000000.375, 1000000.25],
      xAxis: [0.8130186879010576, 0.5112918471750422, -0.2785341274170473],
      yAxis: [-0.45375913575998295, 0.856168221462352, 0.24714089761175967],
      zAxis: [0.36483319453963614, -0.07454276336658207, 0.928084110731176],
    };
    const create = { ...placed, op: "createBox", dims: [6,4,3], shellId: "demo", placement };
    const [seed, box] = await Promise.all([send({ ...header, op: "createBox", dims: [6,4,3], shellId: "demo" }), send(create)]);
    if (seed.ok) {
      const move = { ...header, op: "resizeFace", faceId: "demo/face/z+", distance: -1, body: seed.body };
      const [changed] = await Promise.all([send(move), send({ ...move, distance: -3 }), send({ ...move, version: 2 })]);
      await send({ ...header, op: "read", body: changed.body });
    }
    if (box.ok) {
      const restore = body => send({ ...placed, op: "read", body: JSON.parse(JSON.stringify(body)) });
      const top = { ...placed, op: "resizeFace", faceId: "demo/face/z+", distance: -1 };
      const reopened = await restore(box.body);
      const first = await send({ ...top, body: reopened.body });
      const second = await send({ ...top, body: first.body, faceId: "demo/face/x-", distance: 0.5 });
      await restore(second.body);
      await send({ ...top, body: second.body, distance: -2 });
      await send({ ...create, placement: { ...placement, zAxis: placement.xAxis } });
      await send({ ...create, placement: { ...placement, origin: [1e20, 1e20, 1e20] } });
    }
    // Raw future request: Rust returns a v1 unsupportedVersion error. The bridge
    // must not allow even an error envelope from the wrong protocol through.
    const mismatch = box.ok ? await run({ ...create, version: 3 }) : undefined;
    return { enabled: isPrismKernelEnabled(), calls, mismatch };
  }, output.find(c => c.isEntry).fileName);
  const outcomes = rows.calls.map(([, r]) => r.ok ? (r.localTopology ?? r.topology).volume : r.error);
  console.log({ enabled, blocked, workers, loads, outcomes });
  assert.equal(rows.enabled, enabled);
  assert.equal(workers, Number(enabled));
  assert.equal(loads, Number(enabled));
  if (!enabled || blocked) return assert.deepEqual(outcomes, ["kernelUnavailable", "kernelUnavailable"]);
  assert.equal(rows.mismatch.error, "invalidKernelReply");
  assert.deepEqual(outcomes, [72, 72, 48, "wouldCollapse", "invalidBody", 48,
    72, 48, 52, 52, "wouldCollapse", "invalidPlacement", "precisionLoss"]);
  const [, seed] = rows.calls[0];
  const [create, box] = rows.calls[1];
  assert.deepEqual(box.localTopology, seed.topology);
  assert.deepEqual(box.localMesh, seed.mesh);
  const ids = t => t.faces.map(f => [f.faceId, f.loopId, ...f.edgeIds]);
  for (const [, reply] of rows.calls.slice(6, 10)) {
    assert.deepEqual(reply.body.placement, create.placement);
    assert.deepEqual(ids(reply.localTopology), ids(seed.topology));
    assert.deepEqual(reply.triangleFaceIds, seed.triangleFaceIds);
    for (const p of [...reply.localMesh.positions, ...reply.localMesh.edges])
      assert.ok(p.every(v => Math.abs(v) <= 3.5));
  }
  assert.deepEqual(rows.calls[8][1], rows.calls[9][1]);
  for (const [request, reply] of rows.calls) {
    const native = JSON.parse(execFileSync(cli, [JSON.stringify(request)], { encoding: "utf8" }));
    assert.deepEqual(reply, native);
  }
}

const browser = await chromium.launch({ executablePath: process.env.CAD_CHROMIUM });
try {
  for (const enabled of [false, true]) {
    process.env.VITE_PRISM_WASM = enabled ? "1" : "0";
    const { output } = await build({ logLevel: "error", base, build: { write: false,
      rollupOptions: { input: resolve("src/api/prismKernel.ts"), preserveEntrySignatures: "strict" } } });
    assert.equal(output.some(c => c.fileName.endsWith(".wasm")), enabled);
    for (const blocked of enabled ? [true, false] : [false]) {
      const page = await browser.newPage();
      await check(page, output, enabled, blocked);
      await page.close();
    }
  }
} finally { await browser.close(); }
