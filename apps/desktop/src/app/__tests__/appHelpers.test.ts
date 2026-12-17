import { describe, expect, it, vi } from "vitest";
import {
  boundsOfPoints,
  cplaneForReference,
  isFiniteVec3,
  isNamedViewBookmark,
  makeCachedLoader,
  mergeMeshList,
  meshIsClosed,
  meshSignature,
} from "../appHelpers";
import type { TriMeshData } from "../../types/blueprint";
import type { ReferenceImage } from "../../core/referenceImage";

function makeTriMesh(overrides: Partial<TriMeshData> = {}): TriMeshData {
  return {
    id: "m1",
    name: "mesh",
    layer: "Default",
    color: [0.5, 0.6, 0.7],
    positions: [
      [0, 0, 0],
      [1, 0, 0],
      [0, 1, 0],
    ],
    normals: [
      [0, 0, 1],
      [0, 0, 1],
      [0, 0, 1],
    ],
    indices: [0, 1, 2],
    edges: [],
    ...overrides,
  };
}

describe("appHelpers", () => {
  it("meshIsClosed returns true for a closed tetrahedron and false for open or empty meshes", () => {
    const tet = makeTriMesh({
      positions: [
        [0, 0, 0],
        [1, 0, 0],
        [0, 1, 0],
        [0, 0, 1],
      ],
      normals: [
        [0, 0, -1],
        [1, 0, 0],
        [0, 1, 0],
        [0, 0, 1],
      ],
      indices: [0, 2, 1, 0, 1, 3, 1, 2, 3, 2, 0, 3],
    });
    expect(meshIsClosed(tet)).toBe(true);
    expect(meshIsClosed(makeTriMesh())).toBe(false);
    expect(meshIsClosed(makeTriMesh({ positions: [], normals: [], indices: [] }))).toBe(false);
  });

  it("meshSignature produces deterministic fixed-precision fingerprints", () => {
    const m = makeTriMesh({ positions: [[1, 2.5, 3.1256]], indices: [0, 1, 2] });
    expect(meshSignature(m)).toBe("1.000,2.500,3.126|3");
  });

  it("boundsOfPoints returns null for empty input and exact min/max otherwise", () => {
    expect(boundsOfPoints([])).toBeNull();
    expect(
      boundsOfPoints([
        [1, -2, 3],
        [-4, 5, 0],
      ]),
    ).toEqual({
      min: [-4, -2, 0],
      max: [1, 5, 3],
    });
  });

  it("mergeMeshList returns null for empty input and offsets indices across meshes", () => {
    expect(mergeMeshList([], "empty")).toBeNull();
    const a = makeTriMesh({ id: "a" });
    const b = makeTriMesh({
      id: "b",
      positions: [
        [2, 0, 0],
        [3, 0, 0],
        [2, 1, 0],
      ],
    });
    const merged = mergeMeshList([a, b], "Combined");
    expect(merged).not.toBeNull();
    expect(merged?.name).toBe("Combined");
    expect(merged?.positions).toHaveLength(6);
    expect(merged?.indices).toEqual([0, 1, 2, 3, 4, 5]);
  });

  it("isFiniteVec3 validates 3-element finite numeric tuples", () => {
    expect(isFiniteVec3([0, -1.5, 2])).toBe(true);
    expect(isFiniteVec3([0, Number.NaN, 2])).toBe(false);
    expect(isFiniteVec3([0, 1])).toBe(false);
  });

  it("isNamedViewBookmark validates persisted bookmark payloads", () => {
    expect(
      isNamedViewBookmark({
        id: "nv-1",
        name: "Front",
        position: [0, -10, 0],
        target: [0, 0, 0],
        createdAt: 123456,
      }),
    ).toBe(true);
    expect(
      isNamedViewBookmark({
        id: "",
        name: "Bad",
        position: [0, 0, 0],
        target: [0, 0, 0],
        createdAt: 1,
      }),
    ).toBe(false);
  });

  it("makeCachedLoader invokes factory only once across repeated calls", async () => {
    const factory = vi.fn(async () => ({ ok: 42 }));
    const load = makeCachedLoader(factory);
    const [first, second] = await Promise.all([load(), load()]);
    expect(first).toBe(second);
    expect(factory).toHaveBeenCalledTimes(1);
  });

  it("cplaneForReference maps top, front, and right reference planes", () => {
    const baseImg: ReferenceImage = {
      id: "ref-1",
      name: "plan",
      plane: "top",
      origin: { x: 2, y: 3, z: 4 },
      width: 10,
      height: 10,
      opacity: 0.5,
      visible: true,
      dataUrl: "",
      mimeType: "image/png",
      pixelWidth: 100,
      pixelHeight: 100,
    };
    expect(cplaneForReference({ ...baseImg, plane: "top" }).origin).toEqual([0, 0, 4]);
    expect(cplaneForReference({ ...baseImg, plane: "front" }).origin).toEqual([0, 3, 0]);
    expect(cplaneForReference({ ...baseImg, plane: "right" }).origin).toEqual([2, 0, 0]);
  });
});
