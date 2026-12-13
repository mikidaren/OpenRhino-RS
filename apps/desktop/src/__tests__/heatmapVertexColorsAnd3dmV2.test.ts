/*
 * Wave Q-25B — per-vertex heatmap colors, Pareto cluster optimizer,
 * viewport vertex-color materials, and .3dm v2 round-trip.
 *
 * Covers: scientific colormaps (endpoints / stops / clamping / NaN safety /
 * valid RGB), MIT UNA commercial-cluster heatmap + exact Pareto frontier
 * invariants, UCL Space Syntax commercial-floorplan VGA heatmap,
 * `buildSceneMesh` color-attribute wiring per display mode (incl.
 * snake_case `vertex_colors` fallback), and `.3dm` v2 preservation of
 * color/opacity/roughness/metalness/vertexColors/heatmapMeta/layer plus
 * legacy buffers without `VCOL`/`meshProps`.
 */
import { describe, expect, it } from "vitest";
import * as THREE from "three";
import {
  colormapSpaceSyntax,
  colormapTurbo,
  colormapViridis,
  commercialClusterHeatmapMesh,
  generateCommercialCluster,
  mitUnaManifest,
  mitUnaPlugin,
  mulberry32,
  optimizeCommercialClusterPareto,
} from "../plugins/mitUnaPlugin";
import {
  colormapSpaceSyntax as uclColormapSpaceSyntax,
  colormapTurbo as uclColormapTurbo,
  colormapViridis as uclColormapViridis,
  commercialFloorplanHeatmapMesh,
  generateCommercialFloorplan,
  uclSpaceSyntaxManifest,
  uclSpaceSyntaxPlugin,
} from "../plugins/uclSpaceSyntaxPlugin";
import {
  buildSceneMesh,
  resolveHeatmapMeta,
  resolveVertexColors,
} from "../viewport/materials";
import { meshesAndCurvesTo3dmBytes } from "../core/geometry/cadIoR6";
import { importCadFileBytes, parse3dmBytes } from "../core/geometry/cadIoImport";
import type { DisplayMode, RhinoOptionsState, TriMeshData } from "../types/blueprint";

/* ------------------------------------------------------------------ */
/* helpers                                                             */
/* ------------------------------------------------------------------ */

type Rgb = [number, number, number];

function expectValidRgb(c: Rgb | readonly number[]): void {
  expect(c).toHaveLength(3);
  c.forEach((ch) => {
    expect(Number.isInteger(ch)).toBe(true);
    expect(ch).toBeGreaterThanOrEqual(0);
    expect(ch).toBeLessThanOrEqual(255);
  });
}

function expectValidVertexColors(mesh: TriMeshData): Rgb[] {
  expect(mesh.vertexColors).toBeDefined();
  const cols = mesh.vertexColors as Rgb[];
  expect(cols.length).toBe(mesh.positions.length);
  expect(cols.length).toBeGreaterThan(0);
  cols.forEach((c) => expectValidRgb(c));
  return cols;
}

function distinctColors(cols: readonly Rgb[]): Set<string> {
  return new Set(cols.map((c) => c.join(",")));
}

function bytesContain(bytes: Uint8Array, needle: string): boolean {
  const hay = new TextDecoder("utf-8").decode(bytes);
  return hay.includes(needle);
}

/* ------------------------------------------------------------------ */
/* Scientific colormaps                                                */
/* ------------------------------------------------------------------ */

describe("colormapSpaceSyntax (MIT copy)", () => {
  it("hits the depthmapX endpoints exactly", () => {
    expect(colormapSpaceSyntax(0)).toEqual([29, 78, 216]);
    expect(colormapSpaceSyntax(1)).toEqual([220, 38, 38]);
  });

  it("hits the quarter / mid / three-quarter stops exactly", () => {
    expect(colormapSpaceSyntax(0.25)).toEqual([6, 182, 212]);
    expect(colormapSpaceSyntax(0.5)).toEqual([34, 197, 94]);
    expect(colormapSpaceSyntax(0.75)).toEqual([234, 179, 8]);
  });

  it("interpolates linearly between stops", () => {
    // t=0.125 is halfway between stop 0 and stop 1.
    expect(colormapSpaceSyntax(0.125)).toEqual([18, 130, 214]);
  });
});

