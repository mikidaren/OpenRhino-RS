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

it("retains every native quantity row while recomputing only its changed dependency batch",async()=>{
  const count=63;
  const fixed=Array.from({length:count},(_,i)=>({id:"mass-"+i,kind:"math.brep_mass_props",position:[i,0] as [number,number],params:{}}));
  const make=(density:number):BlueprintGraph=>({...graph,nodes:[...fixed,
    {id:"body",kind:"solid.box",position:[0,20],params:{}},
    {id:"density",kind:"input.float_slider",position:[9,20],params:{value:{kind:"Float",value:density}}},
    {id:"mass-live",kind:"math.brep_mass_props",position:[10,20],params:{}}],
    wires:[{id:"density:mass-live",from_node:"density",from_pin:"value",to_node:"mass-live",to_pin:"density"}]});
  const visited:string[][]=[];
  let malformed=false;
  const ports={catalog:async()=>JSON.stringify({"solid.box":["geometry"]}),
    evaluate:async(raw:string)=>{
      const q=JSON.parse(raw) as {graph:BlueprintGraph;outputs:{node:string;port:string;body:string}[]};
      const value=q.graph.nodes.find(n=>n.id==="density")!.params.value;
      if(value.kind!=="Float")throw Error("invalid test density");
      visited.push(q.outputs.map(pin=>pin.node));
      return JSON.stringify({ok:true,views:q.outputs.map(pin=>{
        const xyz=(x:number,y:number,z:number)=>({x,y,z});
        if(pin.node==="body")return {entityId:pin.body,display:{kind:"body",status:"ready",positions:[[0,0,0],[1,0,0],[0,1,0]],
          normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],edges:[],triangleFaceIds:["face"],edgeSegmentIds:[],
          placement:{origin:xyz(0,0,0),x_axis:xyz(1,0,0),y_axis:xyz(0,1,0),normal:xyz(0,0,1)}}};
        const density=pin.node==="mass-live"?value.value:2400;
        const row={...ready.rows[0],densityKgM3:density,massKg:{method:"analytic_numeric",value:malformed&&pin.node==="mass-live"?-1:density*24}};
        return {entityId:pin.body,display:{...ready,rows:[row]}};
      })});
    }};
  const cached=createExactBlueprintEvaluatorV2(ports,{reuseWorkerBatches:true});
  const fresh=createExactBlueprintEvaluatorV2(ports);
  const initial=await cached(make(2400));expect(initial.exactBlueprint?.massPropertiesReports).toHaveLength(count+1);
  expect(visited.splice(0).map(p=>p.length)).toEqual([32,32,1]);
  for(const density of [1200,1000,2400]){
    const actual=await cached(make(density));
    expect(visited.splice(0)).toEqual([["mass-live"]]);
    const reports=actual.exactBlueprint?.massPropertiesReports;
    expect(reports).toHaveLength(count+1);
    expect(reports?.find(r=>r.node==="mass-live")?.rows[0].massKg).toEqual({method:"analytic_numeric",value:24*density});
    const baseline=await fresh(make(density));
    expect(visited.splice(0).map(p=>p.length)).toEqual([32,32,1]);
    expect({...actual,total_duration_ms:0}).toEqual({...baseline,total_duration_ms:0});
    expect(actual.exactBlueprint?.pins.map(p=>p.node)).toEqual(["body"]);
    expect(actual.meshes).toHaveLength(1);
  }
  malformed=true;
  const warning=await cached(make(900));
  expect(visited.splice(0)).toEqual([["mass-live"]]);
  expect(warning.exactBlueprint?.massPropertiesReports).toHaveLength(count);
  expect(warning.meshes).toHaveLength(1);
  expect(warning.diagnostics).toMatchObject([{node_id:"mass-live",severity:"warning"}]);
  malformed=false;
  await cached(make(1000));
  expect(visited.splice(0).map(p=>p.length)).toEqual([32,32,1]);
});
