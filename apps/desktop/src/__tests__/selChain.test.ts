import { resolveCommandInput } from "../rhino/commands";
import { expect, it } from "vitest";
import type { CurveData } from "../types/blueprint";
import { executeGapFillR610Command } from "../rhino/gapFillR610";

const line = (id: string, a: number, b: number, y=0): CurveData => ({
  id, kind: "Line", closed: false, points: [{x:a,y:0,z:0},{x:b,y,z:0}],
});
const base = [line("before",-1,0), line("seed",0,1), line("reversed",2,1), line("tail",2,3)];
function run(curves=base, options: Record<string,string>={}, selectedCurveIds=["seed"], selectedMeshIds: string[]=[]) {
  const writes:string[][]=[], logs:string[]=[];
  expect(executeGapFillR610Command("selchain","",{
    curves, options, selectedCurveIds, selectedMeshIds,
    hiddenCurveIds:["hidden"], lockedCurveIds:["locked"],
    selectCurves:ids=>writes.push(ids), selectMeshes:ids=>{if(ids.length || selectedMeshIds.length) writes.push(ids)},
    log:(_,text)=>logs.push(text),
  })).toBe(true);
  return {writes,logs};
}
it("never substitutes the first curve for a missing seed or an unsupported edge",()=>{
  expect(run(base,{},[]).writes).toEqual([]);
  expect(run(base,{},[],["cage"]).writes).toEqual([]);
});
it("follows seed direction through reversed segments",()=>{
  expect(run(base,{Direction:"Forward"}).writes).toEqual([["seed","reversed","tail"]]);
  expect(run(base,{Direction:"Backward"}).writes).toEqual([["seed","before"]]);
});
it("does not flood a T junction",()=>{
  expect(run([...base,line("branch",1,1,1)]).writes).toEqual([["seed","before"]]);
});
it("respects GapTolerance and visibility",()=>{
  const scene=[base[1],line("gap",1.02,2),line("hidden",1,3),line("locked",1,4)];
  expect(run(scene,{GapTolerance:"0.01"}).writes).toEqual([["seed"]]);
  expect(run(scene,{GapTolerance:"0.03"}).writes).toEqual([["seed","gap"]]);
});
it("preserves selection on unsupported continuity, invalid input and ambiguous seed IDs",()=>{
  for (const raw of ["ChainContinuity=Tangency","Continuity=Curvature","AngleTolerance=10","Direction=Other","GapTolerance=-1"]) {
    const options = resolveCommandInput("SelChain "+raw)!.options;
    expect(run(base,options).writes).toEqual([]);
  }
  expect(run([...base,base[1]]).writes).toEqual([]);
  expect(run(base,{},["seed","before"]).writes).toEqual([]);
  expect(run(base,{},["stale"]).writes).toEqual([]);
  expect(run(base,{},["seed"],["cage"]).writes).toEqual([]);
});
it("uses parsed settings, including legacy Tolerance; exact endpoints survive zero gap",()=>{
  const scene = [base[1],base[2],line("gap",2.01,3)];
  for (const key of ["GapTolerance","Tolerance"]) {
    const options = resolveCommandInput("SelChain Direction=forward "+key+"=0")!.options;
    expect(run(scene,options).writes).toEqual([["seed","reversed"]]);
  }
});
it("terminates a closed chain and skips non-curve artifacts without rewriting geometry",()=>{
  const scene = [...base,line("return",3,-1),line("",0,1),line("point",1,1),{...line("closed",1,3),closed:true}];
  const snapshot = JSON.stringify(scene);
  expect(run(scene).writes).toEqual([["seed","reversed","tail","return","before"]]);
  expect(JSON.stringify(scene)).toBe(snapshot);
});
