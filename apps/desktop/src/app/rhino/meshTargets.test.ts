import {it,expect} from "vitest";
import {makeBox} from "../../core/geometry/meshBuilders";
import {captureMeshTargets, type MeshTargetScope} from "./meshTargets";

function scene():MeshTargetScope {
  return {session:{},revision:7,mixed:false,selectedMeshIds:["B"],
    sceneMeshes:["A","B","C"].map((id,x)=>({...makeBox(1,1,1,{x,y:0,z:0}),name:"same",id})),
    instances:[{objectIds:["A"]}],groups:[],history:new Map(),blocked:new Set(),layers:[],previews:[]};
}
it("captures one or multiple document targets without choosing for the caller",()=>{
  const s=scene();
  const request=captureMeshTargets(s)!;
  expect(request.picked).toEqual([s.sceneMeshes[1]]);
  expect(request.matches({...s,selectedMeshIds:["B"]})).toBe(true);
  expect(captureMeshTargets({...s,selectedMeshIds:["C","B"]})?.picked.map(m=>m.id)).toEqual(["B","C"]);
  expect(captureMeshTargets({...s,selectedMeshIds:["B","A"]})).toBeNull();
});
it("a single explicit target cannot be swapped, rebound or protected during lazy load",()=>{
  const s=scene(), request=captureMeshTargets(s)!;
  const b=s.sceneMeshes[1]!;
  for(const change of [
    {session:{}},{revision:8},{sceneMeshes:s.sceneMeshes.slice()},{selectedMeshIds:["C"]},
    {blocked:new Set(["B"])},{instances:[{objectIds:["B"]}]},{groups:[{ids:["B"]}]},
    {history:new Map([["C","B"]])},{history:new Map([["B","C"]])},{mixed:true},{previews:[b]},
    {layers:[{name:b.layer,color:[0,0,0] as [number,number,number],layerLocked:{meshIds:[],curveIds:[]}}]},
  ]) expect(request.matches({...s,...change})).toBe(false);
  s.sceneMeshes[1]={...b};
  expect(request.matches(s)).toBe(false);
});
