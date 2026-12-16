/*
 * Deep dispatcher suite (Spec Q-3B): exercises every frontend command
 * dispatcher against a real mock scene (boxes, sphere, open plane, planar
 * & 3D curves, rails/profile, SubD box cage, layers, annotations) and
 * asserts geometric / state mutations — never just "returned true".
 */
import { beforeEach, describe, expect, it } from "vitest";
import { makeBox, makePlaneSurface, makeSphere } from "../core/geometry/meshBuilders";
import {
  createSubDBoxCage,
  subdCageToMesh,
  type SubDCage,
} from "../core/geometry/subd";
import { executeGapFillR67Command, type GapFillR67Ctx } from "../core/geometry/gapFillR67";
import {
  executeGapFillR68Command,
  gapFillR68SnapState,
  type GapFillR68Ctx,
} from "../core/geometry/gapFillR68";
import {
  executeWorkflowCommandR69,
  getWorkflowR69State,
  resetWorkflowR69State,
  type WorkflowR69Ctx,
} from "../rhino/workflowCommandsR69";
import {
  executeGapFillR610Command,
  getGapFillR610State,
  resetGapFillR610State,
  type GapFillR610Ctx,
} from "../rhino/gapFillR610";
import {
  executeGapFillR611Command,
  getGapFillR611State,
  resetGapFillR611State,
  type GapFillR611Ctx,
} from "../rhino/gapFillR611";
import {
  executeGapFillR92Command,
  getGapFillR92State,
  resetGapFillR92State,
  type GapFillR92Ctx,
} from "../rhino/gapFillR92";
import { defaultLayoutSheet, type DraftingAnnotation } from "../viewport/drafting";
import type { LayerState, Pt } from "../app/types";
import type { CurveData, TriMeshData, Vec3 } from "../types/blueprint";

/* ------------------------------------------------------------------ */
/* helpers                                                             */
/* ------------------------------------------------------------------ */

const v3 = (x: number, y: number, z: number): Vec3 => ({ x, y, z });

function mkCurve(
  id: string,
  name: string,
  pts: Array<[number, number, number]>,
  closed = false,
  kind: CurveData["kind"] = "Polyline",
  layer = "Default",
): CurveData {
  return { id, name, points: pts.map(([x, y, z]) => v3(x, y, z)), closed, kind, layer };
}

function boundsOf(mesh: TriMeshData): { min: Pt; max: Pt; size: Pt; center: Pt } {
  const min: Pt = [Infinity, Infinity, Infinity];
  const max: Pt = [-Infinity, -Infinity, -Infinity];
  for (const p of mesh.positions) {
    for (let i = 0; i < 3; i += 1) {
      if (p[i] < min[i]) min[i] = p[i];
      if (p[i] > max[i]) max[i] = p[i];
    }
  }
  return {
    min,
    max,
    size: [max[0] - min[0], max[1] - min[1], max[2] - min[2]],
    center: [(min[0] + max[0]) / 2, (min[1] + max[1]) / 2, (min[2] + max[2]) / 2],
  };
}

function expectFiniteMesh(mesh: TriMeshData | undefined, label = "mesh"): TriMeshData {
  expect(mesh, label).toBeTruthy();
  const m = mesh as TriMeshData;
  expect(m.positions.length + m.edges.length, `${label} has geometry`).toBeGreaterThan(0);
  for (const p of m.positions) {
    expect(Number.isFinite(p[0]) && Number.isFinite(p[1]) && Number.isFinite(p[2]), `${label} finite position`).toBe(true);
  }
  for (const p of m.edges) {
    expect(Number.isFinite(p[0]) && Number.isFinite(p[1]) && Number.isFinite(p[2]), `${label} finite edge point`).toBe(true);
  }
  if (m.indices.length > 0) {
    expect(m.indices.length % 3, `${label} indices are triangles`).toBe(0);
    for (const i of m.indices) {
      expect(Number.isInteger(i) && i >= 0 && i < m.positions.length, `${label} index in range`).toBe(true);
    }
  }
  return m;
}

function expectFiniteCurve(curve: CurveData | undefined, minPoints = 2, label = "curve"): CurveData {
  expect(curve, label).toBeTruthy();
  const c = curve as CurveData;
  expect(c.points.length, `${label} point count`).toBeGreaterThanOrEqual(minPoints);
  for (const p of c.points) {
    expect(Number.isFinite(p.x) && Number.isFinite(p.y) && Number.isFinite(p.z), `${label} finite point`).toBe(true);
  }
  return c;
}

function curveLength(c: CurveData): number {
  let total = 0;
  for (let i = 1; i < c.points.length; i += 1) {
    const a = c.points[i - 1] as Vec3;
    const b = c.points[i] as Vec3;
    total += Math.hypot(b.x - a.x, b.y - a.y, b.z - a.z);
  }
  return total;
}

function positionsDiffer(a: TriMeshData, b: TriMeshData): boolean {
  if (a.positions.length !== b.positions.length) return true;
  return a.positions.some((p, i) => {
    const q = b.positions[i] as [number, number, number];
    return Math.abs(p[0] - q[0]) > 1e-9 || Math.abs(p[1] - q[1]) > 1e-9 || Math.abs(p[2] - q[2]) > 1e-9;
  });
}

/* ------------------------------------------------------------------ */
/* mock scene                                                          */
/* ------------------------------------------------------------------ */

interface LogEntry { kind: string; text: string }

class MockScene {
  meshes: TriMeshData[] = [];
  curves: CurveData[] = [];
  layers: LayerState[] = [
    { name: "Default", color: [180, 180, 180] },
    { name: "Walls", color: [214, 128, 64] },
    { name: "Annotations", color: [80, 180, 170] },
  ];
  activeLayerName = "Default";
  annotations: DraftingAnnotation[] = [];
  selectedMeshIds: string[] = [];
  selectedCurveIds: string[] = [];
  hiddenMeshIds: string[] = [];
  hiddenCurveIds: string[] = [];
  lockedMeshIds: string[] = [];
  lockedCurveIds: string[] = [];
  cursor: Pt = [0, 0, 0];
  logs: LogEntry[] = [];
  downloads: Array<{ file: string; text: string }> = [];
  displayMode = "shaded";
  cameraPreset = "perspective";
  viewportLayout = "4view";
  turntableOn = false;
  pointsOn = false;
  clippingEnabled = false;
  clippingPatch: unknown = undefined;
  layoutOpen = false;
  layoutSheet = defaultLayoutSheet();
  overlays: Record<string, unknown> = {};
  clipboard = { meshes: [] as TriMeshData[], curves: [] as CurveData[] };
  subDCages = new Map<string, SubDCage>();
  purgeRecordHistoryCalls = 0;
  fitAllCalls = 0;
  private_seq = 0;

