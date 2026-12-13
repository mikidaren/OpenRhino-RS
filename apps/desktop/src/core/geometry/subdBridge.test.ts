import { describe, expect, it } from "vitest";
import { bridgeSubDChains } from "./subdBridge";
import type { SubDCage } from "./subd";

const source: SubDCage = {
  vertices: [[0,0,0],[1,0,0],[1,1,0],[0,1,0],[0,0,1],[1,0,1],[1,1,1],[0,1,1]],
  faces: [[3,2,1,0], [4,5,6,7]], creases: [[0,1]],
  smooth: true, level: 2, name: "shell", layer: "Roof", color: [40,60,80],
};
const low = [[0,1],[2,1],[2,3],[3,0]] as const;
const high = [[4,7],[7,6],[5,6],[4,5]] as const;
const options = { segments: 1, join: true };

describe("bridgeSubDChains", () => {
  it("closes two rings with opposite directed half-edges and retains the chosen seam", () => {
    const { cage, faceIds } = bridgeSubDChains({ ...source, materialId: "skin" }, low, high, options);
    expect(faceIds).toEqual([2,3,4,5]);
    expect(cage.faces[2]).toEqual([0,1,5,4]);
    const directed = cage.faces.flatMap(f => f.map((v,i) => [v, f[(i+1)%f.length]]));
    for (const [a,b] of directed) expect(directed.filter(([x,y]) => x === b && y === a)).toHaveLength(1);
    expect(cage.materialId).toBe("skin");
    expect(cage.creases).toEqual(source.creases);
    expect(cage.creases?.[0]).not.toBe(source.creases?.[0]);
    expect(cage.vertices[0]).not.toBe(source.vertices[0]);
    expect(source.faces).toHaveLength(2);
  });
  it("bridges just the specified open span and refuses re-use of interior edges", () => {
    const { cage } = bridgeSubDChains(source, [[1,0]], [[4,5]], options);
    expect(cage.faces[2]).toEqual([5,4,0,1]);
    expect(() => bridgeSubDChains(cage, [[1,0]], [[4,5]], options)).toThrow();
    expect(() => bridgeSubDChains(cage, [[1,2]], [[5,6]], options)).toThrow(/connector/);
    expect(bridgeSubDChains(source, low.slice(0,2), [[4,5],[5,6]], options).faceIds).toEqual([2,3]);
  });
  it("refuses unsupported options, empty, unequal, missing, repeated, shared or disconnected selections", () => {
    for (const opts of [{ ...options, join: false }, { ...options, segments: 2 }, { ...options, crease: true }]) {
      expect(() => bridgeSubDChains(source, low, high, opts)).toThrow(/Segments/);
    }
    expect(() => bridgeSubDChains(source, [], [], options)).toThrow();
    expect(() => bridgeSubDChains(source, low, high.slice(1), options)).toThrow();
    expect(() => bridgeSubDChains(source, [[0,2]], [[4,5]], options)).toThrow();
    expect(() => bridgeSubDChains(source, [[0,1],[1,0]], high.slice(0,2), options)).toThrow();
    expect(() => bridgeSubDChains(source, [[0,1]], [[1,2]], options)).toThrow();
    expect(() => bridgeSubDChains(source, [[0,1],[2,3]], high.slice(0,2), options)).toThrow();
  });
  it("rejects nonmanifold fans and collapsed faces without changing the source", () => {
    expect(() => bridgeSubDChains({ ...source, faces: [...source.faces,[0,5,6]] }, low, high, options)).toThrow();
    const vertices = source.vertices.slice();
    vertices[4] = vertices[0];
    expect(() => bridgeSubDChains({ ...source, vertices }, low, high, options)).toThrow(/Collapsed/);
    expect(source.faces).toHaveLength(2);
  });
});
