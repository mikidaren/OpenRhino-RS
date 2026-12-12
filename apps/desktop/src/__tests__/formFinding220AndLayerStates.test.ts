import { createElement } from "react";
// @ts-expect-error -- Vite ?raw imports have no TS types here (no vite/client types in tsconfig); Vitest resolves the raw App.tsx source.
import rawAppSource from "../App.tsx?raw";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { buildCatalog, bv, fv, iv, sv, vecPin } from "../core/blueprint/catalog";
import { evaluateV9Node } from "../core/blueprint/v9Eval";
import { evaluateGraphLocal } from "../core/blueprint/localEval";
import { getShowcaseBlueprint } from "./fixtures/legacyGraphs";
import {
  ALL_VISIBLE_STATE_NAME,
  BUILT_IN_LAYER_STATE_NAMES,
  STRUCTURE_FOCUS_STATE_NAME,
  LayerStateManager,
  allVisibleState,
  builtInLayerState,
  createLayerState,
  deleteLayerState,
  diffLayerStates,
  getLayerState,
  loadLayerStates,
  normalizeLayerColor,
  persistLayerStates,
  renameLayerState,
  restoreLayerState,
  restoreLayerStateByName,
  saveCurrentLayerState,
  saveLayerState,
  snapshotLayers,
  structureFocusState,
} from "../rhino/layerStates";
import type { LayerStateEntry, LayerStateStorage, SavedLayerState } from "../rhino/layerStates";
import RhinoLayerPanel from "../components/RhinoLayerPanel";
import type { RhinoLayerPanelProps } from "../components/RhinoLayerPanel";
import { emptyMeshData } from "../core/geometry/math";
import type { CurveData, PinValue, TriMeshData, Vec3 } from "../types/blueprint";

/* ------------------------------------------------------------------ */
/* Helpers                                                             */
/* ------------------------------------------------------------------ */

function unwrap(out: Record<string, PinValue> | null): Record<string, PinValue> {
  if (!out) throw new Error("expected evaluator output, got null");
  return out;
}
function geomOf(out: Record<string, PinValue>): TriMeshData {
  const v = out["geometry"];
  if (!v || v.kind !== "Geometry") throw new Error("expected Geometry geometry");
  return v.value;
}
function curvesOf(out: Record<string, PinValue>): CurveData[] {
  const v = out["curves"];
  if (!v || v.kind !== "CurveList") throw new Error("expected CurveList curves");
  return v.value;
}
function floatsOf(out: Record<string, PinValue>, id: string): number[] {
  const v = out[id];
  if (!v || v.kind !== "FloatList") throw new Error(`expected FloatList ${id}`);
  return v.value;
}
function floatOf(out: Record<string, PinValue>, id: string): number {
  const v = out[id];
  if (!v || v.kind !== "Float") throw new Error(`expected Float ${id}`);
  return v.value;
}
function spans(mesh: TriMeshData): { x: number; y: number; z: number } {
  const xs = mesh.positions.map((p) => p[0]);
  const ys = mesh.positions.map((p) => p[1]);
  const zs = mesh.positions.map((p) => p[2]);
  return {
    x: Math.max(...xs) - Math.min(...xs),
    y: Math.max(...ys) - Math.min(...ys),
    z: Math.max(...zs) - Math.min(...zs),
  };
}
function expectFiniteMesh(mesh: TriMeshData): void {
  expect(mesh.indices.length).toBeGreaterThan(0);
  for (const p of mesh.positions) {
    expect(Number.isFinite(p[0]) && Number.isFinite(p[1]) && Number.isFinite(p[2])).toBe(true);
  }
  for (const idx of mesh.indices) {
    expect(idx).toBeGreaterThanOrEqual(0);
    expect(idx).toBeLessThan(mesh.positions.length);
  }
}
function vec3ListPin(values: Vec3[]): PinValue {
  return { kind: "Vec3List", value: values };
}
function curveListPin(values: CurveData[]): PinValue {
  return { kind: "CurveList", value: values };
}
function rectCurve(x0: number, y0: number, x1: number, y1: number, z = 0): CurveData {
  return {
    points: [
      { x: x0, y: y0, z },
      { x: x1, y: y0, z },
      { x: x1, y: y1, z },
      { x: x0, y: y1, z },
    ],
    closed: true,
    kind: "Polyline",
  };
}
function planeMesh(z: number, x0: number, x1: number, y0: number, y1: number): TriMeshData {
  const mesh = emptyMeshData("SkyPlane");
  mesh.positions = [
    [x0, y0, z],
    [x1, y0, z],
    [x1, y1, z],
    [x0, y1, z],
  ];
  mesh.normals = [
    [0, 0, 1],
    [0, 0, 1],
    [0, 0, 1],
    [0, 0, 1],
  ];
  mesh.indices = [0, 1, 2, 0, 2, 3];
  return mesh;
}
function geomPin(mesh: TriMeshData): PinValue {
  return { kind: "Geometry", value: mesh };
}

const NEW_KINDS = [
  "solid.minimal_surface",
  "solid.tensile_membrane",
  "solid.space_frame",
  "solid.louvre_facade",
  "curve.streamlines_2d",
  "curve.medial_axis_2d",
  "math.viewshed_isovist",
  "math.daylight_factor",
] as const;

/* ------------------------------------------------------------------ */
/* Catalog parity (220 nodes, Spec Q-21A pins)                         */
/* ------------------------------------------------------------------ */

