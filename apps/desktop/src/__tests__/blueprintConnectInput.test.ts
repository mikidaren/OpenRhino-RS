import { expect, it } from "vitest";
import { fv, iv } from "../core/blueprint/catalog";
import { evaluateGraphLocal } from "../core/blueprint/localEval";
import { connectSingleInput } from "../core/blueprint/connectSingleInput";
import type { BlueprintGraph, NodeInstance, Wire } from "../types/blueprint";

const a: Wire = {id:"first",from_node:"A",from_pin:"values",to_node:"length",to_pin:"values"};
const b: Wire = {...a,id:"second",from_node:"B"};
const width: Wire = {id:"width",from_node:"length",from_pin:"count",to_node:"box",to_pin:"width"};
const node = (id:string,kind:string,params:NodeInstance["params"]={}):NodeInstance =>
  ({id,kind,params,position:[0,0],label:null});
const graph = (wires: Wire[]): BlueprintGraph => ({
  name:"B1 reconnect", version:"1.0", description:"", wires,
  nodes:[
    node("A","list.series",{start:fv(1),step:fv(1),count:iv(2)}),
    node("B","list.series",{start:fv(3),count:iv(1)}),
    node("length","list.length"),
    node("box","solid.box"),
  ],
});
function boxWidth(project: BlueprintGraph) {
  const output = evaluateGraphLocal(project);
  const x = output.meshes.find(m=>m.id.startsWith("gh-preview::box::"))!.positions.map(p=>p[0]);
  return Math.max(...x)-Math.min(...x);
}

it("new FloatList connection takes effect after save/reopen instead of leaving a shadowed wire", () => {
  const old = graph([a,width]);
  expect(boxWidth(old)).toBe(2);
  const next = connectSingleInput(old,b);
  expect(boxWidth(JSON.parse(JSON.stringify(next)))).toBe(1);
  expect(next.wires.filter(w=>w.to_node==="length")).toEqual([b]);
  expect(old.wires).toEqual([a,width]);
  expect(next.nodes).toBe(old.nodes);
});

it("a deliberate reconnect promotes a shadowed legacy edge and preserves its ID, not unrelated duplicates", () => {
  const legacy = graph([a,width,b,{...width,id:"other"}]);
  const saved = JSON.stringify(legacy);
  expect(boxWidth(legacy)).toBe(2);
  expect(connectSingleInput(legacy,{...a,id:"unused"})).toBe(legacy);
  const next = connectSingleInput(legacy,{...b,id:"unused"});
  expect(next.wires.map(w=>w.id)).toEqual(["width","second","other"]);
  expect(boxWidth(next)).toBe(1);
  expect(JSON.stringify(legacy)).toBe(saved);
});

it("replaces a scalar input without removing outgoing fanout or another port on the node", () => {
  const depth = {...width,id:"depth",to_pin:"depth"};
  const replacement = {...width,id:"new-width",from_node:"different"};
  const initial = graph([width,depth,a]);
  expect(connectSingleInput(initial,replacement).wires).toEqual([depth,a,replacement]);
});
