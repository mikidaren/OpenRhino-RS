import { expect, it } from "vitest";
import { pinsCompatibleForWire } from "../../components/BlueprintCanvas";

const offsets = { pinType: "Vec3List", pinId: "points", nodeKind: "list.make_vec3" } as const;
const move = { pinType: "Vec3", pinId: "offset", nodeKind: "transform.move" } as const;

it("accepts a declared offset list from either pointer direction, retaining scalar Move", () => {
  expect(pinsCompatibleForWire(offsets, move)).toBe(true);
  expect(pinsCompatibleForWire(move, offsets)).toBe(true);
  expect(pinsCompatibleForWire({ ...offsets, pinType: "Vec3", pinId: "vec", nodeKind: "math.make_vec3" }, move)).toBe(true);
});

it("does not reinterpret independent vector or geometry inputs as an offset list", () => {
  expect(pinsCompatibleForWire(offsets, { ...move, pinId: "axis", nodeKind: "transform.rotate_axis" })).toBe(false);
  expect(pinsCompatibleForWire(offsets, { ...move, pinType: "Geometry", pinId: "geometry" })).toBe(false);
  expect(pinsCompatibleForWire({ ...offsets, pinType: "FloatList" }, move)).toBe(false);
});
