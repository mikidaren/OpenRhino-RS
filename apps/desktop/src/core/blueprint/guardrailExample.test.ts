import { expect,it } from "vitest";
import type { BlueprintGraph,NodeSpec,PinValue } from "../../types/blueprint";
import { EMPTY_GRAPH } from "../../app/constants";
import { buildCatalog } from "./catalog";
import { createGuardrailExample } from "./guardrailExample";
import { evaluateGraphLocal } from "./localEval";

const empty:BlueprintGraph={version:"1.0",name:"Blank",description:"",nodes:[],wires:[]};
const fv=(value:number):PinValue=>({kind:"Float",value});
const iv=(value:number):PinValue=>({kind:"Int",value});

it("places an editable guardrail using the current native node catalog",()=>{
  const specs=buildCatalog();
  const g=createGuardrailExample(empty,specs);
  if(!g) throw Error("example unavailable");
  const before=evaluateGraphLocal(g);
  expect(before.diagnostics).toEqual([]);
  expect(before.meshes.map(m=>m.name)).toEqual(["Guardrail Posts","Guardrail Top Rail"]);
  const changed=(id:string,v:PinValue)=>g.nodes.find(n=>n.id===id)!.params.value=v;
  changed("count",iv(11));changed("height",fv(1.25));changed("ground",fv(2.5));changed("rail_r",fv(.04));
  const next=evaluateGraphLocal(g);
  expect(next.diagnostics).toEqual([]);
  expect(next.meshes[0]!.indices.length/11).toBe(before.meshes[0]!.indices.length/7);
  expect(Math.min(...next.meshes[0]!.positions.map(p=>p[2]))).toBeCloseTo(2.5,9);
  expect(Math.max(...next.meshes[0]!.positions.map(p=>p[2]))).toBeCloseTo(3.71,9);
  expect(Math.max(...next.meshes[1]!.positions.map(p=>p[2]))).toBeCloseTo(3.75,9);
  expect(createGuardrailExample(empty,specs)?.nodes.find(n=>n.id==="height")?.params.value).toEqual(fv(1.10));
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
