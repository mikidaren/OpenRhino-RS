import { describe, expect, it } from "vitest";
import { meshCsg } from "../core/geometry/meshCsg";
import type { TriMeshData } from "../types/blueprint";

type Vec3 = [number, number, number];

/** Axis-aligned cube with 8 shared corners and 12 outward-wound triangles. */
function makeCube(id: string, min: Vec3, max: Vec3): TriMeshData {
  const [x0, y0, z0] = min;
  const [x1, y1, z1] = max;

  const positions: Vec3[] = [
    [x0, y0, z0],
    [x1, y0, z0],
    [x1, y1, z0],
    [x0, y1, z0],
    [x0, y0, z1],
    [x1, y0, z1],
    [x1, y1, z1],
    [x0, y1, z1],
  ];

  const s = 1 / Math.sqrt(3);
  const normals: Vec3[] = [
    [-s, -s, -s],
    [s, -s, -s],
    [s, s, -s],
    [-s, s, -s],
    [-s, -s, s],
    [s, -s, s],
    [s, s, s],
    [-s, s, s],
  ];

  const indices = [
    // bottom (z = min)
    0, 2, 1, 0, 3, 2,
    // top (z = max)
    4, 5, 6, 4, 6, 7,
    // front (y = min)
    0, 1, 5, 0, 5, 4,
    // back (y = max)
    3, 7, 6, 3, 6, 2,
    // left (x = min)
    0, 4, 7, 0, 7, 3,
    // right (x = max)
    1, 2, 6, 1, 6, 5,
  ];

  return {
    id,
    name: id,
    layer: "test",
    color: [0.8, 0.25, 0.25],
    positions,
    normals,
    edges: [],
    indices,
  };
}

/** Signed-volume magnitude via the divergence theorem: sum(dot(a, cross(b, c))) / 6. */
function meshVolume(mesh: TriMeshData): number {
  let volume6 = 0;
  for (let i = 0; i < mesh.indices.length; i += 3) {
    const a = mesh.positions[mesh.indices[i]];
    const b = mesh.positions[mesh.indices[i + 1]];
    const c = mesh.positions[mesh.indices[i + 2]];
    const cx = b[1] * c[2] - b[2] * c[1];
    const cy = b[2] * c[0] - b[0] * c[2];
    const cz = b[0] * c[1] - b[1] * c[0];
    volume6 += a[0] * cx + a[1] * cy + a[2] * cz;
  }
  return Math.abs(volume6 / 6);
}

function expectWellFormed(mesh: TriMeshData): void {
  expect(mesh.positions.length).toBeGreaterThan(0);
  expect(mesh.indices.length).toBeGreaterThan(0);
  expect(mesh.indices.length % 3).toBe(0);
  for (const p of mesh.positions) {
    expect(p).toHaveLength(3);
    for (const v of p) expect(Number.isFinite(v)).toBe(true);
  }
  for (const i of mesh.indices) {
    expect(Number.isInteger(i)).toBe(true);
    expect(i).toBeGreaterThanOrEqual(0);
    expect(i).toBeLessThan(mesh.positions.length);
  }
}

function snapshot(mesh: TriMeshData): TriMeshData {
  return JSON.parse(JSON.stringify(mesh)) as TriMeshData;
}

// a = [0,2]^3 (volume 8), b = [1,3]^3 (volume 8).
// Intersection = [1,2]^3 (volume 1), so Union = 15 and Difference (a - b) = 7.
function makePair(): { a: TriMeshData; b: TriMeshData } {
  return {
    a: makeCube("cube-a", [0, 0, 0], [2, 2, 2]),
    b: makeCube("cube-b", [1, 1, 1], [3, 3, 3]),
  };
}

describe("meshCsg with two overlapping cubes", () => {
  it("Union volume is 15", () => {
    const { a, b } = makePair();
    expect(meshVolume(a)).toBeCloseTo(8, 4);
    expect(meshVolume(b)).toBeCloseTo(8, 4);

    const result = meshCsg("Union", a, b);

    expect(result).not.toBe(a);
    expect(result).not.toBe(b);
    expectWellFormed(result);
    expect(meshVolume(result)).toBeCloseTo(8 + 8 - 1, 4);
  });

  it("Difference (a - b) volume is 7", () => {
    const { a, b } = makePair();

    const result = meshCsg("Difference", a, b);

    expect(result).not.toBe(a);
    expect(result).not.toBe(b);
    expectWellFormed(result);
    expect(meshVolume(result)).toBeCloseTo(8 - 1, 4);
  });

  it("Intersection volume is 1", () => {
    const { a, b } = makePair();

    const result = meshCsg("Intersection", a, b);

    expect(result).not.toBe(a);
    expect(result).not.toBe(b);
    expectWellFormed(result);
    expect(meshVolume(result)).toBeCloseTo(1, 4);
  });

  it("leaves both source meshes unchanged", () => {
    const { a, b } = makePair();
    const aBefore = snapshot(a);
    const bBefore = snapshot(b);

    meshCsg("Union", a, b);
    meshCsg("Difference", a, b);
    meshCsg("Intersection", a, b);

    expect(a).toEqual(aBefore);
    expect(b).toEqual(bBefore);
  });
});
