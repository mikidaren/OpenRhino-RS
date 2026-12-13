import {it,expect,vi} from "vitest";
import {makeBox} from "../../core/geometry/meshBuilders";
import {joinMeshes} from "./joinMeshes";

type Live=ReturnType<Parameters<typeof joinMeshes>[0]>;
function fixture():Live {
  const sceneMeshes=["A","B","C"].map((id,x)=>({...makeBox(2,2,2,{x,y:0,z:0}),id,name:"Box"}));
  return {session:{},revision:1,sceneMeshes,selectedMeshIds:["A","B"],groups:[],instances:[],
    history:new Map(),layers:[],activeLayer:"Default",mixed:false,blocked:new Set(),previews:[],archPropsMap:{}};
}
it("fails the whole selection before any union for protected sources or partial resolution",async()=>{
  const s=fixture();
  for(const change of [
    {instances:[{objectIds:["A","B"]}]},{instances:[{objectIds:["A","C"]}]},
    {history:new Map([["A","C"]])},{history:new Map([["C","B"]])},{groups:[{ids:["B"]}]},
    {blocked:new Set(["B"]),selectedMeshIds:["A","B","C"]},{mixed:true},{previews:[s.sceneMeshes[0]!]},
    {selectedMeshIds:[]},{selectedMeshIds:["A","B","X"]},{selectedMeshIds:["A","A"]},
    {layers:[{name:s.sceneMeshes[0]!.layer,color:[0,0,0] as [number,number,number],layerHidden:{meshIds:[],curveIds:[]}}]},
  ]){
    const publish=vi.fn(),union=vi.fn();
    expect((await joinMeshes(()=>({...s,...change}),union,()=>"new",publish)).status).toBe("protected");
    expect(union).not.toHaveBeenCalled();expect(publish).not.toHaveBeenCalled();
  }
});
it("refuses stale async results and solver failures without a commit",async()=>{
  for(const changed of [{session:{}},{revision:2},{selectedMeshIds:["A","C"]},{blocked:new Set(["A"])},
      {instances:[{objectIds:["B"]}]},{history:new Map([["C","A"]])}]){
    let s=fixture();const publish=vi.fn();
    const draft=await joinMeshes(()=>s,async a=>{s={...s,...changed};return a},()=>"new",publish);
    expect(draft.status).toBe("stale");expect(publish).not.toHaveBeenCalled();
  }
  const publish=vi.fn(),s=fixture();
  await expect(joinMeshes(()=>s,async()=>{throw Error("empty")},()=>"new",publish)).rejects.toThrow("empty");
  expect(publish).not.toHaveBeenCalled();
});
it("preserves unrelated owners, resolves by stable ID, publishes once, never mutates solver inputs",async()=>{
  const s=fixture(),publish=vi.fn();
  s.instances=[{objectIds:["C"]}];
  const result=await joinMeshes(()=>s,async a=>a,()=>"new",publish);
  expect(result.status).toBe("ok");expect(publish).toHaveBeenCalledTimes(1);
  const patch=publish.mock.calls[0]![0];
  expect(patch.sceneMeshes[0]).toBe(s.sceneMeshes[2]);
  expect(patch.selectedMeshIds).toEqual(["new"]);
  expect(s.sceneMeshes.map(m=>m.id)).toEqual(["A","B","C"]);
});
