import { expect, it } from "vitest";
import { pinsCompatibleForWire } from "../../components/BlueprintCanvas";

const factor = { pinType: "Vec3", pinId: "factor", nodeKind: "transform.scale" } as const;
const numbers = [
  { pinType: "Float", pinId: "value", nodeKind: "input.float_slider" },
  { pinType: "Int", pinId: "value", nodeKind: "input.int_slider" },
  { pinType: "FloatList", pinId: "values", nodeKind: "input.float_list" },
] as const;

it.each(numbers)("allows native uniform Scale input from $pinType in either drag direction", source => {
  expect(pinsCompatibleForWire(source, factor)).toBe(true);
  expect(pinsCompatibleForWire(factor, source)).toBe(true);
});

it("preserves existing vector factors without making other vector pins numeric", () => {
  const vec = { pinType: "Vec3", pinId: "vec", nodeKind: "input.vec3" } as const;
  expect(pinsCompatibleForWire(vec, factor)).toBe(true);
  for (const source of numbers) {
    expect(pinsCompatibleForWire(source, { ...factor, pinId: "center" })).toBe(false);
    expect(pinsCompatibleForWire(source, { ...factor, nodeKind: "transform.move", pinId: "offset" })).toBe(false);
  }
});
