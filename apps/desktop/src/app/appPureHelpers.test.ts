import { rgbCss } from "./sceneHelpers";
import { describe, expect, it } from "vitest";
import type { CurveData, TriMeshData } from "../types/blueprint";
import {
  buildBakedTransformedMeshes,
  buildLayerStateApplyPatch,
  collectLayerStateEntries,
  createNamedViewBookmark,
  findCourtyardCurvePair,
  nextDefaultLayerStateName,
  nextUniqueObjectName,
  parseLayerStateCommandArgs,
} from "./appPureHelpers";

const mesh = (id: string, name: string, layer = "Default"): TriMeshData => ({
  id,
  name,
  layer,
  positions: [[0, 0, 0], [1, 0, 0], [0, 1, 0]],
  indices: [0, 1, 2],
  normals: [[0, 0, 1], [0, 0, 1], [0, 0, 1]],
  edges: [],
  color: [180, 180, 180],
});

const curve = (id: string, name: string, layer = "Default"): CurveData => ({
  id,
  name,
  layer,
  kind: "Polyline",
  points: [{ x: 0, y: 0, z: 0 }, { x: 1, y: 0, z: 0 }],
  closed: false,
});

describe("appPureHelpers", () => {
  it("collects unique layer state entries across layers, meshes, and curves", () => {
    const entries = collectLayerStateEntries(
      [{ name: "Default", color: [10, 20, 30], layerLocked: { meshIds: [], curveIds: [] } }],
      [mesh("m1", "Box 1", "Walls")],
      [curve("c1", "Line 1", "Axes")],
    );
    expect(entries.map((e) => e.name)).toEqual(["Default", "Walls", "Axes"]);
    expect(entries[0]).toMatchObject({ visible: true, locked: true, color: rgbCss([10, 20, 30]) });
    expect(entries[1]).toMatchObject({ visible: true, locked: false });
  });

  it("applies layer state patches and deselects hidden/locked objects", () => {
    const patch = buildLayerStateApplyPatch({
      entries: [{ name: "Walls", visible: false, locked: true, color: "#ff0000" }],
      meshes: [mesh("m1", "Wall 1", "Walls"), mesh("m2", "Roof", "Roof")],
      curves: [curve("c1", "Axis", "Walls")],
      layers: [{ name: "Default", color: [170, 182, 194] }],
      hiddenMeshIds: [],
      hiddenCurveIds: [],
      lockedMeshIds: [],
      lockedCurveIds: [],
      selectedMeshIds: ["m1", "m2"],
      selectedCurveIds: ["c1"],
    });
    expect(patch.hiddenMeshIds).toContain("m1");
    expect(patch.lockedCurveIds).toContain("c1");
    expect(patch.selectedMeshIds).toEqual(["m2"]);
    expect(patch.selectedCurveIds).toEqual([]);
    expect(patch.layers.find((l) => l.name === "Walls")?.color).toEqual([255, 0, 0]);
  });

  it("parses layer state command arguments and generates next default name", () => {
    expect(parseLayerStateCommandArgs("SaveLayerState", "Name='Plan A'")).toMatchObject({
      cmd: "savelayerstate",
      displayName: "SaveLayerState",
      action: "save",
      argName: "Plan A",
    });
    expect(parseLayerStateCommandArgs("Box", "")).toBeNull();
    expect(nextDefaultLayerStateName([{ name: "Layer State 1" }, { name: "Layer State 2" }])).toBe("Layer State 3");
  });

  it("generates unique object names without colliding with existing items", () => {
    const seq: Record<string, number> = {};
    expect(nextUniqueObjectName("Box", ["Box"], seq, "Box")).toBe("Box 2");
    expect(nextUniqueObjectName("Box", ["Box", "Box 2", "Box 3"], seq, "Box")).toBe("Box 4");
  });

  it("bakes transformed meshes for copy, replace, and blueprint-clone modes", () => {
    const src = mesh("m1", "Box 1", "Walls");
    const bpSrc = mesh("bp1", "BP 1", "");
    const copyRes = buildBakedTransformedMeshes({
      sources: [src],
      sceneMeshes: [src],
      hiddenMeshIds: [],
      activeLayer: "Default",
      transform: (m) => ({ ...m }),
      mode: "copy",
    });
    expect(copyRes.sceneMeshes).toHaveLength(2);
    expect(copyRes.sceneMeshes[1]!.name).toBe("Box 1_Copy");

    const replaceBp = buildBakedTransformedMeshes({
      sources: [bpSrc],
      sceneMeshes: [],
      hiddenMeshIds: [],
      activeLayer: "Default",
      transform: (m) => ({ ...m }),
      mode: "replace",
    });
    expect(replaceBp.sceneMeshes).toHaveLength(1);
    expect(replaceBp.sceneMeshes[0]!.layer).toBe("Default");
    expect(replaceBp.hiddenMeshIds).toEqual(["bp1"]);
  });

  it("creates NamedView bookmarks and detects valid courtyard curve pairs", () => {
    const nv = createNamedViewBookmark("  ", { position: [1, 2, 3], target: [0, 0, 0] }, 2);
    expect(nv.name).toBe("View 3");
    const c1 = curve("c1", "A");
    const c2 = curve("c2", "B");
    expect(
      findCourtyardCurvePair({
        tomoAIOpen: true,
        selectedMeshIds: [],
        selectedCurveIds: ["c1", "c2"],
        groupEditCtx: null,
        subObjectSelection: null,
        nativeSubDSelection: [],
        hiddenCurveIds: [],
        blockInstances: [],
        sceneCurves: [c1, c2],
      }),
    ).toHaveLength(2);
    expect(
      findCourtyardCurvePair({
        tomoAIOpen: false,
        selectedMeshIds: [],
        selectedCurveIds: ["c1", "c2"],
        groupEditCtx: null,
        subObjectSelection: null,
        nativeSubDSelection: [],
        hiddenCurveIds: [],
        blockInstances: [],
        sceneCurves: [c1, c2],
      }),
    ).toBeUndefined();
  });
});
