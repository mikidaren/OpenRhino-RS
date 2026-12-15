import {expect,it,vi} from "vitest";
import {makeRectangleSurface} from "../core/geometry/rectangleSurface";
import {rectangleInsetGeometry} from "../core/geometry/rectangleInsetPull";
import {crossPt,lengthPt,subPt,toVec3,type Pt} from "../core/geometry/math";
import type {TriMeshData} from "../types/blueprint";
import {
  decodeSketchRectangleOwners, encodeSketchRectangleOwners, NO_SKETCH_RECTANGLE_OWNERS,
  sketchRectangleRegionAt, sketchRectangleRegions,
} from "./sketchRectangleOwners";
import {DocumentStore} from "./documentStore";

const read=()=>0, discard=()=>{};
const corners=(x:number,d=0):[Pt,Pt,Pt,Pt]=>[[x+d,d,0],[x+4-d,d,0],[x+4-d,4-d,0],[x+d,4-d,0]];
const loop=(prefix:string,x:number,d:number)=>({regionId:prefix+":region",
  boundary:{corners:corners(x,d),edgeIds:[0,1,2,3].map(i=>prefix+":edge:"+i)}});
const native=(id="rectangle-a",x=0)=>({meshId:id,outer:loop(id+":outer",x,0)});
const inset=(id="rectangle-a",x=0)=>({...native(id,x),inset:{...loop(id+":inner",x,.5),distance:.5}});
const envelope=(...owners:unknown[])=>({format:"tomo.sketch-rectangles/1",owners});
const decoded=(...owners:unknown[])=>decodeSketchRectangleOwners(envelope(...owners));
const mesh=(id="rectangle-a",x=0,d?:number):TriMeshData=>{
  const pts=corners(x).map(toVec3), m=makeRectangleSurface(pts)!;
  if (d!==undefined) {
    const {positions,indices,normals,edges}=rectangleInsetGeometry(pts,d,0)!;
    Object.assign(m,{positions,indices,normals,edges});
  }
  return {...m,id,layer:"Envelope",color:[203,90,24],opacity:.7,roughness:.4,metalness:.2};
};
function areas(input:TriMeshData, owner:ReturnType<typeof decoded>[number]) {
  const sums:Record<string,number>={};
  for (let i=0;i<input.indices.length/3;i++) {
    const [a,b,c]=input.indices.slice(i*3,i*3+3).map(index=>input.positions[index]!);
    const id=sketchRectangleRegionAt(owner,input,i)!;
    sums[id]=(sums[id]??0)+lengthPt(crossPt(subPt(b,a),subPt(c,a)))/2;
  }
  return sums;
}

it("one mesh ID owns two regions, and one Undo/Redo restores immutable author and display identity",()=>{
  const store=new DocumentStore<number>(), original=mesh(), neighbor=mesh("unowned",10);
  Object.freeze(original);
  const nativeOwners=decoded(native());
  expect(store.commit({sceneMeshes:[original,neighbor],sketchRectangleOwners:nativeOwners},read,discard)).toBe(true);
  const before=store.getSnapshot(), flat=before.sceneMeshes[0]!;
  expect(areas(flat,nativeOwners[0]!)).toEqual({"rectangle-a:outer:region":16});
  expect(Object.isFrozen(flat.positions[0]!)).toBe(true);
  // Source arrays were detached, including shallow-frozen caller objects.
  original.positions[0]![0]=33;
  expect(areas(flat,nativeOwners[0]!)).toEqual({"rectangle-a:outer:region":16});
  const proposal=mesh("rectangle-a",0,.5), splitOwners=decoded(inset());
  expect(store.commit({sceneMeshes:[proposal,neighbor],sketchRectangleOwners:splitOwners},read,discard)).toBe(true);
  const after=store.getSnapshot(), divided=after.sceneMeshes[0]!;
  expect(after.sceneMeshes.map(m=>m.id)).toEqual(["rectangle-a","unowned"]);
  expect(divided.color).toEqual(flat.color);
  expect(areas(divided,splitOwners[0]!)).toEqual({"rectangle-a:outer:region":7,"rectangle-a:inner:region":9});
  expect(divided.edges).toHaveLength(16); // Outer and inner seams only.
  const [ring,center]=sketchRectangleRegions(splitOwners[0]!);
  const inner=center!.loops[0]!;
  expect(ring!.loops[1]).toEqual([...inner].reverse().map(e=>({...e,reversed:true})));
  expect(store.undo(read,discard)).toBe(true);
  expect(store.getSnapshot().sketchRectangleOwners).toBe(nativeOwners);
  expect(store.getSnapshot().sceneMeshes[0]).toBe(flat);
  expect(store.redo(read,discard)).toBe(true);
  expect(store.getSnapshot().sketchRectangleOwners).toBe(splitOwners);
  expect(store.getSnapshot().sceneMeshes[0]).toBe(divided);
  expect(store.getSnapshot().sceneMeshes[1]).toEqual(neighbor);
});

