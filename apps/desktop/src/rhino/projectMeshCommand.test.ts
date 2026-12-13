import { expect, it } from "vitest";
import { executeGapFillR610Command as run, type GapFillR610Ctx } from "./gapFillR610";
import { subdCageToMesh } from "../core/geometry/subd";
import type { CurveData } from "../types/blueprint";

const v = subdCageToMesh({
  name:"V", layer:"Default", color:[100,101,102], smooth:false, level:2,
  vertices:[[-2,-2,4],[0,-2,2],[2,-2,4],[-2,2,4],[0,2,2],[2,2,4]],
  faces:[[0,1,4,3],[1,2,5,4]]
}, "target");
const line:CurveData = { id:"src", kind:"Line", closed:false, points:[-1,1].map(x=>({x,y:0,z:10})) };
function project(ctx:GapFillR610Ctx){
  const added:CurveData[][]=[], logs:string[]=[];
  run("project", "", {
    meshes:[v], selectedMeshes:[v], curves:[line], selectedCurves:[line], ...ctx,
    addCurves: curves=>added.push(curves), log:(_,message)=>logs.push(message)
  });
  return {added,logs};
}
it("requires an explicit live single target and linework",()=>{
  for(const ctx of [{selectedMeshes:()=>[],selectedMeshIds:[v.id]}, {selectedMeshes:[v,v]},
    {lockedMeshIds:[v.id]}, {hiddenCurveIds:["src"]}, {selectedCurves:[]}]){
    const result=project(ctx);
    expect(result.added).toEqual([]);
    expect(result.logs[0]).toMatch(/exactly one/);
  }
});
it("defaults to Top, keeps source intact and returns a single batch",()=>{
  const result=project({selectedCurves:[line,{...line,kind:"Polyline",id:"other"}]});
  expect(result.added).toHaveLength(1);
  expect(result.added[0]).toHaveLength(2);
  expect(result.added[0]![0]!.kind).toBe("Polyline");
  expect(result.added[0]![0]!.points).toContainEqual({x:0,y:0,z:2});
  expect(line.points[0]!.z).toBe(10);
});
it("rejects a bad second source atomically and refuses ambiguous view settings",()=>{
  const cases: GapFillR610Ctx[] = [
    {selectedCurves:[line,{...line,kind:"Arc" as const}]},
    {selectedCurves:[line,{...line,points:[{x:7,y:0,z:1},{x:8,y:0,z:1}]}]},
    {options:{View:"Perspective"}}, {options:{View:"Right",Direction:"Front"}}
  ];
  for (const ctx of cases) expect(project(ctx).added).toEqual([]);
});