describe("colormapTurbo (MIT copy)", () => {
  it("hits the turbo endpoints exactly", () => {
    expect(colormapTurbo(0)).toEqual([48, 18, 59]);
    expect(colormapTurbo(1)).toEqual([122, 4, 3]);
  });

  it("hits the quarter / mid / three-quarter stops exactly", () => {
    expect(colormapTurbo(0.25)).toEqual([40, 188, 235]);
    expect(colormapTurbo(0.5)).toEqual([164, 252, 60]);
    expect(colormapTurbo(0.75)).toEqual([251, 126, 33]);
  });
});

describe("colormapViridis (MIT copy)", () => {
  it("hits the viridis endpoints exactly", () => {
    expect(colormapViridis(0)).toEqual([68, 1, 84]);
    expect(colormapViridis(1)).toEqual([253, 231, 37]);
  });

  it("hits the quarter / mid / three-quarter stops exactly", () => {
    expect(colormapViridis(0.25)).toEqual([59, 82, 139]);
    expect(colormapViridis(0.5)).toEqual([33, 145, 140]);
    expect(colormapViridis(0.75)).toEqual([94, 201, 98]);
  });
});

describe("colormap clamping and NaN safety", () => {
  it("clamps inputs below 0 to the low endpoint", () => {
    for (const t of [-1, -0.001, -100]) {
      expect(colormapSpaceSyntax(t)).toEqual(colormapSpaceSyntax(0));
      expect(colormapTurbo(t)).toEqual(colormapTurbo(0));
      expect(colormapViridis(t)).toEqual(colormapViridis(0));
    }
  });

  it("clamps inputs above 1 to the high endpoint", () => {
    for (const t of [1.001, 2, 100]) {
      expect(colormapSpaceSyntax(t)).toEqual(colormapSpaceSyntax(1));
      expect(colormapTurbo(t)).toEqual(colormapTurbo(1));
      expect(colormapViridis(t)).toEqual(colormapViridis(1));
    }
  });

  it("maps NaN to the low endpoint (never NaN channels)", () => {
    expect(colormapSpaceSyntax(Number.NaN)).toEqual(colormapSpaceSyntax(0));
    expect(colormapTurbo(Number.NaN)).toEqual(colormapTurbo(0));
    expect(colormapViridis(Number.NaN)).toEqual(colormapViridis(0));
  });

  it("maps non-finite inputs to the low endpoint", () => {
    expect(colormapSpaceSyntax(Number.POSITIVE_INFINITY)).toEqual(colormapSpaceSyntax(0));
    expect(colormapTurbo(Number.NEGATIVE_INFINITY)).toEqual(colormapTurbo(0));
    expectValidRgb(colormapViridis(Number.POSITIVE_INFINITY));
  });

  it("the three palettes have distinct endpoints", () => {
    expect(colormapSpaceSyntax(0)).not.toEqual(colormapTurbo(0));
    expect(colormapTurbo(0)).not.toEqual(colormapViridis(0));
    expect(colormapSpaceSyntax(1)).not.toEqual(colormapViridis(1));
    expect(colormapTurbo(1)).not.toEqual(colormapViridis(1));
  });
});

describe("colormap valid-RGB sweeps", () => {
  const samples: number[] = [];
  for (let t = -0.5; t <= 1.5001; t += 0.05) samples.push(t);
  samples.push(Number.NaN, Number.POSITIVE_INFINITY);

  it("colormapSpaceSyntax always returns integer RGB in [0..255]", () => {
    for (const t of samples) expectValidRgb(colormapSpaceSyntax(t));
  });

  it("colormapTurbo always returns integer RGB in [0..255]", () => {
    for (const t of samples) expectValidRgb(colormapTurbo(t));
  });

  it("colormapViridis always returns integer RGB in [0..255]", () => {
    for (const t of samples) expectValidRgb(colormapViridis(t));
  });

  it("UCL-space-syntax copies match the MIT copies at sampled inputs", () => {
    for (const t of [0, 0.23, 0.5, 0.77, 1, Number.NaN, 2, -1]) {
      expect(uclColormapSpaceSyntax(t)).toEqual(colormapSpaceSyntax(t));
      expect(uclColormapTurbo(t)).toEqual(colormapTurbo(t));
      expect(uclColormapViridis(t)).toEqual(colormapViridis(t));
    }
  });
});

/* ------------------------------------------------------------------ */
/* MIT/UNA commercial cluster heatmap                                  */
/* ------------------------------------------------------------------ */

const clusterOptions = { width: 180, depth: 140, nx: 9, ny: 8, targetFar: 2.5 };
const cluster = generateCommercialCluster(clusterOptions);

