import { describe, expect, it } from "vitest";
import { buildCatalog, bv, fv, iv, vecPin } from "../core/blueprint/catalog";
import { evaluateV9Node } from "../core/blueprint/v9Eval";
import { gridSurfaceMesh } from "../core/geometry/gapFillR67";
import type { Pt } from "../core/geometry/math";
import {
  DEFAULT_SELECTION_FILTER,
  SELECTION_FILTER_CATEGORIES,
  passesSelectionFilter,
} from "../components/SelectionFilterBar";
import type { SelectionFilterState } from "../components/SelectionFilterBar";
import {
  BLUEPRINT_HISTORY_LIMIT,
  createBlueprintHistory,
  duplicateBlueprintNode,
  pushBlueprintSnapshot,
  redoBlueprintSnapshot,
  undoBlueprintSnapshot,
} from "../components/BlueprintCanvas";
import type { BlueprintGraph, CurveData, PinValue, TriMeshData, Vec3 } from "../types/blueprint";

/* ------------------------------------------------------------------ */
/* Helpers                                                             */
/* ------------------------------------------------------------------ */

function planeMeshZ0(): TriMeshData {
  const rows: Pt[][] = [];
  for (let r = 0; r < 5; r += 1) {
    const row: Pt[] = [];
    for (let c = 0; c < 5; c += 1) row.push([c * 2.5, r * 2.5, 0]);
    rows.push(row);
  }
  return gridSurfaceMesh(rows, "PlaneZ0");
}

function verticalPlaneMesh(y: number, zMin: number): TriMeshData {
  const rows: Pt[][] = [];
  for (let r = 0; r < 5; r += 1) {
    const row: Pt[] = [];
    for (let c = 0; c < 5; c += 1) row.push([c * 2.5, y, zMin + r * 2.5]);
    rows.push(row);
  }
  return gridSurfaceMesh(rows, "VerticalPlane");
}

function horizontalPlaneMesh(z: number, half = 10): TriMeshData {
  const rows: Pt[][] = [];
  for (let r = 0; r < 5; r += 1) {
    const row: Pt[] = [];
    for (let c = 0; c < 5; c += 1) row.push([-half + c * (half / 2), -half + r * (half / 2), z]);
    rows.push(row);
  }
  return gridSurfaceMesh(rows, "HorizontalPlane");
}

/** Open cylinder side (seam duplicated so the ring closes). */
function cylinderSideMesh(radius: number, z0: number, z1: number, cols = 24, rowsN = 6): TriMeshData {
  const rows: Pt[][] = [];
  for (let r = 0; r <= rowsN; r += 1) {
    const z = z0 + ((z1 - z0) * r) / rowsN;
    const row: Pt[] = [];
    for (let c = 0; c <= cols; c += 1) {
      const a = (c / cols) * Math.PI * 2;
      row.push([radius * Math.cos(a), radius * Math.sin(a), z]);
    }
    rows.push(row);
  }
  return gridSurfaceMesh(rows, "CylinderSide");
}

/** Open cone frustum side (seam duplicated). */
function coneSideMesh(rBottom: number, rTop: number, z0: number, z1: number, cols = 24, rowsN = 6): TriMeshData {
  const rows: Pt[][] = [];
  for (let r = 0; r <= rowsN; r += 1) {
    const t = r / rowsN;
    const radius = rBottom + (rTop - rBottom) * t;
    const z = z0 + (z1 - z0) * t;
    const row: Pt[] = [];
    for (let c = 0; c <= cols; c += 1) {
      const a = (c / cols) * Math.PI * 2;
      row.push([radius * Math.cos(a), radius * Math.sin(a), z]);
    }
    rows.push(row);
  }
  return gridSurfaceMesh(rows, "ConeSide");
}

function emptyMesh(): TriMeshData {
  return { id: "", name: "", layer: "Default", color: [0, 0, 0], positions: [], normals: [], indices: [], edges: [] };
}

function geomPin(mesh: TriMeshData): PinValue {
  return { kind: "Geometry", value: mesh };
}

