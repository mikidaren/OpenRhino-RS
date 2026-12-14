import type { SubObjectSelection, TriMeshData } from "../../types/blueprint";
import { hasClosedTriangleShell } from "../meshVolumeGate";
import { axisBox } from "./axisBox";
import { addPt, crossPt, dotPt, lengthPt, normalizePt, scalePt, subPt, type Pt } from "./math";

/** A shortest side of a rectangular half-face cannot be its diagonal.
 * Use that edge to test a rotated cuboid in local coordinates. Roundoff
 * tolerance is for recognition only; never rebuild from a bounding box. */
export function preparePushPullBox(mesh: TriMeshData, sub: SubObjectSelection): ((distance:number) => TriMeshData) | null {
  const { positions, indices } = mesh;
  if (sub.kind !== "face" || indices.length !== 36 || positions.length > 36 ||
      new Set(positions.map(p => p.join())).size !== 8 || !hasClosedTriangleShell(mesh)) return null;
  const [a,b,c] = indices.slice(0,3).map(i => positions[i]!);
  const sides = [subPt(b,a), subPt(c,b), subPt(a,c)];
  const u = normalizePt(sides.reduce((x,y) => lengthPt(x) < lengthPt(y) ? x : y));
  const w = normalizePt(crossPt(sides[0], sides[1]));
  const frame = [u, crossPt(w,u), w];
  const local = positions.map(p => frame.map(axis => dotPt(subPt(p,a), axis)) as Pt);
  for (const k of [0,1,2]) {
    const values = local.map(p => p[k]);
    const lo = Math.min(...values), hi = Math.max(...values);
    const tol = (hi-lo)*1e-9;
    for (const p of local) {
      if (p[k]-lo <= tol) p[k] = lo;
      else if (hi-p[k] <= tol) p[k] = hi;
      else return null;
    }
  }
  const box = axisBox({ ...mesh, positions: local });
  if (!box) return null;
  const faces = new Set(sub.triangleIndices);
  const invalid = () => new Error("Select one complete Box face again.");
  if (sub.meshId !== mesh.id || faces.size !== 2 ||
      [...faces].some(i => !Number.isInteger(i) || i < 0 || i >= 12)) throw invalid();
  const corners = [...faces].flatMap(i => indices.slice(3*i,3*i+3)).map(i => local[i]);
  const k = [0,1,2].find(j => corners.every(p => p[j] === corners[0][j]));
  if (k === undefined) throw invalid();
  const side = corners[0][k];
  const normal = scalePt(frame[k], side === box.hi[k] ? 1 : -1);
  if (!(dotPt(normal,sub.normal) >= 1 - 1e-9)) throw invalid();
  // A rotation can add a few ulps to the measured span. Never leave a
  // numerical sliver when the requested distance reaches the opposite face.
  const span = box.hi[k] - box.lo[k];

  const moving = new Set(positions.filter((_,i) => local[i][k] === side).map(p => p.join()));
  return (distance) => {
    if (span + distance <= span * 1e-12) throw new Error("Distance reaches or crosses the opposite Box face.");
    const delta = scalePt(normal,distance);
    const move = (p: Pt): Pt => moving.has(p.join()) ? addPt(p,delta) : [...p];
    const next = { ...mesh, positions: positions.map(move), edges: mesh.edges.map(move) };
    if (!hasClosedTriangleShell(next) || next.positions.every((p,i) => p.join() === positions[i].join())) {
      throw new Error("Distance is outside the representable range for this Box.");
    }
    return next;
  };
}
