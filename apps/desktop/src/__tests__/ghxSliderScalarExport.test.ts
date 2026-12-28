import { describe, expect, it } from "vitest";
import { exportBlueprintToGhx, ghxCurveNotice } from "../core/blueprint/ghExport";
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

  it("reopens signed values as integers through the real Number Slider record", () => {
    const params = { value: int(-6), min: int(-12), max: int(24) };
    const { xml } = exportBlueprintToGhx(slider("int", params));
    expect(xml).toContain("57da07bd-ecab-415d-9d86-af36d7073abc");
    expect(xml).toContain('<item name="Interval" type_name="gh_int32" type_code="3">1</item>');
    expect(xml).toContain('<item name="Value" type_name="gh_double" type_code="6">-6</item>');
    const reopened = parseGhxString(xml).graph.nodes.find(node => node.kind === "input.int_slider");
    expect(reopened?.params).toEqual(params);
    expect(reopened?.label).toBe("Slider");
  });

  it.each([
    ["float", float(7.125), float(0), float(100)],
    ["int", int(7), int(0), int(100)],
  ] as const)("keeps a fresh %s Slider's value and Canvas-default range", (kind, value, min, max) => {
    const { xml } = exportBlueprintToGhx(slider(kind, { value }));
    expect(parseGhxString(xml).graph.nodes.find(node => node.kind === `input.${kind}_slider`)?.params)
      .toEqual({ value, min, max });
  });

  it("keeps the current value after the user narrows the slider limits past it", () => {
    const input = slider("float", { value: float(7.125), min: float(9), max: float(10) });
    const { xml } = exportBlueprintToGhx(input);
    expect(parseGhxString(xml).graph.nodes.find(node => node.kind === "input.float_slider")?.params)
      .toEqual({ value: float(7.125), min: float(7.125), max: float(10) });
    expect(input.nodes[0].params.min).toEqual(float(9));
    expect(ghxCurveNotice(input, false)).toContain("widens slider limits");
  });

  it("uses the one stock Slider InstanceGuid for multiple real output consumers", () => {
    const input = slider("int", { value: int(7) });
    for (const id of ["box-a", "box-b"]) {
      input.nodes.push({ id, kind: "solid.box", params: {}, position: [400, 100] });
      input.wires.push({ id: "to-" + id, from_node: "slider-fixture", from_pin: "value", to_node: id, to_pin: "width" });
    }
    const { xml } = exportBlueprintToGhx(input);
    const gh = parseGhxString(xml).graph;
    const source = gh.nodes.find(node => node.kind === "input.int_slider");
    expect(source).toBeDefined();
    expect(xml).not.toContain('name="param_output"');
    expect(xml.match(new RegExp(`<item name="Source"[^>]*>${source?.id}</item>`, "g"))).toHaveLength(2);
    expect(gh.wires.filter(wire => wire.from_node === source?.id).map(wire => [wire.from_pin, wire.to_pin]))
      .toEqual([["value", "width"], ["value", "width"]]);
  });

  it("retains defaults for absent, invalid, nonnumeric and out-of-range values", () => {
    const badFloat = { value: float(NaN), min: { kind: "String", value: "-7" }, max: float(Infinity) } satisfies Record<string, PinValue>;
    const badInt = { value: int(2.5), min: int(NaN), max: float(23.5) };
    expect(exportBlueprintToGhx(slider("float", badFloat)).xml).toBe(exportBlueprintToGhx(slider("float", {})).xml);
    expect(exportBlueprintToGhx(slider("int", badInt)).xml).toBe(exportBlueprintToGhx(slider("int", {})).xml);
  });

  it("round-trips valid integer values on either side of the int32 range", () => {
    const params = { value: int(2147483648), min: int(-2147483649), max: int(2147483652) };
    const { xml } = exportBlueprintToGhx(slider("int", params));
    expect(parseGhxString(xml).graph.nodes.find(node => node.kind === "input.int_slider")?.params).toEqual(params);
  });

  it("keeps the existing XML for untagged legacy scalar values", () => {
    const bare = { value: 2.375, min: -1, max: 4.75 } as unknown as Record<string, PinValue>;
    const tagged = { value: float(2.375), min: float(-1), max: float(4.75) };
    expect(exportBlueprintToGhx(slider("float", bare)).xml).toBe(exportBlueprintToGhx(slider("float", tagged)).xml);
  });
});
