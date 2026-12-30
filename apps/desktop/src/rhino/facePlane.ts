import { addPt, crossPt, dotPt, lengthPt, normalizePt, scalePt, subPt, type Pt } from "../core/geometry/math";
import type { SubObjectSelection, TriMeshData } from "../types/blueprint";
import type { SnapCandidate } from "../viewport/osnap";

// Recover one directed boundary. Exact position keys handle duplicated
// render seams without closing even a tiny crack. No triangle can overlap
// another: consistently positive triangles sum to the winding of this one
// strictly convex cycle, because every interior use cancels its opposite.
function faceBoundary(source: TriMeshData, face: SubObjectSelection) {
  if (!source || !face || !Array.isArray(source.positions) || !Array.isArray(source.indices)) return;
  if (!Array.isArray(face.triangleIndices) || !Array.isArray(face.normal) || face.normal.length !== 3 || !face.normal.every(Number.isFinite)) return;
  const { triangleIndices: ids } = face;
  if (!Array.isArray(ids) || ids.length < 2 || ids.length > 128) return;
  const vertices = new Map<string,Pt>();
  const uses = new Map<string,Set<string>>();
  for (const id of ids) {
    if (!Number.isInteger(id) || id < 0 || 3*id+2 >= source.indices.length) return;
    const points = [0,1,2].map(k=>source.positions[source.indices[3*id+k]]);
    if (points.some(p=>!p || p.length!==3 || !p.every(Number.isFinite))) return;
    const [a,b,c] = points;
    const normal = normalizePt(crossPt(normalizePt(subPt(b,a),[0,0,0]),normalizePt(subPt(c,a),[0,0,0])),[0,0,0]);
    if (!(dotPt(normal,face.normal) >= 1-1e-9)) return;
    for (const [i,p] of points.entries()) {
      const from = p.join(","), to = points[(i+1)%3].join(",");
      vertices.set(from,p);
      const out = uses.get(from) ?? new Set<string>();
      if (out.has(to)) return;
      out.add(to);
      uses.set(from,out);
    }
  }
  const next = new Map<string,string>();
  let seed = "", longest = 0;
  for (const [from,out] of uses) {
    for (const to of out) {
      if (uses.get(to)?.has(from)) continue;
      if (next.has(from)) return;
      next.set(from,to);
      const length = lengthPt(subPt(vertices.get(to)!,vertices.get(from)!));
      if (ids.length>2 && (length>longest || (length===longest && from<seed))) {
        longest=length;
        seed=from;
      }
    }
  }
  if (ids.length===2) {
    // Preserve the original quad Ortho basis: after the diagonal
    // in triangle one, not necessarily the longest boundary edge.
    const first=[0,1,2].map(k=>source.positions[source.indices[3*ids[0]+k]].join(","));
    const diagonal=first.findIndex((p,i)=>next.get(p)!==first[(i+1)%3]);
    if (diagonal<0) return;
    seed=first[(diagonal+1)%3];
  }
  if (!seed || next.size < 3 || ids.length !== 2*vertices.size-next.size-2) return;
  const corners: Pt[] = [];
  let key=seed;
  do {
    const to=next.get(key);
    if (!to) return;
    corners.push(vertices.get(key)!);
    next.delete(key);
    key=to;
  } while (key!==seed);
  if (next.size) return; // hole or disconnected patch
  return {corners,vertices:[...vertices.values()]};
}

// A transient constraint, not a CPlane change or a scene object. Convexity
// guarantees every straight segment (including Close) stays on the face.
export function lockFacePlane(source: TriMeshData, face: SubObjectSelection, current: () => boolean) {
  if (!source || !face || typeof current !== "function") return;
  if (!Array.isArray(face.normal) || face.normal.length !== 3 || !face.normal.every(Number.isFinite)) return;
  let isCurrent = false;
  try { isCurrent = !!current(); } catch { return; }
  if (!isCurrent || face.meshId !== source.id || face.controlComponent || face.kind !== "face") return;
  const boundary = faceBoundary(source,face);
  if (!boundary) return;
  const {corners,vertices} = boundary;
  const eps = 64*Number.EPSILON*Math.max(1,...corners.flat().map(Math.abs));
  const edges = corners.map((p,k) => subPt(corners[(k+1)%corners.length],p));
  if (edges.some(e => lengthPt(e) <= Math.max(1e-9,eps*1024))) return;
  const u = normalizePt(edges[0]);
  const cross = crossPt(u, normalizePt(edges[1]));
  if (lengthPt(cross) < 1e-12) return;
  const n = normalizePt(cross, [0, 0, 0]);
  if (dotPt(n,face.normal) < 1-1e-9) return;
  const v = crossPt(n,u);
  const inside = edges.map(e => crossPt(n,normalizePt(e)));
  function contains(p: Pt) {
    return p.every(Number.isFinite) && Math.abs(dotPt(n,subPt(p,corners[0]))) <= eps &&
      corners.every((c,k) => dotPt(subPt(p,c),inside[k]) >= -eps);
  }
  if (!vertices.every(contains) || edges.some((_,k) => dotPt(edges[(k+1)%corners.length],inside[k]) <= eps)) return;
  const snaps: SnapCandidate[] = corners.flatMap((point,k) => [
    { kind:"End",point }, { kind:"Mid",point:addPt(point,scalePt(edges[k],0.5)) },
  ]);
  function intersect(origin: Pt, direction: Pt, orthoFrom?: Pt) {
    if (!Array.isArray(origin) || origin.length !== 3 || !origin.every(Number.isFinite)) return;
    if (!Array.isArray(direction) || direction.length !== 3 || !direction.every(Number.isFinite)) return;
    if (orthoFrom && (!Array.isArray(orthoFrom) || orthoFrom.length !== 3 || !orthoFrom.every(Number.isFinite))) return;
    const denominator = dotPt(direction, n);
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
    if (!Array.isArray(picked) || picked.length !== 3) return;
    if (picked.some((p) => !Array.isArray(p) || p.length !== 3 || !p.every(Number.isFinite))) return;
    const [p, q, r] = picked;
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

export type FacePlane = NonNullable<ReturnType<typeof lockFacePlane>>;
