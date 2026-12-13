import { projectMeshPolyline } from "../core/geometry/projectMeshPolyline";
import type { CurveData, TriMeshData } from "../types/blueprint";
import { crossPt, type CPlanePt as Pt } from "../viewport/cplane";
import { projectFrame } from "./projectFrame";

const eps = 1e-9; // model metres, as for Project's coincident hits
const diff = (a: Pt, b: Pt): Pt => [a[0]-b[0], a[1]-b[1], a[2]-b[2]];

/** A point's orthogonal foot is its unique nearest point on a plane.
 * This remains true on the triangle union only where the entire foot path
 * is covered. Reject gaps and boundary misses; never clamp or bridge. */
export function pullPlanar(sources: CurveData[], targets: TriMeshData[]): Pt[][] {
  const mesh = targets[0];
  if (!mesh || targets.length !== 1 || !sources.length) {
    throw Error("Preselect lines or polylines, then Shift-click exactly one planar mesh or planar SubD and run Pull again.");
  }
  const { positions, indices } = mesh;
  const count = indices.length / 3;
  if (!Number.isInteger(count) || count < 1 || count > 2_000_000 || positions.length > 2_000_000 ||
      !positions.every(p => p.length === 3 && p.every(Number.isFinite)) ||
      indices.some(i => !Number.isInteger(i) || i < 0 || i >= positions.length)) {
    throw Error("Invalid or oversized target mesh.");
  }
  let budget = 2_000_000;
  for (const s of sources) {
    if ((s.kind !== "Line" && s.kind !== "Polyline") ||
        (s.kind === "Line" && (s.closed || s.points.length !== 2)) || s.points.length < (s.closed ? 3 : 2)) {
      throw Error("Only lines and polylines are supported.");
    }
    budget -= count * (s.points.length - 1 + Number(!!s.closed));
    if (budget < 0) throw Error("Pull too large; reduce segments or mesh resolution.");
  }

  const vertex = (i: number) => positions[indices[i]!]!;
  const origin = vertex(0);
  const frame = projectFrame({
    name: "Target plane", origin,
    xAxis: diff(vertex(1), origin), yAxis: diff(vertex(2), origin),
  }, origin);
  if (!frame) throw Error("Degenerate target triangle.");
  const local = positions.map(frame.local);
  if (local.some(p => !p.every(Number.isFinite) || Math.abs(p[2]) > eps)) {
    throw Error("Only planar targets are supported; curved or layered meshes cannot be pulled yet.");
  }
  for (let i=0; i<indices.length; i+=3) {
    const x = diff(vertex(i+1), vertex(i)), y = diff(vertex(i+2), vertex(i));
    const area = Math.hypot(...crossPt(x,y));
    if (!Number.isFinite(area) || area <= eps * Math.max(eps, Math.hypot(...x), Math.hypot(...y))) {
      throw Error("Degenerate target triangle.");
    }
  }
  const surface = { positions: local, indices };
  return sources.map(source => {
    const path = source.points.map(p => frame.local([p.x,p.y,p.z]));
    if (source.closed && Math.hypot(...diff(path[0]!, path[path.length-1]!)) > eps) path.push(path[0]!);
    let hits: Pt[];
    try {
      hits = projectMeshPolyline(path, surface, "Top").map(frame.world);
    } catch {
      throw Error("A segment falls outside the target, crosses a gap, or collapses along the normal. No curves created.");
    }
    if (source.closed) hits.pop();
    if (hits.length < (source.closed ? 3 : 2) || hits.some(p=>!p.every(Number.isFinite))) {
      throw Error("Invalid or collapsed pull result.");
    }
    return hits;
  });
}