describe("mitUnaPlugin generateCommercialCluster heatmapMesh", () => {
  it("produces vertexColors matching positions.length", () => {
    expectValidVertexColors(cluster.heatmapMesh);
  });

  it("produces multiple distinct heatmap colors", () => {
    const cols = expectValidVertexColors(cluster.heatmapMesh);
    expect(distinctColors(cols).size).toBeGreaterThanOrEqual(4);
  });

  it("varies heatmap vertex heights with the scores", () => {
    const zs = new Set(cluster.heatmapMesh.positions.map((p) => p[2]));
    expect(zs.size).toBeGreaterThanOrEqual(3);
    cluster.heatmapMesh.positions.forEach((p) => {
      p.forEach((v) => expect(Number.isFinite(v)).toBe(true));
    });
  });

  it("attaches valid heatmapMeta (depthmapx palette, finite bounds)", () => {
    const meta = cluster.heatmapMesh.heatmapMeta;
    expect(meta).toBeDefined();
    expect(meta?.palette).toBe("depthmapx");
    expect(meta?.title).toBeTruthy();
    expect(meta?.unit).toBeTruthy();
    expect(Number.isFinite(meta?.minValue)).toBe(true);
    expect(Number.isFinite(meta?.maxValue)).toBe(true);
    expect(meta!.maxValue).toBeGreaterThanOrEqual(meta!.minValue);
  });

  it("is deterministic for identical options", () => {
    const again = generateCommercialCluster(clusterOptions);
    expect(again.heatmapMesh.vertexColors).toEqual(cluster.heatmapMesh.vertexColors);
    expect(again.heatmapMesh.positions).toEqual(cluster.heatmapMesh.positions);
    expect(again.achievedFar).toBeCloseTo(cluster.achievedFar, 12);
  });

  it("commercialClusterHeatmapMesh returns the cluster heatmapMesh", () => {
    expect(commercialClusterHeatmapMesh(cluster)).toBe(cluster.heatmapMesh);
  });

  it("mitUnaPlugin manifest identifies the heatmap/optimizer commands", () => {
    expect(mitUnaPlugin.manifest).toBe(mitUnaManifest);
    expect(mitUnaManifest.id).toBe("mit-una");
    expect(mitUnaManifest.commands).toContain("OptimizeCluster");
    expect(mitUnaManifest.nodes).toContain("solid.commercial_cluster");
  });
});

/* ------------------------------------------------------------------ */
/* Pareto commercial-cluster optimizer                                 */
/* ------------------------------------------------------------------ */

const pareto = optimizeCommercialClusterPareto(160, 120, 2.5, 6, 42);

describe("mulberry32", () => {
  it("is deterministic and produces values in [0,1)", () => {
    const a = mulberry32(42);
    const b = mulberry32(42);
    for (let i = 0; i < 8; i += 1) {
      const v = a();
      expect(v).toBe(b());
      expect(v).toBeGreaterThanOrEqual(0);
      expect(v).toBeLessThan(1);
    }
  });

  it("produces a different sequence for a different seed", () => {
    const a = mulberry32(42);
    const c = mulberry32(7);
    const seqA = Array.from({ length: 5 }, () => a());
    const seqC = Array.from({ length: 5 }, () => c());
    expect(seqC).not.toEqual(seqA);
  });
});

