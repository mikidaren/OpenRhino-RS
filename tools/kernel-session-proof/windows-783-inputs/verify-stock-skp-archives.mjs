import assert from "node:assert/strict";
import {readFile,stat} from "node:fs/promises";
import {createHash} from "node:crypto";
import {resolve} from "node:path";
import {pathToFileURL} from "node:url";

const FIXTURE_BYTES=6108;
const FIXTURE_SHA="925de22120965c240af1ae5b15476f35b5c1888ac156c79f533d470f11afd94c";
const MAX=64*1024*1024;
const EDGE=0.254;
const array=(value,label)=>{assert(Array.isArray(value),label);return value;};
const validId=x=>typeof x==="string"&&x.length>0;
const counter=x=>Number.isSafeInteger(x)&&x>=0;
const digest=bytes=>createHash("sha256").update(bytes).digest("hex");
const same=(v,w,label)=>assert.deepEqual(v,w,label);

async function boundedFile(path, bytesMax){
  const file=await stat(path);
  assert(file.isFile()&&file.size>0&&file.size<=bytesMax,"Missing, empty, or oversized input.");
  return readFile(path);
}
function parse(text,label) {
  assert.equal(typeof text,"string",label);
  return JSON.parse(text);
}
function exactProject(bytes,label){
  const envelope=parse(bytes.toString("utf8"),label);
  assert.equal(envelope.app,"TOMO3D",label);
  assert.equal(envelope.schemaVersion,"tomo3d.project.kernel-session/2",label);
  assert(counter(envelope.kernelRevision),label+": revision");
  same(envelope.projectMetadata.meshes,[],label+": ordinary meshes leaked into an exact document");
  same(envelope.projectMetadata.curves,[],label+": ordinary curves leaked into an exact document");
  const journal=parse(envelope.kernelCheckpoint,label+": checkpoint");
  assert.equal(journal.schema,"tomo.session-replay/1",label);
  const entries=array(journal.entries,label+": entries");
  assert.equal(entries.length,journal.revision,label+": replay length");
  assert.equal(journal.revision,envelope.kernelRevision,label+": matching revision");
  const bodies=new Map();
  const observed=entries.map((row,i)=>{
    const command=parse(row.command,label+": entry command");
    const witness=array(parse(row.witness,label+": witness"),label+": witness array");
    assert.equal(witness.length,3,label+": witness shape");
    const [reply,history,records]=witness;
    assert.equal(reply.base_revision,i,label+": CAS base revision");
    assert.equal(reply.revision,i+1,label+": CAS result revision");
    assert.equal(reply.output.kind,"edited",label+": recorded mutation");
    assert(history.length===2&&history.every(counter),label+": history counters");
    const {upserted,removed}=reply.output.change;
    for(const ids of [upserted,removed])assert(Array.isArray(ids)&&new Set(ids).size===ids.length&&ids.every(validId),label+": unique IDs");
    assert(upserted.every(id=>!removed.includes(id)),label+": conflicting change receipt");
    same(array(records,label).map(record=>record[0]),upserted,label+": witness record IDs");
    for(const id of removed)assert(bodies.delete(id),label+": removed ID not previously present");
    for(const [id,entity] of records){
      assert.equal(entity.kind,"body",label+": outside exact body-only smoke scope");
      assert.equal(entity.body.id,id,label+": ownership ID");
      assert.equal(entity.body.schema,"tomo.brep/2",label+": exact body schema");
      bodies.set(id,entity.body);
    }
    return {command,reply,history,records};
  });
  assert(observed.length>0,label+": empty baseline not supported");
  return {journal,observed,bodies};
}

