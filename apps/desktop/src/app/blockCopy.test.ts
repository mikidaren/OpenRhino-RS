import { it, expect } from "vitest";
import { copiedBlockPatch } from "./blockCopy";
import { stageBlockMoves } from "./blockMove";
import type { TriMeshData } from "../types/blueprint";

it("copies an already rotated and scaled window around a nonzero definition base, with fresh owner aliases",()=>{
  const def:TriMeshData={id:"d",name:"W",layer:"Default",color:[1,2,3],
    positions:[[2,0,0],[3,0,0],[2,1,0]],indices:[0,1,2],edges:[],normals:[[0,0,1],[0,0,1],[0,0,1]]};
  const world:TriMeshData={...def,id:"b",positions:[[5,0,0],[5,2,0],[3,0,0]]};
  const original=[{id:"ib",instanceId:"ib",objectIds:["b"],memberIds:["b"],insertion:[5,0,0] as [number,number,number],angleDeg:90,scale:2,blockName:"W"}];
  const placement=stageBlockMoves({meshes:[world],blocks:[{name:"W",curves:[],meshes:[def],basePoint:[2,0,0]}],blockInstances:original},["b"],[2,3,0],new Set());
  if(!placement.ok)throw Error(placement.error);
  const {blockInstances}=copiedBlockPatch(original,placement,[{id:"free"},world],["free2","new"],()=>"i2");
  expect(blockInstances).toEqual([...original,{id:"i2",instanceId:"i2",objectIds:["new"],memberIds:["new"],insertion:[7,3,0],angleDeg:90,scale:2,blockName:"W"}]);
  expect(original[0]!.insertion).toEqual([5,0,0]);
  expect(placement.moved.get("b")!.positions).toEqual([[7,3,0],[7,5,0],[5,3,0]]);
});
