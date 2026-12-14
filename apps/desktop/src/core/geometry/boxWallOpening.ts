import type { CurveData, TriMeshData } from "../../types/blueprint";
import { hasClosedTriangleShell } from "../meshVolumeGate";
import { axisBox } from "./axisBox";
import { type Pt, toPt } from "./math";
import { addEdge, addQuad } from "./meshBuilders";
import { triangleMetrics } from "./triangleMetrics";

// Do not collapse a jamb, sill or opening when the display packs coordinates.
function separated(...levels: number[]): boolean {
  const packed = levels.map(Math.fround);
  return packed.every((x, i) => Number.isFinite(x) && (i === 0 || x > packed[i - 1]));
}

/**
 * One rectangular through-opening in an ordinary box wall, never a mesh CSG
 * fallback. Candidate only: the caller must revalidate both committed objects,
 * selection, ownership, visibility and locks before replacing the original ID.
 */
export function boxWallOpening(wall: TriMeshData, outline: CurveData): TriMeshData | null {
  if (!wall.id || !outline.id || wall.id === outline.id || !wall.layer || wall.layer !== outline.layer ||
      wall.bakeSource || outline.bakeSource || wall.vertexColors || wall.heatmapMeta ||
      !outline.closed || !["Polyline", "Rectangle"].includes(outline.kind) ||
      (outline.points.length !== 4 && outline.points.length !== 5)) return null;
  const box = axisBox(wall);
  if (!box) return null;
  const { lo, hi } = box;
  const points = outline.points.map(toPt);
  if (points.length === 5 && points.pop()!.some((x, k) => x !== points[0][k])) return null;
  if (points.some(p => !p.every(Number.isFinite)) || new Set(points.map(p => p.join())).size !== 4) return null;

  const depth = hi[0] - lo[0] < hi[1] - lo[1] ? 0 : 1;
  const width = 1 - depth;
  const d = hi[depth] - lo[depth], w = hi[width] - lo[width], h = hi[2] - lo[2];
  const side = points[0][depth];
  if (!(d < w && d < h && (side === lo[depth] || side === hi[depth])) ||
      points.some(p => p[depth] !== side)) return null;

  const u = points.map(p => p[width]), z = points.map(p => p[2]);
  if (new Set(u).size !== 2 || new Set(z).size !== 2 ||
      points.some((p, i) => {
        const q = points[(i + 1) % 4];
        return p[width] !== q[width] && p[2] !== q[2];
      })) return null;
  const left = Math.min(...u), right = Math.max(...u);
  const sill = Math.min(...z), head = Math.max(...z);
  if (!separated(lo[depth], hi[depth]) || !separated(lo[width], left, right, hi[width]) ||
      !separated(lo[2], sill, head, hi[2])) return null;

  // Consistent corner order looking from the positive depth axis. Matching
  // outer and inner corners partition each cap into four convex trapezoids.
  const ring = (a: number, b: number, bottom: number, top: number, t: number): Pt[] =>
    depth === 0
      ? [[t,a,bottom], [t,b,bottom], [t,b,top], [t,a,top]]
      : [[a,t,bottom], [a,t,top], [b,t,top], [b,t,bottom]];
  const [front, back] = [lo[depth], hi[depth]].map(t => ring(lo[width], hi[width], lo[2], hi[2], t));
  const [near, far] = [lo[depth], hi[depth]].map(t => ring(left, right, sill, head, t));
  const result: TriMeshData = { ...wall, color: [...wall.color], positions: [], indices: [], normals: [], edges: [] };
  for (let i = 0; i < 4; i++) {
    const j = (i + 1) % 4;
    addQuad(result, front[i], near[i], near[j], front[j]);
    addQuad(result, back[i], back[j], far[j], far[i]);
    addQuad(result, front[i], front[j], back[j], back[i]);
    addQuad(result, near[i], far[i], far[j], near[j]);
    for (const r of [front, back, near, far]) addEdge(result, r[i], r[j]);
    addEdge(result, front[i], back[i]);
    addEdge(result, near[i], far[i]);
  }
  const expected = (w * h - (right - left) * (head - sill)) * d;
  const { signedVolume } = triangleMetrics(result.positions, result.indices);
  if (result.indices.length !== 96 || !hasClosedTriangleShell(result) ||
      !Number.isFinite(expected) || !(expected > 0 && Math.abs(signedVolume - expected) <= expected * 1e-10)) return null;
  return result;
}