describe("Q-21B catalog parity (220 nodes)", () => {
  const catalog = buildCatalog();
  const byKind = new Map(catalog.map((s) => [s.kind, s]));

  it("contains at least 220 nodes with no duplicate kinds", () => {
    expect(catalog.length).toBeGreaterThanOrEqual(220);
    const kinds = catalog.map((s) => s.kind);
    expect(new Set(kinds).size).toBe(kinds.length);
  });

  it("registers each of the 8 new kinds exactly once, pure, in Solid/Curve/Math", () => {
    for (const kind of NEW_KINDS) {
      expect(catalog.filter((s) => s.kind === kind), kind).toHaveLength(1);
      const spec = byKind.get(kind);
      expect(spec?.is_pure, kind).toBe(true);
      const category = kind.startsWith("solid.") ? "Solid" : kind.startsWith("curve.") ? "Curve" : "Math";
      expect(spec?.category, kind).toBe(category);
      expect(evaluateV9Node(kind, {}), kind).not.toBeNull();
    }
    expect(evaluateV9Node("solid.form_finding_unknown", {})).toBeNull();
  });

  it("pins solid.minimal_surface exactly as Spec A (gyroid/8.0/1.5/10/0.0)", () => {
    const spec = byKind.get("solid.minimal_surface");
    expect(spec?.title).toBe("TPMS Minimal Surface");
    expect(spec?.inputs.map((p) => p.id)).toEqual(["kind", "size", "periods", "resolution", "iso_level"]);
    expect(spec?.inputs.map((p) => p.pin_type)).toEqual(["String", "Float", "Float", "Int", "Float"]);
    expect(spec?.inputs[0]?.default_value).toEqual(sv("gyroid"));
    expect(spec?.inputs[1]?.default_value).toEqual(fv(8.0));
    expect(spec?.inputs[2]?.default_value).toEqual(fv(1.5));
    expect(spec?.inputs[3]?.default_value).toEqual(iv(10));
    expect(spec?.inputs[4]?.default_value).toEqual(fv(0.0));
    expect(spec?.outputs.map((p) => p.id)).toEqual(["geometry"]);
    expect(spec?.outputs[0]?.pin_type).toBe("Geometry");
  });

  it("pins solid.tensile_membrane exactly as Spec A (12/10/12/10/5/1/-0.08/40)", () => {
    const spec = byKind.get("solid.tensile_membrane");
    expect(spec?.inputs.map((p) => p.id)).toEqual([
      "width", "depth", "nx", "ny", "high_z", "low_z", "load_z", "iterations",
    ]);
    expect(spec?.inputs.map((p) => p.pin_type)).toEqual([
      "Float", "Float", "Int", "Int", "Float", "Float", "Float", "Int",
    ]);
    expect(spec?.inputs[0]?.default_value).toEqual(fv(12.0));
    expect(spec?.inputs[1]?.default_value).toEqual(fv(10.0));
    expect(spec?.inputs[4]?.default_value).toEqual(fv(5.0));
    expect(spec?.inputs[5]?.default_value).toEqual(fv(1.0));
    expect(spec?.inputs[6]?.default_value).toEqual(fv(-0.08));
    expect(spec?.inputs[7]?.default_value).toEqual(iv(40));
    expect(spec?.outputs.map((p) => p.id)).toEqual(["geometry"]);
  });

  it("pins solid.space_frame exactly as Spec A (16/12/1.8/6/4/0.1)", () => {
    const spec = byKind.get("solid.space_frame");
    expect(spec?.inputs.map((p) => p.id)).toEqual([
      "width", "depth", "depth_z", "nx", "ny", "member_radius",
    ]);
    expect(spec?.inputs.map((p) => p.pin_type)).toEqual(["Float", "Float", "Float", "Int", "Int", "Float"]);
    expect(spec?.inputs[0]?.default_value).toEqual(fv(16.0));
    expect(spec?.inputs[1]?.default_value).toEqual(fv(12.0));
    expect(spec?.inputs[2]?.default_value).toEqual(fv(1.8));
    expect(spec?.inputs[3]?.default_value).toEqual(iv(6));
    expect(spec?.inputs[4]?.default_value).toEqual(iv(4));
    expect(spec?.inputs[5]?.default_value).toEqual(fv(0.1));
    expect(spec?.outputs.map((p) => p.id)).toEqual(["geometry"]);
  });

  it("pins solid.louvre_facade exactly as Spec A (14/6/14/0.45/sun/true)", () => {
    const spec = byKind.get("solid.louvre_facade");
    expect(spec?.inputs.map((p) => p.id)).toEqual([
      "width", "height", "count", "blade_depth", "sun_dir", "horizontal",
    ]);
    expect(spec?.inputs.map((p) => p.pin_type)).toEqual(["Float", "Float", "Int", "Float", "Vec3", "Bool"]);
    expect(spec?.inputs[0]?.default_value).toEqual(fv(14.0));
    expect(spec?.inputs[1]?.default_value).toEqual(fv(6.0));
    expect(spec?.inputs[2]?.default_value).toEqual(iv(14));
    expect(spec?.inputs[3]?.default_value).toEqual(fv(0.45));
    expect(spec?.inputs[4]?.default_value).toEqual(vecPin(0.5, -0.5, 1.0));
    expect(spec?.inputs[5]?.default_value).toEqual(bv(true));
    expect(spec?.outputs.map((p) => p.id)).toEqual(["geometry"]);
  });

  it("pins curve.streamlines_2d and curve.medial_axis_2d exactly as Spec A", () => {
    const stream = byKind.get("curve.streamlines_2d");
    expect(stream?.inputs.map((p) => p.id)).toEqual(["attractors", "seeds", "step_size", "steps", "vortex"]);
    expect(stream?.inputs.map((p) => p.pin_type)).toEqual(["Vec3List", "Vec3List", "Float", "Int", "Float"]);
    expect(stream?.inputs[0]?.default_value).toEqual({ kind: "Vec3List", value: [] });
    expect(stream?.inputs[2]?.default_value).toEqual(fv(0.4));
    expect(stream?.inputs[3]?.default_value).toEqual(iv(24));
    expect(stream?.inputs[4]?.default_value).toEqual(fv(0.5));
    expect(stream?.outputs.map((p) => p.id)).toEqual(["curves"]);
    const medial = byKind.get("curve.medial_axis_2d");
    expect(medial?.inputs.map((p) => p.id)).toEqual(["curve", "resolution"]);
    expect(medial?.inputs[0]?.pin_type).toBe("Curve");
    expect(medial?.inputs[1]?.default_value).toEqual(iv(14));
    expect(medial?.outputs.map((p) => p.id)).toEqual(["curves"]);
  });

  it("pins math.viewshed_isovist and math.daylight_factor exactly as Spec A", () => {
    const iso = byKind.get("math.viewshed_isovist");
    expect(iso?.inputs.map((p) => p.id)).toEqual(["observer", "obstacles", "max_radius", "rays"]);
    expect(iso?.inputs[0]?.default_value).toEqual(vecPin(0, 0, 0));
    expect(iso?.inputs[2]?.default_value).toEqual(fv(15.0));
    expect(iso?.inputs[3]?.default_value).toEqual(iv(72));
    expect(iso?.outputs.map((p) => p.id)).toEqual(["curve", "area", "perimeter", "compactness"]);
    expect(iso?.outputs[0]?.pin_type).toBe("Curve");
    const day = byKind.get("math.daylight_factor");
    expect(day?.inputs.map((p) => p.id)).toEqual(["points", "context", "sky_rays"]);
    expect(day?.inputs[2]?.default_value).toEqual(iv(32));
    expect(day?.outputs.map((p) => p.id)).toEqual(["values", "average"]);
    expect(day?.outputs[0]?.pin_type).toBe("FloatList");
  });
});