describe("optimizeCommercialClusterPareto", () => {
  it("returns sequentially indexed candidates with cluster aliases", () => {
    expect(pareto.candidates).toHaveLength(6);
    pareto.candidates.forEach((cand, i) => {
      expect(cand.index).toBe(i);
      expect(cand.cluster).toBe(cand.result);
      expect(cand.result.heatmapMesh.positions.length).toBeGreaterThan(0);
    });
  });

  it("puts recommendedIndex inside paretoIndices and in bounds", () => {
    expect(pareto.paretoIndices).toContain(pareto.recommendedIndex);
    expect(pareto.recommendedIndex).toBeGreaterThanOrEqual(0);
    expect(pareto.recommendedIndex).toBeLessThan(pareto.candidates.length);
  });

  it("paretoIndices is non-empty, unique and ascending", () => {
    expect(pareto.paretoIndices.length).toBeGreaterThan(0);
    expect(new Set(pareto.paretoIndices).size).toBe(pareto.paretoIndices.length);
    const sorted = [...pareto.paretoIndices].sort((x, y) => x - y);
    expect(pareto.paretoIndices).toEqual(sorted);
  });

  it("no candidate dominates any Pareto-optimal member (exact invariant)", () => {
    const dominates = (
      a: (typeof pareto.candidates)[number],
      b: (typeof pareto.candidates)[number],
    ): boolean =>
      a.meanGravity >= b.meanGravity &&
      a.farAccuracy >= b.farAccuracy &&
      a.meanDaylightSvf >= b.meanDaylightSvf &&
      (a.meanGravity > b.meanGravity ||
        a.farAccuracy > b.farAccuracy ||
        a.meanDaylightSvf > b.meanDaylightSvf);
    for (const pIdx of pareto.paretoIndices) {
      const member = pareto.candidates[pIdx]!;
      pareto.candidates.forEach((other, j) => {
        if (j === pIdx) return;
        expect(dominates(other, member)).toBe(false);
      });
    }
  });

  it("every non-Pareto candidate is dominated by some other candidate", () => {
    const paretoSet = new Set(pareto.paretoIndices);
    const dominates = (
      a: (typeof pareto.candidates)[number],
      b: (typeof pareto.candidates)[number],
    ): boolean =>
      a.meanGravity >= b.meanGravity &&
      a.farAccuracy >= b.farAccuracy &&
      a.meanDaylightSvf >= b.meanDaylightSvf &&
      (a.meanGravity > b.meanGravity ||
        a.farAccuracy > b.farAccuracy ||
        a.meanDaylightSvf > b.meanDaylightSvf);
    pareto.candidates.forEach((cand, i) => {
      if (paretoSet.has(i)) return;
      expect(pareto.candidates.some((other, j) => j !== i && dominates(other, cand))).toBe(true);
    });
  });

  it("reports valid objective ranges and matching objective tuples", () => {
    for (const cand of pareto.candidates) {
      expect(Number.isFinite(cand.meanGravity)).toBe(true);
      expect(cand.farAccuracy).toBeGreaterThan(0);
      expect(cand.farAccuracy).toBeLessThanOrEqual(1);
      expect(cand.meanDaylightSvf).toBeGreaterThanOrEqual(0.05);
      expect(cand.meanDaylightSvf).toBeLessThanOrEqual(1.0);
      expect(cand.objectives).toEqual([cand.meanGravity, cand.farAccuracy, cand.meanDaylightSvf]);
    }
  });

  it("is deterministic for a fixed seed", () => {
    const again = optimizeCommercialClusterPareto(160, 120, 2.5, 6, 42);
    expect(again.candidates.map((c) => c.objectives)).toEqual(
      pareto.candidates.map((c) => c.objectives),
    );
    expect(again.paretoIndices).toEqual(pareto.paretoIndices);
    expect(again.recommendedIndex).toBe(pareto.recommendedIndex);
  });

  it("changes objectives for a different seed", () => {
    const other = optimizeCommercialClusterPareto(160, 120, 2.5, 6, 7);
    expect(other.candidates.map((c) => c.objectives)).not.toEqual(
      pareto.candidates.map((c) => c.objectives),
    );
  });

  it("bestCluster is the recommended candidate with a valid heatmap mesh", () => {
    const recommended = pareto.candidates[pareto.recommendedIndex]!;
    expect(pareto.bestCluster).toBe(recommended.result);
    expectValidVertexColors(pareto.bestCluster.heatmapMesh);
    expect(distinctColors(pareto.bestCluster.heatmapMesh.vertexColors as Rgb[]).size).toBeGreaterThanOrEqual(2);
    expect(pareto.bestCluster.mesh.positions.length).toBeGreaterThan(0);
    pareto.bestCluster.mesh.positions.forEach((p) => {
      p.forEach((v) => expect(Number.isFinite(v)).toBe(true));
    });
  });
});

/* ------------------------------------------------------------------ */
/* UCL Space Syntax commercial floorplan heatmap                       */
/* ------------------------------------------------------------------ */

const floorplan = generateCommercialFloorplan({ width: 48, depth: 32 });
const floorplanHeatmap = commercialFloorplanHeatmapMesh(floorplan);

