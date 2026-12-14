import { describe, expect, it } from "vitest";
import { buildCatalog, fv, iv, vecPin } from "../core/blueprint/catalog";
import { evaluateV9Node } from "../core/blueprint/v9Eval";
import { makeBox } from "../core/geometry/meshBuilders";
import { gridSurfaceMesh } from "../core/geometry/gapFillR67";
import {
  alignNodesPositions,
  computeFitTransform,
  createCommentGroupFromNodes,
  estimatedNodeHeight,
  NODE_WIDTH,
} from "../components/BlueprintCanvas";
import {
  RHINO_AI_TEMPLATES,
  RHINO_AI_TEMPLATE_CATEGORIES,
} from "../components/RhinoAIPanel";
import type { NodeInstance, PinValue, TriMeshData } from "../types/blueprint";

/* ------------------------------------------------------------------ */
/* Helpers                                                             */
/* ------------------------------------------------------------------ */

function geomPin(mesh: TriMeshData): PinValue {
  return { kind: "Geometry", value: mesh };
}

function fnum(out: Record<string, PinValue> | null, id: string): number {
  const v = out?.[id];
  if (!v || v.kind !== "Float") throw new Error(`expected Float output ${id}, got ${JSON.stringify(v)}`);
  return v.value;
}

function v3(out: Record<string, PinValue> | null, id: string): { x: number; y: number; z: number } {
  const v = out?.[id];
  if (!v || v.kind !== "Vec3") throw new Error(`expected Vec3 output ${id}, got ${JSON.stringify(v)}`);
  return v.value;
}

function ellipsoid(rx = 3, ry = 2, rz = 1): TriMeshData {
  const out = evaluateV9Node("solid.ellipsoid", {
    center: vecPin(0, 0, 0),
    rx: fv(rx),
    ry: fv(ry),
    rz: fv(rz),
    u_steps: iv(24),
    v_steps: iv(16),
  });
  const g = out?.geometry;
  if (!g || g.kind !== "Geometry") throw new Error("ellipsoid failed");
  return g.value;
}

function bpNode(id: string, x: number, y: number): NodeInstance {
  return { id, kind: "solid.box", position: [x, y], params: {}, label: null };
}

/* ------------------------------------------------------------------ */
/* Catalog: 187-node parity                                            */
/* ------------------------------------------------------------------ */

describe("Q-14B catalog parity (187 nodes)", () => {
  const catalog = buildCatalog();
  const byKind = new Map(catalog.map((s) => [s.kind, s]));

  it("contains at least 187 nodes with no duplicate kinds", () => {
    expect(catalog.length).toBeGreaterThanOrEqual(187);
    const kinds = catalog.map((s) => s.kind);
    expect(new Set(kinds).size).toBe(kinds.length);
  });

  it("registers math.brep_mass_props (Math, pure) with geometry/density pins", () => {
    const spec = byKind.get("math.brep_mass_props");
    expect(spec).toBeDefined();
    expect(spec?.category).toBe("Math");
    expect(spec?.is_pure).toBe(true);
    expect(spec?.inputs.map((p) => p.id)).toEqual(["geometry", "density"]);
    expect(spec?.outputs.map((p) => p.id)).toEqual(
      expect.arrayContaining(["volume", "surface_area", "centroid", "center_of_mass", "mass"]),
    );
  });

  it("registers solid.brep_split_plane (Solid, pure) with origin/normal/cap pins", () => {
    const spec = byKind.get("solid.brep_split_plane");
    expect(spec).toBeDefined();
    expect(spec?.category).toBe("Solid");
    expect(spec?.is_pure).toBe(true);
    expect(spec?.inputs.map((p) => p.id)).toEqual(["geometry", "origin", "normal", "cap"]);
    expect(spec?.outputs.map((p) => p.id)).toEqual(["front", "back"]);
  });

  it("registers math.srf_curvature (Math, pure) with geometry/u/v pins", () => {
    const spec = byKind.get("math.srf_curvature");
    expect(spec).toBeDefined();
    expect(spec?.category).toBe("Math");
    expect(spec?.is_pure).toBe(true);
    expect(spec?.inputs.map((p) => p.id)).toEqual(["geometry", "u", "v"]);
    expect(spec?.outputs.map((p) => p.id)).toEqual(
      expect.arrayContaining(["point", "normal", "gaussian", "mean"]),
    );
  });

  it("dispatches all three new kinds through evaluateV9Node (and rejects unknown kinds)", () => {
    for (const kind of ["math.brep_mass_props", "solid.brep_split_plane", "math.srf_curvature"]) {
      expect(evaluateV9Node(kind, {}), kind).not.toBeNull();
    }
    expect(evaluateV9Node("no.such_node", {})).toBeNull();
  });
});