/* ------------------------------------------------------------------ */
/* solid.minimal_surface (TPMS marching tetrahedra)                    */
/* ------------------------------------------------------------------ */

describe("solid.minimal_surface evaluation", () => {
  it("builds a finite default gyroid isosurface spanning the cube", () => {
    const mesh = geomOf(unwrap(evaluateV9Node("solid.minimal_surface", {})));
    expectFiniteMesh(mesh);
    const s = spans(mesh);
    expect(s.x).toBeGreaterThan(4);
    expect(s.x).toBeLessThanOrEqual(8.001);
    expect(s.y).toBeGreaterThan(4);
    expect(s.z).toBeGreaterThan(4);
  });

  it("builds Schwarz-P and Schwarz-D surfaces distinct from the gyroid", () => {
    const gyroid = geomOf(unwrap(evaluateV9Node("solid.minimal_surface", { kind: sv("gyroid") })));
    const schwarzP = geomOf(unwrap(evaluateV9Node("solid.minimal_surface", { kind: sv("schwarz_p") })));
    const schwarzD = geomOf(unwrap(evaluateV9Node("solid.minimal_surface", { kind: sv("diamond") })));
    expectFiniteMesh(schwarzP);
    expectFiniteMesh(schwarzD);
    expect(schwarzP.indices.length).not.toBe(gyroid.indices.length);
    expect(schwarzD.indices.length).not.toBe(gyroid.indices.length);
  });

  it("falls back to the gyroid field for unknown kinds", () => {
    const gyroid = geomOf(unwrap(evaluateV9Node("solid.minimal_surface", { kind: sv("gyroid") })));
    const unknown = geomOf(unwrap(evaluateV9Node("solid.minimal_surface", { kind: sv("bogus") })));
    expect(unknown.indices.length).toBe(gyroid.indices.length);
    expect(unknown.positions.length).toBe(gyroid.positions.length);
  });

  it("returns an empty mesh when iso_level lies outside the field range", () => {
    const mesh = geomOf(unwrap(evaluateV9Node("solid.minimal_surface", { iso_level: fv(10) })));
    expect(mesh.indices.length).toBe(0);
  });

  it("refines the surface as resolution grows and is deterministic", () => {
    const coarse = geomOf(unwrap(evaluateV9Node("solid.minimal_surface", { resolution: iv(6) })));
    const fine = geomOf(unwrap(evaluateV9Node("solid.minimal_surface", { resolution: iv(16) })));
    expect(fine.indices.length).toBeGreaterThan(coarse.indices.length);
    const again = geomOf(unwrap(evaluateV9Node("solid.minimal_surface", {})));
    const first = geomOf(unwrap(evaluateV9Node("solid.minimal_surface", {})));
    expect(again.indices.length).toBe(first.indices.length);
    expect(again.positions[0]).toEqual(first.positions[0]);
  });

  it("scales the bounding cube with size", () => {
    const small = geomOf(unwrap(evaluateV9Node("solid.minimal_surface", { size: fv(4) })));
    const big = geomOf(unwrap(evaluateV9Node("solid.minimal_surface", { size: fv(12) })));
    expect(spans(big).x).toBeGreaterThan(spans(small).x * 2);
    expect(spans(small).x).toBeLessThanOrEqual(4.001);
  });
});

/* ------------------------------------------------------------------ */
/* solid.tensile_membrane (Laplacian relaxation)                       */
/* ------------------------------------------------------------------ */

describe("solid.tensile_membrane evaluation", () => {
  it("builds a finite membrane spanning width x depth by default", () => {
    const mesh = geomOf(unwrap(evaluateV9Node("solid.tensile_membrane", {})));
    expectFiniteMesh(mesh);
    const s = spans(mesh);
    expect(s.x).toBeCloseTo(12, 5);
    expect(s.y).toBeCloseTo(10, 5);
    expect(s.z).toBeGreaterThan(3);
  });

  it("pins alternating high/low corners", () => {
    const mesh = geomOf(unwrap(evaluateV9Node("solid.tensile_membrane", {})));
    const at = (x: number, y: number): number => {
      const p = mesh.positions.find((q) => Math.abs(q[0] - x) < 1e-9 && Math.abs(q[1] - y) < 1e-9);
      if (!p) throw new Error(`corner ${x},${y} missing`);
      return p[2];
    };
    expect(at(-6, -5)).toBeCloseTo(5, 9);
    expect(at(6, -5)).toBeCloseTo(1, 9);
    expect(at(6, 5)).toBeCloseTo(5, 9);
    expect(at(-6, 5)).toBeCloseTo(1, 9);
  });

  it("stays on the bilinear saddle at load_z 0 and sags under negative load", () => {
    const centerAvg = (load: number): number => {
      const mesh = geomOf(unwrap(evaluateV9Node("solid.tensile_membrane", {
        load_z: fv(load),
        iterations: iv(40),
      })));
      const near = mesh.positions.filter((p) => Math.abs(p[0]) < 0.6 && Math.abs(p[1]) < 0.6);
      expect(near.length).toBeGreaterThan(0);
      return near.reduce((sum, p) => sum + p[2], 0) / near.length;
    };
    expect(centerAvg(0)).toBeCloseTo(3, 6);
    expect(centerAvg(-3)).toBeLessThan(centerAvg(0) - 0.05);
  });

  it("clamps tiny grids and huge iteration counts to finite geometry", () => {
    const mesh = geomOf(unwrap(evaluateV9Node("solid.tensile_membrane", {
      nx: iv(1),
      ny: iv(1),
      iterations: iv(9999),
    })));
    expectFiniteMesh(mesh);
    expect(spans(mesh).x).toBeCloseTo(12, 5);
  });
});

/* ------------------------------------------------------------------ */
/* solid.space_frame (double-layer truss)                              */
/* ------------------------------------------------------------------ */

