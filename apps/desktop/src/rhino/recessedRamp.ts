import { buildSiteRamp } from "../core/geometry/siteRamp";
import type { CurveData } from "../types/blueprint";

/** One-based by command convention. Never infer a segment from proximity. */
export function recessedRamp(raw: string, curves: CurveData[], ids: readonly string[]) {
  const tokens = raw.trim().replace(/\s*=\s*/g,"=").split(/\s+/);
  const indices = new Map<string,number>();
  for (const token of tokens) {
    const hit = /^Edge([AB])=([1-9]\d*)$/i.exec(token);
    if (!hit || !Number.isSafeInteger(+hit[2])) break;
    indices.set(hit[1].toUpperCase(), Number(hit[2])-1);
  }
  if (tokens.length !== 2 || indices.size !== 2) {
    throw new Error("Specify both edge numbers, starting at 1: RecessedRamp EdgeA=1 EdgeB=1");
  }
  if (ids.length !== 2 || ids[0] === ids[1] || curves.length !== 2) {
    throw new Error("Select two separate unlocked closed landing polylines in A, B order");
  }
  const pick = (id: string, key: string) => {
    const boundary = curves.find(c=>c.id === id);
    if (!boundary) throw new Error("Landing is unavailable");
    return { boundary, edge: indices.get(key)! };
  };
  return buildSiteRamp(pick(ids[0],"A"), pick(ids[1],"B"));
}
