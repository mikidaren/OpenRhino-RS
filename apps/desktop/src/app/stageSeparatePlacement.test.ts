import {beginBlockBatch} from "./blockBatch";
import {it,expect} from "vitest";
import {stageSeparatePlacement} from "./stageSeparatePlacement";
import type {GumballTransformDelta,TriMeshData} from "../types/blueprint";

const rotate:GumballTransformDelta={mode:"rotate",pivot:[3,1,0],rotateDeg:[0,0,90],scale:[1,1,1],translate:[0,0,0]};
function setup(){
  const pt=(x:number):[number,number,number]=>[x,0,0];
  const mesh=(id:string,x:number):TriMeshData=>({id,name:id,layer:"A::Glass",color:[1,2,3],
    positions:[pt(x),pt(x+1),[x,1,0]],indices:[0,1,2],edges:[pt(x),pt(x+1)],normals:[[1,0,0],[1,0,0],[1,0,0]]});
  return {blocks:[{name:"W",basePoint:pt(1),curves:[],meshes:[mesh("l",1),mesh("m",3)]}],
    blockInstances:[{id:"inst",instanceId:"inst",objectIds:["a","b"],memberIds:["a","b"],blockName:"W",insertion:pt(5),scale:1,angleDeg:0}],
    meshes:[mesh("b",7),mesh("free",10),mesh("a",5)]};
}
it("rotates then scales both slots exactly once with original normals, IDs and layer",()=>{
  const scene=setup(), original=structuredClone(scene);
  const a=stageSeparatePlacement(scene,["b","a"],rotate,new Set());
  if(!a.ok) throw Error(a.error);
  const b=stageSeparatePlacement(a.next,["a","b"],{...rotate,mode:"scale",rotateDeg:[0,0,0],scale:[2,2,2]},new Set());
  if(!b.ok) throw Error(b.error);
  expect(scene).toEqual(original);
  expect(b.next.meshes[1]).toBe(scene.meshes[1]);
  const owner=b.next.blockInstances[0]!;
  expect(owner).toEqual({...scene.blockInstances[0],scale:2,angleDeg:90,insertion:[expect.closeTo(5),expect.closeTo(5),0]});
  for(const i of [0,2]){
    const m=b.next.meshes[i]!;
    expect(m.layer).toBe("A::Glass");
    expect(m.id).toBe(scene.meshes[i]!.id);
    expect(m.positions[0]).toEqual([expect.closeTo(5),expect.closeTo(i===0?9:5),0]);
    expect(m.normals[0]).toEqual([expect.closeTo(0),expect.closeTo(1),0]);
    expect(m.edges[0]).toEqual(m.positions[0]);
  }
});
it("refuses partial, mixed, locked, unsupported and stale stages without collateral changes",()=>{
  const scene=setup(), saved=structuredClone(scene);
  for(const ids of [["a"],["a","b","free"],["a","a"]]) expect(stageSeparatePlacement(scene,ids,rotate,new Set()).ok).toBe(false);
  for(const d of [{copy:true},{scale:[1,2,1]},{rotateDeg:[0,45,0]}])
    expect(stageSeparatePlacement(scene,["a","b"],{...rotate,...d} as GumballTransformDelta,new Set()).ok).toBe(false);
  expect(stageSeparatePlacement(scene,["a","b"],rotate,new Set(["b"])).ok).toBe(false);
  expect(scene).toEqual(saved);
  scene.meshes[0]!.positions[0]![0]+=0.01;
  expect(stageSeparatePlacement(scene,["a","b"],rotate,new Set()).ok).toBe(false);
});

it("publishes both slots together once and rejects partial or mixed membership",()=>{
  const {meshes,blocks,blockInstances}=setup();
  const ctx={session:{},revision:1,scene:{sceneMeshes:meshes,blocks,blockInstances,sceneCurves:[]},unavailable:new Set<string>()};
  let sent=0;
  const start=(ids:string[])=>beginBlockBatch(ids,ctx,()=>({...ctx,ids}),patch=>{
    sent++;
    expect(patch.sceneMeshes[1]).toBe(meshes[1]);
    expect(patch.blockInstances[0]!.angleDeg).toBe(90);
  },()=>{});
  expect(start(["a"])(rotate)).toBe(false);
  expect(start(["a","free"])(rotate)).toBe(false);
  expect(start(["a","b"])({...rotate,copy:true})).toBeUndefined();
  const finish=start(["b","a"]);
  expect(finish(rotate)).toBe(true);
  expect(finish(rotate)).toBe(false);
  expect(sent).toBe(1);
});
