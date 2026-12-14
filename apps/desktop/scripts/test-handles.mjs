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
const seed = JSON.parse(execFileSync("cargo", ["run", "--manifest-path",
  "../../crates/tomo-kernel-wasm/Cargo.toml","--locked","--release","--features","session-probe",
  "--example","session_seed"], { maxBuffer:16000000 })).slice(0,2);

// Instrument only the sender's postMessage, not any response or WASM operation.
const inspect = `
const originalPost = self.postMessage.bind(self);
self.postMessage = (msg, options) => {
  originalPost(msg,options);
  if (msg.mesh) console.log("detached:"+options.transfer.map(b => b.byteLength).join(","));
};
`;
const browser = await chromium.launch({ executablePath: process.env.CAD_CHROMIUM });
try {
  for (const enabled of [false,true]) {
    process.env.VITE_CANONICAL_KERNEL = "1";
    process.env.VITE_CANONICAL_HANDLES = enabled ? "1" : "0";
    const {output} = await build({logLevel:"error", base, build:{write:false,
      rollupOptions:{input:enabled ? {handles:resolve("src/api/canonicalHandles.ts"),wire:resolve("src/api/canonicalKernel.ts")} : {handles:resolve("src/api/canonicalHandles.ts")}, preserveEntrySignatures:"strict"}}});
    assert.equal(output.some(c => c.fileName.endsWith(".wasm")),enabled);
    const page = await browser.newPage();
    let transfers = 0;
    page.on("console", msg => {
      if (msg.text().startsWith("detached:")) {
        assert.equal(msg.text(),"detached:0,0,0,0");
        transfers++;
      }
    });
    await page.route("**/*", route => {
      const url = route.request().url();
      if (url === origin) return route.fulfill({body:"<!doctype html>",contentType:"text/html"});
      const item = output.find(c => origin + c.fileName === url);
      if (!item) return route.abort();
      const wasm = url.endsWith(".wasm");
      const prefix = url.includes("handles.worker") ? inspect : "";
      return route.fulfill({body:wasm ? Buffer.from(item.source) : prefix + (item.code ?? item.source),
        contentType:wasm ? "application/wasm" : "text/javascript"});
    });
    await page.goto(origin);
    const result = await page.evaluate(async ([file,wire,graphs]) => {
      const {CanonicalHandles,handlesEnabled} = await import("./"+file);
      let starts = 0, writes = 0, refuse = false, crash = false;
      const messages = [];
      window.Worker = class extends Worker {
        constructor(...args) {
          super(...args);
          starts++;
          this.addEventListener("message", e => {
            if (crash && e.data.op === "commit") {
              crash = false;
              this.dispatchEvent(new Event("error")); // committed in WASM, ACK arrives after disposal
            }
          });
        }
        postMessage(q) {
          if (q.op !== "open") messages.push(q);
          super.postMessage(q);
        }
      };
      let doc = { documentId:"tab", revision:1, schemaVersion:5, canonicalBodies:graphs };
      let receipt;
      const client = new CanonicalHandles({
        current:() => doc,
        compareAndSwap(base,id,patch) {
          if (refuse || base !== doc) return false;
          receipt = patch;
          doc = {...base, revision:base.revision+1,
            canonicalBodies:base.canonicalBodies.map(b => b.shell.id === id ? patch.body : b)};
          writes++;
          return true;
        }
      });
      async function rejects(p,message) {
        try { await p; } catch (e) { if (e.message === message) return; throw e; }
        throw Error("expected "+message);
      }
      if (!handlesEnabled()) {
        await rejects(client.hydrate(),"handlesDisabled");
        return {starts,writes};
      }
      const edit = () => client.preview("slab",graphs[0].shell.topFace,-0.05);
      const saved = JSON.stringify(doc);
      const a = await edit();
      await client.cancel(a.ticket);
      await rejects(client.commit(a.ticket),"staleTicket");
      const b = await edit();
      await edit();
      await rejects(client.commit(b.ticket),"staleTicket");
      const c = await edit();
      refuse = true;
      await rejects(client.commit(c.ticket),"staleDocument");
      refuse = false;
      const d = await edit();
      crash = true;
      await rejects(client.commit(d.ticket),"kernelUnavailable");
      const e = await edit();
      if (JSON.stringify(doc) !== saved || writes || [a,b,c,d,e].some(r => Math.abs(r.volume-3.3)>1e-10))
        throw Error("unconfirmed write");
      const first = e.mesh.positions[0];
      e.mesh.positions[0] = 12345;
      e.triangleFaceIds[0] = "mutated";
      await client.commit(e.ticket);
      if (receipt.mesh.positions[0] !== first || receipt.triangleFaceIds[0] === "mutated" ||
          receipt.body !== doc.canonicalBodies[0] || doc.canonicalBodies[1] !== graphs[1] ||
          receipt.mesh.indices.length !== 96 || JSON.stringify(doc).includes(e.ticket)) throw Error("bad receipt");
      const {runCanonical} = await import("./"+wire);
      const read = await runCanonical({protocolVersion:1,unit:"m",op:"read",body:receipt.body});
      if (!read.ok || read.localTopology.volume !== receipt.volume ||
          JSON.stringify(read.body.placement) !== JSON.stringify(receipt.body.placement) ||
          JSON.stringify(read.triangleFaceIds) !== JSON.stringify(receipt.triangleFaceIds))
        throw Error("wire mismatch");
      for (const field of ["origin","x_axis","y_axis","normal"]) for (const k of ["x","y","z"])
        if (read.body.placement[field][k] !== receipt.placement[field][k]) throw Error("pose mismatch");
      for (const [key,values] of Object.entries(receipt.mesh)) {
        const expected = new values.constructor(read.localMesh[key].flat());
        if (expected.length !== values.length || values.some((v,i) => v !== expected[i]))
          throw Error("mesh mismatch: "+key);
      }
      const beforeUndo = starts;
      const f = await edit();
      if (Math.abs(f.volume-2.2)>1e-10 || starts !== beforeUndo) throw Error("cache not adopted");
      doc = {...doc,revision:3,canonicalBodies:graphs};
      await rejects(client.commit(f.ticket),"staleTicket");
      const g = await edit();
      if (Math.abs(g.volume-3.3)>1e-10 || starts === beforeUndo) throw Error("stale after undo");
      doc = {...doc,revision:4,canonicalBodies:[{...graphs[0], placement:{...graphs[0].placement,extra:1}}]};
      await rejects(client.hydrate(),"invalidBody");
      if (messages.some(q => "body" in q || "snapshot" in q)) throw Error("full graph in hot path");
      client.close();
      return {starts,writes,revision:doc.revision};
    },[output.find(c => c.name === "handles").fileName,output.find(c => c.name === "wire")?.fileName,seed]);
    assert.equal(result.writes,enabled ? 1 : 0);
    if (!enabled) assert.equal(result.starts,0);
    if (enabled) assert.ok(transfers >= 10);
    console.log({enabled,...result,transfers});
    await page.close();
  }
} finally { await browser.close(); }
