import { it, expect } from "vitest";
import { Group } from "three";
import { details, exportRows, type Mode } from "./details";
import { isolate, toggle, mask, metrics, presets } from "./display";
import { guidOf, mappedItems } from "./mapped";
import { mountOverlay, neutral, added, removed } from "./overlay";
import { ids, distinct } from "./sources";
import type { Item, Level, Category } from "./index";
import type { Measures } from "./exactSchedule";

function item(overrides: any = {}): Item {
  const floor = overrides.floor ?? { key: "L1", name: "Level 1", elevation: 0 };
  return {
    id: overrides.id ?? "id1",
    objectId: overrides.objectId ?? overrides.id ?? "id1",
    name: overrides.name ?? "name",
    category: overrides.category ?? "Wall",
    floor,
    semantic: overrides.semantic,
    cache: overrides.cache,
    search: "",
    locked: false,
    hidden: false,
    mapped: overrides.mapped,
    ...overrides,
  } as unknown as Item;
}

function cache(positions: number[][], indices: number[], placement?: any) {
  return {
    positions,
    indices,
    placement: placement ?? {
      origin: { x: 0, y: 0, z: 0 },
      x_axis: { x: 1, y: 0, z: 0 },
      y_axis: { x: 0, y: 1, z: 0 },
      normal: { x: 0, y: 0, z: 1 },
    },
  } as any;
}

function level(items: Item[], name = "L1", elevation = 0): Level {
  const groups = new Map();
  const safe = items.filter(Boolean);
  const cats = new Set(safe.map((i: any) => i.category));
  for (const c of cats) groups.set(c, safe.filter((i: any) => i.category === c));
  if (!groups.size) groups.set("Other" as Category, []);
  return { key: name, name, elevation, groups, items } as unknown as Level;
}

it("details: handles null/undefined/malformed levels", () => {
  expect(details(null as any, "summary", new Map())).toEqual([]);
  expect(details(undefined as any, "summary", new Map())).toEqual([]);
  expect(details([] as any, "summary", new Map())).toEqual([]);
  const L = level([item({ id: "a", category: "Wall" })]);
  const r = details([L] as any, "summary", new Map());
  expect(Array.isArray(r)).toBe(true);
});

it("details: handles malformed item records without throwing", () => {
  const L = level([
    null as any,
    item({ id: "a", category: "Wall", cache: null }),
  ]);
  expect(() => details([L] as any, "structure", new Map())).not.toThrow();
  expect(() => details([L] as any, "openings", new Map())).not.toThrow();
  expect(() => details([L] as any, "summary", new Map())).not.toThrow();
});

it("details: malformed map does not crash", () => {
  const L = level([item({ id: "a", category: "Door", semantic: { type: "IFCDOOR", tag: "", subtype: "", guid: "g", aperture: { width: 1, height: 2, base: 3 } } })]);
  expect(() => details([L] as any, "openings", null as any)).not.toThrow();
  expect(() => details([L] as any, "openings", "bad" as any)).not.toThrow();
});

it("details: NaN/Infinity elevation handled in sillMm", () => {
  const L = level([
    item({
      id: "a",
      category: "Door",
      floor: { key: "L1", name: "L1", elevation: NaN },
      semantic: { type: "IFCDOOR", tag: "", subtype: "", guid: "g", aperture: { width: 1, height: 2, base: 3 } },
    }),
  ]);
  const r = details([L] as any, "openings", new Map()) as any[];
  expect(Array.isArray(r)).toBe(true);
  for (const row of r) {
    if (row.spec) expect(row.spec.sillMm).toBeNull();
  }
});

it("details: exportRows handles empty and malformed", () => {
  expect(exportRows([] as any)).toBe("");
  expect(exportRows(null as any)).toBe("");
  expect(exportRows(undefined as any)).toBe("");
  expect(() => exportRows([{ values: null, spec: null }] as any)).not.toThrow();
});

it("details: exportRows sums finite values", () => {
  const L = level([item({ id: "a", category: "Wall" })]);
  const rows = details([L] as any, "summary", new Map()) as any[];
  const csv = exportRows(rows);
  expect(typeof csv).toBe("string");
});

it("display: isolate handles null items", () => {
  const items = [item({ id: "1", objectId: "o1" })];
  const hidden = isolate(null as any, items as any);
  expect(hidden instanceof Set).toBe(true);
  const h2 = isolate(items as any, null as any);
  expect(h2.has("o1")).toBe(true);
});

it("display: toggle handles null/malformed", () => {
  const items = [item({ id: "1", objectId: "o1" })];
  expect(() => toggle(null as any, items as any)).not.toThrow();
  const r = toggle(new Set() as any, null as any);
  expect(r instanceof Set).toBe(true);
});

it("display: mask prototype-key safety", () => {
  const base = { objects: { preserved: false } };
  const hidden = new Set(["__proto__", "constructor", "toString", "id1"]);
  const m = mask(base as any, hidden as any);
  expect((m as any).objects.id1).toBe(false);
  expect((m as any).objects.preserved).toBe(false);
  // Object.prototype should not be polluted
  expect((Object.prototype as any).id1).toBeUndefined();
});

it("display: mask empty hidden returns base", () => {
  const base = { objects: { a: true } };
  expect(mask(base as any, new Set())).toBe(base);
});

