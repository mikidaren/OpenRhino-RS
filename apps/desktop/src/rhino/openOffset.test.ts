import {expect,it} from "vitest";
import type {CurveData} from "../types/blueprint";
import {executeGapFillR610Command as run, type GapFillR610Ctx} from "./gapFillR610";
import {openOffset} from "./openOffset";

function path(...xy: [number,number][]): CurveData {
  return {id:"A",kind:"Polyline",closed:false,points:xy.map(([x,y])=>({x,y,z:7}))};
}
const elbow=path([0,0],[4,0],[4,3]);
it("keeps the source and returns horizontal open signed miters",()=>{
  const original=JSON.stringify(elbow);
  for(const raw of ["Distance=+250mm","-25cm"]){
    const d=raw.startsWith("-")?-.25:.25;
    const {curve}=openOffset(elbow,raw);
    expect(curve.closed).toBe(false);
    expect(curve.points).toEqual([{x:0,y:d,z:7},{x:4-d,y:d,z:7},{x:4-d,y:3,z:7}]);
  }
  expect(JSON.stringify(elbow)).toBe(original);
});
it("requires a single explicit signed model length with units",()=>{
  for(const raw of ["","1","Distance=25","Distance=0m","Distance=1e500mm","1mm 2mm","1mm Corner=Sharp","25mmx","1m Distance=2m"]){
    expect(()=>openOffset(elbow,raw)).toThrow(/units/);
  }
  expect(()=>openOffset(elbow,"100m")).toThrow(/diagonal/);
});
it("rejects non-horizontal, closed, repeated, sharp and self-crossing inputs",()=>{
  const tilted=path([0,0],[1,0]); tilted.points[1]!.z=8;
  const invalid:CurveData[]=[tilted,{...elbow,closed:true},{...elbow,kind:"Arc"},
    path([0,0],[1,0],[0,0]),path([0,0],[1,0],[1,0],[1,1]),
    path([0,0],[3,0],[1,.1]),path([0,0],[2,2],[0,2],[2,0])];
  for(const source of invalid)expect(()=>openOffset(source,"10mm")).toThrow();
});
it("refuses collapsed, reversed and self-crossing output",()=>{
  const u=path([0,0],[2,0],[2,1],[0,1]);
  expect(()=>openOffset(u,".5m")).toThrow();
  expect(()=>openOffset(u,".6m")).toThrow(/reversed/);
  const spiral=path([0,0],[4,0],[4,4],[0,4],[0,1],[2,1],[2,.25]);
  expect(()=>openOffset(spiral,".6m")).toThrow(/Self-intersection/);
});
it("requires exactly one live unlocked selected polyline; no scene fallback",()=>{
  const added:CurveData[][]=[];
  const ctx: GapFillR610Ctx={selectedCurves:[elbow],curves:[elbow],selectedCurveIds:["A"],addCurves: batch=>added.push(batch)};
  for(const extra of [{hiddenCurveIds:["A"]},{lockedCurveIds:["A"]},{selectedCurves:()=>[]},
    {selectedCurveIds:["A","stale"]},{selectedMeshIds:["other"]},{selectedCurves:[elbow,elbow]}]){
    expect(run("offset","Distance=250mm",{...ctx,...extra})).toBe(true);
  }
  expect(added).toHaveLength(0);
  run("offset","Distance=250mm",ctx);
  expect(added).toHaveLength(1);
  expect(added[0]).toHaveLength(1);
});

it("reads live document units on each dispatch and lets explicit suffixes override",()=>{
  const added:CurveData[][]=[], logs:string[]=[];
  let unit:"mm"|"m"|undefined="mm";
  const ctx: GapFillR610Ctx={selectedCurves:[elbow],getModelUnits:()=>unit,
    addCurves: batch=>added.push(batch),log:(_,text)=>logs.push(text)};
  run("offset","Distance=250",ctx);
  run("offset","-250",ctx);
  run("offset","Distance=250mm",ctx);
  unit="m";
  run("offset","Distance=250",ctx);
  expect(logs[logs.length-1]).toMatch(/diagonal/);
  run("offset","Distance=250mm",ctx);
  unit=undefined;
  run("offset","Distance=250",ctx);
  expect(logs[logs.length-1]).toMatch(/with units/);
  run("offset","Distance=250mm",ctx);
  expect(added.map(batch=>batch[0]!.points[0]!.y)).toEqual([.25,-.25,.25,.25,.25]);
});
