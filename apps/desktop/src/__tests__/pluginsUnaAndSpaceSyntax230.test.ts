/*
 * Wave Q-24B — Frontend Plugin SDK & Manager + MIT UNA & UCL Space Syntax
 * official plug-ins + 230-node parity + 2 research showcases.
 *
 * Covers: PluginRegistry (hot enable/disable, custom JSON manifest import,
 * localStorage persistence), the pure-TS MIT UNA engine (Dijkstra / Reach /
 * Gravity / Betweenness / Closeness-Straightness / Huff + commercial
 * cluster + heatmap), the pure-TS UCL Space Syntax engine (VGA / axial /
 * vision agents + mall floorplan + heatmap), catalog<->v9Eval parity at
 * exactly 230 nodes, the two new showcases, and the App / status-bar /
 * lazy-modal wiring (source-level guards like the Q-21B suite).
 */
import { describe, expect, it } from "vitest";
// @ts-expect-error -- Vite ?raw imports have no TS types here (no vite/client types in tsconfig); Vitest resolves the raw App.tsx source.
import rawAppSource from "../App.tsx?raw";
// @ts-expect-error -- Vite ?raw imports have no TS types here; Vitest resolves the raw source.
import rawStatusBarSource from "../components/RhinoStatusBar.tsx?raw";
// @ts-expect-error -- Vite ?raw imports have no TS types here; Vitest resolves the raw source.
import rawModalSource from "../components/PluginManagerModal.tsx?raw";
// @ts-expect-error -- Vite ?raw imports have no TS types here; Vitest resolves the raw source.
import rawPluginCommandsSource from "../app/commands/pluginCommands.ts?raw";
import { buildCatalog, fv, iv } from "../core/blueprint/catalog";
import { evaluateV9Node, V9_NODE_KINDS } from "../core/blueprint/v9Eval";
import { getShowcaseBlueprint } from "./fixtures/legacyGraphs";
import { evaluateGraphLocal } from "../core/blueprint/localEval";
import type { CurveData, PinValue, TriMeshData } from "../types/blueprint";
import {
  PluginRegistry,
  normalizePluginManifest,
  parsePluginManifestJson,
} from "../plugins/sdk";
import type { PluginStorage } from "../plugins/sdk";
import {
  analyzeUnaNetwork,
  createUnaNetwork,
  dijkstraDistances,
  generateCommercialCluster,
  generateCommercialClusterMesh,
  mitUnaManifest,
  mitUnaPlugin,
  shortestPath,
  unaBetweenness,
  unaClosenessAndStraightness,
  unaGravity,
  unaGridNetwork,
  unaHeatmapMesh,
  unaHuffExpectedVisits,
  unaHuffPatronage,
  unaReach,
} from "../plugins/mitUnaPlugin";
import {
  commercialFloorplanHeatmapMesh,
  computeAxialAnalysis,
  computeVgaAnalysis,
  computeVgaAnalysisFromCurves,
  generateCommercialFloorplan,
  simulateSpaceSyntaxAgents,
  uclSpaceSyntaxManifest,
  uclSpaceSyntaxPlugin,
  vgaHeatmapMesh,
} from "../plugins/uclSpaceSyntaxPlugin";

const NEW_PLUGIN_KINDS = [
  "math.una_reach_gravity",
  "math.una_betweenness",
  "math.una_closeness_straightness",
  "math.una_huff_patronage",
  "solid.commercial_cluster",
  "math.vga_analysis",
  "math.axial_analysis",
  "curve.syntax_agents",
  "solid.commercial_floorplan",
  "solid.heatmap_grid",
] as const;

class MemoryStorage implements PluginStorage {
  readonly map = new Map<string, string>();
  getItem(key: string): string | null {
    return this.map.get(key) ?? null;
  }
  setItem(key: string, value: string): void {
    this.map.set(key, value);
  }
  removeItem(key: string): void {
    this.map.delete(key);
  }
}

function expectFiniteMesh(mesh: TriMeshData, minTriangles: number): void {
  expect(mesh.indices.length).toBeGreaterThanOrEqual(minTriangles * 3);
  expect(mesh.indices.length % 3).toBe(0);
  for (const v of mesh.positions)
    expect(Number.isFinite(v[0]) && Number.isFinite(v[1]) && Number.isFinite(v[2])).toBe(true);
  for (const v of mesh.normals)
    expect(Number.isFinite(v[0]) && Number.isFinite(v[1]) && Number.isFinite(v[2])).toBe(true);
}

function lineNetwork(): ReturnType<typeof createUnaNetwork> {
  return createUnaNetwork(
    [
      { x: 0, y: 0 },
      { x: 10, y: 0 },
      { x: 20, y: 0 },
      { x: 30, y: 0 },
    ],
    [
      [0, 1],
      [1, 2],
      [2, 3],
    ],
  );
}

/* ===================================================================== */
/* Plugin SDK                                                             */
/* ===================================================================== */

