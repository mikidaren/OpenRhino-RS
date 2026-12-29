import type { Item, Category } from "./index";
import type { Visibility } from "../scenes/model";

export const presets: Record<string, readonly Category[]> = {
  structure: ["Beam", "Column", "Slab"],
  envelope: ["Wall", "Door", "Window"],
  circulation: ["Stair", "Railing"],
};
export function isolate(items: Iterable<Item>, visible: readonly Item[]) {
  const hidden = new Set(Array.from(items, (i) => i.objectId));
  for (const i of visible) hidden.delete(i.objectId);
  return hidden;
}
export function toggle(hidden: ReadonlySet<string>, items: readonly Item[]) {
  const next = new Set(hidden),
    show = items.every((i) => hidden.has(i.objectId));
  for (const item of items)
    if (show) next.delete(item.objectId);
    else next.add(item.objectId);
  return next;
}
export function mask(
  base: Visibility | undefined,
  hidden: ReadonlySet<string>,
) {
  if (!hidden.size) return base;
  const objects = { ...base?.objects };
  for (const id of hidden) objects[id] = false;
  return { ...base, objects };
}
export function metrics(item: Item) {
  const c = item.cache;
  if (!c?.positions.length || !c.indices.length) return;
  const min = [Infinity, Infinity, Infinity],
    max = min.map((x) => -x);
  for (const p of c.positions)
    for (let i = 0; i < 3; i++) {
      min[i] = Math.min(min[i], p[i]);
      max[i] = Math.max(max[i], p[i]);
    }
  let volume = 0;
  for (let i = 0; i < c.indices.length; i += 3) {
    const [a, b, d] = [
      c.positions[c.indices[i]],
      c.positions[c.indices[i + 1]],
      c.positions[c.indices[i + 2]],
    ];
    volume +=
      a[0] * (b[1] * d[2] - b[2] * d[1]) +
      a[1] * (b[2] * d[0] - b[0] * d[2]) +
      a[2] * (b[0] * d[1] - b[1] * d[0]);
  }
  return {
    size: max.map((x, i) => +(x - min[i]).toPrecision(5)).join(" × "),
    volume:
      c.planarSheet || c.openShell
        ? undefined
        : +(Math.abs(volume) / 6).toPrecision(5),
  };
}
