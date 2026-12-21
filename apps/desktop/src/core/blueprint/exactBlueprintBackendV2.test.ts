import {expect,it,vi} from "vitest";
import type {BlueprintGraph} from "../../types/blueprint";
import {createExactBlueprintEvaluatorV2} from "./exactBlueprintBackendV2";

const graph:BlueprintGraph={
  version:"1",name:"Rust previews",description:"",
  nodes:[{id:"slider",kind:"input.float_slider",position:[0,0],params:{value:{kind:"Float",value:2}}},
    {id:"box",kind:"solid.box",position:[100,0],params:{}}],
  wires:[{id:"width",from_node:"slider",from_pin:"value",to_node:"box",to_pin:"width"}],
};

it("correlates Rust previews by the declared output pin and converts only display placement",async()=>{
  const catalog=vi.fn(async()=>JSON.stringify({"solid.box":["geometry"]}));
  const evaluate=vi.fn(async (input:string)=>{
    const q=JSON.parse(input);expect(q.graph).toEqual(graph);
    expect(q.outputs).toEqual([{node:"box",port:"geometry",body:"blueprint-preview:1"}]);
    const x_axis={x:1,y:0,z:0},y_axis={x:0,y:1,z:0},normal={x:0,y:0,z:1};
    return JSON.stringify({ok:true,views:[{entityId:q.outputs[0].body,display:{
      kind:"body",status:"ready",positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],
      indices:[0,1,2],edges:[],triangleFaceIds:["face"],edgeSegmentIds:[],
      placement:{origin:{x:2,y:3,z:4},x_axis,y_axis,normal},
    }}]});
  });
  const preview=createExactBlueprintEvaluatorV2({catalog,evaluate});
  const result=await preview(graph);
  expect(result.diagnostics).toEqual([]);
  expect(result.meshes[0].positions).toEqual([[2,3,4],[3,3,4],[2,4,4]]);
  expect(result.exactBlueprint).toEqual({complete:true,pins:[{node:"box",port:"geometry",status:"ready"}],
    visuals:[{entityId:result.meshes[0].id,node:"box",port:"geometry"}]});
  expect(result.meshes[0].bakeSource).toBeUndefined();
  await preview(graph);expect(catalog).toHaveBeenCalledTimes(1);
});

it("reports Rust refusal with no mesh or exact bake receipt",async()=>{
  const preview=createExactBlueprintEvaluatorV2({catalog:async()=>JSON.stringify({"solid.box":["geometry"]}),
    evaluate:async()=>JSON.stringify({ok:false,error:{code:"unsupported",message:"Not certified"}})});
  expect(await preview(graph)).toMatchObject({meshes:[],curves:[],diagnostics:[{severity:"error",message:"Not certified"}],
    exactBlueprint:{complete:false,pins:[]}});
});
