import { describe, expect, it } from "vitest";
import { buildRecessedSite } from "../core/geometry/siteGrading";
import type { TriMeshData } from "../types/blueprint";
import type { Pt } from "../core/geometry/math";

const site: Pt[] = [[0, 0, 1], [10, 0, 2], [10, 10, 3], [0, 10, 4]];
const lip: Pt[] = [[2, 2, 1], [8, 2, 2], [8, 8, 2.5], [2, 8, 3]];
function planArea(mesh: TriMeshData) {
  let area = 0;
  for (let i = 0; i < mesh.indices.length; i += 3) {
    const [a, b, c] = mesh.indices.slice(i, i + 3).map((j) => mesh.positions[j]);
    const a2 = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    expect(a2).toBeGreaterThan(0);
    area += a2 / 2;
  }
  return area;
}
describe("boundary-constrained site grading", () => {
  it("keeps all fixed levels, subtracts the plaza from terrain, and stitches an explicit curb", () => {
    const { terrain, plaza, curb } = buildRecessedSite([...site, site[0]], [...lip].reverse(), { depth: 0.8 });
    expect(planArea(terrain)).toBe(64);
    expect(planArea(plaza)).toBe(36);
    expect(curb.indices).toHaveLength(24);
    for (const p of site) expect(terrain.positions).toContainEqual(p);
    for (const [x, y, z] of lip) {
      expect(terrain.positions).toContainEqual([x, y, z]);
      expect(curb.positions).toContainEqual([x, y, z]);
      expect(curb.positions).toContainEqual([x, y, z - 0.8]);
      expect(plaza.positions).toContainEqual([x, y, z - 0.8]);
    }
    expect(curb.normals.every((n) => n[2] === 0)).toBe(true);
  });
  it("uses a level pad below a lip of varying height without moving its XY vertices", () => {
    const { plaza, curb } = buildRecessedSite(site, lip, { floorZ: 0.25 });
    expect(plaza.positions.every((p) => p[2] === 0.25)).toBe(true);
    expect(curb.edges).toHaveLength(16);
  });
  it("rejects touching, nonfinite and inverted input rather than building broken geometry", () => {
    expect(() => buildRecessedSite(site, [[0, 2, 1], ...lip.slice(1)], { depth: 1 })).toThrow(/strictly inside/);
    expect(() => buildRecessedSite(site, lip, { floorZ: 1.5 })).toThrow(/strictly below/);
    expect(() => buildRecessedSite(site, [[2, 2, NaN], ...lip.slice(1)], { depth: 1 })).toThrow(/nonfinite/);
  });
});
