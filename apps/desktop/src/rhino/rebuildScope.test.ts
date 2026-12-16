import { expect, it, vi } from "vitest";
import { DocumentStore } from "../app/documentStore";
import { makeBox } from "../core/geometry/meshBuilders";
import type { CurveData } from "../types/blueprint";
import { executeGapFillR610Command } from "./gapFillR610";

const elbow:CurveData = {id:"elbow",name:"Elbow",kind:"Polyline",closed:false,layer:"Default",
  color:[23,76,151],points:[{x:0,y:0,z:0},{x:4,y:0,z:0},{x:4,y:3,z:0}]};
const read=()=>0,noop=()=>{};
function harness(curves:CurveData[], selected:string[], hidden:string[]=[], locked:string[]=[]) {
  const mesh={...makeBox(2,3,4,{x:7,y:0,z:2}),id:"unselected-mesh"};
  const store=new DocumentStore<number>();
  store.commit({exactRegistry:null,sceneMeshes:[mesh],sceneCurves:curves},read,noop,"replace");
  const log=vi.fn(),updateMesh=vi.fn();
  const call=(raw:string)=>executeGapFillR610Command("rebuild",raw,{
    log,updateMesh,curves:()=>store.getSnapshot().sceneCurves,meshes:()=>store.getSnapshot().sceneMeshes,
    selectedCurveIds:selected,hiddenCurveIds:hidden,lockedCurveIds:locked,
    updateCurve:(curve)=>{store.commit({sceneCurves:store.getSnapshot().sceneCurves.map(old=>old.id===curve.id?curve:old)},read,noop);},
  });
  return {store,log,call,updateMesh};
}

it("never falls back to an unselected mesh or curve",()=>{
  for(const h of [harness([],[]),harness([elbow],[]),harness([elbow],["stale"]),
    harness([elbow],["elbow"],["elbow"]),harness([elbow],["elbow"],[],["elbow"])]) {
    const initial=h.store.getSnapshot(), {marker,revision}=h.store;
    expect(h.call("Count=4")).toBe(true);
    expect(h.log).toHaveBeenCalledWith("error",expect.stringContaining("No geometry was changed"));
    expect(h.updateMesh).not.toHaveBeenCalled();
    expect(h.store.getSnapshot()).toBe(initial);
    expect([h.store.marker,h.store.revision,h.store.hasHistory]).toEqual([marker,revision,false]);
  }
});

it("does not consume history for preview, preserve-source, degree or bad count requests",()=>{
  const h=harness([elbow],["elbow"]), initial=h.store.getSnapshot();
  for(const raw of ["","Count=4 Preview=Yes","Count=4 DeleteInput=No","Count=4 Degree=3",
    "Count=4px","Count=1","Count=999999999","Count=2 Points=4"]) expect(h.call(raw)).toBe(true);
  expect(h.store.getSnapshot()).toBe(initial);
  expect(h.store.hasHistory).toBe(false);
  expect(h.updateMesh).not.toHaveBeenCalled();
});

it("keeps the same explicitly selected polyline ID and undo for supported even spacing",()=>{
  const h=harness([elbow],["elbow"]);
  expect(h.call("Points=4")).toBe(true);
  const after=h.store.getSnapshot().sceneCurves[0]!;
  expect(after).toMatchObject({id:elbow.id,color:elbow.color,layer:elbow.layer});
  const expected = [[0,0],[7/3,0],[4,2/3],[4,3]];
  expect(after.points).toHaveLength(expected.length);
  for(const [i,p] of after.points.entries()){
    expect(p.x).toBeCloseTo(expected[i]![0]!,10);
    expect(p.y).toBeCloseTo(expected[i]![1]!,10);
    expect(p.z).toBe(0);
  }
  expect(h.log).toHaveBeenCalledWith("result",expect.stringContaining("polyline resampling"));
  expect(h.store.undo(read,noop)).toBe(true);
  expect(h.store.getSnapshot().sceneCurves).toEqual([elbow]);
  expect(h.store.undo(read,noop)).toBe(false);
});
