import { describe, expect, it } from "vitest";
import type { BlueprintGraph, NodeInstance, PinValue, Wire } from "../../types/blueprint";
import { exportBlueprintToGhx, ghxCurveNotice } from "./ghExport";
import { parseGhxString } from "./ghImport";

const POINT = "fbac3e32-f100-4292-8692-77240a42fd1a";
const CONSTRUCT_POINT = "3581f42a-9592-4549-bd6b-1c0fc39d067b";
const float = (value: number): PinValue => ({ kind: "Float", value });
const node = (id: string, kind: string, params: NodeInstance["params"] = {}, label?: string): NodeInstance =>
  ({ id, kind, position: [20, 90], params, label });
const wire = (from: string, out: string, to: string, input: string): Wire =>
  ({ id: `${from}/${out}/${to}/${input}`, from_node: from, from_pin: out, to_node: to, to_pin: input });
const graph = (nodes: NodeInstance[], wires: Wire[] = []): BlueprintGraph =>
  ({ version: "1", name: "Point input precision", description: "", nodes, wires });
const get = (input: BlueprintGraph, kind: string) => input.nodes.find(n => n.kind === kind)!;

describe("GHX Vec3 Input", () => {
  it("reopens exact 3D coordinates and signed zero from the authentic standalone Point parameter", () => {
    const params = { x: float(-17.125), y: float(-0), z: float(6.0238) };
    const input = graph([node("pt", "input.vec3", params, "Unit X")]);
    const { xml } = exportBlueprintToGhx(input);
    expect(xml).toContain(POINT);
    expect(xml).not.toContain(CONSTRUCT_POINT);
    expect(xml).not.toContain('name="param_output"');
    expect(xml).toContain('name="Coordinate" type_name="gh_point3d" type_code="51"><X>-17.125</X><Y>-0</Y><Z>6.0238</Z>');
    expect(get(parseGhxString(xml).graph, "input.vec3").params).toEqual(params);
    expect(ghxCurveNotice(input, false)).toContain(".orbp");
  });

  it("uses a single Point instance as the real source of each outgoing wire", () => {
    const input = graph([node("pt", "input.vec3", { z: float(-18.125) }), node("l", "curve.line"), node("c", "curve.circle")],
      [wire("pt", "vec", "l", "end"), wire("pt", "vec", "c", "center")]);
    const { xml } = exportBlueprintToGhx(input);
    const instance = xml.match(new RegExp(`>${POINT}</item>[^]*?name="InstanceGuid"[^>]*>([0-9a-f-]+)</item>`))?.[1];
    expect(instance).toBeDefined();
    expect(xml.match(new RegExp(`<item name="Source" index="0"[^>]*>${instance}</item>`, "g"))).toHaveLength(2);
    const opened = parseGhxString(xml).graph;
    const pt = get(opened, "input.vec3");
    expect(pt.params).toEqual({ x: float(0), y: float(0), z: float(-18.125) });
    expect(opened.wires).toEqual(expect.arrayContaining([
      expect.objectContaining({ from_node: pt.id, from_pin: "vec", to_node: get(opened, "curve.line").id, to_pin: "end" }),
      expect.objectContaining({ from_node: pt.id, from_pin: "vec", to_node: get(opened, "curve.circle").id, to_pin: "center" }),
    ]));
  });

  it("uses real Construct Point sockets for live scalar axes and keeps editable unconnected values", () => {
    const params = { x: float(-17), y: float(2.375), z: float(-8) };
    const input = graph([
      node("x", "input.float_literal", { value: float(-12.75) }),
      node("z", "input.float_literal", { value: float(3) }),
      node("pt", "input.vec3", params, "Unit Y"), node("l", "curve.line"),
    ], [wire("x", "value", "pt", "x"), wire("z", "value", "pt", "z"), wire("pt", "vec", "l", "end")]);
    const { xml } = exportBlueprintToGhx(input);
    expect(xml).toContain(CONSTRUCT_POINT);
    expect(xml).not.toContain(POINT);
    const opened = parseGhxString(xml).graph;
    const pt = get(opened, "math.make_vec3");
    expect(pt.params).toEqual(params);
    const literals = opened.nodes.filter(n => n.kind === "input.float_literal");
    for (const [pin, value] of [["x", -12.75], ["z", 3]] as const) {
      const source = literals.find(n => {
        const literal = n.params.value;
        return literal?.kind === "Float" && literal.value === value;
      });
      expect(source).toBeDefined();
      expect(opened.wires).toContainEqual(expect.objectContaining({
        from_node: source?.id, from_pin: "value", to_node: pt.id, to_pin: pin,
      }));
    }
    expect(opened.wires).toContainEqual(expect.objectContaining({
      from_node: pt.id, from_pin: "vec", to_node: get(opened, "curve.line").id, to_pin: "end",
    }));
  });
});
