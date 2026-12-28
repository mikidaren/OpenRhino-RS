import { expect, it } from "vitest";
import type { BlueprintGraph, NodeInstance, PinValue } from "../types/blueprint";
import { exportBlueprintToGhx, ghxCurveNotice } from "../core/blueprint/ghExport";
import { parseGhxString } from "../core/blueprint/ghImport";

const f = (value: number): PinValue => ({ kind: "Float", value });
const box: NodeInstance = {
  id: "box", kind: "solid.box", position: [420, 80],
  params: {
    width: f(4.25), depth: f(3.5), height: f(2.75),
    center: { kind: "Vec3", value: { x: -7.125, y: 3.25, z: -1.5 } },
  },
};
const file: BlueprintGraph = { version: "1", name: "Box dimensions", description: "", nodes: [box], wires: [] };
const read = (graph: BlueprintGraph) => parseGhxString(exportBlueprintToGhx(graph).xml).graph;

it("preserves fractional Box dimensions and signed, off-origin coordinates in TOMO3D GHX", () => {
  const restored = read(file).nodes.find(node => node.kind === box.kind);
  expect(restored?.params).toEqual(box.params);
  expect(ghxCurveNotice(file, false)).toContain("Rhino/Grasshopper compatibility has not been verified");
  expect(ghxCurveNotice(file, true)).toContain(".orbp");
});

it("preserves both authored Box literals and the slider wire supplying actual width", () => {
  const restored = read({
    ...file,
    nodes: [{ id: "slider", kind: "input.float_slider", position: [0, 0],
      params: { value: f(6.5), min: f(0), max: f(20) } }, box],
    wires: [{ id: "width", from_node: "slider", from_pin: "value", to_node: "box", to_pin: "width" }],
  });
  const restoredBox = restored.nodes.find(node => node.kind === box.kind);
  const slider = restored.nodes.find(node => node.kind === "input.float_slider");
  expect(restoredBox?.params).toEqual(box.params);
  expect(slider?.params.value).toEqual(f(6.5));
  expect(restored.wires).toContainEqual(expect.objectContaining({
    from_node: slider?.id, from_pin: "value", to_node: restoredBox?.id, to_pin: "width",
  }));
});

it("leaves unconfigured Box dimensions at catalogue defaults", () => {
  const graph = { ...file, nodes: [{ ...box, params: {} }] };
  expect(read(graph).nodes.find(node => node.kind === box.kind)?.params).toEqual({});
});
