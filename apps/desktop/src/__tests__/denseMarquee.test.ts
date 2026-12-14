import { expect, it, vi } from "vitest";
import * as THREE from "three";
import { computeMarqueeMeshSelection } from "../viewport/marqueeSelect";

it("rejects dense facade strips on either side of an empty opening with one separating plane per face", () => {
  const camera = new THREE.OrthographicCamera(-10, 10, 10, -10, 1, 20);
  camera.position.z = 10;
  camera.updateMatrixWorld();
  const geo = new THREE.BufferGeometry();
  const positions: number[] = [];
  const indices: number[] = [];
  for (const x of [-6, 5]) {
    for (let row = 0; row < 512; row++) {
      const y = row / 64 - 4;
      const i = positions.length / 3;
      positions.push(x,y,0, x+1,y,0, x+1,y+1/64,0, x,y+1/64,0);
      indices.push(i,i+1,i+2, i,i+2,i+3);
    }
  }
  geo.setAttribute("position", new THREE.Float32BufferAttribute(positions, 3));
  geo.setIndex(indices);
  geo.computeBoundingBox();
  const record = { id: "sides", object: new THREE.Mesh(geo), box: geo.boundingBox! };
  const pick = () => computeMarqueeMeshSelection([record],
    { startX: 55, startY: 45, curX: 45, curY: 55 }, camera,
    { left: 0, top: 0, width: 100, height: 100 }, new Set());
  const distances = vi.spyOn(THREE.Plane.prototype, "distanceToPoint");
  try {
    expect(pick()).toEqual([]);
    // At most two horizontal plane checks on A, then one each on B and C.
    expect(distances.mock.calls.length).toBeLessThanOrEqual(4 * (indices.length / 3) + 12);
  } finally {
    distances.mockRestore();
  }
  record.object.position.x = 5;
  expect(pick()).toEqual(["sides"]);
});