describe("uclSpaceSyntaxPlugin generateCommercialFloorplan heatmap", () => {
  it("produces a floorplan with shops and a finite mesh", () => {
    expect(floorplan.shops.length).toBeGreaterThan(0);
    expect(floorplan.mesh.positions.length).toBeGreaterThan(0);
    floorplan.mesh.positions.forEach((p) => {
      p.forEach((v) => expect(Number.isFinite(v)).toBe(true));
    });
  });

  it("heatmap mesh vertexColors match positions.length and are valid RGB", () => {
    expectValidVertexColors(floorplanHeatmap);
  });

  it("heatmap colors vary with VGA Integration", () => {
    const cols = expectValidVertexColors(floorplanHeatmap);
    expect(distinctColors(cols).size).toBeGreaterThanOrEqual(3);
  });

  it("heatmapMeta uses the depthmapx palette with finite VGA bounds", () => {
    const meta = floorplanHeatmap.heatmapMeta;
    expect(meta).toBeDefined();
    expect(meta?.palette).toBe("depthmapx");
    expect(meta?.title).toContain("VGA Integration");
    expect(meta?.unit).toBe("HH");
    expect(Number.isFinite(meta?.minValue)).toBe(true);
    expect(Number.isFinite(meta?.maxValue)).toBe(true);
    expect(meta!.maxValue).toBeGreaterThanOrEqual(meta!.minValue);
    expect(meta!.maxValue).toBeGreaterThan(meta!.minValue);
  });

  it("exposes finite VGA mean-integration aliases", () => {
    expect(Number.isFinite(floorplan.vgaReport.meanIntegration)).toBe(true);
    expect(floorplan.vgaMeanIntegration).toBe(floorplan.vgaReport.meanIntegration);
    expect(floorplan.meanIntegration).toBe(floorplan.vgaReport.meanIntegration);
  });

  it("heatmapMeta bounds track the VGA report", () => {
    const meta = floorplanHeatmap.heatmapMeta!;
    expect(meta.minValue).toBeCloseTo(floorplan.vgaReport.minIntegration, 9);
    expect(meta.maxValue).toBeCloseTo(floorplan.vgaReport.maxIntegration, 9);
  });

  it("uclSpaceSyntaxPlugin manifest identifies the space-syntax commands", () => {
    expect(uclSpaceSyntaxPlugin.manifest).toBe(uclSpaceSyntaxManifest);
    expect(uclSpaceSyntaxManifest.id).toBe("ucl-space-syntax");
    expect(uclSpaceSyntaxManifest.commands).toContain("CommercialFloorplan");
    expect(uclSpaceSyntaxManifest.nodes).toContain("solid.commercial_floorplan");
  });
});

/* ------------------------------------------------------------------ */
/* viewport/materials buildSceneMesh vertex colors                     */
/* ------------------------------------------------------------------ */

const DISPLAY_OVERRIDES: RhinoOptionsState["displayOverrides"] = {
  showEdges: true,
  showIsocurves: false,
  edgeOpacity: 0.5,
  arcticAmbientStrength: 1,
  penPaperColor: "#f6f1e6",
  technicalBgColor: "#fbfcfd",
};

function quadMesh(extra: Partial<TriMeshData> = {}): TriMeshData {
  return {
    id: "quad",
    name: "Quad",
    layer: "Analysis",
    color: [180, 180, 180],
    positions: [
      [0, 0, 0],
      [1, 0, 0],
      [1, 1, 0],
      [0, 1, 0],
    ],
    normals: [],
    indices: [0, 1, 2, 0, 2, 3],
    edges: [],
    ...extra,
  };
}

const QUAD_COLORS: Rgb[] = [
  [255, 0, 128],
  [0, 255, 0],
  [0, 0, 255],
  [128, 64, 32],
];

function buildMesh(mesh: TriMeshData, displayMode: DisplayMode): THREE.Mesh {
  const model = new THREE.Group();
  const record = buildSceneMesh({
    model,
    mesh,
    meshIndex: 0,
    displayMode,
    isLocked: false,
    isSelected: false,
    archProps: undefined,
    displayOverrides: DISPLAY_OVERRIDES,
  });
  return record.object as THREE.Mesh;
}

function standardMaterial(mesh: THREE.Mesh): THREE.MeshStandardMaterial {
  return mesh.material as THREE.MeshStandardMaterial;
}