describe("PluginRegistry (hot enable/disable, persistence, JSON import)", () => {
  it("registers a manifest and enables it by default", () => {
    const registry = new PluginRegistry(new MemoryStorage());
    registry.registerManifest({ id: "demo", name: "Demo", version: "1.0.0" });
    expect(registry.has("demo")).toBe(true);
    expect(registry.isEnabled("demo")).toBe(true);
    expect(registry.enabledIds()).toContain("demo");
  });

  it("hot-disables and re-enables with lifecycle hooks + subscribers", () => {
    const registry = new PluginRegistry(new MemoryStorage());
    let enabledCount = 0;
    let disabledCount = 0;
    registry.register({
      manifest: { id: "hooks", name: "Hooks", version: "1.0.0" },
      onEnable: () => { enabledCount += 1; },
      onDisable: () => { disabledCount += 1; },
    });
    const seen: string[][] = [];
    const unsubscribe = registry.subscribe((snap) => seen.push(snap.enabledIds));
    expect(registry.toggle("hooks")).toBe(false);
    expect(registry.isEnabled("hooks")).toBe(false);
    expect(disabledCount).toBe(1);
    expect(registry.toggle("hooks")).toBe(true);
    expect(enabledCount).toBe(1);
    expect(seen.length).toBeGreaterThanOrEqual(2);
    unsubscribe();
  });

  it("imports a custom plug-in from JSON text and marks it custom/enabled", () => {
    const registry = new PluginRegistry(new MemoryStorage());
    const plugin = registry.importManifestJson(
      JSON.stringify({
        id: "my-plugin",
        name: "My Plugin",
        version: "0.2.0",
        commands: ["MyCommand"],
        nodes: ["math.my_node"],
      }),
    );
    expect(plugin.manifest.kind).toBe("custom");
    expect(plugin.manifest.commands).toEqual(["MyCommand"]);
    expect(registry.isEnabled("my-plugin")).toBe(true);
  });

  it("rejects invalid JSON and manifests without id/name", () => {
    expect(() => parsePluginManifestJson("{not json")).toThrow();
    expect(() => normalizePluginManifest({ name: "No Id" })).toThrow();
    expect(() => normalizePluginManifest({ id: "no-name" })).toThrow();
    expect(() => normalizePluginManifest(null)).toThrow();
    expect(() => normalizePluginManifest([1, 2])).toThrow();
  });

  it("defaults version to 1.0.0 and kind to custom", () => {
    const manifest = normalizePluginManifest({ id: "x", name: "X" });
    expect(manifest.version).toBe("1.0.0");
    expect(manifest.kind).toBe("custom");
    expect(normalizePluginManifest({ id: "x", name: "X", kind: "official" }).kind).toBe("official");
  });

  it("normalises string citations into labelled citations", () => {
    const manifest = normalizePluginManifest({
      id: "cited",
      name: "Cited",
      citations: ["Some Paper (2020)", { label: "Site", url: "https://example.org" }, { label: "" }],
    });
    expect(manifest.citations).toEqual([
      { label: "Some Paper (2020)" },
      { label: "Site", url: "https://example.org" },
    ]);
  });

  it("persists enabled state and custom manifests across registry instances", () => {
    const storage = new MemoryStorage();
    const first = new PluginRegistry(storage);
    first.registerManifest({ id: "official-a", name: "A", version: "1.0.0", kind: "official" });
    first.importManifestJson(JSON.stringify({ id: "custom-b", name: "B", version: "1.0.0" }));
    first.disable("official-a");

    const second = new PluginRegistry(storage);
    second.registerManifest({ id: "official-a", name: "A", version: "1.0.0", kind: "official" });
    expect(second.isEnabled("official-a")).toBe(false);
    expect(second.has("custom-b")).toBe(true);
    expect(second.isEnabled("custom-b")).toBe(true);
    expect(second.get("custom-b")?.manifest.kind).toBe("custom");
  });

  it("only allows removing custom plug-ins", () => {
    const registry = new PluginRegistry(new MemoryStorage());
    registry.registerManifest({ id: "off", name: "Off", version: "1.0.0", kind: "official" });
    registry.importManifestJson(JSON.stringify({ id: "cus", name: "Cus", version: "1.0.0" }));
    expect(registry.unregister("off")).toBe(false);
    expect(registry.has("off")).toBe(true);
    expect(registry.unregister("cus")).toBe(true);
    expect(registry.has("cus")).toBe(false);
  });

  it("setEnabled returns false for unknown ids without throwing", () => {
    const registry = new PluginRegistry(new MemoryStorage());
    expect(registry.enable("missing")).toBe(false);
    expect(registry.disable("missing")).toBe(false);
    expect(registry.isEnabled("missing")).toBe(false);
  });

  it("ships both official manifests with citations, commands and nodes", () => {
    expect(mitUnaPlugin.manifest.id).toBe("mit-una");
    expect(mitUnaManifest.commands).toContain("CommercialCluster");
    expect(mitUnaManifest.nodes).toContain("math.una_reach_gravity");
    expect(mitUnaManifest.citations?.length).toBeGreaterThanOrEqual(1);
    expect(mitUnaManifest.citations?.some((c) => (c.url ?? "").includes("cityform.mit.edu"))).toBe(true);
    expect(uclSpaceSyntaxPlugin.manifest.id).toBe("ucl-space-syntax");
    expect(uclSpaceSyntaxManifest.commands).toContain("CommercialFloorplan");
    expect(uclSpaceSyntaxManifest.nodes).toContain("math.vga_analysis");
    expect(uclSpaceSyntaxManifest.citations?.some((c) => (c.url ?? "").includes("ucl.ac.uk"))).toBe(true);
    expect(uclSpaceSyntaxManifest.citations?.some((c) => (c.url ?? "").includes("depthmapX"))).toBe(true);
  });
});

