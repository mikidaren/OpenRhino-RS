import type {
  KernelReadProjectionV2,
  KernelRenderCacheV2,
} from "../app/kernelReadProjectionV2";
import { bounds } from "./compare";
import type { Level } from "./index";

export function cutHeight(levels: Level[], level: Level) {
  const base = level.elevation;
  if (base == null) return;
  const next = levels.find(
    (l) => l.elevation != null && l.elevation > base,
  )?.elevation;
  let top = next ?? base;
  if (next == null)
    for (const item of level.items)
      top = Math.max(top, bounds(item)?.hi[2] ?? base);
  return +(base + 0.75 * (top > base ? top - base : 3)).toFixed(6);
}

type V = readonly [number, number, number];
type Vertex = { p: V; n: V; z: number };
function mix(a: V, b: V, t: number): V {
  return [
    a[0] + (b[0] - a[0]) * t,
    a[1] + (b[1] - a[1]) * t,
    a[2] + (b[2] - a[2]) * t,
  ];
}
function cross(a: Vertex, b: Vertex) {
  if (
    !Number.isFinite(a.z) ||
    !Number.isFinite(b.z) ||
    a.z === b.z
  )
    return undefined;
  const t = a.z / (a.z - b.z);
  const n = mix(a.n, b.n, t),
    length = Math.hypot(...n) || 1;
  return {
    p: mix(a.p, b.p, t),
    n: n.map((x) => x / length) as unknown as V,
    z: 0,
  };
}
// Render consumes triangles directly, so clipping materials alone cannot
// cut a path-traced frame. Keep the native face IDs on the surviving triangles.
export function clipBody(
  c: KernelRenderCacheV2,
  height: number,
  axis: "x" | "y" | "z" = "z",
  flip = false,
): KernelRenderCacheV2 | undefined {
  const { origin, x_axis: x, y_axis: y, normal: z } = c.placement;
  const distance = (p: V) =>
    (flip ? -1 : 1) *
    (origin[axis] - height + p[0] * x[axis] + p[1] * y[axis] + p[2] * z[axis]);
  const ds = c.positions.map(distance);
  if (ds.some((d) => !Number.isFinite(d))) return;
  if (ds.every((d) => d <= 0)) return c;
  if (ds.every((d) => d > 0)) return;
  const positions: V[] = [],
    normals: V[] = [],
    indices: number[] = [],
    triangleFaceIds: string[] = [],
    edges: V[] = [],
    edgeSegmentIds: string[] = [];
  for (let i = 0; i < c.indices.length; i += 3) {
    const polygon: Vertex[] = [];
    const triangle = c.indices
      .slice(i, i + 3)
      .map((k) => ({ p: c.positions[k], n: c.normals[k], z: ds[k] }));
    for (let k = 0; k < 3; k++) {
      const a = triangle[k],
        b = triangle[(k + 1) % 3];
      if (a.z <= 0) polygon.push(a);
      if (a.z * b.z < 0) {
        const c = cross(a, b);
        if (c) polygon.push(c);
      }
    }
    if (polygon.length < 3) continue;
    const start = positions.length;
    for (const v of polygon) {
      positions.push(v.p);
      normals.push(v.n);
    }
    for (let k = 2; k < polygon.length; k++) {
      indices.push(start, start + k - 1, start + k);
      triangleFaceIds.push(c.triangleFaceIds[i / 3]);
    }
  }
  if (!indices.length) return;
  for (let i = 0; i < c.edges.length; i += 2) {
    const a = c.edges[i],
      b = c.edges[i + 1],
      u = distance(a),
      v = distance(b);
    if (u > 0 && v > 0) continue;
    if (!Number.isFinite(u) || !Number.isFinite(v)) continue;
    const t = u === v ? 0 : u / (u - v);
    edges.push(
      u <= 0 ? a : mix(a, b, t),
      v <= 0 ? b : mix(a, b, t),
    );
    edgeSegmentIds.push(c.edgeSegmentIds[i / 2]);
  }
  return {
    ...c,
    positions,
    normals,
    indices,
    triangleFaceIds,
    edges,
    edgeSegmentIds,
  };
}
export function renderSlice(
  view: KernelReadProjectionV2,
  height: number,
  axis: "x" | "y" | "z" = "z",
  flip = false,
): KernelReadProjectionV2 {
  const caches: KernelRenderCacheV2[] = [];
  for (const c of view.caches) {
    const clipped = clipBody(c, height, axis, flip);
    if (clipped) caches.push(clipped);
  }
  return { ...view, caches };
}
