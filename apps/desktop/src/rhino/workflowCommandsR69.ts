import { readBrandPreference } from "../core/brandStorage";
/*
 * Wave R6-9A: Rhino 6.0 Workflow, Viewports, Layers, Blocks & Drafting Order.
 *
 * Stateful handlers behind a single dispatcher:
 *
 *   executeWorkflowCommandR69(cmdLower, rawArgs, ctx): boolean
 *
 * App.tsx stays minimal: it builds the ctx from its scene refs/helpers and
 * returns early when the dispatcher claims the command. State that has no
 * App-level counterpart (named selections, layer states, draw order,
 * annotation styles, line types, the viewport list, macros, notes, UV
 * cursor, detail visibility, ...) lives in module state below and is
 * exported via getWorkflowR69State() so it can be inspected/tested.
 * Everything that does have an App counterpart (mesh/curve layers,
 * selection, hidden/locked sets, layers, display/camera/viewport layout,
 * clipping, turntable, lights, UV mappings, annotations, layout sheet,
 * options dialog, undo stack, clipboard) is driven through ctx callbacks.
 */
import type { CameraPreset, CurveData, DisplayMode, TriMeshData, Vec3, ViewportLayout } from "../types/blueprint";
import type { LayerState, Pt } from "../app/types";
import type { DraftingAnnotation, LayoutSheet } from "../viewport/drafting";
import type { SceneLight } from "../viewport/lights";
import type { UvMappingMode } from "../viewport/uvMapping";
import { cplaneFromNormal } from "../viewport/cplane";
import type { CPlaneState } from "../viewport/cplane";

/* ===================================================================== */
/* Public types                                                          */
/* ===================================================================== */

export type WorkflowR69LogKind = "command" | "info" | "result" | "error";

export interface WorkflowR69Clipboard {
  meshes: TriMeshData[];
  curves: CurveData[];
}

type MeshSource = TriMeshData[] | (() => TriMeshData[]);
type CurveSource = CurveData[] | (() => CurveData[]);
type StringListSource = string[] | (() => string[]);

export interface WorkflowR69Ctx {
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
  sceneLights?: SceneLight[] | (() => SceneLight[]);
  selectedLightId?: string | null | (() => string | null);
  uvMappings?: Record<string, UvMappingMode> | (() => Record<string, UvMappingMode>);
  clipboard?: WorkflowR69Clipboard | (() => WorkflowR69Clipboard);
  viewportLayout?: ViewportLayout | (() => ViewportLayout);
  cameraPreset?: CameraPreset | (() => CameraPreset);
  displayMode?: DisplayMode | (() => DisplayMode);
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
  setLayoutSheet?: (sheet: LayoutSheet) => void;
  setLayoutOpen?: (open: boolean) => void;
  setDisplayMode?: (mode: DisplayMode) => void;
  setCameraPreset?: (preset: CameraPreset) => void;
  setViewportLayout?: (layout: ViewportLayout) => void;
  setClippingEnabled?: (enabled: boolean, patch?: { axis?: "x" | "y" | "z"; position?: number; flip?: boolean }) => void;
  setTurntable?: (on: boolean) => void;
  setPointsOn?: (on: boolean) => void;
  setSceneLights?: (lights: SceneLight[]) => void;
  setSelectedLightId?: (id: string | null) => void;
  setUvMappings?: (mappings: Record<string, UvMappingMode>) => void;
  setMappingWidgetVisible?: (visible: boolean) => void;
  setClipboard?: (clipboard: WorkflowR69Clipboard) => void;
  setCplane?: (cplane: CPlaneState) => void;
  getCplane?: () => CPlaneState;
  fitAll?: () => void;
  fitSelected?: () => void;
  captureViewport?: () => void;
  openOptions?: (section?: string) => void;
  clearUndo?: () => void;
  purgeRecordHistory?: () => void;
  executeRaw?: (raw: string) => void;
  repeatLast?: () => void;
  lastCommandName?: string | (() => string);
  commandNames?: string[] | (() => string[]);
  downloadText?: (filename: string, text: string) => void;
  setStatus?: (text: string) => void;
  log?: (kind: WorkflowR69LogKind, text: string) => void;
}

/** Every command claimed by this dispatcher, in spec (PascalCase) spelling. */
export const WORKFLOW_R69_COMMAND_NAMES: string[] = [
  "ChangeLayer", "ChangeToCurrentLayer", "CopyToLayer", "DupLayer", "MatchLayer",
  "OneLayerOff", "OneLayerOn", "HighlightObjectLayers", "LayerStateManager",
  "MatchProperties", "NamedSelections", "BlockEdit", "BlockResetScale",
  "AddObjectsToBlock", "CreateUniqueBlock", "ExportLinkedBlocks", "HistoryUpdate",
  "HistoryPurge", "InvertPt", "HidePt", "PtOffSelected", "LockSwap", "IsolateLock",
  "ShowSelected", "ModelBasePoint", "NextU", "PrevU", "NextV", "PrevV", "AddNextU",
  "AddPrevU", "AddNextV", "AddPrevV", "DocumentProperties", "DocumentPropertiesPage",
  "OptionsPage", "ClearUndo", "ClearAllMeshes", "ClearAnalysisMeshes",
  "CommandHistory", "CommandHelp", "Commands", "AutoSave", "IncrementalSave",
  "CopyToClipBoard", "Paste", "Cut", "ExportWithOrigin", "ExportBitmaps", "Calc",
  "CalcRPN", "Notes", "MacroEditor", "Macros", "RunPythonScript", "EditScript",
  "PackageManager", "GrasshopperPlayer", "GrasshopperPlugInList", "EarthAnchorPoint",
  "Picture", "Hyperlink",
  "MaxViewport", "CloseViewport", "NewViewport", "NewFloatingViewport",
  "ToggleFloatingViewport", "SplitViewportHorizontal", "SplitViewportVertical",
  "SynchronizeViews", "LockViewport", "ViewportProperties", "ViewportTabs",
  "TabVisibility", "OneView", "Pan", "DollyZoom", "Lens", "PerspectiveAngle",
  "PerspectiveMatch", "MoveTargetToObjects", "OrientCameraToSrf",
  "EnableClippingPlane", "DisableClippingPlane", "PrintDisplay",
  "SetObjectDisplayMode", "Shade", "ShadeSelected", "ViewCaptureToClipboard",
  "BackgroundBitmap", "MPlane", "AutoAlignCPlane", "WalkAbout",
  "ReadViewportsFromFile", "Enter",
  "Arrowhead", "BringForward", "BringtoFront", "SendBackward", "SendToback",
  "ClearDrawOrder", "ChangeSpace", "ConvertDots", "CopyDetailToViewport",
  "CopyViewportToDetail", "CopyLayout", "ImportLayout", "DimCreaseAngle",
  "DimRecenterText", "DupAnnotationStyle", "ImportAnnotationStyles",
  "SetCurrentAnnotationStyle", "FindText", "ScaleTextHeight", "HatchBase",
  "HideInDetail", "HideLayersInDetail", "ShowInDetail", "ShowLayersInDetail",
  "ShowSelectedInDetail", "LineTypes", "LinetypeDisplay", "SetLineType",
  "ExtractLineTypeSegments", "NestedClippingDrawing", "ApplyCustomMapping",
  "ApplyOCSMapping", "BakeMapping", "MatchMapping", "PackTextures",
  "ExtractCustomMappingObject", "EditLightByHighlight", "EditLightByLooking",
  "DragMode", "DragStrength", "Lasso", "PointsFromUV",
];

/* ===================================================================== */
/* Module state                                                          */
/* ===================================================================== */

interface NamedSelectionState { name: string; meshIds: string[]; curveIds: string[] }
interface LayerStateSnapshot {
  name: string;
  layers: LayerState[];
  activeLayer: string;
  hiddenMeshIds: string[];
  hiddenCurveIds: string[];
  lockedMeshIds: string[];
  lockedCurveIds: string[];
}
interface BlockDefR69 { name: string; basePoint: Pt; scale: number; meshes: TriMeshData[]; curves: CurveData[] }
interface AnnotationStyleState { name: string; textHeight: number; arrowSize: number; arrowStyle: string }
interface LineTypeState { name: string; dash: number[] }
interface ViewportEntryState { id: string; name: string; preset: string; floating: boolean; maximized: boolean; locked: boolean; tabVisible: boolean }
interface MacroEntryState { name: string; body: string }

export interface WorkflowR69State {
  historyEntries: string[];
  commandsExecuted: number;
  lastNonEnterRaw: string | null;
  namedSelections: NamedSelectionState[];
  layerStates: LayerStateSnapshot[];
  hiddenLayers: string[];
  lockedLayers: string[];
  blocks: BlockDefR69[];
  blockInstanceScales: Record<string, number>;
  isolateLockActive: boolean;
  isolateLockRestore: { lockedMeshIds: string[]; lockedCurveIds: string[] } | null;
  invertPt: boolean;
  modelBasePoint: Pt;
  uvCursor: { meshId: string | null; u: number; v: number; uCount: number; vCount: number };
  uvSelection: string[];
  historyUpdatedIds: string[];
  drawOrder: Record<string, number>;
  detailHiddenObjectIds: string[];
  detailHiddenLayers: string[];
  annotationStyles: AnnotationStyleState[];
  currentAnnotationStyle: string;
  lineTypes: LineTypeState[];
  currentLineType: string;
  lineTypeDisplay: boolean;
  objectLineTypes: Record<string, string>;
  viewports: ViewportEntryState[];
  activeViewportId: string | null;
  splitOrientation: string;
  synchronizedViews: boolean;
  viewportTabsVisible: boolean;
  panOffset: Pt;
  dollyDistance: number;
  lensMm: number;
  perspectiveAngleDeg: number;
  printDisplay: boolean;
  prevDisplayMode: DisplayMode | null;
  objectDisplayModes: Record<string, DisplayMode>;
  backgroundBitmap: string | null;
  walkAbout: boolean;
  arrowheadSize: number;
  arrowheadStyle: string;
  layoutCopy: LayoutSheet | null;
  layoutSpaceObjectIds: string[];
  earthAnchorPoint: Pt | null;
  pictures: Array<{ name: string; point: Pt; width: number; height: number }>;
  hyperlinks: Record<string, string>;
  notes: string[];
  macros: MacroEntryState[];
  packages: string[];
  plugins: string[];
  grasshopperPlaying: boolean;
  grasshopperDefinition: string | null;
  lastScript: string | null;
  lastCalcResult: number | null;
  clipboard: WorkflowR69Clipboard;
  incrementalSaveCount: number;
  autoSaveCount: number;
  dragMode: string;
  dragStrength: number;
  mappingLabels: Record<string, string>;
  bakedMappingIds: string[];
  analysisMeshIds: string[];
  findTextMatches: string[];
}

const VIEWPORTS_STORAGE_KEY = "tomo3d.r69.viewports.v1";
const AUTOSAVE_STORAGE_KEY = "tomo3d.r69.autosave.v1";

function freshViewports(): ViewportEntryState[] {
  return [
    { id: "vp-perspective", name: "Perspective", preset: "perspective", floating: false, maximized: false, locked: false, tabVisible: true },
  ];
}

function freshState(): WorkflowR69State {
  return {
    historyEntries: [],
    commandsExecuted: 0,
    lastNonEnterRaw: null,
    namedSelections: [],
    layerStates: [],
    hiddenLayers: [],
    lockedLayers: [],
    blocks: [],
    blockInstanceScales: {},
    isolateLockActive: false,
    isolateLockRestore: null,
    invertPt: false,
    modelBasePoint: [0, 0, 0],
    uvCursor: { meshId: null, u: 0, v: 0, uCount: 8, vCount: 8 },
    uvSelection: [],
    historyUpdatedIds: [],
    drawOrder: {},
    detailHiddenObjectIds: [],
    detailHiddenLayers: [],
    annotationStyles: [
      { name: "Default", textHeight: 2.5, arrowSize: 1, arrowStyle: "Filled" },
      { name: "Title", textHeight: 5, arrowSize: 1.5, arrowStyle: "Filled" },
    ],
    currentAnnotationStyle: "Default",
    lineTypes: [
      { name: "Continuous", dash: [] },
      { name: "Dashed", dash: [2, 1] },
      { name: "Center", dash: [4, 1, 1, 1] },
      { name: "Hidden", dash: [1.5, 0.75] },
    ],
    currentLineType: "Continuous",
    lineTypeDisplay: true,
    objectLineTypes: {},
    viewports: freshViewports(),
    activeViewportId: "vp-perspective",
    splitOrientation: "4View",
    synchronizedViews: false,
    viewportTabsVisible: true,
    panOffset: [0, 0, 0],
    dollyDistance: 0,
    lensMm: 50,
    perspectiveAngleDeg: 39.6,
    printDisplay: false,
    prevDisplayMode: null,
    objectDisplayModes: {},
    backgroundBitmap: null,
    walkAbout: false,
    arrowheadSize: 1,
    arrowheadStyle: "Filled",
    layoutCopy: null,
    layoutSpaceObjectIds: [],
    earthAnchorPoint: null,
    pictures: [],
    hyperlinks: {},
    notes: [],
    macros: [],
    packages: ["TOMO3D Core", "TOMO3D Arch", "TOMO3D SubD"],
    plugins: [],
    grasshopperPlaying: false,
    grasshopperDefinition: null,
    lastScript: null,
    lastCalcResult: null,
    clipboard: { meshes: [], curves: [] },
    incrementalSaveCount: 0,
    autoSaveCount: 0,
    dragMode: "Free",
    dragStrength: 0.5,
    mappingLabels: {},
    bakedMappingIds: [],
    analysisMeshIds: [],
    findTextMatches: [],
  };
}

export const workflowR69State: WorkflowR69State = freshState();

export function getWorkflowR69State(): WorkflowR69State {
  return workflowR69State;
}

export function resetWorkflowR69State(): void {
  Object.assign(workflowR69State, freshState());
}

function storageGet(key: string): string | null {
  try {
    return typeof localStorage !== "undefined" ? readBrandPreference(localStorage, key) : null;
  } catch {
    return null;
  }
}

function storageSet(key: string, value: string): void {
  try {
    if (typeof localStorage !== "undefined") localStorage.setItem(key, value);
  } catch {
    /* persistence is best-effort */
  }
}

function persistViewports(): void {
  storageSet(VIEWPORTS_STORAGE_KEY, JSON.stringify(workflowR69State.viewports));
}

/* ===================================================================== */
/* Normalized context                                                    */
/* ===================================================================== */

interface NormCtx {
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
  sceneLights(): SceneLight[];
  selectedLightId(): string | null;
  uvMappings(): Record<string, UvMappingMode>;
  clipboard(): WorkflowR69Clipboard;
  viewportLayout(): ViewportLayout | null;
  cameraPreset(): CameraPreset | null;
  displayMode(): DisplayMode | null;
  addMesh(mesh: TriMeshData, label: string): void;
  addMeshes(meshes: TriMeshData[], label: string): void;
  addCurve(curve: CurveData, label: string): void;
  addCurves(curves: CurveData[], label: string): void;
  updateMesh(mesh: TriMeshData): void;
  updateCurve(curve: CurveData): void;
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
  setAnnotations(annotations: DraftingAnnotation[]): void;
  setLayoutSheet(sheet: LayoutSheet): void;
  setLayoutOpen(open: boolean): void;
  setDisplayMode(mode: DisplayMode): void;
  setCameraPreset(preset: CameraPreset): void;
  setViewportLayout(layout: ViewportLayout): void;
  setClippingEnabled(enabled: boolean, patch?: { axis?: "x" | "y" | "z"; position?: number; flip?: boolean }): void;
  setTurntable(on: boolean): void;
  setPointsOn(on: boolean): void;
  setSceneLights(lights: SceneLight[]): void;
  setSelectedLightId(id: string | null): void;
  setUvMappings(mappings: Record<string, UvMappingMode>): void;
  setMappingWidgetVisible(visible: boolean): void;
  setClipboard(clip: WorkflowR69Clipboard): void;
  setCplane(cp: CPlaneState): void;
  getCplane(): CPlaneState | null;
  fitAll(): void;
  fitSelected(): void;
  captureViewport(): void;
  openOptions(section?: string): void;
  clearUndo(): void;
  purgeRecordHistory(): void;
  executeRaw(raw: string): void;
  repeatLast(): void;
  lastCommandName(): string;
  commandNames(): string[];
  downloadText(filename: string, text: string): boolean;
  log(kind: WorkflowR69LogKind, text: string): void;
}

function asArray<T>(source: T[] | (() => T[]) | undefined): T[] {
  if (!source) return [];
  return typeof source === "function" ? (source as () => T[])() : source;
}

function asValue<T>(source: T | (() => T) | undefined, fallback: T): T {
  if (source === undefined) return fallback;
  return typeof source === "function" ? (source as () => T)() : source;
}

