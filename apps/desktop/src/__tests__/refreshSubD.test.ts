import {it,expect} from "vitest";
import {createSubDPlaneCage,subdCageToMesh} from "../core/geometry/subd";
import {refreshSubD} from "../app/rhino/refreshSubD";
import {resolveCommandInput} from "../rhino/commands";
import {captureCadSelection} from "../app/captureCadSelection";
function fixture(){
  const cage=createSubDPlaneCage(2,2,2,2);
  const m={...subdCageToMesh(cage,"target"),name:"Custom",layer:"Skin",opacity:0.2,metalness:0.4,roughness:0.8};
  const other=subdCageToMesh({...cage,smooth:false},"wall");
  const scene=[m,other];
  return {cage,m,scene};
}
it("refreshes only selected geometry; leaves controls, owner metadata and wall intact",()=>{
  expect(resolveCommandInput("RefreshSubD")?.spec.name).toBe("RefreshSubD");
  for(const smooth of [false,true]){
    const {cage,m,scene}=fixture();
    cage.smooth=smooth;
    cage.vertices[4][2]+=1;
    const before=structuredClone({cage,scene});
    const out=refreshSubD(scene,[],["target"],()=>cage);
    const {positions,indices,normals,edges}=subdCageToMesh(cage,m.id);
    expect(out[0]).toEqual({...m,positions,indices,normals,edges});
    expect(out[1]).toBe(scene[1]);
    expect({cage,scene}).toEqual(before);
  }
});
it("fails atomically on graph collisions, baked copies, duplicate or missing IDs and locks",()=>{
  const {cage,m,scene}=fixture();
  const before=structuredClone(scene);
  expect(()=>refreshSubD(scene,[m],[m.id],()=>cage)).toThrow();
  expect(()=>refreshSubD([...scene,m],[],[m.id],()=>cage)).toThrow();
  expect(()=>refreshSubD([{...m,bakeSource:{} as never}],[],[m.id],()=>cage)).toThrow();
  expect(()=>refreshSubD(scene,[],["missing"],()=>cage)).toThrow();
  expect(()=>refreshSubD(scene,[],[m.id,"wall"],id=>id===m.id?cage:undefined)).toThrow();
  expect(scene).toEqual(before);
});
it("invalidates a pending selection on file change despite repeated IDs",()=>{
  const {scene}=fixture();
  const s={source:scene,meshIds:["target"],curveIds:[],layer:"Skin",units:"m"};
  const current=captureCadSelection(()=>s);
  expect(current()).toBe(true);
  s.source=[...scene];
  expect(current()).toBe(false);
});
