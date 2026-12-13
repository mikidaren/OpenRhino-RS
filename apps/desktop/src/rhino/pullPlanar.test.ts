import { executeGapFillR610Command as run, type GapFillR610Ctx } from "./gapFillR610";
import { expect, it } from "vitest";
import { subdCageToMesh } from "../core/geometry/subd";
import type { CurveData } from "../types/blueprint";
import { pullPlanar } from "./pullPlanar";

const slope = subdCageToMesh({
  name:"Slope", layer:"Default", color:[100,101,102], smooth:false, level:2,
  vertices:[[-2,-2,0],[2,-2,4],[2,2,4],[-2,2,0]],faces:[[0,1,2,3]]
}, "target");
const line: CurveData = { id:"src", kind:"Line", closed:false, points:[-1,1].map(x=>({x,y:0,z:2})) };

it("uses the orthogonal nearest point, not world Z, through an internal diagonal",()=>{
  const [hits]=pullPlanar([line],[slope]);
  expect(hits).toHaveLength(3);
  hits!.forEach(([x,y,z],i)=>{
    expect(x).toBeCloseTo((i-1)/2,10);
    expect(y).toBeCloseTo(0,10);
    expect(z).toBeCloseTo(2+x,10);
  });
});
it("rejects V surfaces, absent or multiple targets, and out-of-bounds feet",()=>{
  const v=subdCageToMesh({
    name:"V",layer:"Default",color:[1,2,3],smooth:true,level:2,
    vertices:[[-2,-2,4],[0,-2,2],[2,-2,4],[-2,2,4],[0,2,2],[2,2,4]],faces:[[0,1,4,3],[1,2,5,4]]
  },"v");
  expect(()=>pullPlanar([line],[v])).toThrow(/Only planar/);
  for(const targets of [[],[v,slope]]) expect(()=>pullPlanar([line],targets)).toThrow(/exactly one/);
  const outside={...line,points:line.points.map(p=>({...p,z:10}))};
  expect(()=>pullPlanar([line,outside],[slope])).toThrow(/outside/);
});
it("rejects a missed interior interval despite valid endpoint feet",()=>{
  const split=subdCageToMesh({
    name:"gap",layer:"Default",color:[1,2,3],smooth:false,level:2,
    vertices:[[-2,-1,0],[-.1,-1,0],[-.1,1,0],[-2,1,0],[.1,-1,0],[2,-1,0],[2,1,0],[.1,1,0]],
    faces:[[0,1,2,3],[4,5,6,7]]
  },"split");
  expect(()=>pullPlanar([line],[split])).toThrow(/gap/);
});

it("never borrows scene geometry or mutates on failed batches, and leaves Project unchanged",()=>{
  const batches: CurveData[][]=[];
  const ctx: GapFillR610Ctx={
    meshes:[slope],selectedMeshIds:[slope.id],selectedMeshes:[slope],selectedCurves:[line],
    addCurves: curves=>batches.push(curves)
  };
  const outside={...line,points:line.points.map(p=>({...p,z:10}))};
  run("pull","",{...ctx,selectedMeshes:()=>[]});
  run("pull","",{...ctx,selectedMeshes:[slope,slope]});
  run("pull","",{...ctx,lockedMeshIds:[slope.id]});
  run("pull","",{...ctx,selectedCurves:[line,outside]});
  run("pull","View=Top",ctx);
  expect(batches).toHaveLength(0);
  run("pull","",ctx);
  run("project","",ctx);
  expect(batches).toHaveLength(2);
  expect(batches[0]![0]!.points[0]!.x).toBeCloseTo(-.5,10);
  expect(batches[1]![0]!.points[0]!.x).toBe(-1);
});
it("uses the selected plane normal even for a right-facing sheet, not the view or CPlane",()=>{
  const side = {...slope,positions:slope.positions.map(([x,y]):[number,number,number]=>[7,x,y])};
  const guide = {...line,points:[-1,1].map(y=>({x:10,y,z:0}))};
  const output:CurveData[]=[];
  run("pull","",{
    selectedMeshes:[side],selectedCurves:[guide],
    getCplane:()=>{throw Error("must not use active construction plane");},
    addCurves:curves=>output.push(...curves)
  });
  expect(output[0]!.points).toEqual([-1,0,1].map(y=>({x:7,y,z:0})));
});
it("does not silently drop stale selections when one live target remains",()=>{
  run("pull","",{
    selectedMeshes:[slope],selectedMeshIds:[slope.id,"stale"],selectedCurves:[line],
    addCurves:()=>{throw Error("must not commit");},
    log:(_,msg)=>expect(msg).toMatch(/selection changed/)
  });
});