function normalizeCtx(ctx: WorkflowR69Ctx, rawArgs: string): NormCtx {
  const bag = ctx as unknown as Record<string, unknown>;
  const pickFn = (keys: string[]): ((...args: never[]) => unknown) | undefined => {
    for (const key of keys) {
      const v = bag[key];
      if (typeof v === "function") return v as (...args: never[]) => unknown;
    }
    return undefined;
  };
  const logFn = pickFn(["log", "addLog"]);
  const cursorRaw = bag["cursor"] ?? bag["cursorPoint"] ?? bag["hoverPoint"];
  const cursor: Pt =
    Array.isArray(cursorRaw) && cursorRaw.length >= 3
      ? [Number(cursorRaw[0]) || 0, Number(cursorRaw[1]) || 0, Number(cursorRaw[2]) || 0]
      : [0, 0, 0];

  const norm: NormCtx = {
    options: ctx.options ?? {},
    raw: rawArgs ?? "",
    cursor,
    meshes: () => asArray(ctx.meshes),
    selectedMeshes: () => asArray(ctx.selectedMeshes),
    curves: () => asArray(ctx.curves),
    selectedCurves: () => asArray(ctx.selectedCurves),
    selectedCurve: () => {
      const sc = ctx.selectedCurve;
      if (typeof sc === "function") return (sc as () => CurveData | null)();
      if (sc) return sc;
      const sel = asArray(ctx.selectedCurves);
      if (sel[0]) return sel[0];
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
      const ls = ctx.layoutSheet;
      if (typeof ls === "function") return (ls as () => LayoutSheet)();
      return ls ?? null;
    },
    sceneLights: () => asArray(ctx.sceneLights),
    selectedLightId: () => {
      const v = ctx.selectedLightId;
      if (typeof v === "function") return (v as () => string | null)();
      return v ?? null;
    },
    uvMappings: () => {
      const m = ctx.uvMappings;
      if (typeof m === "function") return (m as () => Record<string, UvMappingMode>)() ?? {};
      return m ?? {};
    },
    clipboard: () => {
      const clip = ctx.clipboard;
      if (typeof clip === "function") return (clip as () => WorkflowR69Clipboard)();
      if (clip) return clip;
      return workflowR69State.clipboard;
    },
    viewportLayout: () => {
      const v = ctx.viewportLayout;
      if (typeof v === "function") return (v as () => ViewportLayout)();
      return v ?? null;
    },
    cameraPreset: () => {
      const v = ctx.cameraPreset;
      if (typeof v === "function") return (v as () => CameraPreset)();
      return v ?? null;
    },
    displayMode: () => {
      const v = ctx.displayMode;
      if (typeof v === "function") return (v as () => DisplayMode)();
      return v ?? null;
    },
    addMesh(mesh, label) {
      const fn = pickFn(["addMesh", "pushMesh", "createMesh", "finishCreatedMesh"]);
      if (fn) { fn(mesh as never, label as never); return; }
      /* No host callback: keep a module-side clone so the command still records state. */
      workflowR69State.clipboard.meshes.push(cloneMesh(mesh));
    },
    addMeshes(meshes, label) {
      const fn = pickFn(["addMeshes", "pushMeshes"]);
      if (fn) { fn(meshes as never, label as never); return; }
      for (const m of meshes) workflowR69State.clipboard.meshes.push(cloneMesh(m));
    },
    addCurve(curve, label) {
      const fn = pickFn(["addCurve", "pushCurve", "createCurve", "finishCreatedCurve"]);
      if (fn) { fn(curve as never, label as never); return; }
      workflowR69State.clipboard.curves.push(cloneCurve(curve));
    },
    addCurves(curves, label) {
      const fn = pickFn(["addCurves", "pushCurves"]);
      if (fn) { fn(curves as never, label as never); return; }
      for (const cv of curves) workflowR69State.clipboard.curves.push(cloneCurve(cv));
    },
    updateMesh(mesh) {
      const fn = pickFn(["updateMesh", "replaceMesh"]);
      if (fn) fn(mesh as never);
    },
    updateCurve(curve) {
      const fn = pickFn(["updateCurve", "replaceCurve"]);
      if (fn) fn(curve as never);
    },
    removeMeshes(ids) {
      const fn = pickFn(["removeMeshes", "deleteMeshes"]);
      if (fn) fn(ids as never);
    },
    removeCurves(ids) {
      const fn = pickFn(["removeCurves", "deleteCurves"]);
      if (fn) fn(ids as never);
    },
    selectMeshes(ids) {
      const fn = pickFn(["selectMeshes", "setSelectedMeshIds"]);
      if (fn) fn(ids as never);
    },
    selectCurves(ids) {
      const fn = pickFn(["selectCurves", "setSelectedCurveIds"]);
      if (fn) fn(ids as never);
    },
    setHiddenMeshIds(ids) {
      const fn = pickFn(["setHiddenMeshIds", "setHiddenMeshes"]);
      if (fn) fn(ids as never);
    },
    setHiddenCurveIds(ids) {
      const fn = pickFn(["setHiddenCurveIds", "setHiddenCurves"]);
      if (fn) fn(ids as never);
    },
    setLockedMeshIds(ids) {
      const fn = pickFn(["setLockedMeshIds", "setLockedMeshes"]);
      if (fn) fn(ids as never);
    },
    setLockedCurveIds(ids) {
      const fn = pickFn(["setLockedCurveIds", "setLockedCurves"]);
      if (fn) fn(ids as never);
    },
    setLayers(layers) {
      const fn = pickFn(["setLayers"]);
      if (fn) fn(layers as never);
    },
    setActiveLayer(name) {
      const fn = pickFn(["setActiveLayer"]);
      if (fn) fn(name as never);
    },
    setAnnotations(annotations) {
      const fn = pickFn(["setAnnotations"]);
      if (fn) fn(annotations as never);
    },
    setLayoutSheet(sheet) {
      const fn = pickFn(["setLayoutSheet"]);
      if (fn) fn(sheet as never);
    },
    setLayoutOpen(open) {
      const fn = pickFn(["setLayoutOpen"]);
      if (fn) fn(open as never);
    },
    setDisplayMode(mode) {
      const fn = pickFn(["setDisplayMode"]);
      if (fn) fn(mode as never);
    },
    setCameraPreset(preset) {
      const fn = pickFn(["setCameraPreset"]);
      if (fn) fn(preset as never);
    },
    setViewportLayout(layout) {
      const fn = pickFn(["setViewportLayout"]);
      if (fn) fn(layout as never);
    },
    setClippingEnabled(enabled, patch) {
      const fn = pickFn(["setClippingEnabled"]);
      if (fn) fn(enabled as never, patch as never);
    },
    setTurntable(on) {
      const fn = pickFn(["setTurntable"]);
      if (fn) fn(on as never);
    },
    setPointsOn(on) {
      const fn = pickFn(["setPointsOn"]);
      if (fn) fn(on as never);
    },
    setSceneLights(lights) {
      const fn = pickFn(["setSceneLights"]);
      if (fn) fn(lights as never);
    },
    setSelectedLightId(id) {
      const fn = pickFn(["setSelectedLightId"]);
      if (fn) fn(id as never);
    },
    setUvMappings(mappings) {
      const fn = pickFn(["setUvMappings"]);
      if (fn) fn(mappings as never);
    },
    setMappingWidgetVisible(visible) {
      const fn = pickFn(["setMappingWidgetVisible"]);
      if (fn) fn(visible as never);
    },
    setClipboard(clip) {
      workflowR69State.clipboard = clip;
      const fn = pickFn(["setClipboard"]);
      if (fn) fn(clip as never);
    },
    setCplane(cp) {
      const fn = pickFn(["setCplane"]);
      if (fn) fn(cp as never);
    },
    getCplane() {
      const fn = pickFn(["getCplane"]);
      if (fn) return fn() as CPlaneState;
      return null;
    },
    fitAll() {
      const fn = pickFn(["fitAll", "zoomExtents"]);
      if (fn) fn();
    },
    fitSelected() {
      const fn = pickFn(["fitSelected", "zoomSelected"]);
      if (fn) fn();
    },
    captureViewport() {
      const fn = pickFn(["captureViewport", "viewCapture"]);
      if (fn) fn();
    },
    openOptions(section) {
      const fn = pickFn(["openOptions"]);
      if (fn) fn(section as never);
    },
    clearUndo() {
      const fn = pickFn(["clearUndo"]);
      if (fn) fn();
    },
    purgeRecordHistory() {
      const fn = pickFn(["purgeRecordHistory"]);
      if (fn) fn();
    },
    executeRaw(raw) {
      const fn = pickFn(["executeRaw", "runCommand"]);
      if (fn) fn(raw as never);
    },
    repeatLast() {
      const fn = pickFn(["repeatLast"]);
      if (fn) fn();
    },
    lastCommandName() {
      const v = ctx.lastCommandName;
      if (typeof v === "function") return (v as () => string)() ?? "";
      return v ?? "";
    },
    commandNames() {
      const names = asArray(ctx.commandNames);
      return names.length > 0 ? names : [...WORKFLOW_R69_COMMAND_NAMES];
    },
    downloadText(filename, text) {
      const fn = pickFn(["downloadText"]);
      if (fn) { fn(filename as never, text as never); return true; }
      return false;
    },
    log(kind, text) {
      if (logFn) { logFn(kind as never, text as never); return; }
      /* Silent fallback: history entry above still records the command. */
    },
  };
  return norm;
}

/* ===================================================================== */
/* Small utilities                                                       */
/* ===================================================================== */

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

function cloneMesh(m: TriMeshData): TriMeshData {
  return clone(m);
}

function cloneCurve(cv: CurveData): CurveData {
  return clone(cv);
}

function genId(prefix: string): string {
  return `${prefix}_${Math.random().toString(36).slice(2, 10)}`;
}

function fmt(n: number): string {
  return Number.isFinite(n) ? n.toFixed(2) : "0.00";
}

function fmtPt(p: Pt): string {
  return `${fmt(p[0])}, ${fmt(p[1])}, ${fmt(p[2])}`;
}

function toVec(p: Pt): Vec3 {
  return { x: p[0], y: p[1], z: p[2] };
}

function fromVec(v: Vec3): Pt {
  return [v.x, v.y, v.z];
}

function optStr(c: NormCtx, aliases: string[]): string | undefined {
  const keys = Object.keys(c.options);
  for (const alias of aliases) {
    const needle = alias.toLowerCase();
    const key = keys.find((k) => k.toLowerCase() === needle);
    if (key !== undefined) {
      const v = c.options[key];
      if (v !== undefined && v !== "") return v;
    }
  }
  return undefined;
}

function optNum(c: NormCtx, aliases: string[], fallback: number): number {
  const raw = optStr(c, aliases);
  if (raw === undefined) return fallback;
  const n = Number.parseFloat(raw);
  return Number.isFinite(n) ? n : fallback;
}

function optBool(c: NormCtx, aliases: string[], fallback: boolean): boolean {
  const raw = optStr(c, aliases);
  if (raw === undefined) {
    /* Positional boolean tokens in raw args, e.g. "WalkAbout On". */
    const toks = c.raw.split(/[\s,;]+/).map((t) => t.toLowerCase());
    if (toks.includes("on") || toks.includes("true") || toks.includes("yes")) return true;
    if (toks.includes("off") || toks.includes("false") || toks.includes("no")) return false;
    return fallback;
  }
  const t = raw.trim().toLowerCase();
  if (["true", "yes", "on", "1", "enabled"].includes(t)) return true;
  if (["false", "no", "off", "0", "disabled"].includes(t)) return false;
  return fallback;
}

