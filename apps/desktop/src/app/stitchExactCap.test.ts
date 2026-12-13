import {it,expect} from "vitest";
import {createSubDCylinderCage,subdCageToMesh} from "../core/geometry/subd";
import {serializeOpenRhinoProjectStrict,deserializeOpenRhinoProject} from "../core/projectIO";
import {hasClosedSubDCage} from "./subDClosure";
import {stitchExactCap} from "./stitchExactCap";
import {resolveCommandInput} from "../rhino/commands";

const raw=resolveCommandInput("Stitch Mode=ExactLoop SeamA=8:9 SeamB=0:1")!.rawArgs;
function fixture(smooth:boolean){
  const original=createSubDCylinderCage(2,5,4);
  original.smooth=smooth;
  const base={...original,name:"Shell",faces:original.faces.slice(0,-1)};
  const lid={...original,name:"Lid",vertices:original.vertices.slice(-4),faces:[[0,1,2,3]]};
  const side=(cage:typeof original)=>({cage,mesh:{...subdCageToMesh(cage,cage.name),roughness:0.34}});
  return {a:side(base),b:side(lid),original};
}
for (const smooth of [true,false]) it("restores the original cap topology and remains editable through save ("+smooth+")",()=>{
  const {a,b,original}=fixture(smooth);
  const before=structuredClone([a,b]);
  const {cage,mesh}=stitchExactCap(raw,a,b);
  expect(hasClosedSubDCage(cage)).toBe(true);
  expect(cage.faces).toEqual(original.faces);
  expect(cage.vertices).toEqual(original.vertices);
  expect(mesh.roughness).toBe(0.34);
  expect(mesh.positions).toEqual(subdCageToMesh(original,"Original").positions);
  const result=deserializeOpenRhinoProject(serializeOpenRhinoProjectStrict({meshes:[mesh],subdCages:[{meshId:mesh.id,cage}]}));
  if(!result.ok) throw Error(result.error);
  expect(result.project.subdCages).toEqual([{meshId:mesh.id,cage}]);
  expect([a,b]).toEqual(before);
});
it("never changes anchors or consumes a stale source",()=>{
  const {a,b}=fixture(true);
  expect(()=>stitchExactCap(raw.replace("0:1","1:2"),a,b)).toThrow(/seam/);
  expect(()=>stitchExactCap(raw+" Location=Average",a,b)).toThrow(/Use Stitch/);
  b.mesh.positions[0]![0]+=0.01;
  expect(()=>stitchExactCap(raw,a,b)).toThrow(/Stale/);
});