  constructor() {
    const boxA = makeBox(6, 6, 6, v3(0, 0, 3));
    boxA.id = "box-a"; boxA.name = "BoxA"; boxA.layer = "Default";
    const boxB = makeBox(6, 6, 6, v3(3, 0, 3));
    boxB.id = "box-b"; boxB.name = "BoxB"; boxB.layer = "Walls";
    const sphere = makeSphere(3, 20, 14, v3(20, 0, 3));
    sphere.id = "sphere-1"; sphere.name = "Sphere"; sphere.layer = "Default";
    const openPlane = makePlaneSurface(10, 10, v3(-20, 20, 0));
    openPlane.id = "open-plane"; openPlane.name = "OpenPlane"; openPlane.layer = "Default";
    const dupBox = makeBox(6, 6, 6, v3(0, 0, 3));
    dupBox.id = "box-a-copy"; dupBox.name = "BoxACopy"; dupBox.layer = "Default";
    // exact geometric duplicate of BoxA (for SelDupAll)
    dupBox.positions = boxA.positions.map((p) => [...p] as [number, number, number]);
    dupBox.indices = [...boxA.indices];
    dupBox.normals = boxA.normals.map((p) => [...p] as [number, number, number]);
    dupBox.edges = boxA.edges.map((p) => [...p] as [number, number, number]);

    const cage = createSubDBoxCage(8, 8, 8, [30, 30, 4] as Pt);
    this.subDCages.set("subd-box", cage);
    const subdPreview = subdCageToMesh(cage, "subd-box");
    subdPreview.name = "SubDBox"; subdPreview.layer = "Default";

    this.meshes = [boxA, boxB, sphere, openPlane, dupBox, subdPreview];

    this.curves = [
      mkCurve("planar-rect", "PlanarRect", [[-5, -5, 0], [5, -5, 0], [5, 5, 0], [-5, 5, 0]], true, "Rectangle"),
      mkCurve("curve-3d", "Curve3D", [[-10, 0, 0], [-5, 3, 4], [0, -2, 6], [5, 4, 2], [10, 0, 5]], false, "Nurbs", "Walls"),
      mkCurve("rail-a", "RailA", [[-10, -5, 0], [0, -5, 2], [10, -5, 0]]),
      mkCurve("rail-b", "RailB", [[-10, 5, 0], [0, 5, 2], [10, 5, 0]]),
      mkCurve("profile", "Profile", [[-1, -1, 0], [1, -1, 0], [1, 1, 0], [-1, 1, 0]], true, "Rectangle"),
      mkCurve("seg-a", "SegA", [[-10, 0, 8], [-5, 0, 8], [0, 0, 8]]),
      mkCurve("seg-b", "SegB", [[0, 0, 8], [5, 0, 8], [10, 0, 8]]),
      mkCurve("bad-curve", "BadPoint", [[1, 1, 1]], false, "Polyline"),
    ];

    this.annotations = [
      { kind: "dim_linear", id: "dim-1", p1: v3(0, 0, 0), p2: v3(10, 0, 0), gap: 2, text: "10.00" },
      { kind: "text", id: "text-1", value: "HelloSpec", insertion: v3(0, 8, 0), height: 2.5 },
    ];
  }

  meshById(id: string): TriMeshData | undefined {
    return this.meshes.find((m) => m.id === id);
  }

  curveById(id: string): CurveData | undefined {
    return this.curves.find((c) => c.id === id);
  }

  select(meshIds: string[] = [], curveIds: string[] = []): void {
    this.selectedMeshIds = [...meshIds];
    this.selectedCurveIds = [...curveIds];
  }

  private nextId(prefix: string): string {
    this.private_seq += 1;
    return `${prefix}-added-${this.private_seq}`;
  }

  addMesh = (mesh: TriMeshData, label: string): void => {
    if (!mesh.id) mesh.id = this.nextId("mesh");
    if (!mesh.name) mesh.name = label;
    this.meshes.push(mesh);
  };

  addMeshes = (meshes: TriMeshData[], label: string): void => {
    for (const m of meshes) this.addMesh(m, label);
  };

  addCurve = (curve: CurveData, _label: string): void => {
    if (!curve.id) curve.id = this.nextId("crv");
    this.curves.push(curve);
  };

  addCurves = (curves: CurveData[], label: string): void => {
    for (const c of curves) this.addCurve(c, label);
  };

  updateMesh = (mesh: TriMeshData): void => {
    const i = this.meshes.findIndex((m) => m.id === mesh.id && mesh.id !== "");
    if (i >= 0) this.meshes[i] = mesh;
    else this.addMesh(mesh, mesh.name || "Mesh");
  };

  updateCurve = (curve: CurveData): void => {
    const i = this.curves.findIndex((c) => c.id === curve.id && curve.id);
    if (i >= 0) this.curves[i] = curve;
    else this.addCurve(curve, curve.name || "Curve");
  };

  removeMeshes = (ids: string[]): void => {
    this.meshes = this.meshes.filter((m) => !ids.includes(m.id));
    this.selectedMeshIds = this.selectedMeshIds.filter((id) => !ids.includes(id));
  };

  removeCurves = (ids: string[]): void => {
    this.curves = this.curves.filter((c) => !ids.includes(c.id ?? ""));
    this.selectedCurveIds = this.selectedCurveIds.filter((id) => !ids.includes(id));
  };

  ctx(options: Record<string, string> = {}): Record<string, unknown> {
    const selectedMeshes = () => this.meshes.filter((m) => this.selectedMeshIds.includes(m.id));
    const selectedCurves = () => this.curves.filter((c) => this.selectedCurveIds.includes(c.id ?? ""));
    return {
      options,
      meshes: this.meshes,
      sceneMeshes: this.meshes,
      selectedMeshes,
      curves: this.curves,
      sceneCurves: this.curves,
      selectedCurves,
      selectedCurve: () => selectedCurves()[0] ?? null,
      selectedMeshIds: () => [...this.selectedMeshIds],
      selectedCurveIds: () => [...this.selectedCurveIds],
      hiddenMeshIds: () => [...this.hiddenMeshIds],
      hiddenCurveIds: () => [...this.hiddenCurveIds],
      lockedMeshIds: () => [...this.lockedMeshIds],
      lockedCurveIds: () => [...this.lockedCurveIds],
      cursor: [...this.cursor] as Pt,
      layers: () => this.layers,
      activeLayer: () => this.activeLayerName,
      annotations: () => this.annotations,
      layoutSheet: () => this.layoutSheet,
      sceneLights: () => [],
      selectedLightId: () => null,
      uvMappings: () => ({}),
      clipboard: () => this.clipboard,
      viewportLayout: () => this.viewportLayout,
      cameraPreset: () => this.cameraPreset,
      displayMode: () => this.displayMode,
      subDCages: () => this.subDCages,
      historyLinks: () => new Map<string, string>(),
      aids: {},
      addMesh: this.addMesh,
      addMeshes: this.addMeshes,
      addCurve: this.addCurve,
      addCurves: this.addCurves,
      updateMesh: this.updateMesh,
      updateCurve: this.updateCurve,
      removeMeshes: this.removeMeshes,
      removeCurves: this.removeCurves,
      selectMeshes: (ids: string[]) => { this.selectedMeshIds = [...ids]; },
      selectCurves: (ids: string[]) => { this.selectedCurveIds = [...ids]; },
      setHiddenMeshIds: (ids: string[]) => { this.hiddenMeshIds = [...ids]; },
      setHiddenCurveIds: (ids: string[]) => { this.hiddenCurveIds = [...ids]; },
      setLockedMeshIds: (ids: string[]) => { this.lockedMeshIds = [...ids]; },
      setLockedCurveIds: (ids: string[]) => { this.lockedCurveIds = [...ids]; },
      setLayers: (layers: LayerState[]) => { this.layers = layers; },
      setActiveLayer: (name: string) => { this.activeLayerName = name; },
      setAnnotations: (anns: DraftingAnnotation[]) => { this.annotations = anns; },
      setLayoutSheet: (sheet: unknown) => { this.layoutSheet = sheet as typeof this.layoutSheet; },
      setLayoutOpen: (open: boolean) => { this.layoutOpen = open; },
      setDisplayMode: (mode: string) => { this.displayMode = mode; },
      setCameraPreset: (preset: string) => { this.cameraPreset = preset; },
      setViewportLayout: (layout: string) => { this.viewportLayout = layout; },
      setClippingEnabled: (enabled: boolean, patch?: unknown) => {
        this.clippingEnabled = enabled;
        this.clippingPatch = patch;
      },
      setClippingPlane: (enabled: boolean, patch?: unknown) => {
        this.clippingEnabled = enabled;
        this.clippingPatch = patch;
      },
      setTurntable: (on: boolean) => { this.turntableOn = on; },
      setPointsOn: (on: boolean) => { this.pointsOn = on; },
      setSceneLights: () => undefined,
      setSelectedLightId: () => undefined,
      setUvMappings: () => undefined,
      setMappingWidgetVisible: () => undefined,
      setClipboard: (clip: { meshes: TriMeshData[]; curves: CurveData[] }) => { this.clipboard = clip; },
      setCplane: () => undefined,
      getCplane: () => ({ name: "Top", origin: [0, 0, 0], xAxis: [1, 0, 0], yAxis: [0, 1, 0], normal: [0, 0, 1] }),
      clippingPlane: () => ({ enabled: this.clippingEnabled, axis: "z", position: 0 }),
      fitAll: () => { this.fitAllCalls += 1; },
      fitSelected: () => undefined,
      captureViewport: () => undefined,
      openOptions: () => undefined,
      clearUndo: () => undefined,
      purgeRecordHistory: () => { this.purgeRecordHistoryCalls += 1; },
      executeRaw: () => undefined,
      undo: () => undefined,
      redo: () => undefined,
      cancelPrompt: () => undefined,
      repeatLast: () => undefined,
      lastCommandName: () => "Box",
      commandNames: () => ["Box", "Sphere"],
      downloadText: (file: string, text: string) => {
        this.downloads.push({ file, text });
        return true;
      },
      setStatus: () => undefined,
      setOverlays: (patch: Record<string, unknown>) => { Object.assign(this.overlays, patch); },
      setAids: () => undefined,
      setOsnapEnabled: () => undefined,
      setOsnapFilter: () => undefined,
      setOrthoAngleDeg: () => undefined,
      setGridSnapStep: () => undefined,
      setOsnapRadiusPx: () => undefined,
      setGumballAlignment: () => undefined,
      setCplanePlane: () => undefined,
      addSubDCage: (cage: SubDCage, _label: string) => {
        const id = this.nextId("subd");
        this.subDCages.set(id, cage);
        const preview = subdCageToMesh(cage, id);
        preview.name = cage.name;
        this.meshes.push(preview);
      },
      commitSubDCage: (id: string, cage: SubDCage) => {
        this.subDCages.set(id, cage);
        const i = this.meshes.findIndex((m) => m.id === id);
        if (i >= 0) {
          const preview = subdCageToMesh(cage, id);
          preview.name = cage.name;
          preview.layer = cage.layer;
          this.meshes[i] = preview;
        }
      },
      log: (kind: string, text: string) => { this.logs.push({ kind, text }); },
    };
  }

