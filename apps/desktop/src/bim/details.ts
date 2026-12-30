import { bounds, csv } from "./compare";
import type { Level, Item } from "./index";
import type { Measures } from "./exactSchedule";
import { schedule } from "./schedule";
export type Mode = "summary" | "structure" | "openings";
const mm = (x: number) => (Number.isFinite(x) ? +(x * 1000).toFixed(4) : null);

function isFiniteNum(v: unknown): v is number {
  return typeof v === "number" && Number.isFinite(v);
}

function profile(item: Item) {
  const c = (item as { cache?: unknown })?.cache as
    | { placement?: unknown; positions?: unknown }
    | undefined;
  if (!c) return;
  const placement = c.placement as
    | { origin?: any; x_axis?: any; y_axis?: any; normal?: any }
    | undefined;
  if (!placement) return;
  const o = placement.origin,
    x = placement.x_axis,
    y = placement.y_axis,
    z = placement.normal;
  if (!o || !x || !y || !z) return;
  if (
    !["x", "y", "z"].every(
      (k) =>
        Number.isFinite(o[k]) &&
        Number.isFinite(x[k]) &&
        Number.isFinite(y[k]) &&
        Number.isFinite(z[k]),
    )
  )
    return;
  const positions = Array.isArray(c.positions) ? c.positions : [];
  if (!positions.length) return;
  const points = new Map<string, [number, number]>();
  for (const pos of positions) {
    if (!Array.isArray(pos) || pos.length < 3) continue;
    const a = pos[0],
      b = pos[1],
      d = pos[2];
    if (![a, b, d].every(Number.isFinite)) continue;
    const u = o.x + x.x * a + y.x * b + z.x * d,
      v = o.y + x.y * a + y.y * b + z.y * d;
    if (!Number.isFinite(u) || !Number.isFinite(v)) continue;
    points.set(u.toFixed(7) + "," + v.toFixed(7), [u, v]);
    if (points.size > 4) return;
  }
  if (points.size !== 4) return;
  const [p, ...others] = points.values();
  if (!p) return;
  const distances = others
    .map(([u, v]) => Math.hypot(u - p[0], v - p[1]))
    .filter(Number.isFinite)
    .sort((a, b) => a - b);
  if (distances.length !== 3) return;
  const [width, length, diag] = distances;
  if (
    !Number.isFinite(width) ||
    !Number.isFinite(length) ||
    !Number.isFinite(diag)
  )
    return;
  if (Math.abs(Math.hypot(width, length) - diag) < 1e-7) return [width, length];
}

function safeBounds(i: Item, map: any) {
  const q =
    map instanceof Map ? map.get(i?.mapped ? i?.objectId : i?.id) : undefined;
  const b = q?.box ?? bounds(i);
  if (!b || !Array.isArray(b.lo) || !Array.isArray(b.hi)) return undefined;
  if (b.lo.length < 3 || b.hi.length < 3) return undefined;
  if (![...b.lo.slice(0, 3), ...b.hi.slice(0, 3)].every(Number.isFinite))
    return undefined;
  return { b, q };
}

