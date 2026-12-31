import {expect,it} from "vitest";
import type {BlueprintGraph} from "../../types/blueprint";
import {createExactBlueprintEvaluatorV2} from "./exactBlueprintBackendV2";
import {prepareExactBlueprintBakeV2,resolveExactBlueprintBakeTargetV2} from "./exactBlueprintBakeV2";
import {exactBlueprintPreviewRequestV2,readExactBlueprintPreviewResultV2} from "./exactBlueprintPreviewV2";
const node=(id:string,kind:string)=>({id,kind,position:[0,0] as [number,number],params:{}});
const wire=(from_node:string,from_pin:string,to_node:string,to_pin="geometry")=>({id:from_node+to_node+to_pin,from_node,from_pin,to_node,to_pin});
const graph:BlueprintGraph={version:"1",name:"native curve flow",description:"",nodes:[
  node("line","curve.line"),node("move","transform.move"),node("scale","transform.scale"),node("sink","output.curve_preview"),
],wires:[wire("line","curve","move"),wire("move","geometry","scale"),wire("scale","geometry","sink","curve")]};
const ports=async()=>JSON.stringify({"transform.move":["geometry"],"transform.scale":["geometry"],"solid.box":["geometry"]});
const curve=(x:number)=>({kind:"curve",status:"ready",representation:"line",positions:[[0,0,0],[0,0,4]],
  placement:{origin:{x,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}}});
const body={kind:"body",status:"ready",positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],edges:[],
  triangleFaceIds:["f"],edgeSegmentIds:[],placement:curve(0).placement};
it("preserves the actual curve source across Geometry-valued transforms and displays a matched curve list without authoring pins",async()=>{
  const run=createExactBlueprintEvaluatorV2({catalog:ports,evaluate:async raw=>{
    const request=JSON.parse(raw);expect(request.outputs).toEqual([{node:"scale",port:"geometry",body:"blueprint-preview:1"}]);
    const id=request.outputs[0].body;
    return JSON.stringify({ok:true,views:[{entityId:id,display:{kind:"blueprint_curves",status:"ready",curves:[-2,5,8].map((x,i)=>({entityId:id+":curve:"+i,display:curve(x)}))}}]});
  }});
  const result=await run(graph);
  expect(result).toMatchObject({meshes:[],curves:[],diagnostics:[],exactBlueprint:{complete:true,pins:[]}});
  expect(result.blueprintVisuals).toMatchObject([{node:"scale",port:"geometry",kind:"curves",curves:[
    {origin:{x:-2,y:0,z:0},positions:[[0,0,0],[0,0,4]]},{origin:{x:5,y:0,z:0}},{origin:{x:8,y:0,z:0}},
  ]}]);
  const receipt={...result.exactBlueprint!,graph,evaluationRevision:1};
  expect(resolveExactBlueprintBakeTargetV2(graph,receipt.pins,"sink")).toBeUndefined();
  expect(prepareExactBlueprintBakeV2(receipt,receipt,{kind:"all"},{documentId:"d",revision:0},()=>"never")).toEqual({kind:"rejected",reason:"empty"});
});
it("preserves a true body lineage, rejecting a curve display injected for a Box transform",async()=>{
  const bodyGraph={...graph,nodes:graph.nodes.map(n=>n.id==="line"?{...n,kind:"solid.box"}:n),wires:graph.wires.map(w=>w.from_node==="line"?{...w,from_pin:"geometry"}:w)};
  const run=(display:unknown)=>createExactBlueprintEvaluatorV2({catalog:ports,evaluate:async raw=>JSON.stringify({ok:true,views:[{entityId:JSON.parse(raw).outputs[0].body,display}]})})(bodyGraph);
  expect(await run(body)).toMatchObject({exactBlueprint:{complete:true,pins:[{node:"scale",port:"geometry",status:"ready"}]}});
  expect(await run(curve(1))).toMatchObject({exactBlueprint:{complete:false,pins:[]},meshes:[]});
});
it("supports empty matched native curve visuals but never accepts a foreign child ID",async()=>{
  const run=(rows:unknown[])=>createExactBlueprintEvaluatorV2({catalog:ports,evaluate:async raw=>JSON.stringify({ok:true,views:[
    {entityId:JSON.parse(raw).outputs[0].body,display:{kind:"blueprint_curves",status:"ready",curves:rows}},
  ]})})(graph);
  expect(await run([])).toMatchObject({exactBlueprint:{complete:true,pins:[]},meshes:[],blueprintVisuals:[{kind:"curves",curves:[]}]});
  expect(await run([{entityId:"foreign",display:curve(0)}])).toMatchObject({exactBlueprint:{complete:false,pins:[]}});
});
it("treats NURBS Extrude geometry and brep as one native body output, unlike two Boolean Split results",()=>{
  const g={nodes:[{id:"wall",kind:"nurbs.extrude"},{id:"v",kind:"output.viewport"},{id:"b",kind:"output.nurbs_brep"}],wires:[
    wire("wall","geometry","v"),wire("wall","brep","b","brep"),
  ]};
  const p=exactBlueprintPreviewRequestV2(g,k=>k==="nurbs.extrude"?["geometry","brep"]:[],.001);
  expect(p.ok&&p.value.outputs).toHaveLength(1);
  if(!p.ok)throw Error(p.error.message);
  const body=p.value.outputs[0].body,members=[body+":item:0",body+":item:1"];
  const r=readExactBlueprintPreviewResultV2(JSON.stringify({ok:true,groups:[{body,members,aliases:["geometry","brep"]}],views:members.map(entityId=>({entityId,display:1}))}),p.value,(_id,d)=>d);
  expect(r.ok&&r.value.ready).toMatchObject([{memberCount:2,aliases:["geometry","brep"]}]);
  if(!r.ok)throw Error(r.error.message);
  const pins=r.value.ready.map(p=>({...p,status:"ready" as const}));
  expect(resolveExactBlueprintBakeTargetV2(g,pins,"b")).toEqual(resolveExactBlueprintBakeTargetV2(g,pins,"v"));
});

