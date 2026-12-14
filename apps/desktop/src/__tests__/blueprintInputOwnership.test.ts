import { expect, it } from "vitest";
import { fv, iv, vecPin } from "../core/blueprint/catalog";
import { evaluateGraphLocal } from "../core/blueprint/localEval";
import type { BlueprintGraph, NodeInstance, Wire } from "../types/blueprint";

function node(id: string, kind: string, params: NodeInstance["params"] = {}): NodeInstance {
  return {id,kind,params,position:[0,0],label:null};
}
function wire(id: string, from_node: string, from_pin: string, to_node: string, to_pin: string): Wire {
  return {id,from_node,from_pin,to_node,to_pin};
}
const graph = (nodes: NodeInstance[], wires: Wire[]): BlueprintGraph =>
  ({version:"1.0",name:"B1",description:"",nodes,wires});

const a = wire("wa","A","values","count","values");
const b = wire("wb","B","values","count","values");
function listProject(wires: Wire[]) {
  return graph([
    node("A","list.series",{start:fv(1),step:fv(1),count:iv(2)}),
    node("B","list.series",{start:fv(3),count:iv(1)}),
    node("count","list.length"), node("box","solid.box"),
  ],[...wires,wire("width","count","count","box","width")]);
}
function width(result: ReturnType<typeof evaluateGraphLocal>) {
  const xs = result.meshes.find(m => m.id.startsWith("gh-preview::box::"))!.positions.map(p=>p[0]);
  return Math.max(...xs) - Math.min(...xs);
}
it.each([[a,b,2],[b,a,1]] as [Wire,Wire,number][])("preserves first persisted list input and names the ignored edge on reopen (%j)", (first,ignored,expected) => {
  const source = listProject([first,ignored]);
  const saved = JSON.stringify(source);
  for (const project of [source,JSON.parse(saved)]) {
    const result = evaluateGraphLocal(project);
    expect(width(result)).toBe(expected);
    const warnings = result.diagnostics.filter(d => d.node_id === "count" && d.severity === "warning");
    expect(warnings).toHaveLength(1);
    const message = warnings[0]!.message;
    expect(message).toContain("count.values");
    expect(message).toContain(first.id);
    expect(message).toContain(ignored.id);
    expect(message).toContain(ignored.from_node + ".values");
  }
  expect(JSON.stringify(source)).toBe(saved);
});
it("disconnecting the first edge promotes the second and removes the warning", () => {
  const result = evaluateGraphLocal(listProject([b]));
  expect(width(result)).toBe(1);
  expect(result.diagnostics.some(d=>d.node_id==="count")).toBe(false);
});
it("reports the precise Move → Extrude input, with no erroneous extrusion", () => {
  const result = evaluateGraphLocal(graph([
    node("box","solid.box"), node("move","transform.move",{offset:vecPin(2,0,0)}), node("wall","solid.extrude"),
  ],[wire("source","box","geometry","move","geometry"),wire("bad-edge","move","geometry","wall","curve")]));
  const error = result.diagnostics.find(d=>d.node_id==="wall" && d.severity==="error")!;
  for (const key of ["wall.curve","bad-edge","move.geometry","received Geometry"]) expect(error.message).toContain(key);
  expect(result.meshes.some(m=>m.id.startsWith("gh-preview::wall::"))).toBe(false);
});

it("warns on each shadowed scalar wire but not execution links", () => {
  const source = listProject([a]);
  source.nodes.push(node("event","event.on_build"),node("vp","output.viewport"));
  source.wires.push(
    wire("ignored-1","count","count","box","width"),
    wire("ignored-2","count","count","box","width"),
    wire("run-1","event","exec","vp","exec"),
    wire("run-2","event","exec","vp","exec"),
  );
  const result = evaluateGraphLocal(source);
  const warnings = result.diagnostics.filter(d=>d.message.includes("Ignored wire"));
  expect(warnings).toHaveLength(2);
  expect(warnings[0]!.message).toContain("ignored-1");
  expect(warnings[1]!.message).toContain("ignored-2");
  for (const d of warnings) expect(d.message).toContain("box.width");
});

it("keeps the ignored viewport source in automatic preview when reopening duplicate wires", () => {
  const source = graph([
    node("event","event.on_build"), node("vp","output.viewport"),
    node("A","solid.box"), node("B","solid.box"),
  ],[
    wire("run","event","exec","vp","exec"),
    wire("first","A","geometry","vp","geometry"),
    wire("ignored","B","geometry","vp","geometry"),
  ]);
  const result = evaluateGraphLocal(source);
  expect(result.meshes.map(m => "previewSource" in m ? m.previewSource : undefined)).toEqual([
    expect.objectContaining({nodeId:"A",via:{nodeId:"vp",portId:"geometry"}}),
    expect.objectContaining({nodeId:"B",automaticCoral:true}),
  ]);
});
