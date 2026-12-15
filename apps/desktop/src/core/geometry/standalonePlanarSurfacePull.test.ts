import {expect,it} from "vitest";
import {extractCoplanarFaceRegion} from "../../rhino/arch";
import {emptyMeshData,type Pt} from "./math";
import {prepareStandaloneSimplePlanarSurfacePull} from "./extrudePlanarSurface";
import {preparePencilSurfacePull} from "./pencilSurface";
import {hasClosedTriangleShell} from "../meshVolumeGate";
import {triangleMetrics} from "./triangleMetrics";

const L:Pt[]=[[1,0,0],[5,0,0],[5,1,0],[2,1,0],[2,4,0],[1,4,0]];
const faces=[0,1,2,0,2,3,0,3,5,3,4,5];
function mesh(points=L,indices=faces) {
 return {...emptyMeshData("Neutral OBJ"),id:"same",layer:"Scene",positions:points,indices,
   color:[80,90,100] as [number,number,number],roughness:.4,opacity:.7};
}
it("accepts a complete non-Pencil tilted concave import and builds both signed closed solids with source style",()=>{
  const raw=mesh(L.map(([x,y])=>[x,y*.8,y*.6]));
  const face=extractCoplanarFaceRegion(raw,1)!;
  expect(preparePencilSurfacePull(raw,face)).toBeUndefined();
  const edit=prepareStandaloneSimplePlanarSurfacePull(raw,face)!;
  for(const h of [-2,2]){
    const solid=edit(h);
    expect(solid).toMatchObject({id:raw.id,name:raw.name,layer:raw.layer,color:raw.color,roughness:.4,opacity:.7});
    expect(hasClosedTriangleShell(solid)).toBe(true);
    expect(triangleMetrics(solid.positions,solid.indices).signedVolume).toBeCloseTo(14,9);
    const displacement=solid.positions.map(([x,y,z])=>-.6*y+.8*z);
    expect(Math.min(...displacement)).toBeCloseTo(Math.min(0,h),9);
    expect(Math.max(...displacement)).toBeCloseTo(Math.max(0,h),9);
  }
  expect(()=>edit(7e307)).toThrow();
});
it("rejects a partial patch, mismatched region ID, or disconnected/crossing geometry",()=>{
  const raw=mesh(),face=extractCoplanarFaceRegion(raw,0)!;
  expect(prepareStandaloneSimplePlanarSurfacePull(raw,{...face,triangleIndices:[0]})).toBeUndefined();
  expect(prepareStandaloneSimplePlanarSurfacePull(raw,{...face,meshId:"foreign"})).toBeUndefined();
  const disconnected=mesh([...L,[30,0,0],[31,0,0],[30,1,0]],[...faces,6,7,8]);
  expect(prepareStandaloneSimplePlanarSurfacePull(disconnected,extractCoplanarFaceRegion(disconnected,0)!)).toBeUndefined();
  const crossed=mesh([[0,0,0],[4,4,0],[0,4,0],[4,0,0]],[0,1,2,0,2,3]);
  expect(prepareStandaloneSimplePlanarSurfacePull(crossed,extractCoplanarFaceRegion(crossed,0)!)).toBeUndefined();
});
it("does not fill a hole or a folded open patch",()=>{
  const hole=mesh([[1,0,0],[5,0,0],[5,4,0],[1,4,0],[2,1,0],[4,1,0],[4,3,0],[2,3,0]],
    [0,1,5,0,5,4,1,2,6,1,6,5,2,3,7,2,7,6,3,0,4,3,4,7]);
  expect(prepareStandaloneSimplePlanarSurfacePull(hole,extractCoplanarFaceRegion(hole,0)!)).toBeUndefined();
  const folded=mesh(L.map(([x,y,z],i)=>[x,y,z+(i===5?.01:0)]));
  expect(prepareStandaloneSimplePlanarSurfacePull(folded,extractCoplanarFaceRegion(folded,0)!)).toBeUndefined();
});