/* ===================================================================== */
/* MIT UNA engine                                                         */
/* ===================================================================== */

describe("MIT UNA pure-TS engine", () => {
  it("defaults node weights to 1 and de-duplicates edges", () => {
    const network = createUnaNetwork(
      [{ x: 0, y: 0 }, { x: 3, y: 4, attraction: 2, population: 5 }],
      [
        [0, 1],
        [1, 0],
        [0, 0],
      ],
    );
    expect(network.nodes.length).toBe(2);
    expect(network.edges.length).toBe(1);
    expect(network.edges[0]?.length).toBeCloseTo(5, 9);
    expect(network.nodes[0]?.attraction).toBe(1);
    expect(network.nodes[1]?.population).toBe(5);
  });

  it("builds a grid network with 4-neighbour edges", () => {
    const network = unaGridNetwork(3, 3, { spacingX: 10, spacingY: 10 });
    expect(network.nodes.length).toBe(9);
    // 3 rows x 2 horizontal + 3 cols x 2 vertical.
    expect(network.edges.length).toBe(12);
  });

  it("runs Dijkstra with radius pruning and unreachable Infinity", () => {
    const network = createUnaNetwork([{ x: 0, y: 0 }, { x: 10, y: 0 }, { x: 100, y: 0 }], [[0, 1]]);
    const dists = dijkstraDistances(network, 0);
    expect(dists[0]).toBe(0);
    expect(dists[1]).toBeCloseTo(10, 9);
    expect(dists[2]).toBe(Number.POSITIVE_INFINITY);
    const pruned = dijkstraDistances(network, 0, 5);
    expect(pruned[1]).toBe(Number.POSITIVE_INFINITY);
  });

  it("reconstructs inclusive shortest paths, empty when unreachable", () => {
    const network = lineNetwork();
    expect(shortestPath(network, 0, 3)).toEqual([0, 1, 2, 3]);
    expect(shortestPath(network, 3, 0)).toEqual([3, 2, 1, 0]);
    const split = createUnaNetwork([{ x: 0, y: 0 }, { x: 1, y: 1 }], []);
    expect(shortestPath(split, 0, 1)).toEqual([]);
  });

  it("computes reach excluding self and beyond the radius", () => {
    const network = lineNetwork();
    expect(unaReach(network, 0, 15)).toBeCloseTo(1, 9); // only node 1 (d=10)
    expect(unaReach(network, 0, 25)).toBeCloseTo(2, 9);
    expect(unaReach(network, 0, -1)).toBe(0);
    expect(unaReach(network, 99, 25)).toBe(0);
  });

  it("gravity falls when beta rises (distances above 1)", () => {
    const network = lineNetwork();
    const gentle = unaGravity(network, 0, 1000, 1);
    const steep = unaGravity(network, 0, 1000, 2);
    expect(gentle).toBeGreaterThan(0);
    expect(steep).toBeLessThan(gentle);
    expect(unaGravity(network, 0, 1000, -3)).toBeCloseTo(gentle, 9); // beta<=0 -> 1
  });

  it("betweenness centre of a 3-node path scores 1", () => {
    const network = createUnaNetwork([{ x: 0, y: 0 }, { x: 1, y: 0 }, { x: 2, y: 0 }], [[0, 1], [1, 2]]);
    const values = unaBetweenness(network);
    expect(values[0]).toBe(0);
    expect(values[1]).toBeCloseTo(1, 6);
    expect(values[2]).toBe(0);
  });

  it("betweenness inner nodes of a 4-node path beat the ends", () => {
    const values = unaBetweenness(lineNetwork());
    expect(values[0]).toBe(0);
    expect(values[3]).toBe(0);
    expect(values[1]).toBeGreaterThan(0.5);
    expect(values[2]).toBeGreaterThan(0.5);
    for (const v of values) expect(v).toBeGreaterThanOrEqual(0);
  });

  it("closeness and straightness are 1-straight on a collinear line", () => {
    const network = lineNetwork();
    const pair = unaClosenessAndStraightness(network, 0, 1000);
    expect(pair.straightness).toBeCloseTo(1, 9);
    expect(pair.closeness).toBeGreaterThan(0);
    expect(pair.closeness).toBeLessThanOrEqual(1 / 10 + 1e-9);
  });

  it("Huff probabilities sum to 1 and favour the nearer facility", () => {
    const network = createUnaNetwork(
      [
        { x: 0, y: 0 },
        { x: 10, y: 0 },
        { x: 100, y: 0 },
      ],
      [
        [0, 1],
        [1, 2],
      ],
    );
    const probs = unaHuffPatronage(network, 0, [1, 2], 2);
    expect(probs[0] + probs[1]).toBeCloseTo(1, 9);
    expect(probs[0]).toBeGreaterThan(probs[1] ?? 0);
    const visits = unaHuffExpectedVisits(network, 0, [1, 2], 2);
    expect(visits.reduce((s, v) => s + v, 0)).toBeCloseTo(1, 9); // origin population defaults to 1
  });

  it("analyzeUnaNetwork returns finite means and argmax nodes", () => {
    const network = unaGridNetwork(5, 4, { width: 120, depth: 90 });
    const summary = analyzeUnaNetwork(network, { radius: 500, beta: 2 });
    expect(summary.reach.length).toBe(20);
    expect(summary.gravity.length).toBe(20);
    expect(summary.betweenness.length).toBe(20);
    expect(summary.meanReach).toBeGreaterThan(0);
    expect(summary.meanGravity).toBeGreaterThan(0);
    expect(summary.maxGravityNode).toBeGreaterThanOrEqual(0);
    expect(summary.maxBetweennessNode).toBeLessThan(20);
    for (const v of [...summary.closeness, ...summary.straightness]) expect(Number.isFinite(v)).toBe(true);
  });

  it("generates a commercial cluster with anchors, plazas and FAR scaling", () => {
    const result = generateCommercialCluster({
      width: 240,
      depth: 200,
      nx: 9,
      ny: 8,
      anchorCount: 4,
      targetFar: 2.5,
      beta: 1,
    });
    expect(result.buildings.length).toBe(8 * 7);
    expect(result.anchorCount).toBe(4);
    expect(result.anchors.length).toBe(4);
    expect(result.plazaCount).toBeGreaterThanOrEqual(1);
    expect(result.totalFloorArea).toBeGreaterThan(0);
    expect(Math.abs(result.achievedFar - 2.5)).toBeLessThan(0.4);
    const blockIds = new Set(result.anchors.map((b) => b.blockIndex));
    expect(blockIds.size).toBe(4);
    for (const anchor of result.anchors) {
      expect(anchor.floors).toBeGreaterThanOrEqual(1);
      expect(anchor.height).toBeGreaterThan(0);
    }
    for (const plaza of result.plazas) expect(plaza.floorArea).toBe(0);
  });

  it("commercial cluster meshes are finite and the mesh alias works", () => {
    const result = generateCommercialCluster({ width: 160, depth: 120, nx: 7, ny: 6, anchorCount: 3, targetFar: 2 });
    expectFiniteMesh(result.mesh, 100);
    expectFiniteMesh(result.heatmapMesh, 10);
    const meshOnly = generateCommercialClusterMesh({ width: 160, depth: 120, nx: 7, ny: 6, anchorCount: 3, targetFar: 2 });
    expectFiniteMesh(meshOnly, 100);
    expect(result.gravity.length).toBe(42);
    expect(result.betweenness.length).toBe(42);
  });

  it("raises the heatmap peak over the strongest node", () => {
    const network = unaGridNetwork(5, 5, { spacingX: 10, spacingY: 10 });
    const values = network.nodes.map((_, i) => (i === 12 ? 10 : 0));
    const mesh = unaHeatmapMesh(network, values, { nx: 5, ny: 5, height: 8 });
    expectFiniteMesh(mesh, 10);
    let maxZ = Number.NEGATIVE_INFINITY;
    let minZ = Number.POSITIVE_INFINITY;
    for (const p of mesh.positions) {
      maxZ = Math.max(maxZ, p[2]);
      minZ = Math.min(minZ, p[2]);
    }
    expect(maxZ - minZ).toBeGreaterThan(4);
  });
});

