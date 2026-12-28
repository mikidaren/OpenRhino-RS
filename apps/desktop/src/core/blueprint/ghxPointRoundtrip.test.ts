import { describe, expect, it } from "vitest";
import type { BlueprintGraph, NodeInstance, PinValue, Wire } from "../../types/blueprint";
import stockFixture from "./fixtures/stock-number-parameter.gh.json";
import { exportBlueprintToGhx, ghxCurveNotice } from "./ghExport";
import { parseGhBytesSync, parseGhxString } from "./ghImport";

const POINT = "3581f42a-9592-4549-bd6b-1c0fc39d067b";
const UNITS = [
  ["x", "Unit X", "79f9fbb3-8f1d-4d9a-88a9-f7961b1012cd", -7.25],
  ["y", "Unit Y", "d3d195ea-2d59-4ffa-90b1-8b7ff3369f69", 0],
  ["z", "Unit Z", "9103c240-a6a9-4223-9b42-dbd19bf38e2b", -0],
] as const;
const fv = (value: number): PinValue => ({ kind: "Float", value });
const axis = (params: NodeInstance["params"], label?: string): NodeInstance =>
  ({ id: "point", kind: "math.make_vec3", position: [280, 120], params, label });
const number = (id: string, values: number[]): NodeInstance =>
  ({ id, kind: "input.float_list", position: [30, 120], params: { values: { kind: "FloatList", value: values } } });
const sphere = (id: string): NodeInstance =>
  ({ id, kind: "solid.sphere", position: [580, 120], params: { radius: fv(0.25) } });
const wire = (from: string, source: string, to: string, target: string): Wire =>
  ({ id: `${from}/${source}/${to}/${target}`, from_node: from, from_pin: source, to_node: to, to_pin: target });
const graph = (nodes: NodeInstance[], wires: Wire[] = []): BlueprintGraph =>
  ({ version: "1", name: "Stock vector serialization", description: "", nodes, wires });
const pointOf = (g: BlueprintGraph) => g.nodes.find(n => n.kind === "math.make_vec3");

