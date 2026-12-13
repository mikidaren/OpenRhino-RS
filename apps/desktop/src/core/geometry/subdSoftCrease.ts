import type { SubDCage } from "./subd";
import { addPt, scalePt, type Pt } from "./math";

/** [start vertex, end vertex, start sharpness, end sharpness]; NOT percentages.
 * McNeel openNURBS 8.x ON_SubDEdgeSharpness: slider maps linearly to [0,4],
 * each step decays endpoints by one before taking the midpoint. Unlike Crease,
 * even 100% expires after four iterations. This is a finite cage preview.
 * https://github.com/mcneel/opennurbs/blob/8.x/opennurbs_subd.cpp */
export type SoftCrease = [number, number, number, number];
type Pair = readonly [number, number];
type Result = { ok: true; cage: SubDCage; changed: number } | { ok: false; error: string };
const key = (a: number, b: number) => a < b ? a+"_"+b : b+"_"+a;

export function interiorEdgeKeys(faces: number[][]): Set<string> {
  const counts = new Map<string, number>();
  for (const face of faces) {
    const ids = new Set(face.map((v,i) => key(v,face[(i+1)%face.length]!)));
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
  for (const [a,b] of hard) live.delete(key(a,b));
  const clean: SoftCrease[] = [];
  for (const e of raw) {
    if (!Array.isArray(e) || e.length !== 4) return null;
    const [a,b,x,y] = e;
    if (!Number.isInteger(a) || !Number.isInteger(b) || a === b ||
        !Number.isFinite(x) || !Number.isFinite(y) || Math.min(x,y) < 0 ||
        Math.max(x,y) > 4 || x+y === 0 || !live.delete(key(a,b))) return null;
    clean.push([a,b,x,y]);
  }
  return clean;
}

/** ConstantWeight accepts unordered selections. A pair of percentages instead
 * specifies a linear ramp along an explicitly directed, consecutive open chain. */
export function setSubDSoftCrease(cage: SubDCage, edges: readonly Pair[], percent: number | Pair): Result {
  const [start,end] = typeof percent === "number" ? [percent,percent] : percent;
  if (!edges.length || ![start,end].every(x => Number.isFinite(x) && x>=0 && x<=100)) {
    return {ok:false,error:"Select interior control edges and specify a weight from 0 to 100%."};
  }
  const live = interiorEdgeKeys(cage.faces);
  for (const [a,b] of cage.creases ?? []) live.delete(key(a,b));
  const values = new Map<string,SoftCrease>();
  for (const [a,b,x,y] of cage.softCreases ?? []) values.set(key(a,b),a<b?[a,b,x,y]:[b,a,y,x]);
  const seen = new Set<number>([edges[0]![0]]);
  const at = (i:number) => (start + (end-start)*(i/edges.length))/25;
  let changed = 0;
  for (let i=0;i<edges.length;i++) {
    const [a,b] = edges[i]!;
    const id = key(a,b);
    if (!Number.isInteger(a) || !Number.isInteger(b) || a===b || !live.has(id)) {
      return {ok:false,error:"Select an interior cage edge without a hard crease. Use RemoveCrease first if needed."};
    }
    if (start!==end && ((i>0 && edges[i-1]![1]!==a) || seen.has(b))) {
      return {ok:false,error:"A weight ramp requires one oriented open chain."};
    }
    seen.add(b);
    const s = at(a<b?i:i+1), t = at(a<b?i+1:i);
    const old = values.get(id);
    if (s===0 && t===0) { if (values.delete(id)) changed++; }
    else if (!old || old[2]!==s || old[3]!==t) {
      values.set(id,[Math.min(a,b),Math.max(a,b),s,t]);
      changed++;
    }
  }
  if (!changed) return {ok:true,cage,changed};
  const out = {...cage};
  if (values.size) out.softCreases = [...values.values()]; else delete out.softCreases;
  return {ok:true,cage:out,changed};
}

export function biasPoint(base: Pt, sharp: Pt, strength: number): Pt {
  return strength>=1 ? sharp : addPt(scalePt(base,1-strength),scalePt(sharp,strength));
}

/** Sparse per-step state; ordinary cages skip this work entirely. */
export function softStep(weights: SoftCrease[]) {
  const edge = new Map<string,number>();
  const vertex = new Map<number,Map<number,number>>();
  function tag(a:number,b:number,s:number) {
    if (s<=0) return;
    const neighbours = vertex.get(a) ?? new Map<number,number>();
    neighbours.set(b,s);
    vertex.set(a,neighbours);
  }
  for (const [a,b,x,y] of weights) {
    edge.set(key(a,b),(x+y)/2);
    tag(a,b,x); tag(b,a,y);
  }
  return {edge,vertex};
}

export function refineSoftCreases(weights: SoftCrease[], indices: Map<string,number>): SoftCrease[] {
  const result: SoftCrease[] = [];
  for (const [a,b,x,y] of weights) {
    const v = indices.get(key(a,b));
    if (v===undefined) continue;
    const u = Math.max(0,x-1), w = Math.max(0,y-1), m = (u+w)/2;
    if (m>0) result.push([a,v,u,m],[v,b,m,w]);
  }
  return result;
}