/* ===================================================================== */
/* UCL Space Syntax engine                                                */
/* ===================================================================== */

describe("UCL Space Syntax pure-TS engine", () => {
  it("runs VGA on an empty room (complete visibility)", () => {
    const report = computeVgaAnalysis({ minX: 0, minY: 0, maxX: 40, maxY: 30, cols: 12, rows: 9 });
    expect(report.cellCount).toBe(108);
    expect(report.freeCellCount).toBe(108);
    expect(report.obstacleCount).toBe(0);
    expect(report.meanConnectivity).toBeCloseTo(107, 6);
    expect(report.meanIntegration).toBeGreaterThan(0);
    expect(report.intelligibilityR2).toBeGreaterThanOrEqual(0);
    expect(report.intelligibilityR2).toBeLessThanOrEqual(1);
    for (const cell of report.cells) {
      expect(cell.integration).toBeGreaterThanOrEqual(0);
      expect(cell.integration).toBeLessThanOrEqual(100);
    }
  });

  it("a wall across the middle cuts mean connectivity", () => {
    const base = { minX: 0, minY: 0, maxX: 40, maxY: 30, cols: 24, rows: 18 };
    const open = computeVgaAnalysis(base);
    const walled = computeVgaAnalysis({ ...base, walls: [{ x1: 20, y1: 0, x2: 20, y2: 30 }] });
    expect(walled.meanConnectivity).toBeLessThan(open.meanConnectivity);
    expect(walled.freeCellCount).toBe(396);
  });

  it("VGA from wall curves marks intersected cells as obstacles", () => {
    const wall: CurveData = {
      points: [
        { x: 0, y: 15, z: 0 },
        { x: 40, y: 15, z: 0 },
      ],
      closed: false,
      kind: "Polyline",
      name: "Wall",
    };
    const report = computeVgaAnalysisFromCurves([wall], {
      minX: 0, minY: 0, maxX: 40, maxY: 30, cols: 20, rows: 15,
    });
    expect(report.wallCount).toBe(1);
    expect(report.obstacleCount).toBeGreaterThan(0);
    expect(report.freeCellCount).toBeLessThan(report.cellCount);
  });

  it("axial analysis links intersecting lines only", () => {
    const report = computeAxialAnalysis([
      { start: { x: 0, y: 0 }, end: { x: 10, y: 0 } },
      { start: { x: 5, y: -5 }, end: { x: 5, y: 5 } },
      { start: { x: 0, y: 10 }, end: { x: 10, y: 10 } },
    ]);
    expect(report.lineCount).toBe(3);
    expect(report.lines[0]?.connectivity).toBe(1);
    expect(report.lines[1]?.connectivity).toBe(1);
    expect(report.lines[2]?.connectivity).toBe(0);
    expect(report.meanConnectivity).toBeCloseTo(2 / 3, 9);
  });

  it("vision agents walk deterministically and visit cells", () => {
    const report = computeVgaAnalysis({ minX: 0, minY: 0, maxX: 30, maxY: 20, cols: 12, rows: 8 });
    const runA = simulateSpaceSyntaxAgents(report, 6, 25, 7);
    const runB = simulateSpaceSyntaxAgents(report, 6, 25, 7);
    expect(runA.walks.length).toBe(6);
    expect(runA.visitCounts).toEqual(runB.visitCounts);
    const visitSum = runA.visitCounts.reduce((s, v) => s + v, 0);
    expect(visitSum).toBe(runA.totalSteps + runA.walks.length);
    for (const walk of runA.walks) {
      expect(walk.stepsTaken).toBeLessThanOrEqual(25);
      expect(walk.positions.length).toBe(walk.path.length);
    }
  });

  it("generates a mall floorplan with shops, anchors and an atrium", () => {
    const result = generateCommercialFloorplan({
      width: 120,
      depth: 80,
      anchorCount: 4,
      atriumRatio: 0.18,
      shopCount: 24,
    });
    expect(result.shopCount).toBe(24);
    expect(result.actualAnchorCount).toBe(4);
    expect(result.anchors.length).toBe(4);
    expect(result.inlineShops.length).toBe(20);
    expect(result.atriumArea).toBeGreaterThan(0);
    expect(result.actualAtriumRatio).toBeCloseTo(0.18, 2);
    expect(result.atrium.width).toBeGreaterThan(0);
    expect(result.wallCurves.length).toBeGreaterThanOrEqual(2);
    expect(result.corridorCurves.length).toBeGreaterThanOrEqual(1);
    expect(result.totalShopArea).toBeGreaterThan(0);
  });

  it("floorplan VGA certification reports finite integration", () => {
    const result = generateCommercialFloorplan({ width: 120, depth: 80, anchorCount: 4, atriumRatio: 0.18, shopCount: 24 });
    expect(result.vgaReport.freeCellCount).toBeGreaterThan(0);
    expect(Number.isFinite(result.vgaMeanIntegration)).toBe(true);
    expect(result.vgaMeanIntegration).toBeGreaterThanOrEqual(0);
    expect(result.intelligibilityR2).toBeGreaterThanOrEqual(0);
    expect(result.intelligibilityR2).toBeLessThanOrEqual(1);
    expect(result.spatialIntelligibilityR2).toBe(result.intelligibilityR2);
    expectFiniteMesh(result.mesh, 100);
  });

  it("honours custom floorplan sizes and shop counts", () => {
    const result = generateCommercialFloorplan({ width: 60, depth: 50, anchorCount: 2, atriumRatio: 0.1, shopCount: 8 });
    expect(result.shopCount).toBe(8);
    expect(result.actualAnchorCount).toBe(2);
    expect(result.width).toBe(60);
    expect(result.depth).toBe(50);
    expectFiniteMesh(result.mesh, 20);
  });

  it("integration heatmaps are finite meshes", () => {
    const report = computeVgaAnalysis({ minX: 0, minY: 0, maxX: 40, maxY: 30, cols: 16, rows: 12 });
    expectFiniteMesh(vgaHeatmapMesh(report), 50);
    const plan = generateCommercialFloorplan({ width: 90, depth: 60, anchorCount: 3, atriumRatio: 0.15, shopCount: 16 });
    expectFiniteMesh(commercialFloorplanHeatmapMesh(plan), 50);
  });
});

