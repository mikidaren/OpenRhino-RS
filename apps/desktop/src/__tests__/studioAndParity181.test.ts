import { describe, expect, it } from "vitest";
import * as THREE from "three";
import { buildCatalog, bv, fv, iv, vecPin } from "../core/blueprint/catalog";
import { evaluateV9Node } from "../core/blueprint/v9Eval";
import { gridSurfaceMesh } from "../core/geometry/gapFillR67";
import type { Pt } from "../core/geometry/math";
import {
  DROPPED_CAD_EXTENSIONS,
  bakeProceduralStudioEnvironment,
  createProceduralStudioScene,
  filterSupportedCadFiles,
  isSupportedCadFilename,
  shouldUseStudioEnvironment,
} from "../viewport/studioEnv";
import type { CurveData, PinValue, TriMeshData, Vec3 } from "../types/blueprint";

/* ------------------------------------------------------------------ */
/* Helpers                                                             */
/* ------------------------------------------------------------------ */

/** 10x10 planar grid surface in Z=0 (5x5 vertices, x/y in [0, 10]). */
function planeMesh(): TriMeshData {
  const rows: Pt[][] = [];
  for (let r = 0; r < 5; r += 1) {
    const row: Pt[] = [];
    for (let c = 0; c < 5; c += 1) row.push([c * 2.5, r * 2.5, 0]);
    rows.push(row);
  }
  return gridSurfaceMesh(rows, "Plane10");
}

function curvePin(points: Vec3[]): PinValue {
  const value: CurveData = { points, closed: false, kind: "Polyline" };
  return { kind: "Curve", value };
}

function geomPin(mesh: TriMeshData): PinValue {
  return { kind: "Geometry", value: mesh };
}

function pointsOf(out: Record<string, PinValue> | null, pin = "curve"): Vec3[] {
  const v = out?.[pin];
  if (!v) throw new Error(`missing output pin ${pin}`);
  expect(v.kind).toBe("Curve");
  if (v.kind !== "Curve") throw new Error("unreachable");
  return v.value.points;
}

const FLOATING_LINE: Vec3[] = [
  { x: 1, y: 1, z: 5 },
  { x: 5, y: 5, z: 5 },
  { x: 9, y: 9, z: 5 },
];

/* ------------------------------------------------------------------ */
/* 181-node catalog parity (Wave Q-10)                                 */
/* ------------------------------------------------------------------ */

describe("181-node blueprint catalog parity", () => {
  const catalog = buildCatalog();
  const kinds = catalog.map((s) => s.kind);

  it("contains at least 181 nodes with zero duplicates", () => {
    expect(catalog.length).toBeGreaterThanOrEqual(181);
    expect(new Set(kinds).size).toBe(kinds.length);
  });

  it("adds the 3 Q-10 Curve nodes with exact Q-10A pin names and defaults", () => {
    const project = catalog.find((s) => s.kind === "curve.project_to_srf");
    expect(project?.category).toBe("Curve");
    expect(project?.inputs.map((p) => p.id)).toEqual(["curve", "geometry", "direction", "samples"]);
    expect(project?.inputs.find((p) => p.id === "direction")?.default_value).toEqual(
      vecPin(0, 0, -1),
    );
    expect(project?.inputs.find((p) => p.id === "samples")?.default_value).toEqual(iv(32));
    expect(project?.outputs.map((p) => [p.id, p.pin_type])).toEqual([["curves", "CurveList"]]);

    const pull = catalog.find((s) => s.kind === "curve.pull_to_srf");
    expect(pull?.category).toBe("Curve");
    expect(pull?.inputs.map((p) => p.id)).toEqual(["curve", "geometry", "samples"]);
    expect(pull?.inputs.find((p) => p.id === "samples")?.default_value).toEqual(iv(32));
    expect(pull?.outputs.map((p) => [p.id, p.pin_type])).toEqual([["curve", "Curve"]]);

    const iso = catalog.find((s) => s.kind === "curve.extract_isocurve");
    expect(iso?.category).toBe("Curve");
    expect(iso?.inputs.map((p) => p.id)).toEqual(["geometry", "is_u", "param"]);
    expect(iso?.inputs.find((p) => p.id === "is_u")?.default_value).toEqual(bv(true));
    expect(iso?.inputs.find((p) => p.id === "param")?.default_value).toEqual(fv(0.5));
    expect(iso?.outputs.map((p) => [p.id, p.pin_type])).toEqual([["curve", "Curve"]]);
  });

  it("dispatches all 3 new nodes through the TS evaluator", () => {
    for (const kind of ["curve.project_to_srf", "curve.pull_to_srf", "curve.extract_isocurve"]) {
      expect(evaluateV9Node(kind, {}), kind).not.toBeNull();
    }
  });
});