describe("solid.space_frame evaluation", () => {
  it("builds a finite frame spanning width/depth/depth_z by default", () => {
    const mesh = geomOf(unwrap(evaluateV9Node("solid.space_frame", {})));
    expectFiniteMesh(mesh);
    const s = spans(mesh);
    expect(s.x).toBeGreaterThan(15.8);
    expect(s.x).toBeLessThan(16.3);
    expect(s.y).toBeGreaterThan(11.8);
    expect(s.y).toBeLessThan(12.3);
    expect(s.z).toBeGreaterThan(1.8);
    expect(s.z).toBeLessThan(2.2);
  });

  it("grows triangle count with nx divisions", () => {
    const few = geomOf(unwrap(evaluateV9Node("solid.space_frame", { nx: iv(2) })));
    const many = geomOf(unwrap(evaluateV9Node("solid.space_frame", { nx: iv(8) })));
    expect(many.indices.length).toBeGreaterThan(few.indices.length * 2);
  });

  it("thickens members with member_radius", () => {
    const slim = geomOf(unwrap(evaluateV9Node("solid.space_frame", { member_radius: fv(0.05) })));
    const fat = geomOf(unwrap(evaluateV9Node("solid.space_frame", { member_radius: fv(0.4) })));
    expect(spans(fat).z).toBeGreaterThan(spans(slim).z + 0.4);
    expect(fat.indices.length).toBe(slim.indices.length);
  });
});

/* ------------------------------------------------------------------ */
/* solid.louvre_facade (sun-tracking blades)                           */
/* ------------------------------------------------------------------ */

describe("solid.louvre_facade evaluation", () => {
  it("builds a finite facade spanning width x height by default", () => {
    const mesh = geomOf(unwrap(evaluateV9Node("solid.louvre_facade", {})));
    expectFiniteMesh(mesh);
    const s = spans(mesh);
    expect(s.x).toBeCloseTo(14, 5);
    expect(s.z).toBeGreaterThan(5.5);
    expect(s.z).toBeLessThan(6.5);
  });

  it("tilts horizontal blades flatter toward an overhead sun than a frontal sun", () => {
    const overhead = geomOf(unwrap(evaluateV9Node("solid.louvre_facade", {
      horizontal: bv(true),
      sun_dir: vecPin(0, 0, 1),
    })));
    const frontal = geomOf(unwrap(evaluateV9Node("solid.louvre_facade", {
      horizontal: bv(true),
      sun_dir: vecPin(0, -1, 0),
    })));
    expect(spans(overhead).y).toBeGreaterThan(spans(frontal).y * 3);
  });

  it("builds vertical blades spanning the height in vertical mode", () => {
    const mesh = geomOf(unwrap(evaluateV9Node("solid.louvre_facade", {
      horizontal: bv(false),
      sun_dir: vecPin(0, -1, 0),
    })));
    expectFiniteMesh(mesh);
    const s = spans(mesh);
    // Blade centres step across the width, so the envelope is one cell
    // narrower than the nominal width (plus blade thickness).
    expect(s.x).toBeGreaterThan(13);
    expect(s.x).toBeLessThan(14.1);
    expect(s.z).toBeCloseTo(6, 5);
  });

  it("scales plate count with count and clamps count 0 to one blade", () => {
    const two = geomOf(unwrap(evaluateV9Node("solid.louvre_facade", { count: iv(2) })));
    const fourteen = geomOf(unwrap(evaluateV9Node("solid.louvre_facade", { count: iv(14) })));
    expect(fourteen.indices.length).toBe(two.indices.length * 7);
    const one = geomOf(unwrap(evaluateV9Node("solid.louvre_facade", { count: iv(0) })));
    expect(one.indices.length).toBe(36);
  });
});

/* ------------------------------------------------------------------ */
/* curve.streamlines_2d (RK2 midpoint)                                 */
/* ------------------------------------------------------------------ */

describe("curve.streamlines_2d evaluation", () => {
  it("emits the default seed streamlines with steps+1 points each", () => {
    const curves = curvesOf(unwrap(evaluateV9Node("curve.streamlines_2d", {})));
    expect(curves).toHaveLength(3);
    for (const c of curves) {
      expect(c.points).toHaveLength(25);
      expect(c.closed).toBe(false);
    }
  });

  it("integrates the uniform field in +X when there are no attractors and vortex is 0", () => {
    const curves = curvesOf(unwrap(evaluateV9Node("curve.streamlines_2d", {
      seeds: vec3ListPin([{ x: 0, y: 0, z: 0 }]),
      step_size: fv(0.5),
      steps: iv(4),
      vortex: fv(0),
    })));
    expect(curves).toHaveLength(1);
    const pts = (curves[0] as CurveData).points;
    expect(pts[pts.length - 1]?.x).toBeCloseTo(2, 9);
    expect(pts.every((p) => p.y === 0)).toBe(true);
  });

  it("moves seeds toward a radial attractor", () => {
    const curves = curvesOf(unwrap(evaluateV9Node("curve.streamlines_2d", {
      attractors: vec3ListPin([{ x: 5, y: 0, z: 0 }]),
      seeds: vec3ListPin([{ x: 0, y: 0, z: 0 }]),
      step_size: fv(0.4),
      steps: iv(10),
      vortex: fv(0),
    })));
    const pts = (curves[0] as CurveData).points;
    const last = pts[pts.length - 1];
    expect(last).toBeDefined();
    expect(Math.hypot(5 - (last as Vec3).x, (last as Vec3).y)).toBeLessThan(5);
    expect((last as Vec3).x).toBeGreaterThan(0.3);
  });

  it("rotates seeds around the origin under a pure vortex field", () => {
    const curves = curvesOf(unwrap(evaluateV9Node("curve.streamlines_2d", {
      seeds: vec3ListPin([{ x: 2, y: 0, z: 0 }]),
      step_size: fv(0.4),
      steps: iv(5),
      vortex: fv(1),
    })));
    const pts = (curves[0] as CurveData).points;
    // Tangential (clockwise) motion: the seed leaves the +X axis sideways.
    expect(Math.abs((pts[1] as Vec3).y)).toBeGreaterThan(0.05);
    expect((pts[1] as Vec3).x).toBeLessThan(2);
  });

  it("advances the endpoint proportionally to step_size", () => {
    const at = (step: number): Vec3 => {
      const curves = curvesOf(unwrap(evaluateV9Node("curve.streamlines_2d", {
        seeds: vec3ListPin([{ x: 0, y: 0, z: 3 }]),
        step_size: fv(step),
        steps: iv(3),
        vortex: fv(0),
      })));
      const pts = (curves[0] as CurveData).points;
      return pts[pts.length - 1] as Vec3;
    };
    expect(at(1).x).toBeCloseTo(3, 9);
    expect(at(0.5).x).toBeCloseTo(1.5, 9);
    expect(at(1).z).toBe(3);
  });
});

