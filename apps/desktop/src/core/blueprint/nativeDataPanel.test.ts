import { expect,it } from "vitest";
import {buildCatalog} from "./catalog";
import {pinsCompatibleForWire} from "../../components/BlueprintCanvas";
import {exactBlueprintPreviewRequestV2} from "./exactBlueprintPreviewV2";
import {supportedBlueprintVisualPorts} from "./blueprintVisualPorts";
import {parseGhxString} from "./ghImport";
import {exportBlueprintToGhx} from "./ghExport";
const node=(id:string,kind:string)=>({id,kind});
it("provides a single typed data sink and keeps source point preview while inspecting data",()=>{
  const panel=buildCatalog().find(s=>s.kind==="output.data_panel");
  expect(panel?.inputs.map(p=>[p.id,p.pin_type])).toEqual([["panel","Data"]]);
  expect(panel?.outputs).toEqual([]);
  const input={nodeKind:panel!.kind,pinId:"panel",pinType:panel!.inputs[0].pin_type};
  for(const type of ["Float","Int","Bool","String","Vec3","Plane","Interval","FloatList","BoolList","Vec3List","FloatTree","BoolTree","Vec3Tree"] as const)
    expect(pinsCompatibleForWire(input,{pinId:"v",pinType:type}),type).toBe(true);
  for(const type of ["Exec","Geometry","Brep","Curve","GeometryList","EdgeRefs"] as const)
    expect(pinsCompatibleForWire(input,{pinId:"v",pinType:type}),type).toBe(false);
  const graph={nodes:[node("p","math.make_vec3"),node("panel","output.data_panel")],wires:[{from_node:"p",from_pin:"vec",to_node:"panel",to_pin:"panel"}]};
  const planned=exactBlueprintPreviewRequestV2(graph,()=>[],.001,undefined,undefined,supportedBlueprintVisualPorts);
  expect(planned.ok&&planned.value.outputs.map(p=>[p.node,p.port])).toEqual([["p","vec"],["panel","report"]]);
});
const id=(n:number)=>`b0eccf9b-d6c2-4a32-ba50-${n.toString(16).padStart(12,"0")}`;
const item=(name:string,value:string|number,type=typeof value==="number"?3:["GUID","InstanceGuid","Source"].includes(name)?9:10)=>`<item name="${name}" type_code="${type}">${value}</item>`;
const src=(n:number)=>item("Source",id(n));
const obj=(n:number,guid:string,name:string,body:string)=>`<chunk name="Object">${item("GUID",guid)}<chunk name="Container">${item("Name",name)}${item("InstanceGuid",id(n))}${body}</chunk></chunk>`;
const panelGuid="59e0b89a-e487-49f8-bab8-b5bab16be14c",seriesGuid="e64c5fb1-845c-4ab1-8911-5f338516ba67";
const port=(n:number,name:string,source?:number,dir="input")=>`<chunk name="param_${dir}">${item("InstanceGuid",id(n))}${item("Name",name)}${source===undefined?"":src(source)}</chunk>`;
const panel=(n:number,text:string,source?:number)=>obj(n,panelGuid,"Panel",item("UserText",text)+(source===undefined?"":item("SourceCount",1)+src(source)));
const gh=(source=34,extra="")=>`<Archive><chunk name="DefinitionObjects">${panel(1,"0")}${panel(2,"10")}${obj(3,"57da07bd-ecab-415d-9d86-af36d7073abc","Number Slider",`<chunk name="Slider">${item("Interval",1)}${item("Digits",0)}${item("Min",1,6)}${item("Max",12,6)}${item("Value",4,6)}</chunk>`)}${obj(4,seriesGuid,"Series",port(31,"Start",1)+port(32,"Step",2)+port(33,"Count",3)+port(34,"Series",undefined,"output"))}${panel(5,"stale displayed text",source)}${extra}</chunk></Archive>`;
it("turns a genuine wired stock GH display Panel into a native live data sink, keeping original archive and text",()=>{
  const g=parseGhxString(gh()).graph, n=g.nodes.find(n=>n.id===id(5))!;
  expect(n.kind).toBe("output.data_panel");
  expect(n.params.user_text).toEqual({kind:"String",value:"stale displayed text"});
  expect(n.params.gh_stock_panel_archive.kind).toBe("String");
  expect(g.wires).toContainEqual(expect.objectContaining({from_node:id(4),from_pin:"values",to_node:id(5),to_pin:"panel"}));
  const cold=parseGhxString(exportBlueprintToGhx(g).xml).graph;
  expect(cold.nodes.some(n=>n.kind==="output.data_panel")).toBe(true);
  expect(cold.nodes.some(n=>n.kind==="input.int_slider"&&n.params.value?.kind==="Int"&&n.params.value.value===4)).toBe(true);
  for(const xml of [gh(99),gh(34,panel(6,"relay sink",5))])
    expect(parseGhxString(xml).graph.nodes.find(n=>n.id===id(5))?.kind).toBe("gh.unmapped");
});

