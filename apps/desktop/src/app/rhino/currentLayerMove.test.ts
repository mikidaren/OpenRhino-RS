import { describe, expect, it } from "vitest";
import { makeBox } from "../../core/geometry/meshBuilders";
import type { LayerState } from "../types";
import type { CurveData } from "../../types/blueprint";
import { namedLayerTarget, stageCurrentLayerMove, type CurrentLayerScope } from "./currentLayerMove";

const layer = (name:string):LayerState => ({name, color:[1,2,3]});
const line:CurveData = {id:"curve",layer:"source",kind:"Polyline",closed:false,points:[{x:0,y:0,z:0},{x:1,y:0,z:0}]};
function fixture():CurrentLayerScope {
  const wall={...makeBox(2,4,3,{x:0,y:0,z:0}),layer:"source",id:"box"};
  return { target:"target", layers:[layer("target"),layer("source")],
    meshes:[wall,{...wall,id:"untouched"}], curves:[line],
    meshIds:["box"],curveIds:["curve"],
    blockedMeshes:new Set(), blockedCurves:new Set(), mixed:false };
}
describe("ChangeToCurrentLayer all-or-none stage",()=>{
  it("creates one complete patch, keeping identities, geometry, and unselected references",()=>{
    const s=fixture();
    const done=stageCurrentLayerMove(s);
    expect(done.ok).toBe(true);
    if (!done.ok || !done.patch) throw Error("expected both patches");
    expect(done.count).toBe(2);
    expect(done.patch.sceneMeshes?.[0]).toEqual({...s.meshes[0],layer:"target"});
    expect(done.patch.sceneMeshes?.[0].positions).toBe(s.meshes[0].positions);
    expect(done.patch.sceneMeshes?.[1]).toBe(s.meshes[1]);
    expect(done.patch.sceneCurves).toEqual([{...line,layer:"target"}]);
    expect(s.meshes[0].layer).toBe("source");
    expect(line.layer).toBe("source");
  });
  it("rejects stale, blocked, duplicated, mixed and hidden-target selections instead of moving a subset",()=>{
    const masked={...layer("target"),layerLocked:{meshIds:[],curveIds:[]}};
    for (const change of [
      {target:"missing"}, {mixed:true}, {layers:[masked,layer("source")]},
      {layers:[layer("target"),layer("target"),layer("source")]},
      {blockedCurves:new Set(["curve"])},{blockedMeshes:new Set(["box"])},
      {meshIds:["box","stale"]},{curveIds:["curve","curve"]},
      {curves:[line,{...line}]}, {meshes:[...fixture().meshes,{...fixture().meshes[0],id:"curve"}]},
    ]) expect(stageCurrentLayerMove({...fixture(),...change}).ok).toBe(false);
  });
  it("does not emit a patch on empty or already-on-layer selection",()=>{
    expect(stageCurrentLayerMove({...fixture(),meshIds:[],curveIds:[]}).ok).toBe(false);
    const s=fixture(); s.target="source";
    expect(stageCurrentLayerMove(s)).toEqual({ok:true,count:0});
  });
});

describe("ChangeLayer named destination", () => {
  it("resolves exact stored spelling and preserves quoted names and existing option aliases", () => {
    const layers = [layer("East Wing"),layer("B")];
    for (const key of ["Layer","LayerName","Name","Target","To","NewLayer"]) {
      expect(namedLayerTarget(key+' = "east wing"',layers)).toEqual({name:"East Wing",create:false});
    }
    expect(namedLayerTarget("b",layers)).toEqual({name:"B",create:false});
    expect(namedLayerTarget("'一层 外墙'",layers)).toEqual({name:"一层 外墙",create:true});
  });

  it("never guesses the default, splits unquoted names or chooses between ambiguous layers", () => {
    for (const raw of ["","Layer=","Layer=East Wing","Layer=B To=C","Wrong=B",'Layer="B','""',"Layer=' '"])
      expect(namedLayerTarget(raw,[])).toBeUndefined();
    expect(namedLayerTarget("B",[layer("B"),layer("b")])).toBeUndefined();
  });

  it("adds a destination and both objects in one patch only after the entire selection passes", () => {
    const s = {...fixture(),target:"new",newLayer:layer("new")};
    const plan = stageCurrentLayerMove(s);
    if (!plan.ok || !plan.patch) throw Error("expected a single combined patch");
    expect(plan.patch.layers).toEqual([...s.layers,s.newLayer]);
    expect(plan.patch.sceneMeshes?.[0].layer).toBe("new");
    expect(plan.patch.sceneCurves?.[0].layer).toBe("new");
    expect(plan.patch).not.toHaveProperty("activeLayer");
    for (const change of [
      {meshIds:[],curveIds:[]},{blockedCurves:new Set(["curve"])},{meshIds:["missing"]},
      {mixed:true},{layers:[...s.layers,layer("NEW")]},{newLayer:layer("other")},
      {layers:[layer("source"),{...layer("new"),layerLocked:{meshIds:[],curveIds:[]}}],newLayer:undefined},
    ]) expect(stageCurrentLayerMove({...s,...change}).ok).toBe(false);
    expect(s.layers.map(l=>l.name)).toEqual(["target","source"]);
  });
});