it("requests collector and native edit visual outputs, and preserves their type through transformed geometry", async()=>{
  const g:BlueprintGraph={...graph,nodes:[node("line","curve.line"),node("collect","list.collect_curves"),node("join","curve.join_native"),node("offset","curve.offset_native"),node("move","transform.move"),node("sink","output.curve_preview"),node("separate","list.collect_curves_dynamic")],wires:[wire("line","curve","collect","c0"),wire("collect","curves","join","curves"),wire("join","curve","offset","curve"),wire("offset","curve","move"),wire("move","geometry","sink","curve"),wire("line","curve","separate","c0")]};
  const run=createExactBlueprintEvaluatorV2({catalog:ports,evaluate:async raw=>{
    const request=JSON.parse(raw);
    expect(request.outputs.map(({node,port}:{node:string;port:string})=>({node,port}))).toEqual([{node:"move",port:"geometry"},{node:"separate",port:"curves"}]);
    return JSON.stringify({ok:true,views:request.outputs.map(({body}: {body:string},i:number)=>({entityId:body,display:i===0?curve(5):{kind:"blueprint_curves",status:"ready",curves:[{entityId:body+":curve:0",display:curve(9)}]}}))});
  }});
  const result=await run(g);
  expect(result).toMatchObject({meshes:[],diagnostics:[],exactBlueprint:{complete:true,pins:[]}});
  expect(result.blueprintVisuals).toMatchObject([{node:"move",port:"geometry"},{node:"separate",port:"curves",kind:"curves"}]);
  const receipt={...result.exactBlueprint!,graph:g,evaluationRevision:1};
  expect(resolveExactBlueprintBakeTargetV2(g,receipt.pins,"sink")).toBeUndefined();
});