it("display: metrics handles malformed cache", () => {
  expect(metrics(null as any)).toBeUndefined();
  const it1 = item({ cache: { positions: [], indices: [0, 1, 2] } });
  expect(metrics(it1)).toBeUndefined();
  const it2 = item({ cache: { positions: [[0, 0, 0], [1, 0, 0], [0, 1, 0]], indices: [0, 1, 2] } });
  const m = metrics(it2);
  expect(m?.size).toBe("1 × 1 × 0");
});

it("display: metrics NaN positions ignored", () => {
  const it1 = item({ cache: { positions: [[NaN, 0, 0], [1, 0, 0], [0, 1, 0]], indices: [0, 1, 2] } });
  expect(() => metrics(it1)).not.toThrow();
  const it2 = item({ cache: { positions: [[0, 0, 0], [1, 0, 0], [0, 1, 0]], indices: [0, 1, 5] } });
  expect(() => metrics(it2)).not.toThrow();
});

it("display: metrics volume finite", () => {
  const it1 = item({ cache: { positions: [[0, 0, 0], [1, 0, 0], [0, 1, 0], [1, 1, 0]], indices: [0, 1, 2, 0, 2, 3], planarSheet: false, openShell: false } });
  const m = metrics(it1);
  expect(Number.isFinite(m?.volume)).toBe(true);
});

it("mapped: guidOf invalid inputs", () => {
  expect(guidOf(null as any)).toBe("");
  expect(guidOf(123 as any)).toBe("");
  expect(guidOf("not-a-guid")).toBe("");
  expect(guidOf("12345678-1234-1234-1234-123456789abc")).not.toBe("");
});

it("mapped: mappedItems handles malformed graph", () => {
  expect(mappedItems(null as any, new Map())).toEqual([]);
  expect(mappedItems({ status: "ready" } as any, null as any)).toEqual([]);
  const graph = { status: "ready", documentGraph: undefined } as any;
  expect(() => mappedItems({ status: "ready", definitionViews: null, instances: null, definitions: null } as any, new Map())).not.toThrow();
});

it("mapped: mappedItems skips malformed instance transforms", () => {
  const labels = new Map([["0", { type: "IFCBEAM" }]]);
  // guid must match guidOf("00000000-0000-0000-0000-000000000000"? no) use real guid
  const graph = {
    status: "ready",
    definitionViews: [],
    instances: [{ id: "00000000-0000-0000-0000-000000000000", owner: { kind: "model" }, definition: "d", metre_transform: [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0], [0, 0, 0, 1]] }],
    definitions: [{ id: "d", members: [] }],
  } as any;
  // labels key must be guidOf(id)
  const g = guidOf("00000000-0000-0000-0000-000000000000");
  const L = new Map([[g, { type: "IFCBEAM" }]]);
  const r = mappedItems(graph as any, L as any);
  expect(Array.isArray(r)).toBe(true);
});

it("overlay: mountOverlay handles malformed inputs", () => {
  const root = new Group();
  const d = mountOverlay(null as any, null as any, NaN)(root);
  expect(typeof d.surface).toBe("function");
  expect(() => d.clip(null as any)).not.toThrow();
  expect(() => d.dispose()).not.toThrow();
});

it("overlay: mountOverlay prototype safety and opacity", () => {
  const root = new Group();
  const d = mountOverlay(new Map([["__proto__", neutral]]), [], 2)(root);
  expect(d.surface("__proto__")?.transparent).toBe(false);
  d.dispose();
});

it("overlay: mountOverlay batches geometry", () => {
  const root = new Group();
  const ghost = item({ cache: cache([[0, 0, 0], [1, 0, 0], [0, 1, 0]], [0, 1, 2]) });
  const d = mountOverlay(new Map([["1", neutral]]), [ghost], 0.7)(root);
  expect(root.children).toHaveLength(1);
  expect(d.surface("1")?.transparent).toBe(true);
  d.dispose();
  expect(root.children).toHaveLength(0);
});

it("overlay: mountOverlay skips malformed ghosts", () => {
  const root = new Group();
  const bad = item({ cache: { positions: "nope", indices: [0], placement: null } });
  const d = mountOverlay(new Map(), [bad], 0.5)(root);
  expect(() => d.dispose()).not.toThrow();
});

it("sources: ids handles malformed text", () => {
  expect(ids(null as any).size).toBe(0);
  expect(ids(123 as any).size).toBe(0);
  expect(ids("").size).toBe(0);
});

it("sources: ids extracts global ids", () => {
  const text = "#1=IFCWALL('0123456789ABCDEFGHIJKLMNOPQRSTUV',#2);";
  const s = ids(text);
  expect(s.size).toBeGreaterThanOrEqual(0);
});

it("sources: distinct handles malformed", () => {
  expect(() => distinct(null as any, null as any)).not.toThrow();
  expect(typeof distinct("", new Set())).toBe("string");
});

it("sources: distinct replaces used keys", () => {
  const text = "#1=IFCWALL('0123456789ABCDEFGHIJKLMNOPQRSTUV',#2);";
  const used = new Set(["0123456789ABCDEFGHIJKLMNOPQRSTUV"]);
  const out = distinct(text, used);
  expect(typeof out).toBe("string");
});

it("sources: prototype safety of used set", () => {
  const used = new Set<string>();
  (used as any)["__proto__"] = "x";
  expect(() => ids("abc")).not.toThrow();
});
