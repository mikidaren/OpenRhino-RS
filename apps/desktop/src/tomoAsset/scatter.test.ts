import { expect, it } from "vitest";
import { Vector3 as V } from "three";
import { scatter, type Site } from "./scatter";
import { scatterSites } from "./scatterSite";
const defaults = {
  spacing: 1,
  density: 1,
  spin: true,
  minScale: 0.85,
  maxScale: 1.15,
  seed: 17,
  align: false,
};
const placement = {
  origin: { x: 0, y: 2, z: 3 },
  x_axis: { x: 1, y: 0, z: 0 },
  y_axis: { x: 0, y: 1, z: 0 },
  normal: { x: 0, y: 0, z: 1 },
};
const lease = { documentId: "demo", revision: 2 };
it("measures the selected path in metres and preserves spacing across segment joins", () => {
  const sites: Site[] = [
    [new V(), new V(2000, 0, 0)],
    [new V(2000, 0, 0), new V(2000, 3000, 0)],
  ];
  const plan = scatter(sites, 0.001, defaults, []);
  expect(plan.requested).toBe(5);
  expect(plan.samples.map((s) => s.point.map(Math.round))).toEqual([
    [500, 0, 0],
    [1500, 0, 0],
    [2000, 1500, 0],
    [2000, 2500, 0],
  ]);
});
it("uses only the selected trimmed face and its actual placement", () => {
  const view = {
    ...lease,
    unavailable: [],
    undoDepth: 0,
    redoDepth: 0,
    caches: [
      {
        bodyId: "roof",
        placement,
        positions: [
          [0, 0, 0],
          [4, 0, 0],
          [4, 4, 0],
          [0, 4, 0],
        ],
        indices: [0, 1, 2, 0, 2, 3],
        triangleFaceIds: ["a", "b"],
        normals: [],
        edges: [],
        edgeSegmentIds: [],
      },
    ],
  } as const;
  const picks = {
    view,
    body: { intent: "subObject", pick: { ...lease, kind: "face", bodyId: "roof", id: "a" } },
  } as const;
  const sites = scatterSites(picks, view);
  expect(sites).toHaveLength(1);
  const plan = scatter(sites, 1, { ...defaults, spacing: 0 }, []);
  expect(plan.samples.length).toBe(8);
  for (const {
    point: [x, y, z],
  } of plan.samples) {
    expect(z).toBe(3);
    expect(y).toBeGreaterThanOrEqual(2);
    expect(y - 2).toBeLessThanOrEqual(x);
  }
  expect(scatterSites(picks, { ...view })).toEqual([]);
});
it("replays independent planting and appearance streams and checks existing neighbours", () => {
  const sites: Site[] = [[new V(-5, -5, 0), new V(5, -5, 0), new V(0, 5, 0)]];
  const a = scatter(sites, 1, defaults, [[0, 0, 0]]);
  expect(a.requested).toBe(50);
  expect(a.samples.length).toBeGreaterThan(20);
  expect(a).toEqual(scatter(sites, 1, defaults, [[0, 0, 0]]));
  const b = scatter(sites, 1, { ...defaults, spin: false }, [[0, 0, 0]]);
  expect(a.samples.map((s) => ({ ...s, angle: 0 }))).toEqual(b.samples);
  const seen = [new V()];
  for (const s of a.samples) {
    const p = new V(...s.point);
    expect(s.scale).toBeGreaterThanOrEqual(0.85);
    expect(s.scale).toBeLessThanOrEqual(1.15);
    expect(seen.every((q) => q.distanceTo(p) >= 1)).toBe(true);
    seen.push(p);
  }
});