describe("GHX Construct Point and Unit vectors", () => {
  it.each(UNITS)("writes authentic stock Unit %s ports and round-trips its exact Factor", (pin, name, guid, value) => {
    const { xml } = exportBlueprintToGhx(graph([axis({ [pin]: fv(value) }, name)]));
    expect(xml).toContain(guid);
    expect(xml).toMatch(/param_input" index="0"[^]*?>Factor<[^]*?>F</);
    expect(xml).toMatch(/param_output" index="0"[^]*?>Unit vector<[^]*?>V</);
    const reopened = pointOf(parseGhxString(xml).graph);
    expect(reopened?.label).toBe(name);
    expect(reopened?.params).toEqual({ [pin]: fv(value) });
  });

  it("keeps a generic point when a second axis has any authored state, even signed zero", () => {
    const params = { x: fv(-2.5), y: fv(-0), z: fv(0) };
    const { xml } = exportBlueprintToGhx(graph([axis(params, "Unit X")]));
    expect(xml).toContain(POINT);
    expect(xml).not.toContain(UNITS[0][2]);
    expect(xml).toMatch(/param_input" index="0"[^]*?>X coordinate<[^]*?param_input" index="1"[^]*?>Y coordinate<[^]*?param_input" index="2"[^]*?>Z coordinate</);
    expect(pointOf(parseGhxString(xml).graph)?.params).toEqual(params);
  });

  it("keeps a missing Factor at the TOMO3D zero instead of silently using the stock default unit length", () => {
    const { xml } = exportBlueprintToGhx(graph([axis({}, "Unit Y")]));
    expect(xml).toContain(UNITS[1][2]);
    expect(pointOf(parseGhxString(xml).graph)?.params.y).toEqual(fv(0));
  });

  it("uses the generic Point for a wire on another axis and preserves ordered live Number Lists", () => {
    const input = graph(
      [number("first", [-2, 0, 4]), number("second", [5, -1]), axis({ z: fv(-3.75) }, "Unit X"), sphere("a"), sphere("b")],
      [wire("second", "values", "point", "x"), wire("first", "values", "point", "x"),
        wire("first", "values", "point", "y"), wire("point", "vec", "a", "center"), wire("point", "vec", "b", "center")],
    );
    const { xml } = exportBlueprintToGhx(input);
    expect(xml).toContain(POINT);
    expect(xml).not.toContain(UNITS[0][2]);
    const output = xml.match(/param_output" index="0"><items count="4"><item name="InstanceGuid"[^>]*>([0-9a-f-]+)<\/item>[^]*?>Point</)?.[1];
    expect(output).toBeDefined();
    expect(xml.match(new RegExp(`<item name="Source"(?: index="\\d+")?[^>]*>${output}</item>`, "g"))).toHaveLength(2);
    const reopened = parseGhxString(xml).graph;
    const points = pointOf(reopened)!;
    const inputs = reopened.wires.filter(w => w.to_node === points.id);
    const sourceValues = (pin: string) => inputs.filter(w => w.to_pin === pin)
      .map(w => reopened.nodes.find(n => n.id === w.from_node)?.params.values);
    expect(sourceValues("x")).toEqual([{ kind: "FloatList", value: [5, -1] }, { kind: "FloatList", value: [-2, 0, 4] }]);
    expect(sourceValues("y")).toEqual([{ kind: "FloatList", value: [-2, 0, 4] }]);
    expect(points.params.z).toEqual(fv(-3.75));
    expect(reopened.wires.filter(w => w.from_node === points.id).map(w => [w.from_pin, w.to_pin]))
      .toEqual([["vec", "center"], ["vec", "center"]]);
  });

  it("retains an ordered live Unit Y Factor list with negative and signed-zero elements", () => {
    const { xml } = exportBlueprintToGhx(graph(
      [number("factors", [-4, -0, 3]), axis({ y: fv(1) }, "Unit Y"), sphere("sphere")],
      [wire("factors", "values", "point", "y"), wire("point", "vec", "sphere", "center")],
    ));
    expect(xml).toContain(UNITS[1][2]);
    const reopened = parseGhxString(xml).graph;
    const unit = pointOf(reopened)!;
    const factors = reopened.nodes.find(n => n.kind === "input.float_list");
    expect(factors?.params.values).toEqual({ kind: "FloatList", value: [-4, -0, 3] });
    expect(reopened.wires).toContainEqual(expect.objectContaining({
      from_node: factors?.id, from_pin: "values", to_node: unit.id, to_pin: "y",
    }));
  });

  it("preserves the real stock archive's live Unit Z Number and its signed Factor", () => {
    const original = parseGhBytesSync(Uint8Array.from(atob(stockFixture.base64), c => c.charCodeAt(0))).graph;
    const unit = original.nodes.find(n => n.kind === "math.make_vec3" && n.label === "Unit Z")!;
    const originalWire = original.wires.find(w => w.to_node === unit.id && w.to_pin === "z")!;
    const source = original.nodes.find(n => n.id === originalWire.from_node)!;
    const input = graph([source, unit, sphere("sink")], [originalWire, wire(unit.id, "vec", "sink", "center")]);
    const { xml } = exportBlueprintToGhx(input);
    expect(xml).toContain(UNITS[2][2]);
    const parsed = parseGhxString(xml);
    const reopened = pointOf(parsed.graph)!;
    const factor = parsed.graph.nodes.find(n => n.kind === "input.float_literal");
    expect(factor?.params.value).toEqual(fv(-7.25));
    expect(parsed.graph.wires).toEqual(expect.arrayContaining([
      expect.objectContaining({ from_node: factor?.id, from_pin: "value", to_node: reopened.id, to_pin: "z" }),
      expect.objectContaining({ from_node: reopened.id, from_pin: "vec", to_pin: "center" }),
    ]));
  });

  it("does not masquerade as a normal point when an active embedded list or archived unsupported Factor cannot reopen", () => {
    const unsupported: NodeInstance["params"][] = [
      { y: { kind: "FloatList", value: [-3, 0] } },
      { gh_factor_persistent: { kind: "String", value: "preserved GH archive data" } },
    ];
    for (const params of unsupported) {
      const original = axis(structuredClone(params), "Unit Y");
      const before = structuredClone(original);
      const input = graph([original, sphere("sink")], [wire("point", "vec", "sink", "center")]);
      const result = exportBlueprintToGhx(input);
      const parsed = parseGhxString(result.xml);
      expect(result.mappedCount).toBe(1);
      expect(pointOf(parsed.graph)).toBeUndefined();
      const unknown = parsed.graph.nodes.find(n => n.kind === "gh.unmapped");
      const sink = parsed.graph.nodes.find(n => n.kind === "solid.sphere");
      expect(unknown).toBeDefined();
      expect(sink).toBeDefined();
      expect(parsed.graph.wires).toContainEqual(expect.objectContaining({
        from_node: unknown?.id, to_node: sink?.id, to_pin: "center",
      }));
      expect(original).toEqual(before);
      expect(ghxCurveNotice(input, false)).toContain("does not preserve embedded coordinate lists or original unresolved factor data");
    }
  });

  it("still exports the valid live Factor when original unsupported Factor data was inactive", () => {
    const original = axis({ gh_factor_persistent: { kind: "String", value: "untouched inactive archive" } }, "Unit Y");
    const input = graph([number("live", [-2, 0, 4]), original],
      [wire("live", "values", "point", "y")]);
    const result = exportBlueprintToGhx(input);
    expect(result.mappedCount).toBe(2);
    expect(result.xml).toContain(UNITS[1][2]);
    const parsed = parseGhxString(result.xml);
    expect(pointOf(parsed.graph)?.label).toBe("Unit Y");
    expect(parsed.graph.wires).toContainEqual(expect.objectContaining({
      from_pin: "values", to_node: pointOf(parsed.graph)?.id, to_pin: "y",
    }));
    expect(original.params.gh_factor_persistent).toEqual({ kind: "String", value: "untouched inactive archive" });
  });

  it("makes no external compatibility claim and retains the full .orbp recommendation", () => {
    const notice = ghxCurveNotice(graph([axis({ x: fv(2) })]), false);
    expect(notice).toContain("has not been verified");
    expect(notice).toContain(".orbp");
  });
});
