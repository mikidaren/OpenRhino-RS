/*
 * Q-6B: browser 9-format CAD importers + lazy gap-fill loader.
 *
 * Round-trip tests export with the existing cadIo / cadIoR6 serializers
 * and re-import through `cadIoImport`, asserting triangle/curve counts
 * and finite coordinates. Lazy-loader tests dispatch one real command
 * through each of the six packs via `lazyGapFillLoader`.
 */
import { describe, expect, it } from "vitest";
import { decodeDxfImport } from "../cad/decodeDxfImport";
import { cadDocumentToScene, parseDxfText } from "../cad/tomoCad";
import { isSupportedCadFilename } from "../viewport/studioEnv";
import {
  meshesAndCurvesTo3dmBytes,
  meshesAndCurvesToDxf,
  meshesToGlbBytes,
  meshesToGltfJson,
  meshesToObj,
  meshesToPly,
  meshesToStl,
  sceneToSvg2D,
} from "../core/geometry/cadIo";
import {
  importCadFileBytes,
  parse3dmBytes,
  parseGltfOrGlbBytes,
  parseObj,
  parseOff,
  parsePlyBytes,
  parseStlBytes,
  parseSvgCurves,
  type CadImportResult,
} from "../core/geometry/cadIoImport";
import {
  dispatchLazyGapFillCommand,
  executeGapFillR610CommandLazy,
  executeGapFillR611CommandLazy,
  executeGapFillR67CommandLazy,
  executeGapFillR68CommandLazy,
  executeGapFillR92CommandLazy,
  executeWorkflowCommandR69Lazy,
  isGapFillPackLoaded,
  tryExecuteGapFillR67CommandSync,
  tryExecuteGapFillR92CommandSync,
  type GapFillR67Ctx,
  type GapFillR68Ctx,
  type GapFillR610Ctx,
  type GapFillR611Ctx,
  type GapFillR92Ctx,
  type WorkflowR69Ctx,
} from "../rhino/lazyGapFillLoader";
import type { CurveData, TriMeshData } from "../types/blueprint";

/* ------------------------------------------------------------------ */
/* fixtures                                                            */
/* ------------------------------------------------------------------ */

const enc = (s: string): Uint8Array => new TextEncoder().encode(s);

function tetraMesh(): TriMeshData {
  return {
    id: "tetra",
    name: "Tetra",
    layer: "Default",
    color: [200, 30, 30],
    positions: [
      [-1, -1, -1],
      [1, -1, -1],
      [0, 1, -1],
      [0, 0, 1],
    ],
    normals: [],
    indices: [0, 1, 2, 0, 1, 3, 1, 2, 3, 2, 0, 3],
    edges: [],
  };
}

function squareCurve(closed = false): CurveData {
  return {
    id: "sq",
    name: "Square",
    layer: "Default",
    color: [61, 211, 245],
    points: [
      { x: -2, y: -2, z: 0 },
      { x: 2, y: -2, z: 0 },
      { x: 2, y: 2, z: 0 },
      { x: -2, y: 2, z: 0 },
    ],
    closed,
    kind: "Polyline",
  };
}

function expectFiniteMeshes(result: CadImportResult, expectedTriangles: number): TriMeshData[] {
  expect(result.meshes.length).toBeGreaterThan(0);
  let triangles = 0;
  for (const mesh of result.meshes) {
    triangles += Math.floor(mesh.indices.length / 3);
    for (const p of mesh.positions) {
      expect(Number.isFinite(p[0]) && Number.isFinite(p[1]) && Number.isFinite(p[2])).toBe(true);
    }
    for (const idx of mesh.indices) {
      expect(Number.isInteger(idx) && idx >= 0 && idx < mesh.positions.length).toBe(true);
    }
  }
  expect(triangles).toBe(expectedTriangles);
  return result.meshes;
}

