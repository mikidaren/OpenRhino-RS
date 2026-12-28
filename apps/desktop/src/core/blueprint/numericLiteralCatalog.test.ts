import { describe, expect, it } from "vitest";
import { buildCatalog } from "./catalog";

describe("Blueprint numeric literal source catalog", () => {
  const catalog = new Map(buildCatalog().map((node) => [node.kind, node]));
  it.each([
    ["input.float_literal", "value", "Value", { kind: "Float", value: 0 }],
    ["input.int_literal", "value", "Value", { kind: "Int", value: 0 }],
    ["input.float_list", "values", "Values", { kind: "FloatList", value: [] }],
  ] as const)("publishes %s as a typed, configured source", (kind, id, name, defaultValue) => {
    expect(catalog.get(kind)).toMatchObject({
      category: "Input",
      is_pure: true,
      inputs: [],
      outputs: [{
        id,
        name,
        direction: "Output",
        pin_type: defaultValue.kind,
        default_value: defaultValue,
      }],
    });
  });
});
