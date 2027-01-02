import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import {createHash} from "node:crypto";
import {pathToFileURL} from "node:url";

const [moduleDir, source, out, mode='solid']=process.argv.slice(2);
const {initSync,session_command_v2}=await import(pathToFileURL(path.resolve(moduleDir,"prism.js")));
initSync({module:fs.readFileSync(path.resolve(moduleDir,"prism_bg.wasm"))});
fs.mkdirSync(out,{recursive:true});
const rev=mode==="mixed"?5:1, doc="two-native-stations-"+mode;
const original=fs.readFileSync(source,"utf8");
const sha=s=>createHash("sha256").update(s).digest("hex");
const rows=[];
function call(phase,id,op,args={}){
 const t0=performance.now();
 const input=JSON.stringify({protocolVersion:2,documentId:id,op,...args});
 const t1=performance.now(), raw=session_command_v2(input),t2=performance.now();
 const r=JSON.parse(raw),t3=performance.now();
 const metrics={phase,ok:r.ok,revision:r.revision,encodeMs:t1-t0,wasmMs:t2-t1,parseMs:t3-t2,
   wireBytes:Buffer.byteLength(raw),archiveBytes:r.result?.archive?.length,roots:r.result?.roots?.length,views:r.result?.views?.length,baseRevision:r.result?.baseRevision,
   rssBytes:process.memoryUsage().rss,peakRssKiB:process.resourceUsage().maxRSS,error:r.error};
 rows.push(metrics);console.log(JSON.stringify(metrics));
 fs.writeFileSync(path.join(out,"measured.json"),JSON.stringify(rows,null,2));return r;
}
const open=call("old-v7-cold-open",doc,"stage_open",{archive:original});
assert(open.ok);assert.equal(open.revision,rev);
const index=call("before-index",doc,"read_display_index",{expectedRevision:rev}).result;
const graph=index.documentGraph;
const authored=new Map((graph?.objects??[]).filter(o=>o.owner.kind==="model").map(o=>[o.entityId,o.id]));
const targets=index.roots.map(row=>({kind:"entity",id:row.entityId}));
targets.push(...(graph?.instances??[]).filter(x=>x.owner.kind==="model").map(row=>({kind:"instance",id:row.id})));
assert.equal(targets.length,4096);
const id=(slot,station,i)=>`0000000${slot}-000${station}-4000-8000-${i.toString(16).padStart(12,"0")}`;
function createCommand(stations){
 const vectors=Array.from({length:stations},(_,i)=>({x:131*(i+1),y:2*(i+1),z:0}));
 const outputs=vectors.flatMap((_,s)=>targets.map((t,i)=>t.kind==="entity"?
    {kind:"entity",entity_id:id(1,s,i),...(authored.has(t.id)?{object_id:id(2,s,i)}:{})}
    :{kind:"instance",instance_id:id(3,s,i)}));
 return {type:"array_batch",targets,pattern:{kind:"translations",world_displacements:vectors},outputs};
}
if(mode==="solid"){
 // Same destination IDs are subsequently used for the valid two stations.
 const overflow=call("actual-capacity-guard",doc,"execute",{expectedRevision:rev,
   copyReceiptId:"speculative-too-large",command:createCommand(4)});
 assert.equal(overflow.ok,false);
 assert.equal(overflow.revision,rev);
 assert.match(overflow.error.message,/native save budget/);
 assert.deepEqual(call("after-refusal-index",doc,"read_display_index",{expectedRevision:rev}).result,index);
 console.log("No native revision/roots changed, and later valid outputs reuse these same never-reserved UUIDs");
}
const request=createCommand(2);
const copy=call("true-atomic-4096x2-translation",doc,"execute",{expectedRevision:rev,
 copyReceiptId:"two-stations",command:request});
