import { describe, expect, it, vi } from "vitest";
import { buildCatalog, bv, fv, iv, sv, vecPin } from "../core/blueprint/catalog";
import { createExactBlueprintEvaluatorV2 } from "../core/blueprint/exactBlueprintBackendV2";
import { prepareExactBlueprintBakeV2 } from "../core/blueprint/exactBlueprintBakeV2";
import exactHost from "./fixtures/grasshopperExactPreviewRustReceipts.json";
import parityReceipts from "./fixtures/blueprintParityRustRefusals.json";
import type { BlueprintGraph, NodeInstance, PinValue, Wire } from "../types/blueprint";

/* ------------------------------------------------------------------ */
/* Catalog parity: >= 178 nodes, no duplicate kinds, 13 R6 + 32 V9    */
/* ------------------------------------------------------------------ */

const R6_NODES = [
  "solid.boolean_split",
  "solid.chamfer_edge",
  "solid.ellipsoid",
  "solid.fillet_edge",
  "solid.pyramid",
  "solid.shell",
  "solid.tcone",
  "solid.tube",
  "transform.bend",
  "transform.cage_edit",
  "transform.shear",
  "transform.stretch",
  "transform.taper",
];

const V9_CURVE_NODES = [
  "curve.catenary",
  "curve.parabola",
  "curve.hyperbola",
  "curve.elmo_rebuild",
  "curve.inflate",
  "curve.stretch",
  "curve.fillet_corners",
  "curve.sub_curve",
  "curve.offset_normal",
  "curve.gcon",
];

const V9_SOLID_NODES = [
  "solid.dev_loft",
  "solid.drape",
  "solid.paraboloid",
  "solid.truncated_pyramid",
  "solid.ribbon",
  "solid.tween_surfaces",
  "solid.variable_offset_srf",
  "solid.extrude_srf",
];

const V9_SUBD_NODES = [
  "subd.multipipe",
  "subd.loft",
  "subd.sweep1",
  "subd.sweep2",
  "subd.radiate",
  "subd.quad_remesh",
];

const V9_MESH_NODES = [
  "solid.shrink_wrap",
  "curve.make2d",
  "curve.section",
  "curve.contour",
  "transform.maelstrom",
  "transform.soft_move",
  "math.clash_detect",
  "math.hydrostatics",
];

const V9_NODES = [
  ...V9_CURVE_NODES,
  ...V9_SOLID_NODES,
  ...V9_SUBD_NODES,
  ...V9_MESH_NODES,
];

describe("blueprint catalog parity", () => {
  const catalog = buildCatalog();
  const kinds = catalog.map((s) => s.kind);

  it("contains at least 178 nodes", () => {
    expect(catalog.length).toBeGreaterThanOrEqual(178);
  });

  it("has zero duplicate kind strings", () => {
    expect(new Set(kinds).size).toBe(kinds.length);
  });

  it("includes all 13 synced R6 nodes", () => {
    for (const kind of R6_NODES) expect(kinds).toContain(kind);
  });

  it("includes all 32 new V9 nodes", () => {
    expect(V9_NODES).toHaveLength(32);
    for (const kind of V9_NODES) expect(kinds).toContain(kind);
  });

});

/* ------------------------------------------------------------------ */
/* Saved graph contracts for operations not yet accepted by exact Rust */
/* ------------------------------------------------------------------ */

function node(id: string, kind: string, params: Record<string, PinValue> = {}): NodeInstance {
  return { id, kind, position: [0, 0], params, label: null };
}
function wire(fromNode: string, fromPin: string, toNode: string, toPin: string): Wire {
  return { id: JSON.stringify([fromNode, fromPin, toNode, toPin]), from_node: fromNode, from_pin: fromPin, to_node: toNode, to_pin: toPin };
}

