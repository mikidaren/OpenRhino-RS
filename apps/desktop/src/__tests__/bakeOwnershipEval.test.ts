import { expect, it } from "vitest";
import { evaluateGraphLocal } from "../core/blueprint/localEval";
import { resolveBlueprintBake } from "../core/blueprint/bakeOwnership";
import type { BlueprintGraph, NodeInstance, Wire } from "../types/blueprint";

function node(id:string,kind:string):NodeInstance { return {id,kind,position:[0,0],params:{}}; }
const wire = (from_node:string,from_pin:string,to_node:string):Wire =>
  ({id:from_node+to_node,from_node,from_pin,to_node,to_pin:"geometry"});

for (const routed of [false,true]) it("real list + line, explicit output = "+routed, () => {
  const a = node("A","list.array_2d");
  a.params = {count_x:{kind:"Int",value:2},count_y:{kind:"Int",value:1},merge:{kind:"Bool",value:false}};
  const graph:BlueprintGraph = {version:"1",name:"scope",description:"",
    nodes:[{...node("base","solid.box"),preview:false},a,node("B","curve.line")],
    wires:[wire("base","geometry","A")]};
  if (routed) {
    graph.nodes.push(node("out","output.viewport"));
    graph.wires.push(wire("A","list","out"));
  }
  const result = structuredClone(evaluateGraphLocal(graph));
  const current = {revision:1,result};
  const selected = {kind:"node",nodeId:"A",revision:1} as const;
  const bake = resolveBlueprintBake(current,result,selected);
  expect(bake.ok && bake.meshes.map(m=>[m.bakeSource.portId,m.bakeSource.itemIndex])).toEqual([["list",0],["list",1]]);
  expect(bake.ok && bake.curves.length).toBe(0);
  const all = resolveBlueprintBake(current,result,{kind:"all",revision:1});
  expect(all.ok && all.meshes.length+all.curves.length).toBe(3);
  if (routed) expect(resolveBlueprintBake(current,result,{...selected,nodeId:"out"}).ok).toBe(true);
  const unplugged = evaluateGraphLocal({...graph,wires:graph.wires.slice(1)});
  expect(unplugged.curves).toHaveLength(1);
  expect(resolveBlueprintBake({revision:2,result:unplugged},unplugged,{...selected,revision:2}).ok).toBe(false);
});
