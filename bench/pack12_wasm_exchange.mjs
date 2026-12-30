#!/usr/bin/env node
/** Exact production WASM engine evidence, NOT browser/Windows UI proof. */
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import {pathToFileURL} from "node:url";
import {createHash} from "node:crypto";
const options={};
for(let i=2;i<process.argv.length;i+=2)options[process.argv[i].slice(2)]=process.argv[i+1];
assert(options.repo&&options.source&&options.out,"--repo DIR --source FIXTURE_DIR --out NEW_DIR");
const out=path.resolve(options.out),repo=path.resolve(options.repo),source=path.resolve(options.source);
fs.mkdirSync(out);
const sha=b=>createHash("sha256").update(b).digest("hex"),json=(name,obj)=>fs.writeFileSync(path.join(out,name),JSON.stringify(obj,null,2));
const evidence=JSON.parse(fs.readFileSync(path.join(source,"receipt.json")));
const archive=fs.readFileSync(path.join(source,evidence.source_checkpoint),"utf8");
assert.equal(sha(archive),evidence.source_sha256);
const generated=path.join(repo,"apps/desktop/src/api/generated");
const dist=path.join(repo,"apps/desktop/dist/assets");
const distWasm=fs.readdirSync(dist).filter(x=>/^prism_bg-.*\.wasm$/.test(x));assert.equal(distWasm.length,1);
const wasm=fs.readFileSync(path.join(generated,"prism_bg.wasm"));assert.equal(sha(wasm),sha(fs.readFileSync(path.join(dist,distWasm[0]))));
const {default:init,session_command_v2}=await import(pathToFileURL(path.join(generated,"prism.js")).href);
await init({module_or_path:wasm});
const doc="pack12-pavilion-production-wasm",processes=[],blockers=[],results={};
function call(name,request){
  const input={protocolVersion:2,documentId:doc,...request};const start=performance.now();
  const reply=JSON.parse(session_command_v2(JSON.stringify(input)));
  processes.push({name,input:{...input,...("archive" in input?{archive:sha(input.archive)}:{})},ok:reply.ok,revision:reply.revision,elapsedMs:performance.now()-start});
  if(!reply.ok){blockers.push({step:name,error:reply.error});json(name+"-error.json",reply);}
  return reply;
}
const stage=call("stage-open",{op:"stage_open",archive});assert(stage.ok);
assert.equal(stage.revision,evidence.source_revision);
const rev=stage.revision;
const read=call("read",{op:"read",expectedRevision:rev,chordTolerance:.001});assert(read.ok);
assert.equal(read.result.views.length,evidence.expected_parts.length+evidence.grid_curve_count);
const cp=call("checkpoint-before",{op:"checkpoint",expectedRevision:rev});assert(cp.ok);fs.writeFileSync(path.join(out,"before-native.json"),cp.result.archive);assert.equal(JSON.parse(cp.result.archive).revision,rev);
// CLI historical /4 is compacted by the production WASM writer into /7.
// Reconstruct every graph snapshot and compare all native records/history,
// not merely the same current body counts.
const old=JSON.parse(archive),cold=JSON.parse(cp.result.archive);
assert.equal(old.schema,"tomo.session-history/4");assert.equal(cold.schema,"tomo.session-history/7");
for(const key of ["revision","cursor","current","allocated","allocated_topology","allocated_document"])assert.deepEqual(cold[key],old[key],key);
assert.equal(cold.snapshots.length,old.snapshots.length);
for(let i=0;i<old.snapshots.length;i++){
  const a=old.snapshots[i],b=cold.snapshots[i];assert.deepEqual(b.body??b.ordinary,a.kind==="body"?JSON.parse(a.archive):a);
}
const tables=["layers","materials","groups","definitions","objects","instances"];
let graph;
assert.equal(cold.edits.length,old.edits.length);
for(let i=0;i<old.edits.length;i++){
  const a=old.edits[i],b=cold.edits[i];
  for(const k of Object.keys(a).filter(k=>k!=="document"))assert.deepEqual(a[k],b[k]);
  const delta=b.document;
  if(delta){
    if(delta.initial){graph={...delta.initial};for(const t of tables)graph[t]=[];}
    assert(graph);
    for(const t of tables)if(delta[t]){
      const rows=new Map(graph[t].map(r=>[r.id,r]));
      for(const id of delta[t].remove??[])rows.delete(id);
      for(const row of delta[t].upsert??[])rows.set(row.id,row);
      graph[t]=[...rows.values()];
    }
    assert.deepEqual(graph,a.document);
  } else assert.equal(a.document??null,null);
}
const exportOne=(name,request,fmt)=>{
  const q=call(name,{op:"export_exact",expectedRevision:rev,export:request});
  if(!q.ok)return;
  assert.equal(q.revision,rev);
  const d=q.result;
  if(fmt==="drawing"){json(name+".json",d);results[name]={summary:d.summary,nativeSha256:sha(fs.readFileSync(path.join(out,name+".json")))};return d;}
  assert.equal(d.format,fmt);
  const bytes=Buffer.from(d.bytesBase64,"base64");assert.equal(bytes.length,d.byteLength);
  fs.writeFileSync(path.join(out,name+"."+fmt),bytes,{flag:"wx"});
  results[name+"."+fmt]={bytes:bytes.length,sha256:sha(bytes),summary:d.summary,omitted:d.omitted||[],assemblyProjection:d.assemblyProjection};
  return d;
};
for(const view of ["top","front","right"]){
  const common={format:"make2d",view,includeHidden:true,includeTangents:false,keepSourceLayers:true,unit:"mm",scaleDenominator:50};
  const d=exportOne(view+"-drawing",{...common,output:"drawing"},"drawing");
  if(d){assert.equal(d.summary.bodies,13);assert.equal(d.summary.curves,6);assert.equal(d.summary.skipped,0);}
  for(const fmt of ["svg","dxf","pdf"])exportOne(view,{...common,output:fmt},fmt);
}
const selected={format:"make2d",view:"top",scope:{ids:["floor-slab","wall-south","window-a","window-b","grid-x0"]},includeHidden:true,includeTangents:false,keepSourceLayers:true,unit:"mm",scaleDenominator:50};
const selectedDrawing=exportOne("selected-top-drawing",{...selected,output:"drawing"},"drawing");
if(selectedDrawing)assert.deepEqual(selectedDrawing.summary,{bodies:4,curves:1,skipped:0});
for(const fmt of ["svg","dxf","pdf"])exportOne("selected-top",{...selected,output:fmt},fmt);
exportOne("strict-full",{format:"step",schema:"ap242",unit:"mm"},"step");
const geom=exportOne("geometry-full",{format:"step",schema:"ap242",unit:"mm",assembly:"geometry"},"step");
if(geom){assert.equal(geom.assemblyProjection.exportedLooseObjects+(geom.omitted||[]).length,19);
  if(geom.omitted?.length)blockers.push({step:"geometry-full-omissions",actualNativeOmissions:geom.omitted});}
const slab=exportOne("selected-slab",{format:"step",schema:"ap242",unit:"mm",assembly:"geometry",ids:["floor-slab"]},"step");
if(slab){assert.equal(slab.assemblyProjection.exportedLooseObjects,1);assert.equal((slab.omitted||[]).length,0);}
const after=call("checkpoint-after",{op:"checkpoint",expectedRevision:rev});assert(after.ok&&after.result.archive===cp.result.archive);
assert.equal(sha(fs.readFileSync(path.join(source,evidence.source_checkpoint))),evidence.source_sha256);
assert(call("close",{op:"close",expectedRevision:rev}).ok);
json("receipt.json",{schema:"tomo.pack12.production-wasm-exchange/1",engine:"actual production native WASM, no browser UI",wasmSha256:sha(wasm),sourceSha256:sha(archive),sourceRevision:rev,sourceUnchanged:true,coldCodecSemanticHistoryEqual:true,actualColdCheckpointSha256:sha(cp.result.archive),coldCheckpointByteEqual:archive===cp.result.archive,browserProof:false,windowsProof:false,processes,results,blockers});
if(blockers.length)process.exitCode=2;