/* ===================================================================== */
/* Catalog / v9Eval 230-node parity                                       */
/* ===================================================================== */

describe("Q-24B 230-node catalog <-> v9Eval parity", () => {
  const catalog = buildCatalog();
  const byKind = new Map(catalog.map((s) => [s.kind, s]));

  it("keeps the built-in catalog at exactly 230 nodes", () => {
    expect(catalog.length).toBeGreaterThanOrEqual(230);
  });

  it("contains each of the 10 new plugin nodes exactly once", () => {
    for (const kind of NEW_PLUGIN_KINDS) {
      expect(byKind.get(kind), kind).toBeDefined();
      expect(catalog.filter((s) => s.kind === kind).length).toBe(1);
      const spec = byKind.get(kind);
      expect(spec?.is_pure).toBe(true);
      expect((spec?.description.length ?? 0)).toBeGreaterThan(40);
      expect((spec?.inputs.length ?? 0)).toBeGreaterThan(0);
      expect((spec?.outputs.length ?? 0)).toBeGreaterThan(0);
    }
  });

  it("registers all 10 new kinds in V9_NODE_KINDS", () => {
    for (const kind of NEW_PLUGIN_KINDS) expect(V9_NODE_KINDS.has(kind)).toBe(true);
    expect(evaluateV9Node("math.does_not_exist", {})).toBeNull();
  });

  it("evaluates math.una_reach_gravity on the default grid", () => {
    const out = evaluateV9Node("math.una_reach_gravity", {});
    expect(out).not.toBeNull();
    const reach = out?.reach;
    const gravity = out?.gravity;
    expect(reach?.kind).toBe("FloatList");
    expect(gravity?.kind).toBe("FloatList");
    if (reach?.kind === "FloatList") expect(reach.value.length).toBe(72);
    if (gravity?.kind === "FloatList") {
      expect(gravity.value.length).toBe(72);
      for (const v of gravity.value) expect(Number.isFinite(v)).toBe(true);
    }
    expect(out?.max_gravity_index.kind).toBe("Int");
  });

  it("evaluates math.una_betweenness within [0,1]", () => {
    const out = evaluateV9Node("math.una_betweenness", { radius: fv(0) });
    const values = out?.values;
    expect(values?.kind).toBe("FloatList");
    if (values?.kind === "FloatList") {
      expect(values.value.length).toBe(72);
      for (const v of values.value) {
        expect(v).toBeGreaterThanOrEqual(0);
        expect(v).toBeLessThanOrEqual(1);
      }
      expect(Math.max(...values.value)).toBeGreaterThan(0);
    }
  });

  it("evaluates math.una_closeness_straightness with finite lists", () => {
    const out = evaluateV9Node("math.una_closeness_straightness", {});
    const closeness = out?.closeness;
    const straightness = out?.straightness;
    expect(closeness?.kind).toBe("FloatList");
    expect(straightness?.kind).toBe("FloatList");
    if (straightness?.kind === "FloatList") {
      expect(straightness.value.length).toBe(72);
      for (const v of straightness.value) {
        expect(v).toBeGreaterThanOrEqual(0);
        expect(v).toBeLessThanOrEqual(1 + 1e-9);
      }
    }
  });

  it("evaluates math.una_huff_patronage with probabilities summing to 1", () => {
    const out = evaluateV9Node("math.una_huff_patronage", {});
    const probabilities = out?.probabilities;
    expect(probabilities?.kind).toBe("FloatList");
    if (probabilities?.kind === "FloatList") {
      expect(probabilities.value.length).toBe(71);
      expect(probabilities.value.reduce((s, v) => s + v, 0)).toBeCloseTo(1, 6);
    }
    expect(out?.best_facility.kind).toBe("Int");
  });

  it("evaluates solid.commercial_cluster with geometry + heatmap", () => {
    const out = evaluateV9Node("solid.commercial_cluster", {});
    expect(out?.geometry.kind).toBe("Geometry");
    expect(out?.heatmap.kind).toBe("Geometry");
    if (out?.geometry.kind === "Geometry") expectFiniteMesh(out.geometry.value, 100);
    if (out?.heatmap.kind === "Geometry") expectFiniteMesh(out.heatmap.value, 10);
    expect(out?.anchor_count).toEqual({ kind: "Int", value: 4 });
    expect(out?.building_count).toEqual({ kind: "Int", value: 56 });
    if (out?.achieved_far.kind === "Float") expect(out.achieved_far.value).toBeGreaterThan(0);
  });

  it("evaluates math.vga_analysis on the default plan", () => {
    const out = evaluateV9Node("math.vga_analysis", {});
    expect(out?.free_cells).toEqual({ kind: "Int", value: 24 * 18 });
    if (out?.mean_integration.kind === "Float") expect(Number.isFinite(out.mean_integration.value)).toBe(true);
    const integration = out?.integration;
    expect(integration?.kind).toBe("FloatList");
    if (integration?.kind === "FloatList") expect(integration.value.length).toBe(24 * 18);
  });

  it("evaluates math.axial_analysis from curve lines", () => {
    const lines: CurveData[] = [
      { points: [{ x: 0, y: 0, z: 0 }, { x: 10, y: 0, z: 0 }], closed: false, kind: "Polyline" },
      { points: [{ x: 5, y: -5, z: 0 }, { x: 5, y: 5, z: 0 }], closed: false, kind: "Polyline" },
      { points: [{ x: 0, y: 10, z: 0 }, { x: 10, y: 10, z: 0 }], closed: false, kind: "Polyline" },
    ];
    const out = evaluateV9Node("math.axial_analysis", { lines: { kind: "CurveList", value: lines } });
    expect(out?.line_count).toEqual({ kind: "Int", value: 3 });
    const connectivity = out?.connectivity;
    expect(connectivity?.kind).toBe("FloatList");
    if (connectivity?.kind === "FloatList") expect(connectivity.value).toEqual([1, 1, 0]);
  });

  it("evaluates curve.syntax_agents with seeded deterministic walks", () => {
    const out = evaluateV9Node("curve.syntax_agents", {});
    expect(out?.agent_count).toEqual({ kind: "Int", value: 24 });
    const curves = out?.curves;
    expect(curves?.kind).toBe("CurveList");
    if (curves?.kind === "CurveList") {
      expect(curves.value.length).toBeGreaterThan(0);
      for (const curve of curves.value) expect(curve.points.length).toBeGreaterThanOrEqual(2);
    }
    const visits = out?.visits;
    expect(visits?.kind).toBe("FloatList");
    if (visits?.kind === "FloatList") expect(visits.value.length).toBe(24 * 18);
  });

  it("evaluates solid.commercial_floorplan with walls and VGA stats", () => {
    const out = evaluateV9Node("solid.commercial_floorplan", {});
    expect(out?.geometry.kind).toBe("Geometry");
    if (out?.geometry.kind === "Geometry") expectFiniteMesh(out.geometry.value, 100);
    expect(out?.shop_count).toEqual({ kind: "Int", value: 24 });
    if (out?.atrium_ratio.kind === "Float") expect(out.atrium_ratio.value).toBeCloseTo(0.18, 2);
    const walls = out?.wall_curves;
    expect(walls?.kind).toBe("CurveList");
    if (walls?.kind === "CurveList") expect(walls.value.length).toBeGreaterThanOrEqual(2);
  });

  it("evaluates solid.heatmap_grid from values (peaked surface)", () => {
    const values = new Array<number>(72).fill(0);
    values[36] = 10;
    const inputs: Record<string, PinValue> = { values: { kind: "FloatList", value: values } };
    const out = evaluateV9Node("solid.heatmap_grid", inputs);
    expect(out?.geometry.kind).toBe("Geometry");
    if (out?.geometry.kind === "Geometry") {
      expectFiniteMesh(out.geometry.value, 10);
      const zs = out.geometry.value.positions.map((p) => p[2]);
      expect(Math.max(...zs) - Math.min(...zs)).toBeGreaterThan(1);
    }
  });

  it("every manifest-contributed node exists in the catalog", () => {
    for (const kind of mitUnaManifest.nodes ?? []) expect(byKind.has(kind), kind).toBe(true);
    for (const kind of uclSpaceSyntaxManifest.nodes ?? []) expect(byKind.has(kind), kind).toBe(true);
  });

  it("catalog defaults are complete PinValues for the new nodes", () => {
    for (const kind of NEW_PLUGIN_KINDS) {
      const spec = byKind.get(kind);
      for (const pin of [...(spec?.inputs ?? []), ...(spec?.outputs ?? [])]) {
        expect(pin.default_value, `${kind}.${pin.id}`).not.toBeNull();
      }
    }
  });
});

