// Transferable validation only. Run against the real web-target bindgen
// pair from the same source generation as a native desktop-host line runner.
import assert from "node:assert/strict";
import {createHash} from "node:crypto";
import {readFile} from "node:fs/promises";
import {spawnSync} from "node:child_process";
import {resolve} from "node:path";
import {pathToFileURL} from "node:url";

const [gluePath,wasmPath,nativePath]=process.argv.slice(2);
if(!gluePath||!wasmPath||!nativePath)throw Error("Usage: node planar-wasm-parity.mjs PRISM.js PRISM_BG.wasm NATIVE_DRIVER");
const glue=await import(pathToFileURL(resolve(gluePath)).href);
const bytes=await readFile(wasmPath);
await glue.default({module_or_path:bytes});
assert.equal(typeof glue.session_command_v2,"function","Use real v2 release web-target wasm-bindgen glue");

const sent=[], raw=[];
function send(documentId,op,fields={}){
  const req=JSON.stringify({protocolVersion:2,documentId,op,...fields});
  const response=glue.session_command_v2(req);
  sent.push(req);raw.push(response);
  return JSON.parse(response);
}
function verify(r,op,rev){
  assert.equal(r.ok,true,JSON.stringify(r));
  assert.equal(r.revision,rev);
  assert.equal(r.result.op,op);
  return r.result;
}
const origin="planar-hot",fresh="planar-cold";
const source="source-line",bodyId="exact-analytic-sheet";
const point=(x,y,z)=>({x,y,z});
const rim=[[0,0],[8,0],[8,6],[0,6]];
const profile={bodyId,frame:{origin:[0,0,0],xAxis:[1,0,0],yAxis:[0,1,0],normal:[0,0,1]},
  outer:rim.map((start,i)=>({type:"line",start,end:rim[(i+1)%rim.length]})),
  holes:[[2,2],[6,4]].map(center=>[{type:"arc",center,radius:0.5,startAngle:0,sweepAngle:-2*Math.PI}])};
const read=(id,rev)=>verify(send(id,"read",{expectedRevision:rev,chordTolerance:0.01}),"read",rev);
verify(send(origin,"open"),"open",0);
verify(send(origin,"execute",{expectedRevision:0,command:{type:"line",id:source,start:point(0,0,4),end:point(1,0,4)}}),"execute",1);
const initial=read(origin,1);
assert.equal(initial.views.length,1);
assert.equal(initial.views[0].entityId,source);
assert.equal(initial.undoDepth,1);
const stale=send(origin,"planar_srf",{expectedRevision:0,profile});
assert.equal(stale.ok,false);
assert.equal(stale.error.code,"staleRevision");
assert.equal(stale.revision,1);
const overlap=structuredClone(profile);
overlap.holes[1][0].center=overlap.holes[0][0].center;
const bad=send(origin,"planar_srf",{expectedRevision:1,profile:overlap});
assert.equal(bad.ok,false);
assert.equal(bad.error.code,"profileRejected");
assert.equal(bad.revision,1);
const sampled=structuredClone(profile);
sampled.holes[0][0]={type:"arc",points:[[1,0],[0,1]]};
const rejected=send(origin,"planar_srf",{expectedRevision:1,profile:sampled});
assert.equal(rejected.error.code,"profileRejected");
assert.equal(rejected.revision,1);
assert.deepEqual(read(origin,1),initial);

const created=verify(send(origin,"planar_srf",{expectedRevision:1,profile}),"planar_srf",2);
assert.deepEqual(created.reply.output.change.upserted,[bodyId]);
assert.deepEqual(created.reply.output.change.removed,[]);
const after=read(origin,2);
assert.equal(after.undoDepth,2);
assert.equal(after.views.length,2);
const display=after.views.find(v=>v.entityId===bodyId).display;
assert.equal(display.kind,"body");
assert.equal(display.status,"ready");
assert(display.indices.length>0&&display.triangleFaceIds.length*3===display.indices.length);
assert.equal(new Set(display.triangleFaceIds).size,1);

const checkpoint=verify(send(origin,"checkpoint",{expectedRevision:2}),"checkpoint",2).archive;
const archive=JSON.parse(checkpoint);
assert.equal(archive.schema,"tomo.session-replay/1");
assert.equal(archive.entries.length,2);
const tail=JSON.parse(archive.entries[1].command);
assert.equal(tail.type,"import_brep");
const body=JSON.parse(tail.archive);
assert.equal(body.schema,"tomo.brep/2");
assert.equal(body.id,bodyId);
assert.equal(body.shells.length,1);
assert.equal(body.shells[0].kind,"open");
assert.equal(body.faces.length,1);
assert.equal(body.faces[0].surface.kind,"plane");
assert.equal(body.faces[0].inner_loops.length,2);
assert.equal(body.loops.length,3);
assert(body.coedges.every(c=>c.twin===null));
assert(body.edges.filter(e=>e.curve.kind==="arc"&&e.curve.radius===0.5).length>=2);

verify(send(origin,"close",{expectedRevision:2}),"close",2);
verify(send(fresh,"stage_open",{archive:checkpoint}),"stage_open",2);
assert.deepEqual(read(fresh,2),after);
const undo=verify(send(fresh,"execute",{expectedRevision:2,command:{type:"undo"}}),"execute",3);
assert.deepEqual(undo.reply.output.change.removed,[bodyId]);
assert.deepEqual(undo.reply.output.change.upserted,[]);
const restored=read(fresh,3);
assert.deepEqual(restored.views,initial.views);
assert.equal(restored.undoDepth,1);
assert.equal(restored.redoDepth,1);

const native=spawnSync(resolve(nativePath),[],{input:sent.join("\n")+"\n",encoding:"utf8",maxBuffer:16*1024*1024});
if(native.error)throw native.error;
assert.equal(native.status,0,native.stderr);
const lines=native.stdout.trimEnd().split(/\r?\n/);
assert.equal(lines.length,raw.length,"Wrong number of real native replies");
for(let i=0;i<lines.length;i++){
  if(lines[i]!==raw[i]){
    let d=0;
    while(d<Math.min(lines[i].length,raw[i].length)&&lines[i][d]===raw[i][d])d++;
    throw Error("Native/WASM raw wire mismatch at request "+i+" ("+JSON.parse(sent[i]).op+") byte "+d+
      "\nNative: "+lines[i].slice(Math.max(0,d-24),d+80)+"\nWASM: "+raw[i].slice(Math.max(0,d-24),d+80));
  }
}
const hash=x=>createHash("sha256").update(x).digest("hex");
console.log(JSON.stringify({byteEquivalentReplies:raw.length,wasmSha256:hash(bytes),wireSequenceSha256:hash(raw.join("\n")+"\n"),
  openPlanarSheet:true,analyticArcHoles:2,coldReopen:true,oneUndoPreservedSource:true,refusedStaleSampledOverlap:true}));