function indexed(records,n,label){
  assert.equal(array(records,label).length,n,label+": count");
  const map=new Map(records.map(r=>[r.id,r]));
  assert(map.size===n&&[...map.keys()].every(validId),label+": unique IDs");
  return map;
}
const xyz=p=>{
  const a=[p.x,p.y,p.z]; assert(a.every(Number.isFinite),"Nonfinite coordinate"); return a;
};
const dot=(a,b)=>a.reduce((x,p,i)=>x+p*b[i],0);
const cross=(a,b)=>[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]];
const sub=(a,b)=>a.map((x,i)=>x-b[i]);
const close=(a,b)=>Math.hypot(...sub(a,b))<1e-9;
function tetrahedron(body){
  const f=indexed(body.faces,4,"tetrahedron faces"),v=indexed(body.vertices,4,"tetrahedron vertices");
  const e=indexed(body.edges,6,"tetrahedron edges"),l=indexed(body.loops,4,"tetrahedron loops");
  const c=indexed(body.coedges,12,"tetrahedron coedges");
  assert.equal(body.shells.length,1,"One connected tetrahedron shell");
  assert.equal(body.shells[0].kind,"outer","Closed outer shell, not display mesh");
  same([...body.shells[0].faces].sort(),[...f.keys()].sort(),"All faces belong to the outer shell");
  const origin=xyz(body.placement.origin);
  const frame=[xyz(body.placement.x_axis),xyz(body.placement.y_axis),xyz(body.placement.normal)];
  assert(close(cross(frame[0],frame[1]),frame[2]),"Right-handed placement");
  assert(frame.every((a,i)=>frame.every((b,j)=>Math.abs(dot(a,b)-(i===j?1:0))<1e-9)),"Orthonormal placement");
  const actual=[...v.values()].map(({position})=>{
    const p=xyz(position);
    return origin.map((o,k)=>o+frame.reduce((sum,axis,i)=>sum+axis[k]*p[i],0));
  });
  const target=[[0,0,0],[EDGE,0,0],[0,EDGE,0],[0,0,EDGE]];
  for(const p of target)assert(actual.filter(a=>close(a,p)).length===1,"Imported point differs from the 10-inch fixture");
  const [a,b,d,g]=actual;
  const volume=Math.abs(dot(sub(b,a),cross(sub(d,a),sub(g,a))))/6;
  assert(Math.abs(volume-EDGE**3/6)<1e-12,"Tetrahedron determinant volume mismatch");
  for(const edge of e.values()){
    assert.equal(edge.curve.kind,"line","Exact tetrahedron edges are analytic lines");
    assert(edge.start!==edge.end&&v.has(edge.start)&&v.has(edge.end),"Edge has invalid endpoints");
  }
  for(const side of c.values()){
    const twin=c.get(side.twin);
    assert(twin&&twin.id!==side.id&&twin.twin===side.id&&twin.edge===side.edge&&
      (side.orientation==="forward"?twin.orientation==="reversed":
        side.orientation==="reversed"&&twin.orientation==="forward")&&e.has(side.edge),"Closed shell coedge pairing failed");
  }
  const seen=new Set();
  const usedLoops=new Set();
  for(const face of f.values()){
    assert.equal(face.surface.kind,"plane","Exact tetrahedron faces are planar");
    same(face.inner_loops,[],"Tetrahedron has no face holes");
    const loop=l.get(face.outer_loop);
    assert(loop&&!usedLoops.has(loop.id),"Distinct outer loop on each face");
    usedLoops.add(loop.id);
    assert.equal(loop.coedges.length,3,"Triangular face boundary");
    const cycle=loop.coedges.map(id=>{
      const ce=c.get(id);assert(ce&&!seen.has(id),"Duplicate or missing coedge ownership");seen.add(id);
      const edge=e.get(ce.edge);
      return ce.orientation==="forward"?[edge.start,edge.end]:[edge.end,edge.start];
    });
    assert(cycle.every((edge,i)=>edge[1]===cycle[(i+1)%cycle.length][0]),"Disconnected trim");
  }
  assert.equal(seen.size,12,"Orphan coedge");
  return volume;
}

export async function verifyAcceptedSkpArchives(fixturePath,beforePath,afterPath,undoPath){
  const fixture=await boundedFile(fixturePath,FIXTURE_BYTES);
  assert.equal(fixture.length,FIXTURE_BYTES,"Fixture byte count");
  assert.equal(digest(fixture),FIXTURE_SHA,"Fixture SHA256 mismatch");
  const [before,after,undone]=await Promise.all([beforePath,afterPath,undoPath].map(p=>boundedFile(p,MAX)));
  const [base,plus,back]=[exactProject(before,"before"),exactProject(after,"after"),exactProject(undone,"undo")];
  assert.equal(base.bodies.size,1,"One existing synthetic exact baseline body");
  const baselineId=[...base.bodies.keys()][0];
  const n=base.journal.revision;
  const depth=base.observed.at(-1).history[0];
  assert.equal(plus.journal.revision,n+1,"Exactly one import edit");
  assert.equal(back.journal.revision,n+2,"Exactly one Undo edit");
  same(plus.journal.entries.slice(0,n),base.journal.entries,"Baseline exact journal prefix changed");
  same(back.journal.entries.slice(0,n+1),plus.journal.entries,"Import journal prefix changed on Undo");
  const imported=plus.observed.at(-1);
  assert.equal(imported.command.type,"import_brep","Not a canonical v2 import");
  const body=parse(imported.command.archive,"ImportBrep body archive");
  assert(validId(body.id)&&body.id!==baselineId,"Import must allocate a separate exact body ID");
  same(imported.reply.output.change.upserted,[body.id],"Exactly one new certified body receipt");
  same(imported.reply.output.change.removed,[],"Import removed an existing body");
  same(imported.records,[[body.id,{kind:"body",body}]],"Canonical import and committed witness differ");
  same(imported.history,[depth+1,0],"Import did not occupy precisely one Undo slot");
  assert.equal(plus.bodies.size,2,"Imported exact document body count");
  same(plus.bodies.get(baselineId),base.bodies.get(baselineId),"Baseline geometry changed across import");
  const volumeM3=tetrahedron(body);
  const undo=back.observed.at(-1);
  same(undo.command,{type:"undo"},"Last actual command was not Undo");
  same(undo.reply.output.change.removed,[body.id],"Undo did not remove exactly the imported body");
  same(undo.reply.output.change.upserted,[],"Undo changed the existing body");
  same(undo.records,[],"Undo emitted a new body");
  same(undo.history,[depth,1],"Undo depth not restored");
  same(back.bodies,base.bodies,"Baseline exact body not restored");
  return {archiveVerificationOnly:true,fixtureSha256:FIXTURE_SHA,archivesSha256:[before,after,undone].map(digest),
    canonicalReplayStructure:true,revisions:[n,n+1,n+2],baselineId,importedBodyId:body.id,
    exactTetrahedron:{vertices:4,edges:6,faces:4,shell:"outer",volumeM3},oneUndo:true};
}

if(process.argv[1]&&pathToFileURL(resolve(process.argv[1])).href===import.meta.url){
  try {
    const args=process.argv.slice(2);
    if(args.length!==4)throw Error("Usage: node verify-stock-skp-archives.mjs FIXTURE.skp BEFORE.tomo3d.json AFTER.tomo3d.json UNDO.tomo3d.json");
    console.log(JSON.stringify(await verifyAcceptedSkpArchives(...args)));
  } catch(e){console.error(e.message);process.exitCode=1;}
}
