import { it, expect } from "vitest";
import { stageBlockMoves } from "./blockMove";
import type { TriMeshData } from "../types/blueprint";

function scene() {
  function mesh(id:string,x:number):TriMeshData {
    return {id,name:"W",layer:"Default",color:[150,150,150],
      positions:[[x,0,0],[x+1,0,0],[x,1,0]],indices:[0,1,2],edges:[[x,0,0],[x+1,0,0]],
      normals:[[0,0,1],[0,0,1],[0,0,1]]};
  }
  const point=(x:number):[number,number,number]=>[x,0,0];
  return {blocks:[{name:"W",meshes:[mesh("source",2)],curves:[],basePoint:point(2)}],
    blockInstances:["a","b","c"].map((id,i)=>({id:"i"+id,objectIds:[id],insertion:point(i*5),angleDeg:0,scale:1,blockName:"W"})),
    meshes:[mesh("a",0),mesh("b",5),mesh("c",10)]};
}
it("stages selected whole windows once without touching the definition, siblings or free geometry",()=>{
  const before=scene(), original=JSON.stringify(before);
  const moved=stageBlockMoves(before,["b","b","free","c"],[2,3,0],new Set());
  if(!moved.ok)throw Error(moved.error);
  expect(moved.patch.blockInstances?.map(b=>b.insertion)).toEqual([[0,0,0],[7,3,0],[12,3,0]]);
  expect(moved.moved.get("b")?.positions[0]).toEqual([7,3,0]);
  expect([...moved.moved.keys()]).toEqual(["b","c"]);
  expect(JSON.stringify(before)).toBe(original);
});
it("refuses stale placement or unavailable input before committing any member",()=>{
  const before=scene();
  expect(stageBlockMoves(before,["a","b"],[2,3,0],new Set(["b"])).ok).toBe(false);
  before.meshes[1]!.positions[0]![1]=99;
  const original=JSON.stringify(before);
  expect(stageBlockMoves(before,["a","b"],[2,3,0],new Set()).ok).toBe(false);
  expect(JSON.stringify(before)).toBe(original);
});