/* ------------------------------------------------------------------ */
/* curve.medial_axis_2d (distance-ridge skeleton)                      */
/* ------------------------------------------------------------------ */

describe("curve.medial_axis_2d evaluation", () => {
  it("extracts a centerline spine from a rectangle", () => {
    const curves = curvesOf(unwrap(evaluateV9Node("curve.medial_axis_2d", {
      curve: { kind: "Curve", value: rectCurve(0, 0, 10, 4) },
      resolution: iv(14),
    })));
    expect(curves.length).toBeGreaterThan(0);
    const all = curves.flatMap((c) => c.points);
    expect(all.length).toBeGreaterThanOrEqual(5);
    // The horizontal spine runs along y = 2 through the middle of the rect.
    expect(all.some((p) => Math.abs(p.x - 5) <= 0.8 && Math.abs(p.y - 2) <= 0.8)).toBe(true);
    expect(all.every((p) => p.x >= 0 && p.x <= 10 && p.y >= 0 && p.y <= 4)).toBe(true);
  });

  it("returns no curves for an empty polygon", () => {
    const curves = curvesOf(unwrap(evaluateV9Node("curve.medial_axis_2d", {})));
    expect(curves).toEqual([]);
  });

  it("passes through the center of a square", () => {
    const curves = curvesOf(unwrap(evaluateV9Node("curve.medial_axis_2d", {
      curve: { kind: "Curve", value: rectCurve(0, 0, 6, 6) },
      resolution: iv(14),
    })));
    const all = curves.flatMap((c) => c.points);
    expect(all.some((p) => Math.abs(p.x - 3) <= 0.8 && Math.abs(p.y - 3) <= 0.8)).toBe(true);
  });

  it("stays finite at the clamped resolution bounds", () => {
    for (const res of [1, 32, 999]) {
      const curves = curvesOf(unwrap(evaluateV9Node("curve.medial_axis_2d", {
        curve: { kind: "Curve", value: rectCurve(0, 0, 10, 4) },
        resolution: iv(res),
      })));
      expect(curves.length).toBeGreaterThan(0);
      for (const c of curves) {
        for (const p of c.points) expect(Number.isFinite(p.x + p.y + p.z)).toBe(true);
      }
    }
  });
});

/* ------------------------------------------------------------------ */
/* math.viewshed_isovist (radial ray casting)                          */
/* ------------------------------------------------------------------ */

describe("math.viewshed_isovist evaluation", () => {
  it("returns a circular isovist with unit compactness when unobstructed", () => {
    const out = unwrap(evaluateV9Node("math.viewshed_isovist", {}));
    const curvePin = out["curve"];
    if (!curvePin || curvePin.kind !== "Curve") throw new Error("expected Curve curve");
    expect(curvePin.value.closed).toBe(true);
    expect(curvePin.value.points).toHaveLength(72);
    // Inscribed 72-gon area sits just under the true circle area.
    expect(floatOf(out, "area")).toBeGreaterThan(Math.PI * 225 * 0.99);
    expect(floatOf(out, "area")).toBeLessThan(Math.PI * 225);
    expect(floatOf(out, "compactness")).toBeGreaterThan(0.95);
    expect(floatOf(out, "compactness")).toBeLessThanOrEqual(1.001);
    expect(floatOf(out, "perimeter")).toBeCloseTo(2 * Math.PI * 15, 0);
  });

  it("truncates rays at an obstacle wall and shrinks the area", () => {
    const wall: CurveData = { points: [{ x: 5, y: -2, z: 0 }, { x: 5, y: 2, z: 0 }], closed: false, kind: "Polyline" };
    const out = unwrap(evaluateV9Node("math.viewshed_isovist", {
      obstacles: curveListPin([wall]),
    }));
    const curvePin = out["curve"];
    if (!curvePin || curvePin.kind !== "Curve") throw new Error("expected Curve curve");
    expect(curvePin.value.points[0]?.x).toBeCloseTo(5, 6);
    expect(floatOf(out, "area")).toBeLessThan(Math.PI * 225);
  });

  it("clamps the ray count to at least 16", () => {
    const out = unwrap(evaluateV9Node("math.viewshed_isovist", { rays: iv(1) }));
    const curvePin = out["curve"];
    if (!curvePin || curvePin.kind !== "Curve") throw new Error("expected Curve curve");
    expect(curvePin.value.points).toHaveLength(16);
  });

  it("scales area with max_radius squared around an offset observer", () => {
    const out = unwrap(evaluateV9Node("math.viewshed_isovist", {
      observer: vecPin(10, 20, 3),
      max_radius: fv(5),
      rays: iv(72),
    }));
    expect(floatOf(out, "area")).toBeCloseTo(Math.PI * 25, 0);
    const curvePin = out["curve"];
    if (!curvePin || curvePin.kind !== "Curve") throw new Error("expected Curve curve");
    expect(curvePin.value.points.every((p) => p.z === 3)).toBe(true);
  });
});

/* ------------------------------------------------------------------ */
/* math.daylight_factor (Fibonacci sky view factor)                    */
/* ------------------------------------------------------------------ */

