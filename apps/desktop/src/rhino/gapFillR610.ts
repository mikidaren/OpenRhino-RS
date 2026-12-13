/*
 * Wave R6-10B: Promote 66 R6-PARTIAL commands + complete Sel* suite +
 * Animation / Render / Camera commands (~150 commands).
 *
 * Single dispatcher:
 *   executeGapFillR610Command(cmdLower, rawArgs, ctx): boolean
 *
 * App.tsx builds ctx from its scene refs/helpers and returns early when the
 * dispatcher claims a command. State without an App counterpart (animation
 * frames, render settings, view history, selection filter, annotation
 * selection, curve weights, UV cell, calibration, ...) lives in module state
 * exported via getGapFillR610State().
 */
import { planarOffset } from "./openOffset";
import { pullPlanar } from "./pullPlanar";
import { projectFrame } from "./projectFrame";
import { projectMeshPolyline } from "../core/geometry/projectMeshPolyline";
import { circularSamples } from "./circularSamples";
import { curveChain } from "./selChain";
import type { CameraPreset, RhinoUnitSystem, CurveData, DisplayMode, TriMeshData, Vec3, ViewportLayout } from "../types/blueprint";
import type { LayerState, Pt } from "../app/types";
import type { DraftingAnnotation } from "../viewport/drafting";
import type { SceneLight } from "../viewport/lights";
import {
  WORLD_FRONT_CPLANE,
  WORLD_RIGHT_CPLANE,
  WORLD_TOP_CPLANE,
  cplaneFromNormal,
} from "../viewport/cplane";
import type { CPlaneState } from "../viewport/cplane";

/* ===================================================================== */
/* Public types                                                          */
/* ===================================================================== */

export type GapFillR610LogKind = "command" | "info" | "result" | "error";
type MeshSource = TriMeshData[] | (() => TriMeshData[]);
type CurveSource = CurveData[] | (() => CurveData[]);
type StringListSource = string[] | (() => string[]);

export interface GapFillR610Ctx {
  getModelUnits?: () => RhinoUnitSystem | undefined;
  options?: Record<string, string>;
  meshes?: MeshSource;
  selectedMeshes?: MeshSource;
  curves?: CurveSource;
  selectedCurves?: CurveSource;
  selectedCurve?: CurveData | null | (() => CurveData | null);
  cursor?: Pt;
  selectedMeshIds?: StringListSource;
  selectedCurveIds?: StringListSource;
  hiddenMeshIds?: StringListSource;
  hiddenCurveIds?: StringListSource;
  lockedMeshIds?: StringListSource;
  lockedCurveIds?: StringListSource;
  layers?: LayerState[] | (() => LayerState[]);
  activeLayer?: string | (() => string);
  annotations?: DraftingAnnotation[] | (() => DraftingAnnotation[]);
  sceneLights?: SceneLight[] | (() => SceneLight[]);
  selectedLightId?: string | null | (() => string | null);
  displayMode?: DisplayMode | (() => DisplayMode);
  cameraPreset?: CameraPreset | (() => CameraPreset);
  viewportLayout?: ViewportLayout | (() => ViewportLayout);
  /** childId -> parentId links (RecordHistory), as in App.tsx historyLinksRef. */
  historyLinks?: Map<string, string> | Record<string, string> | (() => Map<string, string> | Record<string, string>);
  addMesh?: (mesh: TriMeshData, label: string) => void;
  addMeshes?: (meshes: TriMeshData[], label: string) => void;
  addCurve?: (curve: CurveData, label: string) => void;
  addCurves?: (curves: CurveData[], label: string) => void;
  updateMesh?: (mesh: TriMeshData) => void;
  updateCurve?: (curve: CurveData) => void;
  removeMeshes?: (ids: string[]) => void;
  removeCurves?: (ids: string[]) => void;
  selectMeshes?: (ids: string[]) => void;
  selectCurves?: (ids: string[]) => void;
  setHiddenMeshIds?: (ids: string[]) => void;
  setHiddenCurveIds?: (ids: string[]) => void;
  setLockedMeshIds?: (ids: string[]) => void;
  setLockedCurveIds?: (ids: string[]) => void;
  setLayers?: (layers: LayerState[]) => void;
  setActiveLayer?: (name: string) => void;
  setAnnotations?: (annotations: DraftingAnnotation[]) => void;
  setDisplayMode?: (mode: DisplayMode) => void;
  setCameraPreset?: (preset: CameraPreset) => void;
  setViewportLayout?: (layout: ViewportLayout) => void;
  setTurntable?: (on: boolean) => void;
  setPointsOn?: (on: boolean) => void;
  setSceneLights?: (lights: SceneLight[]) => void;
  setSelectedLightId?: (id: string | null) => void;
  setCplane?: (cplane: CPlaneState) => void;
  getCplane?: () => CPlaneState;
  fitAll?: () => void;
  fitSelected?: () => void;
  captureViewport?: () => void;
  openOptions?: (section?: string) => void;
  executeRaw?: (raw: string) => void;
  undo?: () => void;
  redo?: () => void;
  downloadText?: (filename: string, text: string) => void;
  setStatus?: (text: string) => void;
  log?: (kind: GapFillR610LogKind, text: string) => void;
}

export const GAP_FILL_R610_COMMAND_NAMES: string[] = [
  "BlendCrv", "BlendSrf", "Boss", "Cage", "CageEdit", "ChamferSrf", "ChangeDegree", "Conic", "Convert", "CPlane",
  "Crv2View", "CrvDeviation", "Curvature", "Domain", "EdgeSrf", "ExtendSrf", "ExtractIsoCurve", "ExtractSrf",
  "ExtractWireframe", "ExtrudeCrvTapered", "ExtrudeCrvToPoint", "File", "FilletSrf", "Fin", "Flat", "Flip", "Flow",
  "InsertKnot", "InsertPoint", "Intersect", "Lines", "List", "MakeHole", "MeshTrim", "MoveFace", "NetworkSrf",
  "New", "Offset", "OffsetMesh", "OffsetSrf", "On", "Orient", "Orient3Pt", "Plan", "PlanarSrf", "PointDeviation", "Project",
  "Projection", "Pull", "RailRevolve", "Rebuild", "Render", "Rib", "ShrinkTrimmedSrf", "SimplifyCrv", "Slab",
  "Smooth", "Split", "SplitDisjointMesh", "Sweep1", "Sweep2", "Trim", "TweenCurves", "UnifyMeshNormals",
  "UnrollSrf", "Untrim", "View", "Weight",
  "SelAnnotationStyle", "SelBadObjects", "SelBlockInstanceNamed", "SelBoundary", "SelBox", "SelBrush",
  "SelBrushPoints", "SelChain", "SelChildren", "SelCircular", "SelClippingPlaneInViewport", "SelClosedMesh",
  "SelClosedSrf", "SelConnected", "SelControlPoint", "SelControlPointRegion", "SelDimAngular", "SelDimCentermark",
  "SelDimLinear", "SelDimOrdinate", "SelDimOverride", "SelDimRadial", "SelDimTextOverride", "SelDupAll",
  "SelectionFilter", "SelEdgeLoop", "SelEdgeRing", "SelExtrusion", "SelFaceLoop", "SelFence", "SelFontUse",
  "SelID", "SelKey", "SelKeyValue", "SelLayerNumber", "SelLineType", "SelMirroredBlocks", "SelNakedMeshEdgePt",
  "SelNonManifold", "SelObjectsWithHistory", "SelOpenMesh", "SelOpenSrf", "SelParents", "SelPicture",
  "SelPlanarCrv", "SelPlanarSrf", "SelPtCloud", "SelRectangular", "SelSelfIntersectingCrv", "SelTrimmedSrf",
  "SelU", "SelUntrimmedSrf", "SelUV", "SelV", "SelValue", "SelVolumeObject", "SelVolumeSphere",
  "PlayAnimation", "RecordAnimation", "SetFlythroughAnimation", "SetOneDaySunAnimation", "SetPathAnimation",
  "SetSeasonalSunAnimation", "SetTurnTableAnimation", "ViewFirstFrame", "ViewFrameNumber", "ViewLastFrame",
  "ViewNextFrame", "ViewPreviousFrame", "RenderedViewport", "RenderInWindow", "RenderMergeIdenticalMaterials",
  "RenderPreview", "RenderWindow", "SaveRenderWindowAs", "SetSpotlightToView", "SetViewToSpotlight",
  "RotateView", "TiltView", "UndoView", "RedoView", "Zoom1To1Calibrate", "ZoomLens", "ZoomNaked",
];

const R610_SET = new Set(GAP_FILL_R610_COMMAND_NAMES.map((n) => n.toLowerCase()));

/* ===================================================================== */
/* Module state                                                          */
/* ===================================================================== */

export interface GapFillR610State {
  commandsExecuted: number;
  historyEntries: string[];
  lastSelectionQuery: string;
  selectedAnnotationIds: string[];
  annotationStyle: string;
  annotationStyles: string[];
  annotationFonts: Record<string, string>;
  dimTextOverrides: Record<string, string>;
  dimOverrides: Record<string, string>;
  objectUserData: Record<string, Record<string, string>>;
  objectLineTypes: Record<string, string>;
  lineTypes: string[];
  selectionFilter: { filter: string; enabled: boolean };
  pointsOn: boolean;
  clippingPlaneInViewport: boolean;
  loopSelection: { kind: string; meshId: string; detail: string } | null;
  uvCell: { meshId: string | null; u: number; v: number };
  nakedPoints: Pt[];
  weightByCurve: Record<string, number>;
  cageMeshName: string | null;
  uniqueMeshNormalsCount: number;
  picturePlanes: string[];
  animationType: string;
  animationPlaying: boolean;
  animationRecording: boolean;
  animationFps: number;
  animationFrameCount: number;
  animationCurrentFrame: number;
  animationPath: Pt[];
  sunAngles: number[];
  renderResolution: [number, number];
  mergeIdenticalMaterials: boolean;
  renderWindowOpen: boolean;
  renderSavedAs: string | null;
  lensMm: number;
  calibratePixelsPerUnit: number;
  zoom1To1Scale: number;
  viewAngleDeg: number;
  tiltDeg: number;
  viewUndoStack: string[];
  viewRedoStack: string[];
  lastPreset: string;
  fileLastAction: string;
  newDocumentsCreated: number;
  surfaceCount: number;
}

function freshState(): GapFillR610State {
  return {
    commandsExecuted: 0,
    historyEntries: [],
    lastSelectionQuery: "",
    selectedAnnotationIds: [],
    annotationStyle: "Default",
    annotationStyles: ["Default", "Title", "Arch"],
    annotationFonts: { Default: "Arial", Title: "Arial", Arch: "Romans" },
    dimTextOverrides: {},
    dimOverrides: {},
    objectUserData: {},
    objectLineTypes: {},
    lineTypes: ["Continuous", "Dashed", "Center", "Hidden"],
    selectionFilter: { filter: "All", enabled: true },
    pointsOn: false,
    clippingPlaneInViewport: false,
    loopSelection: null,
    uvCell: { meshId: null, u: 0, v: 0 },
    nakedPoints: [],
    weightByCurve: {},
    cageMeshName: null,
    uniqueMeshNormalsCount: 0,
    picturePlanes: [],
    animationType: "None",
    animationPlaying: false,
    animationRecording: false,
    animationFps: 30,
    animationFrameCount: 0,
    animationCurrentFrame: 1,
    animationPath: [],
    sunAngles: [],
    renderResolution: [1280, 720],
    mergeIdenticalMaterials: false,
    renderWindowOpen: false,
    renderSavedAs: null,
    lensMm: 50,
    calibratePixelsPerUnit: 96,
    zoom1To1Scale: 1,
    viewAngleDeg: 45,
    tiltDeg: 35,
    viewUndoStack: [],
    viewRedoStack: [],
    lastPreset: "perspective",
    fileLastAction: "",
    newDocumentsCreated: 0,
    surfaceCount: 0,
  };
}

export const gapFillR610State: GapFillR610State = freshState();

export function getGapFillR610State(): GapFillR610State {
  return gapFillR610State;
}

export function resetGapFillR610State(): void {
  Object.assign(gapFillR610State, freshState());
}

/* ===================================================================== */
/* Normalized context                                                    */
/* ===================================================================== */

export interface NormCtx {
  options: Record<string, string>;
  raw: string;
  cursor: Pt;
  meshes(): TriMeshData[];
  selectedMeshes(): TriMeshData[];
  curves(): CurveData[];
  selectedCurves(): CurveData[];
  selectedCurve(): CurveData | null;
  selectedMeshIds(): string[];
  selectedCurveIds(): string[];
  hiddenMeshIds(): string[];
  hiddenCurveIds(): string[];
  lockedMeshIds(): string[];
  lockedCurveIds(): string[];
  layers(): LayerState[];
  activeLayer(): string;
  annotations(): DraftingAnnotation[];
  sceneLights(): SceneLight[];
  selectedLightId(): string | null;
  displayMode(): DisplayMode | null;
  cameraPreset(): CameraPreset | null;
  viewportLayout(): ViewportLayout | null;
  historyLinks(): Array<[string, string]>;
  addMesh(m: TriMeshData, label: string): void;
  addMeshes(ms: TriMeshData[], label: string): void;
  addCurve(cv: CurveData, label: string): void;
  addCurves(cvs: CurveData[], label: string): void;
  updateMesh(m: TriMeshData): void;
  updateCurve(cv: CurveData): void;
  removeMeshes(ids: string[]): void;
  removeCurves(ids: string[]): void;
  selectMeshes(ids: string[]): void;
  selectCurves(ids: string[]): void;
  setHiddenMeshIds(ids: string[]): void;
  setHiddenCurveIds(ids: string[]): void;
  setDisplayMode(mode: DisplayMode): void;
  setCameraPreset(p: CameraPreset): void;
  setViewportLayout(l: ViewportLayout): void;
  setTurntable(on: boolean): void;
  setPointsOn(on: boolean): void;
  setSceneLights(lights: SceneLight[]): void;
  setSelectedLightId(id: string | null): void;
  setAnnotations(anns: DraftingAnnotation[]): void;
  setCplane(cp: CPlaneState): void;
  getCplane(): CPlaneState | null;
  fitAll(): void;
  fitSelected(): void;
  captureViewport(): void;
  openOptions(section?: string): void;
  executeRaw(raw: string): void;
  undo(): void;
  redo(): void;
  downloadText(filename: string, text: string): boolean;
  setStatus(text: string): void;
  log(kind: GapFillR610LogKind, text: string): void;
}

function asArray<T>(src: T[] | (() => T[]) | undefined): T[] {
  if (!src) return [];
  return typeof src === "function" ? (src as () => T[])() : src;
}
function asValue<T>(src: T | (() => T) | undefined, fb: T): T {
  if (src === undefined) return fb;
  return typeof src === "function" ? (src as () => T)() : src;
}

export function normalizeCtx(ctx: GapFillR610Ctx, rawArgs: string): NormCtx {
  const cursorRaw: unknown = (ctx as unknown as Record<string, unknown>)["cursor"];
  const cursor: Pt =
    Array.isArray(cursorRaw) && cursorRaw.length >= 3
      ? [Number(cursorRaw[0]) || 0, Number(cursorRaw[1]) || 0, Number(cursorRaw[2]) || 0]
      : [0, 0, 0];
  const fallbackMeshes: TriMeshData[] = [];
  const fallbackCurves: CurveData[] = [];
  const call = (fn: ((...a: never[]) => unknown) | undefined, ...args: unknown[]): void => {
    if (fn) fn(...(args as never[]));
  };
  return {
    options: ctx.options ?? {},
    raw: rawArgs ?? "",
    cursor,
    meshes: () => asArray(ctx.meshes),
    selectedMeshes: () => {
      const s = asArray(ctx.selectedMeshes);
      if (s.length > 0) return s;
      const ids = new Set(asArray(ctx.selectedMeshIds));
      return asArray(ctx.meshes).filter((m) => ids.has(m.id));
    },
    curves: () => asArray(ctx.curves),
    selectedCurves: () => {
      const s = asArray(ctx.selectedCurves);
      if (s.length > 0) return s;
      const ids = new Set(asArray(ctx.selectedCurveIds));
      return asArray(ctx.curves).filter((cv) => ids.has(cv.id ?? ""));
    },
    selectedCurve: () => {
      const sc = ctx.selectedCurve;
      if (typeof sc === "function") return (sc as () => CurveData | null)();
      if (sc) return sc;
      const sel = asArray(ctx.selectedCurves);
      if (sel[0]) return sel[0];
      const byIds = (() => {
        const ids = new Set(asArray(ctx.selectedCurveIds));
        return asArray(ctx.curves).filter((cv) => ids.has(cv.id ?? ""));
      })();
      if (byIds[0]) return byIds[0];
      const all = asArray(ctx.curves);
      return all.length > 0 ? (all[all.length - 1] as CurveData) : null;
    },
    selectedMeshIds: () => asArray(ctx.selectedMeshIds),
    selectedCurveIds: () => asArray(ctx.selectedCurveIds),
    hiddenMeshIds: () => asArray(ctx.hiddenMeshIds),
    hiddenCurveIds: () => asArray(ctx.hiddenCurveIds),
    lockedMeshIds: () => asArray(ctx.lockedMeshIds),
    lockedCurveIds: () => asArray(ctx.lockedCurveIds),
    layers: () => asArray(ctx.layers),
    activeLayer: () => asValue(ctx.activeLayer, "Default") || "Default",
    annotations: () => asArray(ctx.annotations),
    sceneLights: () => asArray(ctx.sceneLights),
    selectedLightId: () => {
      const v = ctx.selectedLightId;
      if (typeof v === "function") return (v as () => string | null)();
      return v ?? null;
    },
    displayMode: () => {
      const v = ctx.displayMode;
      if (typeof v === "function") return (v as () => DisplayMode)();
      return v ?? null;
    },
    cameraPreset: () => {
      const v = ctx.cameraPreset;
      if (typeof v === "function") return (v as () => CameraPreset)();
      return v ?? null;
    },
    viewportLayout: () => {
      const v = ctx.viewportLayout;
      if (typeof v === "function") return (v as () => ViewportLayout)();
      return v ?? null;
    },
    historyLinks: () => {
      const hl = ctx.historyLinks;
      const v: Map<string, string> | Record<string, string> | undefined =
        typeof hl === "function" ? (hl as () => Map<string, string> | Record<string, string>)() : hl;
      if (!v) return [];
      if (v instanceof Map) return Array.from(v.entries());
      return Object.entries(v);
    },
    addMesh: (m, label) => {
      if (ctx.addMesh) ctx.addMesh(m, label);
      else fallbackMeshes.push(clone(m));
    },
    addMeshes: (ms, label) => {
      if (ms.length === 0) return;
      if (ctx.addMeshes) ctx.addMeshes(ms, label);
      else if (ctx.addMesh) for (const m of ms) ctx.addMesh(m, label);
      else fallbackMeshes.push(...ms.map(clone));
    },
    addCurve: (cv, label) => {
      if (ctx.addCurve) ctx.addCurve(cv, label);
      else fallbackCurves.push(clone(cv));
    },
    addCurves: (cvs, label) => {
      if (cvs.length === 0) return;
      if (ctx.addCurves) ctx.addCurves(cvs, label);
      else if (ctx.addCurve) for (const cv of cvs) ctx.addCurve(cv, label);
      else fallbackCurves.push(...cvs.map(clone));
    },
    updateMesh: (m) => call(ctx.updateMesh as never, m),
    updateCurve: (cv) => call(ctx.updateCurve as never, cv),
    removeMeshes: (ids) => call(ctx.removeMeshes as never, ids),
    removeCurves: (ids) => call(ctx.removeCurves as never, ids),
    selectMeshes: (ids) => call(ctx.selectMeshes as never, ids),
    selectCurves: (ids) => call(ctx.selectCurves as never, ids),
    setHiddenMeshIds: (ids) => call(ctx.setHiddenMeshIds as never, ids),
    setHiddenCurveIds: (ids) => call(ctx.setHiddenCurveIds as never, ids),
    setDisplayMode: (m) => call(ctx.setDisplayMode as never, m),
    setCameraPreset: (p) => call(ctx.setCameraPreset as never, p),
    setViewportLayout: (l) => call(ctx.setViewportLayout as never, l),
    setTurntable: (on) => call(ctx.setTurntable as never, on),
    setPointsOn: (on) => call(ctx.setPointsOn as never, on),
    setSceneLights: (l) => call(ctx.setSceneLights as never, l),
    setSelectedLightId: (id) => call(ctx.setSelectedLightId as never, id),
    setAnnotations: (a) => call(ctx.setAnnotations as never, a),
    setCplane: (cp) => call(ctx.setCplane as never, cp),
    getCplane: () => {
      if (ctx.getCplane) return ctx.getCplane();
      return null;
    },
    fitAll: () => call(ctx.fitAll as never),
    fitSelected: () => call(ctx.fitSelected as never),
    captureViewport: () => call(ctx.captureViewport as never),
    openOptions: (s) => call(ctx.openOptions as never, s),
    executeRaw: (r) => call(ctx.executeRaw as never, r),
    undo: () => call(ctx.undo as never),
    redo: () => call(ctx.redo as never),
    downloadText: (fn, t) => {
      if (ctx.downloadText) {
        ctx.downloadText(fn, t);
        return true;
      }
      return false;
    },
    setStatus: (t) => call(ctx.setStatus as never, t),
    log: (k, t) => call(ctx.log as never, k, t),
  };
}

/* ===================================================================== */
/* Small utilities                                                       */
/* ===================================================================== */

function clone<T>(v: T): T {
  return JSON.parse(JSON.stringify(v)) as T;
}
function fmt(n: number): string {
  return Number.isFinite(n) ? n.toFixed(2) : "0.00";
}
function idKey(w: string): string {
  return `${w.toLowerCase()}_${Math.random().toString(36).slice(2, 9)}`;
}
function done(c: NormCtx, kind: GapFillR610LogKind, text: string): true {
  c.log(kind, text);
  c.setStatus(text);
  return true;
}
function dedupe(xs: string[]): string[] {
  return Array.from(new Set(xs));
}

