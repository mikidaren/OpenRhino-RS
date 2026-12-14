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
    const seed = await send({ ...header, op: "createBox", dims: [6,4,3], shellId: "demo" });
    if (seed.ok) {
      const move = { ...header, op: "resizeFace", faceId: "demo/face/z+", distance: -1, body: seed.body };
      const [changed] = await Promise.all([send(move), send({ ...move, distance: -3 }), send({ ...move, version: 2 })]);
      await send({ ...header, op: "read", body: changed.body });
    }
    return { enabled: isPrismKernelEnabled(), calls };
  }, output.find(c => c.isEntry).fileName);
  const outcomes = rows.calls.map(([, r]) => r.ok ? r.topology.volume : r.error);
  console.log({ enabled, blocked, workers, loads, outcomes });
  assert.equal(rows.enabled, enabled);
  assert.equal(workers, Number(enabled));
  assert.equal(loads, Number(enabled));
  if (!enabled || blocked) return assert.deepEqual(outcomes, ["kernelUnavailable"]);
  assert.deepEqual(outcomes, [72, 48, "wouldCollapse", "unsupportedVersion", 48]);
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