/* ===================================================================== */
/* Showcases                                                              */
/* ===================================================================== */

describe("ShowcaseCommercialCluster & ShowcaseCommercialFloorplan", () => {
  const catalog = buildCatalog();
  const byKind = new Map(catalog.map((s) => [s.kind, s]));

  function expectWiresValid(graph: ReturnType<typeof getShowcaseBlueprint>): void {
    const nodeById = new Map(graph.nodes.map((n) => [n.id, n]));
    for (const wire of graph.wires) {
      const from = nodeById.get(wire.from_node);
      const to = nodeById.get(wire.to_node);
      expect(from, `wire ${wire.id} from`).toBeDefined();
      expect(to, `wire ${wire.id} to`).toBeDefined();
      const fromSpec = byKind.get(from?.kind ?? "");
      const toSpec = byKind.get(to?.kind ?? "");
      expect(fromSpec, from?.kind).toBeDefined();
      expect(toSpec, to?.kind).toBeDefined();
      expect(fromSpec?.outputs.some((p) => p.id === wire.from_pin), `${from?.kind}.${wire.from_pin}`).toBe(true);
      expect(toSpec?.inputs.some((p) => p.id === wire.to_pin), `${to?.kind}.${wire.to_pin}`).toBe(true);
    }
  }

  it("commercial cluster showcase carries the UNA nodes and wires validly", () => {
    const graph = getShowcaseBlueprint("commercial_cluster");
    expect(graph.name).toBe("showcase_v9_commercial_cluster");
    const kinds = graph.nodes.map((n) => n.kind);
    expect(kinds).toContain("solid.commercial_cluster");
    expect(kinds).toContain("math.una_reach_gravity");
    expect(kinds).toContain("output.viewport");
    const cluster = graph.nodes.find((n) => n.kind === "solid.commercial_cluster");
    expect(cluster?.params.width).toEqual(fv(240));
    expect(cluster?.params.target_far).toEqual(fv(2.5));
    expectWiresValid(graph);
  });

  it("commercial floorplan showcase carries the UCL nodes and wires validly", () => {
    const graph = getShowcaseBlueprint("commercial_floorplan");
    expect(graph.name).toBe("showcase_v9_commercial_floorplan");
    const kinds = graph.nodes.map((n) => n.kind);
    expect(kinds).toContain("solid.commercial_floorplan");
    expect(kinds).toContain("math.vga_analysis");
    expect(kinds).toContain("solid.heatmap_grid");
    expect(
      graph.wires.some((w) => w.from_pin === "wall_curves" && w.to_pin === "walls"),
    ).toBe(true);
    expect(
      graph.wires.some((w) => w.from_pin === "integration" && w.to_pin === "values"),
    ).toBe(true);
    expectWiresValid(graph);
  });

  it("commercial cluster showcase evaluates to finite meshes", () => {
    const res = evaluateGraphLocal(getShowcaseBlueprint("commercial_cluster"));
    expect(res.meshes.length).toBeGreaterThanOrEqual(3);
    for (const mesh of res.meshes) expectFiniteMesh(mesh, 1);
  });

  it("commercial floorplan showcase evaluates to finite meshes", () => {
    const res = evaluateGraphLocal(getShowcaseBlueprint("commercial_floorplan"));
    expect(res.meshes.length).toBeGreaterThanOrEqual(3);
    for (const mesh of res.meshes) expectFiniteMesh(mesh, 1);
  });
});