  run67(cmd: string, raw = "", options: Record<string, string> = {}): boolean {
    return executeGapFillR67Command(cmd, raw, this.ctx(options) as unknown as GapFillR67Ctx);
  }
  run68(cmd: string, raw = "", options: Record<string, string> = {}): boolean {
    return executeGapFillR68Command(cmd, raw, this.ctx(options) as unknown as GapFillR68Ctx);
  }
  run69(cmd: string, raw = "", options: Record<string, string> = {}): boolean {
    return executeWorkflowCommandR69(cmd, raw, this.ctx(options) as unknown as WorkflowR69Ctx);
  }
  run610(cmd: string, raw = "", options: Record<string, string> = {}): boolean {
    return executeGapFillR610Command(cmd, raw, this.ctx(options) as unknown as GapFillR610Ctx);
  }
  run611(cmd: string, raw = "", options: Record<string, string> = {}): boolean {
    return executeGapFillR611Command(cmd, raw, this.ctx(options) as unknown as GapFillR611Ctx);
  }
  run92(cmd: string, raw = "", options: Record<string, string> = {}): boolean {
    return executeGapFillR92Command(cmd, raw, this.ctx(options) as unknown as GapFillR92Ctx);
  }

  lastLog(): string {
    return this.logs[this.logs.length - 1]?.text ?? "";
  }

  newMeshesSince(before: number): TriMeshData[] {
    return this.meshes.slice(before);
  }

  newCurvesSince(before: number): CurveData[] {
    return this.curves.slice(before);
  }
}

let scene: MockScene;

beforeEach(() => {
  scene = new MockScene();
  resetWorkflowR69State();
  resetGapFillR610State();
  resetGapFillR611State();
  resetGapFillR92State();
  gapFillR68SnapState.enabled = true;
  gapFillR68SnapState.filters = { end: true, near: true, point: true, mid: true, cen: true, int: false, perp: false, tan: false, quad: false, grid: true };
});

/* ------------------------------------------------------------------ */
/* R6-7 — executeGapFillR67Command                                     */
/* ------------------------------------------------------------------ */

