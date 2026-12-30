import { it, expect } from "vitest";
import { aperture } from "./aperture";
import { assignments, applyAssignments, storeys } from "./assignments";
import { compare, csv, bounds, includes } from "./compare";
import { lint } from "./lint";
import { schedule } from "./schedule";
import { readLabels } from "./ifc";
import type { Item, Level, Semantic } from "./index";

function part(id: string, category: Item["category"], z = 0): Item {
  const floor = { key: "level", name: "L1" };
  return {
    id,
    category,
    floor,
    semantic: { guid: id } as Semantic,
    cache: {
      positions: [
        [0, 0, 0],
        [1, 0, 0],
        [0, 1, 0],
      ],
      indices: [0, 1, 2],
      placement: {
        origin: { x: 0, y: 0, z },
        x_axis: { x: 1, y: 0, z: 0 },
        y_axis: { x: 0, y: 1, z: 0 },
        normal: { x: 0, y: 0, z: 1 },
      },
    } as any,
  } as unknown as Item;
}

it("aperture rejects empty and invalid scale", () => {
  expect(aperture(new Map(), "#1", 1)).toBeUndefined();
  expect(aperture(new Map(), "#1", 0)).toBeUndefined();
  expect(aperture(new Map(), "#1", -1)).toBeUndefined();
  expect(aperture(new Map(), "#1", NaN)).toBeUndefined();
  expect(aperture(new Map(), "#1", Infinity)).toBeUndefined();
});

it("aperture parses the exactSchedule fixture", () => {
  const points = Array.from(
    { length: 8 },
    (_, i) =>
      "#" +
      (20 + i) +
      "=IFCCARTESIANPOINT((" +
      (i % 2) * 1.5 +
      "," +
      ((i >> 1) % 2) * 2 +
      "," +
      (i >> 2) * 2 +
      "));",
  ).join("");
  const source =
    points +
    `#1=IFCCARTESIANPOINT((0,0,4));#2=IFCAXIS2PLACEMENT3D(#1,$,$);#3=IFCLOCALPLACEMENT($,#2);
 #4=IFCCARTESIANPOINT((1,-1,0.85));#5=IFCAXIS2PLACEMENT3D(#4,$,$);#6=IFCLOCALPLACEMENT(#3,#5);
 #7=IFCPOLYLOOP((#20,#21,#22,#23,#24,#25,#26,#27));#8=IFCPRODUCTDEFINITIONSHAPE($,$,(#7));
 #9=IFCOPENINGELEMENT('0000000000000000000001',$,$,$,$,#6,#8,$,$);
 #10=IFCWINDOW('0000000000000000000002',$,$,$,$,#3,$,$,$);
 #11=IFCRELFILLSELEMENT('0000000000000000000003',$,$,$,#9,#10);`;
  const labels = readLabels(source);
  expect(labels.get("0000000000000000000002")?.aperture).toEqual({
    width: 1.5,
    height: 2,
    base: 4.85,
  });
});

it("assignments copies prior without mutation", () => {
  const items = [{ objectId: "a" }, { objectId: "b" }] as Item[];
  const initial = assignments(items, undefined, "slab", "LANDING", "");
  const before = initial.map((r) => ({ ...r }));
  const moved = assignments(items, initial, "", "", "upper");
  expect(initial.map((r) => r.storey)).toEqual([null, null]);
  expect(moved.map((r) => r.storey)).toEqual(["upper", "upper"]);
  expect(initial).toEqual(before);
});

it("applyAssignments does not mutate input labels", () => {
  const ids = ["a", "b"];
  const items = ids.map((objectId) => ({ objectId }) as Item);
  const initial = assignments(items, undefined, "slab", "LANDING", "");
  const graph = {
    status: "ready",
    layers: [],
    objects: ids.map((id) => ({ id, entityId: "ifc4:" + id, owner: { kind: "model" } })),
    instances: [],
    ifc: initial,
  } as any;
  const labels = new Map<string, Semantic>(
    ids.map((guid) => [guid, { guid, type: "IFCSLAB", tag: "", subtype: "FLOOR", floor: { key: "base", name: "L" } }]),
  );
  const snapshot = new Map(labels);
  const revised = applyAssignments(graph, labels);
  expect(revised).not.toBe(labels);
  expect(labels.size).toBe(snapshot.size);
  for (const [k, v] of snapshot) expect(labels.get(k)).toBe(v);
});

it("applyAssignments skips dangling rows", () => {
  const graph = {
    status: "ready",
    layers: [],
    objects: [],
    instances: [],
    ifc: [{ id: "missing", class: "Wall", storey: null, predefined: null }],
  } as any;
  const labels = new Map<string, Semantic>();
  const result = applyAssignments(graph, labels);
  expect(result?.size ?? 0).toBe(0);
});

