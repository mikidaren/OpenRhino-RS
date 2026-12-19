import { expect, it, vi } from "vitest";
import { applyGroupCommand, applyVisibilityCommand } from "./workspaceMetadataCommands";
import type { DocSnapshot } from "../types";

const ids = { selectedMeshIds: ["m1"], selectedCurveIds: ["c1"],
  hiddenMeshIds: ["m2"], hiddenCurveIds: [], lockedMeshIds: [], lockedCurveIds: [] };
const isolation = { current: null };
const commit = vi.fn<(p: Partial<DocSnapshot>)=>void>();
const log = vi.fn();

it("refuses a hidden layer member, then restores object-isolation visibility exactly", () => {
  commit.mockClear();
  const masks = () => ({...ids, layers: [{
    name: "Frame", color: [2, 3, 4] as [number,number,number],
    layerHidden: {meshIds:["m1"],curveIds:[]},
  }], session: {}, lang: "en", layerIsolation: null});
  const host = { snapshot: masks, isolateRestore: isolation, commit, log,
    meshes: () => [{id:"m1"}, {id:"m2"}, {id:"m3"}], curves: () => [{id:"c1"}, {id:"c2"}] };
  expect(applyVisibilityCommand("Hide", host)).toBe(true);
  expect(commit).not.toHaveBeenCalled();
  applyVisibilityCommand("Isolate", host);
  expect(commit).toHaveBeenLastCalledWith({hiddenMeshIds:["m2","m3"], hiddenCurveIds:["c2"]});
  applyVisibilityCommand("Unisolate", host);
  expect(commit).toHaveBeenLastCalledWith({hiddenMeshIds:["m2"], hiddenCurveIds:[]});
  expect(isolation.current).toBeNull();
});

it("never selects hidden/locked group members, and refusal prevents grouping", () => {
  const select = vi.fn(), write = vi.fn(), refuse = vi.fn(() => true);
  const host = { groups:[{name:"Roof",ids:["m1","m2","c1","c2"]}], meshSelection:["m1"],
    curveSelection:["c1"], lang:"en", visibleMeshes:()=>[{id:"m2"}], visibleCurves:()=>[{id:"c2"}],
    applySelection:select, setGroupsLive:write, refuseRectangleLegacyEdit:refuse, log };
  applyGroupCommand("Group", {}, host);
  expect(write).not.toHaveBeenCalled();
  applyGroupCommand("SelGroup", {Name:"Roof"}, host);
  expect(select).toHaveBeenCalledWith(["m2"],["c2"],"SelGroup Roof");
});
