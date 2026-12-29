import { it, expect } from "vitest";
import { Group } from "three";
import { compare, csv, includes } from "./compare";
import { mountOverlay, neutral, removed } from "./overlay";
import type { Item, Category } from "./index";
function part(id: string, category: Category, z: number, x = 0): Item {
  const floor = { key: "level", name: "L1" };
  return {
    id,
    category,
    floor,
    semantic: { guid: id },
    cache: {
      positions: [
        [0, 0, 0],
        [1, 0, 0],
        [0, 1, 0],
      ],
      indices: [0, 1, 2],
      placement: {
        origin: { x, y: 0, z },
        x_axis: { x: 1, y: 0, z: 0 },
        y_axis: { x: 0, y: 1, z: 0 },
        normal: { x: 0, y: 0, z: 1 },
      },
    },
  } as unknown as Item;
}
it("separates an 80 mm column, missing door and added railing", () => {
  const a = [
    part("1", "Column", 0.08),
    part("2", "Railing", 0),
    part("3", "Wall", 0.05),
  ];
  const b = [
    part("1", "Column", 0),
    part("4", "Door", 0),
    part("5", "Wall", 0),
  ];
  const r = compare(a, b);
  expect(
    r.rows.map((row) => [
      row.category,
      row.delta,
      row.medianZmm,
      row.matchPercent,
    ]),
  ).toEqual([
    ["Column", 0, 80, 0],
    ["Railing", 1, null, 0],
    ["Wall", 0, 50, 100],
    ["Door", -1, null, 0],
  ]);
  expect([...r.same]).toEqual(["3"]);
  expect(includes({ floor: "l1" }, b[1])).toBe(true);
  expect(includes({ categories: ["Column"] }, b[1])).toBe(false);
  expect(csv(r.rows)).toContain("medianZmm");
  expect(csv([{ name: "=x" }])).toContain("'=x");
});
it("pairs regenerated identifiers once even across bin edges", () => {
  const r = compare(
    [part("a", "Wall", 0, 0.249), part("b", "Wall", 0, 0.249)],
    [part("c", "Wall", 0, 0.251)],
  );
  expect(r.same.size).toBe(1);
  expect(r.rows[0].matchPercent).toBe(50);
});
it("batches orange reference geometry, restores display resources", () => {
  const root = new Group();
  const d = mountOverlay(
    new Map([["1", neutral]]),
    [part("x", "Beam", 0), part("y", "Beam", 0)],
    0.7,
  )(root);
  expect(root.children).toHaveLength(1);
  expect(d.surface("1")?.transparent).toBe(true);
  expect(d.surface("2")).toBeUndefined();
  d.dispose();
  expect(root.children).toHaveLength(0);
});