import {readDataPanelReport, dataPanelPresentation,associateDataPanelGraph} from "./dataPanelReport";
import {currentDataPanelReports} from "./dataPanelReportPresentation";
import type {BlueprintGraph,EvaluationResult} from "../../types/blueprint";
import {createExactBlueprintEvaluatorV2} from "./exactBlueprintBackendV2";
it("transports actual typed tree report shape without a geometry preview or Bake address, never shows stale values",async()=>{
  const report={valueKind:"FloatTree",totalItems:3,totalBranches:3,truncated:false,rows:[
    {path:[8,4,9],count:2,items:[{kind:"Float",value:.25},{kind:"Float",value:4}]},
    {path:[8,1,9],count:0,items:[]},
    {path:[8,7,9],count:1,items:[{kind:"Float",value:-3}]},
  ]};
  const display={kind:"blueprint_data_panel",status:"ready",report};
  const actual=readDataPanelReport(display)!;expect(actual).toEqual(report);
  expect(dataPanelPresentation(actual,"zh-CN").lines).toEqual(["{8;4;9} · 2","0: 0.25","1: 4","{8;1;9} · 0","空分支","{8;7;9} · 1","0: -3"]);
  expect(readDataPanelReport({...display,report:{...report,totalItems:4}})).toBeUndefined();
  expect(readDataPanelReport({...display,report:{...report,rows:[{...report.rows[0],items:[{kind:"String",value:"not a float"}]}]}})).toBeUndefined();
  const graph:BlueprintGraph={version:"1",name:"panel",description:"",nodes:[
    {id:"tree",kind:"input.float_tree",position:[0,0],params:{values:{kind:"FloatTree",value:[{path:[8,4,9],items:[.25,4]},{path:[8,1,9],items:[]},{path:[8,7,9],items:[-3]}]}}},
    {id:"panel",kind:"output.data_panel",position:[100,0],params:{}},
  ],wires:[{id:"wire",from_node:"tree",from_pin:"values",to_node:"panel",to_pin:"panel"}]};
  // Receipt projection protocol fixture only; actual Rust values are
  // produced and independently tested by blueprint_data_panel_v2.rs.
  const result:EvaluationResult=await createExactBlueprintEvaluatorV2({catalog:async()=> "{}",evaluate:async raw=>{
    const request=JSON.parse(raw);return JSON.stringify({ok:true,views:request.outputs.map((p:{body:string})=>({entityId:p.body,display}))});
  }})(graph);
  expect(result.meshes).toEqual([]);expect(result.blueprintVisuals).toBeUndefined();
  expect(result.exactBlueprint?.pins).toEqual([]);expect(result.exactBlueprint?.dataPanelReports).toEqual([{node:"panel",report}]);
  associateDataPanelGraph(result,graph);expect(currentDataPanelReports(result,graph).get("panel")).toEqual(report);
  expect(currentDataPanelReports(result,{...graph,wires:[]})).toHaveProperty("size",0);
});
