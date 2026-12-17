import { crossPt, dotPt, subPt, type Pt } from "./math";
import { subdivisionEdgeKey as key, type SubDCage } from "./subdKey";
import { seamCurves, type SubDSeamEdge as Edge } from "./subdSeams";

export type MatchSubDEdgeOptions = {
  /** Auto compares both orientations, preserving picked order on ties. */
  direction?: "asPicked" | "reverse" | "auto";
  /** Closed chains only. Equal distances prefer the first picked target knot. */
  seam?: "asPicked" | "nearestVertex";
};
export type MatchSubDEdgeResult = {
  cage: SubDCage;
  pairs: [source: number, target: number][];
  reversed: boolean;
  closed: boolean;
  /** Maximum separation of corresponding refined edge samples at this level.
   * Not a limit-surface guarantee. Null when evaluation exceeds the budget. */
  sample: { level: number; maxGap: number } | null;
};

const distance = (a: Pt,b: Pt) => Math.hypot(a[0]-b[0],a[1]-b[1],a[2]-b[2]);

// Adjacent picks need not share orientation. For a single edge the caller's
// first endpoint is the start. A cycle starts where the first and last meet.
function boundary(cage: SubDCage, edges: readonly Edge[]) {
  if (!edges.length) throw new Error("Pick a boundary edge chain");
  if (cage.vertices.some(p => p.length !== 3 || !p.every(Number.isFinite)))
    throw new Error("Nonfinite SubD position");
  const valid = (v: number) => Number.isSafeInteger(v) && v >= 0 && v < cage.vertices.length;
  const incidence = new Map<string, number>();
  const counts = new Uint32Array(cage.vertices.length);
  for (const face of cage.faces) {
    if (face.length < 3 || face.some(v => !valid(v)) || new Set(face).size !== face.length)
      throw new Error("Invalid SubD face");
    face.forEach((a,i) => {
      const b = face[(i+1)%face.length], k = key(a,b);
      const n = (incidence.get(k) ?? 0) + 1;
      if (n > 2) throw new Error("Nonmanifold SubD edge");
      incidence.set(k,n);
      counts[a] += n === 1 ? 1 : -1;
      counts[b] += n === 1 ? 1 : -1;
    });
  }
  for (const [a,b] of cage.creases ?? []) {
    if (!valid(a) || !valid(b) || !incidence.has(key(a,b))) throw new Error("Invalid crease edge");
  }
  const seen = new Set<string>();
  for (const [a,b] of edges) {
    const k = key(a,b);
    if (!valid(a) || !valid(b) || incidence.get(k) !== 1 || counts[a] !== 2 || counts[b] !== 2)
      throw new Error("Only manifold naked control edges are supported");
    if (seen.has(k) || distance(cage.vertices[a],cage.vertices[b]) <= 1e-9)
      throw new Error("Duplicate or collapsed edge");
    seen.add(k);
  }
  const [a,b] = edges[0];
  const path = [edges[1]?.includes(a) ? b : a];
  for (const [u,v] of edges) {
    const last = path[path.length-1];
    if (last !== u && last !== v) throw new Error("Pick connected boundary edges in order");
    path.push(last === u ? v : u);
  }
  const closed = path[0] === path[path.length-1];
  if (closed) path.pop();
  if (new Set(path).size !== path.length) throw new Error("Repeated chain vertex");
  return { path, closed };
}

function chainEdges(path: number[], closed: boolean): Edge[] {
  return path.slice(0, closed ? path.length : -1).map((a,i) => [a,path[(i+1)%path.length]]);
}

function sampleGap(source: SubDCage, target: SubDCage, a: Edge[], b: Edge[]) {
  const depth = (c: SubDCage) => c.smooth && Number.isFinite(c.level) ? Math.round(c.level) : 0;
  const level = Math.min(4,Math.max(1,depth(source),depth(target)));
  const cost = (c: SubDCage) => c.faces.reduce((n,f) => n+f.length,0) * 4 ** (level-1);
  if (cost(source)+cost(target) > 65536) return null;
  const trace = (c: SubDCage, edges: Edge[]) =>
    seamCurves({ ...c, smooth:true, level },edges).map(({points},i) =>
      edges[i][0] > edges[i][1] ? points.reverse() : points);
  const left = trace(source,a), right = trace(target,b);
  let maxGap = 0;
  left.forEach((row,i) => row.forEach((p,j) => {
    const q = right[i][j];
    maxGap = Math.max(maxGap,Math.hypot(p.x-q.x,p.y-q.y,p.z-q.z));
  }));
  if (!Number.isFinite(maxGap)) throw new Error("Invalid refined seam");
  return {level,maxGap};
}

/** Position only, between two distinct editable cages. Never call the legacy
 * nearest-vertex whole-object fallback. Throws before committing anything. */
export function matchSubDEdges(
  source: SubDCage, sourceEdges: readonly Edge[], target: SubDCage, targetEdges: readonly Edge[],
  options: MatchSubDEdgeOptions = {},
): MatchSubDEdgeResult {
  const { direction = "auto", seam = "asPicked" } = options;
  if (Object.keys(options).some(k => k !== "direction" && k !== "seam")
      || !["auto","reverse","asPicked"].includes(direction) || !["asPicked","nearestVertex"].includes(seam))
    throw new Error("Unsupported MatchSubD option: only boundary control positions are supported");
  if (source === target) throw new Error("Pick two distinct SubD objects");
  const { path, closed } = boundary(source,sourceEdges);
  const other = boundary(target,targetEdges);
  if (closed !== other.closed || path.length !== other.path.length)
    throw new Error("Match requires equal edge counts and matching open/closed topology");
  if (!closed && seam !== "asPicked") throw new Error("Seam requires a closed target");
  const q = other.path;
  const gap = (i: number,j: number) => distance(source.vertices[path[i]],target.vertices[q[j]]);
  let start = 0;
  if (seam === "nearestVertex")
    for (let i=1; i<q.length; i++) if (gap(0,i) < gap(0,start)) start=i;
  const index = (i: number, reverse: boolean) => closed
    ? (start + q.length + (reverse ? -i : i)) % q.length
    : reverse ? q.length-1-i : i;
  const score = (reverse: boolean) => path.reduce((sum,_,i) => sum + gap(i,index(i,reverse)),0);
  const reversed = direction === "reverse" || (direction === "auto" && score(true) < score(false));
  const aligned = path.map((_,i) => q[index(i,reversed)]);
  const pairs: MatchSubDEdgeResult["pairs"] = path.map((v,i) => [v,aligned[i]]);
  const cage = structuredClone(source);
  for (const [v,w] of pairs) cage.vertices[v] = [...target.vertices[w]];
  const selected = new Set(path);
  for (const face of cage.faces) {
    if (!face.some(i => selected.has(i))) continue;
    // Conservatively reject a collapsed or folded incident corner.
    for (let i=0; i<face.length; i++) {
      const a = face[(i+face.length-1)%face.length], b = face[i], c = face[(i+1)%face.length];
      const normal = (p: Pt[]) => crossPt(subPt(p[c],p[b]),subPt(p[a],p[b]));
      const before = normal(source.vertices), after = normal(cage.vertices);
      if (!after.every(Number.isFinite) || Math.hypot(...after) <= 1e-12 || dotPt(before,after) <= 0)
        throw new Error("Match would collapse or invert a face corner");
    }
  }
  const sample = sampleGap(cage,target,chainEdges(path,closed),chainEdges(aligned,closed));
  return { cage, pairs, reversed, closed, sample };
}