function expectFiniteCurves(curves: CurveData[], minCount = 1): CurveData[] {
  expect(curves.length).toBeGreaterThanOrEqual(minCount);
  for (const c of curves) {
    for (const p of c.points) {
      expect(Number.isFinite(p.x) && Number.isFinite(p.y) && Number.isFinite(p.z)).toBe(true);
    }
  }
  return curves;
}

function bounds(mesh: TriMeshData): { min: number[]; max: number[] } {
  const min = [Infinity, Infinity, Infinity];
  const max = [-Infinity, -Infinity, -Infinity];
  for (const p of mesh.positions) {
    for (let axis = 0; axis < 3; axis += 1) {
      if (p[axis] < min[axis]) min[axis] = p[axis];
      if (p[axis] > max[axis]) max[axis] = p[axis];
    }
  }
  return { min, max };
}

type TetraTris = [TriMeshData["positions"][number], TriMeshData["positions"][number], TriMeshData["positions"][number]][];

function tetraTris(): TetraTris {
  const mesh = tetraMesh();
  const tris: TetraTris = [];
  for (let i = 0; i + 2 < mesh.indices.length; i += 3) {
    tris.push([
      mesh.positions[mesh.indices[i] as number] as TetraTris[number][number],
      mesh.positions[mesh.indices[i + 1] as number] as TetraTris[number][number],
      mesh.positions[mesh.indices[i + 2] as number] as TetraTris[number][number],
    ]);
  }
  return tris;
}

function binaryStlBytes(headerText: string): Uint8Array {
  const tris = tetraTris();
  const out = new Uint8Array(84 + tris.length * 50);
  const view = new DataView(out.buffer);
  const header = headerText.slice(0, 80);
  for (let i = 0; i < header.length; i += 1) out[i] = header.charCodeAt(i) & 0xff;
  view.setUint32(80, tris.length, true);
  tris.forEach((tri, t) => {
    let off = 84 + t * 50;
    for (let a = 0; a < 3; a += 1) {
      view.setFloat32(off, 0, true); // normal (ignored by parsers)
      off += 4;
    }
    for (const p of tri) {
      view.setFloat32(off, p[0], true);
      view.setFloat32(off + 4, p[1], true);
      view.setFloat32(off + 8, p[2], true);
      off += 12;
    }
    view.setUint16(off, 0, true);
  });
  return out;
}

/* ------------------------------------------------------------------ */
/* OBJ                                                                 */
/* ------------------------------------------------------------------ */

describe("parseObj / importCadFileBytes (.obj)", () => {
  it("round-trips the OBJ exporter (indexed positions preserved)", () => {
    const text = meshesToObj([tetraMesh()]);
    const result = parseObj(text, "tetra.obj");
    const meshes = expectFiniteMeshes(result, 4);
    expect(meshes[0]?.positions.length).toBe(4);
    expect(result.curves).toHaveLength(0);
    const b = bounds(meshes[0] as TriMeshData);
    expect(b.min[0]).toBeCloseTo(-1);
    expect(b.max[2]).toBeCloseTo(1);
  });

  it("retains independent edit targets for OBJ groups with shared global and relative indices", () => {
    const { meshes } = parseObj([
      "o Building", "v 400 500 1", "v 402 500 1", "v 400 502 1",
      "v 410 500 1", "v 412 500 1", "v 410 502 1",
      "g Structure", "f 1 2 3", "g Marker", "f -3 -2 -1",
    ].join("\n"));
    expect(meshes.map(m => [m.name, m.layer, m.positions[0], m.indices])).toEqual([
      ["Building / Structure", "Default", [400, 500, 1], [0,1,2]],
      ["Building / Marker", "Default", [410, 500, 1], [0,1,2]],
    ]);
  });
  it("does not duplicate geometry for multiple group labels, and resets group labels at objects", () => {
    const { meshes } = parseObj([
      "v 0 0 0", "v 1 0 0", "v 0 1 0", "v 0 0 1",
      "o First", "g A B", "f 1 2 3 # One face, two memberships",
      "g A B", "f 1 2 4",
      "o Second", "f 1 3 4",
    ].join("\n"));
    expect(meshes.map(m => [m.name, m.indices.length])).toEqual([["First / A B", 6], ["Second", 3]]);
  });
  it.each(["f 1 2 999", "f 1 2 3junk", "f -9 2 3"])(
    "rejects malformed OBJ geometry without returning phantom meshes (%s)", (face) => {
      expect(() => parseObj("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n"+face)).toThrow(/Invalid OBJ face/);
    });
  it("does not shift face indices when an earlier vertex is malformed", () => {
    const vertices = "v missing 0 0\nv 1 0 0\nv 0 1 0\nv 0 0 1\n";
    expect(() => parseObj(vertices+"f 1 2 3")).toThrow(/Invalid OBJ face/);
    expect(parseObj(vertices+"f 2 3 4").meshes[0]?.positions).toEqual([[1,0,0],[0,1,0],[0,0,1]]);
  });
  it("routes .obj bytes through importCadFileBytes (case-insensitive ext)", () => {
    const result = importCadFileBytes("MODEL.OBJ", enc(meshesToObj([tetraMesh()])));
    expectFiniteMeshes(result, 4);
  });
});

