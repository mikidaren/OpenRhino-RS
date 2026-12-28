import { describe, expect, it } from "vitest";
import type { BlueprintGraph, NodeInstance, PinValue, Wire } from "../../types/blueprint";
import { exportBlueprintToGhx, ghxCurveNotice } from "./ghExport";
import { parseGhxString } from "./ghImport";

const PIPE = "c277f778-6fdf-4890-8f78-347efb23c406";
const float = (value: number): PinValue => ({ kind: "Float", value });
const int = (value: number): PinValue => ({ kind: "Int", value });
const vec = (x: number, y: number, z: number): PinValue => ({ kind: "Vec3", value: { x, y, z } });
const node = (id: string, kind: string, params: NodeInstance["params"] = {}): NodeInstance =>
  ({ id, kind, position: [100, 40], params });
const wire = (from: string, source: string, to: string, target: string): Wire =>
  ({ id: `${from}/${source}/${to}/${target}`, from_node: from, from_pin: source, to_node: to, to_pin: target });
const endpoints = { start: vec(-8, -4, 3), end: vec(7, -4, 3) };
const graph = (params: NodeInstance["params"], nodes: NodeInstance[] = [], wires: Wire[] = []): BlueprintGraph =>
  ({ version: "1", name: "Flat capped Pipe", description: "",
    nodes: [node("rail", "curve.line", endpoints), node("tube", "solid.pipe", params), ...nodes],
    wires: [wire("rail", "curve", "tube", "curve"), ...wires] });
const find = (g: BlueprintGraph, kind: string) => g.nodes.find(n => n.kind === kind)!;

describe("GHX Pipe", () => {
  it("keeps a real stock Pipe radius and rail, with the native planar end caps", () => {
    const params = { radius: float(0.65), segments: int(48) };
    const input = graph(params);
    input.nodes[1].label = "+";
    const { xml } = exportBlueprintToGhx(input);
    expect(xml).toContain(PIPE);
    expect(xml).toMatch(/param_input" index="0"[^]*?>Curve<\/item>[^]*?param_input" index="1"[^]*?>Radius<\/item>[^]*?param_input" index="2"[^]*?>Caps<\/item>/);
    expect(xml).toMatch(/param_input" index="2"[^]*?>Caps<\/item>[^]*?name="number" type_name="gh_int32" type_code="3">1<\/item>/);
    expect(xml).toContain('name="number" type_name="gh_double" type_code="6">0.65</item>');
    expect(ghxCurveNotice(input, false)).toContain(".orbp");
    const opened = parseGhxString(xml).graph;
    const pipe = find(opened, "solid.pipe"), line = find(opened, "curve.line");
    expect(line.params).toEqual(endpoints);
    expect(pipe.params).toEqual(params);
    expect(opened.wires).toContainEqual(expect.objectContaining({
      from_node: line.id, from_pin: "curve", to_node: pipe.id, to_pin: "curve",
    }));
  });

  it("writes the current native default radius rather than the Grasshopper socket default", () => {
    const { xml } = exportBlueprintToGhx(graph({}));
    expect(find(parseGhxString(xml).graph, "solid.pipe").params.radius).toEqual(float(0.25));
  });

  it("reopens a live radius driver and uses one stock Pipe output for all branches", () => {
    const params = { radius: float(0.375) };
    const input = graph(params, [
      node("r", "input.float_slider", { value: float(0.75) }),
      node("view-a", "output.viewport"), node("view-b", "output.viewport"),
    ], [
      wire("r", "value", "tube", "radius"), wire("tube", "geometry", "view-a", "geometry"),
      wire("tube", "geometry", "view-b", "geometry"),
    ]);
    const { xml } = exportBlueprintToGhx(input);
    const output = xml.match(/param_output" index="0"><items count="4"><item name="InstanceGuid"[^>]*>([0-9a-f-]+)<\/item><item name="Name"[^>]*>Pipe<\/item><item name="NickName"[^>]*>P</)?.[1];
    expect(output).toBeDefined();
    expect(xml.match(new RegExp(`<item name="Source"(?: index="\\d+")?[^>]*>${output}</item>`, "g"))).toHaveLength(2);
    const opened = parseGhxString(xml).graph;
    const pipe = find(opened, "solid.pipe"), radius = find(opened, "input.float_slider");
    expect(pipe.params).toEqual(params);
    expect(radius.params.value).toEqual(float(0.75));
    expect(opened.wires).toContainEqual(expect.objectContaining({
      from_node: radius.id, from_pin: "value", to_node: pipe.id, to_pin: "radius",
    }));
    expect(opened.wires.filter(w => w.from_node === pipe.id).map(w => [w.from_pin, w.to_pin]))
      .toEqual([["geometry", "geometry"], ["geometry", "geometry"]]);
  });

  it("keeps the live TOMO3D-only resolution wire alongside the stock inputs", () => {
    const input = graph({ segments: int(24) }, [node("res", "input.int_slider", { value: int(36) })],
      [wire("res", "value", "tube", "segments")]);
    const opened = parseGhxString(exportBlueprintToGhx(input).xml).graph;
    const radius = find(opened, "input.int_slider"), pipe = find(opened, "solid.pipe");
    expect(pipe.params.segments).toEqual(int(24));
    expect(opened.wires).toContainEqual(expect.objectContaining({
      from_node: radius.id, from_pin: "value", to_node: pipe.id, to_pin: "segments",
    }));
  });
});
