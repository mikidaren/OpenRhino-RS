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

// Convex triangle vs the open rectangular hole. Boundary contact is allowed.
// An area sum or a centroid-only check would miss triangles straddling the rim.
function avoidsHole(tri, hole) {
  const axes = [[1,0], [0,1], ...tri.map(([x,y], i) => {
    const [u,v] = tri[(i+1)%3];
    return [y-v, u-x];
  })];
  return axes.some(([a,b]) => {
    const dot = ([x,y]) => x*a + y*b;
    const t = tri.map(dot), h = hole.map(dot);
    return Math.max(...t) <= Math.min(...h) || Math.max(...h) <= Math.min(...t);
  });
}

function checkPierced(calls) {
  const [create, seed] = calls[0];
  const identity = topology => topology.faces.map(f => [f.faceId, ...f.loops.map(l => [l.loopId, ...l.edgeIds])]);
  for (const [, r] of calls.slice(0,3)) {
    assert.equal(r.ok, true, r.error);
    assert.equal(r.version, 4);
    assert.ok(Math.abs(r.topology.volume - (r === seed ? 4.4 : 3.3)) < 1e-12);
    assert.deepEqual(identity(r.topology), identity(seed.topology));
    assert.deepEqual(r.triangleFaceIds, seed.triangleFaceIds);
    const faces = r.topology.faces;
    assert.equal(new Set(faces.map(f => f.faceId)).size, 10);
    assert.equal(faces.filter(f => f.faceId.startsWith("deck/hole/face/wall/")).length, 4);
    assert.equal(r.triangleFaceIds.length, 32);
    for (const {faceId, loops} of faces) {
      const cap = faceId === "deck/face/z+" || faceId === "deck/face/z-";
      assert.equal(loops.length, cap ? 2 : 1);
      assert.equal(r.triangleFaceIds.filter(id => id === faceId).length, cap ? 8 : 2);
      if (!cap) continue;
      let area = 0;
      r.triangleFaceIds.forEach((id, i) => {
        if (id !== faceId) return;
        const tri = r.mesh.indices.slice(3*i, 3*i+3).map(j => r.mesh.positions[j]);
        assert.ok(avoidsHole(tri, create.inner));
        const [[x,y],[u,v],[s,t]] = tri;
        area += Math.abs((u-x)*(t-y)-(v-y)*(s-x))/2;
      });
      assert.equal(area, 22);
    }
  }
  assert.deepEqual(calls[2][1], { ...calls[1][1], body: calls[2][0].body });
  assert.deepEqual(calls.slice(3).map(([,r]) => r.error),
    ["invalidBody", "invalidProfile", "unsupportedGeometry", "wouldCollapse"]);
}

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
    const profile = { version: 3, unit: "m" };
    const ring = [[0,0],[10,0],[10,3],[4,3],[4,8],[0,8]];
    const make = { ...profile, op: "createProfile", shellId: "slab", ring, height: 0.2 };
    const v4 = { version: 4, unit: "m" };
    const deck = { ...v4, op: "createPiercedProfile", shellId: "deck", height: 0.2,
      outer: [[0,0],[6,0],[6,4],[0,4]], inner: [[2,1],[4,1],[4,2],[2,2]] };
    const [seed, box, slab, pierced] = await Promise.all([
      send({ ...header, op: "createBox", dims: [6,4,3], shellId: "demo" }), send(create), send(make), send(deck),
    ]);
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
    if (slab.ok) {
      const trim = { ...profile, op: "resizeFace", body: slab.body, faceId: "slab/face/z+", distance: -0.05 };
      const next = await send(trim);
      await send({ ...profile, op: "read", body: JSON.parse(JSON.stringify(next.body)) });
      await send({ ...make, ring: [...ring.slice(0,3), ring[2], ...ring.slice(3)] });
      await send({ ...profile, op: "read", body: { ...slab.body, placement } });
      await send({ ...trim, distance: -0.2 });
      await send({ ...trim, faceId: "slab/face/z-" });
    }
    if (pierced.ok && slab.ok) {
      const trim = { ...v4, op: "resizeFace", faceId: "deck/face/z+", distance: -0.05, body: pierced.body };
      const moved = await send(trim);
      await send({ ...v4, op: "read", body: JSON.parse(JSON.stringify(moved.body)) });
      await send({ ...v4, op: "read", body: slab.body });
      await send({ ...deck, inner: [[0,1],[4,1],[4,2],[0,2]] });
      await send({ ...trim, faceId: "deck/hole/face/wall/0" });
      await send({ ...trim, distance: -0.2 });
    }
    const start = calls.length;
    if (box.ok) {
      const tiny = await send({ ...create, shellId: "part", dims: [0.125,0.125,0.125] });
      const shift = { ...placed, op: "translate", body: tiny.body, delta: [0.25,-0.125,1.5] };
      const moved = await send(shift);
      if (moved.ok) await send({ ...placed, op: "read", body: JSON.parse(JSON.stringify(moved.body)) });
      await send({ ...shift, delta: [0,0,0] });
      await send({ ...shift, delta: [1e-8,0,0] });
      await send({ ...shift, delta: [1e18,0,0] });
      await send({ ...shift, placement });
    }
    const translations = calls.splice(start);
    // Raw future request: Rust returns a v1 unsupportedVersion error. The bridge
    // must not allow even an error envelope from the wrong protocol through.
    const mismatch = box.ok ? await run({ ...create, version: 5 }) : undefined;
    return { enabled: isPrismKernelEnabled(), calls: calls.filter(([q]) => q.version !== 4),
      pierced: calls.filter(([q]) => q.version === 4), translations, mismatch };
  }, output.find(c => c.isEntry).fileName);
  const outcomes = rows.calls.map(([, r]) => r.ok ? (r.localTopology ?? r.topology).volume : r.error);
  const pierced = rows.pierced.map(([, r]) => r.ok ? r.topology.volume : r.error);
  const translated = rows.translations.map(([, r]) => r.ok ? r.body.placement.origin : r.error);
  console.log({ enabled, blocked, workers, loads, outcomes, pierced, translated });
  assert.equal(rows.enabled, enabled);
  assert.equal(workers, Number(enabled));
  assert.equal(loads, Number(enabled));
  if (!enabled || blocked) return assert.deepEqual([...outcomes, ...pierced], Array(4).fill("kernelUnavailable"));
  assert.equal(rows.mismatch.error, "invalidKernelReply");
  assert.deepEqual(outcomes.slice(0,14), [72, 72, 10, 48, "wouldCollapse", "invalidBody", 48,
    72, 48, 52, 52, "wouldCollapse", "invalidPlacement", "precisionLoss"]);
  assert.deepEqual(outcomes.slice(16), ["invalidProfile", "invalidBody", "wouldCollapse", "unsupportedGeometry"]);
  const [, seed] = rows.calls[0];
  const [create, box] = rows.calls[1];
  assert.deepEqual(box.localTopology, seed.topology);
  assert.deepEqual(box.localMesh, seed.mesh);
  const ids = t => t.faces.map(f => [f.faceId, f.loopId, ...f.edgeIds]);
  for (const [, reply] of rows.calls.slice(7, 11)) {
    assert.deepEqual(reply.body.placement, create.placement);
    assert.deepEqual(ids(reply.localTopology), ids(seed.topology));
    assert.deepEqual(reply.triangleFaceIds, seed.triangleFaceIds);
    for (const p of [...reply.localMesh.positions, ...reply.localMesh.edges])
      assert.ok(p.every(v => Math.abs(v) <= 3.5));
  }
  assert.deepEqual(rows.calls[9][1], rows.calls[10][1]);
  const slab = rows.calls[2][1];
  for (const reply of [slab, rows.calls[14][1], rows.calls[15][1]]) {
    assert.equal(reply.version, 3);
    assert.ok(Math.abs(reply.topology.volume - (reply === slab ? 10 : 7.5)) < 1e-12);
    assert.deepEqual(ids(reply.topology), ids(slab.topology));
    assert.equal(reply.topology.faces.length, 8);
    assert.equal(new Set(reply.topology.faces.flatMap(f => f.edgeIds)).size, 18);
    for (const {faceId, edgeIds, corners} of reply.topology.faces) {
      assert.equal(corners.length, edgeIds.length);
      assert.equal(reply.triangleFaceIds.filter(id => id === faceId).length, edgeIds.length - 2);
    }
    assert.deepEqual(reply.triangleFaceIds, slab.triangleFaceIds);
    assert.equal(reply.triangleFaceIds.length, 20);
    for (const sign of ["+", "-"]) {
      const cap = "slab/face/z" + sign;
      const { indices, positions } = reply.mesh;
      assert.equal(reply.triangleFaceIds.filter(id => id === cap).length, 4);
      reply.triangleFaceIds.forEach((id, i) => {
        if (id !== cap) return;
        // This L's six vertices only allow triangles wholly on either arm.
        const tri = indices.slice(i*3, i*3+3).map(j => positions[j]);
        assert.ok(tri.every(p => p[0] <= 4) || tri.every(p => p[1] <= 3));
      });
    }
  }
  // JSON persistence changes -0 to 0 in UVs. Compare to the actual saved body;
  // the native/WASM comparison below remains strict for every operation.
  const [read, reopened] = rows.calls[15];
  assert.deepEqual(reopened, { ...rows.calls[14][1], body: read.body });
  checkPierced(rows.pierced);
  const original = rows.translations[0][1];
  const moved = rows.translations[1][1];
  const movedOrigin = [100000000.375, -40000000.5, 1000001.75];
  assert.equal(original.localTopology.volume, 0.125 ** 3);
  assert.deepEqual(moved, { ...original, body: { ...original.body,
    placement: { ...original.body.placement, origin: movedOrigin } } });
  assert.deepEqual(rows.translations[2][1], { ...moved, body: rows.translations[2][0].body });
  assert.deepEqual(translated.slice(3), ["invalidDistance", "precisionLoss", "precisionLoss", "invalidRequest"]);
  for (const [request, reply] of [...rows.calls, ...rows.pierced, ...rows.translations]) {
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
