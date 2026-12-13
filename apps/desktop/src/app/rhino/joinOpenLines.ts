import type { CurveData, Vec3 } from "../../types/blueprint";

const gap = (p: Vec3, q: Vec3) => Math.hypot(p.x - q.x, p.y - q.y, p.z - q.z);

function eligible(c: CurveData) {
  const p = c.points;
  return c.id && !c.closed && !c.bakeSource &&
    (c.kind === "Line" ? p.length === 2 : c.kind === "Polyline" && p.length >= 2) &&
    p.every((v, i) => [v.x,v.y,v.z].every(Number.isFinite) && (!i || gap(v,p[i-1]) > 0)) &&
    gap(p[0],p[p.length-1]) > 0;
}

/** Only coincident endpoints. Keep the first selected curve's direction and identity. */
export function joinOpenLines(scene: CurveData[], selected: CurveData[], ids: string[]) {
  const a = selected.find(c => c.id === ids[0]), b = selected.find(c => c.id === ids[1]);
  if (!a || !b || ids.length !== 2 || selected.length !== 2 || !eligible(a) || !eligible(b) || a.id === b.id ||
      scene.filter(c => c.id === a.id || c.id === b.id).length !== 2 ||
      !scene.includes(a) || !scene.includes(b)) return { status:"unsupported" } as const;
  const left = a.points, right = b.points;
  const pairs = [0,left.length-1].flatMap(i =>
    [0,right.length-1].map(j => ({ i,j,d:gap(left[i],right[j]) })));
  const hits = pairs.filter(p => p.d === 0);
  if (!hits.length) return { status:"gap", distance:Math.min(...pairs.map(p => p.d)) } as const;
  if (hits.length !== 1) return { status:"unsupported" } as const;
  const {i,j} = hits[0];
  const oriented = (i === 0) === (j === 0) ? right.slice().reverse() : right;
  const points = i === 0 ? oriented.slice(0,-1).concat(left) : left.concat(oriented.slice(1));
  const joined: CurveData = { ...a, kind:"Polyline", points };
  return { status:"ok", id:a.id!, curves:scene.filter(c => c !== b).map(c => c === a ? joined : c) } as const;
}
