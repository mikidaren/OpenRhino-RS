
/** [start vertex, end vertex, start sharpness, end sharpness]; NOT percentages.
 * McNeel openNURBS 8.x ON_SubDEdgeSharpness: slider maps linearly to [0,4],
 * each step decays endpoints by one before taking the midpoint. Unlike Crease,
 * even 100% expires after four iterations. This is a finite cage preview.
 * https://github.com/mcneel/opennurbs/blob/8.x/opennurbs_subd.cpp */
export type SoftCrease = [number, number, number, number];
type Pair = readonly [number, number];
export const softCreaseEdgeKey = (a: number, b: number) => a < b ? a+"_"+b : b+"_"+a;

export function interiorEdgeKeys(faces: number[][]): Set<string> {
  const counts = new Map<string, number>();
  for (const face of faces) {
    const ids = new Set(face.map((v,i) => softCreaseEdgeKey(v,face[(i+1)%face.length]!)));
    for (const id of ids) counts.set(id,(counts.get(id) ?? 0)+1);
  }
  const interior = new Set<string>();
  for (const [id,n] of counts) if (n === 2) interior.add(id);
  return interior;
}

/** Validate saved intervals against the authored topology, never display triangles. */
export function readSoftCreases(raw: unknown, faces: number[][], hard: Pair[]): SoftCrease[] | null {
  if (!Array.isArray(raw)) return null;
  const live = interiorEdgeKeys(faces);
  for (const [a,b] of hard) live.delete(softCreaseEdgeKey(a,b));
  const clean: SoftCrease[] = [];
  for (const e of raw) {
    if (!Array.isArray(e) || e.length !== 4) return null;
    const [a,b,x,y] = e;
    if (!Number.isInteger(a) || !Number.isInteger(b) || a === b ||
        !Number.isFinite(x) || !Number.isFinite(y) || Math.min(x,y) < 0 ||
        Math.max(x,y) > 4 || x+y === 0 || !live.delete(softCreaseEdgeKey(a,b))) return null;
    clean.push([a,b,x,y]);
  }
  return clean;
}