function curvesOf(out: Record<string, PinValue> | null): CurveData[] {
  const v = out?.["curves"];
  expect(v?.kind).toBe("CurveList");
  if (!v || v.kind !== "CurveList") throw new Error("expected CurveList pin");
  return v.value;
}

function geometryOf(out: Record<string, PinValue> | null): TriMeshData {
  const v = out?.["geometry"];
  expect(v?.kind).toBe("Geometry");
  if (!v || v.kind !== "Geometry") throw new Error("expected Geometry pin");
  return v.value;
}

function floatOf(out: Record<string, PinValue> | null, pin: string): number {
  const v = out?.[pin];
  expect(v?.kind).toBe("Float");
  if (!v || v.kind !== "Float") throw new Error(`expected Float pin ${pin}`);
  return v.value;
}

function meshArea(mesh: TriMeshData): number {
  let total = 0;
  for (let i = 0; i + 2 < mesh.indices.length; i += 3) {
    const a = mesh.positions[mesh.indices[i] as number] as Pt;
    const b = mesh.positions[mesh.indices[i + 1] as number] as Pt;
    const c = mesh.positions[mesh.indices[i + 2] as number] as Pt;
    const ux = b[0] - a[0]; const uy = b[1] - a[1]; const uz = b[2] - a[2];
    const vx = c[0] - a[0]; const vy = c[1] - a[1]; const vz = c[2] - a[2];
    const cx = uy * vz - uz * vy;
    const cy = uz * vx - ux * vz;
    const cz = ux * vy - uy * vx;
    total += 0.5 * Math.hypot(cx, cy, cz);
  }
  return total;
}

function graphNamed(name: string): BlueprintGraph {
  return { version: "1.0", name, description: "", nodes: [], wires: [] };
}

/* ------------------------------------------------------------------ */
/* 184-node catalog parity (Q-13A pins)                                */
/* ------------------------------------------------------------------ */

describe("184-node blueprint catalog parity", () => {
  const catalog = buildCatalog();

  it("contains at least 184 nodes with zero duplicates", () => {
    expect(catalog.length).toBeGreaterThanOrEqual(184);
    expect(new Set(catalog.map((s) => s.kind)).size).toBe(catalog.length);
  });

  it("adds curve.srf_srf_intersect with exact Q-13A pins", () => {
    const spec = catalog.find((s) => s.kind === "curve.srf_srf_intersect");
    expect(spec?.category).toBe("Curve");
    expect(spec?.inputs.map((p) => [p.id, p.pin_type])).toEqual([
      ["geometry_a", "Geometry"],
      ["geometry_b", "Geometry"],
      ["tolerance", "Float"],
    ]);
    expect(spec?.inputs.find((p) => p.id === "tolerance")?.default_value).toEqual(fv(0.01));
    expect(spec?.outputs.map((p) => [p.id, p.pin_type])).toEqual([["curves", "CurveList"]]);
  });

  it("adds solid.unroll_srf with exact Q-13A pins", () => {
    const spec = catalog.find((s) => s.kind === "solid.unroll_srf");
    expect(spec?.category).toBe("Solid");
    expect(spec?.inputs.map((p) => [p.id, p.pin_type])).toEqual([
      ["geometry", "Geometry"],
      ["samples_u", "Int"],
      ["samples_v", "Int"],
    ]);
    expect(spec?.inputs.find((p) => p.id === "samples_u")?.default_value).toEqual(iv(16));
    expect(spec?.inputs.find((p) => p.id === "samples_v")?.default_value).toEqual(iv(8));
    expect(spec?.outputs.map((p) => [p.id, p.pin_type])).toEqual([
      ["geometry", "Geometry"],
      ["distortion", "Float"],
    ]);
  });

  it("adds curve.nurbs_contour with exact Q-13A pins", () => {
    const spec = catalog.find((s) => s.kind === "curve.nurbs_contour");
    expect(spec?.category).toBe("Curve");
    expect(spec?.inputs.map((p) => [p.id, p.pin_type])).toEqual([
      ["geometry", "Geometry"],
      ["origin", "Vec3"],
      ["normal", "Vec3"],
      ["spacing", "Float"],
    ]);
    expect(spec?.inputs.find((p) => p.id === "origin")?.default_value).toEqual(vecPin(0, 0, 0));
    expect(spec?.inputs.find((p) => p.id === "normal")?.default_value).toEqual(vecPin(0, 0, 1));
    expect(spec?.inputs.find((p) => p.id === "spacing")?.default_value).toEqual(fv(1));
    expect(spec?.outputs.map((p) => [p.id, p.pin_type])).toEqual([["curves", "CurveList"]]);
  });

  it("dispatches all 3 new nodes through the TS evaluator", () => {
    for (const kind of ["curve.srf_srf_intersect", "solid.unroll_srf", "curve.nurbs_contour"]) {
      expect(evaluateV9Node(kind, {}), kind).not.toBeNull();
    }
    expect(evaluateV9Node("curve.srf_srf_intersect ", {})).toBeNull();
  });
});

