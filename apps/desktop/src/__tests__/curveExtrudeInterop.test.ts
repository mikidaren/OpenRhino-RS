import { describe, expect, it } from "vitest";
import { bv, fv, sv, vecPin } from "../core/blueprint/catalog";
import { evaluateGraphLocal } from "../core/blueprint/localEval";
import { cloneMesh } from "../core/geometry/math";
import { makeBox } from "../core/geometry/meshBuilders";
import type {
  BlueprintGraph,
  EvaluationResult,
  NodeInstance,
  PinValue,
  TriMeshData,
  Vec3,
  Wire,
} from "../types/blueprint";

/**
 * Curve -> transform.move -> solid.extrude interop.
 *
 * Move declares its geometry pins as Geometry, but a Curve fed into Move must
 * come out as a translated Curve (still closed, still a Rectangle) so it can
 * feed Extrude's Curve input and produce a real solid at the translated
 * location. The pre-existing mesh paths through Move — a wired solid.box and
 * a geometry supplied directly on the Move node's geometry pin — must keep
 * translating meshes exactly as before, without mutating their source.
 */

/* ------------------------------------------------------------------ */
/* Mini-graph helpers (same pattern as blueprintParity.test.ts)        */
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
function makeGraph(name: string, nodes: NodeInstance[], wires: Wire[]): BlueprintGraph {
  return { version: "1.0", name, description: "", nodes, wires };
}

function errorsOf(res: EvaluationResult) {
  return res.diagnostics.filter((d) => d.severity === "error");
}

type Bbox = { min: [number, number, number]; max: [number, number, number] };

function boundingBox(mesh: TriMeshData): Bbox {
  expect(mesh.positions.length).toBeGreaterThan(0);
  const min: [number, number, number] = [Infinity, Infinity, Infinity];
  const max: [number, number, number] = [-Infinity, -Infinity, -Infinity];
  mesh.positions.forEach((p) => {
    for (let axis = 0; axis < 3; axis += 1) {
      min[axis] = Math.min(min[axis]!, p[axis]!);
      max[axis] = Math.max(max[axis]!, p[axis]!);
    }
  });
  return { min, max };
}

function expectBbox(mesh: TriMeshData, min: readonly number[], max: readonly number[]): void {
  const box = boundingBox(mesh);
  for (let axis = 0; axis < 3; axis += 1) {
    expect(box.min[axis], `bbox min axis ${axis}`).toBeCloseTo(min[axis]!, 5);
    expect(box.max[axis], `bbox max axis ${axis}`).toBeCloseTo(max[axis]!, 5);
  }
}

function expectFiniteNonemptyMesh(mesh: TriMeshData): void {
  expect(mesh.positions.length).toBeGreaterThan(0);
  expect(mesh.indices.length).toBeGreaterThanOrEqual(3);
  expect(mesh.indices.length % 3).toBe(0);
  expect(mesh.positions.every((p) => p.every((v) => Number.isFinite(v)))).toBe(true);
  expect(mesh.normals.every((n) => n.every((v) => Number.isFinite(v)))).toBe(true);
  expect(
    mesh.indices.every((i) => Number.isInteger(i) && i >= 0 && i < mesh.positions.length),
  ).toBe(true);
}

function hasPosition(mesh: TriMeshData, expected: readonly number[]): boolean {
  return mesh.positions.some((p) => p.every((v, axis) => Math.abs(v - expected[axis]!) < 1e-9));
}

/* ------------------------------------------------------------------ */
/* Shared geometry: asymmetric numbers so axis swaps cannot pass       */
/* ------------------------------------------------------------------ */

const RECT_CENTER: Vec3 = { x: 1, y: 2, z: 3 };
const RECT_WIDTH = 6;
const RECT_DEPTH = 4;
const MOVE_OFFSET: Vec3 = { x: 10, y: -5, z: 2 };
const EXTRUDE_DIR: Vec3 = { x: 0, y: 0, z: 7 };

const ORIGINAL_POINTS: Vec3[] = [
  { x: -2, y: 0, z: 3 },
  { x: 4, y: 0, z: 3 },
  { x: 4, y: 4, z: 3 },
  { x: -2, y: 4, z: 3 },
];
const MOVED_POINTS: Vec3[] = ORIGINAL_POINTS.map((p) => ({
  x: p.x + MOVE_OFFSET.x,
  y: p.y + MOVE_OFFSET.y,
  z: p.z + MOVE_OFFSET.z,
}));
// Translated footprint extruded 7 units along +Z.
const SOLID_MIN = [8, -5, 5];
const SOLID_MAX = [14, -1, 12];

function rectangleNode(): NodeInstance {
  return node("rect", "curve.rectangle", {
    center: vecPin(RECT_CENTER.x, RECT_CENTER.y, RECT_CENTER.z),
    width: fv(RECT_WIDTH),
    depth: fv(RECT_DEPTH),
  });
}
function moveNode(): NodeInstance {
  return node("move", "transform.move", {
    offset: vecPin(MOVE_OFFSET.x, MOVE_OFFSET.y, MOVE_OFFSET.z),
  });
}

