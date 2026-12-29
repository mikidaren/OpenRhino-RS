import type { Item, Category } from "./index";
export type Bounds = { lo: number[]; hi: number[] };
const boxes = new WeakMap<object, Bounds>();
export function bounds(item: Item) {
  const c = item.cache;
  if (!c?.positions?.length || !c.indices?.length || !c.placement) return;
  const prior = boxes.get(c);
  if (prior) return prior;
  const { origin: o, x_axis: x, y_axis: y, normal: z } = c.placement;
  if (!o || !x || !y || !z) return;
  const lo = [Infinity, Infinity, Infinity],
    hi = [-Infinity, -Infinity, -Infinity];
  for (const pos of c.positions) {
    if (!Array.isArray(pos) || pos.length < 3) continue;
    const [u, v, w] = pos;
    if (![u, v, w].every(Number.isFinite)) continue;
    let i = 0;
    for (const k of ["x", "y", "z"] as const) {
      const a = o[k] + u * x[k] + v * y[k] + w * z[k];
      if (!Number.isFinite(a)) continue;
      lo[i] = Math.min(lo[i], a);
      hi[i] = Math.max(hi[i], a);
      i++;
    }
  }
  if (lo.some((n) => !Number.isFinite(n)) || hi.some((n) => !Number.isFinite(n)))
    return;
  const box = { lo, hi };
  boxes.set(c, box);
  return box;
}
export const levelName = (i: Item) => i.floor.name.trim().toLowerCase();
export type Scope = {
  floor?: string;
  categories?: readonly Category[];
  ids?: string[];
};
export function includes(scope: Scope, i: Item) {
  return (
    (scope.floor === undefined || scope.floor === levelName(i)) &&
    (!scope.categories || scope.categories.includes(i.category)) &&
    (!scope.ids || scope.ids.includes(i.id))
  );
}
export type Difference = {
  storey: string;
  category: Category;
  current: number;
  reference: number;
  delta: number;
  medianZmm: number | null;
  matched: number;
  matchPercent: number;
};
const center = (b: Bounds, k: number) => (b.lo[k] + b.hi[k]) / 2;
function distance(a: Bounds, b: Bounds) {
  let d = 0;
  for (let i = 0; i < 3; i++) {
    const vals = [a.lo[i], b.lo[i], a.hi[i], b.hi[i]];
    if (vals.some((n) => !Number.isFinite(n))) return Infinity;
    d = Math.max(d, Math.abs(a.lo[i] - b.lo[i]), Math.abs(a.hi[i] - b.hi[i]));
  }
  return d;
}
export function compare(current: Iterable<Item>, reference: Iterable<Item>) {
  const groups = new Map<
    string,
    { storey: string; category: Category; a: Item[]; b: Item[] }
  >();
  function add(items: Iterable<Item>, side: "a" | "b") {
    for (const i of items) {
      const key = JSON.stringify([levelName(i), i.category]);
      let group = groups.get(key);
      if (!group)
        groups.set(
          key,
          (group = {
            storey: i.floor.name,
            category: i.category,
            a: [],
            b: [],
          }),
        );
      group[side].push(i);
    }
  }
  add(current, "a");
  add(reference, "b");
  const rows: Difference[] = [],
    same = new Set<string>(),
    partners = new Map<string, Item>();
  for (const { storey, category, a, b } of groups.values()) {
    const byId = new Map(b.map((i) => [i.id, i])),
      taken = new Set<Item>(),
      offsets: number[] = [];
    let matched = 0;
    function pair(i: Item, j: Item) {
      taken.add(j);
      partners.set(j.id, i);
      const x = bounds(i),
        y = bounds(j);
      if (!x || !y) return;
      offsets.push((center(x, 2) - center(y, 2)) * 1000);
      if (distance(x, y) <= 0.050000001) {
        matched++;
        same.add(i.id);
      }
    }
    const unpaired: Item[] = [];
    for (const i of a) {
      const j = byId.get(i.id);
      if (j) pair(i, j);
      else unpaired.push(i);
    }
    // Bounded nearest search for regenerated identifiers. Consume each reference once.
    const bins = new Map<string, Item[]>();
    const cell = (x: Bounds) =>
      x.lo.map((_, k) => Math.floor(center(x, k) / 0.25));
    for (const j of b) {
      const box = bounds(j);
      if (!box || taken.has(j)) continue;
      const key = cell(box).join();
      if (!bins.has(key)) bins.set(key, []);
      bins.get(key)!.push(j);
    }
    for (const i of unpaired) {
      const box = bounds(i);
      if (!box) continue;
      let best = 0.250000001,
        chosen: Item[] | undefined,
        index = 0;
      const [x, y, z] = cell(box);
      for (const u of [x - 1, x, x + 1])
        for (const v of [y - 1, y, y + 1])
          for (const w of [z - 1, z, z + 1]) {
            const candidates = bins.get([u, v, w].join());
            if (!candidates) continue;
            for (let n = 0; n < Math.min(16, candidates.length); n++) {
              const d = distance(box, bounds(candidates[n])!);
              if (d < best) {
                best = d;
                chosen = candidates;
                index = n;
              }
            }
          }
      if (chosen) {
        const j = chosen[index];
        chosen[index] = chosen[chosen.length - 1];
        chosen.pop();
        pair(i, j);
      }
    }
    offsets.sort((x, y) => x - y);
    const n = offsets.length,
      median = n ? (offsets[(n - 1) >> 1] + offsets[n >> 1]) / 2 : null;
    rows.push({
      storey,
      category,
      current: a.length,
      reference: b.length,
      delta: a.length - b.length,
      medianZmm: median === null ? null : +median.toFixed(2),
      matched,
      matchPercent: +(
        Math.max(a.length, b.length) === 0
          ? 0
          : (100 * matched) / Math.max(a.length, b.length)
      ).toFixed(2),
    });
  }
  return { rows, same, partners };
}
export function csv(rows: Record<string, unknown>[] = []) {
  const list = Array.isArray(rows) ? rows : [];
  const keys: string[] = [];
  if (list.length) for (const k of Object.keys(list[0] ?? {})) keys.push(k);
  for (const row of list) {
    if (!row) continue;
    for (const k of Object.keys(row)) if (!keys.includes(k)) keys.push(k);
  }
  function field(v: unknown) {
    const s = String(v ?? "");
    const formula = typeof v === "string" && /^\s*[=+@-]/.test(s);
    return '"' + (formula ? "'" : "") + s.replace(/"/g, '""') + '"';
  }
  const lines = [keys.map(field).join(",")];
  for (const row of list) {
    lines.push(keys.map((k) => field(row ? row[k] : undefined)).join(","));
  }
  // Avoid emitting a lone header for an empty input? Keep BOM + empty.
  const body = list.length ? lines.join("\r\n") : "";
  return "\ufeff" + body;
}
export function download(name: string, data: string) {
  const url = URL.createObjectURL(
    new Blob([data], {
      type: name.endsWith(".csv")
        ? "text/csv;charset=utf-8"
        : name.endsWith(".svg")
          ? "image/svg+xml"
          : name.endsWith(".dxf")
            ? "image/vnd.dxf"
            : "application/json",
    }),
  );
  const a = document.createElement("a");
  a.href = url;
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