/* ------------------------------------------------------------------ */
/* STL                                                                 */
/* ------------------------------------------------------------------ */

describe("parseStlBytes (ASCII + binary auto-detection)", () => {
  it("round-trips the ASCII STL exporter", () => {
    const text = meshesToStl([tetraMesh()]);
    const result = parseStlBytes(enc(text), "tetra.stl");
    const meshes = expectFiniteMeshes(result, 4);
    // Soup format: 3 duplicated vertices per triangle.
    expect(meshes[0]?.positions.length).toBe(12);
  });

  it("parses binary STL built from the same tetrahedron", () => {
    const result = parseStlBytes(binaryStlBytes("TOMO3D binary STL"), "tetra.stl");
    expectFiniteMeshes(result, 4);
  });

  it("still detects binary STL when the 80-byte header starts with 'solid'", () => {
    const result = importCadFileBytes("tetra.stl", binaryStlBytes("solid misleading binary header"));
    expectFiniteMeshes(result, 4);
  });
});

/* ------------------------------------------------------------------ */
/* PLY / DXF                                                           */
/* ------------------------------------------------------------------ */

describe("PLY and DXF import", () => {
  it("round-trips the PLY exporter", () => {
    const result = importCadFileBytes("tetra.ply", enc(meshesToPly([tetraMesh()])));
    expectFiniteMeshes(result, 4);
    expect(result.meshes[0]?.positions.length).toBe(4);
  });

  it("parsePlyBytes handles ASCII PLY directly", () => {
    const result = parsePlyBytes(enc(meshesToPly([tetraMesh()])), "tetra.ply");
    expectFiniteMeshes(result, 4);
  });

  it("round-trips DXF 3DFACE meshes and POLYLINE curves through the ImportCAD parser", () => {
    const text = meshesAndCurvesToDxf([tetraMesh()], [squareCurve(false)]);
    const result = cadDocumentToScene(parseDxfText(decodeDxfImport(enc(text))));
    expectFiniteMeshes(result, 4);
    const curves = expectFiniteCurves(result.curves, 1);
    expect(curves.some((c) => c.points.length === 4)).toBe(true);
  });

  function lineDxf(hasUnits: boolean) {
    return enc([
      0,"SECTION",2,"HEADER",9,"$ACADVER",1,"AC1021",
      ...(hasUnits ? [9,"$INSUNITS",70,4] : []),0,"ENDSEC",
      0,"SECTION",2,"ENTITIES",0,"LINE",8,"Axes",10,0,20,0,30,0,
      11,6000,21,0,31,0,0,"ENDSEC",0,"EOF","",
    ].join("\n"));
  }

  it("does not let accepted CAD drops or content sniffing bypass DXF unit confirmation", () => {
    for (const name of ["grid.dxf#copy", "grid.dxf "]) {
      expect(isSupportedCadFilename(name)).toBe(true);
      expect(/\.(dxf|dwg)$/i.test(name)).toBe(false); // App uses the generic router for these names.
    }
    for (const hasUnits of [true,false]) {
      const bytes = lineDxf(hasUnits);
      for (const name of ["grid.dxf#copy", "grid.dxf ", "grid.txt", "grid", "grid.dxf"]) {
        expect(() => importCadFileBytes(name, bytes)).toThrow(/ImportCAD.*drawing units/);
      }
    }
  });

  it("keeps the calibrated ImportCAD path for declared and manually confirmed millimetres", () => {
    const declared = parseDxfText(decodeDxfImport(lineDxf(true)));
    const undeclared = parseDxfText(decodeDxfImport(lineDxf(false)));
    expect(declared.insunits).toBe(4);
    expect(undeclared.unitLabel).toBe("Unitless");
    expect(cadDocumentToScene(declared).curves[0]?.points[1]?.x).toBe(6);
    expect(cadDocumentToScene(undeclared,{unitScaleOverride:.001}).curves[0]?.points[1]?.x).toBe(6);
  });
});

