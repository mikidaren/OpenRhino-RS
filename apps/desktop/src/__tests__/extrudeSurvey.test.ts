import { expect, it } from "vitest";
import { bv, vecPin } from "../core/blueprint/catalog";
import { evaluateGraphLocal } from "../core/blueprint/localEval";
import { extrudeCurveLocal } from "../core/geometry/localOps";
import { toVec3, type Pt } from "../core/geometry/math";
import { extrudeCurveMesh } from "../core/geometry/meshBuilders";
import { hasClosedTriangleShell } from "../core/meshVolumeGate";
import type { CurveData, NodeInstance } from "../types/blueprint";

// @ts-expect-error -- Vite raw fixture shared with Rust solid.rs
import rawSquare from "../../../../crates/openrhino-geom/tests/fixtures/survey-square.json?raw";

const { x, y, side: d, height: rise }: Record<string, number> = JSON.parse(rawSquare);
const square: Pt[] = [[0,0,0], [d,0,0], [d,d,0], [0,d,0]];
const profile = (pts: Pt[]): CurveData => ({ kind: "Polyline", closed: true, points: pts.map(toVec3) });

function evaluate(kind: string, params: NodeInstance["params"]) {
  const graph = evaluateGraphLocal({
    version: "1.0", name: "Site column", description: "",
    nodes: [
      { id: "post", kind, position: [0,0], params },
      { id: "out", kind: "output.viewport", position: [1,0], params: {} },
    ],
    wires: [{ id: "edge", from_node: "post", from_pin: "geometry", to_node: "out", to_pin: "geometry" }],
  });
  expect(graph.diagnostics.map(d => d.message)).toEqual([]);
  expect(graph.meshes).toHaveLength(1);
  return graph.meshes[0];
}

for (const reverse of [false, true]) {
  const ring = reverse ? square.slice().reverse() : square;
  it.each([rise, -rise])(`keeps survey Blueprint Loft closed (reversed=${reverse}, height %i)`, height => {
    const section = (z: number) => profile(ring.map(([u,v]) => [x + u, y + v, z]));
    const mesh = evaluate("solid.loft_sections", {
      a: { kind: "Curve", value: section(0) }, b: { kind: "Curve", value: section(height) }, cap: bv(true),
    });
    expect(hasClosedTriangleShell(mesh)).toBe(true);
  });

  it.each([rise, -rise])(`keeps command and Blueprint shells oriented (reversed=${reverse}, height %i)`, height => {
    const site = profile(ring.map(([u,v]) => [x + u, y + v, 0]));
    const command = extrudeCurveLocal(site, height);
    const graphMesh = evaluate("solid.extrude", {
      curve: { kind: "Curve", value: site }, direction: vecPin(0,0,height), cap: bv(true),
    });
    expect(graphMesh.positions).toEqual(command.positions);
    expect(hasClosedTriangleShell(command)).toBe(true);
    const local = extrudeCurveLocal(profile(ring), height);
    expect(command.normals).toEqual(local.normals);
    expect(command.positions.map(([a,b,z]) => [a-x,b-y,z])).toEqual(local.positions);
  });
}

it("orients side walls in the projection perpendicular to a horizontal extrusion", () => {
  const vertical = profile(square.map(([u,v]) => [0, x + u, y + v]));
  const mesh = extrudeCurveMesh(vertical, { x: -3, y: 0, z: 0 }, true);
  expect(hasClosedTriangleShell(mesh)).toBe(true);
});
