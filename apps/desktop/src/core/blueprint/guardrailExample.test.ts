import { expect,it } from "vitest";
import type { BlueprintGraph,NodeSpec,PinValue } from "../../types/blueprint";
import { EMPTY_GRAPH } from "../../app/constants";
import { buildCatalog } from "./catalog";
import { createGuardrailExample } from "./guardrailExample";
import { createExactBlueprintEvaluatorV2 } from "./exactBlueprintBackendV2";
import { deserializeTomo3DProject, serializeTomo3DProjectStrict } from "../projectIO";
// @ts-expect-error -- Vite ?raw import
import canvasSource from "../../components/BlueprintCanvas.tsx?raw";

const empty:BlueprintGraph={version:"1.0",name:"Blank",description:"",nodes:[],wires:[]};
const fv=(value:number):PinValue=>({kind:"Float",value});
const iv=(value:number):PinValue=>({kind:"Int",value});

it("writes an editable guardrail to the graph and keeps its authored wires after save/reopen",async()=>{
  const specs=buildCatalog();
  const graph=createGuardrailExample(empty,specs);
  if(!graph) throw Error("example unavailable");
  expect(canvasSource).toContain("createGuardrailExample(graphRef.current,catalog)");
  const changed=(id:string,v:PinValue)=>graph.nodes.find(n=>n.id===id)!.params.value=v;
  changed("count",iv(11));changed("height",fv(1.25));changed("ground",fv(2.5));changed("rail_r",fv(.04));
  const saved=deserializeTomo3DProject(serializeTomo3DProjectStrict({name:graph.name,blueprint:graph}));
  if(!saved.ok)throw Error("Guardrail graph did not reopen");
  expect(saved.project.blueprint).toEqual(graph);
  expect(graph.wires).toEqual(expect.arrayContaining([
    expect.objectContaining({from_node:"count",to_node:"divide",to_pin:"count"}),
    expect.objectContaining({from_node:"ground",to_node:"origin",to_pin:"z"}),
    expect.objectContaining({from_node:"rail_r",to_node:"pipe",to_pin:"radius"}),
    expect.objectContaining({from_node:"height",to_node:"subtract",to_pin:"a"}),
  ]));
  expect(graph.nodes.find(n=>n.id==="post_view")?.params.name).toEqual({kind:"String",value:"Guardrail Posts"});
  expect(graph.nodes.find(n=>n.id==="rail_view")?.params.name).toEqual({kind:"String",value:"Guardrail Top Rail"});
  expect(createGuardrailExample(empty,specs)?.nodes.find(n=>n.id==="height")?.params.value).toEqual(fv(1.10));

  // Actual Rust WASM rejection on this authored arc rail; no straight-chord preview.
  const message="unsupported geometry for blueprint_solid_sweep: a bent or unproven rail cannot be replaced by its chord";
  const evaluate=createExactBlueprintEvaluatorV2({
    catalog:async()=>JSON.stringify({"solid.cylinder":["geometry"],"solid.pipe":["geometry"],
      "transform.move":["geometry"],"list.copy_to_points":["geometry"]}),
    evaluate:async raw=>{
      const request=JSON.parse(raw);
      expect(request.graph).toEqual(graph);
      expect(request.outputs.map((p:{node:string})=>p.node)).toEqual(["move","columns"]);
      return JSON.stringify({ok:false,error:{code:"blueprintRejected",message}});
    },
  });
  expect(await evaluate(saved.project.blueprint)).toMatchObject({
    meshes:[],curves:[],exactBlueprint:{complete:false,pins:[]},diagnostics:[{severity:"error",message}],
  });
});

it("requires the node and pin versions actually available; never replaces a populated graph",()=>{
  const specs=buildCatalog();
  const g=createGuardrailExample(empty,specs)!;
  expect(createGuardrailExample(g,specs)).toBeNull();
  expect(createGuardrailExample({...empty,wires:g.wires},specs)).toBeNull();
  expect(createGuardrailExample(empty,[])).toBeNull();
  expect(createGuardrailExample(empty,specs.filter(s=>s.kind!=="list.curve_divide"))).toBeNull();
  expect(createGuardrailExample(empty,specs.map(s=>s.kind==="list.curve_divide"?
    {...s,outputs:s.outputs.map(p=>p.id==="points" ? {...p,pin_type:"FloatList"} : p)} as NodeSpec : s))).toBeNull();
});


it("recognizes the actual untitled default event, but leaves edited starters alone",()=>{
  const specs=buildCatalog();
  expect(createGuardrailExample(EMPTY_GRAPH,specs)?.name).toBe("Parametric Guardrail");
  const moved=structuredClone(EMPTY_GRAPH);
  moved.nodes[0]!.position[0]+=1;
  expect(createGuardrailExample(moved,specs)).toBeNull();
  const named=structuredClone(EMPTY_GRAPH);
  named.name="Another project";
  expect(createGuardrailExample(named,specs)).toBeNull();
});
