import { describe, expect, it } from "vitest";
import { DocumentStore } from "../app/documentStore";
import type { BlueprintGraph, CurveData } from "../types/blueprint";
import { resolveCommandInput } from "./commands";
import { stageStretchCrv, type StretchCurveScope } from "./stretchCrv";

const target: CurveData = {id:"line",kind:"Line",name:"Historical line",layer:"Writable",closed:false,color:[21,61,91],
  points:[{x:2,y:0,z:0},{x:3,y:0,z:0}],
  bakeSource:{nodeId:"sketch",portId:"curve",revision:4,itemIndex:0,via:{nodeId:"bake",portId:"in"}}};
const other: CurveData = {...target,id:"other",name:"Untouched"};
const scope: StretchCurveScope = {
  curves:[target,other],selectedCurves:["line"],selectedMeshes:[],hiddenCurves:[],lockedCurves:[],
  layers:[{name:"Writable",color:[60,60,60]}],groups:[],blockMembers:new Map(),historyLinks:new Map(),previewCurves:[],unsupportedMode:false,
};
const explicit = "Factor=2 Axis=1,0,0 Center=1,0,0";

describe("StretchCrv ordinary formal-curve transaction preflight", () => {
  const cases: ReadonlyArray<readonly [string, Partial<StretchCurveScope>, string]> = [
    ["empty selection", {selectedCurves:[]}, explicit],
    ["multi-curve selection", {selectedCurves:["line","other"]}, explicit],
    ["mixed mesh/curve selection", {selectedMeshes:["mesh"]}, explicit],
    ["stale selection", {selectedCurves:["missing"]}, explicit],
    ["duplicate formal IDs", {curves:[target,{...other,id:"line"}]}, explicit],
    ["preview only", {curves:[other],previewCurves:[target]}, explicit],
    ["formal and preview collision", {previewCurves:[target]}, explicit],
    ["object hidden", {hiddenCurves:["line"]}, explicit],
    ["object locked", {lockedCurves:["line"]}, explicit],
    ["layer missing", {layers:[]}, explicit],
    ["layer hidden member, even with stale object mask", {layers:[{...scope.layers[0]!,layerHidden:{curveIds:["line"],meshIds:[]}}]}, explicit],
    ["layer locked member, even with stale object mask", {layers:[{...scope.layers[0]!,layerLocked:{curveIds:["line"],meshIds:[]}}]}, explicit],
    ["group member", {groups:[{ids:["line"]}]}, explicit],
    ["block instance member", {blockMembers:new Map([["line","instance"]])}, explicit],
    ["historical parent", {historyLinks:new Map([["child","line"]])}, explicit],
    ["historical child", {historyLinks:new Map([["line","parent"]])}, explicit],
    ["unsupported editor mode", {unsupportedMode:true}, explicit],
    ["closed curve", {curves:[{...target,closed:true}]}, explicit],
    ["nonlinear curve", {curves:[{...target,kind:"Arc"}]}, explicit],
    ["malformed source", {curves:[{...target,points:[target.points[0]!,target.points[0]!]}]}, explicit],
    ["bare invokes no defaults", {}, ""],
    ["missing explicit axis or center", {}, "Factor=2"],
    ["partially numeric factor", {}, explicit.replace("2","2bad")],
    ["infinite factor", {}, explicit.replace("2","1e309")],
    ["zero factor", {}, explicit.replace("2","0")],
    ["negative factor", {}, explicit.replace("2","-2")],
    ["identity factor", {}, explicit.replace("2","1")],
    ["unknown tokens", {}, explicit+" Copy=Yes"],
    ["duplicate alias", {}, explicit+" Scale=3"],
    ["bad vector", {}, explicit.replace("Axis=1,0,0","Axis=1,wat,0")],
    ["zero axis", {}, explicit.replace("Axis=1,0,0","Axis=0,0,0")],
    ["perpendicular, unchanged result", {}, "Factor=2 Axis=0,1,0 Center=1,0,0"],
    ["finite input, overflowing output", {}, "Factor=1e308 Axis=1,0,0 Center=0,0,0"],
  ];
  for (const [name, patch, raw] of cases) it("refuses " + name, () => {
    const ready = {...scope,...patch};
    const serialized = JSON.stringify(ready.curves);
    expect(stageStretchCrv(ready,raw).ok).toBe(false);
    expect(JSON.stringify(ready.curves)).toBe(serialized);
  });

  it("does not promote catalog default values, even on parsed bare/alias input", () => {
    const cmd = resolveCommandInput("StretchCurve",{})!;
    expect(cmd.spec.name).toBe("StretchCrv");
    expect(cmd.rawArgs).toBe("");
    expect(stageStretchCrv(scope,cmd.rawArgs).ok).toBe(false);
  });

  it("preserves the exact source record except points; one recorded Store transaction round-trips", () => {
    const store = new DocumentStore();
    const snap = store.getSnapshot;
    const graph: BlueprintGraph = {version:"1", name:"Control graph",description:"Independent graph",nodes:[],wires:[]};
    const capture = () => ({graph,...snap(),
      hiddenMeshIds:[],lockedMeshIds:[],hiddenCurveIds:[],lockedCurveIds:[],selectedMeshIds:[],selectedCurveIds:["line"]});
    expect(store.commit({sceneCurves:[target,other]},capture,()=>{},"update")).toBe(true);
    const version = store.revision, marker = store.marker, before = snap();
    const plan = stageStretchCrv({...scope,curves:before.sceneCurves},explicit);
    if (!plan.ok) throw new Error(plan.reason);
    const expected = {...target,points:[{x:3,y:0,z:0},{x:5,y:0,z:0}]};
    expect(plan.changed).toEqual(expected);
    expect(plan.sceneCurves[1]).toBe(before.sceneCurves[1]);
    expect(store.commit({sceneCurves:plan.sceneCurves},capture,()=>{})).toBe(true);
    expect(store.revision).toBe(version+1);
    expect(store.marker).toBe(marker+1);
    expect(snap().sceneCurves).toEqual([expected,other]);
    expect(store.undo(capture,()=>{})).toBe(true);
    expect(snap().sceneCurves).toEqual([target,other]);
    expect(store.undo(capture,()=>{})).toBe(false);
    expect(store.redo(capture,()=>{})).toBe(true);
    expect(snap().sceneCurves).toEqual([expected,other]);
  });

  it("accepts real open polyline, old aliases and explicit positional values, not a new curve", () => {
    const polyline: CurveData = {...target,kind:"Polyline",points:[...target.points,{x:4,y:1,z:0}]};
    const parsed = resolveCommandInput("StretchCurve Scale=2 Direction=1,0,0 Origin=1,0,0",{})!;
    const p = stageStretchCrv({...scope,curves:[polyline,other]},parsed.rawArgs);
    const positional = stageStretchCrv({...scope,curves:[polyline,other]},"2 1,0,0 1,0,0");
    if (!p.ok || !positional.ok) throw new Error("Explicit syntax refused.");
    expect(p.changed).toEqual({...polyline,points:[{x:3,y:0,z:0},{x:5,y:0,z:0},{x:7,y:1,z:0}]});
    expect(positional.changed).toEqual(p.changed);
  });

  it("honors per-member layer masks instead of blocking later unaffected members", () => {
    const plan = stageStretchCrv({...scope,layers:[{...scope.layers[0]!,layerLocked:{curveIds:["other"],meshIds:[]}}]},explicit);
    expect(plan.ok).toBe(true);
  });
});
