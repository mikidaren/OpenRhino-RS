import { describe, expect, it } from "vitest";
import * as THREE from "three";
import { objectFrame, snapGumballAngle } from "../viewport/gumballFrame";

const DEG = Math.PI / 180;

function expectBasis(
  q: THREE.Quaternion,
  x: readonly [number, number, number],
  y: readonly [number, number, number],
  z: readonly [number, number, number],
): void {
  const cases: Array<[THREE.Vector3, readonly [number, number, number]]> = [
    [new THREE.Vector3(1, 0, 0), x],
    [new THREE.Vector3(0, 1, 0), y],
    [new THREE.Vector3(0, 0, 1), z],
  ];
  for (const [v, e] of cases) {
    const a = v.applyQuaternion(q);
    expect(a.x).toBeCloseTo(e[0], 12);
    expect(a.y).toBeCloseTo(e[1], 12);
    expect(a.z).toBeCloseTo(e[2], 12);
  }
}

// Indexed storage is shuffled: index [1,2,0] selects A=(0,0,0), B=(1,0,0), C=(0,0,1).
// Local X = B-A, local face normal = (B-A)x(C-A) = (0,-1,0).
function triangleMesh(rotationZ = 0): THREE.Mesh {
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute(
    "position",
    new THREE.Float32BufferAttribute([0, 0, 1, 0, 0, 0, 1, 0, 0], 3),
  );
  geometry.setIndex([1, 2, 0]);
  const mesh = new THREE.Mesh(geometry);
  mesh.position.set(10, 20, 30);
  mesh.rotation.z = rotationZ;
  mesh.updateMatrixWorld(true);
  return mesh;
}

describe("objectFrame", () => {
  it("maps A->B to world X and the face normal to world Z for a rotated triangle", () => {
    // Rz(+90deg): local X -> +Y, local normal (0,-1,0) -> +X, Y = Z x X -> +Z.
    expectBasis(objectFrame(triangleMesh(Math.PI / 2)), [0, 1, 0], [0, 0, 1], [1, 0, 0]);
  });

  it("uses identity for a downward horizontal triangle in XY", () => {
    // CAD is Z-up: the -Z face normal flips to +Z, giving X=(1,0,0), Y=(0,1,0).
    const geometry = new THREE.BufferGeometry();
    geometry.setAttribute(
      "position",
      new THREE.Float32BufferAttribute([0, 0, 0, 1, 0, 0, 0, -1, 0], 3),
    );
    const mesh = new THREE.Mesh(geometry);
    mesh.updateMatrixWorld(true);
    expectBasis(objectFrame(mesh), [1, 0, 0], [0, 1, 0], [0, 0, 1]);
  });

  it("uses the first nonzero curve segment as X, with world up projected perpendicular to X", () => {
    const geometry = new THREE.BufferGeometry();
    // First segment is +Y; the third point turns upwards, but a Line is a curve, not a triangle.
    geometry.setAttribute(
      "position",
      new THREE.Float32BufferAttribute([0, 0, 0, 0, 2, 0, 1, 2, 3], 3),
    );
    const line = new THREE.Line(geometry);
    line.position.set(5, -2, 7);
    line.updateMatrixWorld(true);
    // CAD Z-up: X=(0,1,0); world up (0,0,1) is perpendicular to X, so Z=(0,0,1), Y=ZxX=(-1,0,0).
    expectBasis(objectFrame(line), [0, 1, 0], [-1, 0, 0], [0, 0, 1]);
  });

  it("falls back to identity for degenerate geometry", () => {
    const geometry = new THREE.BufferGeometry();
    geometry.setAttribute(
      "position",
      new THREE.Float32BufferAttribute([2, 3, 4, 2, 3, 4, 2, 3, 4], 3),
    );
    geometry.setIndex([0, 1, 2]);
    const mesh = new THREE.Mesh(geometry);
    mesh.position.set(-4, 5, 6);
    mesh.rotation.set(0.3, 0.7, 1.1);
    mesh.updateMatrixWorld(true);

    const q = objectFrame(mesh);
    expect(q.x).toBeCloseTo(0, 12);
    expect(q.y).toBeCloseTo(0, 12);
    expect(q.z).toBeCloseTo(0, 12);
    expect(Math.abs(q.w)).toBeCloseTo(1, 12);
    const bare = objectFrame(new THREE.Object3D());
    expect([bare.x, bare.y, bare.z, Math.abs(bare.w)]).toEqual([0, 0, 0, 1]);
  });

  it("is deterministic and does not mutate geometry or transform", () => {
    const mesh = triangleMesh(Math.PI / 3);
    const positionBefore = Array.from(
      (mesh.geometry.getAttribute("position") as THREE.BufferAttribute).array,
    );
    const indexBefore = Array.from(mesh.geometry.getIndex()!.array);
    const matrixBefore = Array.from(mesh.matrixWorld.elements);
    const transformBefore = mesh.position.clone();
    const rotationBefore = mesh.rotation.clone();

    const q1 = objectFrame(mesh);
    const q2 = objectFrame(mesh);

    expect([q2.x, q2.y, q2.z, q2.w]).toEqual([q1.x, q1.y, q1.z, q1.w]);
    expect(
      Array.from((mesh.geometry.getAttribute("position") as THREE.BufferAttribute).array),
    ).toEqual(positionBefore);
    expect(Array.from(mesh.geometry.getIndex()!.array)).toEqual(indexBefore);
    expect(Array.from(mesh.matrixWorld.elements)).toEqual(matrixBefore);
    expect(mesh.position.equals(transformBefore)).toBe(true);
    expect(mesh.rotation.equals(rotationBefore)).toBe(true);
  });
});

describe("snapGumballAngle", () => {
  it("snaps within 3 degrees of a multiple of 45 degrees", () => {
    expect(snapGumballAngle(43 * DEG)).toBeCloseTo(45 * DEG, 12);
    expect(snapGumballAngle(46 * DEG)).toBeCloseTo(45 * DEG, 12);
    expect(snapGumballAngle(89 * DEG)).toBeCloseTo(90 * DEG, 12);
    expect(snapGumballAngle(-91 * DEG)).toBeCloseTo(-90 * DEG, 12);
  });

  it("includes both exact 3° boundaries without widening the usable snap window", () => {
    for (let center = -360; center <= 360; center += 45) {
      for (const side of [-1, 1]) {
        expect(snapGumballAngle((center + side * 3) * DEG)).toBeCloseTo(center * DEG, 12);
        const outside = (center + side * 3.000001) * DEG;
        expect(snapGumballAngle(outside)).toBe(outside);
      }
    }
  });

  it("leaves angles outside the snap tolerance unchanged", () => {
    expect(snapGumballAngle(36 * DEG)).toBe(36 * DEG);
  });
});
