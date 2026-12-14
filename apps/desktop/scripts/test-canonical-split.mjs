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

// Same prerequisites as test-canonical.mjs. Optionally set PRE_SPLIT_WASM to
// a pre-split binary with the identical generated wasm-bindgen JS interface.
process.env.VITE_CANONICAL_KERNEL = "1";
const { output } = await build({ logLevel:"error", base, build:{write:false,
  rollupOptions:{input:resolve("src/api/canonicalKernel.ts"),preserveEntrySignatures:"strict"}}});
const browser = await chromium.launch({ executablePath:process.env.CAD_CHROMIUM });
try {
  for (const old of process.env.PRE_SPLIT_WASM ? [true,false] : [false]) {
    const page = await browser.newPage();
    await page.route("**/*", route => {
      const url = route.request().url();
      if (url === origin) return route.fulfill({ body:"<!doctype html>", contentType:"text/html" });
      const item = output.find(c => origin + c.fileName === url);
      if (!item) return route.abort();
      const wasm = url.endsWith(".wasm");
      if (wasm && old) return route.fulfill({ path:process.env.PRE_SPLIT_WASM, contentType:"application/wasm" });
      return route.fulfill({ body:Buffer.from(item.code ?? item.source),
        contentType:wasm ? "application/wasm" : "text/javascript" });
    });
    await page.goto(origin);
    const rows = await page.evaluate(async ([file,old]) => {
      // After clean parity calls, corrupt actual responses to test the TS boundary separately.
      let corrupt;
      window.Worker = class extends Worker {
        constructor(...args) {
          super(...args);
          this.addEventListener("message", ({data}) => {
            if (!corrupt) return;
            const reply = JSON.parse(data.output);
            corrupt(reply);
            data.output = JSON.stringify(reply);
          });
        }
      };
      const {runCanonical} = await import("./"+file);
      const rows = [];
      async function send(op) {
        const request = {protocolVersion:1,unit:"m",...op};
        const reply = await runCanonical(request);
        rows.push([request,reply]);
        return reply;
      }
      const {body} = await send(old ? {op:"createBox",shellId:"school",dims:[8,6,0.2]} : {op:"createProfile",shellId:"school",height:0.2,
        outer:[[0,0],[8,0],[8,6],[5,6],[5,2],[3,2],[3,6],[0,6]],
        innerRings:[[[1,1],[2,1],[2,3],[1,3]],[[6,2],[7,2],[7,5],[6,5]]]});
      const split = {op:"splitThickness",body,z:0.08,lowerShellId:"lo",upperShellId:"hi"};
      const pair = await send(split);
      if (old) return rows;
      if (!pair.ok) throw Error(pair.error);
      await send({op:"read",body:pair.lower.body});
      await send({op:"read",body:pair.upper.body});
      await send({...split,upperShellId:"lo"});
      await send({...split,lowerShellId:"school"});
      await send({...split,z:0.2});
      const far = await send({op:"translate",body,delta:[0,0,1e8]});
      await send({...split,body:far.body,z:0.2-0.000001});
      for (corrupt of [
        r => {
          const [a,b] = r.identity.split.filter(row => row.kind === "face");
          [a.lower,b.lower] = [b.lower,a.lower];
        },
        r => delete r.upper,
        r => r.upper = r.lower,
        r => delete r.identity,
        r => r.identity.split.pop(),
        r => r.identity.preserved.push(r.identity.preserved[0]),
        r => r.identity.split[0].upper = r.identity.split[0].lower,
        r => r.upper.body.placement.origin.z = 0,
        r => r.lower.triangleFaceIds[0] = "unbound",
      ]) {
        const bad = await runCanonical({protocolVersion:1,unit:"m",...split});
        if (bad.ok || bad.error !== "invalidKernelReply" || bad.lower || bad.upper) throw Error("partial reply");
      }
      return rows;
    },[output.find(c => c.isEntry).fileName,old]);
    await page.close();
    if (old) {
      assert.equal(rows[0][1].ok,true);
      assert.deepEqual(rows[1][1],{protocolVersion:1,unit:"m",ok:false,error:"invalidRequest"});
      console.log("pre-split Worker rejected unsupported operation");
      continue;
    }
    for (const [request,reply] of rows)
      assert.deepEqual(reply,JSON.parse(execFileSync(cli,["--body"],{input:JSON.stringify(request)})));
    const [seed,pair,lower,upper] = rows.map(([,r]) => r);
    assert.deepEqual(pair.lower,lower);
    assert.deepEqual(pair.upper,upper);
    assert.deepEqual([seed,lower,upper].map(r => +r.localTopology.volume.toFixed(10)),[7,2.8,4.2]);
    assert.deepEqual(["preserved","split","created"].map(k => pair.identity[k].length),[136,81,136]);
    assert.ok(pair.identity.preserved.some(r => r.half === "upper" && r.id === seed.localTopology.topFaceId));
    assert.deepEqual(rows.filter(([,r]) => !r.ok).map(([,r]) => r.error),
      ["invalidShellId","invalidShellId","wouldCollapse","precisionLoss"]);
    console.log({splitParity:rows.length,volumes:[7,2.8,4.2]});
  }
} finally { await browser.close(); }
