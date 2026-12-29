import { it, expect } from "vitest";
import { matrix } from "./matrix";
import { grid } from "./sheet";
import type { Tomo3DNamedView } from "../core/projectIO";
const view: Tomo3DNamedView = { id: "1", name: "首层", position: [1, 2, 3], target: [0, 0, 0], createdAt: 1 };
const views = [view, { ...view, id: "2", name: "Lobby" }];
it("keeps default mode, expands two views by two skies by two styles and groups HDRI reads", () => {
  expect(matrix(views, [], [], 2).map((t) => t.style)).toEqual([2, 2]);
  const jobs = matrix(views, [1, 5], [0, 3], 2);
  expect(new Set(jobs.map((t) => [t.view.id, t.light?.sky, t.style].join("/"))).size).toBe(8);
  expect(jobs.filter((t, i) => jobs[i - 1]?.light !== t.light)).toHaveLength(2);
  expect(matrix([], [], [], 1)).toEqual([]);
});
it("keeps all captions on a bounded sheet", () => {
  expect(grid(4, "2x2", 1.5)).toMatchObject({ rows: 2, columns: 2 });
  expect(grid(8, "3x2", 1)).toMatchObject({ rows: 3, columns: 3 });
  expect(grid(8, "strip", 1)).toMatchObject({ rows: 1, columns: 8 });
  const portrait = grid(24, "2x2", 9 / 16);
  expect(portrait.height).toBeLessThanOrEqual(12000);
});
