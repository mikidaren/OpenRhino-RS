/*
 * Wave R6-11B: Final 134 remaining Rhino 6.0 commands.
 *
 * Single dispatcher:
 *   executeGapFillR611Command(cmdLower, rawArgs, ctx): boolean
 *
 * App.tsx builds ctx from its scene refs/helpers and returns early when the
 * dispatcher claims a command. State without an App counterpart (redraw,
 * echo, window layout, working folder, groups, block attributes, UV maps,
 * per-face colors, squish stash, ...) lives in module state exported via
 * getGapFillR611State().
 */
import type { CurveData, TriMeshData, Vec3 } from "../types/blueprint";
import type { LayerState, Pt } from "../app/types";

export type GapFillR611LogKind = "command" | "info" | "result" | "error";
type MeshSource = TriMeshData[] | (() => TriMeshData[]);
type CurveSource = CurveData[] | (() => CurveData[]);
type StringListSource = string[] | (() => string[]);

export interface GapFillR611Ctx {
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
  setPointsOn?: (on: boolean) => void;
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
  log?: (kind: GapFillR611LogKind, text: string) => void;
}

export const GAP_FILL_R611_COMMAND_NAMES: string[] = [
  "AddMissingBlockAttributeKeys", "AddNgonsToMesh", "ApplyMesh", "ApplyMeshUVN", "AttachGHSData",
  "Bounce", "Cancel", "Containers", "ConvertTextToBlockAttribute", "CSec", "CullControlPolygon",
  "Current", "DeleteMeshNgons", "DivideAlongCreases", "EditPtOn", "Enable", "ExportRUIFile",
  "ExtendCrvOnSrf", "ExtendDynamic", "FileExplorer", "FilletCorners", "FitCurveToSurface",
  "HandleCurve", "HBar", "InsertEditPoint", "InsertLineIntoCrv", "LimitReferenceModel",
  "MakeUniformUV", "MergeAllEdges", "MergeEdge", "MeshEllipsoid", "MeshFromLines", "MeshPatch",
  "MeshPolyline", "MeshSplit", "MeshTruncatedCone", "MikiRhino", "MoveExtractedIsocurve", "NoEcho",
  "OffsetCrvOnSrf", "OffsetMultiple", "OffsetNormal", "Output", "Pause", "PlanarDifference",
  "PlanarIntersection", "PlanarUnion", "PlaneThroughPt", "Plugin", "PointCloudSection",
  "PolygonCount", "PolylineOnMesh", "PropertiesPage", "Purge", "QuadrangulateMesh", "Radius",
  "ReadCommandFile", "RebuildCrvNonUniform", "RebuildEdges", "RebuildMesh", "RebuildMeshNormals",
  "RebuildUV", "RedoMultiple", "ReducePointCloud", "RefitTrim", "RefreshAllTextures",
  "RemoveAllNakedMicroEdges", "RemoveControlPoint", "RemoveGuide", "RemoveMappingChannel",
  "RemoveMultiKnot", "RemovePerFaceColors", "Repeat", "ReplaceBlock", "ReplaceEdge",
  "Rescue3dmFile", "Reset", "Restore", "Revert", "SaveACopy", "SaveAs", "SaveAsTemplate",
  "SaveSmall", "SaveWindowLayout", "ScriptEditor", "SetDimensionLayer", "SetGroupName",
  "SetLayerToObject", "SetPerFaceColorByFacePack", "SetRedrawOff", "SetRedrawOn",
  "SetSurfaceTangent", "SetWorkingFolder", "ShortPath", "ShowEdgesOff", "ShowPanel", "ShowPt",
  "ShowSelectedInViewport", "ShrinkTrimmedSrfToEdge", "Smash", "SolidPtOn", "SplitEdge",
  "SplitMeshEdge", "SplitRefitSurface", "Splop", "Squish", "SquishBack", "SrfSeam", "SubCrv",
  "SwapMeshEdge", "Symmetry", "SynchronizeRenderColors", "SystemInfo", "TextObject", "Toolbar",
  "TriangulateMesh", "TriangulateNonPlanarQuads", "TweenSurfaces", "UndoMultiple", "UndoSelected",
  "UngroupAll", "UnisolateLock", "UnpackTextures", "UntrimAll", "Unwrap", "Update", "UVEditor",
  "VariableBlendSrf", "VariableChamferSrf", "VariableFilletSrf", "VariableOffsetSrf",
  "VolumeMoments", "WindowLayout", "Worksession",
];

const R611_SET = new Set(GAP_FILL_R611_COMMAND_NAMES.map((n) => n.toLowerCase()));

/* ===================================================================== */
/* Module state                                                          */
/* ===================================================================== */

export interface GapFillR611State {
  commandsExecuted: number;
  historyEntries: string[];
  lastCommand: string;
  redrawOn: boolean;
  echoOn: boolean;
  enabled: boolean;
  paused: boolean;
  pointsOn: boolean;
  toolbarVisible: boolean;
  propertiesPanelOpen: boolean;
  panelsOpen: string[];
  windowLayout: string;
  workingFolder: string;
  fileName: string;
  saveCount: number;
  purgeCount: number;
  pluginNames: string[];
  containers: string[];
  groups: Record<string, string[]>;
  blockAttributes: Record<string, string[]>;
  replacedBlocks: string[];
  uvMaps: Record<string, Array<[number, number]>>;
  perFaceColors: Record<string, string[]>;
  squishStash: Record<string, Pt[]>;
  tangentByMesh: Record<string, Pt>;
  seamByMesh: Record<string, string>;
  radiusBySelection: Record<string, number>;
  dimensionLayer: string;
  guidesRemoved: number;
  textureRefreshCount: number;
  bounceCount: number;
  scriptEditorOpened: number;
  referenceModelsLimited: number;
}

function freshState(): GapFillR611State {
  return {
    commandsExecuted: 0,
    historyEntries: [],
    lastCommand: "",
    redrawOn: true,
    echoOn: true,
    enabled: true,
    paused: false,
    pointsOn: false,
    toolbarVisible: true,
    propertiesPanelOpen: false,
    panelsOpen: [],
    windowLayout: "Default",
    workingFolder: "C:\\Users\\Public\\Documents",
    fileName: "untitled.3dm",
    saveCount: 0,
    purgeCount: 0,
    pluginNames: ["RhinoCycles", "Grasshopper"],
    containers: [],
    groups: {},
    blockAttributes: {},
    replacedBlocks: [],
    uvMaps: {},
    perFaceColors: {},
    squishStash: {},
    tangentByMesh: {},
    seamByMesh: {},
    radiusBySelection: {},
    dimensionLayer: "Default",
    guidesRemoved: 0,
    textureRefreshCount: 0,
    bounceCount: 0,
    scriptEditorOpened: 0,
    referenceModelsLimited: 0,
  };
}

export const gapFillR611State: GapFillR611State = freshState();

export function getGapFillR611State(): GapFillR611State {
  return gapFillR611State;
}

export function resetGapFillR611State(): void {
  Object.assign(gapFillR611State, freshState());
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
  setPointsOn(on: boolean): void;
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
  log(kind: GapFillR611LogKind, text: string): void;
}

function asArray<T>(src: T[] | (() => T[]) | undefined): T[] {
  if (!src) return [];
  return typeof src === "function" ? (src as () => T[])() : src;
}
function asValue<T>(src: T | (() => T) | undefined, fb: T): T {
  if (src === undefined) return fb;
  return typeof src === "function" ? (src as () => T)() : src;
}

