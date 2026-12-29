import { bounds } from "./compare";
import { metrics } from "./display";
import type { Item, Level } from "./index";

function area(item: Item) {
  const c = item.cache;
  if (!c) return 0;
  let sum = 0;
  const p = c.positions,
    t = c.indices;
  for (let i = 0; i < t.length; i += 3) {
    const a = p[t[i]],
      b = p[t[i + 1]],
      d = p[t[i + 2]];
    const x = b[0] - a[0],
      y = b[1] - a[1],
      z = b[2] - a[2],
      u = d[0] - a[0],
      v = d[1] - a[1],
      w = d[2] - a[2];
    sum += Math.hypot(y * w - z * v, z * u - x * w, x * v - y * u) * 0.5;
  }
  return sum;
}
const round = (value: number) =>
  Number.isFinite(value) ? +value.toFixed(5) : null;
export function schedule(levels: Level[], localHidden?: ReadonlySet<string>) {
  return levels.flatMap((level) =>
    Array.from(level.groups, ([category, rawItems]) => {
      const items = rawItems.filter((item) => !item.hidden && (!localHidden || !localHidden.has(item.objectId)));
      if (items.length === 0) return [];
      let low = Infinity,
        high = -Infinity,
        surface = 0,
        volume = 0,
        missing = 0,
        sheets = 0;
      for (const item of items) {
        const b = bounds(item);
        if (!b) {
          missing++;
          continue;
        }
        low = Math.min(low, b.lo[2]);
        high = Math.max(high, b.hi[2]);
        surface += area(item);
        const v = metrics(item)?.volume;
        if (v == null) sheets++;
        else volume += v;
      }
      return [{
        items,
        values: {
          storey: level.name,
          category,
          count: items.length,
          areaM2: missing === items.length ? null : round(surface),
          volumeM3: missing + sheets === items.length ? null : round(volume),
          minZM: round(low),
          maxZM: round(high),
          missing,
          sheets,
        },
      }];
    }).flat(),
  );
}
