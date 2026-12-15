import type { CurveData, TriMeshData } from "../../types/blueprint";
import { hasClosedTriangleShell } from "../meshVolumeGate";
import { axisBox } from "./axisBox";
import { boxWallOpening } from "./boxWallOpening";
import { copyPt, type Pt, toPt, toVec3 } from "./math";
import { triangleMetrics } from "./triangleMetrics";

const key = (p: readonly number[]) => p.join(",");
// Levels separated by less than roundoff are ambiguous, not dimension data.
function level(value: number, a: number, b: number, eps: number) {
  return Math.abs(value - a) <= eps ? a : Math.abs(value - b) <= eps ? b : undefined;
}
function twoLevels(values: number[], eps: number) {
  const a = Math.min(...values), b = Math.max(...values);
  if (!(b - a > 4 * eps)) return;
  const snapped = values.map(v => level(v, a, b, eps));
  return snapped.every((v): v is number => v !== undefined) ? snapped : undefined;
}

/**
 * MakeHole only: reuse the six-face rectangular cut under a rigid Z-frame.
 * The existing axis-aligned and signed Gumball Cut contracts stay exact.
 * No arbitrary angle between wall faces, tilt, mesh boolean or inferred hole.
 */
export function verticalWallOpening(wall: TriMeshData, outline: CurveData): TriMeshData | null {
  if (wall.positions.length > 36 || wall.indices.length !== 36 ||
      (outline.points.length !== 4 && outline.points.length !== 5)) return null;
  if (axisBox(wall)) return boxWallOpening(wall, outline);
  if (!hasClosedTriangleShell(wall)) return null;
  const unique = new Map(wall.positions.map(p => [key(p), p]));
  if (unique.size !== 8) return null;
  const world = [...unique.values()];
  const zLevels = [...new Set(world.map(p => p[2]))].sort((a,b)=>a-b);
  if (zLevels.length !== 2) return null;
  const [bottom, top] = zLevels, foot = world.filter(p => p[2] === bottom);
  if (foot.length !== 4) return null;

  const eps = 64 * Number.EPSILON * Math.max(1, ...world.flat().map(Math.abs));
  const [origin, ...others] = foot;
  const [short, long] = others.map(p => {
    const dx = p[0] - origin[0], dy = p[1] - origin[1];
    return {dx, dy, length: Math.hypot(dx, dy)};
  }).sort((a,b) => a.length - b.length);
  // The diagonal is the longest bottom-face segment. Using the long side
  // for the basis minimizes error when the wall thickness is small.
  if (!(short.length > 4 * eps && long.length > 4 * eps && top - bottom > 4 * eps)) return null;
  const ux = long.dx / long.length, uy = long.dy / long.length;
  const depth = -uy * short.dx + ux * short.dy;
  if (!(Math.abs(depth) > 4 * eps)) return null;
  const project = ([x,y,z]: Pt): Pt => {
    const dx = x-origin[0], dy = y-origin[1];
    return [ux*dx+uy*dy, -uy*dx+ux*dy, z];
  };

  // Every original corner must land on a *different* corner of the local
  // rectangular prism. Re-use its exact world coordinate in the replacement.
  const canonical = new Map<string, Pt>(), outer = new Map<string, Pt>();
  for (const p of world) {
    const [x,y,z] = project(p);
    const u = level(x, 0, long.length, eps), v = level(y, 0, depth, eps);
    if (u === undefined || v === undefined) return null;
    const q: Pt = [u,v,z];
    if (outer.has(key(q))) return null;
    outer.set(key(q), p);
    canonical.set(key(p), q);
  }
  const points = outline.points.map(toPt);
  if (points.some(p=>!p.every(Number.isFinite))) return null;
  if (points.length === 5 && key(points.pop()!) !== key(points[0])) return null;
  const local = points.map(project);
  if (local.some(p=>!p.every(Number.isFinite))) return null;
  const side = level(local[0][1], 0, depth, eps);
  if (side === undefined || local.some(p=>Math.abs(p[1]-side)>eps)) return null;
  const width = twoLevels(local.map(p=>p[0]), eps), height = twoLevels(local.map(p=>p[2]), eps);
  if (!width || !height || Math.min(...width) <= eps || Math.max(...width) >= long.length - eps ||
      Math.min(...height) <= bottom + eps || Math.max(...height) >= top - eps) return null;

  const original = triangleMetrics(wall.positions, wall.indices).signedVolume;
  if (!Number.isFinite(original) || !(original > 0)) return null;
  // Local axisBox tests the actual 12 triangles again, not just the projected
  // eight corners. The axis solver rejects crossed loops and incomplete faces.
  const cut = boxWallOpening(
    {...wall, positions:wall.positions.map(p=>canonical.get(key(p))!)},
    {...outline, points:local.map((_,i)=>toVec3([width[i],side,height[i]]))},
  );
  if (!cut) return null;
  const lift = (p: Pt): Pt => {
    const corner = outer.get(key(p));
    return corner ? copyPt(corner) : [origin[0]+ux*p[0]-uy*p[1], origin[1]+uy*p[0]+ux*p[1], p[2]];
  };
  const result = {
    ...cut,
    positions:cut.positions.map(lift),
    edges:cut.edges.map(lift),
    normals:cut.normals.map(([x,y,z]): Pt => [ux*x-uy*y,uy*x+ux*y,z]),
  };
  const packed = result.positions.map(p=>p.map(Math.fround));
  const expected = triangleMetrics(cut.positions, cut.indices).signedVolume;
  const actual = triangleMetrics(result.positions, result.indices).signedVolume;
  if (packed.some(p=>!p.every(Number.isFinite)) || new Set(packed.map(key)).size !== 16 ||
      !(actual > 0 && Math.abs(actual - expected) <= expected * 1e-10) ||
      !hasClosedTriangleShell(result)) return null;
  return result;
}
