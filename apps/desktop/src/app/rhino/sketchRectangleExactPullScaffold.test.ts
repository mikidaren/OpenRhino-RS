import {expect,it} from "vitest";
import {DocumentStore} from "../documentStore";
import {WORLD_TOP_CPLANE} from "../../viewport/cplane";
import type {CanonicalReply} from "../../api/canonicalKernel";
import type {TriMeshData,Vec3} from "../../types/blueprint";
import {createSketchRectangleCPlaneRef} from "./sketchRectanglePlaneBirth";
import {planSketchRectangleExactPull} from "./sketchRectangleExactPullScaffold";
import witness from "./sketchRectangleExactPullWitness.json";

// Corners copied from the controlled Rectangle-toolbar authoring fixture;
// tests issue a real live store ticket instead of promoting reopened triangles.
const [x0,x1,y0,y1]=[1.0156880073683823,5.0171280156867155,.015688933341138522,3.017127714868593] as const;
const corners:Vec3[]=[{x:x0,y:y0,z:0},{x:x1,y:y0,z:0},{x:x1,y:y1,z:0},{x:x0,y:y1,z:0}];
const receipt=witness as unknown as Extract<CanonicalReply,{ok:true}>;
const newId="su_exact";
function fixture(){
  let seq=0;
  const store=new DocumentStore<null>(),capture=()=>null,silent=()=>{};
  const tracker=createSketchRectangleCPlaneRef(WORLD_TOP_CPLANE);
  const source=store.createAuthoredRectangle(corners,{id:"ordinary",name:"Rectangle Face",layer:"Default",color:[190,190,190]},()=>("rect"+seq++),capture,silent,tracker.begin(store.session,WORLD_TOP_CPLANE))!;
  expect(source?.indices.length).toBe(6);
  const pick={},birth=tracker.read();
  const read=()=>({scene:store.getSnapshot(),session:store.session,revision:store.revision,marker:store.marker,
    ticket:store.authoredRectangle(source),plane:birth,pick,normal:[0,0,1] as const,hasAuthoringExtras:false,writable:true});
  return {store,capture,silent,birth,read,source};
}

it("binds explicit signed metre distance to the same authored World Top boundary",()=>{
  const f=fixture();
  const p=planSketchRectangleExactPull(f.read(),f.birth,f.source,newId,.75);
  expect(p?.request).toEqual({op:"createBox",shellId:newId,protocolVersion:1,unit:"m",
    dims:[x1-x0,y1-y0,.75],
    placement:{origin:{x:3.016408011527549,y:1.5164083241048658,z:0},
      x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}}});
  const n=planSketchRectangleExactPull(f.read(),f.birth,f.source,newId,-.75);
  expect(n?.request.dims[2]).toBe(.75);
  expect(n?.request.placement?.origin.z).toBe(-.75);
  for(const d of [0,1e-12,NaN,Infinity]) expect(planSketchRectangleExactPull(f.read(),f.birth,f.source,newId,d)).toBeUndefined();
});

it("never promotes a lookalike, changed construction plane, or incompatible scene",()=>{
  const f=fixture(),s=f.read();
  expect(planSketchRectangleExactPull({...s,ticket:undefined},f.birth,f.source,newId,.75)).toBeUndefined();
  expect(planSketchRectangleExactPull(s,f.birth,structuredClone(f.source),newId,.75)).toBeUndefined();
  expect(planSketchRectangleExactPull(s,f.birth,f.source,f.source.id,.75)).toBeUndefined();
  expect(planSketchRectangleExactPull({...s,normal:[0,0,-1]},f.birth,f.source,newId,.75)).toBeUndefined();
  expect(planSketchRectangleExactPull({...s,plane:{...f.birth,epoch:{}}},f.birth,f.source,newId,.75)).toBeUndefined();
  expect(planSketchRectangleExactPull({...s,writable:false},f.birth,f.source,newId,.75)).toBeUndefined();
  expect(planSketchRectangleExactPull({...s,scene:{...s.scene,sceneMeshes:[f.source,{...f.source,id:"neighbour"} as TriMeshData]}},f.birth,f.source,newId,.75)).toBeUndefined();
});

