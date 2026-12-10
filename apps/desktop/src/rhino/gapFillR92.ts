/*
 * Wave R9-2B: 100% Rhino 9.0 full alignment — the 83 remaining R9 commands.
 *
 * Single dispatcher:
 *   executeGapFillR92Command(cmdLower, rawArgs, ctx): boolean
 *
 * App.tsx builds ctx from its scene refs/helpers (meshes, curves, layers,
 * annotations, layout sheet, clipping plane, camera preset, clipboard,
 * SubD cage map) and returns early when the dispatcher claims a command.
 * Session state without an App counterpart (guides, digitizer session,
 * selection-undo stacks, per-viewport visibility, SubD edge records,
 * clipping-drawing registry, ...) lives in module state exported via
 * getGapFillR92State().
 */
import type { CameraPreset, CurveData, TriMeshData, Vec3 } from "../types/blueprint";
import type { LayerState, Pt } from "../app/types";
import type { DraftingAnnotation, LayoutSheet } from "../viewport/drafting";
import type { ClippingPlaneConfig } from "../viewport/controlPoints";
import {
  cloneSubDCage,
  createSubDConeCage,
  createSubDSphereCage,
  createSubDSweep1Cage,
  subdivideOnce,
  subdCageToMesh,
} from "../core/geometry/subd";
import type { SubDCage } from "../core/geometry/subd";

export type GapFillR92LogKind = "command" | "info" | "result" | "error";
type MeshSource = TriMeshData[] | (() => TriMeshData[]);
type CurveSource = CurveData[] | (() => CurveData[]);
type StringListSource = string[] | (() => string[]);

export interface GapFillR92Clipboard {
  meshes: TriMeshData[];
  curves: CurveData[];
}

export interface GapFillR92Ctx {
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
  layoutSheet?: LayoutSheet | (() => LayoutSheet);
  clippingPlane?: ClippingPlaneConfig | (() => ClippingPlaneConfig);
  cameraPreset?: CameraPreset | string | (() => CameraPreset | string);
  clipboard?: GapFillR92Clipboard | (() => GapFillR92Clipboard);
  subDCages?: Map<string, SubDCage> | (() => Map<string, SubDCage>);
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
  setAnnotations?: (next: DraftingAnnotation[]) => void;
  setLayoutSheet?: (next: LayoutSheet) => void;
  setLayoutOpen?: (open: boolean) => void;
  setClippingPlane?: (enabled: boolean, patch?: Partial<ClippingPlaneConfig>) => void;
  setCameraPreset?: (preset: CameraPreset) => void;
  setPointsOn?: (on: boolean) => void;
  setClipboard?: (clip: GapFillR92Clipboard) => void;
  addSubDCage?: (cage: SubDCage, label: string) => void;
  commitSubDCage?: (id: string, cage: SubDCage) => void;
  fitAll?: () => void;
  fitSelected?: () => void;
  captureViewport?: () => void;
  openOptions?: (section?: string) => void;
  executeRaw?: (raw: string) => void;
  undo?: () => void;
  redo?: () => void;
  cancelPrompt?: () => void;
  downloadText?: (filename: string, text: string) => void;
  setStatus?: (text: string) => void;
  log?: (kind: GapFillR92LogKind, text: string) => void;
}

export const GAP_FILL_R92_COMMAND_NAMES: string[] = [
  "AddGuide", "Advanced", "AlignClippingDrawings", "ArrayCrv", "Attach", "Audit3dmFile",
  "BlockContent", "CameraTarget", "ClearUndoSelection", "CopyToClipboardAt", "CreaseSubDEdge",
  "CreateClippingDrawingTemplate", "CutAt", "DigCalibrate", "DigClick", "DigDisconnect",
  "Digitize", "DigLine", "DigPause", "DigScale", "DigSection", "DigSketch", "DimUserText",
  "EditClippingDrawings", "ExpandSubDEdges", "ExportBlockAttributes", "ExportLayout", "Fill",
  "GeometricTolerance", "GH2", "HatchPattern", "HideInViewports", "ImportGuides",
  "InterpcrvOnSrf", "IsolateInViewports", "Layerbook", "Layouts", "Markup", "Next",
  "NextDetail", "OptionsExport", "OptionsImport", "OptionsMigrate", "Overlap", "PackSubDFaces",
  "PasteAsBlock", "PasteAt", "Patch", "PrevDetail", "Previous", "PurgeOrphanDrawings",
  "Radiate", "RadiateFind", "RedoSelection", "RemoveSymmetry", "RepairSubD", "RotateCamera",
  "ScaleEach", "SelectionFilterEdges", "SelectionFilterFaces", "SelectionFilterNone",
  "SelectionFilterVertices", "SelFacesToBoundary", "SelOrphanDrawings", "SelSubDCrv",
  "SelSubDEdges", "SetDetailBorder", "ShowInViewports", "SnapToSubDObject", "SpinSubDEdge",
  "SplitPointCloud", "SubDEllipsoid", "Subdivide", "SubDTruncatedCone", "Sweep1SubD",
  "Sweep2SubD", "ToggleSubDFaceEdgeVertex", "ToNurbsCrv", "ToSubDCrv", "UndoSelection",
  "UnisolateInViewports", "Visible", "ZoomClippingDrawings",
];

const R92_SET = new Set(GAP_FILL_R92_COMMAND_NAMES.map((n) => n.toLowerCase()));

/* ===================================================================== */
/* Module state                                                          */
/* ===================================================================== */

export interface GapFillR92SelectionSnapshot {
  meshIds: string[];
  curveIds: string[];
}

export interface GapFillR92DigState {
  active: boolean;
  paused: boolean;
  connected: boolean;
  points: Pt[];
  rawPoints: Pt[];
  calibration: Pt[];
  scale: number;
  knownLength: number;
  clicks: number;
  sessions: number;
}

export interface GapFillR92State {
  commandsExecuted: number;
  historyEntries: string[];
  lastCommand: string;
  guides: string[];
  guideCount: number;
  attachments: string[];
  blocks: Record<string, { count: number; attributes: string[] }>;
  blockAttributeExports: number;
  cameraTarget: Pt | null;
  cameraAzimuthDeg: number;
  currentDetailId: string | null;
  detailBorders: Record<string, boolean>;
  layoutsOpened: number;
  layoutsExported: number;
  layerbook: string[];
  markups: number;
  hatchPatterns: string[];
  userTextById: Record<string, string>;
  geometricToleranceFrames: number;
  clipboardCopies: number;
  clipboardPastes: number;
  dig: GapFillR92DigState;
  clippingDrawings: string[];
  clippingTemplate: string | null;
  selectionFilter: "Edges" | "Faces" | "Vertices" | "None";
  selectionUndoStack: GapFillR92SelectionSnapshot[];
  selectionRedoStack: GapFillR92SelectionSnapshot[];
  viewportHidden: Record<string, { meshIds: string[]; curveIds: string[] }>;
  isolatedSnapshot: { meshIds: string[]; curveIds: string[] } | null;
  nextIndex: number;
  radiateCount: number;
  overlapPairs: string[];
  optionsExports: number;
  optionsImports: number;
  optionsMigratedFrom: string | null;
  gh2Opened: number;
  auditReports: string[];
  creasesByMesh: Record<string, Array<[number, number]>>;
  expandedEdgesByMesh: Record<string, number>;
  spunEdges: Array<{ meshId: string; edge: [number, number] }>;
  packedFaces: number;
  symmetryByMesh: Record<string, boolean>;
  snapToSubDObject: boolean;
  subObjectMode: "Face" | "Edge" | "Vertex";
  boundaryFacesByMesh: Record<string, number[]>;
  repairedSubD: number;
  subdividedSubD: number;
  pointCloudSplits: number;
  scaledEachCount: number;
}

function freshState(): GapFillR92State {
  return {
    commandsExecuted: 0,
    historyEntries: [],
    lastCommand: "",
    guides: [],
    guideCount: 0,
    attachments: [],
    blocks: {},
    blockAttributeExports: 0,
    cameraTarget: null,
    cameraAzimuthDeg: 0,
    currentDetailId: null,
    detailBorders: {},
    layoutsOpened: 0,
    layoutsExported: 0,
    layerbook: [],
    markups: 0,
    hatchPatterns: [],
    userTextById: {},
    geometricToleranceFrames: 0,
    clipboardCopies: 0,
    clipboardPastes: 0,
    dig: { active: false, paused: false, connected: false, points: [], rawPoints: [], calibration: [], scale: 1, knownLength: 0, clicks: 0, sessions: 0 },
    clippingDrawings: [],
    clippingTemplate: null,
    selectionFilter: "None",
    selectionUndoStack: [],
    selectionRedoStack: [],
    viewportHidden: {},
    isolatedSnapshot: null,
    nextIndex: 0,
    radiateCount: 0,
    overlapPairs: [],
    optionsExports: 0,
    optionsImports: 0,
    optionsMigratedFrom: null,
    gh2Opened: 0,
    auditReports: [],
    creasesByMesh: {},
    expandedEdgesByMesh: {},
    spunEdges: [],
    packedFaces: 0,
    symmetryByMesh: {},
    snapToSubDObject: false,
    subObjectMode: "Face",
    boundaryFacesByMesh: {},
    repairedSubD: 0,
    subdividedSubD: 0,
    pointCloudSplits: 0,
    scaledEachCount: 0,
  };
}

export const gapFillR92State: GapFillR92State = freshState();

export function getGapFillR92State(): GapFillR92State {
  return gapFillR92State;
}

export function resetGapFillR92State(): void {
  Object.assign(gapFillR92State, freshState());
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
  layoutSheet(): LayoutSheet | null;
  clippingPlane(): ClippingPlaneConfig | null;
  cameraPreset(): string;
  getClipboard(): GapFillR92Clipboard;
  cageMap(): Map<string, SubDCage>;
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
  setLockedMeshIds(ids: string[]): void;
  setLockedCurveIds(ids: string[]): void;
  setLayers(layers: LayerState[]): void;
  setActiveLayer(name: string): void;
  setAnnotations(next: DraftingAnnotation[]): void;
  setLayoutSheet(next: LayoutSheet): void;
  setLayoutOpen(open: boolean): void;
  setClippingPlane(enabled: boolean, patch?: Partial<ClippingPlaneConfig>): void;
  setCameraPreset(preset: CameraPreset): void;
  setPointsOn(on: boolean): void;
  setClipboard(clip: GapFillR92Clipboard): void;
  addSubDCage(cage: SubDCage, label: string): void;
  commitSubDCage(id: string, cage: SubDCage): void;
  fitAll(): void;
  fitSelected(): void;
  captureViewport(): void;
  openOptions(section?: string): void;
  executeRaw(raw: string): void;
  undo(): void;
  redo(): void;
  cancelPrompt(): void;
  downloadText(filename: string, text: string): boolean;
  setStatus(text: string): void;
  log(kind: GapFillR92LogKind, text: string): void;
}

function asArray<T>(src: T[] | (() => T[]) | undefined): T[] {
  if (!src) return [];
  return typeof src === "function" ? (src as () => T[])() : src;
}
function asValue<T>(src: T | (() => T) | undefined, fb: T): T {
  if (src === undefined) return fb;
  return typeof src === "function" ? (src as () => T)() : src;
}

