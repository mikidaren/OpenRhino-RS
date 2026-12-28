import { describe, expect, it } from "vitest";
import type { BlueprintGraph, NodeInstance, PinValue, Wire } from "../../types/blueprint";
import { exportBlueprintToGhx, ghxCurveNotice } from "./ghExport";
import { parseGhxString } from "./ghImport";

const LINE = "4c4e56eb-2f04-43f9-95a3-cc46a14f495a";
const CIRCLE_CNR = "d114323a-e6ee-4164-946b-e4ca0ce15efa";
const LINE_PARAMETER = "8529dbdf-9b6f-42e9-8e1f-c7a2bde56a70";
const vec = (x: number, y: number, z: number): PinValue => ({ kind: "Vec3", value: { x, y, z } });
const float = (value: number): PinValue => ({ kind: "Float", value });
const int = (value: number): PinValue => ({ kind: "Int", value });
const node = (id: string, kind: string, params: NodeInstance["params"] = {}, label?: string): NodeInstance =>
  ({ id, kind, position: [80, 120], params, label });
const wire = (from: string, out: string, to: string, input: string): Wire =>
  ({ id: `${from}/${out}/${to}/${input}`, from_node: from, from_pin: out, to_node: to, to_pin: input });
const graph = (nodes: NodeInstance[], wires: Wire[] = []): BlueprintGraph =>
  ({ version: "1", name: "Curve precision", description: "", nodes, wires });
const reopen = (input: BlueprintGraph) => parseGhxString(exportBlueprintToGhx(input).xml).graph;
const get = (input: BlueprintGraph, kind: string) => input.nodes.find(n => n.kind === kind)!;

describe("GHX Line and XY Circle round trip", () => {
  it("keeps signed, distinct 3D Line endpoints in the real two-point component", () => {
    const params = { start: vec(-8.125, -0, 12.25), end: vec(0, -3.5, -1.25) };
    const input = graph([node("l", "curve.line", params, "not a stock nickname")]);
    const { xml } = exportBlueprintToGhx(input);
    expect(xml).toContain(LINE);
    expect(xml).not.toContain(LINE_PARAMETER);
    expect(xml).toMatch(/param_input" index="0"[^]*?>Start Point<[^]*?>A<[^]*?param_input" index="1"[^]*?>End Point<[^]*?>B</);
    expect(xml).toMatch(/param_output" index="0"[^]*?>Line<[^]*?>L</);
    expect(xml).toContain('name="Coordinate" type_name="gh_point3d" type_code="51"><X>-8.125</X><Y>-0</Y><Z>12.25</Z>');
    expect(get(reopen(input), "curve.line").params).toEqual(params);
  });

  it("puts the XY center and radius on real Circle CNR inputs with a fixed +Z normal", () => {
    const params = { center: vec(-3.125, 16, -2.5), radius: float(2.375), segments: int(67) };
    const input = graph([node("c", "curve.circle", params, "user's circle")]);
    const { xml } = exportBlueprintToGhx(input);
    expect(xml).toContain(CIRCLE_CNR);
    expect(xml).toMatch(/param_input" index="0"[^]*?>Center<[^]*?>C<[^]*?param_input" index="1"[^]*?>Normal<[^]*?>N<[^]*?param_input" index="2"[^]*?>Radius<[^]*?>R</);
    expect(xml).toContain('name="vector" type_name="gh_point3d" type_code="51"><X>0</X><Y>0</Y><Z>1</Z>');
    expect(xml).toContain('name="number" type_name="gh_double" type_code="6">2.375</item>');
    expect(get(reopen(input), "curve.circle").params).toEqual(params);
    expect(ghxCurveNotice(input, false)).toContain(".orbp");
    expect(ghxCurveNotice(input, false)).toContain("has not been verified");
  });

  it("writes an integer-valued Radius as stock double data too", () => {
    const input = graph([node("c", "curve.circle", { radius: int(4) })]);
    expect(exportBlueprintToGhx(input).xml).toContain('name="number" type_name="gh_double" type_code="6">4</item>');
    expect(get(reopen(input), "curve.circle").params.radius).toEqual(float(4));
  });

  it("writes TOMO3D defaults instead of silently using different Grasshopper defaults", () => {
    const opened = reopen(graph([node("l", "curve.line"), node("c", "curve.circle")]));
    expect(get(opened, "curve.line").params).toEqual({ start: vec(0, 0, 0), end: vec(1, 0, 0) });
    expect(get(opened, "curve.circle").params).toEqual({ center: vec(0, 0, 0), radius: float(5) });
  });

  it("retains live endpoints, center, radius and shared output wires alongside the editable literals", () => {
    const line = { start: vec(-2, 3, 5), end: vec(7, 9, 11) };
    const circle = { center: vec(0, -1, -3), radius: float(4) };
    const input = graph([
      node("point", "math.make_vec3", { x: float(-7), y: float(2), z: float(5) }),
      node("r", "input.float_literal", { value: float(2.25) }),
      node("l", "curve.line", line), node("c", "curve.circle", circle),
      node("p1", "solid.pipe"), node("p2", "solid.pipe"), node("e", "solid.extrude"),
    ], [
      wire("point", "vec", "l", "end"), wire("point", "vec", "c", "center"),
      wire("l", "curve", "p1", "curve"), wire("l", "curve", "p2", "curve"),
      wire("r", "value", "c", "radius"), wire("c", "curve", "e", "curve"),
    ]);
    const { xml } = exportBlueprintToGhx(input);
    const output = xml.match(/param_output" index="0"><items count="4"><item name="InstanceGuid"[^>]*>([0-9a-f-]+)<\/item>[^]*?>Line<\/item><item name="NickName"[^>]*>L</)?.[1];
    expect(output).toBeDefined();
    expect(xml.match(new RegExp(`<item name="Source"(?: index="\\d+")?[^>]*>${output}</item>`, "g"))).toHaveLength(2);
    const opened = parseGhxString(xml).graph;
    const l = get(opened, "curve.line"), c = get(opened, "curve.circle");
    const point = get(opened, "math.make_vec3"), radius = get(opened, "input.float_literal");
    expect(l.params).toEqual(line);
    expect(c.params).toEqual(circle);
    expect(radius.params.value).toEqual(float(2.25));
    expect(opened.wires).toEqual(expect.arrayContaining([
      expect.objectContaining({ from_node: point.id, from_pin: "vec", to_node: l.id, to_pin: "end" }),
      expect.objectContaining({ from_node: point.id, from_pin: "vec", to_node: c.id, to_pin: "center" }),
      expect.objectContaining({ from_node: radius.id, from_pin: "value", to_node: c.id, to_pin: "radius" }),
      expect.objectContaining({ from_node: c.id, from_pin: "curve", to_node: get(opened, "solid.extrude").id, to_pin: "curve" }),
    ]));
    for (const sink of opened.nodes.filter(n => n.kind === "solid.pipe")) {
      expect(opened.wires).toContainEqual(expect.objectContaining({ from_node: l.id, from_pin: "curve", to_node: sink.id, to_pin: "curve" }));
    }
  });

  it("still reopens a live TOMO3D-only circle resolution wire", () => {
    const input = graph([node("segments", "input.float_slider", { value: float(48) }), node("c", "curve.circle")],
      [wire("segments", "value", "c", "segments")]);
    const opened = reopen(input);
    expect(opened.wires).toContainEqual(expect.objectContaining({
      from_node: get(opened, "input.float_slider").id, from_pin: "value",
      to_node: get(opened, "curve.circle").id, to_pin: "segments",
    }));
  });
});
