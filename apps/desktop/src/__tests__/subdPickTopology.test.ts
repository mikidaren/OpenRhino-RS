import { describe, expect, it } from "vitest";
import { createSubDBoxCage, subdCageToMesh, subdivisionEdgeKey } from "../core/geometry/subd";
import { subdPickTopology, subdPickEdge } from "../core/geometry/subdPickTopology";

describe("SubD control identity picking", () => {
  it("resolves both directions of every authored face edge through the viewport lookup", () => {
    const box = createSubDBoxCage();
    for (const smooth of [false,true]) {
      const topology = subdPickTopology({...box,smooth,level:2});
      for (const face of box.faces) {
        for (let i=0; i<face.length; i++) {
          const a=face[i]!, b=face[(i+1)%face.length]!;
          const item = subdPickEdge(topology,a,b);
          expect(item?.edge).toEqual([Math.min(a,b),Math.max(a,b)]);
          expect(item?.path).toHaveLength(smooth ? 5 : 2);
          expect(subdPickEdge(topology,b,a)).toBe(item);
        }
        expect(subdPickEdge(topology,face[0]!,face[2]!)).toBeUndefined();
      }
    }
  });

  it("maps flat and smooth display triangles to the same authored faces", () => {
    const cage = createSubDBoxCage();
    const flat = { ...cage, smooth: false };
    const smooth = { ...cage, smooth: true, level: 2 };
    for (const mode of [flat, smooth]) {
      const t = subdPickTopology(mode);
      expect(t.triangleFaces.length).toBe(subdCageToMesh(mode, "box").indices.length / 3);
      expect(t.edges.size).toBe(12);
      expect(t.edges.has(subdivisionEdgeKey(mode.faces[0]![0]!, mode.faces[0]![2]!))).toBe(false);
      expect(t.faceTriangles[2]!.every(i => t.triangleFaces[i] === 2)).toBe(true);
    }
    const trace = subdPickTopology(smooth);
    const edge = trace.edges.values().next().value!;
    expect(edge.path).toHaveLength(5);
    expect(edge.path[0]).toEqual(trace.points[edge.edge[0]]);
    expect(edge.path[edge.path.length-1]).toEqual(trace.points[edge.edge[1]]);
  });
});
