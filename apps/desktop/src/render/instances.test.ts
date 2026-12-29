import { expect, it } from "vitest";
import * as T from "three";
import { Surfaces } from "./scene";

it("keeps one UV stream, per-placement bounds and distinct picking owners", () => {
  const geometry = new T.BoxGeometry();
  const material = new T.MeshStandardMaterial({ alphaTest: 0.4 });
  const furniture = Array.from({ length: 110 }, (_, i) => {
    const mesh = new T.Mesh(geometry, material);
    mesh.userData = { tomoAsset: String(i), motionProxy: true, zone: 3 };
    mesh.position.x = i * 2;
    mesh.updateMatrixWorld();
    return mesh;
  });
  const scene = new Surfaces();
  const { data, placements, masked } = scene.build({ furniture, meshes: [], hidden: [] });
  expect(masked).toBe(true);
  expect(data.length).toBe(36 * 12);
  expect([...placements.slice(0, 4)]).toEqual([0, 36, 110, 1]);
  expect(scene.bounds.max.x).toBe(218.5);
  expect(scene.shadowBounds).toHaveLength(110);
  expect(scene.pick(new T.Raycaster(new T.Vector3(218, 0, 4), new T.Vector3(0, 0, -1))))
    .toEqual({ asset: "109", zone: 3 });
  material.opacity = 0.3;
  material.alphaTest = 0;
  const glass = scene.build({ furniture, meshes: [], hidden: [] });
  expect(glass.placements.length).toBe(0);
  expect(glass.solid).toBe(0);
  expect(glass.data.length).toBe(data.length * 110);
  scene.dispose();
});
