import { expect, it, vi } from "vitest";
import { makeBox } from "../../core/geometry/meshBuilders";
import { createExactRequests, type Display, type ExactScope } from "./exactRequest";

function fixture(cut: boolean) {
  const state: ExactScope = {
    session:{}, revision:1, registry:null, mode:"extend", face:null,
    meshes:[{...makeBox(.2,6,3.3,{x:.1,y:0,z:1.65}), layer:"Architecture", id:"wall"}],
    curves:[{id:"window", layer:"Default", kind:"Polyline", closed:true,
      points:[[1,.9],[2,.9],[2,2.1],[1,2.1]].map(([y,z])=>({x:.2,y,z}))}],
    selection:cut ? [] : ["wall"], curveSelection:["window"], activeLayer:"Default",
    layers:["Default","Architecture"].map(name=>({name,color:[0,0,0]})),
    hidden:[], locked:[], deleted:[], hiddenCurves:[], lockedCurves:[], busy:false, mixed:false, extras:false,
  };
  const previewMeshes: ExactScope["meshes"] = [];
  const wall = {read:()=>({...state,marker:0,previewMeshes,isStandalone:()=>true}),busy:()=>false, zh:false, commit:vi.fn()};
  const host = {read:()=>state, commit:vi.fn(), log:vi.fn(), wall};
  let display: Display = null;
  const slot = createExactRequests(d=>{display=d;});
  const preview = () => {
    if (cut) slot.wallCut(wall,host.log)?.begin()?.release(-.21);
    else slot.dispatch("MakeHole",host);
    return display;
  };
  return {state, wall, slot, preview};
}

for (const cut of [false,true]) {
  const tool = cut ? "Cut" : "MakeHole";
  it(tool+" preserves both original layers and IDs", () => {
    const {state,wall,slot,preview} = fixture(cut);
    const before = structuredClone(state);
    const ready = preview()!;
    expect(wall.commit).not.toHaveBeenCalled();
    slot.confirm(ready.ticket);
    expect(wall.commit).toHaveBeenCalledTimes(1);
    const patch = wall.commit.mock.calls[0][0];
    expect(patch.sceneMeshes[0]).toMatchObject({id:"wall",layer:"Architecture"});
    expect(patch.sceneMeshes[0].indices).toHaveLength(96);
    expect(patch).not.toHaveProperty("sceneCurves");
    expect(patch).not.toHaveProperty("layers");
    expect(state).toEqual(before);
  });

  it(tool+" rechecks either layer on Confirm even if the mask changes in place", () => {
    for (const k of [0,1]) for (const reason of ["missing","duplicate","layerLocked","layerHidden"] as const) {
      const {state,wall,slot,preview} = fixture(cut);
      const ready = preview()!;
      if (reason === "missing") state.layers.splice(k,1);
      else if (reason === "duplicate") state.layers.push({...state.layers[k]});
      else state.layers[k][reason] = {meshIds:[],curveIds:[]};
      slot.confirm(ready.ticket);
      expect(preview()).toBeNull();
      expect(wall.commit).not.toHaveBeenCalled();
    }
  });
}