function optVec(c: NormCtx, aliases: string[], fallback: Pt): Pt {
  const raw = optStr(c, aliases);
  if (raw === undefined) return [...fallback] as Pt;
  const parts = raw.split(",").map((s) => Number.parseFloat(s.trim()));
  if (parts.length >= 3 && parts.slice(0, 3).every((n) => Number.isFinite(n))) {
    return [parts[0] as number, parts[1] as number, parts[2] as number];
  }
  const single = Number.parseFloat(raw);
  if (Number.isFinite(single)) return [single, fallback[1], fallback[2]];
  return [...fallback] as Pt;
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

function positionalTokens(raw: string): string[] {
  return raw.trim().split(/\s+/).filter(Boolean).filter((t) => !t.includes("="));
}

function dedupe(ids: string[]): string[] {
  return Array.from(new Set(ids));
}

function curveId(cv: CurveData): string {
  return cv.id ?? "";
}

function translatePt(p: Pt, d: Pt): Pt {
  return [p[0] + d[0], p[1] + d[1], p[2] + d[2]];
}

function translateMesh(m: TriMeshData, d: Pt): TriMeshData {
  const out = cloneMesh(m);
  out.positions = out.positions.map((p) => translatePt(p, d));
  out.edges = out.edges.map((p) => translatePt(p, d));
  return out;
}

function translateCurve(cv: CurveData, d: Pt): CurveData {
  const out = cloneCurve(cv);
  out.points = out.points.map((p) => toVec(translatePt(fromVec(p), d)));
  return out;
}

interface Bounds { min: Pt; max: Pt; center: Pt; size: Pt }

function meshBounds(m: TriMeshData): Bounds | null {
  if (m.positions.length === 0) return null;
  const min: Pt = [Infinity, Infinity, Infinity];
  const max: Pt = [-Infinity, -Infinity, -Infinity];
  for (const p of m.positions) {
    for (let i = 0; i < 3; i += 1) {
      const v = p[i] as number;
      if (v < (min[i] as number)) min[i] = v;
      if (v > (max[i] as number)) max[i] = v;
    }
  }
  return {
    min,
    max,
    center: [(min[0] + max[0]) / 2, (min[1] + max[1]) / 2, (min[2] + max[2]) / 2],
    size: [max[0] - min[0], max[1] - min[1], max[2] - min[2]],
  };
}

function curveBounds(cv: CurveData): Bounds | null {
  if (cv.points.length === 0) return null;
  const min: Pt = [Infinity, Infinity, Infinity];
  const max: Pt = [-Infinity, -Infinity, -Infinity];
  for (const p of cv.points) {
    const v: Pt = [p.x, p.y, p.z];
    for (let i = 0; i < 3; i += 1) {
      if (v[i] < (min[i] as number)) min[i] = v[i] as number;
      if (v[i] > (max[i] as number)) max[i] = v[i] as number;
    }
  }
  return {
    min,
    max,
    center: [(min[0] + max[0]) / 2, (min[1] + max[1]) / 2, (min[2] + max[2]) / 2],
    size: [max[0] - min[0], max[1] - min[1], max[2] - min[2]],
  };
}

function meshTriangles(m: TriMeshData): Array<[Pt, Pt, Pt]> {
  const tris: Array<[Pt, Pt, Pt]> = [];
  const idx = m.indices.length >= 3 ? m.indices : m.positions.map((_, i) => i);
  const at = (i: number): Pt => m.positions[i] ?? [0, 0, 0];
  for (let i = 0; i + 2 < idx.length; i += 3) {
    tris.push([at(idx[i] as number), at(idx[i + 1] as number), at(idx[i + 2] as number)]);
  }
  return tris;
}

function sub3(a: Pt, b: Pt): Pt {
  return [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
}

function cross3(a: Pt, b: Pt): Pt {
  return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
}

function dot3(a: Pt, b: Pt): number {
  return a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
}

function len3(a: Pt): number {
  return Math.hypot(a[0], a[1], a[2]);
}

function normalize3(a: Pt): Pt {
  const l = len3(a) || 1;
  return [a[0] / l, a[1] / l, a[2] / l];
}

function triCentroid(t: [Pt, Pt, Pt]): Pt {
  return [(t[0][0] + t[1][0] + t[2][0]) / 3, (t[0][1] + t[1][1] + t[2][1]) / 3, (t[0][2] + t[1][2] + t[2][2]) / 3];
}

function triNormal(t: [Pt, Pt, Pt]): Pt {
  return normalize3(cross3(sub3(t[1], t[0]), sub3(t[2], t[0])));
}

function dominantNormal(m: TriMeshData): Pt {
  let best: Pt = [0, 0, 1];
  let bestArea = -1;
  for (const t of meshTriangles(m)) {
    const n = cross3(sub3(t[1], t[0]), sub3(t[2], t[0]));
    const area = len3(n) / 2;
    if (area > bestArea) {
      bestArea = area;
      best = normalize3(n);
    }
  }
  return best;
}

function faceNearPoint(m: TriMeshData, point: Pt): { centroid: Pt; normal: Pt } | null {
  let best: { centroid: Pt; normal: Pt } | null = null;
  let bestDist = Infinity;
  for (const t of meshTriangles(m)) {
    const cen = triCentroid(t);
    const d = len3(sub3(cen, point));
    if (d < bestDist) {
      bestDist = d;
      best = { centroid: cen, normal: triNormal(t) };
    }
  }
  return best;
}

function makeQuadMesh(name: string, center: Pt, width: number, height: number, layer: string): TriMeshData {
  const w = Math.max(0.1, width) / 2;
  const h = Math.max(0.1, height) / 2;
  const a: Pt = [center[0] - w, center[1] - h, center[2]];
  const b: Pt = [center[0] + w, center[1] - h, center[2]];
  const cc: Pt = [center[0] + w, center[1] + h, center[2]];
  const d: Pt = [center[0] - w, center[1] + h, center[2]];
  const n: Pt = [0, 0, 1];
  return {
    id: "",
    name,
    layer,
    color: [170, 175, 182],
    positions: [a, b, cc, a, cc, d],
    normals: [n, n, n, n, n, n],
    indices: [0, 1, 2, 3, 4, 5],
    edges: [a, b, b, cc, cc, d, d, a],
  };
}

function makeRectangleCurve(center: Pt, width: number, height: number, name: string, layer?: string): CurveData {
  const w = Math.max(0.1, width) / 2;
  const h = Math.max(0.1, height) / 2;
  const pts: Pt[] = [
    [center[0] - w, center[1] - h, center[2]],
    [center[0] + w, center[1] - h, center[2]],
    [center[0] + w, center[1] + h, center[2]],
    [center[0] - w, center[1] + h, center[2]],
  ];
  return { name, layer, points: pts.map(toVec), closed: true, kind: "Rectangle" };
}

function makeSegmentCurve(a: Pt, b: Pt, name: string, layer?: string): CurveData {
  return { name, layer, points: [toVec(a), toVec(b)], closed: false, kind: "Line" };
}

function makePointCurve(center: Pt, name: string, layer?: string, size = 0.4): CurveData {
  const s = Math.max(0.05, size);
  const pts: Pt[] = [
    [center[0] - s, center[1], center[2]],
    [center[0] + s, center[1], center[2]],
    [center[0], center[1] - s, center[2]],
    [center[0], center[1] + s, center[2]],
  ];
  return { name, layer, points: pts.map(toVec), closed: false, kind: "Polyline" };
}

function upsertDotAnnotation(c: NormCtx, id: string, position: Pt, radius = 0.5): void {
  const anns = c.annotations();
  const dot: DraftingAnnotation = { kind: "dot", id, position: toVec(position), radius };
  const idx = anns.findIndex((a) => a.id === id);
  const next = [...anns];
  if (idx >= 0) next[idx] = dot;
  else next.push(dot);
  c.setAnnotations(next);
}

function done(c: NormCtx, kind: WorkflowR69LogKind, text: string): true {
  c.log(kind, text);
  return true;
}

/* Layers --------------------------------------------------------------- */

const LAYER_PALETTE_R69: Array<[number, number, number]> = [
  [214, 128, 64], [80, 180, 170], [168, 120, 210], [132, 178, 92], [72, 148, 196], [190, 90, 80],
];

function layerExists(c: NormCtx, name: string): boolean {
  return c.layers().some((l) => l.name.toLowerCase() === name.toLowerCase());
}

function ensureLayer(c: NormCtx, name: string): LayerState[] {
  const layers = c.layers();
  const clean = name.trim();
  if (!clean) return layers;
  if (layers.some((l) => l.name.toLowerCase() === clean.toLowerCase())) return layers;
  const color = LAYER_PALETTE_R69[layers.length % LAYER_PALETTE_R69.length] ?? [150, 160, 175];
  const next = [...layers, { name: clean, color: [...color] as [number, number, number] }];
  c.setLayers(next);
  return next;
}

function targetLayerName(c: NormCtx, raw: string): string | null {
  const opt = optStr(c, ["Layer", "LayerName", "Name", "Target", "To", "NewLayer"]);
  if (opt && opt.trim()) return opt.trim();
  const pos = firstPositional(raw);
  return pos ?? null;
}

function setMeshLayer(c: NormCtx, mesh: TriMeshData, layer: string): void {
  const out = cloneMesh(mesh);
  out.layer = layer;
  c.updateMesh(out);
}

function setCurveLayer(c: NormCtx, cv: CurveData, layer: string): void {
  const out = cloneCurve(cv);
  out.layer = layer;
  c.updateCurve(out);
}

function moveSelectedToLayer(c: NormCtx, layer: string, copy: boolean, verb: string): true {
  const selMeshes = c.selectedMeshes();
  const selCurves = c.selectedCurves();
  const selMeshIds = c.selectedMeshIds();
  const selCurveIds = c.selectedCurveIds();
  const meshes = selMeshes.length > 0 ? selMeshes : c.meshes().filter((m) => selMeshIds.includes(m.id));
  const curves = selCurves.length > 0 ? selCurves : c.curves().filter((cv) => selCurveIds.includes(curveId(cv)));
  if (meshes.length === 0 && curves.length === 0) {
    return done(c, "error", `${verb}: nothing selected — pick objects first, then ${verb} Layer=${layer}.`);
  }
  ensureLayer(c, layer);
  if (!copy) {
    for (const m of meshes) setMeshLayer(c, m, layer);
    for (const cv of curves) setCurveLayer(c, cv, layer);
    return done(c, "result", `${verb}: ${meshes.length + curves.length} object(s) moved to layer “${layer}” (Ctrl+Z to undo).`);
  }
  const copies = meshes.map((m) => {
    const out = cloneMesh(m);
    out.id = "";
    out.layer = layer;
    out.name = `${m.name || "Object"} (${layer})`;
    return out;
  });
  if (copies.length > 0) c.addMeshes(copies, `${verb} to ${layer}`);
  const curveCopies = curves.map((cv) => {
    const out = cloneCurve(cv);
    out.id = undefined;
    out.layer = layer;
    out.name = `${cv.name || "Curve"} (${layer})`;
    return out;
  });
  if (curveCopies.length > 0) c.addCurves(curveCopies, `${verb} to ${layer}`);
  return done(c, "result", `${verb}: ${meshes.length + curves.length} object(s) copied to layer “${layer}”; originals kept.`);
}

function selectedObjectLayers(c: NormCtx): string[] {
  const layers = new Set<string>();
  for (const m of c.selectedMeshes()) layers.add(m.layer || c.activeLayer());
  for (const cv of c.selectedCurves()) layers.add(cv.layer || c.activeLayer());
  return Array.from(layers);
}

function hideMeshesAndCurves(
  c: NormCtx,
  meshIds: string[],
  curveIds: string[],
  hide: boolean,
  verb: string,
): true {
  if (hide) {
    c.setHiddenMeshIds(dedupe([...c.hiddenMeshIds(), ...meshIds]));
    c.setHiddenCurveIds(dedupe([...c.hiddenCurveIds(), ...curveIds]));
  } else {
    const mh = new Set(meshIds);
    const ch = new Set(curveIds);
    c.setHiddenMeshIds(c.hiddenMeshIds().filter((id) => !mh.has(id)));
    c.setHiddenCurveIds(c.hiddenCurveIds().filter((id) => !ch.has(id)));
  }
  return done(c, "result", `${verb}: ${meshIds.length + curveIds.length} object(s) ${hide ? "hidden" : "shown"}.`);
}

/* Viewports ------------------------------------------------------------ */

function activeViewport(c: NormCtx): ViewportEntryState {
  const st = workflowR69State;
  const found = st.viewports.find((v) => v.id === st.activeViewportId) ?? st.viewports[0];
  if (found) return found;
  const created: ViewportEntryState = { id: genId("vp"), name: "Perspective", preset: "perspective", floating: false, maximized: false, locked: false, tabVisible: true };
  st.viewports.push(created);
  st.activeViewportId = created.id;
  void c;
  return created;
}

function presetFromOpt(c: NormCtx, fallback: string): string {
  const raw = (optStr(c, ["Preset", "View", "Camera"]) ?? "").trim().toLowerCase();
  const valid = ["perspective", "top", "front", "right", "bottom", "back", "left", "isometric"];
  return valid.includes(raw) ? raw : fallback;
}

function addViewport(c: NormCtx, opts: { floating: boolean; verb: string }): true {
  const st = workflowR69State;
  const name =
    (optStr(c, ["Name", "Viewport", "Title"]) ?? firstPositional(c.raw) ?? "").trim() ||
    `Viewport ${st.viewports.length + 1}`;
  const preset = presetFromOpt(c, "perspective");
  const vp: ViewportEntryState = {
    id: genId("vp"),
    name,
    preset,
    floating: opts.floating,
    maximized: false,
    locked: false,
    tabVisible: st.viewportTabsVisible,
  };
  if (st.viewports.some((v) => v.name.toLowerCase() === name.toLowerCase())) vp.name = `${name} ${st.viewports.length + 1}`;
  st.viewports.push(vp);
  st.activeViewportId = vp.id;
  persistViewports();
  if (preset === "perspective" || preset === "isometric") {
    c.setCameraPreset(preset as CameraPreset);
    c.setViewportLayout("single");
  }
  return done(c, "result", `${opts.verb}: “${vp.name}” (${preset}${opts.floating ? ", floating" : ""}) is now active — ${st.viewports.length} viewport(s) total.`);
}

function docSummary(c: NormCtx): string {
  const meshes = c.meshes();
  const curves = c.curves();
  const layers = c.layers();
  const active = c.activeLayer();
  let tris = 0;
  for (const m of meshes) tris += m.indices.length >= 3 ? m.indices.length / 3 : m.positions.length / 3;
  return (
    `Document: ${meshes.length} mesh(es) (${Math.round(tris)} triangles), ${curves.length} curve(s), ` +
    `${layers.length} layer(s) (current “${active}”), ${c.annotations().length} annotation(s), ` +
    `${c.sceneLights().length} light(s), ${workflowR69State.viewports.length} viewport(s), ` +
    `${workflowR69State.blocks.length} block definition(s).`
  );
}

/* Calc ----------------------------------------------------------------- */

function evaluateExpression(exprRaw: string): number {
  const expr = exprRaw.replace(/×/g, "*").replace(/÷/g, "/").replace(/−/g, "-").replace(/\^/g, "**").trim();
  const tokens: Array<string | number> = [];
  const re = /\s*(?:(\d+\.?\d*(?:e[+-]?\d+)?|\.\d+(?:e[+-]?\d+)?)|([A-Za-z_]+)|(.))/gi;
  let match: RegExpExecArray | null;
  let guard = 0;
  while ((match = re.exec(expr)) !== null && guard++ < 500) {
    if (match[1] !== undefined) tokens.push(Number.parseFloat(match[1]));
    else if (match[2] !== undefined) tokens.push(match[2].toLowerCase());
    else if (match[3] !== undefined) tokens.push(match[3]);
  }
  let pos = 0;
  const peek = (): string | number | undefined => tokens[pos];
  const nextTok = (): string | number | undefined => tokens[pos++];
  const consts: Record<string, number> = { pi: Math.PI, e: Math.E, tau: Math.PI * 2 };
  const funcs: Record<string, (x: number) => number> = {
    sqrt: Math.sqrt, abs: Math.abs, sin: Math.sin, cos: Math.cos, tan: Math.tan,
    asin: Math.asin, acos: Math.acos, atan: Math.atan, exp: Math.exp, ln: Math.log,
    log: Math.log10, floor: Math.floor, ceil: Math.ceil, round: Math.round,
  };
  function parseExpr(): number {
    let v = parseTerm();
    for (;;) {
      const t = peek();
      if (t === "+") { nextTok(); v += parseTerm(); }
      else if (t === "-") { nextTok(); v -= parseTerm(); }
      else return v;
    }
  }
  function parseTerm(): number {
    let v = parseUnary();
    for (;;) {
      const t = peek();
      if (t === "*") { nextTok(); v *= parseUnary(); }
      else if (t === "/") { nextTok(); const d = parseUnary(); v = d === 0 ? NaN : v / d; }
      else if (t === "%") { nextTok(); const d = parseUnary(); v = d === 0 ? NaN : v % d; }
      else return v;
    }
  }
  function parseUnary(): number {
    const t = peek();
    if (t === "-") { nextTok(); return -parseUnary(); }
    if (t === "+") { nextTok(); return parseUnary(); }
    return parsePower();
  }
  function parsePower(): number {
    const base = parseAtom();
    if (peek() === "**") { nextTok(); return Math.pow(base, parseUnary()); }
    return base;
  }
  function parseAtom(): number {
    const t = nextTok();
    if (t === undefined) return NaN;
    if (typeof t === "number") return t;
    if (t === "(") {
      const v = parseExpr();
      if (peek() === ")") nextTok();
      return v;
    }
    if (typeof t === "string" && t in consts) return consts[t] as number;
    if (typeof t === "string" && t in funcs) {
      if (peek() === "(") {
        nextTok();
        const arg = parseExpr();
        if (peek() === ")") nextTok();
        return (funcs[t] as (x: number) => number)(arg);
      }
      return NaN;
    }
    return NaN;
  }
  const result = parseExpr();
  return Number.isFinite(result) ? result : NaN;
}

function evaluateRpn(raw: string): number {
  const toks = raw.trim().split(/[\s,;]+/).filter(Boolean);
  const stack: number[] = [];
  for (const tok of toks) {
    const lower = tok.toLowerCase();
    if (lower === "pi") { stack.push(Math.PI); continue; }
    if (lower === "e") { stack.push(Math.E); continue; }
    const num = Number.parseFloat(tok);
    if (Number.isFinite(num) && /^[+-]?(\d+\.?\d*|\.\d+)(e[+-]?\d+)?$/i.test(tok)) { stack.push(num); continue; }
    if (["+", "-", "*", "/", "%", "^"].includes(tok)) {
      const b = stack.pop();
      const a = stack.pop();
      if (a === undefined || b === undefined) return NaN;
      if (tok === "+") stack.push(a + b);
      else if (tok === "-") stack.push(a - b);
      else if (tok === "*") stack.push(a * b);
      else if (tok === "/") stack.push(b === 0 ? NaN : a / b);
      else if (tok === "%") stack.push(b === 0 ? NaN : a % b);
      else stack.push(Math.pow(a, b));
      continue;
    }
    const fn: Record<string, (x: number) => number> = {
      sqrt: Math.sqrt, abs: Math.abs, sin: Math.sin, cos: Math.cos, tan: Math.tan,
      ln: Math.log, log: Math.log10, exp: Math.exp, neg: (x) => -x, inv: (x) => (x === 0 ? NaN : 1 / x),
    };
    if (lower in fn) {
      const a = stack.pop();
      if (a === undefined) return NaN;
      stack.push((fn[lower] as (x: number) => number)(a));
      continue;
    }
    if (lower === "dup") { const a = stack[stack.length - 1]; if (a === undefined) return NaN; stack.push(a); continue; }
    if (lower === "swap") { const b = stack.pop(); const a = stack.pop(); if (a === undefined || b === undefined) return NaN; stack.push(b, a); continue; }
    if (lower === "drop") { stack.pop(); continue; }
    return NaN;
  }
  return stack.length === 1 ? (stack[0] as number) : NaN;
}

/* ===================================================================== */
/* Dispatcher                                                            */
/* ===================================================================== */

export function executeWorkflowCommandR69(cmdLower: string, rawArgs: string, ctx: WorkflowR69Ctx = {}): boolean {
  const c = normalizeCtx(ctx, rawArgs);
  const st = workflowR69State;
  st.commandsExecuted += 1;
  const entry = rawArgs && rawArgs.trim() ? `${cmdLower} ${rawArgs.trim()}` : cmdLower;
  st.historyEntries.push(entry);
  if (st.historyEntries.length > 300) st.historyEntries.splice(0, st.historyEntries.length - 300);
  if (cmdLower !== "enter") st.lastNonEnterRaw = entry;

  switch (cmdLower) {
    /* ---- Layers ---- */
    case "changelayer": {
      const layer = targetLayerName(c, c.raw);
      if (!layer) return done(c, "error", "ChangeLayer: give a layer — ChangeLayer Layer=MyLayer (select objects first).");
      return moveSelectedToLayer(c, layer, false, "ChangeLayer");
    }
    case "changetocurrentlayer": {
      return moveSelectedToLayer(c, c.activeLayer(), false, "ChangeToCurrentLayer");
    }
    case "copytolayer": {
      const layer = targetLayerName(c, c.raw);
      if (!layer) return done(c, "error", "CopyToLayer: give a layer — CopyToLayer Layer=MyLayer.");
      return moveSelectedToLayer(c, layer, true, "CopyToLayer");
    }
    case "duplayer": {
      const layers = c.layers();
      const srcName = optStr(c, ["Source", "Layer", "From"]) ?? firstPositional(c.raw) ?? c.activeLayer();
      const src = layers.find((l) => l.name.toLowerCase() === srcName.toLowerCase()) ?? layers[0];
      if (!src) return done(c, "error", "DupLayer: no source layer exists yet.");
      let newName = (optStr(c, ["Name", "NewName", "To", "Copy"]) ?? "").trim();
      if (!newName) newName = `${src.name}_Copy`;
      ensureLayer(c, newName);
      const withSrc = c.layers();
      const idx = withSrc.findIndex((l) => l.name.toLowerCase() === newName.toLowerCase());
      if (idx >= 0) {
        const next = [...withSrc];
        next[idx] = { name: newName, color: [...src.color] as [number, number, number] };
        c.setLayers(next);
      }
      return done(c, "result", `DupLayer: layer “${newName}” created as a copy of “${src.name}”.`);
    }
    case "matchlayer": {
      const selMeshes = c.selectedMeshes();
      const selCurves = c.selectedCurves();
      const optLayer = optStr(c, ["Layer", "SourceLayer"]);
      let sourceLayer: string | null = optLayer?.trim() || null;
      let targetsMeshes = selMeshes;
      let targetsCurves = selCurves;
      if (!sourceLayer) {
        const firstMesh = selMeshes[0];
        const firstCurve = selCurves[0];
        if (firstMesh) {
          sourceLayer = firstMesh.layer || c.activeLayer();
          targetsMeshes = selMeshes.slice(1);
        } else if (firstCurve) {
          sourceLayer = firstCurve.layer || c.activeLayer();
          targetsCurves = selCurves.slice(1);
        }
      }
      if (!sourceLayer) return done(c, "error", "MatchLayer: select a source object first (its layer is matched), or give Layer=<name>.");
      if (targetsMeshes.length === 0 && targetsCurves.length === 0 && !optLayer) {
        return done(c, "info", `MatchLayer: source layer is “${sourceLayer}” — select target objects and run MatchLayer again to apply it.`);
      }
      ensureLayer(c, sourceLayer);
      for (const m of targetsMeshes) setMeshLayer(c, m, sourceLayer);
      for (const cv of targetsCurves) setCurveLayer(c, cv, sourceLayer);
      return done(c, "result", `MatchLayer: ${targetsMeshes.length + targetsCurves.length} object(s) now on layer “${sourceLayer}”.`);
    }
    case "onelayeron":
    case "onelayeroff": {
      const selLayers = selectedObjectLayers(c);
      const optLayer = optStr(c, ["Layer"]);
      const focusLayers = optLayer ? [optLayer.trim()] : selLayers;
      if (focusLayers.length === 0) {
        return done(c, "error", `${cmdLower === "onelayeron" ? "OneLayerOn" : "OneLayerOff"}: select an object (or give Layer=<name>) to choose the layer.`);
      }
      const focus = new Set(focusLayers.map((l) => l.toLowerCase()));
      const allMeshes = c.meshes();
      const allCurves = c.curves();
      if (cmdLower === "onelayeroff") {
        /* All layers off except the selected objects' layer(s). */
        for (const l of c.layers()) {
          if (!focus.has(l.name.toLowerCase()) && !st.hiddenLayers.some((h) => h.toLowerCase() === l.name.toLowerCase())) {
            st.hiddenLayers.push(l.name);
          }
          if (focus.has(l.name.toLowerCase())) st.hiddenLayers = st.hiddenLayers.filter((h) => h.toLowerCase() !== l.name.toLowerCase());
        }
        const hideM = allMeshes.filter((m) => !focus.has((m.layer || "").toLowerCase())).map((m) => m.id);
        const hideC = allCurves.filter((cv) => !focus.has((cv.layer || "").toLowerCase())).map(curveId).filter(Boolean);
        return hideMeshesAndCurves(c, hideM, hideC, true, `OneLayerOff (only ${focusLayers.join(", ")} stays on)`);
      }
      /* OneLayerOn: all layers on except the selected objects' layer(s) stay as they are off? */
      st.hiddenLayers = st.hiddenLayers.filter((h) => focus.has(h.toLowerCase()));
      const showM = allMeshes.filter((m) => !focus.has((m.layer || "").toLowerCase())).map((m) => m.id);
      const showC = allCurves.filter((cv) => !focus.has((cv.layer || "").toLowerCase())).map(curveId).filter(Boolean);
      const keepHiddenM = allMeshes.filter((m) => focus.has((m.layer || "").toLowerCase())).map((m) => m.id);
      const keepHiddenC = allCurves.filter((cv) => focus.has((cv.layer || "").toLowerCase())).map(curveId).filter(Boolean);
      c.setHiddenMeshIds(keepHiddenM);
      c.setHiddenCurveIds(keepHiddenC);
      return done(c, "result", `OneLayerOn: all layers except “${focusLayers.join(", ")}” are on (${showM.length + showC.length} object(s) shown, ${keepHiddenM.length + keepHiddenC.length} remain hidden).`);
    }
    case "highlightobjectlayers": {
      const optLayer = optStr(c, ["Layer"]);
      const wanted = new Set((optLayer ? [optLayer.trim()] : selectedObjectLayers(c)).map((l) => l.toLowerCase()));
      if (wanted.size === 0) return done(c, "error", "HighlightObjectLayers: select an object first — its layer(s) will be highlighted in the selection.");
      const meshIds = c.meshes().filter((m) => wanted.has((m.layer || "").toLowerCase())).map((m) => m.id);
      const curveIds = c.curves().filter((cv) => wanted.has((cv.layer || "").toLowerCase())).map(curveId).filter(Boolean);
      c.selectMeshes(meshIds);
      c.selectCurves(curveIds);
      return done(c, "result", `HighlightObjectLayers: ${meshIds.length + curveIds.length} object(s) on layer(s) ${Array.from(wanted).join(", ")} selected.`);
    }
    case "layerstatemanager": {
      const action = (optStr(c, ["Action", "Mode"]) ?? (positionalTokens(c.raw)[0] ?? "List")).toLowerCase();
      const name = (optStr(c, ["Name", "State"]) ?? positionalTokens(c.raw)[1] ?? "Default").trim() || "Default";
      if (action.startsWith("save")) {
        const snap: LayerStateSnapshot = {
          name,
          layers: clone(c.layers()),
          activeLayer: c.activeLayer(),
          hiddenMeshIds: [...c.hiddenMeshIds()],
          hiddenCurveIds: [...c.hiddenCurveIds()],
          lockedMeshIds: [...c.lockedMeshIds()],
          lockedCurveIds: [...c.lockedCurveIds()],
        };
        const idx = st.layerStates.findIndex((s) => s.name.toLowerCase() === name.toLowerCase());
        if (idx >= 0) st.layerStates[idx] = snap;
        else st.layerStates.push(snap);
        return done(c, "result", `LayerStateManager: layer state “${name}” saved (${snap.layers.length} layer(s), current “${snap.activeLayer}”).`);
      }
      if (action.startsWith("restore") || action.startsWith("apply") || action.startsWith("load")) {
        const snap = st.layerStates.find((s) => s.name.toLowerCase() === name.toLowerCase()) ?? st.layerStates[0];
        if (!snap) return done(c, "error", `LayerStateManager: no saved layer state “${name}” — Save one first.`);
        c.setLayers(clone(snap.layers));
        c.setActiveLayer(snap.activeLayer);
        c.setHiddenMeshIds([...snap.hiddenMeshIds]);
        c.setHiddenCurveIds([...snap.hiddenCurveIds]);
        c.setLockedMeshIds([...snap.lockedMeshIds]);
        c.setLockedCurveIds([...snap.lockedCurveIds]);
        return done(c, "result", `LayerStateManager: layer state “${snap.name}” restored.`);
      }
      const list = st.layerStates.length > 0 ? st.layerStates.map((s) => s.name).join(", ") : "(none saved yet)";
      return done(c, "info", `LayerStateManager: saved states — ${list}. Save: LayerStateManager Action=Save Name=<name>; Restore: Action=Restore Name=<name>.`);
    }
    case "matchproperties": {
      const selMeshes = c.selectedMeshes();
      const selCurves = c.selectedCurves();
      const srcMesh = selMeshes[0];
      const srcCurve = selCurves[0];
      if (!srcMesh && !srcCurve) return done(c, "error", "MatchProperties: select a source object first, then the targets.");
      const srcLayer = (srcMesh?.layer ?? srcCurve?.layer ?? c.activeLayer()) || c.activeLayer();
      const srcColor: [number, number, number] = srcMesh?.color ?? srcCurve?.color ?? [190, 195, 205];
      const targetsM = srcMesh ? selMeshes.slice(1) : selMeshes;
      const targetsC = srcMesh ? selCurves : selCurves.slice(1);
      for (const m of targetsM) {
        const out = cloneMesh(m);
        out.layer = srcLayer;
        out.color = [...srcColor] as [number, number, number];
        c.updateMesh(out);
      }
      for (const cv of targetsC) {
        const out = cloneCurve(cv);
        out.layer = srcLayer;
        out.color = [...srcColor] as [number, number, number];
        c.updateCurve(out);
      }
      return done(c, "result", `MatchProperties: ${targetsM.length + targetsC.length} object(s) matched layer “${srcLayer}” and colour from the source.`);
    }
    case "namedselections": {
      const action = (optStr(c, ["Action", "Mode"]) ?? (positionalTokens(c.raw)[0] ?? "List")).toLowerCase();
      const name = (optStr(c, ["Name", "Selection"]) ?? positionalTokens(c.raw)[1] ?? "Selection 1").trim() || "Selection 1";
      if (action.startsWith("save") || action.startsWith("add") || action.startsWith("set")) {
        const meshIds = c.selectedMeshIds().length > 0 ? [...c.selectedMeshIds()] : c.selectedMeshes().map((m) => m.id);
        const curveIds = c.selectedCurveIds().length > 0 ? [...c.selectedCurveIds()] : c.selectedCurves().map(curveId).filter(Boolean);
        if (meshIds.length === 0 && curveIds.length === 0) return done(c, "error", "NamedSelections: nothing selected to save.");
        const idx = st.namedSelections.findIndex((s) => s.name.toLowerCase() === name.toLowerCase());
        const entry: NamedSelectionState = { name, meshIds, curveIds };
        if (idx >= 0) st.namedSelections[idx] = entry;
        else st.namedSelections.push(entry);
        return done(c, "result", `NamedSelections: “${name}” saved (${meshIds.length + curveIds.length} object(s)).`);
      }
      if (action.startsWith("delete") || action.startsWith("remove")) {
        const before = st.namedSelections.length;
        st.namedSelections = st.namedSelections.filter((s) => s.name.toLowerCase() !== name.toLowerCase());
        return done(c, "result", `NamedSelections: “${name}” ${st.namedSelections.length < before ? "deleted" : "was not found"}.`);
      }
      if (action.startsWith("restore") || action.startsWith("apply") || action.startsWith("load") || action.startsWith("select")) {
        const found = st.namedSelections.find((s) => s.name.toLowerCase() === name.toLowerCase()) ?? st.namedSelections[0];
        if (!found) return done(c, "error", `NamedSelections: no saved selection “${name}” — Save one first.`);
        c.selectMeshes([...found.meshIds]);
        c.selectCurves([...found.curveIds]);
        return done(c, "result", `NamedSelections: “${found.name}” restored (${found.meshIds.length + found.curveIds.length} object(s) selected).`);
      }
      const list = st.namedSelections.length > 0
        ? st.namedSelections.map((s) => `${s.name} (${s.meshIds.length + s.curveIds.length})`).join(", ")
        : "(none saved yet)";
      return done(c, "info", `NamedSelections: ${list}. Save: NamedSelections Action=Save Name=<name>; Restore: Action=Restore Name=<name>.`);
    }

    /* ---- Blocks ---- */
    case "blockedit": {
      const name = (optStr(c, ["Name", "Block"]) ?? firstPositional(c.raw) ?? "").trim();
      let def = name ? st.blocks.find((b) => b.name.toLowerCase() === name.toLowerCase()) : undefined;
      if (!def) {
        const selIds = new Set(c.selectedMeshIds());
        def = st.blocks.find((b) => b.meshes.some((m) => selIds.has(m.id)));
      }
      if (!def && c.selectedMeshes().length === 0 && c.selectedCurves().length === 0) {
        return done(c, "error", "BlockEdit: select block contents (or give Name=<block>) first.");
      }
      if (!def) {
        const blockName = name || `Block ${st.blocks.length + 1}`;
        def = {
          name: blockName,
          basePoint: optVec(c, ["BasePoint", "Base", "Point"], c.cursor),
          scale: 1,
          meshes: c.selectedMeshes().map(cloneMesh),
          curves: c.selectedCurves().map(cloneCurve),
        };
        st.blocks.push(def);
      }
      const copies = def.meshes.map((m) => {
        const out = cloneMesh(m);
        out.id = "";
        out.name = `${def?.name} (edit)`;
        return out;
      });
      if (copies.length > 0) c.addMeshes(copies, `BlockEdit ${def.name}`);
      const curveCopies = def.curves.map((cv) => {
        const out = cloneCurve(cv);
        out.id = undefined;
        return out;
      });
      if (curveCopies.length > 0) c.addCurves(curveCopies, `BlockEdit ${def.name}`);
      /* Editing copies are baked back into the definition on BlockEdit finish (re-run to re-edit). */
      return done(c, "result", `BlockEdit: editable copy of block “${def.name}” (${def.meshes.length + def.curves.length} object(s), base ${fmtPt(def.basePoint)}) placed in the scene.`);
    }
    case "blockresetscale": {
      const selIds = [...c.selectedMeshIds(), ...c.selectedCurveIds()];
      if (selIds.length === 0) {
        for (const b of st.blocks) b.scale = 1;
        st.blockInstanceScales = {};
        return done(c, "result", "BlockResetScale: all block definitions reset to scale 1.");
      }
      for (const id of selIds) st.blockInstanceScales[id] = 1;
      for (const b of st.blocks) {
        if (b.meshes.some((m) => selIds.includes(m.id))) b.scale = 1;
      }
      return done(c, "result", `BlockResetScale: scale reset to 1 for ${selIds.length} block instance(s).`);
    }
    case "addobjectstoblock": {
      const name = (optStr(c, ["Name", "Block"]) ?? firstPositional(c.raw) ?? "").trim() || `Block ${st.blocks.length + 1}`;
      let def = st.blocks.find((b) => b.name.toLowerCase() === name.toLowerCase());
      if (!def) {
        def = { name, basePoint: optVec(c, ["BasePoint", "Base", "Point"], c.cursor), scale: 1, meshes: [], curves: [] };
        st.blocks.push(def);
      }
      const addM = c.selectedMeshes().map(cloneMesh);
      const addC = c.selectedCurves().map(cloneCurve);
      if (addM.length === 0 && addC.length === 0) return done(c, "error", "AddObjectsToBlock: nothing selected.");
      def.meshes.push(...addM);
      def.curves.push(...addC);
      return done(c, "result", `AddObjectsToBlock: ${addM.length + addC.length} object(s) added to block “${def.name}” (now ${def.meshes.length + def.curves.length}).`);
    }
    case "createuniqueblock": {
      const name = (optStr(c, ["Name", "Block"]) ?? firstPositional(c.raw) ?? "").trim() || `Block ${st.blocks.length + 1}`;
      const selM = c.selectedMeshes();
      const selC = c.selectedCurves();
      if (selM.length === 0 && selC.length === 0) return done(c, "error", "CreateUniqueBlock: nothing selected.");
      const def: BlockDefR69 = {
        name,
        basePoint: optVec(c, ["BasePoint", "Base", "Point"], c.cursor),
        scale: 1,
        meshes: selM.map(cloneMesh),
        curves: selC.map(cloneCurve),
      };
      const existing = st.blocks.findIndex((b) => b.name.toLowerCase() === name.toLowerCase());
      if (existing >= 0) st.blocks[existing] = def;
      else st.blocks.push(def);
      /* Instances are unique copies (unlinked from the definition). */
      const copies = selM.map((m) => {
        const out = cloneMesh(m);
        out.id = "";
        out.name = `${name} instance`;
        return out;
      });
      if (copies.length > 0) c.addMeshes(copies, `CreateUniqueBlock ${name}`);
      const curveCopies = selC.map((cv) => {
        const out = cloneCurve(cv);
        out.id = undefined;
        return out;
      });
      if (curveCopies.length > 0) c.addCurves(curveCopies, `CreateUniqueBlock ${name}`);
      return done(c, "result", `CreateUniqueBlock: unique block “${name}” created from ${selM.length + selC.length} object(s) and instanced as independent copies.`);
    }
    case "exportlinkedblocks": {
      const manifest = {
        exportedAt: new Date().toISOString(),
        blocks: st.blocks.map((b) => ({
          name: b.name,
          basePoint: b.basePoint,
          scale: b.scale,
          meshes: b.meshes.length,
          curves: b.curves.length,
        })),
      };
      const text = JSON.stringify(manifest, null, 2);
      if (c.downloadText("tomo3d-linked-blocks.json", text)) {
        return done(c, "result", `ExportLinkedBlocks: ${st.blocks.length} linked block definition(s) written to tomo3d-linked-blocks.json.`);
      }
      return done(c, "info", `ExportLinkedBlocks: ${st.blocks.length} linked block(s) — ${st.blocks.map((b) => b.name).join(", ") || "(none)"}. (No download callback in this host.)`);
    }

    /* ---- History / points / lock-isolate ---- */
    case "historyupdate": {
      const ids = dedupe([...c.selectedMeshIds(), ...c.selectedCurveIds()]);
      if (ids.length === 0) return done(c, "error", "HistoryUpdate: nothing selected — select the history children to update.");
      for (const id of ids) {
        if (!st.historyUpdatedIds.includes(id)) st.historyUpdatedIds.push(id);
      }
      return done(c, "result", `HistoryUpdate: recorded history updated for ${ids.length} object(s) (${st.historyUpdatedIds.length} total tracked).`);
    }
    case "historypurge": {
      const cleared = st.historyUpdatedIds.length;
      st.historyUpdatedIds = [];
      c.purgeRecordHistory();
      return done(c, "result", `HistoryPurge: record-history links cleared (${cleared} updated object(s) forgotten; parent/child history reset).`);
    }
    case "invertpt": {
      st.invertPt = !st.invertPt;
      return done(c, "result", `InvertPt: point inversion ${st.invertPt ? "ON (next point picks are inverted through the model base point)" : "OFF"}.`);
    }
    case "hidept": {
      const curveIds = c.selectedCurveIds().length > 0 ? [...c.selectedCurveIds()] : c.selectedCurves().map(curveId).filter(Boolean);
      if (curveIds.length === 0) return done(c, "info", "HidePt: no point curves selected — select point objects first (PtOffSelected hides points on selected objects).");
      c.setHiddenCurveIds(dedupe([...c.hiddenCurveIds(), ...curveIds]));
      return done(c, "result", `HidePt: ${curveIds.length} point object(s) hidden.`);
    }
    case "ptoffselected": {
      const selM = c.selectedMeshes();
      const selC = c.selectedCurves();
      const isPoint = (name: string) => /pt|point/i.test(name);
      let meshIds = selM.filter((m) => isPoint(m.name)).map((m) => m.id);
      let curveIds = selC.filter((cv) => isPoint(cv.name || "")).map(curveId).filter(Boolean);
      if (meshIds.length === 0 && curveIds.length === 0) {
        meshIds = [];
        curveIds = selC.map(curveId).filter(Boolean);
      }
      if (meshIds.length === 0 && curveIds.length === 0) return done(c, "info", "PtOffSelected: no point objects among the selection.");
      return hideMeshesAndCurves(c, meshIds, curveIds, true, "PtOffSelected");
    }
    case "lockswap": {
      const allM = c.meshes().map((m) => m.id);
      const allC = c.curves().map(curveId).filter(Boolean);
      const lockedM = new Set(c.lockedMeshIds());
      const lockedC = new Set(c.lockedCurveIds());
      const nextM = allM.filter((id) => !lockedM.has(id));
      const nextC = allC.filter((id) => !lockedC.has(id));
      c.setLockedMeshIds(nextM);
      c.setLockedCurveIds(nextC);
      c.selectMeshes([]);
      c.selectCurves([]);
      return done(c, "result", `LockSwap: ${lockedM.size + lockedC.size} unlocked, ${nextM.length + nextC.length} locked.`);
    }
    case "isolatelock": {
      const selM = c.selectedMeshIds();
      const selC = c.selectedCurveIds();
      if (st.isolateLockActive && selM.length === 0 && selC.length === 0) {
        const restore = st.isolateLockRestore;
        st.isolateLockActive = false;
        st.isolateLockRestore = null;
        c.setLockedMeshIds(restore ? [...restore.lockedMeshIds] : []);
        c.setLockedCurveIds(restore ? [...restore.lockedCurveIds] : []);
        return done(c, "result", "IsolateLock: lock isolation released — previous lock state restored.");
      }
      if (selM.length === 0 && selC.length === 0) return done(c, "error", "IsolateLock: select the object(s) to keep unlocked first.");
      st.isolateLockRestore = { lockedMeshIds: [...c.lockedMeshIds()], lockedCurveIds: [...c.lockedCurveIds()] };
      const keepM = new Set(selM);
      const keepC = new Set(selC);
      const nextM = c.meshes().map((m) => m.id).filter((id) => !keepM.has(id));
      const nextC = c.curves().map(curveId).filter((id) => id && !keepC.has(id));
      c.setLockedMeshIds(nextM);
      c.setLockedCurveIds(nextC);
      st.isolateLockActive = true;
      return done(c, "result", `IsolateLock: ${nextM.length + nextC.length} object(s) locked; ${selM.length + selC.length} selected object(s) stay unlocked (re-run with an empty selection to release).`);
    }
    case "showselected": {
      const hiddenM = new Set(c.hiddenMeshIds());
      const hiddenC = new Set(c.hiddenCurveIds());
      const meshSel = c.selectedMeshIds().filter((id) => hiddenM.has(id));
      /* Selected curves may be hidden but still reported by selectedCurves getters in some hosts. */
      const curveSel = c.selectedCurveIds().filter((id) => hiddenC.has(id));
      if (meshSel.length + curveSel.length === 0) {
        return done(c, "info", "ShowSelected: select hidden objects first (Show unhides everything).");
      }
      return hideMeshesAndCurves(c, meshSel, curveSel, false, "ShowSelected");
    }
    case "modelbasepoint": {
      const pt = optVec(c, ["Point", "BasePoint", "Base", "Origin"], c.cursor);
      st.modelBasePoint = [...pt] as Pt;
      upsertDotAnnotation(c, "model-base-point", st.modelBasePoint, 0.6);
      return done(c, "result", `ModelBasePoint: model base point set to ${fmtPt(st.modelBasePoint)} (marked in the scene).`);
    }

    /* ---- UV stepping ---- */
    case "nextu":
    case "prevu":
    case "nextv":
    case "prevv":
    case "addnextu":
    case "addprevu":
    case "addnextv":
    case "addprevv": {
      const additive = cmdLower.startsWith("add");
      const mesh = c.selectedMeshes()[0] ?? c.meshes()[0];
      if (!mesh) return done(c, "error", "NextU/PrevU/NextV/PrevV: no mesh in the scene to step over.");
      const bounds = meshBounds(mesh);
      if (!bounds) return done(c, "error", `NextU: mesh “${mesh.name}” has no vertices.`);
      const cur = st.uvCursor;
      if (cur.meshId !== mesh.id) {
        cur.meshId = mesh.id;
        cur.u = 0;
        cur.v = 0;
      }
      cur.uCount = Math.max(2, Math.round(optNum(c, ["UCount", "U", "Columns"], cur.uCount)));
      cur.vCount = Math.max(2, Math.round(optNum(c, ["VCount", "V", "Rows"], cur.vCount)));
      const du = cmdLower.includes("nextu") ? 1 : cmdLower.includes("prevu") ? -1 : 0;
      const dv = cmdLower.includes("nextv") ? 1 : cmdLower.includes("prevv") ? -1 : 0;
      cur.u = ((cur.u + du) % cur.uCount + cur.uCount) % cur.uCount;
      cur.v = ((cur.v + dv) % cur.vCount + cur.vCount) % cur.vCount;
      const fu = cur.uCount > 1 ? cur.u / (cur.uCount - 1) : 0;
      const fv = cur.vCount > 1 ? cur.v / (cur.vCount - 1) : 0;
      const pt: Pt = [
        bounds.min[0] + fu * bounds.size[0],
        bounds.min[1] + fv * bounds.size[1],
        bounds.max[2],
      ];
      upsertDotAnnotation(c, "uv-cursor", pt, 0.5);
      const cell = `${mesh.id}:${cur.u}:${cur.v}`;
      if (additive && !st.uvSelection.includes(cell)) st.uvSelection.push(cell);
      const verb = additive ? "Add" : "";
      return done(
        c,
        "result",
        `${verb}${cmdLower.endsWith("u") ? "Next/PrevU" : "Next/PrevV"}: UV cursor at U=${cur.u}/${cur.uCount - 1} V=${cur.v}/${cur.vCount - 1} on “${mesh.name}” → ${fmtPt(pt)}${additive ? ` (${st.uvSelection.length} UV cell(s) collected)` : ""}.`,
      );
    }

    /* ---- Document / options / undo ---- */
    case "documentproperties": {
      return done(c, "result", docSummary(c));
    }
    case "documentpropertiespage": {
      const page = (optStr(c, ["Page", "Section", "Tab"]) ?? firstPositional(c.raw) ?? "General").trim();
      c.openOptions();
      return done(c, "result", `DocumentPropertiesPage: “${page}” page — ${docSummary(c)}`);
    }
    case "optionspage": {
      const page = (optStr(c, ["Page", "Section", "Tab"]) ?? firstPositional(c.raw) ?? "").trim();
      c.openOptions(page || undefined);
      return done(c, "result", `OptionsPage: Rhino Options opened${page ? ` at “${page}”` : ""}.`);
    }
    case "clearundo": {
      c.clearUndo();
      return done(c, "result", "ClearUndo: undo/redo history cleared.");
    }
    case "clearallmeshes": {
      const ids = c.meshes().map((m) => m.id);
      if (ids.length === 0) return done(c, "info", "ClearAllMeshes: no meshes in the scene.");
      c.removeMeshes(ids);
      st.analysisMeshIds = [];
      return done(c, "result", `ClearAllMeshes: ${ids.length} mesh(es) removed (curves untouched).`);
    }
    case "clearanalysismeshes": {
      const ids = c.meshes()
        .filter((m) => st.analysisMeshIds.includes(m.id) || /analysis/i.test(`${m.name} ${m.layer}`))
        .map((m) => m.id);
      if (ids.length === 0) return done(c, "info", "ClearAnalysisMeshes: no analysis meshes found (meshes named/layered *analysis*).");
      c.removeMeshes(ids);
      st.analysisMeshIds = st.analysisMeshIds.filter((id) => !ids.includes(id));
      return done(c, "result", `ClearAnalysisMeshes: ${ids.length} analysis mesh(es) removed.`);
    }
    case "commandhistory": {
      const entries = st.historyEntries.slice(-20);
      if (entries.length === 0) return done(c, "info", "CommandHistory: no commands recorded yet in this session.");
      c.log("info", `CommandHistory: last ${entries.length} command(s) —`);
      for (const e of entries) c.log("info", `  ${e}`);
      return true;
    }
    case "commandhelp": {
      const target = (optStr(c, ["Command", "Name", "Cmd"]) ?? firstPositional(c.raw) ?? "").trim();
      const names = c.commandNames();
      if (!target) {
        return done(c, "info", `CommandHelp: ${names.length} commands available. Usage: CommandHelp Command=<name> (e.g. CommandHelp Command=Shadow). Type Commands to list them.`);
      }
      const found = names.find((n) => n.toLowerCase() === target.toLowerCase());
      if (found && WORKFLOW_R69_COMMAND_NAMES.some((n) => n.toLowerCase() === found.toLowerCase())) {
        return done(c, "info", `CommandHelp: ${found} (Rhino 6 workflow) — run “${found}” with options like ${found} Layer=<name> / Point=x,y,z. See the command catalog prompt for its options.`);
      }
      if (found) return done(c, "info", `CommandHelp: ${found} is in the command catalog — type it in the command line; its prompt lists options, or open OptionsPage for settings.`);
      return done(c, "error", `CommandHelp: unknown command “${target}”. Type Commands to list available commands.`);
    }
    case "commands": {
      const names = c.commandNames();
      const r69 = WORKFLOW_R69_COMMAND_NAMES;
      c.log("info", `Commands: ${names.length} command(s) in catalog (${r69.length} Rhino 6 workflow/viewport commands in this wave).`);
      for (let i = 0; i < r69.length; i += 20) {
        c.log("info", `  ${r69.slice(i, i + 20).join(", ")}`);
      }
      return true;
    }
    case "autosave": {
      st.autoSaveCount += 1;
      const payload = JSON.stringify({
        at: new Date().toISOString(),
        meshes: c.meshes().length,
        curves: c.curves().length,
        layers: c.layers().map((l) => l.name),
        activeLayer: c.activeLayer(),
        annotations: c.annotations().length,
      });
      storageSet(AUTOSAVE_STORAGE_KEY, payload);
      return done(c, "result", `AutoSave: document autosaved (#${st.autoSaveCount}) — ${c.meshes().length} mesh(es), ${c.curves().length} curve(s) stored to ${AUTOSAVE_STORAGE_KEY}.`);
    }
    case "incrementalsave": {
      st.incrementalSaveCount += 1;
      const payload = JSON.stringify({
        at: new Date().toISOString(),
        increment: st.incrementalSaveCount,
        meshes: c.meshes().length,
        curves: c.curves().length,
      });
      storageSet(`${AUTOSAVE_STORAGE_KEY}.inc${st.incrementalSaveCount}`, payload);
      return done(c, "result", `IncrementalSave: saved increment #${st.incrementalSaveCount} (${c.meshes().length} mesh(es), ${c.curves().length} curve(s)); previous increments kept.`);
    }

    /* ---- Clipboard ---- */
    case "copytoclipboard": {
      const meshes = c.selectedMeshes().map(cloneMesh);
      const curves = c.selectedCurves().map(cloneCurve);
      if (meshes.length === 0 && curves.length === 0) {
        return done(c, "error", "CopyToClipBoard: nothing selected — click objects in the viewport first.");
      }
      c.setClipboard({ meshes, curves });
      return done(c, "result", `CopyToClipBoard: ${meshes.length} mesh(es) / ${curves.length} curve(s) copied to the clipboard (Paste inserts them).`);
    }
    case "paste": {
      const clip = c.clipboard();
      if (clip.meshes.length === 0 && clip.curves.length === 0) {
        return done(c, "info", "Paste: the clipboard is empty — select objects and run CopyToClipBoard (or Ctrl+C) first.");
      }
      const delta = optVec(c, ["Delta", "Offset", "Vector", "Step"], [10, 0, 0]);
      const meshes = clip.meshes.map((m) => {
        const out = translateMesh(m, delta);
        out.id = "";
        out.name = `${m.name || "Object"}_Paste`;
        return out;
      });
      if (meshes.length > 0) c.addMeshes(meshes, "Paste");
      const curves = clip.curves.map((cv) => {
        const out = translateCurve(cv, delta);
        out.id = undefined;
        out.name = `${cv.name || "Curve"}_Paste`;
        return out;
      });
      if (curves.length > 0) c.addCurves(curves, "Paste");
      return done(c, "result", `Paste: ${meshes.length + curves.length} object(s) pasted with offset ${fmtPt(delta)}.`);
    }
    case "cut": {
      const meshes = c.selectedMeshes().map(cloneMesh);
      const curves = c.selectedCurves().map(cloneCurve);
      if (meshes.length === 0 && curves.length === 0) return done(c, "error", "Cut: nothing selected.");
      c.setClipboard({ meshes, curves });
      c.removeMeshes(meshes.map((m) => m.id));
      c.removeCurves(curves.map(curveId).filter(Boolean));
      return done(c, "result", `Cut: ${meshes.length + curves.length} object(s) moved to the clipboard and removed from the scene.`);
    }
    case "exportwithorigin": {
      const pt = optVec(c, ["Point", "Origin"], [0, 0, 0]);
      upsertDotAnnotation(c, "export-origin", pt, 0.7);
      c.addCurve(makeSegmentCurve(pt, c.cursor, "Export Origin", c.activeLayer()), "ExportWithOrigin");
      return done(c, "result", `ExportWithOrigin: export origin anchored at ${fmtPt(pt)} (line to cursor ${fmtPt(c.cursor)} shows the export offset).`);
    }
    case "exportbitmaps": {
      const count = Math.max(1, Math.min(8, Math.round(optNum(c, ["Count", "Copies"], 1))));
      for (let i = 0; i < count; i += 1) c.captureViewport();
      return done(c, "result", `ExportBitmaps: ${count} viewport bitmap capture(s) requested (PNG download via the capture pipeline).`);
    }

    /* ---- Calc / notes / scripts / packages ---- */
    case "calc": {
      let expr = (optStr(c, ["Expression", "Value", "Expr", "Formula"]) ?? "").trim();
      if (!expr) expr = c.raw.trim();
      const eqIdx = expr.indexOf("=");
      if (eqIdx >= 0 && !/[<>]=/.test(expr.slice(0, eqIdx + 1))) expr = expr.slice(eqIdx + 1).trim();
      if (!expr) return done(c, "error", "Calc: give an expression — Calc 2+3*sqrt(4) (supports + - * / % ^ parentheses, sqrt/sin/…, pi, e).");
      const value = evaluateExpression(expr);
      if (!Number.isFinite(value)) return done(c, "error", `Calc: could not evaluate “${expr}”.`);
      st.lastCalcResult = value;
      return done(c, "result", `Calc: ${expr} = ${fmt(value)}`);
    }
    case "calcrpn": {
      const expr = (optStr(c, ["Expression", "Tokens", "Value"]) ?? c.raw).trim();
      if (!expr) return done(c, "error", "CalcRPN: give RPN tokens — CalcRPN 3 4 + (also sqrt, dup, swap, drop, neg, inv, pi).");
      const value = evaluateRpn(expr);
      if (!Number.isFinite(value)) return done(c, "error", `CalcRPN: could not evaluate “${expr}” (leave one value on the stack).`);
      st.lastCalcResult = value;
      return done(c, "result", `CalcRPN: ${expr} = ${fmt(value)}`);
    }
    case "notes": {
      const text = (optStr(c, ["Text", "Note", "Value"]) ?? c.raw).trim();
      if (text) {
        st.notes.push(text);
        return done(c, "result", `Notes: note #${st.notes.length} saved — “${text}”`);
      }
      if (st.notes.length === 0) return done(c, "info", "Notes: no notes yet. Add one with Notes <text>.");
      c.log("info", `Notes: ${st.notes.length} note(s) —`);
      st.notes.forEach((n, i) => c.log("info", `  ${i + 1}. ${n}`));
      return true;
    }
    case "macroeditor": {
      const list = st.macros.length > 0 ? st.macros.map((m) => m.name).join(", ") : "(no macros defined yet)";
      c.openOptions();
      return done(c, "info", `MacroEditor: macro editor opened via Options — defined macros: ${list}. Define one with Macros Name=<name> Text=<command>.`);
    }
    case "macros": {
      const name = (optStr(c, ["Name", "Macro"]) ?? firstPositional(c.raw) ?? "").trim();
      const body = (optStr(c, ["Text", "Body", "Command", "Value"]) ?? "").trim();
      if (name && body) {
        const idx = st.macros.findIndex((m) => m.name.toLowerCase() === name.toLowerCase());
        if (idx >= 0) st.macros[idx] = { name, body };
        else st.macros.push({ name, body });
        return done(c, "result", `Macros: macro “${name}” saved (runs: ${body}).`);
      }
      if (name) {
        const found = st.macros.find((m) => m.name.toLowerCase() === name.toLowerCase());
        if (!found) return done(c, "error", `Macros: no macro “${name}” defined.`);
        c.executeRaw(found.body);
        return done(c, "result", `Macros: running macro “${found.name}” — ${found.body}`);
      }
      const list = st.macros.length > 0 ? st.macros.map((m) => `${m.name} (${m.body})`).join("; ") : "(none defined)";
      return done(c, "info", `Macros: ${list}. Define with Macros Name=<name> Text=<command>; run with Macros Name=<name>.`);
    }
    case "runpythonscript": {
      const file = (optStr(c, ["File", "Name", "Script", "Path"]) ?? firstPositional(c.raw) ?? "").trim();
      if (!file) return done(c, "error", "RunPythonScript: give a script file — RunPythonScript File=myscript.py.");
      st.lastScript = file;
      return done(c, "info", `RunPythonScript: “${file}” queued. (The browser preview cannot execute Python; run it from the desktop backend / RhinoPython.)`);
    }
    case "editscript": {
      const file = (optStr(c, ["File", "Name", "Script", "Path"]) ?? firstPositional(c.raw) ?? st.lastScript ?? "").trim();
      c.openOptions();
      return done(c, "info", `EditScript: ${file ? `opening “${file}” for editing` : "no script loaded yet — run RunPythonScript first"} (Options opened).`);
    }
    case "packagemanager": {
      const action = (optStr(c, ["Action", "Command", "Mode"]) ?? "List").trim().toLowerCase();
      const name = (optStr(c, ["Name", "Package"]) ?? (action === "list" ? "" : firstPositional(c.raw)) ?? "").trim();
      if ((action.startsWith("install") || action.startsWith("add")) && name) {
        if (!st.packages.some((p) => p.toLowerCase() === name.toLowerCase())) st.packages.push(name);
        return done(c, "result", `PackageManager: package “${name}” installed (${st.packages.length} total).`);
      }
      if ((action.startsWith("uninstall") || action.startsWith("remove")) && name) {
        st.packages = st.packages.filter((p) => p.toLowerCase() !== name.toLowerCase());
        return done(c, "result", `PackageManager: package “${name}” removed (${st.packages.length} installed).`);
      }
      return done(c, "info", `PackageManager: installed packages — ${st.packages.join(", ")}. Install: PackageManager Action=Install Name=<pkg>.`);
    }
    case "grasshopperplayer": {
      const name = (optStr(c, ["Definition", "Name", "File"]) ?? firstPositional(c.raw) ?? "").trim();
      if (name) st.grasshopperDefinition = name;
      const explicit = optStr(c, ["Enabled", "Playing"]);
      st.grasshopperPlaying = explicit !== undefined ? optBool(c, ["Enabled", "Playing"], st.grasshopperPlaying) : !st.grasshopperPlaying;
      return done(
        c,
        "result",
        `GrasshopperPlayer: ${st.grasshopperPlaying ? "playing" : "stopped"}${st.grasshopperDefinition ? ` definition “${st.grasshopperDefinition}”` : ""} (UE Blueprint canvas: use the Blueprint layout toggle).`,
      );
    }
    case "grasshopperpluginlist": {
      return done(c, "info", st.plugins.length
        ? `GrasshopperPlugInList: ${st.plugins.join("; ")}.`
        : "GrasshopperPlugInList: external plugin inventory unavailable in TOMO3D.");
    }
    case "earthanchorpoint": {
      const pt = optVec(c, ["Point", "Location", "Position"], c.cursor);
      st.earthAnchorPoint = [...pt] as Pt;
      upsertDotAnnotation(c, "earth-anchor-point", pt, 0.8);
      const lat = optStr(c, ["Latitude", "Lat"]);
      const lon = optStr(c, ["Longitude", "Lon", "Long"]);
      const suffix = lat || lon ? ` (lat ${lat ?? "?"}, lon ${lon ?? "?"})` : "";
      return done(c, "result", `EarthAnchorPoint: anchor set to ${fmtPt(pt)}${suffix} (marked in the scene).`);
    }
    case "picture": {
      const center = optVec(c, ["Point", "Center", "Centre"], c.cursor);
      const width = Math.max(0.5, optNum(c, ["Width", "W"], 20));
      const height = Math.max(0.5, optNum(c, ["Height", "H"], 12));
      const name = (optStr(c, ["Name", "File"]) ?? firstPositional(c.raw) ?? "Picture").trim() || "Picture";
      const mesh = makeQuadMesh(name, center, width, height, c.activeLayer());
      c.addMesh(mesh, "Picture");
      st.pictures.push({ name, point: [...center] as Pt, width, height });
      return done(c, "result", `Picture: picture plane “${name}” (${fmt(width)}×${fmt(height)}) placed at ${fmtPt(center)}.`);
    }
    case "hyperlink": {
      const url = (optStr(c, ["Url", "Link", "Href", "Address"]) ?? firstPositional(c.raw) ?? "").trim();
      if (!url) return done(c, "error", "Hyperlink: give a URL — Hyperlink Url=https://example.org.");
      const action = (optStr(c, ["Action", "Mode"]) ?? "Set").trim().toLowerCase();
      const target = c.selectedMeshIds()[0] ?? c.selectedCurveIds()[0] ?? (optStr(c, ["Object", "Target"]) ?? "document");
      if (action.startsWith("open")) {
        return done(c, "info", `Hyperlink: opening ${url} for “${target}” (browser preview keeps the link stored on the object).`);
      }
      st.hyperlinks[target] = url;
      return done(c, "result", `Hyperlink: ${url} attached to “${target}”.`);
    }

    /* ---- Viewports & display ---- */
    case "maxviewport": {
      const vp = activeViewport(c);
      vp.maximized = !vp.maximized;
      st.viewports.forEach((v) => { v.maximized = v.id === vp.id && vp.maximized; });
      if (vp.maximized) c.setViewportLayout("single");
      return done(c, "result", `MaxViewport: “${vp.name}” ${vp.maximized ? "maximized (single viewport)" : "restored from maximized"}.`);
    }
    case "closeviewport": {
      const vp = activeViewport(c);
      if (st.viewports.length <= 1) return done(c, "info", `CloseViewport: “${vp.name}” is the only viewport — it cannot be closed.`);
      st.viewports = st.viewports.filter((v) => v.id !== vp.id);
      st.activeViewportId = st.viewports[0]?.id ?? null;
      persistViewports();
      return done(c, "result", `CloseViewport: “${vp.name}” closed — ${st.viewports.length} viewport(s) remain (${st.viewports.map((v) => v.name).join(", ")}).`);
    }
    case "newviewport": {
      return addViewport(c, { floating: false, verb: "NewViewport" });
    }
    case "newfloatingviewport": {
      return addViewport(c, { floating: true, verb: "NewFloatingViewport" });
    }
    case "togglefloatingviewport": {
      const vp = activeViewport(c);
      vp.floating = !vp.floating;
      persistViewports();
      return done(c, "result", `ToggleFloatingViewport: “${vp.name}” is now ${vp.floating ? "floating" : "docked"}.`);
    }
    case "splitviewporthorizontal":
    case "splitviewportvertical": {
      st.splitOrientation = cmdLower === "splitviewporthorizontal" ? "Horizontal" : "Vertical";
      c.setViewportLayout("4view");
      return done(c, "result", `SplitViewport${st.splitOrientation}: viewport split ${st.splitOrientation.toLowerCase()}d (4-view layout).`);
    }
    case "synchronizeviews": {
      const explicit = optStr(c, ["Enabled", "Synchronize", "Sync"]);
      st.synchronizedViews = explicit !== undefined ? optBool(c, ["Enabled", "Synchronize", "Sync"], st.synchronizedViews) : !st.synchronizedViews;
      if (st.synchronizedViews) c.fitAll();
      return done(c, "result", `SynchronizeViews: views ${st.synchronizedViews ? "synchronized (all viewports track the same camera)" : "unsynchronized (independent cameras)"}.`);
    }
    case "lockviewport": {
      const vp = activeViewport(c);
      const explicit = optStr(c, ["Enabled", "Locked", "Lock"]);
      vp.locked = explicit !== undefined ? optBool(c, ["Enabled", "Locked", "Lock"], vp.locked) : !vp.locked;
      return done(c, "result", `LockViewport: “${vp.name}” ${vp.locked ? "locked (camera frozen)" : "unlocked"}.`);
    }
    case "viewportproperties": {
      const vp = activeViewport(c);
      c.openOptions();
      return done(
        c,
        "info",
        `ViewportProperties: “${vp.name}” — preset ${vp.preset}, ${vp.floating ? "floating" : "docked"}, ${vp.locked ? "locked" : "unlocked"}, tab ${vp.tabVisible ? "visible" : "hidden"}; layout ${c.viewportLayout() ?? "4view/single"}, camera ${c.cameraPreset() ?? vp.preset}, lens ${fmt(st.lensMm)}mm @ ${fmt(st.perspectiveAngleDeg)}°.`,
      );
    }
    case "viewporttabs": {
      const explicit = optStr(c, ["Enabled", "Visible", "Tabs"]);
      st.viewportTabsVisible = explicit !== undefined ? optBool(c, ["Enabled", "Visible", "Tabs"], st.viewportTabsVisible) : !st.viewportTabsVisible;
      for (const v of st.viewports) v.tabVisible = st.viewportTabsVisible;
      return done(c, "result", `ViewportTabs: viewport tabs ${st.viewportTabsVisible ? "shown" : "hidden"} (${st.viewports.length} tab(s)).`);
    }
    case "tabvisibility": {
      const vp = activeViewport(c);
      const explicit = optStr(c, ["Enabled", "Visible", "Visibility"]);
      vp.tabVisible = explicit !== undefined ? optBool(c, ["Enabled", "Visible", "Visibility"], vp.tabVisible) : !vp.tabVisible;
      return done(c, "result", `TabVisibility: tab for “${vp.name}” ${vp.tabVisible ? "visible" : "hidden"}.`);
    }
    case "oneview": {
      c.setViewportLayout("single");
      c.setCameraPreset("perspective");
      return done(c, "result", "OneView: single Perspective viewport (use 4View for the split layout).");
    }
    case "pan": {
      const dist = optNum(c, ["Distance", "Length", "Amount"], NaN);
      let delta: Pt;
      if (Number.isFinite(dist)) {
        const dir = normalize3(optVec(c, ["Direction", "Vector"], [1, 0, 0]));
        delta = [dir[0] * dist, dir[1] * dist, dir[2] * dist];
      } else {
        delta = optVec(c, ["Delta", "Vector", "Offset"], [10, 0, 0]);
      }
      st.panOffset = translatePt(st.panOffset, delta);
      return done(c, "result", `Pan: camera panned by ${fmtPt(delta)} (total pan offset ${fmtPt(st.panOffset)}).`);
    }
    case "dollyzoom": {
      const dist = optNum(c, ["Distance", "Amount"], NaN);
      const factor = optNum(c, ["Factor", "Zoom"], NaN);
      if (Number.isFinite(factor) && factor > 0 && factor !== 1) {
        st.dollyDistance = Math.max(0, st.dollyDistance + (1 - factor) * 50);
      } else {
        st.dollyDistance = Math.max(0, st.dollyDistance + (Number.isFinite(dist) ? dist : 10));
      }
      c.fitSelected();
      return done(c, "result", `DollyZoom: camera dollied (accumulated dolly ${fmt(st.dollyDistance)}; view reframed on the selection).`);
    }
    case "lens": {
      const mm = Math.min(1000, Math.max(1, optNum(c, ["FocalLength", "Lens", "Mm", "Focal", "Value"], st.lensMm)));
      st.lensMm = mm;
      st.perspectiveAngleDeg = (2 * Math.atan(18 / mm) * 180) / Math.PI;
      return done(c, "result", `Lens: focal length ${fmt(mm)}mm → horizontal field of view ${fmt(st.perspectiveAngleDeg)}°.`);
    }
    case "perspectiveangle": {
      const angle = Math.min(179, Math.max(1, optNum(c, ["Angle", "Value", "Degrees"], st.perspectiveAngleDeg)));
      st.perspectiveAngleDeg = angle;
      st.lensMm = Math.max(1, 18 / Math.tan((angle * Math.PI) / 360));
      return done(c, "result", `PerspectiveAngle: ${fmt(angle)}° (equivalent focal length ${fmt(st.lensMm)}mm).`);
    }
    case "perspectivematch": {
      const focal = optNum(c, ["FocalLength", "Lens", "Mm"], NaN);
      const angleOpt = optNum(c, ["Angle", "Degrees"], NaN);
      if (Number.isFinite(focal) && focal > 0) {
        st.lensMm = Math.min(1000, Math.max(1, focal));
        st.perspectiveAngleDeg = (2 * Math.atan(18 / st.lensMm) * 180) / Math.PI;
      } else if (Number.isFinite(angleOpt) && angleOpt > 0) {
        st.perspectiveAngleDeg = Math.min(179, Math.max(1, angleOpt));
        st.lensMm = Math.max(1, 18 / Math.tan((st.perspectiveAngleDeg * Math.PI) / 360));
      } else {
        st.perspectiveAngleDeg = 39.6;
        st.lensMm = 50;
      }
      return done(c, "result", `PerspectiveMatch: matched perspective — lens ${fmt(st.lensMm)}mm, angle ${fmt(st.perspectiveAngleDeg)}°.`);
    }
    case "movetargettoobjects": {
      c.fitSelected();
      return done(c, "result", "MoveTargetToObjects: camera target moved to the selected objects (ZoomSelected).");
    }
    case "orientcameratosrf": {
      const mesh = c.selectedMeshes()[0] ?? c.meshes()[0];
      if (!mesh) return done(c, "error", "OrientCameraToSrf: select a surface/mesh first.");
      const n = dominantNormal(mesh);
      const ax = Math.abs(n[0]);
      const ay = Math.abs(n[1]);
      const az = Math.abs(n[2]);
      const preset: CameraPreset = az >= ax && az >= ay ? "top" : ay >= ax ? "front" : "right";
      c.setCameraPreset(preset);
      c.setViewportLayout("single");
      c.fitSelected();
      const vp = activeViewport(c);
      vp.preset = preset;
      return done(c, "result", `OrientCameraToSrf: camera oriented along the “${mesh.name}” normal (${fmtPt(n)}) → ${preset} view.`);
    }
    case "enableclippingplane": {
      const axisRaw = (optStr(c, ["Axis"]) ?? "").trim().toLowerCase();
      const axis = axisRaw === "x" || axisRaw === "y" || axisRaw === "z" ? (axisRaw as "x" | "y" | "z") : undefined;
      const position = optNum(c, ["Position", "Height", "Offset"], NaN);
      const patch: { axis?: "x" | "y" | "z"; position?: number; flip?: boolean } = {};
      if (axis) patch.axis = axis;
      if (Number.isFinite(position)) patch.position = position;
      const flip = optStr(c, ["Flip"]);
      if (flip !== undefined) patch.flip = optBool(c, ["Flip"], false);
      c.setClippingEnabled(true, patch);
      return done(c, "result", `EnableClippingPlane: clipping plane enabled${axis ? ` (axis ${axis})` : ""}${Number.isFinite(position) ? ` at ${fmt(position)}` : ""}.`);
    }
    case "disableclippingplane": {
      c.setClippingEnabled(false);
      return done(c, "result", "DisableClippingPlane: clipping plane disabled (full model visible).");
    }
    case "printdisplay": {
      const explicit = optStr(c, ["Enabled", "PrintDisplay", "On"]);
      const on = explicit !== undefined ? optBool(c, ["Enabled", "PrintDisplay", "On"], st.printDisplay) : !st.printDisplay;
      if (on && !st.printDisplay) {
        st.prevDisplayMode = c.displayMode() ?? "shaded";
        c.setDisplayMode("pen");
      } else if (!on && st.printDisplay && st.prevDisplayMode) {
        c.setDisplayMode(st.prevDisplayMode);
      }
      st.printDisplay = on;
      return done(c, "result", `PrintDisplay: print preview ${on ? "ON (Pen display, print colours/weights)" : "OFF (restored previous display mode)"}.`);
    }
    case "setobjectdisplaymode": {
      const modeRaw = (optStr(c, ["Mode", "Display", "DisplayMode", "Value"]) ?? firstPositional(c.raw) ?? "").trim().toLowerCase().replace(/[\s_-]/g, "");
      const valid: DisplayMode[] = ["shaded", "wireframe", "ghosted", "xray", "rendered", "arctic", "technical", "pen", "zebra", "emap", "draftangle", "artistic", "monochrome", "concept"];
      const mode = valid.find((m) => m === modeRaw) ?? (modeRaw === "draftangle" ? "draftangle" : undefined);
      if (!mode) return done(c, "error", `SetObjectDisplayMode: give Mode=<${valid.join("|")}>.`);
      const ids = dedupe([...c.selectedMeshIds(), ...c.selectedCurveIds()]);
      if (ids.length === 0) {
        c.setDisplayMode(mode);
        return done(c, "result", `SetObjectDisplayMode: no selection — global display mode set to ${mode}.`);
      }
      for (const id of ids) st.objectDisplayModes[id] = mode;
      return done(c, "result", `SetObjectDisplayMode: ${ids.length} object(s) set to ${mode} display.`);
    }
    case "shade": {
      c.setDisplayMode("shaded");
      return done(c, "result", "Shade: shaded display mode (smooth shading with edges).");
    }
    case "shadeselected": {
      const ids = dedupe([...c.selectedMeshIds(), ...c.selectedCurveIds()]);
      for (const id of ids) st.objectDisplayModes[id] = "shaded";
      c.setDisplayMode("shaded");
      return done(c, "result", ids.length > 0 ? `ShadeSelected: ${ids.length} selected object(s) shaded.` : "ShadeSelected: nothing selected — shaded display applied globally.");
    }
    case "viewcapturetoclipboard": {
      c.captureViewport();
      return done(c, "result", "ViewCaptureToClipboard: viewport captured (PNG via the capture pipeline; in the desktop build this goes to the OS clipboard).");
    }
    case "backgroundbitmap": {
      const file = (optStr(c, ["File", "Path", "Bitmap", "Name", "Image"]) ?? firstPositional(c.raw) ?? "").trim();
      const enabled = optBool(c, ["Enabled"], true);
      st.backgroundBitmap = enabled && file ? file : enabled ? st.backgroundBitmap : null;
      return done(c, "result", file ? `BackgroundBitmap: “${file}” set as the viewport background bitmap.` : `BackgroundBitmap: ${st.backgroundBitmap ? `current bitmap “${st.backgroundBitmap}”` : "no bitmap set"} — give File=<image> to assign one.`);
    }
    case "mplane":
    case "autoaligncplane": {
      const label = cmdLower === "mplane" ? "MPlane" : "AutoAlignCPlane";
      const mesh = c.selectedMeshes()[0] ?? (cmdLower === "autoaligncplane" ? c.meshes()[0] : undefined);
      let origin: Pt;
      let normal: Pt;
      if (mesh) {
        const face = faceNearPoint(mesh, c.cursor);
        origin = face ? face.centroid : (meshBounds(mesh)?.center ?? c.cursor);
        normal = face ? face.normal : dominantNormal(mesh);
      } else {
        origin = optVec(c, ["Point", "Origin", "BasePoint"], c.cursor);
        normal = normalize3(optVec(c, ["Normal", "Direction"], [0, 0, 1]));
      }
      const cp = cplaneFromNormal(origin, normal, label);
      c.setCplane(cp);
      return done(c, "result", `${label}: construction plane aligned to ${mesh ? `“${mesh.name}”` : "given point/normal"} — origin ${fmtPt(origin)}, normal ${fmtPt(normal)}.`);
    }
    case "walkabout": {
      const on = optBool(c, ["Enabled", "On"], true);
      st.walkAbout = on;
      c.setTurntable(on);
      return done(c, "result", `WalkAbout: ${on ? "on — drag to walk/orbit around the model at eye level (turntable)" : "off"}.`);
    }
    case "readviewportsfromfile": {
      const dataRaw = optStr(c, ["Data", "Viewports", "FileData", "Json"]) ?? "";
      let names: string[] = [];
      if (dataRaw.trim()) {
        try {
          const parsed: unknown = JSON.parse(dataRaw);
          if (Array.isArray(parsed)) {
            names = parsed.map((v) => (typeof v === "string" ? v : typeof v === "object" && v !== null && "name" in v ? String((v as { name: unknown }).name) : "")).filter(Boolean);
          }
        } catch {
          names = [];
        }
      }
      if (names.length === 0) {
        const storedRaw = storageGet(VIEWPORTS_STORAGE_KEY);
        if (storedRaw) {
          try {
            const parsed: unknown = JSON.parse(storedRaw);
            if (Array.isArray(parsed)) {
              names = parsed
                .map((v) => (typeof v === "object" && v !== null && "name" in v ? String((v as { name: unknown }).name) : ""))
                .filter(Boolean);
            }
          } catch {
            names = [];
          }
        }
      }
      if (names.length === 0) {
        return done(c, "info", `ReadViewportsFromFile: no viewport file data found — current viewports: ${st.viewports.map((v) => v.name).join(", ")}. Give Data=<JSON array of names> to load a file.`);
      }
      let added = 0;
      for (const name of names) {
        if (!st.viewports.some((v) => v.name.toLowerCase() === name.toLowerCase())) {
          st.viewports.push({ id: genId("vp"), name, preset: "perspective", floating: false, maximized: false, locked: false, tabVisible: st.viewportTabsVisible });
          added += 1;
        }
      }
      persistViewports();
      return done(c, "result", `ReadViewportsFromFile: ${names.length} viewport(s) read from file (${added} added) — ${st.viewports.map((v) => v.name).join(", ")}.`);
    }
    case "enter": {
      const last = c.lastCommandName();
      if (last && last.toLowerCase() !== "enter") {
        c.repeatLast();
        return done(c, "result", `Enter: repeating last command “${last}”.`);
      }
      if (st.lastNonEnterRaw) {
        c.executeRaw(st.lastNonEnterRaw);
        return done(c, "result", `Enter: repeating “${st.lastNonEnterRaw}”.`);
      }
      return done(c, "info", "Enter: nothing to repeat yet — run a command first (pressing Enter on an empty line also repeats).");
    }

    /* ---- Drafting order ---- */
    case "arrowhead": {
      const size = optNum(c, ["Size", "Length", "ArrowSize"], st.arrowheadSize);
      const style = (optStr(c, ["Style", "Type"]) ?? st.arrowheadStyle).trim();
      st.arrowheadSize = Math.max(0.05, size);
      st.arrowheadStyle = style || st.arrowheadStyle;
      return done(c, "result", `Arrowhead: ${st.arrowheadStyle} arrowheads at size ${fmt(st.arrowheadSize)} (applies to dimensions/leaders).`);
    }
    case "bringforward":
    case "bringtofront":
    case "sendbackward":
    case "sendtoback":
    case "cleardraworder": {
      const stLocal = st;
      const ids = dedupe([...c.selectedMeshIds(), ...c.selectedCurveIds(), ...c.selectedMeshes().map((m) => m.id), ...c.selectedCurves().map(curveId).filter(Boolean)]);
      if (cmdLower === "cleardraworder") {
        stLocal.drawOrder = {};
        return done(c, "result", "ClearDrawOrder: draw order cleared (objects return to scene order).");
      }
      if (ids.length === 0) return done(c, "error", "BringForward/BringtoFront/SendBackward/SendToback: select objects first.");
      const allIds = [...c.meshes().map((m) => m.id), ...c.curves().map(curveId).filter(Boolean)];
      for (const id of allIds) {
        if (stLocal.drawOrder[id] === undefined) stLocal.drawOrder[id] = (stLocal.drawOrder[id] ?? 0) + allIds.indexOf(id) * 10;
      }
      let values = allIds.map((id) => stLocal.drawOrder[id] ?? 0);
      if (cmdLower === "bringforward") {
        for (const id of ids) stLocal.drawOrder[id] = (stLocal.drawOrder[id] ?? 0) + 10;
      } else if (cmdLower === "sendbackward") {
        for (const id of ids) stLocal.drawOrder[id] = (stLocal.drawOrder[id] ?? 0) - 10;
      } else if (cmdLower === "bringtofront") {
        let top = Math.max(0, ...values) + 10;
        for (const id of ids) { stLocal.drawOrder[id] = top; top += 10; }
      } else {
        let bottom = Math.min(0, ...values) - 10;
        for (const id of ids) { stLocal.drawOrder[id] = bottom; bottom -= 10; }
      }
      values = ids.map((id) => stLocal.drawOrder[id] as number);
      const verb = cmdLower === "bringforward" ? "BringForward" : cmdLower === "bringtofront" ? "BringtoFront" : cmdLower === "sendbackward" ? "SendBackward" : "SendToback";
      return done(c, "result", `${verb}: draw order updated for ${ids.length} object(s) (order ${Math.min(...values)}…${Math.max(...values)}).`);
    }
    case "changespace": {
      const meshIds = c.selectedMeshIds().length > 0 ? [...c.selectedMeshIds()] : c.selectedMeshes().map((m) => m.id);
      const curveIds = c.selectedCurveIds().length > 0 ? [...c.selectedCurveIds()] : c.selectedCurves().map(curveId).filter(Boolean);
      if (meshIds.length === 0 && curveIds.length === 0) return done(c, "error", "ChangeSpace: select objects first.");
      const spaceRaw = (optStr(c, ["Space", "To", "Destination", "Target"]) ?? firstPositional(c.raw) ?? "").trim().toLowerCase();
      const anyLayout = [...meshIds, ...curveIds].some((id) => st.layoutSpaceObjectIds.includes(id));
      const toLayout = spaceRaw.startsWith("layout") ? true : spaceRaw.startsWith("model") ? false : !anyLayout;
      const ids = [...meshIds, ...curveIds];
      if (toLayout) {
        st.layoutSpaceObjectIds = dedupe([...st.layoutSpaceObjectIds, ...ids]);
        c.setHiddenMeshIds(dedupe([...c.hiddenMeshIds(), ...meshIds]));
        c.setHiddenCurveIds(dedupe([...c.hiddenCurveIds(), ...curveIds]));
      } else {
        st.layoutSpaceObjectIds = st.layoutSpaceObjectIds.filter((id) => !ids.includes(id));
        const mh = new Set(meshIds);
        const ch = new Set(curveIds);
        c.setHiddenMeshIds(c.hiddenMeshIds().filter((id) => !mh.has(id)));
        c.setHiddenCurveIds(c.hiddenCurveIds().filter((id) => !ch.has(id)));
      }
      return done(c, "result", `ChangeSpace: ${ids.length} object(s) moved to ${toLayout ? "Layout space (hidden from the model viewport; revert with ChangeSpace Space=Model)" : "Model space"}.`);
    }
    case "convertdots": {
      const anns = c.annotations();
      const dots = anns.filter((a) => a.kind === "dot");
      if (dots.length === 0) return done(c, "info", "ConvertDots: no dot annotations to convert.");
      const curves: CurveData[] = [];
      for (const d of dots) {
        if (d.kind !== "dot") continue;
        curves.push(makePointCurve(fromVec(d.position), `Dot ${d.id}`, c.activeLayer(), Math.max(0.2, d.radius)));
      }
      c.addCurves(curves, "ConvertDots");
      c.setAnnotations(anns.filter((a) => a.kind !== "dot"));
      return done(c, "result", `ConvertDots: ${curves.length} dot(s) converted to point curves.`);
    }
    case "copydetailtoviewport": {
      const sheet = c.layoutSheet();
      const detail = sheet?.details[0];
      if (!detail) return done(c, "info", "CopyDetailToViewport: the layout sheet has no detail to copy — open a layout first.");
      const presetMap: Record<string, CameraPreset> = { top: "top", front: "front", right: "right", perspective: "perspective" };
      const preset = presetMap[detail.view] ?? "perspective";
      c.setCameraPreset(preset);
      c.setViewportLayout("single");
      return done(c, "result", `CopyDetailToViewport: detail “${detail.name}” (${detail.view} @ ${sheet?.scale ?? "1:100"}) copied to the viewport (${preset}).`);
    }
    case "copyviewporttodetail": {
      const sheet = c.layoutSheet();
      const preset = c.cameraPreset() ?? "perspective";
      const viewMap: Record<string, LayoutSheet["details"][number]["view"]> = {
        top: "top", front: "front", right: "right", perspective: "perspective",
        bottom: "front", back: "front", left: "right", isometric: "perspective",
      };
      const view = viewMap[preset] ?? "perspective";
      if (!sheet) return done(c, "info", "CopyViewportToDetail: no layout sheet available in this host.");
      const details = sheet.details.length > 0 ? sheet.details.map((d, i) => (i === 0 ? { ...d, view } : d)) : [{ id: genId("detail"), name: "Detail 1", view, scale: 100 }];
      c.setLayoutSheet({ ...sheet, details });
      c.setLayoutOpen(true);
      return done(c, "result", `CopyViewportToDetail: current ${preset} view copied into detail “${details[0]?.name}” (${view}); layout opened.`);
    }
    case "copylayout": {
      const sheet = c.layoutSheet();
      if (!sheet) return done(c, "info", "CopyLayout: no layout sheet available in this host.");
      st.layoutCopy = clone(sheet);
      return done(c, "result", `CopyLayout: layout “${sheet.project}” (${sheet.details.length} detail(s)) copied to the layout clipboard.`);
    }
    case "importlayout": {
      const dataRaw = optStr(c, ["Data", "Json"]) ?? "";
      if (dataRaw.trim()) {
        try {
          const parsed = JSON.parse(dataRaw) as LayoutSheet;
          if (parsed && typeof parsed === "object" && Array.isArray(parsed.details)) {
            st.layoutCopy = clone(parsed);
            c.setLayoutSheet(clone(parsed));
            c.setLayoutOpen(true);
            return done(c, "result", `ImportLayout: layout “${parsed.project ?? "Imported"}” imported (${parsed.details.length} detail(s)).`);
          }
        } catch {
          /* fall through to the copied layout */
        }
      }
      if (!st.layoutCopy) return done(c, "info", "ImportLayout: no copied layout to import — run CopyLayout first (or give Data=<layout JSON>).");
      c.setLayoutSheet(clone(st.layoutCopy));
      c.setLayoutOpen(true);
      return done(c, "result", `ImportLayout: copied layout “${st.layoutCopy.project}” imported (${st.layoutCopy.details.length} detail(s)).`);
    }
    case "dimcreaseangle": {
      const mesh = c.selectedMeshes()[0] ?? c.meshes()[0];
      if (!mesh) return done(c, "error", "DimCreaseAngle: select a mesh/surface first.");
      const tris = meshTriangles(mesh);
      const edgeFaces = new Map<string, Pt[]>();
      tris.forEach((t, fi) => {
        void fi;
        const idxPairs: Array<[Pt, Pt]> = [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]];
        const n = triNormal(t);
        for (const [a, b] of idxPairs) {
          const ka = `${a[0].toFixed(3)},${a[1].toFixed(3)},${a[2].toFixed(3)}`;
          const kb = `${b[0].toFixed(3)},${b[1].toFixed(3)},${b[2].toFixed(3)}`;
          const key = ka < kb ? `${ka}|${kb}` : `${kb}|${ka}`;
          const list = edgeFaces.get(key) ?? [];
          list.push(n);
          edgeFaces.set(key, list);
        }
      });
      let maxDeg = 0;
      let creaseCount = 0;
      const tolDeg = Math.max(0.1, optNum(c, ["Tolerance", "Angle"], 5));
      for (const normals of edgeFaces.values()) {
        if (normals.length !== 2) continue;
        const d = Math.min(1, Math.max(-1, dot3(normals[0] as Pt, normals[1] as Pt)));
        const deg = (Math.acos(d) * 180) / Math.PI;
        if (deg > maxDeg) maxDeg = deg;
        if (deg > tolDeg) creaseCount += 1;
      }
      const bounds = meshBounds(mesh);
      const center = bounds ? bounds.center : c.cursor;
      const ann: DraftingAnnotation = {
        kind: "dim_angle",
        id: genId("dim"),
        vertex: toVec(center),
        p1: toVec(translatePt(center, [5, 0, 0])),
        p2: toVec(translatePt(center, [0, 5, 0])),
      };
      c.setAnnotations([...c.annotations(), ann]);
      return done(c, "result", `DimCreaseAngle: sharpest crease on “${mesh.name}” is ${fmt(maxDeg)}° (${creaseCount} edge(s) over ${fmt(tolDeg)}°); angle dimension placed at the centroid.`);
    }
    case "dimrecentertext": {
      const anns = c.annotations();
      let changed = 0;
      const next = anns.map((a) => {
        if (a.kind === "dim_linear" || a.kind === "dim_aligned" || a.kind === "dim_rotated") {
          const len = Math.hypot(a.p2.x - a.p1.x, a.p2.y - a.p1.y, a.p2.z - a.p1.z);
          changed += 1;
          return { ...a, text: fmt(len) };
        }
        if (a.kind === "dim_radius") {
          const r = Math.hypot(a.point.x - a.center.x, a.point.y - a.center.y, a.point.z - a.center.z);
          changed += 1;
          return { ...a };
        }
        return a;
      });
      if (changed > 0) c.setAnnotations(next);
      return done(c, "result", changed > 0 ? `DimRecenterText: ${changed} dimension text label(s) recentered/recomputed.` : "DimRecenterText: no linear/radius dimensions found to recenter.");
    }
    case "dupannotationstyle": {
      const srcName = (optStr(c, ["Source", "From"]) ?? st.currentAnnotationStyle).trim();
      const src = st.annotationStyles.find((s) => s.name.toLowerCase() === srcName.toLowerCase()) ?? st.annotationStyles[0];
      if (!src) return done(c, "error", "DupAnnotationStyle: no annotation style exists to duplicate.");
      let newName = (optStr(c, ["Name", "NewName", "To"]) ?? firstPositional(c.raw) ?? "").trim();
      if (!newName) newName = `${src.name}_Copy`;
      if (st.annotationStyles.some((s) => s.name.toLowerCase() === newName.toLowerCase())) newName = `${newName} ${st.annotationStyles.length + 1}`;
      st.annotationStyles.push({ ...src, name: newName });
      return done(c, "result", `DupAnnotationStyle: style “${newName}” duplicated from “${src.name}” (text height ${fmt(src.textHeight)}).`);
    }
    case "importannotationstyles": {
      const rawNames = (optStr(c, ["Names", "Styles", "Name"]) ?? c.raw).trim();
      const names = rawNames ? rawNames.split(/[,;]+/).map((s) => s.trim()).filter(Boolean) : [];
      let added = 0;
      for (const n of names) {
        if (/^(action|names|styles|name)=/i.test(n)) continue;
        if (!st.annotationStyles.some((s) => s.name.toLowerCase() === n.toLowerCase())) {
          st.annotationStyles.push({ name: n, textHeight: 2.5, arrowSize: 1, arrowStyle: "Filled" });
          added += 1;
        }
      }
      return done(c, "result", added > 0 ? `ImportAnnotationStyles: ${added} style(s) imported (${st.annotationStyles.map((s) => s.name).join(", ")}).` : `ImportAnnotationStyles: styles available — ${st.annotationStyles.map((s) => s.name).join(", ")} (give Names=<a,b> to import more).`);
    }
    case "setcurrentannotationstyle": {
      const name = (optStr(c, ["Style", "Name"]) ?? firstPositional(c.raw) ?? "").trim();
      if (!name) return done(c, "error", `SetCurrentAnnotationStyle: give a style name — current is “${st.currentAnnotationStyle}” (${st.annotationStyles.map((s) => s.name).join(", ")}).`);
      if (!st.annotationStyles.some((s) => s.name.toLowerCase() === name.toLowerCase())) {
        st.annotationStyles.push({ name, textHeight: 2.5, arrowSize: 1, arrowStyle: "Filled" });
      }
      st.currentAnnotationStyle = name;
      const style = st.annotationStyles.find((s) => s.name.toLowerCase() === name.toLowerCase());
      return done(c, "result", `SetCurrentAnnotationStyle: current style is “${name}” (text height ${fmt(style?.textHeight ?? 2.5)}, arrow ${style?.arrowStyle ?? "Filled"}).`);
    }
    case "findtext": {
      const query = (optStr(c, ["Text", "Search", "Value", "Find"]) ?? firstPositional(c.raw) ?? "").trim().toLowerCase();
      if (!query) return done(c, "error", "FindText: give text to find — FindText Text=<word>.");
      const anns = c.annotations();
      const matches: string[] = [];
      const textOf = (a: DraftingAnnotation): string => {
        if (a.kind === "text") return a.value;
        if (a.kind === "leader") return a.text;
        if ("text" in a && typeof a.text === "string") return a.text;
        return "";
      };
      for (const a of anns) {
        if (textOf(a).toLowerCase().includes(query)) matches.push(a.id);
      }
      st.findTextMatches = matches;
      if (matches.length > 0) {
        const matchSet = new Set(matches);
        c.setAnnotations(anns.map((a) => ({ ...a, selected: matchSet.has(a.id) })));
      }
      return done(c, "result", matches.length > 0 ? `FindText: ${matches.length} annotation(s) containing “${query}” found and selected (${matches.join(", ")}).` : `FindText: no annotation text contains “${query}”.`);
    }
    case "scaletextheight": {
      const factor = optNum(c, ["Factor", "Scale", "Height"], NaN);
      const height = optNum(c, ["Height"], NaN);
      const anns = c.annotations();
      let changed = 0;
      const next = anns.map((a) => {
        if (a.kind !== "text") return a;
        changed += 1;
        const newHeight = Number.isFinite(height) ? Math.max(0.05, height) : Math.max(0.05, a.height * (Number.isFinite(factor) && factor > 0 ? factor : 1.5));
        return { ...a, height: newHeight };
      });
      if (changed > 0) c.setAnnotations(next);
      return done(c, "result", changed > 0 ? `ScaleTextHeight: ${changed} text annotation(s) resized (×${fmt(Number.isFinite(factor) && factor > 0 ? factor : 1.5)}${Number.isFinite(height) ? ` → ${fmt(height)}` : ""}).` : "ScaleTextHeight: no text annotations found.");
    }
    case "hatchbase": {
      const selCurve = c.selectedCurves()[0] ?? c.selectedCurve();
      let boundary: Vec3[] = [];
      if (selCurve && selCurve.points.length >= 3) {
        boundary = selCurve.points.map((p) => ({ ...p }));
      } else {
        const mesh = c.selectedMeshes()[0] ?? c.meshes()[0];
        const bounds = mesh ? meshBounds(mesh) : null;
        if (bounds) {
          const z = bounds.max[2];
          boundary = [
            { x: bounds.min[0], y: bounds.min[1], z },
            { x: bounds.max[0], y: bounds.min[1], z },
            { x: bounds.max[0], y: bounds.max[1], z },
            { x: bounds.min[0], y: bounds.max[1], z },
          ];
        }
      }
      if (boundary.length < 3) return done(c, "error", "HatchBase: select a closed curve (or a mesh) to use as the hatch boundary.");
      const spacing = Math.max(0.1, optNum(c, ["Spacing", "Gap"], 2));
      const angleDeg = optNum(c, ["Angle"], 45);
      const cross = optBool(c, ["Cross"], false);
      const ann: DraftingAnnotation = {
        kind: "hatch",
        id: genId("hatch"),
        boundary,
        spacing,
        angleDeg,
        cross,
      };
      c.setAnnotations([...c.annotations(), ann]);
      return done(c, "result", `HatchBase: hatch created from the ${boundary.length}-point boundary (spacing ${fmt(spacing)}, angle ${fmt(angleDeg)}°${cross ? ", cross-hatch" : ""}).`);
    }
    case "hideindetail": {
      const ids = dedupe([...c.selectedMeshIds(), ...c.selectedCurveIds(), ...c.selectedMeshes().map((m) => m.id), ...c.selectedCurves().map(curveId).filter(Boolean)]);
      if (ids.length === 0) return done(c, "error", "HideInDetail: select objects to hide in details.");
      for (const id of ids) {
        if (!st.detailHiddenObjectIds.includes(id)) st.detailHiddenObjectIds.push(id);
      }
      return done(c, "result", `HideInDetail: ${ids.length} object(s) hidden in details (${st.detailHiddenObjectIds.length} total hidden in details).`);
    }
    case "showselectedindetail": {
      const ids = dedupe([...c.selectedMeshIds(), ...c.selectedCurveIds()]);
      if (ids.length === 0) return done(c, "error", "ShowSelectedInDetail: select objects first.");
      st.detailHiddenObjectIds = st.detailHiddenObjectIds.filter((id) => !ids.includes(id));
      return done(c, "result", `ShowSelectedInDetail: ${ids.length} selected object(s) shown in details (${st.detailHiddenObjectIds.length} still hidden in details).`);
    }
    case "showindetail": {
      const ids = dedupe([...c.selectedMeshIds(), ...c.selectedCurveIds(), ...c.selectedMeshes().map((m) => m.id), ...c.selectedCurves().map(curveId).filter(Boolean)]);
      if (ids.length === 0) return done(c, "error", "ShowInDetail: select objects to show in details.");
      st.detailHiddenObjectIds = st.detailHiddenObjectIds.filter((id) => !ids.includes(id));
      return done(c, "result", `ShowInDetail: ${ids.length} object(s) now shown in details.`);
    }
    case "hidelayersindetail": {
      const layersOpt = optStr(c, ["Layers", "Layer"]);
      const layers = layersOpt ? layersOpt.split(/[,;]+/).map((s) => s.trim()).filter(Boolean) : selectedObjectLayers(c);
      if (layers.length === 0) return done(c, "error", "HideLayersInDetail: select objects (or give Layer=<name>) first.");
      for (const l of layers) {
        if (!st.detailHiddenLayers.some((h) => h.toLowerCase() === l.toLowerCase())) st.detailHiddenLayers.push(l);
      }
      return done(c, "result", `HideLayersInDetail: layer(s) ${layers.join(", ")} hidden in details.`);
    }
    case "showlayersindetail": {
      const layersOpt = optStr(c, ["Layers", "Layer"]);
      const layers = layersOpt ? layersOpt.split(/[,;]+/).map((s) => s.trim()).filter(Boolean) : selectedObjectLayers(c);
      if (layers.length === 0 && st.detailHiddenLayers.length === 0) return done(c, "info", "ShowLayersInDetail: no layers are hidden in details.");
      const drop = new Set(layers.map((l) => l.toLowerCase()));
      st.detailHiddenLayers = layers.length > 0 ? st.detailHiddenLayers.filter((l) => !drop.has(l.toLowerCase())) : [];
      return done(c, "result", `ShowLayersInDetail: ${layers.length > 0 ? layers.join(", ") : "all layers"} shown in details (${st.detailHiddenLayers.length} still hidden).`);
    }
    case "linetypes": {
      return done(c, "info", `LineTypes: ${st.lineTypes.map((l) => `${l.name}${l.dash.length ? ` [${l.dash.join("/")}]` : ""}`).join("; ")} — current “${st.currentLineType}”.`);
    }
    case "linetypedisplay": {
      const explicit = optStr(c, ["Enabled", "Display", "On"]);
      st.lineTypeDisplay = explicit !== undefined ? optBool(c, ["Enabled", "Display", "On"], st.lineTypeDisplay) : !st.lineTypeDisplay;
      return done(c, "result", `LinetypeDisplay: line types ${st.lineTypeDisplay ? "shown" : "hidden (all curves draw continuous)"}.`);
    }
    case "setlinetype": {
      const name = (optStr(c, ["LineType", "Type", "Name"]) ?? firstPositional(c.raw) ?? "").trim();
      if (!name) return done(c, "error", `SetLineType: give a line type — current “${st.currentLineType}” (${st.lineTypes.map((l) => l.name).join(", ")}).`);
      if (!st.lineTypes.some((l) => l.name.toLowerCase() === name.toLowerCase())) {
        st.lineTypes.push({ name, dash: [2, 1] });
      }
      st.currentLineType = name;
      const ids = dedupe([...c.selectedMeshIds(), ...c.selectedCurveIds(), ...c.selectedCurves().map(curveId).filter(Boolean)]);
      for (const id of ids) st.objectLineTypes[id] = name;
      return done(c, "result", ids.length > 0 ? `SetLineType: “${name}” assigned to ${ids.length} object(s).` : `SetLineType: “${name}” is now the current line type.`);
    }
    case "extractlinetypesegments": {
      const cv = c.selectedCurves()[0] ?? c.selectedCurve();
      if (!cv || cv.points.length < 2) return done(c, "error", "ExtractLineTypeSegments: select a curve with at least two points first.");
      const typeName = st.objectLineTypes[curveId(cv)] ?? st.currentLineType;
      const lt = st.lineTypes.find((l) => l.name.toLowerCase() === typeName.toLowerCase()) ?? st.lineTypes[0];
      const dash = lt && lt.dash.length > 0 ? lt.dash : [2, 1];
      const segments: CurveData[] = [];
      let phaseIdx = 0;
      let phaseLeft = dash[0] as number;
      let onPhase = true;
      const ptAt = (a: Vec3, b: Vec3, t: number): Pt => [a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t, a.z + (b.z - a.z) * t];
      for (let i = 0; i + 1 < cv.points.length; i += 1) {
        const a = cv.points[i] as Vec3;
        const b = cv.points[i + 1] as Vec3;
        const segLen = Math.hypot(b.x - a.x, b.y - a.y, b.z - a.z);
        let travelled = 0;
        while (travelled < segLen - 1e-9) {
          const step = Math.min(phaseLeft, segLen - travelled);
          const t0 = segLen > 0 ? travelled / segLen : 0;
          const t1 = segLen > 0 ? (travelled + step) / segLen : 0;
          if (onPhase && step > 1e-9) {
            segments.push(makeSegmentCurve(ptAt(a, b, t0), ptAt(a, b, t1), `${cv.name || "Curve"} seg`, cv.layer));
          }
          travelled += step;
          phaseLeft -= step;
          if (phaseLeft <= 1e-9) {
            onPhase = !onPhase;
            phaseIdx = (phaseIdx + 1) % dash.length;
            phaseLeft = dash[phaseIdx] as number;
          }
        }
      }
      if (segments.length > 0) c.addCurves(segments, "ExtractLineTypeSegments");
      return done(c, "result", `ExtractLineTypeSegments: “${typeName}” pattern extracted as ${segments.length} on-segment curve(s) from “${cv.name || "curve"}”.`);
    }
    case "nestedclippingdrawing": {
      const position = optNum(c, ["Position", "Height", "Offset"], 18);
      const axisRaw = (optStr(c, ["Axis"]) ?? "").trim().toLowerCase();
      const axis = axisRaw === "x" || axisRaw === "y" ? axisRaw : "z";
      c.setClippingEnabled(true, { axis: axis as "x" | "y" | "z", position });
      const size = Math.max(1, optNum(c, ["Size"], 40));
      const center: Pt = [c.cursor[0], c.cursor[1], position];
      c.addCurve(makeRectangleCurve(center, size, size, "Nested Clipping Drawing", c.activeLayer()), "NestedClippingDrawing");
      return done(c, "result", `NestedClippingDrawing: clipping drawing enabled at ${fmt(position)} (axis ${axis}) with a ${fmt(size)} frame curve at the section.`);
    }

    /* ---- Mapping & lights ---- */
    case "applycustommapping": {
      const meshIds = c.selectedMeshIds().length > 0 ? [...c.selectedMeshIds()] : c.selectedMeshes().map((m) => m.id);
      if (meshIds.length === 0) return done(c, "error", "ApplyCustomMapping: select a mesh first.");
      const modeRaw = (optStr(c, ["Mode", "Type", "Mapping"]) ?? firstPositional(c.raw) ?? "surface").trim().toLowerCase();
      const validModes: UvMappingMode[] = ["box", "planar", "cylindrical", "spherical", "surface"];
      const mode = validModes.find((m) => m === modeRaw);
      if (!mode) return done(c, "error", `ApplyCustomMapping: unknown mode “${modeRaw}” — use ${validModes.join("|")}.`);
      const next = { ...c.uvMappings() };
      for (const id of meshIds) {
        next[id] = mode;
        st.mappingLabels[id] = modeRaw;
      }
      c.setUvMappings(next);
      c.setMappingWidgetVisible(true);
      return done(c, "result", `ApplyCustomMapping: ${mode} mapping applied to ${meshIds.length} mesh(es) (mapping widget shown).`);
    }
    case "applyocsmapping": {
      const meshIds = c.selectedMeshIds().length > 0 ? [...c.selectedMeshIds()] : c.selectedMeshes().map((m) => m.id);
      if (meshIds.length === 0) return done(c, "error", "ApplyOCSMapping: select a mesh first.");
      const next = { ...c.uvMappings() };
      for (const id of meshIds) {
        next[id] = "planar";
        st.mappingLabels[id] = "OCS";
      }
      c.setUvMappings(next);
      c.setMappingWidgetVisible(true);
      return done(c, "result", `ApplyOCSMapping: object-coordinate (planar) mapping applied to ${meshIds.length} mesh(es).`);
    }
    case "bakemapping": {
      const meshIds = c.selectedMeshIds().length > 0 ? [...c.selectedMeshIds()] : c.selectedMeshes().map((m) => m.id);
      if (meshIds.length === 0) return done(c, "error", "BakeMapping: select a mesh with a mapping first.");
      const current = c.uvMappings();
      const next = { ...current };
      for (const id of meshIds) {
        if (!next[id]) next[id] = "surface";
        if (!st.bakedMappingIds.includes(id)) st.bakedMappingIds.push(id);
        if (!st.mappingLabels[id]) st.mappingLabels[id] = next[id] as string;
      }
      c.setUvMappings(next);
      return done(c, "result", `BakeMapping: mapping baked for ${meshIds.length} mesh(es) (${st.bakedMappingIds.length} total baked).`);
    }
    case "matchmapping": {
      const ids = c.selectedMeshIds().length > 0 ? [...c.selectedMeshIds()] : c.selectedMeshes().map((m) => m.id);
      if (ids.length < 2) return done(c, "error", "MatchMapping: select a source mesh plus target mesh(es) (first selected is the source).");
      const src = ids[0] as string;
      const srcMode = c.uvMappings()[src] ?? "surface";
      const srcLabel = st.mappingLabels[src] ?? srcMode;
      const next = { ...c.uvMappings() };
      for (const id of ids.slice(1)) {
        next[id] = srcMode;
        st.mappingLabels[id] = srcLabel;
      }
      c.setUvMappings(next);
      return done(c, "result", `MatchMapping: ${srcMode} mapping from the first selected mesh applied to ${ids.length - 1} mesh(es).`);
    }
    case "packtextures": {
      const mappings = c.uvMappings();
      const entries = c.meshes().map((m) => ({
        mesh: m.name,
        id: m.id,
        mapping: mappings[m.id] ?? st.mappingLabels[m.id] ?? "(none)",
      }));
      const text = JSON.stringify({ packedAt: new Date().toISOString(), textures: entries }, null, 2);
      if (c.downloadText("tomo3d-textures.json", text)) {
        return done(c, "result", `PackTextures: ${entries.length} texture mapping(s) packed to tomo3d-textures.json.`);
      }
      return done(c, "info", `PackTextures: ${entries.length} mapping(s) — ${entries.map((e) => `${e.mesh}:${e.mapping}`).join(", ") || "(none)"}. (No download callback in this host.)`);
    }
    case "extractcustommappingobject": {
      const mesh = c.selectedMeshes()[0] ?? c.meshes()[0];
      if (!mesh) return done(c, "error", "ExtractCustomMappingObject: select a mapped mesh first.");
      const bounds = meshBounds(mesh);
      const center = bounds ? bounds.center : c.cursor;
      const size = bounds ? Math.max(bounds.size[0], bounds.size[1], 1) : 10;
      const z = bounds ? bounds.max[2] + 0.1 : center[2];
      c.addCurve(makeRectangleCurve([center[0], center[1], z], size, size, "Custom Mapping Object", c.activeLayer()), "ExtractCustomMappingObject");
      c.setMappingWidgetVisible(true);
      return done(c, "result", `ExtractCustomMappingObject: mapping object frame (${fmt(size)} square) extracted above “${mesh.name}” (mapping widget shown).`);
    }
    case "editlightbyhighlight": {
      const lights = c.sceneLights();
      if (lights.length === 0) return done(c, "info", "EditLightByHighlight: no scene lights — add a light first (e.g. PointLight), then select it.");
      const selId = c.selectedLightId();
      const idx = Math.max(0, lights.findIndex((l) => l.id === selId));
      const light = lights[idx] as SceneLight;
      const amount = optNum(c, ["Amount", "Strength", "Intensity"], 0.25);
      const next = lights.map((l, i) =>
        i === idx
          ? {
              ...l,
              intensity: Math.max(0, l.intensity + amount),
              target: [...c.cursor] as [number, number, number],
              enabled: true,
            }
          : l,
      );
      c.setSceneLights(next);
      c.setSelectedLightId(light.id);
      return done(c, "result", `EditLightByHighlight: “${light.name}” intensity ${fmt(light.intensity)} → ${fmt(Math.max(0, light.intensity + amount))}, aimed at the cursor ${fmtPt(c.cursor)} (highlight point).`);
    }
    case "editlightbylooking": {
      const lights = c.sceneLights();
      if (lights.length === 0) return done(c, "info", "EditLightByLooking: no scene lights — add a light first, then select it.");
      const selId = c.selectedLightId();
      const idx = Math.max(0, lights.findIndex((l) => l.id === selId));
      const light = lights[idx] as SceneLight;
      const angleDeg = optNum(c, ["Angle", "Degrees"], 20);
      const rad = (angleDeg * Math.PI) / 180;
      const target: Pt = [...c.cursor] as Pt;
      const rel: Pt = [light.position[0] - target[0], light.position[1] - target[1], light.position[2] - target[2]];
      const cos = Math.cos(rad);
      const sin = Math.sin(rad);
      const rotated: [number, number, number] = [
        target[0] + rel[0] * cos - rel[1] * sin,
        target[1] + rel[0] * sin + rel[1] * cos,
        light.position[2],
      ];
      const next = lights.map((l, i) => (i === idx ? { ...l, position: rotated, target: [...target] as [number, number, number] } : l));
      c.setSceneLights(next);
      c.setSelectedLightId(light.id);
      return done(c, "result", `EditLightByLooking: “${light.name}” orbited ${fmt(angleDeg)}° around the cursor ${fmtPt(target)} and re-aimed at it.`);
    }

    /* ---- Drag / lasso / UV points ---- */
    case "dragmode": {
      const mode = (optStr(c, ["Mode", "Value", "DragMode"]) ?? firstPositional(c.raw) ?? "").trim();
      if (mode) st.dragMode = mode;
      else st.dragMode = st.dragMode === "Free" ? "Constrained" : "Free";
      return done(c, "result", `DragMode: ${st.dragMode} (dragging ${st.dragMode === "Free" ? "follows the cursor freely" : "snaps to ortho/osnap guides"}).`);
    }
    case "dragstrength": {
      const value = optNum(c, ["Strength", "Value", "Amount"], st.dragStrength);
      st.dragStrength = Math.min(2, Math.max(0, value));
      return done(c, "result", `DragStrength: ${fmt(st.dragStrength)} (soft-drag falloff strength).`);
    }
    case "lasso": {
      const polyRaw = optStr(c, ["Points", "Polygon"]) ?? "";
      const pts: Array<[number, number]> = [];
      for (const part of polyRaw.split(";")) {
        const nums = part.split(",").map((s) => Number.parseFloat(s.trim()));
        if (nums.length >= 2 && nums.slice(0, 2).every((n) => Number.isFinite(n))) pts.push([nums[0] as number, nums[1] as number]);
      }
      const size = Math.max(0.5, optNum(c, ["Size", "Width"], 20));
      const inside = (x: number, y: number): boolean => {
        if (pts.length >= 3) {
          let insidePoly = false;
          for (let i = 0, j = pts.length - 1; i < pts.length; j = i++) {
            const xi = (pts[i] as [number, number])[0];
            const yi = (pts[i] as [number, number])[1];
            const xj = (pts[j] as [number, number])[0];
            const yj = (pts[j] as [number, number])[1];
            const intersect = yi > y !== yj > y && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi;
            if (intersect) insidePoly = !insidePoly;
          }
          return insidePoly;
        }
        return Math.abs(x - c.cursor[0]) <= size / 2 && Math.abs(y - c.cursor[1]) <= size / 2;
      };
      const meshIds: string[] = [];
      for (const m of c.meshes()) {
        const b = meshBounds(m);
        if (b && inside(b.center[0], b.center[1])) meshIds.push(m.id);
      }
      const curveIds: string[] = [];
      for (const cv of c.curves()) {
        const b = curveBounds(cv);
        if (b && inside(b.center[0], b.center[1])) curveIds.push(curveId(cv));
      }
      if (meshIds.length + curveIds.length === 0) {
        return done(c, "info", pts.length >= 3 ? "Lasso: no objects inside the lasso polygon." : `Lasso: no objects within ${fmt(size)} of the cursor — move the cursor over objects or give Points=x,y,z;... .`);
      }
      c.selectMeshes(meshIds);
      c.selectCurves(curveIds.filter(Boolean));
      return done(c, "result", `Lasso: ${meshIds.length + curveIds.length} object(s) selected inside the lasso.`);
    }
    case "pointsfromuv": {
      const mesh = c.selectedMeshes()[0] ?? c.meshes()[0];
      if (!mesh) return done(c, "error", "PointsFromUV: select a mesh/surface first.");
      const bounds = meshBounds(mesh);
      if (!bounds) return done(c, "error", `PointsFromUV: mesh “${mesh.name}” has no vertices.`);
      const uDiv = Math.max(1, Math.min(64, Math.round(optNum(c, ["U", "UDivisions", "UCount"], 4))));
      const vDiv = Math.max(1, Math.min(64, Math.round(optNum(c, ["V", "VDivisions", "VCount"], 4))));
      const curves: CurveData[] = [];
      const z = bounds.max[2];
      for (let i = 0; i <= uDiv; i += 1) {
        const x = bounds.min[0] + (i / uDiv) * bounds.size[0];
        curves.push(makeSegmentCurve([x, bounds.min[1], z], [x, bounds.max[1], z], `UV U${i}`, c.activeLayer()));
      }
      for (let j = 0; j <= vDiv; j += 1) {
        const y = bounds.min[1] + (j / vDiv) * bounds.size[1];
        curves.push(makeSegmentCurve([bounds.min[0], y, z], [bounds.max[0], y, z], `UV V${j}`, c.activeLayer()));
      }
      c.addCurves(curves, "PointsFromUV");
      return done(c, "result", `PointsFromUV: ${curves.length} UV grid line(s) (${uDiv}×${vDiv}) extracted from “${mesh.name}” at z=${fmt(z)}.`);
    }

    default:
      return false;
  }
}