/* ------------------------------------------------------------------ */
/* curve.srf_srf_intersect evaluation                                  */
/* ------------------------------------------------------------------ */

describe("curve.srf_srf_intersect", () => {
  it("intersects two crossing planes along their shared line", () => {
    const out = evaluateV9Node("curve.srf_srf_intersect", {
      geometry_a: geomPin(planeMeshZ0()),
      geometry_b: geomPin(verticalPlaneMesh(5, -5)),
      tolerance: fv(0.01),
    });
    const curves = curvesOf(out);
    expect(curves.length).toBeGreaterThanOrEqual(1);
    const pts = curves.flatMap((c) => c.points);
    expect(pts.length).toBeGreaterThanOrEqual(2);
    for (const p of pts) {
      expect(Math.abs(p.y - 5)).toBeLessThan(1e-3);
      expect(Math.abs(p.z)).toBeLessThan(1e-3);
    }
    expect(Math.max(...pts.map((p) => p.x)) - Math.min(...pts.map((p) => p.x))).toBeGreaterThan(9);
  });

  it("intersects a cylinder with a horizontal plane in a circle at z = plane", () => {
    const out = evaluateV9Node("curve.srf_srf_intersect", {
      geometry_a: geomPin(cylinderSideMesh(5, 0, 10)),
      geometry_b: geomPin(horizontalPlaneMesh(5)),
      tolerance: fv(0.01),
    });
    const curves = curvesOf(out);
    expect(curves.length).toBeGreaterThanOrEqual(1);
    const pts = curves.flatMap((c) => c.points);
    expect(pts.length).toBeGreaterThanOrEqual(8);
    for (const p of pts) {
      expect(Math.abs(p.z - 5)).toBeLessThan(1e-3);
      expect(Math.abs(Math.hypot(p.x, p.y) - 5)).toBeLessThan(0.05);
    }
  });

  it("returns an empty CurveList for disjoint surfaces", () => {
    const curves = curvesOf(evaluateV9Node("curve.srf_srf_intersect", {
      geometry_a: geomPin(planeMeshZ0()),
      geometry_b: geomPin(verticalPlaneMesh(5, 20)),
      tolerance: fv(0.01),
    }));
    expect(curves).toEqual([]);
  });

  it("returns an empty CurveList for empty inputs", () => {
    expect(curvesOf(evaluateV9Node("curve.srf_srf_intersect", {
      geometry_a: geomPin(emptyMesh()),
      geometry_b: geomPin(planeMeshZ0()),
    }))).toEqual([]);
    expect(curvesOf(evaluateV9Node("curve.srf_srf_intersect", {}))).toEqual([]);
  });
});

/* ------------------------------------------------------------------ */
/* solid.unroll_srf evaluation                                         */
/* ------------------------------------------------------------------ */

