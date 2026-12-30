import type { Item, Category } from "./index";
import type { Visibility } from "../scenes/model";

export const presets: Record<string, readonly Category[]> = {
  structure: ["Beam", "Column", "Slab"],
  envelope: ["Wall", "Door", "Window"],
  circulation: ["Stair", "Railing"],
};
export function isolate(items: Iterable<Item>, visible: readonly Item[]) {
  const hidden = new Set<string>();
  for (const i of items ?? [])
    if (i?.objectId != null) hidden.add(String(i.objectId));
  for (const i of visible ?? [])
    if (i?.objectId != null) hidden.delete(String(i.objectId));
  return hidden;
}
export function toggle(hidden: ReadonlySet<string>, items: readonly Item[]) {
  const next = new Set(hidden instanceof Set ? hidden : new Set(hidden ?? []));
  const safeItems = Array.isArray(items) ? items : [];
  const show =
    safeItems.length > 0
      ? safeItems.every((i) => !!i && next.has(i.objectId))
      : true;
  for (const item of safeItems) {
    if (!item?.objectId) continue;
    if (show) next.delete(item.objectId);
    else next.add(item.objectId);
  }
  return next;
}
export function mask(base: Visibility | undefined, hidden: ReadonlySet<string>) {
  const safeHidden =
    hidden instanceof Set ? hidden : new Set(hidden ? [...hidden] : []);
  if (!safeHidden.size) return base;
  const objects = Object.create(null) as Record<string, boolean>;
  if (base?.objects) Object.assign(objects, base.objects);
  for (const id of safeHidden) {
    if (id == null) continue;
    objects[String(id)] = false;
  }
  return { ...base, objects };
}
export function metrics(item: Item) {
  const c = (item as { cache?: unknown })?.cache as
    | {
        positions?: unknown;
        indices?: unknown;
        planarSheet?: unknown;
        openShell?: unknown;
      }
    | undefined;
  if (!c) return;
  const positions = Array.isArray(c.positions) ? c.positions : [];
  const indices = Array.isArray(c.indices) ? c.indices : [];
  if (!positions.length || !indices.length) return;
  const min = [Infinity, Infinity, Infinity];
  const max = [-Infinity, -Infinity, -Infinity];
  let hasFinite = false;
  for (const p of positions) {
    if (!Array.isArray(p) || p.length < 3) continue;
    const x = p[0],
      y = p[1],
      z = p[2];
    if (![x, y, z].every(Number.isFinite)) continue;
    hasFinite = true;
    min[0] = Math.min(min[0], x as number);
    min[1] = Math.min(min[1], y as number);
    min[2] = Math.min(min[2], z as number);
    max[0] = Math.max(max[0], x as number);
    max[1] = Math.max(max[1], y as number);
    max[2] = Math.max(max[2], z as number);
  }
  if (!hasFinite || min.some((n) => !Number.isFinite(n)) || max.some((n) => !Number.isFinite(n)))
    return;
  let volume = 0;
  let volumeOk = true;
  for (let i = 0; i + 2 < indices.length; i += 3) {
    const ai = indices[i],
      bi = indices[i + 1],
      di = indices[i + 2];
    if (
      ![ai, bi, di].every(
        (n) => Number.isInteger(n) && (n as number) >= 0 && (n as number) < positions.length,
      )
    )
      continue;
    const a = positions[ai as number] as number[];
    const b = positions[bi as number] as number[];
    const d = positions[di as number] as number[];
    if (
      !Array.isArray(a) ||
      !Array.isArray(b) ||
      !Array.isArray(d) ||
      a.length < 3 ||
      b.length < 3 ||
      d.length < 3
    )
      continue;
    const ax = a[0],
      ay = a[1],
      az = a[2];
    const bx = b[0],
      by = b[1],
      bz = b[2];
    const dx = d[0],
      dy = d[1],
      dz = d[2];
    if (
      ![ax, ay, az, bx, by, bz, dx, dy, dz].every(Number.isFinite)
    )
      continue;
    const cross =
      ax * (by * dz - bz * dy) +
      ay * (bz * dx - bx * dz) +
      az * (bx * dy - by * dx);
    if (!Number.isFinite(cross)) {
      volumeOk = false;
      continue;
    }
    volume += cross;
  }
  if (!volumeOk || !Number.isFinite(volume)) return;
  const size = max.map((x, i) => +( (x - min[i]) as number).toPrecision(5));
  if (size.some((n) => !Number.isFinite(n))) return;
  return {
    size: size.join(" × "),
    volume:
      c.planarSheet || c.openShell
        ? undefined
        : +(Math.abs(volume) / 6).toPrecision(5),
  };
}
