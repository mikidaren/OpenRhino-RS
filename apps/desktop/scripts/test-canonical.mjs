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

const archives = [
  { op: "createBox", dims: [1,2,3] },
  { op: "createBox", dims: [1,2,3], placement:
    { origin:[1e8,0,0], xAxis:[0,1,0], yAxis:[0,0,1], zAxis:[1,0,0] } },
  { op: "createProfile", ring:[[0,0],[10,0],[10,3],[4,3],[4,8],[0,8]], height:0.2 },
  { op: "createPiercedProfile", outer:[[0,0],[6,0],[6,4],[0,4]], inner:[[2,1],[4,1],[4,2],[2,2]], height:0.2 },
].map((spec,i) => {
  const seed = JSON.parse(execFileSync(cli, [JSON.stringify({ ...spec, version:i+1, unit:"m", shellId:"s" })]));
  assert.equal(seed.ok, true);
  return seed.body;
});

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
  if (!blocked) await checkWorld(page,output.find(c => c.isEntry).fileName,enabled);
  if (enabled && !blocked) await checkPiercedSide(page,output.find(c => c.isEntry).fileName);
  const rows = await page.evaluate(async ([name, archives]) => {
    const { runCanonical } = await import("./" + name);
    const calls = [];
    async function send(op) {
      const request = { protocolVersion:1, unit:"m", ...op };
      const reply = await runCanonical(request);
      calls.push([request, reply]);
      return reply;
    }
    for (const [i,archive] of archives.entries()) {
      const first = await send({ op:"migrate", sourceVersion:i+1, archive });
      if (!first.ok) return calls;
      const body = structuredClone(first.body);
      if (i === 3) {
        body.shell.topFace = body.shell.faces[0] = body.faces[0].id = "opaque-face";
        body.faces[0].loops[1] = body.loops[1].id = "opaque-loop";
        body.loops[1].first = body.coedges[5].id;
        body.faces[0].loops.reverse();
        for (const key of ["vertices","edges","coedges","loops","faces"]) body[key].reverse();
      }
      const read = await send({ op:"read", body });
      const move = await send({ op:"translate", body:read.body, delta:[0.25,-0.125,1.5] });
      const edit = await send({ op:"resizeFace", body:move.body, faceId:move.localTopology.topFaceId, distance:-0.05 });
      await send({ op:"read", body:edit.body });
    }
    const body = calls.at(-1)[1].body;
    await send({ op:"read", body, protocolVersion:2 });
    await send({ op:"read", body, unit:"mm" });
    await send({ op:"read", body:{ ...body, display:{} } });
    await send({ op:"read", body, extra:true });
    await send({ op:"migrate", sourceVersion:5, archive:archives[0] });
    const oversized = { op:"migrate", sourceVersion:5, archive:"层".repeat(1400000) };
    await send(oversized);
    calls.at(-1)[0].archive = null; // reconstruct outside Playwright transport
    return calls;
  }, [output.find(c => c.isEntry).fileName, archives]);
  assert.equal(workers, enabled ? 1 : 0);
  assert.equal(loads, enabled ? 1 : 0);
  if (!enabled || blocked) {
    assert.equal(rows[0][1].error, "kernelUnavailable");
    return;
  }
  rows.at(-1)[0].archive = "层".repeat(1400000);
  for (const [request, reply] of rows) {
    const native = JSON.parse(execFileSync(cli, ["--body"], { input: JSON.stringify(request) }));
    assert.deepEqual(reply, native);
  }
  assert.deepEqual(rows.slice(20).map(([,r]) => r.error),
    ["unsupportedVersion","unsupportedUnit","invalidBody","invalidRequest","unsupportedSource","invalidRequest"]);
  for (let i=0; i<4; i++) {
    const [seed, read, moved, edit, saved] = rows.slice(i*5,i*5+5).map(([,r]) => r);
    assert.ok(Math.abs(seed.localTopology.volume - [6,6,10,4.4][i]) < 1e-10);
    assert.deepEqual(read.localTopology, moved.localTopology);
    assert.deepEqual(moved.body.placement.origin, { x:(i === 1 ? 1e8 : 0)+0.25, y:-0.125, z:1.5 });
    assert.ok(Math.abs(edit.localTopology.volume - [5.9,5.9,7.5,3.3][i]) < 1e-10);
    assert.deepEqual(saved, edit);
    if (i === 3) {
      assert.equal(edit.localTopology.topFaceId,"opaque-face");
      assert.ok(edit.localTopology.faces.find(f => f.faceId === "opaque-face")
        .loops.some(l => l.inner && l.loopId === "opaque-loop"));
    }
  }
  console.log({ canonicalParity:rows.length, workers, loads });
}