it("stages only the painted current Rust box and retires the ordinary face in one Undo",()=>{
  const f=fixture(),s=f.read();
  const p=planSketchRectangleExactPull(s,f.birth,f.source,newId,.75)!;
  expect(p.confirm(f.read(),undefined)).toBeUndefined();
  const shot=p.accept(f.read(),receipt)!;
  expect(shot?.mesh.id).toBe(newId);
  expect(f.store.getSnapshot()).toBe(s.scene);
  expect(p.confirm(f.read(),shot)).toBeUndefined();
  expect(p.markRendered(f.read(),shot)).toBe(true);
  const patch=p.confirm(f.read(),shot)!;
  expect(patch.sceneMeshes?.map(m=>m.id)).toEqual([newId]);
  expect(patch.exactRegistry?.get(newId)?.volume).toBeCloseTo(9.00755791719164,10);
  expect(p.confirm(f.read(),shot)).toBeUndefined();
  expect(f.store.commit(patch,f.capture,f.silent)).toBe(true);
  expect(f.store.getSnapshot().sceneMeshes.map(m=>m.id)).toEqual([newId]);
  expect(f.store.undo(f.capture,f.silent)).toBe(true);
  expect(f.store.getSnapshot().exactRegistry).toBeNull();
  expect(f.store.getSnapshot().sceneMeshes).toEqual([f.source]);
  // The follow-up history patch carries the original in-memory proof, not geometry-derived authority.
  expect(f.store.authoredRectangle(f.store.getSnapshot().sceneMeshes[0]!)?.owner).toBe(s.ticket?.owner);
});

it("invalidates pending, stale, escaped, mismatched and superseded previews",()=>{
  const f=fixture();
  for(const stale of [{...f.read(),marker:f.read().marker+1},{...f.read(),pick:{}},
      {...f.read(),plane:{...f.birth,epoch:{}}}]) {
    const l=planSketchRectangleExactPull(f.read(),f.birth,f.source,newId,.75)!;
    const shot=l.accept(f.read(),receipt)!;
    expect(l.markRendered(f.read(),shot)).toBe(true);
    expect(l.confirm(stale,shot)).toBeUndefined();
  }
  const l=planSketchRectangleExactPull(f.read(),f.birth,f.source,newId,.75)!;
  const shot=l.accept(f.read(),receipt)!;
  expect(l.markRendered(f.read(),shot)).toBe(true);
  const altered=structuredClone(receipt); altered.body.vertices[0]!.point[1]+=.125;
  expect(l.accept(f.read(),altered)).toBeUndefined();
  expect(l.confirm(f.read(),shot)).toBeUndefined();
  const shifted=structuredClone(receipt); shifted.body.placement.origin.z=.125;
  expect(l.accept(f.read(),shifted)).toBeUndefined();
  const fakeDisplay=structuredClone(receipt); fakeDisplay.localMesh.positions[0]![0]+=.125;
  expect(l.accept(f.read(),fakeDisplay)).toBeUndefined();
  const duplicateCap=structuredClone(receipt);
  duplicateCap.localMesh.indices.splice(3,3,...duplicateCap.localMesh.indices.slice(0,3));
  expect(l.accept(f.read(),duplicateCap)).toBeUndefined();
  const fresh=l.accept(f.read(),receipt)!;
  l.cancel();
  expect(l.accept(f.read(),receipt)).toBeUndefined();
  expect(l.confirm(f.read(),fresh)).toBeUndefined();
  expect(f.store.getSnapshot().sceneMeshes).toEqual([f.source]);
  expect(f.store.getSnapshot().exactRegistry).toBeNull();
});
