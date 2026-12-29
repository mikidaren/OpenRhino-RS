import { expect, it } from "vitest";
import type { BlueprintGraph } from "../../types/blueprint";
import { buildCatalog } from "./catalog";
import { exactBlueprintPreviewRequestV2 } from "./exactBlueprintPreviewV2";
import { prepareExactBlueprintBakeV2, type PublishedExactBlueprintV2 } from "./exactBlueprintBakeV2";

it("defaults to closed Extrude and lets an explicit open extrusion feed only one terminal Cap and one Bake", () => {
  const catalog = new Map(buildCatalog().map(spec => [spec.kind, spec]));
  const extrude = catalog.get("solid.extrude")!;
  const cap = catalog.get("solid.cap_holes")!;
  expect(extrude.inputs.find(pin => pin.id === "cap")?.default_value).toEqual({ kind: "Bool", value: true });
  expect(cap.inputs).toMatchObject([{ id: "geometry", pin_type: "Geometry" }]);
  expect(cap.outputs).toMatchObject([{ id: "geometry", pin_type: "Geometry" }]);

  const graph: BlueprintGraph = {
    version: "1", name: "Open wall, optional planar Cap", description: "",
    nodes: [
      { id: "profile", kind: "curve.rectangle_plane", position: [0, 0], params: {} },
      { id: "walls", kind: "solid.extrude", position: [250, 0], params: { cap: { kind: "Bool", value: false } } },
      { id: "cap", kind: "solid.cap_holes", position: [500, 0], params: {} },
    ],
    wires: [
      { id: "profile-wall", from_node: "profile", from_pin: "curve", to_node: "walls", to_pin: "curve" },
      { id: "wall-cap", from_node: "walls", from_pin: "geometry", to_node: "cap", to_pin: "geometry" },
    ],
  };
  const bodyPorts = (kind: string) => (catalog.get(kind)?.outputs ?? [])
    .filter(pin => pin.pin_type === "Geometry")
    .map(pin => pin.id);
  const plan = exactBlueprintPreviewRequestV2(graph, bodyPorts, .001);
  expect(plan).toMatchObject({ ok: true, value: { outputs: [{ node: "cap", port: "geometry" }] } });
  if (!plan.ok) throw Error(plan.error.message);
  const published: PublishedExactBlueprintV2<BlueprintGraph> = {
    graph, evaluationRevision: 1, complete: true,
    pins: plan.value.outputs.map(({ node, port }) => ({ node, port, status: "ready" })),
  };
  expect(prepareExactBlueprintBakeV2(published, published, { kind: "all" },
    { documentId: "draft", revision: 7 }, node => node + "-body",
    { id: "layer", mintObject: () => "cap-object" },
  )).toMatchObject({
    kind: "ready", request: {
      outputs: [{ node: "cap", port: "geometry", body: "cap-body" }],
      layer: { id: "layer", objects: ["cap-object"] },
    },
  });
  const openOnly = { ...graph, nodes: graph.nodes.slice(0, -1), wires: graph.wires.slice(0, -1) };
  expect(exactBlueprintPreviewRequestV2(openOnly, bodyPorts, .001)).toMatchObject(
    { ok: true, value: { outputs: [{ node: "walls", port: "geometry" }] } },
  );
});