/* ------------------------------------------------------------------ */
/* curve.pull_to_srf / curve.project_to_srf evaluation                 */
/* ------------------------------------------------------------------ */

describe("curve.pull_to_srf", () => {
  it("pulls a floating curve onto the closest surface points (z = 0 plane)", () => {
    const out = evaluateV9Node("curve.pull_to_srf", {
      curve: curvePin(FLOATING_LINE),
      geometry: geomPin(planeMesh()),
      samples: iv(9),
    });
    const pts = pointsOf(out);
    expect(pts.length).toBeGreaterThanOrEqual(9);
    for (const p of pts) {
      expect(Math.abs(p.z)).toBeLessThan(1e-6);
      expect(p.x).toBeGreaterThanOrEqual(0);
      expect(p.x).toBeLessThanOrEqual(10);
      expect(p.y).toBeGreaterThanOrEqual(0);
      expect(p.y).toBeLessThanOrEqual(10);
    }
    expect(Math.min(...pts.map((p) => p.x))).toBeCloseTo(1, 3);
    expect(Math.max(...pts.map((p) => p.x))).toBeCloseTo(9, 3);
  });

  it("returns an empty curve for an empty surface", () => {
    const out = evaluateV9Node("curve.pull_to_srf", {
      curve: curvePin(FLOATING_LINE),
      geometry: geomPin({ id: "", name: "", layer: "Default", color: [0, 0, 0], positions: [], normals: [], indices: [], edges: [] }),
      samples: iv(8),
    });
    expect(pointsOf(out)).toEqual([]);
  });
});

describe("curve.project_to_srf", () => {
  it("projects a curve along -Z onto the surface as a CurveList", () => {
    const out = evaluateV9Node("curve.project_to_srf", {
      curve: curvePin(FLOATING_LINE),
      geometry: geomPin(planeMesh()),
      direction: vecPin(0, 0, -1),
      samples: iv(9),
    });
    const curvesPin = out?.["curves"];
    expect(curvesPin?.kind).toBe("CurveList");
    if (!curvesPin || curvesPin.kind !== "CurveList") throw new Error("expected CurveList");
    expect(curvesPin.value).toHaveLength(1);
    const pts = (curvesPin.value[0] as CurveData).points;
    expect(pts.length).toBeGreaterThanOrEqual(9);
    for (const p of pts) expect(Math.abs(p.z)).toBeLessThan(1e-6);
    expect(Math.min(...pts.map((p) => p.x))).toBeCloseTo(1, 3);
    expect(Math.max(...pts.map((p) => p.x))).toBeCloseTo(9, 3);
  });

  it("defaults to -Z projection when direction is omitted", () => {
    const out = evaluateV9Node("curve.project_to_srf", {
      curve: curvePin(FLOATING_LINE),
      geometry: geomPin(planeMesh()),
      samples: iv(7),
    });
    const curvesPin = out?.["curves"];
    if (!curvesPin || curvesPin.kind !== "CurveList") throw new Error("expected CurveList");
    const pts = (curvesPin.value[0] as CurveData).points;
    expect(pts.length).toBeGreaterThanOrEqual(2);
    for (const p of pts) expect(Math.abs(p.z)).toBeLessThan(1e-6);
  });
});

/* ------------------------------------------------------------------ */
/* curve.extract_isocurve evaluation                                   */
/* ------------------------------------------------------------------ */

