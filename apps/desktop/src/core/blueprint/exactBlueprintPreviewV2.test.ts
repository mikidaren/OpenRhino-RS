import {expect,it} from "vitest";
import {resolveExactBlueprintBakeTargetV2} from "./exactBlueprintBakeV2";
import {deserializeTomo3DProject,serializeTomo3DProjectStrict} from "../projectIO";
import {exactBlueprintPreviewRequestV2 as prepare,readExactBlueprintPreviewV2 as read} from "./exactBlueprintPreviewV2";
const graph={nodes:[{id:"source",kind:"box"},{id:"split",kind:"split"},{id:"sink",kind:"output.viewport"}],
  wires:[{from_node:"source",from_pin:"geometry",to_node:"split",to_pin:"a"},
    {from_node:"split",from_pin:"inside",to_node:"sink",to_pin:"geometry"}]};
const declared=(kind:string)=>kind==="box"?["geometry"]:kind==="split"?["inside","outside"]:[];
const project=(id:string,buf:unknown)=>typeof buf==="number"?{id,buf}:undefined;
const plan=()=>prepare(graph,declared,.001);
it("routes both ordered solid split ports, including the pin wired to an Output sink",()=>{
  const p=plan();expect(p.ok).toBe(true);if(!p.ok)throw Error("not planned");
  expect(p.value.outputs).toEqual([
    {node:"split",port:"inside",body:"blueprint-preview:1"},{node:"split",port:"outside",body:"blueprint-preview:2"},
  ]);
  const rows=p.value.outputs.map((pin,i)=>({entityId:pin.body,display:i})).reverse();
  expect(read(JSON.stringify({ok:true,views:rows}),p.value,project)).toEqual({ok:true,value:[
    {node:"split",port:"inside",display:{id:"blueprint-preview:1",buf:0}},
    {node:"split",port:"outside",display:{id:"blueprint-preview:2",buf:1}},
  ]});
});
it("refuses foreign, partial, duplicate and unavailable replies instead of guessing ownership",()=>{
  const p=plan();if(!p.ok)throw Error("not planned");
  const [first,second]=p.value.outputs.map(pin=>({entityId:pin.body,display:1}));
  for(const views of [[first],[first,first],[first,{...second,entityId:"foreign"}],
    [first,{...second,display:{status:"unavailable"}}]])
    expect(read(JSON.stringify({ok:true,views}),p.value,project).ok).toBe(false);
  expect(read('{"ok":false,"error":{"code":"unsupported","message":"No exact output"}}',p.value,project))
    .toMatchObject({ok:false,error:{code:"unsupported",message:"No exact output"}});
});
it("reports scalar-only and malformed graphs rather than creating synthetic geometry",()=>{
  expect(prepare({nodes:[{id:"x",kind:"number"}],wires:[]},declared,.001)).toMatchObject({ok:false,error:{code:"noExactOutputs"}});
  expect(prepare({nodes:graph.nodes,wires:[{...graph.wires[0],to_node:"absent"}]},declared,.001).ok).toBe(false);
});

it("reopening an incorrectly wired Blueprint does not expose or Bake a body through a non-data input",()=>{
  for(const [kind,to_pin] of [
    ["output.viewport","exec"],["output.viewport","name"],["output.nurbs_brep","geometry"],["output.step","geometry"],
  ]){
    const graph={version:"1.0",name:"Imported",description:"",
      nodes:[{id:"body",kind:"box",position:[0,0] as [number,number],params:{}},
        {id:"sink",kind,position:[0,0] as [number,number],params:{}}],
      wires:[{id:"w",from_node:"body",from_pin:"geometry",to_node:"sink",to_pin}]};
    const saved=deserializeTomo3DProject(serializeTomo3DProjectStrict({name:graph.name,blueprint:graph}));
    if(!saved.ok)throw Error(saved.error);
    const reopened=saved.project.blueprint;
    expect(reopened.wires[0]?.to_pin).toBe(to_pin);
    expect(prepare(reopened,declared,.001,()=>true)).toMatchObject({ok:false,error:{code:"noExactOutputs"}});
    expect(resolveExactBlueprintBakeTargetV2(reopened,[{node:"body",port:"geometry",status:"ready"}],"sink")).toBeUndefined();
  }
});

it("exposes actual Viewport geometry and NURBS B-Rep input slots and preserves direct body Bake",()=>{
  for(const [kind,to_pin] of [["output.viewport","geometry"],["output.nurbs_brep","brep"]]){
    const scoped={nodes:[{id:"body",kind:"box"},{id:"sink",kind}],
      wires:[{from_node:"body",from_pin:"geometry",to_node:"sink",to_pin}]};
    const expected={node:"body",port:"geometry",body:"blueprint-preview:1"};
    expect(prepare(scoped,declared,.001)).toMatchObject({ok:true,value:{outputs:[expected]}});
    const pins=[{node:"body",port:"geometry",status:"ready" as const}];
    expect(resolveExactBlueprintBakeTargetV2(scoped,pins,"sink")).toEqual({kind:"pin",node:"body",port:"geometry"});
    expect(resolveExactBlueprintBakeTargetV2(scoped,pins,"body")).toEqual({kind:"node",node:"body"});
  }
});