describe("math.daylight_factor evaluation", () => {
  it("returns all 1.0 with no context geometry", () => {
    const out = unwrap(evaluateV9Node("math.daylight_factor", {
      points: vec3ListPin([{ x: 0, y: 0, z: 0 }, { x: 3, y: 4, z: 1 }]),
    }));
    expect(floatsOf(out, "values")).toEqual([1, 1]);
    expect(floatOf(out, "average")).toBe(1);
  });

  it("returns ~0 under a full overhead sky plane", () => {
    const out = unwrap(evaluateV9Node("math.daylight_factor", {
      points: vec3ListPin([{ x: 0, y: 0, z: 0 }]),
      context: geomPin(planeMesh(5, -1000, 1000, -1000, 1000)),
      sky_rays: iv(32),
    }));
    const values = floatsOf(out, "values");
    expect(values).toHaveLength(1);
    expect(values[0]).toBeLessThan(0.05);
    expect(floatOf(out, "average")).toBe(values[0] as number);
  });

  it("lowers the sky view factor only beneath an overhead disc", () => {
    const disc = planeMesh(5, -2, 2, -2, 2);
    const out = unwrap(evaluateV9Node("math.daylight_factor", {
      points: vec3ListPin([{ x: 0, y: 0, z: 0 }, { x: 50, y: 0, z: 0 }]),
      context: geomPin(disc),
      sky_rays: iv(64),
    }));
    const values = floatsOf(out, "values");
    expect(values).toHaveLength(2);
    expect(values[0]).toBeLessThan(1);
    expect(values[1]).toBe(1);
    expect(values[0]).toBeLessThan(values[1] as number);
  });

  it("returns empty values and zero average for no points", () => {
    const out = unwrap(evaluateV9Node("math.daylight_factor", {}));
    expect(floatsOf(out, "values")).toEqual([]);
    expect(floatOf(out, "average")).toBe(0);
  });

  it("keeps every value inside [0, 1] under clamped ray counts", () => {
    const out = unwrap(evaluateV9Node("math.daylight_factor", {
      points: vec3ListPin([{ x: 0, y: 0, z: 0 }]),
      context: geomPin(planeMesh(5, -2, 2, -2, 2)),
      sky_rays: iv(9999),
    }));
    const values = floatsOf(out, "values");
    expect(values).toHaveLength(1);
    expect(values[0]).toBeGreaterThanOrEqual(0);
    expect(values[0]).toBeLessThanOrEqual(1);
  });
});

/* ------------------------------------------------------------------ */
/* Rhino 9 Layer State Manager (pure functions)                        */
/* ------------------------------------------------------------------ */

function sampleLayers(): LayerStateEntry[] {
  return [
    { name: "Default", visible: true, locked: false, color: "#FFFFFF" },
    { name: "Structure", visible: false, locked: true, color: "rgb(255, 0, 0)" },
    { name: "Glazing", visible: true, locked: false, color: "#0f0" },
  ];
}

describe("layerStates pure functions", () => {
  it("normalizes colors to #rrggbb", () => {
    expect(normalizeLayerColor("#ABC")).toBe("#aabbcc");
    expect(normalizeLayerColor("#A1B2C3")).toBe("#a1b2c3");
    expect(normalizeLayerColor("rgb(10, 20, 30)")).toBe("#0a141e");
    expect(normalizeLayerColor("nonsense")).toBe("#aab6c2");
  });

  it("snapshots deep copies with normalized colors, isolated from the source", () => {
    const source = sampleLayers();
    const snap = snapshotLayers(source);
    expect(snap[1]?.color).toBe("#ff0000");
    expect(snap[2]?.color).toBe("#00ff00");
    source[0]!.visible = false;
    expect(snap[0]?.visible).toBe(true);
    snap[0]!.name = "Mutated";
    expect(source[0]?.name).toBe("Default");
  });

  it("upserts saved states case-insensitively, replacing in place", () => {
    let states: SavedLayerState[] = [];
    states = saveCurrentLayerState(states, "My State", sampleLayers(), 100);
    states = saveCurrentLayerState(states, "Other", sampleLayers(), 200);
    states = saveCurrentLayerState(
      states,
      "my state",
      [{ name: "Default", visible: false, locked: false, color: "#000000" }],
      300,
    );
    expect(states.map((s) => s.name)).toEqual(["my state", "Other"]);
    expect(states[0]?.createdAt).toBe(300);
    expect(states[0]?.layers).toHaveLength(1);
  });

  it("deletes states case-insensitively and tolerates missing names", () => {
    const states = saveCurrentLayerState([], "Alpha", sampleLayers());
    expect(deleteLayerState(states, "alpha")).toEqual([]);
    expect(deleteLayerState(states, "Missing")).toEqual(states);
  });

  it("renames states but refuses empty names and collisions", () => {
    let states = saveCurrentLayerState([], "Alpha", sampleLayers());
    states = saveCurrentLayerState(states, "Beta", sampleLayers());
    expect(renameLayerState(states, "Alpha", "Gamma").map((s) => s.name)).toEqual(["Gamma", "Beta"]);
    expect(renameLayerState(states, "Alpha", "beta").map((s) => s.name)).toEqual(["Alpha", "Beta"]);
    expect(renameLayerState(states, "Alpha", "  ").map((s) => s.name)).toEqual(["Alpha", "Beta"]);
    expect(renameLayerState(states, "Missing", "Gamma")).toEqual(states);
  });

  it("restores saved visibility/lock/color onto current layers, keeping current casing", () => {
    const saved = createLayerState("Snap", [
      { name: "default", visible: false, locked: true, color: "#112233" },
      { name: "NewLayer", visible: true, locked: false, color: "#445566" },
    ]);
    const restored = restoreLayerState(saved, sampleLayers());
    expect(restored[0]).toEqual({ name: "Default", visible: false, locked: true, color: "#112233" });
    expect(restored[1]).toEqual({ name: "Structure", visible: false, locked: true, color: "#ff0000" });
    expect(restored[3]).toEqual({ name: "NewLayer", visible: true, locked: false, color: "#445566" });
    expect(restoreLayerStateByName([], "Nope", sampleLayers())).toBeNull();
    expect(restoreLayerStateByName([saved], "snap", sampleLayers())).toEqual(restored);
  });

  it("diffs changed fields plus added and removed layers", () => {
    const before = sampleLayers();
    const after: LayerStateEntry[] = [
      { name: "Default", visible: false, locked: true, color: "#ffffff" },
      { name: "Structure", visible: false, locked: true, color: "#ff0000" },
      { name: "NewOne", visible: true, locked: false, color: "#010203" },
    ];
    const diff = diffLayerStates(before, after);
    expect(diff.map((d) => d.name)).toEqual(["Default", "Glazing", "NewOne"]);
    expect(diff[0]?.fields).toEqual(["visible", "locked"]);
    expect(diff[1]?.before?.name).toBe("Glazing");
    expect(diff[1]?.after).toBeNull();
    expect(diff[2]?.before).toBeNull();
    expect(diffLayerStates(before, before)).toEqual([]);
  });

  it("builds the All Visible preset with colors preserved", () => {
    const preset = allVisibleState(sampleLayers(), 42);
    expect(preset.name).toBe(ALL_VISIBLE_STATE_NAME);
    expect(preset.layers.every((l) => l.visible && !l.locked)).toBe(true);
    expect(preset.layers[1]?.color).toBe("#ff0000");
    expect(builtInLayerState("all visible", sampleLayers())?.name).toBe(ALL_VISIBLE_STATE_NAME);
  });

  it("builds the Structure Focus preset around structure-like layers", () => {
    const preset = structureFocusState(sampleLayers());
    expect(preset.name).toBe(STRUCTURE_FOCUS_STATE_NAME);
    const byName = new Map(preset.layers.map((l) => [l.name, l]));
    expect(byName.get("Structure")).toEqual({ name: "Structure", visible: true, locked: false, color: "#ff0000" });
    expect(byName.get("Glazing")?.visible).toBe(false);
    expect(byName.get("Glazing")?.locked).toBe(true);
    expect(builtInLayerState("Structure Focus", sampleLayers())?.name).toBe(STRUCTURE_FOCUS_STATE_NAME);
  });

  it("falls back to Default in Structure Focus when nothing matches", () => {
    const preset = structureFocusState([
      { name: "Default", visible: false, locked: true, color: "#101010" },
      { name: "Notes", visible: true, locked: false, color: "#202020" },
    ]);
    expect(preset.layers[0]).toEqual({ name: "Default", visible: true, locked: false, color: "#101010" });
    expect(preset.layers[1]?.visible).toBe(false);
  });

  it("exposes exactly the two built-in preset names and rejects unknown presets", () => {
    expect(BUILT_IN_LAYER_STATE_NAMES).toEqual(["All Visible", "Structure Focus"]);
    expect(builtInLayerState("Everything", sampleLayers())).toBeNull();
  });

  it("round-trips through the LayerStateManager class", () => {
    const manager = new LayerStateManager(null, []);
    manager.save("Work", sampleLayers(), 7);
    expect(manager.names()).toEqual(["Work"]);
    expect(manager.get("work")?.createdAt).toBe(7);
    const restored = manager.restore("Work", [
      { name: "Default", visible: true, locked: false, color: "#000000" },
    ]);
    expect(restored?.[0]?.color).toBe("#ffffff");
    expect(manager.restore("Structure Focus", sampleLayers())?.[1]?.visible).toBe(true);
    manager.rename("Work", "Play");
    expect(manager.names()).toEqual(["Play"]);
    expect(manager.diffByName("Play", "Missing")).toBeNull();
    manager.delete("play");
    expect(manager.names()).toEqual([]);
  });
});

