import { afterEach, describe, expect, it, vi } from "vitest";
import * as THREE from "three";
import {
  applyGumballDeltaToOriginals,
  buildGumballSnapshot,
  buildGumballTransformDelta,
} from "../viewport/gumball";
import { transformMeshLocal } from "../core/geometry/localOps";
import type { GumballTransformDelta, TriMeshData } from "../types/blueprint";

function triangleMesh(second: THREE.Vector3): TriMeshData {
  return {
    id: "tri",
    name: "tri",
    layer: "Default",
    color: [1, 1, 1],
    positions: [
      [1, 0, 0],
      [second.x, second.y, second.z],
      [0, 0, 3],
    ],
    normals: [],
    indices: [0, 1, 2],
    edges: [],
  };
}

function expectVec(actual: THREE.Vector3, expected: THREE.Vector3): void {
  expect(actual.x).toBeCloseTo(expected.x, 9);
  expect(actual.y).toBeCloseTo(expected.y, 9);
  expect(actual.z).toBeCloseTo(expected.z, 9);
}

describe("TOMO3D gumball commit", () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("matches matrixWorld * inverse(startMatrix) on a triangle mesh", () => {
    const pivot = new THREE.Object3D();
    pivot.position.set(3, -2, 1);
    pivot.rotation.z = Math.PI / 4;

    const snap = buildGumballSnapshot({ mode: "scale", pivot, pickedMeshes: [], pickedCurves: [] });

    // Double the pivot's local X scale after the snapshot.
    pivot.scale.x *= 2;
    pivot.updateMatrixWorld(true);

    const built = buildGumballTransformDelta(snap, pivot, false);
    expect(built).not.toBeNull();
    const delta: GumballTransformDelta = built!;
    expect(delta.scaleMatrix).toBeDefined();

    const expected = pivot.matrixWorld.clone().multiply(snap.startMatrix.clone().invert());
    const localY = new THREE.Vector3(0, 1, 0).applyQuaternion(snap.startQuat);
    const mesh = triangleMesh(snap.startPos.clone().addScaledVector(localY, 2));
    const sourcePositions = mesh.positions.map((p) => [...p] as [number, number, number]);
    const sourceIndices = [...mesh.indices];

    const transformed = transformMeshLocal(mesh, delta);

    const first = transformed.positions[0]!;
    expectVec(
      new THREE.Vector3(first[0], first[1], first[2]),
      new THREE.Vector3(1, 0, 0).applyMatrix4(expected),
    );

    // Vertex 1 is on the pivot's local Y; scaling local X leaves it there.
    const second = transformed.positions[1]!;
    const secondLocal = new THREE.Vector3(second[0], second[1], second[2])
      .sub(snap.startPos)
      .applyQuaternion(snap.startQuat.clone().invert());
    expect(secondLocal.x).toBeCloseTo(0, 9);
    expect(secondLocal.z).toBeCloseTo(0, 9);
    expect(secondLocal.y).toBeCloseTo(2, 9);

    expect(mesh.positions).toEqual(sourcePositions);
    expect(mesh.indices).toEqual(sourceIndices);
    expect(transformed).not.toBe(mesh);
  });

  it("allocates no per-object Matrix4 in the live preview", () => {
    const pivot = new THREE.Object3D();
    pivot.position.set(1, 2, 3);
    const pickedMeshes = Array.from({ length: 100 }, (_, i) => {
      const object = new THREE.Object3D();
      object.position.set(i, 0, 0);
      return { id: `mesh-${i}`, object };
    });
    const snap = buildGumballSnapshot({ mode: "translate", pivot, pickedMeshes, pickedCurves: [] });

    pivot.position.x += 5;
    pivot.rotation.y = 0.3;
    pivot.updateMatrixWorld(true);
    const before = pickedMeshes[0]!.object.position.clone();

    const cloneSpy = vi.spyOn(THREE.Matrix4.prototype, "clone");
    try {
      applyGumballDeltaToOriginals(pivot, snap);
      expect(cloneSpy.mock.calls.length).toBeLessThan(5);
    } finally {
      cloneSpy.mockRestore();
    }

    expect(pickedMeshes[0]!.object.position.equals(before)).toBe(false);
  });
});

it("moves sibling mesh edges once without duplicating anchored children or commit IDs", () => {
  const model = new THREE.Group(), pivot = new THREE.Object3D();
  const pickedMeshes = ["ordinary", "anchored"].map(id => {
    const object = new THREE.Mesh(), displayEdge = new THREE.LineSegments();
    model.add(object);
    (id === "ordinary" ? model : object).add(displayEdge);
    return { id, object, displayEdge };
  });
  const snap = buildGumballSnapshot({ mode: "translate", pivot, pickedMeshes, pickedCurves: [] });
  expect(snap.selectedIds).toEqual(["ordinary", "anchored"]);
  pivot.position.x = 3;
  applyGumballDeltaToOriginals(pivot, snap);
  model.updateMatrixWorld(true);
  for (const {object, displayEdge} of pickedMeshes) {
    expect(object.matrixWorld.elements[12]).toBe(3);
    expect(displayEdge.matrixWorld.elements).toEqual(object.matrixWorld.elements);
  }
});
