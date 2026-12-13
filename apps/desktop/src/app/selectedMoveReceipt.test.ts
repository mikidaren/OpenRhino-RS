import {expect,it} from "vitest";
import {prepareSelectedMove,parseSelectedTranslation} from "./selectedMoveReceipt";
import type {BlockScene} from "./blockTransaction";
import type {TriMeshData} from "../types/blueprint";
function windowScene():BlockScene {
  const mesh=(id:string,x:number):TriMeshData=>({
    id,name:"same",layer:"Default",color:[255,255,255],normals:[[0,0,1],[0,0,1],[0,0,1]],
    positions:[[x,0,0],[x+2,0,0],[x,2,0]],indices:[0,1,2],edges:[[x,0,0],[x+2,0,0]],
  });
  return {
    sceneMeshes:[mesh("a",3),mesh("b",6),mesh("c",9)],sceneCurves:[],
    blocks:[{name:"W",basePoint:[1,0,0],meshes:[mesh("local",1)],curves:[]}],
    blockInstances:["a","b","c"].map((id,i)=>({
      id:"i"+id,blockName:"W",insertion:[(i+1)*3,0,0],scale:1,angleDeg:0,objectIds:[id],
    })),
  };
}
const prompt="将选中对象沿 X 轴移动 5 米";
function context(){
  return {session:{},revision:9,scene:windowScene(),meshIds:["b"],curveIds:[] as string[],
    unavailable:new Set(["a","c"]),historyLinks:new Map<string,string>()};
}
it("parses only complete single translations",()=>{
  expect(parseSelectedTranslation(prompt)).toEqual([5,0,0]);
  expect(parseSelectedTranslation("Move the selected block by -25 mm along Y")).toEqual([0,-.025,0]);
  expect(parseSelectedTranslation("所选图块沿Z轴平移30厘米")).toEqual([0,0,.3]);
  for(const input of ["移动中间块",prompt+"再删除",prompt+";Undo",prompt.replace("5 米","5"),prompt.replace("5","0")]){
    expect(parseSelectedTranslation(input)).toBeNull();
  }
});
it("commits exactly once on middle ID; equal names, unavailable siblings, and authored normals stay intact",()=>{
  const state=context(),before=structuredClone(state.scene);
  const draft=prepareSelectedMove(prompt,()=>state,patch=>Object.assign(state.scene,patch));
  expect(draft?.run()).toBe(true);expect(draft?.run()).toBe(false);
  expect(state.scene.blockInstances[1]!.insertion).toEqual([11,0,0]);
  expect(state.scene.sceneMeshes[1]!.positions[0]).toEqual([11,0,0]);
  expect(state.scene.sceneMeshes[1]!.normals).toEqual(before.sceneMeshes[1]!.normals);
  for(const i of [0,2])expect(state.scene.sceneMeshes[i]).toEqual(before.sceneMeshes[i]);
});
it.each(["change","session","lock","revision","history","cancel","curve"])("rejects stale %s",kind=>{
  const state=context(),draft=prepareSelectedMove(prompt,()=>state,()=>{throw Error("published");});
  if(kind==="change"){state.unavailable.clear();state.meshIds=["a"];}
  if(kind==="session")state.session={};
  if(kind==="lock")state.unavailable.add("b");
  if(kind==="revision")state.revision++;
  if(kind==="history")state.historyLinks.set("c","b");
  if(kind==="cancel")draft?.cancel();
  if(kind==="curve")state.curveIds=["x"];
  expect(draft?.run()).toBe(false);
});

it("disambiguates same-name blocks using the insertion, without exposing IDs",()=>{
  const state=context();
  const receipt=prepareSelectedMove(prompt,()=>state,()=>{throw Error("published")});
  expect(receipt?.preview).toBe("X 5 m · (6 m, 0 m, 0 m) → (11 m, 0 m, 0 m)");
  expect(prepareSelectedMove("Move selected block 2 ft along X",()=>state,()=>{})).toBeNull();
});
