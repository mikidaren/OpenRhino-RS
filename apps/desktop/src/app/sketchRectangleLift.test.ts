import {expect,it,vi} from "vitest";
import {rectangleInsetGeometry} from "../core/geometry/rectangleInsetPull";
import {makeRectangleSurface} from "../core/geometry/rectangleSurface";
import {hasClosedTriangleShell} from "../core/meshVolumeGate";
import {crossPt,lengthPt,subPt,toVec3,type Pt} from "../core/geometry/math";
import type {TriMeshData} from "../types/blueprint";
import {DocumentStore} from "./documentStore";
import {decodeSketchRectangleOwners,encodeSketchRectangleOwners,sketchRectangleRegionAt,sketchRectangleRegions} from "./sketchRectangleOwners";

const flatFormat="tomo.sketch-rectangles/1", liftedFormat="tomo.sketch-rectangles/2";
const ids=(s:string)=>[0,1,2,3].map(i=>s+":"+i);
const corners=(d=0,z=0):[Pt,Pt,Pt,Pt]=>[[d,d,z],[4-d,d,z],[4-d,4-d,z],[d,4-d,z]];
const outer={regionId:"ring",boundary:{corners:corners(),edgeIds:ids("edge")}};
const inset={regionId:"center",boundary:{corners:corners(.5),edgeIds:ids("seam")},distance:.5};
const native={meshId:"rectangle-a",outer};
const flat={...native,inset};
const raised=(height:number)=>({...flat,lift:{height,top:{corners:corners(.5,height),edgeIds:ids("top")},
  wallRegionIds:ids("wall"),riserEdgeIds:ids("riser")}});
const envelope=(owner:unknown,format=flatFormat)=>({format,owners:[owner]});
const own=(owner:unknown,format=flatFormat)=>decodeSketchRectangleOwners(envelope(owner,format));
const read=()=>0, discard=()=>{};
function display(height?:number):TriMeshData {
  const pts=corners().map(toVec3), m=makeRectangleSurface(pts)!;
  if(height!==undefined) {
    const {positions,indices,normals,edges}=rectangleInsetGeometry(pts,.5,height)!;
    Object.assign(m,{positions,indices,normals,edges});
  }
  return {...m,id:"rectangle-a",layer:"Envelope",color:[180,150,20],opacity:.85};
}
function seed() {
  const store=new DocumentStore<number>();
  for(const [owner,mesh] of [[native,display()],[flat,display(0)]] as const)
    expect(store.commit({sketchRectangleOwners:own(owner),sceneMeshes:[mesh]},read,discard)).toBe(true);
  return store;
}
function areas(m:TriMeshData, owner:ReturnType<typeof own>[number]) {
  const sums:Record<string,number>={};
  for(let i=0;i<m.indices.length/3;i++) {
    const [a,b,c]=m.indices.slice(i*3,i*3+3).map(index=>m.positions[index]!);
    const region=sketchRectangleRegionAt(owner,m,i)!;
    sums[region]=(sums[region]??0)+lengthPt(crossPt(subPt(b,a),subPt(c,a)))/2;
  }
  return sums;
}

it.each([2,-2])("persists signed center lift %s with face and edge identity in one open sheet",height=>{
  const store=seed(), before=store.getSnapshot();
  const nextOwners=own(raised(height),liftedFormat);
  const receipt={sketchRectangleOwners:nextOwners,sceneMeshes:[display(height)]};
  expect(store.commit(receipt,read,discard)).toBe(true);
  const after=store.getSnapshot(), mesh=after.sceneMeshes[0]!, owner=after.sketchRectangleOwners[0]!;
  expect(after.sceneMeshes.map(x=>x.id)).toEqual(["rectangle-a"]);
  expect(hasClosedTriangleShell(mesh)).toBe(false);
  expect(areas(mesh,owner)).toEqual({ring:7,center:9,"wall:0":6,"wall:1":6,"wall:2":6,"wall:3":6});
  expect([Math.min(...mesh.positions.map(p=>p[2])),Math.max(...mesh.positions.map(p=>p[2]))]).toEqual([
    Math.min(0,height),Math.max(0,height)]);
  const [ring,center,wall]=sketchRectangleRegions(owner);
  expect(ring!.loops[1]).toEqual(ids("seam").reverse().map(edgeId=>({edgeId,reversed:true})));
  expect(center!.loops[0]).toEqual(ids("top").map(edgeId=>({edgeId,reversed:false})));
  expect(wall!.loops[0]).toEqual([
    {edgeId:"seam:0",reversed:false},{edgeId:"riser:1",reversed:false},
    {edgeId:"top:0",reversed:true},{edgeId:"riser:0",reversed:true},
  ]);
  const encoded=encodeSketchRectangleOwners(after.sketchRectangleOwners);
  expect(encoded.format).toBe(liftedFormat);
  const serialized=JSON.stringify({authority:encoded,cache:mesh});
  const cold=JSON.parse(serialized), reopened=new DocumentStore<number>();
  expect(reopened.commit({sceneMeshes:[cold.cache],sceneCurves:[],exactRegistry:null,
    sketchRectangleOwners:decodeSketchRectangleOwners(cold.authority)},read,discard,"replace")).toBe(true);
  expect(reopened.getSnapshot().sketchRectangleOwners).toEqual(nextOwners);
  expect(reopened.getSnapshot().sceneMeshes).toEqual([mesh]);
  expect(store.undo(read,discard)).toBe(true);
  expect(store.getSnapshot().sketchRectangleOwners).toBe(before.sketchRectangleOwners);
  expect(encodeSketchRectangleOwners(store.getSnapshot().sketchRectangleOwners).format).toBe(flatFormat);
  expect(store.redo(read,discard)).toBe(true);
  expect(store.getSnapshot().sceneMeshes[0]).toBe(mesh);
  expect(store.getSnapshot().sketchRectangleOwners).toBe(nextOwners);
});

it("rejects version confusion, invalid height, forged top positions, and duplicate wall/seam authority",()=>{
  const badTop=raised(2); badTop.lift.top.corners[0][2]=0;
  const duplicate=raised(2); duplicate.lift.wallRegionIds[0]="seam:0";
  for(const p of [envelope(flat,liftedFormat),envelope(raised(2)),envelope(badTop,liftedFormat),
    envelope(raised(0),liftedFormat),envelope(raised(1e300),liftedFormat),envelope(raised(NaN),liftedFormat),
    envelope(duplicate,liftedFormat),
  ]) expect(()=>decodeSketchRectangleOwners(p)).toThrow(/ownership archive/);
});

it("only permits the verified first lift; opposite-height cache or later rewrite is atomically refused",()=>{
  const store=seed(), before=store.getSnapshot(), mark=store.marker, publish=vi.fn();
  const nextOwners=own(raised(2),liftedFormat);
  expect(store.commit({sceneMeshes:[display(-2)],sketchRectangleOwners:nextOwners},read,publish)).toBe(false);
  expect(publish).not.toHaveBeenCalled();
  expect(store.getSnapshot()).toBe(before);
  expect(store.marker).toBe(mark);
  expect(store.commit({sceneMeshes:[display(2)],sketchRectangleOwners:nextOwners},read,discard)).toBe(true);
  const after=store.getSnapshot();
  expect(store.commit({sceneMeshes:[display(-2)],sketchRectangleOwners:own(raised(-2),liftedFormat)},read,publish)).toBe(false);
  expect(store.getSnapshot()).toBe(after);
  expect(publish).not.toHaveBeenCalled();
});
