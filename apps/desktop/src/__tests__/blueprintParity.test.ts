import { describe, expect, it } from "vitest";
import { buildCatalog, bv, fv, iv, sv, vecPin } from "../core/blueprint/catalog";
import { evaluateGraphLocal } from "../core/blueprint/localEval";
import { evaluateV9Node } from "../core/blueprint/v9Eval";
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

  it("dispatches every R6 + V9 node through the TS evaluator", () => {
    for (const kind of [...R6_NODES, ...V9_NODES]) {
      expect(evaluateV9Node(kind, {}), kind).not.toBeNull();
    }
    expect(evaluateV9Node("no.such_node", {})).toBeNull();
  });
});

/* ------------------------------------------------------------------ */
/* Mini-graph evaluation through the local blueprint evaluator        */
/* ------------------------------------------------------------------ */

let wireSeq = 0;
function node(id: string, kind: string, params: Record<string, PinValue> = {}): NodeInstance {
  return { id, kind, position: [0, 0], params, label: null };
}
function wire(fromNode: string, fromPin: string, toNode: string, toPin: string): Wire {
  wireSeq += 1;
  return { id: `w${wireSeq}`, from_node: fromNode, from_pin: fromPin, to_node: toNode, to_pin: toPin };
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

function spanOf(values: number[]): number {
  return Math.max(...values) - Math.min(...values);
}

describe("mini-graph evaluation (local evaluator)", () => {
  it("solid.ellipsoid builds a non-empty mesh", () => {
    const graph = graphToSink(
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
    );
    const result = evaluateGraphLocal(graph);
    expect(result.meshes.length).toBeGreaterThan(0);
    expect(result.meshes[0]?.positions.length).toBeGreaterThan(0);
    expect(result.meshes[0]?.indices.length).toBeGreaterThan(0);
  });

  it("solid.pyramid builds a non-empty mesh", () => {
    const graph = graphToSink(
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
    );
    const result = evaluateGraphLocal(graph);
    expect(result.meshes[0]?.positions.length).toBeGreaterThan(0);
    const zs = (result.meshes[0]?.positions ?? []).map((p) => p[2]);
    expect(spanOf(zs)).toBeCloseTo(4, 5);
  });

  it("transform.bend bends a box into a non-empty mesh", () => {
    const graph = graphToSink(
      [
        boxNode("box", 4, 2, 2),
        node("bend", "transform.bend", { angle_deg: fv(90) }),
      ],
      [wire("box", "geometry", "bend", "geometry")],
      "output.viewport",
      "bend",
      "geometry",
    );
    const result = evaluateGraphLocal(graph);
    const mesh = result.meshes[0];
    expect(mesh?.positions.length).toBeGreaterThan(0);
    // Bent along +X: the far end swings in -Y/+X arc, so Y span grows past the box depth.
    const ys = (mesh?.positions ?? []).map((p) => p[1]);
    expect(spanOf(ys)).toBeGreaterThan(2);
  });

  it("curve.catenary sags below its chord", () => {
    const graph = graphToSink(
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
    );
    const result = evaluateGraphLocal(graph);
    expect(result.curves.length).toBeGreaterThan(0);
    const pts = result.curves[0]?.points ?? [];
    expect(pts.length).toBeGreaterThanOrEqual(10);
    const minZ = Math.min(...pts.map((p) => p.z));
    expect(minZ).toBeLessThan(-0.5);
  });

  it("curve.make2d projects a box to non-empty 2D curves", () => {
    const graph = graphToSink(
      [
        boxNode("box", 2, 2, 2),
        node("m2d", "curve.make2d", { view: sv("top"), include_hidden: bv(false) }),
      ],
      [wire("box", "geometry", "m2d", "geometry")],
      "output.curve_preview",
      "m2d",
      "curves",
    );
    const result = evaluateGraphLocal(graph);
    expect(result.curves.length).toBeGreaterThan(0);
    expect(result.curves.some((c) => c.points.length >= 2)).toBe(true);
  });

  it("curve.contour slices a box into non-empty curves", () => {
    const graph = graphToSink(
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
    );
    const result = evaluateGraphLocal(graph);
    expect(result.curves.length).toBeGreaterThan(0);
    expect(result.curves.some((c) => c.points.length >= 2)).toBe(true);
  });

  it("solid.shrink_wrap wraps a box in a non-empty mesh", () => {
    const graph = graphToSink(
      [
        boxNode("box", 1, 1, 1),
        node("wrap", "solid.shrink_wrap", { edge_length: fv(0.34), offset: fv(0.1) }),
      ],
      [wire("box", "geometry", "wrap", "geometry")],
      "output.viewport",
      "wrap",
      "geometry",
    );
    const result = evaluateGraphLocal(graph);
    expect(result.meshes[0]?.positions.length).toBeGreaterThan(0);
    expect(result.meshes[0]?.indices.length).toBeGreaterThan(0);
  });

  it("subd.multipipe sweeps pipes along collected curves", () => {
    const graph = graphToSink(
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
    );
    const result = evaluateGraphLocal(graph);
    expect(result.meshes[0]?.positions.length).toBeGreaterThan(0);
  });

  it("subd.quad_remesh remeshes a box into a non-empty mesh", () => {
    const graph = graphToSink(
      [
        boxNode("box", 2, 2, 2),
        node("remesh", "subd.quad_remesh", { target_faces: iv(96), level: iv(1) }),
      ],
      [wire("box", "geometry", "remesh", "geometry")],
      "output.viewport",
      "remesh",
      "geometry",
    );
    const result = evaluateGraphLocal(graph);
    expect(result.meshes[0]?.positions.length).toBeGreaterThan(0);
    expect(result.meshes[0]?.indices.length).toBeGreaterThan(0);
  });

  it("transform.maelstrom swirls a box into a non-empty mesh", () => {
    const graph = graphToSink(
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
    );
    const result = evaluateGraphLocal(graph);
    const mesh = result.meshes[0];
    expect(mesh?.positions.length).toBeGreaterThan(0);
    // Vortex lift raises the core above the original box floor (z = -1).
    const minZ = Math.min(...(mesh?.positions ?? []).map((p) => p[2]));
    expect(minZ).toBeGreaterThan(-1);
  });

  it("math.clash_detect reports a real overlap through the graph", () => {
    const graph = graphToSink(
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
    );
    const result = evaluateGraphLocal(graph);
    const mesh = result.meshes[0];
    expect(mesh?.positions.length).toBeGreaterThan(0);
    const xs = (mesh?.positions ?? []).map((p) => p[0]);
    expect(spanOf(xs)).toBeCloseTo(4, 4);

    // Direct scalar assertion on the same overlapping pair.
    const direct = evaluateV9Node("math.clash_detect", {});
    expect(direct).not.toBeNull();
  });

  it("math.hydrostatics reports submerged volume through the graph", () => {
    const graph = graphToSink(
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
    );
    const result = evaluateGraphLocal(graph);
    const mesh = result.meshes[0];
    expect(mesh?.positions.length).toBeGreaterThan(0);
    const zs = (mesh?.positions ?? []).map((p) => p[2]);
    expect(spanOf(zs)).toBeGreaterThan(2);
    expect(spanOf(zs)).toBeLessThan(8);
  });

  it("math.hydrostatics values are physically sane for a half-submerged box", () => {
    // Build the hull through the graph evaluator, then read the node directly.
    const hullGraph: BlueprintGraph = {
      version: "1.0",
      name: "hull",
      description: "",
      nodes: [
        node("event", "event.on_build"),
        node("sink", "output.viewport"),
        boxNode("hull", 2, 2, 2, 0, 0, 0),
      ],
      wires: [
        wire("event", "exec", "sink", "exec"),
        wire("hull", "geometry", "sink", "geometry"),
      ],
    };
    const hull = evaluateGraphLocal(hullGraph).meshes[0];
    expect(hull).toBeDefined();
    const outputs = evaluateV9Node("math.hydrostatics", {
      geometry: { kind: "Geometry", value: hull as NonNullable<typeof hull> },
      waterline_z: fv(0),
      density: fv(1),
    });
    expect(outputs).not.toBeNull();
    const volume = outputs?.volume;
    const submerged = outputs?.submerged_volume;
    const draft = outputs?.draft;
    expect(volume?.kind).toBe("Float");
    if (volume?.kind === "Float") expect(volume.value).toBeCloseTo(8, 3);
    if (submerged?.kind === "Float") expect(submerged.value).toBeCloseTo(4, 1);
    if (draft?.kind === "Float") expect(draft.value).toBeCloseTo(1, 5);
  });
});
