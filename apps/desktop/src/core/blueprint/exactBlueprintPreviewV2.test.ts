import {expect,it,vi} from "vitest";
import type { BlueprintGraph } from "../../types/blueprint";
import {createExactBlueprintEvaluatorV2} from "./exactBlueprintBackendV2";
import {serializeStandaloneBlueprint} from "./standaloneBlueprintFile";
import {prepareExactBlueprintBakeV2,resolveExactBlueprintBakeTargetV2} from "./exactBlueprintBakeV2";
import {deserializeTomo3DProject,serializeTomo3DProjectStrict} from "../projectIO";
import {exactBlueprintPreviewRequestV2 as prepare,readExactBlueprintPreviewResultV2 as readResult,readExactBlueprintPreviewV2 as read} from "./exactBlueprintPreviewV2";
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
  for (const preview of [undefined,false]) {
    expect(prepare({nodes:[{id:"x",kind:"number",preview}],wires:[]},declared,.001))
      .toMatchObject({ok:false,error:{code:"noExactOutputs"}});
  }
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

it("hides one displayed body without disconnecting either its source or the remaining output",()=>{
  const hidden={nodes:[
    {id:"base",kind:"box",preview:false},{id:"split",kind:"split"},{id:"other",kind:"box",preview:false},
  ],wires:[{from_node:"base",from_pin:"geometry",to_node:"split",to_pin:"a"}]};
  const scoped=prepare(hidden,declared,.001);
  expect(scoped).toMatchObject({ok:true,value:{graph:hidden,outputs:[
    {node:"split",port:"inside"},{node:"split",port:"outside"},
  ]}});
  const restored={...hidden,nodes:hidden.nodes.map(n=>n.id==="other"?{...n,preview:true}:n)};
  expect(prepare(restored,declared,.001)).toMatchObject({ok:true,value:{graph:restored,outputs:[
    {node:"split",port:"inside"},{node:"split",port:"outside"},{node:"other",port:"geometry"},
  ]}});
});

it("publishes an intentionally empty viewport without a Rust body request when the last body is hidden",async()=>{
  const graph:BlueprintGraph={version:"1.0",name:"Hidden",description:"",
    nodes:[
      {id:"box",kind:"box",position:[0,0],params:{},preview:false},
      {id:"sink",kind:"output.viewport",position:[200,0],params:{}},
    ],
    wires:[{id:"w",from_node:"box",from_pin:"geometry",to_node:"sink",to_pin:"geometry"}]};
  const evaluate=vi.fn();
  const run=createExactBlueprintEvaluatorV2({catalog:async()=>JSON.stringify({box:["geometry"]}),evaluate});
  const result=await run(graph);
  expect(result).toMatchObject({meshes:[],curves:[],diagnostics:[],exactBlueprint:{complete:true,pins:[]}});
  const receipt={...result.exactBlueprint!,graph,evaluationRevision:1};
  const mint=vi.fn(()=>"must-not-mint");
  expect(prepareExactBlueprintBakeV2(receipt,receipt,{kind:"all"},{documentId:"d",revision:1},mint))
    .toEqual({kind:"rejected",reason:"empty"});
  expect(mint).not.toHaveBeenCalled();
  expect(evaluate).not.toHaveBeenCalled();
});

it("reopens a hidden .orbp body and shows the same exact output again without rewiring",()=>{
  const g:BlueprintGraph={version:"1.0",name:"Hidden",description:"",
    nodes:[{id:"box",kind:"box",position:[4,6],params:{},preview:false}],wires:[]};
  const loaded=deserializeTomo3DProject(serializeStandaloneBlueprint(g,[]));
  if(!loaded.ok)throw Error(loaded.error);
  const reopened=loaded.project.blueprint;
  expect(reopened).toEqual(g);
  expect(prepare(reopened,declared,.001)).toMatchObject({ok:true,value:{outputs:[]}});
  const visible={...reopened,nodes:reopened.nodes.map(n=>({...n,preview:true}))};
  expect(prepare(visible,declared,.001)).toMatchObject({ok:true,value:{outputs:[{node:"box",port:"geometry"}]}});
});

function stockGraph(nodes: BlueprintGraph["nodes"], wires: BlueprintGraph["wires"] = []): BlueprintGraph {
  return {version:"1.0",name:"Terminal visibility",description:"",nodes,wires};
}
const stockNode=(id:string,kind:string,preview=true):BlueprintGraph["nodes"][number]=>
  ({id,kind,position:[0,0],params:{},preview});
const stockWire=(from_node:string,from_pin:string,to_node:string,to_pin:string)=>
  ({id:from_node+"-"+to_node,from_node,from_pin,to_node,to_pin});
const nativePorts=async()=>JSON.stringify({"solid.box":["geometry"],"solid.extrude":["geometry"]});

