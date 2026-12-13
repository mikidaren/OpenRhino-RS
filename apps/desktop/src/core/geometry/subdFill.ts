import { cloneSubDCage, type SubDCage } from "./subd";
import { addPt, crossPt, dotPt, lengthPt, scalePt, subPt, type Pt } from "./math";

type Edge = readonly [number, number];
type FillResult = { ok: true; cage: SubDCage; faceIndex: number } | { ok: false; error: string };
const fail = (error: string) => ({ ok: false as const, error });

// Flat display triangulates from vertex zero. Require a strictly convex
// projection with one turn (a star can have all positive local turns).
function safeFan(points: Pt[]): boolean {
  const offsets = points.map(p => subPt(p, points[0]!));
  const normal = offsets.reduce<Pt>((n, p, i) =>
    addPt(n, crossPt(p, offsets[(i + 1) % points.length]!)), [0, 0, 0]);
  const size = lengthPt(normal);
  if (!(size > 0 && Number.isFinite(size))) return false;
  const unit = scalePt(normal, 1 / size);
  const directions = points.map((p, i) => {
    const d = subPt(points[(i + 1) % points.length]!, p);
    return subPt(d, scalePt(unit, dotPt(d, unit)));
  });
  let winding = 0;
  for (const [i, a] of directions.entries()) {
    const b = directions[(i + 1) % directions.length]!;
    const area = dotPt(crossPt(a, b), unit);
    if (!(area > 1e-12 * size)) return false;
    winding += Math.atan2(area, dotPt(a, b));
  }
  return Math.abs(winding - 2 * Math.PI) < 1e-7;
}

/** Order one explicit naked loop in cap winding. Does not assume convexity. */
export function orderedSubDBoundary(cage: SubDCage, edges: readonly Edge[]) {
  const incomplete = "Select one complete closed loop of naked SubD edges.";
  const invalid = "The selected boundary is non-manifold or inconsistently oriented.";
  const selected = new Map<number, Set<number>>();
  if (edges.length < 3) return fail(incomplete);
  for (const [a, b] of edges) {
    if (a === b || selected.get(a)?.has(b)) return fail(incomplete);
    for (const [v, other] of [[a, b], [b, a]] as const) {
      if (!Number.isInteger(v) || !cage.vertices[v]?.every(Number.isFinite)) return fail(incomplete);
      if (!selected.has(v)) selected.set(v, new Set());
      selected.get(v)!.add(other);
    }
  }
  if ([...selected.values()].some(n => n.size !== 2)) return fail(incomplete);

  // Around each rim vertex its incident faces must form exactly one open
  // fan. Following previous -> next neighbors also determines cap winding.
  const fans = new Map<number, Map<number, number>>();
  for (const v of selected.keys()) fans.set(v, new Map());
  for (const face of cage.faces) {
    if (!face.some(v => selected.has(v))) continue;
    if (face.length < 3 || new Set(face).size !== face.length ||
        face.some(v => !Number.isInteger(v) || !cage.vertices[v])) return fail(invalid);
    if (face.every(v => selected.has(v))) return fail("Fill would overlap an existing control face.");
    for (const [i, v] of face.entries()) {
      const fan = fans.get(v);
      if (!fan) continue;
      const prev = face[(i + face.length - 1) % face.length]!;
      if (fan.has(prev)) return fail(invalid);
      fan.set(prev, face[(i + 1) % face.length]!);
    }
  }

  const next = new Map<number, number>();
  for (const [v, fan] of fans) {
    const [a, b] = [...selected.get(v)!] as [number, number];
    if (fan.has(a) === fan.has(b)) return fail(incomplete);
    const [start, end] = fan.has(a) ? [a, b] : [b, a];
    let cursor = start;
    while (fan.has(cursor)) {
      const neighbor = fan.get(cursor)!;
      fan.delete(cursor);
      cursor = neighbor;
    }
    if (fan.size || cursor !== end) return fail(invalid);
    next.set(v, start);
  }
  const face: number[] = [];
  let v = edges[0]![0];
  while (next.has(v)) {
    face.push(v);
    const neighbor = next.get(v)!;
    next.delete(v);
    v = neighbor;
  }
  if (v !== face[0] || next.size) return fail(incomplete);
  return { ok: true as const, face };
}

/**
 * Rhino 9 Fill / SingleFace subset: explicit closed SubD naked loop only.
 * No mesh, Automatic, TriangleFan, Triangulated or implicit chain expansion.
 * https://docs.mcneel.com/rhino/9/help/en-us/commands/fill.htm
 */
export function fillSubDBoundary(cage: SubDCage, edges: readonly Edge[]): FillResult {
  const loop = orderedSubDBoundary(cage, edges);
  if (!loop.ok) return loop;
  const { face } = loop;
  if (!safeFan(face.map(i => cage.vertices[i]!))) {
    return fail("SingleFace needs a non-degenerate, strictly convex boundary projection.");
  }
  const result = cloneSubDCage(cage);
  result.faces.push(face);
  return { ok: true, cage: result, faceIndex: result.faces.length - 1 };
}