describe("solid.unroll_srf", () => {
  it("unrolls a cylinder onto z = 0 preserving area (distortion < 1%)", () => {
    const input = cylinderSideMesh(3, 0, 6);
    const out = evaluateV9Node("solid.unroll_srf", {
      geometry: geomPin(input),
      samples_u: iv(16),
      samples_v: iv(8),
    });
    const geometry = geometryOf(out);
    expect(geometry.positions.length).toBeGreaterThan(0);
    for (const p of geometry.positions) expect(Math.abs(p[2])).toBeLessThan(1e-9);
    const areaIn = meshArea(input);
    const areaOut = meshArea(geometry);
    expect(Math.abs(areaOut - areaIn) / areaIn).toBeLessThan(0.01);
    expect(floatOf(out, "distortion")).toBeLessThan(0.01);
    expect(floatOf(out, "distortion")).toBeGreaterThanOrEqual(0);
  });

  it("unrolls a cone frustum onto z = 0 preserving area (distortion < 1%)", () => {
    const input = coneSideMesh(4, 2, 0, 6);
    const out = evaluateV9Node("solid.unroll_srf", {
      geometry: geomPin(input),
      samples_u: iv(16),
      samples_v: iv(8),
    });
    const geometry = geometryOf(out);
    expect(geometry.positions.length).toBeGreaterThan(0);
    for (const p of geometry.positions) expect(Math.abs(p[2])).toBeLessThan(1e-9);
    const areaIn = meshArea(input);
    expect(Math.abs(meshArea(geometry) - areaIn) / areaIn).toBeLessThan(0.01);
    expect(floatOf(out, "distortion")).toBeLessThan(0.01);
  });

  it("unrolls a plane without changing its area or extent", () => {
    const input = planeMeshZ0();
    const out = evaluateV9Node("solid.unroll_srf", { geometry: geomPin(input) });
    const geometry = geometryOf(out);
    expect(Math.abs(meshArea(geometry) - meshArea(input)) / meshArea(input)).toBeLessThan(0.01);
    const xs = geometry.positions.map((p) => p[0] as number);
    const ys = geometry.positions.map((p) => p[1] as number);
    expect(Math.max(...xs) - Math.min(...xs)).toBeCloseTo(10, 2);
    expect(Math.max(...ys) - Math.min(...ys)).toBeCloseTo(10, 2);
  });

  it("returns empty geometry and zero distortion for an empty input", () => {
    const out = evaluateV9Node("solid.unroll_srf", { geometry: geomPin(emptyMesh()) });
    expect(geometryOf(out).positions).toEqual([]);
    expect(floatOf(out, "distortion")).toBe(0);
  });
});

/* ------------------------------------------------------------------ */
/* curve.nurbs_contour evaluation                                      */
/* ------------------------------------------------------------------ */

describe("curve.nurbs_contour", () => {
  it("contours a sphere into parallel planar curves on the surface", () => {
    const sphere = geometryOf(evaluateV9Node("solid.ellipsoid", {
      center: vecPin(0, 0, 0),
      rx: fv(5), ry: fv(5), rz: fv(5),
      u_steps: iv(32), v_steps: iv(24),
    }));
    const curves = curvesOf(evaluateV9Node("curve.nurbs_contour", {
      geometry: geomPin(sphere),
      origin: vecPin(0, 0, 0),
      normal: vecPin(0, 0, 1),
      spacing: fv(1),
    }));
    expect(curves.length).toBeGreaterThanOrEqual(5);
    for (const curve of curves) {
      const zs = curve.points.map((p: Vec3) => p.z);
      for (const z of zs) expect(Math.abs(z - zs[0])).toBeLessThan(1e-3);
      expect(Math.abs((zs[0] as number) - Math.round(zs[0] as number))).toBeLessThan(1e-3);
      for (const p of curve.points) {
        const r = Math.hypot(p.x, p.y, p.z);
        expect(r).toBeLessThan(5.05);
        expect(r).toBeGreaterThan(2.4);
      }
    }
  });

  it("honours the origin phase when spacing levels along the normal", () => {
    const curves = curvesOf(evaluateV9Node("curve.nurbs_contour", {
      geometry: geomPin(cylinderSideMesh(4, 0, 8)),
      origin: vecPin(0, 0, 1),
      normal: vecPin(0, 0, 1),
      spacing: fv(2),
    }));
    expect(curves.length).toBeGreaterThanOrEqual(3);
    for (const curve of curves) {
      for (const p of curve.points) {
        expect([1, 3, 5, 7].some((z) => Math.abs(p.z - z) < 1e-3)).toBe(true);
        expect(Math.abs(Math.hypot(p.x, p.y) - 4)).toBeLessThan(0.1);
      }
    }
  });

  it("falls back to spacing 1 for a non-positive spacing", () => {
    const curves = curvesOf(evaluateV9Node("curve.nurbs_contour", {
      geometry: geomPin(cylinderSideMesh(4, 0, 4)),
      origin: vecPin(0, 0, 0),
      normal: vecPin(0, 0, 1),
      spacing: fv(0),
    }));
    expect(curves.length).toBeGreaterThanOrEqual(2);
  });

  it("returns an empty CurveList for an empty geometry", () => {
    expect(curvesOf(evaluateV9Node("curve.nurbs_contour", {
      geometry: geomPin(emptyMesh()),
      spacing: fv(1),
    }))).toEqual([]);
  });
});

