// No app, dev server, external requests or alternative implementation.
const assert = require("node:assert/strict");
const { execFileSync } = require("node:child_process");
const { join } = require("node:path");
const { chromium } = require("playwright-core");
const dir = join(__dirname, "target/release");
const binary = join(dir, process.platform === "win32" ? "kernel-smoke.exe" : "kernel-smoke");
const base = { shellId: "demo", dimensions: [6, 4, 3], faceId: "demo/face/z+", distance: -1 };
const cases = [
  [base, 48],
  [{ ...base, faceId: "demo/face/x-", distance: 0.5 }, 78],
  [{ ...base, distance: -3 }, "wouldCollapse"],
  [{ ...base, faceId: "other/face/z+" }, "unknownFace"],
  [{ ...base, extra: true }, "invalidRequest"],
  [["demo", [6, 4, 3], "demo/face/z+", -1], "invalidRequest"],
];
const ids = t => t.faces.map(({faceId, loopId, edgeIds}) => ({faceId, loopId, edgeIds}));
async function run(browser) {
  const page = await browser.newPage();
  const origin = "http://127.0.0.1:17852/";
  await page.route("**/*", route => {
    const url = route.request().url();
    if (url === origin) return route.fulfill({ contentType: "text/html", body: "<!doctype html>" });
    for (const file of ["kernel_smoke.js", "kernel_smoke_bg.wasm"]) {
      if (url === origin + file) return route.fulfill({ path: join(dir, file),
        contentType: file.endsWith(".js") ? "text/javascript" : "application/wasm" });
    }
    return route.abort();
  });
  await page.goto(origin);
  const input = cases.map(([req]) => JSON.stringify(req));
  const evaluateRows = () => page.evaluate(async rows => {
    const { default: init, evaluate } = await import("./kernel_smoke.js");
    const exports = await init();
    if (!(exports.memory instanceof WebAssembly.Memory) || typeof exports.evaluate !== "function")
      throw Error("Missing Rust WASM exports");
    return rows.map(row => JSON.parse(evaluate(row)));
  }, input);
  // No transpiled substitute: fail with the actual binary unavailable.
  let blocked = false;
  await page.route("**/*.wasm", route => { blocked = true; return route.abort(); });
  await assert.rejects(evaluateRows());
  assert.ok(blocked, "browser must attempt to load WASM");
  console.log("blocked WASM: rejected");
  await page.unroute("**/*.wasm");
  await page.reload();
  const results = await evaluateRows();
  for (const [i, row] of input.entries()) {
    const native = JSON.parse(execFileSync(binary, [row], { encoding: "utf8" }));
    assert.deepStrictEqual(results[i], native);
    const [req, expected] = cases[i];
    if (typeof expected === "string") assert.deepStrictEqual(native, { error: expected });
    else {
      const { before, after, render } = native;
      assert.deepStrictEqual(native.reopened, after);
      assert.equal(before.volume, 72);
      assert.equal(after.volume, expected);
      assert.equal(after.shellId, req.shellId);
      assert.deepStrictEqual(ids(after), ids(before));
      assert.equal(new Set(after.faces.map(f => f.faceId)).size, 6);
      assert.equal(new Set(after.faces.map(f => f.loopId)).size, 6);
      assert.equal(new Set(after.faces.flatMap(f => f.edgeIds)).size, 12);
      assert.equal(render.id, req.shellId);
      const [axis, level] = req.faceId.endsWith("z+") ? [2, 2] : [0, -3.5];
      const moved = after.faces.find(f => f.faceId === req.faceId);
      assert.equal(moved.corners.length, 4);
      assert.ok(moved.corners.every(p => p[axis] === level));
      assert.equal(render.indices.length, 36);
      after.faces.forEach(({corners}, i) => {
        const trianglePoints = render.indices.slice(6*i, 6*i+6).map(k => render.positions[k].join());
        assert.deepStrictEqual(new Set(trianglePoints), new Set(corners.map(p => p.join())));
      });
      assert.ok(render.positions.length >= 8);
    }
    console.log("native == Chromium WASM:", Array.isArray(req) ? "positional array" :
      req.extra ? "extra field" : req.faceId + " " + req.distance, expected);
  }
}
(async () => {
  const browser = await chromium.launch({ executablePath: process.env.CAD_CHROMIUM });
  try { await run(browser); } finally { await browser.close(); }
})().catch(err => { console.error(err); process.exitCode = 1; });
