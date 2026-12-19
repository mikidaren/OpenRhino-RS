import {expect,it} from "vitest";
import {exactBlueprintPreviewRequestV2 as prepare,readExactBlueprintPreviewV2 as read} from "./exactBlueprintPreviewV2";
const graph={nodes:[{id:"source",kind:"box"},{id:"split",kind:"split"},{id:"sink",kind:"output"}],
  wires:[{from_node:"source",from_pin:"geometry",to_node:"split",to_pin:"a"},
    {from_node:"split",from_pin:"inside",to_node:"sink",to_pin:"in"}]};
const declared=(kind:string)=>kind==="box"?["geometry"]:kind==="split"?["inside","outside"]:[];
const project=(id:string,buf:unknown)=>typeof buf==="number"?{id,buf}:undefined;
const plan=()=>prepare(graph,declared,.001,k=>k==="output");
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