it("assignments handles prototype-like ids", () => {
  const items = [{ objectId: "constructor" }, { objectId: "__proto__" }] as Item[];
  const out = assignments(items, undefined, "Wall", "", "L1");
  expect(out.map((r) => r.id)).toEqual(["constructor", "__proto__"]);
});

it("storeys collects floors", () => {
  const labels = new Map<string, Semantic>([
    ["g", { guid: "g", type: "X", tag: "", subtype: "", floor: { key: "f1", name: "F1" } }],
  ]);
  const floors = storeys(labels);
  expect(floors.get("f1")?.name).toBe("F1");
});

it("compare handles empty inputs", () => {
  const r = compare([], []);
  expect(r.rows).toEqual([]);
  expect(r.same.size).toBe(0);
  expect(r.partners.size).toBe(0);
});

it("compare does not crash on NaN geometry", () => {
  const bad = {
    id: "x",
    category: "Wall",
    floor: { key: "level", name: "L1" },
    semantic: { guid: "x" },
    cache: {
      positions: [
        [NaN, 0, 0],
        [1, 0, 0],
        [0, 1, 0],
      ],
      indices: [0, 1, 2],
      placement: {
        origin: { x: 0, y: 0, z: 0 },
        x_axis: { x: 1, y: 0, z: 0 },
        y_axis: { x: 0, y: 1, z: 0 },
        normal: { x: 0, y: 0, z: 1 },
      },
    },
  } as unknown as Item;
  expect(() => compare([bad], [bad])).not.toThrow();
  const r = compare([bad], [bad]);
  expect(r.rows.length).toBe(1);
});

it("csv handles empty and missing arrays", () => {
  expect(csv([])).toBe("\ufeff");
  expect(csv(undefined as any)).toBe("\ufeff");
});

it("csv escapes commas and formula prefixes", () => {
  expect(csv([{ name: "a,b" }])).toContain('"a,b"');
  expect(csv([{ name: "=x" }])).toContain("'=x");
});

it("includes filters correctly", () => {
  const i = part("1", "Column");
  expect(includes({ floor: "l1" }, i)).toBe(true);
  expect(includes({ categories: ["Column"] }, i)).toBe(true);
  expect(includes({ categories: ["Wall"] }, i)).toBe(false);
  expect(includes({ ids: ["1"] }, i)).toBe(true);
  expect(includes({ ids: ["2"] }, i)).toBe(false);
});

it("lint handles empty model", () => {
  expect(lint([]).size).toBe(0);
});

it("lint handles missing metadata and floors", () => {
  const item = {
    id: "1",
    name: "A",
    objectId: "1",
    category: "Other",
    floor: { key: "", name: "?" },
    semantic: undefined,
    search: "",
    locked: false,
  } as unknown as Item;
  expect(() => lint([item])).not.toThrow();
  const groups = lint([item]);
  expect(groups.has("storey")).toBe(true);
  expect(groups.has("other")).toBe(true);
});

it("lint duplicate detection", () => {
  const a = {
    id: "1",
    name: "A",
    objectId: "1",
    category: "Wall",
    floor: { key: "1", name: "1" },
    semantic: undefined,
    search: "",
    locked: false,
    cache: {
      bodyId: "b1",
      positions: [[0, 0, 0], [2, 0, 0], [0, 1, 0], [0, 0, 3]],
      indices: [1, 2, 3, 0, 1, 2, 0, 3, 1, 0, 2, 3],
      placement: { origin: { x: 0, y: 0, z: 0 }, x_axis: { x: 1, y: 0, z: 0 }, y_axis: { x: 0, y: 1, z: 0 }, normal: { x: 0, y: 0, z: 1 } },
    },
  } as unknown as Item;
  const b = { ...a, id: "2", objectId: "2" } as unknown as Item;
  const groups = lint([a, b]);
  expect(groups.get("duplicate")).toEqual([a, b]);
});

it("schedule handles empty levels", () => {
  expect(schedule([])).toEqual([]);
  expect(schedule(undefined as any)).toEqual([]);
});

it("schedule aggregates a simple item", () => {
  const item = part("1", "Wall", 0);
  const level = {
    key: "level",
    name: "L1",
    elevation: 0,
    groups: new Map([["Wall", [item]]]),
    items: [item],
  } as unknown as Level;
  const rows = schedule([level]);
  expect(rows).toHaveLength(1);
  const v = rows[0].values;
  expect(v.count).toBe(1);
  expect(v.areaM2).not.toBeNull();
  expect(v.volumeM3).not.toBeNull();
  expect(Number.isFinite(v.minZM as number)).toBe(true);
  expect(Number.isFinite(v.maxZM as number)).toBe(true);
});

it("bounds returns finite box", () => {
  const i = part("1", "Wall", 0);
  const b = bounds(i);
  expect(b).toBeDefined();
  expect(b!.lo).toHaveLength(3);
  expect(b!.hi).toHaveLength(3);
});
