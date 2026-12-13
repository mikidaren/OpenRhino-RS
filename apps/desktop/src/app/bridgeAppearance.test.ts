import {it,expect} from "vitest";
import {stageNativeSubDEdit} from "./nativeSubDEdit";
import {subdCageToMesh,type SubDCage} from "../core/geometry/subd";
import {defaultArchProps} from "../rhino/arch";
import {serializeOpenRhinoProjectStrict as save} from "../core/projectIO";

function pair(){
  const cages=new Map<string,SubDCage>(["a","b"].map((id,i)=>[id,{
    name:"Glass",layer:"Default",color:[145,150,160],smooth:false,level:2,
    vertices:[[2*i,0,0],[2*i+1,0,0],[2*i+1,1,0],[2*i,1,0]],faces:[[0,1,2,3]],
  }]));
  const meshes=[...cages].map(([id,c])=>({...subdCageToMesh(c,id),opacity:.5,roughness:.2,metalness:.3}));
  const glass={...defaultArchProps(meshes[0]),materialId:"glass" as const,customOpacity:.82};
  const picks=["a","b"].map((meshId,i)=>({meshId,controlComponent:{kind:"edge" as const,vertices:(i?[3,0]:[1,2]) as [number,number]}}));
  return {meshes,cages,glass,picks};
}

it("same names and PBR cannot mask a conflicting architectural glass override at Bridge",async()=>{
  const {meshes,cages,glass,picks}=pair();
  const archPropsMap={a:glass,b:{...glass,customOpacity:.24}};
  const before=structuredClone({meshes,cages,archPropsMap});
  const run=(props:typeof archPropsMap)=>stageNativeSubDEdit("Bridge",{Join:"Yes"},picks,cages,meshes,"m",props);
  const outcome=await run(archPropsMap);
  if(outcome.ok){
    // Mirror App's touched-cage merge and inspect formal serialization, not just the edit status.
    const next=meshes.flatMap(m=>outcome.nextCages.has(m.id)?[{...m,...subdCageToMesh(outcome.nextCages.get(m.id)!,m.id)}]:[]);
    const file=JSON.parse(save({meshes:next,archPropsMap,subdCages:[...outcome.nextCages].map(([meshId,cage])=>({meshId,cage}))}));
    throw Error("Lost second opacity after Bridge: "+JSON.stringify(file.archPropsMap));
  }
  const separate=await stageNativeSubDEdit("Bridge",{Join:"No"},picks,cages,meshes,"m",archPropsMap);
  expect(separate.ok && separate.created && separate.nextCages).toEqual(cages);
  expect(outcome.message).toMatch(/material/i);
  expect({meshes,cages,archPropsMap}).toEqual(before);
  expect((await run({a:glass,b:{...glass}})).ok).toBe(true);
});
