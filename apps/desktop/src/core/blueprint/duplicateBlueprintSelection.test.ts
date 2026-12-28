import { describe, expect, it } from "vitest";
import type { BlueprintGraph, NodeInstance, Wire } from "../../types/blueprint";
import { duplicateBlueprintSelection } from "./duplicateBlueprintSelection";

const node = (id: string, position: [number, number], params: NodeInstance["params"] = {}): NodeInstance => ({
  id, kind: "input.float_literal", position, params,
});
const wire = (id: string, from_node: string, to_node: string): Wire => ({
  id, from_node, to_node, from_pin: "value", to_pin: "values",
});
const fixture = (): BlueprintGraph => ({
  version: "1", name: "Selected subgraph", description: "",
  nodes: [
    node("a", [8, 15]),
    node("b", [9, 42]),
    { ...node("collector", [120, 33]), kind: "list.length", preview: false, label: "Samples" },
    node("outside", [300, 72]),
  ],
  wires: [
    wire("b-first", "b", "collector"),
    wire("a-second", "a", "collector"),
    wire("incoming", "outside", "collector"),
    wire("outgoing", "collector", "outside"),
  ],
});
const ids = () => {
  let i = 0;
  return (kind: "node" | "wire") => `${kind}-${++i}`;
};

describe("duplicateBlueprintSelection", () => {
  it("offsets the entire selection and rewires the internal fan-in in its original order", () => {
    const original = fixture();
    const result = duplicateBlueprintSelection(original, ["collector", "a", "b", "a"], ids());
    expect([...result.copies]).toEqual([["a", "node-1"], ["b", "node-2"], ["collector", "node-3"]]);
    expect(result.graph.nodes.slice(4).map(({ id, position }) => [id, position])).toEqual([
      ["node-1", [36, 43]], ["node-2", [37, 70]], ["node-3", [148, 61]],
    ]);
    expect(result.graph.wires).toEqual([
      ...original.wires,
      wire("wire-4", "node-2", "node-3"),
      wire("wire-5", "node-1", "node-3"),
    ]);
    expect(result.graph.nodes.slice(0, 4)).toEqual(original.nodes);
    expect(result.graph.nodes[result.graph.nodes.length - 1]).toMatchObject({ preview: false, label: "Samples" });
  });

  it("keeps exact typed parameters independent of the original, including signed zero and orientation", () => {
    const original = fixture();
    original.nodes[0]!.params = {
      interval: { kind: "Interval", value: { start: 8, end: -0 } },
      items: { kind: "FloatList", value: [-0, 1.25, 7] },
      location: { kind: "Vec3", value: { x: -0, y: 4, z: 18 } },
    };
    const { graph } = duplicateBlueprintSelection(original, ["a"], ids());
    const copy = graph.nodes[graph.nodes.length - 1]!;
    expect(copy.params).toEqual(original.nodes[0]!.params);
    const interval = copy.params.interval;
    if (interval?.kind !== "Interval") throw Error("Expected the copied interval");
    expect(Object.is(interval.value.end, -0)).toBe(true);
    interval.value.start = 12;
    expect(original.nodes[0]!.params.interval).toEqual({ kind: "Interval", value: { start: 8, end: -0 } });
    expect(graph.wires).toEqual(original.wires);
  });

  it("can duplicate an already copied group without retargeting prior wiring", () => {
    const mint = ids();
    const original = fixture();
    const first = duplicateBlueprintSelection(original, ["a", "collector"], mint);
    const second = duplicateBlueprintSelection(first.graph, [...first.copies.values()], mint);
    expect(second.graph.wires).toEqual([
      ...original.wires, wire("wire-3", "node-1", "node-2"), wire("wire-6", "node-4", "node-5"),
    ]);
  });

  it("leaves a graph without selected live nodes unchanged", () => {
    const graph = fixture();
    expect(duplicateBlueprintSelection(graph, ["missing"], ids())).toEqual({ graph, copies: new Map() });
  });
});
