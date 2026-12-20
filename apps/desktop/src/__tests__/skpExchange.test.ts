import { routeSelectionExchange } from "../app/commands/dispatch/selectionFilters";
import { describe, expect, it } from "vitest";
import { createVff, checkIntegrity } from "openskp";
import {
  INCHES_PER_METER,
  exportSceneToSkp,
  importSkpBytes,
  isSkpBytes,
} from "../cad/skpExchange";
import type { CurveData, TriMeshData } from "../types/blueprint";
// @ts-expect-error -- Vite ?raw import
import rawApp from "../App.tsx?raw";

type Pt3 = [number, number, number];

const appSource = String(rawApp);

function sub(a: Pt3, b: Pt3): Pt3 {
  return [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
}

function cross(a: Pt3, b: Pt3): Pt3 {
  return [
    a[1] * b[2] - a[2] * b[1],
    a[2] * b[0] - a[0] * b[2],
    a[0] * b[1] - a[1] * b[0],
  ];
}

function dot(a: Pt3, b: Pt3): number {
  return a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
}

function computeNormals(positions: Pt3[], indices: number[]): Pt3[] {
  const acc: Pt3[] = positions.map(() => [0, 0, 0]);
  for (let i = 0; i + 2 < indices.length; i += 3) {
    const a = positions[indices[i]];
    const b = positions[indices[i + 1]];
    const c = positions[indices[i + 2]];
    if (!a || !b || !c) continue;
    const n = cross(sub(b, a), sub(c, a));
    for (const idx of [indices[i], indices[i + 1], indices[i + 2]]) {
      acc[idx][0] += n[0];
      acc[idx][1] += n[1];
      acc[idx][2] += n[2];
    }
  }
  return acc.map((n) => {
    const len = Math.hypot(n[0], n[1], n[2]);
    return len > 0 ? ([n[0] / len, n[1] / len, n[2] / len] as Pt3) : ([0, 0, 1] as Pt3);
  });
}

interface BoxOptions {
  id?: string;
  name?: string;
  layer?: string;
  color?: [number, number, number];
  opacity?: number;
  origin?: Pt3;
  size?: Pt3;
}

/** Closed axis-aligned box (Z-up metres) with outward winding, 12 triangles. */
function makeBoxMesh(opts: BoxOptions = {}): TriMeshData {
  const [ox, oy, oz] = opts.origin ?? [0, 0, 0];
  const [sx, sy, sz] = opts.size ?? [1, 1, 1];
  const positions: Pt3[] = [
    [ox, oy, oz],
    [ox + sx, oy, oz],
    [ox + sx, oy + sy, oz],
    [ox, oy + sy, oz],
    [ox, oy, oz + sz],
    [ox + sx, oy, oz + sz],
    [ox + sx, oy + sy, oz + sz],
    [ox, oy + sy, oz + sz],
  ];
  const indices: number[] = [
    0, 2, 1, 0, 3, 2, // bottom (-Z)
    4, 5, 6, 4, 6, 7, // top (+Z)
    0, 1, 5, 0, 5, 4, // front (-Y)
    3, 7, 6, 3, 6, 2, // back (+Y)
    0, 4, 7, 0, 7, 3, // left (-X)
    1, 2, 6, 1, 6, 5, // right (+X)
  ];
  return {
    id: opts.id ?? "m1",
    name: opts.name ?? "box",
    layer: opts.layer ?? "A-WALL",
    color: opts.color ?? [220, 90, 40],
    positions,
    normals: computeNormals(positions, indices),
    indices,
    edges: [],
    opacity: opts.opacity ?? 0.75,
  };
}

function makeCurve(opts: {
  id?: string;
  layer?: string;
  points?: Array<{ x: number; y: number; z: number }>;
} = {}): CurveData {
  return {
    id: opts.id ?? "c1",
    name: "grid-polyline",
    layer: opts.layer ?? "A-GRID",
    color: [61, 211, 245],
    points: opts.points ?? [
      { x: 0, y: 0, z: 0 },
      { x: 5, y: 0, z: 0 },
      { x: 5, y: 3, z: 2 },
    ],
    closed: false,
    kind: "Polyline",
  };
}

/** Signed volume via tetrahedra dot(a, cross(b, c)) / 6 (positive for outward winding). */
function signedVolume(meshes: TriMeshData[]): number {
  let total = 0;
  for (const mesh of meshes) {
    for (let i = 0; i + 2 < mesh.indices.length; i += 3) {
      const a = mesh.positions[mesh.indices[i]];
      const b = mesh.positions[mesh.indices[i + 1]];
      const c = mesh.positions[mesh.indices[i + 2]];
      if (!a || !b || !c) continue;
      total += dot(a, cross(b, c)) / 6;
    }
  }
  return total;
}

/**
 * Painted front faces: openskp's buildScene emits a front primitive per
 * surface (outward winding, exported material) plus a back-face copy using
 * SketchUp's default back material (inward winding, [148,166,184] @ opacity 1).
 * The front copies are exactly the outward-wound (positive-volume) meshes.
 */
function outwardMeshes(meshes: TriMeshData[]): TriMeshData[] {
  return meshes.filter((m) => signedVolume([m]) > 0);
}

function boundingBox(meshes: TriMeshData[]): { min: Pt3; max: Pt3 } {
  const min: Pt3 = [Infinity, Infinity, Infinity];
  const max: Pt3 = [-Infinity, -Infinity, -Infinity];
  for (const mesh of meshes) {
    for (const p of mesh.positions) {
      for (let axis = 0; axis < 3; axis += 1) {
        if (p[axis] < min[axis]) min[axis] = p[axis];
        if (p[axis] > max[axis]) max[axis] = p[axis];
      }
    }
  }
  return { min, max };
}

function totalTriangles(meshes: TriMeshData[]): number {
  return meshes.reduce((sum, m) => sum + Math.floor(m.indices.length / 3), 0);
}

function expectVecClose(actual: readonly number[], expected: readonly number[], tol: number): void {
  expect(actual.length).toBe(expected.length);
  for (let i = 0; i < expected.length; i += 1) {
    expect(Math.abs(actual[i] - expected[i]), `axis ${i}: ${actual[i]} vs ${expected[i]}`).toBeLessThanOrEqual(tol);
  }
}

function heroBox(): TriMeshData {
  return makeBoxMesh({ size: [10, 4, 3], layer: "A-WALL", color: [220, 90, 40], opacity: 0.75 });
}

function exportHeroVff(): Uint8Array {
  return exportSceneToSkp({ meshes: [heroBox()], curves: [] }, { format: "vff" });
}

describe("INCHES_PER_METER", () => {
  it("is exactly 1 / 0.0254", () => {
    expect(Math.abs(INCHES_PER_METER - 1 / 0.0254)).toBeLessThanOrEqual(1e-12);
    expect(Math.abs(INCHES_PER_METER - 39.37007874015748)).toBeLessThanOrEqual(1e-9);
  });
});

describe("isSkpBytes header detection", () => {
  it("returns true for VFF 2021+ bytes from exportSceneToSkp", () => {
    const bytes = exportSceneToSkp({ meshes: [heroBox()], curves: [] }, { format: "vff" });
    expect(bytes.length).toBeGreaterThan(0);
    expect(isSkpBytes(bytes)).toBe(true);
  });

  it("returns true for Classic 2017 bytes and carries the MFC magic", () => {
    const bytes = exportSceneToSkp({ meshes: [heroBox()], curves: [] }, { format: "2017" });
    expect(isSkpBytes(bytes)).toBe(true);
    expect([bytes[0], bytes[1], bytes[2], bytes[3]]).toEqual([0xff, 0xfe, 0xff, 0x0e]);
  });

  it("returns false for an empty / too-short buffer", () => {
    expect(isSkpBytes(new Uint8Array(0))).toBe(false);
    expect(isSkpBytes(new Uint8Array([0xff, 0xfe]))).toBe(false);
  });

  it("returns false for DXF text, JSON text and random non-SKP bytes", () => {
    const dxf = new TextEncoder().encode("0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1032\n");
    const json = new TextEncoder().encode('{"meshes":[],"curves":[]}');
    const random = new Uint8Array(128).fill(0xab);
    expect(isSkpBytes(dxf)).toBe(false);
    expect(isSkpBytes(json)).toBe(false);
    expect(isSkpBytes(random)).toBe(false);
  });
});

describe("VFF 2021+ write -> read round-trip (exact geometry)", () => {
  it("produces bytes passing openskp checkIntegrity", () => {
    expect(checkIntegrity(exportHeroVff())).toBe(true);
  });

  it("re-imports at least one mesh with at least 12 triangles", () => {
    const result = importSkpBytes(exportHeroVff());
    expect(result.meshes.length).toBeGreaterThanOrEqual(1);
    expect(totalTriangles(result.meshes)).toBeGreaterThanOrEqual(12);
    expect(result.stats.triangles).toBe(totalTriangles(result.meshes));
  });

  it("preserves the signed volume of the closed 10x4x3 box (120 m3)", () => {
    const result = importSkpBytes(exportHeroVff());
    const details = result.meshes
      .map(
        (m) =>
          `vol=${signedVolume([m]).toFixed(4)} tris=${m.indices.length / 3} color=${m.color.join(",")} op=${m.opacity} layer=${m.layer} name=${m.name}`,
      )
      .join(" | ");
    const front = outwardMeshes(result.meshes);
    expect(front.length, details).toBeGreaterThanOrEqual(1);
    // The inward default-back-material copies are imported too (see outwardMeshes).
    expect(result.meshes.some((m) => signedVolume([m]) < 0), details).toBe(true);
    expect(Math.abs(signedVolume(front) - 120.0), details).toBeLessThanOrEqual(1e-3);
  });

  it("preserves the exact Z-up metre bounding box [0,0,0]..[10,4,3]", () => {
    const result = importSkpBytes(exportHeroVff());
    const { min, max } = boundingBox(result.meshes);
    expectVecClose(min, [0, 0, 0], 1e-3);
    expectVecClose(max, [10, 4, 3], 1e-3);
  });

  it("preserves the A-WALL layer name on meshes and in the layer list", () => {
    const result = importSkpBytes(exportHeroVff());
    expect(result.layers.map((l) => l.name)).toContain("A-WALL");
    expect(result.meshes.some((m) => m.layer === "A-WALL")).toBe(true);
  });

  it("preserves RGB colour [220, 90, 40] within +-1 per channel", () => {
    const result = importSkpBytes(exportHeroVff());
    const frontWallMeshes = outwardMeshes(result.meshes.filter((m) => m.layer === "A-WALL"));
    expect(frontWallMeshes.length).toBeGreaterThanOrEqual(1);
    for (const mesh of frontWallMeshes) {
      expectVecClose(mesh.color, [220, 90, 40], 1);
    }
  });

  it("preserves opacity 0.75 within 0.02", () => {
    const result = importSkpBytes(exportHeroVff());
    const frontWallMeshes = outwardMeshes(result.meshes.filter((m) => m.layer === "A-WALL"));
    expect(frontWallMeshes.length).toBeGreaterThanOrEqual(1);
    for (const mesh of frontWallMeshes) {
      expect(typeof mesh.opacity).toBe("number");
      expect(Math.abs((mesh.opacity ?? -1) - 0.75)).toBeLessThanOrEqual(0.02);
    }
  });

  it("imports only finite, unit-length vertex normals", () => {
    const result = importSkpBytes(exportHeroVff());
    expect(result.meshes.length).toBeGreaterThanOrEqual(1);
    for (const mesh of result.meshes) {
      expect(mesh.normals.length).toBe(mesh.positions.length);
      for (const n of mesh.normals) {
        expect(n.every((v) => Number.isFinite(v))).toBe(true);
        expect(Math.abs(Math.hypot(n[0], n[1], n[2]) - 1)).toBeLessThanOrEqual(1e-3);
      }
    }
  });
});

describe("SketchUp 2017 Classic write -> read round-trip", () => {
  function export2017(): Uint8Array {
    return exportSceneToSkp(
      { meshes: [makeBoxMesh({ size: [6, 5, 2], layer: "A-WALL" })], curves: [] },
      { format: "2017" },
    );
  }

  it("preserves the exact bounding box [0..6, 0..5, 0..2]", () => {
    const result = importSkpBytes(export2017());
    expect(result.meshes.length).toBeGreaterThanOrEqual(1);
    const { min, max } = boundingBox(result.meshes);
    expectVecClose(min, [0, 0, 0], 1e-3);
    expectVecClose(max, [6, 5, 2], 1e-3);
  });

  it("preserves the volume of the 6x5x2 box (60 m3)", () => {
    const result = importSkpBytes(export2017());
    expect(totalTriangles(result.meshes)).toBeGreaterThanOrEqual(12);
    const details = result.meshes
      .map((m) => `vol=${signedVolume([m]).toFixed(4)} tris=${m.indices.length / 3} color=${m.color.join(",")} op=${m.opacity}`)
      .join(" | ");
    const front = outwardMeshes(result.meshes);
    expect(front.length, details).toBeGreaterThanOrEqual(1);
    expect(Math.abs(signedVolume(front) - 60.0), details).toBeLessThanOrEqual(1e-3);
  });

  it("preserves the A-WALL layer name through the Classic format", () => {
    const result = importSkpBytes(export2017());
    expect(result.layers.map((l) => l.name)).toContain("A-WALL");
    expect(result.meshes.some((m) => m.layer === "A-WALL")).toBe(true);
  });
});

describe("loose curves / polylines & multi-layer preservation", () => {
  function exportMeshPlusCurve(): Uint8Array {
    return exportSceneToSkp(
      { meshes: [heroBox()], curves: [makeCurve()] },
      { format: "vff" },
    );
  }

  it("re-imports the loose polyline with Z-up metre coordinates intact", () => {
    const result = importSkpBytes(exportMeshPlusCurve());
    expect(result.curves.length).toBeGreaterThanOrEqual(1);
    const expected: Pt3[] = [
      [0, 0, 0],
      [5, 0, 0],
      [5, 3, 2],
    ];
    const match = result.curves.find((c) => c.points.length === 3);
    expect(match, "a 3-point polyline curve must survive the round-trip").toBeDefined();
    match!.points.forEach((p, i) => {
      expectVecClose([p.x, p.y, p.z], expected[i], 1e-3);
    });
  });

  it("keeps the curve open (closed=false), Polyline kind, on layer A-GRID", () => {
    const result = importSkpBytes(exportMeshPlusCurve());
    const curve = result.curves.find((c) => c.layer === "A-GRID");
    expect(curve, "curve on A-GRID must exist").toBeDefined();
    expect(curve!.closed).toBe(false);
    expect(curve!.kind).toBe("Polyline");
    expect(result.layers.map((l) => l.name)).toContain("A-GRID");
  });

  it("preserves both A-WALL and A-GRID layers in the same file", () => {
    const result = importSkpBytes(exportMeshPlusCurve());
    const names = result.layers.map((l) => l.name);
    expect(names).toContain("A-WALL");
    expect(names).toContain("A-GRID");
    expect(result.stats.layers).toBeGreaterThanOrEqual(2);
    expect(result.meshes.length).toBeGreaterThanOrEqual(1);
  });
});

describe("selection scope & exact B-Rep honesty gate", () => {
  it("selectedOnly exports only m1 and excludes m2", () => {
    const m1 = makeBoxMesh({ id: "m1", size: [1, 1, 1], layer: "A-WALL" });
    const m2 = makeBoxMesh({ id: "m2", origin: [10, 0, 0], size: [2, 2, 2], layer: "B-OTHER" });
    const bytes = exportSceneToSkp(
      { meshes: [m1, m2], curves: [] },
      { format: "vff", selectedOnly: true, selectedMeshIds: new Set(["m1"]) },
    );
    const result = importSkpBytes(bytes);
    expect(result.meshes.length).toBeGreaterThanOrEqual(1);
    const { max } = boundingBox(result.meshes);
    expect(max[0]).toBeLessThanOrEqual(1 + 1e-3);
    const details = result.meshes
      .map((m) => `vol=${signedVolume([m]).toFixed(4)} tris=${m.indices.length / 3} color=${m.color.join(",")} op=${m.opacity} layer=${m.layer}`)
      .join(" | ");
    const front = outwardMeshes(result.meshes);
    expect(front.length, details).toBeGreaterThanOrEqual(1);
    expect(Math.abs(signedVolume(front) - 1.0), details).toBeLessThanOrEqual(1e-3);
  });

  it("selectedOnly without the curve selected excludes the loose curve", () => {
    const bytes = exportSceneToSkp(
      { meshes: [makeBoxMesh({ id: "m1", size: [1, 1, 1] })], curves: [makeCurve()] },
      {
        format: "vff",
        selectedOnly: true,
        selectedMeshIds: new Set(["m1"]),
        selectedCurveIds: new Set<string>(),
      },
    );
    const result = importSkpBytes(bytes);
    expect(result.meshes.length).toBeGreaterThanOrEqual(1);
    expect(result.curves.length).toBe(0);
  });

  it("hasExactBrep without tessellateExact throws the TessellateExact=Yes refusal", () => {
    expect(() =>
      exportSceneToSkp({ meshes: [heroBox()], curves: [], hasExactBrep: true }, { format: "vff" }),
    ).toThrow(/TessellateExact=Yes/);
  });

  it("hasExactBrep with tessellateExact: true succeeds cleanly", () => {
    const bytes = exportSceneToSkp(
      { meshes: [heroBox()], curves: [], hasExactBrep: true },
      { format: "vff", tessellateExact: true },
    );
    expect(isSkpBytes(bytes)).toBe(true);
    expect(checkIntegrity(bytes)).toBe(true);
  });

  it("empty export (0 meshes & 0 curves) throws explicitly", () => {
    expect(() => exportSceneToSkp({ meshes: [], curves: [] }, { format: "vff" })).toThrow(
      /nothing to export/i,
    );
  });
});

describe("precision, budget & corrupt-input guards", () => {
  it("rejects a survey-coordinate mesh at x=500000 m instead of silently warping it", () => {
    const farAway = makeBoxMesh({ origin: [500_000, 0, 0], size: [1, 1, 1] });
    let bytes: Uint8Array;
    try {
      bytes = exportSceneToSkp({ meshes: [farAway], curves: [] }, { format: "vff" });
    } catch (e) {
      // Rejection at export time must name the precision problem.
      expect(String(e instanceof Error ? e.message : e)).toMatch(/precision|0\.5 ?mm/i);
      return;
    }
    // Rejection at import time: no warped mesh may pass through.
    const result = importSkpBytes(bytes);
    expect(result.meshes.length).toBe(0);
    const report = [...result.skipped.map((s) => s.reason), ...result.warnings].join("\n");
    expect(report).toMatch(/precision|0\.5 ?mm/i);
  });

  it("enforces maxTriangles budget on import of the 12-triangle box", () => {
    const bytes = exportSceneToSkp({ meshes: [heroBox()], curves: [] }, { format: "vff" });
    let result: ReturnType<typeof importSkpBytes>;
    try {
      result = importSkpBytes(bytes, { maxTriangles: 4 });
    } catch (e) {
      expect(String(e instanceof Error ? e.message : e)).toMatch(/budget/i);
      return;
    }
    expect(totalTriangles(result.meshes)).toBeLessThanOrEqual(4);
    const report = [...result.skipped.map((s) => s.reason), ...result.warnings].join("\n");
    expect(report).toMatch(/budget/i);
  });

  it("throws cleanly on non-finite (NaN) mesh vertex coordinates on export", () => {
    const mesh = makeBoxMesh({ size: [1, 1, 1] });
    mesh.positions[0] = [Number.NaN, 0, 0];
    expect(() => exportSceneToSkp({ meshes: [mesh], curves: [] }, { format: "vff" })).toThrow(
      /non-finite/i,
    );
  });

  it("throws cleanly on non-finite (Infinity) curve coordinates on export", () => {
    const curve = makeCurve({
      points: [
        { x: 0, y: 0, z: 0 },
        { x: Number.POSITIVE_INFINITY, y: 3, z: 2 },
      ],
    });
    expect(() =>
      exportSceneToSkp({ meshes: [makeBoxMesh({ size: [1, 1, 1] })], curves: [curve] }, { format: "vff" }),
    ).toThrow(/non-finite/i);
  });

  it("throws cleanly on truncated VFF bytes and on a header-only corrupt file", () => {
    const bytes = exportHeroVff();
    const truncated = bytes.subarray(0, Math.floor(bytes.length / 2));
    expect(() => importSkpBytes(truncated)).toThrow();

    const fake = new Uint8Array(64);
    fake.set([0xff, 0xfe, 0xff, 0x0e]);
    const label = "SketchUp Model";
    for (let i = 0; i < label.length; i += 1) {
      fake[4 + i * 2] = label.charCodeAt(i);
    }
    expect(isSkpBytes(fake)).toBe(true);
    expect(() => importSkpBytes(fake)).toThrow();
  });

  it("createVff builder output imports cleanly and reports skipped/warnings arrays", () => {
    const builder = createVff();
    const material = builder.addMaterial("probe_mat", [200, 30, 30], 1);
    const layer = builder.addLayer("L-PROBE", { color: [200, 30, 30], hidden: false });
    const inch = INCHES_PER_METER;
    const quad: Pt3[] = [
      [0, 0, 0],
      [inch, 0, 0],
      [inch, inch, 0],
      [0, inch, 0],
    ];
    builder.addFace([quad[0], quad[1], quad[2]], { material, layer });
    builder.addFace([quad[0], quad[2], quad[3]], { material, layer });
    const bytes = builder.toBytes();
    expect(bytes.length).toBeGreaterThan(0);
    expect(checkIntegrity(bytes)).toBe(true);
    expect(isSkpBytes(bytes)).toBe(true);

    const result = importSkpBytes(bytes);
    expect(Array.isArray(result.skipped)).toBe(true);
    expect(Array.isArray(result.warnings)).toBe(true);
    expect(result.stats.meshes).toBe(result.meshes.length);
    expect(result.stats.triangles).toBe(totalTriangles(result.meshes));
    // Every skipped/warning entry must be a clean, human-readable report.
    for (const s of result.skipped) {
      expect(typeof s.kind).toBe("string");
      expect(typeof s.reason).toBe("string");
      expect(s.reason.length).toBeGreaterThan(0);
    }
  });
});

describe("bundle isolation & menu/command wiring", () => {
  it("App.tsx has NO static value import of openskp/skpExchange/readSkp, only dynamic import()", () => {
    expect(appSource).not.toMatch(/from\s+["']openskp["']/);
    expect(appSource).not.toMatch(/from\s+["']\.\/cad\/skpExchange["']/);
    expect(appSource).not.toMatch(/from\s+["']\.\/cad\/readSkp["']/);
    expect(appSource).not.toMatch(/import\s+["'](?:openskp|\.\/cad\/skpExchange|\.\/cad\/readSkp)["']/);
    const dynamicCadImports = appSource.match(/import\([^)]*cad\/(skpExchange|readSkp)[^)]*\)/g) ?? [];
    expect(dynamicCadImports, dynamicCadImports.join(" ;; ")).not.toEqual([]);
  });

  it("dispatches the SKP picker and preserves export version, selected-only and exact tessellation", async () => {
    const calls:unknown[]=[];
    const handlers={
      openSkp:()=>{calls.push("picker");},openCad:()=>{throw Error("wrong picker");},
      log:()=>{},handleExportCad:async()=>{throw Error("wrong export");},
      handleExportSkp:async (options?:{format?:"vff"|"2017";selectedOnly?:boolean;tessellateExact?:boolean})=>{calls.push(options);},
    };
    await routeSelectionExchange("ImportSKP",{},handlers);
    await routeSelectionExchange("ExportSKP",{Format:"2017",SelectedOnly:"Yes",TessellateExact:"on"},handlers);
    expect(calls).toEqual(["picker",{format:"2017",selectedOnly:true,tessellateExact:true}]);
  });
});