describe("buildSceneMesh vertexColors wiring", () => {
  it('attaches a "color" BufferAttribute and enables vertexColors in "shaded"', () => {
    const threeMesh = buildMesh(quadMesh({ vertexColors: QUAD_COLORS }), "shaded");
    const attr = threeMesh.geometry.getAttribute("color");
    expect(attr).toBeInstanceOf(THREE.BufferAttribute);
    expect(attr.itemSize).toBe(3);
    expect(attr.count).toBe(4);
    expect(standardMaterial(threeMesh).vertexColors).toBe(true);
  });

  it('attaches a "color" BufferAttribute and enables vertexColors in "rendered"', () => {
    const threeMesh = buildMesh(quadMesh({ vertexColors: QUAD_COLORS }), "rendered");
    const attr = threeMesh.geometry.getAttribute("color");
    expect(attr).toBeInstanceOf(THREE.BufferAttribute);
    expect(attr.count).toBe(4);
    expect(standardMaterial(threeMesh).vertexColors).toBe(true);
  });

  it('keeps material.vertexColors === false in "arctic" mode', () => {
    const threeMesh = buildMesh(quadMesh({ vertexColors: QUAD_COLORS }), "arctic");
    expect(standardMaterial(threeMesh).vertexColors).toBe(false);
  });

  it("normalizes vertex color bytes to [0..1] floats", () => {
    const threeMesh = buildMesh(quadMesh({ vertexColors: QUAD_COLORS }), "shaded");
    const attr = threeMesh.geometry.getAttribute("color") as THREE.BufferAttribute;
    const arr = attr.array as Float32Array;
    expect(arr[0]).toBeCloseTo(1, 6);
    expect(arr[1]).toBeCloseTo(0, 6);
    const expectedMid = new THREE.Color().setRGB(0, 0, 128 / 255, THREE.SRGBColorSpace).b;
    expect(arr[2]).toBeCloseTo(expectedMid, 5);
    expect(arr[4]).toBeCloseTo(1, 6);
    expect(arr[8]).toBeCloseTo(1, 6);
    const mat = standardMaterial(threeMesh);
    expect(mat.roughness).toBeGreaterThanOrEqual(0.85);
    expect(mat.metalness).toBe(0);
  });

  it("handles a mesh without vertexColors gracefully (no attribute, flag off)", () => {
    const threeMesh = buildMesh(quadMesh(), "shaded");
    expect(threeMesh.geometry.getAttribute("color")).toBeUndefined();
    expect(standardMaterial(threeMesh).vertexColors).toBe(false);
  });

  it("ignores mismatched-length vertexColors gracefully", () => {
    const threeMesh = buildMesh(quadMesh({ vertexColors: [[255, 0, 0]] }), "shaded");
    expect(threeMesh.geometry.getAttribute("color")).toBeUndefined();
    expect(standardMaterial(threeMesh).vertexColors).toBe(false);
  });

  it("ignores an empty vertexColors array gracefully", () => {
    const threeMesh = buildMesh(quadMesh({ vertexColors: [] }), "shaded");
    expect(threeMesh.geometry.getAttribute("color")).toBeUndefined();
    expect(standardMaterial(threeMesh).vertexColors).toBe(false);
  });

  it('supports snake_case vertex_colors fallback in "shaded"', () => {
    const mesh = quadMesh() as TriMeshData & { vertex_colors: Rgb[] };
    mesh.vertex_colors = QUAD_COLORS;
    const threeMesh = buildMesh(mesh, "shaded");
    const attr = threeMesh.geometry.getAttribute("color");
    expect(attr).toBeInstanceOf(THREE.BufferAttribute);
    expect(attr.count).toBe(4);
    expect(standardMaterial(threeMesh).vertexColors).toBe(true);
  });

  it('supports snake_case vertex_colors fallback in "rendered"', () => {
    const mesh = quadMesh() as TriMeshData & { vertex_colors: Rgb[] };
    mesh.vertex_colors = QUAD_COLORS;
    const threeMesh = buildMesh(mesh, "rendered");
    expect(threeMesh.geometry.getAttribute("color")).toBeInstanceOf(THREE.BufferAttribute);
    expect(standardMaterial(threeMesh).vertexColors).toBe(true);
  });
});

describe("resolveVertexColors / resolveHeatmapMeta", () => {
  it("resolves camelCase vertexColors only when the length matches", () => {
    expect(resolveVertexColors(quadMesh({ vertexColors: QUAD_COLORS }))).toEqual(QUAD_COLORS);
    expect(resolveVertexColors(quadMesh({ vertexColors: [[1, 2, 3]] }))).toBeNull();
    expect(resolveVertexColors(quadMesh({ vertexColors: [] }))).toBeNull();
    expect(resolveVertexColors(quadMesh())).toBeNull();
  });

  it("falls back to snake_case vertex_colors when camelCase is absent", () => {
    const mesh = quadMesh() as TriMeshData & { vertex_colors: Rgb[] };
    mesh.vertex_colors = QUAD_COLORS;
    expect(resolveVertexColors(mesh)).toEqual(QUAD_COLORS);
  });

  it("resolves camelCase and snake_case heatmap metadata", () => {
    const meta = { title: "Integration", unit: "HH", minValue: 0.5, maxValue: 9.5, palette: "turbo" };
    expect(resolveHeatmapMeta(quadMesh({ heatmapMeta: meta }))?.palette).toBe("turbo");
    const snake = quadMesh() as TriMeshData & { heatmap_meta: typeof meta };
    snake.heatmap_meta = meta;
    expect(resolveHeatmapMeta(snake)?.minValue).toBe(0.5);
    expect(resolveHeatmapMeta(snake)?.maxValue).toBe(9.5);
  });

  it("returns null heatmap meta for missing or non-finite bounds", () => {
    expect(resolveHeatmapMeta(quadMesh())).toBeNull();
    const bad = quadMesh({
      heatmapMeta: { title: "Bad", unit: "x", minValue: Number.NaN, maxValue: 1 },
    });
    expect(resolveHeatmapMeta(bad)).toBeNull();
  });
});

