import type { CurveData, Vec3 } from "../types/blueprint";

type End = { id: string; point: Vec3; opposite: Vec3 };
type Chain = { ids: string[]; branched: boolean } | { error: string };
const distance = (a: Vec3, b: Vec3) => Math.hypot(a.x-b.x, a.y-b.y, a.z-b.z);
const finite = (p: Vec3) => p && [p.x,p.y,p.z].every(Number.isFinite);

/** Position continuity on open scene curves. No guessed seed or rendered edge IDs. */
export function curveChain(curves: readonly CurveData[], seed: string, direction: string, gap: number): Chain {
  const dir = direction.toLowerCase();
  if (!["both","forward","backward"].includes(dir)) return {error:"Direction must be Both, Forward or Backward."};
  if (!Number.isFinite(gap) || gap < 0) return {error:"GapTolerance must be a finite non-negative distance."};
  // Index endpoint cells once; nearby cells are only a broad phase.
  const cell = (p: Vec3) => [p.x,p.y,p.z].map(v => gap ? Math.floor(v/gap) : v);
  const buckets = new Map<string,End[]>();
  const seen = new Set<string>();
  let first: End | undefined, last: End | undefined;
  for (const {id,points,closed} of curves) {
    if (!id) continue;
    if (seen.has(id)) return {error:"Duplicate curve IDs. Selection unchanged."};
    seen.add(id);
    const a = points[0], b = points[points.length-1];
    if (closed || !finite(a) || !finite(b) || !distance(a,b)) continue;
    const start = {id,point:a,opposite:b}, end = {id,point:b,opposite:a};
    if (id === seed) { first = start; last = end; }
    for (const e of [start,end]) {
      const key = cell(e.point).join();
      const list = buckets.get(key);
      if (list) list.push(e);
      else buckets.set(key,[e]);
    }
  }
  if (!first || !last) return {error:"Preselect one visible, unlocked open curve."};
  const chosen = new Set([seed]);
  const offsets = gap ? [-1,0,1] : [0];
  let branched = false;
  function walk(from: End) {
    let own = from.id, p = from.point;
    while (true) {
      const [x,y,z] = cell(p);
      let next: End | undefined;
      for (const i of offsets) for (const j of offsets) for (const k of offsets) {
        for (const e of buckets.get([x+i,y+j,z+k].join()) ?? []) {
          if (own === e.id || next === e) continue;
          const d = distance(p,e.point);
          if (d !== 0 && d >= gap) continue;
          // Don't flood a fork, guess a direction, or pass through a closing edge.
          if (next) { branched = true; return; }
          next = e;
        }
      }
      if (!next || chosen.has(next.id)) return;
      chosen.add(next.id);
      own = next.id;
      p = next.opposite;
    }
  }
  if (dir !== "backward") walk(last);
  if (dir !== "forward") walk(first);
  return {ids:[...chosen],branched};
}