/* ------------------------------------------------------------------ */
/* glTF / GLB                                                          */
/* ------------------------------------------------------------------ */

describe("parseGltfOrGlbBytes (.gltf + .glb)", () => {
  it("round-trips self-contained glTF JSON (base64 embedded buffer)", () => {
    const json = meshesToGltfJson([tetraMesh()]);
    const result = parseGltfOrGlbBytes(enc(json), "tetra.gltf");
    const meshes = expectFiniteMeshes(result, 4);
    expect(meshes[0]?.positions.length).toBe(4);
  });

  it("round-trips binary GLB through the router", () => {
    const result = importCadFileBytes("tetra.glb", meshesToGlbBytes([tetraMesh()]));
    expectFiniteMeshes(result, 4);
  });

  it("imports only reachable nodes of the declared default glTF scene", () => {
    const doc = JSON.parse(meshesToGltfJson([tetraMesh()]));
    doc.meshes.push({...doc.meshes[0], name:"Alternate Resource"});
    doc.meshes.push({...doc.meshes[0], name:"Unused Resource"});
    doc.nodes = [
      { name:"Alternate", mesh:1, translation:[500,0,1000] },
      { name:"Parent", translation:[400,20,500], children:[2,3] },
      { name:"Anchor", mesh:0, translation:[1,2,3] },
      { name:"Marker", mesh:0, translation:[11,4,9] },
    ];
    doc.scenes = [{nodes:[0]}, {nodes:[1]}];
    doc.scene = 1;
    const { meshes } = parseGltfOrGlbBytes(enc(JSON.stringify(doc)));
    expect(meshes.map(m => m.name)).toEqual(["Anchor","Marker"]);
    expect(bounds(meshes[0]).min).toEqual([400,21,502]);
    expect(bounds(meshes[1]).min).toEqual([410,23,508]);
  });
  it("does not expand an empty selected glTF scene into any geometry", () => {
    const doc = JSON.parse(meshesToGltfJson([tetraMesh()]));
    doc.scenes = [{}];
    expect(parseGltfOrGlbBytes(enc(JSON.stringify(doc)))).toEqual({meshes:[],curves:[]});
  });
  it("continues to import genuinely scene-less glTF geometry libraries", () => {
    const doc = JSON.parse(meshesToGltfJson([tetraMesh()]));
    delete doc.scene;
    delete doc.scenes;
    delete doc.nodes;
    expectFiniteMeshes(parseGltfOrGlbBytes(enc(JSON.stringify(doc))),4);
  });
  it("applies node translation from glTF JSON", () => {
    const doc = JSON.parse(meshesToGltfJson([tetraMesh()])) as {
      nodes: Array<Record<string, unknown>>;
    };
    (doc.nodes[0] as Record<string, unknown>)["translation"] = [10, 0, 0];
    const result = parseGltfOrGlbBytes(enc(JSON.stringify(doc)), "moved.gltf");
    const meshes = expectFiniteMeshes(result, 4);
    const b = bounds(meshes[0] as TriMeshData);
    expect(b.min[0]).toBeCloseTo(9);
    expect(b.max[0]).toBeCloseTo(11);
  });
});