/* ------------------------------------------------------------------ */
/* .3dm v2 round-trip (cadIoR6 writer + cadIoImport parser)            */
/* ------------------------------------------------------------------ */

const HEAT_META = {
  title: "Integration [HH]",
  unit: "HH",
  minValue: 0.4,
  maxValue: 9.2,
  palette: "depthmapx",
};

function heatMesh(): TriMeshData {
  return {
    id: "heat-quad",
    name: "HeatQuad",
    layer: "Analysis",
    color: [12, 34, 56],
    opacity: 0.42,
    roughness: 0.31,
    metalness: 0.77,
    positions: [
      [0, 0, 0],
      [2, 0, 0],
      [2, 2, 0],
      [0, 2, 0],
    ],
    normals: [],
    indices: [0, 1, 2, 0, 2, 3],
    edges: [],
    vertexColors: [
      [255, 0, 0],
      [0, 255, 0],
      [0, 0, 255],
      [128, 128, 128],
    ],
    heatmapMeta: { ...HEAT_META },
  };
}

describe("meshesAndCurvesTo3dmBytes -> parse3dmBytes v2 round-trip", () => {
  it("distinguishes a Rhino v6 comment block from TOMO exchange", () => {
    const prefix = new TextEncoder().encode("3D Geometry File Format       60");
    const native = Uint8Array.of(...prefix, 1, 0, 0, 0, 126, 0, 0, 0, 0, 0, 0, 0);
    expect(() => importCadFileBytes("model.3dm", native)).toThrow(/Native Rhino 3DM.*DXF.*OBJ/);
  });

  it("emits a VCOL chunk for meshes carrying vertex colors", () => {
    const bytes = meshesAndCurvesTo3dmBytes([heatMesh()], []);
    expect(bytesContain(bytes, "VCOL")).toBe(true);
    expect(bytesContain(bytes, "3D Geometry File Format")).toBe(true);
  });

  it("preserves color, opacity, roughness and metalness", () => {
    const parsed = parse3dmBytes(meshesAndCurvesTo3dmBytes([heatMesh()], []), "heat.3dm");
    const mesh = parsed.meshes[0]!;
    expect(mesh).toBeDefined();
    expect(mesh.color).toEqual([12, 34, 56]);
    expect(mesh.opacity).toBeCloseTo(0.42, 9);
    expect(mesh.roughness).toBeCloseTo(0.31, 9);
    expect(mesh.metalness).toBeCloseTo(0.77, 9);
  });

  it("preserves per-vertex colors exactly", () => {
    const parsed = parse3dmBytes(meshesAndCurvesTo3dmBytes([heatMesh()], []), "heat.3dm");
    expect(parsed.meshes[0]?.vertexColors).toEqual(heatMesh().vertexColors);
  });

  it("preserves heatmapMeta exactly", () => {
    const parsed = parse3dmBytes(meshesAndCurvesTo3dmBytes([heatMesh()], []), "heat.3dm");
    expect(parsed.meshes[0]?.heatmapMeta).toEqual(HEAT_META);
  });

  it("preserves layer, name and positions", () => {
    const parsed = parse3dmBytes(meshesAndCurvesTo3dmBytes([heatMesh()], []), "heat.3dm");
    const mesh = parsed.meshes[0]!;
    expect(mesh.layer).toBe("Analysis");
    expect(mesh.name).toBe("HeatQuad");
    expect(mesh.positions).toHaveLength(4);
    mesh.positions.forEach((p) => p.forEach((v) => expect(Number.isFinite(v)).toBe(true)));
  });

  it("preserves v2 fields through the importCadFileBytes router", () => {
    const bytes = meshesAndCurvesTo3dmBytes([heatMesh()], []);
    const parsed = importCadFileBytes("heat.3dm", bytes);
    const mesh = parsed.meshes[0]!;
    expect(mesh.color).toEqual([12, 34, 56]);
    expect(mesh.opacity).toBeCloseTo(0.42, 9);
    expect(mesh.vertexColors).toEqual(heatMesh().vertexColors);
    expect(mesh.heatmapMeta).toEqual(HEAT_META);
    expect(mesh.layer).toBe("Analysis");
  });

  it("parses a writer buffer without VCOL (no vertex colors / meta)", () => {
    const plain = heatMesh();
    delete plain.vertexColors;
    delete plain.heatmapMeta;
    const bytes = meshesAndCurvesTo3dmBytes([plain], []);
    expect(bytesContain(bytes, "VCOL")).toBe(false);
    const parsed = parse3dmBytes(bytes, "plain.3dm");
    const mesh = parsed.meshes[0]!;
    expect(mesh.vertexColors).toBeUndefined();
    expect(mesh.heatmapMeta).toBeUndefined();
    expect(mesh.color).toEqual([12, 34, 56]);
    expect(mesh.opacity).toBeCloseTo(0.42, 9);
    expect(mesh.positions).toHaveLength(4);
  });
});