/** event -> sequence -> sink, with the caller's nodes/wires chained in. */
function graphToSink(
  extraNodes: NodeInstance[],
  extraWires: Wire[],
  sinkKind: "output.viewport" | "output.curve_preview",
  sinkFromNode: string,
  sinkFromPin: string,
): BlueprintGraph {
  const sinkInputPin = sinkKind === "output.viewport" ? "geometry" : "curve";
  return {
    version: "1.0",
    name: "parity-test",
    description: "",
    nodes: [
      node("event", "event.on_build"),
      node("seq", "flow.sequence"),
      node("sink", sinkKind),
      ...extraNodes,
    ],
    wires: [
      wire("event", "exec", "seq", "exec"),
      wire("seq", "then_0", "sink", "exec"),
      wire(sinkFromNode, sinkFromPin, "sink", sinkInputPin),
      ...extraWires,
    ],
  };
}

function boxNode(id: string, w: number, d: number, h: number, cx = 0, cy = 0, cz = 0): NodeInstance {
  return node(id, "solid.box", {
    width: fv(w),
    depth: fv(d),
    height: fv(h),
    center: vecPin(cx, cy, cz),
  });
}

// Numeric/shape labels describe the saved scenario to retest when Rust supports it.
const cases: readonly (readonly [string, BlueprintGraph])[] = [
  ["Ellipsoid radii 2 / 1 / 3", graphToSink(
      [
        node("ell", "solid.ellipsoid", {
          center: vecPin(0, 0, 0),
          rx: fv(2),
          ry: fv(1),
          rz: fv(3),
          u_steps: iv(24),
          v_steps: iv(16),
        }),
      ],
      [],
      "output.viewport",
      "ell",
      "geometry",
    )],
  ["Pyramid height 4", graphToSink(
      [
        node("pyr", "solid.pyramid", {
          base: vecPin(0, 0, 0),
          sides: iv(4),
          radius: fv(2),
          height: fv(4),
          top_radius: fv(0),
          u_steps: iv(16),
          v_steps: iv(8),
        }),
      ],
      [],
      "output.viewport",
      "pyr",
      "geometry",
    )],
  ["Bend 90°", graphToSink(
      [
        boxNode("box", 4, 2, 2),
        node("bend", "transform.bend", { angle_deg: fv(90) }),
      ],
      [wire("box", "geometry", "bend", "geometry")],
      "output.viewport",
      "bend",
      "geometry",
    )],
  ["Catenary sag below chord", graphToSink(
      [
        node("cat", "curve.catenary", {
          from: vecPin(-5, 0, 0),
          to: vecPin(5, 0, 0),
          sag: fv(2),
          samples: iv(33),
        }),
      ],
      [],
      "output.curve_preview",
      "cat",
      "curve",
    )],
  ["Make2D top projection", graphToSink(
      [
        boxNode("box", 2, 2, 2),
        node("m2d", "curve.make2d", { view: sv("top"), include_hidden: bv(false) }),
      ],
      [wire("box", "geometry", "m2d", "geometry")],
      "output.curve_preview",
      "m2d",
      "curves",
    )],
  ["Contour with spacing 0.5", graphToSink(
      [
        boxNode("box", 2, 2, 2),
        node("cont", "curve.contour", {
          spacing: fv(0.5),
          normal: vecPin(0, 0, 1),
        }),
      ],
      [wire("box", "geometry", "cont", "geometry")],
      "output.curve_preview",
      "cont",
      "curves",
    )],
  ["Shrink wrap offset 0.1", graphToSink(
      [
        boxNode("box", 1, 1, 1),
        node("wrap", "solid.shrink_wrap", { edge_length: fv(0.34), offset: fv(0.1) }),
      ],
      [wire("box", "geometry", "wrap", "geometry")],
      "output.viewport",
      "wrap",
      "geometry",
    )],
  ["Multipipe from two curves", graphToSink(
      [
        node("line_a", "curve.polyline", {
          points_json: sv("[[-6,-3,0],[0,-3,4],[6,-3,0]]"),
          closed: bv(false),
        }),
        node("line_b", "curve.polyline", {
          points_json: sv("[[-6,3,0],[0,3,4],[6,3,0]]"),
          closed: bv(false),
        }),
        node("collect", "list.collect_curves"),
        node("pipe", "subd.multipipe", { radius: fv(0.5), radial_segments: iv(8), level: iv(1) }),
      ],
      [
        wire("line_a", "curve", "collect", "c0"),
        wire("line_b", "curve", "collect", "c1"),
        wire("collect", "curves", "pipe", "curves"),
      ],
      "output.viewport",
      "pipe",
      "geometry",
    )],
  ["Quad remesh with 96 target faces", graphToSink(
      [
        boxNode("box", 2, 2, 2),
        node("remesh", "subd.quad_remesh", { target_faces: iv(96), level: iv(1) }),
      ],
      [wire("box", "geometry", "remesh", "geometry")],
      "output.viewport",
      "remesh",
      "geometry",
    )],
  ["Maelstrom lifted core", graphToSink(
      [
        boxNode("box", 2, 2, 2),
        node("mael", "transform.maelstrom", {
          angle_deg: fv(360),
          strength: fv(1),
          center: vecPin(0, 0, 0),
        }),
      ],
      [wire("box", "geometry", "mael", "geometry")],
      "output.viewport",
      "mael",
      "geometry",
    )],
  ["Clash overlap volume 4", graphToSink(
      [
        boxNode("box_a", 2, 2, 2, 0, 0, 0),
        boxNode("box_b", 2, 2, 2, 1, 0, 0),
        node("clash", "math.clash_detect"),
        // Probe box: its width is driven by the clash overlap volume (1*2*2 = 4).
        node("probe", "solid.box", {
          depth: fv(2),
          height: fv(2),
          center: vecPin(0, 0, 6),
        }),
      ],
      [
        wire("box_a", "geometry", "clash", "a"),
        wire("box_b", "geometry", "clash", "b"),
        wire("clash", "overlap_volume", "probe", "width"),
      ],
      "output.viewport",
      "probe",
      "geometry",
    )],
  ["Half-submerged box: volume 8, submerged 4, draft 1", graphToSink(
      [
        boxNode("hull", 2, 2, 2, 0, 0, 0),
        node("hydro", "math.hydrostatics", { waterline_z: fv(0), density: fv(1) }),
        // Probe box: its height is driven by the submerged volume (~4 for a half-submerged 2x2x2 box).
        node("probe", "solid.box", {
          width: fv(2),
          depth: fv(2),
          center: vecPin(0, 0, 6),
        }),
      ],
      [
        wire("hull", "geometry", "hydro", "geometry"),
        wire("hydro", "submerged_volume", "probe", "height"),
      ],
      "output.viewport",
      "probe",
      "geometry",
    )],
];

