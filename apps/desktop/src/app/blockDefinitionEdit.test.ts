import {deserializeTomo3DProject,serializeTomo3DProjectStrict} from "../core/projectIO";
import {restoreBlockLinks} from "./blockTransaction";
import {expect,it} from "vitest";
import type {CurveData} from "../types/blueprint";
import {stageBlockDefinitionEdit} from "./blockDefinitionEdit";

const line=(id:string,x:number,y:number):CurveData=>({
  id,kind:"Line",closed:false,name:id,layer:"Default",points:[{x,y,z:0},{x:x+1,y,z:0}],
});
function fixture() {
  const a = line("a",20,4), b = line("b",20,6), c=line("c",-6,30), d=line("d",-9,30);
  return {sceneMeshes:[],sceneCurves:[a,b,c,d],blocks:[{
    name:"Door",basePoint:[1,2,0] as [number,number,number],meshes:[],curves:[line("def-a",3,2),line("def-b",4,2)],
  }],blockInstances:[
    {id:"source",blockName:"Door",insertion:[20,0,0] as [number,number,number],scale:2,angleDeg:90,objectIds:["a","b"]},
    {id:"sibling",blockName:"Door",insertion:[0,30,0] as [number,number,number],scale:3,angleDeg:180,objectIds:["c","d"]},
  ]};
}
it("edits only the corresponding definition slot through each placement, not the entire sibling",()=>{
  const scene=fixture(),changed=line("a",20,8);
  const result=stageBlockDefinitionEdit(scene,"source",{sceneMeshes:[],sceneCurves:[changed,...scene.sceneCurves.slice(1)]});
  expect(result?.patch.blocks[0]?.curves[0]?.points[0].x).toBeCloseTo(5);
  expect(result?.patch.sceneCurves[2]?.points[0].x).toBeCloseTo(-12);
  expect(result?.patch.sceneCurves[2]?.points[0].y).toBeCloseTo(30);
  expect(result?.patch.sceneCurves[3]).toBe(scene.sceneCurves[3]);
  expect(scene.sceneCurves[2].points[0].x).toBe(-6);
});
it("removes corresponding slots atomically and refuses locked siblings or ambiguous links",()=>{
  const scene=fixture(), geometry={sceneMeshes:[],sceneCurves:scene.sceneCurves.slice(1)};
  const result=stageBlockDefinitionEdit(scene,"source",geometry);
  expect(result?.patch.sceneCurves.map(c=>c.id)).toEqual(["b","d"]);
  expect(result?.patch.blockInstances.map(i=>i.objectIds)).toEqual([["b"],["d"]]);
  expect(result?.patch.blocks[0]?.curves).toHaveLength(1);
  expect(stageBlockDefinitionEdit(scene,"source",geometry,new Set(["c"]))).toBeNull();
  expect(stageBlockDefinitionEdit(scene,"source",{sceneMeshes:[],sceneCurves:scene.sceneCurves.slice(2)})).toBeNull();
});

it("keeps imported member aliases synchronized through linked deletion, strict Save and a second Open",()=>{
  const scene=fixture();
  const roundTrip=deserializeTomo3DProject(serializeTomo3DProjectStrict({
    meshes:scene.sceneMeshes,curves:scene.sceneCurves,blocks:scene.blocks,blockInstances:scene.blockInstances,
  }));
  if(!roundTrip.ok) throw Error(roundTrip.error);
  const project=roundTrip.project,instances=project.blockInstances!;
  expect(instances[0]?.memberIds).toEqual(["a","b"]);
  const stage=stageBlockDefinitionEdit({sceneMeshes:project.meshes,sceneCurves:project.curves,
    blocks:project.blocks!,blockInstances:instances},"source",{sceneMeshes:[],sceneCurves:project.curves.slice(1)});
  if(!stage) throw Error("loaded BlockEdit removal refused");
  expect(restoreBlockLinks(stage.patch).ok).toBe(true);
  const saved=deserializeTomo3DProject(serializeTomo3DProjectStrict({
    meshes:stage.patch.sceneMeshes,curves:stage.patch.sceneCurves,blocks:stage.patch.blocks,blockInstances:stage.patch.blockInstances,
  }));
  expect(saved.ok && saved.project.blockInstances?.map(i=>i.memberIds)).toEqual([["b"],["d"]]);
});
