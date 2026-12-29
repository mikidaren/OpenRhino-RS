import { describe, expect, it } from "vitest";
import { exportSceneToDxf } from "../cad/tomoCad";
import { exactLayoutGeometryV2 } from "../app/exactLayoutGeometryV2";
import { formatTakeoffCsv } from "../core/takeoffCsv";
import type { KernelReadProjectionV2 } from "../app/kernelReadProjectionV2";

describe("Round 6 regression guards", () => {
  it("does not double-scale fallback endpoint for dim_linear without end", () => {
    const dxf = exportSceneToDxf(
      {
        meshes: [],
        curves: [],
        annotations: [
          { id: "d1", type: "dim_linear", layer: "0", position: [10, 20, 0] } as never,
        ],
      },
      { unitScale: 1000, originOffset: [5, 0, 0] },
    );
    expect(dxf).toContain("LINE");
    expect(dxf).toMatch(/\n10\n10005\n/);
    expect(dxf).toMatch(/\n11\n11005\n/);
  });

  it("flips mirrored block instance winding and detects closed curves before scaling", () => {
    const placement = {
      origin: { x: 0, y: 0, z: 0 },
      x_axis: { x: 1, y: 0, z: 0 },
      y_axis: { x: 0, y: 1, z: 0 },
      normal: { x: 0, y: 0, z: 1 },
    };
    const view: KernelReadProjectionV2 = {
      documentId: "d",
      revision: 1,
      undoDepth: 0,
      redoDepth: 0,
      caches: [],
      unavailable: [],
      curveCaches: [
        {
          entityId: "c1",
          representation: "nurbs_polyline",
          placement,
          positions: [[0, 0, 0], [1, 0, 0], [1, 1, 0], [0, 0, 5e-10]],
        },
      ],
      documentGraph: {
        status: "ready",
        metresPerUnit: 1,
        unitSystem: 4,
        sourceOmissions: [],
        layers: [{ id: "l0", name: "Layer0", parent: null, visible: true, locked: false, expanded: true, material: null, color: [200, 200, 200, 255], plot_color: [0, 0, 0, 255], plot_weight_mm: 0.1 }],
        materials: [],
        groups: [],
        definitions: [{ id: "def1", name: "D1", members: ["obj1"] }],
        objects: [{ id: "obj1", entityId: "b1", name: "B1", owner: { kind: "definition", id: "def1" }, mode: "normal", layer: "l0", material: null, material_source: "layer" }],
        instances: [{
          id: "inst1", name: "I1", owner: { kind: "model" }, mode: "normal", layer: "l0", material: null, material_source: "layer",
          definition: "def1",
          metre_transform: [[-1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0], [0, 0, 0, 1]],
        }],
        definitionViews: [{
          objectId: "obj1",
          cache: {
            bodyId: "b1",
            placement,
            positions: [[0, 0, 0], [1, 0, 0], [0, 1, 0]],
            normals: [[0, 0, 1], [0, 0, 1], [0, 0, 1]],
            indices: [0, 1, 2],
            edges: [[0, 0, 0], [1, 0, 0]],
            triangleFaceIds: ["f0"],
            edgeSegmentIds: ["e0"],
          },
        }],
      },
    } as never;
    const out = exactLayoutGeometryV2(view, [], [], { scale: 1000 });
    expect(out.meshes).toHaveLength(1);
    expect(out.meshes[0]!.indices).toEqual([0, 2, 1]);
    expect(out.curves[0]!.closed).toBe(true);
  });

  it("neutralizes formula-injection strings in legacy takeoff CSV while keeping numbers intact", () => {
    const group = { key: "=SUM(A1:A2)", count: 1, triangles: 2, footprintArea: 1, surfaceArea: 12.5, volume: 3, unmeasurableVolume: 0 };
    const csv = formatTakeoffCsv({
      rows: [{ id: "m1", name: "=SUM(A1:A2)", layer: "Layer0", category: "Wall", material: "Concrete", level: "L1", width: 1, depth: 1, height: 3, triangles: 2, footprintArea: 1, surfaceArea: 12.5, volume: 3, solid: true, isClosed: true, mark: "" }],
      byLayer: [group],
      byCategory: [group],
      byMaterial: [group],
      byLevel: [group],
      grandTotal: group,
      units: "m",
      unitSystem: "m",
      lengthUnit: "m",
      areaUnit: "m²",
      volumeUnit: "m³",
    } as never);
    expect(csv).toContain("'=SUM(A1:A2)");
  });
});
