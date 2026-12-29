import { bounds, csv } from "./compare";
import type { Level, Item } from "./index";
import type { Measures } from "./exactSchedule";
import { schedule } from "./schedule";
export type Mode = "summary" | "structure" | "openings";
const mm = (x: number) => +(x * 1000).toFixed(4);
// A rotated rectangular member's world AABB is not its section.
// Use its four plan corners, corroborated by the kernel net volume.
function profile(item: Item) {
  const c = item.cache;
  if (!c) return;
  const { origin: o, x_axis: x, y_axis: y, normal: z } = c.placement;
  const points = new Map<string, [number, number]>();
  for (const [a, b, d] of c.positions) {
    const u = o.x + x.x * a + y.x * b + z.x * d,
      v = o.y + x.y * a + y.y * b + z.y * d;
    points.set(u.toFixed(7) + "," + v.toFixed(7), [u, v]);
    if (points.size > 4) return;
  }
  if (points.size !== 4) return;
  const [p, ...others] = points.values();
  const [width, length, diag] = others
    .map(([u, v]) => Math.hypot(u - p[0], v - p[1]))
    .sort((a, b) => a - b);
  if (Math.abs(Math.hypot(width, length) - diag) < 1e-7) return [width, length];
}
function spec(i: Item, map: Measures) {
  const q = map.get(i.mapped ? i.objectId : i.id),
    b = q?.box ?? bounds(i),
    c = i.category;
  const a = i.semantic?.aperture;
  const dims = b ? b.hi.map((h, j) => h - b.lo[j]) : [NaN, NaN, NaN];
  const rectangular =
    q?.volumeExact &&
    q.volume != null &&
    Math.abs(q.volume - dims[0] * dims[1] * dims[2]) <=
      1e-8 * Math.max(q.volume, 1e-6);
  const [u, v] = rectangular ? dims : (profile(i) ?? dims);
  const [x, y, z] = [u, v, dims[2]].map(mm);
  const opening = c === "Window" || c === "Door",
    base = a?.base ?? b?.lo[2];
  const width = opening
    ? a
      ? mm(a.width)
      : Math.max(x, y)
    : c === "Slab"
      ? null
      : Math.min(x, y);
  const height = c === "Column" ? Math.max(x, y) : a ? mm(a.height) : z;
  return {
    kind: i.semantic?.type === "IFCCURTAINWALL" ? "CurtainWall" : c,
    widthMm: Number.isFinite(width) ? width : null,
    heightMm: c === "Slab" || !Number.isFinite(height) ? null : height,
    thicknessMm: c === "Slab" && Number.isFinite(z) ? z : null,
    baseMm: opening && base != null ? mm(base) : null,
    sillMm:
      opening && base != null && i.floor.elevation != null
        ? mm(base - i.floor.elevation)
        : null,
    dimensionSource: opening
      ? a
        ? "Exact"
        : "Est."
      : q?.boxExact && rectangular
        ? "Exact"
        : "Est.",
  };
}
export function details(levels: Level[], mode: Mode, map: Measures) {
  return schedule(levels, map).flatMap((row) => {
    const cat = row.values.category;
    const groups = new Map<string, Item[]>();
    for (const i of row.items) {
      if (
        (mode === "openings" && !["Door", "Window"].includes(cat)) ||
        (mode === "structure" && !["Column", "Beam", "Slab"].includes(cat))
      )
        continue;
      const k = mode === "summary" ? "" : JSON.stringify(spec(i, map));
      if (!groups.has(k)) groups.set(k, []);
      groups.get(k)!.push(i);
    }
    return [...groups.values()].map((items) => {
      const l = { ...items[0].floor, items, groups: new Map([[cat, items]]) };
      const values =
        items.length === row.items.length
          ? row.values
          : schedule([l], map)[0].values;
      return {
        items,
        values,
        spec: mode === "summary" ? undefined : spec(items[0], map),
      };
    });
  });
}
export function exportRows(rows: ReturnType<typeof details>) {
  const data = rows.map((r) => ({ ...r.values, ...r.spec }));
  if (!data.length) return "";
  const total: Record<string, unknown> = {};
  for (const k of Object.keys(data[0])) total[k] = null;
  total.storey = "TOTAL";
  for (const k of [
    "count",
    "areaM2",
    "volumeM3",
    "missing",
    "sheets",
  ] as const) {
    const vals = data.map((v) => v[k]).filter((v): v is number => v != null);
    total[k] = vals.length
      ? +vals.reduce((a, b) => a + b, 0).toFixed(10)
      : null;
  }
  for (const k of ["areaSource", "volumeSource"] as const)
    total[k] = data.every((v) => v[k] === "Exact") ? "Exact" : "Est.";
  return csv([...data, total]);
}
