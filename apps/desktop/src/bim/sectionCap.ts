import {
  ShapeUtils,
  Vector2,
  Mesh,
  MeshBasicMaterial,
  BufferGeometry,
  Float32BufferAttribute,
  DoubleSide,
  type Group,
} from "three";
import type { TriMeshData } from "../types/blueprint";
import type { ClippingPlaneConfig as Plane } from "../viewport/controlPoints";
import type { Item, Category } from "./index";
import { clipBody } from "./sections";

type Point = [number, number, number];
export type Panel = {
  category: Category;
  rings: Vector2[][];
  faces: Vector2[][];
  edges: Point[][];
  triangles: Point[][];
};
const key = (p: Vector2) => Math.round(p.x * 1e7) + "," + Math.round(p.y * 1e7);
export function loops(lines: Vector2[][]) {
  const nodes = new Map<string, Vector2>(),
    next = new Map<string, Set<string>>();
  for (const [a, b] of lines) {
    const u = key(a),
      v = key(b);
    if (u === v) continue;
    nodes.set(u, a);
    nodes.set(v, b);
    // Interior edges of a coplanar patch occur twice.
    for (const [i, j] of [
      [u, v],
      [v, u],
    ]) {
      const n = next.get(i) ?? new Set<string>();
      if (!n.delete(j)) n.add(j);
      next.set(i, n);
    }
  }
  const seen = new Set<string>(),
    rings: Vector2[][] = [];
  for (const start of nodes.keys()) {
    let at = start,
      last = "";
    const ring: Vector2[] = [];
    while (!seen.has(at) && next.get(at)?.size === 2) {
      seen.add(at);
      ring.push(nodes.get(at)!);
      const dest = [...next.get(at)!].find((n) => n !== last)!;
      last = at;
      at = dest;
    }
    if (
      at === start &&
      ring.length >= 3 &&
      Math.abs(ShapeUtils.area(ring)) > 1e-12
    )
      rings.push(ring);
  }
  return rings;
}
function inside(p: Vector2, r: Vector2[]) {
  let hit = false;
  for (let i = 0, j = r.length - 1; i < r.length; j = i++) {
    const a = r[i],
      b = r[j];
    if (
      a.y > p.y !== b.y > p.y &&
      p.x < ((b.x - a.x) * (p.y - a.y)) / (b.y - a.y) + a.x
    )
      hit = !hit;
  }
  return hit;
}
export function triangulate(rings: Vector2[][]) {
  const safe = (rings ?? []).filter(
    (r) => Array.isArray(r) && r.length >= 3,
  );
  const depths = safe.map(
    (r) => safe.filter((s) => s !== r && inside(r[0], s)).length,
  );
  return safe.flatMap((r, i) => {
    if (depths[i] % 2) return [];
    const holes = safe.filter(
        (s, j) => depths[j] === depths[i] + 1 && inside(s[0], r),
      ),
      points = [r, ...holes].flat();
    try {
      return ShapeUtils.triangulateShape(r, holes).map((t) =>
        t.map((k) => points[k]),
      );
    } catch {
      return [];
    }
  });
}
// Keep depth positive towards the viewer, independent of the cut axis.
export function panels(
  items: Iterable<Item>,
  plane: Plane,
  hidden: ReadonlySet<string>,
  drawing = false,
) {
  const result: Panel[] = [],
    d = "xyz".indexOf(plane.axis),
    sign = plane.flip ? -1 : 1;
  if (d < 0 || !Number.isFinite(plane.position)) return result;
  for (const item of items) {
    const src = item.cache;
    if (!src || hidden.has(item.objectId)) continue;
    const c = clipBody(src, plane.position, plane.axis, plane.flip);
    if (!c || (!drawing && c === src)) continue;
    const { origin: o, x_axis: x, y_axis: y, normal: z } = c.placement;
    if (
      !o ||
      !x ||
      !y ||
      !z ||
      ![o.x, o.y, o.z, x.x, x.y, x.z, y.x, y.y, y.z, z.x, z.y, z.z].every(
        Number.isFinite,
      )
    )
      continue;
    function project([a, b, h]: readonly number[]): Point {
      const w = [
        o.x + a * x.x + b * y.x + h * z.x,
        o.y + a * x.y + b * y.y + h * z.y,
        o.z + a * x.z + b * y.z + h * z.z,
      ];
      return [
        sign * w[(d + 1) % 3],
        w[(d + 2) % 3],
        sign * (w[d] - plane.position),
      ];
    }
    const pts = c.positions.map(project),
      lines: Vector2[][] = [],
      triangles: Point[][] = [],
      edges: Point[][] = [];
    const solid =
      !src.openShell &&
      !src.planarSheet &&
      src !== c &&
      pts.some((p) => p[2] < -1e-8);
    for (let i = 0; i < c.indices.length; i += 3) {
      const tri = [
        pts[c.indices[i]],
        pts[c.indices[i + 1]],
        pts[c.indices[i + 2]],
      ];
      if (drawing) triangles.push(tri);
      if (solid) {
        const pair = tri.filter((p) => Math.abs(p[2]) < 1e-8);
        if (pair.length === 2)
          lines.push(pair.map(([u, v]) => new Vector2(u, v)));
      }
    }
    if (drawing)
      for (let i = 1; i < c.edges.length; i += 2)
        edges.push([project(c.edges[i - 1]), project(c.edges[i])]);
    const rings = loops(lines);
    result.push({
      category: item.category,
      rings,
      faces: triangulate(rings),
      edges,
      triangles,
    });
  }
  return result;
}
export function caps(parts: Panel[], plane: Plane, light: boolean) {
  const make = (id: string, color: Point): TriMeshData => ({
    id,
    name: id,
    layer: "Section",
    color,
    positions: [],
    indices: [],
    normals: [],
    edges: [],
  });
  const fill = make("bim:cap", light ? [211, 208, 194] : [39, 41, 43]),
    ink = make("bim:outline", [15, 16, 17]);
  const sign = plane.flip ? -1 : 1;
  function add(m: TriMeshData, vs: Vector2[], lift = 0) {
    if (!Array.isArray(vs) || vs.length < 3) return;
    const n = m.positions.length;
    for (const { x, y } of vs) {
      const h = plane.position + lift * sign,
        u = x * sign;
      m.positions.push(
        plane.axis === "x"
          ? [h, u, y]
          : plane.axis === "y"
            ? [y, h, u]
            : [u, y, h],
      );
    }
    m.indices.push(n, n + 1, n + 2);
    if (vs.length === 4) m.indices.push(n, n + 2, n + 3);
  }
  for (const { rings, faces } of parts) {
    for (const face of faces) add(fill, face);
    for (const ring of rings)
      ring.forEach((a, i) => {
        const b = ring[(i + 1) % ring.length],
          v = new Vector2(a.y - b.y, b.x - a.x)
            .normalize()
            .multiplyScalar(0.009);
        add(
          ink,
          [
            a.clone().sub(v),
            b.clone().sub(v),
            b.clone().add(v),
            a.clone().add(v),
          ],
          0.0002,
        );
      });
  }
  return [fill, ink].filter((m) => m.indices.length);
}
export function mountCaps(root: Group, data: TriMeshData[]) {
  const meshes = data.map((m) => {
    const g = new BufferGeometry();
    g.setAttribute(
      "position",
      new Float32BufferAttribute(m.positions.flat(), 3),
    );
    g.setIndex(m.indices);
    const [r, b, c] = m.color;
    const mesh = new Mesh(
      g,
      new MeshBasicMaterial({
        color: (r << 16) + (b << 8) + c,
        side: DoubleSide,
        polygonOffset: true,
        polygonOffsetFactor: -1,
        polygonOffsetUnits: -1,
      }),
    );
    mesh.raycast = () => {};
    root.add(mesh);
    return mesh;
  });
  return () => {
    for (const m of meshes) {
      m.removeFromParent();
      m.material.dispose();
      m.geometry.dispose();
    }
  };
}
