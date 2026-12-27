import { expect, it } from "vitest";
import { Mesh, MeshStandardMaterial, PlaneGeometry, Vector2 } from "three";
import { fromEdge, projection } from "./placement";
import { Surfaces } from "../render/scene";
import { textures } from "./textures";
import { mapSurface } from "./mapping";

it("uses the picked edge as one repeat, retaining image aspect and signed offsets", () => {
  const placement = fromEdge([-2, 3], [1, 7], 2);
  expect(placement.width).toBe(5);
  expect(placement.height).toBe(2.5);
  const uv = projection({ metres: 1, placement: { ...placement, flipV: true } });
  expect(new Vector2(1, 7).applyMatrix3(uv).distanceTo(new Vector2(1, 0))).toBeLessThan(1e-8);
  expect(new Vector2(-4, 4.5).applyMatrix3(uv).distanceTo(new Vector2(0, -1))).toBeLessThan(1e-8);
  expect(() => fromEdge([1, 2], [1, 2], 1)).toThrow(RangeError);
});

it("projects ten repeats across indexed five metre walls and floors independent of shading normals", () => {
  const scene = new Surfaces();
  for (const axis of ["x", "y", "z"]) {
    const mesh = new Mesh(new PlaneGeometry(5, 5), new MeshStandardMaterial());
    mesh.geometry.attributes.normal.array.fill(0);
    if (axis === "y") mesh.rotateX(Math.PI / 2);
    if (axis === "x") mesh.rotateY(Math.PI / 2);
    mesh.updateMatrixWorld();
    const read = (angle: number) => {
      mapSurface(mesh.material, {
        ...textures[0],
        placement: { width: 0.5, height: 1, angle, origin: [0, 0] },
      });
      return scene.build({ meshes: [], hidden: [], furniture: [mesh] }).tiles;
    };
    const initial = read(0);
    const turned = read(Math.PI / 2);
    expect(initial[0]).toBe(1);
    expect(initial[7]).toBe(1);
    expect(
      Math.max(initial[1], initial[3], initial[5]) - Math.min(initial[1], initial[3], initial[5]),
    ).toBeCloseTo(10);
    for (const i of [1, 3, 5, 8, 10, 12]) {
      expect(turned[i]).toBeCloseTo(2 * initial[i + 1]);
      expect(turned[i + 1]).toBeCloseTo(-initial[i] / 2);
    }
    expect(read(0)).toEqual(initial);
  }
  scene.dispose();
});

it("keeps a rotated tile anchored in metres when asset positions are in millimetres", () => {
  const placement = fromEdge([1, 2], [1, 2.5], 2);
  const uv = projection({ metres: 1, placement, metresPerUnit: 0.001 });
  expect(new Vector2(1000, 2000).applyMatrix3(uv).length()).toBeLessThan(1e-8);
  expect(new Vector2(750, 2500).applyMatrix3(uv).distanceTo(new Vector2(1, 1))).toBeLessThan(1e-8);
});