describe("R6-7 dispatcher (executeGapFillR67Command)", () => {
  it("Catenary creates a sagging finite curve between its endpoints", () => {
    const before = scene.curves.length;
    const ok = scene.run67("catenary", "From=-10,0,0 To=10,0,0 Sag=3", { From: "-10,0,0", To: "10,0,0", Sag: "3" });
    expect(ok).toBe(true);
    const created = expectFiniteCurve(scene.newCurvesSince(before)[0], 10, "Catenary");
    expect(created.name).toBe("Catenary");
    const first = created.points[0] as Vec3;
    const last = created.points[created.points.length - 1] as Vec3;
    const mid = created.points[Math.floor(created.points.length / 2)] as Vec3;
    expect(Math.abs(first.x + 10)).toBeLessThan(0.01);
    expect(Math.abs(last.x - 10)).toBeLessThan(0.01);
    expect(mid.z).toBeLessThan(first.z - 1);
    expect(curveLength(created)).toBeGreaterThan(20);
  });

  it("Parabola creates a finite curve peaking at its height", () => {
    const before = scene.curves.length;
    const ok = scene.run67("parabola", "Center=0,0,0 Span=20 Height=8", { Center: "0,0,0", Span: "20", Height: "8" });
    expect(ok).toBe(true);
    const created = expectFiniteCurve(scene.newCurvesSince(before)[0], 10, "Parabola");
    expect(created.name).toBe("Parabola");
    const zs = created.points.map((p) => p.z);
    expect(Math.max(...zs)).toBeGreaterThan(7);
    expect(Math.min(...zs)).toBeLessThan(1);
    expect(curveLength(created)).toBeGreaterThan(20);
  });

  it("Hyperbola creates a finite branch curve", () => {
    const before = scene.curves.length;
    const ok = scene.run67("hyperbola", "Center=0,0,0 A=5 B=3", { Center: "0,0,0", A: "5", B: "3" });
    expect(ok).toBe(true);
    const created = expectFiniteCurve(scene.newCurvesSince(before)[0], 10, "Hyperbola");
    expect(created.name).toBe("Hyperbola");
    const xs = created.points.map((p) => p.x);
    expect(Math.max(...xs)).toBeGreaterThan(10);
    expect(curveLength(created)).toBeGreaterThan(10);
  });

  it("Paraboloid creates a finite bowl mesh rising to its rim", () => {
    const before = scene.meshes.length;
    const ok = scene.run67("paraboloid", "Center=0,0,0 Height=6", { Center: "0,0,0", Height: "6" });
    expect(ok).toBe(true);
    const created = expectFiniteMesh(scene.newMeshesSince(before)[0], "Paraboloid");
    expect(created.indices.length).toBeGreaterThan(0);
    const b = boundsOf(created);
    expect(b.size[2]).toBeGreaterThan(5);
    expect(Math.abs(b.size[0] - 24)).toBeLessThan(0.1);
  });

  it("TruncatedPyramid creates a finite frustum with base/top/height extents", () => {
    const before = scene.meshes.length;
    const ok = scene.run67("truncatedpyramid", "Width=16 Depth=16 Height=10 TopWidth=8 TopDepth=8", {
      Width: "16", Depth: "16", Height: "10", TopWidth: "8", TopDepth: "8",
    });
    expect(ok).toBe(true);
    const created = expectFiniteMesh(scene.newMeshesSince(before)[0], "TruncatedPyramid");
    const b = boundsOf(created);
    expect(Math.abs(b.size[0] - 16)).toBeLessThan(0.1);
    expect(Math.abs(b.size[1] - 16)).toBeLessThan(0.1);
    expect(Math.abs(b.size[2] - 10)).toBeLessThan(0.1);
  });

  it("DevLoft lofts a finite mesh through two selected profiles", () => {
    scene.select([], ["rail-a", "rail-b"]);
    const before = scene.meshes.length;
    const ok = scene.run67("devloft", "Segments=16", { Segments: "16" });
    expect(ok).toBe(true);
    const created = expectFiniteMesh(scene.newMeshesSince(before)[0], "DevLoft");
    expect(created.indices.length).toBeGreaterThan(0);
    const b = boundsOf(created);
    expect(b.size[0]).toBeGreaterThan(15);
    expect(b.size[1]).toBeGreaterThan(5);
  });

  it("Drape creates a finite sheet conforming over the selected mesh", () => {
    scene.select(["sphere-1"], []);
    const before = scene.meshes.length;
    const ok = scene.run67("drape", "Spacing=2 Width=12 Depth=12", { Spacing: "2", Width: "12", Depth: "12" });
    expect(ok).toBe(true);
    const created = expectFiniteMesh(scene.newMeshesSince(before)[0], "Drape");
    expect(created.indices.length).toBeGreaterThan(0);
    const b = boundsOf(created);
    expect(Math.abs(b.size[0] - 12)).toBeLessThan(0.1);
    expect(Math.abs(b.size[1] - 12)).toBeLessThan(0.1);
  });

  it("Ribbon creates a finite wide strip along the selected 3D curve", () => {
    scene.select([], ["curve-3d"]);
    const before = scene.meshes.length;
    const ok = scene.run67("ribbon", "Width=2", { Width: "2" });
    expect(ok).toBe(true);
    const created = expectFiniteMesh(scene.newMeshesSince(before)[0], "Ribbon");
    expect(created.indices.length).toBeGreaterThan(0);
    const b = boundsOf(created);
    expect(b.size[0]).toBeGreaterThan(18);
  });

  it("GCon reports numeric gap/angle/curvature continuity for joined segments", () => {
    scene.select([], ["seg-a", "seg-b"]);
    const ok = scene.run67("gcon", "Tolerance=0.01", { Tolerance: "0.01" });
    expect(ok).toBe(true);
    expect(scene.lastLog()).toMatch(/GCon:.*gap 0\.00/);
    expect(scene.lastLog()).toMatch(/tangent angle 0\.00/);
    expect(scene.lastLog()).not.toContain("NaN");
  });
});

/* ------------------------------------------------------------------ */
/* R6-8 — executeGapFillR68Command                                     */
/* ------------------------------------------------------------------ */

describe("R6-8 dispatcher (executeGapFillR68Command)", () => {
  it("MeshBox creates a finite box with the requested extents", () => {
    const before = scene.meshes.length;
    const ok = scene.run68("meshbox", "Width=12 Depth=8 Height=6 Center=0,0,10", {
      Width: "12", Depth: "8", Height: "6", Center: "0,0,10",
    });
    expect(ok).toBe(true);
    const created = expectFiniteMesh(scene.newMeshesSince(before)[0], "MeshBox");
    expect(created.name).toBe("MeshBox");
    const b = boundsOf(created);
    expect(Math.abs(b.size[0] - 12)).toBeLessThan(0.05);
    expect(Math.abs(b.size[1] - 8)).toBeLessThan(0.05);
    expect(Math.abs(b.size[2] - 6)).toBeLessThan(0.05);
    expect(Math.abs(b.center[2] - 10)).toBeLessThan(0.05);
  });

  it("MeshSphere creates a finite sphere mesh of the requested diameter", () => {
    const before = scene.meshes.length;
    const ok = scene.run68("meshsphere", "Radius=5 Center=0,0,5", { Radius: "5", Center: "0,0,5" });
    expect(ok).toBe(true);
    const created = expectFiniteMesh(scene.newMeshesSince(before)[0], "MeshSphere");
    expect(created.name).toBe("MeshSphere");
    const b = boundsOf(created);
    expect(b.size[0]).toBeGreaterThan(9);
    expect(b.size[1]).toBeGreaterThan(9);
    expect(b.size[2]).toBeGreaterThan(9);
  });

  it("MeshBooleanUnion rejects the legacy approximation and preserves both operands", () => {
    scene.select(["box-a", "box-b"], []);
    const before = structuredClone(scene.meshes);
    const originalMeshes = [...scene.meshes];
    expect(scene.run68("meshbooleanunion", "", {})).toBe(true);
    expect(scene.meshes).toEqual(before);
    expect(scene.newMeshesSince(before.length)).toEqual([]);
    expect(scene.meshes.every((mesh, i) => mesh === originalMeshes[i])).toBe(true);
    expect(scene.logs[scene.logs.length - 1]).toMatchObject({
      kind: "error", text: expect.stringContaining("Mesh Boolean unavailable; no geometry changed."),
    });
  });

  it("Clash reports overlapping boxes with intersection segments", () => {
    scene.select(["box-a", "box-b"], []);
    const before = scene.meshes.length;
    const ok = scene.run68("clash", "", {});
    expect(ok).toBe(true);
    expect(scene.lastLog()).toMatch(/Clash: BoxA × BoxB/);
    expect(scene.lastLog()).not.toMatch(/do not clash/);
    const created = scene.newMeshesSince(before)[0];
    expect(created).toBeTruthy();
    expect((created as TriMeshData).edges.length).toBeGreaterThan(0);
    expectFiniteMesh(created, "Clash marker");
  });

  it("Hydrostatics logs numeric volume/area/buoyancy and adds a waterplane curve", () => {
    scene.select(["box-a"], []);
    const beforeCurves = scene.curves.length;
    const ok = scene.run68("hydrostatics", "DraftZ=3", { DraftZ: "3" });
    expect(ok).toBe(true);
    const volMatch = scene.lastLog().match(/volume (-?[\d.]+)/);
    expect(volMatch).toBeTruthy();
    expect(Math.abs(Number.parseFloat((volMatch as RegExpMatchArray)[1] as string))).toBeGreaterThan(100);
    const areaMatch = scene.lastLog().match(/waterplane z=3\.00 area ([\d.]+)/);
    expect(areaMatch).toBeTruthy();
    expect(Number.parseFloat((areaMatch as RegExpMatchArray)[1] as string)).toBeGreaterThan(10);
    const waterplane = scene.newCurvesSince(beforeCurves)[0];
    expectFiniteCurve(waterplane, 3, "Hydrostatics waterplane");
    expect((waterplane as CurveData).closed).toBe(true);
    expect(scene.lastLog()).not.toContain("NaN");
  });

  it("Maelstrom spins the selected mesh/curve around Z changing positions", () => {
    scene.select(["box-a"], ["curve-3d"]);
    const beforeMesh = scene.meshById("box-a") as TriMeshData;
    const beforePos = beforeMesh.positions.map((p) => [...p] as [number, number, number]);
    const ok = scene.run68("maelstrom", "Center=0,0,0 Angle=90 Radius=20", {
      Center: "0,0,0", Angle: "90", Radius: "20",
    });
    expect(ok).toBe(true);
    const afterMesh = scene.meshById("box-a") as TriMeshData;
    expectFiniteMesh(afterMesh, "Maelstrom BoxA");
    const snapshot: TriMeshData = { ...afterMesh, positions: beforePos };
    expect(positionsDiffer(snapshot, afterMesh)).toBe(true);
    expect(scene.lastLog()).toMatch(/Maelstrom:/);
  });

  it("SoftMove smoothly displaces the selected mesh toward the delta", () => {
    scene.select(["box-a"], []);
    const beforeMesh = scene.meshById("box-a") as TriMeshData;
    const beforePos = beforeMesh.positions.map((p) => [...p] as [number, number, number]);
    const ok = scene.run68("softmove", "Center=0,0,3 Delta=0,0,3 Radius=12", {
      Center: "0,0,3", Delta: "0,0,3", Radius: "12",
    });
    expect(ok).toBe(true);
    const afterMesh = scene.meshById("box-a") as TriMeshData;
    expectFiniteMesh(afterMesh, "SoftMove BoxA");
    const snapshot: TriMeshData = { ...afterMesh, positions: beforePos };
    expect(positionsDiffer(snapshot, afterMesh)).toBe(true);
    const bBefore = boundsOf(snapshot);
    const bAfter = boundsOf(afterMesh);
    expect(bAfter.center[2]).toBeGreaterThan(bBefore.center[2] + 0.5);
    expect(scene.lastLog()).toMatch(/SoftMove:/);
  });
});

