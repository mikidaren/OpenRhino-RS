import assert from "node:assert/strict";
import {createHash} from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import {pathToFileURL} from "node:url";

// Two independent processes (full / compact) avoid keeping two large native
// history stores in one Wasm memory. Compare their identical native checkpoint
// and canonical dirty/lineage SHA values with the compare invocation.
const [moduleDir, input, output, mode="compact"] = process.argv.slice(2);
const hash=(x)=>createHash("sha256").update(x).digest("hex");
const canonical=(obj)=>JSON.stringify(obj,(_,x)=>x&&typeof x==="object"&&!Array.isArray(x)?
 Object.fromEntries(Object.keys(x).sort().map(k=>[k,x[k]])):x);
if(moduleDir==="compare"){
 const legacy=JSON.parse(fs.readFileSync(input,"utf8")),compact=JSON.parse(fs.readFileSync(output,"utf8"));
 for(const key of ["readRootSha","coldSaveSha","measurements"])assert(key in legacy&&key in compact);
 assert.equal(legacy.readRootSha,compact.readRootSha);
 assert.equal(legacy.coldSaveSha,compact.coldSaveSha);
 const {signatures:l,measurements:ls}=legacy,{signatures:r,measurements:rs}=compact;
 assert.deepEqual(l,r);
 for(const [i,row] of rs.filter(x=>x.phase.startsWith("apply-")).entries()){
   const old=ls.filter(x=>x.phase.startsWith("apply-"))[i];assert.equal(old.phase,row.phase);
   console.log(JSON.stringify({command:row.phase,fullBytes:old.wireBytes,compactBytes:row.wireBytes,
    fullWasmMs:old.wasmMs,compactWasmMs:row.wasmMs,fullParseMs:old.parseMs,compactParseMs:row.parseMs}));
 }
 console.log("PASS all exact ordered summaries,lineage,stable IDs, cold archive and SubD verified identical");process.exit(0);
}
const {initSync,session_command_v2}=await import(pathToFileURL(path.resolve(moduleDir,"prism.js")));
initSync({module:fs.readFileSync(path.resolve(moduleDir,"prism_bg.wasm"))});
const p=(x,y,z)=>({x,y,z}),uid=(i)=>"00000000-0190-4000-8000-"+i.toString(16).padStart(12,"0");
const doc="actual-mixed-"+mode, measure=[];
function call(phase,op,args={},d=doc){
 const start=performance.now(), wire=JSON.stringify({protocolVersion:2,documentId:d,op,...args}),t0=performance.now();
 const raw=session_command_v2(wire),t1=performance.now(), r=JSON.parse(raw),t2=performance.now();
 const metrics={phase,ok:r.ok,revision:r.revision,requestMs:t0-start,wasmMs:t1-t0,parseMs:t2-t1,
  wireBytes:Buffer.byteLength(raw),peakRssKiB:process.resourceUsage().maxRSS,error:r.error};
 console.log(JSON.stringify(metrics));measure.push(metrics);
 assert(r.ok,JSON.stringify(metrics));return r;
}
const archive=fs.readFileSync(input,"utf8");
let rev=call("stage-old","stage_open",{archive}).revision;
const original=call("original-model","read_display_index",{expectedRevision:rev}).result;
const objects=new Map(original.documentGraph.objects.filter(x=>x.owner.kind==="model").map(x=>[x.entityId,x.id]));
const targets=original.roots.map(x=>({kind:"entity",id:x.entityId}));
targets.push(...original.documentGraph.instances.filter(x=>x.owner.kind==="model").map(x=>({kind:"instance",id:x.id})));
assert.equal(targets.length,4096);
const cage=targets.find(x=>x.id==="native-audit-cage_1")?.id;assert(cage);
const witness=(phase,id)=>call(phase,"read",{expectedRevision:rev,entityId:id,chordTolerance:.02}).result.views[0].display;
const readCage=(phase,id)=>{const x=witness(phase,id);assert.equal(x.bodyClass,"subd");assert.equal(x.subdCage.faceCount,6);return x;};
const startCage=readCage("original-native-cage",cage);
const outputs=targets.map((t,i)=>t.kind==="instance"?{kind:"instance",instance_id:uid(i)}:
  {kind:"entity",entity_id:"linear-"+t.id,...(objects.has(t.id)?{object_id:uid(i)}:{})});