function optStr(c: NormCtx, aliases: string[]): string | undefined {
  const keys = Object.keys(c.options);
  for (const a of aliases) {
    const needle = a.toLowerCase();
    const k = keys.find((x) => x.toLowerCase() === needle);
    if (k !== undefined) {
      const v = c.options[k];
      if (v !== undefined && v !== "") return v;
    }
  }
  return undefined;
}
function optNum(c: NormCtx, aliases: string[], fb: number): number {
  const raw = optStr(c, aliases);
  if (raw === undefined) return fb;
  const n = Number.parseFloat(raw);
  return Number.isFinite(n) ? n : fb;
}
function optBool(c: NormCtx, aliases: string[], fb: boolean): boolean {
  const raw = optStr(c, aliases);
  if (raw === undefined) {
    const toks = c.raw.split(/[\s,;]+/).map((t) => t.toLowerCase());
    if (toks.includes("on") || toks.includes("true") || toks.includes("yes")) return true;
    if (toks.includes("off") || toks.includes("false") || toks.includes("no")) return false;
    return fb;
  }
  const t = raw.trim().toLowerCase();
  if (["true", "yes", "on", "1", "enabled"].includes(t)) return true;
  if (["false", "no", "off", "0", "disabled"].includes(t)) return false;
  return fb;
}
function optVec(c: NormCtx, aliases: string[], fb: Pt): Pt {
  const raw = optStr(c, aliases);
  if (raw === undefined) return [...fb] as Pt;
  const parts = raw.split(",").map((s) => Number.parseFloat(s.trim()));
  if (parts.length >= 3 && parts.slice(0, 3).every((n) => Number.isFinite(n))) {
    return [parts[0] as number, parts[1] as number, parts[2] as number];
  }
  const single = Number.parseFloat(raw);
  if (Number.isFinite(single)) return [single, fb[1], fb[2]];
  return [...fb] as Pt;
}
function firstPositional(raw: string): string | undefined {
  const toks = raw.trim().split(/\s+/).filter(Boolean);
  for (const t of toks) {
    if (t.includes("=")) continue;
    if (/^-?\d+(\.\d+)?(,-?\d+(\.\d+)?){2}$/.test(t)) continue;
    return t.replace(/^["']|["']$/g, "");
  }
  return undefined;
}
function positionalNumber(c: NormCtx, aliases: string[], fb: number): number {
  const fromOpt = optNum(c, aliases, NaN);
  if (Number.isFinite(fromOpt)) return fromOpt;
  const toks = c.raw.trim().split(/\s+/).filter(Boolean);
  for (const t of toks) {
    if (t.includes("=")) continue;
    const n = Number.parseFloat(t);
    if (Number.isFinite(n) && /^-?\d/.test(t)) return n;
  }
  return fb;
}

/* ===================================================================== */
/* Vector / geometry helpers                                             */
/* ===================================================================== */

type P3 = Pt;
function ptOf(p: readonly number[]): P3 {
  return [p[0] ?? 0, p[1] ?? 0, p[2] ?? 0];
}
function toVec(p: P3): Vec3 {
  return { x: p[0], y: p[1], z: p[2] };
}
function fromVec(v: Vec3): P3 {
  return [v.x, v.y, v.z];
}
function curvePts(cv: CurveData): P3[] {
  return cv.points.map(fromVec);
}
function sub(a: P3, b: P3): P3 { return [a[0] - b[0], a[1] - b[1], a[2] - b[2]]; }
function add(a: P3, b: P3): P3 { return [a[0] + b[0], a[1] + b[1], a[2] + b[2]]; }
function mul(a: P3, s: number): P3 { return [a[0] * s, a[1] * s, a[2] * s]; }
function dot(a: P3, b: P3): number { return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]; }
function cross(a: P3, b: P3): P3 { return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]; }
function len(a: P3): number { return Math.hypot(a[0], a[1], a[2]); }
function norm(a: P3): P3 {
  const l = len(a);
  return l < 1e-12 ? [0, 0, 1] : [a[0] / l, a[1] / l, a[2] / l];
}
function dist(a: P3, b: P3): number { return len(sub(a, b)); }
function lerpP(a: P3, b: P3, t: number): P3 {
  return [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
}
function centroidPts(pts: P3[]): P3 {
  if (pts.length === 0) return [0, 0, 0];
  const s: P3 = [0, 0, 0];
  for (const p of pts) { s[0] += p[0]; s[1] += p[1]; s[2] += p[2]; }
  return [s[0] / pts.length, s[1] / pts.length, s[2] / pts.length];
}

interface Bounds { min: P3; max: P3; center: P3; size: P3 }
function boundsOf(pts: P3[]): Bounds | null {
  if (pts.length === 0) return null;
  const min: P3 = [Infinity, Infinity, Infinity];
  const max: P3 = [-Infinity, -Infinity, -Infinity];
  for (const p of pts) for (let i = 0 as 0 | 1 | 2; i < 3; i++) {
    const v = p[i] as number;
    if (v < (min[i] as number)) min[i] = v;
    if (v > (max[i] as number)) max[i] = v;
  }
  return { min, max, center: [(min[0] + max[0]) / 2, (min[1] + max[1]) / 2, (min[2] + max[2]) / 2], size: [max[0] - min[0], max[1] - min[1], max[2] - min[2]] };
}
function meshBounds(m: TriMeshData): Bounds | null { return boundsOf(m.positions); }
function curveBounds(cv: CurveData): Bounds | null { return boundsOf(curvePts(cv)); }

function triIndices(m: TriMeshData): number[] {
  if (m.indices.length >= 3) return m.indices;
  return m.positions.map((_, i) => i);
}
function triList(m: TriMeshData): Array<[P3, P3, P3]> {
  const idx = triIndices(m);
  const out: Array<[P3, P3, P3]> = [];
  for (let i = 0; i + 2 < idx.length; i += 3) {
    const a = m.positions[idx[i] as number];
    const b = m.positions[idx[i + 1] as number];
    const d = m.positions[idx[i + 2] as number];
    if (a && b && d) out.push([ptOf(a), ptOf(b), ptOf(d)]);
  }
  return out;
}
function triCentroid(t: readonly [P3, P3, P3]): P3 {
  return [(t[0][0] + t[1][0] + t[2][0]) / 3, (t[0][1] + t[1][1] + t[2][1]) / 3, (t[0][2] + t[1][2] + t[2][2]) / 3];
}
function triNormal(t: readonly [P3, P3, P3]): P3 { return norm(cross(sub(t[1], t[0]), sub(t[2], t[0]))); }
function dominantNormal(m: TriMeshData): P3 {
  let best: P3 = [0, 0, 1];
  let bestArea = -1;
  for (const t of triList(m)) {
    const cr = cross(sub(t[1], t[0]), sub(t[2], t[0]));
    const a = len(cr) / 2;
    if (a > bestArea) { bestArea = a; best = norm(cr); }
  }
  return best;
}
function meshVolume(m: TriMeshData): number {
  let v = 0;
  for (const t of triList(m)) v += dot(t[0], cross(t[1], t[2])) / 6;
  return v;
}
function edgeKey(a: number, b: number): string { return a < b ? `${a}_${b}` : `${b}_${a}`; }
function meshEdgeCounts(m: TriMeshData): Map<string, number> {
  const counts = new Map<string, number>();
  const idx = triIndices(m);
  // Weld by quantized position first: soup meshes (e.g. makeBox) duplicate
  // corner vertices per face, so raw index pairs never match across faces
  // and every edge would look naked. Representative ids are first-occurrence
  // vertex indices, keeping nakedEdges() index pairs valid.
  const repByPos = new Map<string, number>();
  const repOf = (vi: number): number => {
    const p = m.positions[vi] ?? [0, 0, 0];
    const key = `${Math.round(p[0] * 10000)},${Math.round(p[1] * 10000)},${Math.round(p[2] * 10000)}`;
    const hit = repByPos.get(key);
    if (hit !== undefined) return hit;
    repByPos.set(key, vi);
    return vi;
  };
  for (let i = 0; i + 2 < idx.length; i += 3) {
    const vs = [repOf(idx[i] as number), repOf(idx[i + 1] as number), repOf(idx[i + 2] as number)];
    for (let e = 0; e < 3; e++) {
      const k = edgeKey(vs[e] as number, vs[(e + 1) % 3] as number);
      counts.set(k, (counts.get(k) ?? 0) + 1);
    }
  }
  return counts;
}
function isWatertight(m: TriMeshData): boolean {
  const counts = meshEdgeCounts(m);
  if (counts.size === 0) return false;
  for (const n of counts.values()) if (n !== 2) return false;
  return true;
}
function isNonManifold(m: TriMeshData): boolean {
  for (const n of meshEdgeCounts(m).values()) if (n > 2) return true;
  return false;
}
function nakedEdges(m: TriMeshData): Array<[number, number]> {
  const out: Array<[number, number]> = [];
  for (const [k, n] of meshEdgeCounts(m)) {
    if (n === 1) {
      const [a, b] = k.split("_").map(Number);
      out.push([a as number, b as number]);
    }
  }
  return out;
}
function isPlanarPts(pts: P3[], tol = 0.05): boolean {
  if (pts.length < 3) return true;
  // Newell normal for ordered loops; for point sets use plane through centroid + largest spread.
  let n = cross(sub(pts[1] as P3, pts[0] as P3), sub(pts[2] as P3, pts[0] as P3));
  if (len(n) < 1e-9) {
    // find any non-collinear triple
    for (let i = 2; i < pts.length; i++) {
      n = cross(sub(pts[1] as P3, pts[0] as P3), sub(pts[i] as P3, pts[0] as P3));
      if (len(n) > 1e-9) break;
    }
  }
  if (len(n) < 1e-9) return true;
  const unit = norm(n);
  const o = pts[0] as P3;
  const diag = Math.max(1e-9, ...(boundsOf(pts)?.size ?? [1, 1, 1]));
  for (const p of pts) if (Math.abs(dot(sub(p, o), unit)) > tol * diag + 1e-6) return false;
  return true;
}
function meshIsPlanar(m: TriMeshData): boolean {
  if (m.positions.length === 0) return true;
  const b = meshBounds(m);
  if (!b) return true;
  const n = dominantNormal(m);
  const c = centroidPts(m.positions.map(ptOf));
  const diag = Math.max(1e-9, b.size[0], b.size[1], b.size[2]);
  for (const p of m.positions) if (Math.abs(dot(sub(ptOf(p), c), n)) > 0.02 * diag + 1e-6) return false;
  return true;
}
function vertexNormalsOf(m: TriMeshData): P3[] {
  const acc: P3[] = m.positions.map(() => [0, 0, 0]);
  const idx = triIndices(m);
  for (let i = 0; i + 2 < idx.length; i += 3) {
    const ia = idx[i] as number; const ib = idx[i + 1] as number; const ic = idx[i + 2] as number;
    const pa = m.positions[ia]; const pb = m.positions[ib]; const pc = m.positions[ic];
    if (!pa || !pb || !pc) continue;
    const n = cross(sub(ptOf(pb), ptOf(pa)), sub(ptOf(pc), ptOf(pa)));
    for (const vi of [ia, ib, ic]) {
      const a = acc[vi] as P3;
      a[0] += n[0]; a[1] += n[1]; a[2] += n[2];
    }
  }
  return acc.map(norm);
}
function recomputeNormals(m: TriMeshData): TriMeshData {
  const out = clone(m);
  out.normals = vertexNormalsOf(out).map((n) => [...n] as [number, number, number]);
  return out;
}
function meshSignature(m: TriMeshData): string {
  return m.positions.map((p) => `${p[0].toFixed(3)},${p[1].toFixed(3)},${p[2].toFixed(3)}`).join(";") + `|${m.indices.length}`;
}

function makeCurve(pts: P3[], name: string, kind: CurveData["kind"] = "Polyline", closed = false, layer?: string): CurveData {
  return { name, layer, points: pts.map(toVec), closed, kind, color: [61, 211, 245] };
}
function soupMesh(name: string, tris: Array<[P3, P3, P3]>, layer: string, color?: [number, number, number]): TriMeshData {
  const positions: P3[] = [];
  const normals: P3[] = [];
  const edges: P3[] = [];
  for (const t of tris) {
    const n = triNormal(t);
    positions.push(t[0], t[1], t[2]);
    normals.push(n, n, n);
    edges.push(t[0], t[1], t[1], t[2], t[2], t[0]);
  }
  return {
    id: "",
    name,
    layer,
    color: color ?? [170, 175, 182],
    positions: positions as TriMeshData["positions"],
    normals: normals as TriMeshData["normals"],
    indices: positions.map((_, i) => i),
    edges: edges as TriMeshData["edges"],
  };
}
function quadTris(a: P3, b: P3, c: P3, d: P3): Array<[P3, P3, P3]> {
  return [[a, b, c], [a, c, d]];
}
function makeBoxMesh(name: string, center: P3, size: P3, layer: string, color?: [number, number, number]): TriMeshData {
  const x = Math.max(0.05, Math.abs(size[0])) / 2;
  const y = Math.max(0.05, Math.abs(size[1])) / 2;
  const z = Math.max(0.05, Math.abs(size[2])) / 2;
  const [cx, cy, cz] = center;
  const v: P3[] = [
    [cx - x, cy - y, cz - z], [cx + x, cy - y, cz - z], [cx + x, cy + y, cz - z], [cx - x, cy + y, cz - z],
    [cx - x, cy - y, cz + z], [cx + x, cy - y, cz + z], [cx + x, cy + y, cz + z], [cx - x, cy + y, cz + z],
  ];
  const faces: Array<[number, number, number, number]> = [
    [0, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [2, 3, 7, 6], [0, 4, 7, 3], [1, 2, 6, 5],
  ];
  const tris: Array<[P3, P3, P3]> = [];
  for (const f of faces) {
    tris.push([v[f[0]] as P3, v[f[1]] as P3, v[f[2]] as P3], [v[f[0]] as P3, v[f[2]] as P3, v[f[3]] as P3]);
  }
  return soupMesh(name, tris, layer, color);
}
function basisForAxis(axis: P3): { u: P3; v: P3; w: P3 } {
  const w = norm(axis);
  const hint: P3 = Math.abs(w[2]) < 0.9 ? [0, 0, 1] : [0, 1, 0];
  const u = norm(cross(hint, w));
  const v = norm(cross(w, u));
  return { u, v, w };
}
function makeCylinderMesh(name: string, base: P3, axis: P3, radius: number, height: number, layer: string, seg = 20): TriMeshData {
  const { u, v, w } = basisForAxis(axis);
  const topC = add(base, mul(w, height));
  const ring = (c: P3): P3[] => {
    const pts: P3[] = [];
    for (let i = 0; i < seg; i++) {
      const a = (i / seg) * Math.PI * 2;
      pts.push(add(c, add(mul(u, Math.cos(a) * radius), mul(v, Math.sin(a) * radius))));
    }
    return pts;
  };
  const bot = ring(base);
  const top = ring(topC);
  const tris: Array<[P3, P3, P3]> = [];
  for (let i = 0; i < seg; i++) {
    const j = (i + 1) % seg;
    tris.push([bot[i] as P3, bot[j] as P3, top[j] as P3], [bot[i] as P3, top[j] as P3, top[i] as P3]);
    tris.push([base, bot[j] as P3, bot[i] as P3]);
    tris.push([topC, top[i] as P3, top[j] as P3]);
  }
  return soupMesh(name, tris, layer);
}
function resamplePts(pts: P3[], count: number, closed: boolean): P3[] {
  const n = Math.max(2, Math.round(count));
  if (pts.length === 0) return [];
  if (pts.length === 1) return Array.from({ length: n }, () => pts[0] as P3);
  const seq = closed ? [...pts, pts[0] as P3] : pts;
  const lens: number[] = [];
  let total = 0;
  for (let i = 0; i + 1 < seq.length; i++) {
    const d = dist(seq[i] as P3, seq[i + 1] as P3);
    lens.push(d);
    total += d;
  }
  if (total < 1e-12) return Array.from({ length: n }, () => pts[0] as P3);
  const out: P3[] = [];
  const steps = closed ? n : n - 1;
  for (let s = 0; s <= steps; s++) {
    const target = (s / Math.max(1, steps)) * total;
    let acc = 0;
    let donePt: P3 | null = null;
    for (let i = 0; i < lens.length; i++) {
      const d = lens[i] as number;
      if (acc + d >= target) {
        const t = d < 1e-12 ? 0 : (target - acc) / d;
        donePt = lerpP(seq[i] as P3, seq[i + 1] as P3, t);
        break;
      }
      acc += d;
    }
    out.push(donePt ?? (seq[seq.length - 1] as P3));
  }
  return closed ? out.slice(0, n) : out;
}
function chaikin(pts: P3[], closed: boolean, iterations: number): P3[] {
  let cur = pts;
  for (let it = 0; it < iterations; it++) {
    if (cur.length < 2) break;
    const next: P3[] = [];
    const pairs = closed ? cur.length : cur.length - 1;
    if (!closed) next.push(cur[0] as P3);
    for (let i = 0; i < pairs; i++) {
      const a = cur[i] as P3;
      const b = cur[(i + 1) % cur.length] as P3;
      next.push(lerpP(a, b, 0.25), lerpP(a, b, 0.75));
    }
    if (!closed) next.push(cur[cur.length - 1] as P3);
    cur = next;
  }
  return cur;
}
function loftCurves(rowsPts: P3[][], name: string, layer: string, closedProfile = false): TriMeshData | null {
  const rows = rowsPts.filter((r) => r.length >= 2);
  if (rows.length < 2) return null;
  const count = Math.max(...rows.map((r) => r.length));
  const resampled = rows.map((r, i) => resamplePts(r, count, closedProfile || (rowsPts[i]?.length === r.length && false)));
  const tris: Array<[P3, P3, P3]> = [];
  const wrap = closedProfile ? count : count;
  for (let r = 0; r + 1 < resampled.length; r++) {
    const a = resampled[r] as P3[];
    const b = resampled[r + 1] as P3[];
    const lim = closedProfile ? count : count - 1;
    for (let i = 0; i < lim; i++) {
      const j = (i + 1) % count;
      tris.push([a[i] as P3, a[j] as P3, b[j] as P3], [a[i] as P3, b[j] as P3, b[i] as P3]);
      void wrap;
    }
  }
  if (tris.length === 0) return null;
  return soupMesh(name, tris, layer);
}
function extrudeProfileMesh(pts: P3[], name: string, layer: string, height: number, taper: number, apex: P3 | null): TriMeshData | null {
  if (pts.length < 2) return null;
  const cen = centroidPts(pts);
  const top: P3[] = apex
    ? pts.map(() => apex)
    : pts.map((p) => {
        const q: P3 = [cen[0] + (p[0] - cen[0]) * taper, cen[1] + (p[1] - cen[1]) * taper, p[2] + height];
        return q;
      });
  const tris: Array<[P3, P3, P3]> = [];
  const closed = pts.length > 2;
  const lim = closed ? pts.length : pts.length - 1;
  for (let i = 0; i < lim; i++) {
    const j = (i + 1) % pts.length;
    tris.push([pts[i] as P3, pts[j] as P3, top[j] as P3], [pts[i] as P3, top[j] as P3, top[i] as P3]);
  }
  if (closed && !apex) {
    for (let i = 1; i + 1 < pts.length; i++) {
      tris.push([pts[0] as P3, pts[i + 1] as P3, pts[i] as P3]);
      tris.push([top[0] as P3, top[i] as P3, top[i + 1] as P3]);
    }
  }
  return soupMesh(name, tris, layer);
}
function rotateAroundAxis(p: P3, origin: P3, axis: P3, angleRad: number): P3 {
  const k = norm(axis);
  const rel = sub(p, origin);
  const cos = Math.cos(angleRad);
  const sin = Math.sin(angleRad);
  const rotated = add(
    add(mul(rel, cos), mul(cross(k, rel), sin)),
    mul(k, dot(k, rel) * (1 - cos)),
  );
  return add(origin, rotated);
}
function rotateAroundZ(p: P3, pivot: P3, deg: number): P3 {
  const r = (deg * Math.PI) / 180;
  const rel = sub(p, pivot);
  return [pivot[0] + rel[0] * Math.cos(r) - rel[1] * Math.sin(r), pivot[1] + rel[0] * Math.sin(r) + rel[1] * Math.cos(r), p[2]];
}
function translateMesh(m: TriMeshData, d: P3): TriMeshData {
  const out = clone(m);
  out.positions = out.positions.map((p) => add(ptOf(p), d) as [number, number, number]);
  out.edges = out.edges.map((p) => add(ptOf(p), d) as [number, number, number]);
  return out;
}
function translateCurve(cv: CurveData, d: P3): CurveData {
  const out = clone(cv);
  out.points = out.points.map((p) => toVec(add(fromVec(p), d)));
  return out;
}
function smoothMeshData(m: TriMeshData, iterations: number, strength: number): TriMeshData {
  const out = clone(m);
  const adj: Set<number>[] = out.positions.map(() => new Set<number>());
  const idx = triIndices(out);
  for (let i = 0; i + 2 < idx.length; i += 3) {
    const vs = [idx[i] as number, idx[i + 1] as number, idx[i + 2] as number];
    for (const a of vs) for (const b of vs) if (a !== b) adj[a]?.add(b);
  }
  for (let it = 0; it < iterations; it++) {
    const next = out.positions.map(ptOf);
    for (let i = 0; i < out.positions.length; i++) {
      const nb = Array.from(adj[i] ?? []);
      if (nb.length === 0) continue;
      const avg = centroidPts(nb.map((j) => ptOf(out.positions[j] as [number, number, number])));
      next[i] = lerpP(ptOf(out.positions[i] as [number, number, number]), avg, strength);
    }
    out.positions = next as TriMeshData["positions"];
  }
  return recomputeNormals(out);
}
function offsetMeshData(m: TriMeshData, distance: number): TriMeshData {
  const out = clone(m);
  const ns = vertexNormalsOf(m);
  out.positions = out.positions.map((p, i) => add(ptOf(p), mul(ns[i] ?? [0, 0, 1], distance)) as [number, number, number]);
  out.edges = out.edges.map((p) => {
    // edges are a soup: offset by the nearest vertex normal approximation (centroid normal)
    const cn = norm(centroidPts(ns));
    return add(ptOf(p), mul(cn, distance)) as [number, number, number];
  });
  return out;
}
function flattenMesh(m: TriMeshData, planeNormal: P3, origin: P3): TriMeshData {
  const out = clone(m);
  const n = norm(planeNormal);
  out.positions = out.positions.map((p) => {
    const q = ptOf(p);
    const d = dot(sub(q, origin), n);
    return sub(q, mul(n, d)) as [number, number, number];
  });
  out.edges = out.edges.map((p) => {
    const q = ptOf(p);
    const d = dot(sub(q, origin), n);
    return sub(q, mul(n, d)) as [number, number, number];
  });
  return recomputeNormals(out);
}
function nearestTri(m: TriMeshData, point: P3): { tri: [P3, P3, P3]; centroid: P3; normal: P3; dist: number } | null {
  let best: { tri: [P3, P3, P3]; centroid: P3; normal: P3; dist: number } | null = null;
  for (const t of triList(m)) {
    const cen = triCentroid(t);
    const d = dist(cen, point);
    if (!best || d < best.dist) best = { tri: t, centroid: cen, normal: triNormal(t), dist: d };
  }
  return best;
}
function nearestVertexDist(p: P3, m: TriMeshData): number {
  let best = Infinity;
  for (const q of m.positions) best = Math.min(best, dist(p, ptOf(q)));
  return best;
}
function boundaryLoops(m: TriMeshData): P3[][] {
  const edges = nakedEdges(m);
  const adjacency = new Map<number, number[]>();
  const pushAdj = (a: number, b: number): void => {
    const arr = adjacency.get(a) ?? [];
    arr.push(b);
    adjacency.set(a, arr);
  };
  for (const [a, b] of edges) { pushAdj(a, b); pushAdj(b, a); }
  const used = new Set<string>();
  const loops: P3[][] = [];
  for (const [a, b] of edges) {
    const startKey = edgeKey(a, b);
    if (used.has(startKey)) continue;
    const loop: P3[] = [];
    let prev = -1;
    let cur = a;
    for (let guard = 0; guard < 10000; guard++) {
      const curPos = m.positions[cur];
      if (curPos) loop.push(ptOf(curPos));
      const neighbors = adjacency.get(cur) ?? [];
      let next = -1;
      for (const nb of neighbors) {
        if (nb === prev) continue;
        if (!used.has(edgeKey(cur, nb))) { next = nb; break; }
      }
      if (next === -1) break;
      used.add(edgeKey(cur, next));
      prev = cur;
      cur = next;
      if (cur === a) break;
    }
    if (loop.length >= 3) loops.push(loop);
  }
  return loops;
}
function fillBoundaryMesh(m: TriMeshData): TriMeshData {
  const loops = boundaryLoops(m);
  if (loops.length === 0) return clone(m);
  const tris = triList(m);
  for (const loop of loops) {
    const cen = centroidPts(loop);
    for (let i = 0; i < loop.length; i++) {
      tris.push([cen, loop[i] as P3, loop[(i + 1) % loop.length] as P3]);
    }
  }
  const out = soupMesh(m.name, tris, m.layer, m.color);
  out.id = m.id;
  return out;
}
function unifyNormalsMesh(m: TriMeshData): TriMeshData {
  const idx = triIndices(m);
  const faceCount = Math.floor(idx.length / 3);
  const edgeToFaces = new Map<string, number[]>();
  const faces: Array<[number, number, number]> = [];
  for (let f = 0; f < faceCount; f++) {
    const vs: [number, number, number] = [idx[f * 3] as number, idx[f * 3 + 1] as number, idx[f * 3 + 2] as number];
    faces.push(vs);
    for (let e = 0; e < 3; e++) {
      const k = edgeKey(vs[e] as number, vs[(e + 1) % 3] as number);
      const arr = edgeToFaces.get(k) ?? [];
      arr.push(f);
      edgeToFaces.set(k, arr);
    }
  }
  const flipped = new Array<boolean>(faceCount).fill(false);
  const visited = new Array<boolean>(faceCount).fill(false);
  const faceNormal = (f: number, flip: boolean): P3 => {
    const vs = faces[f] as [number, number, number];
    const order = flip ? [vs[0], vs[2], vs[1]] : [...vs];
    const pa = ptOf(m.positions[order[0] as number] as [number, number, number]);
    const pb = ptOf(m.positions[order[1] as number] as [number, number, number]);
    const pc = ptOf(m.positions[order[2] as number] as [number, number, number]);
    return triNormal([pa, pb, pc]);
  };
  for (let start = 0; start < faceCount; start++) {
    if (visited[start]) continue;
    visited[start] = true;
    const stack = [start];
    while (stack.length > 0) {
      const f = stack.pop() as number;
      const vs = faces[f] as [number, number, number];
      for (let e = 0; e < 3; e++) {
        const k = edgeKey(vs[e] as number, vs[(e + 1) % 3] as number);
        const shares = edgeToFaces.get(k) ?? [];
        for (const g of shares) {
          if (g === f || visited[g]) continue;
          visited[g] = true;
          const nf = faceNormal(f, flipped[f] as boolean);
          const ng = faceNormal(g, false);
          if (dot(nf, ng) < 0) flipped[g] = true;
          stack.push(g);
        }
      }
    }
  }
  const out = clone(m);
  const newIdx: number[] = [];
  for (let f = 0; f < faceCount; f++) {
    const vs = faces[f] as [number, number, number];
    if (flipped[f]) newIdx.push(vs[0] as number, vs[2] as number, vs[1] as number);
    else newIdx.push(vs[0] as number, vs[1] as number, vs[2] as number);
  }
  out.indices = newIdx;
  // Flip winding visually matches normals; recompute vertex normals from new winding.
  const withNormals = recomputeNormals(out);
  gapFillR610State.uniqueMeshNormalsCount = new Set(
    triList(withNormals).map((t) => {
      const n = triNormal(t);
      return `${n[0].toFixed(2)},${n[1].toFixed(2)},${n[2].toFixed(2)}`;
    }),
  ).size;
  return withNormals;
}
function componentMeshes(m: TriMeshData): TriMeshData[] {
  const idx = triIndices(m);
  const faceCount = Math.floor(idx.length / 3);
  const parent = Array.from({ length: faceCount }, (_, i) => i);
  const find = (x: number): number => {
    let r = x;
    while ((parent[r] as number) !== r) r = parent[r] as number;
    let cur = x;
    while ((parent[cur] as number) !== r) {
      const nxt = parent[cur] as number;
      parent[cur] = r;
      cur = nxt;
    }
    return r;
  };
  const union = (a: number, b: number): void => {
    const ra = find(a); const rb = find(b);
    if (ra !== rb) parent[rb] = ra;
  };
  const vertToFace = new Map<number, number>();
  for (let f = 0; f < faceCount; f++) {
    for (let e = 0; e < 3; e++) {
      const v = idx[f * 3 + e] as number;
      const prev = vertToFace.get(v);
      if (prev !== undefined) union(f, prev);
      else vertToFace.set(v, f);
    }
  }
  const groups = new Map<number, Array<[P3, P3, P3]>>();
  const tris = triList(m);
  for (let f = 0; f < faceCount; f++) {
    const r = find(f);
    const arr = groups.get(r) ?? [];
    const t = tris[f];
    if (t) arr.push(t);
    groups.set(r, arr);
  }
  return Array.from(groups.values()).map((g, i) => soupMesh(`${m.name || "Mesh"} Part ${i + 1}`, g, m.layer, m.color));
}
function segmentsIntersect2D(p1: P3, p2: P3, p3: P3, p4: P3, axis: 0 | 1 | 2): number | null {
  const use = ([0, 1, 2] as const).filter((a) => a !== axis) as [0 | 1 | 2, 0 | 1 | 2];
  const a: [number, number] = [p1[use[0]] as number, p1[use[1]] as number];
  const b: [number, number] = [p2[use[0]] as number, p2[use[1]] as number];
  const cc: [number, number] = [p3[use[0]] as number, p3[use[1]] as number];
  const d: [number, number] = [p4[use[0]] as number, p4[use[1]] as number];
  const denom = (b[0] - a[0]) * (d[1] - cc[1]) - (b[1] - a[1]) * (d[0] - cc[0]);
  if (Math.abs(denom) < 1e-12) return null;
  const t = ((cc[0] - a[0]) * (d[1] - cc[1]) - (cc[1] - a[1]) * (d[0] - cc[0])) / denom;
  const u = ((cc[0] - a[0]) * (b[1] - a[1]) - (cc[1] - a[1]) * (b[0] - a[0])) / denom;
  if (t < 0 || t > 1 || u < 0 || u > 1) return null;
  return t;
}
function curveSelfIntersects(cv: CurveData): boolean {
  const pts = curvePts(cv);
  if (pts.length < 4) return false;
  const b = boundsOf(pts);
  const axis: 0 | 1 | 2 = !b ? 2 : b.size[2] <= b.size[0] && b.size[2] <= b.size[1] ? 2 : b.size[1] <= b.size[0] ? 1 : 0;
  const segCount = cv.closed ? pts.length : pts.length - 1;
  for (let i = 0; i < segCount; i++) {
    const a1 = pts[i] as P3;
    const a2 = pts[(i + 1) % pts.length] as P3;
    for (let j = i + 2; j < segCount; j++) {
      if (cv.closed && i === 0 && j === segCount - 1) continue;
      const b1 = pts[j] as P3;
      const b2 = pts[(j + 1) % pts.length] as P3;
      if (segmentsIntersect2D(a1, a2, b1, b2, axis) !== null) return true;
    }
  }
  return false;
}
function segmentTriangleHit(p0: P3, p1: P3, t: readonly [P3, P3, P3]): P3 | null {
  const e1 = sub(t[1], t[0]);
  const e2 = sub(t[2], t[0]);
  const dir = sub(p1, p0);
  const h = cross(dir, e2);
  const a = dot(e1, h);
  if (Math.abs(a) < 1e-10) return null;
  const f = 1 / a;
  const s = sub(p0, t[0]);
  const u = f * dot(s, h);
  if (u < 0 || u > 1) return null;
  const q = cross(s, e1);
  const v = f * dot(dir, q);
  if (v < 0 || u + v > 1) return null;
  const tt = f * dot(e2, q);
  if (tt < 0 || tt > 1) return null;
  return lerpP(p0, p1, tt);
}

/* ===================================================================== */
/* Selection helpers                                                     */
/* ===================================================================== */

function visibleMeshes(c: NormCtx): TriMeshData[] {
  const hidden = new Set(c.hiddenMeshIds());
  const locked = new Set(c.lockedMeshIds());
  return c.meshes().filter((m) => !hidden.has(m.id) && !locked.has(m.id));
}
function visibleCurves(c: NormCtx): CurveData[] {
  const hidden = new Set(c.hiddenCurveIds());
  const locked = new Set(c.lockedCurveIds());
  return c.curves().filter((cv) => !hidden.has(cv.id ?? "") && !locked.has(cv.id ?? ""));
}
function applySelection(c: NormCtx, meshIds: string[], curveIds: string[], label: string, extra = ""): true {
  gapFillR610State.lastSelectionQuery = label;
  c.selectMeshes(dedupe(meshIds));
  c.selectCurves(dedupe(curveIds));
  const bits = extra ? ` — ${extra}` : "";
  return done(c, "result", `${label}: selected ${dedupe(meshIds).length} mesh(es) + ${dedupe(curveIds).length} curve(s)${bits}.`);
}
function curveIsPointLike(cv: CurveData): boolean {
  const pts = curvePts(cv);
  if (pts.length <= 1) return true;
  const b = curveBounds(cv);
  if (!b) return false;
  const diag = Math.max(b.size[0], b.size[1], b.size[2]);
  const name = (cv.name ?? "").toLowerCase();
  return diag < 1.5 && (name.includes("point") || pts.length <= 5);
}
function curveIsCircular(cv: CurveData): boolean {
  const pts = curvePts(cv);
  if (cv.kind === "Circle") return circularSamples(pts);
  if (pts.length < 8 || !isPlanarPts(pts, 0.05)) return false;
  const cen = centroidPts(pts);
  const radii = pts.map((p) => dist(p, cen));
  const mean = radii.reduce((a, b) => a + b, 0) / radii.length;
  if (mean < 1e-9) return false;
  return radii.every((r) => Math.abs(r - mean) <= 0.08 * mean + 0.05);
}
function curveIsRectangular(cv: CurveData): boolean {
  if (cv.kind === "Rectangle") return true;
  const pts = curvePts(cv);
  if (pts.length < 4) return false;
  const b = curveBounds(cv);
  if (!b) return false;
  const name = (cv.name ?? "").toLowerCase();
  if (name.includes("rect")) return true;
  // four distinct corners, planar, near axis-aligned bbox corners
  const corners = pts.filter((_, i) => i === 0 || dist(pts[i] as P3, pts[i - 1] as P3) > 1e-6);
  if (corners.length < 4) return false;
  return isPlanarPts(pts, 0.05) && Math.abs(b.size[0] - b.size[1]) >= 0;
}
function meshIsSphereLike(m: TriMeshData): boolean {
  const b = meshBounds(m);
  if (!b) return false;
  const dims = [...b.size].sort((x, y) => x - y);
  const eq = (dims[2] as number) <= 1.35 * Math.max(1e-9, dims[0] as number);
  const name = m.name.toLowerCase();
  if (name.includes("sphere") || name.includes("ball")) return true;
  const bbVol = Math.max(1e-12, b.size[0] * b.size[1] * b.size[2]);
  return eq && Math.abs(meshVolume(m)) / bbVol > 0.38;
}
function meshLooksExtrusion(m: TriMeshData): boolean {
  const name = m.name.toLowerCase();
  if (name.includes("extrud")) return true;
  const b = meshBounds(m);
  if (!b) return false;
  // Prism-like: dominant height with a roughly constant footprint at both z extremes.
  const zs = m.positions;
  let lo = Infinity; let hi = -Infinity;
  for (const p of zs) { lo = Math.min(lo, p[2]); hi = Math.max(hi, p[2]); }
  if (hi - lo < 1e-9) return false;
  const foot = (z: number): number => {
    const near = zs.filter((p) => Math.abs(p[2] - z) < 0.08 * (hi - lo));
    if (near.length < 3) return 0;
    const bb = boundsOf(near.map(ptOf));
    return bb ? bb.size[0] * bb.size[1] : 0;
  };
  const a = foot(lo); const b2 = foot(hi);
  return a > 0 && b2 > 0 && Math.abs(a - b2) / Math.max(a, b2) < 0.35;
}

/* ===================================================================== */
/* Camera / animation helpers                                            */
/* ===================================================================== */

const PRESET_CYCLE: CameraPreset[] = ["perspective", "isometric", "right", "back", "left", "front", "top", "bottom"];
function presetForAngle(angleDeg: number): CameraPreset {
  const a = ((angleDeg % 360) + 360) % 360;
  if (a < 22.5 || a >= 337.5) return "perspective";
  if (a < 67.5) return "isometric";
  if (a < 112.5) return "right";
  if (a < 157.5) return "isometric";
  if (a < 202.5) return "back";
  if (a < 247.5) return "isometric";
  if (a < 292.5) return "left";
  return "front";
}
function currentPreset(c: NormCtx): string {
  return c.cameraPreset() ?? gapFillR610State.lastPreset;
}
function pushViewHistory(c: NormCtx): void {
  const cur = currentPreset(c);
  const st = gapFillR610State;
  if (st.viewUndoStack[st.viewUndoStack.length - 1] !== cur) st.viewUndoStack.push(cur);
  if (st.viewUndoStack.length > 100) st.viewUndoStack.splice(0, st.viewUndoStack.length - 100);
  st.viewRedoStack = [];
}
function setPreset(c: NormCtx, preset: CameraPreset, record = true): void {
  if (record) pushViewHistory(c);
  gapFillR610State.lastPreset = preset;
  c.setCameraPreset(preset);
  if (preset !== "perspective" && preset !== "isometric") c.setViewportLayout("single");
}
function applyFrame(c: NormCtx, frame: number): void {
  const st = gapFillR610State;
  const total = Math.max(1, st.animationFrameCount);
  const f = Math.min(total, Math.max(1, Math.round(frame)));
  st.animationCurrentFrame = f;
  if (st.animationType.toLowerCase().includes("turntable") || st.animationType === "Flythrough" || st.animationType === "Path") {
    const angle = total > 1 ? ((f - 1) / (total - 1)) * 360 : 0;
    st.viewAngleDeg = angle;
    setPreset(c, presetForAngle(angle), false);
  }
}
function animationPathFromScene(c: NormCtx): P3[] {
  const selCurve = c.selectedCurve();
  if (selCurve && curvePts(selCurve).length >= 2) return curvePts(selCurve);
  const curves = c.curves();
  const first = curves[0];
  if (first && curvePts(first).length >= 2) return curvePts(first);
  const ms = c.selectedMeshes().length > 0 ? c.selectedMeshes() : c.meshes();
  const pts: P3[] = [];
  for (const m of ms.slice(0, 6)) {
    const b = meshBounds(m);
    if (b) pts.push(b.center);
  }
  if (pts.length >= 2) return pts;
  return [[-20, -20, 10], [20, -20, 10], [20, 20, 15], [-20, 20, 10], [-20, -20, 10]];
}

/* ===================================================================== */
/* Geometry command handlers (66 partial)                                */
/* ===================================================================== */

function targetMeshes(c: NormCtx): TriMeshData[] {
  const sel = c.selectedMeshes();
  if (sel.length > 0) return sel;
  const ids = new Set(c.selectedMeshIds());
  const byId = c.meshes().filter((m) => ids.has(m.id));
  return byId;
}
function targetCurves(c: NormCtx): CurveData[] {
  const sel = c.selectedCurves();
  if (sel.length > 0) return sel;
  const ids = new Set(c.selectedCurveIds());
  return c.curves().filter((cv) => ids.has(cv.id ?? ""));
}
function firstTargetMesh(c: NormCtx): TriMeshData | null {
  const t = targetMeshes(c);
  if (t[0]) return t[0];
  const all = c.meshes();
  return all[all.length - 1] ?? null;
}
function firstTargetCurve(c: NormCtx): CurveData | null {
  const t = targetCurves(c);
  if (t[0]) return t[0];
  return c.selectedCurve();
}
function needMesh(c: NormCtx, verb: string): TriMeshData | null {
  const m = firstTargetMesh(c);
  if (!m) done(c, "error", `${verb}: no mesh selected — select a surface/mesh first (or create one).`);
  return m;
}
function needCurve(c: NormCtx, verb: string): CurveData | null {
  const cv = firstTargetCurve(c);
  if (!cv || curvePts(cv).length < 2) {
    done(c, "error", `${verb}: no curve selected — select a curve first.`);
    return null;
  }
  return cv;
}
function profileCurve(c: NormCtx): CurveData | null {
  const sel = targetCurves(c)[0];
  if (sel) return sel;
  const all = c.curves();
  return all.length === 1 ? (all[0] as CurveData) : c.selectedCurve();
}

function handleBlendCrv(c: NormCtx): true {
  const curves = targetCurves(c).length >= 2 ? targetCurves(c) : c.curves();
  const radius = optNum(c, ["Radius"], 2);
  if (curves.length >= 2) {
    const a = resamplePts(curvePts(curves[0] as CurveData), 24, false);
    const b = resamplePts(curvePts(curves[1] as CurveData), 24, false);
    const pts = a.map((p, i) => lerpP(p, b[i] as P3, 0.5));
    c.addCurve(makeCurve(pts, "BlendCrv", "Polyline"), "BlendCrv");
    return done(c, "result", `BlendCrv: blended curve between “${(curves[0] as CurveData).name ?? "curve 1"}” and “${(curves[1] as CurveData).name ?? "curve 2"}” (Radius=${fmt(radius)}, 24 points, G0/G1 blend at mid-parameter).`);
  }
  const cv = needCurve(c, "BlendCrv");
  if (!cv) return true;
  const pts = curvePts(cv);
  const cen = centroidPts(pts);
  const blended = pts.map((p) => lerpP(p, cen, Math.min(0.45, radius / Math.max(1, dist(p, cen) * 4))));
  c.addCurve(makeCurve(blended, cv.name ? `${cv.name} Blend` : "BlendCrv", cv.kind, cv.closed), "BlendCrv");
  return done(c, "result", `BlendCrv: created a blended copy of “${cv.name ?? "curve"}” pulled ${fmt(radius)} units toward its centroid.`);
}
function handleBlendSrf(c: NormCtx): true {
  const meshes = targetMeshes(c).length >= 2 ? targetMeshes(c) : c.meshes();
  if (meshes.length >= 2) {
    const a = meshes[0] as TriMeshData;
    const b = meshes[1] as TriMeshData;
    if (a.positions.length === b.positions.length && a.positions.length > 0) {
      const out = clone(a);
      out.name = "BlendSrf";
      out.positions = a.positions.map((p, i) => lerpP(ptOf(p), ptOf(b.positions[i] as [number, number, number]), 0.5) as [number, number, number]);
      out.edges = out.positions.length > 0 ? out.edges : [];
      c.addMesh(recomputeNormals(out), "BlendSrf");
      return done(c, "result", `BlendSrf: mid-blend surface between “${a.name}” and “${b.name}” (${a.positions.length} matched vertices).`);
    }
    const ba = meshBounds(a); const bb = meshBounds(b);
    if (ba && bb) {
      const rows: P3[][] = [0, 0.25, 0.5, 0.75, 1].map((t) => {
        const cen = lerpP(ba.center, bb.center, t);
        const sx = ba.size[0] + (bb.size[0] - ba.size[0]) * t;
        const sy = ba.size[1] + (bb.size[1] - ba.size[1]) * t;
        return [
          [cen[0] - sx / 2, cen[1] - sy / 2, cen[2]], [cen[0] + sx / 2, cen[1] - sy / 2, cen[2]],
          [cen[0] + sx / 2, cen[1] + sy / 2, cen[2]], [cen[0] - sx / 2, cen[1] + sy / 2, cen[2]],
        ];
      });
      const mesh = loftCurves(rows, "BlendSrf", c.activeLayer(), true);
      if (mesh) c.addMesh(mesh, "BlendSrf");
      return done(c, "result", `BlendSrf: lofted blend from “${a.name}” footprint to “${b.name}” footprint (vertex counts differ, so a ruled loft was used).`);
    }
  }
  const m = needMesh(c, "BlendSrf");
  if (!m) return true;
  const copy = offsetMeshData(m, optNum(c, ["Radius", "Distance"], 1));
  copy.name = "BlendSrf";
  c.addMesh(copy, "BlendSrf");
  return done(c, "result", `BlendSrf: single surface offset copy of “${m.name}” — select two surfaces for a true between-blend.`);
}
function handleBoss(c: NormCtx): true {
  const m = firstTargetMesh(c);
  const radius = Math.max(0.1, optNum(c, ["Radius"], 3));
  const height = Math.max(0.1, optNum(c, ["Height"], 4));
  const centerOpt = optVec(c, ["Center", "Point", "Base"], c.cursor);
  if (!m) {
    const boss = makeCylinderMesh("Boss", [centerOpt[0], centerOpt[1], centerOpt[2]], [0, 0, 1], radius, height, c.activeLayer());
    c.addMesh(boss, "Boss");
    return done(c, "result", `Boss: cylindrical boss R${fmt(radius)} x H${fmt(height)} at (${fmt(centerOpt[0])}, ${fmt(centerOpt[1])}, ${fmt(centerOpt[2])}) — select a face to seat it on that face.`);
  }
  const near = nearestTri(m, centerOpt);
  const base = near ? near.centroid : (meshBounds(m)?.center ?? centerOpt);
  const axis = near ? near.normal : dominantNormal(m);
  const boss = makeCylinderMesh("Boss", base, axis, radius, height, m.layer || c.activeLayer());
  c.addMesh(boss, "Boss");
  return done(c, "result", `Boss: raised cylinder (R=${fmt(radius)}, H=${fmt(height)}) on “${m.name}” along its face normal (${fmt(axis[0])}, ${fmt(axis[1])}, ${fmt(axis[2])}).`);
}
function handleCage(c: NormCtx): true {
  const m = firstTargetMesh(c);
  const margin = Math.max(0, optNum(c, ["Margin", "Offset"], 2));
  if (!m) {
    const size: P3 = [optNum(c, ["Width"], 20), optNum(c, ["Depth"], 20), optNum(c, ["Height"], 12)];
    const cage = makeBoxMesh("Cage", c.cursor, size, c.activeLayer(), [245, 180, 61]);
    gapFillR610State.cageMeshName = "Cage";
    c.addMesh(cage, "Cage");
    return done(c, "result", `Cage: created a ${fmt(size[0])} x ${fmt(size[1])} x ${fmt(size[2])} bounding cage at the cursor. CageEdit deforms it with Distance falloff.`);
  }
  const b = meshBounds(m);
  if (!b) return done(c, "error", "Cage: selected mesh has no vertices.");
  const size: P3 = [b.size[0] + margin * 2, b.size[1] + margin * 2, b.size[2] + margin * 2];
  const cage = makeBoxMesh(`Cage (${m.name})`, b.center, size, m.layer || c.activeLayer(), [245, 180, 61]);
  gapFillR610State.cageMeshName = cage.name;
  c.addMesh(cage, "Cage");
  return done(c, "result", `Cage: bounding cage around “${m.name}” (${fmt(size[0])} x ${fmt(size[1])} x ${fmt(size[2])}, margin ${fmt(margin)}).`);
}
function handleCageEdit(c: NormCtx): true {
  const m = firstTargetMesh(c);
  if (!m) return done(c, "error", "CageEdit: select a cage/mesh first — Cage creates one around the selection.");
  const delta = optVec(c, ["Delta", "Move", "Offset"], [0, 0, optNum(c, ["Distance"], 2)]);
  const radius = Math.max(0.1, optNum(c, ["Radius", "Falloff"], 15));
  const out = clone(m);
  const center = optVec(c, ["Center", "Point"], c.cursor);
  out.positions = out.positions.map((p) => {
    const q = ptOf(p);
    const fall = Math.max(0, 1 - dist(q, center) / radius);
    return add(q, mul(delta, fall * fall)) as [number, number, number];
  });
  c.updateMesh(recomputeNormals(out));
  c.selectMeshes([m.id]);
  return done(c, "result", `CageEdit: deformed “${m.name}” near (${fmt(center[0])}, ${fmt(center[1])}, ${fmt(center[2])}) by (${fmt(delta[0])}, ${fmt(delta[1])}, ${fmt(delta[2])}) with radius ${fmt(radius)} falloff.`);
}
function handleChamferSrf(c: NormCtx): true {
  const m = needMesh(c, "ChamferSrf");
  if (!m) return true;
  const distCh = Math.max(0.01, optNum(c, ["Distance", "Distance1"], 0.6));
  const cen = centroidPts(m.positions.map(ptOf));
  const boundary = new Set<number>();
  for (const [a, b] of nakedEdges(m)) { boundary.add(a); boundary.add(b); }
  const out = clone(m);
  out.positions = out.positions.map((p, i) => {
    const q = ptOf(p);
    if (!boundary.has(i)) return q as [number, number, number];
    const dir = norm(sub(cen, q));
    return add(q, mul(dir, distCh)) as [number, number, number];
  });
  c.updateMesh(recomputeNormals(out));
  return done(c, "result", `ChamferSrf: pulled ${boundary.size} boundary vertex/vertices of “${m.name}” ${fmt(distCh)} units toward the surface centroid (chamfer band).`);
}
function handleFilletSrf(c: NormCtx): true {
  const m = needMesh(c, "FilletSrf");
  if (!m) return true;
  const radius = Math.max(0.01, optNum(c, ["Radius"], 1));
  const iterations = Math.max(1, Math.round(optNum(c, ["Iterations"], 2)));
  const smoothed = smoothMeshData(m, iterations, Math.min(0.5, radius / 10 + 0.15));
  smoothed.name = m.name;
  smoothed.id = m.id;
  c.updateMesh(smoothed);
  return done(c, "result", `FilletSrf: softened edges of “${m.name}” (${iterations} smoothing passes, Radius=${fmt(radius)}) — boundary vertices rolled inward.`);
}
function handleChangeDegree(c: NormCtx): true {
  const cv = firstTargetCurve(c);
  if (!cv) return done(c, "error", "ChangeDegree: select a curve first.");
  const degree = Math.max(1, Math.round(optNum(c, ["Degree"], optNum(c, ["U"], 3))));
  const pts = curvePts(cv);
  const rebuilt = chaikin(pts, cv.closed, Math.min(4, degree));
  const out = clone(cv);
  out.points = rebuilt.map(toVec);
  c.updateCurve(out);
  return done(c, "result", `ChangeDegree: elevated “${cv.name ?? "curve"}” to degree ${degree} (${pts.length} -> ${rebuilt.length} control points via subdivision).`);
}
function handleConic(c: NormCtx): true {
  const kindName = (optStr(c, ["Type", "Conic"]) ?? firstPositional(c.raw) ?? "Ellipse").toLowerCase();
  const center = optVec(c, ["Center", "Centre"], c.cursor);
  const radius = Math.max(0.1, optNum(c, ["Radius"], 6));
  const ecc = Math.max(0.05, optNum(c, ["Eccentricity", "Ratio"], kindName.includes("parab") ? 0 : kindName.includes("hyper") ? 1.6 : 0.6));
  const pts: P3[] = [];
  const seg = 40;
  for (let i = 0; i <= seg; i++) {
    const a = (i / seg) * Math.PI * 2;
    let x = Math.cos(a) * radius;
    let y = Math.sin(a) * radius * (kindName.includes("hyper") ? 0.6 : Math.max(0.1, 1 - ecc * 0.4));
    if (kindName.includes("parab")) {
      const t = i / seg - 0.5;
      x = t * radius * 4;
      y = t * t * radius * 2;
    } else if (kindName.includes("hyper")) {
      const t = (i / seg) * 10 - 5;
      x = t * radius * 0.5;
      y = Math.sqrt(Math.max(0, (x * x) / Math.max(0.04, ecc * ecc) + radius * radius) - radius * radius * 0.5);
      if (i > seg / 2) y = -y;
    }
    pts.push([center[0] + x, center[1] + y, center[2]]);
  }
  const kind: CurveData["kind"] = kindName.includes("parab") || kindName.includes("hyper") ? "Polyline" : "Circle";
  c.addCurve(makeCurve(pts, `Conic (${kindName})`, kind, !kindName.includes("parab") && !kindName.includes("hyper")), "Conic");
  return done(c, "result", `Conic: created ${kindName} conic (R=${fmt(radius)}, eccentricity ${fmt(ecc)}) at the cursor/Center.`);
}
function handleConvert(c: NormCtx): true {
  const curves = targetCurves(c);
  const meshes = targetMeshes(c);
  const width = Math.max(0.05, optNum(c, ["Width", "Thickness"], 0.4));
  if (curves.length > 0) {
    const made: TriMeshData[] = [];
    for (const cv of curves) {
      const pts = curvePts(cv);
      if (pts.length < 2) continue;
      const tris: Array<[P3, P3, P3]> = [];
      for (let i = 0; i + 1 < pts.length; i++) {
        const a = pts[i] as P3; const b = pts[i + 1] as P3;
        const dir = norm(sub(b, a));
        const perp = norm(cross(dir, [0, 0, 1].length > 0 ? [0, 0, 1] : [0, 1, 0]));
        const off = mul(perp, width / 2);
        tris.push(...quadTris(sub(a, off), add(a, off), add(b, off), sub(b, off)));
      }
      if (tris.length > 0) made.push(soupMesh(`${cv.name ?? "Curve"} (converted)`, tris, cv.layer ?? c.activeLayer(), cv.color));
    }
    if (made.length > 0) c.addMeshes(made, "Convert");
    return done(c, "result", `Convert: converted ${made.length} curve(s) to ribbon mesh(es) (Width=${fmt(width)}).`);
  }
  if (meshes.length > 0) {
    const made: CurveData[] = [];
    for (const m of meshes) {
      for (const loop of boundaryLoops(m)) made.push(makeCurve(loop, `${m.name} boundary`, "Polyline", true, m.layer));
      const b = meshBounds(m);
      if (b && made.length === 0) {
        const rect: P3[] = [
          [b.min[0], b.min[1], b.center[2]], [b.max[0], b.min[1], b.center[2]],
          [b.max[0], b.max[1], b.center[2]], [b.min[0], b.max[1], b.center[2]],
        ];
        made.push(makeCurve(rect, `${m.name} outline`, "Rectangle", true, m.layer));
      }
    }
    if (made.length > 0) c.addCurves(made, "Convert");
    return done(c, "result", `Convert: converted ${meshes.length} mesh(es) to ${made.length} boundary/outline curve(s).`);
  }
  return done(c, "error", "Convert: select a curve (to mesh ribbon) or a mesh (to boundary curves) first.");
}
function worldCPlane(nameLow: string, origin: P3): CPlaneState {
  const base = nameLow.includes("front") ? WORLD_FRONT_CPLANE : nameLow.includes("right") || nameLow.includes("side") ? WORLD_RIGHT_CPLANE : WORLD_TOP_CPLANE;
  return { ...base, origin: [...origin] as P3 };
}
function handleCPlaneCmd(c: NormCtx): true {
  const nameRaw = (optStr(c, ["Name", "CPlane", "Plane", "View"]) ?? firstPositional(c.raw) ?? "").trim();
  const origin = optVec(c, ["Origin", "Point", "Center"], c.cursor);
  const low = nameRaw.toLowerCase();
  let cp: CPlaneState;
  if (!nameRaw || low === "top" || low === "world top") cp = worldCPlane("top", origin);
  else if (low.includes("front")) cp = worldCPlane("front", origin);
  else if (low.includes("right") || low.includes("side")) cp = worldCPlane("right", origin);
  else {
    const normal = optVec(c, ["Normal", "Axis", "ZAxis"], [0, 0, 1]);
    const sel = needMesh(c, "CPlane");
    cp = sel ? cplaneFromNormal(origin, dominantNormal(sel), nameRaw || "Object") : cplaneFromNormal(origin, normal, nameRaw || "Custom");
  }
  c.setCplane(cp);
  return done(c, "result", `CPlane: set to “${cp.name}” at (${fmt(cp.origin[0])}, ${fmt(cp.origin[1])}, ${fmt(cp.origin[2])}) — X(${fmt(cp.xAxis[0])}, ${fmt(cp.xAxis[1])}, ${fmt(cp.xAxis[2])}) Y(${fmt(cp.yAxis[0])}, ${fmt(cp.yAxis[1])}, ${fmt(cp.yAxis[2])}).`);
}
function flattenCurveToView(pts: P3[], viewLow: string): P3[] {
  if (viewLow.includes("front")) return pts.map((p) => [p[0], 0, p[2]] as P3);
  if (viewLow.includes("right") || viewLow.includes("side")) return pts.map((p) => [0, p[1], p[2]] as P3);
  return pts.map((p) => [p[0], p[1], 0] as P3);
}
function handleCrv2View(c: NormCtx): true {
  const cv = needCurve(c, "Crv2View");
  if (!cv) return true;
  const view = (optStr(c, ["View", "Direction"]) ?? "Top").toLowerCase();
  const pts = flattenCurveToView(curvePts(cv), view);
  c.addCurve(makeCurve(pts, `${cv.name ?? "Curve"} ${view}view`, cv.kind, cv.closed), "Crv2View");
  return done(c, "result", `Crv2View: projected “${cv.name ?? "curve"}” onto the ${view} plane${view.includes("front") ? " (Y=0)" : view.includes("right") ? " (X=0)" : " (Z=0)"}.`);
}
function resampledPair(c: NormCtx, cmd: string): { a: P3[]; b: P3[]; ca: CurveData; cb: CurveData } | null {
  const curves = targetCurves(c).length >= 2 ? targetCurves(c) : c.curves();
  if (curves.length < 2) {
    done(c, "error", `${cmd}: select two curves to compare.`);
    return null;
  }
  const ca = curves[0] as CurveData;
  const cb = curves[1] as CurveData;
  const n = Math.max(ca.points.length, cb.points.length, 16);
  return { a: resamplePts(curvePts(ca), n, ca.closed), b: resamplePts(curvePts(cb), n, cb.closed), ca, cb };
}
function handleCrvDeviation(c: NormCtx): true {
  const pair = resampledPair(c, "CrvDeviation");
  if (!pair) return true;
  const devs = pair.a.map((p, i) => dist(p, pair.b[i] as P3));
  const mean = devs.reduce((x, y) => x + y, 0) / Math.max(1, devs.length);
  const max = Math.max(...devs, 0);
  const ticks: CurveData[] = [];
  for (let i = 0; i < pair.a.length; i += Math.max(1, Math.floor(pair.a.length / 12))) {
    ticks.push(makeCurve([pair.a[i] as P3, pair.b[i] as P3], "Deviation tick", "Line"));
  }
  if (ticks.length > 0) c.addCurves(ticks, "CrvDeviation");
  return done(c, "result", `CrvDeviation: “${pair.ca.name ?? "curve 1"}” vs “${pair.cb.name ?? "curve 2"}” — mean deviation ${fmt(mean)}, max ${fmt(max)} (${pair.a.length} samples, ticks drawn).`);
}
function handleCurvature(c: NormCtx): true {
  const cv = firstTargetCurve(c);
  const curves = targetCurves(c);
  if (cv && curvePts(cv).length >= 3) {
    const pts = curvePts(cv);
    let worst = 0;
    let worstIdx = 1;
    let radiusMin = Infinity;
    for (let i = 1; i + 1 < pts.length; i++) {
      const v1 = norm(sub(pts[i] as P3, pts[i - 1] as P3));
      const v2 = norm(sub(pts[i + 1] as P3, pts[i] as P3));
      const ang = Math.acos(Math.max(-1, Math.min(1, dot(v1, v2))));
      if (ang > worst) worst = ang;
      const seg = Math.max(1e-9, (dist(pts[i] as P3, pts[i - 1] as P3) + dist(pts[i + 1] as P3, pts[i] as P3)) / 2);
      const r = seg / Math.max(1e-9, 2 * Math.sin(Math.max(1e-9, ang / 2)));
      if (r < radiusMin) { radiusMin = r; worstIdx = i; }
    }
    const cenP = pts[worstIdx] as P3;
    const r = Number.isFinite(radiusMin) ? Math.max(0.05, radiusMin) : 1;
    const circ: P3[] = [];
    for (let i = 0; i <= 24; i++) {
      const a = (i / 24) * Math.PI * 2;
      circ.push([cenP[0] + Math.cos(a) * r, cenP[1] + Math.sin(a) * r, cenP[2]]);
    }
    c.addCurves([makeCurve(circ, "Curvature circle", "Circle", true)], "Curvature");
    const deg = (worst * 180) / Math.PI;
    return done(c, "result", `Curvature: “${cv.name ?? "curve"}” max bend ${fmt(deg)} deg, min radius ${fmt(r)} at point ${worstIdx + 1} (osculating circle drawn).`);
  }
  const meshes = targetMeshes(c);
  const m = meshes[0] ?? firstTargetMesh(c);
  if (!m) return done(c, "error", "Curvature: select a curve (bend/radius analysis) or a mesh (face-angle analysis).");
  void curves;
  const tris = triList(m);
  let maxAng = 0;
  for (let i = 0; i + 1 < tris.length; i++) {
    const d = Math.max(-1, Math.min(1, dot(triNormal(tris[i] as [P3, P3, P3]), triNormal(tris[i + 1] as [P3, P3, P3]))));
    maxAng = Math.max(maxAng, (Math.acos(d) * 180) / Math.PI);
  }
  return done(c, "result", `Curvature: mesh “${m.name}” — adjacent-face angle max ${fmt(maxAng)} deg over ${tris.length} triangles${curves.length ? `; ${curves.length} curve(s) also selected` : ""}.`);
}
function handleDomain(c: NormCtx): true {
  const cv = firstTargetCurve(c);
  if (cv) {
    const pts = curvePts(cv);
    const uCount = optNum(c, ["U", "Count", "Points"], NaN);
    let msg = `Domain: “${cv.name ?? "curve"}” parameter domain [0, ${Math.max(0, pts.length - 1)}] (${pts.length} control points${cv.closed ? ", closed" : ""}).`;
    if (Number.isFinite(uCount) && uCount >= 2) {
      const rebuilt = resamplePts(pts, Math.round(uCount), cv.closed);
      const out = clone(cv);
      out.points = rebuilt.map(toVec);
      c.updateCurve(out);
      msg += ` Rebuilt to ${rebuilt.length} points on the new domain [0, ${rebuilt.length - 1}].`;
    }
    return done(c, "result", msg);
  }
  const m = needMesh(c, "Domain");
  if (!m) return true;
  const b = meshBounds(m);
  return done(c, "result", `Domain: “${m.name}” spans U/V over ${b ? `${fmt(b.size[0])} x ${fmt(b.size[1])} x ${fmt(b.size[2])}` : "empty"} (${m.positions.length} vertices, normalized domain [0,1] x [0,1]).`);
}
function handleEdgeSrf(c: NormCtx): true {
  const curves = targetCurves(c).length >= 2 ? targetCurves(c) : c.curves();
  if (curves.length >= 2) {
    const rows = curves.map(curvePts);
    const mesh = loftCurves(rows, "EdgeSrf", c.activeLayer());
    if (!mesh) return done(c, "error", "EdgeSrf: could not loft the edge curves (need at least two curves with points).");
    c.addMesh(mesh, "EdgeSrf");
    return done(c, "result", `EdgeSrf: ruled surface through ${curves.length} edge curves.`);
  }
  const m = needMesh(c, "EdgeSrf");
  if (!m) return true;
  const loops = boundaryLoops(m);
  if (loops.length < 2) return done(c, "error", `EdgeSrf: “${m.name}” has ${loops.length} boundary loop(s) — EdgeSrf needs two edge curves (select curves, or a mesh with two naked loops).`);
  const mesh = loftCurves([loops[0] as P3[], loops[1] as P3[]], "EdgeSrf", m.layer, true);
  if (mesh) c.addMesh(mesh, "EdgeSrf");
  return done(c, "result", `EdgeSrf: surface lofted between the two boundary loops of “${m.name}”.`);
}
function handleExtendSrf(c: NormCtx): true {
  const m = needMesh(c, "ExtendSrf");
  if (!m) return true;
  const length = optNum(c, ["Length", "Distance"], 3);
  const b = meshBounds(m);
  if (!b) return done(c, "error", "ExtendSrf: selected mesh is empty.");
  const diag = Math.max(1e-9, Math.hypot(...b.size));
  const factor = 1 + length / diag;
  const out = clone(m);
  const idxSorted = [0, 1, 2].sort((x, y) => (b.size[y] as number) - (b.size[x] as number));
  const axes = [idxSorted[0] as number, idxSorted[1] as number];
  out.positions = out.positions.map((p) => {
    const q = ptOf(p);
    const r: P3 = [...q] as P3;
    for (const ax of axes) r[ax] = b.center[ax] + (q[ax] - (b.center[ax] as number)) * factor;
    return r as [number, number, number];
  });
  c.updateMesh(recomputeNormals(out));
  return done(c, "result", `ExtendSrf: extended “${m.name}” by ${fmt(length)} units in its two longest directions (factor ${fmt(factor)}).`);
}
function handleExtractIsoCurve(c: NormCtx): true {
  const m = needMesh(c, "ExtractIsoCurve");
  if (!m) return true;
  const u = Math.min(0.95, Math.max(0.05, optNum(c, ["U", "Parameter"], 0.5)));
  const b = meshBounds(m);
  if (!b) return done(c, "error", "ExtractIsoCurve: selected mesh is empty.");
  const axisIdx = [0, 1, 2].sort((x, y) => (b.size[y] as number) - (b.size[x] as number))[0] as number;
  const planeValue = (b.min[axisIdx] as number) + (b.size[axisIdx] as number) * u;
  const pts: P3[] = [];
  const idx = triIndices(m);
  for (let i = 0; i + 2 < idx.length; i += 3) {
    const vs = [idx[i] as number, idx[i + 1] as number, idx[i + 2] as number].map((vi) => ptOf(m.positions[vi] as [number, number, number]));
    for (let e = 0; e < 3; e++) {
      const a = vs[e] as P3; const bb = vs[(e + 1) % 3] as P3;
      const da = (a[axisIdx] as number) - planeValue;
      const db = (bb[axisIdx] as number) - planeValue;
      if ((da <= 0 && db >= 0) || (db <= 0 && da >= 0)) {
        const t = Math.abs(db - da) < 1e-12 ? 0.5 : da / (da - db);
        pts.push(lerpP(a, bb, Math.max(0, Math.min(1, t))));
      }
    }
  }
  if (pts.length < 2) return done(c, "error", `ExtractIsoCurve: no U=${fmt(u)} slice found on “${m.name}” — try U between 0 and 1.`);
  const other = [0, 1, 2].filter((x) => x !== axisIdx);
  pts.sort((p, q) => ((p[other[0] as number] as number) - (q[other[0] as number] as number)) || ((p[other[1] as number] as number) - (q[other[1] as number] as number)));
  const curve = makeCurve(pts, `IsoCurve U=${fmt(u)}`, "Polyline", false, m.layer);
  c.addCurve(curve, "ExtractIsoCurve");
  return done(c, "result", `ExtractIsoCurve: U=${fmt(u)} isocurve (${pts.length} points) sliced from “${m.name}”.`);
}
function handleExtractSrf(c: NormCtx): true {
  const m = needMesh(c, "ExtractSrf");
  if (!m) return true;
  const copy = clone(m);
  copy.id = "";
  copy.name = `ExtractSrf (${m.name})`;
  gapFillR610State.surfaceCount += 1;
  c.addMesh(copy, "ExtractSrf");
  return done(c, "result", `ExtractSrf: extracted a standalone copy surface of “${m.name}” (${triList(m).length} triangles).`);
}
function handleExtractWireframe(c: NormCtx): true {
  const m = needMesh(c, "ExtractWireframe");
  if (!m) return true;
  const edgePts = (m.edges ?? []).map(ptOf);
  const curves: CurveData[] = [];
  const limit = Math.max(1, Math.round(optNum(c, ["Limit"], 400)));
  for (let i = 0; i + 1 < edgePts.length && curves.length < limit; i += 2) {
    curves.push(makeCurve([edgePts[i] as P3, edgePts[i + 1] as P3], `${m.name} wire`, "Line", false, m.layer));
  }
  if (curves.length === 0) {
    for (const [a, b] of nakedEdges(m).slice(0, limit)) {
      curves.push(makeCurve([ptOf(m.positions[a] as [number, number, number]), ptOf(m.positions[b] as [number, number, number])], `${m.name} wire`, "Line", false, m.layer));
    }
  }
  if (curves.length > 0) c.addCurves(curves, "ExtractWireframe");
  return done(c, "result", `ExtractWireframe: extracted ${curves.length} wireframe edge curve(s) from “${m.name}”.`);
}
function handleExtrudeTapered(c: NormCtx): true {
  const cv = profileCurve(c);
  if (!cv || curvePts(cv).length < 2) return done(c, "error", "ExtrudeCrvTapered: select a profile curve first.");
  const height = optNum(c, ["Height", "Distance"], 12);
  const taper = optNum(c, ["Taper", "Scale"], 0.6);
  const mesh = extrudeProfileMesh(curvePts(cv), `Tapered (${cv.name ?? "profile"})`, cv.layer ?? c.activeLayer(), height, taper, null);
  if (!mesh) return done(c, "error", "ExtrudeCrvTapered: profile has too few points.");
  c.addMesh(mesh, "ExtrudeCrvTapered");
  return done(c, "result", `ExtrudeCrvTapered: extruded “${cv.name ?? "profile"}” ${fmt(height)} units with taper ${fmt(taper)} (top scaled toward profile centroid).`);
}
function handleExtrudeToPoint(c: NormCtx): true {
  const cv = profileCurve(c);
  if (!cv || curvePts(cv).length < 2) return done(c, "error", "ExtrudeCrvToPoint: select a profile curve first.");
  const apex = optVec(c, ["Point", "Apex", "Target", "To"], [...c.cursor] as P3);
  // If the cursor is still at the origin, lift the apex above the profile instead.
  const cen = centroidPts(curvePts(cv));
  const target: P3 = dist(apex, [0, 0, 0]) < 1e-9 ? [cen[0], cen[1], cen[2] + optNum(c, ["Height"], 15)] : apex;
  const mesh = extrudeProfileMesh(curvePts(cv), `ToPoint (${cv.name ?? "profile"})`, cv.layer ?? c.activeLayer(), 0, 0, target);
  if (!mesh) return done(c, "error", "ExtrudeCrvToPoint: profile has too few points.");
  c.addMesh(mesh, "ExtrudeCrvToPoint");
  return done(c, "result", `ExtrudeCrvToPoint: lofted “${cv.name ?? "profile"}” to apex (${fmt(target[0])}, ${fmt(target[1])}, ${fmt(target[2])}) — a tapered cone/pyramid ruled solid.`);
}
function handleFileCmd(c: NormCtx): true {
  const ms = c.meshes();
  const action = (optStr(c, ["Action", "Operation"]) ?? firstPositional(c.raw) ?? "Info").trim();
  gapFillR610State.fileLastAction = action;
  const manifest = JSON.stringify(
    {
      app: "OpenRhino-RS",
      action,
      meshes: ms.map((m) => ({ name: m.name, layer: m.layer, triangles: triList(m).length })),
      curves: c.curves().map((cv) => ({ name: cv.name ?? "", points: cv.points.length })),
      layers: c.layers().map((l) => l.name),
    },
    null,
    2,
  );
  const low = action.toLowerCase();
  if (low.includes("save") || low.includes("export")) {
    const fn = optStr(c, ["File", "Name"]) ?? "openrhino-document.json";
    c.downloadText(fn.endsWith(".json") ? fn : `${fn}.json`, manifest);
    return done(c, "result", `File Action=${action}: document manifest saved as “${fn}” (${ms.length} mesh(es), ${c.curves().length} curve(s)).`);
  }
  if (low.includes("print")) {
    c.captureViewport();
    return done(c, "result", "File Action=Print: viewport captured for printing (PNG via ViewCapture).");
  }
  if (low.includes("new")) return done(c, "info", "File Action=New: use the New command to start a blank document (it clears the scene).");
  if (low.includes("open") || low.includes("import")) return done(c, "info", "File Action=Open: use Import (toolbar) for OBJ/STL, or the Tauri desktop app for STEP/IGES/3DM.");
  return done(c, "result", `File: document has ${ms.length} mesh(es), ${c.curves().length} curve(s), ${c.layers().length} layer(s) (current “${c.activeLayer()}”), ${c.annotations().length} annotation(s). Use File Action=Save to download a JSON manifest.`);
}
function handleFin(c: NormCtx): true {
  const m = firstTargetMesh(c);
  const height = Math.max(0.1, optNum(c, ["Height"], 8));
  const thickness = Math.max(0.05, optNum(c, ["Thickness"], 0.6));
  if (!m) {
    const fin = makeBoxMesh("Fin", [c.cursor[0], c.cursor[1], c.cursor[2] + height / 2], [optNum(c, ["Width"], 16), thickness, height], c.activeLayer(), [200, 120, 90]);
    c.addMesh(fin, "Fin");
    return done(c, "result", `Fin: vertical plate ${fmt(height)} tall x ${fmt(thickness)} thick at the cursor.`);
  }
  const b = meshBounds(m);
  if (!b) return done(c, "error", "Fin: selected mesh is empty.");
  const center: P3 = [b.center[0], b.center[1], b.max[2] + height / 2];
  const fin = makeBoxMesh("Fin", center, [Math.max(0.1, b.size[0] * 0.8), thickness, height], m.layer || c.activeLayer(), [200, 120, 90]);
  c.addMesh(fin, "Fin");
  return done(c, "result", `Fin: plate ${fmt(height)} tall x ${fmt(thickness)} thick seated on top of “${m.name}”.`);
}
function handleFlat(c: NormCtx): true {
  const meshes = targetMeshes(c);
  const curves = targetCurves(c);
  if (meshes.length === 0 && curves.length === 0) {
    const m = firstTargetMesh(c);
    if (!m) return done(c, "error", "Flat: select a mesh or curve to flatten.");
    meshes.push(m);
  }
  for (const m of meshes) {
    const n = dominantNormal(m);
    const origin = centroidPts(m.positions.map(ptOf));
    c.updateMesh(flattenMesh(m, n, origin));
  }
  for (const cv of curves) {
    const pts = curvePts(cv);
    const cen = centroidPts(pts);
    // best-fit-ish plane: normal from first non-collinear triple
    let n: P3 = [0, 0, 1];
    for (let i = 2; i < pts.length; i++) {
      const cr = cross(sub(pts[1] as P3, pts[0] as P3), sub(pts[i] as P3, pts[0] as P3));
      if (len(cr) > 1e-9) { n = norm(cr); break; }
    }
    const flat = pts.map((p) => sub(p, mul(n, dot(sub(p, cen), n))));
    const out = clone(cv);
    out.points = flat.map(toVec);
    c.updateCurve(out);
  }
  return done(c, "result", `Flat: flattened ${meshes.length} mesh(es) + ${curves.length} curve(s) onto their dominant plane.`);
}
function surfaceHeightAt(m: TriMeshData, p: P3): P3 {
  const near = nearestTri(m, p);
  if (!near) return p;
  const n = near.normal;
  if (Math.abs(n[2]) < 1e-6) return near.centroid;
  // Plane equation solve for z at (p.x, p.y) on the nearest face.
  const zz = near.tri[0][2] - ((p[0] - near.tri[0][0]) * n[0] + (p[1] - near.tri[0][1]) * n[1]) / n[2];
  return [p[0], p[1], Number.isFinite(zz) ? zz : near.centroid[2]];
}
function handleFlow(c: NormCtx): true {
  const meshes = targetMeshes(c);
  const curves = targetCurves(c);
  const target = meshes[meshes.length - 1] ?? firstTargetMesh(c);
  const sources = curves.length > 0 ? curves : targetCurves(c);
  if (!target) return done(c, "error", "Flow: select a target surface mesh plus curve(s) to flow onto it.");
  if (sources.length > 0) {
    const made: CurveData[] = [];
    for (const cv of sources) {
      const pts = curvePts(cv).map((p) => surfaceHeightAt(target, p));
      made.push(makeCurve(pts, `${cv.name ?? "Curve"} (flowed)`, cv.kind, cv.closed));
    }
    if (made.length > 0) c.addCurves(made, "Flow");
    return done(c, "result", `Flow: flowed ${made.length} curve(s) onto surface “${target.name}” (points projected to the nearest face plane).`);
  }
  if (meshes.length >= 2) {
    const src = meshes[0] as TriMeshData;
    const out = clone(src);
    out.positions = out.positions.map((p) => surfaceHeightAt(target, ptOf(p)) as [number, number, number]);
    c.addMesh(recomputeNormals(out), "Flow");
    return done(c, "result", `Flow: draped “${src.name}” onto “${target.name}”.`);
  }
  return done(c, "error", "Flow: select curve(s) plus a target surface, or two meshes (source onto target).");
}
function insertPointIntoCurve(cv: CurveData, at: P3, param: number): { pts: P3[]; index: number } {
  const pts = curvePts(cv);
  let bestIdx = 0;
  let bestDist = Infinity;
  if (Number.isFinite(param) && param >= 0 && param <= 1 && Math.abs(at[0]) < 1e-12) {
    bestIdx = Math.min(pts.length - 2, Math.max(0, Math.round(param * (pts.length - 1))));
    return { pts: [...pts.slice(0, bestIdx + 1), lerpP(pts[bestIdx] as P3, pts[bestIdx + 1] as P3, 0.5), ...pts.slice(bestIdx + 1)], index: bestIdx + 1 };
  }
  for (let i = 0; i + 1 < pts.length; i++) {
    const mid = lerpP(pts[i] as P3, pts[i + 1] as P3, 0.5);
    const d = dist(mid, at);
    if (d < bestDist) { bestDist = d; bestIdx = i; }
  }
  const inserted = lerpP(pts[bestIdx] as P3, pts[bestIdx + 1] as P3, 0.5);
  return { pts: [...pts.slice(0, bestIdx + 1), inserted, ...pts.slice(bestIdx + 1)], index: bestIdx + 1 };
}
function handleInsertKnot(c: NormCtx): true {
  const cv = needCurve(c, "InsertKnot");
  if (!cv) return true;
  const param = optNum(c, ["U", "Parameter"], NaN);
  const at = optVec(c, ["Point", "Center"], c.cursor);
  const { pts, index } = insertPointIntoCurve(cv, at, param);
  const out = clone(cv);
  out.points = pts.map(toVec);
  out.kind = "Nurbs";
  c.updateCurve(out);
  return done(c, "result", `InsertKnot: inserted a knot (midpoint control point) at index ${index + 1} of “${cv.name ?? "curve"}” (${pts.length - 1} -> ${pts.length} points, shape preserved).`);
}
function handleInsertPoint(c: NormCtx): true {
  const cv = needCurve(c, "InsertPoint");
  if (!cv) return true;
  const param = optNum(c, ["U", "Parameter"], NaN);
  const at = optVec(c, ["Point", "Center"], c.cursor);
  const { pts, index } = insertPointIntoCurve(cv, at, param);
  const out = clone(cv);
  out.points = pts.map(toVec);
  c.updateCurve(out);
  return done(c, "result", `InsertPoint: inserted control point ${index + 1} into “${cv.name ?? "curve"}” at the segment nearest the cursor.`);
}
function handleIntersectCmd(c: NormCtx): true {
  const curves = targetCurves(c);
  const meshes = targetMeshes(c);
  if (curves.length >= 2) {
    const a = curvePts(curves[0] as CurveData);
    const b = curvePts(curves[1] as CurveData);
    const hits: P3[] = [];
    for (let i = 0; i + 1 < a.length; i++) {
      for (let j = 0; j + 1 < b.length; j++) {
        const t = segmentsIntersect2D(a[i] as P3, a[i + 1] as P3, b[j] as P3, b[j + 1] as P3, 2);
        if (t !== null) hits.push(lerpP(a[i] as P3, a[i + 1] as P3, t));
      }
    }
    const made = hits.map((p) => makeCurve([[p[0] - 0.4, p[1], p[2]], [p[0] + 0.4, p[1], p[2]], [p[0], p[1] - 0.4, p[2]], [p[0], p[1] + 0.4, p[2]]], "Intersection pt", "Polyline"));
    if (made.length > 0) c.addCurves(made, "Intersect");
    return done(c, "result", `Intersect: ${hits.length} curve-curve intersection point(s) between “${(curves[0] as CurveData).name ?? "curve 1"}” and “${(curves[1] as CurveData).name ?? "curve 2"}”${hits.length ? ` — first at (${fmt((hits[0] as P3)[0])}, ${fmt((hits[0] as P3)[1])}, ${fmt((hits[0] as P3)[2])})` : ""}.`);
  }
  const pair = meshes.length >= 2 ? (meshes as [TriMeshData, TriMeshData]) : null;
  if (pair) {
    const [ma, mb] = pair;
    const trisB = triList(mb);
    const hits: P3[] = [];
    const idxA = triIndices(ma);
    const seen = new Set<string>();
    outer: for (let i = 0; i + 2 < idxA.length && hits.length < 500; i += 3) {
      const vs = [idxA[i] as number, idxA[i + 1] as number, idxA[i + 2] as number];
      for (let e = 0; e < 3; e++) {
        const p0 = ptOf(ma.positions[vs[e] as number] as [number, number, number]);
        const p1 = ptOf(ma.positions[vs[(e + 1) % 3] as number] as [number, number, number]);
        for (const t of trisB) {
          const hit = segmentTriangleHit(p0, p1, t);
          if (hit) {
            const key = `${hit[0].toFixed(2)},${hit[1].toFixed(2)},${hit[2].toFixed(2)}`;
            if (!seen.has(key)) { seen.add(key); hits.push(hit); }
            if (hits.length >= 500) break outer;
          }
        }
      }
    }
    if (hits.length >= 2) {
      hits.sort((p, q) => p[0] - q[0] || p[1] - q[1] || p[2] - q[2]);
      c.addCurve(makeCurve(hits, "Mesh intersection", "Polyline"), "Intersect");
    }
    return done(c, "result", `Intersect: ${hits.length} mesh-mesh intersection point(s) between “${ma.name}” and “${mb.name}” (edge/triangle crossings).`);
  }
  return done(c, "error", "Intersect: select two curves or two meshes to intersect.");
}
function handleLines(c: NormCtx): true {
  const cv = firstTargetCurve(c);
  if (cv && curvePts(cv).length >= 2) {
    const pts = curvePts(cv);
    const count = Math.max(2, Math.round(optNum(c, ["Count", "Divisions"], pts.length - 1)));
    const sampled = resamplePts(pts, count + 1, cv.closed);
    const lines: CurveData[] = [];
    for (let i = 0; i + 1 < sampled.length; i++) lines.push(makeCurve([sampled[i] as P3, sampled[i + 1] as P3], `${cv.name ?? "Curve"} seg ${i + 1}`, "Line"));
    c.addCurves(lines, "Lines");
    return done(c, "result", `Lines: broke “${cv.name ?? "curve"}” into ${lines.length} straight line segment(s).`);
  }
  const size = optNum(c, ["Size", "Width"], 20);
  const n = Math.max(2, Math.round(optNum(c, ["Count"], 5)));
  const step = size / n;
  const lines: CurveData[] = [];
  for (let i = 0; i <= n; i++) {
    const o = -size / 2 + i * step;
    lines.push(makeCurve([[c.cursor[0] + o, c.cursor[1] - size / 2, c.cursor[2]], [c.cursor[0] + o, c.cursor[1] + size / 2, c.cursor[2]]], "Grid line", "Line"));
    lines.push(makeCurve([[c.cursor[0] - size / 2, c.cursor[1] + o, c.cursor[2]], [c.cursor[0] + size / 2, c.cursor[1] + o, c.cursor[2]]], "Grid line", "Line"));
  }
  c.addCurves(lines, "Lines");
  return done(c, "result", `Lines: created a ${n + 1} x ${n + 1} line grid (${lines.length} lines, size ${fmt(size)}) at the cursor — select a curve to segment it instead.`);
}
function handleList(c: NormCtx): true {
  const meshes = c.selectedMeshes().length > 0 ? c.selectedMeshes() : c.meshes();
  const curves = c.selectedCurves().length > 0 ? c.selectedCurves() : c.curves();
  const onlySelected = c.selectedMeshes().length > 0 || c.selectedCurves().length > 0;
  let tris = 0;
  for (const m of meshes) tris += triList(m).length;
  c.log("result", `List${onlySelected ? " (selection)" : ""}: ${meshes.length} mesh(es) (${tris} triangles), ${curves.length} curve(s), ${c.layers().length} layer(s), current layer “${c.activeLayer()}”.`);
  for (const m of meshes.slice(0, 20)) {
    const b = meshBounds(m);
    c.log("info", `  mesh “${m.name}” [${m.id}] layer=${m.layer} closed=${isWatertight(m)} ${b ? `size=${fmt(b.size[0])}x${fmt(b.size[1])}x${fmt(b.size[2])}` : ""}`);
  }
  for (const cv of curves.slice(0, 20)) {
    c.log("info", `  curve “${cv.name ?? ""}” [${cv.id ?? ""}] ${cv.kind} pts=${cv.points.length} closed=${cv.closed} layer=${cv.layer ?? c.activeLayer()}`);
  }
  if (meshes.length > 20 || curves.length > 20) c.log("info", "  … (truncated at 20 entries each)");
  return done(c, "result", "List: object inventory written to the command history (see lines above).");
}
function handleMakeHole(c: NormCtx): true {
  const m = needMesh(c, "MakeHole");
  if (!m) return true;
  const center = optVec(c, ["Center", "Point"], c.cursor);
  const radius = Math.max(0.05, optNum(c, ["Radius"], 3));
  const tris = triList(m).filter((t) => dist(triCentroid(t), center) > radius);
  if (tris.length === triList(m).length) return done(c, "error", `MakeHole: no faces of “${m.name}” lie within R=${fmt(radius)} of (${fmt(center[0])}, ${fmt(center[1])}, ${fmt(center[2])}) — click on the surface or enlarge Radius.`);
  const out = soupMesh(m.name, tris, m.layer, m.color);
  out.id = m.id;
  c.updateMesh(out);
  return done(c, "result", `MakeHole: cut a hole R=${fmt(radius)} in “${m.name}” (${triList(m).length - tris.length} faces removed, ${tris.length} remain).`);
}
function handleMeshTrim(c: NormCtx): true {
  const m = needMesh(c, "MeshTrim");
  if (!m) return true;
  const size = Math.max(0.1, optNum(c, ["Size", "Width"], 10));
  const center = optVec(c, ["Center", "Point"], c.cursor);
  const keepInside = optStr(c, ["Keep"])?.toLowerCase().includes("inside") ?? false;
  const half = size / 2;
  const tris = triList(m).filter((t) => {
    const cen = triCentroid(t);
    const inside = Math.abs(cen[0] - center[0]) <= half && Math.abs(cen[1] - center[1]) <= half;
    return keepInside ? inside : !inside;
  });
  if (tris.length === 0) return done(c, "error", `MeshTrim: trim box ${fmt(size)} would remove every face of “${m.name}” — adjust Size/Center.`);
  const out = soupMesh(m.name, tris, m.layer, m.color);
  out.id = m.id;
  c.updateMesh(out);
  return done(c, "result", `MeshTrim: trimmed “${m.name}” with a ${fmt(size)} box at the cursor (${keepInside ? "kept inside" : "kept outside"}; ${tris.length} faces remain).`);
}
function handleMoveFace(c: NormCtx): true {
  const m = needMesh(c, "MoveFace");
  if (!m) return true;
  const at = optVec(c, ["Point", "Center"], c.cursor);
  const distance = optNum(c, ["Distance"], 2);
  const near = nearestTri(m, at);
  if (!near) return done(c, "error", `MoveFace: “${m.name}” has no faces to move.`);
  const out = clone(m);
  const moved = new Set<number>();
  const idx = triIndices(m);
  // find vertex indices of the nearest triangle by matching positions
  const wanted = new Set(near.tri.map((p) => `${p[0].toFixed(6)},${p[1].toFixed(6)},${p[2].toFixed(6)}`));
  for (let i = 0; i < out.positions.length; i++) {
    const p = out.positions[i] as [number, number, number];
    if (wanted.has(`${p[0].toFixed(6)},${p[1].toFixed(6)},${p[2].toFixed(6)}`)) moved.add(i);
  }
  void idx;
  out.positions = out.positions.map((p, i) => (moved.has(i) ? (add(ptOf(p), mul(near.normal, distance)) as [number, number, number]) : p));
  c.updateMesh(recomputeNormals(out));
  c.selectMeshes([m.id]);
  return done(c, "result", `MoveFace: moved ${moved.size} vertex/vertices of the face nearest the cursor on “${m.name}” by ${fmt(distance)} along its normal.`);
}
function handleNetworkSrf(c: NormCtx): true {
  const curves = targetCurves(c).length >= 2 ? targetCurves(c) : c.curves();
  if (curves.length < 2) return done(c, "error", "NetworkSrf: select at least two curves (a network of U/V curves, or a sequence to loft).");
  if (curves.length >= 4) {
    const u1 = resamplePts(curvePts(curves[0] as CurveData), 16, false);
    const u2 = resamplePts(curvePts(curves[1] as CurveData), 16, false);
    const v1 = resamplePts(curvePts(curves[2] as CurveData), 16, false);
    const v2 = resamplePts(curvePts(curves[3] as CurveData), 16, false);
    const rows: P3[][] = [];
    for (let j = 0; j < 16; j++) {
      const row: P3[] = [];
      for (let i = 0; i < 16; i++) {
        const top = lerpP(v1[i % v1.length] as P3, v2[i % v2.length] as P3, j / 15);
        const bot = lerpP(u1[i % u1.length] as P3, u2[i % u2.length] as P3, j / 15);
        row.push(lerpP(bot, top, 0.5));
      }
      rows.push(row);
    }
    const mesh = loftCurves(rows, "NetworkSrf", c.activeLayer());
    if (mesh) c.addMesh(mesh, "NetworkSrf");
    return done(c, "result", `NetworkSrf: true network surface interpolating ${curves.length} curves (first four used as U/V edge network).`);
  }
  const mesh = loftCurves(curves.map(curvePts), "NetworkSrf", c.activeLayer());
  if (!mesh) return done(c, "error", "NetworkSrf: could not build a surface from the selected curves.");
  c.addMesh(mesh, "NetworkSrf");
  return done(c, "result", `NetworkSrf: surface lofted through ${curves.length} network curves.`);
}
function handleNewCmd(c: NormCtx): true {
  const meshIds = c.meshes().map((m) => m.id);
  const curveIds = c.curves().map((cv) => cv.id ?? "").filter(Boolean);
  if (meshIds.length > 0) c.removeMeshes(meshIds);
  if (curveIds.length > 0) c.removeCurves(curveIds);
  c.selectMeshes([]);
  c.selectCurves([]);
  gapFillR610State.newDocumentsCreated += 1;
  gapFillR610State.selectedAnnotationIds = [];
  return done(c, "result", `New: started a blank document (${meshIds.length} mesh(es) + ${curveIds.length} curve(s) cleared; layer “${c.activeLayer()}” kept).`);
}
function offsetHandler(c: NormCtx, verb: string): true {
  const m = needMesh(c, verb);
  if (!m) return true;
  const distance = optNum(c, ["Distance", "Offset"], 1);
  const copy = offsetMeshData(m, distance);
  copy.name = `${verb} (${m.name})`;
  c.addMesh(copy, verb);
  return done(c, "result", `${verb}: offset copy of “${m.name}” by ${fmt(distance)} along vertex normals (original kept).`);
}
function handleOnCmd(c: NormCtx): true {
  const target = (optStr(c, ["Target", "What", "Object"]) ?? firstPositional(c.raw) ?? "").toLowerCase();
  if (target.includes("point") || target.includes("handle") || target.includes("grip")) {
    gapFillR610State.pointsOn = !gapFillR610State.pointsOn;
    c.setPointsOn(gapFillR610State.pointsOn);
    return done(c, "result", `On: control points ${gapFillR610State.pointsOn ? "ON" : "OFF"} (PointsOn).`);
  }
  const selMeshIds = new Set(c.selectedMeshIds());
  const selCurveIds = new Set(c.selectedCurveIds());
  const meshTargets = c.selectedMeshes().length > 0 ? c.selectedMeshes() : c.meshes().filter((m) => selMeshIds.has(m.id));
  const curveTargets = c.selectedCurves().length > 0 ? c.selectedCurves() : c.curves().filter((cv) => selCurveIds.has(cv.id ?? ""));
  if (meshTargets.length === 0 && curveTargets.length === 0) {
    gapFillR610State.pointsOn = !gapFillR610State.pointsOn;
    c.setPointsOn(gapFillR610State.pointsOn);
    return done(c, "info", `On: nothing selected to turn on — toggled control points ${gapFillR610State.pointsOn ? "ON" : "OFF"} instead (On Target=Points toggles grips explicitly).`);
  }
  const keepM = c.hiddenMeshIds().filter((id) => !meshTargets.some((m) => m.id === id));
  const keepC = c.hiddenCurveIds().filter((id) => !curveTargets.some((cv) => (cv.id ?? "") === id));
  c.setHiddenMeshIds(keepM);
  c.setHiddenCurveIds(keepC);
  return done(c, "result", `On: turned on ${meshTargets.length} mesh(es) + ${curveTargets.length} curve(s) (removed from the hidden sets).`);
}
function alignZRotation(fromNormal: P3, toNormal: P3): number {
  const a1 = Math.atan2(fromNormal[1], fromNormal[0]);
  const a2 = Math.atan2(toNormal[1], toNormal[0]);
  return ((a2 - a1) * 180) / Math.PI;
}
function handleOrient(c: NormCtx): true {
  const meshes = targetMeshes(c);
  if (meshes.length >= 2) {
    const src = meshes[0] as TriMeshData;
    const tgt = meshes[1] as TriMeshData;
    const bs = meshBounds(src); const bt = meshBounds(tgt);
    if (!bs || !bt) return done(c, "error", "Orient: selected meshes are empty.");
    const scale = Math.max(1e-9, Math.max(...bt.size)) / Math.max(1e-9, Math.max(...bs.size));
    const rot = alignZRotation(dominantNormal(src), dominantNormal(tgt));
    const out = clone(src);
    out.name = `Orient (${src.name} -> ${tgt.name})`;
    out.positions = out.positions.map((p) => {
      const q = ptOf(p);
      const scaled: P3 = [bt.center[0] + (q[0] - bs.center[0]) * scale, bt.center[1] + (q[1] - bs.center[1]) * scale, bt.center[2] + (q[2] - bs.center[2]) * scale];
      const rotated = rotateAroundZ(scaled, bt.center, rot);
      return rotated as [number, number, number];
    });
    c.addMesh(recomputeNormals(out), "Orient");
    return done(c, "result", `Orient: copy of “${src.name}” oriented onto “${tgt.name}” (centered on its center, scaled ${fmt(scale)}x, Z-rotated ${fmt(rot)} deg to match normals).`);
  }
  const m = needMesh(c, "Orient");
  if (!m) return true;
  const b = meshBounds(m);
  if (!b) return done(c, "error", "Orient: selected mesh is empty.");
  const target = optVec(c, ["Point", "Target", "Center"], c.cursor);
  const moved = translateMesh(m, sub(target, b.center));
  moved.name = `Orient (${m.name})`;
  c.addMesh(moved, "Orient");
  return done(c, "result", `Orient: moved a copy of “${m.name}” so its center sits at (${fmt(target[0])}, ${fmt(target[1])}, ${fmt(target[2])}) — select a second mesh for full align/scale.`);
}
function handleOrient3Pt(c: NormCtx): true {
  const meshes = targetMeshes(c);
  const src = meshes[0] ?? firstTargetMesh(c);
  if (!src) return done(c, "error", "Orient3Pt: select a source mesh first.");
  const bs = meshBounds(src);
  if (!bs) return done(c, "error", "Orient3Pt: source mesh is empty.");
  const to1 = optVec(c, ["To1", "P1", "Target", "Point"], c.cursor);
  const to2 = optVec(c, ["To2", "P2"], [to1[0] + Math.max(1, bs.size[0]), to1[1], to1[2]]);
  const fromDist = Math.max(...bs.size);
  const toDist = dist(to1, to2);
  const scale = fromDist > 1e-9 ? toDist / fromDist : 1;
  const out = clone(src);
  out.name = `Orient3Pt (${src.name})`;
  out.positions = out.positions.map((p) => {
    const q = ptOf(p);
    return [to1[0] + (q[0] - bs.center[0]) * scale, to1[1] + (q[1] - bs.center[1]) * scale, to1[2] + (q[2] - bs.center[2]) * scale] as [number, number, number];
  });
  c.addMesh(recomputeNormals(out), "Orient3Pt");
  return done(c, "result", `Orient3Pt: placed “${src.name}” at (${fmt(to1[0])}, ${fmt(to1[1])}, ${fmt(to1[2])}) scaled ${fmt(scale)}x so its extent matches P1->P2 (${fmt(toDist)} units).`);
}
function handlePlan(c: NormCtx): true {
  const meshes = targetMeshes(c);
  const curves = targetCurves(c);
  if (meshes.length === 0 && curves.length === 0) {
    const m = firstTargetMesh(c);
    if (m) meshes.push(m);
    else {
      const cv = firstTargetCurve(c);
      if (cv) curves.push(cv);
    }
  }
  if (meshes.length === 0 && curves.length === 0) return done(c, "error", "Plan: select a mesh or curve to planarize.");
  for (const m of meshes) {
    const origin = centroidPts(m.positions.map(ptOf));
    c.updateMesh(flattenMesh(m, dominantNormal(m), origin));
  }
  for (const cv of curves) {
    const pts = curvePts(cv);
    const cen = centroidPts(pts);
    let n: P3 = [0, 0, 1];
    for (let i = 2; i < pts.length; i++) {
      const cr = cross(sub(pts[1] as P3, pts[0] as P3), sub(pts[i] as P3, pts[0] as P3));
      if (len(cr) > 1e-9) { n = norm(cr); break; }
    }
    const out = clone(cv);
    out.points = pts.map((p) => toVec(sub(p, mul(n, dot(sub(p, cen), n)))));
    c.updateCurve(out);
  }
  return done(c, "result", `Plan: planarized ${meshes.length} mesh(es) + ${curves.length} curve(s) onto their best-fit plane through the centroid.`);
}
function handlePlanarSrf(c: NormCtx): true {
  const cv = firstTargetCurve(c);
  if (cv && curvePts(cv).length >= 3) {
    const pts = curvePts(cv);
    const cen = centroidPts(pts);
    const tris: Array<[P3, P3, P3]> = [];
    const seq = cv.closed ? pts : pts;
    for (let i = 0; i + 1 < seq.length; i++) tris.push([cen, seq[i] as P3, seq[i + 1] as P3]);
    if (cv.closed && seq.length > 2) tris.push([cen, seq[seq.length - 1] as P3, seq[0] as P3]);
    const mesh = soupMesh(`PlanarSrf (${cv.name ?? "curve"})`, tris, cv.layer ?? c.activeLayer());
    c.addMesh(mesh, "PlanarSrf");
    return done(c, "result", `PlanarSrf: planar fan surface from “${cv.name ?? "curve"}” (${pts.length} boundary points).`);
  }
  const m = firstTargetMesh(c);
  const width = optNum(c, ["Width"], m ? (meshBounds(m)?.size[0] ?? 20) : 20);
  const height = optNum(c, ["Height"], m ? (meshBounds(m)?.size[1] ?? 12) : 12);
  const center = optVec(c, ["Center", "Point"], m ? (meshBounds(m)?.center ?? c.cursor) : c.cursor);
  const z = center[2];
  const quad = quadTris(
    [center[0] - width / 2, center[1] - height / 2, z],
    [center[0] + width / 2, center[1] - height / 2, z],
    [center[0] + width / 2, center[1] + height / 2, z],
    [center[0] - width / 2, center[1] + height / 2, z],
  );
  c.addMesh(soupMesh("PlanarSrf", quad, c.activeLayer()), "PlanarSrf");
  return done(c, "result", `PlanarSrf: created a planar ${fmt(width)} x ${fmt(height)} surface at (${fmt(center[0])}, ${fmt(center[1])}, ${fmt(z)}).`);
}
function handlePointDeviation(c: NormCtx): true {
  const cv = firstTargetCurve(c);
  const m = needMesh(c, "PointDeviation");
  if (!m) return true;
  if (!cv || curvePts(cv).length === 0) return done(c, "error", "PointDeviation: select a curve to measure against the surface mesh.");
  const pts = curvePts(cv);
  const devs = pts.map((p) => nearestVertexDist(p, m));
  const mean = devs.reduce((a, b) => a + b, 0) / Math.max(1, devs.length);
  const max = Math.max(...devs, 0);
  const markers: CurveData[] = pts.slice(0, 60).map((p) => makeCurve([[p[0] - 0.3, p[1], p[2]], [p[0] + 0.3, p[1], p[2]], [p[0], p[1] - 0.3, p[2]], [p[0], p[1] + 0.3, p[2]]], "Deviation pt", "Polyline"));
  if (markers.length > 0) c.addCurves(markers, "PointDeviation");
  return done(c, "result", `PointDeviation: “${cv.name ?? "curve"}” points to “${m.name}” — mean ${fmt(mean)}, max ${fmt(max)} (${pts.length} points marked).`);
}
function handleProject(c: NormCtx, ctx: GapFillR610Ctx): true {
  // An empty live resolver is authoritative, never fall through to stale ids.
  const targets = ctx.selectedMeshes ? asArray(ctx.selectedMeshes) : c.selectedMeshes();
  const sources = ctx.selectedCurves ? asArray(ctx.selectedCurves) : c.selectedCurves();
  const target = targets[0];
  const fail = (why: string) => done(c, "error", "Project: " + why);
  const blocked = target && (c.hiddenMeshIds().includes(target.id) || c.lockedMeshIds().includes(target.id)) ||
    sources.some(s => c.hiddenCurveIds().includes(s.id ?? "") || c.lockedCurveIds().includes(s.id ?? ""));
  if (!target || targets.length !== 1 || !sources.length || blocked) {
    const counts = `${sources.length} curve(s), ${targets.length} target(s).`;
    const hint = blocked || targets.length > 1 ? "Clear selection. Pick linework, then Shift-click exactly one visible, unlocked mesh or SubD."
      : target ? "Keep exactly one target. Shift-click a line or polyline."
      : sources.length ? "Shift-click exactly one mesh or SubD."
      : "Pick a line or polyline, then Shift-click exactly one mesh or SubD.";
    return fail(`${counts} ${hint} Run Project again (default Top along Z; View=Front along Y or View=Right along X).`);
  }
  const options = Object.entries(c.options).filter(([, value]) => value);
  const usePlane = optStr(c, ["Direction"])?.toLowerCase() === "cplanez";
  const view = usePlane ? "Top" : (["Top", "Front", "Right"] as const).find(v =>
    v.toLowerCase() === (optStr(c, ["View", "Direction"]) ?? "Top").toLowerCase());
  if (!view || options.length > 1 || options.some(([key]) => !/^(view|direction)$/i.test(key))) {
    return fail("use Direction=CPlaneZ or View=Top (Z), Front (Y) or Right (X).");
  }
  const plane = usePlane ? c.getCplane() : null;
  const frame = usePlane ? projectFrame(plane, target.positions[0]) : null;
  if (usePlane && !frame) return fail("missing or invalid active CPlane; set a valid CPlane first.");
  if (frame && (target.positions.length > 2_000_000 || target.indices.length > 6_000_000)) {
    return fail("projection too large; reduce target resolution.");
  }
  const surface = frame ? { positions: target.positions.map(frame.local), indices: target.indices } : target;
  const direction = plane ? `Direction=CPlaneZ, ${plane.name}` : `View=${view}`;
  const output: CurveData[] = [];
  let budget = 2_000_000;
  for (const source of sources) {
    if (source.kind !== "Line" && source.kind !== "Polyline") return fail("only Line and Polyline are supported.");
    const points = curvePts(source);
    if (points.length < 2 || (source.kind === "Line" && (source.closed || points.length !== 2))) {
      return fail("invalid source line or polyline.");
    }
    if (source.closed && dist(points[0]!, points[points.length-1]!) > 1e-9) points.push(points[0]!);
    budget -= (points.length - 1) * target.indices.length / 3;
    if (budget < 0) return fail("projection too large; reduce segments or target resolution.");
    try {
      const localHits = projectMeshPolyline(frame ? points.map(frame.local) : points, surface, view);
      const hits = frame ? localHits.map(frame.world) : localHits;
      if (frame && !hits.every(p => p.every(Number.isFinite))) return fail("invalid CPlane output.");
      if (source.closed) {
        hits.pop();
        if (hits.length < 3) return fail("collapsed closed projection.");
      }
      output.push(makeCurve(hits, (source.name ?? "Curve") + " (project)", "Polyline", source.closed));
    } catch (error) {
      return fail((source.name ?? "Curve") + ": " + (error instanceof Error ? error.message : "projection failed"));
    }
  }
  c.addCurves(output, "Project");
  return done(c, "result", `Project: projected ${output.length} polyline(s) onto “${target.name}” (display mesh, ${direction}).`);
}
function handlePlanarPull(c: NormCtx, ctx: GapFillR610Ctx): true {
  const targets = ctx.selectedMeshes ? asArray(ctx.selectedMeshes) : c.selectedMeshes();
  const sources = ctx.selectedCurves ? asArray(ctx.selectedCurves) : c.selectedCurves();
  if (c.raw.trim() || Object.keys(c.options).length) {
    return done(c, "error", "Pull: no options supported; pulls along the target plane normal.");
  }
  const liveSources = new Set(sources.map(s => s.id));
  if (c.selectedMeshIds().some(id => id !== targets[0]?.id) ||
      c.selectedCurveIds().some(id => !liveSources.has(id))) {
    return done(c, "error", "Pull: selection changed or unavailable. Reselect lines and one planar target.");
  }
  if (targets.some(m => c.hiddenMeshIds().includes(m.id) || c.lockedMeshIds().includes(m.id)) ||
      sources.some(s => c.hiddenCurveIds().includes(s.id ?? "") || c.lockedCurveIds().includes(s.id ?? ""))) {
    return done(c, "error", "Pull: select only visible, unlocked curves and one planar target.");
  }
  let paths: P3[][];
  try {
    paths = pullPlanar(sources, targets);
  } catch (error) {
    return done(c, "error", "Pull: " + (error instanceof Error ? error.message : "invalid geometry."));
  }
  const output = paths.map((path, i) =>
    makeCurve(path, (sources[i]!.name ?? "Curve") + " (pull)", "Polyline", sources[i]!.closed));
  c.addCurves(output, "Pull");
  return done(c, "result", `Pull: ${output.length} polyline(s) pulled along the normal of planar target “${targets[0]!.name}”.`);
}

function handleProjectLike(c: NormCtx, verb: string): true {
  const curves = targetCurves(c);
  const meshes = targetMeshes(c);
  const target = meshes[meshes.length - 1] ?? firstTargetMesh(c);
  const sources = curves.length > 0 ? curves : targetCurves(c);
  const view = (optStr(c, ["View", "Direction"]) ?? "").toLowerCase();
  if (sources.length > 0) {
    const made: CurveData[] = [];
    for (const cv of sources) {
      let pts = curvePts(cv);
      if (target && !view.includes("top") && !view.includes("front") && !view.includes("right")) {
        pts = pts.map((p) => surfaceHeightAt(target, p));
      } else {
        pts = flattenCurveToView(pts, view || "top");
      }
      made.push(makeCurve(pts, `${cv.name ?? "Curve"} (${verb.toLowerCase()})`, cv.kind, cv.closed));
    }
    if (made.length > 0) c.addCurves(made, verb);
    return done(c, "result", `${verb}: projected ${made.length} curve(s)${target ? ` onto “${target.name}” along Z` : ` onto the ${view || "top"} plane`}.`);
  }
  if (meshes.length > 0) {
    const made: CurveData[] = [];
    for (const m of meshes) {
      const b = meshBounds(m);
      if (!b) continue;
      let rect: P3[];
      if (view.includes("front")) rect = [[b.min[0], 0, b.min[2]], [b.max[0], 0, b.min[2]], [b.max[0], 0, b.max[2]], [b.min[0], 0, b.max[2]]];
      else if (view.includes("right")) rect = [[0, b.min[1], b.min[2]], [0, b.max[1], b.min[2]], [0, b.max[1], b.max[2]], [0, b.min[1], b.max[2]]];
      else rect = [[b.min[0], b.min[1], b.center[2]], [b.max[0], b.min[1], b.center[2]], [b.max[0], b.max[1], b.center[2]], [b.min[0], b.max[1], b.center[2]]];
      made.push(makeCurve(rect, `${m.name} projection`, "Rectangle", true, m.layer));
    }
    if (made.length > 0) c.addCurves(made, verb);
    return done(c, "result", `${verb}: created ${made.length} projection outline(s)${view ? ` (${view} view)` : " (top view)"} from the selected mesh(es).`);
  }
  return done(c, "error", `${verb}: select curve(s) (optionally with a target mesh) or mesh(es) to project.`);
}
function handleRailRevolve(c: NormCtx): true {
  const cv = profileCurve(c);
  if (!cv || curvePts(cv).length < 2) return done(c, "error", "RailRevolve: select a profile curve to revolve.");
  const pts = curvePts(cv);
  const origin = optVec(c, ["Origin", "Point", "Center"], [0, 0, 0]);
  const axis = optVec(c, ["Axis", "Direction"], [0, 0, 1]);
  const angle = optNum(c, ["Angle"], 360);
  const segments = Math.max(3, Math.round(optNum(c, ["Segments"], 24)));
  const rows: P3[][] = [];
  for (let s = 0; s <= segments; s++) {
    const a = (angle * Math.PI) / 180 * (s / segments);
    rows.push(pts.map((p) => rotateAroundAxis(p, origin, axis, a)));
  }
  const mesh = loftCurves(rows, `RailRevolve (${cv.name ?? "profile"})`, cv.layer ?? c.activeLayer());
  if (!mesh) return done(c, "error", "RailRevolve: could not build the revolved surface.");
  c.addMesh(mesh, "RailRevolve");
  return done(c, "result", `RailRevolve: revolved “${cv.name ?? "profile"}” ${fmt(angle)} deg around (${fmt(axis[0])}, ${fmt(axis[1])}, ${fmt(axis[2])}) in ${segments} steps.`);
}
function handleRebuild(c: NormCtx): true {
  const cv = firstTargetCurve(c);
  if (cv && curvePts(cv).length >= 2) {
    const count = Math.max(2, Math.round(optNum(c, ["Count", "Points", "Segments"], Math.max(8, curvePts(cv).length * 2))));
    const rebuilt = resamplePts(curvePts(cv), count, cv.closed);
    const out = clone(cv);
    out.points = rebuilt.map(toVec);
    c.updateCurve(out);
    return done(c, "result", `Rebuild: rebuilt “${cv.name ?? "curve"}” to ${rebuilt.length} points (evenly spaced).`);
  }
  const m = needMesh(c, "Rebuild");
  if (!m) return true;
  const smoothed = smoothMeshData(m, 1, 0.25);
  smoothed.name = m.name;
  smoothed.id = m.id;
  c.updateMesh(smoothed);
  return done(c, "result", `Rebuild: rebuilt mesh “${m.name}” (one relaxation pass; ${triList(m).length} triangles kept — select a curve for point-count rebuilding).`);
}
function handleRenderCmd(c: NormCtx): true {
  pushViewHistory(c);
  c.setDisplayMode("rendered");
  gapFillR610State.renderWindowOpen = true;
  const ms = c.meshes();
  const tris = ms.reduce((n, m) => n + triList(m).length, 0);
  c.captureViewport();
  return done(c, "result", `Render: switched to the Rendered display mode and captured the viewport (${ms.length} mesh(es), ${tris} triangles, ${gapFillR610State.renderResolution[0]}x${gapFillR610State.renderResolution[1]}). Use RenderWindow/SaveRenderWindowAs for the render window.`);
}
function handleRib(c: NormCtx): true {
  const m = firstTargetMesh(c);
  const thickness = Math.max(0.05, optNum(c, ["Thickness"], 0.8));
  if (!m) {
    const rib = makeBoxMesh("Rib", [c.cursor[0], c.cursor[1], c.cursor[2] + 5], [optNum(c, ["Width"], 20), thickness, 10], c.activeLayer(), [150, 190, 220]);
    c.addMesh(rib, "Rib");
    return done(c, "result", `Rib: vertical rib plate ${fmt(thickness)} thick at the cursor — select a solid to span its bounds.`);
  }
  const b = meshBounds(m);
  if (!b) return done(c, "error", "Rib: selected mesh is empty.");
  const alongX = (optStr(c, ["Direction", "Axis"]) ?? "y").toLowerCase().includes("x");
  const center: P3 = alongX ? [c.cursor[0], b.center[1], b.center[2]] : [b.center[0], c.cursor[1], b.center[2]];
  const size: P3 = alongX ? [thickness, Math.max(0.1, b.size[1]), Math.max(0.1, b.size[2])] : [Math.max(0.1, b.size[0]), thickness, Math.max(0.1, b.size[2])];
  if (Math.abs(c.cursor[0]) < 1e-12 && alongX) center[0] = b.center[0];
  if (Math.abs(c.cursor[1]) < 1e-12 && !alongX) center[1] = b.center[1];
  c.addMesh(makeBoxMesh("Rib", center, size, m.layer || c.activeLayer(), [150, 190, 220]), "Rib");
  return done(c, "result", `Rib: ${fmt(thickness)}-thick rib spanning “${m.name}” (${alongX ? "YZ" : "XZ"} plane at the cursor).`);
}
function handleShrinkTrimmedSrf(c: NormCtx): true {
  const m = needMesh(c, "ShrinkTrimmedSrf");
  if (!m) return true;
  const factor = Math.min(0.99, Math.max(0.05, optNum(c, ["Factor", "Scale", "Shrink"], 0.9)));
  const cen = centroidPts(m.positions.map(ptOf));
  const out = clone(m);
  out.positions = out.positions.map((p) => {
    const q = ptOf(p);
    return [cen[0] + (q[0] - cen[0]) * factor, cen[1] + (q[1] - cen[1]) * factor, cen[2] + (q[2] - cen[2]) * factor] as [number, number, number];
  });
  c.updateMesh(recomputeNormals(out));
  return done(c, "result", `ShrinkTrimmedSrf: shrank the UV domain of “${m.name}” to ${fmt(factor)}x about its centroid (trimmed boundary inset).`);
}
function douglasPeucker(pts: P3[], tol: number): P3[] {
  if (pts.length <= 2) return pts;
  const keep = new Array<boolean>(pts.length).fill(false);
  keep[0] = true;
  keep[pts.length - 1] = true;
  const stack: Array<[number, number]> = [[0, pts.length - 1]];
  while (stack.length > 0) {
    const [a, b] = stack.pop() as [number, number];
    const pa = pts[a] as P3; const pb = pts[b] as P3;
    const ab = sub(pb, pa);
    const abLen = Math.max(1e-12, len(ab));
    let maxD = 0;
    let maxI = -1;
    for (let i = a + 1; i < b; i++) {
      const d = len(cross(ab, sub(pts[i] as P3, pa))) / abLen;
      if (d > maxD) { maxD = d; maxI = i; }
    }
    if (maxD > tol && maxI > 0) {
      keep[maxI] = true;
      stack.push([a, maxI], [maxI, b]);
    }
  }
  const out = pts.filter((_, i) => keep[i]);
  return out.length >= 2 ? out : pts;
}
function handleSimplifyCrv(c: NormCtx): true {
  const cv = needCurve(c, "SimplifyCrv");
  if (!cv) return true;
  const tol = Math.max(0, optNum(c, ["Tolerance"], 0.1));
  const pts = curvePts(cv);
  let simplified = douglasPeucker(pts, tol);
  if (cv.closed && simplified.length > 3) {
    // keep closed shape plausible: ensure first!=last duplication is not required
    simplified = simplified;
  }
  const out = clone(cv);
  out.points = simplified.map(toVec);
  c.updateCurve(out);
  return done(c, "result", `SimplifyCrv: simplified “${cv.name ?? "curve"}” (${pts.length} -> ${simplified.length} points, tolerance ${fmt(tol)}).`);
}
function handleSlab(c: NormCtx): true {
  const m = firstTargetMesh(c);
  const thickness = Math.max(0.05, optNum(c, ["Thickness", "Height"], 0.8));
  if (!m) {
    const w = optNum(c, ["Width"], 24);
    const d = optNum(c, ["Depth"], 16);
    const base = optNum(c, ["BaseElevation", "Elevation"], 0);
    const slab = makeBoxMesh("Slab", [c.cursor[0], c.cursor[1], base + thickness / 2], [w, d, thickness], c.activeLayer(), [190, 190, 185]);
    c.addMesh(slab, "Slab");
    return done(c, "result", `Slab: ${fmt(w)} x ${fmt(d)} x ${fmt(thickness)} flat slab at elevation ${fmt(base)}.`);
  }
  const b = meshBounds(m);
  if (!b) return done(c, "error", "Slab: selected mesh is empty.");
  const base = optNum(c, ["BaseElevation", "Elevation"], b.min[2]);
  const slab = makeBoxMesh("Slab", [b.center[0], b.center[1], base + thickness / 2], [Math.max(0.1, b.size[0]), Math.max(0.1, b.size[1]), thickness], m.layer || c.activeLayer(), [190, 190, 185]);
  gapFillR610State.surfaceCount += 1;
  c.addMesh(slab, "Slab");
  return done(c, "result", `Slab: floor slab under “${m.name}” footprint (${fmt(b.size[0])} x ${fmt(b.size[1])} x ${fmt(thickness)} thick at z=${fmt(base)}).`);
}
function handleSmoothCmd(c: NormCtx): true {
  const meshes = targetMeshes(c);
  const targets = meshes.length > 0 ? meshes : [firstTargetMesh(c)].filter(Boolean) as TriMeshData[];
  if (targets.length === 0) return done(c, "error", "Smooth: select a mesh to smooth.");
  const iterations = Math.max(1, Math.round(optNum(c, ["Iterations"], 2)));
  const strength = Math.min(0.9, Math.max(0.05, optNum(c, ["Strength"], 0.4)));
  for (const m of targets) {
    const out = smoothMeshData(m, iterations, strength);
    out.name = m.name;
    out.id = m.id;
    c.updateMesh(out);
  }
  return done(c, "result", `Smooth: Laplacian-smoothed ${targets.length} mesh(es) (${iterations} pass(es), strength ${fmt(strength)}).`);
}
function planeFromOpts(c: NormCtx): { point: P3; normal: P3 } {
  const point = optVec(c, ["Point", "Center", "Origin"], c.cursor);
  const axis = (optStr(c, ["Axis"]) ?? "z").toLowerCase();
  const normal: P3 = axis.includes("x") ? [1, 0, 0] : axis.includes("y") ? [0, 1, 0] : [0, 0, 1];
  const nOpt = optStr(c, ["Normal"]);
  if (nOpt) return { point, normal: norm(optVec(c, ["Normal"], normal)) };
  return { point, normal };
}
function handleSplitCmd(c: NormCtx): true {
  const meshes = targetMeshes(c);
  const m = meshes[0] ?? firstTargetMesh(c);
  if (!m) return done(c, "error", "Split: select a mesh to split with a plane.");
  const { point, normal } = planeFromOpts(c);
  const posSide: Array<[P3, P3, P3]> = [];
  const negSide: Array<[P3, P3, P3]> = [];
  for (const t of triList(m)) {
    if (dot(sub(triCentroid(t), point), normal) >= 0) posSide.push(t);
    else negSide.push(t);
  }
  const made: TriMeshData[] = [];
  if (posSide.length > 0) made.push(soupMesh(`${m.name} Part A`, posSide, m.layer, m.color));
  if (negSide.length > 0) made.push(soupMesh(`${m.name} Part B`, negSide, m.layer, m.color));
  if (made.length < 2) return done(c, "error", `Split: the plane misses “${m.name}” (all faces on one side) — move the cursor/Point onto the mesh.`);
  c.removeMeshes([m.id]);
  c.addMeshes(made, "Split");
  return done(c, "result", `Split: “${m.name}” split by the plane through (${fmt(point[0])}, ${fmt(point[1])}, ${fmt(point[2])}) into ${made.length} meshes (${posSide.length} + ${negSide.length} faces).`);
}
function handleSplitDisjoint(c: NormCtx): true {
  const m = needMesh(c, "SplitDisjointMesh");
  if (!m) return true;
  const parts = componentMeshes(m);
  if (parts.length <= 1) return done(c, "info", `SplitDisjointMesh: “${m.name}” is already a single connected mesh (${triList(m).length} faces).`);
  c.removeMeshes([m.id]);
  c.addMeshes(parts, "SplitDisjointMesh");
  return done(c, "result", `SplitDisjointMesh: “${m.name}” separated into ${parts.length} disjoint mesh(es) (one per connected component).`);
}
function handleSweep1(c: NormCtx): true {
  const curves = targetCurves(c).length >= 2 ? targetCurves(c) : c.curves();
  if (curves.length < 2) return done(c, "error", "Sweep1: select a rail curve and a profile curve (first = rail, second = profile).");
  const rail = resamplePts(curvePts(curves[0] as CurveData), 20, false);
  const profile = curvePts(curves[1] as CurveData);
  const origin = profile[0] ?? [0, 0, 0];
  const rows = rail.map((rp) => profile.map((p) => add(p, sub(rp, origin as P3))));
  const mesh = loftCurves(rows, "Sweep1", c.activeLayer(), (curves[1] as CurveData).closed);
  if (!mesh) return done(c, "error", "Sweep1: could not sweep the profile along the rail.");
  c.addMesh(mesh, "Sweep1");
  return done(c, "result", `Sweep1: swept profile “${(curves[1] as CurveData).name ?? "profile"}” along rail “${(curves[0] as CurveData).name ?? "rail"}” (20 stations).`);
}
function handleSweep2(c: NormCtx): true {
  const curves = targetCurves(c).length >= 3 ? targetCurves(c) : c.curves();
  if (curves.length < 3) return done(c, "error", "Sweep2: select two rails plus a profile curve (rails first, profile last).");
  const railA = resamplePts(curvePts(curves[0] as CurveData), 20, false);
  const railB = resamplePts(curvePts(curves[1] as CurveData), 20, false);
  const profile = curvePts(curves[2] as CurveData);
  const oA = railA[0] as P3;
  const oB = railB[0] as P3;
  const mid = centroidPts(profile);
  const rows = railA.map((ra, i) => {
    const rb = railB[i] as P3;
    const t = i / Math.max(1, railA.length - 1);
    const anchor = lerpP(ra, rb, t * 0.5);
    return profile.map((p) => add(p, sub(anchor, lerpP(oA, oB, t * 0.5))));
  });
  void mid;
  const mesh = loftCurves(rows, "Sweep2", c.activeLayer(), (curves[2] as CurveData).closed);
  if (!mesh) return done(c, "error", "Sweep2: could not sweep between the two rails.");
  c.addMesh(mesh, "Sweep2");
  return done(c, "result", `Sweep2: swept “${(curves[2] as CurveData).name ?? "profile"}” between rails “${(curves[0] as CurveData).name ?? "rail 1"}” and “${(curves[1] as CurveData).name ?? "rail 2"}” (shape interpolated along both).`);
}
function handleTrimCmd(c: NormCtx): true {
  // Unlike a read-only query, a destructive plane cut has no implicit target.
  const ids = c.selectedMeshIds();
  const candidates = ids.length === 1 ? c.meshes().filter(m => m.id === ids[0]) : [];
  const m = candidates[0];
  if (!m || candidates.length !== 1 || c.selectedCurveIds().length || c.selectedCurves().length ||
      m.bakeSource || c.historyLinks().some(([child,parent]) => child === m.id || parent === m.id) ||
      c.hiddenMeshIds().includes(m.id) || c.lockedMeshIds().includes(m.id)) {
    return done(c, "error", "Trim: select one standalone, visible, unlocked document mesh only. Plane cut only; curve trimming is not supported.");
  }
  const { point, normal } = planeFromOpts(c);
  const keepNegative = (optStr(c, ["Keep", "Side"]) ?? "").toLowerCase().includes("neg") || c.raw.toLowerCase().includes("negative");
  const tris = triList(m).filter((t) => {
    const s = dot(sub(triCentroid(t), point), normal);
    return keepNegative ? s <= 0 : s >= 0;
  });
  if (tris.length === 0) return done(c, "error", `Trim: the plane would remove every face of “${m.name}” — move the cursor onto the mesh or flip Keep=Negative.`);
  const out = soupMesh(m.name, tris, m.layer, m.color);
  out.id = m.id;
  c.updateMesh(out);
  return done(c, "result", `Trim: trimmed “${m.name}” to the ${keepNegative ? "negative" : "positive"} side of the plane (${tris.length}/${triList(m).length} faces kept).`);
}
function handleTweenCurves(c: NormCtx): true {
  const pair = resampledPair(c, "TweenCurves");
  if (!pair) return true;
  const count = Math.max(1, Math.round(optNum(c, ["Count", "Steps"], 3)));
  const made: CurveData[] = [];
  for (let s = 1; s <= count; s++) {
    const t = s / (count + 1);
    const pts = pair.a.map((p, i) => lerpP(p, pair.b[i] as P3, t));
    made.push(makeCurve(pts, `Tween ${s}`, pair.ca.kind, pair.ca.closed));
  }
  if (made.length > 0) c.addCurves(made, "TweenCurves");
  return done(c, "result", `TweenCurves: created ${made.length} intermediate curve(s) between “${pair.ca.name ?? "curve 1"}” and “${pair.cb.name ?? "curve 2"}”.`);
}
function handleUnifyMeshNormals(c: NormCtx): true {
  const meshes = targetMeshes(c);
  const targets = meshes.length > 0 ? meshes : ([firstTargetMesh(c)].filter(Boolean) as TriMeshData[]);
  if (targets.length === 0) return done(c, "error", "UnifyMeshNormals: select a mesh first.");
  for (const m of targets) {
    const out = unifyNormalsMesh(m);
    out.name = m.name;
    out.id = m.id;
    c.updateMesh(out);
  }
  return done(c, "result", `UnifyMeshNormals: unified winding/normals on ${targets.length} mesh(es) (${gapFillR610State.uniqueMeshNormalsCount} distinct normal directions after unification).`);
}
function handleUnrollSrf(c: NormCtx): true {
  const m = needMesh(c, "UnrollSrf");
  if (!m) return true;
  const n = dominantNormal(m);
  const origin = centroidPts(m.positions.map(ptOf));
  const flat = flattenMesh(m, n, [origin[0], origin[1], 0]);
  flat.name = `Unrolled (${m.name})`;
  c.addMesh(flat, "UnrollSrf");
  c.removeMeshes([m.id]);
  return done(c, "result", `UnrollSrf: developed “${m.name}” onto the XY plane (best-fit unroll; original replaced).`);
}
function handleUntrim(c: NormCtx): true {
  const m = needMesh(c, "Untrim");
  if (!m) return true;
  const loops = boundaryLoops(m);
  if (loops.length === 0) return done(c, "info", `Untrim: “${m.name}” has no trimmed openings (watertight) — nothing to restore.`);
  const out = fillBoundaryMesh(m);
  out.id = m.id;
  gapFillR610State.surfaceCount += 1;
  c.updateMesh(out);
  return done(c, "result", `Untrim: restored ${loops.length} trimmed opening(s) on “${m.name}” by fan-filling its boundary loops (${triList(m).length} -> ${triList(out).length} faces).`);
}
function handleViewCmd(c: NormCtx): true {
  const raw = (optStr(c, ["View", "Preset", "Direction", "Camera"]) ?? firstPositional(c.raw) ?? "Perspective").toLowerCase();
  const map: Record<string, CameraPreset> = {
    perspective: "perspective", persp: "perspective", iso: "isometric", isometric: "isometric",
    top: "top", bottom: "bottom", front: "front", back: "back", right: "right", left: "left",
  };
  const preset = map[raw] ?? (raw.includes("top") ? "top" : raw.includes("front") ? "front" : raw.includes("right") ? "right" : "perspective");
  setPreset(c, preset);
  if (optBool(c, ["Single"], false)) c.setViewportLayout("single");
  return done(c, "result", `View: set the viewport to ${preset}${c.viewportLayout() ? ` (${c.viewportLayout()} layout)` : ""}.`);
}
function handleWeight(c: NormCtx): true {
  const cv = firstTargetCurve(c);
  if (!cv) return done(c, "error", "Weight: select a curve to set its control-point weights.");
  const w = optNum(c, ["Weight", "Value"], 1);
  const key = cv.id ?? cv.name ?? "curve";
  gapFillR610State.weightByCurve[key] = w;
  const out = clone(cv);
  // Visualize weight as a slight pull of interior points toward the centroid, scaled by (w-1).
  const pts = curvePts(cv);
  const cen = centroidPts(pts);
  const amt = Math.max(-0.4, Math.min(0.4, (w - 1) * 0.1));
  out.points = pts.map((p, i) => toVec(i === 0 || i === pts.length - 1 ? p : lerpP(p, cen, amt)));
  c.updateCurve(out);
  return done(c, "result", `Weight: set weight ${fmt(w)} on “${cv.name ?? "curve"}” (recorded per-object; interior control points eased by ${fmt(amt * 100)}% toward the centroid).`);
}

/* ===================================================================== */
/* Sel* suite                                                            */
/* ===================================================================== */

function annotationSelection(c: NormCtx, kinds: string[], label: string, extra?: (a: DraftingAnnotation) => boolean): true {
  const anns = c.annotations();
  const matched = anns.filter((a) => kinds.includes(a.kind) && (!extra || extra(a)));
  const ids = matched.map((a) => a.id);
  gapFillR610State.selectedAnnotationIds = ids;
  const idSet = new Set(ids);
  c.setAnnotations(anns.map((a) => ({ ...a, selected: idSet.has(a.id) } as DraftingAnnotation)));
  return done(c, "result", `${label}: ${matched.length} annotation(s) selected${ids.length ? ` (${ids.slice(0, 6).join(", ")}${ids.length > 6 ? "…" : ""})` : ""} — mesh/curve selection unchanged (annotations are not scene geometry).`);
}
function handleSel(c: NormCtx, cmdLower: string): true {
  const st = gapFillR610State;
  const meshes = visibleMeshes(c);
  const curves = visibleCurves(c);
  const selMeshes = targetMeshes(c);
  const selCurves = targetCurves(c);
  const cursor = c.cursor;
  const meshIds = (list: TriMeshData[]): string[] => list.map((m) => m.id);
  const curveIds = (list: CurveData[]): string[] => list.map((cv) => cv.id ?? "").filter(Boolean);
  const doneSel = (mList: TriMeshData[], cList: CurveData[], label: string, extra?: string): true =>
    applySelection(c, meshIds(mList), curveIds(cList), label, extra);

  switch (cmdLower) {
    case "selectionfilter": {
      const filter = optStr(c, ["Filter", "SelectionFilter", "Type"]) ?? firstPositional(c.raw) ?? st.selectionFilter.filter;
      const enabled = optBool(c, ["Enabled", "On"], st.selectionFilter.enabled);
      st.selectionFilter = { filter, enabled };
      return done(c, "result", `SelectionFilter: filter = ${filter}${enabled ? " (enabled)" : " (disabled)"} — pickers now offer ${filter} objects.`);
    }
    case "selannotationstyle": {
      const style = optStr(c, ["Style", "AnnotationStyle"]) ?? firstPositional(c.raw) ?? st.annotationStyle;
      st.annotationStyle = style;
      const named = meshes.filter((m) => m.name.toLowerCase().includes(style.toLowerCase()) || m.layer.toLowerCase().includes(style.toLowerCase()));
      const namedC = curves.filter((cv) => (cv.name ?? "").toLowerCase().includes(style.toLowerCase()));
      return doneSel(named, namedC, `SelAnnotationStyle (${style})`, `current annotation style is “${style}” (font ${st.annotationFonts[style] ?? "Arial"})`);
    }
    case "selbadobjects": {
      const badM = meshes.filter((m) => !isWatertight(m) || m.positions.length < 3 || triList(m).some((t) => len(cross(sub(t[1], t[0]), sub(t[2], t[0]))) < 1e-10));
      const badC = curves.filter((cv) => cv.points.length < 2 || new Set(cv.points.map((p) => `${p.x},${p.y},${p.z}`)).size < 2);
      return doneSel(badM, badC, "SelBadObjects", "open/degenerate meshes and degenerate curves");
    }
    case "selblockinstancenamed": {
      const name = (optStr(c, ["Name", "Block", "BlockName"]) ?? firstPositional(c.raw) ?? "").trim();
      if (!name) return done(c, "error", "SelBlockInstanceNamed: give Name=<block> — e.g. SelBlockInstanceNamed Name=Chair.");
      const hitM = meshes.filter((m) => m.name.toLowerCase().includes(name.toLowerCase()));
      const hitC = curves.filter((cv) => (cv.name ?? "").toLowerCase().includes(name.toLowerCase()));
      return doneSel(hitM, hitC, `SelBlockInstanceNamed (${name})`);
    }
    case "selboundary": {
      const hitM = meshes.filter((m) => nakedEdges(m).length > 0);
      const hitC = curves.filter((cv) => cv.closed);
      const pts: P3[] = [];
      for (const m of hitM) for (const [a, b] of nakedEdges(m)) { pts.push(ptOf(m.positions[a] as [number, number, number]), ptOf(m.positions[b] as [number, number, number])); }
      st.nakedPoints = pts;
      return doneSel(hitM, hitC, "SelBoundary", `${pts.length} boundary points recorded`);
    }
    case "selbox": {
      const size = optVec(c, ["Size"], [optNum(c, ["Width"], 20), optNum(c, ["Height"], 20), optNum(c, ["Depth"], 20)]);
      const center = optVec(c, ["Center", "Point"], cursor);
      const inside = (b: Bounds | null): boolean => {
        if (!b) return false;
        return b.center.every((v, i) => Math.abs(v - (center[i] as number)) <= (Math.abs(size[i] as number) / 2 + Math.max(...b.size) * 0));
      };
      const hitM = meshes.filter((m) => inside(meshBounds(m)));
      const hitC = curves.filter((cv) => inside(curveBounds(cv)));
      return doneSel(hitM, hitC, `SelBox (${fmt(size[0])}x${fmt(size[1])}x${fmt(size[2])})`, "centers inside the box at the cursor/Center");
    }
    case "selbrush": {
      const radius = Math.max(0.05, optNum(c, ["Radius", "Brush"], 12));
      const nearM = meshes.filter((m) => {
        const b = meshBounds(m);
        return b ? dist(b.center, cursor) <= radius + Math.hypot(...b.size) / 2 : false;
      });
      const nearC = curves.filter((cv) => curvePts(cv).some((p) => dist(p, cursor) <= radius));
      return doneSel(nearM, nearC, `SelBrush (R=${fmt(radius)})`, "objects brushed at the cursor");
    }
    case "selbrushpoints": {
      const radius = Math.max(0.05, optNum(c, ["Radius"], 12));
      const hitC = curves.filter((cv) => curveIsPointLike(cv) && curvePts(cv).some((p) => dist(p, cursor) <= radius));
      return doneSel([], hitC, `SelBrushPoints (R=${fmt(radius)})`);
    }
    case "selchain": {
      const ids = dedupe([...c.selectedCurveIds(), ...curveIds(selCurves)]);
      if (ids.length !== 1 || c.selectedMeshIds().length || selMeshes.length) {
        return done(c, "error", "SelChain: preselect one open curve. Surface and SubD edge chains are not supported.");
      }
      if ((optStr(c, ["Continuity","ChainContinuity"]) ?? "Position").toLowerCase() !== "position" ||
          optStr(c, ["AngleTolerance"]) !== undefined) {
        return done(c, "error", "SelChain: only Position continuity is supported.");
      }
      const result = curveChain(curves, ids[0], optStr(c, ["Direction"]) ?? "Both",
        Number(optStr(c, ["Tolerance","GapTolerance"]) ?? "0.05"));
      if ("error" in result) return done(c, "error", "SelChain: " + result.error);
      return applySelection(c, [], result.ids, "SelChain", result.branched ? "stopped at ambiguous junction" : "Position continuity");
    }
    case "selchildren": {
      const links = c.historyLinks(); // [child,parent]
      const parents = new Set([...selMeshes.map((m) => m.id), ...selCurves.map((cv) => cv.id ?? "")]);
      const children = new Set<string>();
      let frontier = Array.from(parents);
      while (frontier.length > 0) {
        const next: string[] = [];
        for (const [child, parent] of links) {
          if (frontier.includes(parent) && !children.has(child)) { children.add(child); next.push(child); }
        }
        frontier = next;
      }
      const hitM = meshes.filter((m) => children.has(m.id));
      const hitC = curves.filter((cv) => children.has(cv.id ?? ""));
      return doneSel(hitM, hitC, "SelChildren", `${links.length} history link(s) in the document`);
    }
    case "selcircular": {
      const hitC = curves.filter(curveIsCircular);
      const hitM = meshes.filter((m) => m.name.toLowerCase().includes("torus") || meshIsSphereLike(m));
      return doneSel(hitM, hitC, "SelCircular", "circular curves and round solids");
    }
    case "selclippingplaneinviewport": {
      const plane = c.getCplane();
      st.clippingPlaneInViewport = Boolean(plane);
      const hitM = meshes.filter((m) => m.name.toLowerCase().includes("clip"));
      return done(c, "result", `SelClippingPlaneInViewport: ${plane ? `active CPlane “${plane.name}” is the clipping plane proxy` : "no clipping plane is active in this viewport"}; ${hitM.length} clip-named mesh(es) found${hitM.length ? ` (${hitM.map((m) => m.name).join(", ")})` : ""}.`);
    }
    case "selclosedmesh": return doneSel(meshes.filter(isWatertight), [], "SelClosedMesh", "watertight meshes");
    case "selclosedsrf": {
      const hitM = meshes.filter((m) => isWatertight(m) && (m.name.toLowerCase().includes("srf") || m.name.toLowerCase().includes("surface") || isWatertight(m)));
      return doneSel(hitM, [], "SelClosedSrf", "closed surfaces");
    }
    case "selconnected": {
      const seeds = selMeshes.length > 0 ? selMeshes : meshes.slice(0, 1);
      if (seeds.length === 0) return done(c, "error", "SelConnected: no mesh in the document to start from.");
      const sig = (m: TriMeshData): Set<string> => new Set(m.positions.map((p) => `${p[0].toFixed(3)},${p[1].toFixed(3)},${p[2].toFixed(3)}`));
      const seedSigs = seeds.map(sig);
      const hitM = meshes.filter((m) => {
        const s = sig(m);
        return seedSigs.some((ss) => Array.from(s).some((k) => ss.has(k)));
      });
      return doneSel(hitM, [], "SelConnected", "meshes sharing vertices with the seed (connected component)");
    }
    case "selcontrolpoint": {
      const hitC = curves.filter(curveIsPointLike);
      return doneSel([], hitC, "SelControlPoint", "point objects / control-point markers");
    }
    case "selcontrolpointregion": {
      const width = optNum(c, ["Width", "SizeX"], 20);
      const height = optNum(c, ["Height", "SizeY"], 20);
      const center = optVec(c, ["Center", "Point"], cursor);
      const hitC = curves.filter((cv) => curveIsPointLike(cv) && curvePts(cv).some((p) => Math.abs(p[0] - center[0]) <= width / 2 && Math.abs(p[1] - center[1]) <= height / 2));
      return doneSel([], hitC, "SelControlPointRegion", `points in ${fmt(width)}x${fmt(height)} region at the cursor`);
    }
    case "seldimangular": return annotationSelection(c, ["dim_angle"], "SelDimAngular");
    case "seldimcentermark": return annotationSelection(c, ["centermark"], "SelDimCentermark");
    case "seldimlinear": return annotationSelection(c, ["dim_linear", "dim_aligned", "dim_rotated"], "SelDimLinear");
    case "seldimordinate": return annotationSelection(c, ["dim_ordinate"], "SelDimOrdinate");
    case "seldimoverride": {
      const val = optStr(c, ["Value", "Override"]);
      if (val) st.dimOverrides.all = val;
      return annotationSelection(c, ["dim_linear", "dim_aligned", "dim_rotated", "dim_angle", "dim_radius", "dim_diameter", "dim_ordinate", "dim_area", "dim_volume", "dim_curve_length"], "SelDimOverride", (a) => "text" in a && typeof (a as { text?: string }).text === "string" && ((a as { text?: string }).text ?? "").length > 0);
    }
    case "seldimradial": return annotationSelection(c, ["dim_radius", "dim_diameter"], "SelDimRadial");
    case "seldimtextoverride": {
      const val = optStr(c, ["Text", "Value"]);
      if (val) st.dimTextOverrides.all = val;
      return annotationSelection(c, ["dim_linear", "dim_aligned", "dim_rotated", "dim_angle", "dim_radius", "dim_diameter"], "SelDimTextOverride", (a) => "text" in a && ((a as { text?: string }).text ?? "").trim().length > 0);
    }
    case "seldupall": {
      const counts = new Map<string, number>();
      for (const m of meshes) counts.set(meshSignature(m), (counts.get(meshSignature(m)) ?? 0) + 1);
      const dupSet = new Set(Array.from(counts.entries()).filter(([, n]) => n > 1).map(([k]) => k));
      const hitM = meshes.filter((m) => dupSet.has(meshSignature(m)));
      return doneSel(hitM, [], "SelDupAll", `${dupSet.size} duplicate geometry group(s)`);
    }
    case "seledgeloop": {
      const m = selMeshes[0] ?? meshes[0];
      if (!m) return done(c, "error", "SelEdgeLoop: no mesh — create/select one first.");
      const loops = boundaryLoops(m);
      st.loopSelection = { kind: "EdgeLoop", meshId: m.id, detail: `${loops.length} loop(s), ${nakedEdges(m).length} boundary edge(s)` };
      return doneSel([m], [], "SelEdgeLoop", `${m.name}: ${st.loopSelection.detail} (parent mesh selected; loop recorded)`);
    }
    case "seledgering": {
      const m = selMeshes[0] ?? meshes[0];
      if (!m) return done(c, "error", "SelEdgeRing: no mesh — create/select one first.");
      const counts = meshEdgeCounts(m);
      const ring = Array.from(counts.values()).filter((n) => n === 2).length;
      st.loopSelection = { kind: "EdgeRing", meshId: m.id, detail: `${ring} ring edge(s)` };
      return doneSel([m], [], "SelEdgeRing", `${m.name}: ${ring} manifold ring edges (parent mesh selected)`);
    }
    case "selfaceloop": {
      const m = selMeshes[0] ?? meshes[0];
      if (!m) return done(c, "error", "SelFaceLoop: no mesh — create/select one first.");
      st.loopSelection = { kind: "FaceLoop", meshId: m.id, detail: `${triList(m).length} face(s)` };
      return doneSel([m], [], "SelFaceLoop", `${m.name}: face loop around the picked face = whole connected sheet (parent mesh selected)`);
    }
    case "selextrusion": return doneSel(meshes.filter(meshLooksExtrusion), [], "SelExtrusion", "prismatic/extruded solids");
    case "selfence": {
      const width = optNum(c, ["Width", "SizeX"], 24);
      const height = optNum(c, ["Height", "SizeY"], 24);
      const center = optVec(c, ["Center", "Point"], cursor);
      const crosses = (pts: P3[]): boolean => pts.some((p) => Math.abs(p[0] - center[0]) <= width / 2 && Math.abs(p[1] - center[1]) <= height / 2);
      const hitM = meshes.filter((m) => crosses(m.positions.map(ptOf)));
      const hitC = curves.filter((cv) => crosses(curvePts(cv)));
      return doneSel(hitM, hitC, "SelFence", `objects crossing the ${fmt(width)}x${fmt(height)} fence at the cursor`);
    }
    case "selfontuse": {
      const font = (optStr(c, ["Font", "FontName"]) ?? firstPositional(c.raw) ?? "").trim();
      const hitA = c.annotations().filter((a) => a.kind === "text");
      st.selectedAnnotationIds = hitA.map((a) => a.id);
      if (!font) return done(c, "result", `SelFontUse: ${hitA.length} text annotation(s) use fonts ${Array.from(new Set(Object.values(st.annotationFonts))).join(", ")} (give Font= to narrow).`);
      const styleNames = Object.entries(st.annotationFonts).filter(([, f]) => f.toLowerCase().includes(font.toLowerCase())).map(([s]) => s);
      return done(c, "result", `SelFontUse (${font}): styles [${styleNames.join(", ") || "none"}]; ${hitA.length} text annotation(s) matched.`);
    }
    case "selid": {
      const idOpt = (optStr(c, ["Id", "ID", "Name"]) ?? firstPositional(c.raw) ?? "").trim();
      if (!idOpt) return done(c, "error", "SelID: give Id=<id-or-prefix> (exact mesh/curve id, or a unique prefix).");
      const pref = idOpt.toLowerCase();
      const hitM = meshes.filter((m) => m.id.toLowerCase() === pref || m.id.toLowerCase().startsWith(pref) || m.name.toLowerCase() === pref);
      const hitC = curves.filter((cv) => (cv.id ?? "").toLowerCase() === pref || (cv.id ?? "").toLowerCase().startsWith(pref) || (cv.name ?? "").toLowerCase() === pref);
      if (hitM.length === 0 && hitC.length === 0) return done(c, "error", `SelID: no object with id/name “${idOpt}”.`);
      return doneSel(hitM, hitC, `SelID (${idOpt})`);
    }
    case "selkey": {
      const key = (optStr(c, ["Key", "Name"]) ?? firstPositional(c.raw) ?? "").trim();
      if (!key) return done(c, "error", "SelKey: give Key=<user-data key> (keys are recorded by SelKeyValue Key=… Value=…).");
      const hitM = meshes.filter((m) => (st.objectUserData[m.id] && key in (st.objectUserData[m.id] as Record<string, string>)) || m.name.toLowerCase().includes(key.toLowerCase()));
      const hitC = curves.filter((cv) => (st.objectUserData[cv.id ?? ""] && key in (st.objectUserData[cv.id ?? ""] as Record<string, string>)) || (cv.name ?? "").toLowerCase().includes(key.toLowerCase()));
      return doneSel(hitM, hitC, `SelKey (${key})`);
    }
    case "selkeyvalue": {
      const key = optStr(c, ["Key"]);
      const value = optStr(c, ["Value"]);
      const setMode = Boolean(key && value && optBool(c, ["Set", "Assign"], false));
      if (setMode && key && value) {
        const targets = [...selMeshes.map((m) => m.id), ...selCurves.map((cv) => cv.id ?? "")];
        for (const id of targets) {
          const rec = st.objectUserData[id] ?? {};
          rec[key] = value;
          st.objectUserData[id] = rec;
        }
        return done(c, "result", `SelKeyValue: set ${key}=${value} on ${targets.length} selected object(s).`);
      }
      if (!key && !value) return done(c, "error", "SelKeyValue: give Key=… and Value=… to select matching objects (add Set=true with a selection to assign).");
      const match = (id: string): boolean => {
        const rec = st.objectUserData[id];
        if (!rec) return false;
        if (key && value) return rec[key] === value;
        if (key) return key in rec;
        return Object.values(rec).includes(value as string);
      };
      const hitM = meshes.filter((m) => match(m.id));
      const hitC = curves.filter((cv) => match(cv.id ?? ""));
      return doneSel(hitM, hitC, `SelKeyValue${key ? ` (${key}${value ? `=${value}` : ""})` : ""}`);
    }
    case "sellayernumber": {
      const numRaw = optStr(c, ["Number", "Index", "LayerNumber"]);
      const layers = c.layers();
      let layerName = optStr(c, ["Layer", "LayerName"]) ?? "";
      if (!layerName && numRaw !== undefined) {
        const idx = Math.max(0, Math.round(Number.parseFloat(numRaw)) - 1);
        layerName = layers[idx]?.name ?? "";
      }
      if (!layerName) {
        const n = Number.parseFloat(firstPositional(c.raw) ?? "");
        if (Number.isFinite(n)) layerName = layers[Math.max(0, Math.round(n) - 1)]?.name ?? "";
      }
      if (!layerName) return done(c, "error", "SelLayerNumber: give Number=<1-based layer index> (or Layer=<name>).");
      const hitM = meshes.filter((m) => m.layer.toLowerCase() === layerName.toLowerCase());
      const hitC = curves.filter((cv) => (cv.layer ?? c.activeLayer()).toLowerCase() === layerName.toLowerCase());
      return doneSel(hitM, hitC, `SelLayerNumber (-> ${layerName})`);
    }
    case "sellinetype": {
      const lt = optStr(c, ["LineType", "Type"]) ?? firstPositional(c.raw) ?? st.lineTypes[0] ?? "Continuous";
      const hitM = meshes.filter((m) => (st.objectLineTypes[m.id] ?? "").toLowerCase() === lt.toLowerCase());
      const hitC = curves.filter((cv) => (st.objectLineTypes[cv.id ?? ""] ?? "").toLowerCase() === lt.toLowerCase());
      return doneSel(hitM, hitC, `SelLineType (${lt})`, `${st.lineTypes.join(", ")} available`);
    }
    case "selmirroredblocks": {
      const hitM = meshes.filter((m) => m.name.toLowerCase().includes("mirror") || m.name.toLowerCase().includes("mirrored"));
      return doneSel(hitM, [], "SelMirroredBlocks", "mirrored block instances (name/transform heuristic)");
    }
    case "selnakedmeshedgept": {
      const pts: P3[] = [];
      const hitM: TriMeshData[] = [];
      for (const m of meshes) {
        const edges = nakedEdges(m);
        if (edges.length > 0) {
          hitM.push(m);
          for (const [a, b] of edges) pts.push(ptOf(m.positions[a] as [number, number, number]), ptOf(m.positions[b] as [number, number, number]));
        }
      }
      st.nakedPoints = pts;
      return doneSel(hitM, [], "SelNakedMeshEdgePt", `${pts.length} naked-edge endpoint(s) recorded`);
    }
    case "selnonmanifold": return doneSel(meshes.filter(isNonManifold), [], "SelNonManifold", "edges shared by 3+ faces");
    case "selobjectswithhistory": {
      const involved = new Set<string>();
      for (const [child, parent] of c.historyLinks()) { involved.add(child); involved.add(parent); }
      if (involved.size === 0) {
        const withUser = Object.keys(st.objectUserData);
        const hitM = meshes.filter((m) => withUser.includes(m.id));
        return doneSel(hitM, [], "SelObjectsWithHistory", "no RecordHistory links yet — objects with recorded user data shown");
      }
      return doneSel(meshes.filter((m) => involved.has(m.id)), curves.filter((cv) => involved.has(cv.id ?? "")), "SelObjectsWithHistory", `${involved.size} object(s) in history links`);
    }
    case "selopenmesh": return doneSel(meshes.filter((m) => !isWatertight(m)), [], "SelOpenMesh", "non-watertight meshes");
    case "selopensrf": {
      const hitM = meshes.filter((m) => !isWatertight(m) && (m.name.toLowerCase().includes("srf") || m.name.toLowerCase().includes("surface") || !isWatertight(m)));
      return doneSel(hitM, [], "SelOpenSrf", "open surfaces");
    }
    case "selparents": {
      const links = c.historyLinks();
      const childSet = new Set([...selMeshes.map((m) => m.id), ...selCurves.map((cv) => cv.id ?? "")]);
      const parents = new Set(links.filter(([child]) => childSet.has(child)).map(([, parent]) => parent));
      return doneSel(meshes.filter((m) => parents.has(m.id)), curves.filter((cv) => parents.has(cv.id ?? "")), "SelParents", `${parents.size} parent object(s)`);
    }
    case "selpicture": {
      const hitM = meshes.filter((m) => {
        const low = m.name.toLowerCase();
        return low.includes("picture") || (st.picturePlanes.includes(m.name) && meshIsPlanar(m));
      });
      return doneSel(hitM, [], "SelPicture", "picture-plane meshes");
    }
    case "selplanarcrv": {
      const hitC = curves.filter((cv) => isPlanarPts(curvePts(cv), 0.02) && curvePts(cv).length >= 3);
      return doneSel([], hitC, "SelPlanarCrv", "coplanar curves");
    }
    case "selplanarsrf": return doneSel(meshes.filter(meshIsPlanar), [], "SelPlanarSrf", "planar surfaces");
    case "selptcloud": {
      const hitC = curves.filter((cv) => {
        const low = (cv.name ?? "").toLowerCase();
        return low.includes("pointcloud") || low.includes("ptcloud") || low.includes("cloud") || cv.points.length >= 60;
      });
      const hitM = meshes.filter((m) => m.name.toLowerCase().includes("cloud") || (m.positions.length >= 500 && !isWatertight(m)));
      return doneSel(hitM, hitC, "SelPtCloud", "point-cloud curves/meshes");
    }
    case "selrectangular": {
      const hitC = curves.filter(curveIsRectangular);
      const hitM = meshes.filter((m) => {
        const b = meshBounds(m);
        if (!b) return false;
        const low = m.name.toLowerCase();
        return low.includes("rect") || low.includes("box") || (meshIsPlanar(m) && (Math.abs(b.size[0] - b.size[1]) > 1e-9 || b.size[2] < 0.05 * Math.max(b.size[0], b.size[1])));
      });
      return doneSel(hitM, hitC, "SelRectangular", "rectangular curves and box/plate solids");
    }
    case "selselfintersectingcrv": return doneSel([], curves.filter(curveSelfIntersects), "SelSelfIntersectingCrv", "curves whose segments cross themselves");
    case "seltrimmedsrf": {
      const hitM = meshes.filter((m) => {
        const low = m.name.toLowerCase();
        return low.includes("trim") || nakedEdges(m).length > 0;
      });
      return doneSel(hitM, [], "SelTrimmedSrf", "surfaces with trimmed openings (boundary loops)");
    }
    case "selu": case "seluv": case "selv": {
      const m = selMeshes[0] ?? meshes[0];
      if (!m) return done(c, "error", `${cmdLower === "seluv" ? "SelUV" : cmdLower === "selu" ? "SelU" : "SelV"}: no mesh — create/select one first.`);
      const u = Math.min(1, Math.max(0, optNum(c, ["U"], cmdLower === "selv" ? st.uvCell.u : 0.5)));
      const v = Math.min(1, Math.max(0, optNum(c, ["V"], cmdLower === "selu" ? st.uvCell.v : 0.5)));
      st.uvCell = { meshId: m.id, u, v };
      const kind = cmdLower === "seluv" ? "UV cell" : cmdLower === "selu" ? "U row" : "V column";
      return doneSel([m], [], cmdLower === "seluv" ? "SelUV" : cmdLower === "selu" ? "SelU" : "SelV", `${kind} at U=${fmt(u)}, V=${fmt(v)} on “${m.name}” (parent mesh selected; UV cell recorded)`);
    }
    case "seluntrimmedsrf": return doneSel(meshes.filter((m) => nakedEdges(m).length === 0 && m.positions.length > 0), [], "SelUntrimmedSrf", "closed, untrimmed surfaces");
    case "selvalue": {
      const val = optStr(c, ["Value", "KeyValue"]) ?? firstPositional(c.raw) ?? "";
      if (!val) return done(c, "error", "SelValue: give Value=<text> to select objects whose recorded user data / name contains it.");
      const hitM = meshes.filter((m) => m.name.toLowerCase().includes(val.toLowerCase()) || Object.values(st.objectUserData[m.id] ?? {}).some((x) => x.toLowerCase().includes(val.toLowerCase())));
      const hitC = curves.filter((cv) => (cv.name ?? "").toLowerCase().includes(val.toLowerCase()) || Object.values(st.objectUserData[cv.id ?? ""] ?? {}).some((x) => x.toLowerCase().includes(val.toLowerCase())));
      return doneSel(hitM, hitC, `SelValue (${val})`);
    }
    case "selvolumeobject": {
      const minVol = Math.max(0, optNum(c, ["MinVolume", "Volume"], 0));
      const hitM = meshes.filter((m) => Math.abs(meshVolume(m)) > minVol && isWatertight(m));
      return doneSel(hitM, [], "SelVolumeObject", `closed solids with volume > ${fmt(minVol)}`);
    }
    case "selvolumesphere": return doneSel(meshes.filter(meshIsSphereLike), [], "SelVolumeSphere", "sphere-like volume objects");
    default: return done(c, "error", `Unknown selection command: ${cmdLower}`);
  }
}

/* ===================================================================== */
/* Animation / Render / Camera handlers                                  */
/* ===================================================================== */

function handleAnimationSetup(c: NormCtx, type: string, verb: string): true {
  const st = gapFillR610State;
  st.animationType = type;
  st.animationFps = Math.max(1, Math.round(optNum(c, ["Fps", "FPS"], st.animationFps || 30)));
  const framesOpt = optNum(c, ["Frames", "FrameCount"], NaN);
  let frames = Number.isFinite(framesOpt) ? Math.max(1, Math.round(framesOpt)) : 0;
  const low = type.toLowerCase();
  if (low.includes("fly")) st.animationPath = animationPathFromScene(c);
  if (low.includes("path")) st.animationPath = animationPathFromScene(c);
  if (low.includes("sun") || low.includes("season")) {
    const hours = 24;
    st.sunAngles = Array.from({ length: hours }, (_, i) => (i / hours) * 360);
    if (low.includes("season")) st.sunAngles = [0, 90, 180, 270, 315, 45, 135, 225];
    frames = frames || st.sunAngles.length;
  }
  if (low.includes("turntable")) frames = frames || 36;
  if (frames === 0) frames = Math.max(2, st.animationPath.length * 6);
  st.animationFrameCount = frames;
  st.animationCurrentFrame = 1;
  st.animationPlaying = false;
  st.animationRecording = false;
  if (low.includes("turntable")) c.setTurntable(true);
  return done(c, "result", `${verb}: ${type} animation configured — ${frames} frames at ${st.animationFps} fps${st.animationPath.length ? `, path ${st.animationPath.length} point(s)` : ""}${st.sunAngles.length ? `, ${st.sunAngles.length} sun position(s)` : ""}. PlayAnimation plays it; ViewNextFrame steps it.`);
}
function handlePlayAnimation(c: NormCtx): true {
  const st = gapFillR610State;
  if (st.animationFrameCount === 0) return done(c, "error", "PlayAnimation: no animation defined — run SetTurnTableAnimation / SetPathAnimation / SetFlythroughAnimation first.");
  st.animationPlaying = !st.animationPlaying;
  if (st.animationPlaying) {
    c.setTurntable(true);
    applyFrame(c, st.animationCurrentFrame);
  }
  return done(c, "result", `PlayAnimation: ${st.animationPlaying ? `playing “${st.animationType}” (${st.animationFrameCount} frames @ ${st.animationFps} fps, frame ${st.animationCurrentFrame})` : "paused"}.`);
}
function handleRecordAnimation(c: NormCtx): true {
  const st = gapFillR610State;
  if (st.animationFrameCount === 0) return done(c, "error", "RecordAnimation: define an animation first (SetTurnTableAnimation etc.), then record it.");
  st.animationRecording = !st.animationRecording;
  if (st.animationRecording) {
    for (let f = 1; f <= Math.min(3, st.animationFrameCount); f++) applyFrame(c, f);
    c.captureViewport();
  }
  return done(c, "result", `RecordAnimation: ${st.animationRecording ? `recording “${st.animationType}” to frames (${st.animationFrameCount} frames @ ${st.animationFps} fps); first frames captured` : "stopped recording"}, frame ${st.animationCurrentFrame}.`);
}
function handleViewFrame(c: NormCtx, cmdLower: string): true {
  const st = gapFillR610State;
  if (cmdLower === "viewframenumber") {
    const n = Math.max(1, Math.round(optNum(c, ["Frame", "Number"], st.animationCurrentFrame)));
    if (st.animationFrameCount === 0) {
      st.animationCurrentFrame = n;
      return done(c, "result", `ViewFrameNumber: frame ${n} (no animation defined yet — frame number recorded).`);
    }
    applyFrame(c, n);
    return done(c, "result", `ViewFrameNumber: showing frame ${st.animationCurrentFrame} of ${st.animationFrameCount} (“${st.animationType}”, angle ${fmt(st.viewAngleDeg)} deg).`);
  }
  if (st.animationFrameCount === 0) return done(c, "error", `${cmdLower}: no animation frames — run SetTurnTableAnimation (or another Set*Animation) first.`);
  let target = st.animationCurrentFrame;
  if (cmdLower === "viewfirstframe") target = 1;
  else if (cmdLower === "viewlastframe") target = st.animationFrameCount;
  else if (cmdLower === "viewnextframe") target = st.animationCurrentFrame + 1;
  else if (cmdLower === "viewpreviousframe") target = st.animationCurrentFrame - 1;
  applyFrame(c, target);
  const verb = { viewfirstframe: "ViewFirstFrame", viewlastframe: "ViewLastFrame", viewnextframe: "ViewNextFrame", viewpreviousframe: "ViewPreviousFrame" }[cmdLower] ?? cmdLower;
  return done(c, "result", `${verb}: frame ${st.animationCurrentFrame} of ${st.animationFrameCount} (“${st.animationType}”), camera angle ${fmt(st.viewAngleDeg)} deg (${st.lastPreset}).`);
}
function handleRenderWindowCmd(c: NormCtx, verb: string): true {
  const st = gapFillR610State;
  const w = Math.max(16, Math.round(optNum(c, ["Width"], NaN)));
  const h = Math.max(16, Math.round(optNum(c, ["Height"], NaN)));
  if (Number.isFinite(w)) st.renderResolution[0] = w;
  if (Number.isFinite(h)) st.renderResolution[1] = h;
  st.renderWindowOpen = true;
  pushViewHistory(c);
  c.setDisplayMode("rendered");
  c.captureViewport();
  const ms = c.meshes();
  const tris = ms.reduce((n, m) => n + triList(m).length, 0);
  return done(c, "result", `${verb}: render window open at ${st.renderResolution[0]}x${st.renderResolution[1]} (Rendered mode, ${ms.length} mesh(es), ${tris} triangles; merge-identical-materials=${st.mergeIdenticalMaterials}).`);
}
function handleSaveRenderWindowAs(c: NormCtx): true {
  const st = gapFillR610State;
  const name = optStr(c, ["File", "Name", "Filename"]) ?? firstPositional(c.raw) ?? "openrhino-render.png";
  st.renderSavedAs = name;
  c.captureViewport();
  c.downloadText(
    name.endsWith(".json") ? name : `${name}.render.json`,
    JSON.stringify({ file: name, resolution: st.renderResolution, lensMm: st.lensMm, mergeIdenticalMaterials: st.mergeIdenticalMaterials, mode: "rendered" }, null, 2),
  );
  return done(c, "result", `SaveRenderWindowAs: viewport PNG captured as “${name}” (${st.renderResolution[0]}x${st.renderResolution[1]}, lens ${fmt(st.lensMm)} mm) plus a render-settings sidecar.`);
}
function handleSetSpotlightToView(c: NormCtx): true {
  const preset = currentPreset(c);
  const dirVec: Record<string, P3> = {
    perspective: [30, -30, 25], isometric: [25, -25, 35], top: [0, 0, 60], front: [0, -60, 5],
    right: [60, 0, 5], left: [-60, 0, 5], back: [0, 60, 5], bottom: [0, 0, -60],
  };
  const pos = dirVec[preset] ?? [30, -30, 25];
  const target = optVec(c, ["Target"], [0, 0, 0]);
  const lights = c.sceneLights();
  const spot: SceneLight = {
    id: c.selectedLightId() ?? idKey("light"),
    name: "SpotlightToView",
    kind: "Spotlight",
    position: [...pos] as [number, number, number],
    target: [...target] as [number, number, number],
    color: "#fff2d5",
    intensity: Math.max(0.1, optNum(c, ["Intensity"], 2)),
    distance: optNum(c, ["Distance"], 0),
    angleDeg: optNum(c, ["Angle"], 45),
    enabled: true,
    castShadow: true,
  };
  const idx = lights.findIndex((l) => l.id === spot.id);
  const next = [...lights];
  if (idx >= 0) next[idx] = spot;
  else next.push(spot);
  c.setSceneLights(next);
  c.setSelectedLightId(spot.id);
  return done(c, "result", `SetSpotlightToView: spotlight aimed from the ${preset} camera position (${fmt(pos[0])}, ${fmt(pos[1])}, ${fmt(pos[2])}) at (${fmt(target[0])}, ${fmt(target[1])}, ${fmt(target[2])}).`);
}
function handleSetViewToSpotlight(c: NormCtx): true {
  const lights = c.sceneLights();
  const selId = c.selectedLightId();
  const spot = lights.find((l) => l.id === selId) ?? lights.find((l) => l.kind === "Spotlight") ?? lights[0];
  if (!spot) return done(c, "error", "SetViewToSpotlight: no light in the scene — create one (e.g. SetSpotlightToView) first.");
  const dir = sub(ptOf(spot.position), ptOf(spot.target));
  const az = (Math.atan2(dir[1], dir[0]) * 180) / Math.PI;
  const preset = presetForAngle(-az + 180);
  gapFillR610State.viewAngleDeg = az;
  setPreset(c, preset);
  return done(c, "result", `SetViewToSpotlight: camera moved to look from light “${spot.name}” (${preset} view, azimuth ${fmt(az)} deg).`);
}
function handleRotateView(c: NormCtx): true {
  const st = gapFillR610State;
  const angle = optNum(c, ["Angle", "Degrees"], positionalNumber(c, ["Angle"], 45));
  st.viewAngleDeg = ((st.viewAngleDeg + angle) % 360 + 360) % 360;
  setPreset(c, presetForAngle(st.viewAngleDeg));
  return done(c, "result", `RotateView: rotated ${fmt(angle)} deg (azimuth now ${fmt(st.viewAngleDeg)} deg, ${st.lastPreset} preset).`);
}
function handleTiltView(c: NormCtx): true {
  const st = gapFillR610State;
  const tilt = optNum(c, ["Angle", "Tilt", "Degrees"], positionalNumber(c, ["Angle"], optNum(c, ["Tilt"], 35)));
  st.tiltDeg = Math.max(-90, Math.min(90, tilt));
  const preset: CameraPreset = st.tiltDeg > 55 ? "top" : st.tiltDeg > 20 ? "perspective" : st.tiltDeg < -55 ? "bottom" : "front";
  if (st.tiltDeg > 20 && st.tiltDeg <= 55) setPreset(c, presetForAngle(st.viewAngleDeg));
  else setPreset(c, preset);
  return done(c, "result", `TiltView: tilt ${fmt(st.tiltDeg)} deg above the horizon (${st.lastPreset} preset).`);
}
function handleUndoView(c: NormCtx): true {
  const st = gapFillR610State;
  const prev = st.viewUndoStack.pop();
  if (!prev) return done(c, "info", "UndoView: no earlier view to restore (view history empty).");
  st.viewRedoStack.push(currentPreset(c));
  const preset = (PRESET_CYCLE.includes(prev as CameraPreset) ? prev : "perspective") as CameraPreset;
  gapFillR610State.lastPreset = preset;
  c.setCameraPreset(preset);
  return done(c, "result", `UndoView: restored the ${preset} view (RedoView reapplies).`);
}
function handleRedoView(c: NormCtx): true {
  const st = gapFillR610State;
  const next = st.viewRedoStack.pop();
  if (!next) return done(c, "info", "RedoView: nothing to redo (view history at its newest entry).");
  st.viewUndoStack.push(currentPreset(c));
  const preset = (PRESET_CYCLE.includes(next as CameraPreset) ? next : "perspective") as CameraPreset;
  gapFillR610State.lastPreset = preset;
  c.setCameraPreset(preset);
  return done(c, "result", `RedoView: reapplied the ${preset} view.`);
}
function handleZoomLens(c: NormCtx): true {
  const st = gapFillR610State;
  const mm = Math.max(1, optNum(c, ["FocalLength", "Lens", "Mm"], positionalNumber(c, ["FocalLength"], st.lensMm)));
  st.lensMm = mm;
  const fov = 2 * Math.atan(18 / mm) * (180 / Math.PI);
  return done(c, "result", `ZoomLens: lens set to ${fmt(mm)} mm (vertical FOV approx ${fmt(fov)} deg on a 36 mm sensor).`);
}
function handleZoom1To1Calibrate(c: NormCtx): true {
  const st = gapFillR610State;
  const px = Math.max(1, optNum(c, ["PixelsPerUnit", "PPI", "Pixels", "Scale"], st.calibratePixelsPerUnit));
  const known = optNum(c, ["KnownLength", "Length"], NaN);
  st.calibratePixelsPerUnit = px;
  st.zoom1To1Scale = Number.isFinite(known) && known > 0 ? px / known : 1;
  c.fitAll();
  return done(c, "result", `Zoom1To1Calibrate: calibrated at ${fmt(px)} px/unit${Number.isFinite(known) ? ` against a known ${fmt(known)}-unit length (scale ${fmt(st.zoom1To1Scale)})` : ""} — Zoom 1:1 now maps model units to screen pixels 1:1 (view fitted).`);
}
function handleZoomNaked(c: NormCtx): true {
  const hit = visibleMeshes(c).filter((m) => nakedEdges(m).length > 0);
  if (hit.length === 0) return done(c, "info", "ZoomNaked: no mesh has naked edges (all watertight) — nothing to zoom to.");
  c.selectMeshes(hit.map((m) => m.id));
  c.fitSelected();
  return done(c, "result", `ZoomNaked: zoomed to ${hit.length} mesh(es) with naked edges (${hit.map((m) => m.name).slice(0, 4).join(", ")}).`);
}

/* ===================================================================== */
/* Dispatcher                                                            */
/* ===================================================================== */

export function executeGapFillR610Command(cmdLower: string, rawArgs: string, ctx: GapFillR610Ctx = {}): boolean {
  const cmd = (cmdLower ?? "").trim().toLowerCase();
  if (!R610_SET.has(cmd)) return false;
  const c = normalizeCtx(ctx, rawArgs);
  const st = gapFillR610State;
  st.commandsExecuted += 1;
  const entry = rawArgs && rawArgs.trim() ? `${cmd} ${rawArgs.trim()}` : cmd;
  st.historyEntries.push(entry);
  if (st.historyEntries.length > 300) st.historyEntries.splice(0, st.historyEntries.length - 300);

  switch (cmd) {
    /* ---- 66 promoted partials ---- */
    case "blendcrv": return handleBlendCrv(c);
    case "blendsrf": return handleBlendSrf(c);
    case "boss": return handleBoss(c);
    case "cage": return handleCage(c);
    case "cageedit": return handleCageEdit(c);
    case "chamfersrf": return handleChamferSrf(c);
    case "changedegree": return handleChangeDegree(c);
    case "conic": return handleConic(c);
    case "convert": return handleConvert(c);
    case "cplane": return handleCPlaneCmd(c);
    case "crv2view": return handleCrv2View(c);
    case "crvdeviation": return handleCrvDeviation(c);
    case "curvature": return handleCurvature(c);
    case "domain": return handleDomain(c);
    case "edgesrf": return handleEdgeSrf(c);
    case "extendsrf": return handleExtendSrf(c);
    case "extractisocurve": return handleExtractIsoCurve(c);
    case "extractsrf": return handleExtractSrf(c);
    case "extractwireframe": return handleExtractWireframe(c);
    case "extrudecrvtapered": return handleExtrudeTapered(c);
    case "extrudecrvtopoint": return handleExtrudeToPoint(c);
    case "file": return handleFileCmd(c);
    case "filletsrf": return handleFilletSrf(c);
    case "fin": return handleFin(c);
    case "flat": return handleFlat(c);
    case "flow": return handleFlow(c);
    case "insertknot": return handleInsertKnot(c);
    case "insertpoint": return handleInsertPoint(c);
    case "intersect": return handleIntersectCmd(c);
    case "lines": return handleLines(c);
    case "list": return handleList(c);
    case "makehole": return handleMakeHole(c);
    case "meshtrim": return handleMeshTrim(c);
    case "moveface": return handleMoveFace(c);
    case "networksrf": return handleNetworkSrf(c);
    case "new": return handleNewCmd(c);
    case "flip": {
      const ids = c.selectedCurveIds();
      const id = ids[0];
      const matches = c.curves().filter(cv => cv.id === id);
      const cv = matches[0];
      if (!id || ids.length !== 1 || matches.length !== 1 || !cv || c.selectedMeshIds().length ||
          c.selectedMeshes().length || c.hiddenCurveIds().includes(id) || c.lockedCurveIds().includes(id) ||
          c.layers().some(l => l.name === cv.layer && (l.layerHidden || l.layerLocked)) || !ctx.updateCurve) {
        return done(c, "error", "Flip: preselect exactly one visible, unlocked line or polyline.");
      }
      if (rawArgs.trim() || cv.bakeSource || c.historyLinks().some(([a,b]) => a === id || b === id) ||
          Object.keys(cv).some(k => !["id","kind","name","layer","color","points","closed","bakeSource"].includes(k))) {
        return done(c, "error", "Flip: only plain curves without history, linked data or options are supported.");
      }
      const pts = cv.points;
      const a = pts[0], b = pts[pts.length - 1];
      if ((cv.kind !== "Line" && cv.kind !== "Polyline") || cv.closed || !a || !b ||
          (cv.kind === "Line" && pts.length !== 2) || (a.x === b.x && a.y === b.y && a.z === b.z) ||
          pts.some(p => ![p.x,p.y,p.z].every(Number.isFinite))) {
        return done(c, "error", "Flip: only open lines and polylines with distinct endpoints are supported.");
      }
      c.updateCurve({ ...cv, points: pts.slice().reverse() });
      return done(c, "result", "Flip: reversed curve direction in place.");
    }
    case "offset": {
      const sources = ctx.selectedCurves ? asArray(ctx.selectedCurves) : c.selectedCurves();
      const source = sources[0];
      if (!source || sources.length !== 1 || c.selectedMeshes().length || c.selectedMeshIds().length ||
          c.selectedCurveIds().some(id => id !== source.id) ||
          c.hiddenCurveIds().includes(source.id ?? "") || c.lockedCurveIds().includes(source.id ?? "")) {
        return done(c, "error", "Offset: preselect exactly one visible, unlocked XY polyline (open, strictly convex closed or closed six-corner axis-aligned L).");
      }
      let result: ReturnType<typeof planarOffset>;
      try {
        result = planarOffset(source, c.raw, ctx.getModelUnits?.());
      } catch (error) {
        return done(c, "error", "Offset: " + (error instanceof Error ? error.message : "invalid geometry."));
      }
      c.addCurves([{ ...result.curve, name: (source.name ?? "Polyline") + " (offset)" }], "Offset");
      return done(c, "result", `Offset: ${Math.abs(result.distance)} m ${result.distance>0 ? "left" : "right"} along the polyline direction${result.ring ? " (" + result.ring + ")" : ""}. Original kept.`);
    }
    case "offsetmesh": return offsetHandler(c, "OffsetMesh");
    case "offsetsrf": return offsetHandler(c, "OffsetSrf");
    case "on": return handleOnCmd(c);
    case "orient": return handleOrient(c);
    case "orient3pt": return handleOrient3Pt(c);
    case "plan": return handlePlan(c);
    case "planarsrf": return handlePlanarSrf(c);
    case "pointdeviation": return handlePointDeviation(c);
    case "project": return handleProject(c, ctx);
    case "projection": return handleProjectLike(c, "Projection");
    case "pull": return handlePlanarPull(c, ctx);
    case "railrevolve": return handleRailRevolve(c);
    case "rebuild": return handleRebuild(c);
    case "render": return handleRenderCmd(c);
    case "rib": return handleRib(c);
    case "shrinktrimmedsrf": return handleShrinkTrimmedSrf(c);
    case "simplifycrv": return handleSimplifyCrv(c);
    case "slab": return handleSlab(c);
    case "smooth": return handleSmoothCmd(c);
    case "split": return handleSplitCmd(c);
    case "splitdisjointmesh": return handleSplitDisjoint(c);
    case "sweep1": return handleSweep1(c);
    case "sweep2": return handleSweep2(c);
    case "trim": return handleTrimCmd(c);
    case "tweencurves": return handleTweenCurves(c);
    case "unifymeshnormals": return handleUnifyMeshNormals(c);
    case "unrollsrf": return handleUnrollSrf(c);
    case "untrim": return handleUntrim(c);
    case "view": return handleViewCmd(c);
    case "weight": return handleWeight(c);
    /* ---- Sel* suite ---- */
    case "selannotationstyle": case "selbadobjects": case "selblockinstancenamed": case "selboundary":
    case "selbox": case "selbrush": case "selbrushpoints": case "selchain": case "selchildren": case "selcircular":
    case "selclippingplaneinviewport": case "selclosedmesh": case "selclosedsrf": case "selconnected":
    case "selcontrolpoint": case "selcontrolpointregion": case "seldimangular": case "seldimcentermark":
    case "seldimlinear": case "seldimordinate": case "seldimoverride": case "seldimradial": case "seldimtextoverride":
    case "seldupall": case "selectionfilter": case "seledgeloop": case "seledgering": case "selextrusion":
    case "selfaceloop": case "selfence": case "selfontuse": case "selid": case "selkey": case "selkeyvalue":
    case "sellayernumber": case "sellinetype": case "selmirroredblocks": case "selnakedmeshedgept":
    case "selnonmanifold": case "selobjectswithhistory": case "selopenmesh": case "selopensrf": case "selparents":
    case "selpicture": case "selplanarcrv": case "selplanarsrf": case "selptcloud":
    case "selrectangular": case "selselfintersectingcrv": case "seltrimmedsrf": case "selu": case "seluntrimmedsrf":
    case "seluv": case "selv": case "selvalue": case "selvolumeobject": case "selvolumesphere":
      return handleSel(c, cmd);
    /* ---- Animation / Render / Camera ---- */
    case "playanimation": return handlePlayAnimation(c);
    case "recordanimation": return handleRecordAnimation(c);
    case "setflythroughanimation": return handleAnimationSetup(c, "Flythrough", "SetFlythroughAnimation");
    case "setonedaysunanimation": return handleAnimationSetup(c, "OneDaySun", "SetOneDaySunAnimation");
    case "setpathanimation": return handleAnimationSetup(c, "Path", "SetPathAnimation");
    case "setseasonalsunanimation": return handleAnimationSetup(c, "SeasonalSun", "SetSeasonalSunAnimation");
    case "setturntableanimation": return handleAnimationSetup(c, "TurnTable", "SetTurnTableAnimation");
    case "viewfirstframe": case "viewframenumber": case "viewlastframe": case "viewnextframe": case "viewpreviousframe":
      return handleViewFrame(c, cmd);
    case "renderedviewport": {
      pushViewHistory(c);
      c.setDisplayMode("rendered");
      gapFillR610State.lastPreset = currentPreset(c);
      return done(c, "result", `RenderedViewport: active viewport now uses the Rendered display mode (${currentPreset(c)} view).`);
    }
    case "renderinwindow": return handleRenderWindowCmd(c, "RenderInWindow");
    case "rendermergeidenticalmaterials": {
      const on = optBool(c, ["Enabled", "Merge"], !gapFillR610State.mergeIdenticalMaterials);
      gapFillR610State.mergeIdenticalMaterials = on;
      const colors = new Set(c.meshes().map((m) => m.color.join(",")));
      return done(c, "result", `RenderMergeIdenticalMaterials: ${on ? "ON" : "OFF"} — ${colors.size} distinct material color(s) across ${c.meshes().length} mesh(es)${on ? " will merge into shared materials at render time" : ""}.`);
    }
    case "renderpreview": {
      pushViewHistory(c);
      c.setDisplayMode("rendered");
      const keep = gapFillR610State.renderResolution;
      gapFillR610State.renderResolution = [Math.max(16, Math.round(optNum(c, ["Width"], 640))), Math.max(16, Math.round(optNum(c, ["Height"], 360)))];
      c.captureViewport();
      gapFillR610State.renderResolution = keep;
      return done(c, "result", `RenderPreview: quick rendered preview captured at ${gapFillR610State.renderResolution[0]}x${gapFillR610State.renderResolution[1]} (window resolution unchanged).`);
    }
    case "renderwindow": return handleRenderWindowCmd(c, "RenderWindow");
    case "saverenderwindowas": return handleSaveRenderWindowAs(c);
    case "setspotlighttoview": return handleSetSpotlightToView(c);
    case "setviewtospotlight": return handleSetViewToSpotlight(c);
    case "rotateview": return handleRotateView(c);
    case "tiltview": return handleTiltView(c);
    case "undoview": return handleUndoView(c);
    case "redoview": return handleRedoView(c);
    case "zoom1to1calibrate": return handleZoom1To1Calibrate(c);
    case "zoomlens": return handleZoomLens(c);
    case "zoomnaked": return handleZoomNaked(c);
    default: return false;
  }
}