/* ------------------------------------------------------------------ */
/* math.brep_mass_props                                                */
/* ------------------------------------------------------------------ */

describe("math.brep_mass_props", () => {
  it("preserves a concrete column at survey coordinates", () => {
    const center = { x: 500000.3, y: 4500000.7, z: 72.5 };
    const mesh = makeBox(0.4, 0.6, 3, center);
    const out = evaluateV9Node("math.brep_mass_props", { geometry: geomPin(mesh), density: fv(2400) });
    expect(fnum(out, "volume")).toBeCloseTo(0.72, 7);
    expect(fnum(out, "mass")).toBeCloseTo(1728, 4);
    const c = v3(out, "centroid");
    expect(c.x).toBeCloseTo(center.x, 7);
    expect(c.y).toBeCloseTo(center.y, 7);
    expect(c.z).toBeCloseTo(center.z, 7);
  });

  it("computes exact volume/area/centroid of a 2x2x2 box", () => {
    const mesh = makeBox(2, 2, 2, { x: 0, y: 0, z: 0 });
    const out = evaluateV9Node("math.brep_mass_props", {
      geometry: geomPin(mesh),
      density: fv(1),
    });
    expect(fnum(out, "volume")).toBeCloseTo(8, 4);
    expect(fnum(out, "surface_area")).toBeCloseTo(24, 4);
    expect(fnum(out, "area")).toBeCloseTo(24, 4);
    const c = v3(out, "centroid");
    expect(c.x).toBeCloseTo(0, 4);
    expect(c.y).toBeCloseTo(0, 4);
    expect(c.z).toBeCloseTo(0, 4);
    expect(v3(out, "center_of_mass")).toEqual(c);
  });

  it("tracks the centroid of an offset box and scales mass by density", () => {
    const mesh = makeBox(2, 4, 2, { x: 5, y: -3, z: 2 });
    const out = evaluateV9Node("math.brep_mass_props", {
      geometry: geomPin(mesh),
      density: fv(2.5),
    });
    expect(fnum(out, "volume")).toBeCloseTo(16, 4);
    expect(fnum(out, "mass")).toBeCloseTo(40, 4);
    const c = v3(out, "centroid");
    expect(c.x).toBeCloseTo(5, 4);
    expect(c.y).toBeCloseTo(-3, 4);
    expect(c.z).toBeCloseTo(2, 4);
  });

  it("accepts the brep pin alias and reports zeroes for an empty geometry", () => {
    const mesh = makeBox(1, 1, 1, { x: 0, y: 0, z: 0 });
    const aliased = evaluateV9Node("math.brep_mass_props", { brep: geomPin(mesh) });
    expect(fnum(aliased, "volume")).toBeCloseTo(1, 4);
    const empty = evaluateV9Node("math.brep_mass_props", {});
    expect(fnum(empty, "volume")).toBe(0);
    expect(fnum(empty, "mass")).toBe(0);
    expect(v3(empty, "centroid")).toEqual({ x: 0, y: 0, z: 0 });
  });
});

/* ------------------------------------------------------------------ */
/* solid.brep_split_plane                                              */
/* ------------------------------------------------------------------ */