describe("saved unsupported Blueprint workflows", () => {
  it.each(cases)("%s remains editable without producing approximate or bakeable geometry", async (label, graph) => {
    const bytes = JSON.stringify(graph);
    const reopened = JSON.parse(bytes) as BlueprintGraph;
    expect(reopened).toEqual(graph);
    const reply = vi.fn(async (request: string) => {
      const row = parityReceipts.rows.find(candidate =>
        JSON.stringify(candidate.request) === request);
      expect(row, label + " must use a genuine Rust refusal recorded for the exact same request").toBeDefined();
      if (!row) throw Error("No recorded Rust result for this graph.");
      return JSON.stringify(row.reply);
    });
    const evaluate = createExactBlueprintEvaluatorV2({
      catalog: async () => JSON.stringify(exactHost.catalogue),
      evaluate: reply,
    });
    const result = await evaluate(reopened);
    const { complete, pins } = result.exactBlueprint!;
    expect(result.meshes).toEqual([]);
    expect(result.curves).toEqual([]);
    expect(result.diagnostics).toEqual([expect.objectContaining({severity: "error"})]);
    const needsHost = parityReceipts.rows.some(row => JSON.stringify(row.request.graph) === bytes);
    expect(reply).toHaveBeenCalledTimes(needsHost ? 1 : 0);
    if (needsHost) expect(result.diagnostics[0]?.message).not.toContain("recorded Rust result");
    else expect(result.diagnostics[0]?.message).toContain("No visible exact Blueprint body outputs");
    const publication = {graph: reopened, evaluationRevision: 1, complete, pins};
    const mint = vi.fn(() => "unwanted");
    expect(prepareExactBlueprintBakeV2(publication, publication, {kind: "all"}, {
      documentId: "fresh", revision: 0,
    }, mint)).toEqual({kind: "rejected", reason: "unavailable"});
    expect(mint).not.toHaveBeenCalled();
    expect(JSON.stringify(reopened)).toBe(bytes);
  });
});