it("treats a visible Curve used only as the input of a hidden exact Extrude as upstream, not as a visible terminal",async()=>{
  const graph=stockGraph([stockNode("rectangle","curve.rectangle"),stockNode("prism","solid.extrude",false)],
    [stockWire("rectangle","curve","prism","curve")]);
  const evaluate=vi.fn();
  const run=createExactBlueprintEvaluatorV2({catalog:nativePorts,evaluate});
  const result=await run(graph);
  expect(result).toMatchObject({exactBlueprint:{complete:true,pins:[]},meshes:[],curves:[],diagnostics:[]});
  expect(evaluate).not.toHaveBeenCalled();
});

it("keeps hidden body receipts empty while the unsupported sources are all explicitly hidden",async()=>{
  const graph=stockGraph([stockNode("box","solid.box",false),stockNode("array","list.array_2d",false),
    stockNode("arc","curve.circle",false),stockNode("input","input.float_slider")]);
  const evaluate=vi.fn();
  const run=createExactBlueprintEvaluatorV2({catalog:nativePorts,evaluate});
  const result=await run(graph);
  expect(result).toMatchObject({exactBlueprint:{complete:true,pins:[]},meshes:[],curves:[],diagnostics:[]});
  expect(evaluate).not.toHaveBeenCalled();
});

it("keeps a visible exact Box selectable when unrelated unsupported geometry also exists",()=>{
  const graph=stockGraph([stockNode("box","solid.box"),stockNode("circle","curve.circle"),
    stockNode("array","list.array_2d"),stockNode("prism","solid.extrude",false)]);
  const p=prepare(graph,k=>k==="solid.box"||k==="solid.extrude"?["geometry"]:[],.001,
    undefined,k=>k==="curve.circle"?["curve"]:k==="list.array_2d"?["list"]:[]);
  expect(p).toMatchObject({ok:true,value:{outputs:[{node:"box",port:"geometry"}]}});
});

it("keeps a visible unresolved source wired into an actual output diagnosed after hiding the only exact body",async()=>{
  const graph=stockGraph([stockNode("box","solid.box",false),stockNode("plugin","gh.unmapped.synthetic"),
    stockNode("view","output.viewport")],[stockWire("plugin","mesh","view","geometry")]);
  const evaluate=vi.fn();
  const run=createExactBlueprintEvaluatorV2({catalog:nativePorts,evaluate});
  const result=await run(graph);
  expect(result).toMatchObject({exactBlueprint:{complete:false,pins:[]},meshes:[],curves:[],
    diagnostics:[{severity:"error",message:expect.stringMatching(/No visible exact Blueprint body outputs/)}]});
  expect(evaluate).not.toHaveBeenCalled();
});

it("accounts for every requested output in a partial response without silent drops",()=>{
  const p=plan();if(!p.ok)throw Error("not planned");
  const [first,second]=p.value.outputs.map(pin=>({entityId:pin.body,display:1}));
  const diag={node:p.value.outputs[1].node,port:p.value.outputs[1].port,body:p.value.outputs[1].body,message:"cyclic"};
  const partial=(views:unknown[],diagnostics:unknown)=>JSON.stringify({ok:true,partial:true,views,diagnostics});
  expect(readResult(partial([first],[diag]),p.value,project).ok).toBe(true);
  expect(readResult(partial([first,second],[]),p.value,project).ok).toBe(false);
  expect(readResult(partial([first],[diag,diag]),p.value,project).ok).toBe(false);
  expect(readResult(partial([first],[{...diag,body:"foreign"}]),p.value,project).ok).toBe(false);
  expect(readResult(partial([first],[{...diag,node:"other"}]),p.value,project).ok).toBe(false);
  expect(readResult(partial([first],[]),p.value,project).ok).toBe(false);
  expect(readResult(partial([first],undefined),p.value,project).ok).toBe(false);
  expect(readResult(JSON.stringify({ok:true,views:[first,second]}),p.value,project).ok).toBe(true);
});

it("accounts for ordered native group leaves and empty groups under the original output pin",()=>{
  const planned=plan();
  if(!planned.ok)throw Error("not planned");
  const [group,empty]=planned.value.outputs;
  const members=[group.body+":item:0",group.body+":item:1"];
  const views=[{entityId:members[1],display:7},{entityId:members[0],display:3}];
  const groups=[{body:group.body,members},{body:empty.body,members:[]}];
  const parse=(parts:unknown[],rows:unknown[]=views)=>readResult(JSON.stringify({ok:true,views:rows,groups:parts}),planned.value,project);
  expect(parse(groups)).toEqual({ok:true,value:{
    ready:[{node:"split",port:"inside",memberCount:2}],
    items:[
      {node:"split",port:"inside",item:0,display:{id:members[0],buf:3}},
      {node:"split",port:"inside",item:1,display:{id:members[1],buf:7}},
    ],
    diagnostics:[],partial:false,
  }});
  expect(parse(groups,views.slice(0,1)).ok).toBe(false);
  expect(parse([groups[0],groups[0]]).ok).toBe(false);
  expect(parse([{body:group.body,members:[members[1],members[0]]},groups[1]]).ok).toBe(false);
  expect(parse([{body:group.body,members:[empty.body,members[1]]},groups[1]]).ok).toBe(false);
  expect(parse(groups,[...views,{entityId:group.body,display:1}]).ok).toBe(false);
});