describe("solid.brep_split_plane", () => {
  function split(mesh: TriMeshData, normal = vecPin(0, 0, 1), cap: PinValue = { kind: "Bool", value: true }) {
    return evaluateV9Node("solid.brep_split_plane", {
      geometry: geomPin(mesh),
      origin: vecPin(0, 0, 0),
      normal,
      cap,
    });
  }

  it("splits a box at z=0 into front (z>=0) and back (z<=0) halves", () => {
    const mesh = makeBox(2, 2, 2, { x: 0, y: 0, z: 0 });
    const out = split(mesh);
    const front = out?.front;
    const back = out?.back;
    if (!front || front.kind !== "Geometry" || !back || back.kind !== "Geometry") {
      throw new Error("split did not return front/back geometry");
    }
    expect(front.value.positions.length).toBeGreaterThan(0);
    expect(back.value.positions.length).toBeGreaterThan(0);
    const fz = front.value.positions.map((p) => p[2]);
    const bz = back.value.positions.map((p) => p[2]);
    expect(Math.min(...fz)).toBeGreaterThanOrEqual(-1e-6);
    expect(Math.max(...bz)).toBeLessThanOrEqual(1e-6);
    // Each capped half is a closed 2x2x1 solid of volume ~4.
    const fVol = evaluateV9Node("math.brep_mass_props", { geometry: geomPin(front.value) });
    const bVol = evaluateV9Node("math.brep_mass_props", { geometry: geomPin(back.value) });
    expect(fnum(fVol, "volume")).toBeGreaterThan(3);
    expect(fnum(fVol, "volume")).toBeLessThan(5);
    expect(fnum(bVol, "volume")).toBeGreaterThan(3);
    expect(fnum(bVol, "volume")).toBeLessThan(5);
  });

  it("splits along X with an X normal and still works without a cap", () => {
    const mesh = makeBox(2, 2, 2, { x: 0, y: 0, z: 0 });
    const out = split(mesh, vecPin(1, 0, 0), { kind: "Bool", value: false });
    const front = out?.front;
    const back = out?.back;
    if (!front || front.kind !== "Geometry" || !back || back.kind !== "Geometry") {
      throw new Error("split did not return front/back geometry");
    }
    expect(Math.min(...front.value.positions.map((p) => p[0]))).toBeGreaterThanOrEqual(-1e-6);
    expect(Math.max(...back.value.positions.map((p) => p[0]))).toBeLessThanOrEqual(1e-6);
    expect(front.value.positions.length).toBeGreaterThan(0);
    expect(back.value.positions.length).toBeGreaterThan(0);
  });

  it("returns empty pieces for an empty input instead of throwing", () => {
    const out = evaluateV9Node("solid.brep_split_plane", {});
    expect(out?.front?.kind).toBe("Geometry");
    expect(out?.back?.kind).toBe("Geometry");
  });
});

/* ------------------------------------------------------------------ */
/* math.srf_curvature                                                  */
/* ------------------------------------------------------------------ */

describe("math.srf_curvature", () => {
  it("reports ~zero curvature on a flat plane grid", () => {
    const plane = gridSurfaceMesh(
      [
        [
          [0, 0, 0],
          [5, 0, 0],
          [10, 0, 0],
        ],
        [
          [0, 10, 0],
          [5, 10, 0],
          [10, 10, 0],
        ],
      ],
      "Plane",
    );
    const out = evaluateV9Node("math.srf_curvature", {
      geometry: geomPin(plane),
      u: fv(0.5),
      v: fv(0.5),
    });
    expect(Math.abs(fnum(out, "gaussian"))).toBeLessThan(1e-6);
    expect(Math.abs(fnum(out, "mean"))).toBeLessThan(1e-6);
    const n = v3(out, "normal");
    expect(Math.hypot(n.x, n.y, n.z)).toBeCloseTo(1, 5);
  });

  it("reports positive Gaussian curvature on a doubly-curved ellipsoid", () => {
    const out = evaluateV9Node("math.srf_curvature", {
      geometry: geomPin(ellipsoid()),
      u: fv(0.5),
      v: fv(0.5),
    });
    const gaussian = fnum(out, "gaussian");
    const mean = fnum(out, "mean");
    expect(gaussian).toBeGreaterThan(0.01);
    expect(Math.abs(mean)).toBeGreaterThan(0.05);
    expect(fnum(out, "gaussian_curvature")).toBeCloseTo(gaussian, 10);
    expect(fnum(out, "mean_curvature")).toBeCloseTo(mean, 10);
    // Principal curvatures reproduce the Gaussian curvature: k1 * k2 == K.
    expect(fnum(out, "k1") * fnum(out, "k2")).toBeCloseTo(gaussian, 3);
    const p = v3(out, "point");
    expect(Math.abs(p.x)).toBeLessThanOrEqual(3);
    expect(Math.abs(p.y)).toBeLessThanOrEqual(2);
    expect(Math.abs(p.z)).toBeLessThanOrEqual(1);
    const n = v3(out, "normal");
    expect(Math.hypot(n.x, n.y, n.z)).toBeCloseTo(1, 4);
  });

  it("reports near-zero Gaussian (developable) curvature on a cylindrical patch", () => {
    const rows: Array<Array<[number, number, number]>> = [[], []];
    for (let i = 0; i <= 8; i += 1) {
      const a = (-40 + i * 10) * (Math.PI / 180);
      (rows[0] as Array<[number, number, number]>).push([2 * Math.cos(a), 2 * Math.sin(a), 0]);
      (rows[1] as Array<[number, number, number]>).push([2 * Math.cos(a), 2 * Math.sin(a), 5]);
    }
    const cyl = gridSurfaceMesh(rows, "CylinderPatch");
    const out = evaluateV9Node("math.srf_curvature", {
      geometry: geomPin(cyl),
      u: fv(0.5),
      v: fv(0.5),
    });
    expect(Math.abs(fnum(out, "gaussian"))).toBeLessThan(0.05);
    expect(Math.abs(fnum(out, "mean"))).toBeGreaterThan(0.1);
  });

  it("returns a zeroed sample with +Z normal for an empty geometry", () => {
    const out = evaluateV9Node("math.srf_curvature", {});
    expect(fnum(out, "gaussian")).toBe(0);
    expect(v3(out, "normal")).toEqual({ x: 0, y: 0, z: 1 });
    expect(v3(out, "point")).toEqual({ x: 0, y: 0, z: 0 });
  });
});