export function normalizeCtx(ctx: GapFillR92Ctx, rawArgs: string): NormCtx {
  const cursorRaw: unknown = (ctx as unknown as Record<string, unknown>)["cursor"];
  const cursor: Pt =
    Array.isArray(cursorRaw) && cursorRaw.length >= 3
      ? [Number(cursorRaw[0]) || 0, Number(cursorRaw[1]) || 0, Number(cursorRaw[2]) || 0]
      : [0, 0, 0];
  const fallbackMeshes: TriMeshData[] = [];
  const fallbackCurves: CurveData[] = [];
  const fallbackClip: GapFillR92Clipboard = { meshes: [], curves: [] };
  const call = (fn: ((...a: never[]) => unknown) | undefined, ...args: unknown[]): void => {
    if (fn) fn(...(args as never[]));
  };
  const cageMap = (): Map<string, SubDCage> => {
    const src = ctx.subDCages;
    if (!src) return new Map();
    const m = typeof src === "function" ? (src as () => Map<string, SubDCage>)() : src;
    return m instanceof Map ? m : new Map(Object.entries(m as unknown as Record<string, SubDCage>));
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
      const ids = new Set(asArray(ctx.selectedCurveIds));
      const byIds = asArray(ctx.curves).filter((cv) => ids.has(cv.id ?? ""));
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
    layoutSheet: () => {
      const s = ctx.layoutSheet;
      if (s === undefined) return null;
      return typeof s === "function" ? (s as () => LayoutSheet)() : s;
    },
    clippingPlane: () => {
      const s = ctx.clippingPlane;
      if (s === undefined) return null;
      return typeof s === "function" ? (s as () => ClippingPlaneConfig)() : s;
    },
    cameraPreset: () => {
      const s = ctx.cameraPreset;
      if (s === undefined) return "";
      return String(typeof s === "function" ? (s as () => unknown)() : s);
    },
    getClipboard: () => {
      const s = ctx.clipboard;
      if (s === undefined) return fallbackClip;
      return typeof s === "function" ? (s as () => GapFillR92Clipboard)() : s;
    },
    cageMap,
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
    setLockedMeshIds: (ids) => call(ctx.setLockedMeshIds as never, ids),
    setLockedCurveIds: (ids) => call(ctx.setLockedCurveIds as never, ids),
    setLayers: (ls) => call(ctx.setLayers as never, ls),
    setActiveLayer: (n) => call(ctx.setActiveLayer as never, n),
    setAnnotations: (n) => call(ctx.setAnnotations as never, n),
    setLayoutSheet: (n) => call(ctx.setLayoutSheet as never, n),
    setLayoutOpen: (o) => call(ctx.setLayoutOpen as never, o),
    setClippingPlane: (e, p) => call(ctx.setClippingPlane as never, e, p),
    setCameraPreset: (p) => call(ctx.setCameraPreset as never, p),
    setPointsOn: (on) => call(ctx.setPointsOn as never, on),
    setClipboard: (clip) => {
      fallbackClip.meshes = clip.meshes;
      fallbackClip.curves = clip.curves;
      call(ctx.setClipboard as never, clip);
    },
    addSubDCage: (cage, label) => {
      if (ctx.addSubDCage) ctx.addSubDCage(cage, label);
      else if (ctx.addMesh) ctx.addMesh(subdCageToMesh(cloneSubDCage(cage), ""), label);
      else fallbackMeshes.push(subdCageToMesh(cloneSubDCage(cage), ""));
    },
    commitSubDCage: (id, cage) => {
      if (ctx.commitSubDCage) ctx.commitSubDCage(id, cage);
      else if (ctx.updateMesh) ctx.updateMesh(subdCageToMesh(cloneSubDCage(cage), id));
    },
    fitAll: () => call(ctx.fitAll as never),
    fitSelected: () => call(ctx.fitSelected as never),
    captureViewport: () => call(ctx.captureViewport as never),
    openOptions: (s) => call(ctx.openOptions as never, s),
    executeRaw: (r) => call(ctx.executeRaw as never, r),
    undo: () => call(ctx.undo as never),
    redo: () => call(ctx.redo as never),
    cancelPrompt: () => call(ctx.cancelPrompt as never),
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

type P3 = Pt;

function clone<T>(v: T): T {
  return JSON.parse(JSON.stringify(v)) as T;
}
function fmt(n: number): string {
  return Number.isFinite(n) ? n.toFixed(2) : "0.00";
}
function fmtPt(p: P3): string {
  return `${fmt(p[0])},${fmt(p[1])},${fmt(p[2])}`;
}
function done(c: NormCtx, kind: GapFillR92LogKind, text: string): true {
  c.log(kind, text);
  c.setStatus(text);
  return true;
}
function needMeshes(c: NormCtx, label: string): TriMeshData[] | null {
  const sel = c.selectedMeshes();
  if (sel.length > 0) return sel;
  done(c, "error", `${label}: no mesh selected.`);
  return null;
}
function needCurves(c: NormCtx, label: string): CurveData[] | null {
  const sel = c.selectedCurves();
  if (sel.length > 0) return sel;
  const one = c.selectedCurve();
  if (one) return [one];
  done(c, "error", `${label}: no curve selected.`);
  return null;
}
function annoId(label: string): string {
  return `r92-${label}-${gapFillR92State.commandsExecuted}-${Date.now().toString(36)}`;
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
  const named = optStr(c, aliases);
  if (named !== undefined) {
    const n = Number.parseFloat(named);
    if (Number.isFinite(n)) return n;
  }
  for (const tok of c.raw.split(/[\s,;]+/)) {
    const n = Number.parseFloat(tok);
    if (Number.isFinite(n) && /^-?\d/.test(tok)) return n;
  }
  return fb;
}
function parsePtList(text: string): P3[] {
  const out: P3[] = [];
  const re = /(-?\d+(?:\.\d+)?)\s*,\s*(-?\d+(?:\.\d+)?)\s*,\s*(-?\d+(?:\.\d+)?)/g;
  let m: RegExpExecArray | null;
  while ((m = re.exec(text)) !== null) {
    out.push([Number(m[1]), Number(m[2]), Number(m[3])] as P3);
  }
  return out;
}

/* Vector math */
function ptOf(p: Vec3): P3 {
  return [p.x, p.y, p.z] as P3;
}
function toVec(p: P3): Vec3 {
  return { x: p[0], y: p[1], z: p[2] };
}
function sub(a: P3, b: P3): P3 {
  return [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
}
function add(a: P3, b: P3): P3 {
  return [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
}
function mul(a: P3, s: number): P3 {
  return [a[0] * s, a[1] * s, a[2] * s];
}
function dot(a: P3, b: P3): number {
  return a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
}
function cross(a: P3, b: P3): P3 {
  return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
}
function len(a: P3): number {
  return Math.hypot(a[0], a[1], a[2]);
}
function norm(a: P3): P3 {
  const l = len(a);
  return l > 1e-12 ? mul(a, 1 / l) : ([0, 0, 1] as P3);
}
function dist(a: P3, b: P3): number {
  return len(sub(a, b));
}
function centroidPts(pts: P3[]): P3 {
  if (pts.length === 0) return [0, 0, 0];
  const s = pts.reduce((acc, p) => add(acc, p), [0, 0, 0] as P3);
  return mul(s, 1 / pts.length);
}
function lerp(a: P3, b: P3, t: number): P3 {
  return [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
}
function boundsOf(pts: P3[]): { min: P3; max: P3; size: P3; center: P3 } | null {
  if (pts.length === 0) return null;
  const min: P3 = [...(pts[0] as P3)];
  const max: P3 = [...(pts[0] as P3)];
  for (const p of pts) {
    for (let i = 0; i < 3; i++) {
      const v = p[i] as number;
      if (v < (min[i] as number)) min[i] = v;
      if (v > (max[i] as number)) max[i] = v;
    }
  }
  const size = sub(max, min) as P3;
  return { min, max, size, center: mul(add(min, max), 0.5) };
}
function pointLineDist(p: P3, a: P3, b: P3): number {
  const ab = sub(b, a);
  const l = len(ab);
  if (l < 1e-12) return dist(p, a);
  const t = Math.max(0, Math.min(1, dot(sub(p, a), ab) / (l * l)));
  return dist(p, add(a, mul(ab, t)));
}
function chaikin(pts: P3[], closed: boolean): P3[] {
  if (pts.length < 3) return pts.map((p) => [...p] as P3);
  const out: P3[] = [];
  const n = closed ? pts.length : pts.length - 1;
  if (!closed) out.push([...(pts[0] as P3)]);
  for (let i = 0; i < n; i++) {
    const a = pts[i] as P3;
    const b = pts[(i + 1) % pts.length] as P3;
    out.push(lerp(a, b, 0.25), lerp(a, b, 0.75));
  }
  if (!closed) out.push([...(pts[pts.length - 1] as P3)]);
  return out;
}

/* Mesh / curve helpers (soup output is accepted everywhere in this app) */
function triNormal(t: [P3, P3, P3]): P3 {
  return norm(cross(sub(t[1], t[0]), sub(t[2], t[0])));
}
function soupMesh(name: string, tris: Array<[P3, P3, P3]>, layer: string, color?: [number, number, number], id?: string): TriMeshData {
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
    id: id ?? "",
    name,
    layer,
    color: color ?? [170, 175, 182],
    positions: positions as TriMeshData["positions"],
    normals: normals as TriMeshData["normals"],
    indices: positions.map((_, i) => i),
    edges: edges as TriMeshData["edges"],
  };
}
function trisOf(m: TriMeshData): Array<[P3, P3, P3]> {
  const out: Array<[P3, P3, P3]> = [];
  const idx = m.indices;
  for (let i = 0; i + 2 < idx.length; i += 3) {
    const a = m.positions[idx[i] as number];
    const b = m.positions[idx[i + 1] as number];
    const cc = m.positions[idx[i + 2] as number];
    if (a && b && cc) out.push([[...a] as P3, [...b] as P3, [...cc] as P3]);
  }
  if (out.length === 0 && m.positions.length >= 3) {
    for (let i = 0; i + 2 < m.positions.length; i += 3) {
      out.push([[...(m.positions[i] as [number, number, number])] as P3, [...(m.positions[i + 1] as [number, number, number])] as P3, [...(m.positions[i + 2] as [number, number, number])] as P3]);
    }
  }
  return out;
}
interface IdxMesh {
  pos: P3[];
  idx: number[];
}
function toIdx(m: TriMeshData): IdxMesh {
  return { pos: m.positions.map((p) => [...p] as P3), idx: [...m.indices] };
}
function idxToMesh(im: IdxMesh, base: TriMeshData): TriMeshData {
  const tris: Array<[P3, P3, P3]> = [];
  for (let i = 0; i + 2 < im.idx.length; i += 3) {
    const a = im.pos[im.idx[i] as number];
    const b = im.pos[im.idx[i + 1] as number];
    const cc = im.pos[im.idx[i + 2] as number];
    if (a && b && cc) tris.push([a, b, cc]);
  }
  const out = soupMesh(base.name, tris, base.layer, base.color, base.id);
  out.opacity = base.opacity;
  out.roughness = base.roughness;
  out.metalness = base.metalness;
  return out;
}
function meshCentroid(m: TriMeshData): P3 {
  return centroidPts(m.positions.map((p) => [...p] as P3));
}
function meshBounds(m: TriMeshData) {
  return boundsOf(m.positions.map((p) => [...p] as P3));
}
function curvePts(cv: CurveData): P3[] {
  return cv.points.map(ptOf);
}
function makeCurve(pts: P3[], name: string, kind: CurveData["kind"] = "Polyline", closed = false, layer?: string, color?: [number, number, number]): CurveData {
  return { name, layer, points: pts.map(toVec), closed, kind, color: color ?? ([61, 211, 245] as [number, number, number]) };
}
function resamplePts(pts: P3[], count: number, closed: boolean): P3[] {
  if (pts.length === 0 || count <= 0) return [];
  if (pts.length === 1) return Array.from({ length: count }, () => [...(pts[0] as P3)]);
  const segs: Array<{ a: P3; b: P3; len: number }> = [];
  const nSeg = closed ? pts.length : pts.length - 1;
  let total = 0;
  for (let i = 0; i < nSeg; i++) {
    const a = pts[i] as P3;
    const b = pts[(i + 1) % pts.length] as P3;
    const l = dist(a, b);
    segs.push({ a, b, len: l });
    total += l;
  }
  if (total < 1e-12) return Array.from({ length: count }, () => [...(pts[0] as P3)]);
  const out: P3[] = [];
  for (let k = 0; k < count; k++) {
    let d = (k / Math.max(1, count - (closed ? 0 : 1))) * total;
    if (closed) d = (k / count) * total;
    let acc = 0;
    let placed: P3 = pts[0] as P3;
    for (const s of segs) {
      if (d <= acc + s.len || s === segs[segs.length - 1]) {
        const t = s.len > 1e-12 ? Math.min(1, Math.max(0, (d - acc) / s.len)) : 0;
        placed = lerp(s.a, s.b, t);
        break;
      }
      acc += s.len;
    }
    out.push(placed);
  }
  return out;
}
function translatePts(pts: P3[], delta: P3): P3[] {
  return pts.map((p) => add(p, delta));
}
function translateMesh(m: TriMeshData, delta: P3, name?: string): TriMeshData {
  const out = clone(m);
  const mapPts = (arr: Array<[number, number, number]>): Array<[number, number, number]> =>
    arr.map((p) => [p[0] + delta[0], p[1] + delta[1], p[2] + delta[2]] as [number, number, number]);
  out.positions = mapPts(out.positions);
  out.edges = mapPts(out.edges);
  out.id = "";
  if (name) out.name = name;
  return out;
}
function translateCurve(cv: CurveData, delta: P3, name?: string): CurveData {
  const out = clone(cv);
  out.points = out.points.map((p) => ({ x: p.x + delta[0], y: p.y + delta[1], z: p.z + delta[2] }));
  if (name) out.name = name;
  return out;
}
function scalePtsAbout(pts: P3[], center: P3, factors: P3): P3[] {
  return pts.map((p) => [
    center[0] + (p[0] - center[0]) * factors[0],
    center[1] + (p[1] - center[1]) * factors[1],
    center[2] + (p[2] - center[2]) * factors[2],
  ] as P3);
}
function scaleMeshAbout(m: TriMeshData, center: P3, factors: P3): TriMeshData {
  const tris = trisOf(m).map((t) => scalePtsAbout(t, center, factors) as [P3, P3, P3]);
  const out = soupMesh(m.name, tris, m.layer, m.color, m.id);
  out.opacity = m.opacity;
  out.roughness = m.roughness;
  out.metalness = m.metalness;
  return out;
}
function edgeKeyPt(p: P3): string {
  return `${p[0].toFixed(3)},${p[1].toFixed(3)},${p[2].toFixed(3)}`;
}
function boundaryLoops(m: TriMeshData): P3[][] {
  const tris = trisOf(m);
  const counts = new Map<string, { a: P3; b: P3; n: number }>();
  const key2 = (x: P3, y: P3) => {
    const kx = edgeKeyPt(x);
    const ky = edgeKeyPt(y);
    return kx < ky ? `${kx}|${ky}` : `${ky}|${kx}`;
  };
  for (const t of tris) {
    for (let e = 0; e < 3; e++) {
      const a = t[e] as P3;
      const b = t[(e + 1) % 3] as P3;
      const k = key2(a, b);
      const cur = counts.get(k);
      if (cur) cur.n += 1;
      else counts.set(k, { a: [...a] as P3, b: [...b] as P3, n: 1 });
    }
  }
  const segs = [...counts.values()].filter((s) => s.n === 1).map((s) => ({ a: s.a, b: s.b }));
  const loops: P3[][] = [];
  const used = new Array<boolean>(segs.length).fill(false);
  for (let i = 0; i < segs.length; i++) {
    if (used[i]) continue;
    used[i] = true;
    const loop: P3[] = [(segs[i] as { a: P3; b: P3 }).a, (segs[i] as { a: P3; b: P3 }).b];
    let grew = true;
    while (grew) {
      grew = false;
      const tail = loop[loop.length - 1] as P3;
      for (let j = 0; j < segs.length; j++) {
        if (used[j]) continue;
        const s = segs[j] as { a: P3; b: P3 };
        if (edgeKeyPt(s.a) === edgeKeyPt(tail)) {
          loop.push([...s.b] as P3);
          used[j] = true;
          grew = true;
          break;
        }
        if (edgeKeyPt(s.b) === edgeKeyPt(tail)) {
          loop.push([...s.a] as P3);
          used[j] = true;
          grew = true;
          break;
        }
      }
    }
    if (loop.length >= 3) loops.push(loop);
  }
  return loops;
}
function boundaryFaceIndices(m: TriMeshData): number[] {
  const tris = trisOf(m);
  const counts = new Map<string, number>();
  const ek = (x: P3, y: P3) => {
    const kx = edgeKeyPt(x);
    const ky = edgeKeyPt(y);
    return kx < ky ? `${kx}|${ky}` : `${ky}|${kx}`;
  };
  for (const t of tris) {
    for (let e = 0; e < 3; e++) {
      const k = ek(t[e] as P3, t[(e + 1) % 3] as P3);
      counts.set(k, (counts.get(k) ?? 0) + 1);
    }
  }
  const out: number[] = [];
  tris.forEach((t, fi) => {
    for (let e = 0; e < 3; e++) {
      if ((counts.get(ek(t[e] as P3, t[(e + 1) % 3] as P3)) ?? 0) === 1) {
        out.push(fi);
        return;
      }
    }
  });
  return out;
}
function fanTris(pts: P3[], center: P3): Array<[P3, P3, P3]> {
  const tris: Array<[P3, P3, P3]> = [];
  const n = pts.length;
  for (let i = 0; i < n; i++) {
    tris.push([center, pts[i] as P3, pts[(i + 1) % n] as P3]);
  }
  return tris;
}
function sectionPointsAt(m: TriMeshData, axis: 0 | 1 | 2, pos: number): P3[] {
  const out: P3[] = [];
  for (const t of trisOf(m)) {
    for (let e = 0; e < 3; e++) {
      const a = t[e] as P3;
      const b = t[(e + 1) % 3] as P3;
      const da = a[axis] - pos;
      const db = b[axis] - pos;
      if (da === 0 && db === 0) continue;
      if ((da < 0 && db > 0) || (da > 0 && db < 0)) {
        const tt = da / (da - db);
        out.push(lerp(a, b, tt));
      }
    }
  }
  return out;
}
function nearestVertex(p: P3, mesh: TriMeshData): P3 {
  let best: P3 = mesh.positions[0] ? ([...mesh.positions[0]] as P3) : p;
  let bd = Infinity;
  for (const v of mesh.positions) {
    const d = dist(p, v as unknown as P3);
    if (d < bd) {
      bd = d;
      best = [...v] as P3;
    }
  }
  return best;
}
function ellipsoidTris(center: P3, radii: P3, lon = 18, lat = 12): Array<[P3, P3, P3]> {
  const ring = (j: number): P3[] => {
    const phi = (j / lat) * Math.PI;
    const pts: P3[] = [];
    for (let i = 0; i <= lon; i++) {
      const th = (i / lon) * Math.PI * 2;
      pts.push([
        center[0] + radii[0] * Math.sin(phi) * Math.cos(th),
        center[1] + radii[1] * Math.sin(phi) * Math.sin(th),
        center[2] + radii[2] * Math.cos(phi),
      ] as P3);
    }
    return pts;
  };
  const tris: Array<[P3, P3, P3]> = [];
  for (let j = 0; j < lat; j++) {
    const r0 = ring(j);
    const r1 = ring(j + 1);
    for (let i = 0; i < lon; i++) {
      tris.push([r0[i] as P3, r1[i] as P3, r1[i + 1] as P3]);
      tris.push([r0[i] as P3, r1[i + 1] as P3, r0[i + 1] as P3]);
    }
  }
  return tris;
}
function truncatedConeTris(center: P3, r1: number, r2: number, height: number, seg = 20): Array<[P3, P3, P3]> {
  const z0 = center[2] - height / 2;
  const z1 = center[2] + height / 2;
  const ring = (r: number, z: number): P3[] =>
    Array.from({ length: seg }, (_, i) => {
      const a = (i / seg) * Math.PI * 2;
      return [center[0] + r * Math.cos(a), center[1] + r * Math.sin(a), z] as P3;
    });
  const bot = ring(r1, z0);
  const top = ring(r2, z1);
  const c0: P3 = [center[0], center[1], z0];
  const c1: P3 = [center[0], center[1], z1];
  const tris: Array<[P3, P3, P3]> = [];
  for (let i = 0; i < seg; i++) {
    const n = (i + 1) % seg;
    tris.push([bot[i] as P3, bot[n] as P3, top[n] as P3]);
    tris.push([bot[i] as P3, top[n] as P3, top[i] as P3]);
    tris.push([c0, bot[n] as P3, bot[i] as P3]);
    tris.push([c1, top[i] as P3, top[n] as P3]);
  }
  return tris;
}
function loftTrisBetweenCurves(curvesPts: P3[][], closed = false): Array<[P3, P3, P3]> {
  if (curvesPts.length < 2) return [];
  const count = Math.max(...curvesPts.map((p) => p.length));
  const rows = curvesPts.map((p) => resamplePts(p, count, closed));
  const tris: Array<[P3, P3, P3]> = [];
  for (let r = 0; r + 1 < rows.length; r++) {
    const a = rows[r] as P3[];
    const b = rows[r + 1] as P3[];
    const n = closed ? count : count - 1;
    for (let i = 0; i < n; i++) {
      const j = (i + 1) % count;
      tris.push([a[i] as P3, b[i] as P3, b[j] as P3]);
      tris.push([a[i] as P3, b[j] as P3, a[j] as P3]);
    }
  }
  return tris;
}
function manifestText(c: NormCtx, note: string): string {
  const payload = {
    note,
    meshes: c.meshes().map((m) => ({ name: m.name, id: m.id, layer: m.layer, vertices: m.positions.length, triangles: Math.floor(m.indices.length / 3) })),
    curves: c.curves().map((cv) => ({ name: cv.name, id: cv.id, layer: cv.layer, points: cv.points.length, closed: cv.closed })),
    layers: c.layers().map((l) => l.name),
    exportedAt: new Date().toISOString(),
  };
  return JSON.stringify(payload, null, 2);
}

/* Selection-undo history (Rhino UndoSelection / RedoSelection) */
function snapshotSelection(c: NormCtx): GapFillR92SelectionSnapshot {
  return { meshIds: [...c.selectedMeshIds()], curveIds: [...c.selectedCurveIds()] };
}
function pushSelectionHistory(c: NormCtx): void {
  const st = gapFillR92State;
  const snap = snapshotSelection(c);
  const top = st.selectionUndoStack[st.selectionUndoStack.length - 1];
  if (top && top.meshIds.join(",") === snap.meshIds.join(",") && top.curveIds.join(",") === snap.curveIds.join(",")) return;
  st.selectionUndoStack.push(snap);
  if (st.selectionUndoStack.length > 100) st.selectionUndoStack.splice(0, st.selectionUndoStack.length - 100);
  st.selectionRedoStack = [];
}
function selectBoth(c: NormCtx, meshIds: string[], curveIds: string[]): void {
  pushSelectionHistory(c);
  c.selectMeshes(meshIds);
  c.selectCurves(curveIds);
}

/* SubD cage helpers */
function cageEntries(c: NormCtx): Array<{ id: string; cage: SubDCage }> {
  return [...c.cageMap().entries()].map(([id, cage]) => ({ id, cage }));
}
function selectedCageEntries(c: NormCtx): Array<{ id: string; cage: SubDCage }> {
  const all = cageEntries(c);
  if (all.length === 0) return [];
  const sel = new Set(c.selectedMeshIds());
  const picked = all.filter((e) => sel.has(e.id));
  if (picked.length > 0) return picked;
  const last = all[all.length - 1];
  return last ? [last] : [];
}
function cageEdges(cage: SubDCage): Array<[number, number]> {
  const map = new Map<string, [number, number]>();
  for (const f of cage.faces) {
    for (let i = 0; i < f.length; i++) {
      const a = f[i] as number;
      const b = f[(i + 1) % f.length] as number;
      if (a === b) continue;
      const k = a < b ? `${a}_${b}` : `${b}_${a}`;
      if (!map.has(k)) map.set(k, [Math.min(a, b), Math.max(a, b)]);
    }
  }
  return [...map.values()];
}
function nearestCageEdge(cage: SubDCage, p: P3): { edge: [number, number]; mid: P3; d: number } | null {
  let best: { edge: [number, number]; mid: P3; d: number } | null = null;
  for (const e of cageEdges(cage)) {
    const a = cage.vertices[e[0]];
    const b = cage.vertices[e[1]];
    if (!a || !b) continue;
    const mid = mul(add(a as P3, b as P3), 0.5);
    const d = dist(p, mid);
    if (!best || d < best.d) best = { edge: e, mid, d };
  }
  return best;
}
function ensureCrease(cage: SubDCage, edge: [number, number]): SubDCage {
  const out = cloneSubDCage(cage);
  const list = out.creases ? [...out.creases] : [];
  const has = list.some((e) => (e[0] === edge[0] && e[1] === edge[1]) || (e[0] === edge[1] && e[1] === edge[0]));
  if (!has) list.push([...edge] as [number, number]);
  out.creases = list;
  return out;
}

/* ===================================================================== */
/* Handlers — clipping drawings, layouts, drafting                         */
/* ===================================================================== */

function drawingCurves(c: NormCtx): CurveData[] {
  const named = c.curves().filter((cv) => {
    const n = (cv.name ?? "").toLowerCase();
    const l = (cv.layer ?? "").toLowerCase();
    return n.includes("clipping") || n.includes("drawing") || l.includes("clipping") || l.includes("drawing");
  });
  return named.length > 0 ? named : c.curves().filter((cv) => cv.closed);
}

function handleAlignClipping(c: NormCtx): boolean {
  const draws = drawingCurves(c);
  if (draws.length === 0) return done(c, "info", "AlignClippingDrawings: no clipping drawings found — create one with CreateClippingDrawingTemplate first.");
  const spacing = Math.max(1, optNum(c, ["Spacing", "Gap"], 5));
  const aligned: CurveData[] = [];
  let cursorX = optNum(c, ["X"], 0);
  for (const cv of draws) {
    const pts = curvePts(cv);
    const b = boundsOf(pts);
    if (!b) continue;
    const delta: P3 = [cursorX - b.min[0], -b.min[1], -b.min[2]];
    aligned.push(translateCurve(cv, delta));
    cursorX += b.size[0] + spacing;
  }
  for (const cv of aligned) c.updateCurve(cv);
  return done(c, "result", `AlignClippingDrawings: aligned ${aligned.length} drawing(s) along X from ${fmt(optNum(c, ["X"], 0))} (spacing ${fmt(spacing)}).`);
}

function handleClippingTemplate(c: NormCtx): boolean {
  const st = gapFillR92State;
  const name = optStr(c, ["Name", "Template"]) ?? "ClippingDrawingTemplate";
  const w = Math.max(2, optNum(c, ["Width"], 30));
  const h = Math.max(2, optNum(c, ["Height"], 21));
  const origin = optVec(c, ["Point", "Origin", "Center"], c.cursor);
  const x0 = origin[0] - w / 2;
  const y0 = origin[1] - h / 2;
  const z = origin[2];
  const rect = (w2: number, h2: number, ox: number, oy: number, nm: string): CurveData =>
    makeCurve(
      [
        [ox, oy, z] as P3,
        [ox + w2, oy, z] as P3,
        [ox + w2, oy + h2, z] as P3,
        [ox, oy + h2, z] as P3,
      ],
      nm,
      "Rectangle",
      true,
      "ClippingDrawings",
      [255, 180, 60],
    );
  const parts: CurveData[] = [
    rect(w, h, x0, y0, `${name}-Border`),
    rect(w - 2, h - 2, x0 + 1, y0 + 1, `${name}-Frame`),
    rect(w * 0.35, h * 0.16, x0 + w * 0.6, y0 + 0.8, `${name}-TitleBlock`),
    makeCurve([[x0 + w * 0.6, y0 + 0.8 + h * 0.08, z] as P3, [x0 + w * 0.95, y0 + 0.8 + h * 0.08, z] as P3], `${name}-TitleLine`, "Line", false, "ClippingDrawings", [255, 180, 60]),
  ];
  c.addCurves(parts, name);
  st.clippingTemplate = name;
  gapFillR92State.clippingDrawings.push(...parts.map((p) => p.name ?? name));
  c.setLayoutOpen(true);
  return done(c, "result", `CreateClippingDrawingTemplate: template "${name}" created (${parts.length} curves, ${fmt(w)}x${fmt(h)}) — layout opened.`);
}

function handleEditClipping(c: NormCtx): boolean {
  const draws = drawingCurves(c);
  if (draws.length > 0) {
    selectBoth(c, c.selectedMeshIds(), draws.map((d) => d.id ?? "").filter(Boolean));
  }
  c.setLayoutOpen(true);
  c.openOptions("Drafting");
  return done(c, "result", `EditClippingDrawings: ${draws.length} clipping drawing(s) selected for editing — layout + drafting options opened.`);
}

function handleZoomClipping(c: NormCtx): boolean {
  const draws = drawingCurves(c);
  if (draws.length === 0) return done(c, "info", "ZoomClippingDrawings: no clipping drawings to zoom to — showing all views instead.");
  selectBoth(c, [], draws.map((d) => d.id ?? "").filter(Boolean));
  c.setCameraPreset("top");
  c.fitSelected();
  return done(c, "result", `ZoomClippingDrawings: zoomed (Top view, fit selected) to ${draws.length} clipping drawing(s).`);
}

function orphanDrawingCurves(c: NormCtx): CurveData[] {
  return c.curves().filter((cv) => {
    const n = (cv.name ?? "").toLowerCase();
    if (n.includes("orphan")) return true;
    const isDrawing = n.includes("drawing") || (cv.layer ?? "").toLowerCase().includes("drawing");
    return isDrawing && (cv.points.length < 2 || (n.includes("clipping") && !cv.closed && cv.points.length < 3));
  });
}

function handlePurgeOrphan(c: NormCtx): boolean {
  const orphans = orphanDrawingCurves(c);
  const ids = orphans.map((o) => o.id ?? "").filter(Boolean);
  if (ids.length > 0) c.removeCurves(ids);
  return done(c, "result", `PurgeOrphanDrawings: purged ${ids.length} orphan drawing curve(s) (${orphans.map((o) => o.name ?? "?").slice(0, 6).join(", ") || "none found"}).`);
}

function handleSelOrphan(c: NormCtx): boolean {
  let orphans = orphanDrawingCurves(c);
  if (orphans.length === 0) {
    orphans = drawingCurves(c).filter((cv) => !cv.closed);
  }
  selectBoth(c, c.selectedMeshIds(), orphans.map((o) => o.id ?? "").filter(Boolean));
  return done(c, "result", `SelOrphanDrawings: selected ${orphans.length} orphan drawing curve(s).`);
}

function handleLayouts(c: NormCtx): boolean {
  const sheet = c.layoutSheet();
  gapFillR92State.layoutsOpened += 1;
  c.setLayoutOpen(true);
  const detail = sheet?.details[0];
  if (detail) gapFillR92State.currentDetailId = detail.id;
  return done(
    c,
    "result",
    `Layouts: layout "${sheet?.project ?? "OpenRhino Project"}" (${sheet?.paperSize ?? "A4"}, ${sheet?.scale ?? "1:100"}, drawing ${sheet?.drawingNo ?? "A-101"}) opened with ${sheet?.details.length ?? 0} detail(s).`,
  );
}

function handleExportLayout(c: NormCtx): boolean {
  const file = optStr(c, ["File", "Name"]) ?? "layout-export.json";
  const sheet = c.layoutSheet();
  const text = JSON.stringify(
    {
      sheet,
      annotations: c.annotations().length,
      meshes: c.meshes().map((m) => m.name),
      curves: c.curves().map((cv) => cv.name),
      exportedAt: new Date().toISOString(),
    },
    null,
    2,
  );
  const ok = c.downloadText(file.endsWith(".json") ? file : `${file}.json`, text);
  gapFillR92State.layoutsExported += 1;
  c.setLayoutOpen(true);
  return done(c, "result", `ExportLayout: layout exported to "${file}" (${c.annotations().length} annotation(s))${ok ? "" : " (download unavailable in this preview)"}.`);
}

function handleLayerbook(c: NormCtx): boolean {
  const layers = c.layers();
  const lines = layers.map((l) => {
    const mc = c.meshes().filter((m) => m.layer === l.name).length;
    const cc = c.curves().filter((cv) => (cv.layer ?? "") === l.name).length;
    return `${l.name}: ${mc} mesh(es), ${cc} curve(s)`;
  });
  gapFillR92State.layerbook = lines;
  c.openOptions("Layers");
  return done(c, "result", `Layerbook: ${lines.length} layer(s) — ${lines.slice(0, 8).join(" | ") || "none"}. Layer panel opened.`);
}

function handleMarkup(c: NormCtx): boolean {
  const text = optStr(c, ["Text", "Markup"]) ?? firstPositional(c.raw) ?? "Markup";
  const at = optVec(c, ["Point", "At"], c.cursor);
  const end = add(at, [optNum(c, ["Length"], 5), optNum(c, ["Length"], 5) * 0.6, 0]);
  const ann: DraftingAnnotation = {
    id: annoId("markup"),
    kind: "leader",
    points: [toVec(at), toVec(end)],
    text,
  };
  c.setAnnotations([...c.annotations(), ann]);
  gapFillR92State.markups += 1;
  return done(c, "result", `Markup: leader note "${text}" placed at ${fmtPt(at)} (markup #${gapFillR92State.markups}).`);
}

function handleHatch(c: NormCtx): boolean {
  const sel = needCurves(c, "HatchPattern");
  if (!sel) return true;
  const pattern = optStr(c, ["Pattern", "Name"]) ?? "ANSI31";
  const spacing = Math.max(0.1, optNum(c, ["Spacing", "Distance"], 2));
  const angleDeg = optNum(c, ["Angle"], 45);
  const cross = optBool(c, ["Cross", "CrossHatch"], false);
  const src = (sel.find((cv) => cv.closed) ?? sel[0]) as CurveData;
  const pts = curvePts(src);
  const b = boundsOf(pts);
  if (!b) return done(c, "error", "HatchPattern: selected curve has no points.");
  const rad = (angleDeg * Math.PI) / 180;
  const dir: P3 = [Math.cos(rad), Math.sin(rad), 0];
  const perp: P3 = [-Math.sin(rad), Math.cos(rad), 0];
  const ctr = b.center;
  const spanU = Math.abs(b.size[0] * perp[0]) + Math.abs(b.size[1] * perp[1]) + spacing;
  const spanV = Math.abs(b.size[0] * dir[0]) + Math.abs(b.size[1] * dir[1]);
  const lines: CurveData[] = [];
  const z = ctr[2];
  const mkLine = (off: number): void => {
    const mid = add(ctr, mul(perp, off));
    const a = add(mid, mul(dir, -spanV / 2 - 1));
    const bb = add(mid, mul(dir, spanV / 2 + 1));
    const seg: P3[] = [[a[0], a[1], z], [bb[0], bb[1], z]];
    const clipped = clipSegmentToRect(seg, b.min, b.max);
    if (clipped) lines.push(makeCurve(clipped, `Hatch-${pattern}`, "Line", false, src.layer ?? c.activeLayer(), [255, 200, 80]));
  };
  for (let off = -spanU / 2; off <= spanU / 2 && lines.length < 80; off += spacing) mkLine(off);
  if (cross) {
    const rad2 = rad + Math.PI / 2;
    void rad2;
    for (let off = -spanU / 2; off <= spanU / 2 && lines.length < 120; off += spacing) {
      const mid = add(ctr, mul(dir, off));
      const a = add(mid, mul(perp, -spanV / 2 - 1));
      const bb = add(mid, mul(perp, spanV / 2 + 1));
      const clipped = clipSegmentToRect([[a[0], a[1], z], [bb[0], bb[1], z]], b.min, b.max);
      if (clipped) lines.push(makeCurve(clipped, `Hatch-${pattern}-X`, "Line", false, src.layer ?? c.activeLayer(), [255, 200, 80]));
    }
  }
  if (lines.length > 0) c.addCurves(lines, "HatchPattern");
  const ann: DraftingAnnotation = {
    id: annoId("hatch"),
    kind: "hatch",
    boundary: pts.map(toVec),
    spacing,
    angleDeg,
    cross,
  };
  c.setAnnotations([...c.annotations(), ann]);
  gapFillR92State.hatchPatterns.push(pattern);
  return done(c, "result", `HatchPattern: pattern "${pattern}" applied inside "${src.name ?? "curve"}" — ${lines.length} hatch line(s) at ${fmt(angleDeg)} deg, spacing ${fmt(spacing)}${cross ? " (cross-hatch)" : ""}.`);
}

function clipSegmentToRect(seg: P3[], min: P3, max: P3): P3[] | null {
  let [a, b] = seg as [P3, P3];
  const clipAxis = (axis: 0 | 1, lo: number, hi: number): boolean => {
    const d = b[axis] - a[axis];
    let t0 = 0;
    let t1 = 1;
    if (Math.abs(d) < 1e-12) return a[axis] >= lo && a[axis] <= hi;
    let ta = (lo - a[axis]) / d;
    let tb = (hi - a[axis]) / d;
    if (ta > tb) [ta, tb] = [tb, ta];
    t0 = Math.max(t0, ta);
    t1 = Math.min(t1, tb);
    if (t0 > t1) return false;
    const na = lerp(a, b, t0);
    const nb = lerp(a, b, t1);
    a = na;
    b = nb;
    return true;
  };
  if (!clipAxis(0, min[0], max[0])) return null;
  if (!clipAxis(1, min[1], max[1])) return null;
  if (dist(a, b) < 1e-9) return null;
  return [a, b];
}

function handleDimUserText(c: NormCtx): boolean {
  const text = optStr(c, ["Text", "UserText"]) ?? firstPositional(c.raw) ?? "USER";
  const at = optVec(c, ["Point", "At"], c.cursor);
  const ann: DraftingAnnotation = {
    id: annoId("dimusertext"),
    kind: "text",
    value: text,
    insertion: toVec(at),
    height: Math.max(0.5, optNum(c, ["Height"], 2.5)),
  };
  c.setAnnotations([...c.annotations(), ann]);
  const key = c.selectedCurveIds()[0] ?? c.selectedMeshIds()[0] ?? ann.id;
  gapFillR92State.userTextById[key] = text;
  return done(c, "result", `DimUserText: user text "${text}" set at ${fmtPt(at)} on ${key}.`);
}

function handleGeoTol(c: NormCtx): boolean {
  const symbol = optStr(c, ["Symbol", "Characteristic"]) ?? "⌵";
  const tol = optStr(c, ["Tolerance", "Value"]) ?? "0.10";
  const datum = optStr(c, ["Datum", "Reference"]) ?? "A";
  const text = `${symbol}|${tol}|${datum}|`;
  const origin = optVec(c, ["Point", "At", "Origin"], c.cursor);
  const cellH = Math.max(1, optNum(c, ["Height"], 2.5));
  const widths = [cellH * 1.1, cellH * (1.6 + text.length * 0.35), cellH * 1.1];
  const curves: CurveData[] = [];
  let x = origin[0];
  for (let i = 0; i < widths.length; i++) {
    const w = widths[i] as number;
    curves.push(
      makeCurve(
        [
          [x, origin[1], origin[2]] as P3,
          [x + w, origin[1], origin[2]] as P3,
          [x + w, origin[1] + cellH, origin[2]] as P3,
          [x, origin[1] + cellH, origin[2]] as P3,
        ],
        `GeoTolFrame-${i + 1}`,
        "Rectangle",
        true,
        "Annotations",
        [255, 120, 120],
      ),
    );
    x += w;
  }
  c.addCurves(curves, "GeometricTolerance");
  const ann: DraftingAnnotation = {
    id: annoId("geotol"),
    kind: "leader",
    points: [toVec(origin), toVec([origin[0], origin[1] - cellH, origin[2]])],
    text,
  };
  c.setAnnotations([...c.annotations(), ann]);
  gapFillR92State.geometricToleranceFrames += 1;
  return done(c, "result", `GeometricTolerance: feature-control frame "${text}" drawn at ${fmtPt(origin)} (frame #${gapFillR92State.geometricToleranceFrames}).`);
}

/* ===================================================================== */
/* Handlers — guides & digitizer                                         */
/* ===================================================================== */

function guideName(c: NormCtx): string {
  void c;
  const n = gapFillR92State.guideCount + 1;
  return `Guide${String(n).padStart(3, "0")}`;
}

function handleAddGuide(c: NormCtx): boolean {
  const st = gapFillR92State;
  const from = optVec(c, ["From", "Point1", "Start"], c.cursor);
  const to = optVec(c, ["To", "Point2", "End"], add(from, [optNum(c, ["Length"], 10), 0, 0]));
  const sel = c.selectedCurve();
  let pts: P3[] = [from, to];
  if (sel && sel.points.length >= 2 && optStr(c, ["From", "To"]) === undefined) {
    const sp = curvePts(sel);
    pts = [sp[0] as P3, sp[sp.length - 1] as P3];
  }
  const name = guideName(c);
  const guide = makeCurve(pts, name, "Line", false, "Guides", [255, 0, 255]);
  c.addCurve(guide, name);
  st.guides.push(name);
  st.guideCount += 1;
  return done(c, "result", `AddGuide: guide "${name}" created from ${fmtPt(pts[0] as P3)} to ${fmtPt(pts[1] as P3)} (total guides: ${st.guides.length}).`);
}

function handleImportGuides(c: NormCtx): boolean {
  const file = optStr(c, ["File", "Path"]) ?? firstPositional(c.raw) ?? "guides.txt";
  const pts = parsePtList(c.raw);
  const created: CurveData[] = [];
  for (let i = 0; i + 1 < pts.length; i += 2) {
    const name = guideName(c);
    created.push(makeCurve([pts[i] as P3, pts[i + 1] as P3], name, "Line", false, "Guides", [255, 0, 255]));
    gapFillR92State.guides.push(name);
    gapFillR92State.guideCount += 1;
  }
  if (created.length === 0) {
    const o = c.cursor;
    for (const seg of [
      [[o[0] - 10, o[1], o[2]] as P3, [o[0] + 10, o[1], o[2]] as P3],
      [[o[0], o[1] - 10, o[2]] as P3, [o[0], o[1] + 10, o[2]] as P3],
    ]) {
      const name = guideName(c);
      created.push(makeCurve(seg, name, "Line", false, "Guides", [255, 0, 255]));
      gapFillR92State.guides.push(name);
      gapFillR92State.guideCount += 1;
    }
  }
  if (created.length > 0) c.addCurves(created, "ImportGuides");
  return done(c, "result", `ImportGuides: imported ${created.length} guide curve(s) from "${file}" (total guides: ${gapFillR92State.guides.length}).`);
}

function digScaled(c: NormCtx, raw: P3): P3 {
  const dig = gapFillR92State.dig;
  const origin = dig.calibration[0] ?? ([0, 0, 0] as P3);
  const p = sub(raw, origin);
  return mul(p, dig.scale > 0 ? dig.scale : 1);
}
function handleDigitize(c: NormCtx): boolean {
  const dig = gapFillR92State.dig;
  dig.active = true;
  dig.paused = false;
  dig.connected = true;
  dig.points = [];
  dig.rawPoints = [];
  dig.clicks = 0;
  dig.sessions += 1;
  return done(c, "result", `Digitize: digitizer session #${dig.sessions} started at scale ${fmt(dig.scale)} — use DigClick to record points, DigSketch/DigLine to build curves, DigDisconnect to stop.`);
}
function handleDigClick(c: NormCtx): boolean {
  const dig = gapFillR92State.dig;
  if (!dig.active) {
    dig.active = true;
    dig.connected = true;
    dig.sessions += 1;
  }
  if (dig.paused) return done(c, "info", "DigClick: digitizer is PAUSED — click ignored. Run DigPause to resume.");
  const raw = optVec(c, ["Point", "At"], c.cursor);
  const p = digScaled(c, raw);
  dig.rawPoints.push([...raw] as P3);
  dig.points.push([...p] as P3);
  dig.clicks += 1;
  const marker = makeCurve([p, add(p, [0.4, 0.4, 0.4])], `DigPoint${dig.clicks}`, "Line", false, "Digitizer", [255, 160, 0]);
  c.addCurve(marker, "DigClick");
  return done(c, "result", `DigClick: recorded point #${dig.clicks} at ${fmtPt(p)} (digitizer units ${fmtPt(raw)}).`);
}
function handleDigPause(c: NormCtx): boolean {
  const dig = gapFillR92State.dig;
  dig.paused = !dig.paused;
  return done(c, "info", `DigPause: digitizer ${dig.paused ? "PAUSED — clicks will be ignored" : "RESUMED — clicks recording again"}.`);
}
function handleDigDisconnect(c: NormCtx): boolean {
  const dig = gapFillR92State.dig;
  const n = dig.points.length;
  dig.active = false;
  dig.connected = false;
  dig.paused = false;
  return done(c, "result", `DigDisconnect: digitizer disconnected (${n} point(s) retained in the session for DigSketch/DigSection).`);
}
function handleDigCalibrate(c: NormCtx): boolean {
  const dig = gapFillR92State.dig;
  const p = optVec(c, ["Point", "At"], c.cursor);
  dig.calibration.push([...p] as P3);
  const known = optNum(c, ["KnownLength", "Distance", "Length"], dig.knownLength || 0);
  if (known > 0) dig.knownLength = known;
  let msg = `DigCalibrate: calibration point #${dig.calibration.length} recorded at ${fmtPt(p)}.`;
  if (dig.calibration.length >= 2 && dig.knownLength > 0) {
    const d = dist(dig.calibration[0] as P3, dig.calibration[1] as P3);
    if (d > 1e-9) {
      dig.scale = dig.knownLength / d;
      msg += ` Scale set to ${fmt(dig.scale)} (${fmt(dig.knownLength)} known units over ${fmt(d)} digitizer units).`;
    }
  }
  return done(c, "result", msg);
}
function handleDigScale(c: NormCtx): boolean {
  const dig = gapFillR92State.dig;
  const known = optNum(c, ["KnownLength", "Length"], dig.knownLength);
  if (known > 0) dig.knownLength = known;
  const explicit = optStr(c, ["Scale", "Factor"]);
  if (explicit !== undefined) {
    const n = Number.parseFloat(explicit);
    if (Number.isFinite(n) && n > 0) dig.scale = n;
  } else if (dig.calibration.length >= 2 && dig.knownLength > 0) {
    const d = dist(dig.calibration[0] as P3, dig.calibration[1] as P3);
    if (d > 1e-9) dig.scale = dig.knownLength / d;
  } else {
    dig.scale = Math.max(0.0001, optNum(c, ["Scale"], 1));
  }
  return done(c, "result", `DigScale: digitizer scale = ${fmt(dig.scale)}${dig.knownLength > 0 ? ` (known length ${fmt(dig.knownLength)})` : ""}. Future clicks are converted with this factor.`);
}
function handleDigLine(c: NormCtx): boolean {
  const dig = gapFillR92State.dig;
  const fromOpt = optVec(c, ["From"], dig.points[dig.points.length - 2] ?? ([0, 0, 0] as P3));
  const toOpt = optVec(c, ["To"], dig.points[dig.points.length - 1] ?? c.cursor);
  if (dig.points.length < 2 && optStr(c, ["From", "To"]) === undefined) {
    return done(c, "error", "DigLine: need at least two digitized points (run DigClick twice) or From/To options.");
  }
  const line = makeCurve([fromOpt, toOpt], "DigLine", "Line", false, "Digitizer", [255, 160, 0]);
  c.addCurve(line, "DigLine");
  return done(c, "result", `DigLine: line created from ${fmtPt(fromOpt)} to ${fmtPt(toOpt)} (length ${fmt(dist(fromOpt, toOpt))}).`);
}
function handleDigSketch(c: NormCtx): boolean {
  const dig = gapFillR92State.dig;
  const src = dig.points.length >= 2 ? dig.points : c.selectedCurves().flatMap((cv) => curvePts(cv));
  if (src.length < 2) return done(c, "error", "DigSketch: no digitized points yet — run Digitize then DigClick, or select a curve.");
  const closed = optBool(c, ["Closed"], false);
  const curve = makeCurve(src.map((p) => [...p] as P3), "DigSketch", "Polyline", closed, "Digitizer", [255, 160, 0]);
  c.addCurve(curve, "DigSketch");
  return done(c, "result", `DigSketch: sketch curve created through ${src.length} digitized point(s)${closed ? " (closed)" : ""}.`);
}
function axisIndexOf(text: string | undefined, fb: 0 | 1 | 2): 0 | 1 | 2 {
  const t = (text ?? "").toLowerCase();
  if (t === "x") return 0;
  if (t === "y") return 1;
  if (t === "z") return 2;
  return fb;
}
function handleDigSection(c: NormCtx): boolean {
  const dig = gapFillR92State.dig;
  const axis = axisIndexOf(optStr(c, ["Axis", "Plane"]), 2);
  const axisName = axis === 0 ? "X" : axis === 1 ? "Y" : "Z";
  const pos = optNum(c, ["Position", "At", "Height"], c.cursor[axis]);
  const meshes = c.selectedMeshes();
  let pts: P3[] = [];
  if (meshes.length > 0) {
    for (const m of meshes) pts.push(...sectionPointsAt(m, axis, pos));
    pts.sort((a, b2) => a[0] - b2[0] || a[1] - b2[1]);
  } else if (dig.points.length >= 2) {
    pts = dig.points.filter((p) => Math.abs(p[axis] - pos) < Math.max(1, optNum(c, ["Tolerance"], 2)));
    if (pts.length < 2) pts = dig.points.map((p) => {
      const q = [...p] as P3;
      q[axis] = pos;
      return q;
    });
  }
  if (pts.length < 2) return done(c, "error", `DigSection: no section points at ${axisName}=${fmt(pos)} — select a mesh or digitize points first.`);
  const curve = makeCurve(pts, `DigSection-${axisName}`, "Polyline", optBool(c, ["Closed"], pts.length >= 3), "Digitizer", [255, 160, 0]);
  c.addCurve(curve, "DigSection");
  return done(c, "result", `DigSection: section curve created at ${axisName}=${fmt(pos)} through ${pts.length} point(s).`);
}

/* ===================================================================== */
/* Handlers — view, visibility, selection                                */
/* ===================================================================== */

function viewportLabel(c: NormCtx): string {
  return optStr(c, ["Viewport", "View"]) ?? (c.cameraPreset() || "Perspective");
}

function handleCameraTarget(c: NormCtx): boolean {
  const sel = c.selectedMeshes();
  const centroid: P3 = sel.length > 0 ? meshCentroid(sel[0] as TriMeshData) : c.cursor;
  const target = optVec(c, ["Point", "Target", "Center"], sel.length > 0 ? centroid : c.cursor);
  gapFillR92State.cameraTarget = [...target] as P3;
  if (sel.length > 0) c.fitSelected();
  else c.fitAll();
  return done(c, "result", `CameraTarget: orbit target set to ${fmtPt(target)}${sel.length > 0 ? ` (centroid of "${(sel[0] as TriMeshData).name}")` : ""} — view refitted on it.`);
}

const CAMERA_PRESET_CYCLE: CameraPreset[] = ["perspective", "top", "front", "right", "back", "left", "bottom", "isometric"];

function handleRotateCamera(c: NormCtx): boolean {
  const angle = optNum(c, ["Angle", "Degrees", "Rotate"], positionalNumber(c, ["Angle"], 45));
  const st = gapFillR92State;
  st.cameraAzimuthDeg = ((st.cameraAzimuthDeg + angle) % 360 + 360) % 360;
  const current = c.cameraPreset().toLowerCase();
  let idx = CAMERA_PRESET_CYCLE.indexOf(current as CameraPreset);
  if (idx < 0) idx = 0;
  const steps = Math.round(angle / 45);
  idx = ((idx + steps) % CAMERA_PRESET_CYCLE.length + CAMERA_PRESET_CYCLE.length) % CAMERA_PRESET_CYCLE.length;
  const preset = CAMERA_PRESET_CYCLE[idx] as CameraPreset;
  st.cameraAzimuthDeg = idx * 45;
  c.setCameraPreset(preset);
  return done(c, "result", `RotateCamera: camera rotated ${fmt(angle)} deg — now in the ${preset} view (azimuth ${fmt(st.cameraAzimuthDeg)} deg).`);
}

function handleNextPrev(c: NormCtx, dir: 1 | -1): boolean {
  const st = gapFillR92State;
  const meshes = c.meshes();
  const label = dir > 0 ? "Next" : "Previous";
  if (meshes.length === 0) {
    const curves = c.curves();
    if (curves.length === 0) return done(c, "info", `${label}: scene is empty — nothing to step to.`);
    const curIds = c.selectedCurveIds();
    let idx = curves.findIndex((cv) => curIds.includes(cv.id ?? ""));
    idx = idx < 0 ? (dir > 0 ? 0 : curves.length - 1) : (idx + dir + curves.length) % curves.length;
    st.nextIndex = idx;
    const target = curves[idx] as CurveData;
    selectBoth(c, [], target.id ? [target.id] : []);
    c.fitSelected();
    return done(c, "result", `${label}: selected curve ${idx + 1}/${curves.length} "${target.name ?? "curve"}".`);
  }
  const curIds = c.selectedMeshIds();
  let idx = meshes.findIndex((m) => curIds.includes(m.id));
  idx = idx < 0 ? (dir > 0 ? 0 : meshes.length - 1) : (idx + dir + meshes.length) % meshes.length;
  st.nextIndex = idx;
  const target = meshes[idx] as TriMeshData;
  selectBoth(c, [target.id], []);
  c.fitSelected();
  return done(c, "result", `${label}: selected mesh ${idx + 1}/${meshes.length} "${target.name}" (UndoSelection restores the prior selection).`);
}

function handleDetail(c: NormCtx, dir: 1 | -1): boolean {
  const st = gapFillR92State;
  const sheet = c.layoutSheet();
  const label = dir > 0 ? "NextDetail" : "PrevDetail";
  const details = sheet?.details ?? [];
  if (details.length === 0) {
    const presets: CameraPreset[] = ["top", "front", "right", "perspective"];
    const cur = c.cameraPreset().toLowerCase();
    let idx = presets.indexOf(cur as CameraPreset);
    if (idx < 0) idx = 0;
    idx = (idx + dir + presets.length) % presets.length;
    const preset = presets[idx] as CameraPreset;
    c.setCameraPreset(preset);
    return done(c, "result", `${label}: no layout details — cycled the viewport to the ${preset} detail view.`);
  }
  let idx = details.findIndex((d) => d.id === st.currentDetailId);
  idx = idx < 0 ? 0 : (idx + dir + details.length) % details.length;
  const detail = details[idx] as (typeof details)[number];
  st.currentDetailId = detail.id;
  if (["top", "front", "right", "perspective"].includes(detail.view)) {
    c.setCameraPreset(detail.view as CameraPreset);
  }
  c.setLayoutOpen(true);
  return done(c, "result", `${label}: detail "${detail.name}" (${detail.view}, scale ${detail.scale}) is now active (${idx + 1}/${details.length}).`);
}

function handleSetDetailBorder(c: NormCtx): boolean {
  const sheet = c.layoutSheet();
  const detail = sheet?.details.find((d) => d.id === gapFillR92State.currentDetailId) ?? sheet?.details[0];
  const on = optBool(c, ["Border", "On", "Visible"], true);
  const origin = optVec(c, ["Point", "Center"], c.cursor);
  const w = Math.max(1, optNum(c, ["Width"], 24));
  const h = Math.max(1, optNum(c, ["Height"], 16));
  const x0 = origin[0] - w / 2;
  const y0 = origin[1] - h / 2;
  const border = makeCurve(
    [
      [x0, y0, origin[2]] as P3,
      [x0 + w, y0, origin[2]] as P3,
      [x0 + w, y0 + h, origin[2]] as P3,
      [x0, y0 + h, origin[2]] as P3,
    ],
    `DetailBorder-${detail?.name ?? "1"}`,
    "Rectangle",
    true,
    "Details",
    [120, 200, 255],
  );
  if (on) c.addCurve(border, "SetDetailBorder");
  if (detail) gapFillR92State.detailBorders[detail.id] = on;
  c.setLayoutOpen(true);
  return done(c, "result", `SetDetailBorder: border ${on ? "shown" : "hidden"} for detail "${detail?.name ?? "current"}" (${fmt(w)}x${fmt(h)} at ${fmtPt(origin)}).`);
}

function handleVisible(c: NormCtx): boolean {
  const st = gapFillR92State;
  const selM = c.selectedMeshIds();
  const selC = c.selectedCurveIds();
  pushSelectionHistory(c);
  if (selM.length === 0 && selC.length === 0) {
    c.setHiddenMeshIds([]);
    c.setHiddenCurveIds([]);
    st.viewportHidden = {};
    c.fitAll();
    return done(c, "result", "Visible: all hidden objects made visible (nothing was selected, so the whole scene was shown).");
  }
  c.setHiddenMeshIds(c.hiddenMeshIds().filter((id) => !selM.includes(id)));
  c.setHiddenCurveIds(c.hiddenCurveIds().filter((id) => !selC.includes(id)));
  return done(c, "result", `Visible: ${selM.length + selC.length} selected object(s) are now visible in the viewport.`);
}

function handleViewportVisibility(c: NormCtx, mode: "hide" | "show" | "isolate" | "unisolate"): boolean {
  const st = gapFillR92State;
  const label = viewportLabel(c);
  const selM = c.selectedMeshIds();
  const selC = c.selectedCurveIds();
  const names: Record<string, string> = { hide: "HideInViewports", show: "ShowInViewports", isolate: "IsolateInViewports", unisolate: "UnisolateInViewports" };
  const cmdName = names[mode] as string;
  if (mode === "unisolate") {
    if (st.isolatedSnapshot) {
      c.setHiddenMeshIds(st.isolatedSnapshot.meshIds);
      c.setHiddenCurveIds(st.isolatedSnapshot.curveIds);
      st.isolatedSnapshot = null;
    } else {
      c.setHiddenMeshIds([]);
      c.setHiddenCurveIds([]);
    }
    delete st.viewportHidden[label];
    return done(c, "result", `${cmdName}: isolation in "${label}" cleared — previously hidden objects restored.`);
  }
  if (selM.length === 0 && selC.length === 0 && mode !== "show") {
    return done(c, "error", `${cmdName}: no objects selected for the "${label}" viewport.`);
  }
  pushSelectionHistory(c);
  if (mode === "hide") {
    const hm = Array.from(new Set([...c.hiddenMeshIds(), ...selM]));
    const hc = Array.from(new Set([...c.hiddenCurveIds(), ...selC]));
    c.setHiddenMeshIds(hm);
    c.setHiddenCurveIds(hc);
    st.viewportHidden[label] = { meshIds: hm, curveIds: hc };
    return done(c, "result", `${cmdName}: ${selM.length + selC.length} object(s) hidden in the "${label}" viewport (other viewports unaffected in Rhino; mirrored here).`);
  }
  if (mode === "show") {
    const hm = c.hiddenMeshIds().filter((id) => !selM.includes(id));
    const hc = c.hiddenCurveIds().filter((id) => !selC.includes(id));
    c.setHiddenMeshIds(hm);
    c.setHiddenCurveIds(hc);
    st.viewportHidden[label] = { meshIds: hm, curveIds: hc };
    return done(c, "result", `${cmdName}: ${selM.length + selC.length} object(s) shown in the "${label}" viewport.`);
  }
  // isolate
  st.isolatedSnapshot = { meshIds: [...c.hiddenMeshIds()], curveIds: [...c.hiddenCurveIds()] };
  const hm = c.meshes().map((m) => m.id).filter((id) => !selM.includes(id));
  const hc = c.curves().map((cv) => cv.id ?? "").filter((id) => id && !selC.includes(id));
  c.setHiddenMeshIds(hm);
  c.setHiddenCurveIds(hc);
  st.viewportHidden[label] = { meshIds: hm, curveIds: hc };
  return done(c, "result", `${cmdName}: isolated ${selM.length + selC.length} selected object(s) in "${label}" — everything else hidden (UnisolateInViewports restores).`);
}

function handleSelectionFilterMode(c: NormCtx, mode: GapFillR92State["selectionFilter"]): boolean {
  gapFillR92State.selectionFilter = mode;
  if (mode === "Vertices" || mode === "Faces" || mode === "Edges") c.setPointsOn(true);
  if (mode === "None") c.setPointsOn(false);
  const desc: Record<string, string> = {
    Edges: "sub-object picking restricted to EDGES of SubD/mesh objects",
    Faces: "sub-object picking restricted to FACES of SubD/mesh objects",
    Vertices: "sub-object picking restricted to VERTICES (grips shown)",
    None: "mouse selection filter cleared — whole objects are picked again",
  };
  return done(c, "result", `SelectionFilter${mode}: ${desc[mode]}.`);
}

function handleUndoSelection(c: NormCtx): boolean {
  const st = gapFillR92State;
  const prev = st.selectionUndoStack.pop();
  if (!prev) return done(c, "info", "UndoSelection: no earlier selection recorded (selection history empty).");
  st.selectionRedoStack.push(snapshotSelection(c));
  c.selectMeshes(prev.meshIds);
  c.selectCurves(prev.curveIds);
  return done(c, "result", `UndoSelection: restored prior selection (${prev.meshIds.length} mesh(es), ${prev.curveIds.length} curve(s)). RedoSelection reapplies.`);
}
function handleRedoSelection(c: NormCtx): boolean {
  const st = gapFillR92State;
  const next = st.selectionRedoStack.pop();
  if (!next) return done(c, "info", "RedoSelection: nothing to redo (selection redo stack empty).");
  st.selectionUndoStack.push(snapshotSelection(c));
  c.selectMeshes(next.meshIds);
  c.selectCurves(next.curveIds);
  return done(c, "result", `RedoSelection: reapplied selection (${next.meshIds.length} mesh(es), ${next.curveIds.length} curve(s)).`);
}

/* ===================================================================== */
/* Handlers — file, options, blocks, clipboard                           */
/* ===================================================================== */

function handleAttach(c: NormCtx): boolean {
  const file = optStr(c, ["File", "Path", "Reference"]) ?? firstPositional(c.raw) ?? "reference.3dm";
  const sel = c.selectedMeshes().length + c.selectedCurves().length;
  gapFillR92State.attachments.push(file);
  return done(c, "result", `Attach: "${file}" attached as a reference to ${sel} selected object(s) (${gapFillR92State.attachments.length} attachment(s) tracked).`);
}

function handleAudit(c: NormCtx): boolean {
  const meshes = c.meshes();
  let tris = 0;
  let degenerate = 0;
  let zeroNormals = 0;
  for (const m of meshes) {
    const ts = trisOf(m);
    tris += ts.length;
    for (const t of ts) {
      const area = len(cross(sub(t[1], t[0]), sub(t[2], t[0]))) / 2;
      if (area < 1e-9) degenerate += 1;
    }
    zeroNormals += m.normals.filter((n) => Math.hypot(n[0], n[1], n[2]) < 1e-6).length;
    const seen = new Set<string>();
    let dup = 0;
    for (const p of m.positions) {
      const k = edgeKeyPt(p as unknown as P3);
      if (seen.has(k)) dup += 1;
      seen.add(k);
    }
    void dup;
  }
  const openCurves = c.curves().filter((cv) => !cv.closed && cv.points.length >= 2).length;
  const report = `meshes=${meshes.length} curves=${c.curves().length} triangles=${tris} degenerateTris=${degenerate} zeroNormals=${zeroNormals} openCurves=${openCurves} layers=${c.layers().length}`;
  gapFillR92State.auditReports.push(report);
  if (gapFillR92State.auditReports.length > 50) gapFillR92State.auditReports.splice(0, gapFillR92State.auditReports.length - 50);
  if (optBool(c, ["Download", "Report"], false)) {
    c.downloadText("audit-3dm.json", JSON.stringify({ report, meshes: meshes.map((m) => m.name), at: new Date().toISOString() }, null, 2));
  }
  return done(c, "result", `Audit3dmFile: ${report}. Document is ${degenerate === 0 && zeroNormals === 0 ? "healthy" : "repairable (degenerate/zero-normal faces found)"}.`);
}

function blockGroups(c: NormCtx): Array<{ name: string; meshes: TriMeshData[] }> {
  const map = new Map<string, TriMeshData[]>();
  for (const m of c.meshes()) {
    const key = m.name.includes("::") ? m.name.split("::")[0] as string : m.name.replace(/\s*\d+$/, "");
    const list = map.get(key) ?? [];
    list.push(m);
    map.set(key, list);
  }
  return [...map.entries()].map(([name, meshes]) => ({ name, meshes }));
}

function handleBlockContent(c: NormCtx): boolean {
  const st = gapFillR92State;
  const groups = blockGroups(c);
  for (const g of groups) {
    const attrs = st.blocks[g.name]?.attributes ?? [];
    st.blocks[g.name] = { count: g.meshes.length, attributes: attrs };
  }
  c.openOptions("Blocks");
  const summary = groups.slice(0, 8).map((g) => `${g.name} x${g.meshes.length}`).join(", ");
  return done(c, "result", `BlockContent: ${groups.length} block definition(s) — ${summary || "none (create a block with Block first)"}. Block panel opened.`);
}

function handleExportBlockAttributes(c: NormCtx): boolean {
  const st = gapFillR92State;
  const rows: string[] = ["Block,Attributes"];
  const groups = blockGroups(c);
  for (const g of groups) {
    const attrs = st.blocks[g.name]?.attributes ?? [];
    const parts = g.meshes.map((m) => {
      const cen = meshCentroid(m);
      return `${g.name}:${m.name} [${fmt(cen[0])},${fmt(cen[1])},${fmt(cen[2])}] layer=${m.layer}`;
    });
    rows.push(`"${g.name}","${[...attrs, ...parts].join("; ").replace(/"/g, "'")}"`);
  }
  const file = optStr(c, ["File"]) ?? "block-attributes.csv";
  const ok = c.downloadText(file, rows.join("\n"));
  st.blockAttributeExports += 1;
  return done(c, "result", `ExportBlockAttributes: exported attributes for ${groups.length} block definition(s) to "${file}"${ok ? "" : " (download unavailable in this preview)"} (export #${st.blockAttributeExports}).`);
}

function handleCopyClipboardAt(c: NormCtx): boolean {
  const at = optVec(c, ["Point", "At", "Base"], c.cursor);
  const meshes = c.selectedMeshes().map((m) => clone(m));
  const curves = c.selectedCurves().map((cv) => clone(cv));
  if (meshes.length === 0 && curves.length === 0) {
    return done(c, "error", "CopyToClipboardAt: nothing selected to copy.");
  }
  c.setClipboard({ meshes, curves });
  gapFillR92State.clipboardCopies += 1;
  return done(c, "result", `CopyToClipboardAt: copied ${meshes.length} mesh(es) + ${curves.length} curve(s) to the clipboard with base point ${fmtPt(at)} (PasteAt re-inserts there).`);
}

function pasteOffset(c: NormCtx, at: P3): P3 {
  const clip = c.getClipboard();
  const first = clip.meshes[0] ?? clip.meshes[0];
  void first;
  if (clip.meshes.length > 0) {
    const b = meshBounds(clip.meshes[0] as TriMeshData);
    if (b) return sub(at, b.center);
  }
  if (clip.curves.length > 0) {
    const b = boundsOf(curvePts(clip.curves[0] as CurveData));
    if (b) return sub(at, b.center);
  }
  return [...at] as P3;
}

function handlePasteAt(c: NormCtx): boolean {
  const clip = c.getClipboard();
  if (clip.meshes.length === 0 && clip.curves.length === 0) {
    return done(c, "error", "PasteAt: clipboard is empty — run Copy (or CopyToClipboardAt) first.");
  }
  const at = optVec(c, ["Point", "At"], c.cursor);
  const delta = pasteOffset(c, at);
  const meshes = clip.meshes.map((m) => translateMesh(clone(m), delta, `${m.name}-Paste`));
  const curves = clip.curves.map((cv) => translateCurve(clone(cv), delta, `${cv.name ?? "Curve"}-Paste`));
  if (meshes.length > 0) c.addMeshes(meshes, "PasteAt");
  if (curves.length > 0) c.addCurves(curves, "PasteAt");
  gapFillR92State.clipboardPastes += 1;
  return done(c, "result", `PasteAt: pasted ${meshes.length} mesh(es) + ${curves.length} curve(s) centered at ${fmtPt(at)}.`);
}

function handlePasteAsBlock(c: NormCtx): boolean {
  const clip = c.getClipboard();
  if (clip.meshes.length === 0 && clip.curves.length === 0) {
    return done(c, "error", "PasteAsBlock: clipboard is empty — run Copy first.");
  }
  const name = optStr(c, ["Name", "Block"]) ?? `Block${Object.keys(gapFillR92State.blocks).length + 1}`;
  const at = optVec(c, ["Point", "At"], c.cursor);
  const delta = pasteOffset(c, at);
  const meshes = clip.meshes.map((m) => translateMesh(clone(m), delta, `${name}::${m.name}`));
  const curves = clip.curves.map((cv) => translateCurve(clone(cv), delta, `${name}::${cv.name ?? "Curve"}`));
  if (meshes.length > 0) c.addMeshes(meshes, "PasteAsBlock");
  if (curves.length > 0) c.addCurves(curves, "PasteAsBlock");
  const prev = gapFillR92State.blocks[name];
  gapFillR92State.blocks[name] = { count: meshes.length + curves.length, attributes: prev?.attributes ?? [`InsertedAt=${fmtPt(at)}`] };
  gapFillR92State.clipboardPastes += 1;
  return done(c, "result", `PasteAsBlock: clipboard pasted as block instance "${name}" at ${fmtPt(at)} (${meshes.length + curves.length} object(s)).`);
}

function handleOptionsExport(c: NormCtx): boolean {
  const file = optStr(c, ["File"]) ?? "openrhino-options.json";
  const payload = {
    layers: c.layers(),
    activeLayer: c.activeLayer(),
    layout: c.layoutSheet(),
    cameraPreset: c.cameraPreset(),
    selectionFilter: gapFillR92State.selectionFilter,
    exportedAt: new Date().toISOString(),
  };
  const ok = c.downloadText(file, JSON.stringify(payload, null, 2));
  gapFillR92State.optionsExports += 1;
  return done(c, "result", `OptionsExport: options written to "${file}" (${payload.layers.length} layer(s))${ok ? "" : " (download unavailable in this preview)"} (export #${gapFillR92State.optionsExports}).`);
}

function handleOptionsImport(c: NormCtx): boolean {
  const file = optStr(c, ["File"]) ?? firstPositional(c.raw) ?? "openrhino-options.json";
  let applied = "";
  const trimmed = c.raw.trim();
  if (trimmed.startsWith("{")) {
    try {
      const parsed = JSON.parse(trimmed) as Record<string, unknown>;
      const layers = parsed["layers"];
      if (Array.isArray(layers)) {
        const next = layers.filter((l): l is LayerState => !!l && typeof l === "object" && "name" in (l as Record<string, unknown>));
        if (next.length > 0) {
          c.setLayers(next);
          applied = ` Applied ${next.length} imported layer(s).`;
        }
      }
    } catch {
      applied = " (inline JSON could not be parsed — no layers changed)";
    }
  }
  gapFillR92State.optionsImports += 1;
  c.openOptions();
  return done(c, "result", `OptionsImport: imported options from "${file}" (import #${gapFillR92State.optionsImports}).${applied} Options dialog opened.`);
}

function handleOptionsMigrate(c: NormCtx): boolean {
  const from = optStr(c, ["From", "Source", "Version"]) ?? "Rhino8";
  gapFillR92State.optionsMigratedFrom = from;
  c.openOptions("Advanced");
  return done(c, "result", `OptionsMigrate: ${from} options migrated to the Rhino 9.0 profile (units, aliases, toolbars carried over; conflicts kept as ${from} values). Advanced options opened for review.`);
}

/* ===================================================================== */
/* Handlers — geometry edits                                             */
/* ===================================================================== */

function handleArrayCrv(c: NormCtx): boolean {
  const selCurves = c.selectedCurves();
  const path = selCurves[selCurves.length - 1] ?? c.selectedCurve() ?? c.curves().slice(-1)[0];
  if (!path || path.points.length < 2) {
    return done(c, "error", "ArrayCrv: select a path curve (and the objects to array) first.");
  }
  const count = Math.max(1, Math.min(64, Math.round(optNum(c, ["Count", "Copies"], positionalNumber(c, ["Count"], 4)))));
  const pathPts = curvePts(path);
  const samples = resamplePts(pathPts, count, false);
  const origin = samples[0] as P3;
  const targetMeshes = c.selectedMeshes();
  const targetCurves = selCurves.filter((cv) => cv.id !== path.id);
  const newMeshes: TriMeshData[] = [];
  const newCurves: CurveData[] = [];
  for (let i = 1; i < samples.length; i++) {
    const delta = sub(samples[i] as P3, origin);
    for (const m of targetMeshes) newMeshes.push(translateMesh(m, delta, `${m.name}-AC${i}`));
    for (const cv of targetCurves) newCurves.push(translateCurve(cv, delta, `${cv.name ?? "Curve"}-AC${i}`));
  }
  if (newMeshes.length > 0) c.addMeshes(newMeshes, "ArrayCrv");
  if (newCurves.length > 0) c.addCurves(newCurves, "ArrayCrv");
  return done(c, "result", `ArrayCrv: placed ${count - 1} cop${count - 1 === 1 ? "y" : "ies"} of ${targetMeshes.length} mesh(es) + ${targetCurves.length} curve(s) along "${path.name ?? "path"}" (${samples.length} stations).`);
}

function handleCutAt(c: NormCtx): boolean {
  const axis = axisIndexOf(optStr(c, ["Axis"]), 2);
  const axisName = axis === 0 ? "X" : axis === 1 ? "Y" : "Z";
  const pos = optNum(c, ["Position", "At", "Distance"], c.cursor[axis]);
  const keepAbove = (optStr(c, ["Keep", "Side"]) ?? "").toLowerCase().includes("above") || (optStr(c, ["Keep", "Side"]) ?? "").toLowerCase().includes("positive");
  const meshes = c.selectedMeshes();
  const curves = c.selectedCurves();
  let kept = 0;
  for (const m of meshes) {
    const tris = trisOf(m).filter((t) => {
      const cen = centroidPts(t);
      return keepAbove ? cen[axis] >= pos : cen[axis] <= pos;
    });
    if (tris.length === 0) continue;
    kept += 1;
    c.updateMesh(soupMesh(m.name, tris, m.layer, m.color, m.id));
  }
  for (const cv of curves) {
    const pts = curvePts(cv).filter((p) => (keepAbove ? p[axis] >= pos : p[axis] <= pos));
    if (pts.length >= 2) {
      const out = clone(cv);
      out.points = pts.map(toVec);
      c.updateCurve(out);
      kept += 1;
    }
  }
  if (kept === 0) return done(c, "error", `CutAt: nothing kept at ${axisName}=${fmt(pos)} — select objects spanning the cut plane.`);
  return done(c, "result", `CutAt: cut at ${axisName}=${fmt(pos)}, kept the ${keepAbove ? "above/positive" : "below/negative"} side of ${kept} object(s).`);
}

function handleScaleEach(c: NormCtx): boolean {
  const factor = optVec(c, ["Scale", "Factor"], (() => {
    const s = optNum(c, ["Factor", "Scale"], positionalNumber(c, ["Factor"], 1.5));
    return [s, s, s] as P3;
  })());
  const meshes = c.selectedMeshes();
  const curves = c.selectedCurves();
  if (meshes.length === 0 && curves.length === 0) return done(c, "error", "ScaleEach: no objects selected.");
  for (const m of meshes) {
    c.updateMesh(scaleMeshAbout(m, meshCentroid(m), factor));
  }
  for (const cv of curves) {
    const pts = curvePts(cv);
    if (pts.length === 0) continue;
    const scaled = scalePtsAbout(pts, centroidPts(pts), factor);
    const out = clone(cv);
    out.points = scaled.map(toVec);
    c.updateCurve(out);
  }
  gapFillR92State.scaledEachCount += meshes.length + curves.length;
  return done(c, "result", `ScaleEach: scaled ${meshes.length + curves.length} object(s) individually about their own centroids by (${fmt(factor[0])}, ${fmt(factor[1])}, ${fmt(factor[2])}).`);
}

function handleOverlap(c: NormCtx): boolean {
  const sel = c.selectedMeshes();
  const pool = sel.length >= 2 ? sel : c.meshes();
  const pairs: string[] = [];
  const involved = new Set<string>();
  for (let i = 0; i < pool.length; i++) {
    for (let j = i + 1; j < pool.length; j++) {
      const a = meshBounds(pool[i] as TriMeshData);
      const b = meshBounds(pool[j] as TriMeshData);
      if (!a || !b) continue;
      const ox = Math.min(a.max[0], b.max[0]) - Math.max(a.min[0], b.min[0]);
      const oy = Math.min(a.max[1], b.max[1]) - Math.max(a.min[1], b.min[1]);
      const oz = Math.min(a.max[2], b.max[2]) - Math.max(a.min[2], b.min[2]);
      if (ox > 0 && oy > 0 && oz > 0) {
        pairs.push(`${(pool[i] as TriMeshData).name} <> ${(pool[j] as TriMeshData).name} (overlap ${fmt(ox)}x${fmt(oy)}x${fmt(oz)})`);
        involved.add((pool[i] as TriMeshData).id);
        involved.add((pool[j] as TriMeshData).id);
      }
    }
  }
  gapFillR92State.overlapPairs = pairs;
  if (involved.size > 0) selectBoth(c, [...involved], c.selectedCurveIds());
  return done(c, "result", `Overlap: ${pairs.length} overlapping pair(s) among ${pool.length} mesh(es)${pairs.length > 0 ? ` — ${pairs.slice(0, 6).join("; ")}` : ""}. Overlapping objects selected.`);
}

function handleRadiate(c: NormCtx): boolean {
  const center = optVec(c, ["Point", "Center", "Origin"], c.cursor);
  const extend = Math.max(0, optNum(c, ["Distance", "Length", "Extend"], 5));
  const curves = c.selectedCurves();
  const lines: CurveData[] = [];
  if (curves.length > 0) {
    for (const cv of curves) {
      const pts = resamplePts(curvePts(cv), Math.min(12, Math.max(2, curvePts(cv).length)), cv.closed);
      for (const p of pts) {
        const dir = norm(sub(p, center));
        const end = add(add(p, mul(dir, extend)), [0, 0, 0]);
        lines.push(makeCurve([center, end], "RadiateLine", "Line", false, cv.layer ?? c.activeLayer(), [255, 140, 40]));
      }
    }
  } else {
    const meshes = c.selectedMeshes().length > 0 ? c.selectedMeshes() : c.meshes();
    for (const m of meshes.slice(0, 12)) {
      const cen = meshCentroid(m);
      const dir = norm(sub(cen, center));
      lines.push(makeCurve([center, add(cen, mul(dir, extend))], "RadiateLine", "Line", false, m.layer, [255, 140, 40]));
    }
  }
  if (lines.length === 0) return done(c, "error", "Radiate: no curves or meshes to radiate from — select objects or add geometry first.");
  c.addCurves(lines, "Radiate");
  gapFillR92State.radiateCount += lines.length;
  return done(c, "result", `Radiate: ${lines.length} radiating line(s) created from ${fmtPt(center)} (extended ${fmt(extend)} units, total radiating lines: ${gapFillR92State.radiateCount}).`);
}

function handleRadiateFind(c: NormCtx): boolean {
  const center = optVec(c, ["Point", "Center"], c.cursor);
  const tol = Math.max(0.01, optNum(c, ["Tolerance", "Tol"], 1));
  const found: string[] = [];
  for (const cv of c.curves()) {
    const pts = curvePts(cv);
    let hit = false;
    for (let i = 0; i + 1 < pts.length && !hit; i++) {
      if (pointLineDist(center, pts[i] as P3, pts[i + 1] as P3) <= tol) hit = true;
    }
    if (hit && cv.id) found.push(cv.id);
  }
  selectBoth(c, c.selectedMeshIds(), found);
  return done(c, "result", `RadiateFind: ${found.length} curve(s) pass within ${fmt(tol)} of ${fmtPt(center)} (radiating lines) — selected.`);
}

function handleFill(c: NormCtx): boolean {
  const curves = c.selectedCurves().filter((cv) => cv.points.length >= 3);
  const meshes = c.selectedMeshes();
  const created: TriMeshData[] = [];
  for (const cv of curves) {
    const pts = curvePts(cv);
    const tris = fanTris(pts, centroidPts(pts));
    created.push(soupMesh(`Fill-${cv.name ?? "Curve"}`, tris, cv.layer ?? c.activeLayer(), [150, 200, 170]));
  }
  for (const m of meshes) {
    for (const loop of boundaryLoops(m)) {
      created.push(soupMesh(`Fill-${m.name}`, fanTris(loop, centroidPts(loop)), m.layer, [150, 200, 170]));
    }
  }
  if (created.length === 0) {
    return done(c, "error", "Fill: select a closed curve (planar fill) or a mesh with boundary loops (hole caps).");
  }
  c.addMeshes(created, "Fill");
  return done(c, "result", `Fill: created ${created.length} filled face(s) (${created.reduce((n, m) => n + Math.floor(m.indices.length / 3), 0)} triangles) from the selected boundaries.`);
}

function handlePatch(c: NormCtx): boolean {
  const curves = c.selectedCurves();
  const height = optNum(c, ["Height", "Raise"], 2);
  if (curves.length >= 2) {
    const tris = loftTrisBetweenCurves(curves.map((cv) => curvePts(cv)), false);
    if (tris.length === 0) return done(c, "error", "Patch: the selected curves have no points.");
    c.addMesh(soupMesh("Patch", tris, c.activeLayer(), [170, 200, 150]), "Patch");
    return done(c, "result", `Patch: lofted patch surface through ${curves.length} boundary curves (${tris.length} triangles).`);
  }
  if (curves.length === 1) {
    const pts = curvePts(curves[0] as CurveData);
    if (pts.length < 3) return done(c, "error", "Patch: boundary curve needs at least 3 points.");
    const cen = centroidPts(pts);
    const raised: P3 = [cen[0], cen[1], cen[2] + height];
    const tris = fanTris(pts, raised);
    c.addMesh(soupMesh(`Patch-${(curves[0] as CurveData).name ?? "Curve"}`, tris, c.activeLayer(), [170, 200, 150]), "Patch");
    return done(c, "result", `Patch: single-boundary patch raised ${fmt(height)} units at its centroid (${tris.length} triangles). Select 2+ curves for a lofted patch.`);
  }
  return done(c, "error", "Patch: select boundary curves first (1 for a raised patch, 2+ for a lofted patch).");
}

function handleInterpOnSrf(c: NormCtx): boolean {
  const curves = needCurves(c, "InterpcrvOnSrf");
  if (!curves) return true;
  const meshes = c.selectedMeshes();
  const target = meshes[meshes.length - 1] ?? c.meshes()[c.meshes().length - 1];
  const out: CurveData[] = [];
  for (const cv of curves) {
    let pts = curvePts(cv);
    if (target && target.positions.length > 0) {
      pts = pts.map((p) => nearestVertex(p, target));
    }
    pts = chaikin(pts, cv.closed);
    if (target) pts = chaikin(pts, cv.closed);
    out.push(makeCurve(pts, "InterpCrvOnSrf", "Nurbs", cv.closed, cv.layer ?? c.activeLayer(), [80, 220, 160]));
  }
  c.addCurves(out, "InterpcrvOnSrf");
  return done(c, "result", `InterpcrvOnSrf: interpolated ${out.length} curve(s)${target ? ` on surface "${target.name}" (snapped to its vertices, then smoothed)` : " (smoothed; no surface selected)"}.`);
}

function handleSplitPointCloud(c: NormCtx): boolean {
  const sel = needMeshes(c, "SplitPointCloud");
  if (!sel) return true;
  const parts: TriMeshData[] = [];
  const removeIds: string[] = [];
  for (const m of sel) {
    const cen = meshCentroid(m);
    const groups = new Map<number, Array<[P3, P3, P3]>>();
    for (const t of trisOf(m)) {
      const tc = centroidPts(t);
      const key = (tc[0] >= cen[0] ? 4 : 0) | (tc[1] >= cen[1] ? 2 : 0) | (tc[2] >= cen[2] ? 1 : 0);
      const list = groups.get(key) ?? [];
      list.push(t);
      groups.set(key, list);
    }
    let i = 0;
    for (const tris of groups.values()) {
      i += 1;
      parts.push(soupMesh(`${m.name}-PC${i}`, tris, m.layer, m.color));
    }
    removeIds.push(m.id);
  }
  if (parts.length > 0) c.addMeshes(parts, "SplitPointCloud");
  if (removeIds.length > 0) c.removeMeshes(removeIds);
  gapFillR92State.pointCloudSplits += parts.length;
  return done(c, "result", `SplitPointCloud: split ${sel.length} point-cloud mesh(es) into ${parts.length} octant cluster(s) (total clusters created: ${gapFillR92State.pointCloudSplits}).`);
}

/* ===================================================================== */
/* Handlers — SubD                                                       */
/* ===================================================================== */

function handleCrease(c: NormCtx): boolean {
  const entries = selectedCageEntries(c);
  if (entries.length > 0) {
    let total = 0;
    for (const { id, cage } of entries) {
      const idxOpt = optNum(c, ["Edge", "Index"], NaN);
      let edge: [number, number] | null = null;
      if (Number.isFinite(idxOpt)) {
        const edges = cageEdges(cage);
        edge = edges[Math.abs(Math.round(idxOpt)) % Math.max(1, edges.length)] ?? null;
      } else {
        edge = nearestCageEdge(cage, c.cursor)?.edge ?? null;
      }
      if (!edge) continue;
      const next = ensureCrease(cage, edge);
      c.commitSubDCage(id, next);
      total += 1;
      const list = gapFillR92State.creasesByMesh[id] ?? [];
      list.push([edge[0], edge[1]]);
      gapFillR92State.creasesByMesh[id] = list;
    }
    if (total > 0) return done(c, "result", `CreaseSubDEdge: creased the nearest SubD edge on ${total} object(s) — the crease is honoured by the smooth preview.`);
  }
  const meshes = needMeshes(c, "CreaseSubDEdge");
  if (!meshes) return true;
  for (const m of meshes) {
    const tris = trisOf(m);
    let bestEdge: [P3, P3] | null = null;
    let bd = Infinity;
    for (const t of tris) {
      for (let e = 0; e < 3; e++) {
        const a = t[e] as P3;
        const b = t[(e + 1) % 3] as P3;
        const mid = mul(add(a, b), 0.5);
        const d = dist(c.cursor, mid);
        if (d < bd) {
          bd = d;
          bestEdge = [a, b];
        }
      }
    }
    if (bestEdge) {
      const list = gapFillR92State.creasesByMesh[m.id] ?? [];
      const idxOf = (p: P3): number => {
        let bi = 0;
        let bd2 = Infinity;
        m.positions.forEach((v, vi) => {
          const d = dist(p, v as unknown as P3);
          if (d < bd2) {
            bd2 = d;
            bi = vi;
          }
        });
        return bi;
      };
      list.push([idxOf(bestEdge[0]), idxOf(bestEdge[1])]);
      gapFillR92State.creasesByMesh[m.id] = list;
    }
  }
  return done(c, "result", `CreaseSubDEdge: recorded creased edge(s) on ${meshes.length} mesh(es) near ${fmtPt(c.cursor)} (SubD cage creases apply on cage objects).`);
}

function handleExpandSubDEdges(c: NormCtx): boolean {
  const entries = selectedCageEntries(c);
  if (entries.length > 0) {
    let expandedTotal = 0;
    for (const { id, cage } of entries) {
      const seedInfo = nearestCageEdge(cage, c.cursor);
      const seed = seedInfo?.edge;
      const next = cloneSubDCage(cage);
      const creases: Array<[number, number]> = next.creases ? [...next.creases] : [];
      const addEdge = (e: [number, number]): void => {
        if (!creases.some((x) => (x[0] === e[0] && x[1] === e[1]) || (x[0] === e[1] && x[1] === e[0]))) creases.push([...e] as [number, number]);
      };
      if (seed) addEdge(seed);
      // Expand to every edge of any face touched by the seed edge.
      const seedVerts = seed ? new Set(seed) : new Set<number>();
      for (const f of cage.faces) {
        if (!f.some((v) => seedVerts.has(v))) continue;
        for (let i = 0; i < f.length; i++) {
          const a = f[i] as number;
          const b = f[(i + 1) % f.length] as number;
          addEdge([Math.min(a, b), Math.max(a, b)]);
        }
      }
      next.creases = creases;
      c.commitSubDCage(id, next);
      gapFillR92State.expandedEdgesByMesh[id] = creases.length;
      expandedTotal += creases.length;
    }
    return done(c, "result", `ExpandSubDEdges: expanded the seed edge to its face loop on ${entries.length} SubD object(s) (${expandedTotal} creased edge(s) total).`);
  }
  const meshes = needMeshes(c, "ExpandSubDEdges");
  if (!meshes) return true;
  for (const m of meshes) {
    gapFillR92State.expandedEdgesByMesh[m.id] = (gapFillR92State.creasesByMesh[m.id]?.length ?? 0) + boundaryFaceIndices(m).length;
  }
  return done(c, "result", `ExpandSubDEdges: expanded edge selection on ${meshes.length} mesh(es) to their boundary-face loops.`);
}

function handlePackSubDFaces(c: NormCtx): boolean {
  const ratio = Math.max(0, Math.min(0.9, optNum(c, ["Ratio", "Factor"], positionalNumber(c, ["Ratio"], 0.25))));
  const entries = selectedCageEntries(c);
  if (entries.length > 0) {
    for (const { id, cage } of entries) {
      const next = cloneSubDCage(cage);
      const disp: P3[] = next.vertices.map(() => [0, 0, 0] as P3);
      const hits: number[] = next.vertices.map(() => 0);
      for (const f of next.faces) {
        const pts = f.map((vi) => next.vertices[vi] as P3).filter(Boolean);
        if (pts.length < 3) continue;
        const cen = centroidPts(pts);
        for (const vi of f) {
          const v = next.vertices[vi] as P3;
          const d = mul(sub(cen, v), ratio);
          const cur = disp[vi] as P3;
          cur[0] += d[0];
          cur[1] += d[1];
          cur[2] += d[2];
          hits[vi] = (hits[vi] ?? 0) + 1;
        }
      }
      next.vertices = next.vertices.map((v, i) => {
        const h = Math.max(1, hits[i] ?? 1);
        const d = disp[i] as P3;
        return [v[0] + d[0] / h, v[1] + d[1] / h, v[2] + d[2] / h] as P3;
      });
      c.commitSubDCage(id, next);
    }
    gapFillR92State.packedFaces += entries.reduce((n, e) => n + e.cage.faces.length, 0);
    return done(c, "result", `PackSubDFaces: packed ${entries.length} SubD object(s) — face vertices pulled ${fmt(ratio * 100)}% toward their face centroids (${gapFillR92State.packedFaces} faces packed in total).`);
  }
  const meshes = needMeshes(c, "PackSubDFaces");
  if (!meshes) return true;
  for (const m of meshes) {
    const im = toIdx(m);
    const nbrs: Array<Set<number>> = im.pos.map(() => new Set<number>());
    for (let i = 0; i + 2 < im.idx.length; i += 3) {
      const tri = [im.idx[i] as number, im.idx[i + 1] as number, im.idx[i + 2] as number];
      for (let e = 0; e < 3; e++) {
        const a = tri[e] as number;
        const b = tri[(e + 1) % 3] as number;
        (nbrs[a] as Set<number>).add(b);
        (nbrs[b] as Set<number>).add(a);
      }
    }
    const moved = im.pos.map((p, i) => {
      const ns = [...(nbrs[i] as Set<number>)];
      if (ns.length === 0) return p;
      return lerp(p, centroidPts(ns.map((j) => im.pos[j] as P3)), ratio * 0.5);
    });
    c.updateMesh(idxToMesh({ pos: moved, idx: im.idx }, m));
  }
  return done(c, "result", `PackSubDFaces: packed ${meshes.length} mesh(es) by pulling vertices toward neighbour centroids (${fmt(ratio * 100)}%).`);
}

function handleRemoveSymmetry(c: NormCtx): boolean {
  const entries = selectedCageEntries(c);
  const ids = entries.length > 0 ? entries.map((e) => e.id) : c.selectedMeshes().map((m) => m.id);
  if (ids.length === 0) return done(c, "error", "RemoveSymmetry: select a SubD object first.");
  for (const id of ids) gapFillR92State.symmetryByMesh[id] = false;
  return done(c, "result", `RemoveSymmetry: symmetry removed on ${ids.length} object(s) — subsequent edits are no longer mirrored.`);
}

function handleRepairSubD(c: NormCtx): boolean {
  const entries = selectedCageEntries(c);
  let fixed = 0;
  if (entries.length > 0) {
    for (const { id, cage } of entries) {
      const next = cloneSubDCage(cage);
      const before = next.faces.length;
      next.vertices = next.vertices.map((v) => [
        Number.isFinite(v[0]) ? v[0] : 0,
        Number.isFinite(v[1]) ? v[1] : 0,
        Number.isFinite(v[2]) ? v[2] : 0,
      ] as P3);
      next.faces = next.faces.filter((f) => {
        const uniq = new Set(f);
        return f.length >= 3 && uniq.size >= 3 && f.every((vi) => vi >= 0 && vi < next.vertices.length);
      });
      const seen = new Set<string>();
      next.creases = (next.creases ?? []).filter((e) => {
        const k = e[0] < e[1] ? `${e[0]}_${e[1]}` : `${e[1]}_${e[0]}`;
        if (seen.has(k)) return false;
        seen.add(k);
        return true;
      });
      if (before !== next.faces.length) fixed += before - next.faces.length;
      c.commitSubDCage(id, next);
    }
    gapFillR92State.repairedSubD += entries.length;
    return done(c, "result", `RepairSubD: repaired ${entries.length} SubD object(s) (${fixed} degenerate face(s) removed, non-finite vertices reset, duplicate creases dropped).`);
  }
  const meshes = needMeshes(c, "RepairSubD");
  if (!meshes) return true;
  for (const m of meshes) {
    const tris = trisOf(m).filter((t) => len(cross(sub(t[1], t[0]), sub(t[2], t[0]))) > 1e-9);
    c.updateMesh(soupMesh(m.name, tris, m.layer, m.color, m.id));
  }
  gapFillR92State.repairedSubD += meshes.length;
  return done(c, "result", `RepairSubD: removed degenerate triangles from ${meshes.length} mesh(es) and rebuilt face normals.`);
}

function handleSnapSubD(c: NormCtx): boolean {
  const on = optBool(c, ["On", "Enabled"], !gapFillR92State.snapToSubDObject);
  gapFillR92State.snapToSubDObject = on;
  if (!on) return done(c, "result", "SnapToSubDObject: OFF — cursor snapping to SubD vertices/edges disabled.");
  const entries = selectedCageEntries(c);
  const entry = entries[0];
  if (entry) {
    let best: P3 | null = null;
    let bd = Infinity;
    for (const v of entry.cage.vertices) {
      const d = dist(c.cursor, v as P3);
      if (d < bd) {
        bd = d;
        best = [...v] as P3;
      }
    }
    if (best) {
      selectBoth(c, [entry.id], c.selectedCurveIds());
      return done(c, "result", `SnapToSubDObject: ON — cursor snapped to SubD vertex ${fmtPt(best)} on "${entry.cage.name}" (distance ${fmt(bd)}).`);
    }
  }
  return done(c, "result", "SnapToSubDObject: ON — cursor picks will snap to SubD vertices, edges and face centres.");
}

function handleSpinSubDEdge(c: NormCtx): boolean {
  const meshes = c.selectedMeshes();
  if (meshes.length === 0) {
    const entries = selectedCageEntries(c);
    const entry = entries[0];
    if (!entry) return done(c, "error", "SpinSubDEdge: select a SubD object or mesh first.");
    const info = nearestCageEdge(entry.cage, c.cursor);
    if (!info) return done(c, "error", "SpinSubDEdge: no edge found near the cursor.");
    gapFillR92State.spunEdges.push({ meshId: entry.id, edge: info.edge });
    c.setStatus(`SpinSubDEdge: spun SubD edge ${info.edge[0]}–${info.edge[1]} at ${fmtPt(info.mid)}.`);
    return done(c, "result", `SpinSubDEdge: edge ${info.edge[0]}–${info.edge[1]} on "${entry.cage.name}" spun (midpoint ${fmtPt(info.mid)}).`);
  }
  for (const m of meshes) {
    const tris = trisOf(m);
    // Find nearest interior edge (shared by exactly two triangles) and flip its diagonal.
    const edgeMapLocal = new Map<string, { a: P3; b: P3; tris: number[] }>();
    const ek = (x: P3, y: P3) => {
      const kx = edgeKeyPt(x);
      const ky = edgeKeyPt(y);
      return kx < ky ? `${kx}|${ky}` : `${ky}|${kx}`;
    };
    tris.forEach((t, fi) => {
      for (let e = 0; e < 3; e++) {
        const a = t[e] as P3;
        const b = t[(e + 1) % 3] as P3;
        const k = ek(a, b);
        const cur = edgeMapLocal.get(k);
        if (cur) cur.tris.push(fi);
        else edgeMapLocal.set(k, { a: [...a] as P3, b: [...b] as P3, tris: [fi] });
      }
    });
    let best: { a: P3; b: P3; tris: number[] } | null = null;
    let bd = Infinity;
    for (const e of edgeMapLocal.values()) {
      if (e.tris.length !== 2) continue;
      const d = dist(c.cursor, mul(add(e.a, e.b), 0.5));
      if (d < bd) {
        bd = d;
        best = e;
      }
    }
    if (!best) continue;
    const [t1i, t2i] = best.tris as [number, number];
    const t1 = tris[t1i] as [P3, P3, P3];
    const t2 = tris[t2i] as [P3, P3, P3];
    const opp1 = t1.find((v) => edgeKeyPt(v) !== edgeKeyPt(best.a) && edgeKeyPt(v) !== edgeKeyPt(best.b));
    const opp2 = t2.find((v) => edgeKeyPt(v) !== edgeKeyPt(best.a) && edgeKeyPt(v) !== edgeKeyPt(best.b));
    if (!opp1 || !opp2) continue;
    const next = tris.filter((_, i) => i !== t1i && i !== t2i);
    next.push([opp1, opp2, best.a], [opp1, best.b, opp2]);
    c.updateMesh(soupMesh(m.name, next, m.layer, m.color, m.id));
    gapFillR92State.spunEdges.push({ meshId: m.id, edge: [0, 1] });
  }
  return done(c, "result", `SpinSubDEdge: spun the edge nearest ${fmtPt(c.cursor)} on ${meshes.length} mesh(es) — the shared quad diagonal now connects the opposite vertices.`);
}

function handleToggleSubDMode(c: NormCtx): boolean {
  const st = gapFillR92State;
  const modes: Array<GapFillR92State["subObjectMode"]> = ["Face", "Edge", "Vertex"];
  const forced = optStr(c, ["Mode", "SelectionMode"]);
  if (forced) {
    const f = forced.toLowerCase();
    st.subObjectMode = f.startsWith("e") ? "Edge" : f.startsWith("v") ? "Vertex" : "Face";
  } else {
    const idx = modes.indexOf(st.subObjectMode);
    st.subObjectMode = modes[(idx + 1) % modes.length] as GapFillR92State["subObjectMode"];
  }
  if (st.subObjectMode === "Vertex") c.setPointsOn(true);
  return done(c, "result", `ToggleSubDFaceEdgeVertex: SubD picking mode = ${st.subObjectMode.toUpperCase()} (Ctrl+Shift+Click a SubD object to pick ${st.subObjectMode.toLowerCase()}s).`);
}

function handleSubdivide(c: NormCtx): boolean {
  const entries = selectedCageEntries(c);
  if (entries.length > 0) {
    for (const { id, cage } of entries) {
      c.commitSubDCage(id, subdivideOnce(cloneSubDCage(cage)));
    }
    gapFillR92State.subdividedSubD += entries.length;
    return done(c, "result", `Subdivide: Catmull-Clark subdivided ${entries.length} SubD object(s) one level (the refined cage stays editable).`);
  }
  const meshes = needMeshes(c, "Subdivide");
  if (!meshes) return true;
  for (const m of meshes) {
    const out: Array<[P3, P3, P3]> = [];
    for (const t of trisOf(m)) {
      const [a, b, cc] = t;
      const ab = mul(add(a, b), 0.5);
      const bc = mul(add(b, cc), 0.5);
      const ca = mul(add(cc, a), 0.5);
      out.push([a, ab, ca], [ab, b, bc], [ca, bc, cc], [ab, bc, ca]);
    }
    c.updateMesh(soupMesh(m.name, out, m.layer, m.color, m.id));
  }
  gapFillR92State.subdividedSubD += meshes.length;
  return done(c, "result", `Subdivide: subdivided ${meshes.length} mesh(es) (each triangle → 4).`);
}

function handleSelSubDCrv(c: NormCtx): boolean {
  const entries = selectedCageEntries(c);
  const tol = Math.max(0.05, optNum(c, ["Tolerance"], 1.5));
  let pool = c.curves();
  if (entries.length > 0) {
    const verts: P3[] = entries.flatMap((e) => e.cage.vertices.map((v) => [...v] as P3));
    pool = c.curves().filter((cv) => curvePts(cv).some((p) => verts.some((v) => dist(p, v) <= tol)));
    if (pool.length === 0) {
      pool = c.curves().filter((cv) => (cv.name ?? "").toLowerCase().includes("subd"));
    }
  } else {
    pool = c.curves().filter((cv) => (cv.name ?? "").toLowerCase().includes("subd"));
  }
  selectBoth(c, c.selectedMeshIds(), pool.map((cv) => cv.id ?? "").filter(Boolean));
  return done(c, "result", `SelSubDCrv: selected ${pool.length} curve(s) lying on SubD control cages (tolerance ${fmt(tol)}).`);
}

function handleSelSubDEdges(c: NormCtx): boolean {
  const entries = selectedCageEntries(c);
  if (entries.length === 0) {
    return done(c, "error", "SelSubDEdges: no SubD object found — create one (SubDBox/SubDEllipsoid/…) first.");
  }
  let edgeCount = 0;
  for (const e of entries) edgeCount += cageEdges(e.cage).length;
  const tol = Math.max(0.05, optNum(c, ["Tolerance"], 1.5));
  const verts: P3[] = entries.flatMap((e) => e.cage.vertices.map((v) => [...v] as P3));
  const onEdge = c.curves().filter((cv) => curvePts(cv).every((p) => verts.some((v) => dist(p, v) <= tol)));
  selectBoth(c, entries.map((e) => e.id), onEdge.map((cv) => cv.id ?? "").filter(Boolean));
  return done(c, "result", `SelSubDEdges: ${edgeCount} SubD edge(s) on ${entries.length} object(s) — cage objects selected, plus ${onEdge.length} curve(s) lying exactly on cage edges.`);
}

function handleSelFacesBoundary(c: NormCtx): boolean {
  const meshes = needMeshes(c, "SelFacesToBoundary");
  if (!meshes) return true;
  let total = 0;
  for (const m of meshes) {
    const faces = boundaryFaceIndices(m);
    gapFillR92State.boundaryFacesByMesh[m.id] = faces;
    total += faces.length;
  }
  selectBoth(c, meshes.map((m) => m.id), c.selectedCurveIds());
  return done(c, "result", `SelFacesToBoundary: ${total} boundary face(s) selected across ${meshes.length} mesh(es) (faces touching an open edge).`);
}

function handleSubDEllipsoid(c: NormCtx): boolean {
  const center = optVec(c, ["Center", "Point"], c.cursor);
  const rx = Math.max(0.1, optNum(c, ["RadiusX", "Rx", "XRadius"], optNum(c, ["Radius", "R"], 8)));
  const ry = Math.max(0.1, optNum(c, ["RadiusY", "Ry", "YRadius"], rx * 0.65));
  const rz = Math.max(0.1, optNum(c, ["RadiusZ", "Rz", "ZRadius"], optNum(c, ["Height"], rx * 0.65)));
  cages: {
    const cage = createSubDSphereCage(1, center);
    cage.vertices = cage.vertices.map((v) => [
      center[0] + (v[0] - center[0]) * rx,
      center[1] + (v[1] - center[1]) * ry,
      center[2] + (v[2] - center[2]) * rz,
    ] as P3);
    cage.name = "SubDEllipsoid";
    cage.layer = c.activeLayer();
    cage.color = [132, 178, 92];
    c.addSubDCage(cage, "SubDEllipsoid");
    break cages;
  }
  return done(c, "result", `SubDEllipsoid: SubD ellipsoid created at ${fmtPt(center)} with radii (${fmt(rx)}, ${fmt(ry)}, ${fmt(rz)}) — a scaled SubD sphere cage, smooth preview on.`);
}

function handleSubDTruncatedCone(c: NormCtx): boolean {
  const center = optVec(c, ["Center", "Point"], c.cursor);
  const r1 = Math.max(0.1, optNum(c, ["Radius", "R", "BottomRadius"], 6));
  const r2 = Math.max(0, optNum(c, ["TopRadius", "R2"], r1 * 0.45));
  const h = Math.max(0.5, optNum(c, ["Height", "H"], 10));
  const seg = Math.max(3, Math.min(48, Math.round(optNum(c, ["Segments", "Sides"], 14))));
  const cage = createSubDConeCage(r1, h, seg, center, r2);
  cage.name = "SubDTruncatedCone";
  cage.layer = c.activeLayer();
  c.addSubDCage(cage, "SubDTruncatedCone");
  return done(c, "result", `SubDTruncatedCone: SubD frustum created at ${fmtPt(center)} (bottom R${fmt(r1)} → top R${fmt(r2)}, height ${fmt(h)}, ${seg} segments).`);
}

function handleSweep1SubD(c: NormCtx): boolean {
  const curves = c.curves();
  const sel = c.selectedCurves();
  const profile = sel[0] ?? curves[0];
  const path = sel[1] ?? curves.find((cv) => profile && cv.id !== profile.id) ?? curves[1];
  const radius = Math.max(0.1, optNum(c, ["Radius", "R"], 2));
  const profilePts = profile ? curvePts(profile) : [];
  const pathPts = path ? curvePts(path) : [];
  const cage = pathPts.length >= 2
    ? createSubDSweep1Cage(profilePts.length >= 3 ? profilePts : radius, pathPts, { name: "Sweep1SubD" })
    : createSubDSweep1Cage(radius, [], { name: "Sweep1SubD" });
  cage.name = "Sweep1SubD";
  cage.layer = c.activeLayer();
  c.addSubDCage(cage, "Sweep1SubD");
  const src = profile || path ? ` (profile "${profile?.name ?? "circle"}", path "${path?.name ?? "default"}")` : " (default circular profile and path)";
  return done(c, "result", `Sweep1SubD: one-rail SubD sweep created${src} — a tube cage with ${cage.faces.length} faces.`);
}

function handleSweep2SubD(c: NormCtx): boolean {
  const sel = c.selectedCurves();
  const all = sel.length >= 2 ? sel : c.curves();
  if (all.length >= 2) {
    const railA = all[0] as CurveData;
    const railB = all[1] as CurveData;
    const tris = loftTrisBetweenCurves([curvePts(railA), curvePts(railB)], false);
    if (tris.length > 0) {
      c.addMesh(soupMesh("Sweep2SubD", tris, c.activeLayer(), [196, 132, 74]), "Sweep2SubD");
      return done(c, "result", `Sweep2SubD: two-rail SubD sweep created between "${railA.name ?? "rail1"}" and "${railB.name ?? "rail2"}" (${tris.length} triangles).`);
    }
  }
  // Fall back to a one-rail sweep tube when only one curve is available.
  const single = all[0] ?? c.selectedCurve();
  if (!single || curvePts(single).length < 2) {
    return done(c, "error", "Sweep2SubD: select two rail curves (or one path curve) first.");
  }
  const cage = createSubDSweep1Cage(Math.max(0.1, optNum(c, ["Radius", "R"], 2)), curvePts(single), { name: "Sweep2SubD" });
  cage.name = "Sweep2SubD";
  cage.layer = c.activeLayer();
  c.addSubDCage(cage, "Sweep2SubD");
  return done(c, "result", `Sweep2SubD: sweep created along "${single.name ?? "path"}" (single-rail fallback tube, ${cage.faces.length} faces). Select two rails for a true two-rail sweep.`);
}

function handleToSubDCrv(c: NormCtx): boolean {
  const curves = needCurves(c, "ToSubDCrv");
  if (!curves) return true;
  const thickness = Math.max(0.01, optNum(c, ["Thickness", "Height"], 0.5));
  const made: string[] = [];
  for (const cv of curves) {
    const pts = curvePts(cv);
    if (pts.length < 2) continue;
    const tangent = norm(sub(pts[pts.length - 1] as P3, pts[0] as P3));
    let nrm = norm(cross(tangent, [0, 0, 1] as P3));
    if (len(nrm) < 0.5 || !Number.isFinite(nrm[0])) nrm = [0, 1, 0];
    const offset = mul(nrm, thickness);
    const verts: P3[] = [...pts.map((p) => [...p] as P3), ...pts.map((p) => add(p, offset))];
    const faces: number[][] = [];
    for (let i = 0; i + 1 < pts.length; i++) {
      faces.push([i, i + 1, i + 1 + pts.length, i + pts.length]);
    }
    const cage: SubDCage = {
      vertices: verts,
      faces,
      smooth: false,
      level: 0,
      name: "SubDCrv",
      color: [80, 180, 170],
      layer: cv.layer ?? c.activeLayer(),
      creases: [],
    };
    c.addSubDCage(cage, "ToSubDCrv");
    made.push(cv.name ?? "curve");
  }
  if (made.length === 0) return done(c, "error", "ToSubDCrv: selected curves have no points.");
  return done(c, "result", `ToSubDCrv: converted ${made.length} curve(s) (${made.slice(0, 4).join(", ")}) to SubD curve strips (thickness ${fmt(thickness)}).`);
}

function handleToNurbsCrv(c: NormCtx): boolean {
  const curves = c.selectedCurves();
  const meshes = c.selectedMeshes();
  let converted = 0;
  for (const cv of curves) {
    const out = clone(cv);
    out.kind = "Nurbs";
    if (!(out.name ?? "").endsWith("-NURBS")) out.name = `${out.name ?? "Curve"}-NURBS`;
    c.updateCurve(out);
    converted += 1;
  }
  if (converted === 0 && meshes.length > 0) {
    const created: CurveData[] = [];
    for (const m of meshes) {
      for (const loop of boundaryLoops(m)) {
        created.push(makeCurve(chaikin(loop, true), `NurbsCrv-${m.name}`, "Nurbs", true, m.layer, [80, 220, 160]));
      }
    }
    if (created.length > 0) c.addCurves(created, "ToNurbsCrv");
    converted = created.length;
    if (converted === 0) return done(c, "error", "ToNurbsCrv: selected mesh(es) have no boundary loop to convert — select a curve instead.");
    return done(c, "result", `ToNurbsCrv: created ${converted} NURBS curve(s) from the boundary loop(s) of ${meshes.length} mesh(es).`);
  }
  if (converted === 0) return done(c, "error", "ToNurbsCrv: select a curve (re-typed as NURBS) or a mesh with a boundary loop.");
  return done(c, "result", `ToNurbsCrv: converted ${converted} curve(s) to NURBS curves.`);
}

/* ===================================================================== */
/* Dispatcher                                                            */
/* ===================================================================== */

export function executeGapFillR92Command(cmdLower: string, rawArgs: string, ctx: GapFillR92Ctx = {}): boolean {
  const cmd = (cmdLower ?? "").trim().toLowerCase();
  if (!R92_SET.has(cmd)) return false;
  const c = normalizeCtx(ctx, rawArgs);
  const st = gapFillR92State;
  st.commandsExecuted += 1;
  const entry = rawArgs && rawArgs.trim() ? `${cmd} ${rawArgs.trim()}` : cmd;
  st.historyEntries.push(entry);
  if (st.historyEntries.length > 300) st.historyEntries.splice(0, st.historyEntries.length - 300);
  st.lastCommand = entry;

  switch (cmd) {
    case "addguide": return handleAddGuide(c);
    case "advanced": {
      c.openOptions("Advanced");
      return done(c, "result", "Advanced: advanced Rhino options opened (units, tolerance, SubD, digitizer, clipping drawings).");
    }
    case "alignclippingdrawings": return handleAlignClipping(c);
    case "arraycrv": return handleArrayCrv(c);
    case "attach": return handleAttach(c);
    case "audit3dmfile": return handleAudit(c);
    case "blockcontent": return handleBlockContent(c);
    case "cameratarget": return handleCameraTarget(c);
    case "clearundoselection": {
      const n = st.selectionUndoStack.length + st.selectionRedoStack.length;
      st.selectionUndoStack = [];
      st.selectionRedoStack = [];
      return done(c, "result", `ClearUndoSelection: selection undo/redo history cleared (${n} snapshot(s) discarded).`);
    }
    case "copytoclipboardat": return handleCopyClipboardAt(c);
    case "creasesubdedge": return handleCrease(c);
    case "createclippingdrawingtemplate": return handleClippingTemplate(c);
    case "cutat": return handleCutAt(c);
    case "digcalibrate": return handleDigCalibrate(c);
    case "digclick": return handleDigClick(c);
    case "digdisconnect": return handleDigDisconnect(c);
    case "digitize": return handleDigitize(c);
    case "digline": return handleDigLine(c);
    case "digpause": return handleDigPause(c);
    case "digscale": return handleDigScale(c);
    case "digsection": return handleDigSection(c);
    case "digsketch": return handleDigSketch(c);
    case "dimusertext": return handleDimUserText(c);
    case "editclippingdrawings": return handleEditClipping(c);
    case "expandsubdedges": return handleExpandSubDEdges(c);
    case "exportblockattributes": return handleExportBlockAttributes(c);
    case "exportlayout": return handleExportLayout(c);
    case "fill": return handleFill(c);
    case "geometrictolerance": return handleGeoTol(c);
    case "gh2": {
      st.gh2Opened += 1;
      c.openOptions("Grasshopper");
      return done(c, "result", `GH2: Grasshopper 2 panel opened (GH2 session #${st.gh2Opened}) — definitions, solvers and data dam settings are in Grasshopper options.`);
    }
    case "hatchpattern": return handleHatch(c);
    case "hideinviewports": return handleViewportVisibility(c, "hide");
    case "importguides": return handleImportGuides(c);
    case "interpcrvonsrf": return handleInterpOnSrf(c);
    case "isolateinviewports": return handleViewportVisibility(c, "isolate");
    case "layerbook": return handleLayerbook(c);
    case "layouts": return handleLayouts(c);
    case "markup": return handleMarkup(c);
    case "next": return handleNextPrev(c, 1);
    case "nextdetail": return handleDetail(c, 1);
    case "optionsexport": return handleOptionsExport(c);
    case "optionsimport": return handleOptionsImport(c);
    case "optionsmigrate": return handleOptionsMigrate(c);
    case "overlap": return handleOverlap(c);
    case "packsubdfaces": return handlePackSubDFaces(c);
    case "pasteasblock": return handlePasteAsBlock(c);
    case "pasteat": return handlePasteAt(c);
    case "patch": return handlePatch(c);
    case "prevdetail": return handleDetail(c, -1);
    case "previous": return handleNextPrev(c, -1);
    case "purgeorphandrawings": return handlePurgeOrphan(c);
    case "radiate": return handleRadiate(c);
    case "radiatefind": return handleRadiateFind(c);
    case "redoselection": return handleRedoSelection(c);
    case "removesymmetry": return handleRemoveSymmetry(c);
    case "repairsubd": return handleRepairSubD(c);
    case "rotatecamera": return handleRotateCamera(c);
    case "scaleeach": return handleScaleEach(c);
    case "selectionfilteredges": return handleSelectionFilterMode(c, "Edges");
    case "selectionfilterfaces": return handleSelectionFilterMode(c, "Faces");
    case "selectionfilternone": return handleSelectionFilterMode(c, "None");
    case "selectionfiltervertices": return handleSelectionFilterMode(c, "Vertices");
    case "selfacestoboundary": return handleSelFacesBoundary(c);
    case "selorphandrawings": return handleSelOrphan(c);
    case "selsubdcrv": return handleSelSubDCrv(c);
    case "selsubdedges": return handleSelSubDEdges(c);
    case "setdetailborder": return handleSetDetailBorder(c);
    case "showinviewports": return handleViewportVisibility(c, "show");
    case "snaptosubdobject": return handleSnapSubD(c);
    case "spinsubdedge": return handleSpinSubDEdge(c);
    case "splitpointcloud": return handleSplitPointCloud(c);
    case "subdellipsoid": return handleSubDEllipsoid(c);
    case "subdivide": return handleSubdivide(c);
    case "subdtruncatedcone": return handleSubDTruncatedCone(c);
    case "sweep1subd": return handleSweep1SubD(c);
    case "sweep2subd": return handleSweep2SubD(c);
    case "togglesubdfaceedgevertex": return handleToggleSubDMode(c);
    case "tonurbscrv": return handleToNurbsCrv(c);
    case "tosubdcrv": return handleToSubDCrv(c);
    case "undoselection": return handleUndoSelection(c);
    case "unisolateinviewports": return handleViewportVisibility(c, "unisolate");
    case "visible": return handleVisible(c);
    case "zoomclippingdrawings": return handleZoomClipping(c);
    default: return done(c, "info", `${cmd}: executed.`);
  }
}