/* ------------------------------------------------------------------ */
/* R6-9 — executeWorkflowCommandR69                                    */
/* ------------------------------------------------------------------ */

describe("R6-9 dispatcher (executeWorkflowCommandR69)", () => {
  it("Purge (HistoryPurge) clears recorded history for tracked objects", () => {
    scene.select(["box-a"], []);
    expect(scene.run69("historyupdate", "", {})).toBe(true);
    expect(getWorkflowR69State().historyUpdatedIds.length).toBeGreaterThan(0);
    const ok = scene.run69("historypurge", "", {});
    expect(ok).toBe(true);
    expect(getWorkflowR69State().historyUpdatedIds).toHaveLength(0);
    expect(scene.purgeRecordHistoryCalls).toBe(1);
    expect(scene.lastLog()).toMatch(/HistoryPurge:/);
  });

  it("SelLayer (HighlightObjectLayers) selects exactly the objects on the layer", () => {
    scene.select(["box-a"], ["planar-rect"]);
    const ok = scene.run69("highlightobjectlayers", "Layer=Walls", { Layer: "Walls" });
    expect(ok).toBe(true);
    expect(scene.selectedMeshIds).toEqual(["box-b"]);
    expect(scene.selectedCurveIds).toEqual(["curve-3d"]);
    expect(scene.lastLog()).toMatch(/HighlightObjectLayers:/);
  });

  it("Group (NamedSelections Save) stores the selection as a named group", () => {
    scene.select(["box-a", "sphere-1"], ["planar-rect"]);
    const ok = scene.run69("namedselections", "Action=Save Name=MyGroup", { Action: "Save", Name: "MyGroup" });
    expect(ok).toBe(true);
    const saved = getWorkflowR69State().namedSelections.find((s) => s.name === "MyGroup");
    expect(saved).toBeTruthy();
    expect(saved?.meshIds).toEqual(["box-a", "sphere-1"]);
    expect(saved?.curveIds).toEqual(["planar-rect"]);
  });

  it("Ungroup (NamedSelections Delete) removes a saved group", () => {
    scene.select(["box-a"], []);
    expect(scene.run69("namedselections", "Action=Save Name=TempGroup", { Action: "Save", Name: "TempGroup" })).toBe(true);
    expect(getWorkflowR69State().namedSelections).toHaveLength(1);
    const ok = scene.run69("namedselections", "Action=Delete Name=TempGroup", { Action: "Delete", Name: "TempGroup" });
    expect(ok).toBe(true);
    expect(getWorkflowR69State().namedSelections).toHaveLength(0);
    expect(scene.lastLog()).toMatch(/NamedSelections: “TempGroup” deleted/);
  });

  it("Block (AddObjectsToBlock) collects selected objects into a block definition", () => {
    scene.select(["box-a", "sphere-1"], ["planar-rect"]);
    const ok = scene.run69("addobjectstoblock", "Name=Chair", { Name: "Chair" });
    expect(ok).toBe(true);
    const def = getWorkflowR69State().blocks.find((b) => b.name === "Chair");
    expect(def).toBeTruthy();
    expect((def?.meshes.length ?? 0) + (def?.curves.length ?? 0)).toBeGreaterThanOrEqual(3);
  });

  it("Dim (DimCreaseAngle) places a numeric angle dimension on the box creases", () => {
    scene.select(["box-a"], []);
    const before = scene.annotations.length;
    const ok = scene.run69("dimcreaseangle", "Tolerance=5", { Tolerance: "5" });
    expect(ok).toBe(true);
    expect(scene.annotations.length).toBe(before + 1);
    const ann = scene.annotations[scene.annotations.length - 1] as DraftingAnnotation;
    expect(ann.kind).toBe("dim_angle");
    const degMatch = scene.lastLog().match(/is ([\d.]+)°/);
    expect(degMatch).toBeTruthy();
    expect(Number.parseFloat((degMatch as RegExpMatchArray)[1] as string)).toBeGreaterThan(10);
    expect(scene.lastLog()).not.toContain("NaN");
  });

  it("Hatch (HatchBase) creates a hatch annotation over the selected boundary", () => {
    scene.select([], ["planar-rect"]);
    const before = scene.annotations.length;
    const ok = scene.run69("hatchbase", "Spacing=2 Angle=45", { Spacing: "2", Angle: "45" });
    expect(ok).toBe(true);
    expect(scene.annotations.length).toBe(before + 1);
    const ann = scene.annotations[scene.annotations.length - 1] as DraftingAnnotation;
    expect(ann.kind).toBe("hatch");
    if (ann.kind === "hatch") {
      expect(ann.boundary.length).toBeGreaterThanOrEqual(3);
      expect(ann.spacing).toBe(2);
      expect(ann.angleDeg).toBe(45);
    }
  });

  it("ClippingPlane (EnableClippingPlane) enables clipping at the requested axis/position", () => {
    const ok = scene.run69("enableclippingplane", "Axis=z Position=2", { Axis: "z", Position: "2" });
    expect(ok).toBe(true);
    expect(scene.clippingEnabled).toBe(true);
    expect(scene.clippingPatch).toEqual(expect.objectContaining({ axis: "z", position: 2 }));
    expect(scene.lastLog()).toMatch(/EnableClippingPlane:/);
  });
});

/* ------------------------------------------------------------------ */
/* R6-10 — executeGapFillR610Command                                   */
/* ------------------------------------------------------------------ */

