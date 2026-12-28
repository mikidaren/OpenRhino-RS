import { describe, expect, it } from "vitest";
import type { BlueprintGraph, NodeInstance, PinValue, Wire } from "../../types/blueprint";
import { exportBlueprintToGhx, ghxCurveNotice } from "./ghExport";
import { parseGhxString } from "./ghImport";

const STOCK = "a7a41d0a-2188-4f7a-82cc-1a2c4e4ec850";
const vec = (x: number, y: number, z: number): PinValue => ({ kind: "Vec3", value: { x, y, z } });
const bool = (value: boolean): PinValue => ({ kind: "Bool", value });
const integer = (value: number): PinValue => ({ kind: "Int", value });
const node = (id: string, kind: string, params: NodeInstance["params"] = {}): NodeInstance =>
  ({ id, kind, position: [100, 50], params });
const line = (id: string, z: number) =>
  node(id, "curve.line", { start: vec(-8, 2, z), end: vec(7, 2, z) });
const wire = (from: string, source: string, to: string, target: string): Wire =>
  ({ id: `${from}/${source}/${to}/${target}`, from_node: from, from_pin: source, to_node: to, to_pin: target });
const graph = (nodes: NodeInstance[], wires: Wire[]): BlueprintGraph =>
  ({ version: "1", name: "Stock Loft section order", description: "", nodes, wires });
const find = (g: BlueprintGraph, kind: string) => g.nodes.find(n => n.kind === kind)!;

function zOrder(graph: BlueprintGraph) {
  const collector = find(graph, "list.collect_curves");
  return graph.wires.filter(w => w.to_node === collector.id).map(w => {
    const from = graph.nodes.find(n => n.id === w.from_node)?.params.start;
    return [w.to_pin, from?.kind === "Vec3" ? from.value.z : undefined];
  });
}

describe("GHX native open Loft", () => {
  it("uses the actual stock Uniform mode and retains multi-collector section order", () => {
    const input = graph([
      line("a", 3), line("b", 6), line("c", 13), node("inner", "list.collect_curves"),
      node("outer", "list.collect_curves"), node("loft", "nurbs.loft", { u_samples: integer(37) }),
    ], [
      wire("c", "curve", "outer", "c9"), wire("inner", "curves", "outer", "list_a"),
      wire("b", "curve", "inner", "c11"), wire("a", "curve", "inner", "c2"),
      wire("outer", "curves", "loft", "curves"),
    ]);
    const { xml, mappedCount } = exportBlueprintToGhx(input);
    expect(xml).toContain(STOCK);
    expect(xml).not.toContain("TOMO3D list.collect_curves");
    expect(xml).toContain('<item name="LoftType" type_name="gh_int32" type_code="3">5</item>');
    expect(xml).toMatch(/param_input" index="0"[^]*?>Curves<\/item>[^]*?param_input" index="1"[^]*?>Options<\/item>/);
    expect(mappedCount).toBe(4);
    const opened = parseGhxString(xml).graph;
    expect(zOrder(opened)).toEqual([["c0", 3], ["c1", 6], ["c2", 13]]);
    const loft = find(opened, "nurbs.loft");
    expect(loft.params).toEqual({ chord_length: bool(false), u_samples: integer(37) });
    expect(opened.wires).toContainEqual(expect.objectContaining({
      from_node: find(opened, "list.collect_curves").id, from_pin: "curves", to_node: loft.id, to_pin: "curves",
    }));
    expect(input.nodes).toHaveLength(6);
    expect(input.wires).toHaveLength(5);
  });

  it("retains the user's two-section chord-length mode through stock Normal", () => {
    const input = graph([
      line("a", 3), line("b", 8), node("sections", "list.collect_curves"),
      node("loft", "nurbs.loft", { chord_length: bool(true) }),
    ], [wire("b", "curve", "sections", "c5"), wire("a", "curve", "sections", "c0"),
      wire("sections", "curves", "loft", "curves")]);
    const { xml } = exportBlueprintToGhx(input);
    expect(xml).toContain('<item name="LoftType" type_name="gh_int32" type_code="3">0</item>');
    const opened = parseGhxString(xml).graph;
    expect(find(opened, "nurbs.loft").params.chord_length).toEqual(bool(true));
    expect(zOrder(opened)).toEqual([["c0", 3], ["c1", 8]]);
    expect(ghxCurveNotice(input, false)).toContain(".orbp");
  });

  it("does not delete the collector or its inputs when another consumer uses it", () => {
    const input = graph([
      line("a", 3), line("b", 8), node("sections", "list.collect_curves"),
      node("loft", "nurbs.loft"), node("consumer", "math.add"),
    ], [wire("a", "curve", "sections", "c0"), wire("b", "curve", "sections", "c1"),
      wire("sections", "curves", "loft", "curves"), wire("sections", "count", "consumer", "a")]);
    const { xml } = exportBlueprintToGhx(input);
    expect(xml).toContain("TOMO3D list.collect_curves");
    const opened = parseGhxString(xml).graph;
    const old = opened.nodes.find(n => n.label === "TOMO3D list.collect_curves");
    expect(old).toBeDefined();
    expect(opened.wires.filter(w => w.to_node === old?.id)).toHaveLength(2);
    expect(opened.wires).toContainEqual(expect.objectContaining({
      from_node: old?.id, from_pin: "count", to_node: find(opened, "math.add").id, to_pin: "a",
    }));
    expect(zOrder(opened)).toEqual([["c0", 3], ["c1", 8]]);
  });

  it("roundtrips ordered three-section chord-length Loft as stock Normal, not Uniform", () => {
    const input = graph([
      line("c", 13), line("a", 3), line("b", 6), node("inner", "list.collect_curves"),
      node("sections", "list.collect_curves"), node("loft", "nurbs.loft", { chord_length: bool(true) }),
    ], [
      wire("c", "curve", "sections", "c9"), wire("b", "curve", "inner", "c5"),
      wire("inner", "curves", "sections", "list_a"), wire("a", "curve", "inner", "c0"),
      wire("sections", "curves", "loft", "curves"),
    ]);
    const { xml } = exportBlueprintToGhx(input);
    expect(xml).toContain(STOCK);
    expect(xml).toContain('<item name="LoftType" type_name="gh_int32" type_code="3">0</item>');
    expect(xml).not.toContain("TOMO3D list.collect_curves");
    const { graph: opened, warnings } = parseGhxString(xml);
    expect(warnings).toEqual([]);
    expect(find(opened, "nurbs.loft").params.chord_length).toEqual(bool(true));
    expect(zOrder(opened)).toEqual([["c0", 3], ["c1", 6], ["c2", 13]]);
  });

  it("does not turn a mixed unsupported section chain into a partial stock Normal", () => {
    const input = graph([
      line("a", 3), node("unknown", "curve.helix"), line("c", 13),
      node("sections", "list.collect_curves"), node("loft", "nurbs.loft", { chord_length: bool(true) }),
    ], [wire("a", "curve", "sections", "c0"), wire("unknown", "curve", "sections", "c1"),
      wire("c", "curve", "sections", "c2"), wire("sections", "curves", "loft", "curves")]);
    const { xml } = exportBlueprintToGhx(input);
    expect(xml).not.toContain(STOCK);
    expect(xml).toContain("TOMO3D nurbs.loft");
  });
});