/* ------------------------------------------------------------------ */
/* SVG                                                                 */
/* ------------------------------------------------------------------ */

describe("parseSvgCurves (.svg)", () => {
  const handSvg = [
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">`,
    `<line id="edge" x1="0" y1="0" x2="10" y2="0"/>`,
    `<polyline points="0,10 5,15 10,10"/>`,
    `<polygon points="20,20 30,20 30,30 20,30"/>`,
    `<rect x="40" y="40" width="10" height="5"/>`,
    `<circle cx="50" cy="50" r="8"/>`,
    `<path id="profile" d="M 0 0 L 10 0 H 20 V 5 Z"/>`,
    `</svg>`,
  ].join("\n");

  it("parses line/polyline/polygon/rect/circle/path elements", () => {
    const result = parseSvgCurves(handSvg);
    expect(result.meshes).toHaveLength(0);
    const curves = expectFiniteCurves(result.curves, 6);

    const line = curves.find((c) => c.name === "edge") as CurveData;
    expect(line.kind).toBe("Line");
    expect(line.points).toHaveLength(2);
    expect(line.points[1]?.x).toBe(10);

    const polygon = curves.find((c) => c.kind === "Polygon") as CurveData;
    expect(polygon.closed).toBe(true);
    expect(polygon.points).toHaveLength(4);

    const rect = curves.find((c) => c.kind === "Rectangle") as CurveData;
    expect(rect.closed).toBe(true);
    expect(rect.points).toHaveLength(4);
    expect(rect.points[2]?.x).toBe(50);
    expect(rect.points[2]?.y).toBe(45);

    const circle = curves.find((c) => c.kind === "Circle") as CurveData;
    expect(circle.closed).toBe(true);
    expect(circle.points.length).toBeGreaterThanOrEqual(16);
    expect(circle.points[0]?.x).toBeCloseTo(58);

    const path = curves.find((c) => c.name === "profile") as CurveData;
    expect(path.closed).toBe(true);
    expect(path.points.map((p) => [p.x, p.y])).toEqual([
      [0, 0],
      [10, 0],
      [20, 0],
      [20, 5],
    ]);
  });

  it("routes .svg bytes through importCadFileBytes", () => {
    const result = importCadFileBytes("drawing.svg", enc(handSvg));
    expectFiniteCurves(result.curves, 6);
  });

  it("round-trips sceneToSvg2D output (polygons + polyline + background rect)", () => {
    const svg = sceneToSvg2D([tetraMesh()], [squareCurve(false)]);
    const result = importCadFileBytes("scene.svg", enc(svg));
    const curves = expectFiniteCurves(result.curves, 6);
    // 4 triangle polygons + 1 background rect + 1 curve polyline.
    expect(curves.filter((c) => c.kind === "Polygon").length).toBeGreaterThanOrEqual(4);
    expect(curves.some((c) => c.kind === "Polyline" && c.points.length === 4)).toBe(true);
  });
});

/* ------------------------------------------------------------------ */
/* OFF                                                                 */
/* ------------------------------------------------------------------ */

describe("parseOff (.off)", () => {
  const offText = [
    "OFF",
    "4 4 0",
    "-1 -1 -1",
    "1 -1 -1",
    "0 1 -1",
    "0 0 1",
    "3 0 2 1",
    "3 0 1 3",
    "3 1 2 3",
    "3 2 0 3",
    "",
  ].join("\n");

  it("parses an OFF tetrahedron (indexed)", () => {
    const result = parseOff(offText, "tetra.off");
    const meshes = expectFiniteMeshes(result, 4);
    expect(meshes[0]?.positions.length).toBe(4);
  });

  it("routes .off bytes through importCadFileBytes", () => {
    expectFiniteMeshes(importCadFileBytes("tetra.off", enc(offText)), 4);
  });
});

