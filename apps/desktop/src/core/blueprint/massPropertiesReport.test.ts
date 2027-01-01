import {expect,it} from "vitest";
import {buildCatalog} from "./catalog";
import {blueprintNodeHelp,blueprintPinHelp} from "./blueprintComponentHelp";
import {readMassPropertiesRows,massPropertiesPresentation,associateMassPropertiesGraph} from "./massPropertiesReport";
import {currentMassPropertiesReports} from "./massPropertiesReportPresentation";
import {createExactBlueprintEvaluatorV2} from "./exactBlueprintBackendV2";
import type {BlueprintGraph} from "../../types/blueprint";

const graph:BlueprintGraph={version:"1",name:"Mass",description:"",nodes:[{id:"mass",kind:"math.brep_mass_props",position:[0,0],params:{}}],wires:[]};
const ready={kind:"blueprint_mass_properties",status:"ready",rows:[{areaM2:{method:"analytic_numeric",value:52},volumeM3:{method:"analytic_numeric",value:24},centroidM:[10,20,30],densityKgM3:2400,massKg:{method:"analytic_numeric",value:57600}}]};
it("preserves legacy stable pins without invented zero defaults and explains SI in both languages",()=>{
  const spec=buildCatalog().find(s=>s.kind==="math.brep_mass_props")!;
  expect(spec.inputs.map(p=>p.id)).toEqual(["geometry","density"]);
  expect(spec.outputs.map(p=>p.id)).toEqual(["volume","surface_area","area","centroid","center_of_mass","center","mass"]);
  expect(spec.outputs.every(p=>p.default_value===null)).toBe(true);
  expect(blueprintNodeHelp(spec,"en").steps.join(" ")).toContain("certified intervals");
  expect(blueprintNodeHelp(spec,"zh-CN").steps.join(" ")).toContain("密度单位 kg/m³");
  expect(blueprintPinHelp(spec.outputs[0],"zh-CN",false,spec.kind).rows).toContainEqual({label:"单位",value:"m³"});
});
it("keeps native numeric, interval, unavailable and centroid replies distinct",()=>{
  const rows=readMassPropertiesRows(ready)!;
  expect(massPropertiesPresentation({node:"mass",rows},"en").port("volume")).toContain("24 m³");
  expect(massPropertiesPresentation({node:"mass",rows},"zh-CN").port("area")).toContain("52 m²");
  const interval={...ready,rows:[{...ready.rows[0],areaM2:{method:"certified_interval",lower:51.000000001,upper:53.000000009},volumeM3:{method:"not_applicable"},centroidM:null,massKg:{method:"unavailable"},densityKgM3:null}]};
  const p=massPropertiesPresentation({node:"mass",rows:readMassPropertiesRows(interval)!},"en");
  expect(p.port("surface_area")).toContain("[51.000000001, 53.000000009] m² · Certified interval");
  expect(p.port("volume")).toBe("Not applicable");expect(p.port("mass")).toBe("Unavailable");
  expect(readMassPropertiesRows({...ready,rows:[{...ready.rows[0],densityKgM3:NaN}]})).toBeUndefined();
});
it("requests one native report only; publishes no body/visual or Bake owner; drops stale results",async()=>{
  const evaluator=createExactBlueprintEvaluatorV2({catalog:async()=>"{}",evaluate:async(raw)=>{
    const request=JSON.parse(raw);expect(request.outputs).toEqual([{node:"mass",port:"quantity_report",body:"blueprint-preview:1"}]);
    return JSON.stringify({ok:true,views:[{entityId:"blueprint-preview:1",display:ready}]});
  }});
  const result=await evaluator(graph);
  expect(result.exactBlueprint?.pins).toEqual([]);expect(result.meshes).toEqual([]);expect(result.blueprintVisuals).toBeUndefined();
  associateMassPropertiesGraph(result,graph);
  expect(currentMassPropertiesReports(result,graph).get("mass")?.rows[0].densityKgM3).toBe(2400);
  expect(currentMassPropertiesReports(result,{...graph,nodes:[{...graph.nodes[0],params:{density:{kind:"Float",value:1000}}}]}).size).toBe(0);
  expect(currentMassPropertiesReports(result,{...graph,nodes:[{...graph.nodes[0],preview:false}]}).size).toBe(0);
});

it("reports malformed native quantity metadata instead of accepting unknown values",async()=>{
  const evaluator=createExactBlueprintEvaluatorV2({catalog:async()=>"{}",evaluate:async()=>JSON.stringify({ok:true,views:[{entityId:"blueprint-preview:1",display:{...ready,rows:[{...ready.rows[0],massKg:{method:"analytic_numeric",value:-1}}]}}]})});
  const result=await evaluator(graph);
  expect(result.exactBlueprint?.pins).toEqual([]);
  expect(result.exactBlueprint?.massPropertiesReports).toBeUndefined();
  expect(result.diagnostics).toMatchObject([{node_id:"mass",severity:"warning",message:expect.stringContaining("unavailable")}]);
});
