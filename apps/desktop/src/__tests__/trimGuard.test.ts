import { expect, it } from "vitest";
import { executeGapFillR610Command, type GapFillR610Ctx } from "../rhino/gapFillR610";
import { emptyMeshData } from "../core/geometry/math";
import { captureMeshTargets, type MeshTargetScope } from "../app/rhino/meshTargets";
import { trimMesh, trimPlane } from "../app/rhino/splitMesh";
import { createSubDBoxCage, subdCageToMesh } from "../core/geometry/subd";
import type { TriMeshData } from "../types/blueprint";
import { DocumentStore } from "../app/documentStore";
import { makeBox } from "../core/geometry/meshBuilders";
import { canMeasureVolume } from "../core/meshVolumeGate";

const body: TriMeshData = {
  ...emptyMeshData(), id:"body", name:"body",
  positions:[[0,0,1],[1,0,1],[0,1,1],[0,0,-1],[1,0,-1],[0,1,-1]],
  indices:[0,1,2,3,4,5],
};
const other = {...body, id:"other", name:"other"};
function trim(ctx: GapFillR610Ctx) {
  const writes: TriMeshData[] = [];
  const errors: string[] = [];
  executeGapFillR610Command("trim","",{
    meshes:[body,other], cursor:[0,0,0], ...ctx,
    updateMesh: mesh => writes.push(mesh),
    log: (kind, text) => { if (kind==="error") errors.push(text); },
  });
  return { writes, errors };
}
it("never falls back from an absent, stale, mixed or protected selection", () => {
  const picked = {selectedMeshIds:["body"]};
  for (const c of [
    {}, {selectedCurveIds:["knife"]}, {selectedMeshIds:["missing"]},
    {selectedMeshIds:["body","other"]}, {...picked,selectedCurveIds:["knife"]},
    {...picked,hiddenMeshIds:["body"]}, {...picked,lockedMeshIds:["body"]},
    {...picked,historyLinks:new Map([["body","child"]])}, {...picked,historyLinks:new Map([["parent","body"]])},
    {...picked,meshes:[body,body]}, {...picked,meshes:[],selectedMeshes:[body]},
  ]) {
    const result = trim(c);
    expect(result.writes).toEqual([]);
    expect(result.errors).toHaveLength(1);
  }
});
it("refuses the legacy adapter even with one valid selection, without changing its mesh", () => {
  const before = structuredClone(body);
  const {writes,errors} = trim({selectedMeshIds:["body"]});
  expect(errors).toEqual(["Trim: safe plane clipping is unavailable in this command adapter. No objects changed."]);
  expect(writes).toEqual([]);
  expect(body).toEqual(before);
});

it("clips only the live selected mesh through the explicit Trim plane, with one reversible write", () => {
  const store = new DocumentStore<number>();
  const selected = {...makeBox(2,2,2,{x:0,y:0,z:0}), id:"clip", layer:"Default"};
  const neighbor = {...makeBox(2,2,2,{x:3,y:0,z:0}), id:"neighbor", layer:"Default"};
  const read = () => 0, publish = () => {};
  store.commit({exactRegistry:null,sceneCurves:[],sceneMeshes:[selected,neighbor]},read,publish,"replace");
  const scope = ():MeshTargetScope => ({
    sceneMeshes:store.getSnapshot().sceneMeshes,selectedMeshIds:["clip"],layers:[],
    session:store.session, revision:store.revision,
    mixed:false, blocked:new Set(), groups:[], instances:[], history:new Map(), previews:[],
  });
  const before = store.getSnapshot(), revision = store.revision;
  const start = scope(), captured = captureMeshTargets(start);
  expect(captured?.picked.map(m=>m.id)).toEqual(["clip"]);
  expect(captured?.matches({...start, selectedMeshIds:["neighbor"]})).toBe(false);
  expect(captured?.matches({...start, blocked:new Set(["clip"])})).toBe(false);
  expect(captured?.matches(scope())).toBe(true);
  expect(()=>trimPlane("", "m")).toThrow();
  expect(store.getSnapshot()).toBe(before);
  const clipped = trimMesh(captured!.picked[0]!,trimPlane("Axis=X Point=0.25,0,0 Keep=Positive","m"));
  const xs = clipped.positions.map(p=>p[0]);
  expect([Math.min(...xs), Math.max(...xs)]).toEqual([.25,1]);
  expect(canMeasureVolume(clipped,4)).toBe(false);
  store.commit({sceneMeshes:before.sceneMeshes.map(m=>m===captured!.picked[0] ? clipped : m)},read,publish);
  expect(store.revision).toBe(revision+1);
  expect(store.getSnapshot().sceneMeshes.map(m=>m.id)).toEqual(["clip","neighbor"]);
  expect(store.getSnapshot().sceneMeshes[1]).toBe(before.sceneMeshes[1]);
  expect(captured?.matches(scope())).toBe(false);
  expect(store.undo(read,publish)).toBe(true);
  // Ordinary history serializes snapshots, normalizing signed zero.
  expect(store.getSnapshot()).toEqual(JSON.parse(JSON.stringify(before)));
});

it("uses the selected authored mesh and explicit clipping plane in the document Trim path", () => {
  const source = {...subdCageToMesh({...createSubDBoxCage(2,2,2),smooth:false},"source"),layer:"Envelope"};
  const neighbor = {...source,id:"neighbor"};
  const original = structuredClone(source);
  const scope:MeshTargetScope = {
    session:{},revision:3,sceneMeshes:[source,neighbor],selectedMeshIds:["source"],layers:[],
    mixed:false,blocked:new Set(),groups:[],instances:[],history:new Map(),previews:[],
  };
  const request = captureMeshTargets(scope);
  expect(request?.picked).toEqual([source]);
  expect(request?.matches(scope)).toBe(true);
  expect(request?.matches({...scope,selectedMeshIds:["neighbor"]})).toBe(false);
  expect(request?.matches({...scope,revision:scope.revision+1})).toBe(false);
  for(const protectedScope of [
    {...scope,mixed:true}, {...scope,blocked:new Set(["source"])},
    {...scope,previews:[source]}, {...scope,history:new Map([["source","child"]])},
    {...scope,groups:[{ids:["source"]}]}, {...scope,instances:[{objectIds:["source"]}]},
  ]) expect(captureMeshTargets(protectedScope)).toBeNull();
  expect(() => trimPlane("","m")).toThrow();
  const clipped = trimMesh(request!.picked[0]!,trimPlane("Axis=X Point=250,0,0 Keep=Positive","mm"));
  expect(clipped).toMatchObject({id:"source",name:source.name,layer:"Envelope"});
  expect(Math.min(...clipped.positions.map(([x])=>x))).toBe(.25);
  expect(source).toEqual(original);
  expect(neighbor.positions).toBe(source.positions);
});