/* ------------------------------------------------------------------ */
/* SelectionFilter                                                     */
/* ------------------------------------------------------------------ */

describe("SelectionFilter", () => {
  const enabled = (patch: Partial<SelectionFilterState>): SelectionFilterState => ({
    ...DEFAULT_SELECTION_FILTER,
    ...patch,
  });

  it("defaults to enabled with every category allowed", () => {
    expect(DEFAULT_SELECTION_FILTER).toEqual({
      enabled: true,
      curves: true,
      surfaces: true,
      subd: true,
      meshes: true,
      annotations: true,
      lights: true,
      subObjects: true,
    });
  });

  it("passes everything when the master switch is off", () => {
    const off = enabled({ enabled: false, curves: false, surfaces: false, subd: false });
    for (const kind of ["curve", "surface", "subd", "mesh", "annotation", "light", "subObject"]) {
      expect(passesSelectionFilter(kind, off), kind).toBe(true);
    }
  });

  it("blocks only the toggled-off categories when enabled", () => {
    const filter = enabled({ curves: false, meshes: false });
    expect(passesSelectionFilter("curve", filter)).toBe(false);
    expect(passesSelectionFilter("curves", filter)).toBe(false);
    expect(passesSelectionFilter("mesh", filter)).toBe(false);
    expect(passesSelectionFilter("surface", filter)).toBe(true);
    expect(passesSelectionFilter("subd", filter)).toBe(true);
  });

  it("maps Rhino kind synonyms onto the right toggles", () => {
    expect(passesSelectionFilter("srf", enabled({ surfaces: false }))).toBe(false);
    expect(passesSelectionFilter("solid", enabled({ surfaces: false }))).toBe(false);
    expect(passesSelectionFilter("brep", enabled({ surfaces: false }))).toBe(false);
    expect(passesSelectionFilter("SubD", enabled({ subd: false }))).toBe(false);
    expect(passesSelectionFilter("dimension", enabled({ annotations: false }))).toBe(false);
    expect(passesSelectionFilter("light", enabled({ lights: false }))).toBe(false);
    expect(passesSelectionFilter("sub-object", enabled({ subObjects: false }))).toBe(false);
    expect(passesSelectionFilter("subObject", enabled({ subObjects: false }))).toBe(false);
  });

  it("is permissive for missing filters and unknown kinds", () => {
    expect(passesSelectionFilter("curve", undefined)).toBe(true);
    expect(passesSelectionFilter("curve", null)).toBe(true);
    expect(passesSelectionFilter("hatch-pattern-xyz", enabled({ curves: false }))).toBe(true);
  });

  it("exposes the seven dock categories in Rhino order", () => {
    expect(SELECTION_FILTER_CATEGORIES.map((c) => c.key)).toEqual([
      "curves", "surfaces", "subd", "meshes", "annotations", "lights", "subObjects",
    ]);
  });
});

/* ------------------------------------------------------------------ */
/* Blueprint undo / redo / duplicate                                   */
/* ------------------------------------------------------------------ */

