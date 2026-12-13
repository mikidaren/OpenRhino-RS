import {it,expect} from "vitest";
import {stageBlockAppearance as stage} from "./blockAppearance";
import {stageSeparateInsert} from "./memberInsert";
import {serializeOpenRhinoProjectStrict,deserializeOpenRhinoProject} from "../core/projectIO";
import type {TriMeshData} from "../types/blueprint";

const target = {scope:"all-matching-slot-members",editInstanceId:"iB",selectedMemberId:"B0",definitionMeshId:"d0",expectedMaterialId:"aluminum"} as const;
const finish = {color:[159,201,218] as [number,number,number],roughness:0.08,opacity:0.38,metalness:0.12};
type Scene = Parameters<typeof stage>[0];
function fixture():Scene {
  const def = [0,4].map((x,i):TriMeshData=>({id:"d"+i,name:"panel",layer:"Default",positions:[[x,0,0],[x+1,0,0],[x,1,0]],
    normals:[],edges:[],indices:[0,1,2],color:[100,150,200],opacity:1,metalness:0.6,roughness:0.3}));
  const s:Scene={blocks:[{name:"pair",basePoint:[0,0,0],meshes:def,curves:[]}],blockInstances:[],meshes:[],archPropsMap:{}};
  for(const [j,name] of ["A","B","C"].entries()){
    const ids=[name+"0",name+"1"];
    s.blockInstances.push({id:"i"+name,blockName:"pair",insertion:[j*10,0,0],angleDeg:90,scale:2,objectIds:ids,memberIds:[...ids]});
    def.forEach((m,i)=>{
      const id=ids[i]!;
      s.meshes.push({...m,id,positions:m.positions.map(([x,y])=>[j*10-2*y,2*x,0])});
      s.archPropsMap[id]={category:"Roof",mark:id,comments:"keep",level:"L3",materialId:"aluminum",baseOffset:0,topOffset:0};
    });
  }
  return s;
}
it("retains placement, marks and geometry; separate insert takes reopened RGB/PBR",()=>{
  const s=fixture(), before=JSON.stringify(s);
  const out=stage(s,target,"glass",new Set());
  if(!out.ok) throw Error(out.error);
  expect(JSON.stringify(s)).toBe(before);
  expect(out.affected).toEqual(["A0","B0","C0"]);
  out.patch.meshes.forEach((m,i)=>{
    if(i%2) expect(m).toBe(s.meshes[i]);
    else expect(m).toEqual({...s.meshes[i],...finish});
  });
  const reopened=deserializeOpenRhinoProject(serializeOpenRhinoProjectStrict({...s,...out.patch}));
  if(!reopened.ok) throw Error(reopened.error);
  for (const [id,props] of Object.entries(s.archPropsMap))
    expect(reopened.project.archPropsMap?.[id]).toEqual(id.endsWith("0") ? {...props,materialId:"glass"} : props);
  expect(reopened.project.archPropsMap?.D0).toBeUndefined();
  expect(reopened.project.blockInstances?.map(o=>o.insertion)).toEqual(s.blockInstances.map(o=>o.insertion));
  const def=reopened.project.blocks![0]!;
  const insert=stageSeparateInsert(def,def.meshes,{id:"iD",blockName:"pair",insertion:[0,0,0],scale:1,angleDeg:0,objectIds:["D0","D1"]},new Set(),"Default");
  if(!insert.ok) throw Error(insert.error);
  expect(insert.meshes[0]).toMatchObject(finish);
  expect(insert.meshes[1]?.color).toEqual([100,150,200]);
});
it("rejects the whole action for uncertain ownership, presentation or identity",()=>{
  for(const alter of [
    (s:Scene)=>s.blockInstances[2]!.objectIds.pop(),
    (s:Scene)=>s.blockInstances[2]!.memberIds!.reverse(),
    (s:Scene)=>s.meshes[4]!.opacity=0.2,
    (s:Scene)=>delete s.meshes[4]!.roughness,
    (s:Scene)=>s.archPropsMap.C0!.materialId="glass",
    (s:Scene)=>s.archPropsMap.C0!.customOpacity=1,
    (s:Scene)=>delete s.archPropsMap.C0,
    (s:Scene)=>s.meshes[4]!.positions[0]![0]+=1,
  ]){
    const s=fixture();alter(s);const before=JSON.stringify(s);
    expect(stage(s,target,"glass",new Set()).ok).toBe(false);
    expect(JSON.stringify(s)).toBe(before);
  }
  for(const locked of ["C0","A1","iB"]) expect(stage(fixture(),target,"glass",new Set([locked])).ok).toBe(false);
});
