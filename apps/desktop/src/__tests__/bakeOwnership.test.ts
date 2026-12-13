import { it, expect } from "vitest";
import { resolveBlueprintBake, withPreviewSource, type BakeRequest } from "../core/blueprint/bakeOwnership";
import type { CurveData, EvaluationResult, TriMeshData } from "../types/blueprint";

const mesh:TriMeshData = {
  id:"unrelated", name:"B", layer:"Test", color:[1,2,3], normals:[], edges:[],
  positions:[[0,0,0],[1,0,0],[0,1,0]], indices:[0,1,2],
};
const curve:CurveData = {id:"gh-preview-crv::A::1", kind:"Line",closed:false, points:[{x:0,y:0,z:0},{x:1,y:2,z:3}]};
const source = {nodeId:"A",portId:"panels",itemIndex:0};
const a0 = withPreviewSource(mesh,source);
const a2 = withPreviewSource({...mesh,id:"second"},{...source,itemIndex:2});
const b = withPreviewSource(curve,{nodeId:"B",portId:"profile",itemIndex:0});
const result:EvaluationResult = {meshes:[a0,a2],curves:[b],diagnostics:[],timings:[],total_duration_ms:0,freecad_sync_requested:false};
const selected = {kind:"node",revision:5,nodeId:"A"} as const;
const all = {kind:"all",revision:5} as const;
const resolve = (request:BakeRequest|null,displayed=result) => resolveBlueprintBake({result:displayed,revision:5},displayed,request);

it("selects A's two outputs only, narrows to exact pin/item, never guesses order or names", () => {
  const a = resolve(selected);
  expect(a.ok && a.meshes.map(m=>m.bakeSource.itemIndex)).toEqual([0,2]);
  expect(a.ok && a.curves).toEqual([]);
  const one = resolve({...selected,portId:"panels",itemIndex:2});
  expect(one.ok && one.meshes.map(m=>m.bakeSource)).toEqual([{...source,itemIndex:2,revision:5}]);
  expect(a0).not.toHaveProperty("bakeSource");
  const three = resolve(all);
  expect(three.ok && three.meshes.length+three.curves.length).toBe(3);
});

it("rejects null, blank, ambiguous or unmatched picks; never converts any into All", () => {
  for (const pick of [null,{...selected,nodeId:" "},{...selected,portId:""},{...selected,itemIndex:0},
    {...selected,portId:"other"},{...selected,portId:"panels",itemIndex:1}]) expect(resolve(pick).ok).toBe(false);
  expect(resolve(selected,{...result,meshes:[]})).toEqual({ok:false,reason:"empty"});
  expect(resolve(all,{...result,meshes:[],curves:[]})).toEqual({ok:false,reason:"empty"});
  expect(resolve(selected,{...result,meshes:[a0,a0]}).ok).toBe(false);
  expect(resolve(all,{...result,curves:[curve]})).toEqual({ok:false,reason:"unresolved"});
  expect(resolve(selected,{...result,curves:[curve]}).ok).toBe(false);
});

it("refuses stale, superseded, failed, or never evaluated previews", () => {
  expect(resolveBlueprintBake(null,result,selected).ok).toBe(false);
  expect(resolveBlueprintBake({result,revision:5},null,selected).ok).toBe(false);
  expect(resolveBlueprintBake({result,revision:5},{...result},selected).ok).toBe(false);
  expect(resolve({...selected,revision:4}).ok).toBe(false);
  expect(resolve({...all,revision:4}).ok).toBe(false);
  expect(resolve(all,{...result,diagnostics:[{severity:"error",message:"failed"}]}).ok).toBe(false);
});

it("accepts only the routed producer or the exact receiving output pin", () => {
  const via = {nodeId:"Output",portId:"geometry"};
  const scene = {...result,meshes:[withPreviewSource(mesh,{...source,via})]};
  expect(resolve(selected,scene).ok).toBe(true);
  expect(resolve({...selected,...via},scene).ok).toBe(true);
  expect(resolve({...selected,...via,portId:"panels"},scene).ok).toBe(false);
  expect(resolve({...selected,nodeId:"earlier"},scene).ok).toBe(false);
});

it("invalidates an old published preview before debounce, and on failed rebuild or replacement", async () => {
  const { EvaluationRuntime } = await import("../core/blueprint/evaluationRuntime");
  const graph = {name:"S3",description:"",version:"1.0",nodes:[],wires:[]};
  let fail = false;
  const runtime = new EvaluationRuntime(graph,{
    async evaluate(){ if (fail) throw Error("failure"); return result; },
    dispose(){},
  },()=>{},()=>{});
  runtime.setAutomatic(false);
  await runtime.build();
  const old = runtime.currentEvaluation!;
  expect(old.result).toBe(result);
  runtime.change({...graph,wires:[]});
  expect(runtime.currentEvaluation).toBeNull();
  await runtime.build();
  expect(runtime.currentEvaluation!.revision).toBeGreaterThan(old.revision);
  expect(resolveBlueprintBake(runtime.currentEvaluation,result,{...all,revision:old.revision}).ok).toBe(false);
  fail = true;
  const next = runtime.build();
  expect(runtime.currentEvaluation).toBeNull();
  await next;
  expect(runtime.currentEvaluation).toBeNull();
  runtime.dispose();
});

it("persists the historical provenance without granting imported objects preview authority", async () => {
  const {serializeOpenRhinoProjectStrict,deserializeOpenRhinoProject} = await import("../core/projectIO");
  const batch = resolve(all);
  if (!batch.ok) throw Error(batch.reason);
  const roundtrip = deserializeOpenRhinoProject(serializeOpenRhinoProjectStrict({
    meshes:batch.meshes, curves:batch.curves,
    blueprint:{version:"1",name:"S3",description:"",nodes:[{id:"base",kind:"solid.box",position:[0,0],params:{},preview:false}],wires:[]},
  }));
  if (!roundtrip.ok) throw Error(roundtrip.error);
  const {meshes,curves,blueprint} = roundtrip.project;
  expect(blueprint.nodes[0].preview).toBe(false);
  expect(meshes.map(m=>m.bakeSource)).toEqual(batch.meshes.map(m=>m.bakeSource));
  expect(curves[0].bakeSource).toEqual(batch.curves[0].bakeSource);
  expect(resolve(all,{...result,meshes,curves})).toEqual({ok:false,reason:"unresolved"});
});
