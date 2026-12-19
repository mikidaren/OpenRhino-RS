import { expect, it, vi } from "vitest";
import { createExactBlueprintEvaluatorV2 } from "../core/blueprint/exactBlueprintBackendV2";
import { prepareExactBlueprintBakeV2, resolveExactBlueprintBakeTargetV2 } from "../core/blueprint/exactBlueprintBakeV2";
import { exactBlueprintPreviewRequestV2 } from "../core/blueprint/exactBlueprintPreviewV2";
import { deserializeTomo3DProject, serializeTomo3DProjectStrict } from "../core/projectIO";
import type { BlueprintGraph, NodeInstance, Wire } from "../types/blueprint";

function node(id:string,kind:string):NodeInstance { return {id,kind,position:[0,0],params:{}}; }
const wire=(from_node:string,from_pin:string,to_node:string):Wire=>
  ({id:from_node+to_node,from_node,from_pin,to_node,to_pin:"geometry"});
const catalogue=async()=>JSON.stringify({"solid.box":["geometry"]});
const lease={documentId:"authored-document",revision:1};
function reopen(graph:BlueprintGraph) {
  const restored=deserializeTomo3DProject(serializeTomo3DProjectStrict({name:graph.name,blueprint:graph}));
  if(!restored.ok)throw Error("Blueprint legacy fixture did not reopen");
  return restored.project.blueprint;
}

for(const routed of [false,true]) it("replays list + line without manufacturing an exact bake receipt (explicit output "+routed+")",async()=>{
  const a=node("A","list.array_2d");
  a.params={count_x:{kind:"Int",value:2},count_y:{kind:"Int",value:1},merge:{kind:"Bool",value:false}};
  const fixture:BlueprintGraph={version:"1",name:"scope",description:"",
    nodes:[{...node("base","solid.box"),preview:false},a,node("B","curve.line")],
    wires:[wire("base","geometry","A")]};
  if(routed){fixture.nodes.push(node("out","output.viewport"));fixture.wires.push(wire("A","list","out"));}
  const before=reopen(fixture);
  expect(before).toEqual(fixture);
  const transport=vi.fn(async()=>{throw Error("Unexpected Rust dispatch without eligible outputs");});
  const evaluate=createExactBlueprintEvaluatorV2({catalog:catalogue,evaluate:transport});
  const mint=vi.fn(()=>"new-body");
  for(const [i,graph] of [before,{...before,wires:before.wires.slice(1)}].entries()){
    const result=await evaluate(graph);
    expect(result).toMatchObject({meshes:[],curves:[],exactBlueprint:{complete:false,pins:[]}});
    expect(result.diagnostics[0]?.message).toMatch(/No visible exact Blueprint body outputs/);
    const receipt={...result.exactBlueprint!,graph,evaluationRevision:i+1};
    expect(resolveExactBlueprintBakeTargetV2(graph,receipt.pins,"A")).toBeUndefined();
    if(routed)expect(resolveExactBlueprintBakeTargetV2(graph,receipt.pins,"out")).toBeUndefined();
    expect(prepareExactBlueprintBakeV2(receipt,receipt,{kind:"all"},lease,mint))
      .toEqual({kind:"rejected",reason:"unavailable"});
  }
  expect(mint).not.toHaveBeenCalled();
  expect(transport).not.toHaveBeenCalled();
});

it("the product planners select a declared body output, not the sink ID or a preview buffer",()=>{
  const graph=reopen({version:"1",name:"declared output",description:"",
    nodes:[node("box","solid.box"),node("out","output.viewport")],wires:[wire("box","geometry","out")]});
  const request=exactBlueprintPreviewRequestV2(graph,k=>k==="solid.box"?["geometry"]:[],.001,k=>k==="output.viewport");
  expect(request.ok).toBe(true);
  if(!request.ok)throw Error("Exact pin planning failed");
  // Contract fixture for a displayed successful pin, not an assertion that
  // the JS planner evaluated geometry. Production WASM exercises that separately.
  const pins=request.value.outputs.map(({node,port})=>({node,port,status:"ready" as const}));
  const target=resolveExactBlueprintBakeTargetV2(graph,pins,"out");
  expect(target).toEqual({kind:"pin",node:"box",port:"geometry"});
  if(!target)throw Error("Viewport output no longer resolves its authored source");
  const receipt={graph,pins,complete:true,evaluationRevision:2};
  expect(prepareExactBlueprintBakeV2(receipt,receipt,target,lease,()=>"committed"))
    .toEqual({kind:"ready",lease,request:{graph,outputs:[{node:"box",port:"geometry",body:"committed"}]}});
  expect(prepareExactBlueprintBakeV2(receipt,{...receipt,evaluationRevision:3},target,lease,()=>"never"))
    .toEqual({kind:"rejected",reason:"stale"});
});