assert(copy.ok);assert.equal(copy.revision,rev+1);
const {upserted}=copy.result.reply.output.change;
assert.equal(upserted.length,2*index.roots.length);
assert.deepEqual(upserted,request.outputs.filter(x=>x.kind==="entity").map(x=>x.entity_id));
assert.equal(copy.result.copyReceipt.topology,"on_demand");
assert(!("topology" in copy.result.reply.output.change));
const finished=call("after-index",doc,"read_display_index",{expectedRevision:rev+1}).result;
assert.equal(finished.roots.length,3*index.roots.length);
assert.equal(finished.undoDepth,index.undoDepth+1);
assert.equal(finished.redoDepth,0);
// Actual adjacent revision read must never rescan the untouched source.
// Verify exact IDs, native real SubD and bound occurrence state; separately
// combine the retained root IDs with the authoritative new display results.
{
 const expected=new Set(upserted);
 const r=call("adjacent-native-geometry-delta-no-full",doc,"read",{expectedRevision:rev+1,
   chordTolerance:.04,baseChordTolerance:.04,baseRevision:rev,baseGraphPatchVersion:1});
 assert(r.ok);assert.equal(r.result.baseRevision,rev);
 const rows=r.result.views;
 assert.equal(rows.length,expected.size);
 assert(rows.every(x=>x.display.status==="ready"&&expected.delete(x.entityId)));
 assert.equal(expected.size,0);
 assert.deepEqual(r.result.removedEntityIds,[]);
 assert.deepEqual(new Set([...index.roots.map(x=>x.entityId),...rows.map(x=>x.entityId)]),
   new Set(finished.roots.map(x=>x.entityId)));
 if(mode==="mixed"){
   const g=r.result.documentGraph;
   assert(g);assert.equal(g.instances.length,3);assert.equal(g.groups.length,3);
   assert(rows.filter(x=>x.display.bodyClass==="subd"&&x.display.subdCage.faceCount===6).length===2);
 }
}

if(mode==="mixed"){
 assert.equal(finished.documentGraph.instances.length,3);
 assert.equal(finished.documentGraph.groups.length,3);
 const originalCage=targets.findIndex(x=>x.id==="native-audit-cage_1");
 assert(originalCage>=0);
 for(let station=0;station<2;station++){
  const entityId=id(1,station,originalCage);
  const cage=call("native-subd-array-cage-"+station,doc,"read",{expectedRevision:rev+1,entityId,chordTolerance:.03}).result.views[0].display;
  assert.equal(cage.bodyClass,"subd");assert.equal(cage.subdCage.faceCount,6);
 }
}
let saved=call("save-v8-12288",doc,"checkpoint",{expectedRevision:rev+1});
assert(saved.ok);assert(saved.result.archive.startsWith('{"schema":"tomo.session-history/8"'));
assert(saved.result.archive.length<192*1024*1024);
const checksum=sha(saved.result.archive);
console.log("exact durable save SHA",checksum);
const closed=call("close-after-save",doc,"close",{expectedRevision:rev+1});
assert(closed.ok);
const cold=doc+"-cold";
assert(call("v8-cold-reopen",cold,"stage_open",{archive:saved.result.archive}).ok);
saved=undefined;
assert.deepEqual(call("same-native-cold-index",cold,"read_display_index",{expectedRevision:rev+1}).result,finished);
const replayed=call("same-v8-cold-save",cold,"checkpoint",{expectedRevision:rev+1});
assert.equal(sha(replayed.result.archive),checksum);
assert(call("one-native-undo",cold,"execute",{expectedRevision:rev+1,command:{type:"undo"}}).ok);
const undone=call("undo-index",cold,"read_display_index",{expectedRevision:rev+2}).result;
assert.deepEqual(undone.roots,index.roots);
assert.deepEqual(undone.documentGraph,index.documentGraph);
assert(call("one-native-redo",cold,"execute",{expectedRevision:rev+2,command:{type:"redo"}}).ok);
const redone=call("redo-index",cold,"read_display_index",{expectedRevision:rev+3}).result;
assert.deepEqual(redone.roots,finished.roots);
assert.deepEqual(redone.documentGraph,finished.documentGraph);
console.log("PASS true native 4096×2 station-major exact Array, 12288 save + cold + one Undo/Redo",mode);