function spec(i: Item, map: Measures | any) {
  const safeI = i as Item;
  const { b, q } = safeBounds(safeI, map) ?? { b: undefined, q: undefined };
  const c = safeI?.category;
  const a = safeI?.semantic?.aperture;
  const dims = b
    ? b.hi.slice(0, 3).map((h: number, j: number) => h - b.lo[j])
    : [NaN, NaN, NaN];
  if (!dims.every((n: number) => Number.isFinite(n))) {
    // keep NaN dims but guard later
  }
  const rectangular =
    !!q?.volumeExact &&
    q?.volume != null &&
    Number.isFinite(q.volume) &&
    dims.every(Number.isFinite) &&
    Math.abs(q.volume - dims[0] * dims[1] * dims[2]) <=
      1e-8 * Math.max(Math.abs(q.volume), 1e-6);
  const prof = profile(safeI);
  const [u, v] = rectangular
    ? dims
    : prof && prof.length >= 2
      ? prof
      : dims;
  const [x, y, z] = [u, v, dims[2]].map((n: number) =>
    Number.isFinite(n) ? mm(n) : null,
  );
  const xN = x ?? NaN;
  const yN = y ?? NaN;
  const zN = z ?? NaN;
  const opening = c === "Window" || c === "Door";
  const baseRaw = a?.base ?? (b ? b.lo[2] : undefined);
  const base = Number.isFinite(baseRaw) ? baseRaw : undefined;
  const width = opening
    ? a
      ? mm(a.width)
      : Math.max(xN, yN)
    : c === "Slab"
      ? null
      : Math.min(xN, yN);
  const height =
    c === "Column"
      ? Math.max(xN, yN)
      : a
        ? mm(a.height)
        : zN;
  const elevation = safeI?.floor?.elevation;
  return {
    kind:
      safeI?.semantic?.type === "IFCCURTAINWALL" ? "CurtainWall" : c,
    widthMm: Number.isFinite(width as number) ? (width as number) : null,
    heightMm:
      c === "Slab" || !Number.isFinite(height as number)
        ? null
        : (height as number),
    thicknessMm:
      c === "Slab" && Number.isFinite(zN) ? zN : null,
    baseMm: opening && base != null ? mm(base) : null,
    sillMm:
      opening &&
      base != null &&
      Number.isFinite(elevation as number)
        ? mm(base - (elevation as number))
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

export function details(levels: Level[] | unknown, mode: Mode, map: Measures | any) {
  const safeLevels = Array.isArray(levels) ? levels : [];
  const safeMap = map instanceof Map ? map : new Map();
  return schedule(safeLevels as Level[], safeMap as Measures).flatMap((row) => {
    if (!row || !row.values) return [];
    const cat = row.values.category;
    const groups = new Map<string, Item[]>();
    for (const i of Array.isArray(row.items) ? row.items : []) {
      if (!i) continue;
      if (
        (mode === "openings" && !["Door", "Window"].includes(cat)) ||
        (mode === "structure" && !["Column", "Beam", "Slab"].includes(cat))
      )
        continue;
      const k = mode === "summary" ? "" : JSON.stringify(spec(i, safeMap));
      if (!groups.has(k)) groups.set(k, []);
      groups.get(k)!.push(i);
    }
    return [...groups.values()].map((items) => {
      if (!items.length) return null;
      const l = {
        ...((items[0]?.floor as any) ?? {}),
        items,
        groups: new Map([[cat, items]]),
      } as Level;
      const values =
        items.length === (Array.isArray(row.items) ? row.items.length : 0)
          ? row.values
          : (schedule([l], safeMap as Measures)[0]?.values ?? row.values);
      return {
        items,
        values,
        spec: mode === "summary" ? undefined : spec(items[0], safeMap),
      };
    }).filter(Boolean) as any[];
  });
}

export function exportRows(rows: ReturnType<typeof details> | unknown) {
  const list = Array.isArray(rows) ? rows : [];
  const data = list
    .filter((r) => r && typeof r === "object")
    .map((r: any) => ({ ...(r.values ?? {}), ...(r.spec ?? {}) }));
  if (!data.length) return "";
  const total = Object.create(null) as Record<string, unknown>;
  for (const k of Object.keys(data[0])) total[k] = null;
  total.storey = "TOTAL";
  for (const k of [
    "count",
    "areaM2",
    "volumeM3",
    "missing",
    "sheets",
  ] as const) {
    const vals = data.map((v) => v[k]).filter((v): v is number => typeof v === "number" && Number.isFinite(v));
    total[k] = vals.length
      ? +vals.reduce((a, b) => a + b, 0).toFixed(10)
      : null;
  }
  for (const k of ["areaSource", "volumeSource"] as const)
    total[k] = data.every((v) => v[k] === "Exact") ? "Exact" : "Est.";
  return csv([...data, total]);
}