describe("R6-10 dispatcher (executeGapFillR610Command)", () => {
  it("BlendCrv creates a finite blended curve between two selected curves", () => {
    scene.select([], ["rail-a", "rail-b"]);
    const before = scene.curves.length;
    const ok = scene.run610("blendcrv", "Radius=2", { Radius: "2" });
    expect(ok).toBe(true);
    const created = expectFiniteCurve(scene.newCurvesSince(before)[0], 10, "BlendCrv");
    expect(created.name).toBe("BlendCrv");
    const ys = created.points.map((p) => p.y);
    expect(Math.abs(Math.max(...ys))).toBeLessThanOrEqual(0.01);
  });

  it("Sweep1 sweeps the profile along the rail into a finite mesh", () => {
    scene.select([], ["rail-a", "profile"]);
    const before = scene.meshes.length;
    const ok = scene.run610("sweep1", "", {});
    expect(ok).toBe(true);
    const created = expectFiniteMesh(scene.newMeshesSince(before)[0], "Sweep1");
    expect(created.name).toBe("Sweep1");
    expect(created.indices.length).toBeGreaterThan(0);
  });

  it("Sweep2 sweeps the profile between two rails into a finite mesh", () => {
    scene.select([], ["rail-a", "rail-b", "profile"]);
    const before = scene.meshes.length;
    const ok = scene.run610("sweep2", "", {});
    expect(ok).toBe(true);
    const created = expectFiniteMesh(scene.newMeshesSince(before)[0], "Sweep2");
    expect(created.name).toBe("Sweep2");
    expect(created.indices.length).toBeGreaterThan(0);
  });

  it("OffsetSrf offsets the selected surface along its normals", () => {
    scene.select(["open-plane"], []);
    const beforeMesh = scene.meshById("open-plane") as TriMeshData;
    const beforePos = beforeMesh.positions.map((p) => [...p] as [number, number, number]);
    const before = scene.meshes.length;
    const ok = scene.run610("offsetsrf", "Distance=1.5", { Distance: "1.5" });
    expect(ok).toBe(true);
    const added = scene.newMeshesSince(before)[0];
    const target = added ?? (scene.meshById("open-plane") as TriMeshData);
    expectFiniteMesh(target, "OffsetSrf");
    const snapshot: TriMeshData = { ...target, positions: beforePos };
    // offset must move geometry when a new mesh was made, or in place
    expect(positionsDiffer(snapshot, target) || added !== undefined).toBe(true);
    if (added === undefined) {
      expect(positionsDiffer(snapshot, target)).toBe(true);
    } else {
      expect(positionsDiffer(snapshot, target)).toBe(true);
    }
    expect(scene.lastLog()).toMatch(/OffsetSrf:/);
  });

  it("ExtrudeCrvTapered extrudes the profile upward with a taper", () => {
    scene.select([], ["planar-rect"]);
    const before = scene.meshes.length;
    const ok = scene.run610("extrudecrvtapered", "Height=12 Taper=0.5", { Height: "12", Taper: "0.5" });
    expect(ok).toBe(true);
    const created = expectFiniteMesh(scene.newMeshesSince(before)[0], "ExtrudeCrvTapered");
    expect(created.indices.length).toBeGreaterThan(0);
    const b = boundsOf(created);
    expect(b.size[2]).toBeGreaterThan(8);
  });

  it("SelClosedMesh selects watertight meshes and excludes the open plane", () => {
    scene.select([], []);
    const ok = scene.run610("selclosedmesh", "", {});
    expect(ok).toBe(true);
    expect(scene.selectedMeshIds).toContain("box-a");
    expect(scene.selectedMeshIds).not.toContain("open-plane");
  });

  it("SelOpenMesh selects the open plane and excludes the closed box", () => {
    scene.select([], []);
    const ok = scene.run610("selopenmesh", "", {});
    expect(ok).toBe(true);
    expect(scene.selectedMeshIds).toContain("open-plane");
    expect(scene.selectedMeshIds).not.toContain("box-a");
  });

  it("SelPlanarCrv selects planar curves and excludes the 3D curve", () => {
    scene.select([], []);
    const ok = scene.run610("selplanarc rv".replace(" ", ""), "", {});
    expect(ok).toBe(true);
    expect(scene.selectedCurveIds).toContain("planar-rect");
    expect(scene.selectedCurveIds).not.toContain("curve-3d");
  });

  it("SelBadObjects flags open meshes and degenerate curves", () => {
    scene.select([], []);
    const ok = scene.run610("selbadobjects", "", {});
    expect(ok).toBe(true);
    expect(scene.selectedMeshIds).toContain("open-plane");
    expect(scene.selectedCurveIds).toContain("bad-curve");
  });

  it("SelDupAll selects both geometrically identical boxes", () => {
    scene.select([], []);
    const ok = scene.run610("seldupall", "", {});
    expect(ok).toBe(true);
    expect(scene.selectedMeshIds).toContain("box-a");
    expect(scene.selectedMeshIds).toContain("box-a-copy");
    expect(scene.selectedMeshIds).not.toContain("sphere-1");
  });

  it("RenderedViewport switches the viewport to the rendered display mode", () => {
    const ok = scene.run610("renderedviewport", "", {});
    expect(ok).toBe(true);
    expect(scene.displayMode).toBe("rendered");
    expect(scene.lastLog()).toMatch(/RenderedViewport:/);
  });

  it("SetTurnTableAnimation configures a turntable animation and enables turntable", () => {
    const ok = scene.run610("setturntableanimation", "Frames=48 Fps=24", { Frames: "48", Fps: "24" });
    expect(ok).toBe(true);
    const st = getGapFillR610State();
    expect(st.animationType).toBe("TurnTable");
    expect(st.animationFrameCount).toBe(48);
    expect(st.animationFps).toBe(24);
    expect(scene.turntableOn).toBe(true);
  });
});

/* ------------------------------------------------------------------ */
/* R6-11 — executeGapFillR611Command                                   */
/* ------------------------------------------------------------------ */