/* ------------------------------------------------------------------ */
/* 3DM                                                                 */
/* ------------------------------------------------------------------ */

describe("parse3dmBytes (.3dm)", () => {
  it("round-trips TOMO3D 3DM mesh + curve chunks", () => {
    const bytes = meshesAndCurvesTo3dmBytes([tetraMesh()], [squareCurve(true)]);
    const result = parse3dmBytes(bytes, "scene.3dm");
    const meshes = expectFiniteMeshes(result, 4);
    expect(meshes[0]?.positions.length).toBe(4);
    const curves = expectFiniteCurves(result.curves, 1);
    expect(curves[0]?.closed).toBe(true);
    expect(curves[0]?.points).toHaveLength(4);
    expect(curves[0]?.points[2]?.x).toBeCloseTo(2);
  });

  it("routes .3dm bytes through importCadFileBytes", () => {
    const bytes = meshesAndCurvesTo3dmBytes([tetraMesh()], []);
    expectFiniteMeshes(importCadFileBytes("scene.3dm", bytes), 4);
  });
});

/* ------------------------------------------------------------------ */
/* Router robustness                                                   */
/* ------------------------------------------------------------------ */

describe("importCadFileBytes router robustness", () => {
  it("sniffs binary STL content behind an unknown extension", () => {
    const result = importCadFileBytes("model.bin", binaryStlBytes("TOMO3D sniff test"));
    expectFiniteMeshes(result, 4);
  });

  it("throws a descriptive error for unsupported formats", () => {
    expect(() => importCadFileBytes("model.xyz", enc("not cad at all"))).toThrow(/Unsupported CAD import format/);
  });

  it("returns empty geometry (not a crash) for empty/garbage payloads", () => {
    expect(parseObj("", "empty.obj")).toEqual({ meshes: [], curves: [] });
    expect(parseOff("", "empty.off").meshes).toHaveLength(0);
    expect(parseStlBytes(new Uint8Array([1, 2, 3]), "tiny.stl").meshes).toHaveLength(0);
    expect(parseSvgCurves("<svg></svg>").curves).toHaveLength(0);
  });
});

/* ------------------------------------------------------------------ */
/* lazyGapFillLoader                                                   */
/* ------------------------------------------------------------------ */

interface MockState {
  meshes: TriMeshData[];
  curves: CurveData[];
  logs: string[];
  displayMode: string;
  clipping: { enabled: boolean; patch?: Record<string, unknown> } | undefined;
  openedOptions: string[] | undefined;
}