/* ------------------------------------------------------------------ */
/* Layer state persistence                                             */
/* ------------------------------------------------------------------ */

class FakeStorage implements LayerStateStorage {
  readonly data = new Map<string, string>();
  getItem(key: string): string | null {
    return this.data.get(key) ?? null;
  }
  setItem(key: string, value: string): void {
    this.data.set(key, value);
  }
}

describe("layerStates persistence", () => {
  it("round-trips saved states through storage", () => {
    const storage = new FakeStorage();
    const states = saveCurrentLayerState([], "Persisted", sampleLayers(), 99);
    expect(persistLayerStates(states, storage)).toBe(true);
    const loaded = loadLayerStates(storage);
    expect(loaded).toHaveLength(1);
    expect(loaded[0]?.name).toBe("Persisted");
    expect(loaded[0]?.layers[1]?.color).toBe("#ff0000");
    expect(loaded[0]?.createdAt).toBe(99);
  });

  it("returns [] for corrupt JSON and non-array payloads", () => {
    const storage = new FakeStorage();
    storage.setItem("openrhino.layerStates.v1", "{not json");
    expect(loadLayerStates(storage)).toEqual([]);
    storage.setItem("openrhino.layerStates.v1", JSON.stringify({ nope: true }));
    expect(loadLayerStates(storage)).toEqual([]);
  });

  it("sanitizes malformed entries on load", () => {
    const storage = new FakeStorage();
    storage.setItem(
      "openrhino.layerStates.v1",
      JSON.stringify([
        { name: "  ", layers: [] },
        { name: "Kept", createdAt: "soon", layers: [{ name: "Default", visible: 1, color: "rgb(1,2,3)" }, { nope: 1 }] },
        "garbage",
      ]),
    );
    const loaded = loadLayerStates(storage);
    expect(loaded).toHaveLength(1);
    expect(loaded[0]?.name).toBe("Kept");
    expect(loaded[0]?.layers).toEqual([{ name: "Default", visible: true, locked: false, color: "#010203" }]);
  });

  it("reports failure instead of throwing when storage writes throw", () => {
    const throwing: LayerStateStorage = {
      getItem: () => null,
      setItem: () => {
        throw new Error("quota exceeded");
      },
    };
    expect(persistLayerStates(saveCurrentLayerState([], "X", sampleLayers()), throwing)).toBe(false);
    expect(loadLayerStates(null)).toEqual([]);
  });
});

/* ------------------------------------------------------------------ */
/* RhinoLayerPanel Layer States toolbar                                */
/* ------------------------------------------------------------------ */

function panelProps(patch: Partial<RhinoLayerPanelProps> = {}): RhinoLayerPanelProps {
  return {
    layers: [
      { name: "Default", color: "#ffffff", visible: true, locked: false },
      { name: "Structure", color: "#ff0000", visible: true, locked: false },
    ],
    activeLayer: "Default",
    objectCounts: { Default: 1, Structure: 2 },
    language: "en",
    onSelectActiveLayer: () => undefined,
    onToggleVisible: () => undefined,
    onToggleLocked: () => undefined,
    onChangeColor: () => undefined,
    onAddLayer: () => undefined,
    onDeleteLayer: () => undefined,
    ...patch,
  };
}

