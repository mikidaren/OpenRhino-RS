import { describe, expect, it } from "vitest";
import { buildCatalog, fv, iv, vecPin } from "../core/blueprint/catalog";
import { evaluateV9Node } from "../core/blueprint/v9Eval";
import { getShowcaseBlueprint } from "../core/blueprint/showcase";
import { evaluateGraphLocal } from "../core/blueprint/localEval";
import { makeBox } from "../core/geometry/meshBuilders";
import type { CurveData, PinValue, TriMeshData, Vec3 } from "../types/blueprint";

function geomPin(mesh: TriMeshData): PinValue {
  return { kind: "Geometry", value: mesh };
}
function vec3ListPin(points: Vec3[]): PinValue {
  return { kind: "Vec3List", value: points };
}
function floatListPin(values: number[]): PinValue {
  return { kind: "FloatList", value: values };
}
function geomOf(out: Record<string, PinValue> | null, id = "geometry"): TriMeshData {
  const v = out?.[id];
  if (!v || v.kind !== "Geometry") throw new Error(`expected Geometry ${id}, got ${JSON.stringify(v)}`);
  return v.value;
}
function curvesOf(out: Record<string, PinValue> | null, id = "curves"): CurveData[] {
  const v = out?.[id];
  if (!v || v.kind !== "CurveList") throw new Error(`expected CurveList ${id}, got ${JSON.stringify(v)}`);
  return v.value;
}
function floatsOf(out: Record<string, PinValue> | null, id: string): number[] {
  const v = out?.[id];
  if (!v || v.kind !== "FloatList") throw new Error(`expected FloatList ${id}, got ${JSON.stringify(v)}`);
  return v.value;
}
function fnum(out: Record<string, PinValue> | null, id: string): number {
  const v = out?.[id];
  if (!v || v.kind !== "Float") throw new Error(`expected Float ${id}, got ${JSON.stringify(v)}`);
  return v.value;
}
function signedVolume(mesh: TriMeshData): number {
  let vol = 0;
  for (let i = 0; i + 2 < mesh.indices.length; i += 3) {
    const a = mesh.positions[mesh.indices[i] as number] as [number, number, number];
    const b = mesh.positions[mesh.indices[i + 1] as number] as [number, number, number];
    const c = mesh.positions[mesh.indices[i + 2] as number] as [number, number, number];
    vol += (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6;
  }
  return Math.abs(vol);
}
function meshBounds(mesh: TriMeshData): { min: [number, number, number]; max: [number, number, number] } {
  const min: [number, number, number] = [Infinity, Infinity, Infinity];
  const max: [number, number, number] = [-Infinity, -Infinity, -Infinity];
  for (const p of mesh.positions) {
    for (let i = 0; i < 3; i += 1) {
      if ((p[i] as number) < min[i]) min[i] = p[i] as number;
      if ((p[i] as number) > max[i]) max[i] = p[i] as number;
    }
  }
  return { min, max };
}
function expectFiniteMesh(mesh: TriMeshData): void {
  expect(mesh.positions.length).toBeGreaterThan(0);
  for (const p of mesh.positions) {
    expect(Number.isFinite(p[0]) && Number.isFinite(p[1]) && Number.isFinite(p[2])).toBe(true);
  }
}

const NEW_KINDS = [
  "curve.voronoi_2d",
  "solid.delaunay_mesh",
  "solid.convex_hull_3d",
  "solid.diagrid_frame",
  "solid.waffle_ribs",
  "math.attractor_field",
  "solid.geodesic_dome",
  "curve.hex_grid",
  "solid.spiral_stair",
  "solid.voxel_massing",
  "math.solar_incidence",
  "curve.mesh_short_path",
  "curve.isolines_2d",
] as const;

describe("Q-15B catalog parity (200 nodes)", () => {
  const catalog = buildCatalog();
  const byKind = new Map(catalog.map((s) => [s.kind, s]));

  it("contains at least 200 nodes", () => {
    expect(catalog.length).toBeGreaterThanOrEqual(200);
  });

  it("has no duplicate kinds", () => {
    const kinds = catalog.map((s) => s.kind);
    expect(new Set(kinds).size).toBe(kinds.length);
  });

  it("registers each of the 13 new Q-15A kinds exactly once", () => {
    const kinds = catalog.map((s) => s.kind);
    for (const kind of NEW_KINDS) {
      expect(kinds.filter((k) => k === kind)).toHaveLength(1);
    }
  });

  it("assigns Curve/Solid/Math categories matching the kind prefixes", () => {
    for (const kind of NEW_KINDS) {
      const prefix = kind.split(".")[0] as string;
      const expected = prefix === "curve" ? "Curve" : prefix === "solid" ? "Solid" : "Math";
      expect(byKind.get(kind)?.category, kind).toBe(expected);
    }
  });

  it("marks all 13 new nodes pure and dispatchable through evaluateV9Node", () => {
    for (const kind of NEW_KINDS) {
      expect(byKind.get(kind)?.is_pure, kind).toBe(true);
      expect(evaluateV9Node(kind, {}), kind).not.toBeNull();
    }
    expect(evaluateV9Node("no.such_node", {})).toBeNull();
  });

  it("registers curve.voronoi_2d with sites/bounds_min/bounds_max pins", () => {
    const spec = byKind.get("curve.voronoi_2d");
    expect(spec?.inputs.map((p) => p.id)).toEqual(["sites", "bounds_min", "bounds_max"]);
    expect(spec?.outputs.map((p) => p.id)).toEqual(["curves"]);
  });

  it("registers solid.diagrid_frame with the Q-15A signature pins", () => {
    const spec = byKind.get("solid.diagrid_frame");
    expect(spec?.inputs.map((p) => p.id)).toEqual([
      "radius_bottom", "radius_top", "height", "u_divisions", "v_divisions", "member_radius",
    ]);
    expect(spec?.outputs.map((p) => p.id)).toEqual(["geometry"]);
  });

  it("registers solid.spiral_stair and curve.isolines_2d signature pins", () => {
    expect(byKind.get("solid.spiral_stair")?.inputs.map((p) => p.id)).toEqual([
      "center", "inner_radius", "outer_radius", "height", "turns", "steps",
    ]);
    expect(byKind.get("curve.isolines_2d")?.inputs.map((p) => p.id)).toEqual([
      "values", "cols", "rows", "bounds_min", "bounds_max", "level",
    ]);
  });
});

describe("curve.voronoi_2d", () => {
  const sites: Vec3[] = [
    { x: -5, y: -5, z: 0 }, { x: 5, y: -5, z: 0 },
    { x: -5, y: 5, z: 0 }, { x: 5, y: 5, z: 0 },
  ];

  it("produces one closed cell per site clipped to the bounds", () => {
    const out = evaluateV9Node("curve.voronoi_2d", {
      sites: vec3ListPin(sites),
      bounds_min: vecPin(-10, -10, 2),
      bounds_max: vecPin(10, 10, 2),
    });
    const curves = curvesOf(out);
    expect(curves).toHaveLength(4);
    for (const c of curves) {
      expect(c.closed).toBe(true);
      expect(c.points.length).toBeGreaterThanOrEqual(3);
      for (const p of c.points) {
        expect(p.x).toBeGreaterThanOrEqual(-10);
        expect(p.x).toBeLessThanOrEqual(10);
        expect(p.y).toBeGreaterThanOrEqual(-10);
        expect(p.y).toBeLessThanOrEqual(10);
        expect(p.z).toBe(2);
      }
    }
  });

  it("a single site fills the whole bounds rectangle", () => {
    const out = evaluateV9Node("curve.voronoi_2d", {
      sites: vec3ListPin([{ x: 0, y: 0, z: 0 }]),
      bounds_min: vecPin(-3, -2, 0),
      bounds_max: vecPin(7, 4, 0),
    });
    const curves = curvesOf(out);
    expect(curves).toHaveLength(1);
    expect(curves[0]?.points).toHaveLength(4);
  });

  it("falls back to a deterministic 3x3 site grid when sites is empty", () => {
    const out = evaluateV9Node("curve.voronoi_2d", {
      sites: vec3ListPin([]),
      bounds_min: vecPin(-10, -10, 0),
      bounds_max: vecPin(10, 10, 0),
    });
    expect(curvesOf(out).length).toBeGreaterThanOrEqual(9);
  });
});

describe("solid.delaunay_mesh", () => {
  const grid: Vec3[] = [];
  for (const y of [-4, 0, 4]) {
    for (const x of [-4, 0, 4]) {
      grid.push({ x, y, z: x === 0 && y === 0 ? 3 : 0 });
    }
  }

  it("triangulates a point grid into a non-empty mesh", () => {
    const mesh = geomOf(evaluateV9Node("solid.delaunay_mesh", { points: vec3ListPin(grid) }));
    expect(mesh.indices.length).toBeGreaterThan(0);
    expectFiniteMesh(mesh);
  });

  it("keeps every output vertex on an input point (z preserved)", () => {
    const mesh = geomOf(evaluateV9Node("solid.delaunay_mesh", { points: vec3ListPin(grid) }));
    const keys = new Set(grid.map((p) => `${p.x},${p.y}`));
    for (const p of mesh.positions) {
      expect(keys.has(`${p[0]},${p[1]}`)).toBe(true);
    }
    expect(mesh.positions.some((p) => p[2] === 3)).toBe(true);
  });

  it("falls back to a ring of points for fewer than three inputs", () => {
    const mesh = geomOf(evaluateV9Node("solid.delaunay_mesh", { points: vec3ListPin([]) }));
    expect(mesh.indices.length).toBeGreaterThan(0);
    expectFiniteMesh(mesh);
  });
});

describe("solid.convex_hull_3d", () => {
  const corners: Vec3[] = [];
  for (const x of [-1, 1]) {
    for (const y of [-1, 1]) {
      for (const z of [-1, 1]) {
        corners.push({ x, y, z });
      }
    }
  }

  it("builds the exact hull volume of a cube (8)", () => {
    const mesh = geomOf(evaluateV9Node("solid.convex_hull_3d", { points: vec3ListPin(corners) }));
    expect(mesh.indices.length).toBeGreaterThan(0);
    expect(signedVolume(mesh)).toBeCloseTo(8, 4);
  });

  it("ignores interior points", () => {
    const mesh = geomOf(evaluateV9Node("solid.convex_hull_3d", {
      points: vec3ListPin([...corners, { x: 0, y: 0, z: 0 }]),
    }));
    expect(signedVolume(mesh)).toBeCloseTo(8, 4);
  });

  it("falls back to a tetrahedron for fewer than four points", () => {
    const mesh = geomOf(evaluateV9Node("solid.convex_hull_3d", { points: vec3ListPin([]) }));
    expect(mesh.indices.length).toBeGreaterThan(0);
    expect(signedVolume(mesh)).toBeGreaterThan(0);
  });
});

describe("solid.diagrid_frame", () => {
  const frame = (): TriMeshData => geomOf(evaluateV9Node("solid.diagrid_frame", {
    radius_bottom: fv(8),
    radius_top: fv(5),
    height: fv(30),
    u_divisions: iv(12),
    v_divisions: iv(6),
    member_radius: fv(0.28),
  }));

  it("builds a non-empty frame mesh", () => {
    const mesh = frame();
    expect(mesh.indices.length).toBeGreaterThan(0);
    expectFiniteMesh(mesh);
  });

  it("spans the requested height from z=0 (within one member radius)", () => {
    const b = meshBounds(frame());
    expect(b.min[2]).toBeGreaterThan(-0.5);
    expect(b.min[2]).toBeLessThanOrEqual(0);
    expect(b.max[2]).toBeGreaterThan(29.5);
    expect(b.max[2] - b.min[2]).toBeGreaterThan(30);
    expect(b.max[2] - b.min[2]).toBeLessThan(31);
  });

  it("tapers: the top ring radius is smaller than the bottom ring", () => {
    const mesh = frame();
    const maxR = (sel: (z: number) => boolean): number => Math.max(
      ...mesh.positions.filter((p) => sel(p[2] as number)).map((p) => Math.hypot(p[0] as number, p[1] as number)),
    );
    expect(maxR((z) => z > 29.5)).toBeLessThan(6);
    expect(maxR((z) => z < 0.5)).toBeGreaterThan(7.5);
  });
});

describe("solid.waffle_ribs", () => {
  const slab = makeBox(10, 10, 2, { x: 0, y: 0, z: 1 });

  it("builds rib walls under a slab mesh", () => {
    const mesh = geomOf(evaluateV9Node("solid.waffle_ribs", {
      geometry: geomPin(slab),
      nx: iv(5),
      ny: iv(5),
      thickness: fv(0.15),
    }));
    expect(mesh.indices.length).toBeGreaterThan(0);
    expectFiniteMesh(mesh);
  });

  it("hangs ribs from the slab top down to the slab bottom", () => {
    const mesh = geomOf(evaluateV9Node("solid.waffle_ribs", {
      geometry: geomPin(slab),
      nx: iv(3),
      ny: iv(3),
      thickness: fv(0.15),
    }));
    const b = meshBounds(mesh);
    expect(b.min[2]).toBeCloseTo(0, 5);
    expect(b.max[2]).toBeLessThanOrEqual(2 + 1e-9);
  });

  it("more ribs produce more triangles", () => {
    const sparse = geomOf(evaluateV9Node("solid.waffle_ribs", {
      geometry: geomPin(slab), nx: iv(1), ny: iv(1), thickness: fv(0.15),
    }));
    const dense = geomOf(evaluateV9Node("solid.waffle_ribs", {
      geometry: geomPin(slab), nx: iv(6), ny: iv(6), thickness: fv(0.15),
    }));
    expect(dense.indices.length).toBeGreaterThan(sparse.indices.length);
  });
});

describe("math.attractor_field", () => {
  it("returns max_val at an attractor and min_val far away", () => {
    const out = evaluateV9Node("math.attractor_field", {
      points: vec3ListPin([{ x: 0, y: 0, z: 0 }, { x: 100, y: 0, z: 0 }]),
      attractors: vec3ListPin([{ x: 0, y: 0, z: 0 }]),
      radius: fv(10),
      min_val: fv(0),
      max_val: fv(1),
    });
    const values = floatsOf(out, "values");
    expect(values[0]).toBeCloseTo(1, 8);
    expect(values[1]).toBe(0);
  });

  it("falls off linearly halfway to the radius", () => {
    const out = evaluateV9Node("math.attractor_field", {
      points: vec3ListPin([{ x: 5, y: 0, z: 0 }]),
      attractors: vec3ListPin([{ x: 0, y: 0, z: 0 }]),
      radius: fv(10),
      min_val: fv(2),
      max_val: fv(6),
    });
    expect(floatsOf(out, "values")[0]).toBeCloseTo(4, 8);
  });

  it("reports min_val everywhere when there are no attractors", () => {
    const out = evaluateV9Node("math.attractor_field", {
      points: vec3ListPin([{ x: 0, y: 0, z: 0 }, { x: 1, y: 1, z: 1 }]),
      attractors: vec3ListPin([]),
      radius: fv(10),
      min_val: fv(-1),
      max_val: fv(1),
    });
    expect(floatsOf(out, "values")).toEqual([-1, -1]);
  });
});

describe("solid.geodesic_dome", () => {
  it("frequency 1 subdivides the icosahedron into 80 triangles", () => {
    const mesh = geomOf(evaluateV9Node("solid.geodesic_dome", {
      center: vecPin(0, 0, 0), radius: fv(6), frequency: iv(1),
    }));
    expect(mesh.indices.length).toBe(80 * 3);
  });

  it("places every vertex exactly on the sphere", () => {
    const center = { x: 1, y: 2, z: 3 };
    const mesh = geomOf(evaluateV9Node("solid.geodesic_dome", {
      center: vecPin(center.x, center.y, center.z), radius: fv(5), frequency: iv(2),
    }));
    for (const p of mesh.positions) {
      const d = Math.hypot((p[0] as number) - center.x, (p[1] as number) - center.y, (p[2] as number) - center.z);
      expect(d).toBeCloseTo(5, 5);
    }
  });

  it("frequency 2 quadruples the triangle count again", () => {
    const mesh = geomOf(evaluateV9Node("solid.geodesic_dome", {
      center: vecPin(0, 0, 0), radius: fv(6), frequency: iv(2),
    }));
    expect(mesh.indices.length).toBe(320 * 3);
  });
});

describe("curve.hex_grid", () => {
  it("creates cols*rows closed hexagons of 6 points", () => {
    const out = evaluateV9Node("curve.hex_grid", {
      origin: vecPin(0, 0, 1), cols: iv(3), rows: iv(2), radius: fv(1.5),
    });
    const curves = curvesOf(out);
    expect(curves).toHaveLength(6);
    for (const c of curves) {
      expect(c.closed).toBe(true);
      expect(c.points).toHaveLength(6);
    }
  });

  it("places vertices at the requested radius from each hex centre", () => {
    const out = evaluateV9Node("curve.hex_grid", {
      origin: vecPin(2, 3, 0.5), cols: iv(1), rows: iv(1), radius: fv(2),
    });
    const curve = curvesOf(out)[0] as CurveData;
    const cx = curve.points.reduce((s, p) => s + p.x, 0) / curve.points.length;
    const cy = curve.points.reduce((s, p) => s + p.y, 0) / curve.points.length;
    for (const p of curve.points) {
      expect(Math.hypot(p.x - cx, p.y - cy)).toBeCloseTo(2, 6);
      expect(p.z).toBe(0.5);
    }
  });

  it("a 1x1 grid is a single hexagon", () => {
    const out = evaluateV9Node("curve.hex_grid", {
      origin: vecPin(0, 0, 0), cols: iv(1), rows: iv(1), radius: fv(1),
    });
    expect(curvesOf(out)).toHaveLength(1);
  });
});

describe("solid.spiral_stair", () => {
  const stair = (steps: number): TriMeshData => geomOf(evaluateV9Node("solid.spiral_stair", {
    center: vecPin(0, 0, 0),
    inner_radius: fv(1),
    outer_radius: fv(4),
    height: fv(6),
    turns: fv(1),
    steps: iv(steps),
  }));

  it("builds a non-empty tread mesh", () => {
    const mesh = stair(18);
    expect(mesh.indices.length).toBeGreaterThan(0);
    expectFiniteMesh(mesh);
  });

  it("rises from the first tread to exactly center.z + height", () => {
    const b = meshBounds(stair(18));
    expect(b.max[2]).toBeCloseTo(6, 6);
    expect(b.min[2]).toBeGreaterThanOrEqual(0);
    expect(Math.max(b.max[0], b.max[1])).toBeLessThanOrEqual(4 + 1e-9);
  });

  it("more steps produce more triangles", () => {
    expect(stair(36).indices.length).toBeGreaterThan(stair(9).indices.length);
  });
});

describe("solid.voxel_massing", () => {
  const box = makeBox(4, 4, 2, { x: 0, y: 0, z: 1 });

  it("voxelises a box into a massing mesh spanning the box", () => {
    const mesh = geomOf(evaluateV9Node("solid.voxel_massing", {
      geometry: geomPin(box), voxel_size: fv(1),
    }));
    expect(mesh.indices.length).toBeGreaterThan(0);
    expectFiniteMesh(mesh);
    const b = meshBounds(mesh);
    expect(b.max[0] - b.min[0]).toBeGreaterThan(3.5);
    expect(b.max[1] - b.min[1]).toBeGreaterThan(3.5);
    expect(b.max[2] - b.min[2]).toBeGreaterThan(1.5);
  });

  it("a finer voxel size produces more geometry than a coarse one", () => {
    const fine = geomOf(evaluateV9Node("solid.voxel_massing", {
      geometry: geomPin(box), voxel_size: fv(0.5),
    }));
    const coarse = geomOf(evaluateV9Node("solid.voxel_massing", {
      geometry: geomPin(box), voxel_size: fv(2),
    }));
    expect(fine.positions.length).toBeGreaterThan(coarse.positions.length);
  });

  it("falls back to a default box when the geometry is empty", () => {
    const mesh = geomOf(evaluateV9Node("solid.voxel_massing", { voxel_size: fv(1) }));
    expect(mesh.indices.length).toBeGreaterThan(0);
  });
});

describe("math.solar_incidence", () => {
  const box = makeBox(2, 2, 2, { x: 0, y: 0, z: 0 });

  it("returns one clamped incidence per triangle plus their mean", () => {
    const out = evaluateV9Node("math.solar_incidence", {
      geometry: geomPin(box),
      sun_dir: vecPin(0.5, -0.5, 1),
    });
    const values = floatsOf(out, "incidences");
    expect(values).toHaveLength(box.indices.length / 3);
    for (const v of values) {
      expect(v).toBeGreaterThanOrEqual(0);
      expect(v).toBeLessThanOrEqual(1);
    }
    const mean = values.reduce((s, v) => s + v, 0) / values.length;
    expect(fnum(out, "average")).toBeCloseTo(mean, 8);
    expect(floatsOf(out, "values")).toEqual(values);
  });

  it("a sun overhead lights the top faces fully and the bottom not at all", () => {
    const out = evaluateV9Node("math.solar_incidence", {
      geometry: geomPin(box),
      sun_dir: vecPin(0, 0, 1),
    });
    const values = floatsOf(out, "incidences");
    expect(Math.max(...values)).toBeCloseTo(1, 8);
    expect(Math.min(...values)).toBeCloseTo(0, 8);
  });

  it("a sun below lights the bottom faces instead", () => {
    const out = evaluateV9Node("math.solar_incidence", {
      geometry: geomPin(box),
      sun_dir: vecPin(0, 0, -1),
    });
    const values = floatsOf(out, "incidences");
    expect(Math.max(...values)).toBeCloseTo(1, 8);
    expect(fnum(out, "average")).toBeGreaterThan(0);
  });
});

describe("curve.mesh_short_path", () => {
  const box = makeBox(2, 2, 2, { x: 0, y: 0, z: 0 });

  it("routes along welded box corners from start to end vertex", () => {
    const out = evaluateV9Node("curve.mesh_short_path", {
      geometry: geomPin(box),
      start_vertex: iv(0),
      end_vertex: iv(7),
    });
    const v = out?.curve;
    if (!v || v.kind !== "Curve") throw new Error("expected Curve output");
    const points = v.value.points;
    expect(points.length).toBeGreaterThanOrEqual(2);
    const cornerSet = new Set<string>();
    for (const x of [-1, 1]) for (const y of [-1, 1]) for (const z of [-1, 1]) cornerSet.add(`${x},${y},${z}`);
    for (const p of points) {
      expect(cornerSet.has(`${p.x},${p.y},${p.z}`)).toBe(true);
    }
    const first = points[0] as Vec3;
    const last = points[points.length - 1] as Vec3;
    expect(first.x === last.x && first.y === last.y && first.z === last.z).toBe(false);
  });

  it("start == end yields a single-point curve", () => {
    const out = evaluateV9Node("curve.mesh_short_path", {
      geometry: geomPin(box),
      start_vertex: iv(3),
      end_vertex: iv(3),
    });
    const v = out?.curve;
    if (!v || v.kind !== "Curve") throw new Error("expected Curve output");
    expect(v.value.points).toHaveLength(1);
  });

  it("empty geometry yields an empty curve", () => {
    const out = evaluateV9Node("curve.mesh_short_path", {
      start_vertex: iv(0),
      end_vertex: iv(1),
    });
    const v = out?.curve;
    if (!v || v.kind !== "Curve") throw new Error("expected Curve output");
    expect(v.value.points).toHaveLength(0);
  });
});

describe("curve.isolines_2d", () => {
  const field = (cols: number, rows: number): number[] => {
    const vals: number[] = [];
    for (let r = 0; r < rows; r += 1) {
      for (let c = 0; c < cols; c += 1) {
        const x = c / (cols - 1) - 0.5;
        const y = r / (rows - 1) - 0.5;
        vals.push(Math.exp(-(x * x + y * y) * 8));
      }
    }
    return vals;
  };

  it("extracts contour curves inside the bounds for a radial field", () => {
    const out = evaluateV9Node("curve.isolines_2d", {
      values: floatListPin(field(9, 9)),
      cols: iv(9),
      rows: iv(9),
      bounds_min: vecPin(0, 0, 0),
      bounds_max: vecPin(10, 10, 0),
      level: fv(0.5),
    });
    const curves = curvesOf(out);
    expect(curves.length).toBeGreaterThan(0);
    for (const c of curves) {
      for (const p of c.points) {
        expect(p.x).toBeGreaterThanOrEqual(0);
        expect(p.x).toBeLessThanOrEqual(10);
        expect(p.y).toBeGreaterThanOrEqual(0);
        expect(p.y).toBeLessThanOrEqual(10);
      }
    }
  });

  it("a level above the field maximum yields no curves", () => {
    const out = evaluateV9Node("curve.isolines_2d", {
      values: floatListPin(field(9, 9)),
      cols: iv(9),
      rows: iv(9),
      bounds_min: vecPin(0, 0, 0),
      bounds_max: vecPin(10, 10, 0),
      level: fv(2),
    });
    expect(curvesOf(out)).toHaveLength(0);
  });

  it("chains the radial contour into a closed loop", () => {
    const out = evaluateV9Node("curve.isolines_2d", {
      values: floatListPin(field(9, 9)),
      cols: iv(9),
      rows: iv(9),
      bounds_min: vecPin(0, 0, 0),
      bounds_max: vecPin(10, 10, 0),
      level: fv(0.5),
    });
    expect(curvesOf(out).some((c) => c.closed)).toBe(true);
  });
});

describe("Q-15B showcases", () => {
  it("voronoi_pavilion is built from the new Voronoi/geodesic/hex nodes", () => {
    const graph = getShowcaseBlueprint("voronoi_pavilion");
    expect(graph.name).toBe("showcase_voronoi_geodesic_pavilion");
    const kinds = new Set(graph.nodes.map((n) => n.kind));
    expect(kinds.has("curve.voronoi_2d")).toBe(true);
    expect(kinds.has("solid.geodesic_dome")).toBe(true);
    expect(kinds.has("curve.hex_grid")).toBe(true);
    expect(kinds.has("output.viewport")).toBe(true);
    expect(graph.wires.length).toBeGreaterThan(0);
  });

  it("voronoi_pavilion evaluates locally to finite meshes spanning the canopy height", () => {
    const result = evaluateGraphLocal(getShowcaseBlueprint("voronoi_pavilion"));
    expect(result.meshes.length).toBeGreaterThan(0);
    for (const mesh of result.meshes) expectFiniteMesh(mesh);
    const all = result.meshes.flatMap((m) => m.positions);
    const spanZ = Math.max(...all.map((p) => p[2] as number)) - Math.min(...all.map((p) => p[2] as number));
    const spanX = Math.max(...all.map((p) => p[0] as number)) - Math.min(...all.map((p) => p[0] as number));
    expect(spanZ).toBeGreaterThan(10);
    expect(spanX).toBeGreaterThan(20);
  });

  it("diagrid_tower is built from the new diagrid/waffle/voxel nodes", () => {
    const graph = getShowcaseBlueprint("diagrid_tower");
    expect(graph.name).toBe("showcase_diagrid_waffle_tower");
    const kinds = new Set(graph.nodes.map((n) => n.kind));
    expect(kinds.has("solid.diagrid_frame")).toBe(true);
    expect(kinds.has("solid.waffle_ribs")).toBe(true);
    expect(kinds.has("solid.voxel_massing")).toBe(true);
    expect(kinds.has("output.viewport")).toBe(true);
    expect(graph.wires.length).toBeGreaterThan(0);
  });

  it("diagrid_tower evaluates locally to finite meshes spanning the tower height", () => {
    const result = evaluateGraphLocal(getShowcaseBlueprint("diagrid_tower"));
    expect(result.meshes.length).toBeGreaterThan(0);
    for (const mesh of result.meshes) expectFiniteMesh(mesh);
    const all = result.meshes.flatMap((m) => m.positions);
    const spanZ = Math.max(...all.map((p) => p[2] as number)) - Math.min(...all.map((p) => p[2] as number));
    expect(spanZ).toBeGreaterThan(25);
  });
});