process.env.VITE_PRISM_WASM = "0";
const browser = await chromium.launch({ executablePath: process.env.CAD_CHROMIUM });
try {
  for (const enabled of [false, true]) {
    process.env.VITE_CANONICAL_KERNEL = enabled ? "1" : "0";
    const { output } = await build({ logLevel: "error", base, build: { write: false,
      rollupOptions: { input: resolve("src/api/canonicalKernel.ts"), preserveEntrySignatures: "strict" } } });
    assert.equal(output.some(c => c.fileName.endsWith(".wasm")), enabled);
    for (const blocked of enabled ? [true, false] : [false]) {
      const page = await browser.newPage();
      await check(page, output, enabled, blocked);
      await page.close();
    }
  }
} finally { await browser.close(); }

// Same module and Worker as the legacy checks. Only fixtures synthesize points.
async function checkWorld(page,name,enabled) {
  const rows = await page.evaluate(async ([name,enabled]) => {
    let corrupt = false;
    window.Worker = class extends Worker {
      constructor(...args) {
        super(...args);
        this.addEventListener("message", ({data}) => {
          if (!corrupt) return;
          corrupt=false;
          const r = JSON.parse(data.output);
          r.body.placement.origin.x += 1;
          data.output = JSON.stringify(r);
        });
      }
    };
    const {runCanonical} = await import("./"+name);
    const rows = [];
    async function send(op) {
      const q = {protocolVersion:1,unit:"m",...op};
      const r = await runCanonical(q);
      rows.push([q,r]);
      return r;
    }
    const vec = (x,y,z) => ({x,y,z});
    const theta=37*Math.PI/180, c=Math.cos(theta), s=Math.sin(theta);
    const placement={origin:vec(1e8,-1e8,1e8), x_axis:vec(c,s,0),
      y_axis:vec(-0.6*s,0.6*c,0.8), normal:vec(0.8*s,-0.8*c,0.6)};
    const axes=["x","y","z"];
    const close = ring => [...ring,ring[0]].map(([u,v]) => axes.map(k =>
      placement.origin[k]+u*placement.x_axis[k]+v*placement.y_axis[k]));
    const outer=[[0,0],[6,0],[6,4],[0,4]], inner=[[2,1],[4,1],[4,2],[2,2]];
    const world={op:"createWorldProfile",shellId:"facade",height:0.2,placement,
      outer:close(outer),innerRings:[close(inner)]};
    const seed=await send(world);
    if (!enabled) return rows;
    if (!seed.ok) throw Error(seed.error);
    await send({op:"read",body:seed.body});
    const edit=await send({op:"resizeFace",body:seed.body,faceId:seed.localTopology.topFaceId,distance:-0.05});
    await send({op:"read",body:edit.body});
    const local={op:"createProfile",shellId:"facade",height:0.2,outer,innerRings:[inner]};
    await send(local);
    await send({...local,placement:{origin:vec(0,0,0),x_axis:vec(1,0,0),y_axis:vec(0,0,1),normal:vec(0,-1,0)}});
    for (const distance of [1e-5,1e-7]) {
      const bad=structuredClone(world);
      axes.forEach((k,i)=>bad.innerRings[0][1][i]+=distance*placement.normal[k]);
      await send(bad);
    }
    await send({...world,outer:world.outer.slice(0,-1)});
    await send({...world,placement:undefined});
    corrupt=true;
    const bad=await runCanonical({protocolVersion:1,unit:"m",...world});
    if (bad.ok || bad.error!=="invalidKernelReply") throw Error("unmatched placement");
    return rows;
  },[name,enabled]);
  if (!enabled) return assert.equal(rows[0][1].error,"kernelUnavailable");
  for (const [request,reply] of rows)
    assert.deepEqual(reply,JSON.parse(execFileSync(cli,["--body"],{input:JSON.stringify(request)})));
  const [seed,read,edit,saved,xy,front]=rows.map(([,r])=>r);
  assert.deepEqual(seed.body.placement,rows[0][0].placement);
  assert.deepEqual(seed,read);
  assert.deepEqual(edit,saved);
  assert.deepEqual(front.body.placement,rows[5][0].placement);
  assert.deepEqual(xy.localMesh,front.localMesh);
  assert.equal(seed.triangleFaceIds.length,32);
  for (const r of [seed,edit,xy,front]) {
    assert.ok(Math.abs(r.localTopology.volume-(r===edit?3.3:4.4))<1e-7);
    assert.deepEqual(r.triangleFaceIds,seed.triangleFaceIds);
    assert.deepEqual(r.body.faces,seed.body.faces);
    assert.ok(r.localMesh.positions.flat().every(v=>Math.abs(v)<7));
  }
  assert.deepEqual(rows.slice(6).map(([,r])=>r.error),
    ["invalidProfile","invalidProfile","invalidProfile","invalidRequest"]);
  console.log({worldParity:rows.length});
}

