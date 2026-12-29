import type {
  KernelReadProjectionV2,
  KernelRenderCacheV2,
} from "../app/kernelReadProjectionV2";

export const categories = [
  "Beam",
  "Slab",
  "Column",
  "Wall",
  "Door",
  "Window",
  "Stair",
  "Railing",
  "Opening",
  "Other",
] as const;
export type Category = (typeof categories)[number];
export const chinese = [
  "梁",
  "板",
  "柱",
  "墙",
  "门",
  "窗与幕墙",
  "楼梯",
  "栏杆",
  "洞口",
  "其他",
];
export type Floor = { key: string; name: string; elevation?: number };
export type Semantic = {
  aperture?: import("./aperture").Aperture;
  host?: string;
  opening?: string;
  parentType?: string;
  floor?: Floor;
  type: string;
  tag: string;
  guid: string;
  subtype: string;
};
export type Item = {
  mapped?: boolean;
  id: string;
  objectId: string;
  name: string;
  category: Category;
  floor: Floor;
  semantic?: Semantic;
  cache?: KernelRenderCacheV2;
  search: string;
  locked: boolean;
  hidden?: boolean;
};
export type Level = Floor & { groups: Map<Category, Item[]>; items: Item[] };
const unknown = { key: "", name: "Unassigned" };
const rules: [Category, RegExp][] = [
  ["Stair", /stair|landing|楼梯|梯段|休息平台/],
  ["Window", /curtain.?wall|window|幕墙|窗/],
  ["Opening", /opening|洞口|开洞/],
  ["Railing", /railing|handrail|栏杆|扶手/],
  ["Door", /door|门/],
  ["Beam", /beam|girder|梁/],
  ["Column", /column|pillar|柱/],
  ["Slab", /slab|roof|foundation|footing|pile|基础|屋面|楼板|底板|顶板/],
  ["Wall", /wall|墙/],
];
function classify(value: string) {
  const lower = value.toLowerCase();
  return rules.find(([, pattern]) => pattern.test(lower))?.[0];
}

// Stable radix ordering on IEEE-754 keys. Negative values use inverted bits.
function ordered(levels: Level[]) {
  const bytes = new DataView(new ArrayBuffer(8));
  const keys = levels.map(({ elevation }) => {
    bytes.setFloat64(0, elevation ?? Infinity, true);
    const bits = Array.from(new Uint8Array(bytes.buffer));
    if (bits[7] & 128) for (let i = 0; i < 8; i++) bits[i] ^= 255;
    else bits[7] ^= 128;
    return bits;
  });
  let order = levels.map((_, i) => i);
  for (let digit = 0; digit < 8; digit++) {
    const bins = Array.from({ length: 256 }, () => [] as number[]);
    for (const i of order) bins[keys[i][digit]].push(i);
    order = bins.flat();
  }
  return order.map((i) => levels[i]);
}

import { mappedItems } from "./mapped";
export function buildIndex(
  view: KernelReadProjectionV2,
  metadata: ReadonlyMap<string, Semantic> = new Map(),
) {
  const graph =
    view.documentGraph?.status === "ready" ? view.documentGraph : undefined;
  const objects = new Map(graph?.objects.map((o) => [o.entityId, o]));
  const layers = new Map(graph?.layers.map((l) => [l.id, l]));
  const floors = new Map<string, Level>(),
    items = new Map<string, Item>();
  const counts = new Map(categories.map((c) => [c, 0]));
  let empty = 0,
    ifc = false;
  function add(
    id: string,
    cache?: KernelRenderCacheV2,
    root?: NonNullable<typeof graph>["instances"][number],
  ) {
    const o = root ?? objects.get(id);
    if (o?.owner.kind === "definition" || items.has(id)) return;
    const guid = /^ifc(?:4|2x3):(.+)$/i.exec(id)?.[1];
    if (guid) ifc = true;
    const semantic = metadata.get(guid ?? id);
    const layer = o && layers.get(o.layer);
    const name = o?.name || id;
    const category =
      classify((semantic?.type ?? "") + " " + (semantic?.subtype ?? "")) ??
      classify(o?.name ?? "") ??
      classify(layer?.name ?? "") ??
      "Other";
    const floor = semantic?.floor ?? unknown;
    let level = floors.get(floor.key);
    if (!level)
      floors.set(
        floor.key,
        (level = { ...floor, groups: new Map(), items: [] }),
      );
    const search = [
      name,
      category,
      chinese[categories.indexOf(category)],
      floor.name,
      floor.key ? "" : "未分配",
      semantic?.type,
      semantic?.tag,
      semantic?.subtype,
      guid,
      layer?.name,
    ]
      .join(" ")
      .toLowerCase();
    let layerLocked = false;
    let layerHidden = false;
    let cur = layer;
    const seen = new Set<string>();
    while (cur && !seen.has(cur.id)) {
      seen.add(cur.id);
      if (cur.locked) layerLocked = true;
      if (!cur.visible) layerHidden = true;
      cur = cur.parent ? layers.get(cur.parent) : undefined;
    }
    const item = {
      id,
      objectId: o?.id ?? id,
      mapped: !!root,
      name,
      category,
      floor,
      semantic,
      cache,
      search,
      locked: o?.mode === "locked" || layerLocked,
      hidden: o?.mode === "hidden" || layerHidden,
    };
    items.set(id, item);
    level.items.push(item);
    if (!level.groups.has(category)) level.groups.set(category, []);
    level.groups.get(category)!.push(item);
    counts.set(category, counts.get(category)! + 1);
    if (!cache?.positions.length || !cache.indices.length) empty++;
  }
  for (const c of view.caches) add(c.bodyId, c);
  for (const u of view.unavailable) if (u.kind === "body") add(u.entityId);
  if (graph?.instances?.length && metadata.size)
    for (const { root, cache } of mappedItems(graph, metadata))
      add(cache.bodyId, cache, root);
  const unassigned = floors.get("");
  floors.delete("");
  const levels = ordered([...floors.values()]);
  if (unassigned) levels.push(unassigned);
  return {
    levels,
    items,
    counts,
    empty,
    ifc,
    total: items.size,
    other: counts.get("Other")!,
  };
}
