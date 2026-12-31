import { expect, it } from "vitest";
import type { BlueprintGraph, NodeInstance, Wire } from "../../types/blueprint";
import { exportBlueprintToGhx } from "./ghExport";
import { parseGhxString } from "./ghImport";

const seriesGuid = "e64c5fb1-845c-4ab1-8911-5f338516ba67";
const node = (id: string, kind: string, params: NodeInstance["params"] = {}): NodeInstance =>
  ({ id, kind, params, position: [0, 0] });
const wire = (from_node: string, from_pin: string, to_node: string, to_pin: string): Wire =>
  ({ id: [from_node, from_pin, to_node, to_pin].join("/"), from_node, from_pin, to_node, to_pin });
const graph = (nodes: NodeInstance[], wires: Wire[] = []): BlueprintGraph =>
  ({ version: "1", name: "Stock Series round trip", description: "", nodes, wires });
const float = (value: number) => ({ kind: "Float" as const, value });
const integer = (value: number) => ({ kind: "Int" as const, value });

it.each([-0.75, 0])("reopens a stock Series with literal step %s and a list output", step => {
  const { xml } = exportBlueprintToGhx(graph([
    node("series", "list.series", { start: float(-2.25), step: float(step), count: integer(4) }),
  ]));
  expect(xml).toContain(seriesGuid);
  expect(xml).toMatch(/<chunk name="param_output" index="0">[^]*?<item name="Name"[^>]*>Series<\/item>[^]*?<item name="Access" type_name="gh_int32" type_code="3">1<\/item>/);
  expect(xml).toContain('<item name="number" type_name="gh_int32" type_code="3">4</item>');
  const reopened = parseGhxString(xml);
  expect(reopened.graph.nodes.find(n => n.kind === "list.series")).toMatchObject({
    kind: "list.series", params: { start: float(-2.25), step: float(step), count: integer(4) },
  });
  expect(reopened.warnings).toEqual([expect.stringContaining("no terminal geometry")]);
});

it("preserves all three live Series sockets and fans out from the same list port", () => {
  const { xml } = exportBlueprintToGhx(graph([
    node("series", "list.series"),
    node("first", "input.float_slider", { value: float(-2.25) }),
    node("step", "input.float_slider", { value: float(-0.75) }),
    node("count", "input.int_slider", { value: integer(4) }),
    node("len-a", "list.length"),
    node("len-b", "list.length"),
  ], [
    wire("count", "value", "series", "count"),
    wire("step", "value", "series", "step"),
    wire("first", "value", "series", "start"),
    wire("series", "values", "len-a", "values"),
    wire("series", "values", "len-b", "values"),
  ]));
  const reopened = parseGhxString(xml);
  const series = reopened.graph.nodes.find(n => n.kind === "list.series")!;
  expect(series?.params).toMatchObject({ start: float(0), step: float(1), count: integer(5) });
  const nodes = new Map(reopened.graph.nodes.map(node => [node.id, node]));
  expect(reopened.graph.wires.filter(w => w.to_node === series.id).map(w =>
    [w.from_pin, w.to_pin, nodes.get(w.from_node)?.params.value])).toEqual([
    ["value", "start", float(-2.25)], ["value", "step", float(-0.75)], ["value", "count", integer(4)],
  ]);
  const outgoing = reopened.graph.wires.filter(w => w.from_node === series.id);
  expect(new Set(outgoing.map(w => w.to_node)).size).toBe(2);
  expect(outgoing.map(w => [w.from_pin, nodes.get(w.to_node)?.kind, w.to_pin])).toEqual([
    ["values", "list.length", "values"], ["values", "list.length", "values"],
  ]);
  expect(reopened.warnings).toEqual([expect.stringContaining("no terminal geometry")]);
});

it("writes the native Series defaults with only the three canonical live scalars", () => {
  const source = node("series", "list.series");
  const { xml, mappedCount } = exportBlueprintToGhx(graph([source]));
  const reopened = parseGhxString(xml);
  expect(mappedCount).toBe(1);
  expect(source.params).toEqual({});
  expect(reopened.graph.nodes.find(n => n.kind === "list.series")?.params).toEqual({
    start: float(0), step: float(1), count: integer(5),
  });
  expect(xml).toContain('<item name="number" type_name="gh_double" type_code="6">0</item>');
  expect(xml).toContain('<item name="number" type_name="gh_double" type_code="6">1</item>');
  expect(xml).toContain('<item name="number" type_name="gh_int32" type_code="3">5</item>');
});
