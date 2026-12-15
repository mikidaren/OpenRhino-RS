import {expect,it,vi} from "vitest";
import {DocumentStore} from "./documentStore";
import {readRetainedDxfAssets} from "../cad/retainedDxfArchive";
import {decodeSketchRectangleOwners,NO_SKETCH_RECTANGLE_OWNERS} from "./sketchRectangleOwners";
import {makeRectangleSurface} from "../core/geometry/rectangleSurface";
import {rectangleInsetGeometry} from "../core/geometry/rectangleInsetPull";
import {triangleMetrics} from "../core/geometry/triangleMetrics";
import {hasClosedTriangleShell} from "../core/meshVolumeGate";
import {toVec3,type Pt} from "../core/geometry/math";

const c=(a=0):[Pt,Pt,Pt,Pt]=>[[a,a,0],[4-a,a,0],[4-a,3-a,0],[a,3-a,0]];
const read=()=>0, discard=()=>{};
const outer={regionId:"outer",boundary:{corners:c(),edgeIds:["a","b","c","d"]}};
const native={meshId:"r",outer};
const owners=(data:unknown)=>decodeSketchRectangleOwners({format:"tomo.sketch-rectangles/1",owners:[data]});
const point=c().map(toVec3);
const original={...makeRectangleSurface(point)!,id:"r",layer:"Main",color:[207,56,17] as Pt,opacity:.75};
const seed=()=>{
  const store=new DocumentStore<number>();
  expect(store.commit({sceneMeshes:[original],sketchRectangleOwners:owners(native)},read,discard)).toBe(true);
  return store;
};

it.each([2,-2])("prepares only a same-ID certified native-R closed pull (%s); one Undo restores the owned rectangle",height=>{
  const s=seed(), before=s.getSnapshot(), source=before.sceneMeshes[0]!, revision=s.revision;
  const result=s.prepareSketchRectanglePromotion(source,height)!;
  expect(result?.mesh.id).toBe(source.id);
  expect(result.mesh.layer).toBe(source.layer);
  expect(result.mesh.color).toEqual(source.color);
  expect(result.mesh.opacity).toBe(source.opacity);
  expect(hasClosedTriangleShell(result.mesh)).toBe(true);
  expect(triangleMetrics(result.mesh.positions,result.mesh.indices).signedVolume).toBeCloseTo(24);
  expect(s.getSnapshot()).toBe(before);
  expect(s.commit({sceneMeshes:[result.mesh],sketchRectangleOwners:NO_SKETCH_RECTANGLE_OWNERS},read,discard)).toBe(false);
  const publish=vi.fn();
  expect(s.commitSketchRectanglePromotion(result,read,publish)).toBe(true);
  expect(publish).toHaveBeenCalledOnce();
  expect(s.revision).toBe(revision+1);
  expect(s.getSnapshot().sketchRectangleOwners).toBe(NO_SKETCH_RECTANGLE_OWNERS);
  expect(s.getSnapshot().sceneMeshes.map(m=>m.id)).toEqual(["r"]);
  expect(s.commitSketchRectanglePromotion(result,read,publish)).toBe(false);
  expect(s.undo(read,discard)).toBe(true);
  expect(s.getSnapshot().sketchRectangleOwners).toBe(before.sketchRectangleOwners);
  expect(s.getSnapshot().sceneMeshes[0]).toBe(source);
});

it("rejects forged, cross-document and stale promotion receipts, and cannot lift the full face after F",()=>{
  const s=seed(), t=seed(), source=s.getSnapshot().sceneMeshes[0]!;
  const paint=s.prepareSketchRectanglePromotion(source,2)!;
  const publish=vi.fn();
  expect(s.commitSketchRectanglePromotion({...paint},read,publish)).toBe(false);
  expect(t.commitSketchRectanglePromotion(paint,read,publish)).toBe(false);
  s.checkpoint(read);
  expect(s.commitSketchRectanglePromotion(paint,read,publish)).toBe(false); // Marker alone.
  const switched=s.prepareSketchRectanglePromotion(source,-2)!;
  expect(s.commit({exactRegistry:null,sceneMeshes:[original],sceneCurves:[],sketchRectangleOwners:owners(native)},read,discard,"replace")).toBe(true);
  expect(s.commitSketchRectanglePromotion(switched,read,publish)).toBe(false);
  expect(publish).not.toHaveBeenCalled();
  const inner={regionId:"inner",boundary:{corners:c(.5),edgeIds:["e","f","g","h"]},distance:.5};
  const {positions,indices,normals,edges}=rectangleInsetGeometry(point,.5,0)!;
  expect(s.commit({sceneMeshes:[{...original,positions,indices,normals,edges}],sketchRectangleOwners:owners({...native,inset:inner})},read,discard)).toBe(true);
  expect(s.prepareSketchRectanglePromotion(s.getSnapshot().sceneMeshes[0]!,2)).toBeUndefined();
});

it("refuses superseded, invalid-sample and explicitly cancelled previews with no write",()=>{
  const s=seed(), before=s.getSnapshot(), source=before.sceneMeshes[0]!, publish=vi.fn();
  const old=s.prepareSketchRectanglePromotion(source,2)!;
  const newer=s.prepareSketchRectanglePromotion(source,-1)!;
  expect(s.commitSketchRectanglePromotion(old,read,publish)).toBe(false);
  expect(s.prepareSketchRectanglePromotion(source,NaN)).toBeUndefined();
  expect(s.commitSketchRectanglePromotion(newer,read,publish)).toBe(false);
  const fresh=s.prepareSketchRectanglePromotion(source,2)!;
  s.cancelSketchRectanglePromotion(fresh);
  expect(s.commitSketchRectanglePromotion(fresh,read,publish)).toBe(false);
  expect(publish).not.toHaveBeenCalled();
  expect(s.getSnapshot()).toBe(before);
});

it("ordinary retained-CAD projects still load and draw; mixed owner adoption is refused before mutation",()=>{
  const refs=readRetainedDxfAssets([{id:"dxfref-cad",name:"Plan.dxf",reference:{
    schema:"tomo.dxf-line-reference/1",unit:"m",
    layers:[{name:"0",color:[100,100,100],hidden:false,frozen:false,locked:false}],
    definitions:[{name:"Line",strokes:[{sourceOrdinal:0,layer:0,xy:[0,0,1,2],closed:false}],children:[]}],
    placements:[{sourceOrdinal:1,definition:0,layer:0,affine:[1,0,0,1,10,0,1,0]}],includeLayers:null,
  }}]);
  const s=new DocumentStore<number>(), a=seed();
  s.commit({cadLineReferences:refs},read,discard);
  const before=s.getSnapshot(), publish=vi.fn();
  expect(s.commit({sceneMeshes:[original],sketchRectangleOwners:owners(native)},read,publish)).toBe(false);
  expect(s.getSnapshot()).toBe(before);
  expect(s.commit({sceneMeshes:[original]},read,publish)).toBe(true);
  expect(s.getSnapshot().cadLineReferences).toBe(refs);
  expect(a.commit({cadLineReferences:refs},read,discard)).toBe(false);
  expect(a.commit({exactRegistry:null,sceneMeshes:[original],sceneCurves:[],cadLineReferences:refs},read,discard,"replace")).toBe(true);
  expect(a.getSnapshot().sketchRectangleOwners).toBe(NO_SKETCH_RECTANGLE_OWNERS);
  expect(a.getSnapshot().cadLineReferences).toBe(refs);
});
