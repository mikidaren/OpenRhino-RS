import { describe, expect, it } from "vitest";
import { fv } from "../core/blueprint/catalog";
import { getShowcaseBlueprint } from "./fixtures/legacyGraphs";
import type { ShowcaseId } from "./fixtures/legacyGraphs";
import type {
  BlueprintGraph,
  NodeInstance,
} from "../types/blueprint";

/* ------------------------------------------------------------------ */
/* Registry expectations                                               */
/* ------------------------------------------------------------------ */

const ORIGINAL_SHOWCASE_IDS = [
  "kinetic",
  "unite",
  "som",
  "harbin",
  "catenary_pavilion",
  "multipipe_canopy",
  "voronoi_pavilion",
  "diagrid_tower",
  "tensile_pavilion",
  "commercial_cluster",
  "commercial_floorplan",
  "solar_courtyard",
  "tower_core_plan",
  "funicular_vault",
  "concert_hall_acoustics",
  "fifteen_min_district",
  "kinetic_facade_tower",
  "transit_concourse_crowd",
] as const;

const NEW_SHOWCASE_IDS = ["tidal_hall", "sky_terraces"] as const;

function blueprintFor(id: string): BlueprintGraph {
  // Cast through `unknown` so this file compiles against the documented ids
  // even while the `ShowcaseId` union is being extended.
  const graph = getShowcaseBlueprint(id as unknown as ShowcaseId);
  expect(graph, `getShowcaseBlueprint("${id}") must return a graph`).toBeDefined();
  return graph;
}

function numericParam(node: NodeInstance, pin: string): number | undefined {
  const value = node.params[pin];
  return value && (value.kind === "Float" || value.kind === "Int") ? value.value : undefined;
}

/** Sliders whose `value` output is actually wired into a real node. */
function connectedFloatSliders(graph: BlueprintGraph): NodeInstance[] {
  const nodeIds = new Set(graph.nodes.map((n) => n.id));
  return graph.nodes.filter(
    (n) =>
      n.kind === "input.float_slider" &&
      numericParam(n, "value") !== undefined &&
      graph.wires.some((w) => w.from_node === n.id && w.from_pin === "value" && nodeIds.has(w.to_node)),
  );
}

function graphWithSliderValue(graph: BlueprintGraph, sliderId: string, value: number): BlueprintGraph {
  const clone = JSON.parse(JSON.stringify(graph)) as BlueprintGraph;
  const node = clone.nodes.find((n) => n.id === sliderId);
  expect(node, `slider node "${sliderId}" must exist in the cloned graph`).toBeDefined();
  node!.params.value = fv(value);
  expect(numericParam(node!, "value"), `cloned slider "${sliderId}" parameter`).toBe(value);
  return clone;
}

/* ------------------------------------------------------------------ */
/* Blueprint registry: new ids added, originals untouched              */
/* ------------------------------------------------------------------ */

describe("flagship showcases — blueprint registry", () => {
  it("keeps every original showcase blueprint resolvable via getShowcaseBlueprint", () => {
    expect(ORIGINAL_SHOWCASE_IDS).toHaveLength(18);
    for (const id of ORIGINAL_SHOWCASE_IDS) {
      const graph = blueprintFor(id);
      expect(graph.name, id).toBeTruthy();
      expect(graph.nodes.length, id).toBeGreaterThan(0);
      expect(graph.wires.length, id).toBeGreaterThan(0);
    }
  });

  it("builds tidal_hall and sky_terraces as distinct graphs, not aliases of one another", () => {
    const tidalHall = blueprintFor("tidal_hall");
    const skyTerraces = blueprintFor("sky_terraces");
    expect(JSON.stringify(tidalHall)).not.toBe(JSON.stringify(skyTerraces));
    for (const [id, graph] of [
      ["tidal_hall", tidalHall],
      ["sky_terraces", skyTerraces],
    ] as const) {
      expect(graph.name, id).toBeTruthy();
      expect(graph.nodes.length, id).toBeGreaterThan(0);
      expect(graph.wires.length, id).toBeGreaterThan(0);
    }
  });
});

describe.each(NEW_SHOWCASE_IDS)("flagship showcase document %s", id => {
  it("retains replayable graph topology and editable, wired slider values", () => {
    const graph = blueprintFor(id);
    expect(JSON.parse(JSON.stringify(graph))).toEqual(graph);
    const ids = new Set(graph.nodes.map(n => n.id));
    expect(ids.size).toBe(graph.nodes.length);
    for (const wire of graph.wires) {
      expect(ids.has(wire.from_node) && ids.has(wire.to_node)).toBe(true);
    }
    const [slider] = connectedFloatSliders(graph);
    expect(slider).toBeDefined();
    const from = numericParam(slider!, "value")!;
    const target = [numericParam(slider!, "min"), numericParam(slider!, "max")]
      .find(v => v !== undefined && Number.isFinite(v) && v !== from) ?? from + 1;
    expect(Number.isFinite(target)).toBe(true);
    const updated = graphWithSliderValue(graph, slider!.id, target);
    expect(JSON.parse(JSON.stringify(updated))).toEqual(updated);
    expect(updated.wires).toEqual(graph.wires);
    expect(numericParam(slider!, "value")).toBe(from);
    // Saving and editing a graph does not certify that Rust can render it.
  });
});
