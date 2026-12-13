import { expect, it } from "vitest";
import { executeGapFillR610Command, type GapFillR610Ctx } from "../rhino/gapFillR610";
import { emptyMeshData } from "../core/geometry/math";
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
it("only replaces the explicitly selected mesh once", () => {
  const {writes,errors} = trim({selectedMeshIds:["body"]});
  expect(errors).toEqual([]);
  expect(writes).toHaveLength(1);
  expect(writes[0].id).toBe("body");
  expect(writes[0].indices).toHaveLength(3);
  expect(body.indices).toHaveLength(6);
});