function makeLazyCtx(options: Record<string, string> = {}): { ctx: Record<string, unknown>; state: MockState } {
  const state: MockState = {
    meshes: [],
    curves: [],
    logs: [],
    displayMode: "shaded",
    clipping: undefined,
    openedOptions: undefined,
  };
  const layers = [{ name: "Default", color: [180, 180, 180] }];
  const ctx: Record<string, unknown> = {
    options,
    meshes: () => state.meshes,
    selectedMeshes: () => state.meshes,
    curves: () => state.curves,
    selectedCurves: () => state.curves,
    selectedCurve: () => state.curves[0] ?? null,
    cursor: [0, 0, 0],
    selectedMeshIds: () => state.meshes.map((m) => m.id),
    selectedCurveIds: () => state.curves.map((c) => c.id ?? ""),
    hiddenMeshIds: () => [],
    hiddenCurveIds: () => [],
    lockedMeshIds: () => [],
    lockedCurveIds: () => [],
    layers: () => layers,
    activeLayer: () => "Default",
    annotations: () => [],
    layoutSheet: () => ({}),
    sceneLights: () => [],
    selectedLightId: () => null,
    uvMappings: () => ({}),
    clipboard: () => ({ meshes: [], curves: [] }),
    viewportLayout: () => "4view",
    cameraPreset: () => "perspective",
    displayMode: () => state.displayMode,
    aids: {},
    clippingPlane: () => ({ enabled: false, axis: "z", position: 0 }),
    historyLinks: () => new Map<string, string>(),
    subDCages: () => new Map(),
    addMesh: (mesh: TriMeshData) => { state.meshes.push(mesh); },
    addMeshes: (meshes: TriMeshData[]) => { state.meshes.push(...meshes); },
    addCurve: (curve: CurveData) => { state.curves.push(curve); },
    addCurves: (curves: CurveData[]) => { state.curves.push(...curves); },
    updateMesh: () => undefined,
    updateCurve: () => undefined,
    removeMeshes: () => undefined,
    removeCurves: () => undefined,
    selectMeshes: () => undefined,
    selectCurves: () => undefined,
    setHiddenMeshIds: () => undefined,
    setHiddenCurveIds: () => undefined,
    setLockedMeshIds: () => undefined,
    setLockedCurveIds: () => undefined,
    setLayers: () => undefined,
    setActiveLayer: () => undefined,
    setAnnotations: () => undefined,
    setLayoutSheet: () => undefined,
    setLayoutOpen: () => undefined,
    setDisplayMode: (mode: string) => { state.displayMode = mode; },
    setCameraPreset: () => undefined,
    setViewportLayout: () => undefined,
    setClippingEnabled: (enabled: boolean, patch?: Record<string, unknown>) => {
      state.clipping = { enabled, patch };
    },
    setClippingPlane: (enabled: boolean, patch?: Record<string, unknown>) => {
      state.clipping = { enabled, patch };
    },
    setTurntable: () => undefined,
    setPointsOn: () => undefined,
    setSceneLights: () => undefined,
    setSelectedLightId: () => undefined,
    setUvMappings: () => undefined,
    setMappingWidgetVisible: () => undefined,
    setClipboard: () => undefined,
    setCplane: () => undefined,
    getCplane: () => ({ name: "Top", origin: [0, 0, 0], xAxis: [1, 0, 0], yAxis: [0, 1, 0], normal: [0, 0, 1] }),
    setOverlays: () => undefined,
    setAids: () => undefined,
    setOsnapEnabled: () => undefined,
    setOsnapFilter: () => undefined,
    setOrthoAngleDeg: () => undefined,
    setGridSnapStep: () => undefined,
    setOsnapRadiusPx: () => undefined,
    setCplanePlane: () => undefined,
    fitAll: () => undefined,
    fitSelected: () => undefined,
    captureViewport: () => undefined,
    openOptions: (section?: string) => { state.openedOptions = section ? [section] : []; },
    clearUndo: () => undefined,
    purgeRecordHistory: () => undefined,
    executeRaw: () => undefined,
    undo: () => undefined,
    redo: () => undefined,
    cancelPrompt: () => undefined,
    repeatLast: () => undefined,
    lastCommandName: () => "",
    commandNames: () => [],
    downloadText: () => true,
    setStatus: () => undefined,
    addSubDCage: () => undefined,
    commitSubDCage: () => undefined,
    log: (_kind: string, text: string) => { state.logs.push(text); },
  };
  return { ctx, state };
}

