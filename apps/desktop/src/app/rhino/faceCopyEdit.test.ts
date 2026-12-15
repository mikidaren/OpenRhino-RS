import { describe, expect, it } from "vitest";
import { beginFaceCopy } from "./faceCopyEdit";
import { extractCoplanarFaceRegion } from "../../rhino/arch";
import { hasClosedTriangleShell } from "../../core/meshVolumeGate";
import { triangleMetrics } from "../../core/geometry/triangleMetrics";
import type { TriMeshData } from "../../types/blueprint";

const boxCorners=[[0,0,0],[4,0,0],[4,3,0],[0,3,0],[0,0,2],[4,0,2],[4,3,2],[0,3,2]] as TriMeshData["positions"];
const boxIndices=[0,2,1,0,3,2,4,5,6,4,6,7,0,1,5,0,5,4,1,2,6,1,6,5,2,3,7,2,7,6,3,0,4,3,4,7];
function fixture() {
  const source: TriMeshData = {
    id:"box",name:"Box",layer:"Facade",color:[1,2,3],opacity:.55,roughness:.27,metalness:.3,
    positions:boxIndices.map(i=>[...boxCorners[i]!]),indices:boxIndices.map((_,i)=>i),edges:[],
    normals:boxIndices.map((_,i)=>i>=6&&i<12?[0,0,1]:[0,0,-1]),
  };
  const face=extractCoplanarFaceRegion(source,2)!;
  const doc={
    meshes:[source],layers:[{name:"Facade",color:[1,2,3] as [number,number,number]}],
    hidden:[] as string[],locked:[] as string[],deleted:[] as string[],
    linked:false,session:{},revision:0,face,
    selectedMeshIds:[] as string[],selectedCurveIds:[] as string[],
  };
  return {source,face,doc};
}
describe("Alt+Move copies a complete planar subface, not its owning solid",()=>{
 it("keeps the closed owner, produces only the moved 12 m² open top, and captures one transaction",()=>{
   const {source,face,doc}=fixture(), original=structuredClone(source);
   expect(hasClosedTriangleShell(source)).toBe(true);
   const edit=beginFaceCopy(face,()=>doc)!;
   const copy=edit.finish([2,0,0],"new","Box Face")!;
   expect(copy.indices).toHaveLength(6);
   expect(copy.edges).toHaveLength(8);
   expect(copy.normals.every(n=>n.join()==="0,0,1")).toBe(true);
   expect(triangleMetrics(copy.positions,copy.indices).surfaceArea).toBe(12);
   expect(hasClosedTriangleShell(copy)).toBe(false);
   expect(copy.positions.map(v=>v[2])).toEqual([2,2,2,2,2,2]);
   expect(Math.min(...copy.positions.map(v=>v[0]))).toBe(2);
   expect(copy).toMatchObject({id:"new",name:"Box Face",layer:"Facade",color:[1,2,3],opacity:.55,roughness:.27,metalness:.3});
   expect(source).toEqual(original);
   expect(edit.finish([3,0,0],"other","Other")).toBeUndefined();
 });
 it("rejects an incomplete but geometrically plausible render triangle",()=>{
   const {face,doc}=fixture();
   face.triangleIndices=[2];face.area=6;
   expect(()=>beginFaceCopy(face,()=>doc)).toThrow(/complete/);
 });
 it("rejects hidden, locked, inactive owner and a refused or stale lease",()=>{
   const {face,doc}=fixture();
   doc.hidden=["box"];expect(beginFaceCopy(face,()=>doc)).toBeUndefined();
   doc.hidden=[];doc.locked=["box"];expect(beginFaceCopy(face,()=>doc)).toBeUndefined();
   doc.locked=[];doc.linked=true;expect(beginFaceCopy(face,()=>doc)).toBeUndefined();
   doc.linked=false;
   const stale=beginFaceCopy(face,()=>doc)!;doc.revision++;
   expect(stale.finish([0,0,2],"other","Other")).toBeUndefined();
   const cancelled=beginFaceCopy(face,()=>doc)!;cancelled.cancel();
   expect(cancelled.finish([0,0,2],"other","Other")).toBeUndefined();
 });
 it("refuses a disjoint region and a locked source layer",()=>{
   const {source,face,doc}=fixture();
   source.positions.push([9,9,2],[10,9,2],[9,10,2]);source.indices.push(36,37,38);
   face.triangleIndices.push(12);face.area+=.5;
   expect(()=>beginFaceCopy(face,()=>doc)).toThrow(/complete/);
   face.triangleIndices.pop();face.area-=.5;
   doc.layers=[{...doc.layers[0]!,layerLocked:true} as typeof doc.layers[number]];
   expect(beginFaceCopy(face,()=>doc)).toBeUndefined();
 });
 it("rejects duplicate faces, out-of-range indices, and zero displacement",()=>{
   const {source,face,doc}=fixture();
   const legal=[...face.triangleIndices];
   face.triangleIndices=[legal[0]!,legal[0]!];expect(()=>beginFaceCopy(face,()=>doc)).toThrow(/complete/);
   face.triangleIndices=legal;source.indices[6]=999;
   expect(()=>beginFaceCopy(face,()=>doc)).toThrow();
   source.indices[6]=6;
   expect(()=>beginFaceCopy(face,()=>doc)!.finish([0,0,0],"other","Other")).toThrow(/nonzero/);
 });
});