/* ------------------------------------------------------------------ */
/* Blueprint comment groups / align / fit (pure helpers)               */
/* ------------------------------------------------------------------ */

describe("BlueprintCanvas comment groups", () => {
  it("wraps selected nodes in a padded frame containing them all", () => {
    const nodes = [bpNode("a", 100, 80), bpNode("b", 420, 260), bpNode("c", 900, 900)];
    const group = createCommentGroupFromNodes(nodes, ["a", "b"], "Facade");
    expect(group).not.toBeNull();
    expect(group?.label).toBe("Facade");
    expect(group?.nodeIds).toEqual(["a", "b"]);
    expect(group?.x).toBeLessThanOrEqual(100);
    expect(group?.y).toBeLessThanOrEqual(80);
    expect((group?.x ?? 0) + (group?.width ?? 0)).toBeGreaterThanOrEqual(420 + NODE_WIDTH);
    const maxBottom = 260 + estimatedNodeHeight(nodes[1] as NodeInstance);
    expect((group?.y ?? 0) + (group?.height ?? 0)).toBeGreaterThanOrEqual(maxBottom);
    expect(estimatedNodeHeight(nodes[0] as NodeInstance)).toBeGreaterThan(60);
  });

  it("accepts a Set of ids and returns null when nothing matches", () => {
    const nodes = [bpNode("a", 0, 0)];
    expect(createCommentGroupFromNodes(nodes, new Set(["a"]))?.nodeIds).toEqual(["a"]);
    expect(createCommentGroupFromNodes(nodes, [])).toBeNull();
    expect(createCommentGroupFromNodes(nodes, ["missing"])).toBeNull();
    expect(createCommentGroupFromNodes([], ["a"])).toBeNull();
  });
});

describe("BlueprintCanvas align tools", () => {
  it("Align Left sets every selected x to the minimum without mutating inputs", () => {
    const nodes = [bpNode("a", 300, 10), bpNode("b", 50, 90), bpNode("c", 700, 30)];
    const out = alignNodesPositions(nodes, ["a", "b", "c"], "left");
    expect(out.map((n) => n.position[0])).toEqual([50, 50, 50]);
    expect(out.map((n) => n.position[1])).toEqual([10, 90, 30]);
    expect(nodes[0]?.position[0]).toBe(300);
  });

  it("Align Top sets every selected y to the minimum", () => {
    const nodes = [bpNode("a", 10, 300), bpNode("b", 90, 40), bpNode("c", 30, 700)];
    const out = alignNodesPositions(nodes, new Set(["a", "b", "c"]), "top");
    expect(out.map((n) => n.position[1])).toEqual([40, 40, 40]);
    expect(out.map((n) => n.position[0])).toEqual([10, 90, 30]);
  });

  it("Distribute spaces three nodes evenly, keeping endpoints fixed", () => {
    const nodes = [bpNode("a", 0, 0), bpNode("b", 90, 0), bpNode("c", 600, 0)];
    const out = alignNodesPositions(nodes, ["a", "b", "c"], "distribute");
    expect(out.map((n) => n.position[0])).toEqual([0, 300, 600]);
    const v = alignNodesPositions(
      [bpNode("a", 0, 0), bpNode("b", 0, 90), bpNode("c", 0, 600)],
      ["a", "b", "c"],
      "distribute-v",
    );
    expect(v.map((n) => n.position[1])).toEqual([0, 300, 600]);
  });

  it("leaves unselected nodes untouched and no-ops for <2 selected or unknown modes", () => {
    const nodes = [bpNode("a", 0, 0), bpNode("b", 100, 100), bpNode("c", 200, 200)];
    const out = alignNodesPositions(nodes, ["a", "b"], "left");
    expect(out[2]?.position).toEqual([200, 200]);
    expect(alignNodesPositions(nodes, ["a"], "left").map((n) => n.position)).toEqual(
      nodes.map((n) => n.position),
    );
    expect(alignNodesPositions(nodes, ["a", "b", "c"], "bogus-mode").map((n) => n.position)).toEqual(
      nodes.map((n) => n.position),
    );
  });
});