describe("RhinoLayerPanel layer states", () => {
  it("renders the save form, preset chips and saved-state restore/delete chips", () => {
    const html = renderToStaticMarkup(
      createElement(RhinoLayerPanel, panelProps({
        layerStates: [createLayerState("My State", sampleLayers(), 1)],
        onSaveLayerState: () => undefined,
        onRestoreLayerState: () => undefined,
        onDeleteLayerState: () => undefined,
      })),
    );
    expect(html).toContain("Layer States");
    expect(html).toContain("Save State");
    expect(html).toContain("State name…");
    expect(html).toContain("My State");
    expect(html).toContain('aria-label="Restore layer state My State"');
    expect(html).toContain('aria-label="Delete layer state My State"');
    expect(html).toContain("All Visible");
    expect(html).toContain("Structure Focus");
  });

  it("renders the layer-states toolbar in Chinese", () => {
    const html = renderToStaticMarkup(
      createElement(RhinoLayerPanel, panelProps({
        language: "zh-CN",
        layerStates: [],
        onSaveLayerState: () => undefined,
        onRestoreLayerState: () => undefined,
        onDeleteLayerState: () => undefined,
      })),
    );
    expect(html).toContain("图层状态");
    expect(html).toContain("保存状态");
    expect(html).toContain("状态名称…");
    expect(html).not.toContain("Save State");
  });

  it("still renders without the optional layer-state props", () => {
    const html = renderToStaticMarkup(createElement(RhinoLayerPanel, panelProps()));
    expect(html).toContain("Layer States");
    expect(html).toContain("No saved states");
  });
});

/* ------------------------------------------------------------------ */
/* Showcase: V9 Tensile Space-Frame Pavilion                           */
/* ------------------------------------------------------------------ */

describe("ShowcaseTensilePavilion", () => {
  it("combines space_frame, tensile_membrane, sun_position and louvre_facade", () => {
    const graph = getShowcaseBlueprint("tensile_pavilion");
    expect(graph.name).toBe("showcase_v9_tensile_pavilion");
    const kinds = new Set(graph.nodes.map((n) => n.kind));
    expect(kinds.has("solid.space_frame")).toBe(true);
    expect(kinds.has("solid.tensile_membrane")).toBe(true);
    expect(kinds.has("math.sun_position")).toBe(true);
    expect(kinds.has("solid.louvre_facade")).toBe(true);
    expect(kinds.has("output.viewport")).toBe(true);
    expect(graph.wires.length).toBeGreaterThan(0);
  });

  it("wires sun_dir from math.sun_position into the louvre facade", () => {
    const graph = getShowcaseBlueprint("tensile_pavilion");
    const wire = graph.wires.find(
      (w) => w.from_node === "sun" && w.from_pin === "sun_dir" && w.to_node === "louvres" && w.to_pin === "sun_dir",
    );
    expect(wire).toBeDefined();
    const membrane = graph.nodes.find((n) => n.kind === "solid.tensile_membrane");
    expect(membrane?.params["high_z"]).toEqual(fv(6.2));
    const frame = graph.nodes.find((n) => n.kind === "solid.space_frame");
    expect(frame?.params["nx"]).toEqual(iv(6));
    expect(frame?.params["member_radius"]).toEqual(fv(0.1));
  });

  it("only wires pins that exist in the catalog", () => {
    const graph = getShowcaseBlueprint("tensile_pavilion");
    const byKind = new Map(buildCatalog().map((s) => [s.kind, s]));
    const kindById = new Map(graph.nodes.map((n) => [n.id, n.kind]));
    for (const wire of graph.wires) {
      const fromSpec = byKind.get(kindById.get(wire.from_node) as string);
      const toSpec = byKind.get(kindById.get(wire.to_node) as string);
      expect(fromSpec?.outputs.some((p) => p.id === wire.from_pin), wire.id).toBe(true);
      expect(toSpec?.inputs.some((p) => p.id === wire.to_pin), wire.id).toBe(true);
    }
  });

  it("evaluates locally to finite meshes spanning the pavilion", () => {
    const result = evaluateGraphLocal(getShowcaseBlueprint("tensile_pavilion"));
    expect(result.meshes.length).toBeGreaterThan(0);
    for (const mesh of result.meshes) expectFiniteMesh(mesh);
    const names = result.meshes.map((m) => m.name);
    expect(names.some((n) => n.includes("SpaceFrame"))).toBe(true);
    expect(names.some((n) => n.includes("Membrane"))).toBe(true);
    const all = result.meshes.flatMap((m) => m.positions);
    const spanX = Math.max(...all.map((p) => p[0])) - Math.min(...all.map((p) => p[0]));
    const spanZ = Math.max(...all.map((p) => p[2])) - Math.min(...all.map((p) => p[2]));
    expect(spanX).toBeGreaterThan(20);
    expect(spanZ).toBeGreaterThan(7);
  });
});

/* ------------------------------------------------------------------ */
/* App wiring (source-level regression guards)                         */
/* ------------------------------------------------------------------ */

describe("App layer-state wiring", () => {
  const appSource: string = rawAppSource;

  it("dynamic-imports ./rhino/layerStates instead of statically importing it", () => {
    expect(appSource).toContain('await import("./rhino/layerStates")');
    expect(appSource).not.toContain("import {\n  saveLayerState");
    expect(appSource).toContain('import type { LayerStateEntry, SavedLayerState } from "./rhino/layerStates"');
  });

  it("intercepts layer-state commands before the first lazy gap-fill delegation", () => {
    const handlerIdx = appSource.indexOf("await handleLayerStateCommand(name, parsed.rawArgs");
    const lazyIdx = appSource.indexOf("await executeGapFillR67CommandLazy(");
    expect(handlerIdx).toBeGreaterThanOrEqual(0);
    expect(lazyIdx).toBeGreaterThanOrEqual(0);
    expect(handlerIdx).toBeLessThan(lazyIdx);
  });

  it("intercepts layer-state tokens in the raw entry point before catalog resolution", () => {
    expect(appSource).toContain('"layerstatemanager"');
    expect(appSource).toContain('"savelayerstate"');
    expect(appSource).toContain('"restorelayerstate"');
    expect(appSource).toContain("await handleLayerStateCommand(commandToken");
  });

  it("passes layer states and callbacks into RhinoLayerPanel", () => {
    expect(appSource).toContain("layerStates={savedLayerStates}");
    expect(appSource).toContain("onSaveLayerState={handleSaveLayerState}");
    expect(appSource).toContain("onRestoreLayerState={handleRestoreLayerState}");
    expect(appSource).toContain("onDeleteLayerState={handleDeleteLayerState}");
  });

  it("does not route ShowcaseTensilePavilion through any entry point", () => {
    const count = appSource.split("ShowcaseTensilePavilion").length - 1;
    expect(count).toBe(0);
    expect(appSource).not.toContain("ShowcaseTensilePavilion");
    expect(appSource).not.toContain('"tensile_pavilion"');
  });
});