const ops=[
 ["Move",{type:"transform_batch",targets,transform:{kind:"move",world_displacement:p(7.37,-.15,.23)}}],
 ["Rotate",{type:"transform_batch",targets,transform:{kind:"rotate_angle",world_pivot:p(0,0,0),world_axis:p(0,0,1),radians:Math.PI/6}}],
 ["Scale",{type:"transform_batch",targets,transform:{kind:"scale",world_pivot:p(0,0,0),factors:p(1.2,1.2,1.2)}}],
 ["LinearArray",{type:"array_batch",targets,pattern:{kind:"linear",world_step:p(400.5,0,1),copies:1},outputs}],
 ["Delete",{type:"remove_batch",targets}],
 ["Undo",{type:"undo"}],["Redo",{type:"redo"}],
];
let previousPlacement=startCage.placement,afterDelete;
const signatures=[];
for(const [label,command] of ops){
 const base=rev;
 const mutationReceiptId="actual-mixed-"+label,mutationKind=command.type;
 const applied=call("apply-"+label,"execute",{command,expectedRevision:base,
   ...(mode==="compact"?{mutationReceiptId}:{})});
 assert.equal(applied.revision,++rev);
 const change=applied.result.reply.output.change;assert(change);
 let full=change;
 if(mode==="compact"){
   assert.deepEqual(applied.result.mutationReceipt,{id:mutationReceiptId,kind:mutationKind,revision:rev,topology:"on_demand"});
   assert(!("topology" in change));
   full=call("lazy-"+label,"read_mutation_receipt",{expectedRevision:rev,mutationReceiptId,mutationKind,
     includeTopology:true}).result.reply.output.change;
   const {topology,...lean}=full;
   assert(topology);assert.deepEqual(lean,change);
 }
 assert(full.topology);
 const {topology,...lean}=full;
 signatures.push({label,rev,dirty:hash(canonical(lean)),nativeTopology:hash(canonical(topology))});
 if(mutationKind==="transform_batch"){
   assert.equal(lean.upserted.length,4095);assert(lean.upserted.includes(cage));
   const current=readCage("stable-cage-"+label,cage);
   assert.notDeepEqual(current.placement,previousPlacement);previousPlacement=current.placement;
 }
 if(label==="LinearArray"){
   assert.equal(lean.upserted.length,4095);assert(lean.upserted.includes("linear-"+cage));
   readCage("array-real-cage","linear-"+cage);
 }
 if(label==="Delete"){
   assert.equal(lean.removed.length,4095);assert(lean.removed.includes(cage));
   afterDelete=call("after-delete-index","read_display_index",{expectedRevision:rev}).result;
   assert.equal(afterDelete.roots.length,4095);assert.equal(afterDelete.documentGraph.instances.length,1);
   assert(!afterDelete.roots.some(x=>x.entityId===cage));
 }
 if(label==="Undo")readCage("restored-cage",cage);
}
const final=call("after-redo-index","read_display_index",{expectedRevision:rev}).result;
assert.deepEqual(final.roots,afterDelete.roots);assert.deepEqual(final.documentGraph,afterDelete.documentGraph);
const saved=call("saved","checkpoint",{expectedRevision:rev}).result.archive;
const cold=doc+"-cold";
assert(call("cold-open","stage_open",{archive:saved},cold).ok);
assert.deepEqual(call("cold-index","read_display_index",{expectedRevision:rev},cold).result,final);
const result={measurements:measure,signatures,readRootSha:hash(canonical(final)),coldSaveSha:hash(saved)};
assert.equal(hash(call("cold-save","checkpoint",{expectedRevision:rev},cold).result.archive),result.coldSaveSha);
fs.writeFileSync(output,JSON.stringify(result,null,2));
