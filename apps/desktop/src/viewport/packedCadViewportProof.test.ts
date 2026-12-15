import {describe,expect,it} from "vitest";
import {createPackedViewportCadLeases,packedCadProofImport} from "./packedCadViewportProof";
import {MIN_PACKED_CAD_LINES} from "./packedCadWorkerCore";
import type {CurveData} from "../types/blueprint";
const lines:CurveData[]=Array.from({length:MIN_PACKED_CAD_LINES},(_,i)=>({
  id:"editable-"+i,kind:"Line",closed:false,points:[{x:i,y:0,z:0},{x:i+1,y:0,z:0}],
}));
const pure={curves:lines,meshes:[],annotations:[]};
describe("explicit pure editable DXF worker proof",()=>{
  it("admits only a sufficiently large ordinary DXF with actual editable line IDs",()=>{
    expect(packedCadProofImport("audit.DXF",{LINE:lines.length,ARC:0},pure)).toBe(true);
    expect(packedCadProofImport("audit.dwg",{LINE:lines.length},pure)).toBe(false);
    expect(packedCadProofImport("audit.dxf",{LINE:3},{...pure,curves:lines.slice(0,3)})).toBe(false);
    expect(packedCadProofImport("audit.dxf",{LINE:lines.length},{...pure,curves:[
      {...lines[0],id:undefined},...lines.slice(1),
    ]})).toBe(false);
  });
  it("does not infer pure identity from converted curves if source or display types are mixed",()=>{
    expect(packedCadProofImport("audit.dxf",{LINE:lines.length,ARC:1},pure)).toBe(false);
    expect(packedCadProofImport("audit.dxf",{LINE:lines.length,TEXT:1},pure)).toBe(false);
    expect(packedCadProofImport("audit.dxf",{LINE:lines.length},{...pure,annotations:[{}]})).toBe(false);
    expect(packedCadProofImport("audit.dxf",{LINE:lines.length},{...pure,meshes:[{}]})).toBe(false);
    expect(packedCadProofImport("audit.dxf",{LINE:lines.length},{...pure,curves:[
      {...lines[0],closed:true},...lines.slice(1),
    ]})).toBe(false);
  });
});

it("keeps the exact snapshot for selection/UI and revokes real geometry, hidden layers and documents separately",()=>{
  const read=createPackedViewportCadLeases(),session={},visible={};
  const first=read(session,lines,visible);
  expect(read(session,lines,visible)).toBe(first);
  const changedLines=[...lines];
  const edit=read(session,changedLines,visible);
  expect([edit.geometryRevision,edit.visibilityRevision]).toEqual([1,0]);
  const off=read(session,changedLines,{});
  expect([off.geometryRevision,off.visibilityRevision]).toEqual([1,1]);
  expect(read(session,changedLines,visible).visibilityRevision).toBe(2);
  expect(read({},changedLines,visible)).not.toBe(first);
});
