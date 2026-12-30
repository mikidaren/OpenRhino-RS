import { expect, it } from "vitest";
import { packTriangles, solveScene } from "./science";
import type { TriMeshData } from "../types/blueprint";

const face: TriMeshData = {
  id: "roof", name: "roof", layer: "Roof", color: [120,120,120],
  positions: [[0,0,0],[1,0,0],[0,1,1]], indices: [0,1,2], normals: [], edges: [],
};

it("packs tilted triangles in source order with geometric normals and mesh ownership", () => {
  const { vertices, labels, owners } = packTriangles([face, { ...face, indices: [2,1,0] }], ["building","vegetation"]);
  expect([...labels]).toEqual([2,1]);
  expect([...owners]).toEqual([0,1]);
  expect([...vertices.slice(36,39)]).toEqual([0,1,1]);
  expect(vertices[4]).toBeCloseTo(-Math.SQRT1_2);
  expect(vertices[41]).toBeCloseTo(-Math.SQRT1_2);
});

it("rejects incomplete or nonfinite meshes and invalid counts before starting a worker", async () => {
  expect(() => packTriangles([face], [])).toThrow();
  for (const indices of [[1], [0,1,3]]) {
    expect(() => packTriangles([{ ...face, indices }], ["ground"])).toThrow();
  }
  expect(() => packTriangles([{ ...face, positions: [[0,0,0],[0,1,0],[0,1,Infinity]] }], ["ground"])).toThrow();
  await expect(solveScene([], { classes: [], samples: 1.5 })).rejects.toThrow(/sample/);
});