it("reloads the explicit archive atomically without storing tessellation addresses or guessing legacy faces",()=>{
  const store=new DocumentStore<number>(), candidate=[mesh("rectangle-a",0,.5),mesh("rectangle-b",10)];
  const owners=decoded(inset(),native("rectangle-b",10));
  const raw=JSON.stringify({rectangles:encodeSketchRectangleOwners(owners),sceneMeshes:candidate});
  const opened=JSON.parse(raw) as {rectangles:unknown;sceneMeshes:TriMeshData[]};
  const reopened=decodeSketchRectangleOwners(opened.rectangles);
  expect(opened.rectangles).not.toHaveProperty("triangleRegionIds");
  expect(JSON.stringify(opened.rectangles)).not.toMatch(/triangle|indices/);
  const reloaded={sceneMeshes:opened.sceneMeshes,sceneCurves:[],sketchRectangleOwners:reopened,exactRegistry:null};
  expect(store.commit(reloaded,read,discard,"replace")).toBe(true);
  expect(store.hasHistory).toBe(false);
  const before=store.getSnapshot();
  const malformed={...opened.sceneMeshes[0]!,metalness:NaN};
  expect(store.commit({...reloaded,sceneMeshes:[malformed,opened.sceneMeshes[1]!]},read,discard,"replace")).toBe(false);
  expect(store.getSnapshot()).toBe(before);
  expect(reopened).toEqual(owners);
  expect(areas(store.getSnapshot().sceneMeshes[0]!,reopened[0]!)).toEqual(areas(candidate[0]!,owners[0]!));
  expect(store.commit({...reloaded,sketchRectangleOwners:undefined},read,discard,"replace")).toBe(true);
  expect(store.getSnapshot().sketchRectangleOwners).toBe(NO_SKETCH_RECTANGLE_OWNERS); // Mesh shape is never adopted.
});

it.each(["region","seam"] as const)("duplicate %s IDs across owners refuse the whole reload",kind=>{
  const store=new DocumentStore<number>();
  expect(store.commit({sceneMeshes:[mesh()],sketchRectangleOwners:decoded(native())},read,discard)).toBe(true);
  const before=store.getSnapshot(), session=store.session, revision=store.revision, marker=store.marker, publish=vi.fn();
  const a=inset(), b=inset("rectangle-b",10);
  if (kind==="region") b.inset.regionId=a.inset.regionId;
  else b.inset.boundary.edgeIds[2]=a.inset.boundary.edgeIds[2]!;
  expect(()=>store.commit({sceneMeshes:[mesh(),mesh("rectangle-b",10,.5)],sceneCurves:[],exactRegistry:null,
    sketchRectangleOwners:decoded(a,b)},read,publish,"replace")).toThrow(/ownership archive/);
  expect(publish).not.toHaveBeenCalled();
  expect(store.getSnapshot()).toBe(before);
  expect([store.session,store.revision,store.marker]).toEqual([session,revision,marker]);
});

