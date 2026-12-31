/** Native topology witness; actual geometry is produced only by the WASM.
 * Run: node proofs/blueprint-nest-concourse.mjs src/api/generated [--trees]
 */
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
const source = resolve(process.argv[2]);
const trees = process.argv.includes("--trees");
const wasm = readFileSync(resolve(source, "prism_bg.wasm"));
const bridge = await import(pathToFileURL(resolve(source, "prism.js")));
await bridge.default({ module_or_path: wasm });
const fixtures = resolve(dirname(fileURLToPath(import.meta.url)), "fixtures");
const input = file => JSON.parse(readFileSync(resolve(fixtures, file)));
const graph = input(trees ? "parametric-nest-concourse-tree.orbp" : "parametric-nest-concourse.orbp");
const baselineGraph = input("parametric-nest-relaxed.orbp");
const families = ["outer-rings", "facade-ascending", "facade-descending", "roof-ascending", "roof-descending", "inner-rim"];
const bodies = [...families, "seating-grid", "concourse-columns"];
const vectors = ["roof-arrow-positive", "roof-arrow-negative"];
const pins = (names, port = "geometry") => names.map(node => ({ node, port, body: "proof:" + node }));
const sha = s => createHash("sha256").update(s).digest("hex");
const evaluate = (g, outputs) => {
  const t = performance.now();
  const raw = bridge.evaluate_exact_blueprint_v2(JSON.stringify({ graph: g, outputs, chordTolerance: 0.001 }));
  const result = JSON.parse(raw);
  return { raw, result, wallMs: performance.now() - t };
};
const set = (g, node, value) => { g.nodes.find(n => n.id === node).params.value.value = value; };
const get = (g, node) => g.nodes.find(n => n.id === node).params.value.value;
const xyz = p => [p.x, p.y, p.z];
function worldPoint(p, q) {
  return ["x", "y", "z"].map(k => q.origin[k] + p[0] * q.x_axis[k] + p[1] * q.y_axis[k] + p[2] * q.normal[k]);
}
function nativeVertices(display) {
  assert.equal(display.kind, "body");
  assert.equal(display.openShell, false);
  assert.equal(display.status, "ready");
  assert.equal(new Set(display.triangleFaceIds).size, 6);
  assert.equal(display.edgeSegmentIds.length, 12);
  assert.equal(display.topologyVertices.length, 8);
  return display.topologyVertices.map(v => worldPoint(v.position, display.placement));
}
function centroid(vertices) {
  return [0, 1, 2].map(i => vertices.reduce((s, p) => s + p[i], 0) / vertices.length);
}
function groupRows(result, name) {
  const key = "proof:" + name;
  const members = result.groups.find(g => g.body === key)?.members;
  assert.ok(members, name + " missing native members");
  const byId = new Map(result.views.map(v => [v.entityId, v]));
  return members.map(id => byId.get(id));
}
function near(actual, expected) {
  const error = Math.max(...actual.map((v, i) => Math.abs(v - expected[i])));
  assert.ok(error < 1e-8, JSON.stringify({ actual, expected, error }));
  return error;
}
function vecSpan(points) {
  return [0, 1, 2].map(i => Math.max(...points.map(p => p[i])) - Math.min(...points.map(p => p[i])));
}
function verify(g, label) {
  const {raw,result,wallMs} = evaluate(g, [...pins(bodies), ...pins(vectors, "display")]);
  const n=get(g,"sector-count"), levels=get(g,"ring-levels"), rx=get(g,"semi-major"), ry=get(g,"semi-minor");
  const rows=get(g,"seat-rows"), cols=get(g,"seat-bays"), depth=get(g,"seat-pitch");
  const floor=get(g,"level-height"), width=get(g,"beam-section");
  const count=n*(3*levels+1)+n+rows*cols;
  console.log(JSON.stringify({label,wallMs,expectedBodies:count,actualBodies:result.views?.filter(v => v.display.kind === "body").length,
    packetSha256:sha(raw),wasmSha256:sha(wasm),diagnostics:result.diagnostics??[]}));
  assert.equal(result.ok, true, result.error?.message);
  assert.notEqual(result.partial, true, JSON.stringify(result.diagnostics));
  assert.equal(result.views.length, count+2);
  let maxError=0;
  for (const [i,kind] of families.entries()) {
    const members=groupRows(result,kind);
    assert.equal(members.length,n*(i===0?levels:i<3?levels-1:1));
    members.forEach(v=>nativeVertices(v.display));
  }
  const rings=groupRows(result,"outer-rings");
  for (let i=0;i<rings.length;i++) {
    const p=i%n, z=Math.floor(i/n)*floor;
    const a=p*Math.PI*2/n,b=(p+1)%n*Math.PI*2/n;
    maxError=Math.max(maxError,near(centroid(nativeVertices(rings[i].display)),[rx*(Math.cos(a)+Math.cos(b))/2,ry*(Math.sin(a)+Math.sin(b))/2,z]));
  }
  const grid=groupRows(result,"seating-grid");
  assert.equal(grid.length,rows*cols);
  for (let i=0;i<grid.length;i++) {
    const x=i%cols, y=Math.floor(i/cols);
    const p=nativeVertices(grid[i].display);
    const expected=[rx*-.29+x*rx*.092,ry*.25+y*depth,.55+y*depth*.44];
    maxError=Math.max(maxError,near(centroid(p),expected),near(vecSpan(p),[rx*.092*.96,depth*.92,1.1]));
  }
  const polar=groupRows(result,"concourse-columns");
  assert.equal(polar.length,n);
  for (let i=0;i<polar.length;i++) {
    const a=i*Math.PI*2/n, p=nativeVertices(polar[i].display);
    maxError=Math.max(maxError,near(centroid(p),[ry*.71*Math.cos(a),ry*.71*Math.sin(a),floor*.3]));
    const local=polar[i].display.topologyVertices.map(v=>v.position);
    maxError=Math.max(maxError,near(vecSpan(local),[width,width,floor*.6]));
  }
  for (const [i,node] of vectors.entries()) {
    const arrows=result.views.find(v=>v.entityId==="proof:"+node)?.display;
    assert.equal(arrows.kind,"blueprint_vectors");
    assert.equal(arrows.arrows.length,n);
    for (let j=0;j<n;j++) {
      const a=Math.PI*2*j/n,b=Math.PI*2*(j+(i===0?2:-2))/n;
      const base=arrows.arrows[j].base, vector=arrows.arrows[j].vector;
      maxError=Math.max(maxError,near(xyz(base),[rx*Math.cos(a),ry*Math.sin(a),(levels-1)*floor]));
      if (get(g,"inner-ring-load")===0) {
        maxError=Math.max(maxError,near([base.x+vector.x,base.y+vector.y,base.z+vector.z],
          [rx*get(g,"opening-ratio")*Math.cos(b),ry*get(g,"opening-ratio")*Math.sin(b),(levels-1)*floor+get(g,"roof-rise")]));
      }
    }
  }
  const noVectors=evaluate(g,pins(bodies)).result;
  assert.notEqual(noVectors.partial,true,JSON.stringify(noVectors.diagnostics));
  assert.deepEqual(noVectors.views,result.views.filter(v=>v.display.kind==="body"));
  assert.deepEqual(noVectors.groups,result.groups);
  console.log(JSON.stringify({label,verifiedNativeBodies:count,vectorArrows:2*n,maxTopologyWorldErrorM:maxError,visualsReadOnly:true}));
  return {raw,result};
}
const start=verify(graph,"default");
set(baselineGraph,"ring-levels",3);
const initial=evaluate(baselineGraph,pins(families)).result;
for (const family of families) {
  const a=groupRows(initial,family),b=groupRows(start.result,family);
  if (!trees || family!=="outer-rings") assert.deepEqual(a,b);
  else for (let i=0;i<a.length;i++) near(centroid(nativeVertices(a[i].display)),centroid(nativeVertices(b[i].display)));
}
set(graph,"seat-rows",4);
set(graph,"seat-bays",7);
set(graph,"seat-pitch",3.1);
set(graph,"sector-count",18);
set(graph,"semi-major",88);
const tuned=verify(graph,"live-slider-recompute");
assert.notEqual(start.raw,tuned.raw);
const reopened=verify(JSON.parse(JSON.stringify(graph)),"cold-json-reopen");
assert.equal(reopened.raw,tuned.raw);
