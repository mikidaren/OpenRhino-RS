import {expect,it} from "vitest";
import type {BlueprintGraph} from "../../types/blueprint";
import {buildCatalog} from "./catalog";
import {blueprintNodeHelp,blueprintPinHelp} from "./blueprintComponentHelp";
import {readCurveQuantityRows,curveQuantityPresentation,associateCurveQuantityGraph} from "./curveQuantityReport";
import {currentCurveQuantityReports} from "./curveQuantityReportPresentation";
import {createExactBlueprintEvaluatorV2} from "./exactBlueprintBackendV2";
const q=(value:number)=>({method:"analytic_numeric",value});
const na={method:"not_applicable"},missing={method:"unavailable"};
const row={lengthM:q(14),areaM2:q(12),perimeterM:q(14),centroidM:[2,1.5,0],ixxM4:q(9),iyyM4:q(16),sectionModulusXM3:missing,sectionModulusYM3:missing};
const raw={kind:"blueprint_curve_quantities",status:"ready",rows:[row]};
it("preserves the list and section pin IDs and documents read-only native units",()=>{
  const byKind=new Map(buildCatalog().map(spec=>[spec.kind,spec]));
  const len=byKind.get("curve.length")!,area=byKind.get("math.section_props_2d")!;
  expect(len.inputs.map(p=>p.id)).toEqual(["curve"]);expect(len.outputs.map(p=>p.id)).toEqual(["length"]);
  expect(byKind.get("list.length")!.inputs.map(p=>p.id)).toEqual(["values"]);
  expect(area.outputs.map(p=>p.id)).toEqual(["area","perimeter","centroid","ixx","iyy","section_modulus_x","section_modulus_y"]);
  expect([...len.outputs,...area.outputs].every(p=>p.default_value===null)).toBe(true);
  expect(blueprintNodeHelp(area,"zh-CN").steps.join(" ")).toContain("开放曲线面积不适用");
  expect(blueprintPinHelp(area.outputs[3],"en",false,area.kind).rows).toContainEqual({label:"Units",value:"m⁴"});
});
it("keeps length separate from closed-section area and unavailable moments",()=>{
  const report={node:"section",rows:readCurveQuantityRows(raw)!};
  expect(curveQuantityPresentation(report,"curve.length","en").port("length")).toContain("14 m");
  expect(curveQuantityPresentation(report,"curve.length","en").port("area")).toBeUndefined();
  const props=curveQuantityPresentation(report,"math.section_props_2d","en");
  expect(props.port("area")).toContain("12 m²");expect(props.port("centroid")).toBe("(2, 1.5, 0) m");
  expect(props.port("section_modulus_x")).toBe("Unavailable");
  const open={...raw,rows:[{...row,areaM2:na,perimeterM:na,centroidM:null,ixxM4:missing,iyyM4:missing}]};
  expect(curveQuantityPresentation({node:"section",rows:readCurveQuantityRows(open)!},"math.section_props_2d","en").port("area")).toBe("Not applicable");
});
it("requests one report per visible node, does not mint geometry/Bake output, and removes stale or hidden results",async()=>{
  const graph:BlueprintGraph={version:"1",name:"Curve quantities",description:"",nodes:[{id:"length",kind:"curve.length",position:[0,0],params:{}},{id:"section",kind:"math.section_props_2d",position:[240,0],params:{}}],wires:[]};
  const evaluator=createExactBlueprintEvaluatorV2({catalog:async()=>"{}",evaluate:async(input)=>{
    const request=JSON.parse(input);
    expect(request.outputs.map((p:{port:string})=>p.port)).toEqual(["curve_quantity_report","curve_quantity_report"]);
    return JSON.stringify({ok:true,views:request.outputs.map((p:{body:string})=>({entityId:p.body,display:raw}))});
  }});
  const result=await evaluator(graph);
  expect(result.meshes).toEqual([]);expect(result.blueprintVisuals).toBeUndefined();expect(result.exactBlueprint?.pins).toEqual([]);
  associateCurveQuantityGraph(result,graph);expect(currentCurveQuantityReports(result,graph).size).toBe(2);
  expect(currentCurveQuantityReports(result,{...graph,nodes:graph.nodes.map(n=>({...n,preview:false}))}).size).toBe(0);
});
it("retains immutable clean worker batches and publishes newly measured report metadata",async()=>{
  const nodes=(length:number):BlueprintGraph=>({version:"1",name:"Curve quantities",description:"",
    nodes:[...Array.from({length:64},(_,i)=>({id:"q"+i,kind:"curve.length",position:[i,0] as [number,number],params:{}})),
      {id:"width",kind:"input.float_slider",position:[0,20],params:{value:{kind:"Float",value:length}}},
      {id:"circle",kind:"curve.circle",position:[10,20],params:{},preview:false},
      {id:"live",kind:"curve.length",position:[20,20],params:{}}],wires:[
        {id:"radius",from_node:"width",from_pin:"value",to_node:"circle",to_pin:"radius"},
        {id:"w",from_node:"circle",from_pin:"curve",to_node:"live",to_pin:"curve"}]});
  // This is the worker transport test only. Native quantity/geometry values
  // and valid typed curve connections are independently tested in Rust/WASM.
  const calls:string[][]=[];
  let malformed=false;
  const ports={catalog:async()=>"{}",evaluate:async(input:string)=>{
    const request=JSON.parse(input) as {graph:BlueprintGraph;outputs:{node:string;body:string}[]};
    const p=request.graph.nodes.find(n=>n.id==="width")!.params.value;
    if(p.kind!=="Float")throw Error("test slider missing");
    calls.push(request.outputs.map(out=>out.node));
    return JSON.stringify({ok:true,views:request.outputs.map(out=>({entityId:out.body,display:{...raw,
      rows:[{...row,lengthM:q(out.node==="live"?(malformed?-1:p.value):14)}]}}))});
  }};
  const cached=createExactBlueprintEvaluatorV2(ports,{reuseWorkerBatches:true}),fresh=createExactBlueprintEvaluatorV2(ports);
  expect((await cached(nodes(14))).exactBlueprint?.curveQuantityReports).toHaveLength(65);
  expect(calls.splice(0).map(c=>c.length)).toEqual([32,32,1]);
  for(const length of [20,10]){
    const actual=await cached(nodes(length));
    expect(calls.splice(0)).toEqual([["live"]]);
    expect(actual.exactBlueprint?.curveQuantityReports?.find(r=>r.node==="live")?.rows[0].lengthM).toEqual(q(length));
    const baseline=await fresh(nodes(length));calls.splice(0);
    expect({...actual,total_duration_ms:0}).toEqual({...baseline,total_duration_ms:0});
    expect(actual.exactBlueprint?.pins).toEqual([]);
  }
  malformed=true;
  const result=await cached(nodes(12));
  expect(result.exactBlueprint?.curveQuantityReports).toHaveLength(64);
  expect(result.diagnostics).toMatchObject([{node_id:"live",severity:"warning"}]);
  malformed=false;
  await cached(nodes(14));expect(calls.slice(-3).map(c=>c.length)).toEqual([32,32,1]);
});