it("rejects nonfinite and out-of-range geometry, a forged inner loop, and nonflat/unknown archive state",()=>{
  const far=native();
  far.outer.boundary.corners[0][0]=1e10;
  const forged=inset();
  forged.inset.boundary.corners[2][1]+=.1;
  for (const proposal of [far, forged,
    {...inset(),inset:{...inset().inset,distance:Infinity}},
    {...inset(),inset:{...inset().inset,centerHeight:.5}},
    {...native(),renderOnly:true},
  ]) expect(()=>decoded(proposal)).toThrow(/ownership archive/);
  expect(()=>decodeSketchRectangleOwners({format:"tomo.sketch-rectangles/2",owners:[native()]})).toThrow();
});

it("rejects legacy geometry and material writes without publication, and never demotes an authored owner",()=>{
  const store=new DocumentStore<number>();
  expect(store.commit({sceneMeshes:[mesh()],sketchRectangleOwners:decoded(native())},read,discard)).toBe(true);
  const before=store.getSnapshot(), m=before.sceneMeshes[0]!, revision=store.revision, marker=store.marker;
  const publish=vi.fn();
  const patch=decoded(inset()), edited=mesh("rectangle-a",0,.5);
  const badIndex={...edited,indices:[...edited.indices].reverse()};
  const changedMaterial={...edited,metalness:.9};
  const sparse={...edited,positions:edited.positions.slice()};
  delete sparse.positions[0];
  for(const proposal of [
    {sceneMeshes:[{...m,color:[1,2,3] as Pt}]},
    {sceneMeshes:[],sketchRectangleOwners:before.sketchRectangleOwners},
    {sceneMeshes:[m],sketchRectangleOwners:NO_SKETCH_RECTANGLE_OWNERS},
    {sceneMeshes:[m],sketchRectangleOwners:patch},
    {sceneMeshes:[badIndex],sketchRectangleOwners:patch},
    {sceneMeshes:[changedMaterial],sketchRectangleOwners:patch},
    {sceneMeshes:[sparse],sketchRectangleOwners:patch},
    {sceneMeshes:[edited,edited],sketchRectangleOwners:patch},
    {groups:[{name:"blocked",ids:[m.id]}]},
    {deletedMeshIds:[m.id]},
  ]) expect(store.commit(proposal,read,publish)).toBe(false);
  expect(store.updateLegacy({sceneMeshes:[{...m,opacity:.3}]},read)).toBe(false);
  expect(store.updateLegacy({sceneMeshes:[{...m,indices:[0,1,3,1,2,3]}]},read)).toBe(false);
  expect(publish).not.toHaveBeenCalled();
  expect(store.getSnapshot()).toBe(before);
  expect([store.revision,store.marker]).toEqual([revision,marker]);
  expect(sketchRectangleRegionAt(patch[0]!,badIndex,8)).toBeUndefined();
  expect(store.commit({sceneMeshes:[edited],sketchRectangleOwners:patch},read,publish)).toBe(true);
  expect(publish).toHaveBeenCalledOnce();
  expect(store.undo(read,discard)).toBe(true);
  expect(store.getSnapshot().sketchRectangleOwners).toBe(before.sketchRectangleOwners);
});

it("does not re-bless an existing normal mesh or trust a shallow-frozen forged registry",()=>{
  const store=new DocumentStore<number>(), a=mesh();
  store.commit({sceneMeshes:[a]},read,discard);
  const before=store.getSnapshot(), publish=vi.fn();
  expect(store.commit({sceneMeshes:[a],sketchRectangleOwners:decoded(native())},read,publish)).toBe(false);
  expect(store.commit({sceneMeshes:[mesh("b")],sketchRectangleOwners:Object.freeze([decoded(native("b"))[0]!])},
    read,publish)).toBe(false);
  expect(publish).not.toHaveBeenCalled();
  expect(store.getSnapshot()).toBe(before);
});
