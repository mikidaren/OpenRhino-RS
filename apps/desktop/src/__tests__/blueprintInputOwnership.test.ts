import { expect, it, vi } from "vitest";
import { replayCurveFlow } from "./fixtures/nativeCurveFlowReplay";
import { fv, iv, vecPin } from "../core/blueprint/catalog";
import { createExactBlueprintEvaluatorV2 } from "../core/blueprint/exactBlueprintBackendV2";
import { exactBlueprintPreviewRequestV2 } from "../core/blueprint/exactBlueprintPreviewV2";
import { resolveExactBlueprintBakeTargetV2 } from "../core/blueprint/exactBlueprintBakeV2";
import { deserializeTomo3DProject, serializeTomo3DProjectStrict } from "../core/projectIO";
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
function reopen(graph: BlueprintGraph) {
  const read = deserializeTomo3DProject(serializeTomo3DProjectStrict({name:graph.name,blueprint:graph}));
  if (!read.ok) throw Error("Authored graph failed to reopen");
  return read.project.blueprint;
}
const bodyPorts=(kind:string)=>["solid.box","solid.extrude","transform.move"].includes(kind)?["geometry"]:[];
const exactFailure=(message:string,check:(saved:BlueprintGraph)=>void)=>{
  // These are refusals observed from the actual #794 Rust WASM endpoint,
  // not replacements for the unsupported legacy list evaluator semantics.
  const transport=vi.fn(async(raw:string)=>{
    check(JSON.parse(raw).graph);
    return JSON.stringify({ok:false,error:{code:"blueprintRejected",message}});
  });
  return createExactBlueprintEvaluatorV2({catalog:async()=>JSON.stringify({
    "solid.box":["geometry"],"solid.extrude":["geometry"],"transform.move":["geometry"],
  }),evaluate:transport});
};
const listRefusal="Blueprint node count: unsupported exact parameter source list.length";
it.each([{wires:[a,b]},{wires:[b,a]},{wires:[b]}])("preserves legacy owning wires on save/reopen, including after disconnect ($wires)", async ({wires}) => {
  // Use authored fixtures, not a claim that exact Rust resolves their list values.
  const source=listProject(wires),saved=reopen(source);
  expect(saved.wires).toEqual(source.wires);
  expect(saved.nodes).toEqual(source.nodes);
  const exact=exactFailure(listRefusal, sent=>expect(sent.wires).toEqual(source.wires));
  expect(await exact(saved)).toMatchObject({
    meshes:[],curves:[],exactBlueprint:{complete:false,pins:[]},diagnostics:[{severity:"error",message:listRefusal}],
  });
});
it("reports an incompatible Move → Extrude without publishing fake geometry", async () => {
  const source=graph([
    node("box","solid.box"), node("move","transform.move",{offset:vecPin(2,0,0)}), node("wall","solid.extrude"),
  ],[wire("source","box","geometry","move","geometry"),wire("bad-edge","move","geometry","wall","curve")]);
  const message="Blueprint node wall: curve expects the curve output";
  const replay=replayCurveFlow("ownership-box-move");
  expect(await replay.evaluate(reopen(source))).toMatchObject({
    meshes:[],curves:[],exactBlueprint:{complete:true,pins:[{node:"wall",port:"geometry",status:"failed"}]},diagnostics:[{node_id:"wall",severity:"error",message}],
  });
  expect(replay.attempts()).toBe(1);
});
it("round-trips shadowed scalar wires and execution wires without converting either into a different field assignment",async()=>{
  const source=listProject([a]);
  source.nodes.push(node("event","event.on_build"),node("vp","output.viewport"));
  source.wires.push(
    wire("ignored-1","count","count","box","width"),
    wire("ignored-2","count","count","box","width"),
    wire("run-1","event","exec","vp","exec"),
    wire("run-2","event","exec","vp","exec"),
  );
  const saved=reopen(source);
  expect(saved.wires).toEqual(source.wires);
  const exact=exactFailure("Blueprint node box: multiple wires supply width",sent=>expect(sent.wires).toEqual(source.wires));
  expect(await exact(saved)).toMatchObject({meshes:[],curves:[],exactBlueprint:{complete:false,pins:[]},
    diagnostics:[{severity:"error",message:"Blueprint node box: multiple wires supply width"}]});
});
it("preserves duplicate viewport sources as declared previews but never assigns either as the unique bake output", () => {
  const source=reopen(graph([
    node("event","event.on_build"),node("vp","output.viewport"),node("A","solid.box"),node("B","solid.box"),
  ],[
    wire("run","event","exec","vp","exec"),wire("first","A","geometry","vp","geometry"),
    wire("ignored","B","geometry","vp","geometry"),
  ]));
  const request=exactBlueprintPreviewRequestV2(source,bodyPorts,.001,k=>k==="output.viewport");
  expect(request.ok).toBe(true);
  if(!request.ok) throw Error("Exact pin planning failed");
  const pins=request.value.outputs.map(({node,port})=>({node,port,status:"ready" as const}));
  expect(pins).toEqual([{node:"A",port:"geometry",status:"ready"},{node:"B",port:"geometry",status:"ready"}]);
  expect(resolveExactBlueprintBakeTargetV2(source,pins,"vp")).toBeUndefined();
});