describe("blueprint history helpers", () => {
  it("caps pushed snapshots at 50, dropping the oldest", () => {
    let history = createBlueprintHistory();
    for (let i = 0; i < 60; i += 1) history = pushBlueprintSnapshot(history, graphNamed(`g${i}`));
    expect(history.past).toHaveLength(BLUEPRINT_HISTORY_LIMIT);
    expect((history.past[0] as BlueprintGraph).name).toBe("g10");
    expect((history.past[history.past.length - 1] as BlueprintGraph).name).toBe("g59");
    expect(history.future).toEqual([]);
  });

  it("round-trips undo then redo through the snapshots", () => {
    let history = createBlueprintHistory();
    history = pushBlueprintSnapshot(history, graphNamed("A"));
    history = pushBlueprintSnapshot(history, graphNamed("B"));
    const undo1 = undoBlueprintSnapshot(history, graphNamed("C"));
    expect(undo1.graph.name).toBe("B");
    expect(undo1.history.future.map((g) => g.name)).toEqual(["C"]);
    const undo2 = undoBlueprintSnapshot(undo1.history, undo1.graph);
    expect(undo2.graph.name).toBe("A");
    const redo1 = redoBlueprintSnapshot(undo2.history, undo2.graph);
    expect(redo1.graph.name).toBe("B");
    const redo2 = redoBlueprintSnapshot(redo1.history, redo1.graph);
    expect(redo2.graph.name).toBe("C");
    expect(redo2.history.future).toEqual([]);
  });

  it("is a no-op (same references) when a stack is empty", () => {
    const history = createBlueprintHistory();
    const current = graphNamed("now");
    const undo = undoBlueprintSnapshot(history, current);
    expect(undo.history).toBe(history);
    expect(undo.graph).toBe(current);
    const redo = redoBlueprintSnapshot(history, current);
    expect(redo.history).toBe(history);
    expect(redo.graph).toBe(current);
  });

  it("clears the redo stack when a new snapshot is pushed", () => {
    let history = createBlueprintHistory();
    history = pushBlueprintSnapshot(history, graphNamed("A"));
    const undone = undoBlueprintSnapshot(history, graphNamed("B"));
    expect(undone.history.future).toHaveLength(1);
    const pushed = pushBlueprintSnapshot(undone.history, graphNamed("C"));
    expect(pushed.future).toEqual([]);
  });

  it("isolates snapshots from later mutation of the source graph", () => {
    const source: BlueprintGraph = {
      version: "1.0", name: "src", description: "",
      nodes: [{ id: "n1", kind: "math.add", position: [0, 0], params: { a: fv(1) }, label: null }],
      wires: [],
    };
    const history = pushBlueprintSnapshot(createBlueprintHistory(), source);
    const stored = history.past[0] as BlueprintGraph;
    (source.nodes[0]?.params["a"] as { value: number }).value = 99;
    const storedParam = stored.nodes[0]?.params["a"];
    expect(storedParam?.kind).toBe("Float");
    if (storedParam?.kind === "Float") expect(storedParam.value).toBe(1);
  });
});

describe("duplicateBlueprintNode", () => {
  const baseGraph: BlueprintGraph = {
    version: "1.0", name: "g", description: "",
    nodes: [
      { id: "n1", kind: "math.add", position: [10, 20], params: { a: fv(3), flag: bv(true) }, label: "Add" },
    ],
    wires: [],
  };

  it("clones the node offset by (+28, +28) with deep-copied params", () => {
    const { graph, nodeId } = duplicateBlueprintNode(baseGraph, "n1", "n1-copy");
    expect(nodeId).toBe("n1-copy");
    expect(graph.nodes).toHaveLength(2);
    const copy = graph.nodes.find((n) => n.id === "n1-copy");
    expect(copy?.kind).toBe("math.add");
    expect(copy?.position).toEqual([38, 48]);
    expect(copy?.params).toEqual(baseGraph.nodes[0]?.params);
    expect(copy?.params).not.toBe(baseGraph.nodes[0]?.params);
    (copy?.params["a"] as { value: number }).value = -1;
    const originalParam = baseGraph.nodes[0]?.params["a"];
    if (originalParam?.kind === "Float") expect(originalParam.value).toBe(3);
  });

  it("returns the same graph and a null id for an unknown node", () => {
    const { graph, nodeId } = duplicateBlueprintNode(baseGraph, "missing");
    expect(graph).toBe(baseGraph);
    expect(nodeId).toBeNull();
  });
});
