import { describe, expect, it } from "vitest";
import { buildOpenRhinoProject, deserializeOpenRhinoProject, serializeOpenRhinoProject } from "../core/projectIO";
import type { CurveData, TriMeshData } from "../types/blueprint";

const shell: TriMeshData = {
  id: "shell", name: "Completed shell", layer: "Default", color: [255, 255, 255],
  positions: [[0, 0, 0], [2, 0, 0], [0, 2, 0]],
  normals: [[0, 0, 1], [0, 0, 1], [0, 0, 1]],
  indices: [0, 1, 2], edges: [],
};
const section: CurveData = {
  id: "editable-section", name: "Editable section", layer: "Default", closed: false, kind: "Polyline",
  points: [{ x: 0, y: 0, z: 0 }, { x: 2, y: 0, z: 0 }],
};

describe("project object visibility", () => {
  it("round-trips hidden retained profiles and keeps named layer states separate", () => {
    const layerStates = [{
      name: "Cutaway", createdAt: 1, layers: [{ name: "Default", visible: false, locked: false, color: "#ffffff" }],
    }];
    const saved = serializeOpenRhinoProject({
      meshes: [shell], curves: [section], layerStates, hiddenMeshIds: [], hiddenCurveIds: [section.id!],
    });
    const loaded = deserializeOpenRhinoProject(saved);
    expect(loaded.ok && loaded.project.hiddenCurveIds).toEqual([section.id]);
    expect(loaded.ok && loaded.project.hiddenMeshIds).toEqual([]);
    expect(loaded.ok && loaded.project.curves).toEqual([section]);
    expect(loaded.ok && loaded.project.meshes).toEqual([shell]);
    expect(loaded.ok && loaded.project.layerStates).toEqual(layerStates);
  });

  it("retains only deduplicated IDs for persisted objects of the matching type", () => {
    const project = buildOpenRhinoProject({
      meshes: [shell], curves: [section],
      hiddenMeshIds: [shell.id, "deleted", section.id!, shell.id],
      hiddenCurveIds: [shell.id, section.id!, section.id!, "unknown"],
    });
    expect(project.hiddenMeshIds).toEqual([shell.id]);
    expect(project.hiddenCurveIds).toEqual([section.id]);
    const legacy = buildOpenRhinoProject({ meshes: [shell], curves: [section] });
    expect(legacy.hiddenMeshIds).toBeUndefined();
    expect(legacy.hiddenCurveIds).toBeUndefined();
  });
});
