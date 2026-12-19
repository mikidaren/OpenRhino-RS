import { expect, it } from "vitest";
import { Group, InstancedBufferGeometry, LineSegments, Raycaster } from "three";
import { buildRetainedDxfLinePreview } from "./retainedDxfLinePreview";
import type { DxfLineReference } from "./retainedDxfLineGraph";

const layer=(name:string,color:[number,number,number],hidden=false)=>({name,color,hidden,frozen:false,locked:false});
const ref:DxfLineReference={
  schema:"tomo.dxf-line-reference/1", unit:"m",
  layers:[layer("0",[255,255,255]),layer("Doors",[255,0,0]),layer("Desks",[0,255,0]),layer("Hidden",[0,0,255],true)],
  definitions:[{name:"Child",strokes:[{sourceOrdinal:0,layer:0,xy:[0,0,2,0],closed:false}],children:[]},
    {name:"Parent",strokes:[],children:[{sourceOrdinal:0,definition:0,layer:0,affine:[0,2,1,0,4,3,1,5]}]}],
  placements:[
    {sourceOrdinal:0,definition:1,layer:1,affine:[0,-1,-2,0,40010,50020,3,30]},
    {sourceOrdinal:1,definition:1,layer:1,affine:[1,0,0,1,40020,50030,1,31]},
    {sourceOrdinal:2,definition:1,layer:2,affine:[1,0,0,1,40030,50040,1,32]},
    {sourceOrdinal:3,definition:1,layer:3,affine:[1,0,0,1,40040,50050,1,33]}],
  includeLayers:null,
};

it("uses shared vertex attributes plus seven floats per occurrence, with safe disposal and no false raycast hits",()=>{
  const preview=buildRetainedDxfLinePreview(ref);
  expect(preview.metrics).toEqual({drawBatches:2,instanceCount:3,uniqueSegments:1,positionBytes:24,instanceBytes:84});
  const [doors,desks]=preview.group.children as LineSegments<InstancedBufferGeometry>[];
  const d=doors.geometry;
  expect(d.getAttribute("position")).toBe(desks.geometry.getAttribute("position"));
  expect(d.instanceCount).toBe(2);
  const linear=d.getAttribute("affineXY"), offset=d.getAttribute("relativeOffset");
  expect([linear.getX(0),linear.getY(0),linear.getZ(0),linear.getW(0)]).toEqual([-4,0,0,-1]);
  expect([offset.getX(0)+preview.origin[0],offset.getY(0)+preview.origin[1],offset.getZ(0)+preview.origin[2]])
    .toEqual([40004,50016,45]);
  expect(new Raycaster().intersectObject(preview.group,true)).toEqual([]);
  const parent=new Group();
  parent.add(preview.group);
  preview.dispose();
  expect(parent.children).toHaveLength(0);
  expect(preview.group.children).toHaveLength(0);
});
it("keeps selected effective layers and rejects outside the precision envelope",()=>{
  const preview=buildRetainedDxfLinePreview({...ref,includeLayers:[2]});
  expect(preview.metrics).toEqual({drawBatches:1,instanceCount:1,uniqueSegments:1,positionBytes:24,instanceBytes:28});
  preview.dispose();
  expect(()=>buildRetainedDxfLinePreview({...ref,placements:[
    ...ref.placements,{sourceOrdinal:4,definition:1,layer:1,affine:[1,0,0,1,100000,0,1,0]}]}))
    .toThrow("requires spatial rebasing");
});