/** Rectangle curve -> Move geometry -> Extrude curve -> Viewport. */
function buildExtrudeGraph(): BlueprintGraph {
  return makeGraph(
    "curve-extrude-interop",
    [
      rectangleNode(),
      moveNode(),
      node("extrude", "solid.extrude", {
        direction: vecPin(EXTRUDE_DIR.x, EXTRUDE_DIR.y, EXTRUDE_DIR.z),
        cap: bv(true),
      }),
      node("viewport", "output.viewport", {
        name: sv("MovedExtrude"),
        layer: sv("Interop"),
      }),
    ],
    [
      wire("rect", "curve", "move", "geometry"),
      wire("move", "geometry", "extrude", "curve"),
      wire("extrude", "geometry", "viewport", "geometry"),
    ],
  );
}

/** Rectangle -> Move only, so the moved profile itself previews as a curve. */
function buildProfileGraph(): BlueprintGraph {
  return makeGraph(
    "curve-move-profile",
    [rectangleNode(), moveNode()],
    [wire("rect", "curve", "move", "geometry")],
  );
}

function buildRectangleOnlyGraph(): BlueprintGraph {
  return makeGraph("rectangle-only", [rectangleNode()], []);
}

/* ------------------------------------------------------------------ */
/* Main chain                                                          */
/* ------------------------------------------------------------------ */

describe("Rectangle curve -> transform.move geometry -> solid.extrude curve -> output.viewport", () => {
  it("emits an actual finite nonempty solid whose bounding box sits at the translated location", () => {
    const result = evaluateGraphLocal(buildExtrudeGraph());

    expect(errorsOf(result)).toHaveLength(0);
    expect(result.meshes).toHaveLength(1);
    expect(result.curves).toHaveLength(0);

    const mesh = result.meshes[0]!;
    expect(mesh.name).toBe("MovedExtrude");
    expect(mesh.id.startsWith("gh-preview::")).toBe(false);
    expectFiniteNonemptyMesh(mesh);
    expectBbox(mesh, SOLID_MIN, SOLID_MAX);

    // Every translated profile corner is a real vertex on both cap planes,
    // and the profile centre is present as the cap-fan centre.
    for (const corner of MOVED_POINTS) {
      expect(hasPosition(mesh, [corner.x, corner.y, corner.z]), `bottom ${JSON.stringify(corner)}`).toBe(true);
      expect(
        hasPosition(mesh, [corner.x, corner.y, corner.z + EXTRUDE_DIR.z]),
        `top ${JSON.stringify(corner)}`,
      ).toBe(true);
    }
    expect(hasPosition(mesh, [11, -3, 5])).toBe(true);
    expect(hasPosition(mesh, [11, -3, 12])).toBe(true);
  });

  it("keeps the moved profile closed: a Rectangle, translated point-for-point", () => {
    const result = evaluateGraphLocal(buildProfileGraph());
    expect(errorsOf(result)).toHaveLength(0);

    const original = result.curves.find((c) => c.id?.startsWith("gh-preview-crv::rect::"));
    const moved = result.curves.find((c) => c.id?.startsWith("gh-preview-crv::move::"));
    expect(original).toBeTruthy();
    expect(moved).toBeTruthy();

    expect(original!.points).toEqual(ORIGINAL_POINTS);
    expect(moved!.closed).toBe(true);
    expect(moved!.kind).toBe("Rectangle");
    expect(moved!.points).toEqual(MOVED_POINTS);
    // Each moved point is exactly its source point plus the Move offset.
    moved!.points.forEach((p, i) => {
      expect(p.x - original!.points[i]!.x).toBe(MOVE_OFFSET.x);
      expect(p.y - original!.points[i]!.y).toBe(MOVE_OFFSET.y);
      expect(p.z - original!.points[i]!.z).toBe(MOVE_OFFSET.z);
    });
  });

  it("does not mutate the source rectangle or the graph being evaluated", () => {
    const graph = buildExtrudeGraph();
    const graphBefore = JSON.stringify(graph);

    const result = evaluateGraphLocal(graph);
    expect(errorsOf(result)).toHaveLength(0);
    expect(JSON.stringify(graph)).toBe(graphBefore);

    // The un-moved Rectangle still evaluates to its original corners after
    // the moved evaluation ran.
    const after = evaluateGraphLocal(buildRectangleOnlyGraph());
    expect(errorsOf(after)).toHaveLength(0);
    expect(after.curves).toHaveLength(1);
    expect(after.curves[0]!.closed).toBe(true);
    expect(after.curves[0]!.points).toEqual(ORIGINAL_POINTS);
  });

  it("survives a save/reopen round-trip via JSON stringify/parse", () => {
    const graph = buildExtrudeGraph();
    const saved = JSON.stringify(graph);
    expect(saved).toContain("curve.rectangle");
    expect(saved).toContain("transform.move");
    expect(saved).toContain("solid.extrude");
    expect(saved).toContain("output.viewport");

    const reopened = JSON.parse(saved) as BlueprintGraph;
    expect(reopened).toEqual(graph);

    const result = evaluateGraphLocal(reopened);
    expect(errorsOf(result)).toHaveLength(0);
    expect(result.meshes).toHaveLength(1);
    expectFiniteNonemptyMesh(result.meshes[0]!);
    expectBbox(result.meshes[0]!, SOLID_MIN, SOLID_MAX);
  });
});

