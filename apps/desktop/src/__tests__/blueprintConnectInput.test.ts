import { expect, it } from "vitest";
import { fv, iv } from "../core/blueprint/catalog";
import { deserializeTomo3DProject, serializeTomo3DProjectStrict } from "../core/projectIO";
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
function reopen(project: BlueprintGraph) {
  const decoded = deserializeTomo3DProject(serializeTomo3DProjectStrict({ name: "B1 reconnect", blueprint: project }));
  expect(decoded.ok).toBe(true);
  if (!decoded.ok) throw Error("Saved Blueprint did not reopen");
  return decoded.project.blueprint;
}

it("replaces a FloatList input and preserves the authored field assignment after save/reopen", () => {
  const old = graph([a,width]);
  const next = connectSingleInput(old,b);
  expect(reopen(next).wires).toEqual([width,b]);
  expect(reopen(next).nodes.find(n=>n.id==="B")?.params).toEqual(old.nodes[1].params);
  expect(next.wires.filter(w=>w.to_node==="length")).toEqual([b]);
  expect(old.wires).toEqual([a,width]);
  expect(next.nodes).toBe(old.nodes);
});

it("a deliberate reconnect promotes a shadowed legacy edge and preserves its ID, not unrelated duplicates", () => {
  const legacy = reopen(graph([a,width,b,{...width,id:"other"}]));
  const saved = JSON.stringify(legacy);
  expect(legacy.wires).toEqual([a,width,b,{...width,id:"other"}]);
  expect(connectSingleInput(legacy,{...a,id:"unused"})).toBe(legacy);
  const next = connectSingleInput(legacy,{...b,id:"unused"});
  expect(reopen(next).wires.map(w=>w.id)).toEqual(["width","second","other"]);
  expect(JSON.stringify(legacy)).toBe(saved);
});

it("replaces a scalar input without removing outgoing fanout or another port on the node", () => {
  const depth = {...width,id:"depth",to_pin:"depth"};
  const replacement = {...width,id:"new-width",from_node:"different"};
  const initial = graph([width,depth,a]);
  expect(connectSingleInput(initial,replacement).wires).toEqual([depth,a,replacement]);
});
