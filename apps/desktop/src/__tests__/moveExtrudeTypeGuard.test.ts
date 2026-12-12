/**
 * transform.move preserves its input's runtime payload kind: a solid fed
 * through Move comes out as mesh Geometry, a Curve comes out as a Curve.
 * The wire editor permits Move -> Extrude for both, so solid.extrude must
 * guard the actual PinValue kind it receives:
 *  - Geometry/GeometryList (mesh) -> explicit error diagnostic, no geometry
 *    (previously pinCurve silently coerced it to an empty curve and Extrude
 *    emitted a silently-empty shape).
 *  - CurveList -> warning that it is unsupported, instead of silently
 *    extruding the first curve in the list.
 *  - a genuine Curve (e.g. Rectangle -> Move -> Extrude) still extrudes.
 */
import { describe, expect, it } from "vitest";
import { bv, fv, vecPin } from "../core/blueprint/catalog";
import { evaluateGraphLocal } from "../core/blueprint/localEval";
import type {
  BlueprintGraph,
  CurveData,
  NodeInstance,
  PinValue,
  Wire,
} from "../types/blueprint";

/* ------------------------------------------------------------------ */
/* Mini-graph helpers (same shape as grasshopperLivePreview.test.ts)   */
/* ------------------------------------------------------------------ */

let wireSeq = 0;
function node(
  id: string,
  kind: string,
  params: Record<string, PinValue> = {},
): NodeInstance {
  return { id, kind, position: [0, 0], params, label: null };
}
function wire(fromNode: string, fromPin: string, toNode: string, toPin: string): Wire {
  wireSeq += 1;
  return { id: `w${wireSeq}`, from_node: fromNode, from_pin: fromPin, to_node: toNode, to_pin: toPin };
}
function makeGraph(nodes: NodeInstance[], wires: Wire[] = []): BlueprintGraph {
  return { version: "1.0", name: "move-extrude-type-guard", description: "", nodes, wires };
}

function rectangleCurve(width: number, depth: number): CurveData {
  const hw = width / 2;
  const hd = depth / 2;
  return {
    points: [
      { x: -hw, y: -hd, z: 0 },
      { x: hw, y: -hd, z: 0 },
      { x: hw, y: hd, z: 0 },
      { x: -hw, y: hd, z: 0 },
    ],
    closed: true,
    kind: "Rectangle",
  };
}

const extrudeParams = { direction: vecPin(0, 0, 3), cap: bv(true) };

describe("solid.extrude input kind guard (Move -> Extrude)", () => {
  it("errors and produces no geometry when Move outputs mesh Geometry (solid -> Move -> Extrude)", () => {
    const graph = makeGraph(
      [
        node("box", "solid.box", { width: fv(2), depth: fv(2), height: fv(2) }),
        node("move", "transform.move", { offset: vecPin(5, 0, 0) }),
        node("extrude", "solid.extrude", { ...extrudeParams }),
      ],
      [
        wire("box", "geometry", "move", "geometry"),
        wire("move", "geometry", "extrude", "curve"),
      ],
    );

    const res = evaluateGraphLocal(graph);

    // The upstream solid/Move still preview normally ...
    expect(res.meshes.some((m) => m.id.startsWith("gh-preview::move::"))).toBe(true);

    // ... but Extrude must reject the mesh Geometry with an explicit error.
    const errors = res.diagnostics.filter(
      (d) => d.node_id === "extrude" && d.severity === "error",
    );
    expect(errors.length).toBeGreaterThanOrEqual(1);
    expect(errors[0]?.message).toMatch(/solid\.extrude/);
    expect(errors[0]?.message).toMatch(/Geometry/);
    expect(errors[0]?.message).toMatch(/Curve/);

    // No (invalid or silently empty) shape is emitted for the Extrude node.
    expect(res.meshes.some((m) => m.id.startsWith("gh-preview::extrude::"))).toBe(false);
  });

  it("still extrudes a genuine Curve passed through Move (Rectangle -> Move -> Extrude)", () => {
    const graph = makeGraph(
      [
        node("rect", "curve.rectangle", { width: fv(4), depth: fv(3) }),
        node("move", "transform.move", { offset: vecPin(1, 2, 0) }),
        node("extrude", "solid.extrude", { ...extrudeParams }),
      ],
      [
        wire("rect", "curve", "move", "geometry"),
        wire("move", "geometry", "extrude", "curve"),
      ],
    );

    const res = evaluateGraphLocal(graph);

    expect(res.diagnostics.filter((d) => d.severity === "error")).toHaveLength(0);
    expect(
      res.diagnostics.some((d) => d.node_id === "extrude"),
    ).toBe(false);

    const extruded = res.meshes.find((m) => m.id.startsWith("gh-preview::extrude::"));
    expect(extruded).toBeDefined();
    expect(extruded?.positions.length).toBeGreaterThan(0);
    expect(extruded?.indices.length).toBeGreaterThan(0);
    expect(extruded?.positions.every((p) => p.every(Number.isFinite))).toBe(true);
    const zs = extruded?.positions.map((p) => p[2]) ?? [];
    expect(Math.max(...zs) - Math.min(...zs)).toBeCloseTo(3, 5);
  });

  it("warns that CurveList is unsupported instead of silently extruding the first curve", () => {
    const graph = makeGraph([
      node("extrude", "solid.extrude", {
        curve: {
          kind: "CurveList",
          value: [rectangleCurve(4, 3), rectangleCurve(2, 2)],
        } satisfies PinValue,
        ...extrudeParams,
      }),
    ]);

    const res = evaluateGraphLocal(graph);

    const warnings = res.diagnostics.filter(
      (d) => d.node_id === "extrude" && d.severity === "warning",
    );
    expect(warnings.length).toBeGreaterThanOrEqual(1);
    expect(warnings[0]?.message).toMatch(/CurveList/);
    expect(warnings[0]?.message).toMatch(/not supported/);

    // A warning, not an error — and the first curve is not silently extruded.
    expect(
      res.diagnostics.some((d) => d.node_id === "extrude" && d.severity === "error"),
    ).toBe(false);
    expect(res.meshes.some((m) => m.id.startsWith("gh-preview::extrude::"))).toBe(false);
  });
});
