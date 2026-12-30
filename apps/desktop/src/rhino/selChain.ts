import type { CurveData, Vec3 } from "../types/blueprint";

type End = { id: string; point: Vec3; opposite: Vec3 };
type Chain = { ids: string[]; branched: boolean } | { error: string };
const distance = (a: Vec3, b: Vec3) => {
  if (!a || !b || typeof a !== "object" || typeof b !== "object") return NaN;
  const ax = Number(a.x), ay = Number(a.y), az = Number(a.z);
  const bx = Number(b.x), by = Number(b.y), bz = Number(b.z);
  if (!Number.isFinite(ax) || !Number.isFinite(ay) || !Number.isFinite(az) ||
      !Number.isFinite(bx) || !Number.isFinite(by) || !Number.isFinite(bz)) return NaN;
  return Math.hypot(ax-bx, ay-by, az-bz);
};
const finite = (p: unknown): p is Vec3 => {
  if (!p || typeof p !== "object") return false;
  const v = p as Record<string, unknown>;
  return [v.x, v.y, v.z].every(Number.isFinite);
};

/** Position continuity on open scene curves. No guessed seed or rendered edge IDs. */
export function curveChain(curves: unknown, seed: unknown, direction: unknown, gap: unknown): Chain {
  const dir = typeof direction === "string" ? direction.toLowerCase() : "";
  if (!["both", "forward", "backward"].includes(dir)) return { error: "Direction must be Both, Forward or Backward." };
  if (typeof gap !== "number" || !Number.isFinite(gap) || gap < 0) return { error: "GapTolerance must be a finite non-negative distance." };
  if (!Array.isArray(curves)) return { error: "Preselect one visible, unlocked open curve." };

  // Index endpoint cells once; nearby cells are only a broad phase.
  const cell = (p: Vec3) => [p.x, p.y, p.z].map((v) => (gap ? Math.floor(v / gap) : v));
  const buckets = new Map<string, End[]>();
  const seen = new Set<string>();
  let first: End | undefined, last: End | undefined;
  for (const c of curves) {
    if (!c || typeof c !== "object") continue;
    const rec = c as Record<string, unknown>;
    const id = rec.id;
    if (typeof id !== "string" || !id) continue;
    if (seen.has(id)) return { error: "Duplicate curve IDs. Selection unchanged." };
    seen.add(id);
    const points = Array.isArray(rec.points) ? rec.points : [];
    if (points.length < 2) continue;
    const a = points[0] as Vec3, b = points[points.length - 1] as Vec3;
    const closed = Boolean(rec.closed);
    if (closed || !finite(a) || !finite(b)) continue;
    const d = distance(a, b);
    if (!Number.isFinite(d) || d === 0) continue;
    const start = { id, point: a, opposite: b }, end = { id, point: b, opposite: a };
    if (id === seed) { first = start; last = end; }
    for (const e of [start, end]) {
      const key = cell(e.point).join();
      const list = buckets.get(key);
      if (list) list.push(e);
      else buckets.set(key, [e]);
    }
  }
  if (typeof seed !== "string" || !seed || !first || !last) return { error: "Preselect one visible, unlocked open curve." };
  const chosen = new Set([seed]);
  const offsets = (typeof gap === "number" && gap) ? [-1, 0, 1] : [0];
  let branched = false;
  function walk(from: End) {
    let own = from.id, p = from.point;
    let guard = (Array.isArray(curves) ? curves.length : 0) + 1;
    while (guard-- > 0) {
      const [x, y, z] = cell(p);
      let next: End | undefined;
      for (const i of offsets) for (const j of offsets) for (const k of offsets) {
        for (const e of buckets.get([x + i, y + j, z + k].join()) ?? []) {
          if (own === e.id || next === e) continue;
          const d = distance(p, e.point);
          if (!Number.isFinite(d)) continue;
          if (d !== 0 && d >= (gap as number)) continue; // when gap 0, exact match d===0 passes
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
  return { ids: [...chosen], branched };
}