import { describe, expect, it } from "vitest";
import { makeBox } from "../core/geometry/meshBuilders";
import type { ArchObjectProps, CurveData } from "../types/blueprint";
import {
  buildSketchCopyArrayOffsets,
  parseSketchCopyArrayInput,
  stageSketchCopyArray,
  type SketchCopyTransformRecord,
} from "./sketchCopyArray";

const makeMesh = (id: string, x = 0) => ({
  ...makeBox(1, 1, 1, { x, y: 0, z: 0 }),
  id,
  name: id,
  layer: "Default",
  color: [120, 140, 180] as [number, number, number],
});

const makeCurve = (id: string, x = 0): CurveData => ({
  id,
  name: id,
  layer: "Default",
  kind: "Line",
  closed: false,
  points: [{ x, y: 0, z: 0 }, { x: x + 1, y: 0, z: 0 }],
});

describe("SketchUp post-copy array (xN / *N / /N)", () => {
  it("parses multiply and divide shorthands and rejects invalid counts or non-matches", () => {
    expect(parseSketchCopyArrayInput("x5")).toEqual({ mode: "multiply", count: 5 });
    expect(parseSketchCopyArrayInput("5x")).toEqual({ mode: "multiply", count: 5 });
    expect(parseSketchCopyArrayInput("*5")).toEqual({ mode: "multiply", count: 5 });
    expect(parseSketchCopyArrayInput("5*")).toEqual({ mode: "multiply", count: 5 });
    expect(parseSketchCopyArrayInput("X 3")).toEqual({ mode: "multiply", count: 3 });
    expect(parseSketchCopyArrayInput("/4")).toEqual({ mode: "divide", count: 4 });
    expect(parseSketchCopyArrayInput("4/")).toEqual({ mode: "divide", count: 4 });
    expect(parseSketchCopyArrayInput("x1")).toEqual({ mode: "multiply", count: 1 });
    expect(parseSketchCopyArrayInput("/1")).toEqual({ mode: "divide", count: 1 });

    expect(parseSketchCopyArrayInput("x0")).toHaveProperty("error");
    expect(parseSketchCopyArrayInput("x201")).toHaveProperty("error");
    expect(parseSketchCopyArrayInput("/0")).toHaveProperty("error");

    for (const nonMatch of ["Box", "10", "x", "/", "3000mm", "Move 1,0,0"]) {
      expect(parseSketchCopyArrayInput(nonMatch)).toBeNull();
    }
  });

  it("replaces initial Move+Copy with x4, re-adjusts to /3, and returns to 1 copy with x1", () => {
    const srcMesh = makeMesh("m0", 0);
    const initialCopy = makeMesh("m1", 2);
    const srcCurve = makeCurve("c0", 0);
    const initialCurveCopy = makeCurve("c1", 2);
    const prop: ArchObjectProps = { category: "Slab", level: "L1", baseOffset: 0, topOffset: 0, mark: "S1", comments: "", materialId: "concrete" };
    const archProps: Record<string, ArchObjectProps> = { m0: prop, m1: prop };
    const session = {};

    const rec0: SketchCopyTransformRecord = {
      documentSession: session,
      revision: 1,
      sourceIds: ["m0", "c0"],
      spawnedMeshIds: ["m1"],
      spawnedCurveIds: ["c1"],
      kind: "move",
      translate: [2, 0, 0],
    };

    const s1 = stageSketchCopyArray(rec0, { mode: "multiply", count: 4 }, {
      sceneMeshes: [srcMesh, initialCopy],
      sceneCurves: [srcCurve, initialCurveCopy],
      subdCages: new Map(),
      archPropsMap: archProps,
      blockInstances: [],
      lockedMeshIds: [],
      hiddenMeshIds: [],
      lockedCurveIds: [],
      hiddenCurveIds: [],
    });
    expect(s1.ok).toBe(true);
    if (!s1.ok) return;
    expect(s1.patch.sceneMeshes).toHaveLength(5);
    expect(s1.patch.sceneCurves).toHaveLength(5);
    expect(s1.patch.sceneMeshes.find((m) => m.id === "m1")).toBeUndefined();
    const xs = s1.spawnedMeshIds.map((id) => {
      const m = s1.patch.sceneMeshes.find((x) => x.id === id)!;
      let sum = 0;
      for (const p of m.positions) sum += p[0];
      return sum / m.positions.length;
    });
    expect(xs.map((x) => Math.round(x * 100) / 100)).toEqual([2, 4, 6, 8]);
    for (const id of s1.spawnedMeshIds) expect(s1.patch.archPropsMap[id]).toEqual(prop);

    // Re-adjust live to /3
    const rec1: SketchCopyTransformRecord = {
      ...rec0,
      revision: 2,
      spawnedMeshIds: s1.spawnedMeshIds,
      spawnedCurveIds: s1.spawnedCurveIds,
    };
    const s2 = stageSketchCopyArray(rec1, { mode: "divide", count: 3 }, {
      sceneMeshes: s1.patch.sceneMeshes,
      sceneCurves: s1.patch.sceneCurves,
      subdCages: new Map(s1.patch.subdCages),
      archPropsMap: s1.patch.archPropsMap,
      blockInstances: [],
      lockedMeshIds: [],
      hiddenMeshIds: [],
      lockedCurveIds: [],
      hiddenCurveIds: [],
    });
    expect(s2.ok).toBe(true);
    if (!s2.ok) return;
    expect(s2.patch.sceneMeshes).toHaveLength(4);
    const divXs = s2.spawnedMeshIds.map((id) => {
      const m = s2.patch.sceneMeshes.find((x) => x.id === id)!;
      let sum = 0;
      for (const p of m.positions) sum += p[0];
      return sum / m.positions.length;
    });
    expect(divXs[0]).toBeCloseTo(2 / 3, 5);
    expect(divXs[1]).toBeCloseTo(4 / 3, 5);
    expect(divXs[2]).toBeCloseTo(2, 5);

    // Back to x1
    const rec2: SketchCopyTransformRecord = {
      ...rec1,
      revision: 3,
      spawnedMeshIds: s2.spawnedMeshIds,
      spawnedCurveIds: s2.spawnedCurveIds,
    };
    const s3 = stageSketchCopyArray(rec2, { mode: "multiply", count: 1 }, {
      sceneMeshes: s2.patch.sceneMeshes,
      sceneCurves: s2.patch.sceneCurves,
      subdCages: new Map(s2.patch.subdCages),
      archPropsMap: s2.patch.archPropsMap,
      blockInstances: [],
      lockedMeshIds: [],
      hiddenMeshIds: [],
      lockedCurveIds: [],
      hiddenCurveIds: [],
    });
    expect(s3.ok).toBe(true);
    if (!s3.ok) return;
    expect(s3.patch.sceneMeshes).toHaveLength(2);
    expect(s3.patch.sceneCurves).toHaveLength(2);
  });

  it("builds polar Rotate+Copy offsets for multiply, divide, and 3D rotateAxis", () => {
    const base: SketchCopyTransformRecord = {
      documentSession: {},
      revision: 1,
      sourceIds: ["m0"],
      spawnedMeshIds: ["m1"],
      spawnedCurveIds: [],
      kind: "rotate",
      pivot: [0, 0, 0],
      rotateDegZ: 30,
    };
    expect(buildSketchCopyArrayOffsets(base, { mode: "multiply", count: 3 })).toEqual([
      { pivot: [0, 0, 0], rotateDeg: [0, 0, 30] },
      { pivot: [0, 0, 0], rotateDeg: [0, 0, 60] },
      { pivot: [0, 0, 0], rotateDeg: [0, 0, 90] },
    ]);
    expect(buildSketchCopyArrayOffsets(base, { mode: "divide", count: 3 })).toEqual([
      { pivot: [0, 0, 0], rotateDeg: [0, 0, 10] },
      { pivot: [0, 0, 0], rotateDeg: [0, 0, 20] },
      { pivot: [0, 0, 0], rotateDeg: [0, 0, 30] },
    ]);

    const tilted = buildSketchCopyArrayOffsets(
      { ...base, rotateAxis: [1, 0, 0] },
      { mode: "multiply", count: 2 },
    );
    expect(tilted).toHaveLength(2);
    expect("scaleMatrix" in tilted[0]!).toBe(true);
    expect("scaleMatrix" in tilted[1]!).toBe(true);
  });
});
