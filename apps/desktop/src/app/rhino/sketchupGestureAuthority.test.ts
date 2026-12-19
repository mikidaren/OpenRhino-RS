import { describe, expect, it } from "vitest";
import { applyInteractivePoint, applyInteractiveTextInput, startInteractiveSession } from "../../rhino/interactive";
import { createSketchMoveDirection, isSketchMoveDirectionStep } from "./sketchMoveDirection";
import { makeBox } from "../../core/geometry/meshBuilders";
import { computeMeshStats, extrudeCurveLocal } from "../../core/geometry/localOps";
import { extractCoplanarFaceRegion } from "../../rhino/arch";
import type { TriMeshData } from "../../types/blueprint";
import { DocumentStore } from "../documentStore";
import { captureFacePick, editableFaceSource } from "./pushPullEdit";
import { armSketchPushPull, type SketchPullScope } from "./sketchPushPull";

describe('Move direction and project stamp', () => {
  const base: [number, number, number] = [3, 4, 5];
  const aimed: [number, number, number] = [6, 8, 5];
  const authority = { document: {}, revision: 3, viewport: 2 };

  function start(name = "Move", ids = ["a"]) {
    return startInteractiveSession(name, {}, ids);
  }
  function picked(name = "Move", ids = ["a"]) {
    return applyInteractivePoint(start(name, ids), base, "Default", []).session!;
  }

  describe("SketchUp Move typed distance", () => {
    it("keeps the base and selection with no direction or zero preview", () => {
      const tool = createSketchMoveDirection(), move = picked();
      expect(tool.cursor(move, "1250mm", "m", authority).kind).toBe("need-direction");
      tool.preview(move, base, authority);
      expect(tool.cursor(move, "-1250mm", "m", authority).kind).toBe("need-direction");
      tool.preview(move, [3.00000000000001, 4, 5], authority);
      expect(tool.cursor(move, "1250", "mm", authority).kind).toBe("need-direction");
      expect(move.pickedPoints).toEqual([base]);
      expect(move.selectedTargetIds).toEqual(["a"]);
    });

    it("allows explicit coordinates without inventing an axis", () => {
      const tool = createSketchMoveDirection(), move = picked();
      for (const text of ["3,4,6.25", "@0,0,1.25", "300kg", "Move", "Undo"]) {
        expect(tool.cursor(move, text, "m", authority).kind).toBe("unrestricted");
      }
      expect(applyInteractiveTextInput(move, "3,4,6.25", base, "Default", []).transformAction?.translate).toEqual([0, 0, 1.25]);
    });

    it("allows a new finite preview and preserves signed metric units", () => {
      const tool = createSketchMoveDirection(), move = picked();
      tool.preview(move, [Infinity, 8, 5], authority);
      expect(tool.cursor(move, "1250mm", "m", authority).kind).toBe("need-direction");
      tool.preview(move, aimed, authority);
      const evidence = tool.cursor(move, "-1250mm", "m", authority);
      expect(evidence.kind).toBe("aimed");
      if (evidence.kind !== "aimed") throw Error("Missing direction");
      expect(applyInteractiveTextInput(move, "-1250mm", evidence.cursor, "Default", []).transformAction?.translate).toEqual([-.75, -1, 0]);
      tool.preview(move, base, authority);
      expect(tool.cursor(move, "1250mm", "m", authority).kind).toBe("need-direction");
    });

    it("never borrows a prior Move on reselect, document replacement, new revision, or view mode switch", () => {
      const tool = createSketchMoveDirection(), move = picked();
      tool.preview(move, aimed, authority);
      expect(tool.cursor(picked(), "1250mm", "m", authority).kind).toBe("need-direction");
      for (const next of [{ ...authority, document: {} }, { ...authority, revision: 4 }, { ...authority, viewport: 3 }]) {
        expect(tool.cursor(move, "1250mm", "m", next).kind).toBe("need-direction");
      }
    });

    it("keeps a real preview across corrected input only on the same base, targets and scope", () => {
      const tool = createSketchMoveDirection(), move = picked(), next = picked();
      tool.preview(move, aimed, authority);
      const other = picked("Move", ["b"]);
      tool.continue(move, other, authority);
      expect(tool.cursor(other, "1250mm", "m", authority).kind).toBe("need-direction");
      const changedBase = { ...next, pickedPoints: [[6, 4, 5]] as [number, number, number][] };
      tool.continue(move, changedBase, authority);
      expect(tool.cursor(changedBase, "1250mm", "m", authority).kind).toBe("need-direction");
      tool.continue(move, next, authority);
      expect(tool.cursor(next, "1250mm", "m", authority).kind).toBe("aimed");
    });

    it("preserves validated lock authority and bypasses first pick, Copy, and Rhino's shared parser", () => {
      const tool = createSketchMoveDirection();
      expect(isSketchMoveDirectionStep(start())).toBe(false);
      expect(isSketchMoveDirectionStep(picked("Copy"))).toBe(false);
      expect(tool.cursor(picked(), "1250mm", "m", authority, [3, 5, 5])).toEqual({ kind: "aimed", cursor: [3, 5, 5] });
      expect(applyInteractiveTextInput(picked(), "1250mm", base, "Default", []).transformAction?.translate).toEqual([1.25, 0, 0]);
    });
  });
});

