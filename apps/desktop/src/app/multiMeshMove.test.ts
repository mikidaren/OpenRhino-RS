import { copiedBlockPatch } from "./blockCopy";
import {it,expect} from "vitest";
import {stageBlockMoves} from "./blockMove";
import type {TriMeshData} from "../types/blueprint";

function setup(){
  const pt=(x:number):[number,number,number]=>[x,0,0];
  const mesh=(id:string,x:number):TriMeshData=>({id,name:"W",layer:"L",color:[1,2,3],
    positions:[pt(x),pt(x+1),[x,1,0]],indices:[0,1,2],edges:[],normals:[[0,0,1],[0,0,1],[0,0,1]]});
  const a=mesh("a",5),b=mesh("b",9),c=mesh("c",7);
  a.positions.push(...c.positions);a.indices.push(3,4,5);a.normals.push(...c.normals);
  return {blocks:[{name:"W",basePoint:pt(1),curves:[],meshes:[mesh("l",1),mesh("m",3),mesh("n",5)]}],
    blockInstances:[{id:"inst",objectIds:["a","b"],blockName:"W",insertion:pt(5),scale:1,angleDeg:0}],meshes:[b,a]};
}
it("moves merged prefix plus appended member once, independent of selection and scene order",()=>{
  const scene=setup(),snapshot=JSON.stringify(scene);
  const r=stageBlockMoves(scene,["b","a"],[3,2,0],new Set());
  if(!r.ok)throw Error(r.error);
  expect(r.moved.get("a")!.positions[3]).toEqual([10,2,0]);
  expect(r.moved.get("b")!.positions[0]).toEqual([12,2,0]);
  expect(r.moved.get("a")!.normals).toEqual(scene.meshes[1]!.normals);
  expect(r.patch.blockInstances![0]).toEqual({...scene.blockInstances[0],insertion:[8,2,0]});
  expect(JSON.stringify(scene)).toBe(snapshot);
});
it("rejects partial, locked or stale members before publishing any draft",()=>{
  const scene=setup();
  const run=(targets:string[],locked:string[]=[])=>stageBlockMoves(scene,targets,[1,0,0],new Set(locked));
  expect(run(["b"]).ok).toBe(false);
  expect(run(["a","b"],["b"]).ok).toBe(false);
  scene.meshes[0]!.positions[0]![0]=0;
  expect(run(["a","b"]).ok).toBe(false);
  expect(scene.blockInstances[0]!.insertion).toEqual([5,0,0]);
});
it("copies one owner, pairing reversed bake order by member ID and retaining original data",()=>{
  const scene=setup(),snapshot=JSON.stringify(scene);
  const r=stageBlockMoves(scene,["a","b"],[2,3,0],new Set());
  if(!r.ok)throw Error(r.error);
  const result=copiedBlockPatch(scene.blockInstances,r,scene.meshes,["b2","a2"],()=>"inst2");
  expect(result.blockInstances).toEqual([...scene.blockInstances,{
    ...scene.blockInstances[0],id:"inst2",insertion:[7,3,0],objectIds:["a2","b2"]}]);
  expect(JSON.stringify(scene)).toBe(snapshot);
});