describe("BlueprintCanvas computeFitTransform (F / Fit View)", () => {
  it("centers a single node in the viewport with a clamped zoom", () => {
    const fit = computeFitTransform([bpNode("a", 0, 0)], 800, 600);
    expect(fit.zoom).toBeGreaterThan(0);
    expect(fit.zoom).toBeLessThanOrEqual(1.05);
    expect(fit.scale).toBe(fit.zoom);
    expect(fit.panX).toBe(fit.x);
    // Node centre lands at the viewport centre.
    expect(fit.x + (NODE_WIDTH / 2) * fit.zoom).toBeCloseTo(400, 3);
  });

  it("zooms out further for a wider graph spread", () => {
    const tight = computeFitTransform([bpNode("a", 0, 0), bpNode("b", 300, 0)], 800, 600);
    const wide = computeFitTransform([bpNode("a", 0, 0), bpNode("b", 4000, 0)], 800, 600);
    expect(wide.zoom).toBeLessThan(tight.zoom);
    expect(wide.zoom).toBeGreaterThan(0);
  });

  it("falls back to the default home transform for an empty graph", () => {
    const fit = computeFitTransform([], 800, 600);
    expect(fit).toMatchObject({ x: 42, y: 34, zoom: 0.92 });
  });
});

/* ------------------------------------------------------------------ */
/* RhinoAI architectural templates                                     */
/* ------------------------------------------------------------------ */

describe("RHINO_AI_TEMPLATES (12 Rhino 9 architectural templates)", () => {
  const runnable = (script: string[]): string[] =>
    script.map((l) => l.trim()).filter((l) => l && !l.startsWith("#"));

  it("ships at least 12 templates with unique ids and titles", () => {
    expect(RHINO_AI_TEMPLATES.length).toBeGreaterThanOrEqual(12);
    expect(new Set(RHINO_AI_TEMPLATES.map((t) => t.id)).size).toBe(RHINO_AI_TEMPLATES.length);
    expect(new Set(RHINO_AI_TEMPLATES.map((t) => t.title)).size).toBe(RHINO_AI_TEMPLATES.length);
  });

  it("covers Architecture, SubD, Drafting and Analysis with at least two templates each", () => {
    expect(RHINO_AI_TEMPLATE_CATEGORIES).toEqual([
      "Architecture",
      "SubD",
      "Drafting",
      "Analysis",
    ]);
    for (const cat of RHINO_AI_TEMPLATE_CATEGORIES) {
      const inCat = RHINO_AI_TEMPLATES.filter((t) => t.category === cat);
      expect(inCat.length, cat).toBeGreaterThanOrEqual(2);
    }
  });

  it("gives every template a prompt and a rich multi-command script (>= 4 runnable lines)", () => {
    for (const tpl of RHINO_AI_TEMPLATES) {
      expect(tpl.prompt.trim().length, tpl.id).toBeGreaterThan(0);
      expect(tpl.script.length, tpl.id).toBeGreaterThanOrEqual(4);
      expect(runnable(tpl.script).length, tpl.id).toBeGreaterThanOrEqual(4);
      expect(tpl.script.every((l) => typeof l === "string" && l.trim().length > 0), tpl.id).toBe(true);
    }
  });

  it("uses idiomatic commands per category (SubD primitives, Make2D, Volume/Area audits)", () => {
    const subd = RHINO_AI_TEMPLATES.filter((t) => t.category === "SubD");
    expect(subd.some((t) => t.script.some((l) => l.startsWith("SubD")))).toBe(true);
    const drafting = RHINO_AI_TEMPLATES.filter((t) => t.category === "Drafting");
    expect(drafting.every((t) => t.script.some((l) => l.startsWith("Make2D")))).toBe(true);
    const analysis = RHINO_AI_TEMPLATES.filter((t) => t.category === "Analysis");
    expect(analysis.every((t) => t.script.some((l) => l === "Volume" || l === "Area"))).toBe(true);
    const arch = RHINO_AI_TEMPLATES.filter((t) => t.category === "Architecture");
    expect(arch.some((t) => t.script.some((l) => l.startsWith("Box")))).toBe(true);
  });
});