/* ------------------------------------------------------------------ */
/* Existing mesh Move paths, unchanged                                 */
/* ------------------------------------------------------------------ */

const MESH_OFFSET: Vec3 = { x: 5, y: -2, z: 1 };
// solid.box 2 x 3 x 4 centred at (0, 0, 2).
const BOX_MIN = [-1, -1.5, 0];
const BOX_MAX = [1, 1.5, 4];
const MOVED_BOX_MIN = BOX_MIN.map((v, axis) => v + [MESH_OFFSET.x, MESH_OFFSET.y, MESH_OFFSET.z][axis]!);
const MOVED_BOX_MAX = BOX_MAX.map((v, axis) => v + [MESH_OFFSET.x, MESH_OFFSET.y, MESH_OFFSET.z][axis]!);

function boxNode(): NodeInstance {
  return node("box", "solid.box", {
    width: fv(2),
    depth: fv(3),
    height: fv(4),
    center: vecPin(0, 0, 2),
  });
}

function expectMovedMesh(result: EvaluationResult, name: string): TriMeshData {
  expect(errorsOf(result)).toHaveLength(0);
  expect(result.meshes).toHaveLength(1);
  const mesh = result.meshes[0]!;
  expect(mesh.name).toBe(name);
  expectFiniteNonemptyMesh(mesh);
  expectBbox(mesh, MOVED_BOX_MIN, MOVED_BOX_MAX);
  return mesh;
}

describe("existing transform.move mesh cases unchanged", () => {
  it("wired mesh Move (solid.box -> Move -> output.viewport) still translates the mesh", () => {
    // Baseline: the same box sent straight to the viewport.
    const baseline = evaluateGraphLocal(
      makeGraph(
        "box-baseline",
        [boxNode(), node("viewport", "output.viewport", { name: sv("Box") })],
        [wire("box", "geometry", "viewport", "geometry")],
      ),
    );
    expect(errorsOf(baseline)).toHaveLength(0);
    expect(baseline.meshes).toHaveLength(1);
    expectBbox(baseline.meshes[0]!, BOX_MIN, BOX_MAX);

    const graph = makeGraph(
      "mesh-move",
      [
        boxNode(),
        node("move", "transform.move", {
          offset: vecPin(MESH_OFFSET.x, MESH_OFFSET.y, MESH_OFFSET.z),
        }),
        node("viewport", "output.viewport", { name: sv("MovedBox") }),
      ],
      [
        wire("box", "geometry", "move", "geometry"),
        wire("move", "geometry", "viewport", "geometry"),
      ],
    );
    const graphBefore = JSON.stringify(graph);
    const mesh = expectMovedMesh(evaluateGraphLocal(graph), "MovedBox");

    // Translation only: same spans as the baseline box, graph untouched.
    const box = boundingBox(mesh);
    const baselineBox = boundingBox(baseline.meshes[0]!);
    for (let axis = 0; axis < 3; axis += 1) {
      expect(box.max[axis]! - box.min[axis]!).toBeCloseTo(baselineBox.max[axis]! - baselineBox.min[axis]!, 5);
    }
    expect(JSON.stringify(graph)).toBe(graphBefore);
  });

  it("input-geometry Move (geometry supplied on the Move pin) still translates and does not mutate its source", () => {
    const source = makeBox(2, 3, 4, { x: 0, y: 0, z: 2 });
    // cloneMesh (not a JSON round-trip) so -0 normal components survive the snapshot.
    const sourceBefore = cloneMesh(source);
    expectBbox(source, BOX_MIN, BOX_MAX);

    // No wire into move.geometry: the geometry arrives as the pin value.
    const graph = makeGraph(
      "mesh-move-input-geometry",
      [
        node("move", "transform.move", {
          geometry: { kind: "Geometry", value: source },
          offset: vecPin(MESH_OFFSET.x, MESH_OFFSET.y, MESH_OFFSET.z),
        }),
        node("viewport", "output.viewport", { name: sv("InputMovedBox") }),
      ],
      [wire("move", "geometry", "viewport", "geometry")],
    );

    const mesh = expectMovedMesh(evaluateGraphLocal(graph), "InputMovedBox");

    // Source mesh is byte-for-byte the mesh that was handed in, and the
    // result owns fresh position arrays rather than aliasing the source.
    expect(source).toEqual(sourceBefore);
    expectBbox(source, BOX_MIN, BOX_MAX);
    expect(mesh.positions).not.toBe(source.positions);
    const firstSource = source.positions[0]!;
    const firstMoved = mesh.positions[0]!;
    expect(firstMoved[0]! - firstSource[0]!).toBeCloseTo(MESH_OFFSET.x, 5);
    expect(firstMoved[1]! - firstSource[1]!).toBeCloseTo(MESH_OFFSET.y, 5);
    expect(firstMoved[2]! - firstSource[2]!).toBeCloseTo(MESH_OFFSET.z, 5);
  });
});