async function checkPiercedSide(page,name) {
  const rows=await page.evaluate(async name=>{
    const {runCanonical}=await import("./"+name);
    const rows=[];
    const send=async op=>{
      const q={protocolVersion:1,unit:"m",...op};
      const reply=await runCanonical(q);
      rows.push([q,reply]);
      return reply;
    };
    const p=(x,y,z)=>({x,y,z});
    const seed=await send({op:"createProfile",shellId:"window-wall",
      placement:{origin:p(100,200,5),x_axis:p(0,1,0),y_axis:p(0,0,1),normal:p(1,0,0)},
      outer:[[0,0],[8,0],[8,6],[0,6]],inner:[[2,2],[3,2],[3,3],[2,3]],height:.25});
    const move=await send({op:"translate",body:seed.body,delta:[2,-3,.5]});
    const target=move.localTopology.faces.find(f=>f.loops.length===1 &&
      f.loops[0].corners.every(q=>q[0]===8)).faceId;
    const resize=(body,faceId,distance)=>send({op:"resizeFace",body,faceId,distance});
    const edit=await resize(move.body,target,.5);
    if(!edit.ok) throw Error(edit.error);
    const reopened=await send({op:"read",body:edit.body});
    await resize(reopened.body,reopened.localTopology.topFaceId,-.125);
    await resize(move.body,target,-5);
    const inner=move.localTopology.faces.find(f=>f.loops.length===1 &&
      f.loops[0].corners.every(q=>q[0]===3)).faceId;
    await resize(move.body,inner,.5);
    return rows;
  },name);
  for(const [request,reply] of rows)
    assert.deepEqual(reply,JSON.parse(execFileSync(cli,["--body"],{input:JSON.stringify(request)})));
  const [seed,moved,edit,reopened,thinner,touch,inner]=rows.map(([,r])=>r);
  assert.deepEqual(moved.localTopology,seed.localTopology);
  assert.deepEqual(moved.body.placement.origin,{x:102,y:197,z:5.5});
  assert.equal(seed.localTopology.volume,11.75);
  const expected=structuredClone(moved.body);
  assert.equal(expected.vertices.filter(v=>v.point[0]===8).length,4);
  for(const v of expected.vertices) if(v.point[0]===8) v.point[0]=8.5;
  assert.deepEqual(edit.body,expected);
  assert.deepEqual(edit,reopened);
  assert.equal(edit.localTopology.volume,12.5);
  assert.equal(thinner.localTopology.volume,6.25);
  assert.equal(touch.error,"wouldCollapse");
  assert.equal(inner.error,"unsupportedGeometry");
  console.log({piercedSideParity:rows.length});
}

