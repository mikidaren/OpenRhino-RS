import { describe, expect, it } from "vitest";
import { createSubDSphereCage, subdCageToMesh } from "./subd";
import { seamCurves } from "./subdSeams";

describe("SubD seam curves", () => {
  it("traces actual edges of the evaluated shell instead of the control chord", () => {
    const cage = createSubDSphereCage(2, [0, 0, 0]);
    const [a, b] = cage.faces[0]!;
    const curves = seamCurves(cage, [[a!, b!], [b!, a!]]);
    expect(curves).toHaveLength(1);
    const points = curves[0]!.points;
    expect(points).toHaveLength(5);
    const preview = subdCageToMesh(cage, "preview");
    const indices = points.map(({x, y, z}) => preview.positions.findIndex(p =>
      p[0] === x && p[1] === y && p[2] === z));
    expect(indices.every(i => i >= 0)).toBe(true);
    const edges = new Set<string>();
    for (let i = 0; i < preview.indices.length; i += 3) {
      const t = preview.indices.slice(i, i + 3);
      for (let j = 0; j < 3; j += 1) {
        edges.add([t[j]!, t[(j + 1) % 3]!].sort((a, b) => a - b).join("_"));
      }
    }
    expect(indices.slice(1).every((i, j) =>
      edges.has([i, indices[j]!].sort((a, b) => a - b).join("_")),
    )).toBe(true);
    const p = points[0]!, q = points[2]!, r = points[4]!;
    expect(Math.hypot(q.x - (p.x + r.x) / 2, q.y - (p.y + r.y) / 2,
      q.z - (p.z + r.z) / 2)).toBeGreaterThan(1e-6);
  });

  it("keeps the original cage intact and rejects missing edges", () => {
    const cage = createSubDSphereCage(2, [0, 0, 0]);
    cage.smooth = false;
    const original = JSON.stringify(cage);
    expect(seamCurves(cage).every(curve => curve.points.length === 2)).toBe(true);
    expect(JSON.stringify(cage)).toBe(original);
    expect(() => seamCurves(cage, [[0, 500]])).toThrow("Invalid SubD seam edge");
  });
});
