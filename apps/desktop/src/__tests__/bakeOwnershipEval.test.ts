import { expect, it, vi } from "vitest";
import { createExactBlueprintEvaluatorV2 } from "../core/blueprint/exactBlueprintBackendV2";
import { prepareExactBlueprintBakeV2, resolveExactBlueprintBakeTargetV2 } from "../core/blueprint/exactBlueprintBakeV2";
import { exactBlueprintPreviewRequestV2 } from "../core/blueprint/exactBlueprintPreviewV2";
import { deserializeTomo3DProject, serializeTomo3DProjectStrict } from "../core/projectIO";
import type { BlueprintGraph, NodeInstance, Wire } from "../types/blueprint";

function node(id:string,kind:string):NodeInstance { return {id,kind,position:[0,0],params:{}}; }
const wire=(from_node:string,from_pin:string,to_node:string):Wire=>
  ({id:from_node+to_node,from_node,from_pin,to_node,to_pin:"geometry"});
const catalogue=async()=>JSON.stringify({"solid.box":["geometry"],"list.array_2d":["geometry","list"]});
const lease={documentId:"authored-document",revision:1};
function reopen(graph:BlueprintGraph) {
  const restored=deserializeTomo3DProject(serializeTomo3DProjectStrict({name:graph.name,blueprint:graph}));
  if(!restored.ok)throw Error("Blueprint legacy fixture did not reopen");
  return restored.project.blueprint;
}

for(const routed of [false,true]) it("replays exact Array2D list and independent read-only Line (explicit output "+routed+")",async()=>{
  const a=node("A","list.array_2d");
  a.params={count_x:{kind:"Int",value:2},count_y:{kind:"Int",value:1},merge:{kind:"Bool",value:false}};
  const fixture:BlueprintGraph={version:"1",name:"scope",description:"",
    nodes:[{...node("base","solid.box"),preview:false},a,node("B","curve.line")],
    wires:[wire("base","geometry","A")]};
  if(routed){fixture.nodes.push(node("out","output.viewport"));fixture.wires.push(wire("A","list","out"));}
  const before=reopen(fixture);
  expect(before).toEqual(fixture);
  // Transport fixtures test pin ownership and partial failure isolation.
  // Real ordered native Boxes/positions are exercised by native_array2d_graph.
  const missing="Blueprint node A: missing exact geometry input geometry";
  const frame={x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
  const transport=vi.fn(async(raw:string)=>{
    const request=JSON.parse(raw);
    expect(request.outputs).toEqual([
      {node:"A",port:"list",body:"blueprint-preview:1"},
      {node:"B",port:"curve",body:"blueprint-preview:2"},
    ]);
    const connected=request.graph.wires.some((w:Wire)=>w.to_node==="A"&&w.to_pin==="geometry");
    const members=["blueprint-preview:1:item:0","blueprint-preview:1:item:1"];
    const line={entityId:request.outputs[1].body,display:{kind:"curve",status:"ready",representation:"line",positions:[[0,0,0],[1,0,0]],
      placement:{origin:{x:0,y:0,z:0},...frame}}};
    return JSON.stringify(connected?{ok:true,groups:[{body:request.outputs[0].body,members}],views:[...members.map((id,i)=>({entityId:id,display:{
      kind:"body",status:"ready",positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],edges:[],
      triangleFaceIds:["face"],edgeSegmentIds:[],placement:{origin:{x:3.6*i,y:0,z:0},...frame},
    }})),line]}:{ok:true,partial:true,diagnostics:[{...request.outputs[0],message:missing}],views:[line]});
  });
  const evaluate=createExactBlueprintEvaluatorV2({catalog:catalogue,evaluate:transport});
  const mint=vi.fn((_node:string,_port:string,item?:number)=>"new-body:"+item);
  const result=await evaluate(before);
  expect(result).toMatchObject({curves:[],diagnostics:[],exactBlueprint:{complete:true,pins:[
    {node:"A",port:"list",status:"ready",memberCount:2},
  ]},blueprintVisuals:[{node:"B",port:"curve",kind:"curve",origin:{x:0,y:0,z:0},positions:[[0,0,0],[1,0,0]]}]});
  expect(result.meshes).toHaveLength(2);
  const receipt={...result.exactBlueprint!,graph:before,evaluationRevision:1};
  expect(resolveExactBlueprintBakeTargetV2(before,receipt.pins,"B")).toBeUndefined();
  if(routed)expect(resolveExactBlueprintBakeTargetV2(before,receipt.pins,"out")).toEqual({kind:"pin",node:"A",port:"list"});
  expect(prepareExactBlueprintBakeV2(receipt,receipt,{kind:"all"},lease,mint)).toMatchObject({kind:"ready",request:{outputs:[
    {node:"A",port:"list",body:"new-body:0",item:0},{node:"A",port:"list",body:"new-body:1",item:1},
  ]}});
  expect(mint).toHaveBeenCalledTimes(2);
  const disconnected={...before,wires:before.wires.slice(1)};
  const broken=await evaluate(disconnected);
  expect(broken).toMatchObject({meshes:[],curves:[],exactBlueprint:{complete:true,pins:[{node:"A",port:"list",status:"failed"}]},
    diagnostics:[{node_id:"A",severity:"error",message:missing}],blueprintVisuals:[{node:"B",kind:"curve"}]});
  const failed={...broken.exactBlueprint!,graph:disconnected,evaluationRevision:2};
  expect(prepareExactBlueprintBakeV2(failed,failed,{kind:"all"},lease,mint)).toEqual({kind:"rejected",reason:"unavailable"});
  expect(mint).toHaveBeenCalledTimes(2);
  expect(transport).toHaveBeenCalledTimes(2);
  expect(JSON.parse(transport.mock.calls[0][0]).graph).toEqual(before);
  expect(JSON.parse(transport.mock.calls[1][0]).graph.wires).toEqual(before.wires.slice(1));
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
