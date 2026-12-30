import { bounds } from "./compare";
import { metrics } from "./display";
import type { Item, Level } from "./index";

import type { Measures } from "./exactSchedule";
function area(item: Item) {
  const c = item.cache;
  if (!c?.positions?.length || !c.indices?.length) return 0;
  const p = c.positions,
    t = c.indices;
  let sum = 0;
  for (let i = 0; i + 2 < t.length; i += 3) {
    const ai = t[i],
      bi = t[i + 1],
      di = t[i + 2];
    const a = p[ai],
      b = p[bi],
      d = p[di];
    if (
      !Array.isArray(a) ||
      !Array.isArray(b) ||
      !Array.isArray(d) ||
      a.length < 3 ||
      b.length < 3 ||
      d.length < 3
    )
      continue;
    if (![...a, ...b, ...d].every(Number.isFinite)) continue;
    const x = b[0] - a[0],
      y = b[1] - a[1],
      z = b[2] - a[2],
      u = d[0] - a[0],
      v = d[1] - a[1],
      w = d[2] - a[2];
    const tri = Math.hypot(y * w - z * v, z * u - x * w, x * v - y * u) * 0.5;
    if (Number.isFinite(tri) && tri >= 0) sum += tri;
  }
  return Number.isFinite(sum) && sum >= 0 ? sum : 0;
}
const round = (value: number) =>
  Number.isFinite(value) ? +value.toFixed(10) : null;
export function schedule(levels: Level[] = [], map: Measures = new Map()) {
  const safeLevels = Array.isArray(levels) ? levels : [];
  return safeLevels.flatMap((level) => {
    if (!level?.groups) return [];
    return Array.from(level.groups, ([category, items]) => {
      const safeItems = Array.isArray(items) ? items : [];
      let areaExact = true,
        volumeExact = true,
        boundsExact = true;
      let low = Infinity,
        high = -Infinity,
        surface = 0,
        volume = 0,
        missing = 0,
        sheets = 0;
      for (const item of safeItems) {
        if (!item) continue;
        const q = map instanceof Map ? map.get(item.mapped ? item.objectId : item.id) : undefined;
        const b = q?.box ?? bounds(item);
        areaExact &&= !!q?.areaExact && q.area != null && Number.isFinite(q.area);
        volumeExact &&= !!q?.volumeExact && q.volume != null && Number.isFinite(q.volume);
        boundsExact &&= !!q?.boxExact;
        if (!b || !Array.isArray(b.lo) || !Array.isArray(b.hi)) {
          missing++;
          continue;
        }
        const loZ = b.lo[2],
          hiZ = b.hi[2];
        if (Number.isFinite(loZ)) low = Math.min(low, loZ);
        if (Number.isFinite(hiZ)) high = Math.max(high, hiZ);
        const a = q?.area ?? area(item);
        const safeArea = Number.isFinite(a) ? Math.max(0, a as number) : 0;
        surface += safeArea;
        const v =
          q?.volume ??
          (item.cache?.openShell ? undefined : metrics(item)?.volume);
        if (v == null) sheets++;
        else if (Number.isFinite(v)) volume += Math.max(0, v as number);
        else sheets++;
      }
      return [{
        items: safeItems,
        values: {
          storey: level.name,
          category,
          count: safeItems.length,
          areaSource: areaExact ? "Exact" : "Est.",
          volumeSource: volumeExact ? "Exact" : "Est.",
          boundsSource: boundsExact ? "Exact" : "Est.",
          areaM2: missing === safeItems.length || safeItems.length === 0 ? null : round(surface),
          volumeM3: missing + sheets === safeItems.length || safeItems.length === 0 ? null : round(volume),
          minZM: round(low),
          maxZM: round(high),
          missing,
          sheets,
        },
      }];
    }).flat();
  });
}
