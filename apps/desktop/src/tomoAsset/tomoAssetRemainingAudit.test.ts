import { describe, expect, it } from "vitest";
import { scatterSites } from "./scatterSite";
import type { KernelReadProjectionV2 } from "../app/kernelReadProjectionV2";

describe("tomoAsset remaining audit", () => {
  it("scatterSites skips out-of-range indices and non-finite coordinates without throwing", () => {
    const view = {
      caches: [
        {
          bodyId: "sheet-1",
          planarSheet: true,
          placement: {
            origin: { x: 0, y: 0, z: 0 },
            x_axis: { x: 1, y: 0, z: 0 },
            y_axis: { x: 0, y: 1, z: 0 },
            normal: { x: 0, y: 0, z: 1 },
          },
          positions: [[0, 0, 0], [1, 0, 0], [0, 1, 0], [Number.NaN, 0, 0]],
          indices: [0, 1, 2, 0, 1, 99, 0, 1, 3],
          triangleFaceIds: ["f1", "f2", "f3"],
        },
      ],
      curveCaches: [],
    } as unknown as KernelReadProjectionV2;
    const picks = {
      view,
      body: { intent: "body", pick: { bodyId: "sheet-1" } },
      group: { bodies: [], curves: [] },
      subObjects: [],
    } as unknown as Parameters<typeof scatterSites>[0];
    const sites = scatterSites(picks, view);
    expect(sites).toHaveLength(1);
    expect(sites[0]).toHaveLength(3);
  });

  it("scatterSites returns empty array for stale or null picks", () => {
    expect(scatterSites(null as unknown as Parameters<typeof scatterSites>[0], undefined)).toEqual([]);
  });
});
