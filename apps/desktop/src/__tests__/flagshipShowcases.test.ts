/**
 * Flagship showcases (new built-in ids: `tidal_hall`, `sky_terraces`).
 *
 * Runtime regression tests only: both graphs are evaluated with the real
 * browser evaluator (`evaluateGraphLocal`), gallery registration is checked
 * through the exported `SHOWCASE_GALLERY_ITEMS`, and slider behaviour is
 * proven by mutating graph parameters and re-evaluating — no source-text
 * assertions. Slider nodes are discovered from the graph wires at runtime,
 * so the tests do not depend on internal node ids or labels.
 */
import { describe, expect, it } from "vitest";
import { fv } from "../core/blueprint/catalog";
import { evaluateGraphLocal } from "../core/blueprint/localEval";
import { getShowcaseBlueprint } from "../core/blueprint/showcase";
import type { ShowcaseId } from "../core/blueprint/showcase";
import { SHOWCASE_GALLERY_ITEMS } from "../components/ShowcaseGalleryModal";
import type {
  BlueprintGraph,
  EvaluationResult,
  NodeInstance,
  TriMeshData,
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

/**
 * Deliberately conservative floors for "substantial": far below the tens of
 * metres / thousands of vertices expected of a flagship building graph, but
 * well above a placeholder or single-primitive stub.
 */
const MIN_VISIBLE_MESHES = 3;
const MIN_VISIBLE_VERTICES = 120;
const MIN_SPAN_X = 5;
const MIN_SPAN_Y = 3;
const MIN_SPAN_Z = 3;

/** A slider move must move real vertices, not just flip a rounding error. */
const MIN_CHANGED_POSITIONS = 4;
const MIN_COORDINATE_DELTA = 1e-3;
/** Bound the re-evaluation attempts per showcase (first working slider wins). */
const MAX_ALTERED_EVALUATIONS = 4;

function blueprintFor(id: string): BlueprintGraph {
  // Cast through `unknown` so this file compiles against the documented ids
  // even while the `ShowcaseId` union is being extended.
  const graph = getShowcaseBlueprint(id as unknown as ShowcaseId);
  expect(graph, `getShowcaseBlueprint("${id}") must return a graph`).toBeDefined();
  return graph;
}

/* ------------------------------------------------------------------ */
/* Geometry helpers                                                    */
/* ------------------------------------------------------------------ */

function errorMessages(result: EvaluationResult): string[] {
  return result.diagnostics
    .filter((d) => d.severity === "error")
    .map((d) => `${d.node_id ?? "<graph>"}: ${d.message}`);
}

function expectNoErrors(result: EvaluationResult, context: string): void {
  expect(errorMessages(result), context).toEqual([]);
}

/**
 * Meshes the app actually renders: explicit `output.viewport` meshes and
 * Grasshopper live-preview meshes both reach the viewport, so both count.
 * Empty shells (no faces) do not.
 */
function visibleMeshes(result: EvaluationResult): TriMeshData[] {
  return result.meshes.filter((m) => m.positions.length > 0 && m.indices.length > 0);
}

function expectMeshFinite(mesh: TriMeshData): void {
  const label = mesh.id || mesh.name || "<unnamed mesh>";
  expect(mesh.positions.length, label).toBeGreaterThan(0);
  expect(mesh.indices.length, label).toBeGreaterThan(0);
  expect(
    mesh.positions.every((p) => Number.isFinite(p[0]) && Number.isFinite(p[1]) && Number.isFinite(p[2])),
    `${label} positions must be finite`,
  ).toBe(true);
  expect(
    mesh.indices.every((i) => Number.isInteger(i) && i >= 0 && i < mesh.positions.length),
    `${label} indices must address real vertices`,
  ).toBe(true);
  if (mesh.normals.length > 0) {
    expect(mesh.normals.every((n) => Number.isFinite(n[0]) && Number.isFinite(n[1]) && Number.isFinite(n[2])), `${label} normals`).toBe(true);
  }
  if (mesh.vertexColors && mesh.vertexColors.length > 0) {
    expect(
      mesh.vertexColors.every((c) => Number.isFinite(c[0]) && Number.isFinite(c[1]) && Number.isFinite(c[2])),
      `${label} vertex colors`,
    ).toBe(true);
  }
}

interface BoundsSummary {
  vertexCount: number;
  min: [number, number, number];
  max: [number, number, number];
  span: [number, number, number];
}

function boundsOf(meshes: TriMeshData[]): BoundsSummary {
  const min: [number, number, number] = [Infinity, Infinity, Infinity];
  const max: [number, number, number] = [-Infinity, -Infinity, -Infinity];
  let vertexCount = 0;
  for (const mesh of meshes) {
    for (const p of mesh.positions) {
      vertexCount += 1;
      if (p[0] < min[0]) min[0] = p[0];
      if (p[1] < min[1]) min[1] = p[1];
      if (p[2] < min[2]) min[2] = p[2];
      if (p[0] > max[0]) max[0] = p[0];
      if (p[1] > max[1]) max[1] = p[1];
      if (p[2] > max[2]) max[2] = p[2];
    }
  }
  return {
    vertexCount,
    min,
    max,
    span: [max[0] - min[0], max[1] - min[1], max[2] - min[2]],
  };
}

function keyedMeshes(meshes: TriMeshData[]): Map<string, TriMeshData> {
  const counts = new Map<string, number>();
  const keyed = new Map<string, TriMeshData>();
  for (const mesh of meshes) {
    const base = `${mesh.id}|${mesh.name}`;
    const occurrence = counts.get(base) ?? 0;
    counts.set(base, occurrence + 1);
    keyed.set(`${base}|${occurrence}`, mesh);
  }
  return keyed;
}

interface GeometryChange {
  changedPositions: number;
  maxCoordinateDelta: number;
}

/** Vertex-level diff between two visible-mesh sets, aligned by mesh id/name. */
function geometryChange(before: TriMeshData[], after: TriMeshData[]): GeometryChange {
  const beforeKeyed = keyedMeshes(before);
  const afterKeyed = keyedMeshes(after);
  let changedPositions = 0;
  let maxCoordinateDelta = 0;

  for (const [key, meshBefore] of beforeKeyed) {
    const meshAfter = afterKeyed.get(key);
    if (!meshAfter) {
      changedPositions += meshBefore.positions.length;
      continue;
    }
    if (meshAfter.positions.length !== meshBefore.positions.length) {
      changedPositions += Math.abs(meshAfter.positions.length - meshBefore.positions.length);
    }
    const comparable = Math.min(meshBefore.positions.length, meshAfter.positions.length);
    for (let i = 0; i < comparable; i += 1) {
      const a = meshBefore.positions[i]!;
      const b = meshAfter.positions[i]!;
      const delta = Math.max(Math.abs(a[0] - b[0]), Math.abs(a[1] - b[1]), Math.abs(a[2] - b[2]));
      if (delta > maxCoordinateDelta) maxCoordinateDelta = delta;
      if (delta > 1e-4) changedPositions += 1;
    }
  }
  for (const [key, meshAfter] of afterKeyed) {
    if (!beforeKeyed.has(key)) changedPositions += meshAfter.positions.length;
  }
  return { changedPositions, maxCoordinateDelta };
}

function positionsFinite(meshes: TriMeshData[]): boolean {
  return meshes.every((m) => m.positions.every((p) => Number.isFinite(p[0]) && Number.isFinite(p[1]) && Number.isFinite(p[2])));
}

/* ------------------------------------------------------------------ */
/* Float-slider helpers                                                */
/* ------------------------------------------------------------------ */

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

/**
 * Candidate replacement values for a slider: prefer the far end of its
 * declared range (largest possible effect), then the midpoint. Falls back
 * to scaled/shifted values when no usable range is declared.
 */
function sliderTargetCandidates(node: NodeInstance): number[] {
  const value = numericParam(node, "value");
  if (value === undefined || !Number.isFinite(value)) return [];
  const min = numericParam(node, "min");
  const max = numericParam(node, "max");
  const candidates: number[] = [];
  const push = (candidate: number): void => {
    if (
      Number.isFinite(candidate) &&
      Math.abs(candidate - value) > 1e-9 &&
      !candidates.some((c) => Math.abs(c - candidate) <= 1e-9)
    ) {
      candidates.push(candidate);
    }
  };

  if (min !== undefined && max !== undefined && Number.isFinite(min) && Number.isFinite(max) && max > min) {
    push(value - min >= max - value ? min : max);
    push((min + max) / 2);
  } else {
    push(value === 0 ? 1 : value * 2);
    push(value + 1);
    push(value === 0 ? -1 : value / 2);
  }
  return candidates;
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
/* Registry: new ids added, originals untouched                        */
/* ------------------------------------------------------------------ */

describe("flagship showcases — gallery registry", () => {
  it("exposes exactly 20 unique gallery items: the 18 originals plus tidal_hall and sky_terraces", () => {
    expect(SHOWCASE_GALLERY_ITEMS).toHaveLength(20);
    const ids = SHOWCASE_GALLERY_ITEMS.map((item) => item.id);
    expect(new Set(ids).size).toBe(20);
    for (const original of ORIGINAL_SHOWCASE_IDS) {
      expect(ids, `original showcase "${original}" must remain in the gallery`).toContain(original);
    }
    for (const flagship of NEW_SHOWCASE_IDS) {
      expect(ids, `new showcase "${flagship}" must be registered in the gallery`).toContain(flagship);
    }
  });

  it("gives both flagship gallery items complete bilingual metadata", () => {
    for (const id of NEW_SHOWCASE_IDS) {
      const item = SHOWCASE_GALLERY_ITEMS.find((candidate) => candidate.id === id);
      expect(item, `gallery item "${id}"`).toBeDefined();
      expect(item!.titleZh, id).toBeTruthy();
      expect(item!.titleEn, id).toBeTruthy();
      expect(item!.descZh, id).toBeTruthy();
      expect(item!.descEn, id).toBeTruthy();
      expect(item!.category, id).toBeTruthy();
      expect(item!.tags.length, id).toBeGreaterThan(0);
      expect(item!.tags.every((tag) => tag.trim().length > 0), id).toBe(true);
    }
  });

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

/* ------------------------------------------------------------------ */
/* Runtime evaluation + slider-driven geometry, per flagship           */
/* ------------------------------------------------------------------ */

describe("flagship showcases — local evaluation", () => {
  for (const id of NEW_SHOWCASE_IDS) {
    it(`${id} evaluates via localEval to substantial, finite visible geometry with no errors`, () => {
      const graph = blueprintFor(id);
      const result = evaluateGraphLocal(graph);

      expectNoErrors(result, `${id} must evaluate without error diagnostics`);

      const visible = visibleMeshes(result);
      expect(visible.length, `${id} visible mesh count`).toBeGreaterThanOrEqual(MIN_VISIBLE_MESHES);
      for (const mesh of visible) expectMeshFinite(mesh);
      expect(
        result.curves.every((c) => c.points.every((p) => Number.isFinite(p.x) && Number.isFinite(p.y) && Number.isFinite(p.z))),
        `${id} curve points must be finite`,
      ).toBe(true);

      const bounds = boundsOf(visible);
      expect(
        [...bounds.min, ...bounds.max].every((v) => Number.isFinite(v)),
        `${id} bounds must be finite (min=${bounds.min}, max=${bounds.max})`,
      ).toBe(true);
      expect(bounds.vertexCount, `${id} visible vertex count`).toBeGreaterThanOrEqual(MIN_VISIBLE_VERTICES);
      expect(bounds.span[0], `${id} X span (min ${bounds.min[0]} .. max ${bounds.max[0]})`).toBeGreaterThanOrEqual(MIN_SPAN_X);
      expect(bounds.span[1], `${id} Y span (min ${bounds.min[1]} .. max ${bounds.max[1]})`).toBeGreaterThanOrEqual(MIN_SPAN_Y);
      expect(bounds.span[2], `${id} Z span (min ${bounds.min[2]} .. max ${bounds.max[2]})`).toBeGreaterThanOrEqual(MIN_SPAN_Z);
    });

    it(`${id} has a connected input.float_slider that really changes visible geometry`, () => {
      const graph = blueprintFor(id);
      const sliders = connectedFloatSliders(graph);
      expect(
        sliders.length,
        `${id} must wire at least one input.float_slider (found nodes: ${graph.nodes.map((n) => n.kind).join(", ")})`,
      ).toBeGreaterThan(0);

      const baselineResult = evaluateGraphLocal(graph);
      expectNoErrors(baselineResult, `${id} baseline evaluation`);
      const baselineVisible = visibleMeshes(baselineResult);
      expect(baselineVisible.length, `${id} baseline visible meshes`).toBeGreaterThan(0);

      const attempts: string[] = [];
      let proof:
        | { sliderId: string; from: number; to: number; changedPositions: number; maxCoordinateDelta: number }
        | undefined;
      let alteredEvaluations = 0;

      for (const slider of sliders) {
        if (proof || alteredEvaluations >= MAX_ALTERED_EVALUATIONS) break;
        const from = numericParam(slider, "value")!;
        for (const target of sliderTargetCandidates(slider)) {
          if (proof || alteredEvaluations >= MAX_ALTERED_EVALUATIONS) break;
          alteredEvaluations += 1;

          const alteredGraph = graphWithSliderValue(graph, slider.id, target);
          // The mutation happens on the clone; the baseline graph is untouched.
          const baselineSlider = graph.nodes.find((n) => n.id === slider.id);
          expect(numericParam(baselineSlider!, "value"), `${id} baseline slider "${slider.id}" must not be mutated`).toBe(from);

          const alteredResult = evaluateGraphLocal(alteredGraph);
          const alteredVisible = visibleMeshes(alteredResult);
          const change = geometryChange(baselineVisible, alteredVisible);
          const errors = errorMessages(alteredResult);
          attempts.push(
            `${slider.id}: ${from} -> ${target} visible=${alteredVisible.length} changedPositions=${change.changedPositions} maxDelta=${change.maxCoordinateDelta.toFixed(4)} errors=${errors.length}`,
          );

          if (
            errors.length === 0 &&
            alteredVisible.length > 0 &&
            positionsFinite(alteredVisible) &&
            change.changedPositions >= MIN_CHANGED_POSITIONS &&
            change.maxCoordinateDelta > MIN_COORDINATE_DELTA
          ) {
            proof = {
              sliderId: slider.id,
              from,
              to: target,
              changedPositions: change.changedPositions,
              maxCoordinateDelta: change.maxCoordinateDelta,
            };
          }
        }
      }

      expect(
        proof,
        `${id}: no connected input.float_slider changed visible geometry when its graph parameter was moved. Attempts: ${attempts.join("; ") || "none"}`,
      ).toBeDefined();
      expect(proof!.changedPositions, `${id} via "${proof!.sliderId}"`).toBeGreaterThanOrEqual(MIN_CHANGED_POSITIONS);
      expect(proof!.maxCoordinateDelta, `${id} via "${proof!.sliderId}"`).toBeGreaterThan(MIN_COORDINATE_DELTA);
    });
  }
});