describe("curve.extract_isocurve", () => {
  it("extracts a u-direction iso curve at v = param on a plane grid", () => {
    const out = evaluateV9Node("curve.extract_isocurve", {
      geometry: geomPin(planeMesh()),
      is_u: bv(true),
      param: fv(0.5),
    });
    const pts = pointsOf(out);
    expect(pts.length).toBeGreaterThanOrEqual(2);
    for (const p of pts) expect(Math.abs(p.y - 5)).toBeLessThan(1e-6);
    expect(Math.min(...pts.map((p) => p.x))).toBeCloseTo(0, 3);
    expect(Math.max(...pts.map((p) => p.x))).toBeCloseTo(10, 3);
  });

  it("extracts a v-direction iso curve at u = param on a plane grid", () => {
    const out = evaluateV9Node("curve.extract_isocurve", {
      geometry: geomPin(planeMesh()),
      is_u: bv(false),
      param: fv(0.25),
    });
    const pts = pointsOf(out);
    expect(pts.length).toBeGreaterThanOrEqual(2);
    for (const p of pts) expect(Math.abs(p.x - 2.5)).toBeLessThan(1e-6);
    expect(Math.min(...pts.map((p) => p.y))).toBeCloseTo(0, 3);
    expect(Math.max(...pts.map((p) => p.y))).toBeCloseTo(10, 3);
  });

  it("returns an empty curve for an empty geometry", () => {
    const out = evaluateV9Node("curve.extract_isocurve", {
      geometry: geomPin({ id: "", name: "", layer: "Default", color: [0, 0, 0], positions: [], normals: [], indices: [], edges: [] }),
      is_u: bv(true),
      param: fv(0.5),
    });
    expect(pointsOf(out)).toEqual([]);
  });
});

/* ------------------------------------------------------------------ */
/* Procedural Studio environment                                       */
/* ------------------------------------------------------------------ */

describe("procedural Studio environment", () => {
  it("builds a named light-panel studio scene with HDR panel colors", () => {
    const scene = createProceduralStudioScene();
    const names: string[] = [];
    let meshCount = 0;
    scene.traverse((obj) => {
      if (obj instanceof THREE.Mesh) {
        meshCount += 1;
        names.push(obj.name);
      }
    });
    expect(meshCount).toBeGreaterThanOrEqual(6);
    expect(names).toContain("studio-room");
    expect(names).toContain("studio-key-panel");
    expect(names).toContain("studio-fill-panel");
    expect(names).toContain("studio-top-softbox");
    expect(names).toContain("studio-rim-strip");

    const key = scene.getObjectByName("studio-key-panel") as THREE.Mesh;
    const mat = key.material as THREE.MeshBasicMaterial;
    // HDR luminance (> 1) is what PMREM bakes into environment reflections.
    expect(mat.color.r).toBeGreaterThan(1);
  });

  it("falls back gracefully (null texture) without a renderer", () => {
    expect(bakeProceduralStudioEnvironment(null)).toBeNull();
    expect(bakeProceduralStudioEnvironment(undefined)).toBeNull();
  });

  it("enables the Studio env map only in Rendered / Concept / Shaded modes", () => {
    expect(shouldUseStudioEnvironment("rendered")).toBe(true);
    expect(shouldUseStudioEnvironment("concept")).toBe(true);
    expect(shouldUseStudioEnvironment("shaded")).toBe(true);
    expect(shouldUseStudioEnvironment("wireframe")).toBe(false);
    expect(shouldUseStudioEnvironment("arctic")).toBe(false);
    expect(shouldUseStudioEnvironment("technical")).toBe(false);
  });
});

/* ------------------------------------------------------------------ */
/* CAD drop filename helpers (9 formats)                               */
/* ------------------------------------------------------------------ */

describe("viewport CAD drop helpers", () => {
  it("accepts all 9 supported CAD extensions case-insensitively", () => {
    expect(DROPPED_CAD_EXTENSIONS).toHaveLength(9);
    for (const ext of DROPPED_CAD_EXTENSIONS) {
      expect(isSupportedCadFilename(`model${ext}`), ext).toBe(true);
      expect(isSupportedCadFilename(`MODEL${ext.toUpperCase()}`), ext).toBe(true);
    }
    expect(isSupportedCadFilename("C:\\models\\part.STL")).toBe(true);
    expect(isSupportedCadFilename("assets/chair.glb")).toBe(true);
  });

  it("rejects unsupported or extension-less filenames", () => {
    for (const name of ["model.step", "model.stp", "notes.txt", "model", "model.obj.bak", ""]) {
      expect(isSupportedCadFilename(name), name).toBe(false);
    }
  });

  it("filters dropped files down to supported CAD names", () => {
    const files = [
      { name: "a.obj" },
      { name: "b.txt" },
      { name: "c.GLb" },
      { name: "d.step" },
      { name: "e.3dm" },
    ];
    const kept = filterSupportedCadFiles(files);
    expect(kept.map((f) => f.name)).toEqual(["a.obj", "c.GLb", "e.3dm"]);
  });
});