/* Hand-built legacy .3dm: banner + META (no meshProps) + MESH + END. */
function u16le(v: number): Uint8Array {
  const buf = new Uint8Array(2);
  new DataView(buf.buffer).setUint16(0, v & 0xffff, true);
  return buf;
}
function u32le(v: number): Uint8Array {
  const buf = new Uint8Array(4);
  new DataView(buf.buffer).setUint32(0, v >>> 0, true);
  return buf;
}
function concat(parts: Uint8Array[]): Uint8Array {
  const total = parts.reduce((s, p) => s + p.byteLength, 0);
  const out = new Uint8Array(total);
  let off = 0;
  parts.forEach((p) => {
    out.set(p, off);
    off += p.byteLength;
  });
  return out;
}
function chunk(type: string, payload: Uint8Array): Uint8Array {
  const enc = new TextEncoder();
  return concat([enc.encode(type.padEnd(4, " ")), u32le(payload.byteLength), payload]);
}

function legacy3dmBytes(): Uint8Array {
  const enc = new TextEncoder();
  const header = enc.encode("3D Geometry File Format       60");
  const meta = chunk(
    "META",
    enc.encode(JSON.stringify({ format: "OpenNURBS v6", generator: "legacy", version: 60 })),
  );
  const nameB = enc.encode("LegacyTri");
  const layerB = enc.encode("LegacyLayer");
  const posFlat = [0, 0, 0, 1, 0, 0, 0, 1, 0];
  const posBuf = new Uint8Array(posFlat.length * 4);
  const posView = new DataView(posBuf.buffer);
  posFlat.forEach((v, i) => posView.setFloat32(i * 4, v, true));
  const idxBuf = new Uint8Array(12);
  const idxView = new DataView(idxBuf.buffer);
  [0, 1, 2].forEach((v, i) => idxView.setUint32(i * 4, v, true));
  const meshPayload = concat([
    u16le(nameB.byteLength),
    nameB,
    u16le(layerB.byteLength),
    layerB,
    u32le(3),
    u32le(3),
    u32le(0),
    posBuf,
    idxBuf,
  ]);
  return concat([header, u32le(60), u32le(6), meta, chunk("MESH", meshPayload), chunk("END ", new Uint8Array(0))]);
}

describe("legacy .3dm buffers (no VCOL / meshProps)", () => {
  it("still parses geometry and layer without v2 fields", () => {
    const parsed = parse3dmBytes(legacy3dmBytes(), "legacy.3dm");
    expect(parsed.meshes).toHaveLength(1);
    const mesh = parsed.meshes[0]!;
    expect(mesh.layer).toBe("LegacyLayer");
    expect(mesh.positions).toHaveLength(3);
    expect(mesh.indices).toEqual([0, 1, 2]);
    expect(mesh.vertexColors).toBeUndefined();
    expect(mesh.heatmapMeta).toBeUndefined();
    expect(mesh.opacity).toBeUndefined();
  });

  it("routes legacy bytes through importCadFileBytes", () => {
    const parsed = importCadFileBytes("legacy.3dm", legacy3dmBytes());
    expect(parsed.meshes).toHaveLength(1);
    expect(parsed.meshes[0]?.positions).toHaveLength(3);
    expect(parsed.meshes[0]?.vertexColors).toBeUndefined();
  });
});
