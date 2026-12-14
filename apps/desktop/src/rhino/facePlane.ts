import { addPt, crossPt, dotPt, lengthPt, normalizePt, scalePt, subPt, type Pt } from "../core/geometry/math";
import type { SubObjectSelection, TriMeshData } from "../types/blueprint";
import type { SnapCandidate } from "../viewport/osnap";

// A transient constraint, not a CPlane change or a scene object. Only two
// oppositely joined triangles forming one strictly convex planar quad qualify.
// Therefore straight segments (including Close) cannot leave the face.
export function lockFacePlane(source: TriMeshData, face: SubObjectSelection, current: () => boolean) {
  if (!current() || face.meshId !== source.id || face.controlComponent ||
      face.kind !== "face" || face.triangleIndices.length !== 2) return;
  const [a,b] = face.triangleIndices.map(t => source.indices.slice(3*t,3*t+3).map(i => source.positions[i]));
  if (a.length !== 3 || b.length !== 3 || [...a,...b].some(p => !p || !p.every(Number.isFinite))) return;
  // Box render seams duplicate vertices. Match actual positions, never a
  // proximity weld: the picker itself tolerates slightly bent triangles.
  const i = a.findIndex(p => !b.some(q => same(p,q)));
  if (i < 0) return;
  const corners = [a[(i+2)%3],a[i],a[(i+1)%3]];
  const j = b.findIndex(p => same(p,corners[0]));
  if (j < 0 || !same(b[(j+1)%3],corners[2])) return;
  corners.push(b[(j+2)%3]);
  const eps = 64*Number.EPSILON*Math.max(1,...corners.flat().map(Math.abs));
  const edges = corners.map((p,k) => subPt(corners[(k+1)%4],p));
  if (edges.some(e => lengthPt(e) <= Math.max(1e-9,eps*1024))) return;
  const u = normalizePt(edges[0]);
  const n = normalizePt(crossPt(u,normalizePt(edges[1])),[0,0,0]);
  if (dotPt(n,face.normal) < 1-1e-9) return;
  const v = crossPt(n,u);
  const inside = edges.map(e => crossPt(n,normalizePt(e)));
  function contains(p: Pt) {
    return p.every(Number.isFinite) && Math.abs(dotPt(n,subPt(p,corners[0]))) <= eps &&
      corners.every((c,k) => dotPt(subPt(p,c),inside[k]) >= -eps);
  }
  if (!corners.every(contains) || edges.some((_,k) => dotPt(edges[(k+1)%4],inside[k]) <= eps)) return;
  const snaps: SnapCandidate[] = corners.flatMap((point,k) => [
    { kind:"End",point }, { kind:"Mid",point:addPt(point,scalePt(edges[k],0.5)) },
  ]);
  function intersect(origin: Pt, direction: Pt, orthoFrom?: Pt) {
    const denominator = dotPt(direction,n);
    if (!(denominator < -1e-8)) return; // front only; no edge-on ray
    const delta = subPt(origin,corners[0]);
    const t = -dotPt(delta,n)/denominator;
    if (!(t > 0)) return;
    const local = addPt(delta,scalePt(direction,t));
    // Reconstruct from the f64 face basis, not the rendered Float32 hit.
    const p = addPt(corners[0],addPt(scalePt(u,dotPt(local,u)),scalePt(v,dotPt(local,v))));
    if (!contains(p)) return;
    if (!orthoFrom) return p;
    const d = subPt(p,orthoFrom);
    const axis = Math.abs(dotPt(d,u)) >= Math.abs(dotPt(d,v)) ? u : v;
    const aligned = addPt(orthoFrom,scalePt(axis,dotPt(d,axis)));
    return contains(aligned) ? aligned : undefined;
  }
  function fourthCorner(picked: Pt[]): SnapCandidate | undefined {
    if (picked.length !== 3) return;
    const [p,q,r] = picked;
    const a = subPt(q,p), b = subPt(r,q);
    if (Math.min(lengthPt(a),lengthPt(b)) <= eps ||
        !((Math.abs(dotPt(a,u)) <= eps && Math.abs(dotPt(b,v)) <= eps) ||
          (Math.abs(dotPt(a,v)) <= eps && Math.abs(dotPt(b,u)) <= eps))) return;
    // Add the opposite leg in f64. Copy exact component values when constant
    // so an axis-aligned frame closes without even a single ULP of drift.
    const point = p.map((x,i) => x === q[i] ? r[i] : x+b[i]) as Pt;
    if (contains(point)) return {kind:"Point",point};
  }
  return { source,face,current,contains,intersect,snaps,fourthCorner,eps };
}

function same(a: Pt,b: Pt) { return a.every((x,k) => x === b[k]); }
export type FacePlane = NonNullable<ReturnType<typeof lockFacePlane>>;
