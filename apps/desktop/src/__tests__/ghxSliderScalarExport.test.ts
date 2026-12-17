import { describe, expect, it } from "vitest";
import { exportBlueprintToGhx } from "../core/blueprint/ghExport";
import { parseGhxString } from "../core/blueprint/ghImport";
import type { BlueprintGraph, NodeInstance, PinValue } from "../types/blueprint";

const float = (value: number): PinValue => ({ kind: "Float", value });
const int = (value: number): PinValue => ({ kind: "Int", value });

function slider(kind: "float" | "int", params: Record<string, PinValue>): BlueprintGraph {
  const node: NodeInstance = {
    id: "slider-fixture", kind: `input.${kind}_slider`, position: [0, 0], params,
  };
  return { name: "GHX Slider Fixture", version: "1.0", description: "", nodes: [node], wires: [] };
}

describe("GHX Number Slider scalar values", () => {
  it("writes all three finite float values and reimports the same values", () => {
    const params = { value: float(7.125), min: float(-2.5), max: float(14.75) };
    const { xml } = exportBlueprintToGhx(slider("float", params));
    expect(xml).toContain('<item name="Value" type_name="gh_double" type_code="6">7.125</item>');
    expect(xml).toContain('<item name="Min" type_name="gh_double" type_code="6">-2.5</item>');
    expect(xml).toContain('<item name="Max" type_name="gh_double" type_code="6">14.75</item>');
    expect(parseGhxString(xml).graph.nodes.find((node) => node.kind === "input.float_slider")?.params).toEqual(params);
  });

  it("keeps reading Float Slider archives written with the old type code", () => {
    const params = { value: float(7.125), min: float(-2.5), max: float(14.75) };
    const currentXml = exportBlueprintToGhx(slider("float", params)).xml;
    const legacyXml = currentXml.replace(/type_name="gh_double" type_code="6"/g, 'type_name="gh_double" type_code="15"');
    expect(legacyXml).not.toBe(currentXml);
    const replay = parseGhxString(legacyXml).graph.nodes.find((node) => node.kind === "input.float_slider");
    expect(replay?.params).toEqual(params);
  });

  it("writes signed integer values without changing existing GHX field types", () => {
    const { xml } = exportBlueprintToGhx(slider("int", { value: int(-6), min: int(-12), max: int(24) }));
    expect(xml).toContain('<item name="Value" type_name="gh_int32" type_code="3">-6</item>');
    expect(xml).toContain('<item name="Min" type_name="gh_int32" type_code="3">-12</item>');
    expect(xml).toContain('<item name="Max" type_name="gh_int32" type_code="3">24</item>');
  });

  it("retains defaults for absent, invalid, nonnumeric and out-of-range values", () => {
    const badFloat = { value: float(NaN), min: { kind: "String", value: "-7" }, max: float(Infinity) } satisfies Record<string, PinValue>;
    const badInt = { value: int(2.5), min: int(-2147483649), max: float(23.5) };
    expect(exportBlueprintToGhx(slider("float", badFloat)).xml).toBe(exportBlueprintToGhx(slider("float", {})).xml);
    expect(exportBlueprintToGhx(slider("int", badInt)).xml).toBe(exportBlueprintToGhx(slider("int", {})).xml);
    const signedLimits = exportBlueprintToGhx(slider("int", { value: int(0), min: int(-2147483648), max: int(2147483647) })).xml;
    expect(signedLimits).toContain('<item name="Min" type_name="gh_int32" type_code="3">-2147483648</item>');
    expect(signedLimits).toContain('<item name="Max" type_name="gh_int32" type_code="3">2147483647</item>');
  });

  it("keeps the existing XML for untagged legacy scalar values", () => {
    const bare = { value: 2.375, min: -1, max: 4.75 } as unknown as Record<string, PinValue>;
    const tagged = { value: float(2.375), min: float(-1), max: float(4.75) };
    expect(exportBlueprintToGhx(slider("float", bare)).xml).toBe(exportBlueprintToGhx(slider("float", tagged)).xml);
  });
});
