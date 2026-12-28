import { expect, it } from "vitest";
import { pinsCompatibleForWire } from "../../components/BlueprintCanvas";

const vectors = { pinType: "Vec3List", pinId: "points", nodeKind: "list.make_vec3" } as const;
const transformPins = [
  ["transform.rotate_axis", "origin"],
  ["transform.rotate_axis", "axis"],
  ["transform.rotate_z", "center"],
  ["transform.scale", "center"],
  ["transform.scale", "factor"],
  ["transform.scale_xyz", "center"],
] as const;

it.each(transformPins)("accepts the native %s.%s vector list from either drag direction", (nodeKind, pinId) => {
  const target = { pinType: "Vec3", pinId, nodeKind } as const;
  expect(pinsCompatibleForWire(vectors, target)).toBe(true);
  expect(pinsCompatibleForWire(target, vectors)).toBe(true);
});

it("preserves scalar rotation inputs without widening unrelated vector pins", () => {
  const axis = { pinType: "Vec3", pinId: "axis", nodeKind: "transform.rotate_axis" } as const;
  const vector = { pinType: "Vec3", pinId: "vec", nodeKind: "input.vec3" } as const;
  expect(pinsCompatibleForWire(vector, axis)).toBe(true);
  expect(pinsCompatibleForWire(vectors, { ...axis, pinId: "center" })).toBe(false);
  expect(pinsCompatibleForWire(vectors, { ...axis, nodeKind: "transform.mirror", pinId: "normal" })).toBe(false);
});