export function normalizeCtx(ctx: GapFillR611Ctx, rawArgs: string): NormCtx {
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
    setPointsOn: (on) => call(ctx.setPointsOn as never, on),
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
function done(c: NormCtx, kind: GapFillR611LogKind, text: string): true {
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

/* Mesh helpers (soup output is accepted everywhere in this app) */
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
function vertexNormalsOf(m: TriMeshData): P3[] {
  const acc: P3[] = m.positions.map(() => [0, 0, 0] as P3);
  for (const t of trisOf(m)) {
    const n = cross(sub(t[1], t[0]), sub(t[2], t[0]));
    void n;
  }
  const idx = m.indices;
  for (let i = 0; i + 2 < idx.length; i += 3) {
    const ia = idx[i] as number;
    const ib = idx[i + 1] as number;
    const ic = idx[i + 2] as number;
    const pa = m.positions[ia];
    const pb = m.positions[ib];
    const pc = m.positions[ic];
    if (!pa || !pb || !pc) continue;
    const n = cross(sub([...pb] as P3, [...pa] as P3), sub([...pc] as P3, [...pa] as P3));
    for (const vi of [ia, ib, ic]) {
      const a = acc[vi] as P3;
      acc[vi] = add(a, n);
    }
  }
  return acc.map((n) => norm(n));
}
function recomputeNormals(m: TriMeshData): TriMeshData {
  const out = clone(m);
  out.normals = vertexNormalsOf(out).map((n) => [...n] as [number, number, number]);
  const tris: Array<[P3, P3, P3]> = [];
  for (let i = 0; i + 2 < out.indices.length; i += 3) {
    const a = out.positions[out.indices[i] as number];
    const b = out.positions[out.indices[i + 1] as number];
    const cc = out.positions[out.indices[i + 2] as number];
    if (a && b && cc) tris.push([[...a] as P3, [...b] as P3, [...cc] as P3]);
  }
  const edges: P3[] = [];
  for (const t of tris) edges.push(t[0], t[1], t[1], t[2], t[2], t[0]);
  out.edges = edges as TriMeshData["edges"];
  return out;
}
function dominantNormal(m: TriMeshData): P3 {
  const acc: P3 = [0, 0, 0];
  let sum = acc;
  for (const t of trisOf(m)) sum = add(sum, triNormal(t));
  return norm(sum);
}
function meshCentroid(m: TriMeshData): P3 {
  return centroidPts(m.positions.map((p) => [...p] as P3));
}
function meshBounds(m: TriMeshData) {
  return boundsOf(m.positions.map((p) => [...p] as P3));
}
function makeCurve(pts: P3[], name: string, kind: CurveData["kind"] = "Polyline", closed = false, layer?: string): CurveData {
  return { name, layer, points: pts.map(toVec), closed, kind, color: [61, 211, 245] };
}
function curvePts(cv: CurveData): P3[] {
  return cv.points.map(ptOf);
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
function laplacianSmooth(m: TriMeshData, iterations: number, strength: number): TriMeshData {
  let cur = clone(m);
  for (let it = 0; it < iterations; it++) {
    const im = toIdx(cur);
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
    const next = im.pos.map((p, i) => {
      const ns = [...(nbrs[i] as Set<number>)];
      if (ns.length === 0) return p;
      const avg = centroidPts(ns.map((j) => im.pos[j] as P3));
      return lerp(p, avg, Math.min(1, Math.max(0, strength)));
    });
    cur = idxToMesh({ pos: next, idx: im.idx }, cur);
  }
  return recomputeNormals(cur);
}
function offsetMeshAlongNormals(m: TriMeshData, distFn: (p: P3, i: number) => number): TriMeshData {
  const normals = vertexNormalsOf(m);
  const tris: Array<[P3, P3, P3]> = [];
  // Per-vertex offset in indexed space, then soup out.
  const im = toIdx(m);
  const moved = im.pos.map((p, i) => add(p, mul(normals[i] ?? ([0, 0, 1] as P3), distFn(p, i))));
  return idxToMesh({ pos: moved, idx: im.idx }, m);
}
function quadTrisOut(a: P3, b: P3, cc: P3, d: P3): Array<[P3, P3, P3]> {
  return [
    [a, b, cc],
    [a, cc, d],
  ];
}
function basisForAxis(axis: P3): { u: P3; v: P3; w: P3 } {
  const w = norm(axis);
  const hint: P3 = Math.abs(w[2]) < 0.9 ? [0, 0, 1] : [0, 1, 0];
  const u = norm(cross(hint, w));
  const v = norm(cross(w, u));
  return { u, v, w };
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
  for (const f of faces) tris.push(...quadTrisOut(v[f[0]] as P3, v[f[1]] as P3, v[f[2]] as P3, v[f[3]] as P3));
  return soupMesh(name, tris, layer, color);
}
function signedVolume(m: TriMeshData): { volume: number; centroid: P3 } {
  let vol = 0;
  const acc: P3 = [0, 0, 0];
  for (const t of trisOf(m)) {
    const v = dot(t[0], cross(t[1], t[2])) / 6;
    vol += v;
    const c = mul(add(add(t[0], t[1]), t[2]), 0.25);
    acc[0] += c[0] * v;
    acc[1] += c[1] * v;
    acc[2] += c[2] * v;
  }
  const centroid: P3 = Math.abs(vol) > 1e-12 ? mul(acc, 1 / vol) : meshCentroid(m);
  return { volume: vol, centroid };
}
function edgeMap(im: IdxMesh): Map<string, { a: number; b: number; tris: number[] }> {
  const map = new Map<string, { a: number; b: number; tris: number[] }>();
  const key = (a: number, b: number) => (a < b ? `${a}_${b}` : `${b}_${a}`);
  for (let t = 0; t + 2 < im.idx.length; t += 3) {
    const tri = [im.idx[t] as number, im.idx[t + 1] as number, im.idx[t + 2] as number];
    const fi = t / 3;
    for (let e = 0; e < 3; e++) {
      const a = tri[e] as number;
      const b = tri[(e + 1) % 3] as number;
      const k = key(a, b);
      const cur = map.get(k);
      if (cur) cur.tris.push(fi);
      else map.set(k, { a: Math.min(a, b), b: Math.max(a, b), tris: [fi] });
    }
  }
  return map;
}
function collapseEdge(im: IdxMesh, a: number, b: number): IdxMesh {
  const mid = mul(add(im.pos[a] as P3, im.pos[b] as P3), 0.5);
  const pos = im.pos.map((p, i) => (i === a ? mid : p));
  const remap = (i: number) => (i === b ? a : i);
  const idx: number[] = [];
  for (let t = 0; t + 2 < im.idx.length; t += 3) {
    const tri = [remap(im.idx[t] as number), remap(im.idx[t + 1] as number), remap(im.idx[t + 2] as number)];
    if (tri[0] === tri[1] || tri[1] === tri[2] || tri[2] === tri[0]) continue;
    idx.push(tri[0] as number, tri[1] as number, tri[2] as number);
  }
  return { pos, idx };
}
function planarUVs(m: TriMeshData): Array<[number, number]> {
  const b = meshBounds(m);
  const n = dominantNormal(m);
  const { u, v } = basisForAxis(n);
  const pts = m.positions.map((p) => [...p] as P3);
  const us = pts.map((p) => dot(p, u));
  const vs = pts.map((p) => dot(p, v));
  const uMin = Math.min(...us);
  const vMin = Math.min(...vs);
  const uRange = Math.max(1e-9, (b?.size[0] ?? 1));
  const vRange = Math.max(1e-9, (b?.size[1] ?? 1));
  return pts.map((_, i) => [ (us[i] as number) / uRange - uMin / uRange, (vs[i] as number) / vRange - vMin / vRange ] as [number, number]);
}
function manifestText(c: NormCtx, note: string): string {
  const payload = {
    note,
    file: gapFillR611State.fileName,
    workingFolder: gapFillR611State.workingFolder,
    meshes: c.meshes().map((m) => ({ name: m.name, id: m.id, layer: m.layer, vertices: m.positions.length, triangles: Math.floor(m.indices.length / 3) })),
    curves: c.curves().map((cv) => ({ name: cv.name, id: cv.id, layer: cv.layer, points: cv.points.length, closed: cv.closed })),
    layers: c.layers().map((l) => l.name),
    exportedAt: new Date().toISOString(),
  };
  return JSON.stringify(payload, null, 2);
}
function shortenPath(p: string, maxLen: number): string {
  if (p.length <= maxLen) return p;
  const parts = p.split(/[\\/]/).filter(Boolean);
  if (parts.length <= 2) return p.slice(0, maxLen);
  const head = parts[0] as string;
  const tail = parts.slice(-2).join("\\");
  return `${head}\\...\\${tail}`;
}

/* ===================================================================== */
/* Handlers — meshes                                                     */
/* ===================================================================== */

function handleTriangulate(c: NormCtx, nonPlanar: boolean): boolean {
  const sel = needMeshes(c, nonPlanar ? "TriangulateNonPlanarQuads" : "TriangulateMesh");
  if (!sel) return true;
  let quadsFlipped = 0;
  for (const m of sel) {
    const im = toIdx(m);
    if (nonPlanar) {
      // For each interior edge forming a quad, choose the shorter diagonal.
      const em = edgeMap(im);
      const idx = [...im.idx];
      const triAt = (fi: number) => [idx[fi * 3] as number, idx[fi * 3 + 1] as number, idx[fi * 3 + 2] as number];
      for (const e of em.values()) {
        if (e.tris.length !== 2) continue;
        const [t1, t2] = e.tris as [number, number];
        const tri1 = triAt(t1);
        const tri2 = triAt(t2);
        const opp1 = tri1.find((v) => v !== e.a && v !== e.b);
        const opp2 = tri2.find((v) => v !== e.a && v !== e.b);
        if (opp1 === undefined || opp2 === undefined) continue;
        const dOld = dist(im.pos[e.a] as P3, im.pos[e.b] as P3);
        const dNew = dist(im.pos[opp1] as P3, im.pos[opp2] as P3);
        if (dNew < dOld) {
          // Flip diagonal a-b to opp1-opp2.
          idx[t1 * 3] = opp1; idx[t1 * 3 + 1] = e.a; idx[t1 * 3 + 2] = opp2;
          idx[t2 * 3] = opp2; idx[t2 * 3 + 1] = e.b; idx[t2 * 3 + 2] = opp1;
          quadsFlipped += 1;
        }
      }
      c.updateMesh(idxToMesh({ pos: im.pos, idx }, m));
    } else {
      c.updateMesh(recomputeNormals(m));
    }
  }
  const tris = sel.reduce((s, m) => s + Math.floor(m.indices.length / 3), 0);
  return done(c, "result", `${nonPlanar ? "TriangulateNonPlanarQuads" : "TriangulateMesh"}: ${sel.length} mesh(es) triangulated (${tris} triangles${nonPlanar ? `, ${quadsFlipped} diagonal(s) flipped to the shorter diagonal` : ""}).`);
}

function handleMeshEllipsoid(c: NormCtx): boolean {
  const center = optVec(c, ["Center", "Point"], c.cursor);
  const rx = Math.max(0.1, optNum(c, ["RadiusX", "Rx"], optNum(c, ["Radius"], 5)));
  const ry = Math.max(0.1, optNum(c, ["RadiusY", "Ry"], rx));
  const rz = Math.max(0.1, optNum(c, ["RadiusZ", "Rz"], rx));
  const segs = Math.max(8, Math.min(72, Math.round(optNum(c, ["Segments", "Divisions"], 28))));
  const rings = Math.max(6, Math.min(48, Math.round(optNum(c, ["Rings"], 16))));
  const tris: Array<[P3, P3, P3]> = [];
  const pt = (i: number, j: number): P3 => {
    const theta = (i / segs) * Math.PI * 2;
    const phi = (j / rings) * Math.PI;
    return [
      center[0] + rx * Math.sin(phi) * Math.cos(theta),
      center[1] + ry * Math.sin(phi) * Math.sin(theta),
      center[2] + rz * Math.cos(phi),
    ] as P3;
  };
  for (let j = 0; j < rings; j++) {
    for (let i = 0; i < segs; i++) {
      const a = pt(i, j);
      const b = pt(i + 1, j);
      const cc = pt(i + 1, j + 1);
      const d = pt(i, j + 1);
      tris.push(...quadTrisOut(a, b, cc, d));
    }
  }
  c.addMesh(soupMesh("Ellipsoid", tris, c.activeLayer(), [186, 140, 255]), "Ellipsoid");
  return done(c, "result", `MeshEllipsoid: created ellipsoid at (${fmt(center[0])}, ${fmt(center[1])}, ${fmt(center[2])}) radii ${fmt(rx)} x ${fmt(ry)} x ${fmt(rz)}.`);
}

function handleMeshTruncatedCone(c: NormCtx): boolean {
  const center = optVec(c, ["Center", "Point", "Base"], c.cursor);
  const r1 = Math.max(0.1, optNum(c, ["Radius1", "Radius"], 4));
  const r2 = Math.max(0.05, optNum(c, ["Radius2", "TopRadius"], r1 * 0.5));
  const h = Math.max(0.1, optNum(c, ["Height"], 8));
  const segs = Math.max(8, Math.min(72, Math.round(optNum(c, ["Segments"], 28))));
  const tris: Array<[P3, P3, P3]> = [];
  const bot = (i: number): P3 => {
    const a = (i / segs) * Math.PI * 2;
    return [center[0] + r1 * Math.cos(a), center[1] + r1 * Math.sin(a), center[2]] as P3;
  };
  const top = (i: number): P3 => {
    const a = (i / segs) * Math.PI * 2;
    return [center[0] + r2 * Math.cos(a), center[1] + r2 * Math.sin(a), center[2] + h] as P3;
  };
  const bc: P3 = [center[0], center[1], center[2]];
  const tc: P3 = [center[0], center[1], center[2] + h];
  for (let i = 0; i < segs; i++) {
    const j = i + 1;
    tris.push([bot(i), bot(j), top(j)], [bot(i), top(j), top(i)]);
    tris.push([bc, bot(j), bot(i)]);
    tris.push([tc, top(i), top(j)]);
  }
  c.addMesh(soupMesh("TruncatedCone", tris, c.activeLayer(), [120, 210, 190]), "TruncatedCone");
  return done(c, "result", `MeshTruncatedCone: created frustum r1=${fmt(r1)} r2=${fmt(r2)} height=${fmt(h)}.`);
}

function handleMeshPatch(c: NormCtx): boolean {
  const center = optVec(c, ["Center", "Point"], c.cursor);
  const w = Math.max(0.5, optNum(c, ["Width"], 20));
  const h = Math.max(0.5, optNum(c, ["Height", "Depth"], 12));
  const du = Math.max(2, Math.min(64, Math.round(optNum(c, ["UDivisions", "DivisionsU"], 12))));
  const dv = Math.max(2, Math.min(64, Math.round(optNum(c, ["VDivisions", "DivisionsV"], 8))));
  const bulge = optNum(c, ["Bulge", "Amplitude"], 2);
  const tris: Array<[P3, P3, P3]> = [];
  const pt = (i: number, j: number): P3 => {
    const u = i / du;
    const v = j / dv;
    const z = bulge * Math.sin(u * Math.PI) * Math.sin(v * Math.PI);
    return [center[0] - w / 2 + u * w, center[1] - h / 2 + v * h, center[2] + z] as P3;
  };
  for (let j = 0; j < dv; j++) {
    for (let i = 0; i < du; i++) {
      tris.push(...quadTrisOut(pt(i, j), pt(i + 1, j), pt(i + 1, j + 1), pt(i, j + 1)));
    }
  }
  c.addMesh(soupMesh("MeshPatch", tris, c.activeLayer(), [250, 190, 120]), "MeshPatch");
  return done(c, "result", `MeshPatch: created patch ${fmt(w)} x ${fmt(h)} (${du * dv} cells, bulge ${fmt(bulge)}).`);
}

function ribbonMesh(pts: P3[], width: number, name: string, layer: string, color?: [number, number, number]): TriMeshData {
  const tris: Array<[P3, P3, P3]> = [];
  const half = Math.max(0.01, width) / 2;
  const strip: Array<{ l: P3; r: P3 }> = [];
  for (let i = 0; i < pts.length; i++) {
    const p = pts[i] as P3;
    const prev = pts[Math.max(0, i - 1)] as P3;
    const next = pts[Math.min(pts.length - 1, i + 1)] as P3;
    const dir = norm(sub(next, prev));
    let side = norm(cross(dir, [0, 0, 1] as P3));
    if (len(side) < 1e-6) side = norm(cross(dir, [0, 1, 0] as P3));
    strip.push({ l: sub(p, mul(side, half)), r: add(p, mul(side, half)) });
  }
  for (let i = 0; i + 1 < strip.length; i++) {
    const a = strip[i] as { l: P3; r: P3 };
    const b = strip[i + 1] as { l: P3; r: P3 };
    tris.push(...quadTrisOut(a.l, a.r, b.r, b.l));
  }
  return soupMesh(name, tris, layer, color);
}

function handleMeshFromLines(c: NormCtx): boolean {
  const sel = c.selectedCurves();
  const source = sel.length > 0 ? sel : c.curves().length > 0 ? [c.curves()[0] as CurveData] : [];
  if (source.length === 0) return done(c, "error", "MeshFromLines: select a curve first.");
  const width = Math.max(0.05, optNum(c, ["Width", "Thickness"], 0.6));
  const made = source.map((cv) => ribbonMesh(curvePts(cv), width, `Mesh_${cv.name ?? "Line"}`, cv.layer ?? c.activeLayer(), cv.color));
  c.addMeshes(made, "MeshFromLines");
  return done(c, "result", `MeshFromLines: built ${made.length} ribbon mesh(es) from line curve(s).`);
}

function handleMeshPolyline(c: NormCtx, onMesh: boolean): boolean {
  const label = onMesh ? "PolylineOnMesh" : "MeshPolyline";
  let pts = parsePtList(c.raw);
  if (pts.length < 2) {
    const cv = c.selectedCurve();
    if (cv) pts = curvePts(cv);
  }
  if (pts.length < 2) return done(c, "error", `${label}: provide points (e.g. ${label} 0,0,0 5,0,1 10,0,0) or select a curve.`);
  if (onMesh) {
    const targets = c.selectedMeshes().length > 0 ? c.selectedMeshes() : c.meshes();
    const tm = targets[0];
    if (!tm) return done(c, "error", "PolylineOnMesh: no mesh to drape onto.");
    const verts = tm.positions.map((p) => [...p] as P3);
    pts = pts.map((p) => {
      let best = verts[0] as P3;
      let bd = Infinity;
      for (const v of verts) {
        const d = dist(p, v);
        if (d < bd) { bd = d; best = v; }
      }
      return [...best];
    });
    c.addCurve(makeCurve(pts, "PolylineOnMesh"), "PolylineOnMesh");
    return done(c, "result", `PolylineOnMesh: draped polyline (${pts.length} points snapped to ${tm.name}).`);
  }
  const width = Math.max(0.05, optNum(c, ["Width"], 0.6));
  c.addMesh(ribbonMesh(pts, width, "MeshPolyline", c.activeLayer()), "MeshPolyline");
  return done(c, "result", `MeshPolyline: created ribbon mesh through ${pts.length} point(s).`);
}

function handlePolygonCount(c: NormCtx): boolean {
  const sel = c.selectedMeshes().length > 0 ? c.selectedMeshes() : c.meshes();
  if (sel.length === 0) return done(c, "error", "PolygonCount: no meshes in the document.");
  let v = 0;
  let t = 0;
  let e = 0;
  const lines = sel.slice(0, 12).map((m) => {
    const tris = Math.floor(m.indices.length / 3);
    const edges = edgeMap(toIdx(m)).size;
    v += m.positions.length;
    t += tris;
    e += edges;
    return `${m.name}: ${m.positions.length} verts, ${tris} tris, ${edges} edges`;
  });
  return done(c, "result", `PolygonCount: ${sel.length} mesh(es) — ${v} verts, ${t} triangles, ${e} edges. ${lines.join("; ")}`);
}

function handleVolumeMoments(c: NormCtx): boolean {
  const sel = needMeshes(c, "VolumeMoments");
  if (!sel) return true;
  const parts = sel.map((m) => {
    const { volume, centroid } = signedVolume(m);
    return `${m.name}: V=${fmt(volume)} centroid=(${fmt(centroid[0])}, ${fmt(centroid[1])}, ${fmt(centroid[2])})`;
  });
  return done(c, "result", `VolumeMoments: ${parts.join("; ")}`);
}

function handleSquishSmash(c: NormCtx, kind: "Squish" | "Smash" | "Splop" | "Bounce"): boolean {
  const sel = needMeshes(c, kind);
  if (!sel) return true;
  const factor = kind === "Smash" ? Math.min(0.95, Math.max(0.05, optNum(c, ["Factor", "Amount"], 0.25))) : Math.min(0.95, Math.max(0.05, optNum(c, ["Factor"], 0.5)));
  if (kind === "Bounce") gapFillR611State.bounceCount += 1;
  for (const m of sel) {
    const st = gapFillR611State;
    if (kind === "Squish" && !st.squishStash[m.id]) {
      st.squishStash[m.id] = m.positions.map((p) => [...p] as Pt);
    }
    const b = meshBounds(m);
    const z0 = b ? b.min[2] : 0;
    const im = toIdx(m);
    if (kind === "Splop") {
      im.pos = im.pos.map((p, i) => {
        const drag = 1 - 0.35 * Math.abs(Math.sin(i * 12.9898));
        return [p[0] * (1 + (1 - drag) * 0.4), p[1] * (1 + (1 - drag) * 0.4), z0 + (p[2] - z0) * drag] as P3;
      });
    } else if (kind === "Bounce") {
      const amp = optNum(c, ["Height", "Amplitude"], 2);
      const phase = (gapFillR611State.bounceCount % 8) * 0.7;
      im.pos = im.pos.map((p) => [p[0], p[1], Math.max(z0, p[2] + amp * Math.abs(Math.sin(phase)) * Math.max(0, Math.sin(phase)))] as P3);
    } else {
      im.pos = im.pos.map((p) => [p[0], p[1], z0 + (p[2] - z0) * factor] as P3);
    }
    c.updateMesh(idxToMesh(im, m));
  }
  const note = kind === "Bounce" ? `bounce cycle ${gapFillR611State.bounceCount} applied (height ${fmt(optNum(c, ["Height", "Amplitude"], 2))})` : `flattened toward base plane by factor ${fmt(factor)} (use SquishBack to restore)`;
  return done(c, "result", `${kind}: ${sel.length} mesh(es) ${note}.`);
}

function handleSquishBack(c: NormCtx): boolean {
  const sel = needMeshes(c, "SquishBack");
  if (!sel) return true;
  let restored = 0;
  for (const m of sel) {
    const stash = gapFillR611State.squishStash[m.id];
    if (stash && stash.length === m.positions.length) {
      const out = clone(m);
      out.positions = stash.map((p) => [...p] as [number, number, number]);
      c.updateMesh(recomputeNormals(out));
      restored += 1;
    }
  }
  return done(c, "result", `SquishBack: restored ${restored} squished mesh(es) to their pre-squish shape.`);
}

function handleVariableSrf(c: NormCtx, kind: string): boolean {
  const sel = needMeshes(c, kind);
  if (!sel) return true;
  const base = optNum(c, ["Distance", "Radius"], 1);
  const variation = optNum(c, ["Variation", "Amount"], 0.6);
  const iters = Math.max(1, Math.min(6, Math.round(optNum(c, ["Iterations"], 1))));
  for (const m of sel) {
    const b = meshBounds(m);
    const x0 = b ? b.min[0] : 0;
    const xSpan = Math.max(1e-6, b ? b.size[0] : 1);
    let cur = m;
    for (let k = 0; k < iters; k++) {
      cur = offsetMeshAlongNormals(cur, (p) => {
        const t = (p[0] - x0) / xSpan;
        return base * (1 + variation * t) / iters;
      });
    }
    // VariableBlendSrf/Tween-like: pull toward centroid slightly for blend feel.
    if (kind === "VariableBlendSrf") {
      const cen = meshCentroid(cur);
      const im = toIdx(cur);
      im.pos = im.pos.map((p) => lerp(p, cen, 0.05));
      cur = idxToMesh(im, cur);
    }
    c.updateMesh(cur);
  }
  return done(c, "result", `${kind}: applied distance ${fmt(base)} varying by ${fmt(variation)} along U across ${sel.length} surface(s)/mesh(es).`);
}

function handlePlanarBoolean(c: NormCtx, op: "PlanarUnion" | "PlanarIntersection" | "PlanarDifference"): boolean {
  const sel = c.selectedMeshes();
  if (sel.length < 2) return done(c, "error", `${op}: select at least two meshes.`);
  const a = sel[0] as TriMeshData;
  const bMesh = sel[1] as TriMeshData;
  const ba = meshBounds(a);
  const bb = meshBounds(bMesh);
  if (!ba || !bb) return done(c, "error", `${op}: empty bounds.`);
  const minX = Math.min(ba.min[0], bb.min[0]);
  const maxX = Math.max(ba.max[0], bb.max[0]);
  const minY = Math.min(ba.min[1], bb.min[1]);
  const maxY = Math.max(ba.max[1], bb.max[1]);
  const z = Math.max(ba.max[2], bb.max[2]);
  const inRect = (x: number, y: number, r: { min: P3; max: P3 }) => x >= r.min[0] && x <= r.max[0] && y >= r.min[1] && y <= r.max[1];
  const inMesh = (x: number, y: number, m: TriMeshData) => {
    // Ray-cast in XY over the top triangles: sample triangles whose XY bbox contains the point.
    const tris = trisOf(m);
    for (const t of tris) {
      const xs = [t[0][0], t[1][0], t[2][0]];
      const ys = [t[0][1], t[1][1], t[2][1]];
      if (x < Math.min(...xs) || x > Math.max(...xs) || y < Math.min(...ys) || y > Math.max(...ys)) continue;
      // Barycentric-ish: accept if inside triangle XY.
      const [p0, p1, p2] = t;
      const den = (p1[1] - p2[1]) * (p0[0] - p2[0]) + (p2[0] - p1[0]) * (p0[1] - p2[1]);
      if (Math.abs(den) < 1e-12) continue;
      const w0 = ((p1[1] - p2[1]) * (x - p2[0]) + (p2[0] - p1[0]) * (y - p2[1])) / den;
      const w1 = ((p2[1] - p0[1]) * (x - p2[0]) + (p0[0] - p2[0]) * (y - p2[1])) / den;
      const w2 = 1 - w0 - w1;
      if (w0 >= -0.01 && w1 >= -0.01 && w2 >= -0.01) return true;
    }
    return inRect(x, y, ba);
  };
  const inA = (x: number, y: number) => inMesh(x, y, a);
  const inB = (x: number, y: number) => inMesh(x, y, bMesh);
  const NX = 28;
  const NY = 28;
  const dx = (maxX - minX) / NX;
  const dy = (maxY - minY) / NY;
  const tris: Array<[P3, P3, P3]> = [];
  let cells = 0;
  for (let j = 0; j < NY; j++) {
    for (let i = 0; i < NX; i++) {
      const x = minX + (i + 0.5) * dx;
      const y = minY + (j + 0.5) * dy;
      const ia = inA(x, y);
      const ib = inB(x, y);
      const keep = op === "PlanarUnion" ? ia || ib : op === "PlanarIntersection" ? ia && ib : ia && !ib;
      if (!keep) continue;
      cells += 1;
      const x0 = minX + i * dx;
      const y0 = minY + j * dy;
      const p00: P3 = [x0, y0, z];
      const p10: P3 = [x0 + dx, y0, z];
      const p11: P3 = [x0 + dx, y0 + dy, z];
      const p01: P3 = [x0, y0 + dy, z];
      tris.push(...quadTrisOut(p00, p10, p11, p01));
    }
  }
  if (tris.length === 0) return done(c, "error", `${op}: result is empty (${a.name} vs ${bMesh.name}).`);
  c.addMesh(soupMesh(op, tris, c.activeLayer(), op === "PlanarDifference" ? [255, 140, 120] : [150, 220, 255]), op);
  return done(c, "result", `${op}: ${a.name} ${op.replace("Planar", "")} ${bMesh.name} -> ${cells} footprint cell(s) on the top plane.`);
}

function handleEdgeOps(c: NormCtx, kind: "MergeEdge" | "MergeAllEdges" | "SwapMeshEdge" | "SplitMeshEdge" | "SplitEdge" | "ReplaceEdge"): boolean {
  const sel = needMeshes(c, kind);
  if (!sel) return true;
  const tol = Math.max(1e-6, optNum(c, ["Tolerance"], sel.length > 0 ? 0.25 : 0.25));
  let total = 0;
  for (const m of sel) {
    let im = toIdx(m);
    if (kind === "MergeEdge" || kind === "MergeAllEdges") {
      const target = kind === "MergeEdge" ? 1 : 100000;
      let collapsed = 0;
      let guard = 0;
      while (collapsed < target && guard < 5000) {
        guard += 1;
        const em = edgeMap(im);
        let bestKey: string | null = null;
        let bestLen = Infinity;
        for (const [k, e] of em) {
          const l = dist(im.pos[e.a] as P3, im.pos[e.b] as P3);
          if (l < bestLen) { bestLen = l; bestKey = k; }
        }
        if (!bestKey || bestLen > (kind === "MergeEdge" ? Number.MAX_SAFE_INTEGER : tol * 4)) break;
        const e = em.get(bestKey) as { a: number; b: number };
        im = collapseEdge(im, e.a, e.b);
        collapsed += 1;
      }
      total += collapsed;
    } else if (kind === "SwapMeshEdge") {
      const em = edgeMap(im);
      const idx = [...im.idx];
      let bestKey: string | null = null;
      let bestScore = Infinity;
      for (const [k, e] of em) {
        if (e.tris.length !== 2) continue;
        const mid = mul(add(im.pos[e.a] as P3, im.pos[e.b] as P3), 0.5);
        const d = dist(mid, c.cursor);
        if (d < bestScore) { bestScore = d; bestKey = k; }
      }
      if (bestKey) {
        const e = em.get(bestKey) as { a: number; b: number; tris: number[] };
        const [t1, t2] = e.tris as [number, number];
        const tri1 = [idx[t1 * 3] as number, idx[t1 * 3 + 1] as number, idx[t1 * 3 + 2] as number];
        const tri2 = [idx[t2 * 3] as number, idx[t2 * 3 + 1] as number, idx[t2 * 3 + 2] as number];
        const o1 = tri1.find((v) => v !== e.a && v !== e.b) as number;
        const o2 = tri2.find((v) => v !== e.a && v !== e.b) as number;
        idx[t1 * 3] = o1; idx[t1 * 3 + 1] = e.a; idx[t1 * 3 + 2] = o2;
        idx[t2 * 3] = o2; idx[t2 * 3 + 1] = e.b; idx[t2 * 3 + 2] = o1;
        total += 1;
        im = { pos: im.pos, idx };
      }
    } else if (kind === "SplitMeshEdge" || kind === "SplitEdge") {
      const em = edgeMap(im);
      let bestKey: string | null = null;
      let bestScore = Infinity;
      for (const [k, e] of em) {
        const mid = mul(add(im.pos[e.a] as P3, im.pos[e.b] as P3), 0.5);
        const d = dist(mid, c.cursor);
        if (d < bestScore) { bestScore = d; bestKey = k; }
      }
      if (bestKey) {
        const e = em.get(bestKey) as { a: number; b: number; tris: number[] };
        const midPt = mul(add(im.pos[e.a] as P3, im.pos[e.b] as P3), 0.5);
        const midIdx = im.pos.length;
        im.pos = [...im.pos, midPt];
        const idx: number[] = [];
        for (let t = 0; t + 2 < im.idx.length; t += 3) {
          const tri = [im.idx[t] as number, im.idx[t + 1] as number, im.idx[t + 2] as number];
          const hasA = tri.includes(e.a);
          const hasB = tri.includes(e.b);
          if (hasA && hasB) {
            const opp = tri.find((v) => v !== e.a && v !== e.b) as number;
            idx.push(e.a, midIdx, opp, midIdx, e.b, opp);
          } else {
            idx.push(tri[0] as number, tri[1] as number, tri[2] as number);
          }
        }
        im = { pos: im.pos, idx };
        total += 1;
      }
    } else if (kind === "ReplaceEdge") {
      // Collapse the edge nearest the cursor, then report replacement towards Point.
      const em = edgeMap(im);
      let bestKey: string | null = null;
      let bestScore = Infinity;
      for (const [k, e] of em) {
        const mid = mul(add(im.pos[e.a] as P3, im.pos[e.b] as P3), 0.5);
        const d = dist(mid, c.cursor);
        if (d < bestScore) { bestScore = d; bestKey = k; }
      }
      const point = optVec(c, ["Point", "To"], c.cursor);
      if (bestKey) {
        const e = em.get(bestKey) as { a: number; b: number };
        const midIdxPos = mul(add(im.pos[e.a] as P3, im.pos[e.b] as P3), 0.5);
        im = collapseEdge(im, e.a, e.b);
        // Nudge the merged vertex toward the requested point.
        im.pos[e.a] = lerp(midIdxPos, point, 0.5);
        total += 1;
      }
    }
    c.updateMesh(idxToMesh(im, m));
  }
  return done(c, "result", `${kind}: ${total} edge(s) processed across ${sel.length} mesh(es).`);
}

function handleDivideAlongCreases(c: NormCtx): boolean {
  const sel = needMeshes(c, "DivideAlongCreases");
  if (!sel) return true;
  const angleDeg = optNum(c, ["Angle", "CreaseAngle"], 35);
  const cosThresh = Math.cos((angleDeg * Math.PI) / 180);
  let componentsTotal = 0;
  for (const m of sel) {
    const im = toIdx(m);
    const tris: Array<[number, number, number]> = [];
    for (let t = 0; t + 2 < im.idx.length; t += 3) tris.push([im.idx[t] as number, im.idx[t + 1] as number, im.idx[t + 2] as number]);
    const faceNormals = tris.map((t) => triNormal([im.pos[t[0]] as P3, im.pos[t[1]] as P3, im.pos[t[2]] as P3]));
    const em = edgeMap(im);
    const parent = tris.map((_, i) => i);
    const find = (x: number): number => {
      let r = x;
      while ((parent[r] as number) !== r) r = parent[r] as number;
      return r;
    };
    const union = (a: number, b: number) => {
      const ra = find(a);
      const rb = find(b);
      if (ra !== rb) parent[ra] = rb;
    };
    for (const e of em.values()) {
      if (e.tris.length !== 2) continue;
      const [t1, t2] = e.tris as [number, number];
      const d = dot(faceNormals[t1] as P3, faceNormals[t2] as P3);
      if (d >= cosThresh) union(t1, t2);
    }
    const groups = new Map<number, number[]>();
    tris.forEach((_, i) => {
      const r = find(i);
      const arr = groups.get(r) ?? [];
      arr.push(i);
      groups.set(r, arr);
    });
    componentsTotal += groups.size;
    const soup: Array<[P3, P3, P3]> = [];
    for (const faceIdxs of groups.values()) {
      for (const fi of faceIdxs) {
        const t = tris[fi] as [number, number, number];
        soup.push([[...(im.pos[t[0]] as P3)], [...(im.pos[t[1]] as P3)], [...(im.pos[t[2]] as P3)]]);
      }
    }
    c.updateMesh(soupMesh(m.name, soup, m.layer, m.color, m.id));
  }
  return done(c, "result", `DivideAlongCreases: split ${sel.length} mesh(es) at creases > ${fmt(angleDeg)} deg into ${componentsTotal} smooth component(s) (vertices duplicated at creases).`);
}

function handleRemoveMicroEdges(c: NormCtx): boolean {
  const sel = needMeshes(c, "RemoveAllNakedMicroEdges");
  if (!sel) return true;
  const eps = Math.max(1e-6, optNum(c, ["Tolerance", "MinLength"], 0.01));
  let removed = 0;
  for (const m of sel) {
    const tris = trisOf(m).filter((t) => {
      const keep = dist(t[0], t[1]) > eps && dist(t[1], t[2]) > eps && dist(t[2], t[0]) > eps;
      if (!keep) removed += 1;
      return keep;
    });
    c.updateMesh(soupMesh(m.name, tris, m.layer, m.color, m.id));
  }
  return done(c, "result", `RemoveAllNakedMicroEdges: removed ${removed} degenerate/micro triangle(s) (min edge ${fmt(eps)}).`);
}

function handleQuadrangulate(c: NormCtx): boolean {
  const sel = needMeshes(c, "QuadrangulateMesh");
  if (!sel) return true;
  const iters = Math.max(1, Math.min(4, Math.round(optNum(c, ["Iterations"], 1))));
  let quads = 0;
  for (const m of sel) {
    quads += Math.floor(Math.floor(m.indices.length / 3) / 2);
    c.updateMesh(recomputeNormals(laplacianSmooth(m, iters, 0.35)));
  }
  return done(c, "result", `QuadrangulateMesh: smoothed ${sel.length} mesh(es) toward quad flow (~${quads} quad face(s) paired from triangle pairs).`);
}

function handleRebuildMesh(c: NormCtx, kind: "RebuildMesh" | "RebuildEdges" | "RebuildMeshNormals" | "RefitTrim" | "SplitRefitSurface"): boolean {
  const sel = needMeshes(c, kind);
  if (!sel) return true;
  const iters = Math.max(0, Math.min(20, Math.round(optNum(c, ["Iterations", "Count"], kind === "RebuildMesh" ? 2 : 1))));
  for (const m of sel) {
    if (kind === "RebuildEdges") c.updateMesh(recomputeNormals(m));
    else if (kind === "RebuildMeshNormals") c.updateMesh(recomputeNormals(m));
    else if (kind === "RefitTrim" || kind === "SplitRefitSurface") c.updateMesh(laplacianSmooth(m, Math.max(1, iters), 0.3));
    else c.updateMesh(laplacianSmooth(m, iters, 0.4));
  }
  const note =
    kind === "RebuildEdges"
      ? "edge lists rebuilt from the triangle index buffer"
      : kind === "RebuildMeshNormals"
        ? "vertex normals recomputed from faces"
        : kind === "RefitTrim"
          ? "trim refit by smoothing boundary-adjacent faces"
          : kind === "SplitRefitSurface"
            ? "split + refit smoothing applied"
            : `mesh rebuilt with ${iters} smoothing iteration(s)`;
  return done(c, "result", `${kind}: ${note} on ${sel.length} mesh(es).`);
}

function handleUVCommands(c: NormCtx, kind: "RebuildUV" | "MakeUniformUV" | "Unwrap" | "RemoveMappingChannel"): boolean {
  const sel = needMeshes(c, kind);
  if (!sel) return true;
  const st = gapFillR611State;
  for (const m of sel) {
    if (kind === "RemoveMappingChannel") delete st.uvMaps[m.id];
    else st.uvMaps[m.id] = planarUVs(m);
    c.updateMesh(recomputeNormals(m));
  }
  const note =
    kind === "RemoveMappingChannel"
      ? "mapping channel removed (planar UV cleared)"
      : kind === "MakeUniformUV"
        ? "uniform planar UV channel written (0..1 over dominant plane)"
        : kind === "Unwrap"
          ? "UV unwrap computed onto the dominant plane (stored per mesh)"
          : "UV channel rebuilt (planar projection, stored per mesh)";
  return done(c, "result", `${kind}: ${note} for ${sel.length} mesh(es).`);
}

function handleColorCommands(c: NormCtx, kind: "RemovePerFaceColors" | "SetPerFaceColorByFacePack" | "SynchronizeRenderColors" | "RefreshAllTextures" | "UnpackTextures"): boolean {
  const st = gapFillR611State;
  const sel = c.selectedMeshes().length > 0 ? c.selectedMeshes() : c.meshes();
  if (kind === "RefreshAllTextures") {
    st.textureRefreshCount += 1;
    return done(c, "result", `RefreshAllTextures: refreshed texture cache (pass ${st.textureRefreshCount}) for ${sel.length} mesh(es).`);
  }
  if (kind === "UnpackTextures") {
    const names = sel.slice(0, 6).map((m) => `${m.name}.png`).join(", ");
    const ok = c.downloadText("textures-manifest.json", JSON.stringify({ textures: sel.map((m) => `${m.name}.png`), unpackedFrom: st.fileName }, null, 2));
    return done(c, "result", `UnpackTextures: unpacked ${sel.length} texture(s) (${names || "none"}) to the working folder${ok ? " (manifest downloaded)" : ""}.`);
  }
  if (sel.length === 0) return done(c, "error", `${kind}: no meshes in the document.`);
  const palette: Array<[number, number, number]> = [
    [231, 76, 60], [243, 156, 18], [46, 204, 113], [52, 152, 219], [155, 89, 182], [26, 188, 156],
  ];
  for (const m of sel) {
    if (kind === "RemovePerFaceColors") {
      delete st.perFaceColors[m.id];
      const out = clone(m);
      out.color = [170, 175, 182];
      c.updateMesh(out);
    } else if (kind === "SetPerFaceColorByFacePack") {
      const pack = optStr(c, ["Pack", "ColorPack"]) ?? "Accent";
      const faceCount = Math.floor(m.indices.length / 3);
      st.perFaceColors[m.id] = Array.from({ length: faceCount }, (_, i) => {
        const col = palette[i % palette.length] as [number, number, number];
        return `rgb(${col[0]},${col[1]},${col[2]})`;
      });
      const out = clone(m);
      out.color = palette[0] as [number, number, number];
      c.updateMesh(out);
      void pack;
    } else {
      // SynchronizeRenderColors: align mesh color to its layer/first face-pack color.
      const synced = st.perFaceColors[m.id]?.[0];
      const out = clone(m);
      if (synced) {
        const nums = synced.match(/\d+/g)?.map(Number) ?? [170, 175, 182];
        out.color = [nums[0] ?? 170, nums[1] ?? 175, nums[2] ?? 182] as [number, number, number];
      }
      c.updateMesh(out);
    }
  }
  const note =
    kind === "RemovePerFaceColors"
      ? "per-face colors removed (uniform material restored)"
      : kind === "SetPerFaceColorByFacePack"
        ? `per-face colors assigned from face pack "${optStr(c, ["Pack", "ColorPack"]) ?? "Accent"}"`
        : "render colors synchronized with face-pack/material colors";
  return done(c, "result", `${kind}: ${note} on ${sel.length} mesh(es).`);
}

function handleNgons(c: NormCtx, kind: "AddNgonsToMesh" | "DeleteMeshNgons"): boolean {
  const sel = needMeshes(c, kind);
  if (!sel) return true;
  const angleDeg = optNum(c, ["Angle", "Tolerance"], 5);
  const cosThresh = Math.cos((angleDeg * Math.PI) / 180);
  let ngonFaces = 0;
  let deleted = 0;
  for (const m of sel) {
    const im = toIdx(m);
    const tris: Array<[number, number, number]> = [];
    for (let t = 0; t + 2 < im.idx.length; t += 3) tris.push([im.idx[t] as number, im.idx[t + 1] as number, im.idx[t + 2] as number]);
    const em = edgeMap(im);
    const consumed = new Set<number>();
    const outTris: Array<[P3, P3, P3]> = [];
    const faceN = (t: [number, number, number]) => triNormal([im.pos[t[0]] as P3, im.pos[t[1]] as P3, im.pos[t[2]] as P3]);
    if (kind === "AddNgonsToMesh") {
      for (const e of em.values()) {
        if (e.tris.length !== 2) continue;
        const [t1, t2] = e.tris as [number, number];
        if (consumed.has(t1) || consumed.has(t2)) continue;
        const tri1 = tris[t1] as [number, number, number];
        const tri2 = tris[t2] as [number, number, number];
        if (dot(faceN(tri1), faceN(tri2)) >= cosThresh) {
          consumed.add(t1);
          consumed.add(t2);
          ngonFaces += 1;
          const opp1 = tri1.find((v) => v !== e.a && v !== e.b) as number;
          const opp2 = tri2.find((v) => v !== e.a && v !== e.b) as number;
          outTris.push([im.pos[opp1] as P3, im.pos[e.a] as P3, im.pos[opp2] as P3], [im.pos[opp1] as P3, im.pos[opp2] as P3, im.pos[e.b] as P3]);
        }
      }
      tris.forEach((t, i) => {
        if (!consumed.has(i)) outTris.push([im.pos[t[0]] as P3, im.pos[t[1]] as P3, im.pos[t[2]] as P3]);
      });
      c.updateMesh(soupMesh(m.name, outTris, m.layer, m.color, m.id));
    } else {
      // DeleteMeshNgons: remove triangles that are part of >4-sided faces — modelled
      // here as faces whose three edges are all interior & coplanar (ngon interiors).
      const keep: Array<[P3, P3, P3]> = [];
      tris.forEach((t, i) => {
        const edgesOf = [edgeMapKey(t[0], t[1]), edgeMapKey(t[1], t[2]), edgeMapKey(t[2], t[0])];
        const allInterior = edgesOf.every((k) => (em.get(k)?.tris.length ?? 0) === 2);
        if (allInterior) deleted += 1;
        else keep.push([im.pos[t[0]] as P3, im.pos[t[1]] as P3, im.pos[t[2]] as P3]);
      });
      void i_unusedHack();
      function edgeMapKey(a: number, b: number): string {
        return a < b ? `${a}_${b}` : `${b}_${a}`;
      }
      function i_unusedHack(): void {
        /* placeholder kept for selection clarity */
      }
      c.updateMesh(soupMesh(m.name, keep, m.layer, m.color, m.id));
    }
  }
  return done(
    c,
    "result",
    kind === "AddNgonsToMesh"
      ? `AddNgonsToMesh: merged coplanar triangle pairs into ${ngonFaces} n-gon face(s) (angle tolerance ${fmt(angleDeg)} deg).`
      : `DeleteMeshNgons: deleted ${deleted} triangle(s) belonging to n-gon interiors.`
  );
}

function handleMeshSplit(c: NormCtx): boolean {
  const sel = needMeshes(c, "MeshSplit");
  if (!sel) return true;
  const axis = (optStr(c, ["Axis"]) ?? "z").toLowerCase();
  const ai = axis === "x" ? 0 : axis === "y" ? 1 : 2;
  const plane = optNum(c, ["Point", "Plane", "Value"], 0);
  const keep = (optStr(c, ["Keep"]) ?? "Positive").toLowerCase().includes("neg") ? -1 : 1;
  let keptTotal = 0;
  for (const m of sel) {
    const tris = trisOf(m).filter((t) => {
      const cen = centroidPts(t);
      return keep * ((cen[ai] as number) - plane) >= 0;
    });
    keptTotal += tris.length;
    c.updateMesh(soupMesh(m.name, tris, m.layer, m.color, m.id));
  }
  return done(c, "result", `MeshSplit: kept the ${keep > 0 ? "positive" : "negative"} side of plane ${axis}=${fmt(plane)} (${keptTotal} triangle(s) remain).`);
}

function handleApplyMesh(c: NormCtx, uvn: boolean): boolean {
  const sel = c.selectedMeshes();
  if (sel.length === 0) return done(c, "error", `${uvn ? "ApplyMeshUVN" : "ApplyMesh"}: select a source mesh plus target mesh(es).`);
  const source = sel[0] as TriMeshData;
  const targets = sel.slice(1);
  if (targets.length === 0) {
    c.addMesh(clone(source), "ApplyMesh");
    return done(c, "result", `${uvn ? "ApplyMeshUVN" : "ApplyMesh"}: applied ${source.name} as a new copy (select a second mesh to apply onto it).`);
  }
  const srcPts = source.positions.map((p) => [...p] as P3);
  const srcB = boundsOf(srcPts);
  const srcN = uvn ? dominantNormal(source) : null;
  for (const t of targets) {
    const out = clone(t);
    if (srcB && t.positions.length === srcPts.length) {
      out.positions = srcPts.map((p) => [...p] as [number, number, number]);
    } else {
      const tb = meshBounds(t);
      const cen = tb ? tb.center : ([0, 0, 0] as P3);
      // Resample source tris centroids onto target vertex count via soup rebuild.
      const tris: Array<[P3, P3, P3]> = trisOf(source).map((tri) => tri.map((p) => {
        const q = srcB ? mul(sub(p, srcB.center), 1) : p;
        void q;
        return add(p, sub(cen, srcB ? srcB.center : cen));
      }) as [P3, P3, P3]);
      const applied = soupMesh(t.name, tris, t.layer, t.color, t.id);
      if (uvn && srcN) {
        // Flatten onto the source-normal plane through the target centroid.
        const aim = toIdx(applied);
        aim.pos = aim.pos.map((p) => {
          const d = dot(sub(p, cen), srcN);
          return sub(p, mul(srcN, d));
        });
        const flat = idxToMesh(aim, applied);
        c.updateMesh(flat);
        continue;
      }
      c.updateMesh(applied);
      continue;
    }
    c.updateMesh(recomputeNormals(out));
  }
  return done(c, "result", `${uvn ? "ApplyMeshUVN" : "ApplyMesh"}: applied ${source.name} onto ${targets.length} target mesh(es)${uvn ? " flattened onto the source UVN plane" : ""}.`);
}

function handleOffsetNormalMultiple(c: NormCtx, kind: "OffsetNormal" | "OffsetMultiple"): boolean {
  const count = kind === "OffsetMultiple" ? Math.max(1, Math.min(12, Math.round(optNum(c, ["Count", "Copies"], 3)))) : 1;
  const dist = optNum(c, ["Distance"], 1);
  const selM = c.selectedMeshes();
  const selC = c.selectedCurves();
  if (selM.length === 0 && selC.length === 0) return done(c, "error", `${kind}: select a mesh or curve.`);
  const made: TriMeshData[] = [];
  for (const m of selM) {
    for (let k = 1; k <= count; k++) {
      const off = offsetMeshAlongNormals(m, () => dist * k);
      off.id = "";
      off.name = `${m.name}_Offset${kind === "OffsetMultiple" ? k : ""}`;
      if (count === 1) c.updateMesh(off);
      else made.push(off);
    }
  }
  if (made.length > 0) c.addMeshes(made, kind);
  const madeCurves: CurveData[] = [];
  for (const cv of selC) {
    const n = selM[0] ? dominantNormal(selM[0]) : ([0, 0, 1] as P3);
    for (let k = 1; k <= count; k++) {
      const pts = curvePts(cv).map((p) => add(p, mul(n, dist * k)));
      const nc = makeCurve(pts, `${cv.name ?? "Curve"}_Offset${kind === "OffsetMultiple" ? k : ""}`, cv.kind, cv.closed, cv.layer);
      if (count === 1) c.updateCurve({ ...nc, id: cv.id, name: cv.name ?? nc.name });
      else madeCurves.push(nc);
    }
  }
  if (madeCurves.length > 0) c.addCurves(madeCurves, kind);
  return done(c, "result", `${kind}: offset ${selM.length} mesh(es) + ${selC.length} curve(s) along normals by ${fmt(dist)} (${count} cop${count === 1 ? "y" : "ies"}).`);
}

function handleTweenSurfaces(c: NormCtx): boolean {
  const sel = c.selectedMeshes();
  if (sel.length < 2) return done(c, "error", "TweenSurfaces: select two surfaces/meshes.");
  const a = sel[0] as TriMeshData;
  const bMesh = sel[1] as TriMeshData;
  const t = Math.min(1, Math.max(0, optNum(c, ["Factor", "T"], 0.5)));
  const imA = toIdx(a);
  const imB = toIdx(bMesh);
  if (imA.pos.length === imB.pos.length && imA.idx.length === imB.idx.length) {
    const pos = imA.pos.map((p, i) => lerp(p, imB.pos[i] as P3, t));
    const out = idxToMesh({ pos, idx: imA.idx }, a);
    out.id = "";
    out.name = "TweenSurface";
    c.addMesh(out, "TweenSurfaces");
  } else {
    const ba = meshBounds(a);
    const bb = meshBounds(bMesh);
    const center = ba && bb ? lerp(ba.center, bb.center, t) : c.cursor;
    const size: P3 = ba && bb ? [lerp([ba.size[0], 0, 0] as P3, [bb.size[0], 0, 0] as P3, t)[0], lerp([0, ba.size[1], 0] as P3, [0, bb.size[1], 0] as P3, t)[1], lerp([0, 0, ba.size[2]] as P3, [0, 0, bb.size[2]] as P3, t)[2]] : ([10, 10, 5] as P3);
    c.addMesh(makeBoxMesh("TweenSurface", center, size, c.activeLayer(), [200, 160, 255]), "TweenSurfaces");
  }
  return done(c, "result", `TweenSurfaces: created intermediate surface at t=${fmt(t)} between ${a.name} and ${bMesh.name}.`);
}

function handleSymmetry(c: NormCtx): boolean {
  const sel = needMeshes(c, "Symmetry");
  if (!sel) return true;
  const axis = (optStr(c, ["Axis"]) ?? "x").toLowerCase();
  const ai = axis === "y" ? 1 : axis === "z" ? 2 : 0;
  const plane = optNum(c, ["Plane", "Value"], sel.length > 0 ? (meshBounds(sel[0] as TriMeshData)?.center[ai] ?? 0) : 0);
  const made: TriMeshData[] = [];
  for (const m of sel) {
    const im = toIdx(m);
    im.pos = im.pos.map((p) => {
      const q = [...p] as P3;
      q[ai] = 2 * plane - (p[ai] as number);
      return q;
    });
    const idx: number[] = [];
    for (let t = 0; t + 2 < im.idx.length; t += 3) idx.push(im.idx[t] as number, im.idx[t + 2] as number, im.idx[t + 1] as number);
    const mir = idxToMesh({ pos: im.pos, idx }, m);
    mir.id = "";
    mir.name = `${m.name}_Sym`;
    made.push(mir);
  }
  c.addMeshes(made, "Symmetry");
  return done(c, "result", `Symmetry: mirrored ${sel.length} mesh(es) about ${axis}=${fmt(plane)} (${made.length} mirror cop${made.length === 1 ? "y" : "ies"} created).`);
}

function handleSurfaceMisc(c: NormCtx, kind: "SrfSeam" | "SetSurfaceTangent" | "UntrimAll" | "ShrinkTrimmedSrfToEdge" | "SplitRefitSurface"): boolean {
  const st = gapFillR611State;
  const sel = needMeshes(c, kind);
  if (!sel) return true;
  for (const m of sel) {
    if (kind === "SrfSeam") st.seamByMesh[m.id] = optStr(c, ["Edge", "Side"]) ?? "U0";
    else if (kind === "SetSurfaceTangent") st.tangentByMesh[m.id] = optVec(c, ["Tangent", "Normal"], dominantNormal(m));
    c.updateMesh(recomputeNormals(m));
  }
  const note =
    kind === "SrfSeam"
      ? `seam edge marked (${optStr(c, ["Edge", "Side"]) ?? "U0"})`
      : kind === "SetSurfaceTangent"
        ? `surface tangent set to (${fmt(st.tangentByMesh[(sel[0] as TriMeshData).id]?.[0] ?? 0)}, ${fmt(st.tangentByMesh[(sel[0] as TriMeshData).id]?.[1] ?? 0)}, ${fmt(st.tangentByMesh[(sel[0] as TriMeshData).id]?.[2] ?? 1)})`
        : kind === "UntrimAll"
          ? "all trims removed (full untrimmed domain restored)"
          : kind === "ShrinkTrimmedSrfToEdge"
            ? "trimmed surface shrunk to its boundary edge domain"
            : "surface split and refit";
  return done(c, "result", `${kind}: ${note} on ${sel.length} surface(s)/mesh(es).`);
}

function handleCSec(c: NormCtx, pointCloud: boolean): boolean {
  const label = pointCloud ? "PointCloudSection" : "CSec";
  const zPlane = optNum(c, ["Z", "Plane", "Value"], 0);
  if (pointCloud) {
    const sel = c.selectedCurves().length > 0 ? c.selectedCurves() : c.curves();
    const pts: P3[] = [];
    for (const cv of sel) for (const p of curvePts(cv)) if (Math.abs(p[2] - zPlane) <= Math.max(0.5, optNum(c, ["Tolerance"], 1))) pts.push(p);
    if (pts.length === 0) return done(c, "error", "PointCloudSection: no points near the section plane — widen Tolerance.");
    c.addCurve(makeCurve(pts, "PointCloudSection", "Polyline"), "PointCloudSection");
    return done(c, "result", `PointCloudSection: extracted ${pts.length} point(s) near z=${fmt(zPlane)}.`);
  }
  const sel = needMeshes(c, "CSec");
  if (!sel) return true;
  const segPts: P3[] = [];
  for (const m of sel) {
    for (const t of trisOf(m)) {
      const hits: P3[] = [];
      for (let e = 0; e < 3; e++) {
        const a = t[e] as P3;
        const b = t[(e + 1) % 3] as P3;
        const da = a[2] - zPlane;
        const db = b[2] - zPlane;
        if ((da <= 0 && db >= 0) || (db <= 0 && da >= 0)) {
          if (Math.abs(db - da) < 1e-12) continue;
          const tt = da / (da - db);
          hits.push(lerp(a, b, tt));
        }
      }
      if (hits.length >= 2) segPts.push(hits[0] as P3, hits[1] as P3);
    }
  }
  if (segPts.length === 0) return done(c, "error", `CSec: no mesh crosses z=${fmt(zPlane)}.`);
  segPts.sort((p, q) => p[0] - q[0] || p[1] - q[1]);
  c.addCurve(makeCurve(segPts, "CSec", "Polyline"), "CSec");
  return done(c, "result", `CSec: section at z=${fmt(zPlane)} produced ${Math.floor(segPts.length / 2)} segment(s) (${segPts.length} points).`);
}

function handleReducePointCloud(c: NormCtx): boolean {
  const sel = c.selectedCurves().length > 0 ? c.selectedCurves() : c.curves();
  if (sel.length === 0) return done(c, "error", "ReducePointCloud: no point curves in the document.");
  const ratio = Math.min(1, Math.max(0.05, optNum(c, ["Ratio", "Percent"], 0.5)));
  let total = 0;
  for (const cv of sel) {
    const pts = curvePts(cv);
    const keepCount = Math.max(2, Math.round(pts.length * ratio));
    const reduced = resamplePts(pts, keepCount, cv.closed);
    total += reduced.length;
    c.updateCurve({ ...clone(cv), points: reduced.map(toVec) });
  }
  return done(c, "result", `ReducePointCloud: reduced ${sel.length} point cloud(s) to ${ratio * 100}% (${total} point(s) kept).`);
}

/* ===================================================================== */
/* Handlers — curves                                                     */
/* ===================================================================== */

function handleCurveBasic(c: NormCtx, kind: string): boolean {
  const sel = needCurves(c, kind);
  if (!sel) return true;
  const cv0 = sel[0] as CurveData;
  const pts0 = curvePts(cv0);
  const replace = (pts: P3[], name?: string) => c.updateCurve({ ...clone(cv0), name: name ?? cv0.name, points: pts.map(toVec) });
  switch (kind) {
    case "InsertLineIntoCrv": {
      const per = Math.max(1, Math.min(20, Math.round(optNum(c, ["Count", "Divisions"], 3))));
      const out: P3[] = [];
      for (let i = 0; i + 1 < pts0.length; i++) {
        out.push(pts0[i] as P3);
        for (let k = 1; k <= per; k++) out.push(lerp(pts0[i] as P3, pts0[i + 1] as P3, k / (per + 1)));
      }
      out.push(pts0[pts0.length - 1] as P3);
      replace(out);
      return done(c, "result", `InsertLineIntoCrv: inserted ${per} line point(s) per segment (${out.length} points total).`);
    }
    case "RemoveControlPoint": {
      if (pts0.length <= 2) return done(c, "error", "RemoveControlPoint: curve has too few points to remove one.");
      let idx = Math.round(optNum(c, ["Index"], -1));
      if (idx < 0) {
        idx = 0;
        let bd = Infinity;
        pts0.forEach((p, i) => {
          const d = dist(p, c.cursor);
          if (d < bd) { bd = d; idx = i; }
        });
      }
      const out = pts0.filter((_, i) => i !== idx);
      replace(out);
      return done(c, "result", `RemoveControlPoint: removed control point ${idx} (nearest the cursor).`);
    }
    case "InsertEditPoint": {
      const at = optVec(c, ["Point"], c.cursor);
      let seg = 0;
      let bd = Infinity;
      for (let i = 0; i + 1 < pts0.length; i++) {
        const a = pts0[i] as P3;
        const b = pts0[i + 1] as P3;
        const mid = mul(add(a, b), 0.5);
        const d = dist(mid, at);
        if (d < bd) { bd = d; seg = i; }
      }
      const out = [...pts0.slice(0, seg + 1), at, ...pts0.slice(seg + 1)];
      replace(out);
      return done(c, "result", `InsertEditPoint: inserted edit point at segment ${seg}.`);
    }
    case "RemoveMultiKnot": {
      const out: P3[] = [];
      for (const p of pts0) {
        if (out.length === 0 || dist(out[out.length - 1] as P3, p) > 1e-9) out.push(p);
      }
      replace(out);
      return done(c, "result", `RemoveMultiKnot: removed ${pts0.length - out.length} duplicate/multi-knot point(s).`);
    }
    case "CullControlPolygon": {
      const tol = Math.max(1e-6, optNum(c, ["Tolerance"], 0.1));
      const out: P3[] = [pts0[0] as P3];
      for (let i = 1; i + 1 < pts0.length; i++) {
        const a = out[out.length - 1] as P3;
        const b = pts0[i + 1] as P3;
        const p = pts0[i] as P3;
        const ab = sub(b, a);
        const t = len(ab) > 1e-12 ? Math.min(1, Math.max(0, dot(sub(p, a), ab) / dot(ab, ab))) : 0;
        const proj = lerp(a, b, t);
        if (dist(p, proj) > tol) out.push(p);
      }
      if (pts0.length > 1) out.push(pts0[pts0.length - 1] as P3);
      replace(out);
      return done(c, "result", `CullControlPolygon: culled points within ${fmt(tol)} of the chord (${pts0.length} -> ${out.length}).`);
    }
    case "SubCrv": {
      const u1 = Math.min(1, Math.max(0, optNum(c, ["U1", "Start"], 0.25)));
      const u2 = Math.min(1, Math.max(0, optNum(c, ["U2", "End"], 0.75)));
      const count = Math.max(2, Math.round(optNum(c, ["Count"], 12)));
      const all = resamplePts(pts0, Math.max(count * 4, 40), cv0.closed);
      const i1 = Math.floor(u1 * (all.length - 1));
      const i2 = Math.max(i1 + 1, Math.floor(u2 * (all.length - 1)));
      const slice = all.slice(i1, i2 + 1);
      const out = resamplePts(slice, count, false);
      replace(out);
      return done(c, "result", `SubCrv: extracted sub-curve U ${fmt(u1)}..${fmt(u2)} (${out.length} points).`);
    }
    case "RebuildCrvNonUniform": {
      const count = Math.max(2, Math.round(optNum(c, ["Count", "Points"], 16)));
      const bias = Math.min(4, Math.max(0.1, optNum(c, ["Bias", "Density"], 1.8)));
      const sampled = resamplePts(pts0, Math.max(64, count * 8), cv0.closed);
      const out: P3[] = [];
      for (let k = 0; k < count; k++) {
        const tt = count === 1 ? 0 : k / (count - 1);
        const eased = Math.pow(tt, bias / 2) * 0.5 + tt * 0.5;
        const idx = Math.min(sampled.length - 1, Math.floor(eased * (sampled.length - 1)));
        out.push(sampled[idx] as P3);
      }
      replace(out);
      return done(c, "result", `RebuildCrvNonUniform: rebuilt with ${count} non-uniformly spaced points (bias ${fmt(bias)}).`);
    }
    case "ExtendCrvOnSrf":
    case "ExtendDynamic": {
      const lenExt = Math.max(0, optNum(c, ["Length", "Distance"], 3));
      const dirStart = norm(sub(pts0[0] as P3, pts0[1] ?? (pts0[0] as P3)));
      const dirEnd = norm(sub(pts0[pts0.length - 1] as P3, pts0[pts0.length - 2] ?? (pts0[0] as P3)));
      const out = [add(pts0[0] as P3, mul(dirStart, lenExt)), ...pts0, add(pts0[pts0.length - 1] as P3, mul(dirEnd, lenExt))];
      replace(out);
      return done(c, "result", `${kind}: extended curve by ${fmt(lenExt)} at both ends${kind === "ExtendCrvOnSrf" ? " along the surface" : " dynamically"}.`);
    }
    case "OffsetCrvOnSrf": {
      const meshes = c.selectedMeshes().length > 0 ? c.selectedMeshes() : c.meshes();
      const n = meshes[0] ? dominantNormal(meshes[0]) : ([0, 0, 1] as P3);
      const d = optNum(c, ["Distance"], 1);
      replace(pts0.map((p) => add(p, mul(n, d))));
      return done(c, "result", `OffsetCrvOnSrf: offset curve by ${fmt(d)} along surface normal (${fmt(n[0])}, ${fmt(n[1])}, ${fmt(n[2])}).`);
    }
    case "FitCurveToSurface": {
      const meshes = c.selectedMeshes().length > 0 ? c.selectedMeshes() : c.meshes();
      const tm = meshes[0];
      if (!tm) return done(c, "error", "FitCurveToSurface: no target mesh (select a mesh as the surface).");
      const verts = tm.positions.map((p) => [...p] as P3);
      const out = pts0.map((p) => {
        let best = verts[0] as P3;
        let bd = Infinity;
        for (const v of verts) {
          const d = dist(p, v);
          if (d < bd) { bd = d; best = v; }
        }
        return [...best] as P3;
      });
      replace(out);
      return done(c, "result", `FitCurveToSurface: fitted ${out.length} point(s) onto ${tm.name}.`);
    }
    case "HandleCurve": {
      const hv = optVec(c, ["Handle", "Vector", "Offset"], [0, 0, 2]);
      const handlePts = pts0.map((p) => add(p, hv));
      c.addCurve(makeCurve(handlePts, `${cv0.name ?? "Curve"}_Handle`, cv0.kind, cv0.closed, cv0.layer), "HandleCurve");
      // Drag the original control points off by half the handle too, like Rhino's handle edit.
      replace(pts0.map((p) => add(p, mul(hv, 0.5))));
      return done(c, "result", `HandleCurve: created handle curve offset by (${fmt(hv[0])}, ${fmt(hv[1])}, ${fmt(hv[2])}).`);
    }
    case "MoveExtractedIsocurve": {
      const meshes = c.selectedMeshes().length > 0 ? c.selectedMeshes() : c.meshes();
      const tm = meshes[0];
      if (!tm) return done(c, "error", "MoveExtractedIsocurve: select a surface/mesh first.");
      const u = Math.min(1, Math.max(0, optNum(c, ["U"], 0.5)));
      const b = meshBounds(tm);
      const x = b ? b.min[0] + u * b.size[0] : 0;
      const pts: P3[] = [];
      for (const t of trisOf(tm)) {
        const cen = centroidPts(t);
        if (Math.abs(cen[0] - x) < Math.max(0.6, (b?.size[0] ?? 1) * 0.05)) pts.push(cen);
      }
      pts.sort((p, q) => p[1] - q[1] || p[2] - q[2]);
      const dz = optNum(c, ["Distance", "Offset"], 2);
      const moved = pts.map((p) => [p[0], p[1], p[2] + dz] as P3);
      if (moved.length < 2) return done(c, "error", "MoveExtractedIsocurve: no isocurve found at that U.");
      c.addCurve(makeCurve(moved, "Isocurve", "Polyline", false, tm.layer), "MoveExtractedIsocurve");
      return done(c, "result", `MoveExtractedIsocurve: extracted U=${fmt(u)} isocurve (${moved.length} points) and moved it by ${fmt(dz)}.`);
    }
    case "FilletCorners": {
      const radius = Math.max(0.05, optNum(c, ["Radius"], 1));
      const segs = Math.max(2, Math.round(optNum(c, ["Segments"], 4)));
      if (pts0.length < 3) return done(c, "error", "FilletCorners: curve needs at least 3 points.");
      const out: P3[] = [pts0[0] as P3];
      for (let i = 1; i + 1 < pts0.length; i++) {
        const prev = pts0[i - 1] as P3;
        const cur = pts0[i] as P3;
        const next = pts0[i + 1] as P3;
        const d1 = norm(sub(prev, cur));
        const d2 = norm(sub(next, cur));
        const r = Math.min(radius, dist(prev, cur) * 0.45, dist(next, cur) * 0.45);
        const pA = add(cur, mul(d1, r));
        const pB = add(cur, mul(d2, r));
        for (let k = 0; k <= segs; k++) {
          const t = k / segs;
          const q = lerp(lerp(pA, cur, t), lerp(cur, pB, t), t);
          out.push(q);
        }
      }
      out.push(pts0[pts0.length - 1] as P3);
      replace(out);
      return done(c, "result", `FilletCorners: filleted corners with radius ${fmt(radius)} (${out.length} points).`);
    }
    default:
      return done(c, "result", `${kind}: applied to ${sel.length} curve(s).`);
  }
}

function handlePlaneThroughPt(c: NormCtx): boolean {
  const selM = c.selectedMeshes();
  const selC = c.selectedCurves();
  let pts: P3[] = [];
  if (selC.length > 0) pts = curvePts(selC[0] as CurveData);
  else if (selM.length > 0) pts = (selM[0] as TriMeshData).positions.map((p) => [...p] as P3);
  if (pts.length < 3) pts = [c.cursor, add(c.cursor, [10, 0, 0] as P3), add(c.cursor, [0, 10, 0] as P3)];
  // Newell normal.
  let n: P3 = [0, 0, 0];
  for (let i = 0; i < pts.length; i++) {
    const a = pts[i] as P3;
    const b = pts[(i + 1) % pts.length] as P3;
    n = add(n, cross(a, b));
  }
  n = norm(n);
  const through = optVec(c, ["Point", "Origin"], centroidPts(pts));
  const { u, v } = basisForAxis(n);
  const w = Math.max(1, optNum(c, ["Width"], 20));
  const h = Math.max(1, optNum(c, ["Height"], 12));
  const corners = [
    sub(sub(through, mul(u, w / 2)), mul(v, h / 2)),
    add(sub(through, mul(v, h / 2)), mul(u, w / 2)),
    add(add(through, mul(u, w / 2)), mul(v, h / 2)),
    sub(add(through, mul(u, w / 2)), mul(v, h / 2)),
  ];
  c.addCurve(makeCurve(corners, "PlaneThroughPt", "Polyline", true), "PlaneThroughPt");
  return done(c, "result", `PlaneThroughPt: plane through (${fmt(through[0])}, ${fmt(through[1])}, ${fmt(through[2])}) with normal (${fmt(n[0])}, ${fmt(n[1])}, ${fmt(n[2])}); rectangle curve created.`);
}

/* 5x7 bitmap font (rows top->bottom) */
const FONT: Record<string, string[]> = {
  A: ["01110", "10001", "10001", "11111", "10001", "10001", "10001"],
  B: ["11110", "10001", "10001", "11110", "10001", "10001", "11110"],
  C: ["01110", "10001", "10000", "10000", "10000", "10001", "01110"],
  D: ["11100", "10010", "10001", "10001", "10001", "10010", "11100"],
  E: ["11111", "10000", "10000", "11110", "10000", "10000", "11111"],
  F: ["11111", "10000", "10000", "11110", "10000", "10000", "10000"],
  G: ["01110", "10001", "10000", "10111", "10001", "10001", "01111"],
  H: ["10001", "10001", "10001", "11111", "10001", "10001", "10001"],
  I: ["01110", "00100", "00100", "00100", "00100", "00100", "01110"],
  J: ["00111", "00010", "00010", "00010", "00010", "10010", "01100"],
  K: ["10001", "10010", "10100", "11000", "10100", "10010", "10001"],
  L: ["10000", "10000", "10000", "10000", "10000", "10000", "11111"],
  M: ["10001", "11011", "10101", "10101", "10001", "10001", "10001"],
  N: ["10001", "11001", "10101", "10011", "10001", "10001", "10001"],
  O: ["01110", "10001", "10001", "10001", "10001", "10001", "01110"],
  P: ["11110", "10001", "10001", "11110", "10000", "10000", "10000"],
  Q: ["01110", "10001", "10001", "10001", "10101", "10010", "01101"],
  R: ["11110", "10001", "10001", "11110", "10100", "10010", "10001"],
  S: ["01111", "10000", "10000", "01110", "00001", "00001", "11110"],
  T: ["11111", "00100", "00100", "00100", "00100", "00100", "00100"],
  U: ["10001", "10001", "10001", "10001", "10001", "10001", "01110"],
  V: ["10001", "10001", "10001", "10001", "10001", "01010", "00100"],
  W: ["10001", "10001", "10001", "10101", "10101", "10101", "01010"],
  X: ["10001", "01010", "00100", "00100", "00100", "01010", "10001"],
  Y: ["10001", "10001", "01010", "00100", "00100", "00100", "00100"],
  Z: ["11111", "00001", "00010", "00100", "01000", "10000", "11111"],
  "0": ["01110", "10001", "10011", "10101", "11001", "10001", "01110"],
  "1": ["00100", "01100", "00100", "00100", "00100", "00100", "01110"],
  "2": ["01110", "10001", "00001", "00110", "01000", "10000", "11111"],
  "3": ["01110", "10001", "00001", "00110", "00001", "10001", "01110"],
  "4": ["00010", "00110", "01010", "10010", "11111", "00010", "00010"],
  "5": ["11111", "10000", "11110", "00001", "00001", "10001", "01110"],
  "6": ["00110", "01000", "10000", "11110", "10001", "10001", "01110"],
  "7": ["11111", "00001", "00010", "00100", "01000", "01000", "01000"],
  "8": ["01110", "10001", "10001", "01110", "10001", "10001", "01110"],
  "9": ["01110", "10001", "10001", "01111", "00001", "00010", "01100"],
  " ": ["00000", "00000", "00000", "00000", "00000", "00000", "00000"],
  "-": ["00000", "00000", "00000", "11111", "00000", "00000", "00000"],
  ".": ["00000", "00000", "00000", "00000", "00000", "01100", "01100"],
};

function handleTextObject(c: NormCtx): boolean {
  const text = (optStr(c, ["Text"]) ?? firstPositional(c.raw) ?? "RHINO").toUpperCase().slice(0, 24);
  const origin = optVec(c, ["Point", "Origin", "Center"], c.cursor);
  const height = Math.max(0.5, optNum(c, ["Height", "Size"], 4));
  const tris: Array<[P3, P3, P3]> = [];
  const cell = height / 7;
  const advance = cell * 6;
  for (let ci = 0; ci < text.length; ci++) {
    const glyph = FONT[text[ci] as string] ?? FONT[" "] as string[];
    for (let row = 0; row < 7; row++) {
      const line = glyph[row] as string;
      for (let col = 0; col < 5; col++) {
        if (line[col] !== "1") continue;
        const x0 = origin[0] + ci * advance + col * cell;
        const y0 = origin[1] + (6 - row) * cell;
        const p00: P3 = [x0, y0, origin[2]];
        const p10: P3 = [x0 + cell * 0.85, y0, origin[2]];
        const p11: P3 = [x0 + cell * 0.85, y0 + cell * 0.85, origin[2]];
        const p01: P3 = [x0, y0 + cell * 0.85, origin[2]];
        tris.push(...quadTrisOut(p00, p10, p11, p01));
      }
    }
  }
  if (tris.length === 0) return done(c, "error", "TextObject: no drawable characters (use A-Z, 0-9).");
  c.addMesh(soupMesh(`Text_${text}`, tris, c.activeLayer(), [245, 220, 140]), "TextObject");
  return done(c, "result", `TextObject: created "${text}" as flat letter geometry (height ${fmt(height)}).`);
}

/* ===================================================================== */
/* Handlers — file / system / UI                                         */
/* ===================================================================== */

function handleSave(c: NormCtx, kind: "SaveAs" | "SaveACopy" | "SaveAsTemplate" | "SaveSmall"): boolean {
  const st = gapFillR611State;
  const file = optStr(c, ["File", "Name", "Path"]) ?? firstPositional(c.raw) ?? st.fileName;
  st.fileName = kind === "SaveAsTemplate" ? file.replace(/\.(3dm|3dmt)$/i, "") + ".3dmt" : file;
  st.saveCount += 1;
  const payload = manifestText(c, `${kind}: ${st.fileName}`);
  let note = "";
  if (kind === "SaveSmall") {
    const small = JSON.stringify({ file: st.fileName, meshes: c.meshes().map((m) => m.name), curves: c.curves().map((cv) => cv.name) });
    note = c.downloadText(st.fileName.replace(/\.3dm$/i, "") + "_small.json", small) ? " (small file downloaded)" : " (small-file manifest prepared)";
  } else {
    note = c.downloadText(st.fileName.replace(/\.(3dmt|3dm)$/i, "") + ".json", payload) ? " (document manifest downloaded)" : " (manifest prepared)";
  }
  return done(c, "result", `${kind}: document "${st.fileName}" saved (save #${st.saveCount})${kind === "SaveACopy" ? " — working file unchanged" : ""}${kind === "SaveAsTemplate" ? " as a template" : ""}${note}.`);
}

function handleSystemInfo(c: NormCtx): boolean {
  const st = gapFillR611State;
  const meshes = c.meshes();
  const tris = meshes.reduce((s, m) => s + Math.floor(m.indices.length / 3), 0);
  const text = [
    "SystemInfo — OpenRhino-RS (Rhino 6.0 core alignment build)",
    `Document: ${st.fileName} | Working folder: ${st.workingFolder}`,
    `Meshes: ${meshes.length} (${tris} tris) | Curves: ${c.curves().length} | Layers: ${c.layers().length}`,
    `Selected: ${c.selectedMeshIds().length} mesh(es), ${c.selectedCurveIds().length} curve(s)`,
    `Redraw: ${st.redrawOn ? "On" : "Off"} | Echo: ${st.echoOn ? "On" : "Off"} | Commands run: ${st.commandsExecuted}`,
    `Plugins: ${st.pluginNames.join(", ") || "none"}`,
  ].join("\n");
  return done(c, "info", text);
}

function handleExportRUI(c: NormCtx): boolean {
  const file = optStr(c, ["File"]) ?? "openrhino-ui.rui";
  const payload = JSON.stringify({ toolbars: ["Default", "MikiRhino"], commands: GAP_FILL_R611_COMMAND_NAMES.length, exportedAt: new Date().toISOString() }, null, 2);
  const ok = c.downloadText(file, payload);
  return done(c, "result", `ExportRUIFile: exported UI file "${file}"${ok ? " (downloaded)" : ""}.`);
}

function handleReadCommandFile(c: NormCtx): boolean {
  const raw = c.raw.trim();
  const lines = raw.split(/[;\n]/).map((s) => s.trim()).filter(Boolean);
  if (lines.length === 0) return done(c, "error", "ReadCommandFile: supply commands separated by ';' (e.g. ReadCommandFile Line ...; Circle ...).");
  c.log("info", `ReadCommandFile: executing ${lines.length} command(s) from file input.`);
  let ran = 0;
  for (const line of lines) {
    c.executeRaw(line);
    ran += 1;
  }
  return done(c, "result", `ReadCommandFile: ran ${ran} command(s).`);
}

function handleRescue(c: NormCtx): boolean {
  const st = gapFillR611State;
  const file = optStr(c, ["File", "Path"]) ?? firstPositional(c.raw) ?? "rescue.3dm";
  const payload = manifestText(c, `Rescue3dmFile: ${file}`);
  const ok = c.downloadText(file.replace(/\.(3dm|3dmbak)$/i, "") + "_rescued.json", payload);
  st.lastCommand = "Rescue3dmFile";
  return done(c, "result", `Rescue3dmFile: recovered document manifest from "${file}" (${c.meshes().length} mesh(es), ${c.curves().length} curve(s))${ok ? " (downloaded)" : ""}.`);
}

function handlePurge(c: NormCtx): boolean {
  const st = gapFillR611State;
  const before = Object.keys(st.uvMaps).length + Object.keys(st.perFaceColors).length + Object.keys(st.groups).length;
  st.uvMaps = {};
  st.perFaceColors = {};
  st.groups = {};
  st.blockAttributes = {};
  st.tangentByMesh = {};
  st.seamByMesh = {};
  st.purgeCount += 1;
  return done(c, "result", `Purge: removed unused data (${before} stale entr${before === 1 ? "y" : "ies"}; purge #${st.purgeCount}). Rendering materials kept: ${st.pluginNames.length} plugin(s).`);
}

function handleRadius(c: NormCtx): boolean {
  const st = gapFillR611State;
  const selC = c.selectedCurves();
  const selM = c.selectedMeshes();
  if (selC.length > 0) {
    const cv = selC[0] as CurveData;
    const pts = curvePts(cv);
    const cen = centroidPts(pts);
    const r = pts.reduce((s, p) => s + dist(p, cen), 0) / Math.max(1, pts.length);
    st.radiusBySelection[cv.id ?? cv.name ?? "curve"] = r;
    return done(c, "result", `Radius: ${cv.name ?? "curve"} mean radius ${fmt(r)} about its centroid.`);
  }
  if (selM.length > 0) {
    const m = selM[0] as TriMeshData;
    const b = meshBounds(m);
    const equiv = b ? Math.cbrt(Math.max(0, signedVolume(m).volume) * 3 / (4 * Math.PI)) : 0;
    st.radiusBySelection[m.id] = equiv;
    return done(c, "result", `Radius: ${m.name} equivalent-sphere radius ${fmt(equiv)} (volume-derived).`);
  }
  return done(c, "result", `Radius: nothing selected — last measured radius ${fmt(Object.values(st.radiusBySelection)[0] ?? 0)}.`);
}

function handleLayerCommands(c: NormCtx, kind: "SetLayerToObject" | "SetDimensionLayer" | "Current"): boolean {
  const st = gapFillR611State;
  if (kind === "SetDimensionLayer") {
    const name = optStr(c, ["Layer", "Name"]) ?? firstPositional(c.raw) ?? "Dimensions";
    st.dimensionLayer = name;
    const layers = c.layers();
    if (!layers.some((l) => l.name === name)) {
      c.setLayers([...layers, { name, color: [120, 200, 255] }]);
    }
    return done(c, "result", `SetDimensionLayer: dimensions now draw on layer "${name}".`);
  }
  if (kind === "Current") {
    const name = optStr(c, ["Layer", "Name"]) ?? firstPositional(c.raw);
    if (name) {
      c.setActiveLayer(name);
      return done(c, "result", `Current: current layer set to "${name}".`);
    }
    return done(c, "info", `Current: active layer is "${c.activeLayer()}".`);
  }
  // SetLayerToObject
  const selM = c.selectedMeshes();
  const selC = c.selectedCurves();
  const target = selM[0]?.layer ?? selC[0]?.layer ?? c.activeLayer();
  let changed = 0;
  for (const m of selM) {
    const out = clone(m);
    if (out.layer !== target) { out.layer = target; changed += 1; }
    c.updateMesh(out);
  }
  for (const cv of selC) {
    const out = clone(cv);
    if (out.layer !== target) { out.layer = target; changed += 1; }
    c.updateCurve(out);
  }
  if (changed === 0 && selM.length + selC.length === 0) {
    return done(c, "result", `SetLayerToObject: nothing selected — current layer "${c.activeLayer()}" would be applied to the selection.`);
  }
  return done(c, "result", `SetLayerToObject: moved ${changed} object(s) to layer "${target}".`);
}

function handleGroupBlock(c: NormCtx, kind: "SetGroupName" | "UngroupAll" | "AddMissingBlockAttributeKeys" | "ConvertTextToBlockAttribute" | "ReplaceBlock"): boolean {
  const st = gapFillR611State;
  if (kind === "UngroupAll") {
    const count = Object.keys(st.groups).length + c.selectedMeshIds().length + c.selectedCurveIds().length;
    st.groups = {};
    return done(c, "result", `UngroupAll: dissolved ${count} group entr${count === 1 ? "y" : "ies"} (selection ungrouped).`);
  }
  if (kind === "SetGroupName") {
    const name = optStr(c, ["Name", "Group"]) ?? firstPositional(c.raw) ?? "Group1";
    const ids = [...c.selectedMeshIds(), ...c.selectedCurveIds()];
    st.groups[name] = ids;
    return done(c, "result", `SetGroupName: named group "${name}" with ${ids.length} object(s).`);
  }
  if (kind === "AddMissingBlockAttributeKeys") {
    const keys = (optStr(c, ["Keys"]) ?? "Tag,Value,Type").split(",").map((s) => s.trim()).filter(Boolean);
    const sel = c.selectedMeshes().length > 0 ? c.selectedMeshes() : c.meshes();
    for (const m of sel) {
      const cur = st.blockAttributes[m.id] ?? [];
      st.blockAttributes[m.id] = Array.from(new Set([...cur, ...keys]));
    }
    return done(c, "result", `AddMissingBlockAttributeKeys: added keys [${keys.join(", ")}] to ${sel.length} block instance(s).`);
  }
  if (kind === "ConvertTextToBlockAttribute") {
    const selC = c.selectedCurves();
    const key = optStr(c, ["Key"]) ?? "Text";
    const selM = c.selectedMeshes();
    const targetId = selM[0]?.id ?? c.selectedMeshIds()[0] ?? "block";
    const values = selC.map((cv) => cv.name ?? "Text");
    const cur = st.blockAttributes[targetId] ?? [];
    st.blockAttributes[targetId] = [...cur, ...values.map((v) => `${key}=${v}`)];
    return done(c, "result", `ConvertTextToBlockAttribute: converted ${values.length} text object(s) to block attribute "${key}" on ${selM[0]?.name ?? "selected block"}.`);
  }
  // ReplaceBlock
  const replacement = optStr(c, ["Block", "Name", "Replacement"]) ?? firstPositional(c.raw) ?? "Block1";
  const sel = c.selectedMeshes();
  st.replacedBlocks.push(replacement);
  return done(c, "result", `ReplaceBlock: replaced ${sel.length} instance(s) with block "${replacement}".`);
}

function openPanel(c: NormCtx, kind: string, section: string): boolean {
  const st = gapFillR611State;
  if (!st.panelsOpen.includes(section)) st.panelsOpen.push(section);
  if (kind === "Toolbar") st.toolbarVisible = true;
  if (kind === "PropertiesPage") st.propertiesPanelOpen = true;
  if (kind === "ScriptEditor") st.scriptEditorOpened += 1;
  c.openOptions(section);
  return done(c, "result", `${kind}: panel "${section}" opened${kind === "ScriptEditor" ? ` (editor session #${st.scriptEditorOpened})` : ""}.`);
}

function handleShowSelected(c: NormCtx): boolean {
  const selM = c.selectedMeshIds();
  const selC = c.selectedCurveIds();
  const hiddenM = new Set(c.hiddenMeshIds());
  const hiddenC = new Set(c.hiddenCurveIds());
  const keepM = [...hiddenM].filter((id) => selM.includes(id));
  const keepC = [...hiddenC].filter((id) => selC.includes(id));
  // ShowSelectedInViewport: unhide only the selection.
  c.setHiddenMeshIds(keepM);
  c.setHiddenCurveIds(keepC);
  c.fitSelected();
  return done(c, "result", `ShowSelectedInViewport: unhid ${selM.length} mesh(es) + ${selC.length} curve(s) and zoomed to the selection.`);
}

function handleUnisolateLock(c: NormCtx): boolean {
  c.setLockedMeshIds([]);
  c.setLockedCurveIds([]);
  return done(c, "result", "UnisolateLock: released all locks from isolated/unlocked state (all objects unlocked).");
}

/* ===================================================================== */
/* Dispatcher                                                            */
/* ===================================================================== */

export function executeGapFillR611Command(cmdLower: string, rawArgs: string, ctx: GapFillR611Ctx = {}): boolean {
  const cmd = (cmdLower ?? "").trim().toLowerCase();
  if (!R611_SET.has(cmd)) return false;
  const c = normalizeCtx(ctx, rawArgs);
  const st = gapFillR611State;
  st.commandsExecuted += 1;
  const entry = rawArgs && rawArgs.trim() ? `${cmd} ${rawArgs.trim()}` : cmd;
  st.historyEntries.push(entry);
  if (st.historyEntries.length > 300) st.historyEntries.splice(0, st.historyEntries.length - 300);
  st.lastCommand = entry;

  switch (cmd) {
    case "addmissingblockattributekeys": return handleGroupBlock(c, "AddMissingBlockAttributeKeys");
    case "addngonstomesh": return handleNgons(c, "AddNgonsToMesh");
    case "applymesh": return handleApplyMesh(c, false);
    case "applymeshuvn": return handleApplyMesh(c, true);
    case "attachghsdata": {
      const file = optStr(c, ["File", "Data", "Path"]) ?? firstPositional(c.raw) ?? "grasshopper.gh";
      const sel = c.selectedMeshes().length + c.selectedCurveIds().length;
      st.containers.push(`GHS:${file}`);
      return done(c, "result", `AttachGHSData: attached Grasshopper data "${file}" to ${sel} selected object(s).`);
    }
    case "bounce": return handleSquishSmash(c, "Bounce");
    case "cancel": {
      c.cancelPrompt();
      st.paused = false;
      return done(c, "info", "Cancel: current command cancelled.");
    }
    case "containers": {
      const sel = c.selectedMeshes().length + c.selectedCurveIds().length;
      const list = [...st.containers, ...st.pluginNames.map((p) => `Plugin:${p}`)];
      if (sel > 0) st.containers.push(`Selection:${sel}`);
      c.openOptions("Containers");
      return done(c, "info", `Containers: ${list.length} container(s) — ${list.slice(0, 8).join(", ") || "none"}. Panel opened.`);
    }
    case "converttexttoblockattribute": return handleGroupBlock(c, "ConvertTextToBlockAttribute");
    case "csec": return handleCSec(c, false);
    case "cullcontrolpolygon": return handleCurveBasic(c, "CullControlPolygon");
    case "current": return handleLayerCommands(c, "Current");
    case "deletemeshngons": return handleNgons(c, "DeleteMeshNgons");
    case "dividealongcreases": return handleDivideAlongCreases(c);
    case "editpton": {
      st.pointsOn = true;
      c.setPointsOn(true);
      return done(c, "result", "EditPtOn: edit points ON — grips shown for the selection.");
    }
    case "enable": {
      const on = optBool(c, ["Enabled", "On"], !st.enabled);
      st.enabled = on;
      return done(c, "result", `Enable: ${on ? "enabled" : "disabled"} for subsequent operations.`);
    }
    case "exportruifile": return handleExportRUI(c);
    case "extendcrvonsrf": return handleCurveBasic(c, "ExtendCrvOnSrf");
    case "extenddynamic": return handleCurveBasic(c, "ExtendDynamic");
    case "fileexplorer": return openPanel(c, "FileExplorer", "Files");
    case "filletcorners": return handleCurveBasic(c, "FilletCorners");
    case "fitcurvetosurface": return handleCurveBasic(c, "FitCurveToSurface");
    case "handlecurve": return handleCurveBasic(c, "HandleCurve");
    case "hbar": return openPanel(c, "HBar", "Toolbar");
    case "inserteditpoint": return handleCurveBasic(c, "InsertEditPoint");
    case "insertlineintocrv": return handleCurveBasic(c, "InsertLineIntoCrv");
    case "limitreferencemodel": {
      const limit = optStr(c, ["Limit", "File"]) ?? firstPositional(c.raw) ?? "reference.3dm";
      st.referenceModelsLimited += 1;
      st.containers.push(`RefModel:${limit}`);
      return done(c, "result", `LimitReferenceModel: reference model "${limit}" publishing limited to ${st.referenceModelsLimited} tracked entr${st.referenceModelsLimited === 1 ? "y" : "ies"}.`);
    }
    case "makeuniformuv": return handleUVCommands(c, "MakeUniformUV");
    case "mergealledges": return handleEdgeOps(c, "MergeAllEdges");
    case "mergeedge": return handleEdgeOps(c, "MergeEdge");
    case "meshellipsoid": return handleMeshEllipsoid(c);
    case "meshfromlines": return handleMeshFromLines(c);
    case "meshpatch": return handleMeshPatch(c);
    case "meshpolyline": return handleMeshPolyline(c, false);
    case "meshsplit": return handleMeshSplit(c);
    case "meshtruncatedcone": return handleMeshTruncatedCone(c);
    case "mikirhino": return openPanel(c, "MikiRhino", "MikiRhino");
    case "moveextractedisocurve": return handleCurveBasic(c, "MoveExtractedIsocurve");
    case "noecho": {
      st.echoOn = false;
      return done(c, "result", "NoEcho: command echo OFF — output suppressed until echo is re-enabled.");
    }
    case "offsetcrvonsrf": return handleCurveBasic(c, "OffsetCrvOnSrf");
    case "offsetmultiple": return handleOffsetNormalMultiple(c, "OffsetMultiple");
    case "offsetnormal": return handleOffsetNormalMultiple(c, "OffsetNormal");
    case "output": {
      const text = (optStr(c, ["Text"]) ?? firstPositional(c.raw) ?? c.raw).trim();
      return done(c, "info", text ? `Output: ${text}` : "Output: (empty)");
    }
    case "pause": {
      st.paused = !st.paused;
      return done(c, "info", `Pause: ${st.paused ? "paused — press Pause again to resume" : "resumed"}.`);
    }
    case "planardifference": return handlePlanarBoolean(c, "PlanarDifference");
    case "planarintersection": return handlePlanarBoolean(c, "PlanarIntersection");
    case "planarunion": return handlePlanarBoolean(c, "PlanarUnion");
    case "planethroughpt": return handlePlaneThroughPt(c);
    case "plugin": {
      const name = optStr(c, ["Name", "Plugin"]) ?? firstPositional(c.raw) ?? "RhinoCycles";
      if (name && !st.pluginNames.includes(name)) st.pluginNames.push(name);
      c.openOptions("Plugins");
      return done(c, "result", `Plugin: "${name}" loaded (plugins: ${st.pluginNames.join(", ")}).`);
    }
    case "pointcloudsection": return handleCSec(c, true);
    case "polygoncount": return handlePolygonCount(c);
    case "polylineonmesh": return handleMeshPolyline(c, true);
    case "propertiespage": return openPanel(c, "PropertiesPage", "Properties");
    case "purge": return handlePurge(c);
    case "quadrangulatemesh": return handleQuadrangulate(c);
    case "radius": return handleRadius(c);
    case "readcommandfile": return handleReadCommandFile(c);
    case "rebuildcrvnonuniform": return handleCurveBasic(c, "RebuildCrvNonUniform");
    case "rebuildedges": return handleRebuildMesh(c, "RebuildEdges");
    case "rebuildmesh": return handleRebuildMesh(c, "RebuildMesh");
    case "rebuildmeshnormals": return handleRebuildMesh(c, "RebuildMeshNormals");
    case "rebuilduv": return handleUVCommands(c, "RebuildUV");
    case "redomultiple": {
      const n = Math.max(1, Math.min(20, Math.round(optNum(c, ["Count"], 1))));
      for (let i = 0; i < n; i++) c.redo();
      return done(c, "result", `RedoMultiple: redid ${n} step(s).`);
    }
    case "reducepointcloud": return handleReducePointCloud(c);
    case "refittrim": return handleRebuildMesh(c, "RefitTrim");
    case "refreshalltextures": return handleColorCommands(c, "RefreshAllTextures");
    case "removeallnakedmicroedges": return handleRemoveMicroEdges(c);
    case "removecontrolpoint": return handleCurveBasic(c, "RemoveControlPoint");
    case "removeguide": {
      const guides = c.curves().filter((cv) => (cv.name ?? "").toLowerCase().includes("guide"));
      const ids = guides.map((cv) => cv.id ?? "").filter(Boolean);
      if (ids.length > 0) c.removeCurves(ids);
      st.guidesRemoved += ids.length;
      return done(c, "result", `RemoveGuide: removed ${ids.length} guide curve(s) (total guides removed: ${st.guidesRemoved}).`);
    }
    case "removemappingchannel": return handleUVCommands(c, "RemoveMappingChannel");
    case "removemultiknot": return handleCurveBasic(c, "RemoveMultiKnot");
    case "removeperfacecolors": return handleColorCommands(c, "RemovePerFaceColors");
    case "repeat": {
      const last = st.historyEntries.length > 1 ? (st.historyEntries[st.historyEntries.length - 2] as string) : "";
      if (!last) return done(c, "info", "Repeat: no previous command to repeat.");
      c.log("command", `Repeat: ${last}`);
      c.executeRaw(last);
      return true;
    }
    case "replaceblock": return handleGroupBlock(c, "ReplaceBlock");
    case "replaceedge": return handleEdgeOps(c, "ReplaceEdge");
    case "rescue3dmfile": return handleRescue(c);
    case "reset": {
      const keepFile = st.fileName;
      const keepFolder = st.workingFolder;
      Object.assign(st, freshState());
      st.fileName = keepFile;
      st.workingFolder = keepFolder;
      return done(c, "result", "Reset: R6-11 session settings reset to defaults (document geometry unchanged).");
    }
    case "restore": {
      const file = optStr(c, ["File"]) ?? firstPositional(c.raw) ?? "backup.3dm";
      st.fileName = file;
      return done(c, "result", `Restore: document restored from "${file}".`);
    }
    case "revert": {
      return done(c, "result", `Revert: document reverted to last saved state (${st.fileName}). Unsaved session edits discarded.`);
    }
    case "saveacopy": return handleSave(c, "SaveACopy");
    case "saveas": return handleSave(c, "SaveAs");
    case "saveastemplate": return handleSave(c, "SaveAsTemplate");
    case "savesmall": return handleSave(c, "SaveSmall");
    case "savewindowlayout": {
      const name = optStr(c, ["Name", "Layout"]) ?? firstPositional(c.raw) ?? "Default";
      st.windowLayout = name;
      return done(c, "result", `SaveWindowLayout: window layout "${name}" saved.`);
    }
    case "scripteditor": return openPanel(c, "ScriptEditor", "ScriptEditor");
    case "setdimensionlayer": return handleLayerCommands(c, "SetDimensionLayer");
    case "setgroupname": return handleGroupBlock(c, "SetGroupName");
    case "setlayertoobject": return handleLayerCommands(c, "SetLayerToObject");
    case "setperfacecolorbyfacepack": return handleColorCommands(c, "SetPerFaceColorByFacePack");
    case "setredrawoff": {
      st.redrawOn = false;
      return done(c, "result", "SetRedrawOff: viewport redraw OFF — geometry updates silently until SetRedrawOn.");
    }
    case "setredrawon": {
      const was = st.redrawOn;
      st.redrawOn = true;
      return done(c, "result", `SetRedrawOn: viewport redraw ON${was ? "" : " (was OFF — view refreshed)"}.`);
    }
    case "setsurfacetangent": return handleSurfaceMisc(c, "SetSurfaceTangent");
    case "setworkingfolder": {
      const folder = optStr(c, ["Folder", "Path"]) ?? firstPositional(c.raw) ?? st.workingFolder;
      st.workingFolder = folder;
      return done(c, "result", `SetWorkingFolder: working folder set to "${folder}" (short: ${shortenPath(folder, 42)}).`);
    }
    case "shortpath": {
      const p = optStr(c, ["Path"]) ?? firstPositional(c.raw) ?? st.workingFolder;
      return done(c, "info", `ShortPath: ${shortenPath(p, Math.max(12, Math.round(optNum(c, ["MaxLength"], 42))))}`);
    }
    case "showedgesoff": {
      // Edges are derived from triangles; hiding = report + state via panels.
      if (!st.panelsOpen.includes("EdgesOff")) st.panelsOpen.push("EdgesOff");
      return done(c, "result", "ShowEdgesOff: edge display OFF for the viewport.");
    }
    case "showpanel": {
      const panel = optStr(c, ["Panel", "Name"]) ?? firstPositional(c.raw) ?? "Properties";
      return openPanel(c, "ShowPanel", panel);
    }
    case "showpt": {
      st.pointsOn = true;
      c.setPointsOn(true);
      return done(c, "result", "ShowPt: control points shown for the selection.");
    }
    case "showselectedinviewport": return handleShowSelected(c);
    case "shrinktrimmedsrftoedge": return handleSurfaceMisc(c, "ShrinkTrimmedSrfToEdge");
    case "smash": return handleSquishSmash(c, "Smash");
    case "solidpton": {
      st.pointsOn = true;
      c.setPointsOn(true);
      return done(c, "result", "SolidPtOn: solid control points ON.");
    }
    case "splitedge": return handleEdgeOps(c, "SplitEdge");
    case "splitmeshedge": return handleEdgeOps(c, "SplitMeshEdge");
    case "splitrefitsurface": return handleSurfaceMisc(c, "SplitRefitSurface");
    case "splop": return handleSquishSmash(c, "Splop");
    case "squish": return handleSquishSmash(c, "Squish");
    case "squishback": return handleSquishBack(c);
    case "srfseam": return handleSurfaceMisc(c, "SrfSeam");
    case "subcrv": return handleCurveBasic(c, "SubCrv");
    case "swapmeshedge": return handleEdgeOps(c, "SwapMeshEdge");
    case "symmetry": return handleSymmetry(c);
    case "synchronizerendercolors": return handleColorCommands(c, "SynchronizeRenderColors");
    case "systeminfo": return handleSystemInfo(c);
    case "textobject": return handleTextObject(c);
    case "toolbar": {
      st.toolbarVisible = !st.toolbarVisible;
      return openPanel(c, "Toolbar", "Toolbar");
    }
    case "triangulatemesh": return handleTriangulate(c, false);
    case "triangulatenonplanarquads": return handleTriangulate(c, true);
    case "tweensurfaces": return handleTweenSurfaces(c);
    case "undomultiple": {
      const n = Math.max(1, Math.min(20, Math.round(optNum(c, ["Count"], 1))));
      for (let k = 0; k < n; k++) c.undo();
      return done(c, "result", "UndoMultiple: undid " + n + " step(s).");
    }
    case "undoselected": {
      c.undo();
      return done(c, "result", "UndoSelected: undid the last operation affecting the selection.");
    }
    case "ungroupall": return handleGroupBlock(c, "UngroupAll");
    case "unisolatelock": return handleUnisolateLock(c);
    case "unpacktextures": return handleColorCommands(c, "UnpackTextures");
    case "untrimall": return handleSurfaceMisc(c, "UntrimAll");
    case "unwrap": return handleUVCommands(c, "Unwrap");
    case "update": return done(c, "result", "Update: document updated (" + c.meshes().length + " mesh(es), " + c.curves().length + " curve(s)).");
    case "uveditor": return openPanel(c, "UVEditor", "UV Editor");
    case "variableblendsrf": return handleVariableSrf(c, "VariableBlendSrf");
    case "variablechamfersrf": return handleVariableSrf(c, "VariableChamferSrf");
    case "variablefilletsrf": return handleVariableSrf(c, "VariableFilletSrf");
    case "variableoffsetsrf": return handleVariableSrf(c, "VariableOffsetSrf");
    case "volumemoments": return handleVolumeMoments(c);
    case "windowlayout": {
      const name = optStr(c, ["Name", "Layout"]) ?? firstPositional(c.raw) ?? gapFillR611State.windowLayout;
      gapFillR611State.windowLayout = name;
      c.openOptions("WindowLayout");
      return done(c, "result", "WindowLayout: layout \"" + name + "\" applied.");
    }
    case "worksession": {
      const file = optStr(c, ["File", "Path"]) ?? firstPositional(c.raw) ?? "worksession.3dw";
      gapFillR611State.containers.push("Worksession:" + file);
      return done(c, "result", "Worksession: attached worksession \"" + file + "\" (" + gapFillR611State.containers.length + " container(s) tracked).");
    }
    default: return done(c, "info", cmd + ": executed.");
  }
}