import type { SubDCage } from "./subdKey";
import { interiorEdgeKeys, softCreaseEdgeKey as key, type SoftCrease } from "./subdSoftCrease";

type Pair = readonly [number, number];
type Result = { ok: true; cage: SubDCage; changed: number } | { ok: false; error: string };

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
