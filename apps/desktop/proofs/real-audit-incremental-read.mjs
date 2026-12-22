// Real compiled WASM. Run after npm run build, not against a mock.
import assert from "node:assert/strict";
import fs from "node:fs";
import { performance } from "node:perf_hooks";
import init, { session_command_v2 } from "../src/api/generated/prism.js";

await init({module_or_path:fs.readFileSync(new URL("../src/api/generated/prism_bg.wasm", import.meta.url))});
const p=(x,y,z)=>({x,y,z});
const size=Number(process.argv[2]??1000);
assert(Number.isSafeInteger(size)&&size>0&&size<=1000);
const documentId="audit-incremental-read";
let revision=0;
function call(op, args={}) {
  const start=performance.now();
  const input=JSON.stringify({protocolVersion:2,documentId,op,...(op==="open"?{}:{expectedRevision:revision}),...args});
  const output=session_command_v2(input), result=JSON.parse(output);
  const elapsed=performance.now()-start;
  assert(result.ok, JSON.stringify({op,args,error:result.error}));
  revision=result.revision;
  return {result,bytes:Buffer.byteLength(output),elapsed};
}
function write(command){return call("execute",{command});}
function read(extra={}){return call("read",{chordTolerance:.001,...extra});}
function box(i){return {type:"box",id:"box-"+i,placement:{origin:p(i*4,0,0),x_axis:p(1,0,0),y_axis:p(0,1,0),normal:p(0,0,1)},width:2,depth:2,height:2};}
function applyViews(previous, delta){
 const index=new Map(previous.map(v=>[v.entityId,v]));
 for(const id of delta.removedEntityIds)index.delete(id);
 for(const v of delta.views)index.set(v.entityId,v);
 return [...index.values()].sort((a,b)=>a.entityId.localeCompare(b.entityId));
}
function ordered(v){return [...v].sort((a,b)=>a.entityId.localeCompare(b.entityId));}
call("open");
for(let i=0;i<size;i++)write(box(i));
const initial=read();assert.equal(initial.result.result.views.length,size);const base=revision;
const addedIds=Array.from({length:7},(_,i)=>"box-"+(size+i));
const draft=write({type:"preview",owner:"audit-delta-witness",base_revision:base,edit:{
 type:"array_batch",targets:[{kind:"entity",id:"box-"+(size-1)}],
 outputs:addedIds.map(entity_id=>({kind:"entity",entity_id})),
 pattern:{kind:"linear",world_step:p(4,0,0),copies:7},
}});
assert.equal(revision,base);
const draftOutput=draft.result.result.reply.output;
assert.deepEqual([...draftOutput.change.upserted].sort(),[...addedIds].sort());
const preview=read({entityIds:addedIds,previewLease:draftOutput.lease});
assert.equal(preview.result.result.views.length,7);
assert.equal(revision,base);
const commit=write({type:"commit_preview",lease:draftOutput.lease});
assert.equal(revision,base+1);
const delta=read({baseRevision:base,baseChordTolerance:.001}), full=read();
const d=delta.result.result;
assert.equal(d.baseRevision,base);
assert.equal(d.views.length,7);
assert.deepEqual(d.removedEntityIds,[]);
assert.deepEqual(applyViews(initial.result.result.views,d),ordered(full.result.result.views));
assert.equal(full.result.result.views.length,size+7);
const retired=revision;write({type:"undo"});
const undo=read({baseRevision:retired,baseChordTolerance:.001}), afterUndo=read();
assert.deepEqual([...undo.result.result.removedEntityIds].sort(),[...addedIds].sort());
assert.equal(afterUndo.result.result.views.length,size);
assert.deepEqual(applyViews(full.result.result.views,undo.result.result),ordered(afterUndo.result.result.views));
const rev2=revision;write({type:"redo"});
const redo=read({baseRevision:rev2,baseChordTolerance:.001});
assert.deepEqual(applyViews(afterUndo.result.result.views,redo.result.result),ordered(full.result.result.views));
const mismatch=read({baseRevision:rev2,baseChordTolerance:.002});
assert.equal(mismatch.result.result.baseRevision,undefined);
assert.equal(mismatch.result.result.views.length,size+7);
call("close");
console.log(JSON.stringify({seedBodies:size,addedBodies:7,initial:{ms:initial.elapsed,bytes:initial.bytes},
  draft:{ms:draft.elapsed,bytes:draft.bytes},previewRead:{ms:preview.elapsed,bytes:preview.bytes},commit:{ms:commit.elapsed,bytes:commit.bytes},
  committedFull:{ms:full.elapsed,bytes:full.bytes},committedDelta:{ms:delta.elapsed,bytes:delta.bytes},
  undoDelta:{ms:undo.elapsed,bytes:undo.bytes},redoDelta:{ms:redo.elapsed,bytes:redo.bytes},
  parity:"delta reconstructed full read exactly; undo/redo and tolerance fallback verified"},null,2));
