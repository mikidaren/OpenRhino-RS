import {expect,it} from "vitest";
import {DocumentStore} from "./documentStore";
import {buildSketchRectangleMesh,decodeSketchRectangleOwners,sketchRectangleRegionAt,sketchRectangleRegions} from "./sketchRectangleOwners";
import {deserializeSketchRectangleProject,serializeSketchRectangleProject} from "../core/sketchRectangleProject";
import {hasClosedTriangleShell} from "../core/meshVolumeGate";
import {crossPt,lengthPt,subPt,type Pt} from "../core/geometry/math";
import type {TriMeshData} from "../types/blueprint";

const native={meshId:"sheet",outer:{regionId:"original",boundary:{
  corners:[[0,0,0],[4,0,0],[4,3,0],[0,3,0]],edgeIds:["AB","BC","CD","DA"],
}}};
const divider={
  anchors:[{edgeId:"AB",t:.5,point:[2,0,0]},{edgeId:"CD",t:.5,point:[2,3,0]}],
  cornerIds:["A","B","C","D"],
  ids:{newVertices:["E","F"],splitEdges:[["AE","EB"],["CF","FD"]],dividerEdge:"EF",newRegions:["east","west"]},
  step:{regionId:"riser",farSeamEdgeId:"E1F1",riserEdgeIds:["upE","upF"]},
  heights:[0,0],
};
const wire=(shape:unknown,format=3)=>({format:`tomo.sketch-rectangles/${format}`,owners:[shape]});
const style={name:"Plate",layer:"Default",color:[206,73,222] as Pt,opacity:.81};
function decoded(heights:[number,number]) {
  return decodeSketchRectangleOwners(wire({...native,divider:{...divider,heights}}));
}
function face(mesh:TriMeshData,triangle:number) {
  return mesh.indices.slice(triangle*3,triangle*3+3).map(i=>mesh.positions[i]!);
}
function area(mesh:TriMeshData,triangles:number[]) {
  return triangles.reduce((sum,t)=>{
    const [a,b,c]=face(mesh,t);return sum + lengthPt(crossPt(subPt(b,a),subPt(c,a)))/2;
  },0);
}
const capture=()=>0, discard=()=>{};

it("splits a 4×3 rectangle into two selectable 6m² regions and one shared oriented seam",()=>{
  const [owner]=decoded([0,0]);
  const mesh=buildSketchRectangleMesh(owner,style);
  expect(mesh.id).toBe("sheet");
  expect(mesh.indices).toHaveLength(12);
  expect([0,1,2,3,4].map(t=>sketchRectangleRegionAt(owner,mesh,t))).toEqual(["east","east","west","west",undefined]);
  expect([area(mesh,[0,1]),area(mesh,[2,3])]).toEqual([6,6]);
  const regions=sketchRectangleRegions(owner);
  expect(regions.flatMap(r=>r.loops.flat()).filter(e=>e.edgeId==="EF")).toEqual([
    {edgeId:"EF",reversed:true},{edgeId:"EF",reversed:false},
  ]);
  expect(mesh.edges).toHaveLength(14); // Seven unique explicit segments including the divider.
  expect(hasClosedTriangleShell(mesh)).toBe(false);
});

it("records same-ID split and independent signed face lifts, keeps neighbor fixed, and cold-opens exact V7",()=>{
  const store=new DocumentStore<number>();
  const initial=decodeSketchRectangleOwners(wire(native,1));
  const original=buildSketchRectangleMesh(initial[0]!,style);
  const adjacent={...original,id:"ordinary-neighbor"};
  expect(store.commit({sceneMeshes:[adjacent,original],sketchRectangleOwners:initial},capture,discard)).toBe(true);
  const source=store.getSnapshot().sceneMeshes[1]!;
  function commitBoth(heights:[number,number], expectSuccess=true) {
    const owners=decoded(heights), mesh=buildSketchRectangleMesh(owners[0]!,style);
    expect(store.commit({sceneMeshes:[adjacent,mesh],sketchRectangleOwners:owners},capture,discard)).toBe(expectSuccess);
  }
  commitBoth([0,0]);
  const split=store.getSnapshot();
  const west=face(split.sceneMeshes[1]!,2);
  commitBoth([2,-1],false); // Never mutate two independent region heights at once.
  commitBoth([2,0]);
  const eastLift=store.getSnapshot();
  expect(face(eastLift.sceneMeshes[1]!,2)).toEqual(west);
  expect(face(eastLift.sceneMeshes[1]!,0).map(p=>p[2])).toEqual([2,2,2]);
  expect(store.prepareSketchRectanglePromotion(eastLift.sceneMeshes[1]!,4)).toBeUndefined();
  commitBoth([2,-1]);
  const both=store.getSnapshot(), mesh=both.sceneMeshes[1]!;
  expect(face(mesh,0)).toEqual(face(eastLift.sceneMeshes[1]!,0));
  expect(face(mesh,2).map(p=>p[2])).toEqual([-1,-1,-1]);
  expect(area(mesh,[4,5])).toBe(9);
  expect(sketchRectangleRegionAt(both.sketchRectangleOwners[0]!,mesh,4)).toBe("riser");
  expect(hasClosedTriangleShell(mesh)).toBe(false);
  const raw=serializeSketchRectangleProject({name:"Split",savedAt:"2026-12-15T00:00:00Z",meshes:both.sceneMeshes,curves:[],
    layers:[{name:"Default",color:[150,150,150]}]},both.sketchRectangleOwners);
  expect(JSON.parse(raw).project.meshes.map((m:TriMeshData)=>m.id)).toEqual(["ordinary-neighbor"]);
  const loaded=deserializeSketchRectangleProject(raw);
  if(!loaded.ok)throw Error(loaded.error);
  expect(loaded.owners).toEqual(both.sketchRectangleOwners);
  expect(loaded.project.meshes).toEqual(both.sceneMeshes);
  expect(serializeSketchRectangleProject(loaded.project,loaded.owners)).toBe(raw);
  expect(store.undo(capture,discard)).toBe(true);
  expect(store.getSnapshot().sceneMeshes[1]).toBe(eastLift.sceneMeshes[1]);
  expect(store.redo(capture,discard)).toBe(true);
  expect(store.getSnapshot().sceneMeshes[1]).toBe(mesh);
  expect(store.undo(capture,discard)).toBe(true);
  expect(store.undo(capture,discard)).toBe(true);
  expect(store.undo(capture,discard)).toBe(true);
  expect(store.getSnapshot().sceneMeshes[1]).toBe(source);
});

it("fails closed on forged anchors, aliased topology IDs, mixed shape families, and unsupported V3 markers",()=>{
  const invalid=[
    wire({...native,divider:{...divider,anchors:[divider.anchors[0],{edgeId:"BC",t:.5,point:[4,1.6,0]}]}}),
    wire({...native,divider:{...divider,anchors:[divider.anchors[0],{...divider.anchors[1],point:[2,3,1e-8]}]}}),
    wire({...native,divider:{...divider,ids:{...divider.ids,newRegions:["east","east"]}}}),
    wire({...native,divider:{...divider,step:{...divider.step,farSeamEdgeId:"EF"}}}),
    wire({...native,divider:{...divider,heights:[Infinity,0]}}),
    wire({...native,divider:{...divider,heights:[1e9+1,0]}}),
    wire({...native,divider},2),wire(native),
  ];
  for(const input of invalid)expect(()=>decodeSketchRectangleOwners(input)).toThrow(/ownership archive/);
});
