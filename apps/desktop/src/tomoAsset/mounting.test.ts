import { expect, it } from "vitest";
import { Quaternion, Ray, Vector3 } from "three";
import { WORLD_FRONT_CPLANE, WORLD_TOP_CPLANE } from "../viewport/cplane";
import { placement } from "./mounting";

const up = new Vector3(0, 0, 1);
const down = new Ray(new Vector3(3, 2, 10), up.clone().negate());
const normal = new Vector3(-1, 0, 2).normalize();
const slope = () => ({ point: new Vector3(3, 2, 4), normal });
const axis = (plane: number[]) => up.clone().applyQuaternion(new Quaternion().fromArray(plane));

it("plants upright and mounts flush at the same point on a slope", () => {
  const tree = placement("upright", down, WORLD_TOP_CPLANE, slope)!;
  const light = placement("surface", down, WORLD_TOP_CPLANE, slope)!;
  expect(tree.point).toEqual([3, 2, 4]);
  expect(light.point).toEqual(tree.point);
  expect(axis(tree.plane)).toEqual(up);
  expect(axis(light.plane).distanceTo(normal)).toBeLessThan(1e-6);
  expect(placement("surface", down, WORLD_TOP_CPLANE, () => undefined)).toBeUndefined();
});

it("faces the viewer on reversed wall triangles and retains the front workplane", () => {
  const ray = new Ray(new Vector3(1, -8, 3), new Vector3(0, 1, 0));
  const wall = () => ({ point: new Vector3(1, 2, 3), normal: ray.direction });
  const lamp = placement("surface", ray, WORLD_FRONT_CPLANE, wall)!;
  const work = placement("workplane", ray, WORLD_FRONT_CPLANE, wall)!;
  expect(lamp.point).toEqual([1, 2, 3]);
  expect(work.point).toEqual([1, 0, 3]);
  expect(axis(lamp.plane).y).toBeCloseTo(-1);
  expect(axis(work.plane).y).toBeCloseTo(-1);
});
