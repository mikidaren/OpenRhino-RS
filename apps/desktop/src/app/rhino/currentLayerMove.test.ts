import { describe, expect, it } from "vitest";
import { makeBox } from "../../core/geometry/meshBuilders";
import type { LayerState } from "../types";
import type { CurveData } from "../../types/blueprint";
import { stageCurrentLayerMove, type CurrentLayerScope } from "./currentLayerMove";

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