it("checks ordered native tree ranges, retaining empty paths without creating body IDs",()=>{
  const planned=plan();
  if(!planned.ok)throw Error("not planned");
  const [out,empty]=planned.value.outputs;
  const members=[out.body+":item:0",out.body+":item:1"];
  const branches=[{path:[2,4],start:0,count:1},{path:[3],start:1,count:0},{path:[7,1],start:1,count:1}];
  const parse=(tree:unknown)=>readResult(JSON.stringify({
    ok:true,views:members.map((entityId,i)=>({entityId,display:i})),
    groups:[{body:out.body,members,branches:tree},{body:empty.body,members:[],branches:[{path:[1],start:0,count:0}]}],
  }),planned.value,project);
  expect(parse(branches)).toMatchObject({ok:true,value:{
    trees:[{node:"split",port:"inside",branches},{node:"split",port:"outside",branches:[{path:[1],start:0,count:0}]}],
    ready:[{node:"split",port:"inside",memberCount:2}],
  }});
  expect(parse(branches.slice(0,2)).ok).toBe(false);
  expect(parse([branches[0],{...branches[1],path:[2,4]},branches[2]]).ok).toBe(false);
  expect(parse([branches[0],{...branches[1],start:0},branches[2]]).ok).toBe(false);
  expect(parse([{path:[2.5],start:0,count:2}]).ok).toBe(false);
});

it("selects the exact diagrid BrepList aliases once and does not also expose its source revolve",()=>{
  const graph={nodes:[
    {id:"surface",kind:"nurbs.revolve"},{id:"diagrid",kind:"panel.diagrid_brep"},
    {id:"frameOutput",kind:"output.nurbs_brep"},{id:"glassOutput",kind:"output.nurbs_brep"},
  ],wires:[
    {from_node:"surface",from_pin:"brep",to_node:"diagrid",to_pin:"brep"},
    {from_node:"diagrid",from_pin:"frames_brep",to_node:"frameOutput",to_pin:"brep"},
    {from_node:"diagrid",from_pin:"glass_brep",to_node:"glassOutput",to_pin:"brep"},
  ]};
  const planned=prepare(graph,kind=>kind==="nurbs.revolve"?["geometry","brep"]:
    kind==="panel.diagrid_brep"?["frames","glass","frames_brep","glass_brep"]:[],.001);
  expect(planned).toMatchObject({ok:true,value:{outputs:[
    {node:"diagrid",port:"frames_brep"},{node:"diagrid",port:"glass_brep"},
  ]}});
  if(!planned.ok)throw Error("not planned");
  const groups=planned.value.outputs.map((p,i)=>({body:p.body,members:Array.from({length:i?221:496},(_,j)=>p.body+":item:"+j)}));
  const views=groups.flatMap(g=>g.members.map(entityId=>({entityId,display:1})));
  expect(readResult(JSON.stringify({ok:true,groups,views}),planned.value,project)).toMatchObject({ok:true,value:{
    ready:[{node:"diagrid",port:"frames_brep",memberCount:496},{node:"diagrid",port:"glass_brep",memberCount:221}],
  }});
});

it("plans a single focused draft before the full visible-output capacity check",()=>{
  const count=32768;
  const nodes=Array.from({length:count},(_,i)=>({id:"box"+i,kind:"box"}));
  const original={nodes,wires:[]};
  expect(prepare(original,declared,.001)).toMatchObject({ok:true});
  const draft={nodes:[...nodes,{id:"draft",kind:"box"}],wires:[]};
  expect(prepare(draft,declared,.001)).toMatchObject({ok:false,error:{code:"outputLimit"}});
  const selected=prepare(draft,declared,.001,undefined,undefined,undefined,{node:"draft",port:"geometry"});
  expect(selected).toMatchObject({ok:true,value:{outputs:[{node:"draft",port:"geometry",body:"blueprint-preview:1"}]}});
  if(!selected.ok)throw Error("not planned");
  expect(selected.value.graph).toBe(draft);
  expect(prepare(draft,declared,.001,undefined,undefined,undefined,{node:"missing",port:"geometry"}).ok).toBe(false);
});