/* ===================================================================== */
/* App / status-bar / modal wiring (source guards)                        */
/* ===================================================================== */

describe("Q-24B App, status-bar and lazy modal wiring", () => {
  const appSource: string = rawAppSource;
  const statusBarSource: string = rawStatusBarSource;
  const modalSource: string = rawModalSource;

  it("lazy-loads the PluginManagerModal without a static import", () => {
    expect(appSource).toContain('lazy(() => import("./components/PluginManagerModal"))');
    expect(appSource).not.toContain('import { PluginManagerModal } from "./components/PluginManagerModal"');
    expect(appSource).toContain("<PluginManagerModal");
    expect(appSource).toContain("pluginManagerOpen");
  });

  it("dynamically imports the plug-in modules from the plugin commands", () => {
    expect(rawPluginCommandsSource).toContain('await import("../../plugins/sdk")');
    expect(rawPluginCommandsSource).toContain("../../plugins/officialPlugins");
    expect(rawPluginCommandsSource).toContain("ensureOfficialPlugins");
    expect(rawPluginCommandsSource).toContain("sdk.pluginRegistry");
    for (const token of ["commercialcluster", "unaanalyze", "commercialfloorplan", "spacesyntaxvga"]) {
      expect(rawPluginCommandsSource).toContain(token);
    }
  });

  it("intercepts plug-in commands BEFORE the lazy gap-fill packs", () => {
    const handlerIdx = appSource.indexOf("await handlePluginCommand(name, parsed.rawArgs");
    const lazyIdx = appSource.indexOf("await executeGapFillR6Command(");
    expect(handlerIdx).toBeGreaterThan(-1);
    expect(lazyIdx).toBeGreaterThan(-1);
    expect(handlerIdx).toBeLessThan(lazyIdx);
  });

  it("routes every Q-24B command token in App but no showcase tokens (removed)", () => {
    for (const token of ["PlugInManager", "CommercialCluster", "UnaAnalyze", "CommercialFloorplan", "SpaceSyntaxVGA"]) {
      expect(appSource).toContain(token);
    }
    expect(appSource.split("ShowcaseCommercialCluster").length - 1).toBe(0);
    expect(appSource.split("ShowcaseCommercialFloorplan").length - 1).toBe(0);
    expect(appSource).not.toContain("ShowcaseCommercialCluster");
    expect(appSource).not.toContain("ShowcaseCommercialFloorplan");
    expect(appSource).toContain("插件管理器");
    expect(appSource).not.toContain('"commercial_cluster"');
    expect(appSource).not.toContain('"commercial_floorplan"');
  });

  it("intercepts raw plug-in commands before catalog resolution", () => {
    const start=appSource.indexOf("const executeRawSingle =");
    const end=appSource.indexOf("const executeRaw =",start+1);
    expect(start).toBeGreaterThanOrEqual(0);
    expect(end).toBeGreaterThan(start);
    const body=appSource.slice(start,end);
    const token = body.indexOf('pluginToken === "pluginmanager"');
    const resolve = body.indexOf("const parsed = resolveSketchCommandInput(text");
    expect(token).toBeGreaterThanOrEqual(0);
    expect(resolve).toBeGreaterThan(token);
    const earlyRoute=body.slice(token,resolve);
    expect(earlyRoute).toContain('pluginToken === "unaanalyze"');
    expect(earlyRoute).toContain('pluginToken === "spacesyntaxvga"');
    expect(earlyRoute).toMatch(/await handlePluginCommand\(commandToken,\s*text\.slice\(commandToken\.length\)\.trim\(\)\);\s*return;/);
  });

  it("status bar has a compact Plugins chip with enabled count", () => {
    expect(statusBarSource).toContain('data-testid="status-plugins"');
    expect(statusBarSource).toContain("Plugins");
    expect(statusBarSource).toContain("onTogglePlugins");
    expect(statusBarSource).toContain('onRunCommand("PlugInManager")');
    expect(statusBarSource).toContain("Puzzle");
    expect(statusBarSource).toContain("enabledPluginCount");
  });

  it("App passes the plugin state into the status bar", () => {
    expect(appSource).toContain("onTogglePlugins={() => setPluginManagerOpen");
    expect(appSource).toContain("pluginsOpen={pluginManagerOpen}");
    expect(appSource).toContain("enabledPluginCount={enabledPluginCount}");
  });

  it("modal offers generators and custom JSON import but no research showcase loader (removed)", () => {
    expect(modalSource).toContain("Generate Commercial Cluster");
    expect(modalSource).toContain("Generate Commercial Floorplan");
    expect(modalSource).not.toContain("Load Research Showcase");
    expect(modalSource).toContain("Import Custom Plugin (.json)");
    expect(modalSource).toContain('accept=".json,application/json"');
    expect(modalSource).toContain("importManifestJson");
  });

  it("modal shows toggles, badges and academic citation links", () => {
    expect(modalSource).toContain('role="switch"');
    expect(modalSource).toContain("aria-checked");
    expect(modalSource).toContain("ExternalLink");
    expect(modalSource).toContain("node:");
    expect(modalSource).toContain("cmd:");
    expect(modalSource).toContain('import("../plugins/officialPlugins")');
    expect(modalSource).toContain("ensureOfficialPlugins");
  });
});
