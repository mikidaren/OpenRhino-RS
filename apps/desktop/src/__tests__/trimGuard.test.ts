import { expect, it } from "vitest";
import { executeGapFillR610Command, type GapFillR610Ctx } from "../rhino/gapFillR610";
import { emptyMeshData } from "../core/geometry/math";
import { captureMeshTargets, type MeshTargetScope } from "../app/rhino/meshTargets";
import { trimMesh, trimPlane } from "../app/rhino/trimMesh";
import { createSubDBoxCage, subdCageToMesh } from "../core/geometry/subd";
import type { TriMeshData } from "../types/blueprint";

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
it("refuses to trim through the adapter even when given one selected mesh", () => {
  const {writes,errors} = trim({selectedMeshIds:["body"]});
  expect(writes).toEqual([]);
  expect(errors).toEqual(["Trim: safe plane clipping is unavailable in this command adapter. No objects changed."]);
  expect(body.indices).toHaveLength(6);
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