describe("lazyGapFillLoader", () => {
  it("sync fast-path reports null before any pack is loaded", () => {
    const { ctx } = makeLazyCtx();
    expect(isGapFillPackLoaded("r67")).toBe(false);
    expect(tryExecuteGapFillR67CommandSync("catenary", "", ctx as unknown as GapFillR67Ctx)).toBeNull();
    expect(tryExecuteGapFillR92CommandSync("gh2", "", ctx as unknown as GapFillR92Ctx)).toBeNull();
  });

  it("dispatches R6-7 (Catenary) via lazy import and creates a finite curve", async () => {
    const { ctx, state } = makeLazyCtx({ From: "-10,0,0", To: "10,0,0", Sag: "3" });
    const ok = await executeGapFillR67CommandLazy(
      "catenary",
      "From=-10,0,0 To=10,0,0 Sag=3",
      ctx as unknown as GapFillR67Ctx,
    );
    expect(ok).toBe(true);
    expect(state.curves.length).toBeGreaterThanOrEqual(1);
    expect((state.curves[0] as CurveData).points.length).toBeGreaterThanOrEqual(10);
    for (const p of (state.curves[0] as CurveData).points) {
      expect(Number.isFinite(p.x) && Number.isFinite(p.y) && Number.isFinite(p.z)).toBe(true);
    }
    // Loaded now: the sync fast-path returns a boolean, not null.
    expect(isGapFillPackLoaded("r67")).toBe(true);
    expect(tryExecuteGapFillR67CommandSync("nosuchcommandzz", "", ctx as unknown as GapFillR67Ctx)).toBe(false);
  });

  it("dispatches R6-8 (MeshBox) via lazy import with requested extents", async () => {
    const { ctx, state } = makeLazyCtx({ Width: "12", Depth: "8", Height: "6", Center: "0,0,10" });
    const ok = await executeGapFillR68CommandLazy(
      "meshbox",
      "Width=12 Depth=8 Height=6 Center=0,0,10",
      ctx as unknown as GapFillR68Ctx,
    );
    expect(ok).toBe(true);
    expect(state.meshes.length).toBeGreaterThanOrEqual(1);
    const b = bounds(state.meshes[0] as TriMeshData);
    expect(b.max[0] - b.min[0]).toBeCloseTo(12, 1);
    expect(b.max[1] - b.min[1]).toBeCloseTo(8, 1);
    expect(b.max[2] - b.min[2]).toBeCloseTo(6, 1);
  });

  it("dispatches R6-9 workflow (EnableClippingPlane) via lazy import", async () => {
    const { ctx, state } = makeLazyCtx({ Axis: "z", Position: "2" });
    const ok = await executeWorkflowCommandR69Lazy(
      "enableclippingplane",
      "Axis=z Position=2",
      ctx as unknown as WorkflowR69Ctx,
    );
    expect(ok).toBe(true);
    expect(state.clipping?.enabled).toBe(true);
    expect(state.logs.join("\n")).toMatch(/EnableClippingPlane:/);
  });

  it("dispatches R6-10 (RenderedViewport) via lazy import", async () => {
    const { ctx, state } = makeLazyCtx();
    const ok = await executeGapFillR610CommandLazy(
      "renderedviewport",
      "",
      ctx as unknown as GapFillR610Ctx,
    );
    expect(ok).toBe(true);
    expect(state.displayMode).toBe("rendered");
    expect(state.logs.join("\n")).toMatch(/RenderedViewport:/);
  });

  it("dispatches R6-11 (Purge) via lazy import", async () => {
    const { ctx, state } = makeLazyCtx();
    const ok = await executeGapFillR611CommandLazy("purge", "", ctx as unknown as GapFillR611Ctx);
    expect(ok).toBe(true);
    expect(state.logs.join("\n")).toMatch(/Purge:/);
  });

  it("dispatches R9-2 (GH2) via lazy import", async () => {
    const { ctx, state } = makeLazyCtx();
    const ok = await executeGapFillR92CommandLazy("gh2", "", ctx as unknown as GapFillR92Ctx);
    expect(ok).toBe(true);
    expect(state.logs.join("\n")).toMatch(/GH2:/);
    expect(isGapFillPackLoaded("r92")).toBe(true);
  });

  it("sequential dispatch returns false for unknown commands", async () => {
    const { ctx } = makeLazyCtx();
    const ok = await dispatchLazyGapFillCommand("definitelyunknowncommandzz", "", {
      r67: ctx as unknown as GapFillR67Ctx,
      r92: ctx as unknown as GapFillR92Ctx,
    });
    expect(ok).toBe(false);
  });
});