describe("R6-11 dispatcher (executeGapFillR611Command)", () => {
  it("VariableFilletSrf offsets the selected surface by a varying distance", () => {
    scene.select(["open-plane"], []);
    const beforeMesh = scene.meshById("open-plane") as TriMeshData;
    const beforePos = beforeMesh.positions.map((p) => [...p] as [number, number, number]);
    const ok = scene.run611("variablefilletsrf", "Distance=1 Variation=0.6", { Distance: "1", Variation: "0.6" });
    expect(ok).toBe(true);
    const afterMesh = scene.meshById("open-plane") as TriMeshData;
    expectFiniteMesh(afterMesh, "VariableFilletSrf plane");
    const snapshot: TriMeshData = { ...afterMesh, positions: beforePos };
    expect(positionsDiffer(snapshot, afterMesh)).toBe(true);
    expect(scene.lastLog()).toMatch(/VariableFilletSrf:/);
  });

  it("VariableBlendSrf offsets and blends the selected sphere surface", () => {
    scene.select(["sphere-1"], []);
    const beforeMesh = scene.meshById("sphere-1") as TriMeshData;
    const beforePos = beforeMesh.positions.map((p) => [...p] as [number, number, number]);
    const ok = scene.run611("variableblendsrf", "Distance=1 Variation=0.5", { Distance: "1", Variation: "0.5" });
    expect(ok).toBe(true);
    const afterMesh = scene.meshById("sphere-1") as TriMeshData;
    expectFiniteMesh(afterMesh, "VariableBlendSrf sphere");
    const snapshot: TriMeshData = { ...afterMesh, positions: beforePos };
    expect(positionsDiffer(snapshot, afterMesh)).toBe(true);
    expect(scene.lastLog()).toMatch(/VariableBlendSrf:/);
  });

  it("TweenSurfaces creates a finite intermediate surface between two boxes", () => {
    scene.select(["box-a", "box-b"], []);
    const before = scene.meshes.length;
    const ok = scene.run611("tweensurfaces", "Factor=0.5", { Factor: "0.5" });
    expect(ok).toBe(true);
    const created = expectFiniteMesh(scene.newMeshesSince(before)[0], "TweenSurfaces");
    expect(created.name).toBe("TweenSurface");
    const b = boundsOf(created);
    // BoxA centre x=0, BoxB centre x=3 -> tween centre x=1.5
    expect(Math.abs(b.center[0] - 1.5)).toBeLessThan(0.6);
  });

  it("RebuildUV writes a finite 0..1 UV channel for the selected mesh", () => {
    scene.select(["box-a"], []);
    const ok = scene.run611("rebuilduv", "", {});
    expect(ok).toBe(true);
    const uvs = getGapFillR611State().uvMaps["box-a"];
    expect(uvs).toBeTruthy();
    expect((uvs as Array<[number, number]>).length).toBeGreaterThan(0);
    for (const [u, v] of uvs as Array<[number, number]>) {
      expect(Number.isFinite(u) && Number.isFinite(v)).toBe(true);
      expect(u).toBeGreaterThanOrEqual(-0.001);
      expect(u).toBeLessThanOrEqual(1.001);
      expect(v).toBeGreaterThanOrEqual(-0.001);
      expect(v).toBeLessThanOrEqual(1.001);
    }
  });

  it("FilletCorners rounds the corners of the selected 3D curve", () => {
    scene.select([], ["curve-3d"]);
    const beforeCount = (scene.curveById("curve-3d") as CurveData).points.length;
    const ok = scene.run611("filletcorners", "Radius=1 Segments=4", { Radius: "1", Segments: "4" });
    expect(ok).toBe(true);
    const after = expectFiniteCurve(scene.curveById("curve-3d"), beforeCount, "FilletCorners curve");
    expect(after.points.length).toBeGreaterThan(beforeCount);
  });

  it("SubCrv extracts the middle parameter span of the selected curve", () => {
    scene.select([], ["curve-3d"]);
    const original = scene.curveById("curve-3d") as CurveData;
    const first = original.points[0] as Vec3;
    const ok = scene.run611("subcrv", "U1=0.25 U2=0.75 Count=12", { U1: "0.25", U2: "0.75", Count: "12" });
    expect(ok).toBe(true);
    const after = expectFiniteCurve(scene.curveById("curve-3d"), 12, "SubCrv curve");
    expect(after.points.length).toBe(12);
    const newFirst = after.points[0] as Vec3;
    expect(Math.hypot(newFirst.x - first.x, newFirst.y - first.y, newFirst.z - first.z)).toBeGreaterThan(0.5);
  });

  it("OffsetMultiple creates three finite offset copies of the selected box", () => {
    scene.select(["box-a"], []);
    const before = scene.meshes.length;
    const ok = scene.run611("offsetmultiple", "Count=3 Distance=1", { Count: "3", Distance: "1" });
    expect(ok).toBe(true);
    const created = scene.newMeshesSince(before);
    expect(created.length).toBe(3);
    for (const m of created) expectFiniteMesh(m, "OffsetMultiple copy");
    const sizes = created.map((m) => boundsOf(m).size[0]);
    expect(Math.max(...sizes)).toBeGreaterThan(Math.min(...sizes));
  });

  it("Symmetry mirrors the selected box about the requested plane", () => {
    scene.select(["box-b"], []);
    const before = scene.meshes.length;
    const ok = scene.run611("symmetry", "Axis=x Plane=0", { Axis: "x", Plane: "0" });
    expect(ok).toBe(true);
    const created = expectFiniteMesh(scene.newMeshesSince(before)[0], "Symmetry mirror");
    const b = boundsOf(created);
    expect(b.max[0]).toBeLessThanOrEqual(0.01);
    expect(b.min[0]).toBeGreaterThanOrEqual(-6.01);
    expect(Math.abs(b.size[1] - 6)).toBeLessThan(0.05);
  });

  it("Purge removes stale UV/group records in the R6-11 session", () => {
    scene.select(["box-a"], []);
    expect(scene.run611("rebuilduv", "", {})).toBe(true);
    expect(Object.keys(getGapFillR611State().uvMaps).length).toBeGreaterThan(0);
    const ok = scene.run611("purge", "", {});
    expect(ok).toBe(true);
    expect(getGapFillR611State().uvMaps).toEqual({});
    expect(getGapFillR611State().groups).toEqual({});
    expect(getGapFillR611State().purgeCount).toBe(1);
  });
});

/* ------------------------------------------------------------------ */
/* R9-2 — executeGapFillR92Command                                     */
/* ------------------------------------------------------------------ */

