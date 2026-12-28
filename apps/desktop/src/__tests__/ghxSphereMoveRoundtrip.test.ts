import { expect, it } from "vitest";
import type { BlueprintGraph, NodeInstance, PinValue } from "../types/blueprint";
import { exportBlueprintToGhx, ghxCurveNotice } from "../core/blueprint/ghExport";
import { parseGhxString } from "../core/blueprint/ghImport";

const f = (value: number): PinValue => ({ kind: "Float", value });
const vec = (x: number, y: number, z: number): PinValue => ({ kind: "Vec3", value: { x, y, z } });
const sphere: NodeInstance = {
  id: "sphere", kind: "solid.sphere", position: [100, 80],
  params: { radius: f(2.375), center: vec(-7.125, 2.25, -0.5), segments: { kind: "Int", value: 37 } },
};
const move: NodeInstance = {
  id: "move", kind: "transform.move", position: [350, 80],
  params: { offset: vec(2.75, 1.125, -0.625) },
};
const source: BlueprintGraph = {
  version: "1", name: "Sphere and Move", description: "", nodes: [sphere, move],
  wires: [{ id: "mesh", from_node: "sphere", from_pin: "geometry", to_node: "move", to_pin: "geometry" }],
};
const roundTrip = (graph: BlueprintGraph) => parseGhxString(exportBlueprintToGhx(graph).xml).graph;
const find = (graph: BlueprintGraph, kind: string) => graph.nodes.find(node => node.kind === kind);

it("preserves a TOMO3D Sphere's configured radius, center and segment count", () => {
  const graph = roundTrip({ ...source, nodes: [sphere], wires: [] });
  expect(find(graph, sphere.kind)?.params).toEqual(sphere.params);
});

it("preserves the Move offset and its actual source geometry connection", () => {
  const graph = roundTrip(source);
  expect(find(graph, move.kind)?.params).toEqual(move.params);
  expect(graph.wires).toContainEqual(expect.objectContaining({
    from_node: find(graph, sphere.kind)?.id, from_pin: "geometry", to_node: find(graph, move.kind)?.id, to_pin: "geometry",
  }));
});

it("preserves both the stored Sphere and Move values and their supplying wires", () => {
  const slider: NodeInstance = { id: "slider", kind: "input.float_slider", position: [-200, 80],
    params: { value: f(4.625), min: f(0.1), max: f(20) } };
  const offset: NodeInstance = { id: "offset", kind: "input.vec3", position: [-200, 300], params: {} };
  const graph = roundTrip({ ...source, nodes: [slider, offset, sphere, move], wires: [
    ...source.wires,
    { id: "radius", from_node: slider.id, from_pin: "value", to_node: sphere.id, to_pin: "radius" },
    { id: "offset", from_node: offset.id, from_pin: "vec", to_node: move.id, to_pin: "offset" },
  ] });
  expect(find(graph, sphere.kind)?.params).toEqual(sphere.params);
  expect(find(graph, move.kind)?.params).toEqual(move.params);
  expect(find(graph, slider.kind)?.params.value).toEqual(f(4.625));
  expect(graph.wires).toEqual(expect.arrayContaining([
    expect.objectContaining({ from_node: find(graph, slider.kind)?.id, from_pin: "value", to_node: find(graph, sphere.kind)?.id, to_pin: "radius" }),
    expect.objectContaining({ from_node: find(graph, offset.kind)?.id, from_pin: "vec", to_node: find(graph, move.kind)?.id, to_pin: "offset" }),
  ]));
});

it("leaves genuinely unconfigured values at catalogue defaults", () => {
  const graph = roundTrip({ ...source, nodes: source.nodes.map(node => ({ ...node, params: {} })) });
  expect(find(graph, sphere.kind)?.params).toEqual({});
  expect(find(graph, move.kind)?.params).toEqual({});
});

it("describes the verified round trip without claiming full GHX or Rhino fidelity", () => {
  const english = ghxCurveNotice(source, false);
  expect(english).toContain("Sphere radius, center and segments, and Move offsets");
  expect(english).toContain("GHX does not preserve all parameters");
  expect(english).toContain("Rhino/Grasshopper compatibility has not been verified");
  expect(ghxCurveNotice(source, true)).toContain(".orbp");
});
