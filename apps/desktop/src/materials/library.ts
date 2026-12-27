import { colors, finishes, type Swatch } from "../app/materialCatalog";
import type { TrayObjectBrush as Brush } from "../app/sketchUpMaterial";
import { textures } from "./textures";
export const categories = [
  ["wood", "木作", "Wood"],
  ["stone", "石材", "Stone"],
  ["concrete", "混凝土", "Concrete"],
  ["brick", "砖砌", "Brick"],
  ["wall", "抹灰与涂料", "Plaster & paint"],
  ["metal", "金属", "Metal"],
  ["glass", "玻璃与水", "Glass & water"],
  ["textile", "织物", "Fabric"],
  ["ground", "室外铺地", "Paving"],
] as const;
const family: Record<string, string> = {
  timber: "wood",
  travertine: "stone",
  plaster: "wall",
  aluminum: "metal",
  steel: "metal",
  corten: "metal",
  water: "glass",
  "white-concrete": "concrete",
};
export type Item = { key: string; group: string; brush: Brush; search: string };
export type Group = { id: string; name: string; items: Item[] };
export function catalog(zh: boolean): Item[] {
  const regular = ([en, cn, color, materialId = "default"]: Swatch): Item => ({
    key: en,
    group: family[materialId] ?? materialId,
    search: en + " " + cn,
    brush: { materialId, name: zh ? cn : en, color },
  });
  return [
    ...textures.map((t) => ({
      key: t.id,
      group: t.group,
      search: t.name + " " + t.zh + " " + t.asset,
      brush: {
        name: zh ? t.zh : t.name,
        materialId: "default" as const,
        color: t.color,
        textureId: t.id,
        appearance: { roughness: t.roughness, metalness: t.metalness, opacity: 1 },
      },
    })),
    ...finishes.map(regular),
    ...colors.map(regular),
  ];
}
export function swatches(items: Brush[]): Item[] {
  const unique = new Map<string, Item>();
  for (const brush of items) {
    const key = JSON.stringify([brush.name, brush.color, brush.textureId, brush.materialId, brush.appearance]);
    unique.set(key, { key, group: "project", brush, search: brush.name });
  }
  return [...unique.values()];
}
export function toggleMember(g: Group, item: Item) {
  const has = g.items.some((x) => x.key === item.key);
  return { ...g, items: has ? g.items.filter((x) => x.key !== item.key) : [...g.items, item] };
}
export function members(g: Group, all: Item[]) {
  const byKey = new Map(all.map((x) => [x.key, x]));
  return g.items.map((x) => byKey.get(x.key) ?? x);
}
export function filter(items: Item[], query: string) {
  const q = query.trim().toLowerCase();
  return items.filter((x) => [x.search, x.brush.name, x.brush.color].join(" ").toLowerCase().includes(q));
}