describe('Ordinary Push/Pull live gesture', () => {
  const box = () => ({ ...makeBox(6,4,3,{x:0,y:0,z:1.5}), id:"box", layer:"L1" });
  const noop = () => {};
  function fixture(source: TriMeshData = box()) {
    const store = new DocumentStore<void>();
    const replace = () => store.commit({ exactRegistry:null, sceneMeshes:[source], sceneCurves:[] }, noop, noop, "replace");
    replace();
    const state: Omit<SketchPullScope, "session" | "revision"> = {
      profile:"sketchup", registry:null, busy:false, mode:"extrude", face:null, pick:undefined,
    };
    const locked: string[] = [];
    const read = () => ({ ...state, session:store.session, revision:store.revision });
    const scene = () => ({
      ...read(), meshes:store.getSnapshot().sceneMeshes, layers:[], hidden:[], locked, deleted:[],
      linked:false, selectedMeshIds:[], selectedCurveIds:[],
    });
    const select = () => {
      state.face = Array.from({length:source.indices.length/3}, (_,i) => extractCoplanarFaceRegion(source, i)!)
        .find(f => f.normal[2] === 1)!;
      state.pick = captureFacePick(state.face, scene);
    };
    const arm = () => armSketchPushPull(read, (edit, distance, extrude) => {
      const next = edit.confirm(distance, editableFaceSource(source.id, scene()), state.face, extrude);
      store.commit({ sceneMeshes:[next] }, noop, noop);
    });
    return {store, source, state, arm, select, replace, locked};
  }

  it("arms without a default distance and publishes only the displayed shell, once", () => {
    const {store, source, select, arm} = fixture();
    const start = store.revision;
    const tool = arm()!;
    expect(tool.phase).toBe("pick");
    expect(tool.confirm()).toBe(false);
    expect(tool.preview(3)).toBeUndefined();
    select();
    expect(tool.select(source)).toBe(true);
    expect(tool.confirm()).toBe(false);
    const previous = tool.preview(1);
    const shown = tool.preview(-.5);
    if (shown?.kind !== "shell") throw Error("No verified preview");
    expect(tool.confirm(previous)).toBe(false);
    expect(tool.phase).toBe("ready");
    expect(store.revision).toBe(start);
    expect(store.getSnapshot().sceneMeshes[0]).toBe(source);
    expect(tool.confirm(shown)).toBe(true);
    expect(tool.confirm(shown)).toBe(false);
    expect(store.revision).toBe(start + 1);
    expect(store.getSnapshot().sceneMeshes[0]).toBe(shown.mesh);
    expect(computeMeshStats(shown.mesh).volume).toBeCloseTo(60);
    expect(store.undo(noop, noop)).toBe(true);
    // Legacy snapshots are JSON copies, normalizing -0 to 0.
    expect(JSON.stringify(store.getSnapshot().sceneMeshes[0])).toBe(JSON.stringify(source));
    expect(store.undo(noop, noop)).toBe(false);
  });

  it("drops a prior valid preview on invalid, missing or collapsed input", () => {
    const {source, select, arm} = fixture();
    select();
    const tool = arm()!;
    expect(tool.select(source)).toBe(true);
    for (const d of [0, NaN, Infinity, -3, null]) {
      const old = tool.preview(1);
      const bad = tool.preview(d);
      expect(tool.phase).toBe("move");
      expect(tool.confirm(old)).toBe(false);
      expect(tool.confirm(bad)).toBe(false);
      const again = tool.preview(1);
      expect(again).not.toBe(old);
      expect(tool.confirm(old)).toBe(false);
    }
  });

  it("revokes on Esc, file replacement, revision, repick, lock, modal, profile and mode changes", () => {
    for (const action of ["esc","open","revision","pick","lock","busy","profile","mode","exact"]) {
      const {state,source,store,select,replace,locked,arm} = fixture();
      const tool = arm()!;
      select();
      tool.select(source);
      const preview = tool.preview(1);
      expect(tool.phase).toBe("ready");
      if (action === "esc") tool.cancel();
      if (action === "open") replace();
      if (action === "revision") store.updateLegacy({ sceneMeshes:[source] }, noop);
      if (action === "pick") select();
      if (action === "lock") locked.push(source.id);
      if (action === "busy") state.busy = true;
      if (action === "profile") state.profile = "rhino";
      if (action === "mode") state.mode = "extend";
      if (action === "exact") state.registry = {};
      expect(tool.confirm(preview), action).toBe(false);
      expect(tool.phase).toBe("closed");
      expect(tool.preview(1)).toBeUndefined();
      expect(store.getSnapshot().sceneMeshes[0]).toBe(source);
    }
  });

  it("does not promote an unverified, stale or exact display hit to a commit", () => {
    const source = box();
    for (const p of source.positions) p[0] += p[1] * .1;
    const {state,select,arm} = fixture(source);
    const tool = arm()!;
    select();
    expect(tool.select({...source})).toBe(false);
    expect(tool.select(source)).toBe(false);
    expect(tool.preview(1)).toBeUndefined();
    expect(tool.phase).toBe("pick");
    state.registry = {};
    expect(arm()).toBeUndefined();
    expect(tool.phase).toBe("closed");
  });

  it("previews and shortens a verified concave native extrusion without touching its source", () => {
    const {source, store, select, arm} = fixture({
      ...extrudeCurveLocal({kind:"Polyline",closed:true,
        points:[[0,0],[10,0],[10,3],[4,3],[4,8],[0,8]].map(([x,y])=>({x,y,z:0}))}, 6), id:"L",
    });
    select();
    const tool = arm()!;
    expect(tool.select(source)).toBe(true);
    const shown = tool.preview(-2);
    expect(tool.confirm(shown)).toBe(true);
    expect(computeMeshStats(store.getSnapshot().sceneMeshes[0]).volume).toBeCloseTo(200);
    expect(computeMeshStats(source).volume).toBeCloseTo(300);
  });

  it("a mixed owner read permits only the ordinary sibling and revokes a changed routing receipt",()=>{
    const {source,state,select,arm,store}=fixture();
    state.registry={scope:"mixed"};
    let ordinary=true;
    state.isOrdinary=hit=>ordinary&&hit===source;
    const tool=arm()!;select();
    expect(tool.select({...source,id:"canonical-neighbour"})).toBe(false);
    expect(tool.select(source)).toBe(true);
    const shown=tool.preview(.25);expect(shown?.kind).toBe("shell");
    ordinary=false;
    expect(tool.confirm(shown)).toBe(false);
    expect(store.getSnapshot().sceneMeshes[0]).toBe(source);
  });
});