describe("R9-2 dispatcher (executeGapFillR92Command)", () => {
  it("SubDEllipsoid adds a finite scaled SubD cage with the requested radii", () => {
    const before = scene.subDCages.size;
    const ok = scene.run92("subdellipsoid", "Center=0,0,0 RadiusX=8 RadiusY=5 RadiusZ=3", {
      Center: "0,0,0", RadiusX: "8", RadiusY: "5", RadiusZ: "3",
    });
    expect(ok).toBe(true);
    expect(scene.subDCages.size).toBe(before + 1);
    const cage = [...scene.subDCages.values()][scene.subDCages.size - 1] as SubDCage;
    expect(cage.name).toBe("SubDEllipsoid");
    expect(cage.vertices.length).toBeGreaterThan(0);
    expect(cage.faces.length).toBeGreaterThan(0);
    for (const v of cage.vertices) {
      expect(Number.isFinite(v[0]) && Number.isFinite(v[1]) && Number.isFinite(v[2])).toBe(true);
    }
    const xs = cage.vertices.map((v) => v[0]);
    const zs = cage.vertices.map((v) => v[2]);
    // Sphere-cage corners sit at ±R/√3 per axis, so the x-extent is 2·8/√3 ≈ 9.24 (limit surface reaches ±8).
    expect(Math.max(...xs) - Math.min(...xs)).toBeGreaterThan(8);
    expect(Math.max(...xs) - Math.min(...xs)).toBeLessThan(10);
    expect(Math.abs((Math.max(...xs) - Math.min(...xs)) - (2 * 8) / Math.sqrt(3))).toBeLessThan(0.05);
    expect(Math.max(...zs) - Math.min(...zs)).toBeGreaterThan(3);
    expect(Math.max(...zs) - Math.min(...zs)).toBeLessThanOrEqual(6.1);
  });

  it("SubDTruncatedCone adds a finite frustum cage tapering to the top radius", () => {
    const before = scene.subDCages.size;
    const ok = scene.run92("subdtruncatedcone", "Radius=6 TopRadius=2 Height=10", {
      Radius: "6", TopRadius: "2", Height: "10",
    });
    expect(ok).toBe(true);
    expect(scene.subDCages.size).toBe(before + 1);
    const cage = [...scene.subDCages.values()][scene.subDCages.size - 1] as SubDCage;
    expect(cage.name).toBe("SubDTruncatedCone");
    for (const v of cage.vertices) {
      expect(Number.isFinite(v[0]) && Number.isFinite(v[1]) && Number.isFinite(v[2])).toBe(true);
    }
    const zs = cage.vertices.map((v) => v[2]);
    expect(Math.max(...zs) - Math.min(...zs)).toBeGreaterThan(5);
    const topRing = cage.vertices.filter((v) => Math.abs(v[2] - Math.max(...zs)) < 0.01);
    const radii = topRing.map((v) => Math.hypot(v[0], v[1]));
    for (const r of radii) expect(r).toBeLessThan(3.5);
  });

  it("Sweep2SubD creates a finite two-rail sweep mesh", () => {
    scene.select([], ["rail-a", "rail-b"]);
    const beforeMeshes = scene.meshes.length;
    const beforeCages = scene.subDCages.size;
    const ok = scene.run92("sweep2subd", "", {});
    expect(ok).toBe(true);
    const addedMeshes = scene.newMeshesSince(beforeMeshes);
    const addedCages = scene.subDCages.size - beforeCages;
    expect(addedMeshes.length + addedCages).toBeGreaterThan(0);
    if (addedMeshes.length > 0) {
      expectFiniteMesh(addedMeshes[0], "Sweep2SubD");
      expect((addedMeshes[0] as TriMeshData).indices.length).toBeGreaterThan(0);
    }
    expect(scene.lastLog()).toMatch(/Sweep2SubD:/);
    expect(scene.lastLog()).not.toContain("NaN");
  });

  it("Radiate creates finite radiating lines from the centre", () => {
    scene.select([], ["curve-3d"]);
    const before = scene.curves.length;
    const ok = scene.run92("radiate", "Center=0,0,0 Distance=5", { Center: "0,0,0", Distance: "5" });
    expect(ok).toBe(true);
    const created = scene.newCurvesSince(before);
    expect(created.length).toBeGreaterThan(0);
    for (const c of created) {
      expectFiniteCurve(c, 2, "RadiateLine");
      expect(c.name).toBe("RadiateLine");
    }
    expect(getGapFillR92State().radiateCount).toBe(created.length);
  });

  it("SpinSubDEdge records a spun edge and keeps the mesh finite", () => {
    scene.select(["open-plane"], []);
    scene.cursor = [-20, 20, 0];
    const ok = scene.run92("spinsubdedge", "", {});
    expect(ok).toBe(true);
    expect(getGapFillR92State().spunEdges.length).toBeGreaterThan(0);
    expectFiniteMesh(scene.meshById("open-plane"), "SpinSubDEdge plane");
    expect(scene.lastLog()).toMatch(/SpinSubDEdge:/);
  });

  it("ExpandSubDEdges expands the seed edge to its face loop on the cage", () => {
    scene.select(["subd-box"], []);
    scene.cursor = [26, 26, 8];
    const ok = scene.run92("expandsubdedges", "", {});
    expect(ok).toBe(true);
    expect(getGapFillR92State().expandedEdgesByMesh["subd-box"] ?? 0).toBeGreaterThan(0);
    const cage = scene.subDCages.get("subd-box") as SubDCage;
    expect((cage.creases?.length ?? 0)).toBeGreaterThan(0);
  });

  it("RepairSubD removes degenerate faces from a corrupted cage", () => {
    scene.select(["subd-box"], []);
    const cage = scene.subDCages.get("subd-box") as SubDCage;
    cage.faces.push([0, 0, 0]);
    const beforeFaces = cage.faces.length;
    const ok = scene.run92("repairsubd", "", {});
    expect(ok).toBe(true);
    const repaired = scene.subDCages.get("subd-box") as SubDCage;
    expect(repaired.faces.length).toBeLessThan(beforeFaces);
    for (const f of repaired.faces) {
      expect(new Set(f).size).toBeGreaterThanOrEqual(3);
      for (const vi of f) expect(vi).toBeGreaterThanOrEqual(0);
    }
    expect(getGapFillR92State().repairedSubD).toBeGreaterThan(0);
  });

  it("Fill creates a finite filled face over the selected closed curve", () => {
    scene.select([], ["planar-rect"]);
    const before = scene.meshes.length;
    const ok = scene.run92("fill", "", {});
    expect(ok).toBe(true);
    const created = expectFiniteMesh(scene.newMeshesSince(before)[0], "Fill");
    expect(created.indices.length / 3).toBeGreaterThanOrEqual(4);
    expect(scene.lastLog()).toMatch(/Fill: created/);
  });

  it("CreaseSubDEdge records a crease on the selected SubD cage", () => {
    scene.select(["subd-box"], []);
    scene.cursor = [26, 26, 8];
    const ok = scene.run92("creasesubdedge", "", {});
    expect(ok).toBe(true);
    expect((getGapFillR92State().creasesByMesh["subd-box"]?.length ?? 0)).toBeGreaterThan(0);
    const cage = scene.subDCages.get("subd-box") as SubDCage;
    expect((cage.creases?.length ?? 0)).toBeGreaterThan(0);
  });

  it("ToNurbsCrv retypes the selected curve as a finite NURBS curve", () => {
    scene.select([], ["curve-3d"]);
    const beforeCount = (scene.curveById("curve-3d") as CurveData).points.length;
    const ok = scene.run92("tonurbscrv", "", {});
    expect(ok).toBe(true);
    const after = scene.curveById("curve-3d") as CurveData;
    expect(after.kind).toBe("Nurbs");
    expect((after.name ?? "").endsWith("-NURBS")).toBe(true);
    expectFiniteCurve(after, beforeCount, "ToNurbsCrv curve");
  });

  it("ToSubDCrv converts the selected curve into a finite SubD cage strip", () => {
    scene.select([], ["curve-3d"]);
    const before = scene.subDCages.size;
    const ok = scene.run92("tosubdcrv", "Thickness=0.5", { Thickness: "0.5" });
    expect(ok).toBe(true);
    expect(scene.subDCages.size).toBeGreaterThan(before);
    const cage = [...scene.subDCages.values()][scene.subDCages.size - 1] as SubDCage;
    expect(cage.name).toBe("SubDCrv");
    expect(cage.faces.length).toBeGreaterThanOrEqual(4);
    for (const v of cage.vertices) {
      expect(Number.isFinite(v[0]) && Number.isFinite(v[1]) && Number.isFinite(v[2])).toBe(true);
    }
  });

  it("AddGuide adds a named guide line on the Guides layer", () => {
    const before = scene.curves.length;
    const ok = scene.run92("addguide", "From=0,0,0 To=10,0,0", { From: "0,0,0", To: "10,0,0" });
    expect(ok).toBe(true);
    const created = expectFiniteCurve(scene.newCurvesSince(before)[0], 2, "AddGuide");
    expect(created.layer).toBe("Guides");
    expect(getGapFillR92State().guides).toContain(created.name as string);
    expect(getGapFillR92State().guideCount).toBeGreaterThan(0);
  });

  it("GH2 opens a Grasshopper 2 session and increments its counter", () => {
    const ok = scene.run92("gh2", "", {});
    expect(ok).toBe(true);
    expect(getGapFillR92State().gh2Opened).toBe(1);
    expect(scene.lastLog()).toMatch(/GH2:/);
  });

  it("ExportLayout downloads the layout JSON and opens the layout", () => {
    const ok = scene.run92("exportlayout", "File=layout-export.json", { File: "layout-export.json" });
    expect(ok).toBe(true);
    expect(getGapFillR92State().layoutsExported).toBe(1);
    expect(scene.layoutOpen).toBe(true);
    expect(scene.downloads.length).toBeGreaterThan(0);
    const dl = scene.downloads[scene.downloads.length - 1] as { file: string; text: string };
    expect(dl.file).toContain("layout-export");
    const parsed = JSON.parse(dl.text) as { sheet?: { project?: string }; meshes?: string[] };
    expect(parsed.sheet?.project).toBeTruthy();
    expect(parsed.meshes?.length).toBeGreaterThan(0);
  });

  it("Audit3dmFile records a numeric audit report over the scene", () => {
    const ok = scene.run92("audit3dmfile", "", {});
    expect(ok).toBe(true);
    const reports = getGapFillR92State().auditReports;
    expect(reports).toHaveLength(1);
    const report = reports[0] as string;
    expect(report).toMatch(/meshes=\d+/);
    expect(report).toMatch(/triangles=\d+/);
    const trisMatch = report.match(/triangles=(\d+)/);
    expect(Number.parseInt((trisMatch as RegExpMatchArray)[1] as string, 10)).toBeGreaterThan(0);
    expect(report).not.toContain("NaN");
    expect(scene.lastLog()).toMatch(/Audit3dmFile:/);
  });
});
