import type { CanonicalBoxInput,createCanonicalBoxService } from "./app/rhino/canonicalBox";
import type { CanonicalExtrusionInput } from "./app/rhino/canonicalExtrusion";
import type { ExtrudeSelection } from "./ai/selectedExactExtrudeIntent";
import { parseExplicitCanonicalBox } from "./app/rhino/canonicalBoxInput";
import { isPlatformFunctionKey } from "./app/platformKeys";
import {certifyPackedMixedDxf,type PackedMixedDxfReceipt} from "./cad/packedMixedDxfReceipt";
import { createPackedViewportCadLeases, packedCadProofImport } from "./viewport/packedCadViewportProof";
import { captureCadDrawingBatch,prepareDrawingExtrusion,type CadDrawingBatch } from "./app/aiDrawingEvidence";
import { readBrandPreference } from "./core/brandStorage";
import type { PhysicalEdgePick } from "./viewport/marqueeSelect";
import { bindNativeBoxCreation, type BoxBirth } from "./app/rhino/nativeBox/stage";
import type { PilotScope } from "./app/rhino/nativeBox/pilot";
import { tomoAiCommandPrompt } from "./ai/commandPrompt";
import { namedLayerTarget, stageCurrentLayerMove } from "./app/rhino/currentLayerMove";
import { drawingInputNotice,usesLocalDrawingCandidate } from "./ai/drawingIntent";
import { MAX_ELEVATION_MESHES } from "./ai/selectedElevation";
import { openVisibilityCounts,openVisibilityHint } from "./app/openVisibilityHint";
import { setLayerMask, trimLayerOwners } from "./app/layerMasks";
import { selectedRenderMeshes } from "./app/selectedRender";
import { prepareSelectedMove, selectedMoveLabel } from "./app/selectedMoveReceipt";
import { singleExtrudeProfile } from "./app/rhino/curveExtrudeSelection";
import { copiedBlockPatch } from "./app/blockCopy";
import { stageSeparateInsert } from "./app/memberInsert";
import { stageBlockAppearance } from "./app/blockAppearance";
import { stageBlockMoves } from "./app/blockMove";
import { stageCurveBlockMoves } from "./app/curveBlockMove";
import { stageBlockDeletion } from "./app/blockDeletion";
import { removeDeletedGroupMembers } from "./app/groupDeletion";
import { stageExactDelete } from "./app/rhino/exactDelete";
import { planGlobalSelection, planLastSelection } from "./app/globalSelection";
import { planGroupEditEntrySelection } from "./app/groupEditSelection";
import { stageOrdinaryDelete } from "./app/ordinaryDeleteGuard";
import { stageOrdinaryMove } from "./app/ordinaryMove";
import { captureCadSelection, sameCadSelection } from "./app/captureCadSelection";
import { blockObjectAxis } from "./viewport/blockObjectAxis";
import { guardBlockCopy } from "./app/guardBlockCopy";
import { beginBlockBatch } from "./app/blockBatch";
import { beginBlockGumball } from "./app/blockGumball";
import { useSubDEdgeFilter } from "./app/useSubDEdgeFilter";
import { useRevolveSubD, revolveFields } from "./rhino/useRevolveSubD";
import { beginChamfer, pickChamferLine } from "./rhino/chamferCommand";
import { applyCornerEdit } from "./rhino/cornerEdit";
import { beginFillet, pickFilletLine } from "./rhino/filletCommand";
import { useKnifeStrip } from "./rhino/useKnifeStrip";
import { useMatchSubD } from "./rhino/useMatchSubD";
import { beginCell } from "./rhino/unitCell";
import { standaloneTargets } from "./app/standaloneTargets";
import { explicitArrayComplete, rectangularArrayOffsets } from "./rhino/rectangularArray";
import { stageArrayOffsets, stageLegacyArray } from "./app/legacyArray";
import { canMeasureVolume } from "./core/meshVolumeGate";
import { hasClosedSubDCage } from "./app/subDClosure";
import { copiedArchProps } from "./app/copiedArchProps";
import { stageAffineSubDCages } from "./app/affineSubDCages";
import { useLoftSubD } from "./rhino/useLoftSubD";
import { ChunkSuspense as Suspense, endColdStart } from "./app/chunkRecovery";
import { lazy, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import type { ChangeEvent, CSSProperties, PointerEvent as ReactPointerEvent } from "react";
import {
  Activity,
  AlertTriangle,
  CheckCircle2,
  ChevronLeft,
  ChevronRight,
  Download,
  GripVertical,
  Keyboard,
  Layers,

  SlidersHorizontal,
  Sun,
  Timer,
  X,
} from "lucide-react";
/* Q-8B: keep index-*.js < 700 kB — the 3D viewport (and its Three.js scene
   code) is its own lazy chunk instead of weighing down the entry chunk. */
declare const __NATIVE_3DM_BOX_DEV__:boolean;
declare const __CANONICAL_HANDLES__:boolean;
declare const __CANONICAL_KERNEL__:boolean;
const NativeBoxDevPanel=__NATIVE_3DM_BOX_DEV__ ?
  lazy(()=>import("./app/rhino/nativeBox/NativeBoxDevPanel")) : null;

const Viewport3D = lazy(() => import("./components/Viewport3D"));
const BlueprintCanvas = lazy(() => import("./components/BlueprintCanvas"));
/* Q-13B: Rhino 9 floating Selection Filter dock (own lazy chunk). */
const SelectionFilterBar = lazy(() => import("./components/SelectionFilterBar"));
import { stopViewportToolKeys } from "./components/stopViewportToolKeys";
import { sampleTrayObjectBrush, stageTrayMaterial, stageTrayObjectBrush, trayEditableMeshes } from "./app/sketchUpMaterial";
import { NO_SKETCHUP_MATERIAL_IDS, useSketchUpMaterialView } from "./app/useSketchUpMaterialView";
import type { TrayObjectBrush, TrayMaterialEdit } from "./app/sketchUpMaterial";
import { armLocalComponent, armLocalComponentCreation, localComponentChoice, type LocalComponentCreationScope, type LocalComponentWorkspace } from "./app/localComponentPlacement";
import type { LocalComponentMenu } from "./components/sketchUpTools/SketchupLocalComponents";
import type { SketchUpTraySection } from "./components/sketchUpTray/SketchUpTray";
import type { SketchUpWorkbenchTrayProps } from "./components/sketchUpTray/SketchUpWorkbenchTray";
const SketchUpWorkbenchTray = lazy(() => import("./components/sketchUpTray/SketchUpWorkbenchTray"));
import type { SelectionFilterState } from "./components/SelectionFilterBar";
/* Q-23B: type-only — the runtime Grasshopper importer stays lazy
   (dynamic import in importGrasshopperFile) out of the entry chunk. */
import type { BlueprintCommentGroup } from "./components/BlueprintCanvas";
/* Q-20B: Rhino 9 floating Sun & Shadow Study panel (own lazy chunk, so
   SunStudyPanel-*.js splits out of the entry bundle). The pure solar
   engine in rhino/sunStudy is tiny and dependency-free, so App imports
   it statically for the live render sync. */
const SunStudyPanel = lazy(() => import("./components/SunStudyPanel"));
import {
  DEFAULT_SUN_STUDY_STATE,
  computeSolarPosition,
  createSunStudyState,
  formatSolarTime,
} from "./rhino/sunStudy";
import type { SunStudyState } from "./rhino/sunStudy";
import { flushSync } from "react-dom";
import CommandBar from "./components/CommandBar";
import { validSketchLockPreview, type SketchAxisLock } from "./viewport/sketchAxis";
import { createSketchMoveDirection, isSketchMoveDirectionStep } from "./app/rhino/sketchMoveDirection";
import { canSketchPullReplace, isSketchViewportTool, sketchKey } from "./viewport/sketchKeys";
import { commandPhysicalText, isCommandImeKey } from "./rhino/commandPhysicalKeys";
import type { ActivePromptState } from "./components/CommandBar";
import { contextTargetCommands, planContextTarget, type ContextPlan } from "./viewport/contextTarget";
import type { FrontHit } from "./viewport/frontContextHit";
import type { ViewportContextPosition } from "./viewport/viewportContext";
const ViewportContextMenu = lazy(() => import("./components/ViewportContextMenu"));
const MiddleMousePopup = lazy(() => import("./components/MiddleMousePopup"));
import { RhinoLeftSidebar, RhinoTopToolbar } from "./components/RhinoToolbars";
import type { RibbonTabId } from "./components/RhinoToolbars";
import { SUPER_LINE, resolveSketchCommandInput } from "./rhino/sketchSuperLine";
import { SketchupToolStrip } from "./components/SketchupToolStrip";
import RhinoStatusBar from "./components/RhinoStatusBar";
import { SketchupStatus, SketchupTopToolbar } from "./components/SketchupChrome";
const KineticTimeline = lazy(() => import("./components/KineticTimeline"));
import { ViewportProfileSwitch } from "./components/ViewportProfileSwitch";
import { RhinoMenuBar } from "./components/RhinoMenuBar";
import { SkipToStandard } from "./components/SkipToStandard";
import { planarMeshNormal } from "./viewport/gumball";
import type { SurfaceExtrudeHost } from "./viewport/surfaceExtrude";
import {
  WORLD_FRONT_CPLANE,
  WORLD_RIGHT_CPLANE,
  WORLD_TOP_CPLANE,
  cplaneFromNormal,
  cplaneFromPoints,
  isCPlaneState,
  normalizeCPlane,
} from "./viewport/cplane";
import type { CPlaneState } from "./viewport/cplane";
const NamedViewsPopover = lazy(() => import("./components/NamedViewsPopover"));
import { DeferredPanel } from "./components/DeferredPanel";
const TomoAIPanel = lazy(() => import("./components/TomoAIPanel"));
import type { TomoAIPromptSignal } from "./components/TomoAIPanel";
import { createImportedDrawingSheetSession } from "./ai/importedDrawingSheetSession";
import type { NamedViewBookmark } from "./components/NamedViewsPopover";
const LayoutSheetView = lazy(() => import("./components/LayoutSheetView"));
/* Q-25B/Q-25: Make2D/Contour/Section/Silhouette engines are lazy-loaded
   via the cached dynamic import of ./viewport/lazyViewportOps inside
   executeParsed. Only the erased type import remains static; the sync
   layout-sheet initializer value is inlined below (same values as
   defaultLayoutSheet) so App never statically imports drafting. */
import type { DraftingAnnotation, LayoutSheet, Make2DView } from "./viewport/drafting";

// Settings must remain accessible after an open tab outlives a deployment.
import RhinoOptionsModal from "./components/RhinoOptionsModal";
const ArchInspector = lazy(() => import("./components/ArchInspector"));
const RhinoLayerPanel = lazy(() =>
  import("./components/RhinoLayerPanel").then((m) => ({ default: m.RhinoLayerPanel })),
);
/* Q-24B: Plug-in Manager modal is LAZY-LOADED so it and the plug-in
   engines stay out of the entry chunk (index-*.js < 700 kB). */
const PluginManagerModal = lazy(() => import("./components/PluginManagerModal"));
/* Wave C-1I: native AutoCAD DXF/DWG import dialog (own lazy chunk). */
const CadImportModal = lazy(() => import("./components/CadImportModal"));
import type {MixedCadImportConfirmation,MixedCadImportLane} from "./components/CadImportModal";
import type {MixedCadWorkerSession} from "./cad/mixedCadWorkerClient";
import {mayRouteMixedCadImport} from "./cad/mixedCadImportRoute";
import { retainedImportBounds } from "./cad/retainedImportBounds";
import { retainedExportNotice } from "./cad/retainedExportNotice";
import { finishRetainedChooser } from "./cad/retainedChooserState";
import { importArrival, type ImportBounds } from "./cad/importArrival";
import { mixedGroupPick } from "./rhino/mixedGroupPick";
import { skpGroups } from "./cad/skpGroups";
import { allocateCadIds } from "./cad/allocateCadIds";
import { releaseLayerIsolation, stageLayerIsolation, type LayerIsolationState } from "./cad/layerIsolation";
import { readDxf } from "./cad/readDxf";
import { decodeDxfImport, DXF_ENCODING_ERROR, dxfEncodingGuidance } from "./cad/decodeDxfImport";
import { DWG_PILOT_MAX_BYTES, DWG_PILOT_MIN_BYTES, readCadSource } from "./cad/readCadSource";
import type { CalibrationImportConfirmation, PendingCadCalibrationImport } from "./cad/pendingCadCalibrationImport";
import type { CadImportOptions, CadParsedDocument, CadSceneImportResult, DwgHeaderInfo } from "./cad/tomoCad";
import {
  DEFAULT_ARCH_LEVELS,
  DEFAULT_RHINO_OPTIONS,
  defaultArchProps,
  deleteSubObjectFaceLocal,
  insetFaceLocal,
  pushPullFaceLocal,
  resizeMeshToDimensions,
} from "./rhino/arch";
import { useWallCutPreference, wallCutPreference } from "./rhino/wallCutPreference";
import { isCurrentViewportGesture, subscribeViewportInteractionTransition, useViewportInteractionProfile, viewportInteractionGeneration, viewportInteractionProfile } from "./rhino/interactionPreference";
import { retireWorkspaceInteractionDraft } from "./rhino/workspaceInteractionDraft";
import { superLineFaceSplitPreference, useSuperLineFaceSplitPreference } from "./rhino/superLineFaceSplitPreference";
import {
  computeMeshStats,
  createCurvePrimitive,
  createPrimitiveMesh,
  export3dm,
  exportDxf,
  exportGlb,
  exportGltf,
  exportIges,
  exportObj,
  exportPdf,
  exportPly,
  exportStep,
  exportStl,
  exportSvg,
  extrudeCurveLocal,

  getCatalog,
  isTauriRuntime,
  pipeCurveLocal,
  transformMeshLocal,
} from "./api/bridge";
import { applySelectionFilterCommand, parseRhinoMacro } from "./rhino/macroRunner";
import {
  executeGapFillR67CommandLazy,
  executeGapFillR68CommandLazy,
  executeWorkflowCommandR69Lazy,
  executeGapFillR610CommandLazy,
  executeGapFillR611CommandLazy,
  executeGapFillR92CommandLazy,
  isGapFillPackLoaded,
} from "./rhino/lazyGapFillLoader";
import { isR610Command } from "./rhino/r610Names";
import { captureBooleanPair, verifiedSolidBooleanResult } from "./app/rhino/booleanPair";
import { MeshCsgEmptyResult } from "./core/geometry/meshCsgEmpty";
import { captureMeshTargets } from "./app/rhino/meshTargets";
import { beginFaceCopy } from "./app/rhino/faceCopyEdit";
import { mixedSelName } from "./app/rhino/mixedSelName";
import { runExactWorldFront } from "./app/rhino/exactWorldFront";
import { explicitCanonicalExtrusion } from "./app/rhino/explicitCanonicalExtrusion";
import { canonicalPushPullInput } from "./app/rhino/canonicalPushPullInput";
import { rhinoFaceEditOwner } from "./app/rhino/faceEditOwner";
import { joinMeshes } from "./app/rhino/joinMeshes";
import { joinOpenLines } from "./app/rhino/joinOpenLines";
import { EMPTY_WALL_OBSTACLES, type WallScope } from "./app/rhino/wallHole";
import { useExactPreview } from "./app/rhino/useExactPreview";
import { lockFacePlane } from "./rhino/facePlane";
import { makeRectangleSurface } from "./core/geometry/rectangleSurface";
import { makeCircleSurface } from "./core/geometry/circleSurface";
import { createSketchRectangleRegionStore } from "./app/rhino/sketchRectangleRegionStore";
import { createSketchRectanglePicker } from "./app/rhino/sketchRectanglePicker";
import { createSketchRectangleDividerEditor } from "./app/sketchRectangleDividerEdit";
import { captureFacePick, editableFaceSource, type PushPullEdit } from "./app/rhino/pushPullEdit";
import { armSketchPushPull } from "./app/rhino/sketchPushPull";
import { armSketchExactBoxPull, sketchExactBoxTarget } from "./app/rhino/sketchExactBoxPull";
import { sketchPullOwner } from "./app/rhino/sketchPullOwner";
import { MAX_OWNED_PENCIL_EDGES, planPencilClosure } from "./app/rhino/pencilStroke";
import { createSuperLineAuthority, planSuperLineSplit, type SuperLineEdgeReceipt } from "./app/rhino/superLineSplit";
import type { SketchPullHost } from "./viewport/sketchPullInput";
import {isRectanglePencilRimHit} from "./viewport/rectanglePencilRim";
import { formatCoordinateTriple, formatMeasurement, parseModelLength } from "./core/measurement";
/* Q-21B: type-only import (erased at build) — the runtime layer-state
   manager is lazy-loaded via dynamic import() below. */
import type { LayerStateEntry, SavedLayerState } from "./rhino/layerStates";
import { DocumentStore, type DocumentUndoScope } from "./app/documentStore";
import { createOpenGate, readOpenFile, type OpenProjectPayload, type OpenTicket } from "./app/projectOpen";
/* Q-16B: type-only import (erased at build) — the runtime serializer is
   lazy-loaded via dynamic import() below so the entry chunk stays small. */
import type { Tomo3DCommentGroup, Tomo3DProjectFile } from "./core/projectIO";
import { firstVisibleReference, type ReferenceImage } from "./core/referenceImage";
import { ReferenceImagesPanel } from "./components/ReferenceImagesPanel";
/* Q-25B: the SubD runtime (Catmull-Clark engine + Rhino 7 suite re-exported
   via `./core/geometry/subd`) is lazy-loaded through the cached dynamic
   `loadSubdModule()` helper below so it stays out of the entry chunk
   (`index-*.js` < 600 kB). Only the erased type import remains static. */
import type { SubDCage } from "./core/geometry/subd";
import type { ClippingPlaneConfig } from "./viewport/controlPoints";
/* Q-25B: rhino8 clipping/CPlane engines are lazy-loaded via a cached
   dynamic import inside executeParsed (all uses are command branches). */
import type { ClippingSectionState } from "./viewport/rhino8";
/* Q-25B/Q-25: mesh-repair/reduce engines are lazy-loaded via the cached
   dynamic import of ./viewport/lazyViewportOps inside executeParsed.
   Only the erased type import remains static; the sync overlay
   initializer value is inlined below (same values as
   DEFAULT_ANALYSIS_OVERLAYS) so App never statically imports it. */
import type { AnalysisOverlayState, MeshEditResult } from "./viewport/analysisModes";
import { createSceneLight } from "./viewport/lights";
import type { SceneLight, SceneLightKind } from "./viewport/lights";
import { loadGraphicsQuality, resolveEffectiveUiScale } from "./viewport/graphicsQuality";
import type { UvMappingMode } from "./viewport/uvMapping";
import {
  DEFAULT_MMB_COMMANDS,
  RHINO_COMMAND_CATALOG,
  formatCommandOptions,
  findCommandSpec,
  resolveCommandInput,
  suggestCommands,
} from "./rhino/commands";
import type { ParsedCommand, RhinoCommandSpec } from "./rhino/commands";
import {
  computeDimmedIdsForEditMode,
  expandSelectionForGroupsAndBlocks,
  labelForEditContext,
  propagateBlockAddition,
  resolveDoubleClickTarget,
  syncBlockSiblingsDelta,
} from "./rhino/groupEdit";
import type { GroupEditContext } from "./rhino/groupEdit";
import {
  applyInteractivePoint,
  applyInteractiveTextInput,
  componentScale1D,
  computeInteractivePreview,
  finishInteractiveSession,
  isInteractiveViewportCommand,
  scaleMeshAlongAxis,
  scaleCurveAlongAxis,
  shouldCommitDefaultOnEmptyEnter,
  startInteractiveSession,
  resetSketchPencilStroke,
  updateInteractiveSelection,
  validRhinoLineLength,
} from "./rhino/interactive";
import { parsePolarAxis, polarCenter } from "./rhino/polarAxis";
import { polarTransforms } from "./rhino/polarCopies";
import type { SessionStepOutcome } from "./rhino/interactive";
import { interactiveAffine } from "./rhino/interactiveAffine";
import { includesCurveTargets, editCurves, unsupportedScale2D } from "./rhino/translateCurves";
import { surfaceExtrusionArgs } from "./rhino/surfaceExtrusionArgs";
import { createPushPullTextIntent, readPushPullInput } from "./app/rhino/pushPullInput";
import { explicitExtrusionOptions } from "./rhino/extrusionDistance";
import { whatCurveLabel } from "./rhino/circularSamples";
import { planPropertyScope } from "./app/rhino/propertyScope";
import { explicitDistance } from "./rhino/distanceExplicit";
import { explicitScaleRotate, scaleRotateUsage } from "./rhino/explicitScaleRotate";
import { insetRatio } from "./rhino/insetRatio";
import { explicitScale1D } from "./rhino/scale1dExplicit";
import { t } from "./i18n";
import type { AppLanguage } from "./i18n";
import type {
  ArchLevelDef,
  ArchObjectProps,
  BlueprintGraph,
  CameraPreset,
  CommandLogEntry,
  CurveData,
  DisplayMode,
  EvaluationResult,
  GumballMode,
  GumballTransformDelta,
  InteractiveSessionState,
  OsnapFilters,
  PencilSurfaceRimHit,
  NodeSpec,
  PinValue,
  RhinoOptionsState,
  SubObjectSelection,
  SubObjectKind,
  SubDSelectionMode,
  TriMeshData,
  Vec3,
  ViewportLayout,
} from "./types/blueprint";
import { DEFAULT_OSNAP_FILTERS } from "./types/blueprint";

import type {
  AidKey,
  CurveTransformOptions,
  DockTab,
  DocSnapshot,
  KeyboardActions,
  LayoutMode,
  LayerState,
  ModelState,
  Pt,
} from "./app/types";
import { readLayoutPreference, rememberLayoutPreference } from "./app/layoutPreference";
import { createWorkspaceLayoutLink, finishWorkspaceSplitter, workspaceSplitterRatioAt, type WorkspaceSplitterPress } from "./app/workspaceLayoutLink";
import {
  BOOLEAN_OPS,
  CAMERA_BY_COMMAND,
  CURVE_KINDS,
  DEFAULT_AIDS,
  DEFAULT_LAYERS,
  DISPLAY_BY_COMMAND,
  EMPTY_GRAPH,
  LAYER_PALETTE,
  MESH_COLORS,
  PRIMITIVE_KINDS,
} from "./app/constants";
import { copyTranslationUsage, explicitCopyTranslation, namedTranslation } from "./rhino/namedTranslation";
import {
  clone,
  collectArgPoints,
  findOptString,
  fmt2,
  fmtVec,
  loftCurvesLocal,
  parseNumOpt,
  parseVecOpt,
  revolveCurveMeshLocal,
  rgbCss,
  uid,
} from "./app/sceneHelpers";
import { updateMeshIds } from "./viewport/selectionGesture";
import { SubDRegionSession } from "./app/subdRegionSession";
import { blockMemberIndex } from "./core/projectRelations";
import { invertSubObjects } from "./app/invertSubObjects";
import type { GuardedEdgePick } from "./app/rhino/guardedEdgePick";
import { SubDChainSession } from "./app/subdChainSession";
import { dxfLayerScope } from "./app/dxfLayerScope";
import { draftingVisibleGeometry } from "./app/draftingVisibility";
import { gltfExportScope } from "./app/gltfExportScope";
import { dxfExportIssue, dxfScope, selectedOption } from "./app/dxfScope";
import { hasNativeFillOptions, isNativeSubDEdit, isSoftCreaseEdit, stageNativeSubDEdit } from "./app/nativeSubDEdit";
const ShortcutsPanel = lazy(() => import("./app/ShortcutsPanel"));
import { readGrasshopperFile } from "./app/readGrasshopperFile";
import { ghImportNotice } from "./core/blueprint/ghImportNotice";
import { fillCurveSlot } from "./core/blueprint/fillCurveSlot";
import { resolveBlueprintBake } from "./core/blueprint/bakeOwnership";
import { useBlueprintRuntime } from "./app/useBlueprintRuntime";
import { useRhinoOptions } from "./app/useRhinoOptions";
import { createModelOptionsRef,optionsWithModelUnits,prepareModelOptionsUiChange } from "./app/modelUnits";

/* ------------------------------------------------------------------ */
/* NamedView camera bookmarks (Rhino 9 `NamedView`)                    */
/* ------------------------------------------------------------------ */

const NAMED_VIEWS_STORAGE_KEY = "tomo3d.namedViews" + ".v1";

type CapturedCamera = {
  position: [number, number, number];
  target: [number, number, number];
};

type PendingExplicitEdit = { session: object; name: string; cancelled: boolean };

type RestoreCameraSignal = {
  seq: number;
  position: [number, number, number];
  target: [number, number, number];
};

/* ------------------------------------------------------------------ */
/* Rhino 6 groups / block instances / history / named CPlanes          */
/* ------------------------------------------------------------------ */

interface ObjectGroup {
  name: string;
  ids: string[];
}

interface BlockDef {
  name: string;
  basePoint: [number, number, number];
  meshes: TriMeshData[];
  curves: CurveData[];
}

interface BlockInstance {
  id: string;
  blockName: string;
  insertion: [number, number, number];
  scale: number;
  angleDeg: number;
  objectIds: string[];
}

const NAMED_CPLANES_STORAGE_KEY = "tomo3d.namedCPlanes." + "v1";

function loadNamedCPlanes(): Record<string, CPlaneState> {
  try {
    const raw = readBrandPreference(window.localStorage, NAMED_CPLANES_STORAGE_KEY);
    if (!raw) return {};
    const parsed: unknown = JSON.parse(raw);
    if (!parsed || typeof parsed !== "object") return {};
    const out: Record<string, CPlaneState> = {};
    for (const [key, value] of Object.entries(parsed as Record<string, unknown>)) {
      if (isCPlaneState(value)) out[key] = value;
    }
    return out;
  } catch {
    return {};
  }
}

function saveNamedCPlanes(map: Record<string, CPlaneState>): void {
  try {
    window.localStorage.setItem(NAMED_CPLANES_STORAGE_KEY, JSON.stringify(map));
  } catch {
    /* persistence is best-effort */
  }
}

/** Watertight check: every triangle edge is shared by exactly two triangles. */
function meshIsClosed(m: TriMeshData): boolean {
  const count = new Map<string, number>();
  const tri = m.indices.length > 0 ? m.indices : m.positions.map((_, i) => i);
  for (let i = 0; i + 2 < tri.length; i += 3) {
    const ids = [tri[i] as number, tri[i + 1] as number, tri[i + 2] as number];
    for (let e = 0; e < 3; e += 1) {
      const a = ids[e] as number;
      const b = ids[(e + 1) % 3] as number;
      const key = a < b ? `${a}_${b}` : `${b}_${a}`;
      count.set(key, (count.get(key) ?? 0) + 1);
    }
  }
  if (count.size === 0) return false;
  for (const n of count.values()) if (n !== 2) return false;
  return true;
}

/** Geometry fingerprint used by SelDup. */
function meshSignature(m: TriMeshData): string {
  const pts = m.positions
    .map((p) => `${p[0].toFixed(3)},${p[1].toFixed(3)},${p[2].toFixed(3)}`)
    .join(";");
  return `${pts}|${m.indices.length}`;
}

/** Axis-aligned bounds of a point soup (used by DimArea / DimVolume / Hatch). */
function boundsOfPoints(points: [number, number, number][]): { min: Pt; max: Pt } | null {
  if (points.length === 0) return null;
  const min: Pt = [Infinity, Infinity, Infinity];
  const max: Pt = [-Infinity, -Infinity, -Infinity];
  for (const p of points) {
    for (let i = 0; i < 3; i += 1) {
      const value = p[i] as number;
      if (value < (min[i] as number)) min[i] = value;
      if (value > (max[i] as number)) max[i] = value;
    }
  }
  return { min, max };
}

/** Merge a list of meshes into one mesh (attributes concatenated, indices offset). */
function mergeMeshList(meshes: TriMeshData[], name: string): TriMeshData | null {
  if (meshes.length === 0) return null;
  const first = meshes[0] as TriMeshData;
  const out: TriMeshData = {
    id: "",
    name,
    layer: first.layer,
    color: [...first.color] as [number, number, number],
    positions: [],
    normals: [],
    indices: [],
    edges: [],
  };
  for (const m of meshes) {
    const base = out.positions.length;
    out.positions.push(...m.positions.map((p) => [...p] as [number, number, number]));
    out.normals.push(...m.normals.map((n) => [...n] as [number, number, number]));
    const idx = m.indices.length > 0 ? m.indices : m.positions.map((_, i) => i);
    out.indices.push(...idx.map((i) => i + base));
    out.edges.push(...m.edges.map((e) => [...e] as [number, number, number]));
  }
  return out;
}

async function nativeMeshBoolean(
  op: "Union" | "Difference" | "Intersection",
  a: TriMeshData,
  b: TriMeshData,
): Promise<TriMeshData> {
  const { meshCsg } = await import("./core/geometry/meshCsg");
  return meshCsg(op, a, b);
}

function isFiniteVec3(value: unknown): value is [number, number, number] {
  return (
    Array.isArray(value) &&
    value.length === 3 &&
    value.every((v) => typeof v === "number" && Number.isFinite(v))
  );
}

function isNamedViewBookmark(value: unknown): value is NamedViewBookmark {
  if (!value || typeof value !== "object") return false;
  const v = value as Record<string, unknown>;
  return (
    typeof v["id"] === "string" &&
    v["id"].length > 0 &&
    typeof v["name"] === "string" &&
    isFiniteVec3(v["position"]) &&
    isFiniteVec3(v["target"]) &&
    typeof v["createdAt"] === "number" &&
    Number.isFinite(v["createdAt"])
  );
}

function loadNamedViews(): NamedViewBookmark[] {
  try {
    const raw = readBrandPreference(window.localStorage, NAMED_VIEWS_STORAGE_KEY);
    if (!raw) return [];
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed.filter(isNamedViewBookmark);
  } catch {
    return [];
  }
}

/* ------------------------------------------------------------------ */
/* Q-25B: cached lazy loader for the SubD engine chunk. The module is
   fetched on first SubD command (and warmed on mount below); the sync
   control-point callback reads `subdModuleCache` once it has landed. */
/* ------------------------------------------------------------------ */

type SubdModule = typeof import("./core/geometry/subd");
let subdModulePromise: Promise<SubdModule> | null = null;
let subdModuleCache: SubdModule | null = null;

function loadSubdModule(): Promise<SubdModule> {
  if (!subdModulePromise) {
    subdModulePromise = import("./core/geometry/subd").then((mod) => {
      subdModuleCache = mod;
      return mod;
    });
  }
  return subdModulePromise;
}

/* Q-25B: generic cached lazy loaders for the remaining heavy engines whose
   only App uses live inside the async executeParsed command executor. */
function makeCachedLoader<T>(factory: () => Promise<T>): () => Promise<T> {
  let cached: Promise<T> | null = null;
  return () => {
    cached ??= factory();
    return cached;
  };
}

/* Q-25: single lazy barrel (never statically imported) so drafting.ts and
   analysisModes.ts stay out of the entry chunk with no Vite
   static+dynamic import warnings. */
const loadLazyViewportOps = makeCachedLoader(() => import("./viewport/lazyViewportOps"));
const loadRhino8Module = makeCachedLoader(() => import("./viewport/rhino8"));

/* ------------------------------------------------------------------ */
/* App                                                                 */
/* ------------------------------------------------------------------ */

const exactStepIssue = "STEP export does not preserve exact solids. Use Save to preserve the B-Rep.";
const tomo3dmLabel = "TOMO 交换格式（非 Rhino 原生 3DM） / TOMO exchange (not native Rhino 3DM)";

function cplaneForReference(image: ReferenceImage): CPlaneState {
  const base = image.plane === "top" ? WORLD_TOP_CPLANE : image.plane === "front" ? WORLD_FRONT_CPLANE : WORLD_RIGHT_CPLANE;
  const origin: Pt = image.plane === "top" ? [0, 0, image.origin.z]
    : image.plane === "front" ? [0, image.origin.y, 0] : [image.origin.x, 0, 0];
  return { ...base, origin };
}

export default function App() {
  const [workspaceLayoutBoot] = useState(() => {
    const baseline = {mode:readLayoutPreference(),ratio:0.68};
    const link = createWorkspaceLayoutLink(import.meta.env.VITE_TOMO_WORKSPACE_LAYOUT_PREFS === "1",
      viewportInteractionProfile(),baseline,()=>window.localStorage);
    return {link,live:link?.initial??baseline};
  });
  const workspaceLayoutLink=workspaceLayoutBoot.link;
  const [layoutMode, setLayoutMode] = useState<LayoutMode>(workspaceLayoutBoot.live.mode);
  const layoutModeRef=useRef(layoutMode);
  layoutModeRef.current=layoutMode;
  const [catalog, setCatalog] = useState<NodeSpec[]>([]);
  const [status, setStatus] = useState("Ready — Ctrl+B compiles the blueprint.");
  const {
    graph, graphRef, changeGraph, result, resultRef, replaceResult,
    compiling, autoEval, setAutoEval, compileGraph,
  } = useBlueprintRuntime(setStatus);
  const [selectedNodeId, setSelectedNodeId] = useState<string | null>(null);
  /* Q-23B: Blueprint comment groups owned here so Grasshopper imports and
     project opens can load them into the editor; BlueprintCanvas reports
     manual edits back through onCommentGroupsChange. */
  const [blueprintCommentGroups, setBlueprintCommentGroups] = useState<BlueprintCommentGroup[]>([]);

  const [displayMode, setDisplayMode] = useState<DisplayMode>("shaded");
  /* Wave R6-4c: CurvatureGraph / Dir / ShowEdges analysis overlays */
  /* Q-25: same values as DEFAULT_ANALYSIS_OVERLAYS in analysisModes,
     inlined so App does not statically import the lazy chunk. */
  const [analysisOverlays, setAnalysisOverlays] = useState<AnalysisOverlayState>({
    curvatureGraph: false,
    dir: false,
    dirFlip: false,
    nakedEdges: false,
  });
  const analysisOverlaysRef = useRef(analysisOverlays);
  analysisOverlaysRef.current = analysisOverlays;
  const [cameraPreset, setCameraPreset] = useState<CameraPreset>("perspective");
  const [referenceImages, setReferenceImages] = useState<ReferenceImage[]>([]);
  const referenceImagesRef = useRef<ReferenceImage[]>([]);
  const referenceEpochRef = useRef(0);
  const [referencesOpen, setReferencesOpen] = useState(false);
  const [activeReferenceId, setActiveReferenceId] = useState<string | null>(null);
  const [focusReference, setFocusReference] = useState<{ seq: number; image: ReferenceImage }>();
  const referenceFileInputRef = useRef<HTMLInputElement>(null);
  const replaceReferenceImages = useCallback((images: ReferenceImage[]) => {
    // Snapshots share immutable image metadata and data URLs.
    for (const image of images) {
      Object.freeze(image.origin);
      Object.freeze(image);
    }
    Object.freeze(images);
    referenceImagesRef.current = images;
    setReferenceImages(images);
  }, []);
  const [viewportLayout, setViewportLayout] = useState<ViewportLayout>("single");
  // Only explicit workspace choices persist, never automatic reveals (GH, references, projects).
  const chooseLayout = (mode: LayoutMode) => {
    setLayoutMode(mode);
    rememberLayoutPreference(mode);
  };
  const [ribbonTab, setRibbonTab] = useState<RibbonTabId>("Standard");
  const [fitSignal, setFitSignal] = useState(0);
  const [importFocus, setImportFocus] = useState<{revision:number; bounds:ImportBounds} | null>(null);
  const [fitSelectedSignal, setFitSelectedSignal] = useState(0);

  const [aids, setAids] = useState<ModelState>(DEFAULT_AIDS);
  /* Q-13B: Rhino 9 Selection Filter state + floating dock visibility. */
  /* Same value as DEFAULT_SELECTION_FILTER in SelectionFilterBar;
     inlined so App does not statically import the lazy dock chunk. */
  const [selectionFilter, setSelectionFilter] = useState<SelectionFilterState>({
    enabled: true,
    curves: true,
    surfaces: true,
    subd: true,
    meshes: true,
    annotations: true,
    lights: true,
    subObjects: true,
  });
  const [selectionFilterOpen, setSelectionFilterOpen] = useState(false);
  const selectionFilterRef = useRef(selectionFilter);
  selectionFilterRef.current = selectionFilter;
  const selectionFilterOpenRef = useRef(selectionFilterOpen);
  selectionFilterOpenRef.current = selectionFilterOpen;
  /* Q-20B: Rhino 9 Sun & Shadow Study state + floating panel visibility. */
  const [sunStudyState, setSunStudyState] = useState<SunStudyState>(() => ({
    ...DEFAULT_SUN_STUDY_STATE,
  }));
  const [sunStudyOpen, setSunStudyOpen] = useState(false);
  const sunStudyStateRef = useRef(sunStudyState);
  sunStudyStateRef.current = sunStudyState;
  const sunStudyOpenRef = useRef(sunStudyOpen);
  sunStudyOpenRef.current = sunStudyOpen;
  const {
    rhinoOptions:deviceRhinoOptions,
    setRhinoOptions,
    rhinoOptionsRef:deviceRhinoOptionsRef,
    optionsOpen,
    setOptionsOpen,
    optionsSection,
    setOptionsSection,
  } = useRhinoOptions();
  const [archPropsMap, setArchPropsMap] = useState<Record<string, ArchObjectProps>>({});
  const [levels] = useState<ArchLevelDef[]>(() => clone(DEFAULT_ARCH_LEVELS));
  const [subObjectSelection, setSubObjectSelection] = useState<SubObjectSelection | null>(null);
  const [nativeSubDSelection, setNativeSubDSelection] = useState<SubObjectSelection[]>([]);
  // Ordinary certified edges are selection-only, never transform inputs.
  const [physicalEdgeSelection, setPhysicalEdgeSelection] = useState<readonly PhysicalEdgePick[]>([]);
  const physicalEdgeRef = useRef<readonly PhysicalEdgePick[]>([]);
  const [subDSelectionMode, setSubDSelectionMode] = useState<SubDSelectionMode>("auto");
  const [subDPostSelectKind, setSubDPostSelectKind] = useState<SubObjectKind | null>(null);
  const nativeSubDSelectionRef = useRef<SubObjectSelection[]>([]);
  const [softCreasePreview,setSoftCreasePreview] = useState<TriMeshData[] | null>(null);
  const softCreaseAbort = useRef<AbortController | null>(null);
  const chainRef = useRef<SubDChainSession | SubDRegionSession | GuardedEdgePick | null>(null);
  const subDPostSelectRef = useRef<ParsedCommand | null>(null);
  const syncNativeSubDSelection = useCallback((items:SubObjectSelection[])=>{
    nativeSubDSelectionRef.current=items;setNativeSubDSelection(items);
    if (physicalEdgeRef.current.length) { physicalEdgeRef.current = []; setPhysicalEdgeSelection([]); }
  },[]);
  const stopSubDPostSelect = useCallback(()=>{
    chainRef.current=null;
    subDPostSelectRef.current=null;setSubDPostSelectKind(null);
  },[]);

  const [captureSignal, setCaptureSignal] = useState(0);
  const [cursorPos, setCursorPos] = useState<[number, number, number]>([0, 0, 0]);
  /* Wave L: PointsOn grips, ClippingPlane section cut, Turntable orbit */
  const [pointsOn, setPointsOn] = useState(false);
  const [clippingPlane, setClippingPlane] = useState<ClippingPlaneConfig>({
    enabled: false,
    axis: "z",
    position: 18,
    flip: false,
  });
  /* Wave R8-1B: Rhino 8 named ClippingSections (+ linked drawings) */
  const [clippingSections, setClippingSections] = useState<ClippingSectionState[]>([]);
  const [selectedClippingSectionId, setSelectedClippingSectionId] = useState<string | null>(null);
  const [turntable, setTurntable] = useState(false);
  /* Wave R6-6B1: Rhino 6 scene lights + UV texture mapping */
  const [sceneLights, setSceneLights] = useState<SceneLight[]>([]);
  const [selectedLightId, setSelectedLightId] = useState<string | null>(null);
  const [uvMappings, setUvMappings] = useState<Record<string, UvMappingMode>>({});
  const [mappingWidgetVisible, setMappingWidgetVisible] = useState(false);
  /* Wave C-1I: native CAD (.dxf/.dwg) import dialog + hidden file picker. */
  // Keep the single-source pilot off until the retained reference renderer
  // and the browser replay are both present in the same build.
  const retainedDxfReady = import.meta.env.VITE_RETAINED_DXF_LINES === "1";
  const retainedDxfEnabled = retainedDxfReady;
  const automaticSheetReadout = import.meta.env.VITE_TOMO_AUTOMATIC_SHEET_READOUT === "1";
  const retainedCadClaim = useRef<object | null>(null);
  const [cadImportModalState, setCadImportModalState] = useState<{
    fileName: string;
    parsedDoc: CadParsedDocument | null;
    convert: typeof import("./cad/tomoCad").cadDocumentToScene;
    dwgInfo: DwgHeaderInfo | null;
    conversionProblem?: string;
    calibration?: PendingCadCalibrationImport;
    mixedCalibration?: MixedCadImportLane;
    mixedCalibrationBusy?: boolean;
    mixedCalibrationUnavailable?:boolean;
    sheetFileClaim?:object;
    retainedSource?: {file:File; current:()=>boolean};
    retainedBusy?: boolean;
    retainedProblem?: string;
    readProblem?: string;
    reading?: AbortController;
    pilot?: {current: () => boolean; problem?: string};
    mixedSnapCurrent?:()=>boolean;
  } | null>(null);
  const cadRead = useRef<AbortController | null>(null);
  const aiCadBatch = useRef<CadDrawingBatch|null>(null);
  useEffect(() => () => cadRead.current?.abort(), []);
  const cadFileInputRef = useRef<HTMLInputElement | null>(null);
  /* Wave SKP-4: SketchUp (.skp) picker + in-flight import abort handle.
     openskp stays out of the entry chunk: readSkp/skpExchange are only
     reached via dynamic import() inside the handlers below. */
  const skpFileInputRef = useRef<HTMLInputElement | null>(null);
  const skpAbortRef = useRef<AbortController | null>(null);
  useEffect(() => () => skpAbortRef.current?.abort(), []);

  /* Wave R6-3a: construction plane, groups, block instances, named CPlanes */
  const [cplane, setCplane] = useState<CPlaneState>(WORLD_TOP_CPLANE);
  const [groups, setGroups] = useState<ObjectGroup[]>([]);
  const [blocks, setBlocks] = useState<BlockDef[]>([]);
  /* Q-22B: group/block double-click edit context (null = not editing). */
  const [groupEditCtx, setGroupEditCtx] = useState<GroupEditContext>(null);
  const groupEditCtxRef = useRef<GroupEditContext>(null);
  groupEditCtxRef.current = groupEditCtx;
  const [namedCplanes, setNamedCplanes] = useState<Record<string, CPlaneState>>(() => loadNamedCPlanes());

  type LegacySnapshot = Omit<DocSnapshot,"exactRegistry"|"sceneMeshes"|"sceneCurves"> & { lastCreatedIds: string[] };
  const [documentStore] = useState(() => new DocumentStore<LegacySnapshot>(deviceRhinoOptions.units));
  // Geometry uses a synchronous external-store snapshot. Never render a cut
  // stored in the preceding project even if local view state lags a frame.
  const [clippingViewSession, setClippingViewSession] = useState(() => documentStore.session);
  const clippingViewIsCurrent = clippingViewSession === documentStore.session;
  const packedDxfProofSession=useRef<object|null>(null);
  const packedDxfProofLease=useMemo(createPackedViewportCadLeases,[]);
  const packedDxfProofEnabled=import.meta.env.VITE_EXPERIMENTAL_PACKED_TOP_DXF_SNAPS==="1";
  const mixedPackedDxfEnabled=packedDxfProofEnabled&&import.meta.env.VITE_EXPERIMENTAL_PACKED_MIXED_DXF_SNAPS==="1";
  const mixedDxfProof=useRef<{session:object;receipt:PackedMixedDxfReceipt}|null>(null);
  const mixedDxfVisibility=useRef<{ids:readonly string[];hidden:ReadonlySet<string>}|null>(null);
  const [drawingSheetFiles] = useState(() => createImportedDrawingSheetSession(
    () => ({
      session:documentStore.session,revision:documentStore.revision,marker:documentStore.marker,graph:graphRef.current,
    }),
    async (bytes,signal) => (await import("./ai/readBrowserDrawingSheet")).readBrowserDrawingSheet(bytes,signal),
  ));
  useEffect(() => {
    if (!automaticSheetReadout) return;
    const stop=documentStore.subscribe(drawingSheetFiles.expireOnDocumentChange);
    return () => { stop();drawingSheetFiles.invalidate(); };
  },[automaticSheetReadout,documentStore,drawingSheetFiles]);
  const closeCadImport = useCallback(() => {
    cadRead.current?.abort();
    retainedCadClaim.current=null;
    drawingSheetFiles.cancelPending();
    setCadImportModalState(null);
  }, [drawingSheetFiles]);
  const {sceneMeshes, sceneCurves, hiddenMeshIds, hiddenCurveIds, deletedMeshIds, cadLineReferences, modelUnits, exactRegistry:renderRegistry} =
    useSyncExternalStore(documentStore.subscribe, documentStore.getSnapshot);
  const rhinoOptions=useMemo(()=>optionsWithModelUnits(deviceRhinoOptions,modelUnits),[deviceRhinoOptions,modelUnits]);
  const rhinoOptionsRef=useMemo(()=>createModelOptionsRef(documentStore,deviceRhinoOptionsRef),[documentStore,deviceRhinoOptionsRef]);
  const {sceneMeshesRef, sceneCurvesRef, hiddenMeshIdsRef, hiddenCurveIdsRef, deletedMeshIdsRef, exactRegistry} = documentStore.refs;
  const [annotations, setAnnotations] = useState<DraftingAnnotation[]>([]);
  const [selectedAnnotationId, setSelectedAnnotationId] = useState<string | null>(null);
  const [layoutOpen, setLayoutOpen] = useState(false);
  /* Q-25: same values as defaultLayoutSheet() in drafting, inlined so
     App does not statically import the lazy chunk. */
  const [blankLayoutSheet] = useState<LayoutSheet>(() => ({
    paperSize: "A4",
    project: "TOMO3D Project",
    scale: "1:100",
    date: new Date().toISOString().slice(0, 10),
    drawingNo: "A-101",
    details: [{ id: "detail-1", name: "Detail 1", view: "top", scale: 100 }],
  }));
  const [layoutSheet, setLayoutSheet] = useState(blankLayoutSheet);
  const [lockedMeshIds, setLockedMeshIds] = useState<string[]>([]);
  const [selectedMeshIds, setSelectedMeshIds] = useState<string[]>([]);
  const [selectedCurveIds, setSelectedCurveIds] = useState<string[]>([]);
  const [lockedCurveIds, setLockedCurveIds] = useState<string[]>([]);
  useEffect(() => () => softCreaseAbort.current?.abort(),
    [sceneMeshes, nativeSubDSelection, hiddenMeshIds, lockedMeshIds, deletedMeshIds]);
  const [layers, setLayers] = useState<LayerState[]>(DEFAULT_LAYERS);
  const [activeLayer, setActiveLayer] = useState("Default");
  /* Q-21B: Rhino 9 saved layer states (persisted via rhino/layerStates). */
  const [savedLayerStates, setSavedLayerStates] = useState<SavedLayerState[]>([]);
  /* Q-24B: Plug-in Manager open state + enabled plug-in count for the
     status-bar Plugins chip (officials default to enabled = 5). */
  const [pluginManagerOpen, setPluginManagerOpen] = useState(false);
  const [enabledPluginCount, setEnabledPluginCount] = useState<number | undefined>(undefined);

  const [logs, setLogs] = useState<CommandLogEntry[]>([]);
  const [activePrompt, setActivePrompt] = useState<(ActivePromptState & {
    surfaceDrawing?: {
      session: InteractiveSessionState;
      rim: Pt[];
      height(point: Pt): number;
      current(): boolean;
      pick(point: Pt): void;
    };
  }) | null>(null);
  const pendingPushPull = useRef<object|null>(null);
  const [lastCommand, setLastCommand] = useState<string | null>(null);
  const [focusRequest, setFocusRequest] = useState<{ seq: number; seedText?: string } | undefined>(undefined);


  const [viewportMenu, setViewportMenu] = useState<(ViewportContextPosition & {
    context?: { plan: ContextPlan; session: object; revision: number };
  }) | null>(null);
  const closeViewportMenu = useCallback(() => setViewportMenu(null), []);
  const [mmbOpen, setMmbOpen] = useState(false);
  const [mmbPosition, setMmbPosition] = useState({ x: 160, y: 140 });
  const [mmbPinned, setMmbPinned] = useState(false);

  /* ---- Rhino 9 `NamedView` camera bookmarks ---- */
  const [namedViews, setNamedViews] = useState<NamedViewBookmark[]>(() => loadNamedViews());
  const [namedViewsOpen, setNamedViewsOpen] = useState(false);
  const [restoreCameraSignal, setRestoreCameraSignal] = useState<RestoreCameraSignal | null>(null);
  const captureCameraRef = useRef<(() => CapturedCamera | null) | null>(null);
  /* Wave R9-1B: TomoAI assistant panel (TomoAI / AI / Tomo3DAI). */
  const [tomoAIOpen, setTomoAIOpen] = useState(false);
  const [tomoAISignal, setTomoAISignal] = useState<TomoAIPromptSignal | null>(null);
  const tomoAISignalSeqRef = useRef(0);
  const namedViewSeqRef = useRef(0);
  const namedViewsOpenRef = useRef(false);
  const namedViewsRef = useRef<NamedViewBookmark[]>([]);


  const [shortcutsOpen, setShortcutsOpen] = useState(false);
  const [diagnosticsExpanded, setDiagnosticsExpanded] = useState(false);
  useEffect(() => {
    if (result?.diagnostics.some((d) => /error|fatal/i.test(d.severity))) {
      setDiagnosticsExpanded(true);
    }
  }, [result]);
  const [rightDockOpen, setRightDockOpen] = useState(false);
  const [sketchUpTrayOpen,setSketchUpTrayOpen] = useState(true);
  const [sketchUpTrayPinned,setSketchUpTrayPinned] = useState(true);
  const [sketchUpTrayFocus,setSketchUpTrayFocus] = useState(false);
  const sketchUpTrayTrigger = useRef<HTMLButtonElement>(null);
  const [sketchUpTrayOpenSections,setSketchUpTrayOpenSections] = useState({layers:true,materials:false,environment:false,shadows:false});
  const [sketchUpTrayClosedSections,setSketchUpTrayClosedSections] = useState<SketchUpTraySection[]>([]);
  const [sketchUpMaterialPicking,setSketchUpMaterialPicking] = useState(false);
  const [sketchUpPickedMaterial,setSketchUpPickedMaterial] = useState<TrayObjectBrush|null>(null);
  const [sketchUpObjectPainting,setSketchUpObjectPainting] = useState(false);
  const sketchUpObjectPaintLease=useRef<{session:object;revision:number;brush:TrayObjectBrush}|null>(null);
  const sketchUpMaterialPickLease = useRef<{session:object;revision:number}|null>(null);
  const [dockTab, setDockTab] = useState<DockTab>("properties");
  const [interactiveSession, setInteractiveSession] = useState<InteractiveSessionState | null>(null);
  const localComponentPlacement = useRef<{ mode:InteractiveSessionState; lease:NonNullable<ReturnType<typeof armLocalComponent>> }|null>(null);
  const [hoverPoint, setHoverPoint] = useState<Pt>([0, 0, 0]);
  const [osnapFilters, setOsnapFilters] = useState<OsnapFilters>({
    end: true,
    near: true,
    point: true,
    mid: true,
    cen: true,
    int: false,
    perp: false,
    tan: false,
    quad: false,
    grid: true,
  });
  const [splitRatio, setSplitRatio] = useState(workspaceLayoutBoot.live.ratio);
  /* P-4J: auto-DPI UI scale for 2K/4K displays (user override in Options → Graphics). */
  const [uiScale, setUiScale] = useState<number>(() =>
    resolveEffectiveUiScale(loadGraphicsQuality(), window.innerWidth, window.devicePixelRatio || 1),
  );
  useEffect(() => {
    const recompute = () => {
      setUiScale(
        resolveEffectiveUiScale(loadGraphicsQuality(), window.innerWidth, window.devicePixelRatio || 1),
      );
    };
    window.addEventListener("resize", recompute);
    window.addEventListener("tomo:graphics-quality-changed", recompute);
    return () => {
      window.removeEventListener("resize", recompute);
      window.removeEventListener("tomo:graphics-quality-changed", recompute);
    };
  }, []);
  const [kineticOpen, setKineticOpen] = useState(false);
  const [newLayerName, setNewLayerName] = useState("");

  /* ---- refs mirrored for use inside command handlers ---- */
  const lockedMeshIdsRef = useRef(lockedMeshIds);
  lockedMeshIdsRef.current = lockedMeshIds;
  const selectedMeshIdsRef = useRef(selectedMeshIds);
  selectedMeshIdsRef.current = selectedMeshIds;
  const selectedCurveIdsRef = useRef(selectedCurveIds);
  selectedCurveIdsRef.current = selectedCurveIds;
  const lockedCurveIdsRef = useRef(lockedCurveIds);
  lockedCurveIdsRef.current = lockedCurveIds;
  const layersRef = useRef(layers);
  layersRef.current = layers;
  const savedLayerStatesRef = useRef<SavedLayerState[]>([]);
  savedLayerStatesRef.current = savedLayerStates;
  const activeLayerRef = useRef(activeLayer);
  activeLayerRef.current = activeLayer;

  const interactiveSessionRef = useRef<InteractiveSessionState | null>(null);
  interactiveSessionRef.current = interactiveSession;
  const sketchAxisLock = useRef<SketchAxisLock | null>(null);
  const sketchMoveDirection = useMemo(createSketchMoveDirection, []);
  const hoverPointRef = useRef<Pt>([0, 0, 0]);
  hoverPointRef.current = hoverPoint;
  const aidsRef = useRef(aids);
  aidsRef.current = aids;
  const archPropsMapRef = useRef(archPropsMap);
  archPropsMapRef.current = archPropsMap;
  /* Drafting annotations + hatch pattern scale (R6-5B). */
  const annotationsRef = useRef<DraftingAnnotation[]>(annotations);
  annotationsRef.current = annotations;
  /* Wave R6-9A mirrors so workflowCommandsR69 can read layout/camera/display state. */
  const layoutSheetRef = useRef<LayoutSheet>(layoutSheet);
  const writeLayoutSheet = useCallback((next: LayoutSheet) => {
    layoutSheetRef.current = next;
    setLayoutSheet(next);
  }, []);
  const bindDocumentLayout = useCallback((session: object) => {
    const current = () => documentStore.session === session;
    return {
      current,
      write: (next: LayoutSheet | ((sheet: LayoutSheet) => LayoutSheet)) => {
        if (!current()) return;
        writeLayoutSheet(typeof next === "function" ? next(layoutSheetRef.current) : next);
      },
      show: (open: boolean) => { if (current()) setLayoutOpen(open); },
    };
  }, [documentStore, writeLayoutSheet]);
  const layoutPanelActions = bindDocumentLayout(documentStore.session);
  const viewportLayoutRef = useRef(viewportLayout);
  viewportLayoutRef.current = viewportLayout;
  const cameraPresetRef = useRef(cameraPreset);
  cameraPresetRef.current = cameraPreset;
  const displayModeRef = useRef(displayMode);
  displayModeRef.current = displayMode;
  const hatchSpacingRef = useRef(1);
  const subObjectRef = useRef<SubObjectSelection | null>(null);
  const osnapFiltersRef = useRef(osnapFilters);
  osnapFiltersRef.current = osnapFilters;
  const splitRatioRef = useRef(splitRatio);
  splitRatioRef.current = splitRatio;
  const readWorkspaceLayout=useCallback(()=>({mode:layoutModeRef.current,ratio:splitRatioRef.current}),[]);
  const showWorkspaceLayout=useCallback((next:ReturnType<typeof readWorkspaceLayout>)=>{
    if(next.mode!==layoutModeRef.current){layoutModeRef.current=next.mode;setLayoutMode(next.mode);}
    if(next.ratio!==splitRatioRef.current){splitRatioRef.current=next.ratio;setSplitRatio(next.ratio);}
  },[]);
  const chooseWorkspaceLayoutButton=(mode:LayoutMode)=>{
    if(!workspaceLayoutLink||mode==="blueprint"){chooseLayout(mode);return;}
    showWorkspaceLayout(workspaceLayoutLink.choose(readWorkspaceLayout(),mode));
  };
  const lastExecutedRef = useRef<ParsedCommand | null>(null);
  const coldIntent = useRef({ stopped: false });
  const pendingExplicitEdits = useRef(new Set<PendingExplicitEdit>());
  const lastNonEnterCommandRef = useRef<ParsedCommand | null>(null);
  const lastCreatedIdsRef = useRef<string[]>([]);
  const subdCagesRef = useRef<Map<string, SubDCage>>(new Map());
  const clippingPlaneRef = useRef<ClippingPlaneConfig>(clippingPlane);
  if (clippingViewIsCurrent) clippingPlaneRef.current = clippingPlane;
  /* Wave R8-1B mirrors */
  const clippingSectionsRef = useRef<ClippingSectionState[]>(clippingSections);
  if (clippingViewIsCurrent) clippingSectionsRef.current = clippingSections;
  const selectedClippingSectionIdRef = useRef<string | null>(selectedClippingSectionId);
  if (clippingViewIsCurrent) selectedClippingSectionIdRef.current = selectedClippingSectionId;
  const turntableRef = useRef(turntable);
  turntableRef.current = turntable;
  /* Wave R6-6B1 mirrors for the command handlers */
  const sceneLightsRef = useRef<SceneLight[]>(sceneLights);
  sceneLightsRef.current = sceneLights;
  const selectedLightIdRef = useRef<string | null>(selectedLightId);
  selectedLightIdRef.current = selectedLightId;
  const selectedAnnotationIdRef = useRef<string | null>(selectedAnnotationId);
  selectedAnnotationIdRef.current = selectedAnnotationId;
  // A saved "selected" flag is display state, not authority to export. Bind
  // explicit selections to the current document and geometry selection.
  const cadAnnotationPick = useRef<{
    rows: DraftingAnnotation[]; meshes: string[]; curves: string[]; ids: Set<string>;
  } | null>(null);
  const rememberAnnotationPick = useCallback((rows:DraftingAnnotation[], ids:string[]) => {
    cadAnnotationPick.current = ids.length ? {
      rows, meshes:selectedMeshIdsRef.current, curves:selectedCurveIdsRef.current, ids:new Set(ids),
    } : null;
  }, []);
  const uvMappingsRef = useRef<Record<string, UvMappingMode>>(uvMappings);
  uvMappingsRef.current = uvMappings;
  const mappingWidgetVisibleRef = useRef(mappingWidgetVisible);
  mappingWidgetVisibleRef.current = mappingWidgetVisible;
  const lightNameSeqRef = useRef(0);
  const lastCurveRef = useRef<CurveData | null>(null);
  /* Wave R6-3a: CPlane stack, groups, blocks, RecordHistory parent→child links */
  const cplaneRef = useRef<CPlaneState>(cplane);
  // The view mirrors the live plane. Commands and validated replacements write the ref.
  const cplaneStackRef = useRef<{ stack: CPlaneState[]; index: number }>({ stack: [cplane], index: 0 });
  const groupsRef = useRef<ObjectGroup[]>(groups);
  groupsRef.current = groups;
  const blocksRef = useRef<BlockDef[]>(blocks);
  blocksRef.current = blocks;
  const namedCplanesRef = useRef<Record<string, CPlaneState>>(namedCplanes);
  namedCplanesRef.current = namedCplanes;
  const blockInstancesRef = useRef<BlockInstance[]>([]);
  const blockObjectMapRef = useRef<Map<string, string>>(new Map());
  const historyLinksRef = useRef<Map<string, string>>(new Map());
  const previousSelectionRef = useRef<{ meshes: string[]; curves: string[] }>({ meshes: [], curves: [] });
  const layerIsolationRef = useRef<LayerIsolationState | null>(null);
  const isolateRestoreRef = useRef<{ hiddenMeshes: string[]; hiddenCurves: string[] } | null>(null);
  /* Timestamp of the last interactive-command geometry commit. A RMB click
     that finishes an interactive command must not immediately relaunch it. */
  const lastInteractiveCommitAtRef = useRef(0);
  /* True while `executeParsed` is running because of a repeat (RMB / Enter
     on an empty line) — repeats must never invent geometry sources. */
  const repeatingRef = useRef(false);
  /* Ctrl+C / Ctrl+V clipboard (cloned scene geometry). */
  const clipboardRef = useRef<{ meshes: TriMeshData[]; curves: CurveData[] }>({ meshes: [], curves: [] });
  /* P-3D: block-instance membership captured with the clipboard so a paste
     re-links the pasted objects as new linked BlockInstances. */
  const clipboardBlockLinksRef = useRef<
    {
      blockName: string;
      insertion: Pt;
      scale: number;
      angleDeg: number;
      meshIds: string[];
      curveIds: string[];
    }[]
  >([]);
  const nameSeqRef = useRef<Record<string, number>>({});
  const blueprintFocusRef = useRef(false);
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  /* Q-23B: dedicated Grasshopper picker for the ImportGH command. */
  const ghFileInputRef = useRef<HTMLInputElement | null>(null);
  /* Q-16B: .tomo3d.json project Save/Open. `projectNameRef` is the
     current document name (Save filename); `pendingCommentGroupsRef`
     holds comment groups restored from a project file — BlueprintCanvas
     owns that UI state, so App cannot render them, but it preserves
     them across the next save instead of dropping them. */
  const projectFileInputRef = useRef<HTMLInputElement | null>(null);
  const projectNameRef = useRef("Untitled");
  const pendingCommentGroupsRef = useRef<Tomo3DCommentGroup[] | undefined>(undefined);

  const actionsRef = useRef<KeyboardActions>({
    undo: () => undefined,
    redo: () => undefined,
    executeRaw: () => undefined,
    repeatLast: () => undefined,
    acceptPrompt: () => undefined,
    cancelPrompt: () => undefined,
    escape: () => undefined,
    deleteSmart: () => undefined,
    focusCommand: () => undefined,
    copySelection: () => undefined,
    pasteClipboard: () => undefined,
    duplicateSelection: () => undefined,
  });

  const isTauri = useMemo(() => isTauriRuntime(), []);

  // Warm SubD for the synchronous control-point callback. Optional command
  // packs load only when a matching command is used.
  useEffect(() => {
    void loadSubdModule();
  }, []);

  /* ---------------- Rhino aids sync (options state, persistence & theme sync live in useRhinoOptions) ---------------- */
  useEffect(() => {
    const showGrid = rhinoOptions.grid.showGrid;
    const gridSnapStep = rhinoOptions.modelingAids.gridSnapStep;
    setAids((prev) =>
      prev.showGrid === showGrid && prev.gridSnapStep === gridSnapStep
        ? prev
        : { ...prev, showGrid, gridSnapStep },
    );
  }, [rhinoOptions.grid.showGrid, rhinoOptions.modelingAids.gridSnapStep]);


  /* ---------------- logging ---------------- */
  const log = useCallback((kind: CommandLogEntry["kind"], text: string, warnings?: readonly string[]) => {
    const time = new Date().toLocaleTimeString([], { hour12: false });
    const entry = { id: uid("log"), time, kind, text, warnings };
    setLogs((prev) => {
      const history = prev.slice(-299);
      // Keep just the latest import report, not hundreds of large arrays.
      if (warnings) {
        const old = history.findIndex(line => line.warnings);
        if (old >= 0) history[old] = { ...history[old], warnings: undefined };
      }
      return [...history, entry];
    });
  }, []);

  /* ---------------- Q-20B: Sun & Shadow Study sync + commands ---------------- */
  /* Panel changes sync straight into rhinoOptions.render: elevation from the
     astronomical altitude, azimuth including the north rotation, and the
     shadows toggle (shadowsEnabled — true while the study shadows are on). */
  const handleSunStudyChange = useCallback(
    (next: SunStudyState) => {
      const canonical = createSunStudyState(next);
      sunStudyStateRef.current = canonical;
      setSunStudyState(canonical);
      const pos = computeSolarPosition(
        canonical.latitudeDeg,
        canonical.month,
        canonical.day,
        canonical.solarHour,
        canonical.northAngleDeg,
      );
      const sunAzimuthDeg =
        (((pos.azimuthDeg + canonical.northAngleDeg) % 360) + 360) % 360;
      setRhinoOptions((prev) =>
        prev.render.sunElevationDeg === pos.altitudeDeg &&
        prev.render.sunAzimuthDeg === sunAzimuthDeg &&
        prev.render.shadowsEnabled === canonical.shadows
          ? prev
          : {
              ...prev,
              render: {
                ...prev.render,
                sunElevationDeg: pos.altitudeDeg,
                sunAzimuthDeg,
                shadowsEnabled: canonical.shadows,
              },
            },
      );
    },
    [setRhinoOptions],
  );

  /**
   * `Sun`/`SunStudy` toggle the floating SunStudyPanel; `SunOn` opens it (and
   * syncs the study into the render options), `SunOff` closes it. Returns
   * false for any other command so callers can fall through.
   */
  const updateSketchUpRender = useCallback((patch:Partial<RhinoOptionsState["render"]>) => {
    setRhinoOptions(prev=>({...prev,render:{...DEFAULT_RHINO_OPTIONS.render,...prev.render,...patch}}));
  },[setRhinoOptions]);
  const changeSketchUpEnvironment = useCallback<SketchUpWorkbenchTrayProps["onEnvironmentChange"]>(
    (presetId,patch)=>updateSketchUpRender({
      sketchUpEnvironmentPreset:presetId,
      sketchUpEnvironmentBackground:presetId==="none" ? undefined : patch.appearance.viewportBgTop,
      sketchUpEnvironmentLightStyle:presetId==="none" ? undefined : patch.render.envStyle,
      exposure:patch.render.exposure,sunAzimuthDeg:patch.render.sunAzimuthDeg,
    }),[updateSketchUpRender]);

  const applySunStudyCommand = useCallback(
    (command: string): boolean => {
      const cmd = command.trim().toLowerCase().replace(/^_+/, "");
      if (cmd !== "sun" && cmd !== "sunstudy" && cmd !== "sunon" && cmd !== "sunoff") {
        return false;
      }
      const open =
        cmd === "sunoff" ? false : cmd === "sunon" ? true : !sunStudyOpenRef.current;
      sunStudyOpenRef.current = open;
      setSunStudyOpen(open);
      const s = createSunStudyState(sunStudyStateRef.current);
      const pos = computeSolarPosition(
        s.latitudeDeg,
        s.month,
        s.day,
        s.solarHour,
        s.northAngleDeg,
      );
      const sunAzimuthDeg = (((pos.azimuthDeg + s.northAngleDeg) % 360) + 360) % 360;
      if (open) {
        handleSunStudyChange(s);
      }
      log(
        "result",
        `Sun Study ${open ? "on" : "off"} — altitude ${pos.altitudeDeg.toFixed(1)}°, ` +
          `azimuth ${sunAzimuthDeg.toFixed(1)}° at ${formatSolarTime(s.solarHour)} ` +
          `(lat ${s.latitudeDeg.toFixed(2)}°, ${s.month}/${s.day}).`,
      );
      return true;
    },
    [handleSunStudyChange, log],
  );

  /* ---------------- initial load ---------------- */
  // The browser node catalog is only consumed by BlueprintCanvas. Keep
  // the desktop backend check and default Split startup unchanged.
  const needsCatalog = !catalog.length && (isTauri || layoutMode !== "viewport");
  useEffect(() => {
    if (!needsCatalog) return;
    let cancelled = false;
    (async () => {
      try {
        const cat = await getCatalog();
        if (cancelled) return;
        setCatalog(cat);
        if (graphRef.current === EMPTY_GRAPH && !sceneMeshesRef.current.length && !sceneCurvesRef.current.length) log("info", `Catalog loaded (${cat.length} node types). Blank workspace ready — type Help.`);
      } catch (e) {
        if (!cancelled) log("error", `Backend load failed: ${e instanceof Error ? e.message : String(e)}`);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [log, needsCatalog]);

  /* ---------------- undo / redo stack ---------------- */
  const devRectangleRegions=import.meta.env.VITE_SKETCH_RECTANGLE_REGIONS === "1";
  const splitPreference=useSuperLineFaceSplitPreference();
  const rectangleRegionStoreRef=useRef<ReturnType<typeof createSketchRectangleRegionStore<LegacySnapshot>> | null>(null);
  const makeDividerEditor=useRef<(viewLease:()=>object|undefined)=>ReturnType<typeof createSketchRectangleDividerEditor<LegacySnapshot>>>();
  const takeSnapshot = useCallback((): LegacySnapshot => {
    return {...clone({
      graph: graphRef.current,
      commentGroups: pendingCommentGroupsRef.current,
      lastCreatedIds: lastCreatedIdsRef.current,
      groups: groupsRef.current,
      blocks: blocksRef.current,
      blockInstances: blockInstancesRef.current,
      historyLinks: [...historyLinksRef.current],
      subdCages: [...subdCagesRef.current],
      hiddenMeshIds: hiddenMeshIdsRef.current,
      lockedMeshIds: lockedMeshIdsRef.current,
      selectedMeshIds: selectedMeshIdsRef.current,
      selectedCurveIds: selectedCurveIdsRef.current,
      hiddenCurveIds: hiddenCurveIdsRef.current,
      lockedCurveIds: lockedCurveIdsRef.current,
      deletedMeshIds: deletedMeshIdsRef.current,
      layers: layersRef.current,
      activeLayer: activeLayerRef.current,
      archPropsMap: archPropsMapRef.current,
      cplane: cplaneRef.current,
      annotations: annotationsRef.current,
      sceneLights: sceneLightsRef.current,
    }), referenceImages: referenceImagesRef.current, layerIsolation: layerIsolationRef.current};
  }, []);

  const pushHistory = useCallback(() => {
    documentStore.checkpoint(takeSnapshot);
  }, [documentStore, takeSnapshot]);

  const applySnapshot = useCallback((snap: LegacySnapshot, scope:DocumentUndoScope="full") => {
    const { referenceImages: savedReferences, layerIsolation, ...metadata } = snap;
    layerIsolationRef.current = layerIsolation ?? null;
    const s = clone(metadata) as LegacySnapshot & {
      cplane?: CPlaneState;
      annotations?: DraftingAnnotation[];
      sceneLights?: SceneLight[];
    };
    const owners = blockMemberIndex(s.blockInstances ?? []);
    // Undo/Redo replaces the drawing's source scene. Do not leave a locked
    // segment ready to accept a point against the restored document.
    if (interactiveSessionRef.current?.sketchPencil ||
        (sketchAxisLock.current && sketchAxisLock.current.session === interactiveSessionRef.current)) {
      interactiveSessionRef.current = null;
      setInteractiveSession(null);
    }
    lastCreatedIdsRef.current = s.lastCreatedIds;
    historyLinksRef.current = new Map(s.historyLinks ?? []);
    if (scope === "full") {
      changeGraph(s.graph);
      pendingCommentGroupsRef.current = s.commentGroups;
      setBlueprintCommentGroups(s.commentGroups ?? []);
    }
    groupsRef.current = s.groups ?? [];
    setGroups(groupsRef.current);
    blocksRef.current = s.blocks ?? [];
    setBlocks(blocksRef.current);
    blockInstancesRef.current = s.blockInstances ?? [];
    blockObjectMapRef.current = owners;
    groupEditCtxRef.current = null;
    setGroupEditCtx(null);
    subdCagesRef.current = new Map(s.subdCages ?? []);
    subObjectRef.current = null;
    setSubObjectSelection(null);
    syncNativeSubDSelection([]);
    stopSubDPostSelect();
    lockedMeshIdsRef.current = s.lockedMeshIds;
    setLockedMeshIds(s.lockedMeshIds);
    selectedMeshIdsRef.current = s.selectedMeshIds;
    setSelectedMeshIds(s.selectedMeshIds);
    selectedCurveIdsRef.current = s.selectedCurveIds ?? [];
    setSelectedCurveIds(s.selectedCurveIds ?? []);
    lockedCurveIdsRef.current = s.lockedCurveIds ?? [];
    setLockedCurveIds(s.lockedCurveIds ?? []);
    layersRef.current = s.layers;
    setLayers(s.layers);
    activeLayerRef.current = s.activeLayer;
    setActiveLayer(s.activeLayer);
    archPropsMapRef.current = s.archPropsMap ?? {};
    setArchPropsMap(s.archPropsMap ?? {});
    if (s.cplane) {
      cplaneRef.current = s.cplane;
      setCplane(s.cplane);
    }
    if (s.annotations !== undefined) {
      annotationsRef.current = s.annotations;
      setAnnotations(s.annotations);
    }
    if (s.sceneLights !== undefined) {
      sceneLightsRef.current = s.sceneLights;
      setSceneLights(s.sceneLights);
    }
    replaceReferenceImages(savedReferences ?? []);
    setActivePrompt(null);
  }, [changeGraph, replaceReferenceImages]);

  const publishPatch = useCallback(
    (patch: Partial<DocSnapshot>, nextScene: ReturnType<typeof documentStore.getSnapshot>, nextOwners?: ReturnType<typeof blockMemberIndex>) => {
      if (patch.cplane !== undefined) {
        cplaneRef.current = patch.cplane;
        setCplane(patch.cplane);
      }
      if (patch.layoutSheet !== undefined) writeLayoutSheet(patch.layoutSheet);
      if (patch.historyLinks !== undefined) historyLinksRef.current = new Map(patch.historyLinks);
      if (patch.referenceImages !== undefined) replaceReferenceImages(patch.referenceImages);
      if (patch.layerIsolation !== undefined) layerIsolationRef.current = patch.layerIsolation;
      if (patch.annotations !== undefined) {
        annotationsRef.current = patch.annotations;
        setAnnotations(patch.annotations);
      }
      if (patch.groups !== undefined) {
        groupsRef.current = patch.groups;
        setGroups(patch.groups);
      }
      if (patch.blocks !== undefined) {
        blocksRef.current = patch.blocks;
        setBlocks(patch.blocks);
      }
      if (patch.blockInstances && nextOwners) {
        blockInstancesRef.current = patch.blockInstances;
        blockObjectMapRef.current = nextOwners;
      }
      if (patch.subdCages !== undefined) subdCagesRef.current = new Map(patch.subdCages);
      if (patch.graph !== undefined) {
        changeGraph(patch.graph);
      }
      if (patch.commentGroups !== undefined) {
        pendingCommentGroupsRef.current = patch.commentGroups;
        setBlueprintCommentGroups(patch.commentGroups);
      }
      if (patch.lockedMeshIds !== undefined) {
        lockedMeshIdsRef.current = patch.lockedMeshIds;
        setLockedMeshIds(patch.lockedMeshIds);
      }
      // A face pick is transient: a new object selection or replacement mesh invalidates it.
      if (subObjectRef.current && (patch.selectedMeshIds || patch.selectedCurveIds || patch.sceneMeshes)) {
        subObjectRef.current = null;
        setSubObjectSelection(null);
      }
      if (physicalEdgeRef.current.length && (patch.selectedMeshIds !== undefined || patch.selectedCurveIds !== undefined)) {
        physicalEdgeRef.current = [];
        setPhysicalEdgeSelection([]);
      }
      if (patch.selectedMeshIds !== undefined) {
        selectedMeshIdsRef.current = patch.selectedMeshIds;
        setSelectedMeshIds(patch.selectedMeshIds);
      }
      if (patch.selectedCurveIds !== undefined) {
        selectedCurveIdsRef.current = patch.selectedCurveIds;
        setSelectedCurveIds(patch.selectedCurveIds);
      }
      if (patch.lockedCurveIds !== undefined) {
        lockedCurveIdsRef.current = patch.lockedCurveIds;
        setLockedCurveIds(patch.lockedCurveIds);
      }
      if (patch.layers !== undefined) {
        layersRef.current = patch.layers;
        setLayers(patch.layers);
      }
      if ((patch.sceneMeshes || patch.sceneCurves || patch.layers || patch.hiddenMeshIds || patch.hiddenCurveIds ||
           patch.lockedMeshIds || patch.lockedCurveIds) && layersRef.current.some(l=>l.layerHidden || l.layerLocked)) {
        const next = trimLayerOwners(layersRef.current, [...nextScene.sceneMeshes, ...(resultRef.current?.meshes ?? [])],
          nextScene.sceneCurves, nextScene.hiddenMeshIds, nextScene.hiddenCurveIds, lockedMeshIdsRef.current, lockedCurveIdsRef.current);
        if (next !== layersRef.current) {
          layersRef.current = next;
          setLayers(next);
        }
      }
      if (patch.activeLayer !== undefined) {
        activeLayerRef.current = patch.activeLayer;
        setActiveLayer(patch.activeLayer);
      }
      if (patch.archPropsMap !== undefined) {
        archPropsMapRef.current = patch.archPropsMap;
        setArchPropsMap(patch.archPropsMap);
      }
    },
    [changeGraph, replaceReferenceImages, writeLayoutSheet],
  );

  const commit = useCallback(
    (patch: Partial<DocSnapshot>, record: boolean | "replace" = true, scope:DocumentUndoScope="full") => {
      endColdStart();
      const changed = documentStore.commit(patch, takeSnapshot, next => {
        const nextOwners = patch.blockInstances && blockMemberIndex(patch.blockInstances);
        if (record === "replace") {
          // Only a validated replacement invalidates old drafting/preview
          // consumers, and it does so before the Store notifies any reader.
          cadAnnotationPick.current = null;
          selectedAnnotationIdRef.current = null;
          setSelectedAnnotationId(null);
          replaceResult(null);
          if (patch.layoutSheet !== undefined) setLayoutOpen(false);
          if (patch.cplane !== undefined) cplaneStackRef.current = { stack: [patch.cplane], index: 0 };
        }
        publishPatch(patch, next, nextOwners);
      }, record === "replace" ? "replace" : record ? "record" : "update", scope);
      if (!changed) log("error","Exact solids: use ExactResize on the picked face. Mesh changes are disabled.");
      return changed;
    },
    [documentStore, takeSnapshot, publishPatch, replaceResult, log],
  );

  const optionsDocumentSession=documentStore.session,optionsDocumentRevision=documentStore.revision;
  const applyRhinoOptionsFromUi=useMemo(
    ()=>prepareModelOptionsUiChange(documentStore,units=>commit({modelUnits:units}),setRhinoOptions),
    [documentStore,optionsDocumentSession,optionsDocumentRevision,commit,setRhinoOptions],
  );

  const canonicalBoxExperiment=__TOMO_CANONICAL_BOX_OPT_IN__;
  const exactBoxCommitRef=useRef(commit);
  exactBoxCommitRef.current=commit;
  const readExactProfileSelection=useCallback(()=>({
    selectedCurveIds:selectedCurveIdsRef.current,
    selectedMeshIds:selectedMeshIdsRef.current,
    lockedCurveIds:lockedCurveIdsRef.current,
    layers:layersRef.current,
    otherSelection:!!(selectedLightIdRef.current||selectedAnnotationIdRef.current||selectedClippingSectionIdRef.current||
      subObjectRef.current||nativeSubDSelectionRef.current.length||chainRef.current||subDPostSelectRef.current||
      groupEditCtxRef.current||interactiveSessionRef.current||blueprintFocusRef.current),
  }),[]);
  const readAiExactExtrudeSelection=useCallback(():ExtrudeSelection=>{
    const selection=readExactProfileSelection(), scene=documentStore.getSnapshot();
    const [selectedId]=selection.selectedCurveIds;
    const matches=selectedId ? scene.sceneCurves.filter(curve=>curve.id===selectedId) : [];
    const source=matches.length===1 ? matches[0] : undefined;
    const sourceLayers=selection.layers.filter(row=>row.name===(source?.layer??activeLayerRef.current));
    const writable=!!selectedId && sourceLayers.length===1&&!sourceLayers[0]!.layerHidden&&!sourceLayers[0]!.layerLocked &&
      !selection.lockedCurveIds.includes(selectedId)&&!scene.hiddenCurveIds.includes(selectedId);
    return {session:documentStore.session,revision:documentStore.revision,
      ownerIds:[...selection.selectedCurveIds,...selection.selectedMeshIds,...(selection.otherSelection?["<other selection>"]:[])],
      contour:source ? {source,writable,standalone:!blockObjectMapRef.current.has(selectedId!)&&
        !groupsRef.current.some(group=>group.ids.includes(selectedId!))} : null};
  },[documentStore,readExactProfileSelection]);
  // One live host for hand-entered and AI Box/Extrude. Both use the same
  // ticket generation and document commit; never mint a parallel owner.
  const {prepareExactBox,prepareExactExtrusion}=useMemo(()=>{
    let service:Promise<ReturnType<typeof createCanonicalBoxService>>|undefined;
    const acquire=async()=>{
      if(!canonicalBoxExperiment) throw Error("Exact creation is unavailable.");
      const session=documentStore.session,revision=documentStore.revision,layer=activeLayerRef.current;
      const prepare=await (service??=import("./app/rhino/canonicalBox").then(({createCanonicalBoxService})=>
        createCanonicalBoxService({
          read(){
            const layer=activeLayerRef.current;
            const writable=layersRef.current.some(row=>row.name===layer&&!row.layerHidden&&!row.layerLocked) &&
              !(groupEditCtxRef.current||interactiveSessionRef.current||subObjectRef.current||
                nativeSubDSelectionRef.current.length||chainRef.current||subDPostSelectRef.current||blueprintFocusRef.current);
            return {session:documentStore.session,revision:documentStore.revision,
              scene:documentStore.getSnapshot(),layer,writable,profileSelection:readExactProfileSelection(),
              relations:{blocks:blocksRef.current,blockInstances:blockInstancesRef.current,groups:groupsRef.current,
                subdCages:[...subdCagesRef.current],historyLinks:[...historyLinksRef.current]}};
          },
          commit(patch){
            const changed=exactBoxCommitRef.current(patch);
            if(changed) lastCreatedIdsRef.current=patch.selectedMeshIds??[];
            return changed;
          },
        })));
      if(documentStore.session!==session||documentStore.revision!==revision||activeLayerRef.current!==layer)
        throw Error("Exact creation preview expired.");
      return prepare;
    };
    return {
      prepareExactBox:async(input:CanonicalBoxInput)=>(await acquire())(input),
      prepareExactExtrusion:async(input:CanonicalExtrusionInput)=>(await acquire()).prepareCanonicalExtrusion(input),
    };
  },[canonicalBoxExperiment,documentStore,readExactProfileSelection]);

  // These ordinary commands cannot yet preserve owned face-region identities
  // or the V7 relationship constraints. Refuse before any legacy side effect.
  const refuseRectangleLegacyEdit=useCallback((command:string,ids:readonly string[])=>{
    if(!documentStore.getSnapshot().sketchRectangleOwners.some(owner=>ids.includes(owner.meshId))) return false;
    log("error",rhinoOptionsRef.current.appearance.language==="zh-CN"
      ? `${command}：暂不支持实验矩形面及其混合选择。没有改动；如需操作其它对象，请单独选择。`
      : `${command}: experimental SketchUp rectangles cannot use this command. Nothing changed; select ordinary objects on their own.`);
    return true;
  },[documentStore,log]);

  // Capture the rendered revision, then recheck against the live runtime on click.
  const bakeRevision = graphRef.currentEvaluation?.revision ?? -1;
  const handleBakeBlueprintToScene = useCallback(
    (target: {kind:"node"; nodeId:string} | {kind:"all"}) => {
      const selection = resolveBlueprintBake(graphRef.currentEvaluation,result,{...target,revision:bakeRevision});
      if (!selection.ok) {
        const reason = {
          stale: "Preview out of date. Compile before baking.",
          empty: "No geometry for this output. Check its connections and preview.",
          unresolved: "Output ownership unavailable or ambiguous. Nothing baked.",
          failed: "Resolve evaluation errors before baking.",
          selection: "Select one output node or explicitly choose Bake All.",
        }[selection.reason];
        log("info","Bake: " + reason);
        setStatus("Bake: " + reason);
        return;
      }
      const {meshes:sourceMeshes,curves:sourceCurves} = selection;
      const cleanPreviewName = (name: string): string =>
        name
          .replace(/^gh-preview(-crv)?::[^:]*::\d*\s*/, "")
          .replace(/gh-preview(-crv)?/g, "")
          .trim();
      const bakedMeshes = sourceMeshes.map((mesh) => {
        const isGhCoral =
          mesh.color[0] === 214 && mesh.color[1] === 92 && mesh.color[2] === 92;
        const keepColor = mesh.vertexColors?.length || mesh.heatmapMeta || !isGhCoral;
        return {
          ...clone(mesh),
          id: uid("mesh"),
          name: cleanPreviewName(mesh.name) || "Baked Mesh",
          layer: activeLayerRef.current,
          color: (keepColor ? mesh.color : [186, 198, 212]) as [number, number, number],
        };
      });
      const bakedCurves = sourceCurves.map((curve) => ({ ...clone(curve), id: uid("crv"), layer: activeLayerRef.current }));
      if (!commit(
        {
          sceneMeshes: [...sceneMeshesRef.current, ...bakedMeshes],
          sceneCurves: [...sceneCurvesRef.current, ...bakedCurves],
          selectedMeshIds: bakedMeshes.map((m) => m.id),
          selectedCurveIds: bakedCurves.map((c) => c.id as string),
        },
        true,
        "bake-scene",
      )) return;
      log(
        "result",
        `Bake: baked ${bakedMeshes.length} mesh(es) and ${bakedCurves.length} curve(s) into the 3D scene (Ctrl+Z to undo).`,
      );
    },
    [bakeRevision, commit, graphRef, log, result],
  );


  const doUndo = useCallback(() => {
    if (!documentStore.undo(takeSnapshot, applySnapshot)) {
      log("info", "Undo: nothing to undo.");
      return;
    }
    log("result", "Undo — reverted the last change (Ctrl+Z).");
  }, [applySnapshot, documentStore, log, takeSnapshot]);

  const doRedo = useCallback(() => {
    if (!documentStore.redo(takeSnapshot, applySnapshot)) {
      log("info", "Redo: nothing to redo.");
      return;
    }
    log("result", "Redo — reapplied the undone change (Ctrl+Y).");
  }, [applySnapshot, documentStore, log, takeSnapshot]);

  /* ---------------- kinetic timeline ---------------- */
  const handleKineticSliderUpdate = useCallback(
    (nodeId: string, value: number) => {
      if (!Number.isFinite(value)) return;
      const current = graphRef.current;
      const index = current.nodes.findIndex((n) => n.id === nodeId);
      if (index < 0) return;
      const node = current.nodes[index];
      if (!node) return;
      const prev = node.params["value"];
      if (prev && prev.kind === "Float" && prev.value === value) return;
      const pin: PinValue = { kind: "Float", value };
      const nextGraph: BlueprintGraph = {
        ...current,
        nodes: current.nodes.map((n, i) =>
          i === index ? { ...n, params: { ...n.params, value: pin } } : n,
        ),
      };
      // Animation frames bypass document history. The runtime samples motion.
      changeGraph(nextGraph, true);
    },
    [changeGraph],
  );

  const lang: AppLanguage = rhinoOptions.appearance.language === "zh-CN" ? "zh-CN" : "en";
  const blankBuildHint = graph === EMPTY_GRAPH && autoEval && !compiling
    ? (lang === "zh-CN" ? "已就绪，添加节点后自动求值" : "Ready · adding a node builds automatically")
    : null;
  const loft = useLoftSubD(sceneCurves, lang === "zh-CN");
  const beginLoft = loft.begin;
  const cancelLoft = loft.cancel;
  const revolveUI = useRevolveSubD(lang === "zh-CN");
  const beginRevolve = revolveUI.begin, cancelRevolve = revolveUI.cancel;
  const transientMesh = revolveUI.mesh ?? loft.mesh;
  const knifeUI = useKnifeStrip(sceneMeshes, subdCagesRef.current, lang === "zh-CN");
  const beginKnife = knifeUI.begin, cancelKnife = knifeUI.cancel;
  const matchUI = useMatchSubD(sceneMeshes, lang === "zh-CN", rhinoOptions.units);
  const beginMatch = matchUI.begin, cancelMatch = matchUI.cancel;

  /* ---------------- mesh resolution helpers ---------------- */
  const allMeshesNow = useCallback((): TriMeshData[] => {
    const deleted = new Set(deletedMeshIdsRef.current);
    return [...(resultRef.current?.meshes ?? []), ...sceneMeshesRef.current].filter(
      (m) => !deleted.has(m.id),
    );
  }, []);

  const resolveSelected = useCallback((): TriMeshData[] => {
    const selected = new Set(selectedMeshIdsRef.current);
    const locked = new Set(lockedMeshIdsRef.current);
    return allMeshesNow().filter((m) => selected.has(m.id) && !locked.has(m.id));
  }, [allMeshesNow]);

  const resolveSelectedCurves = useCallback((): CurveData[] => {
    const selected = new Set(selectedCurveIdsRef.current);
    const hidden = new Set(hiddenCurveIdsRef.current);
    const locked = new Set(lockedCurveIdsRef.current);
    return sceneCurvesRef.current.filter(
      (c) => selected.has(c.id ?? "") && !hidden.has(c.id ?? "") && !locked.has(c.id ?? ""),
    );
  }, []);

  /* ---------------- Q-21B: Rhino 9 Layer State Manager ---------------- */
  const layerStateEntriesNow = useCallback((): LayerStateEntry[] => {
    const meshIdsByLayer = new Map<string, string[]>();
    const curveIdsByLayer = new Map<string, string[]>();
    const bucket = (map: Map<string, string[]>, name: string): string[] => {
      const existing = map.get(name);
      if (existing) return existing;
      const created: string[] = [];
      map.set(name, created);
      return created;
    };
    for (const m of allMeshesNow()) bucket(meshIdsByLayer, m.layer || "Default").push(m.id);
    for (const c of sceneCurvesRef.current) {
      if (c.id) bucket(curveIdsByLayer, c.layer || "Default").push(c.id);
    }
    const names: string[] = [];
    const seen = new Set<string>();
    const note = (name: string): void => {
      if (!seen.has(name)) {
        seen.add(name);
        names.push(name);
      }
    };
    layersRef.current.forEach((l) => note(l.name));
    meshIdsByLayer.forEach((_, name) => note(name));
    curveIdsByLayer.forEach((_, name) => note(name));
    return names.map((name) => {
      const known = layersRef.current.find((l) => l.name === name);
      return {
        name, visible: !known?.layerHidden, locked: !!known?.layerLocked,
        color: rgbCss(known?.color ?? ([170, 182, 194] as [number, number, number])),
      };
    });
  }, [allMeshesNow]);

  const applyLayerStateEntries = useCallback(
    (entries: readonly LayerStateEntry[], only?: "visibility" | "lock") => {
      if (entries.length === 0) return;
      const parseHex = (hex: string): [number, number, number] | null => {
        const m = hex.trim().match(/^#([0-9a-f]{6})$/i);
        if (!m) return null;
        const n = Number.parseInt(m[1] as string, 16);
        return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
      };
      const meshes = allMeshesNow();
      const curves = sceneCurvesRef.current;
      const nextLayers = layersRef.current.map((l) => ({ ...l }));
      const hiddenMeshes = new Set(hiddenMeshIdsRef.current);
      const hiddenCurves = new Set(hiddenCurveIdsRef.current);
      const lockedMeshes = new Set(lockedMeshIdsRef.current);
      const lockedCurves = new Set(lockedCurveIdsRef.current);
      for (const entry of entries) {
        const color = parseHex(entry.color);
        const idx = nextLayers.findIndex((l) => l.name === entry.name);
        if (idx >= 0) {
          if (color && !only) nextLayers[idx] = { ...nextLayers[idx]!, color };
        } else {
          nextLayers.push({ name: entry.name, color: color ?? ([170, 182, 194] as [number, number, number]) });
        }
        const meshIds = meshes.filter((m) => (m.layer || "Default") === entry.name).map((m) => m.id);
        const curveIds = curves
          .filter((c) => (c.layer || "Default") === entry.name && c.id)
          .map((c) => c.id as string);
        const layer = nextLayers[idx >= 0 ? idx : nextLayers.length - 1]!;
        const members = { meshIds, curveIds };
        if (only !== "lock") setLayerMask(layer, "layerHidden", members, {meshIds:hiddenMeshes,curveIds:hiddenCurves}, !entry.visible);
        if (only !== "visibility") setLayerMask(layer, "layerLocked", members, {meshIds:lockedMeshes,curveIds:lockedCurves}, entry.locked);
      }
      commit({
        layers: nextLayers,
        hiddenMeshIds: [...hiddenMeshes],
        hiddenCurveIds: [...hiddenCurves],
        lockedMeshIds: [...lockedMeshes],
        lockedCurveIds: [...lockedCurves],
        selectedMeshIds: selectedMeshIdsRef.current.filter((id) => !hiddenMeshes.has(id) && !lockedMeshes.has(id)),
        selectedCurveIds: selectedCurveIdsRef.current.filter((id) => !hiddenCurves.has(id) && !lockedCurves.has(id)),
      });
    },
    [allMeshesNow, commit],
  );

  /**
   * `LayerStateManager` / `SaveLayerState` / `RestoreLayerState`, handled
   * in App BEFORE every lazy gap-fill pack via a dynamic import of
   * ./rhino/layerStates (keeps the manager out of the entry chunk).
   * Bare LayerStateManager opens the Layers dock; with a state name it
   * restores that state (saved or built-in preset). Options: Action=
   * Save|Restore|Delete|Rename, Name=/State=, NewName= (rename).
   */
  const handleLayerStateCommand = useCallback(
    async (
      rawName: string,
      rawArgs: string,
      options?: Record<string, string>,
    ): Promise<boolean> => {
      const cmd = rawName.trim().toLowerCase().replace(/^_+/, "");
      if (cmd !== "layerstatemanager" && cmd !== "savelayerstate" && cmd !== "restorelayerstate") {
        return false;
      }
      const mod = await import("./rhino/layerStates");
      const opt = (aliases: string[]): string =>
        (options ? findOptString(options, aliases) : "") ?? "";
      let argName = opt(["Name", "State", "LayerState", "LayerStateName"]);
      if (!argName) {
        let rest = (rawArgs ?? "").trim();
        rest = rest.replace(new RegExp(`^!?${cmd}\\s+`, "i"), "").trim();
        const named = /\b(?:name|state)\s*=\s*("[^"]+"|'[^']+'|\S+)/i.exec(rest);
        if (named?.[1]) {
          argName = named[1].replace(/^["']|["']$/g, "");
        } else {
          const bare = rest.replace(/\s+\w+=\S+$/, "").trim();
          argName = bare.replace(/^["']|["']$/g, "").trim();
        }
      }
      const actionOpt = opt(["Action", "Mode"]).trim().toLowerCase();
      const canonical: Record<string, string> = {
        layerstatemanager: "LayerStateManager",
        savelayerstate: "SaveLayerState",
        restorelayerstate: "RestoreLayerState",
      };
      const displayName = canonical[cmd] as string;
      const persistStates = (next: SavedLayerState[]): SavedLayerState[] => {
        savedLayerStatesRef.current = next;
        setSavedLayerStates(next);
        mod.persistLayerStates(next);
        return next;
      };
      const openManager = (): void => {
        setDockTab("layers");
        setRightDockOpen(true);
        const known = savedLayerStatesRef.current.map((s) => s.name);
        log(
          "result",
          `Layer State Manager: ${known.length} saved state(s) (${known.join(", ") || "none"}) ` +
            `plus presets ${mod.BUILT_IN_LAYER_STATE_NAMES.join(", ")}. ` +
            "Use SaveLayerState <name> / RestoreLayerState <name> or the Layers dock.",
        );
      };
      const action =
        actionOpt ||
        (cmd === "savelayerstate" ? "save" : cmd === "restorelayerstate" ? "restore" : argName ? "restore" : "open");
      if (action === "save") {
        let name = argName;
        if (!name) {
          let n = savedLayerStatesRef.current.length + 1;
          const taken = new Set(savedLayerStatesRef.current.map((s) => s.name.toLowerCase()));
          while (taken.has(`layer state ${n}`)) n += 1;
          name = `Layer State ${n}`;
        }
        const created = mod.createLayerState(name, layerStateEntriesNow());
        persistStates(mod.saveLayerState(savedLayerStatesRef.current, created));
        log("result", `${displayName}: saved layer state "${created.name}" (${created.layers.length} layer(s)).`);
        return true;
      }
      if (action === "delete") {
        if (!argName) {
          log("error", `${displayName}: no layer state name given (Name=<name> or a bare name argument).`);
          return true;
        }
        persistStates(mod.deleteLayerState(savedLayerStatesRef.current, argName));
        log("result", `${displayName}: deleted layer state "${argName}".`);
        return true;
      }
      if (action === "rename") {
        const newName = opt(["NewName", "NewStateName", "To"]);
        if (!argName || !newName) {
          log("error", `${displayName}: rename needs the current name and NewName=<new name>.`);
          return true;
        }
        persistStates(mod.renameLayerState(savedLayerStatesRef.current, argName, newName));
        log("result", `${displayName}: renamed layer state "${argName}" to "${newName}".`);
        return true;
      }
      if (action === "restore") {
        if (!argName) {
          openManager();
          return true;
        }
        const entries = layerStateEntriesNow();
        const state =
          mod.getLayerState(savedLayerStatesRef.current, argName) ??
          mod.builtInLayerState(argName, entries);
        if (!state) {
          log(
            "error",
            `${displayName}: layer state "${argName}" not found. Saved: ` +
              `${savedLayerStatesRef.current.map((s) => s.name).join(", ") || "(none)"}; ` +
              `presets: ${mod.BUILT_IN_LAYER_STATE_NAMES.join(", ")}.`,
          );
          return true;
        }
        applyLayerStateEntries(mod.restoreLayerState(state, entries));
        log("result", `${displayName}: restored layer state "${state.name}" (${state.layers.length} layer(s)).`);
        return true;
      }
      openManager();
      return true;
    },
    [applyLayerStateEntries, layerStateEntriesNow, log],
  );

  /* Q-21B: reload persisted layer states once (dynamic import). */
  useEffect(() => {
    let cancelled = false;
    void import("./rhino/layerStates")
      .then((m) => {
        if (cancelled) return;
        const loaded = m.loadLayerStates();
        if (loaded.length > 0) {
          savedLayerStatesRef.current = loaded;
          setSavedLayerStates(loaded);
        }
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, []);

  const resolveSelectedCurve = useCallback((): CurveData | null => {
    const picked = resolveSelectedCurves()[0];
    if (picked) return picked;
    const hidden = new Set(hiddenCurveIdsRef.current);
    const curves = sceneCurvesRef.current.filter((c) => !hidden.has(c.id ?? ""));
    return lastCurveRef.current ?? curves[curves.length - 1] ?? (resultRef.current?.curves ?? []).slice(-1)[0] ?? null;
  }, [resolveSelectedCurves]);

  const uniqueCurveName = useCallback((base: string): string => {
    const existing = new Set(sceneCurvesRef.current.map((c) => c.name));
    let n = (nameSeqRef.current[`curve:${base}`] ?? 0) + 1;
    let candidate = n <= 1 ? base : `${base} ${n}`;
    while (existing.has(candidate)) {
      n += 1;
      candidate = `${base} ${n}`;
    }
    nameSeqRef.current[`curve:${base}`] = n;
    return candidate;
  }, []);

  const curveTransform = useCallback((c: CurveData, opts: CurveTransformOptions): CurveData => {
    const out = clone(c);
    const pivot = opts.pivot ?? [0, 0, 0];
    const rad = (d: number) => (d * Math.PI) / 180;
    out.points = out.points.map((p) => {
      let x = p.x;
      let y = p.y;
      let z = p.z;
      if (opts.scaleMatrix && opts.scaleMatrix.length >= 9) {
        const m = opts.scaleMatrix;
        const dx = x - pivot[0];
        const dy = y - pivot[1];
        const dz = z - pivot[2];
        x = pivot[0] + m[0]! * dx + m[1]! * dy + m[2]! * dz;
        y = pivot[1] + m[3]! * dx + m[4]! * dy + m[5]! * dz;
        z = pivot[2] + m[6]! * dx + m[7]! * dy + m[8]! * dz;
      } else if (opts.scale) {
        x = pivot[0] + (x - pivot[0]) * opts.scale[0];
        y = pivot[1] + (y - pivot[1]) * opts.scale[1];
        z = pivot[2] + (z - pivot[2]) * opts.scale[2];
      }
      if (opts.rotateDeg) {
        const [rx, ry, rz] = opts.rotateDeg;
        if (rx) {
          const dx = x - pivot[0];
          const dy = y - pivot[1];
          const dz = z - pivot[2];
          y = pivot[1] + dy * Math.cos(rad(rx)) - dz * Math.sin(rad(rx));
          z = pivot[2] + dy * Math.sin(rad(rx)) + dz * Math.cos(rad(rx));
        }
        if (ry) {
          const dx = x - pivot[0];
          const dy = y - pivot[1];
          const dz = z - pivot[2];
          x = pivot[0] + dx * Math.cos(rad(ry)) + dz * Math.sin(rad(ry));
          z = pivot[2] - dx * Math.sin(rad(ry)) + dz * Math.cos(rad(ry));
        }
        if (rz) {
          const dx = x - pivot[0];
          const dy = y - pivot[1];
          x = pivot[0] + dx * Math.cos(rad(rz)) - dy * Math.sin(rad(rz));
          y = pivot[1] + dx * Math.sin(rad(rz)) + dy * Math.cos(rad(rz));
        }
      }
      if (opts.mirrorNormal) {
        const n = opts.mirrorNormal;
        const len = Math.hypot(n[0], n[1], n[2]) || 1;
        const dot = (x - pivot[0]) * n[0] / len + (y - pivot[1]) * n[1] / len + (z - pivot[2]) * n[2] / len;
        x -= 2 * dot * n[0] / len;
        y -= 2 * dot * n[1] / len;
        z -= 2 * dot * n[2] / len;
      }
      if (opts.translate) {
        x += opts.translate[0];
        y += opts.translate[1];
        z += opts.translate[2];
      }
      return { x, y, z };
    });
    return out;
  }, []);

  const curveOptsFromCommand = useCallback((
    cmdName: string,
    vec: (aliases: string[], fallback: Pt) => Pt,
  ): CurveTransformOptions => {
    switch (cmdName) {
      case "Mirror": return { mirrorNormal: vec(["Normal", "PlaneNormal"], [0, 0, 1]), pivot: vec(["Point", "Center", "Origin", "Pivot"], [0, 0, 0]) };
      default: return {};
    }
  }, []);

  const uniqueMeshName = useCallback((base: string): string => {
    const existing = new Set(allMeshesNow().map((m) => m.name));
    let n = (nameSeqRef.current[base] ?? 0) + 1;
    let candidate = n <= 1 ? base : `${base} ${n}`;
    while (existing.has(candidate)) {
      n += 1;
      candidate = `${base} ${n}`;
    }
    nameSeqRef.current[base] = n;
    return candidate;
  }, [allMeshesNow]);

  /* Bake transformed copies into sceneMeshes.
     - copy mode: originals stay, transformed clones are appended.
     - replace mode: scene meshes are transformed in place (same id);
       Blueprint-result meshes are cloned (new id) and the original hidden. */
  const bakeTransformed = useCallback(
    (
      sources: TriMeshData[],
      transform: (m: TriMeshData) => TriMeshData,
      mode: "replace" | "copy",
    ): { sceneMeshes: TriMeshData[]; hiddenMeshIds: string[]; newIds: string[] } => {
      let nextScene = [...sceneMeshesRef.current];
      const nextHidden = [...hiddenMeshIdsRef.current];
      const newIds: string[] = [];
      for (const source of sources) {
        const transformed = transform(source);
        transformed.layer = source.layer || activeLayerRef.current;
        if (mode === "copy") {
          transformed.id = uid("mesh");
          transformed.name = `${source.name}_Copy`;
          nextScene.push(transformed);
          newIds.push(transformed.id);
        } else if (nextScene.some((m) => m.id === source.id)) {
          transformed.id = source.id;
          nextScene = nextScene.map((m) => (m.id === source.id ? transformed : m));
          newIds.push(source.id);
        } else {
          transformed.id = uid("mesh");
          transformed.name = source.name;
          nextScene.push(transformed);
          if (!nextHidden.includes(source.id)) nextHidden.push(source.id);
          newIds.push(transformed.id);
        }
      }
      return { sceneMeshes: nextScene, hiddenMeshIds: nextHidden, newIds };
    },
    [],
  );

  /* P-3D: objects created inside Block edit mode belong to every linked
     sibling instance of the same block. Appends the fresh ids to the edited
     instance + edit context, mirrors the geometry to each sibling (through
     the edited instance's world transform), keeps the BlockDef current for
     future Insert commands, and returns the mirrored copies so the caller
     can commit them together with the originals. */
  const attachAndSyncNewBlockObjects = useCallback(
    (
      freshMeshes: TriMeshData[],
      freshCurves: CurveData[],
    ): { extraMeshes: TriMeshData[]; extraCurves: CurveData[] } => {
      const ctx = groupEditCtxRef.current;
      if (!ctx || ctx.kind !== "block") return { extraMeshes: [], extraCurves: [] };
      const edited = blockInstancesRef.current.find((b) => b.id === ctx.instanceId);
      if (!edited) return { extraMeshes: [], extraCurves: [] };

      const freshMeshIds = freshMeshes.map((m) => m.id);
      const freshCurveIds = freshCurves.map((c) => c.id).filter((id): id is string => Boolean(id));
      const freshIds = [...freshMeshIds, ...freshCurveIds];

      /* 1. The new objects are members of the edited instance. */
      edited.objectIds = Array.from(new Set([...edited.objectIds, ...freshIds]));
      for (const oid of freshIds) blockObjectMapRef.current.set(oid, edited.id);
      const nextCtx: GroupEditContext = {
        ...ctx,
        memberIds: Array.from(new Set([...ctx.memberIds, ...freshIds])),
      };
      groupEditCtxRef.current = nextCtx;
      setGroupEditCtx(nextCtx);

      /* 2. Block-local copies keep the definition current for Insert. */
      const def = blocksRef.current.find((b) => b.name === edited.blockName);
      const basePoint: Pt = def ? [...def.basePoint] : [0, 0, 0];
      const invScale = 1 / (edited.scale || 1);
      const localOffset: Pt = [
        basePoint[0] - edited.insertion[0],
        basePoint[1] - edited.insertion[1],
        basePoint[2] - edited.insertion[2],
      ];
      const toLocalMesh = (m: TriMeshData): TriMeshData =>
        transformMeshLocal(m, {
          scale: [invScale, invScale, invScale],
          rotateDeg: [0, 0, -edited.angleDeg],
          pivot: edited.insertion,
          translate: localOffset,
        });
      const toLocalCurve = (c: CurveData): CurveData =>
        curveTransform(c, {
          scale: [invScale, invScale, invScale],
          rotateDeg: [0, 0, -edited.angleDeg],
          pivot: edited.insertion,
          translate: localOffset,
        });

      /* 3. Mirror to sibling instances of the same block. */
      const propagated = propagateBlockAddition(
        freshMeshes,
        freshCurves,
        blockInstancesRef.current,
        ctx,
        (p) => uid(p),
      );
      for (const [siblingId, siblingIds] of Object.entries(propagated.siblingNewIds)) {
        const sibling = blockInstancesRef.current.find((b) => b.id === siblingId);
        if (!sibling) continue;
        sibling.objectIds = Array.from(new Set([...sibling.objectIds, ...siblingIds]));
        for (const oid of siblingIds) blockObjectMapRef.current.set(oid, sibling.id);
      }
      const extraMeshes = propagated.addedMeshes;
      const extraCurves = propagated.addedCurves;

      if (def) {
        const nextDefs = blocksRef.current.map((b) =>
          b === def
            ? {
                ...b,
                meshes: [
                  ...b.meshes,
                  ...freshMeshes.map((m) => {
                    const copy = toLocalMesh(m);
                    copy.id = uid("mesh");
                    return copy;
                  }),
                ],
                curves: [
                  ...b.curves,
                  ...freshCurves.map((c) => {
                    const copy = toLocalCurve(c);
                    copy.id = uid("crv");
                    return copy;
                  }),
                ],
              }
            : b,
        );
        blocksRef.current = nextDefs;
        setBlocks(nextDefs);
      }

      return { extraMeshes, extraCurves };
    },
    [setBlocks, setGroupEditCtx],
  );

  const finishCreatedMesh = useCallback(
    (mesh: TriMeshData, label: string, color?: [number, number, number], subD?: SubDCage,
      selection:"preserve-curves"|"mesh-only"="preserve-curves") => {
      mesh.id = uid("mesh");
      mesh.layer = activeLayerRef.current;
      mesh.name = uniqueMeshName(mesh.name || label);
      if (color) mesh.color = [...color] as [number, number, number];
      const synced = attachAndSyncNewBlockObjects([mesh], []);
      commit({
        sceneMeshes: [...sceneMeshesRef.current, mesh, ...synced.extraMeshes],
        selectedMeshIds: [mesh.id],
        ...(selection==="mesh-only" ? {selectedCurveIds:[]} : {}),
        archPropsMap: { ...archPropsMapRef.current, [mesh.id]: defaultArchProps(mesh) },
      });
      lastCreatedIdsRef.current = [mesh.id];
      const stats = computeMeshStats(mesh);
      const estimated = subD && hasClosedSubDCage(subD) && Number.isFinite(stats.volume);
      if (subD && rhinoOptionsRef.current.appearance.language === "zh-CN") {
        const units = rhinoOptionsRef.current.units;
        const summary = estimated
          ? `网格估算体积 ${formatMeasurement(Math.abs(stats.volume), 3, units)}`
          : "未封闭或无法确认闭合";
        log("result", `已在图层 ${mesh.layer} 创建 ${mesh.name}，${stats.triangles} 个三角面，${summary}，面积 ${formatMeasurement(stats.area, 2, units)}。`);
      } else {
        const quantity = !subD
          ? (canMeasureVolume(mesh, stats.volume) ? `volume ${fmt2(Math.abs(stats.volume))}` : "volume N/A (open or unverified mesh)")
          : estimated ? `mesh volume estimate ${fmt2(Math.abs(stats.volume))}`
          : "open or unverified SubD";
        log("result", `Created ${mesh.name} on layer ${mesh.layer} — ${stats.triangles} triangles, ${quantity}, area ${fmt2(stats.area)}.`);
      }
      return mesh;
    },
    [attachAndSyncNewBlockObjects, commit, log, uniqueMeshName],
  );

  const finishCreatedCurve = useCallback(
    (curve: CurveData, label: string) => {
      const stored = clone(curve);
      stored.id = uid("crv");
      stored.name = uniqueCurveName(stored.name || label);
      stored.layer = activeLayerRef.current;
      stored.color = stored.color || [61, 211, 245];
      const synced = attachAndSyncNewBlockObjects([], [stored]);
      commit({
        sceneCurves: [...sceneCurvesRef.current, stored, ...synced.extraCurves],
        selectedCurveIds: [stored.id as string],
      });
      lastCreatedIdsRef.current = [stored.id];
      lastCurveRef.current = stored;
      log(
        "result",
        `Created ${label} curve — ${stored.points.length} points${stored.closed ? ", closed" : ""}. ` +
          "ExtrudeCrv/Pipe will use it as the profile.",
      );
      return stored;
    },
    [attachAndSyncNewBlockObjects, commit, log, uniqueCurveName],
  );

  /* Q-24B: Rhino 9 Plug-in Manager + MIT UNA / UCL Space Syntax official
     plug-in commands (PlugInManager, CommercialCluster, UnaAnalyze,
     CommercialFloorplan, SpaceSyntaxVGA). Handled in App BEFORE every
     lazy gap-fill pack via dynamic import of ./plugins/sdk,
     ./plugins/mitUnaPlugin and ./plugins/uclSpaceSyntaxPlugin so the
     entry chunk stays small; the engines themselves live in the lazy
     chunks and are shared with the blueprint evaluators. */
  const handlePluginCommand = useCallback(
    async (rawName: string, rawArgs = "", options?: Record<string, string>): Promise<boolean> => {
      const cmd = rawName.trim().toLowerCase().replace(/^_+/, "").replace(/^!/, "");
      const isManager = cmd === "pluginmanager" || cmd === "plugins" || cmd === "插件管理器";
      const isCluster = cmd === "commercialcluster";
      const isUna = cmd === "unaanalyze";
      const isOptimize = cmd === "optimizecluster";
      const isFloorplan = cmd === "commercialfloorplan";
      const isVga = cmd === "spacesyntaxvga";
      const isSolarRadiation = cmd === "solarradiation";
      const isWindCanyon = cmd === "windcanyon";
      const isSolarCourtyard = cmd === "solarcourtyard";
      const isEgressAnalyze = cmd === "egressanalyze";
      const isDaylightDepth = cmd === "daylightdepth";
      const isTowerCorePlan = cmd === "towercoreplan";
      const isParkingLayout = cmd === "parkinglayout";
      const isTrussFea = cmd === "trussfea";
      const isFunicularVault = cmd === "funicularvault";
      const isTimberGridshell = cmd === "timbergridshell";
      const isTopoOptCantilever = cmd === "topooptcantilever";
      const isEmbodiedCarbon = cmd === "embodiedcarbon";
      const isSabineRt60 = cmd === "sabinert60";
      const isAuditoriumRaytrace = cmd === "auditoriumraytrace";
      const isConcertHall = cmd === "concerthall";
      const isAcousticCanopy = cmd === "acousticcanopy";
      const isWalkshedIsochrone = cmd === "walkshedisochrone";
      const isLandUseEntropy = cmd === "landuseentropy";
      const isTodMasterplan = cmd === "todmasterplan";
      const isTransitCorridor = cmd === "transitcorridor";
      const isAdaptiveShading = cmd === "adaptiveshading";
      const isRoboticToolpath = cmd === "robotictoolpath";
      const isKineticOrigamiFacade = cmd === "kineticorigamifacade";
      const isRoboticTimberPavilion = cmd === "robotictimberpavilion";
      const isSocialForceCrowd = cmd === "socialforcecrowd";
      const isFruinLosAudit = cmd === "fruinlosaudit";
      const isTransitConcourse = cmd === "transitconcourse";
      const isStadiumVomitory = cmd === "stadiumvomitory";
      if (!isManager && !isCluster && !isUna && !isOptimize && !isFloorplan && !isVga && !isSolarRadiation && !isWindCanyon && !isSolarCourtyard && !isEgressAnalyze && !isDaylightDepth && !isTowerCorePlan && !isParkingLayout && !isTrussFea && !isFunicularVault && !isTimberGridshell && !isTopoOptCantilever && !isEmbodiedCarbon && !isSabineRt60 && !isAuditoriumRaytrace && !isConcertHall && !isAcousticCanopy && !isWalkshedIsochrone && !isLandUseEntropy && !isTodMasterplan && !isTransitCorridor && !isAdaptiveShading && !isRoboticToolpath && !isKineticOrigamiFacade && !isRoboticTimberPavilion && !isSocialForceCrowd && !isFruinLosAudit && !isTransitConcourse && !isStadiumVomitory) return false;
      const parsedOpts: Record<string, string> = { ...(options ?? {}) };
      for (const match of rawArgs.matchAll(/([A-Za-z_][\w]*)=([^\s;]+)/g)) {
        const key = match[1] as string;
        if (!(key in parsedOpts)) parsedOpts[key] = (match[2] as string).replace(/^"|"$/g, "");
      }
      const optNum = (aliases: string[], fallback: number): number => {
        const text = findOptString(parsedOpts, aliases);
        const value = text !== undefined ? Number.parseFloat(text) : Number.NaN;
        return Number.isFinite(value) ? value : fallback;
      };
      const optBool = (aliases: string[], fallback: boolean): boolean => {
        const text = findOptString(parsedOpts, aliases)?.trim().toLowerCase();
        if (text === undefined || text === "") return fallback;
        return text !== "false" && text !== "0" && text !== "no";
      };
      const sdk = await import("./plugins/sdk");
      const registry = sdk.pluginRegistry;
      const registerOfficials = async (): Promise<void> => {
        const { ensureOfficialPlugins } = await import("./plugins/officialPlugins");
        const { failedIds } = await ensureOfficialPlugins(registry);
        if (failedIds.length > 0) {
          log("error", `Failed to register official plugins: ${failedIds.join(", ")}`);
        }
      };
      if (isManager) {
        await registerOfficials();
        setEnabledPluginCount(registry.enabledIds().length);
        setPluginManagerOpen(true);
        log(
          "result",
          `PlugInManager: ${registry.enabledIds().length} plug-in(s) enabled (${registry.enabledIds().join(", ") || "none"}) — toggles are hot and persisted.`,
        );
        return true;
      }
      if (isCluster || isUna || isOptimize) {
        await registerOfficials();
        if (!registry.isEnabled("mit-una")) {
          log("error", "MIT Urban Network Analysis plug-in is disabled — enable it in the Plug-in Manager (PlugInManager).");
          return true;
        }
        const mit = await import("./plugins/mitUnaPlugin");
        const width = optNum(["Width"], 240);
        const depth = optNum(["Depth"], 200);
        const nx = Math.trunc(optNum(["Nx", "NX"], 9));
        const ny = Math.trunc(optNum(["Ny", "NY"], 8));
        if (isUna) {
          const network = mit.unaGridNetwork(nx, ny, { width, depth });
          const summary = mit.analyzeUnaNetwork(network, {
            radius: optNum(["Radius"], Math.hypot(width, depth)),
            beta: optNum(["Beta"], 2),
          });
          finishCreatedMesh(
            mit.unaHeatmapMesh(network, summary.gravity, { nx, ny, name: "UNA Gravity Heatmap" }),
            "UNA Gravity Heatmap",
          );
          log(
            "result",
            `UnaAnalyze: mean reach ${summary.meanReach.toFixed(1)}, mean gravity ${summary.meanGravity.toFixed(3)}, ` +
              `mean betweenness ${summary.meanBetweenness.toFixed(3)} — gravity heatmap added to the scene.`,
          );
          return true;
        }
        if (isOptimize) {
          /* Q-25B: Pareto sweep over street-spacing configurations; the
             balanced knee candidate's cluster + heatmap enter the scene. */
          const pareto = mit.optimizeCommercialClusterPareto(
            width,
            depth,
            optNum(["Far", "TargetFar", "TargetFAR"], 2.5),
            Math.trunc(optNum(["Candidates", "NumCandidates"], 8)),
            Math.trunc(optNum(["Seed"], 42)),
          );
          const recommended = pareto.candidates[pareto.recommendedIndex];
          finishCreatedMesh(pareto.bestCluster.mesh, "Optimized Commercial Cluster");
          finishCreatedMesh(pareto.bestCluster.heatmapMesh, "Optimized Cluster Heatmap");
          log(
            "result",
            `OptimizeCluster: ${pareto.candidates.length} candidates, ${pareto.paretoIndices.length} on the Pareto frontier; ` +
              `recommended #${pareto.recommendedIndex} (mean gravity ${recommended?.meanGravity.toFixed(3) ?? "—"}, ` +
              `FAR accuracy ${recommended?.farAccuracy.toFixed(3) ?? "—"}, daylight SVF ${recommended?.meanDaylightSvf.toFixed(3) ?? "—"}) — ` +
              `achieved FAR ${pareto.bestCluster.achievedFar.toFixed(2)}.`,
          );
          return true;
        }
        const result = mit.generateCommercialCluster({
          width,
          depth,
          nx,
          ny,
          anchorCount: Math.trunc(optNum(["Anchors", "AnchorCount"], 4)),
          targetFar: optNum(["Far", "TargetFar", "TargetFAR"], 2.5),
          beta: optNum(["Beta"], 1),
        });
        finishCreatedMesh(result.mesh, "Commercial Cluster");
        finishCreatedMesh(result.heatmapMesh, "Commercial Cluster Heatmap");
        log(
          "result",
          `CommercialCluster: ${result.anchorCount} anchor hub(s), ${result.plazaCount} plaza(s), ${result.buildings.length} buildings — ` +
            `achieved FAR ${result.achievedFar.toFixed(2)} (target ${result.targetFar.toFixed(2)}).`,
        );
        return true;
      }
      if (isEgressAnalyze || isDaylightDepth || isTowerCorePlan || isParkingLayout) {
        await registerOfficials();
        if (!registry.isEnabled("building-code-egress")) {
          log("error", "Building Code & Fire Egress plug-in is disabled — enable it in the Plug-in Manager (PlugInManager).");
          return true;
        }
        const bc = await import("./plugins/buildingCodePlugin");
        if (isEgressAnalyze) {
          const report = bc.computeEgressDijkstra({
            width: optNum(["Width"], 48),
            depth: optNum(["Depth"], 36),
            cols: Math.trunc(optNum(["Cols"], 16)),
            rows: Math.trunc(optNum(["Rows"], 12)),
            sprinklered: optBool(["Sprinklered"], true),
            obstacles: allMeshesNow(),
          });
          finishCreatedMesh(report.heatmapMesh, "Egress Travel Heatmap");
          log(
            "result",
            `EgressAnalyze: maxTravelM ${report.maxTravelM.toFixed(1)} m (mean ${report.meanTravelM.toFixed(1)} m), ` +
              `ibcCompliant ${report.ibcCompliant} (max allowed ${report.maxAllowedM} m) — depthmapX heatmap added to the scene.`,
          );
          return true;
        }
        if (isDaylightDepth) {
          const report = bc.computeDaylightDepth({
            width: optNum(["Width"], 48),
            depth: optNum(["Depth"], 36),
            cols: Math.trunc(optNum(["Cols"], 16)),
            rows: Math.trunc(optNum(["Rows"], 12)),
            floorHeight: optNum(["FloorHeight", "Floor"], 4),
            obstacles: allMeshesNow(),
          });
          finishCreatedMesh(report.heatmapMesh, "Daylight Depth Heatmap");
          log(
            "result",
            `DaylightDepth: meanDepthM ${report.meanDepthM.toFixed(1)} m, daylitRatio ${report.daylitRatio.toFixed(3)} ` +
              `(EN 17037 threshold ${report.daylitThresholdM.toFixed(1)} m) — Viridis heatmap added to the scene.`,
          );
          return true;
        }
        if (isTowerCorePlan) {
          const result = bc.generateCoreFloorplan({
            width: optNum(["Width"], 48),
            depth: optNum(["Depth"], 36),
            floors: Math.trunc(optNum(["Floors"], 24)),
            floorHeight: optNum(["FloorHeight", "Floor"], 4),
            leaseBays: Math.trunc(optNum(["LeaseBays", "Lease"], 8)),
          });
          finishCreatedMesh(result.mesh, "Tower Core Floorplan");
          finishCreatedMesh(result.heatmapMesh, "Tower Core Egress Heatmap");
          for (const curve of result.corridorCurves) finishCreatedCurve(curve, curve.name || "Egress Corridor");
          log(
            "result",
            `TowerCorePlan: coreEfficiency ${result.coreEfficiency.toFixed(3)}, maxEgressM ${result.maxEgressM.toFixed(1)} m, ` +
              `daylitRatio ${result.daylitRatio.toFixed(3)}, ibcCompliant ${result.ibcCompliant} — floorplan, egress heatmap and corridor loop added to the scene.`,
          );
          return true;
        }
        const parking = bc.generateParkingLayout({
          width: optNum(["Width"], 72),
          depth: optNum(["Depth"], 54),
          stallW: optNum(["StallWidth", "StallW"], 2.5),
          stallD: optNum(["StallDepth", "StallD"], 5.2),
          aisleW: optNum(["AisleWidth", "AisleW"], 6),
        });
        finishCreatedMesh(parking.mesh, "Parking Garage Layout");
        for (const curve of parking.aisleCurves) finishCreatedCurve(curve, curve.name || "Drive Aisle");
        log(
          "result",
          `ParkingLayout: stallCount ${parking.stallCount}, adaStallCount ${parking.adaStallCount}, ` +
            `areaPerStallM2 ${parking.areaPerStallM2.toFixed(1)} — parking layout and drive aisle curves added to the scene.`,
        );
        return true;
      }
      if (isTrussFea || isFunicularVault || isTimberGridshell || isTopoOptCantilever || isEmbodiedCarbon) {
        await registerOfficials();
        if (!registry.isEnabled("structural-karamba")) {
          log("error", "Structural Topology & Timber Shells plug-in is disabled — enable it in the Plug-in Manager (PlugInManager).");
          return true;
        }
        const sk = await import("./plugins/structuralKarambaPlugin");
        if (isTrussFea) {
          const out = sk.computeTrussFea3d({
            span: optNum(["Span"], 24),
            width: optNum(["Width"], 4),
            depth: optNum(["Depth"], 2.4),
            bays: Math.trunc(optNum(["Bays"], 8)),
            loadKn: optNum(["LoadKn", "Load"], 120),
            materialCode: Math.trunc(optNum(["MaterialCode", "Material"], 0)),
          });
          finishCreatedMesh(out.heatmapMesh, "Truss FEA Utilization Heatmap");
          log(
            "result",
            `TrussFEA: maxDeflectionMm ${out.maxDeflectionMm.toFixed(2)}, maxUtilization ${out.maxUtilization.toFixed(3)}, ` +
              `totalMassKg ${out.totalMassKg.toFixed(0)} — utilization heatmap added to the scene.`,
          );
          return true;
        }
        if (isFunicularVault) {
          const out = sk.generateFunicularVaultShell({
            spanX: optNum(["SpanX", "Span"], 28),
            spanY: optNum(["SpanY"], 24),
            nx: Math.trunc(optNum(["Nx", "NX"], 14)),
            ny: Math.trunc(optNum(["Ny", "NY"], 12)),
            loadKnM2: optNum(["LoadKnM2", "Load"], 6.5),
            forceDensity: optNum(["ForceDensity"], 16),
            oculusRatio: optNum(["OculusRatio", "Oculus"], 0.18),
          });
          finishCreatedMesh(out.mesh, "Funicular Vault Shell");
          finishCreatedMesh(out.heatmapMesh, "Funicular Vault Thrust Heatmap");
          for (const curve of out.ribCurves) finishCreatedCurve(curve, curve.name || "Thrust Rib");
          log(
            "result",
            `FunicularVault: crownHeightM ${out.crownHeightM.toFixed(2)}, horizontalThrustKn ${out.horizontalThrustKn.toFixed(1)}, ` +
              `embodiedCarbonKg ${out.embodiedCarbonKg.toFixed(0)} — shell, thrust heatmap and ribs added to the scene.`,
          );
          return true;
        }
        if (isTimberGridshell) {
          const out = sk.generateTimberGridshell({
            spanX: optNum(["SpanX", "Span"], 32),
            spanY: optNum(["SpanY"], 22),
            rise: optNum(["Rise"], 6.5),
            gridU: Math.trunc(optNum(["GridU"], 10)),
            gridV: Math.trunc(optNum(["GridV"], 8)),
            sectionM: optNum(["SectionM", "Section"], 0.24),
          });
          finishCreatedMesh(out.mesh, "Timber Gridshell");
          finishCreatedMesh(out.heatmapMesh, "Timber Gridshell Utilization Heatmap");
          for (const curve of out.lamellaCurves) finishCreatedCurve(curve, curve.name || "Timber Lamella");
          log(
            "result",
            `TimberGridshell: maxDeflectionMm ${out.maxDeflectionMm.toFixed(2)}, timberVolumeM3 ${out.timberVolumeM3.toFixed(2)}, ` +
              `embodiedCarbonKg ${out.embodiedCarbonKg.toFixed(0)} — gridshell, utilization heatmap and lamellas added to the scene.`,
          );
          return true;
        }
        if (isTopoOptCantilever) {
          const out = sk.generateTopoOptCantilever({
            length: optNum(["Length"], 18),
            height: optNum(["Height"], 6),
            thickness: optNum(["Thickness"], 1.2),
            nx: Math.trunc(optNum(["Nx", "NX"], 18)),
            ny: Math.trunc(optNum(["Ny", "NY"], 6)),
            volumeFraction: optNum(["VolumeFraction", "Volume"], 0.45),
          });
          finishCreatedMesh(out.mesh, "Topo-Opt Cantilever");
          finishCreatedMesh(out.heatmapMesh, "Topo-Opt Density Heatmap");
          log(
            "result",
            `TopoOptCantilever: complianceRatio ${out.complianceRatio.toFixed(3)}, achievedVolumeFraction ${out.achievedVolumeFraction.toFixed(3)}, ` +
              `massReductionPct ${out.massReductionPct.toFixed(1)}% — cantilever and density heatmap added to the scene.`,
          );
          return true;
        }
        const lca = sk.computeEmbodiedCarbonLca({
          gfaM2: optNum(["GfaM2", "GFA"], 4800),
          floors: Math.trunc(optNum(["Floors"], 6)),
          spanM: optNum(["SpanM", "Span"], 9),
          systemCode: Math.trunc(optNum(["SystemCode", "System"], 0)),
        });
        log(
          "result",
          `EmbodiedCarbon: carbonIntensityKgM2 ${lca.carbonIntensityKgM2.toFixed(1)}, totalCo2eTonnes ${lca.totalCo2eTonnes.toFixed(1)}, ` +
            `timberVsRcSavingsPct ${lca.timberVsRcSavingsPct.toFixed(1)}%, riba2030Compliant ${lca.riba2030Compliant ? "yes" : "no"}.`,
        );
        return true;
      }
      if (isAdaptiveShading || isRoboticToolpath || isKineticOrigamiFacade || isRoboticTimberPavilion) {
        await registerOfficials();
        if (!registry.isEnabled("adaptive-facade-robotics")) {
          log("error", "Adaptive Facade & Robotics plug-in is disabled — enable it in the Plug-in Manager (PlugInManager).");
          return true;
        }
        const afr = await import("./plugins/adaptiveFacadeRoboticsPlugin");
        if (isAdaptiveShading) {
          const r = afr.computeAdaptiveShadingSolar({
            facadeW: optNum(["Width"], 24),
            facadeH: optNum(["Height"], 18),
            cols: Math.trunc(optNum(["Cols"], 16)),
            rows: Math.trunc(optNum(["Rows"], 12)),
            sunAltDeg: optNum(["SunAlt"], 42),
            sunAzDeg: optNum(["SunAz"], 180),
            targetLux: optNum(["TargetLux"], 450),
          });
          finishCreatedMesh(r.heatmapMesh, "Adaptive Shading Lux Heatmap");
          log(
            "result",
            `AdaptiveShading: unshadedShgcKw ${r.unshadedShgcKw.toFixed(2)}, shadedShgcKw ${r.shadedShgcKw.toFixed(2)}, ` +
              `coolingSavingsPct ${r.coolingSavingsPct.toFixed(1)}%, daylightAutonomyPct ${r.daylightAutonomyPct.toFixed(1)}% ` +
              `(target ${optNum(["TargetLux"], 450)} lux) — lux heatmap added to the scene.`,
          );
          return true;
        }
        if (isRoboticToolpath) {
          const r = afr.computeRoboticTimberToolpath({
            spanM: optNum(["Span"], 8),
            bayCount: Math.trunc(optNum(["Bays"], 10)),
            beamDepth: optNum(["Depth"], 2.4),
            kerfMm: optNum(["KerfMm", "Kerf"], 3),
            feedRateMmS: optNum(["FeedRate"], 1200),
          });
          for (const curve of r.toolpaths) finishCreatedCurve(curve, curve.name || "Robot Toolpath");
          log(
            "result",
            `RoboticToolpath: totalCutLengthM ${r.totalCutLengthM.toFixed(2)}, jointCount ${r.jointCount}, ` +
              `cycleTimeMin ${r.cycleTimeMin.toFixed(1)}, wasteRatioPct ${r.wasteRatioPct.toFixed(1)} — toolpath curves added to the scene.`,
          );
          return true;
        }
        if (isKineticOrigamiFacade) {
          const r = afr.generateKineticOrigamiFacade({
            facadeW: optNum(["Width"], 24),
            facadeH: optNum(["Height"], 18),
            cols: Math.trunc(optNum(["Cols"], 14)),
            rows: Math.trunc(optNum(["Rows"], 10)),
            sunAltDeg: optNum(["SunAlt"], 42),
            sunAzDeg: optNum(["SunAz"], 180),
          });
          finishCreatedMesh(r.mesh, "Kinetic Origami Facade");
          finishCreatedMesh(r.heatmapMesh, "Kinetic Facade Shading Heatmap");
          for (const ray of r.sunRays) finishCreatedCurve(ray, ray.name || "Sun Ray");
          log(
            "result",
            `KineticOrigamiFacade: panelCount ${r.panelCount}, coolingSavingsPct ${r.coolingSavingsPct.toFixed(1)}%, ` +
              `meanApertureRatio ${r.meanApertureRatio.toFixed(3)} — facade, shading heatmap and sun rays added to the scene.`,
          );
          return true;
        }
        const r = afr.generateRoboticTimberPavilion({
          spanX: optNum(["SpanX"], 16),
          spanY: optNum(["SpanY"], 16),
          rise: optNum(["Rise"], 5.5),
          rings: Math.trunc(optNum(["Rings"], 6)),
          sectors: Math.trunc(optNum(["Sectors"], 16)),
        });
        finishCreatedMesh(r.mesh, "Robotic Timber Pavilion");
        finishCreatedMesh(r.heatmapMesh, "Timber Pavilion Utilization Heatmap");
        for (const curve of r.toolpaths) finishCreatedCurve(curve, curve.name || "Timber Toolpath");
        log(
          "result",
          `RoboticTimberPavilion: cassetteCount ${r.cassetteCount}, totalCutLengthM ${r.totalCutLengthM.toFixed(2)}, ` +
            `timberVolumeM3 ${r.timberVolumeM3.toFixed(2)} — pavilion, utilization heatmap and toolpaths added to the scene.`,
        );
        return true;
      }
      if (isSocialForceCrowd || isFruinLosAudit || isTransitConcourse || isStadiumVomitory) {
        await registerOfficials();
        if (!registry.isEnabled("crowd-pedsim")) {
          log("error", "Crowd & Pedestrian Simulation plug-in is disabled — enable it in the Plug-in Manager (PlugInManager).");
          return true;
        }
        const cps = await import("./plugins/crowdPedsimPlugin");
        if (isSocialForceCrowd) {
          const r = cps.computeSocialForceCrowd({
            hallW: optNum(["HallW", "Width"], 42),
            hallD: optNum(["HallD", "Depth"], 30),
            agentCount: Math.trunc(optNum(["Agents", "AgentCount"], 600)),
            exitWidth: optNum(["ExitWidth"], 3.2),
            steps: Math.trunc(optNum(["Steps"], 480)),
          });
          finishCreatedMesh(r.heatmapMesh, "Social Force Crowd Density Heatmap");
          for (const curve of r.trajectories) finishCreatedCurve(curve, curve.name || "Agent Trajectory");
          log(
            "result",
            `SocialForceCrowd: peakDensityPM2 ${r.peakDensityPM2.toFixed(2)}, meanSpeedMps ${r.meanSpeedMps.toFixed(2)}, ` +
              `evacuationTimeS ${r.evacuationTimeS.toFixed(1)}, Fruin LOS ${r.fruinLosGrade} ` +
              `— density heatmap and agent trajectories added to the scene.`,
          );
          return true;
        }
        if (isFruinLosAudit) {
          const r = cps.computeFruinLosAudit({
            occupants: Math.trunc(optNum(["Occupants"], 2400)),
            corridorWidthM: optNum(["CorridorWidth", "CorridorWidthM"], 4.2),
            exitCount: Math.trunc(optNum(["ExitCount", "Exits"], 6)),
            exitWidthM: optNum(["ExitWidth", "ExitWidthM"], 1.8),
            concourseAreaM2: optNum(["ConcourseArea", "ConcourseAreaM2"], 3600),
          });
          log(
            "result",
            `FruinLosAudit: densityPM2 ${r.densityPM2.toFixed(2)}, specificFlowPMMin ${r.specificFlowPMMin.toFixed(1)}, ` +
              `clearanceTimeMin ${r.clearanceTimeMin.toFixed(1)}, Fruin LOS ${r.fruinLosCode}, NFPA 130 compliant ${r.nfpa130Compliant}.`,
          );
          return true;
        }
        if (isTransitConcourse) {
          const r = cps.generateTransitConcourseHub({
            length: optNum(["Length"], 120),
            width: optNum(["Width"], 48),
            height: optNum(["Height"], 9),
            gateCount: Math.trunc(optNum(["Gates", "GateCount"], 12)),
            agentCount: Math.trunc(optNum(["Agents", "AgentCount"], 900)),
          });
          finishCreatedMesh(r.mesh, "Transit Concourse Hub");
          finishCreatedMesh(r.heatmapMesh, "Transit Concourse Density Heatmap");
          for (const curve of r.trajectories) finishCreatedCurve(curve, curve.name || "Passenger Trajectory");
          log(
            "result",
            `TransitConcourse: peakDensityPM2 ${r.peakDensityPM2.toFixed(2)}, evacuationTimeS ${r.evacuationTimeS.toFixed(1)}, ` +
              `Fruin LOS ${r.fruinLosGrade} — concourse, heatmap and trajectories added to the scene.`,
          );
          return true;
        }
        const r = cps.generateStadiumVomitoryBowl({
          outerRadius: optNum(["OuterRadius"], 90),
          innerRadius: optNum(["InnerRadius"], 42),
          tiers: Math.trunc(optNum(["Tiers"], 3)),
          vomitories: Math.trunc(optNum(["Vomitories"], 16)),
          occupants: Math.trunc(optNum(["Occupants"], 6000)),
        });
        finishCreatedMesh(r.mesh, "Stadium Vomitory Bowl");
        finishCreatedMesh(r.heatmapMesh, "Stadium Egress Heatmap");
        for (const curve of r.flowPaths) finishCreatedCurve(curve, curve.name || "Egress Flow Path");
        log(
          "result",
          `StadiumVomitory: seatCount ${r.seatCount}, peakDensityPM2 ${r.peakDensityPM2.toFixed(2)}, ` +
            `clearanceTimeMin ${r.clearanceTimeMin.toFixed(1)} — bowl, egress heatmap and flow paths added to the scene.`,
        );
        return true;
      }
      if (isSabineRt60 || isAuditoriumRaytrace || isConcertHall || isAcousticCanopy) {
        await registerOfficials();
        if (!registry.isEnabled("acoustics-odeon")) {
          log("error", "Concert Hall Acoustics plug-in is disabled — enable it in the Plug-in Manager (PlugInManager).");
          return true;
        }
        const ao = await import("./plugins/acousticsOdeonPlugin");
        if (isSabineRt60) {
          const out = ao.computeSabineEyringRt60({
            volumeM3: optNum(["Volume"], 18000),
            surfaceAreaM2: optNum(["SurfaceArea", "Area"], 3200),
            meanAbsorption: optNum(["Absorption"], 0.18),
            audienceCount: Math.trunc(optNum(["Audience"], 1200)),
            hallTypeCode: Math.trunc(optNum(["HallType"], 0)),
          });
          log(
            "result",
            `SabineRT60: rt60SabineS ${out.rt60SabineS.toFixed(2)}, rt60EyringS ${out.rt60EyringS.toFixed(2)}, ` +
              `optimalDeviationS ${out.optimalDeviationS.toFixed(2)}, iso3382Compliant ${out.iso3382Compliant} ` +
              `(bands ${out.bandRt60S.map((rt) => rt.toFixed(2)).join(", ")} s).`,
          );
          return true;
        }
        if (isAuditoriumRaytrace) {
          const out = ao.computeAuditoriumRaytrace({
            length: optNum(["Length"], 32),
            width: optNum(["Width"], 20),
            height: optNum(["Height"], 12),
            cols: Math.trunc(optNum(["Cols"], 16)),
            rows: Math.trunc(optNum(["Rows"], 12)),
            canopyTiltDeg: optNum(["CanopyTilt"], 18),
          });
          finishCreatedMesh(out.heatmapMesh, "Auditorium Raytrace Heatmap");
          for (const curve of out.rayCurves) finishCreatedCurve(curve, curve.name || "Acoustic Ray");
          log(
            "result",
            `AuditoriumRaytrace: meanC80Db ${out.meanC80Db.toFixed(1)}, meanSti ${out.meanSti.toFixed(3)}, ` +
              `earlyEnergyRatio ${out.earlyEnergyRatio.toFixed(3)} — raytrace heatmap and rays added to the scene.`,
          );
          return true;
        }
        if (isConcertHall) {
          const out = ao.generateConcertHallShell({
            length: optNum(["Length"], 32),
            width: optNum(["Width"], 20),
            height: optNum(["Height"], 12),
            rakeDeg: optNum(["RakeDeg", "Rake"], 12),
            canopyPanels: Math.trunc(optNum(["CanopyPanels"], 9)),
            canopyTiltDeg: optNum(["CanopyTilt"], 18),
          });
          finishCreatedMesh(out.mesh, "Concert Hall Shell");
          finishCreatedMesh(out.heatmapMesh, "Concert Hall Acoustics Heatmap");
          for (const curve of out.rayCurves) finishCreatedCurve(curve, curve.name || "Acoustic Ray");
          log(
            "result",
            `ConcertHall: seatCount ${out.seatCount}, rt60EyringS ${out.rt60EyringS.toFixed(2)}, ` +
              `meanC80Db ${out.meanC80Db.toFixed(1)}, meanSti ${out.meanSti.toFixed(3)} — shell, heatmap and rays added to the scene.`,
          );
          return true;
        }
        const out = ao.generateAcousticCanopyArray({
          spanX: optNum(["SpanX", "Span"], 18),
          spanY: optNum(["SpanY"], 14),
          mountHeight: optNum(["MountHeight"], 9),
          panelRows: Math.trunc(optNum(["PanelRows"], 4)),
          panelCols: Math.trunc(optNum(["PanelCols"], 6)),
          targetFocusY: optNum(["FocusY"], 2),
        });
        finishCreatedMesh(out.mesh, "Acoustic Canopy Array");
        finishCreatedMesh(out.heatmapMesh, "Acoustic Canopy Gain Heatmap");
        for (const curve of out.rayCurves) finishCreatedCurve(curve, curve.name || "Reflected Ray");
        log(
          "result",
          `AcousticCanopy: coverageUniformity ${out.coverageUniformity.toFixed(3)}, meanGainDb ${out.meanGainDb.toFixed(1)} ` +
            `— canopy, gain heatmap and rays added to the scene.`,
        );
        return true;
      }
      if (isWalkshedIsochrone || isLandUseEntropy || isTodMasterplan || isTransitCorridor) {
        await registerOfficials();
        if (!registry.isEnabled("urban-15min-city")) {
          log("error", "15-Minute City & TOD Morphology plug-in is disabled — enable it in the Plug-in Manager (PlugInManager).");
          return true;
        }
        const u15 = await import("./plugins/urban15MinCityPlugin");
        if (isWalkshedIsochrone) {
          const r = u15.computeIsochroneWalkshed({
            width: optNum(["Width"], 600),
            depth: optNum(["Depth"], 480),
            cols: Math.trunc(optNum(["Cols"], 16)),
            rows: Math.trunc(optNum(["Rows"], 12)),
            walkSpeedMps: optNum(["WalkSpeed"], 1.35),
            transitStops: Math.trunc(optNum(["TransitStops"], 2)),
          });
          finishCreatedMesh(r.heatmapMesh, "15-Min Walkshed Heatmap");
          for (const curve of r.contourCurves) finishCreatedCurve(curve, curve.name || "Walkshed Isochrone");
          log(
            "result",
            `WalkshedIsochrone: meanWalkMin ${r.meanWalkMin.toFixed(1)}, pctWithin5Min ${r.pctWithin5Min.toFixed(1)}%, ` +
              `pctWithin10Min ${r.pctWithin10Min.toFixed(1)}%, pctWithin15Min ${r.pctWithin15Min.toFixed(1)}% ` +
              `(walkTimeMin cells ${r.walkTimeMin.length}) — Viridis walkshed heatmap and 5/10/15-min contours added to the scene.`,
          );
          return true;
        }
        if (isLandUseEntropy) {
          const r = u15.computeLandUseEntropy({
            residentialGfa: optNum(["Residential"], 45000),
            commercialGfa: optNum(["Commercial"], 18000),
            officeGfa: optNum(["Office"], 24000),
            civicGfa: optNum(["Civic"], 9000),
            parkAreaM2: optNum(["Park"], 16000),
            siteAreaM2: optNum(["SiteArea"], 120000),
          });
          log(
            "result",
            `LandUseEntropy: shannonEntropy ${r.shannonEntropy.toFixed(3)}, jobsHousingRatio ${r.jobsHousingRatio.toFixed(2)}, ` +
              `netFar ${r.netFar.toFixed(2)}, greenPerCapitaM2 ${r.greenPerCapitaM2.toFixed(1)}, city15Score ${r.city15Score.toFixed(1)}/100.`,
          );
          return true;
        }
        if (isTodMasterplan) {
          const r = u15.generateTodDistrictMasterplan({
            siteW: optNum(["SiteW"], 360),
            siteD: optNum(["SiteD"], 280),
            targetFar: optNum(["TargetFar", "Far"], 3.2),
            gridCols: Math.trunc(optNum(["GridCols"], 6)),
            gridRows: Math.trunc(optNum(["GridRows"], 4)),
            parkRatio: optNum(["ParkRatio"], 0.22),
          });
          finishCreatedMesh(r.mesh, "TOD District Masterplan");
          finishCreatedMesh(r.heatmapMesh, "TOD Walkshed Heatmap");
          for (const curve of r.greenwayCurves) finishCreatedCurve(curve, curve.name || "Greenway");
          log(
            "result",
            `TodMasterplan: achievedFar ${r.achievedFar.toFixed(2)}, city15Score ${r.city15Score.toFixed(1)}/100, ` +
              `pctWithin10Min ${r.pctWithin10Min.toFixed(1)}%, totalGfaM2 ${r.totalGfaM2.toFixed(0)} ` +
              `— masterplan, walkshed heatmap and greenways added to the scene.`,
          );
          return true;
        }
        const r = u15.generateTransitCorridorBlocks({
          corridorLength: optNum(["Length"], 320),
          corridorWidth: optNum(["Width"], 140),
          stationSpacing: optNum(["StationSpacing"], 160),
          maxFloors: Math.trunc(optNum(["MaxFloors"], 18)),
          streetWidth: optNum(["StreetWidth"], 24),
        });
        finishCreatedMesh(r.mesh, "Transit Corridor Blocks");
        finishCreatedMesh(r.heatmapMesh, "Station Catchment Heatmap");
        for (const curve of r.corridorCurves) finishCreatedCurve(curve, curve.name || "Transit Corridor");
        log(
          "result",
          `TransitCorridor: stationCount ${r.stationCount}, meanWalkMin ${r.meanWalkMin.toFixed(1)}, totalGfaM2 ${r.totalGfaM2.toFixed(0)} ` +
            `— corridor, Turbo catchment heatmap and station curves added to the scene.`,
        );
        return true;
      }
      if (isSolarRadiation || isWindCanyon || isSolarCourtyard) {
        await registerOfficials();
        const { runMicroclimateCommand } = await import("./plugins/microclimateCommands");
        const result = runMicroclimateCommand(cmd, registry.isEnabled("urban-microclimate"), optNum, allMeshesNow());
        if (!result) return false;
        if (result.disabled) {
          log("error", `${result.message} Enable the urban-microclimate plug-in in the Plug-in Manager (PlugInManager).`);
          return true;
        }
        const label = isSolarRadiation ? "SolarRadiation" : isWindCanyon ? "WindCanyon" : "SolarCourtyard";
        const preparedMeshes = result.meshes.map((mesh) => {
          mesh.id = uid("mesh");
          mesh.layer = activeLayerRef.current;
          mesh.name = uniqueMeshName(mesh.name || label);
          return mesh;
        });
        const preparedCurves = result.curves.map((curve) => {
          const stored = clone(curve);
          stored.id = uid("crv");
          stored.name = uniqueCurveName(stored.name || label);
          stored.layer = activeLayerRef.current;
          stored.color = stored.color || [61, 211, 245];
          return stored;
        });
        const synced = attachAndSyncNewBlockObjects(preparedMeshes, preparedCurves);
        const archPropsMap = { ...archPropsMapRef.current };
        for (const mesh of [...preparedMeshes, ...synced.extraMeshes]) {
          archPropsMap[mesh.id] = defaultArchProps(mesh);
        }
        commit({
          sceneMeshes: [...sceneMeshesRef.current, ...preparedMeshes, ...synced.extraMeshes],
          sceneCurves: [...sceneCurvesRef.current, ...preparedCurves, ...synced.extraCurves],
          selectedMeshIds: preparedMeshes.map((mesh) => mesh.id),
          selectedCurveIds: preparedCurves.map((curve) => curve.id as string),
          archPropsMap,
        });
        if (preparedMeshes.length > 0) lastCreatedIdsRef.current = preparedMeshes.map((mesh) => mesh.id);
        const lastCurve = preparedCurves[preparedCurves.length - 1];
        if (lastCurve) lastCurveRef.current = lastCurve;
        log("result", result.message);
        return true;
      }
      if (!isFloorplan && !isVga) return false;
      await registerOfficials();
      if (!registry.isEnabled("ucl-space-syntax")) {
        log("error", "UCL Space Syntax plug-in is disabled — enable it in the Plug-in Manager (PlugInManager).");
        return true;
      }
      const ucl = await import("./plugins/uclSpaceSyntaxPlugin");
      const width = optNum(["Width"], 120);
      const depth = optNum(["Depth"], 80);
      const floorplanOptions = {
        width,
        depth,
        anchorCount: Math.trunc(optNum(["Anchors", "AnchorCount"], 4)),
        atriumRatio: optNum(["AtriumRatio", "Atrium"], 0.18),
        shopCount: Math.trunc(optNum(["Shops", "ShopCount"], 24)),
      };
      if (isVga) {
        const plan = ucl.generateCommercialFloorplan(floorplanOptions);
        finishCreatedMesh(ucl.commercialFloorplanHeatmapMesh(plan), "SpaceSyntax VGA Heatmap");
        log(
          "result",
          `SpaceSyntaxVGA: mean integration ${plan.vgaMeanIntegration.toFixed(2)}, intelligibility R^2 ${plan.vgaIntelligibilityR2.toFixed(3)} ` +
            `over ${plan.vgaReport.freeCellCount} free cells — integration heatmap added to the scene.`,
        );
        return true;
      }
      const result = ucl.generateCommercialFloorplan(floorplanOptions);
      finishCreatedMesh(result.mesh, "Commercial Floorplan");
      log(
        "result",
        `CommercialFloorplan: ${result.shopCount} shops (${result.actualAnchorCount} anchors), atrium ratio ${result.actualAtriumRatio.toFixed(2)}, ` +
          `VGA mean integration ${result.vgaMeanIntegration.toFixed(2)}.`,
      );
      return true;
    },
    [allMeshesNow, finishCreatedCurve, finishCreatedMesh, log],
  );

  /* Q-24B: keep the status-bar Plugins chip count in sync with the shared
     registry (the sdk and officialPlugins chunks stay lazy/dynamic). */
  useEffect(() => {
    let cancelled = false;
    let unsubscribe: (() => void) | undefined;
    void Promise.all([import("./plugins/sdk"), import("./plugins/officialPlugins")])
      .then(([sdk, officialPlugins]) => {
        if (cancelled) return;
        const syncEnabledPluginCount = () => {
          if (cancelled) return;
          const enabledIds = sdk.pluginRegistry.enabledIds();
          const enabledSet = new Set(enabledIds);
          let disabledIds = new Set<string>();
          try {
            const raw = readBrandPreference(localStorage, sdk.PLUGIN_DISABLED_STORAGE_KEY);
            const parsed: unknown = raw ? JSON.parse(raw) : [];
            if (Array.isArray(parsed)) {
              disabledIds = new Set(parsed.filter((id): id is string => typeof id === "string"));
            }
          } catch {
            disabledIds = new Set<string>();
          }
          const unregisteredEnabledCount = officialPlugins.OFFICIAL_PLUGIN_IDS.filter(
            (id) => !enabledSet.has(id) && !sdk.pluginRegistry.has(id) && !disabledIds.has(id),
          ).length;
          setEnabledPluginCount(enabledIds.length + unregisteredEnabledCount);
        };
        syncEnabledPluginCount();
        if (cancelled) return;
        unsubscribe = sdk.pluginRegistry.subscribe(syncEnabledPluginCount);
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
      unsubscribe?.();
    };
  }, []);
  const applySubObjectTransform = useCallback(
    (sub: SubObjectSelection, transform: (m: TriMeshData) => TriMeshData, label: string): boolean => {
      if (exactRegistry.current) { log("error",label+": use ExactResize on the picked face."); return false; }
      const source = allMeshesNow().find((m) => m.id === sub.meshId);
      if (!source) {
        log("error", `${label}: sub-object mesh “${sub.meshId}” no longer exists.`);
        return false;
      }
      const transformed = transform(clone(source));
      const baked = bakeTransformed([source], () => transformed, "replace");
      const nextArch = { ...archPropsMapRef.current };
      const newId = baked.newIds[0];
      if (newId && newId !== source.id && nextArch[source.id]) nextArch[newId] = nextArch[source.id];
      commit({
        sceneMeshes: baked.sceneMeshes,
        hiddenMeshIds: baked.hiddenMeshIds,
        selectedMeshIds: newId ? [newId] : [source.id],
        archPropsMap: nextArch,
      });
      subObjectRef.current = null;
      setSubObjectSelection(null);
      lastCreatedIdsRef.current = newId ? [newId] : [];
      log("result", `${label} on ${source.name} face — done (Ctrl+Z to undo).`);
      return true;
    },
    [allMeshesNow, bakeTransformed, commit, log],
  );

  const {panel:exactPanel,drawing:exactDrawing, origins:previewOrigins, preview:exactPreviewScene, active:exactPreviewActive,
    wallCut:prepareCut, beginNormal:beginExactNormal, dispatch:dispatchExact, cancel:exactPreviewCancel, isSubmitting:exactEditSubmitting}=useExactPreview(lang==="zh-CN");
  const nativeBoxBirth=useRef<BoxBirth|null>(null);
  const nativeBoxOpenIntent=useRef(0);
  const nativeBoxExactPreview=useRef(false);
  nativeBoxExactPreview.current=exactPreviewActive;
  useLayoutEffect(()=>{
    if(!__NATIVE_3DM_BOX_DEV__)return;
    // Discard the mint when geometry authority changes, including Undo then
    // Redo restoring the old registry. Mere whole-object selection is fine.
    return documentStore.subscribe(()=>{
      const birth=nativeBoxBirth.current;
      if(birth && (documentStore.session!==birth.session ||
          documentStore.getSnapshot().exactRegistry!==birth.registry))nativeBoxBirth.current=null;
    });
  },[documentStore]);
  const pickedFace = useRef<ReturnType<typeof captureFacePick>>();
  const readExact = useCallback(()=>({
    topSingle:cameraPresetRef.current==="top" && viewportLayoutRef.current==="single" && !aidsRef.current.planar,
    cplane:cplaneRef.current,
    session:documentStore.session, revision:documentStore.revision,
    registry:exactRegistry.current, meshes:sceneMeshesRef.current, curves:sceneCurvesRef.current,
    archPropsMap:archPropsMapRef.current,
    layers:layersRef.current, activeLayer:activeLayerRef.current,
    selection:selectedMeshIdsRef.current, curveSelection:selectedCurveIdsRef.current,
    face:subObjectRef.current, pick:pickedFace.current, mode:rhinoOptionsRef.current.modelingAids.pushPullMode,
    locked:lockedMeshIdsRef.current, hidden:hiddenMeshIdsRef.current, deleted:deletedMeshIdsRef.current,
    lockedCurves:lockedCurveIdsRef.current, hiddenCurves:hiddenCurveIdsRef.current,
    busy:!!(groupEditCtxRef.current || interactiveSessionRef.current || blocksRef.current.length ||
      blockInstancesRef.current.length || groupsRef.current.length || subdCagesRef.current.size ||
      historyLinksRef.current.size || resultRef.current?.meshes.length),
    mixed:!!(nativeSubDSelectionRef.current.length || selectedLightIdRef.current || selectedAnnotationIdRef.current ||
      selectedClippingSectionIdRef.current || chainRef.current || subDPostSelectRef.current || blueprintFocusRef.current),
    extras:!!(resultRef.current?.curves.length || referenceImagesRef.current.length ||
      annotationsRef.current.length || sceneLightsRef.current.length),
  }),[documentStore]);
  const readWall = useCallback((): WallScope => {
    const shared = readExact();
    const preview = resultRef.current;
    return {
      ...shared,
      marker: documentStore.marker,
      // The ordinary wall lease rejects tools and target ownership, not
      // unrelated document groups or block definitions.
      busy: !!(groupEditCtxRef.current || interactiveSessionRef.current),
      previewMeshes: preview?.meshes ?? EMPTY_WALL_OBSTACLES,
      isStandalone: id => !subdCagesRef.current.has(id) &&
        !blockInstancesRef.current.some(instance => instance.id === id || instance.objectIds.includes(id)) &&
        !preview?.curves.some(curve => curve.id === id) &&
        standaloneTargets([id], [id], [id], blockObjectMapRef.current, historyLinksRef.current,
          preview?.meshes ?? EMPTY_WALL_OBSTACLES, groupsRef.current),
    };
  }, [documentStore, readExact]);
  const readFaceDocument = useCallback((id: string) => ({
    session: documentStore.session, revision: documentStore.revision, face: subObjectRef.current,
    selectedMeshIds: selectedMeshIdsRef.current, selectedCurveIds: selectedCurveIdsRef.current,
    meshes: sceneMeshesRef.current, layers: layersRef.current,
    locked: lockedMeshIdsRef.current, hidden: hiddenMeshIdsRef.current, deleted: deletedMeshIdsRef.current,
    linked: !!groupEditCtxRef.current || subdCagesRef.current.has(id) || blockObjectMapRef.current.has(id) ||
      documentStore.getSnapshot().sketchRectangleOwners.some(owner=>owner.meshId===id) ||
      historyLinksRef.current.has(id) || [...historyLinksRef.current.values()].includes(id) ||
      !!resultRef.current?.meshes.some(m => m.id === id),
  }), []);

  const startFaceEdit = useCallback((sub: SubObjectSelection, extrude: boolean, hit?: TriMeshData, normalArrow=false) => {
    try {
      const registry = exactRegistry.current;
      // Only the typed Rhino path is opted in here. Gumball and SU keep
      // their respective existing owner/gesture protocols.
      const ordinaryMixed = !hit && viewportInteractionProfile() === "rhino" &&
        registry?.scope === "mixed" && rhinoFaceEditOwner(sub, registry) === "ordinary";
      if (registry && !ordinaryMixed) {
        if(!hit || !normalArrow) throw Error("Use ExactResize distance (m).");
        return beginExactNormal({read:readExact,log,commit},sub,hit,extrude);
      }
      const edit = pickedFace.current?.(sub, extrude, hit);
      if (!edit)
        throw new Error("Select one visible, unlocked independent mesh face again.");
      return edit;
    } catch (error) {
      log("error", "PushPull: " + (error instanceof Error ? error.message : String(error)));
    }
  }, [log,commit,readExact,beginExactNormal]);

  const faceCopyTicket=useRef<object | null>(null);
  const beginSubObjectFaceCopy=useCallback((face:SubObjectSelection, hit:TriMeshData) => {
    const pick=pickedFace.current;
    const id=face.meshId;
    const read=()=>readFaceDocument(id);
    const reject=(detail?:string)=>{
      log("error",detail ? "Copy face: "+detail
        : "Copy face: select one editable standalone planar mesh face.");
      return null;
    };
    const eligible=()=>!exactRegistry.current && !interactiveSessionRef.current && !clippingPlaneRef.current.enabled &&
      !selectedLightIdRef.current && !selectedAnnotationIdRef.current && !selectedClippingSectionIdRef.current &&
      pickedFace.current===pick && !!pick?.current() &&
      standaloneTargets([id],[id],[id],blockObjectMapRef.current,historyLinksRef.current,
        resultRef.current?.meshes ?? [],groupsRef.current) &&
      editableFaceSource(id,read())===hit;
    if (!eligible()) return reject();
    const normalLength=Math.hypot(...face.normal);
    if (!(normalLength>0 && Number.isFinite(normalLength))) return reject();
    const normal:Pt=[face.normal[0]/normalLength,face.normal[1]/normalLength,face.normal[2]/normalLength];
    try {
      const copy=beginFaceCopy(face,read);
      if (!copy || copy.source!==hit) return reject();
      const ticket=faceCopyTicket.current={};
      const {session,revision,marker}=documentStore;
      const authorized=()=>faceCopyTicket.current===ticket && documentStore.session===session &&
        documentStore.revision===revision && documentStore.marker===marker && eligible();
      const isCurrent=()=>authorized() && copy.current();
      const cancel=()=>{
        copy.cancel();
        if (faceCopyTicket.current===ticket) faceCopyTicket.current=null;
      };
      return {
        isCurrent,cancel,
        commit(distance:number) {
          if (!isCurrent() || !Number.isFinite(distance) || Math.abs(distance)<=1e-9) {cancel();return;}
          try {
            const offset:Pt=[normal[0]*distance,normal[1]*distance,normal[2]*distance];
            const newId=uid("mesh");
            const mesh=copy.finish(offset,newId,uniqueMeshName(hit.name+" Face Copy"));
            if (!mesh || !authorized()) return;
            if (allMeshesNow().some(other=>other.id===newId)) throw Error("Could not allocate a new object ID.");
            // Do not reuse finishCreatedMesh here: copying a face preserves its source layer.
            subObjectRef.current=null;
            pickedFace.current=undefined;
            setSubObjectSelection(null);
            commit({
              sceneMeshes:[...sceneMeshesRef.current,mesh],selectedMeshIds:[mesh.id],selectedCurveIds:[],
              archPropsMap:{...archPropsMapRef.current,[mesh.id]:defaultArchProps(mesh)},
            });
            lastCreatedIdsRef.current=[mesh.id];
            log("result","Copy face: added one open surface; the source is unchanged.");
          } catch (error) {
            reject(error instanceof Error ? error.message : String(error));
          } finally {cancel();}
        },
      };
    } catch (error) {
      return reject(error instanceof Error ? error.message : String(error));
    }
  },[allMeshesNow,commit,documentStore,log,readFaceDocument,uniqueMeshName]);

  const commitFaceEdit = useCallback((edit: PushPullEdit, distance: number, extrude: boolean) => {
    const id = edit.source.id;
    try {
      const mesh = edit.confirm(distance, editableFaceSource(id, readFaceDocument(id)), subObjectRef.current, extrude);
      commit({ sceneMeshes: sceneMeshesRef.current.map(m => m === edit.source ? mesh : m), selectedMeshIds: [id] });
      lastCreatedIdsRef.current = [id];
      const length = formatMeasurement(distance, 1, rhinoOptionsRef.current.units);
      log("result", `PushPull ${length} (${extrude ? "Extrude" : "Extend"}) on ${mesh.name} face — done (Ctrl+Z to undo).`);
    } catch (error) {
      log("error", "PushPull: " + (error instanceof Error ? error.message : String(error)));
    }
  }, [readFaceDocument, commit, log]);

  const handleSubObjectPushPull = useCallback(
    (sub: SubObjectSelection, distance: number, extrude: boolean) => {
      const edit = startFaceEdit(sub, extrude);
      if (edit && !("release" in edit)) commitFaceEdit(edit, distance, extrude);
    },
    [startFaceEdit, commitFaceEdit],
  );

  const handleSubObjectInset = useCallback(
    (ratio: number) => {
      const sub = subObjectRef.current;
      if (!sub) {
        log("info", "Inset: Ctrl+Shift+Click any face on a solid to select it first.");
        return;
      }
      const r = Math.min(0.9, Math.max(0.01, ratio));
      applySubObjectTransform(sub, (m) => insetFaceLocal(m, sub, r), `Inset ${fmt2(r)}`);
    },
    [applySubObjectTransform, log],
  );

  const handleSubObjectDelete = useCallback(() => {
    const sub = subObjectRef.current;
    if (!sub) {
      log("info", "Delete face: Ctrl+Shift+Click any face on a solid to select it first.");
      return;
    }
    applySubObjectTransform(sub, (m) => deleteSubObjectFaceLocal(m, sub), "Delete face");
  }, [applySubObjectTransform, log]);

  const handleClearSubObject = useCallback(() => {
    subObjectRef.current = null;
    setSubObjectSelection(null);
    syncNativeSubDSelection([]);
  }, [syncNativeSubDSelection]);

  const liveChainCage = useCallback((id:string) => {
    if (lockedMeshIdsRef.current.includes(id) || hiddenMeshIdsRef.current.includes(id) ||
        deletedMeshIdsRef.current.includes(id) || !sceneMeshesRef.current.some(m=>m.id===id)) return;
    return subdCagesRef.current.get(id);
  },[]);
  // A component carries its owner ID. Selecting that owner as well makes
  // whole-object actions (including Delete) target geometry the user did not pick.
  const selectComponents = useCallback((items:SubObjectSelection[], face:SubObjectSelection|null = null)=>{
    blueprintFocusRef.current = false;
    cadAnnotationPick.current = null;
    selectedAnnotationIdRef.current = null; setSelectedAnnotationId(null);
    selectedLightIdRef.current = null; setSelectedLightId(null);
    selectedMeshIdsRef.current=[]; setSelectedMeshIds([]);
    selectedCurveIdsRef.current=[]; setSelectedCurveIds([]);
    subObjectRef.current=face; setSubObjectSelection(face);
    pickedFace.current = face ? captureFacePick(face, () => readFaceDocument(face.meshId)) : undefined;
    syncNativeSubDSelection(items);
  },[syncNativeSubDSelection,readFaceDocument]);
  const selectComponentEdges = useCallback((physical: PhysicalEdgePick[], subd: SubObjectSelection[]) => {
    if (chainRef.current || subDPostSelectRef.current || interactiveSessionRef.current || exactRegistry.current) return;
    const merge = <T,>(previous: readonly T[], incoming: readonly T[], key: (item:T) => string) =>
      [...new Map([...previous, ...incoming].map(item => [key(item), item] as const)).values()];
    const masked = new Set(layersRef.current.filter(layer => layer.layerHidden || layer.layerLocked).map(layer => layer.name));
    const blocked = new Set([...lockedMeshIdsRef.current, ...hiddenMeshIdsRef.current, ...deletedMeshIdsRef.current]);
    const available = new Set(sceneMeshesRef.current.filter(mesh => !blocked.has(mesh.id) && !masked.has(mesh.layer || "Default")));
    const nextPhysical = merge(physicalEdgeRef.current.filter(p => available.has(p.source)),
      physical.filter(p => available.has(p.source)), p => JSON.stringify([p.source.id,p.edge]));
    const nextSubd = merge(nativeSubDSelectionRef.current, subd.filter(p => liveChainCage(p.meshId)),
      p => JSON.stringify([p.meshId,p.controlComponent]));
    if (!nextPhysical.length && !nextSubd.length) return;
    selectComponents(nextSubd);
    physicalEdgeRef.current = nextPhysical;
    setPhysicalEdgeSelection(nextPhysical);
    const count = nextPhysical.length + nextSubd.filter(p => p.kind === "edge").length;
    log("result", lang === "zh-CN" ? `已选择 ${count} 条子对象边。` : `Selected sub-object edges: ${count}.`);
  }, [selectComponents, liveChainCage, lang, log]);
  useEffect(() => {
    if (!physicalEdgeRef.current.length) return;
    const blocked = new Set([...hiddenMeshIds, ...lockedMeshIds, ...deletedMeshIds]);
    const masked = new Set(layers.filter(layer => layer.layerHidden || layer.layerLocked).map(layer => layer.name));
    const live = new Set(sceneMeshes);
    const marks = physicalEdgeRef.current.filter(p =>
      live.has(p.source) && !blocked.has(p.source.id) && !masked.has(p.source.layer || "Default"));
    if (marks.length !== physicalEdgeRef.current.length) {
      physicalEdgeRef.current = marks; setPhysicalEdgeSelection(marks);
    }
  }, [sceneMeshes, hiddenMeshIds, lockedMeshIds, deletedMeshIds, layers]);
  const edgeFilter=useSubDEdgeFilter(liveChainCage,selectComponents,log,lang==="zh-CN");
  const {begin:beginEdgeFilter,cancel:cancelEdgeFilter,advance:advanceEdgeFilter}=edgeFilter;
  const finishChain = useCallback((stage:"accept"|"cancel") => {
    const session = chainRef.current;
    if (!session) return false;
    if ("accept" in session) {
      const intact=nativeSubDSelectionRef.current===session.items;
      chainRef.current=null;
      setSubDPostSelectKind(null);
      syncNativeSubDSelection([]);
      if(stage==="cancel" || !intact) log("info",lang==="zh-CN"?"保护移边已取消。":"Guarded move cancelled.");
      else try { session.accept(); }
      catch(error) { log("error","MoveSubDGuarded: "+(error instanceof Error ? error.message : String(error))); }
      return true;
    }
    const items = session.selection(stage,liveChainCage);
    chainRef.current=null;
    syncNativeSubDSelection(items);
    setSubDPostSelectKind(subDPostSelectRef.current ? session.kind : null);
    const label = session.kind==="face" ? "Face" : "Edge";
    log("info",stage==="cancel" ? label+" selection cancelled." :
      subDPostSelectRef.current ? "Selection accepted. Enter to continue the "+session.kind+" command." :
      "Selected SubD "+session.kind+"s: " + items.filter(p=>p.kind===session.kind).length);
    return true;
  },[lang,liveChainCage,log,syncNativeSubDSelection]);
  const handleSelectSubObject = useCallback(
    (sub: SubObjectSelection | null, subtract = false, ctrl = false) => {
      // A preview triangle is not a selectable document face.
      if (exactPreviewCancel()) {handleClearSubObject(); return;}
      const chain = chainRef.current;
      if (chain && "accept" in chain) {
        if(chain.cage!==liveChainCage(chain.id) || chain.items!==nativeSubDSelectionRef.current) {
          finishChain("cancel"); return;
        }
        try {
          if(subtract && sub?.meshId===chain.id) chain.back(); else chain.pick(sub);
          syncNativeSubDSelection(chain.items);
          log("info",chain.prompt);
        } catch(error) {
          finishChain("cancel");
          log("error","MoveSubDGuarded: "+(error instanceof Error ? error.message : String(error)));
        }
        return;
      }
      if (chain instanceof SubDRegionSession) {
        if (sub?.controlComponent?.kind!=="face") return;
        const error = chain.pick(sub,liveChainCage);
        if (error) { log("info",error); return; }
        syncNativeSubDSelection(chain.selection("preview",liveChainCage));
        return;
      }
      if (chain) {
        if (sub?.controlComponent?.kind!=="edge") return;
        const error = chain.pick(sub.meshId,sub.controlComponent.vertices,subtract || ctrl,liveChainCage);
        if (error) { log("info",error); return; }
        syncNativeSubDSelection(chain.selection("preview",liveChainCage));
        return;
      }
      if (sub?.controlComponent) {
        const k = (v:SubObjectSelection) => JSON.stringify([v.meshId,v.controlComponent]);
        const entries=nativeSubDSelectionRef.current;
        const next = subtract ? entries.filter(v=>k(v)!==k(sub)) : entries.some(v=>k(v)===k(sub)) ? entries : [...entries,sub];
        if (subtract) syncNativeSubDSelection(next);
        else selectComponents(next);
        return;
      }
      if (subDPostSelectRef.current || (subtract && !sub)) return;
      if (!sub) {
        subObjectRef.current = null;
        setSubObjectSelection(null);
        log("info", "Sub-object selection cleared.");
        return;
      }
      selectComponents([], sub);
      setRightDockOpen(true);
      setDockTab("properties");
      const kindLabel = sub.kind === "face" ? "Face" : sub.kind === "edge" ? "Edge" : "Vertex";
      const selectedOwner=exactRegistry.current?.get(sub.meshId);
      const archiveVersion=selectedOwner?.archive.version;
      log(
        "result",
        selectedOwner ? "Sub-object selected: " + kindLabel + " · ExactResize " +
          (archiveVersion===4 || archiveVersion==="canonical" ? "+0.05" : "-1") + " Preview (m)" :
          `Sub-object selected: ${kindLabel} (Area ${fmt2(sub.area)} m²) — drag Gumball normal or run PushPull / Inset.`,
      );
    },
    [log, syncNativeSubDSelection, selectComponents, liveChainCage, finishChain, exactPreviewCancel, handleClearSubObject],
  );

  const handleCapturedImage = useCallback(
    (dataUrl: string) => {
      if (documentStore.getSnapshot().cadLineReferences.length) {
        log("error", retainedExportNotice(rhinoOptionsRef.current.appearance.language === "zh-CN"));
        return;
      }
      try {
        const a = document.createElement("a");
        a.href = dataUrl;
        a.download = "tomo3d-render.png";
        document.body.appendChild(a);
        a.click();
        a.remove();
      } catch {
        /* PNG download is best-effort in the browser preview */
      }
      log("result", "Viewport captured to PNG.");
    },
    [documentStore, log],
  );

  const canUpdateArchProps = useCallback((ids: readonly string[]) => {
    const ctx = groupEditCtxRef.current;
    if (ctx?.kind !== "block") return true;
    const owner = blockInstancesRef.current.find(b=>b.id === ctx.instanceId);
    const selected = new Set(selectedMeshIdsRef.current);
    const unavailable = new Set([...lockedMeshIdsRef.current, ...hiddenMeshIdsRef.current, ...deletedMeshIdsRef.current]);
    const valid = owner && owner.blockName === ctx.blockName && !selectedCurveIdsRef.current.length &&
      ids.length === selected.size && new Set(ids).size === ids.length &&
      ids.every(id=>selected.has(id) && ctx.memberIds.includes(id) && owner.objectIds.includes(id) &&
        blockObjectMapRef.current.get(id) === owner.id && !unavailable.has(id) &&
        sceneMeshesRef.current.some(mesh=>mesh.id === id));
    if (!valid) log("error", lang === "zh-CN"
      ? "属性未修改。请仅选择当前图块中可见、未锁定的成员。"
      : "No changes. Select only visible, unlocked members of the block being edited.");
    return Boolean(valid);
  }, [lang, log]);

  const readSketchUpMaterialScope = useCallback(() => ({
    scene:sceneMeshesRef.current,arch:archPropsMapRef.current,
    layers:layersRef.current.map(({name,layerLocked,layerHidden})=>({name,layerLocked:!!layerLocked,layerHidden:!!layerHidden})),
    blocked:new Set([...lockedMeshIdsRef.current,...hiddenMeshIdsRef.current,...deletedMeshIdsRef.current,
      ...blockInstancesRef.current.flatMap(b=>b.objectIds),...subdCagesRef.current.keys(),
      ...historyLinksRef.current.keys(),...historyLinksRef.current.values()]),
  }),[]);
  const currentSketchUpMaterialIds = useCallback(():readonly string[] => {
    if (viewportInteractionProfile()!=="sketchup" || exactRegistry.current || groupEditCtxRef.current ||
        interactiveSessionRef.current || subObjectRef.current || nativeSubDSelectionRef.current.length ||
        selectedCurveIdsRef.current.length || selectedLightIdRef.current || selectedAnnotationIdRef.current) return NO_SKETCHUP_MATERIAL_IDS;
    return selectedMeshIdsRef.current.length ? selectedMeshIdsRef.current : NO_SKETCHUP_MATERIAL_IDS;
  },[]);
  const stopSketchUpMaterialPick = useCallback(()=>{
    sketchUpMaterialPickLease.current=null;
    setSketchUpMaterialPicking(false);
  },[]);
  const stopSketchUpObjectPaint=useCallback(()=>{
    sketchUpObjectPaintLease.current=null;
    setSketchUpObjectPainting(false);
  },[]);
  const canSketchUpObjectPaint=useCallback(()=>viewportInteractionProfile()==="sketchup" &&
    !exactRegistry.current && !groupEditCtxRef.current && !interactiveSessionRef.current &&
    !activePrompt && !pointsOn && !subObjectRef.current && !nativeSubDSelectionRef.current.length &&
    !clippingPlaneRef.current.enabled && !clippingSectionsRef.current.some(section=>section.enabled) &&
    (displayModeRef.current==="shaded" || displayModeRef.current==="rendered"),[activePrompt,pointsOn]);
  const beginSketchUpObjectPaint=useCallback((brush:TrayObjectBrush)=>{
    stopSketchUpMaterialPick();
    if(!canSketchUpObjectPaint()){
      log("info",lang==="zh-CN"?"请结束当前编辑，并使用未剖切的着色或渲染视图，再给整件对象涂材质。":"Finish the current edit and use an unclipped Shaded or Rendered view to paint one whole object.");
      return;
    }
    sketchUpObjectPaintLease.current={session:documentStore.session,revision:documentStore.revision,
      brush:{...brush,...(brush.appearance?{appearance:{...brush.appearance}}:{})}};
    setSketchUpObjectPainting(true);
    // The tray owns its own keyboard events. Transfer the explicit tool's
    // focus to the real viewport so one Esc cancels even before a mouse pick.
    viewportPaneRef.current?.querySelector<HTMLCanvasElement>("canvas[data-model-viewport=true]")?.focus({preventScroll:true});
  },[canSketchUpObjectPaint,documentStore,lang,log,stopSketchUpMaterialPick]);
  const paintSketchUpObject=useCallback((id:string|null)=>{
    const lease=sketchUpObjectPaintLease.current;
    stopSketchUpObjectPaint(); // every click consumes the ticket, even a miss
    if(!id || !lease || lease.session!==documentStore.session || lease.revision!==documentStore.revision || !canSketchUpObjectPaint())return;
    const read=readSketchUpMaterialScope();
    const scope={...read,blocked:new Set([...read.blocked,...groupsRef.current.flatMap(group=>group.ids)])};
    if(!trayEditableMeshes(scope,[id]).length || refuseRectangleLegacyEdit("SetMaterial",[id]))return;
    const patch=stageTrayObjectBrush(scope,id,lease.brush);
    if(!patch)return;
    const revision=documentStore.revision;
    commit(patch);
    if(documentStore.revision!==revision)log("result",lang==="zh-CN"?"材质已应用到命中的整件对象。":"Material applied to the whole object that was clicked.");
  },[canSketchUpObjectPaint,commit,documentStore,lang,log,readSketchUpMaterialScope,refuseRectangleLegacyEdit,stopSketchUpObjectPaint]);
  const beginSketchUpMaterialPick = useCallback(()=>{
    stopSketchUpObjectPaint();
    if (sketchUpMaterialPickLease.current) {stopSketchUpMaterialPick();return;}
    if (viewportInteractionProfile()!=="sketchup" || exactRegistry.current ||
        groupEditCtxRef.current || interactiveSessionRef.current) return;
    sketchUpMaterialPickLease.current={session:documentStore.session,revision:documentStore.revision};
    setSketchUpMaterialPicking(true);
  },[documentStore,stopSketchUpMaterialPick,stopSketchUpObjectPaint]);
  const sampleSketchUpMaterial = useCallback((id:string|null)=>{
    const lease=sketchUpMaterialPickLease.current;
    stopSketchUpMaterialPick();
    if (!id || !lease || lease.session!==documentStore.session || lease.revision!==documentStore.revision ||
        viewportInteractionProfile()!=="sketchup") return;
    const scope=readSketchUpMaterialScope();
    const brush=sampleTrayObjectBrush(scope,id,lang==="zh-CN");
    if(brush)setSketchUpPickedMaterial(brush);
  },[documentStore,readSketchUpMaterialScope,stopSketchUpMaterialPick,lang]);
  const applySketchUpMaterial=useCallback((value:TrayObjectBrush)=>{
    const ids=currentSketchUpMaterialIds();
    if (!ids.length || refuseRectangleLegacyEdit("SetMaterial",[...ids])) return;
    const patch=stageTrayMaterial(readSketchUpMaterialScope(),ids,value);
    if (patch) commit(patch);
  },[commit,currentSketchUpMaterialIds,readSketchUpMaterialScope,refuseRectangleLegacyEdit]);
  const editSketchUpMaterial=useCallback((patch:TrayMaterialEdit&{meshId:string})=>{
    const ids=currentSketchUpMaterialIds();
    if (ids.length!==1 || ids[0]!==patch.meshId || refuseRectangleLegacyEdit("SetMaterial",[patch.meshId])) return;
    const result=stageTrayMaterial(readSketchUpMaterialScope(),ids,patch);
    if (result) commit(result);
  },[commit,currentSketchUpMaterialIds,readSketchUpMaterialScope,refuseRectangleLegacyEdit]);

  const previewDefinitionAppearance = (id:string, materialId:ArchObjectProps["materialId"],
    presetId:ArchObjectProps["materialId"]) => {
    const ctx = groupEditCtxRef.current;
    if (ctx?.kind!=="block" || subObjectRef.current || !canUpdateArchProps([id])) return;
    const instances = blockInstancesRef.current;
    const owner = instances.find(o=>o.id===ctx.instanceId);
    const slot = owner?.objectIds.indexOf(id) ?? -1;
    const blocks = blocksRef.current;
    const defs = blocks.filter(b=>b.name.toLowerCase()===ctx.blockName.toLowerCase());
    const definitionMeshId = defs.length===1 && defs[0]?.meshes[slot]?.id;
    const zh = lang==="zh-CN";
    const refuse = () => log("error",zh
      ? "未写入。需同一定义的可见、未锁定分件，材质和外观一致，无覆盖或关联。"
      : "No changes. Need visible, unlocked separate members with matching material and appearance, no overrides or links.");
    if (!definitionMeshId) return refuse();
    const blocked = new Set([...hiddenMeshIdsRef.current,...lockedMeshIdsRef.current,...deletedMeshIdsRef.current,
      ...subdCagesRef.current.keys(),...historyLinksRef.current.keys(),...historyLinksRef.current.values()]);
    const maskedLayers = new Set(layersRef.current.filter(l=>l.layerHidden || l.layerLocked).map(l=>l.name));
    for (const m of sceneMeshesRef.current) if (maskedLayers.has(m.layer)) blocked.add(m.id);
    const draft = stageBlockAppearance({blocks,blockInstances:instances,meshes:sceneMeshesRef.current,
      archPropsMap:archPropsMapRef.current},{scope:"all-matching-slot-members",editInstanceId:ctx.instanceId,
      selectedMemberId:id,definitionMeshId,expectedMaterialId:materialId},presetId,blocked);
    if (!draft.ok) {
      if (draft.error==="Appearance already matches.") {
        log("result",zh ? "定义外观已一致，无需写入。" : draft.error);
        return;
      }
      return refuse();
    }
    const count = draft.affected.length;
    const {preset,change:finish} = draft;
    const detail = zh
      ? `将「${preset.nameZh}」写入「${ctx.blockName}」第 ${slot+1} 件？将更新 ${count} 个同槽成员的材质名和外观。新分件仅继承颜色与 PBR，不继承材质名。`
      : `Apply ${preset.name} to ${ctx.blockName}, slot ${slot+1}? Updates material and appearance of ${count} matching members. New separate inserts inherit RGB/PBR only, not material names.`;
    const revision = documentStore.revision;
    if (!window.confirm(detail+"\nRGB "+finish.color.join(", ")+" · "+(zh?"不透明度 / 粗糙度 / 金属度":"Opacity / Roughness / Metalness")+
      ": "+[finish.opacity,finish.roughness,finish.metalness].join(" / "))) return;
    if (revision!==documentStore.revision || ctx!==groupEditCtxRef.current || !canUpdateArchProps([id])) return refuse();
    commit({sceneMeshes:draft.patch.meshes,archPropsMap:draft.patch.archPropsMap});
    blocksRef.current = draft.patch.blocks;
    setBlocks(draft.patch.blocks);
    log("result",zh ? `已写入定义外观，影响 ${count} 个成员。` : `Definition appearance applied to ${count} members.`);
  };

  const handleUpdateArchProps = useCallback(
    (meshIds: string[], patch: Partial<ArchObjectProps>) => {
      if(refuseRectangleLegacyEdit("Properties",meshIds)) return;
      const next = { ...archPropsMapRef.current };
      for (const id of meshIds) {
        const mesh = allMeshesNow().find((m) => m.id === id);
        const base = next[id] ?? defaultArchProps(mesh);
        next[id] = { ...base, ...patch };
      }
      commit({archPropsMap:next});
    },
    [refuseRectangleLegacyEdit,allMeshesNow,commit],
  );

  const handleRenameMesh = useCallback(
    (meshId: string, name: string) => {
      if(refuseRectangleLegacyEdit("Rename",[meshId])) return;
      const source = allMeshesNow().find((m) => m.id === meshId);
      const clean = name.trim();
      if (!source || !clean || clean === source.name) return;
      const baked = bakeTransformed(
        [source],
        (m) => {
          const c = clone(m);
          c.name = clean;
          return c;
        },
        "replace",
      );
      const nextArch = { ...archPropsMapRef.current };
      const newId = baked.newIds[0];
      if (newId && newId !== source.id && nextArch[source.id]) nextArch[newId] = nextArch[source.id];
      commit({
        sceneMeshes: baked.sceneMeshes,
        hiddenMeshIds: baked.hiddenMeshIds,
        selectedMeshIds: baked.newIds,
        archPropsMap: nextArch,
      });
      log("result", `Renamed “${source.name}” to “${clean}”.`);
    },
    [refuseRectangleLegacyEdit,allMeshesNow, bakeTransformed, commit, log],
  );

  const handleResizeMesh = useCallback(
    (
      meshId: string,
      dims: { width?: number; depth?: number; height?: number; baseElevation?: number },
    ) => {
      if(refuseRectangleLegacyEdit("Resize",[meshId])) return;
      const source = allMeshesNow().find((m) => m.id === meshId);
      if (!source) return;
      const baked = bakeTransformed(
        [source],
        (m) => resizeMeshToDimensions(clone(m), dims),
        "replace",
      );
      const nextArch = { ...archPropsMapRef.current };
      const newId = baked.newIds[0];
      if (newId && newId !== source.id && nextArch[source.id]) nextArch[newId] = nextArch[source.id];
      commit({
        sceneMeshes: baked.sceneMeshes,
        hiddenMeshIds: baked.hiddenMeshIds,
        selectedMeshIds: baked.newIds,
        archPropsMap: nextArch,
      });
      log("result", `Resized ${source.name} — dimensions updated (Ctrl+Z to undo).`);
    },
    [refuseRectangleLegacyEdit,allMeshesNow, bakeTransformed, commit, log],
  );

  const handleAssignLayer = useCallback(
    (meshIds: string[], layer: string) => {
      if(refuseRectangleLegacyEdit("ChangeLayer",meshIds)) return;
      const idSet = new Set(meshIds);
      const sources = allMeshesNow().filter((m) => idSet.has(m.id));
      if (sources.length === 0 || !layer) return;
      const baked = bakeTransformed(
        sources,
        (m) => {
          const c = clone(m);
          c.layer = layer;
          return c;
        },
        "replace",
      );
      const nextArch = { ...archPropsMapRef.current };
      sources.forEach((src, i) => {
        const newId = baked.newIds[i];
        if (newId && newId !== src.id && nextArch[src.id]) nextArch[newId] = nextArch[src.id];
      });
      const nextLayers = layersRef.current.some((l) => l.name === layer)
        ? layersRef.current
        : [...layersRef.current, { name: layer, color: [170, 175, 182] as [number, number, number] }];
      commit({
        sceneMeshes: baked.sceneMeshes,
        hiddenMeshIds: baked.hiddenMeshIds,
        selectedMeshIds: baked.newIds,
        archPropsMap: nextArch,
        layers: nextLayers,
      });
      log("result", `Layer: ${sources.length} object(s) moved to “${layer}”.`);
    },
    [refuseRectangleLegacyEdit,allMeshesNow, bakeTransformed, commit, log],
  );

  /* ---------------- Wave L: live PBR edits + PointsOn deformation ---------------- */
  /**
   * Immutably patch PBR fields on the matching scene/eval mesh (same id, no
   * undo-history push — ArchInspector sliders fire continuously). Returns
   * whether any mesh was patched.
   */
  const handleUpdateMeshPbr = useCallback(
    (
      meshId: string,
      patch: {
        color?: [number, number, number];
        opacity?: number;
        roughness?: number;
        metalness?: number;
      },
    ): boolean => {
      if(refuseRectangleLegacyEdit("SetMaterial",[meshId,...selectedMeshIdsRef.current])) return false;
      if (exactRegistry.current) return false;
      const clamp01 = (v: number): number | undefined =>
        Number.isFinite(v) ? Math.min(1, Math.max(0, v)) : undefined;
      const clamp255 = (v: number): number => Math.round(Math.min(255, Math.max(0, v)));
      const color: [number, number, number] | undefined =
        patch.color && patch.color.every((v) => Number.isFinite(v))
          ? [clamp255(patch.color[0]), clamp255(patch.color[1]), clamp255(patch.color[2])]
          : undefined;
      const opacity = patch.opacity !== undefined ? clamp01(patch.opacity) : undefined;
      const roughness = patch.roughness !== undefined ? clamp01(patch.roughness) : undefined;
      const metalness = patch.metalness !== undefined ? clamp01(patch.metalness) : undefined;
      const apply = (m: TriMeshData): TriMeshData => ({
        ...m,
        ...(color ? { color } : {}),
        ...(opacity !== undefined ? { opacity } : {}),
        ...(roughness !== undefined ? { roughness } : {}),
        ...(metalness !== undefined ? { metalness } : {}),
      });
      let found = false;
      if (sceneMeshesRef.current.some((m) => m.id === meshId)) {
        found = true;
        const nextScene = sceneMeshesRef.current.map((m) => (m.id === meshId ? apply(m) : m));
        documentStore.updateLegacy({sceneMeshes:nextScene}, takeSnapshot);
      }
      const currentResult = resultRef.current;
      if (currentResult && currentResult.meshes.some((m) => m.id === meshId)) {
        found = true;
        const nextResult: EvaluationResult = {
          ...currentResult,
          meshes: currentResult.meshes.map((m) => (m.id === meshId ? apply(m) : m)),
        };
        replaceResult(nextResult);
      }
      if (color) {
        const cage = subdCagesRef.current.get(meshId);
        if (cage) subdCagesRef.current.set(meshId, { ...cage, color: [...color] as [number, number, number] });
      }
      return found;
    },
    [refuseRectangleLegacyEdit,documentStore, takeSnapshot, replaceResult],
  );

  /**
   * Live control-point deformation (`PointsOn` grip drag): curve points are
   * patched in scene/eval curves; SubD cage vertices are cloned, re-meshed
   * via `subdCageToMesh` (cage.smooth/level carry the display mode) and the
   * scene mesh is replaced under the same id. A SubD grip drag records one
   * undo snapshot, before its first move.
   */
  const handleMoveControlPoint = useCallback(
    (
      targetKind: "curve" | "subd",
      targetId: string,
      pointIndex: number,
      pos: [number, number, number],
      firstMove?: boolean,
    ) => {
      if (exactRegistry.current || pointIndex < 0 || !pos.every((v) => Number.isFinite(v))) return;
      if (targetKind === "subd") {
        const cage = subdCagesRef.current.get(targetId);
        if (!cage || pointIndex >= cage.vertices.length) return;
        /* Q-25B: SubD engine is a lazy chunk; it is warmed on mount and by
           every SubD command, so the cache is populated before a cage can
           be dragged. If it somehow is not, kick off the load and skip. */
        const subdApi = subdModuleCache;
        if (!subdApi) {
          void loadSubdModule();
          return;
        }
        if (firstMove) pushHistory();
        const next = subdApi.cloneSubDCage(cage);
        next.vertices[pointIndex] = [pos[0], pos[1], pos[2]] as [number, number, number];
        subdCagesRef.current.set(targetId, next);
        const regenerated = subdApi.subdCageToMesh(next, targetId);
        const prev = sceneMeshesRef.current.find((m) => m.id === targetId);
        const mesh: TriMeshData = prev
          ? {
              ...regenerated,
              ...(prev.opacity !== undefined ? { opacity: prev.opacity } : {}),
              ...(prev.roughness !== undefined ? { roughness: prev.roughness } : {}),
              ...(prev.metalness !== undefined ? { metalness: prev.metalness } : {}),
            }
          : regenerated;
        const nextScene = prev
          ? sceneMeshesRef.current.map((m) => (m.id === targetId ? mesh : m))
          : [...sceneMeshesRef.current, mesh];
        documentStore.updateLegacy({sceneMeshes:nextScene}, takeSnapshot);
        return;
      }
      const moved = (c: CurveData): CurveData | null =>
        pointIndex < c.points.length
          ? {
              ...c,
              points: c.points.map((p, i) =>
                i === pointIndex ? { x: pos[0], y: pos[1], z: pos[2] } : p,
              ),
            }
          : null;
      const applyToSceneCurve = (sceneIndex: number): boolean => {
        const source = sceneCurvesRef.current[sceneIndex];
        if (!source) return false;
        const nextCurve = moved(source);
        if (!nextCurve) return false;
        const nextCurves = sceneCurvesRef.current.map((c, i) => (i === sceneIndex ? nextCurve : c));
        documentStore.updateLegacy({sceneCurves:nextCurves}, takeSnapshot);
        return true;
      };
      const sceneIndex = sceneCurvesRef.current.findIndex((c) => c.id === targetId);
      if (sceneIndex >= 0) {
        applyToSceneCurve(sceneIndex);
        return;
      }
      const resultCurves = resultRef.current?.curves ?? [];
      let resultIndex = resultCurves.findIndex((c) => c.id === targetId);
      if (resultIndex < 0) {
        // Id-less curves get synthetic `curve_<filteredIndex>` grip ids in
        // Viewport3D — resolve against the same filtered combined list.
        const synthetic = /^curve_(\d+)$/.exec(targetId);
        if (!synthetic) return;
        const hidden = new Set(hiddenCurveIdsRef.current);
        const visible: Array<{ source: "result" | "scene"; index: number }> = [
          ...resultCurves.map((_, index) => ({ source: "result" as const, index })),
          ...sceneCurvesRef.current.map((_, index) => ({ source: "scene" as const, index })),
        ].filter((entry, idx) => {
          const curve =
            entry.source === "result" ? resultCurves[entry.index] : sceneCurvesRef.current[entry.index];
          return !hidden.has(curve?.id || `curve_${idx}`);
        });
        const hit = visible[Number.parseInt(synthetic[1] as string, 10)];
        if (!hit) return;
        if (hit.source === "scene") {
          applyToSceneCurve(hit.index);
          return;
        }
        resultIndex = hit.index;
      }
      const sourceCurve = resultCurves[resultIndex];
      const currentResult = resultRef.current;
      if (!sourceCurve || !currentResult) return;
      const nextCurve = moved(sourceCurve);
      if (!nextCurve) return;
      const nextResult: EvaluationResult = {
        ...currentResult,
        curves: currentResult.curves.map((c, i) => (i === resultIndex ? nextCurve : c)),
      };
      replaceResult(nextResult);
    },
    [documentStore, takeSnapshot, pushHistory, replaceResult],
  );

  /* ---------------- interactive Rhino viewport commands ---------------- */
  const [superLines]=useState(createSuperLineAuthority);
  const pencilDraft=useRef<{
    picker:InteractiveSessionState; document:object; revision:number; marker:number; layer:string;
    edges:CurveData[] | null; // Null is an over-budget or connected stroke; preserve linework.
    anchor?:SuperLineEdgeReceipt;
    rim?:PencilSurfaceRimHit;
    rimPreference?:ReturnType<typeof superLineFaceSplitPreference>;
  }>();
  const cancelInteractiveSession = useCallback(
    (message = "Command canceled.", preserveSelection=false) => {
      if (!interactiveSessionRef.current) return;
      if (interactiveSessionRef.current.cellPostSelect && !preserveSelection) {
        selectedMeshIdsRef.current = []; setSelectedMeshIds([]);
        selectedCurveIdsRef.current = []; setSelectedCurveIds([]);
      }
      pencilDraft.current=undefined;
      localComponentPlacement.current?.lease.cancel();
      localComponentPlacement.current=null;
      interactiveSessionRef.current = null;
      setInteractiveSession(null);
      log("info", message);
    },
    [log],
  );

  const escapeInteractiveSession = useCallback(() => {
    const session=interactiveSessionRef.current;
    if (!session?.sketchPencil) {cancelInteractiveSession();return;}
    pencilDraft.current=undefined;
    const ready=resetSketchPencilStroke(session);
    interactiveSessionRef.current=ready;
    setInteractiveSession(ready);
    log("info",rhinoOptionsRef.current.appearance.language==="zh-CN"
      ? "SuperLine：请选择新的起点。Esc 或空格切回选择。"
      : "SuperLine: pick a new start point. Esc or Space returns to Select.");
  },[cancelInteractiveSession,log]);

  useEffect(()=>{
    if(pencilDraft.current?.rim)escapeInteractiveSession();
  },[splitPreference,escapeInteractiveSession]);

  const commitArray = useCallback((result:ReturnType<typeof stageLegacyArray>,label="Array")=>{
    if (!result.ok) { log("error",label+": "+result.error); return; }
    const selectedMeshIds = result.addedMeshes.map(m=>m.id);
    const selectedCurveIds = result.addedCurves.map(c=>c.id!);
    commit({sceneMeshes:[...sceneMeshesRef.current,...result.addedMeshes],
      sceneCurves:[...sceneCurvesRef.current,...result.addedCurves],
      subdCages:result.subdCages, archPropsMap:result.archPropsMap, selectedMeshIds, selectedCurveIds});
    lastCreatedIdsRef.current = [...selectedMeshIds,...selectedCurveIds];
    setLastCommand(label);
    log("result",label+": "+result.count+" items per source, including originals.");
  },[commit,log]);

  // Every array entry must resolve the whole selection, never an editable subset.
  const arraySources = useCallback((label: string, targets?: string[]) => {
    const selected = [...selectedMeshIdsRef.current, ...selectedCurveIdsRef.current];
    const meshes = resolveSelected().filter(m => !hiddenMeshIdsRef.current.includes(m.id));
    const curves = resolveSelectedCurves();
    const editable = [...meshes.map(m => m.id), ...curves.map(c => c.id)];
    if (groupEditCtxRef.current || !standaloneTargets(targets ?? selected, selected, editable,
        blockObjectMapRef.current, historyLinksRef.current, resultRef.current?.meshes ?? [], groupsRef.current)) {
      log("error", label + ": reselect editable standalone objects without groups, blocks or history links.");
      return;
    }
    return {meshes, curves};
  }, [log, resolveSelected, resolveSelectedCurves]);

  const commitLinearArray = useCallback((targets: string[] | undefined, options: Record<string,string>, label = "ArrayLinear") => {
    const sources = arraySources(label, targets);
    if (!sources) return;
    const {meshes, curves} = sources;
    const existing = new Set([...allMeshesNow(), ...sceneCurvesRef.current].flatMap(o => o.id ? [o.id] : []));
    const result = stageLegacyArray(options, meshes, curves, subdCagesRef.current, archPropsMapRef.current, existing);
    if (result.ok) lastInteractiveCommitAtRef.current = performance.now();
    commitArray(result, label);
  }, [allMeshesNow, arraySources, commitArray]);

  const prepareMove = useCallback((ids: readonly string[], delta: Pt, moveCurves = false) => {
    if (groupEditCtxRef.current || !blockInstancesRef.current.length) return;
    const scene = { blocks: blocksRef.current, blockInstances: blockInstancesRef.current, meshes: sceneMeshesRef.current };
    const unavailable = new Set([...hiddenMeshIdsRef.current, ...lockedMeshIdsRef.current,
      ...deletedMeshIdsRef.current, ...subdCagesRef.current.keys()]);
    const curves = sceneCurvesRef.current;
    const curveIds = new Set(curves.map(c => c.id));
    const meshStage = stageBlockMoves(scene, moveCurves ? ids.filter(id => !curveIds.has(id)) : ids, delta, unavailable);
    if (!meshStage.ok) return meshStage;
    if (!moveCurves) return { ...meshStage, movedCurves: new Map<string, CurveData>() };
    const curveStage = stageCurveBlockMoves({
      ...scene, blockInstances: meshStage.patch.blockInstances ?? scene.blockInstances, curves,
    }, ids, delta, new Set([...unavailable, ...hiddenCurveIdsRef.current, ...lockedCurveIdsRef.current]));
    if (!curveStage.ok) return curveStage;
    return { ...meshStage, movedCurves: curveStage.moved,
      patch: curveStage.moved.size ? { blockInstances: curveStage.instances } : meshStage.patch };
  }, []);

  type OrdinaryMoveTicket = Readonly<{
    session: object; revision: number; viewport: number; ids: readonly string[];
  }>;
  const ordinaryMovePick = useRef<{pick: InteractiveSessionState; ticket: OrdinaryMoveTicket} | null>(null);
  const readOrdinaryMove = useCallback((ids: readonly string[]): OrdinaryMoveTicket | "refused" | null => {
    const scene = documentStore.getSnapshot();
    if (!ids.length || viewportInteractionProfile() !== "rhino" || scene.exactRegistry ||
        groupEditCtxRef.current) return null;
    const targets = new Set(ids);
    if (targets.size !== ids.length) return "refused";
    const includesTarget = (id: string) => targets.has(id);
    const ownsTargets = (owner: {ids?:readonly string[]; objectIds?:readonly string[]; memberIds?:readonly string[]}) =>
      owner.ids?.some(includesTarget) || owner.objectIds?.some(includesTarget) || owner.memberIds?.some(includesTarget);
    // When there are actual history links, the legacy host still owns propagation.
    if (ids.some(id => subdCagesRef.current.has(id)) ||
        blockInstancesRef.current.some(ownsTargets) || groupsRef.current.some(ownsTargets) ||
        scene.sketchRectangleOwners.some(owner => includesTarget(owner.meshId)) || [...historyLinksRef.current].some(([a,b]) => targets.has(a) || targets.has(b)) ||
        (resultRef.current?.meshes ?? []).some(mesh => targets.has(mesh.id)) ||
        (resultRef.current?.curves ?? []).some(curve => !!curve.id && targets.has(curve.id))) return null;
    const objects = [...scene.sceneMeshes, ...scene.sceneCurves].filter(o => !!o.id && targets.has(o.id));
    if (objects.some(object => "kind" in object && object.kind !== "Line" && object.kind !== "Polyline")) return null;
    const blocked = new Set([...scene.hiddenMeshIds, ...scene.hiddenCurveIds, ...scene.deletedMeshIds,
      ...lockedMeshIdsRef.current, ...lockedCurveIdsRef.current]);
    const writable = new Set(layersRef.current.filter(l => !l.layerHidden && !l.layerLocked).map(l => l.name));
    if (objects.length !== targets.size || new Set(objects.map(o => o.id)).size !== targets.size ||
        objects.some(object => blocked.has(object.id!) || !writable.has(object.layer || "Default"))) return "refused";
    return {session:documentStore.session, revision:documentStore.revision,
      viewport:viewportInteractionGeneration(), ids:[...ids]};
  }, [documentStore]);

  const refuseOrdinaryMove = useCallback(() => {
    log("info", rhinoOptionsRef.current.appearance.language === "zh-CN"
      ? "移动已取消。请检查选中的对象和图层，或重新输入有效位移。未修改模型。"
      : "Move cancelled. Check the selected objects, their layers and the displacement. No geometry changed.");
  }, [log]);

  const finishOrdinaryMove = useCallback((ticket: OrdinaryMoveTicket, ids: readonly string[], delta: Pt) => {
    const current = readOrdinaryMove(ticket.ids);
    const intended = new Set(ticket.ids), selected = new Set([...selectedMeshIdsRef.current, ...selectedCurveIdsRef.current]);
    if (!current || current === "refused" || current.session !== ticket.session || current.revision !== ticket.revision ||
        current.viewport !== ticket.viewport || ids.length !== intended.size || new Set(ids).size !== intended.size ||
        ids.some(id => !intended.has(id)) || selected.size !== intended.size || ticket.ids.some(id => !selected.has(id))) {
      refuseOrdinaryMove();
      return;
    }
    const {sceneMeshes, sceneCurves} = documentStore.getSnapshot();
    const patch = stageOrdinaryMove(sceneMeshes, sceneCurves, ticket.ids, delta);
    if (!patch || !commit(patch, true, "model-move")) { refuseOrdinaryMove(); return; }
    lastCreatedIdsRef.current = [...patch.selectedMeshIds, ...patch.selectedCurveIds];
    lastInteractiveCommitAtRef.current = performance.now();
    log("result", `Move ${fmtVec(delta)}: ${ticket.ids.length} object(s) transformed.`);
  }, [commit, documentStore, log, readOrdinaryMove, refuseOrdinaryMove]);

  const applyInteractiveOutcome = useCallback(
    (outcome: SessionStepOutcome, edgeReceipt?:SuperLineEdgeReceipt,rimReceipt?:PencilSurfaceRimHit) => {
      const plane = interactiveSessionRef.current?.facePlane;
      if (plane && !plane.current()) {
        outcome = {status:"cancel",session:null,logMessage:"Polyline OnFace: face or layer changed. Nothing added."};
      }
      if (outcome.acceptCellSelection && outcome.session?.cellPostSelect) {
        const sources = arraySources("Array", outcome.session.selectedTargetIds);
        if (!sources) return;
        const ready = beginCell(cplaneRef.current, sources.meshes, sources.curves);
        if (!ready.session) {
          log("info", ready.logMessage!);
          return;
        }
        outcome = {...ready,session:{...ready.session,cellPostSelect:true}};
      }
      const transform = outcome.transformAction;
      if (transform?.kind === "scale2d" && unsupportedScale2D(sceneCurvesRef.current,new Set(transform.targetIds))) {
        outcome = {status:"cancel",session:null,logMessage:"Scale2D: only Line and Polyline curves are supported. Nothing changed."};
      }
      const pencil=interactiveSessionRef.current;
      if (pencil?.sketchPencil) {
        const layer=activeLayerRef.current;
        const zh=rhinoOptionsRef.current.appearance.language==="zh-CN";
        const previous=pencilDraft.current?.picker===pencil ? pencilDraft.current : undefined;
        const remember=(picker:InteractiveSessionState,edges:CurveData[] | null,anchor?:SuperLineEdgeReceipt,rim?:PencilSurfaceRimHit)=>{
          pencilDraft.current={picker,document:documentStore.session,revision:documentStore.revision,
            marker:documentStore.marker,layer,edges,anchor,rim,
            rimPreference:rim ? previous?.rim===rim ? previous.rimPreference : superLineFaceSplitPreference() : undefined};
        };
        const canSplit=(curve:CurveData)=>{
          const id=curve.id;
          return !!id && superLines.owns(documentStore.session,curve) &&
            !hiddenCurveIdsRef.current.includes(id) && !lockedCurveIdsRef.current.includes(id) &&
            !blockObjectMapRef.current.has(id) && !groupsRef.current.some(g=>g.ids.includes(id)) &&
            !historyLinksRef.current.has(id) && !Array.from(historyLinksRef.current.values()).includes(id) &&
            !clippingPlaneRef.current.enabled && !clippingSectionsRef.current.some(section=>section.enabled) &&
            layersRef.current.some(l=>l.name===curve.layer&&!l.layerHidden&&!l.layerLocked);
        };
        if (viewportInteractionProfile()!=="sketchup" ||
            !layersRef.current.some(entry=>entry.name===layer && !entry.layerHidden && !entry.layerLocked)) {
          pencilDraft.current=undefined;
          outcome={status:"cancel",session:null,logMessage:zh
            ? "SuperLine：请选择可写图层。未添加线段。" : "SuperLine: use a writable layer. No edge added."};
        } else if (previous && (previous.document!==documentStore.session || previous.revision!==documentStore.revision ||
            previous.marker!==documentStore.marker || previous.layer!==layer)) {
          pencilDraft.current=undefined;
          outcome={status:"continue",session:resetSketchPencilStroke(pencil),logMessage:zh
            ? "模型或图层已变更，请重新选择 SuperLine 起点。" : "The model or layer changed. Pick a new SuperLine start."};
        } else if (outcome.status==="continue" && outcome.session) {
          const anchor=!pencil.pickedPoints.length&&outcome.session.pickedPoints.length===1
            ? edgeReceipt : previous?.anchor;
          const acquiring=!pencil.pickedPoints.length&&outcome.session.pickedPoints.length===1;
          remember(outcome.session,previous?.edges===null ? null : previous?.edges ?? [],anchor,acquiring?rimReceipt:previous?.rim);
        } else if (outcome.status==="commit" && outcome.session && outcome.newCurves?.length===1 &&
            !exactRegistry.current && !groupEditCtxRef.current) {
          const edge={...outcome.newCurves[0]!,id:uid("crv"),layer,name:uniqueCurveName("Line"),
            color:outcome.newCurves[0]!.color || [61,211,245] as Pt};
          const prior=previous?.edges===null ? null : previous?.edges ?? [];
          const trusted=([previous?.anchor,edgeReceipt] as const)
            .flatMap((receipt,i)=>receipt&&!prior?.includes(receipt.curve)
              ? [{receipt,endpoint:i as 0|1}] : []);
          const sameEdge=trusted.length===2&&trusted[0]?.receipt.curve===trusted[1]?.receipt.curve;
          const editable=trusted.filter(({receipt})=>canSplit(receipt.curve));
          const anchor=sameEdge ? trusted[0] : editable.length===1 ? editable[0] : undefined;
          const opposite=sameEdge ? trusted[1]?.receipt : undefined;
          const split=anchor&&planSuperLineSplit({
            curves:sceneCurvesRef.current,canEdit:canSplit,nextName:name=>uniqueCurveName(name+" segment"),
            modelIds:new Set([...allMeshesNow(),...(resultRef.current?.curves??[]),
              ...blockInstancesRef.current,...annotationsRef.current,...sceneLightsRef.current,...clippingSectionsRef.current,
              ...referenceImagesRef.current,...documentStore.getSnapshot().cadLineReferences].flatMap(o=>o.id ? [o.id] : [])
              .concat(deletedMeshIdsRef.current,[...blockObjectMapRef.current.keys()])),
          },edge,anchor.receipt,anchor.endpoint,opposite);
          if(opposite&&anchor&&canSplit(anchor.receipt.curve)&&!split){
            log("info",zh?"SuperLine：分割需要同一线段的两个有效内部捕捉点。未改动。"
              :"SuperLine: splitting requires two valid interior snaps on the same edge. Nothing changed.");
            return;
          }
          if(split?.kind==="id-conflict"){
            log("error",zh?"SuperLine：目标编号与现有模型对象冲突，未改动。"
              :"SuperLine: an existing model object has a conflicting ID. Nothing changed.");
            return;
          }
          if(split?.kind==="unauthorized-overlap"){
            // End this refused stroke so the status bar shows the reason, not a stale point prompt.
            pencilDraft.current=undefined;
            interactiveSessionRef.current=null;setInteractiveSession(null);
            log("info",zh?"SuperLine：目前只能分割本次会话中用 SuperLine 创建的线。未添加重叠边。"
              :"SuperLine can only split lines drawn with SuperLine in this session. No overlapping edge added.");
            return;
          }
          if(split?.kind==="overlap"){
            log("info",zh?"SuperLine：该段与已有线重合。请点选其他方向，未添加重复边。"
              :"SuperLine: this segment overlaps an existing line. Pick another direction; no duplicate edge added.");
            return;
          }
          if(split?.kind==="interior-split"){
            const next=outcome.session,[,middleId]=split.lineage.ids;
            interactiveSessionRef.current=next;setInteractiveSession(next);
            commit({sceneCurves:split.curves,selectedCurveIds:[middleId],selectedMeshIds:[]});
            for(const c of sceneCurvesRef.current)if(c.id&&split.lineage.ids.includes(c.id))superLines.record(documentStore.session,c);
            lastCreatedIdsRef.current=[middleId];
            lastCurveRef.current=sceneCurvesRef.current.find(c=>c.id===middleId)??null;
            remember(next,null);
            log("result",zh?"已将原线分成三条可独立编辑的边。一次撤销可恢复。"
              :"Split the existing line into three editable edges. Undo restores the original.");
            lastInteractiveCommitAtRef.current=performance.now();
            return;
          }
          if(split?.kind==="split"){
            const next=outcome.session;
            interactiveSessionRef.current=next;setInteractiveSession(next);
            commit({sceneCurves:split.curves,selectedCurveIds:[edge.id],selectedMeshIds:[]});
            const ids=[split.lineage.firstId,split.lineage.secondId,edge.id];
            for(const c of sceneCurvesRef.current)if(c.id&&ids.includes(c.id))superLines.record(documentStore.session,c);
            lastCreatedIdsRef.current=[edge.id];lastCurveRef.current=edge;
            // This stroke is now part of an existing edge network. Do not
            // pass it to the independent closed-stroke face builder.
            remember(next,null);
            log("result",zh?"已分割原线并添加接线。一次撤销可恢复。"
              :"Split the existing line and added the branch. Undo restores both.");
            lastInteractiveCommitAtRef.current=performance.now();
            return;
          }
          const first=previous?.rim,last=rimReceipt;
          if(first&&last&&first.source===last.source&&!edgeReceipt&&!previous?.anchor&&makeDividerEditor.current) {
            const view={};
            const editor=makeDividerEditor.current(()=>view);
            const a=editor.captureRim(first.source,first),b=editor.captureRim(last.source,last);
            const sameEndpoints=[first,last].every((r,i)=>r.point.every((v,k)=>v===([edge.points[i]!.x,edge.points[i]!.y,edge.points[i]!.z][k])));
            const divided=Boolean(previous.rimPreference===superLineFaceSplitPreference()&&a&&b&&sameEndpoints&&editor.splitAtClick(a,b));
            const next=resetSketchPencilStroke(outcome.session);
            interactiveSessionRef.current=next;setInteractiveSession(next);remember(next,[]);
            if(divided){
              lastCreatedIdsRef.current=[first.source.id];lastCurveRef.current=null;
              lastInteractiveCommitAtRef.current=performance.now();
              log("result",zh?"已分成两个独立面。用 P 分别推拉，可撤销。":"Split into two surfaces. Use P to pull either face; Undo restores the rectangle.");
            } else log("info",zh?"只能沿同一未分割矩形的对边分面，未写入。":"Pick opposite edges of one editable, unsplit rectangle. Nothing changed.");
            return;
          }
          const closure=prior && planPencilClosure(prior,edge,sceneCurvesRef.current);
          const next=closure ? resetSketchPencilStroke(outcome.session) : outcome.session;
          interactiveSessionRef.current=next;
          setInteractiveSession(next);
          if (closure?.face) {
            const mesh={...closure.face,id:uid("mesh"),name:uniqueMeshName(closure.face.name)};
            // Closing click atomically turns only our committed draft edges into mesh boundary edges.
            commit({sceneMeshes:[...sceneMeshesRef.current,mesh],
              sceneCurves:sceneCurvesRef.current.filter(curve=>!closure.consumed.has(curve)),
              selectedMeshIds:[mesh.id],selectedCurveIds:[],
              archPropsMap:{...archPropsMapRef.current,[mesh.id]:defaultArchProps(mesh)}});
            lastCreatedIdsRef.current=[mesh.id];
            lastCurveRef.current=null;
            remember(next,[]);
            log("result",zh ? "已建立闭合平面。在透视视图按 P 推拉。"
              : "Planar face created. In Perspective, press P to Push/Pull.");
          } else {
            commit({sceneCurves:[...sceneCurvesRef.current,edge],selectedCurveIds:[edge.id],selectedMeshIds:[]});
            if(sceneCurvesRef.current.includes(edge))superLines.record(documentStore.session,edge);
            lastCreatedIdsRef.current=[edge.id];
            lastCurveRef.current=edge;
            remember(next,closure ? [] : prior && prior.length<MAX_OWNED_PENCIL_EDGES ? [...prior,edge] : null);
            log("result",closure ? (zh ? "无法建立单一平面，保留所画线段。"
              : "No single planar face could be made. The drawn edges were kept.") : outcome.logMessage ?? "SuperLine edge added.");
          }
          lastInteractiveCommitAtRef.current=performance.now();
          return;
        } else if (!outcome.session) pencilDraft.current=undefined;
      }
      let authoredRectangle:readonly Vec3[]|undefined;
      const rectangleFace = interactiveSessionRef.current?.sketchRectangleFace;
      const circleFace = interactiveSessionRef.current?.sketchCircleFace;
      const shapeFace = rectangleFace ?? circleFace;
      if (shapeFace && outcome.status === "commit") {
        const curve = outcome.newCurves?.length === 1 ? outcome.newCurves[0] : undefined;
        const valid = !exactRegistry.current && !groupEditCtxRef.current &&
          shapeFace.session === documentStore.session && shapeFace.revision === documentStore.revision &&
          viewportInteractionProfile() === "sketchup" && shapeFace.layer === activeLayerRef.current &&
          layersRef.current.some(layer => layer.name === shapeFace.layer && !layer.layerHidden && !layer.layerLocked);
        const face = valid && curve?.closed && (circleFace ? makeCircleSurface(curve) : makeRectangleSurface(curve.points));
        if(face && curve && rectangleFace) authoredRectangle=curve.points;
        const zh = rhinoOptionsRef.current.appearance.language === "zh-CN";
        const label=circleFace ? (zh ? "圆形" : "Circle") : (zh ? "矩形" : "Rectangle");
        outcome = face
          ? {...outcome, newCurves:undefined, newMeshes:[face],
            logMessage:zh ? `${label}面已建立。按 P 推拉。` : `${label} face created. Press P to Push/Pull.`}
          : {status:"cancel",session:null,
            logMessage:circleFace
              ? (zh ? "无法建立圆形面。请检查图层，再选择圆心和半径。" : "Could not create the circle face. Check the layer and choose a center and radius again.")
              : (zh ? "无法建立矩形面。请检查图层并重新拾取两个角点。" : "Could not create the rectangle face. Check the layer and pick two corners again.")};
      }
      const previous = interactiveSessionRef.current;
      const componentTransform = previous?.componentTransform;
      const commandName = previous?.commandName ?? "Command";
      const movePick = ordinaryMovePick.current;
      const ownsMovePick = movePick && movePick.pick === previous;
      if (ownsMovePick) {
        ordinaryMovePick.current = outcome.status === "continue" && outcome.session?.commandName === "Move"
          ? {pick:outcome.session, ticket:movePick.ticket} : null;
      } else if (previous?.commandName === "Move" && previous.options.__selecting === "Yes" &&
          outcome.status === "continue" && outcome.session?.commandName === "Move" && !outcome.session.options.__selecting) {
        const ticket = readOrdinaryMove(outcome.session.selectedTargetIds);
        if (ticket === "refused") {
          ordinaryMovePick.current = null;
          interactiveSessionRef.current = null;
          setInteractiveSession(null);
          refuseOrdinaryMove();
          return;
        }
        if (ticket) ordinaryMovePick.current = {pick:outcome.session, ticket};
      }
      interactiveSessionRef.current = outcome.session;
      setInteractiveSession(outcome.session);
      if (ownsMovePick && outcome.status === "commit") {
        const action = outcome.transformAction;
        if (action?.kind !== "move" || !action.translate) refuseOrdinaryMove();
        else finishOrdinaryMove(movePick.ticket, action.targetIds, action.translate);
        return;
      }
      if(outcome.transformAction && refuseRectangleLegacyEdit(commandName,outcome.transformAction.targetIds)) return;
      if (componentTransform && outcome.transformAction) {
        const action = outcome.transformAction;
        if (action.kind === "move" && action.translate) componentTransform.finish({ translate: action.translate });
        if (action.kind === "scale1d" && action.pivot && action.scaleAxis && action.scaleFactor !== undefined) {
          componentTransform.finish(componentScale1D(action.pivot, action.scaleAxis, action.scaleFactor, action.copy));
        }
        return;
      }
      if (transform?.kind === "array_linear") {
        commitLinearArray(transform.targetIds, { Count: String(transform.arrayCount), Step: transform.arrayVector?.join(",") ?? "" });
        return;
      }
      if (transform?.kind === "array_rect") {
        const sources=arraySources("Array",transform.targetIds);
        if (!sources) return;
        const offsets=transform.arrayCounts && transform.arraySpacing &&
          rectangularArrayOffsets(transform.arrayCounts,transform.arraySpacing);
        if (!offsets) {
          log("error","Array: pick a finite nonzero spacing in each copied direction, or reduce the counts.");
          return;
        }
        const existing=new Set([...allMeshesNow(),...sceneCurvesRef.current].flatMap(o=>o.id ? [o.id] : []));
        const result=stageArrayOffsets(offsets,sources.meshes,sources.curves,subdCagesRef.current,archPropsMapRef.current,existing);
        if (result.ok) lastInteractiveCommitAtRef.current=performance.now();
        commitArray(result,"Array");
        return;
      }
      if (outcome.transformAction?.kind === "array_polar") {
        const action = outcome.transformAction;
        const sources = arraySources("ArrayPolar", action.targetIds);
        if (!sources) return;
        const {meshes, curves} = sources;
        const transforms = polarTransforms(action.pivot ?? [0,0,0],action.arrayCount ?? 6,action.rotateDegZ ?? 360,undefined,action.polarNormal);
        if (!transforms.length) { log("error","ArrayPolar: invalid center, count or angle."); return; }
        const existing = new Set([...allMeshesNow(),...sceneCurvesRef.current].flatMap(o=>o.id ? [o.id] : []));
        commitArray(stageArrayOffsets(transforms,meshes,curves,subdCagesRef.current,archPropsMapRef.current,existing),"ArrayPolar");
        return;
      }
      if (outcome.cellEdit) {
        const {cell,offsets} = outcome.cellEdit;
        const sources = arraySources("Array", [...cell.meshes,...cell.curves].map(o => o.id!));
        if (!sources) return;
        const meshes = new Set(sources.meshes), curves = new Set(sources.curves);
        if (cell.meshes.some(m=>!meshes.has(m)) || cell.curves.some(c=>!curves.has(c))) {
          log("error","Array: selection changed. Reselect the sources.");
          return;
        }
        const existing = new Set([...allMeshesNow(),...sceneCurvesRef.current].flatMap(o=>o.id ? [o.id] : []));
        commitArray(stageArrayOffsets(offsets,cell.meshes,cell.curves,subdCagesRef.current,archPropsMapRef.current,existing));
        return;
      }
      const move = outcome.transformAction;
      const placement = (move?.kind === "move" || move?.kind === "copy") && move.translate
        ? prepareMove(move.targetIds, move.translate, move.kind === "move") : undefined;
      if (placement && !placement.ok) { log("error", (move?.kind === "copy" ? "Copy: " : "Move: ") + placement.error); return; }
      const edit = outcome.fillet ?? outcome.chamfer;
      if (edit) {
        const kind = "arc" in edit ? "Fillet" : "Chamfer";
        const addition = { ...("arc" in edit ? edit.arc : edit.line), id: uid("crv"), layer: activeLayerRef.current, name: uniqueCurveName(kind) };
        const curves = applyCornerEdit(sceneCurvesRef.current, edit, addition);
        const eligible = outcome.chamfer || outcome.fillet?.fromPicks
          ? !groupEditCtxRef.current && edit.original.every(c=>!c.bakeSource && !hiddenCurveIdsRef.current.includes(c.id!) &&
              !lockedCurveIdsRef.current.includes(c.id!) && !blockInstancesRef.current.some(b=>b.objectIds.includes(c.id!)))
          : edit.original.every(c => resolveSelectedCurves().includes(c));
        if (!curves || !eligible) {
          log("error", `${kind}: source lines changed. Reselect both lines.`);
          return;
        }
        commit({ sceneCurves: curves, selectedCurveIds: [addition.id], selectedMeshIds: [] });
        lastCurveRef.current = addition;
        lastInteractiveCommitAtRef.current = performance.now();
        log("result", outcome.logMessage!);
        return;
      }
      if (authoredRectangle && outcome.newMeshes?.length===1) {
        const rectangle=outcome.newMeshes[0];
        const fresh={...rectangle,id:uid("mesh"),name:uniqueMeshName(rectangle.name || "Rectangle"),layer:activeLayerRef.current};
        if(rectangleRegionStoreRef.current?.mint(authoredRectangle,fresh)) {
          lastCreatedIdsRef.current=[fresh.id];
          lastInteractiveCommitAtRef.current=performance.now();
          log("result",devRectangleRegions
            ? (lang==="zh-CN"?"矩形面已建立。按 F 内偏移或 P 推拉。":"Rectangle face created. Use F to offset or P to pull.")
            : (lang==="zh-CN"?"矩形面已建立。用 SuperLine 分面，或按 P 推拉。":"Rectangle face created. Use SuperLine to split, or P to pull."));
          return;
        }
        if(!rectangleRegionStoreRef.current) {
          endColdStart();
          // Leave the saved project ordinary while the feature is off. Only
          // this actual, validated SU R authoring outcome may issue a ticket.
          const authored=documentStore.createAuthoredRectangle(authoredRectangle,fresh,()=>uid("rect"),takeSnapshot,publishPatch);
          if(authored) {
            if(outcome.logMessage)log("result",outcome.logMessage);
            lastCreatedIdsRef.current=[authored.id];
            lastInteractiveCommitAtRef.current=performance.now();
            return;
          }
        }
      }
      if (outcome.logMessage) {
        log(outcome.status === "commit" ? "result" : "info", outcome.logMessage);
      }
      /* One Undo snapshot for the whole outcome, even when it carries both
         meshes and curves: record history once, then commit without recording. */
      const willCommitGeometry =
        (outcome.newMeshes !== undefined && outcome.newMeshes.length > 0) ||
        (outcome.newCurves !== undefined && outcome.newCurves.length > 0) ||
        outcome.transformAction !== undefined;
      if (willCommitGeometry) pushHistory();
      if (willCommitGeometry) {
        /* Remember when interactive geometry last landed so an accidental
           "right-click to finish" cannot relaunch the same command. */
        lastInteractiveCommitAtRef.current = performance.now();
      }
      if (outcome.newMeshes && outcome.newMeshes.length > 0) {
        const existingIds = new Set(allMeshesNow().map((x) => x.id));
        const fresh = outcome.newMeshes.map((m) => {
          const copy = clone(m);
          if (!copy.id || existingIds.has(copy.id)) copy.id = uid("mesh");
          copy.name = uniqueMeshName(copy.name || commandName);
          copy.layer = activeLayerRef.current;
          return copy;
        });
        /* The source curve has been consumed into a solid: drop it from the
           selection so a repeated ExtrudeCrv cannot stack a duplicate solid
           onto the same old profile. */
        const syncedMeshes = attachAndSyncNewBlockObjects(fresh, []);
        commit(
          {
            sceneMeshes: [...sceneMeshesRef.current, ...fresh, ...syncedMeshes.extraMeshes],
            selectedMeshIds: fresh.map((m) => m.id),
            selectedCurveIds: [],
          },
          false,
        );
        lastCreatedIdsRef.current = fresh.map((m) => m.id);
        lastInteractiveCommitAtRef.current = performance.now();
      }
      if (outcome.newCurves && outcome.newCurves.length > 0) {
        const freshCurves = outcome.newCurves.map((c) => {
          const stored = clone(c);
          stored.id = uid("crv");
          stored.name = uniqueCurveName(stored.name || commandName);
          stored.layer = activeLayerRef.current;
          stored.color = stored.color || [61, 211, 245];
          return stored;
        });
        const syncedCurves = attachAndSyncNewBlockObjects([], freshCurves);
        commit(
          {
            sceneCurves: [...sceneCurvesRef.current, ...freshCurves, ...syncedCurves.extraCurves],
            selectedCurveIds: freshCurves.map((c) => c.id as string),
          },
          false,
        );
        lastCreatedIdsRef.current = [
          ...(outcome.newMeshes?.length ? lastCreatedIdsRef.current : []),
          ...freshCurves.map(c => c.id!),
        ];
        lastCurveRef.current = freshCurves[freshCurves.length - 1] ?? null;
      }
      if (
        outcome.transformAction &&
        outcome.transformAction.kind !== "array_rect"
      ) {
        const t = outcome.transformAction;
        const targetSet = new Set(t.targetIds);
        const sources = allMeshesNow().filter((m) => targetSet.has(m.id));
        if (t.kind === "scale1d") {
          const pivot: Pt = t.pivot ?? [0, 0, 0];
          const axis: Pt = t.scaleAxis ?? [1, 0, 0];
          const factor = t.scaleFactor ?? 1;
          const scale = (mesh: TriMeshData) => scaleMeshAlongAxis(mesh, pivot, axis, factor);
          const baked = bakeTransformed(sources, scale, t.copy ? "copy" : "replace");
          // Keep editable control points aligned with the preview, even after Tab or Undo.
          sources.forEach((source, i) => {
            const cage = subdCagesRef.current.get(source.id);
            const id = baked.newIds[i];
            if (!cage || !id) return;
            const next = clone(cage);
            next.vertices = cage.vertices.map(componentScale1D(pivot, axis, factor).scalePoint);
            if (factor < 0) next.faces.forEach(face => face.reverse());
            if (t.copy) next.name += "_Copy";
            subdCagesRef.current.set(id, next);
          });
          const curves = [...sceneCurvesRef.current];
          const ids: string[] = [];
          sceneCurvesRef.current.forEach((curve, i) => {
            if (!curve.id || !targetSet.has(curve.id)) return;
            const next = scaleCurveAlongAxis(curve, pivot, axis, factor);
            next.id = t.copy ? uid("crv") : curve.id;
            if (t.copy) {
              next.name = (curve.name || curve.kind) + "_Copy";
              curves.push(next);
            } else curves[i] = next;
            ids.push(next.id);
          });
          commit({ sceneMeshes: baked.sceneMeshes, hiddenMeshIds: baked.hiddenMeshIds,
            archPropsMap: t.copy ? copiedArchProps(archPropsMapRef.current, sources, baked.newIds) : undefined,
            selectedMeshIds: baked.newIds, sceneCurves: curves, selectedCurveIds: ids }, false);
          lastCreatedIdsRef.current = [...baked.newIds, ...ids];
        } else {
          const plan = interactiveAffine(t);
          if (!plan) return;
          const { affine, copy, edit } = plan;
          const editable = sources.filter(m =>
            !lockedMeshIdsRef.current.includes(m.id) && !hiddenMeshIdsRef.current.includes(m.id));
          const curveEdit = editCurves(sceneCurvesRef.current, targetSet,
            c => placement?.movedCurves.get(c.id!) ?? edit(c),
            lockedCurveIdsRef.current, hiddenCurveIdsRef.current, copy ? () => uid("crv") : undefined);
          const baked = bakeTransformed(
            editable,
            (m) => placement?.moved.get(m.id) ?? transformMeshLocal(m, affine),
            copy ? "copy" : "replace",
          );
          commit(
            {
              ...(copy
                ? copiedBlockPatch(blockInstancesRef.current, placement, editable, baked.newIds, () => uid("blk"))
                : placement?.patch),
              archPropsMap: copy && (t.kind === "scale" || t.kind === "copy")
                ? copiedArchProps(archPropsMapRef.current, editable, baked.newIds) : undefined,
              subdCages: stageAffineSubDCages(subdCagesRef.current, editable, baked.newIds, affine),
              sceneMeshes: baked.sceneMeshes,
              hiddenMeshIds: baked.hiddenMeshIds,
              selectedMeshIds: baked.newIds,
              ...curveEdit,
            },
            false,
          );
          lastCreatedIdsRef.current = [...baked.newIds, ...(curveEdit?.selectedCurveIds ?? [])];
        }
      }
      const createAct = outcome.createAction;
      if (createAct) {
        const p = createAct.points[0] ?? [0, 0, 0];
        const toVec = (pt: [number, number, number]): Vec3 => ({ x: pt[0], y: pt[1], z: pt[2] });
        pushHistory();
        const appendAnnotation = (annotation: DraftingAnnotation) => {
          const next = [...annotationsRef.current, annotation];
          annotationsRef.current = next;
          setAnnotations(next);
          setSelectedAnnotationId(annotation.id);
        };
        const appendLight = (light: SceneLight) => {
          const next = [...sceneLightsRef.current, light];
          sceneLightsRef.current = next;
          setSceneLights(next);
          setSelectedLightId(light.id);
        };
        if (createAct.kind === "dot") {
          appendAnnotation({ id: uid("anno"), kind: "dot", position: toVec(p), radius: 0.45 });
          if (createAct.text && createAct.text.trim()) {
            appendAnnotation({
              id: uid("anno"),
              kind: "text",
              value: createAct.text,
              insertion: { x: p[0], y: p[1] + 0.8, z: p[2] },
              height: 1.2,
            });
          }
        } else if (createAct.kind === "text") {
          appendAnnotation({
            id: uid("anno"),
            kind: "text",
            value: createAct.text ?? "Label",
            insertion: toVec(p),
            height: 1.2,
          });
        } else if (createAct.kind === "leader") {
          appendAnnotation({
            id: uid("anno"),
            kind: "leader",
            points: createAct.points.map(toVec),
            text: createAct.text ?? "Note",
          });
        } else if (createAct.kind === "dim" || createAct.kind === "dim_aligned") {
          const p1 = createAct.points[0] ?? [0, 0, 0];
          const p2 = createAct.points[1] ?? p1;
          const p3 = createAct.points[2] ?? p2;
          const mid: Pt = [(p1[0] + p2[0]) / 2, (p1[1] + p2[1]) / 2, (p1[2] + p2[2]) / 2];
          const gap = Math.max(
            0.5,
            Math.hypot(p3[0] - mid[0], p3[1] - mid[1], p3[2] - mid[2]),
          );
          appendAnnotation({
            id: uid("anno"),
            kind: createAct.kind === "dim_aligned" ? "dim_aligned" : "dim_linear",
            p1: toVec(p1),
            p2: toVec(p2),
            gap,
          });
        } else if (createAct.kind === "point_light") {
          appendLight(createSceneLight("PointLight", { position: p }));
        } else if (createAct.kind === "spotlight") {
          const target = createAct.points[0] ?? [0, 0, 0];
          const position = createAct.points[1] ?? [target[0], target[1], target[2] + 15];
          appendLight(createSceneLight("Spotlight", { target, position }));
        }
      }
      if (outcome.status === "commit" && !outcome.logMessage) {
        log("result", `${commandName} complete.`);
      }
    },
    [allMeshesNow, arraySources, refuseRectangleLegacyEdit, attachAndSyncNewBlockObjects, bakeTransformed, commit, commitArray, commitLinearArray, devRectangleRegions, documentStore, finishOrdinaryMove, log, prepareMove, pushHistory, publishPatch, readOrdinaryMove, refuseOrdinaryMove, superLines, takeSnapshot, uniqueCurveName, uniqueMeshName],
  );

  const beginInteractiveSession = useCallback(
    (
      commandName: string,
      options: Record<string, string>,
      targetIds: string[],
      sourceCurve?: CurveData | null,
      componentTransform?: InteractiveSessionState["componentTransform"],
      facePlane?: InteractiveSessionState["facePlane"],
      allowSketchCircleFace = false,
    ) => {
      const drawingPlane = commandName==="ArcCenter" ||
        (cameraPresetRef.current === "perspective" && viewportLayoutRef.current === "single")
        ? cplaneRef.current : undefined;
      const session = startInteractiveSession(commandName, options, targetIds, sourceCurve ?? null, facePlane, drawingPlane,
        commandName==="Line" && viewportInteractionProfile()==="sketchup");
      if (commandName === "Scale" && viewportInteractionProfile() === "sketchup") session.scaleLengthMode = "factor";
      if (commandName === "Rectangle" && viewportInteractionProfile() === "sketchup") {
        session.sketchRectangleFace = {session:documentStore.session, revision:documentStore.revision, layer:activeLayerRef.current};
      }
      if (allowSketchCircleFace && commandName === "Circle" && viewportInteractionProfile() === "sketchup") {
        session.sketchCircleFace = {session:documentStore.session, revision:documentStore.revision, layer:activeLayerRef.current};
      }
      if (componentTransform) session.componentTransform = componentTransform;
      const moveTicket = commandName === "Move" && !componentTransform && targetIds.length
        ? readOrdinaryMove(targetIds) : null;
      if (moveTicket === "refused") { refuseOrdinaryMove(); return session; }
      ordinaryMovePick.current = moveTicket ? {pick:session, ticket:moveTicket} : null;
      if (commandName==="ArrayPolar" && options.Axis==="CPlane") session.polarNormal=parsePolarAxis({Axis:"CPlane"},cplaneRef.current).normal;
      // Never inherit the previous command's hover direction on an elevated floor.
      if (session.commandName === "ExtrudeCrv" && session.pickConstraint.kind === "height") {
        hoverPointRef.current = [...session.pickConstraint.basePoint];
        setHoverPoint(hoverPointRef.current);
      }
      interactiveSessionRef.current = session;
      setInteractiveSession(session);
      setActivePrompt(null);
      setLastCommand(session.commandName);
      log("command", session.sketchPencil ? SUPER_LINE : commandName);
      log("info", session.prompt);
      return session;
    },
    [log, readOrdinaryMove, refuseOrdinaryMove],
  );

  const readLocalComponentWorkspace=useCallback(():LocalComponentWorkspace=>{
    const layer=activeLayerRef.current;
    const eligible=viewportInteractionProfile()==="sketchup" &&
      (!interactiveSessionRef.current || interactiveSessionRef.current.commandName==="ComponentInsert") &&
      !activePrompt && !groupEditCtxRef.current && !exactRegistry.current && !subObjectRef.current &&
      !nativeSubDSelectionRef.current.length && !loft.active && !knifeUI.active && !matchUI.active && !revolveUI.active &&
      !clippingPlaneRef.current.enabled && !clippingSectionsRef.current.some(item=>item.enabled);
    return {session:documentStore.session,revision:documentStore.revision,layer,
      writable:eligible&&layersRef.current.some(item=>item.name===layer&&!item.layerLocked&&!item.layerHidden),
      definitions:blocksRef.current};
  },[activePrompt,documentStore,knifeUI.active,loft.active,matchUI.active,revolveUI.active]);

  const finishLocalComponent=useCallback((mode:InteractiveSessionState,point:Pt)=>{
    const placement=localComponentPlacement.current;
    localComponentPlacement.current=null;
    interactiveSessionRef.current=null;
    setInteractiveSession(null);
    if(!placement || placement.mode!==mode){
      log("info",lang==="zh-CN"?"组件放置已取消。没有写入。":"Component placement canceled. Nothing changed.");
      return;
    }
    const occupied=new Set([...allMeshesNow(),...sceneCurvesRef.current,...blockInstancesRef.current]
      .flatMap(item=>item.id?[item.id]:[]));
    const proposal=placement.lease.place(readLocalComponentWorkspace(),point,occupied,uid);
    if(!proposal.ok){
      log("error",lang==="zh-CN"?"无法放置此组件。请检查当前工程、图层和插入点。没有写入。":proposal.error);
      return;
    }
    const revision=documentStore.revision;
    commit({sceneMeshes:[...sceneMeshesRef.current,...proposal.meshes],
      blockInstances:[...blockInstancesRef.current,proposal.owner],
      selectedMeshIds:proposal.owner.objectIds,selectedCurveIds:[]});
    if(documentStore.revision===revision)return;
    lastCreatedIdsRef.current=[...proposal.owner.objectIds];
    log("result",lang==="zh-CN"?`已放置组件“${placement.lease.label}”，可一次撤销。`:
      `Placed local component “${placement.lease.label}”. One Undo restores the previous model.`);
  },[allMeshesNow,commit,documentStore,lang,log,readLocalComponentWorkspace]);

  const handleInteractivePoint = useCallback(
    (point: Pt, snap?:unknown, curveId?:string) => {
      const session = interactiveSessionRef.current;
      if (!session) return;
      if(session.commandName==="ComponentInsert"){finishLocalComponent(session,point);return;}
      if (session.chamferPick || session.filletPick) {
        const line = sceneCurvesRef.current.find(c=>c.id===curveId);
        const pick = session.chamferPick ? pickChamferLine : pickFilletLine;
        applyInteractiveOutcome(pick(session,line,point));
        return;
      }
      const pencil=session.sketchPencil ? snap as {pencilEdge?:SuperLineEdgeReceipt;pencilRim?:PencilSurfaceRimHit}|null|undefined : undefined;
      applyInteractiveOutcome(
        applyInteractivePoint(session, point, activeLayerRef.current, allMeshesNow()),
        pencil?.pencilEdge,isRectanglePencilRimHit(pencil?.pencilRim)?pencil.pencilRim:undefined,
      );
    },
    [allMeshesNow, applyInteractiveOutcome, finishLocalComponent],
  );

  const getSketchMoveScope = useCallback(() => ({
    document: documentStore.session, revision: documentStore.revision, viewport: viewportInteractionGeneration(),
  }), [documentStore]);

  const handleInteractiveHover = useCallback((point: Pt) => {
    hoverPointRef.current = point;
    setHoverPoint(point);
    setCursorPos(point);
    const session = interactiveSessionRef.current;
    if (viewportInteractionProfile() === "sketchup" && isSketchMoveDirectionStep(session)) {
      sketchMoveDirection.preview(session, point, getSketchMoveScope());
    }
  }, [getSketchMoveScope, sketchMoveDirection]);

  const handleInteractiveText = useCallback(
    (raw: string) => {
      const session = interactiveSessionRef.current;
      if (!session) return;
      if(session.commandName==="ComponentInsert"){
        log("info",lang==="zh-CN"?"请在视口拾取组件插入点，或按 Esc 取消。":"Click the insertion point in the viewport, or press Esc to cancel.");
        return;
      }
      const lock = sketchAxisLock.current;
      if (lock?.session === session && parseModelLength(raw, rhinoOptionsRef.current.units) !== null &&
          !validSketchLockPreview(session.pickedPoints[session.pickedPoints.length - 1]!, hoverPointRef.current, lock)) {
        log("info", rhinoOptionsRef.current.appearance.language === "zh-CN"
          ? "请移动鼠标或旋转视图，沿锁定轴预览后再输入长度。"
          : "Move the pointer or orbit to preview the locked direction before typing a length.");
        return;
      }
      const units = rhinoOptionsRef.current.units;
      const scope = viewportInteractionProfile() === "sketchup" && isSketchMoveDirectionStep(session)
        ? getSketchMoveScope() : null;
      let cursor = hoverPointRef.current;
      if (scope) {
        const direction = sketchMoveDirection.cursor(session, raw, units, scope, lock?.session === session ? cursor : undefined);
        if (direction.kind === "need-direction") {
          log("info", lang === "zh-CN"
            ? "移动：先移动鼠标预览方向，再输入距离。也可输入目标坐标。"
            : "Move: point in the intended direction before typing a distance, or enter the target coordinates.");
          return;
        }
        if (direction.kind === "aimed") cursor = direction.cursor;
      }
      const outcome = applyInteractiveTextInput(session, raw, cursor, activeLayerRef.current, allMeshesNow(), units);
      if (scope && outcome.status === "continue") sketchMoveDirection.continue(session, outcome.session, scope);
      applyInteractiveOutcome(outcome);
    },
    [allMeshesNow, applyInteractiveOutcome, getSketchMoveScope, lang, log, sketchMoveDirection],
  );

  const handleInteractiveOptionClick = useCallback(
    (key: string) => {
      const session = interactiveSessionRef.current;
      if (!session) return;
      const actualKey =
        Object.keys(session.options).find((k) => k.toLowerCase() === key.toLowerCase()) ?? key;
      const current = session.options[actualKey];
      let raw = actualKey;
      if (current && /^(yes|no)$/i.test(current)) {
        raw = `${actualKey}=${/^yes$/i.test(current) ? "No" : "Yes"}`;
      } else if (
        actualKey.toLowerCase() === "center" ||
        actualKey.toLowerCase() === "centre"
      ) {
        raw = "c";
      }
      applyInteractiveOutcome(
        applyInteractiveTextInput(
          session,
          raw,
          hoverPointRef.current,
          activeLayerRef.current,
          allMeshesNow(),
        ),
      );
    },
    [allMeshesNow, applyInteractiveOutcome],
  );

  const finishInteractive = useCallback(() => {
    const session = interactiveSessionRef.current;
    if (!session) return;
    applyInteractiveOutcome(finishInteractiveSession(session, activeLayerRef.current));
  }, [applyInteractiveOutcome]);

  const toggleOsnapFilter = useCallback((key: keyof OsnapFilters) => {
    setOsnapFilters((prev) => {
      const next = { ...prev, [key]: !(prev[key] ?? DEFAULT_OSNAP_FILTERS[key]) };
      osnapFiltersRef.current = next;
      return next;
    });
  }, []);

  /* ---------------- exports ---------------- */
  const doExport = useCallback(
    async (
      kind:
        | "step"
        | "iges"
        | "obj"
        | "stl"
        | "dxf"
        | "gltf"
        | "glb"
        | "ply"
        | "svg"
        | "pdf"
        | "3dm",
      dxfMode: "auto"|"selected"|"all" = "auto",
      sheetView: import("./core/geometry/cadIoR6").SheetView = "top",
    ) => {
      if (documentStore.getSnapshot().cadLineReferences.length) {
        log("error", retainedExportNotice(rhinoOptionsRef.current.appearance.language === "zh-CN"));
        return;
      }
      // The STEP toolbar calls this directly, bypassing command dispatch.
      if (exactRegistry.current) {
        log("error", kind === "step" ? exactStepIssue : "Mesh export disabled. Use Save to preserve the B-Rep.");
        return;
      }
      // Mesh-only writers must never fall back from a curve/preview selection
      // to the entire scene. Keep all DXF handling below unchanged.
      const triangleScope = kind === "obj" || kind === "stl"
        ? dxfScope(sceneMeshesRef.current, [], deletedMeshIdsRef.current,
            selectedMeshIdsRef.current, selectedCurveIdsRef.current, dxfMode,
            hiddenMeshIdsRef.current, [...hiddenMeshIdsRef.current, ...lockedMeshIdsRef.current])
        : undefined;
      if (triangleScope === null || (triangleScope && !triangleScope.meshes.length)) {
        log("error", `Export${kind.toUpperCase()}: no matching document mesh. Select a mesh or bake previews first.`);
        return;
      }
      // Sheets show the whole visible document regardless of selection. Pass
      // no selection or locks so the visibility filter includes locked objects.
      const sheet = kind === "svg" || kind === "pdf";
      const scope = sheet ? dxfScope(sceneMeshesRef.current, sceneCurvesRef.current,
        deletedMeshIdsRef.current, [], [], "auto", hiddenMeshIdsRef.current, [], [], hiddenCurveIdsRef.current)
        : kind === "dxf" ? dxfScope(sceneMeshesRef.current, sceneCurvesRef.current,
        deletedMeshIdsRef.current, selectedMeshIdsRef.current, selectedCurveIdsRef.current,
        dxfMode, hiddenMeshIdsRef.current, lockedMeshIdsRef.current,
        [...hiddenCurveIdsRef.current, ...lockedCurveIdsRef.current], hiddenCurveIdsRef.current) : triangleScope;
      if (sheet && (!scope || (!scope.meshes.length && !scope.curves.length))) {
        log("error", `Export${kind.toUpperCase()}: no visible document geometry. Show objects or bake previews first.`);
        return;
      }
      if (scope === null) { log("error", "ExportDXF: no selected document geometry. Bake previews first."); return; }
      if (scope && !scope.meshes.length && !scope.curves.length) {
        log("error", "ExportDXF: no document geometry. Bake previews first."); return;
      }
      const all = scope ? [] : allMeshesNow();
      const hidden = new Set(hiddenMeshIdsRef.current);
      const visible = all.filter((m) => !hidden.has(m.id));
      const gltf = kind === "gltf" || kind === "glb";
      const selected = scope || gltf ? [] : resolveSelected();
      const meshes = scope?.meshes ?? (gltf
        ? gltfExportScope(all, hiddenMeshIdsRef.current, selectedMeshIdsRef.current,
            selectedCurveIdsRef.current.length > 0, lockedMeshIdsRef.current)
        : (selected.length > 0 ? selected : visible.length > 0 ? visible : all));
      const curves = gltf ? [] : scope?.curves ?? [...(resultRef.current?.curves ?? []), ...sceneCurvesRef.current];
      if (gltf && !meshes.length) {
        const zh = rhinoOptionsRef.current.appearance.language === "zh-CN";
        log("error", zh ? `Export${kind.toUpperCase()}：没有可导出的可见网格。请显示并选择网格，或清除选择以导出全部可见网格。`
          : `Export${kind.toUpperCase()}: no visible mesh to export. Show and select meshes, or clear selection to export all visible meshes.`);
        return;
      }
      if (meshes.length === 0 && curves.length === 0) {
        log("error", `Export${kind.toUpperCase()}: no geometry yet — create objects or compile the blueprint first.`);
        return;
      }
      try {
        // Native exports use stable paths that external CAD links may reference.
        const exportName = "tomo3d_export." + kind;
        let path: string;
        switch (kind) {
          case "step": {
            const {session, revision} = documentStore;
            path = await exportStep(meshes, curves, exportName, () => {
              if (exactRegistry.current) throw new Error(exactStepIssue);
              if (session !== documentStore.session || revision !== documentStore.revision)
                throw new Error("Document changed. Retry the export.");
            });
            break;
          }
          case "iges":
            path = await exportIges(meshes, curves, exportName);
            break;
          case "stl":
            path = await exportStl(meshes, exportName);
            break;
          case "dxf": {
            const {session, revision} = documentStore;
            path = await exportDxf(meshes, curves, exportName, () => {
              const issue = dxfExportIssue(!!exactRegistry.current,
                session !== documentStore.session || revision !== documentStore.revision);
              if (issue) throw new Error(issue);
            });
            break;
          }
          case "gltf":
            path = await exportGltf(meshes, exportName);
            break;
          case "glb":
            path = await exportGlb(meshes, exportName);
            break;
          case "ply":
            path = await exportPly(meshes, exportName);
            break;
          case "svg":
            path = await exportSvg(meshes, curves, exportName, sheetView);
            break;
          case "pdf":
            path = await exportPdf(meshes, curves, exportName, sheetView);
            break;
          case "3dm":
            path = await export3dm(meshes, curves, exportName);
            break;
          default:
            path = await exportObj(meshes, exportName);
            break;
        }
        if (triangleScope) {
          const range = triangleScope.selectedOnly ? "selected document meshes" : "all visible document meshes";
          log("result", `Exported ${kind.toUpperCase()} → ${path} (${range}: ${meshes.length}, no previews).`);
          return;
        }
        log(
          "result",
          `Exported ${kind === "3dm" ? tomo3dmLabel : kind.toUpperCase()} → ${path} (${meshes.length} mesh(es), ${curves.length} curve(s)` +
            `${sheet ? ", all visible document geometry including locked objects, no previews" : scope ? (scope.selectedOnly ? ", document selection only" : ", document only, no previews") : selected.length > 0 ? ", selection only" : ""}).`,
        );
      } catch (e) {
        log("error", `Export ${kind === "3dm" ? tomo3dmLabel : kind.toUpperCase()} failed: ${e instanceof Error ? e.message : String(e)}`);
      }
    },
    [allMeshesNow, isTauri, log, resolveSelected],
  );

  /* ---------------- imports ---------------- */
  /** Commit browser-imported meshes + curves (fresh ids/names). */
  const finishImport = useCallback(({ selectedMeshIds, selectedCurveIds, bounds }: ReturnType<typeof importArrival>) => {
    lastCreatedIdsRef.current = [...selectedMeshIds, ...selectedCurveIds];
    // Delete gives a single light or annotation precedence over geometry.
    // A successful import replaces that pick; failures never reach here.
    cadAnnotationPick.current = null;
    selectedAnnotationIdRef.current = null; setSelectedAnnotationId(null);
    selectedLightIdRef.current = null; setSelectedLightId(null);
    if (!bounds) return;
    setLayoutMode(mode => mode === "blueprint" ? "split" : mode);
    setImportFocus({ revision: documentStore.revision, bounds });
  }, [documentStore]);

  const handleImportedGeometry = useCallback(
    (imported: { meshes: TriMeshData[]; curves: CurveData[] }, sourceName: string) => {
      if (imported.meshes.length === 0 && imported.curves.length === 0) return;
      const existing = new Set([...allMeshesNow().map(m => m.id), ...deletedMeshIdsRef.current,
        ...sceneCurvesRef.current.map(c => c.id)]);
      const freshMeshes = imported.meshes.map((m, i) => {
        const copy = clone(m);
        if (existing.has(copy.id) || !copy.id) copy.id = `${copy.id || "imported"}_import_${i}_${uid("m").slice(-4)}`;
        existing.add(copy.id);
        if (!copy.layer) copy.layer = activeLayerRef.current;
        return copy;
      });
      const storedCurves = imported.curves.map((curve) => {
        const s = clone(curve);
        s.id = uid("crv");
        s.name = uniqueCurveName(s.name || "ImportedCurve");
        s.layer = s.layer || activeLayerRef.current;
        s.color = s.color || ([61, 211, 245] as [number, number, number]);
        return s;
      });
      const arrival = importArrival({ meshes:freshMeshes, curves:storedCurves, annotations:[] }, layersRef.current);
      commit({
        ...(freshMeshes.length ? {sceneMeshes:[...sceneMeshesRef.current, ...freshMeshes]} : {}),
        ...(storedCurves.length ? {sceneCurves:[...sceneCurvesRef.current, ...storedCurves]} : {}),
        selectedMeshIds: arrival.selectedMeshIds, selectedCurveIds: arrival.selectedCurveIds,
      });
      if (selectedMeshIdsRef.current !== arrival.selectedMeshIds) return;
      finishImport(arrival);
      if (storedCurves.length > 0) lastCurveRef.current = storedCurves[storedCurves.length - 1] ?? null;
      log(
        "result",
        `Imported ${/\.3dm$/i.test(sourceName) ? tomo3dmLabel + ": " : ""}${freshMeshes.length} mesh(es) and ${storedCurves.length} curve(s) into the scene on layer ${activeLayerRef.current}.`,
      );
    },
    [allMeshesNow, commit, finishImport, log, uniqueCurveName],
  );

  // Only generated import reports belong to the previous document.
  // Keep command history (including typed commands) and draft input intact.
  const clearGhReport = useCallback(() => {
    setLogs(prev => prev.filter(entry =>
      entry.warnings === undefined &&
      !(entry.kind === "error" && entry.text.startsWith("ImportGH warning: ")),
    ));
  }, []);

  /* ---------------- Q-23B: Grasshopper .gh/.ghx import ----------------
     The importer module is lazy-loaded with `import()` so its gzip/MAP
     tables stay out of the entry chunk. A successful import replaces the
     blueprint graph, loads its comment groups into the editor, switches
     to the split layout and compiles immediately. */
  const applyGhImportResult = useCallback(
    async (
      ghResult: Awaited<ReturnType<typeof import("./core/blueprint/ghImport").parseGhFile>>,
    ): Promise<boolean> => {
      clearGhReport();
      commit({ graph: ghResult.graph, commentGroups: ghResult.commentGroups });
      projectNameRef.current = ghResult.graph.name;
      setSelectedNodeId(null);
      setActivePrompt(null);
      setLayoutMode((prev) => (prev === "viewport" ? "split" : prev));
      replaceResult(null);
      const build = await compileGraph();
      if (build.state === "superseded") return true;
      const res = build.state === "ready";
      if (res) setFitSignal((s) => s + 1);
      if (ghResult.warnings.length) log("error", `ImportGH warning: ${ghResult.warnings[0]}`);
      const notice = ghImportNotice(ghResult, rhinoOptionsRef.current.appearance.language === "zh-CN");
      log(
        !res ? "error" : notice ? "info" : "result",
        `ImportGH: ${notice ?? "loaded"} “${ghResult.graph.name}”` +
          `${ghResult.sourceName ? ` (${ghResult.sourceName})` : ""} — ` +
          `${ghResult.graph.nodes.length} nodes (${ghResult.mappedCount} mapped, ` +
          `${ghResult.unmappedCount} unmapped preserved), ${ghResult.graph.wires.length} wires, ` +
          `${ghResult.commentGroups.length} comment group(s).`,
        ghResult.warnings,
      );
      if (res) setStatus(notice ?? `Imported Grasshopper “${ghResult.graph.name}”.`);
      return true;
    },
    [clearGhReport, commit, compileGraph, log, replaceResult],
  );

  const importGrasshopperFile = useCallback(
    async (file: File): Promise<boolean> => {
      try {
        const ghResult = await readGrasshopperFile(file);
        return await applyGhImportResult(ghResult);
      } catch (err) {
        log(
          "error",
          `ImportGH: failed to import ${file.name} — ${err instanceof Error ? err.message : String(err)}`,
        );
        setStatus(`ImportGH failed: ${file.name}.`);
        return false;
      }
    },
    [applyGhImportResult, log],
  );

  const triggerImportGh = useCallback(() => {
    ghFileInputRef.current?.click();
    log("info", "ImportGH: choose a Grasshopper .gh or .ghx file.");
  }, [log]);

  /* ---------------- Wave C-1I: native AutoCAD DXF/DWG import/export ---------------- */
  const openCadFile = useCallback(
    async (file: File) => {
      if(automaticSheetReadout) drawingSheetFiles.invalidate();
      aiCadBatch.current=null;
      cadRead.current?.abort();
      retainedCadClaim.current=null;
      const reader = new AbortController();
      cadRead.current = reader;
      setCadImportModalState(null);
      const pilot = import.meta.env.VITE_COMMUNITY_DWG_LINES === "1" && !isTauri;
      const {session, revision, marker} = documentStore;
      const graph = graphRef.current;
      const current = () => !reader.signal.aborted && cadRead.current === reader &&
        documentStore.session === session && documentStore.revision === revision &&
        documentStore.marker === marker && graphRef.current === graph;
      const cancel = (e: KeyboardEvent) => {
        if (e.key !== "Escape" || cadRead.current !== reader) return;
        e.stopPropagation();
        closeCadImport();
      };
      if (pilot && /\.dwg$/i.test(file.name)) window.addEventListener("keydown", cancel, true);
      let convertForReadProblem: typeof import("./cad/tomoCad").cadDocumentToScene | undefined;
      try {
        const [source, { inspectDwgBytes, parseDxfText, cadDocumentToScene: convert }] =
          await Promise.all([readCadSource(file), import("./cad/tomoCad")]);
        convertForReadProblem = convert;
        if (reader.signal.aborted) return;
        const buffer = source.initial;
        const bytes = new Uint8Array(buffer);
        const dwgInfo = inspectDwgBytes(bytes);
        if (dwgInfo.isDwg || source.namedDwg) {
          if (pilot && dwgInfo.versionCode === "AC1032") {
            const common = {convert, fileName:file.name, parsedDoc:null, dwgInfo};
            const reject = (zh:string, en:string) => {
              if (!current()) {
                if (cadRead.current === reader) closeCadImport();
                return;
              }
              const problem = lang==="zh-CN" ? zh : en;
              setCadImportModalState({...common, pilot:{current,problem}});
              log("error","ImportCAD: "+problem);
            };
            if (exactRegistry.current) return reject("请在普通工程中导入线条。","Use a non-B-Rep project for line imports.");
            if (file.size > DWG_PILOT_MAX_BYTES) return reject("试验仅支持不超过 2 MiB 的文件。","The pilot accepts files up to 2 MiB.");
            const invalid = () => reject("未通过校验。仅支持毫米或英寸的模型空间直线和无弧、零宽轻量多段线。",
              "Validation failed. Only model-space LINE and straight, zero-width LWPOLYLINE in mm or inches are supported.");
            if (file.size < DWG_PILOT_MIN_BYTES) return invalid();
            if (!current()) return;
            setCadImportModalState({...common, reading:reader, pilot:{current}});
            window.addEventListener("keydown", cancel, true);
            let parsedDoc:CadParsedDocument;
            try {
              const {previewDwgLines} = await import("./cad/dwgLines");
              const payload = await source.readDwgPayload({pilot, versionCode:dwgInfo.versionCode, current});
              if (!payload || !current()) {
                if (cadRead.current === reader) closeCadImport();
                return;
              }
              parsedDoc = await previewDwgLines(payload,reader.signal);
            } catch (e) {
              const message=e instanceof Error ? e.message : "";
              if (/assets unavailable|worker failed/i.test(message))
                return reject("本地 DWG 组件不可用。","Local DWG component unavailable.");
              if (/timed out/.test(message)) return reject("本地解析超时。","Local conversion timed out.");
              if (/declared/.test(message)) return reject("原图须明确标注毫米或英寸。","The drawing must declare millimetres or inches.");
              return invalid();
            }
            if (!current()) {
              if (cadRead.current === reader) closeCadImport();
              return;
            }
            setCadImportModalState({...common,parsedDoc,dwgInfo:null,pilot:{current}});
            return;
          }
          // A .dwg suffix is not evidence of a readable drawing. Never route
          // unknown binary input through the DXF parser or its layer picker.
          if (!dwgInfo.isDwg) {
            const prefix = new TextDecoder().decode(bytes.subarray(0, 8192));
            const looksLikeDxf = /(?:^|\n)[ \t]*0[ \t]*\r?\n[ \t]*SECTION[ \t]*\r?\n[ \t]*2[ \t]*\r?\n/i.test(prefix);
            dwgInfo.hintZh = looksLikeDxf ? "文件扩展名为 .dwg，内容却像 DXF 文本。请核对原文件格式。" : "无法识别 DWG 文件头。请检查文件是否完整、格式是否正确。";
            dwgInfo.hintEn = looksLikeDxf ? "The .dwg extension does not match the apparent DXF text. Check the original file format." : "Unrecognized DWG header. Check the file format and whether the file is complete.";
          }
          setCadImportModalState({ convert, fileName: file.name, parsedDoc: null, dwgInfo });
          log("info", `ImportCAD: ${file.name} — ${dwgInfo.isDwg ? "DWG header " + dwgInfo.versionCode : dwgInfo.hintEn} No geometry imported.`);
          return;
        }
        const canCalibrate=()=>current() && !exactRegistry.current;
        let mixedWorker:MixedCadWorkerSession|undefined;
        if(typeof Worker!=="undefined" && /\.dxf$/i.test(file.name) && canCalibrate() && mayRouteMixedCadImport(bytes)){
          const {startMixedCadWorker}=await import("./cad/mixedCadWorkerClient");
          if(!canCalibrate()) return;
          try{
            mixedWorker=startMixedCadWorker(buffer,{sourceRevision:revision,signal:reader.signal,isCurrent:canCalibrate});
            const stop=documentStore.subscribe(()=>{
              if(!canCalibrate()){mixedWorker?.close();stop();}
            });
            reader.signal.addEventListener("abort",stop,{once:true});
          }catch(error){
            // A failure before transfer leaves the ordinary input valid. If
            // the worker already owns the bytes, do not reopen or decode them.
            if (!buffer.byteLength) throw error;
          }
        }
        // Unitless LINE + ARC/TEXT keeps the single-owner calibration worker.
        // The audited snap reader is only a fallback on its own (second) opt-in.
        const auditMixed=mixedPackedDxfEnabled&&/\.dxf$/i.test(file.name)&&typeof Worker!=="undefined";
        const background=mixedWorker || ((auditMixed || buffer.byteLength>=1024*1024) && typeof Worker!=="undefined");
        if(background){
          setCadImportModalState({convert,fileName:file.name,parsedDoc:null,dwgInfo:null,reading:reader});
          if(mixedWorker) window.addEventListener("keydown",cancel,true);
        }
        const parsedDoc=mixedWorker ? await mixedWorker.standardDocument
          : background ? await readDxf(buffer,reader.signal,auditMixed) : parseDxfText(decodeDxfImport(bytes));
        let mixedCalibration:MixedCadImportLane|undefined;
        if(mixedWorker){
          const mixedEligibility=await mixedWorker.ready;
          if(mixedEligibility.eligible && mixedEligibility.summary.counts.LINE>0 &&
            (mixedEligibility.summary.counts.ARC>0 || mixedEligibility.summary.counts.TEXT>0)){
            mixedCalibration={session:mixedWorker,summary:mixedEligibility.summary,current:canCalibrate};
          }else mixedWorker.close();
        }
        if (!current()) {
          if (cadRead.current===reader) closeCadImport();
          return;
        }
        const calibration=!mixedWorker && parsedDoc.insunits===0 && canCalibrate()
          ? (await import("./cad/pendingCadCalibrationImport")).createPendingCadCalibrationImport(file,parsedDoc,canCalibrate)
          : null;
        if (!current()) {
          if (cadRead.current===reader) closeCadImport();
          return;
        }
        const sheetFileClaim=automaticSheetReadout ? drawingSheetFiles.begin(file) : null;
        setCadImportModalState({ convert, fileName: file.name, parsedDoc, dwgInfo: null,
          ...(auditMixed&&parsedDoc.mixedSnapInventory ? {mixedSnapCurrent:current}:{}),
          ...(sheetFileClaim ? {sheetFileClaim} : {}),
          ...(calibration ? {calibration} : {}),
          ...(mixedCalibration ? {mixedCalibration} : {}),
          ...(mixedWorker && !mixedCalibration ? {mixedCalibrationUnavailable:true} : {}),
          ...(retainedDxfEnabled ? {retainedSource:{file,current}} : {}),
        });
        log(
          "info",
          `ImportCAD: parsed ${file.name} — ${parsedDoc.entityCount} entities across ${parsedDoc.layers.length} layer(s).`,
        );
      } catch (error) {
        if (reader.signal.aborted) return;
        if (error instanceof Error && error.message === DXF_ENCODING_ERROR) {
          if (!current()) {
            if (cadRead.current === reader) closeCadImport();
            return;
          }
          const readProblem = dxfEncodingGuidance(lang === "zh-CN");
          if (convertForReadProblem) setCadImportModalState({ convert: convertForReadProblem, fileName: file.name, parsedDoc: null, dwgInfo: null, readProblem });
          log("error", `ImportCAD: ${file.name} · ${readProblem}`);
        } else {
          setCadImportModalState(null);
          log("error", `ImportCAD: failed to read ${file.name}.`);
        }
      }
      finally { window.removeEventListener("keydown", cancel, true); }
    },
    [log, documentStore, closeCadImport, isTauri, lang, retainedDxfEnabled,mixedPackedDxfEnabled,automaticSheetReadout,drawingSheetFiles],
  );

  const publishCadImport = useCallback(
    (converted:CadSceneImportResult,{
      parsedDoc,fileName,options,retain=false,pilot=false,assets,retainedBounds=null,paperRecords=0,measure,mixedSnapCurrent,sheetFileClaim,
    }:{
      parsedDoc:CadParsedDocument; fileName:string; options:CadImportOptions;
      retain?:boolean; pilot?:boolean;
      assets?:NonNullable<Tomo3DProjectFile["cadLineReferences"]>;
      retainedBounds?:ReturnType<typeof importArrival>["bounds"]; paperRecords?:number;
      sheetFileClaim?:object;
      measure?:{kind:"line"|"mixed";rawLength:number;knownMetres:number;metresPerRawUnit:number};
      mixedSnapCurrent?:()=>boolean;
    }):boolean=>{
      const zh = rhinoOptionsRef.current.appearance.language === "zh-CN";
      const meshes=allMeshesNow();
      const res = allocateCadIds(converted, [
        ...meshes.map(m => m.id), ...deletedMeshIdsRef.current,
        ...sceneCurvesRef.current.map(c => c.id), ...annotationsRef.current.map(a => a.id),
        ...groupsRef.current.flatMap(g => g.ids),
        ...blockInstancesRef.current.flatMap(b => [b.id, ...b.objectIds]),
      ]);
      if (!assets && !res.meshes.length && !res.curves.length && !res.annotations.length) {
        const problem = res.skippedMInsert ? zh
          ? "ImportCAD：已跳过不支持的阵列块，所选图层无可导入对象。工程未修改。"
          : "ImportCAD: Skipped MINSERT array blocks; no supported objects on the chosen layers. No changes made."
          : zh ? "ImportCAD：所选图层无可导入对象。" : "ImportCAD: no supported objects on the chosen layers.";
        if (res.skippedMInsert) setCadImportModalState(prev => prev?.parsedDoc === parsedDoc ? {...prev, conversionProblem: problem} : prev);
        log("info", problem);
        return false;
      }
      /* Register every imported CAD layer with its real AutoCAD ACI RGB
         color, preserving existing layers and avoiding duplicates. */
      const mergedLayers = [...layersRef.current];
      for (const cadLayer of res.layers) {
        const name = cadLayer.name || "0";
        if (!mergedLayers.some((l) => l.name.toLowerCase() === name.toLowerCase())) {
          mergedLayers.push({ name, color: cadLayer.rgb });
        }
      }
      const arrival = importArrival(res, mergedLayers);
      // Certify only an ordinary audited import to an empty editable scene.
      // Calibration/retained measures cannot gain packed snap authority here.
      const mixedReceipt=mixedPackedDxfEnabled&&!retain&&!assets&&!measure&&!pilot&&
          mixedSnapCurrent?.()&&!sceneCurvesRef.current.length&&!sceneMeshesRef.current.length&&
          !annotationsRef.current.length&&!documentStore.getSnapshot().cadLineReferences.length&&!exactRegistry.current
        ? certifyPackedMixedDxf(fileName,parsedDoc,res,"1",options):null;
      // Review may bind this exact source only after this successful append.
      // Capturing the File reference does not read or analyze it.
      const bindSheet=!retain && !pilot ? drawingSheetFiles.prepareAdoption(sheetFileClaim) : null;
      // All newly imported geometry and annotations share one document transaction.
      if (!commit({
        ...(assets ? {cadLineReferences:assets} : {}),
        layers: mergedLayers,
        sceneMeshes: [...sceneMeshesRef.current, ...res.meshes],
        sceneCurves: mixedReceipt ? res.curves : [...sceneCurvesRef.current, ...res.curves],
        ...(res.annotations.length ? {annotations:[...annotationsRef.current, ...res.annotations]} : {}),
        selectedMeshIds: arrival.selectedMeshIds, selectedCurveIds: arrival.selectedCurveIds,
      })) return false;
      if(mixedPackedDxfEnabled)mixedDxfProof.current=mixedReceipt&&sceneCurvesRef.current===mixedReceipt.curves
        ? {session:documentStore.session,receipt:mixedReceipt}:null;
      if(packedDxfProofEnabled)packedDxfProofSession.current=!retain&&!measure&&!pilot&&
          packedCadProofImport(fileName,parsedDoc.entityBreakdown,res)
        ? documentStore.session : null;
      bindSheet?.();
      // Pass the original options, not the calibrated transform or witness:
      // an undeclared DXF still enters the ordinary AI "unverified" branch.
      aiCadBatch.current = !retain && !pilot
        ? captureCadDrawingBatch(documentStore.session,fileName,parsedDoc,options,res) : null;
      closeCadImport();
      finishImport({...arrival,bounds:retainedImportBounds(retainedBounds,arrival.bounds)});
      if (measure) {
        const {rawLength,knownMetres,metresPerRawUnit}=measure;
        const pretty=(n:number)=>Number(n.toPrecision(8));
        log("info",zh
          ? `校准：原始跨度 ${pretty(rawLength)} = 已知 ${pretty(knownMetres)} m，比例 ${pretty(metresPerRawUnit)} m/原始单位。${measure.kind==="mixed"?"仅应用于本次核验通过的直线、圆弧和文字":"仅应用于此次导入的直线"}，保留原点；原图单位仍未声明。`
          : `Calibration: raw span ${pretty(rawLength)} = known ${pretty(knownMetres)} m at ${pretty(metresPerRawUnit)} m/raw unit. ${measure.kind==="mixed"?"Verified incoming lines, arcs, and text only":"Incoming lines only"}; source origin preserved and file units remain undeclared.`);
      }
      if (assets) {
        const count=assets[assets.length-1]?.reference.placements.length ?? 0;
        if (paperRecords) log("info",zh ? `DXF 引用：已跳过 ${paperRecords} 条布局空间记录。`
          : `DXF reference: skipped ${paperRecords} paper-space records.`);
        log("info",zh
          ? `DXF 引用：已保留 ${count} 个只读块参照，原坐标不变。SelLast 仅选择可编辑对象。`
          : `DXF reference: retained ${count} read-only block placements at source coordinates. SelLast selects editable objects only.`);
      }
      if (!retain && options.centerToOrigin && parsedDoc.entityBreakdown.INSERT) {
        const offset = res.originOffset.map(value => value * res.stats.scaleApplied);
        log("info", rhinoOptionsRef.current.appearance.language === "zh-CN"
          ? `ImportCAD：按块展开后的全图范围减去 (${offset.join(", ")}) m。`
          : `ImportCAD: subtracted offset (${offset.join(", ")}) m using all model layers after expanding blocks.`);
      }
      const pickCount = arrival.selectedMeshIds.length + arrival.selectedCurveIds.length;
      const partial = res.skippedMInsert ? zh
        ? "部分导入：已跳过不支持的阵列块。"
        : "Partial import: Skipped MINSERT array blocks. " : "";
      log(
        "result",
        zh
          ? `ImportCAD：${partial}已导入 ${res.stats.curves} 条曲线、${res.stats.meshes} 个网格、${res.stats.annotations} 个标注。SelLast 可重选本批 ${pickCount} 个网格和曲线。`
          : `ImportCAD: ${partial}imported ${res.stats.curves} curves, ${res.stats.meshes} meshes, ${res.stats.annotations} annotations across ${res.stats.layers} CAD layers. SelLast: ${pickCount} selectable meshes/curves.`,
      );
      return true;
    },
    [allMeshesNow, closeCadImport, commit, documentStore, finishImport, log, packedDxfProofEnabled, mixedPackedDxfEnabled,drawingSheetFiles],
  );

  const handleConfirmCadImport = useCallback(
    async (options: CadImportOptions, retain=false, calibrationDraft?:CalibrationImportConfirmation) => {
      if (!cadImportModalState?.parsedDoc || retainedCadClaim.current) return;
      if (cadImportModalState.pilot && (!cadImportModalState.pilot.current() || exactRegistry.current)) {
        log("error","ImportCAD: document changed. Choose the DWG again.");
        return;
      }
      const { parsedDoc, convert, retainedSource, calibration } = cadImportModalState;
      let converted: ReturnType<typeof convert>;
      let verifiedCalibration:Awaited<ReturnType<PendingCadCalibrationImport["validate"]>>|undefined;
      let assets: NonNullable<Tomo3DProjectFile["cadLineReferences"]> | undefined;
      let retainedBounds: ReturnType<typeof importArrival>["bounds"]=null;
      const zh = rhinoOptionsRef.current.appearance.language === "zh-CN";
      const restart=zh ? "工程已改变。重新选择 DXF 文件以继续。" : "The project changed. Reopen the DXF to continue.";
      let paperRecords=0;
      if(calibrationDraft){
        if(retain || !calibration || !calibrationDraft.current()) return;
        const claim={};
        retainedCadClaim.current=claim;
        try {
          verifiedCalibration=await calibration.validate(calibrationDraft.request,options);
          if(retainedCadClaim.current!==claim || !calibrationDraft.current()) return;
          if(!calibration.current()) throw Error("CAD_CALIBRATION_EXPIRED");
        } catch {
          if(retainedCadClaim.current!==claim) return;
          const problem=zh ? "此校准草稿已失效，或不能用于所选几何。未导入；请重新打开 DXF 并核对端点。"
            : "This calibration is stale or does not match the selected geometry. Nothing was imported. Reopen the DXF and check the endpoints.";
          setCadImportModalState(prev=>prev?.calibration===calibration ? {...prev,conversionProblem:problem} : prev);
          log("error",problem);
          return;
        } finally {
          if(retainedCadClaim.current===claim) retainedCadClaim.current=null;
        }
      }

      if (retain) {
        if (!retainedDxfEnabled || !retainedSource) return;
        if (!retainedSource.current() || exactRegistry.current) {
          setCadImportModalState(prev=>prev?.retainedSource===retainedSource ? {...prev,retainedProblem:restart} : prev);
          log("info",restart);
          return;
        }
        const claim={};
        retainedCadClaim.current=claim;
        const current=()=>retainedCadClaim.current===claim && retainedSource.current() && !exactRegistry.current;
        setCadImportModalState(prev => prev?.retainedSource===retainedSource
          ? {...prev,retainedBusy:true,retainedProblem:undefined} : prev);
        try {
          const [{stageRetainedDxfImport},{readRetainedDxfAssets},bytes]=await Promise.all([
            import("./cad/stageRetainedDxfImport"),import("./cad/retainedDxfArchive"),retainedSource.file.arrayBuffer(),
          ]);
          if (!current()) return;
          const stage=stageRetainedDxfImport(decodeDxfImport(new Uint8Array(bytes)),{...options,centerToOrigin:false});
          if (stage.kind!=="ready") throw Error(stage.reason);
          assets=readRetainedDxfAssets([...documentStore.getSnapshot().cadLineReferences,{
            id:"dxfref-"+crypto.randomUUID(),name:retainedSource.file.name,reference:stage.reference,
          }]);
          retainedBounds=stage.bounds;
          paperRecords=stage.report.paperRecords;
          converted=stage.editable;
          if (!current()) return;
        } catch(error) {
          if (!current()) return;
          const reason=error instanceof Error && error.message === "mixed-model";
          const problem=zh
            ? reason ? "DXF 参照：源图中含试点暂不支持的图元（可能在未勾选的图层）。工程未修改，可按原选项普通导入。"
              : "DXF 引用：无法保留所选内容为只读引用。工程未修改，可按原选项普通导入。"
            : reason ? "DXF reference: the source drawing contains entities outside this pilot, possibly on unchecked layers. Nothing was changed. Use standard import with the same choices."
              : "DXF reference: the selected content cannot be kept as a read-only reference. Nothing was changed. Use standard import with the same choices.";
          setCadImportModalState(prev => prev?.retainedSource===retainedSource ? {...prev,retainedProblem:problem} : prev);
          log("info",problem);
          return;
        } finally {
          const expired=!retainedSource.current() || !!exactRegistry.current;
          if (retainedCadClaim.current===claim) retainedCadClaim.current=null;
          setCadImportModalState(prev=>finishRetainedChooser(prev,retainedSource,expired ? restart : undefined));
        }
      } else try {
        converted=convert(parsedDoc,verifiedCalibration?.options??options);
        if(verifiedCalibration && !verifiedCalibration.verify(converted)) throw Error("CAD_CALIBRATION_RESULT");
      } catch(error) {
        const limited=error instanceof Error && error.message==="CAD_INSERT_BUDGET_EXCEEDED";
        const problem=zh
          ? limited ? "ImportCAD：块展开超出安全上限，工程未修改。请将图纸拆分后重新导入。" : "ImportCAD：无法转换图纸，工程未修改。"
          : limited ? "ImportCAD: block expansion exceeded the limit. No changes made. Split the drawing and try again." : "ImportCAD: conversion failed. No changes made.";
        setCadImportModalState(prev=>prev?.parsedDoc===parsedDoc?{...prev,conversionProblem:problem}:prev);
        log("error",problem);
        return;
      }
      publishCadImport(converted,{
        parsedDoc,fileName:cadImportModalState.fileName,options,retain,pilot:!!cadImportModalState.pilot,
        assets,retainedBounds,paperRecords,mixedSnapCurrent:cadImportModalState.mixedSnapCurrent,
        sheetFileClaim:cadImportModalState.sheetFileClaim,
        ...(verifiedCalibration ? {measure:{kind:"line",...verifiedCalibration.measure}} : {}),
      });
    },
    [cadImportModalState, documentStore, log, publishCadImport, retainedDxfEnabled],
  );

  const handleConfirmMixedCadImport=useCallback(async (options:CadImportOptions,confirmation:MixedCadImportConfirmation)=>{
    const state=cadImportModalState, mixed=state?.mixedCalibration;
    if(!mixed || !state.parsedDoc || !mixed.current() || !confirmation.current() || retainedCadClaim.current ||
      options.unitScaleOverride!==undefined || options.centerToOrigin) return;
    const layers=new Set(options.includeLayers);
    if(layers.size!==mixed.summary.layers.length || mixed.summary.layers.some(l=>!layers.has(l.name))) return;
    const {parsedDoc,fileName}=state, {review}=confirmation;
    if(review.counts.LINE!==mixed.summary.counts.LINE || review.counts.ARC!==mixed.summary.counts.ARC ||
      review.counts.TEXT!==mixed.summary.counts.TEXT) return;
    const claim={};
    const current=()=>retainedCadClaim.current===claim && mixed.current() && confirmation.current();
    retainedCadClaim.current=claim;
    setCadImportModalState(prev=>prev?.mixedCalibration===mixed ? {...prev,mixedCalibrationBusy:true,conversionProblem:undefined} : prev);
    try {
      const success=await mixed.session.adopt(review.receipt,result=>{
        if(!current() || result.stats.scaleApplied!==review.metresPerRawUnit || result.meshes.length ||
          result.curves.length!==review.counts.LINE+review.counts.ARC || result.annotations.length!==review.counts.TEXT)
          return false;
        return publishCadImport(result,{parsedDoc,fileName,options,sheetFileClaim:state.sheetFileClaim,measure:{kind:"mixed",
          rawLength:review.rawLength,knownMetres:review.knownMetres,metresPerRawUnit:review.metresPerRawUnit}});
      });
      if(!success && current()) throw Error("CAD_MIXED_NOT_COMMITTED");
    }catch{
      if(!current()) return;
      const problem=rhinoOptionsRef.current.appearance.language==="zh-CN"
        ? "混合校准未提交，工程未修改。请重新打开 DXF 核验并导入。"
        : "Calibrated import was not committed. The document is unchanged. Reopen the DXF to review and import.";
      setCadImportModalState(prev=>prev?.mixedCalibration===mixed ? {...prev,conversionProblem:problem} : prev);
      log("error",problem);
    }finally{
      if(retainedCadClaim.current===claim){
        retainedCadClaim.current=null;
        setCadImportModalState(prev=>prev?.mixedCalibration===mixed ? {...prev,mixedCalibrationBusy:false} : prev);
      }
    }
  },[cadImportModalState,log,publishCadImport]);

  const handleExportCad = useCallback(
    async (selectedOnly = false, currentLayerOnly = false) => {
      if (documentStore.getSnapshot().cadLineReferences.length) {
        log("error", retainedExportNotice(rhinoOptionsRef.current.appearance.language === "zh-CN"));
        return;
      }
      const issue = dxfExportIssue(!!exactRegistry.current);
      if (issue) { log("error", issue); return; }
      const pick = cadAnnotationPick.current;
      const selectedAnnotationIds = selectedOnly && pick && pick.rows === annotationsRef.current &&
        pick.meshes === selectedMeshIdsRef.current && pick.curves === selectedCurveIdsRef.current
        ? pick.ids : new Set<string>();
      const selectedRows = annotationsRef.current.filter(a => selectedAnnotationIds.has(a.id));
      if (selectedRows.length !== selectedAnnotationIds.size ||
          selectedRows.some(a => a.kind !== "text" && a.kind !== "dot")) {
        log("error", "ExportCAD: reselect unique text or point annotations only."); return;
      }
      const scope = dxfScope(sceneMeshesRef.current, sceneCurvesRef.current, deletedMeshIdsRef.current,
        selectedMeshIdsRef.current, selectedCurveIdsRef.current, selectedOnly ? "selected" : "all",
        selectedOnly ? hiddenMeshIdsRef.current : [], lockedMeshIdsRef.current,
        [...hiddenCurveIdsRef.current, ...lockedCurveIdsRef.current]);
      const layer = activeLayerRef.current;
      const data = currentLayerOnly
        ? dxfLayerScope(layer, scope?.meshes ?? [], scope?.curves ?? [], annotationsRef.current)
        : { meshes:scope?.meshes ?? [], curves:scope?.curves ?? [], annotations:annotationsRef.current };
      if (!data) {
        log("error", `ExportCAD: no exportable document objects on current layer “${layer}”.`); return;
      }
      if (!(data.meshes.length || data.curves.length || (selectedOnly ? selectedRows : data.annotations).length)) {
        log("error", "ExportCAD: no matching document geometry. Bake previews first."); return;
      }
      // Reject document, visibility or applicable selection changes during a cold load.
      const sources = () => [
        documentStore.session, documentStore.revision, sceneMeshesRef.current, sceneCurvesRef.current,
        annotationsRef.current, layersRef.current, deletedMeshIdsRef.current,
        hiddenMeshIdsRef.current, lockedMeshIdsRef.current, hiddenCurveIdsRef.current, lockedCurveIdsRef.current,
        currentLayerOnly && activeLayerRef.current, selectedOnly && selectedMeshIdsRef.current,
        selectedOnly && selectedCurveIdsRef.current, selectedOnly && cadAnnotationPick.current,
      ];
      const before = sources();
      let dxf: string;
      try {
        const { exportSceneToDxf } = await import("./cad/tomoCad");
        const stale = dxfExportIssue(!!exactRegistry.current, sources().some((value, i) => value !== before[i]));
        if (stale) { log("error", stale); return; }
        dxf = exportSceneToDxf(
          {
            ...data,
            layers: layersRef.current.filter(l => !currentLayerOnly || l.name === layer)
              .map((l) => ({ name: l.name, color: l.color })),
          },
          {
            selectedOnly,
            selectedAnnotationIds,
            selectedMeshIds: new Set(selectedMeshIdsRef.current),
            selectedCurveIds: new Set(selectedCurveIdsRef.current),
          },
        );
      } catch (error) {
        log("error", `ExportCAD: ${error instanceof Error ? error.message : String(error)}`);
        return;
      }
      const blob = new Blob([dxf], { type: "text/plain;charset=utf-8" });
      const url = URL.createObjectURL(blob);
      const anchor = document.createElement("a");
      anchor.href = url;
      anchor.download = "tomo3d-export.dxf";
      anchor.click();
      URL.revokeObjectURL(url);
      log("result", `ExportCAD: exported ${currentLayerOnly ? "layer " + layer : selectedOnly ? "document selection" : "document without previews"} DXF (${dxf.length} bytes).`);
    },
    [log],
  );

  /* Wave SKP-4: SketchUp (.skp) import. The openskp-backed reader loads only
     through the dynamic import below, so neither `openskp` nor `skpExchange`
     enters the entry chunk. A new import aborts the previous one, and the
     session/marker guard discards a result that finishes after the document
     changed underneath it. Merge is one checkpoint + one commit update
     (mirroring handleConfirmCadImport), i.e. a single Undo step. */
  const openSkpFile = useCallback(
    async (file: File) => {
      skpAbortRef.current?.abort();
      const controller = new AbortController();
      skpAbortRef.current = controller;
      const docSession = documentStore.session;
      const docMarker = documentStore.marker;
      let rawResult: Awaited<ReturnType<typeof import("./cad/readSkp").readSkp>>;
      try {
        const buffer = await file.arrayBuffer();
        const { readSkp } = await import("./cad/readSkp");
        rawResult = await readSkp(buffer, controller.signal, { preserveComponentGroups: true });
      } catch (error) {
        if (controller.signal.aborted) return;
        log("error", "ImportSKP: " + (error instanceof Error ? error.message : String(error)));
        return;
      }
      if (controller.signal.aborted || documentStore.session !== docSession || documentStore.marker !== docMarker) {
        log("info", "ImportSKP: discarded stale import after document changed.");
        return;
      }
      try {
        const existingMeshes = allMeshesNow();
        /* allocateCadIds takes the CAD batch shape; SKP layers/annotations/
           stats are adapted to it (allocation only rekeys meshes/curves). */
        const toHex = (c: [number, number, number]) =>
          "#" + c.map((v) => Math.max(0, Math.min(255, Math.round(v))).toString(16).padStart(2, "0")).join("");
        const res = allocateCadIds(
          {
            curves: rawResult.curves,
            meshes: rawResult.meshes,
            annotations: [],
            layers: rawResult.layers.map((l) => ({
              name: l.name,
              aciColor: 0,
              rgb: l.color,
              colorHex: toHex(l.color),
              visible: l.visible,
              frozen: false,
              locked: false,
              linetype: "Continuous",
              entityCount: 0,
            })),
            originOffset: [0, 0, 0],
            stats: {
              curves: rawResult.stats.curves,
              meshes: rawResult.stats.meshes,
              annotations: 0,
              layers: rawResult.stats.layers,
              scaleApplied: 1,
            },
            warnings: rawResult.warnings,
          },
          [
            ...existingMeshes.map(m => m.id), ...deletedMeshIdsRef.current,
            ...sceneCurvesRef.current.map(c => c.id), ...annotationsRef.current.map(a => a.id),
            ...groupsRef.current.flatMap(g => g.ids),
            ...blockInstancesRef.current.flatMap(b => [b.id, ...b.objectIds]),
          ],
        );
        const mergedLayers = [...layersRef.current];
        for (const skpLayer of rawResult.layers) {
          const name = skpLayer.name || "Layer0";
          if (!mergedLayers.some((l) => l.name.toLowerCase() === name.toLowerCase())) {
            mergedLayers.push({ name, color: skpLayer.color });
          }
        }
        const arrival = importArrival(res, mergedLayers);
        const importedGroups = skpGroups(res, rawResult.owners, groupsRef.current);
        commit({
          ...(importedGroups.length ? { groups: [...groupsRef.current, ...importedGroups] } : {}),
          layers: mergedLayers,
          sceneMeshes: [...sceneMeshesRef.current, ...res.meshes],
          sceneCurves: [...sceneCurvesRef.current, ...res.curves],
          selectedMeshIds: arrival.selectedMeshIds,
          selectedCurveIds: arrival.selectedCurveIds,
        });
        if (skpAbortRef.current === controller) skpAbortRef.current = null;
        if (selectedMeshIdsRef.current !== arrival.selectedMeshIds) return;
        finishImport(arrival);
        const zh = rhinoOptionsRef.current.appearance.language === "zh-CN";
        const count = arrival.selectedMeshIds.length + arrival.selectedCurveIds.length;
        const hint = count
          ? zh ? `SelLast 可重选本批 ${count} 个对象。` : `SelLast: ${count} selectable objects.`
          : zh ? "请检查隐藏或锁定的图层。" : "Check hidden or locked layers.";
        log(
          "result",
          zh
            ? `ImportSKP：已导入 ${rawResult.stats.meshes} 个网格、${rawResult.stats.curves} 条曲线，来自 ${rawResult.stats.layers} 个 SketchUp 标签（${rawResult.version}）。${hint}`
            : `ImportSKP: imported ${rawResult.stats.meshes} mesh(es), ${rawResult.stats.curves} curve(s) across ${rawResult.stats.layers} SketchUp tag(s) (${rawResult.version}). ${hint}`,
        );
        if (rawResult.skipped.length > 0) {
          log(
            "info",
            zh
              ? `ImportSKP：${rawResult.skippedCount ?? rawResult.skipped.length} 条跳过记录：${rawResult.skipped.slice(0, 3).map((s) => s.name + ' (' + s.reason + ')').join('；')}`
              : `ImportSKP: ${rawResult.skippedCount ?? rawResult.skipped.length} skip notice(s): ${rawResult.skipped.slice(0, 3).map((s) => s.name + ' (' + s.reason + ')').join('; ')}`,
          );
        }
      } catch (error) {
        log("error", "ImportSKP: " + (error instanceof Error ? error.message : String(error)));
      }
    },
    [allMeshesNow, commit, documentStore, finishImport, log],
  );

  /* Wave SKP-4: SketchUp (.skp) export, mirroring handleExportCad's scope and
     stale-document guard. Exact B-Rep solids refuse to export as triangle
     meshes unless the caller explicitly opted into TessellateExact. */
  const handleExportSkp = useCallback(
    async (opts?: { format?: "vff" | "2017"; selectedOnly?: boolean; tessellateExact?: boolean }) => {
      if (documentStore.getSnapshot().cadLineReferences.length) {
        log("error", retainedExportNotice(rhinoOptionsRef.current.appearance.language === "zh-CN"));
        return;
      }
      const hasExactBrep = !!exactRegistry.current;
      if (hasExactBrep && !opts?.tessellateExact) {
        log("error", "ExportSKP: exact B-Rep solids require TessellateExact=Yes before exporting to SketchUp triangle meshes.");
        return;
      }
      const scope = dxfScope(sceneMeshesRef.current, sceneCurvesRef.current, deletedMeshIdsRef.current,
        selectedMeshIdsRef.current, selectedCurveIdsRef.current, opts?.selectedOnly ? "selected" : "all",
        opts?.selectedOnly ? hiddenMeshIdsRef.current : [], lockedMeshIdsRef.current,
        [...hiddenCurveIdsRef.current, ...lockedCurveIdsRef.current]);
      const meshes = scope?.meshes ?? [];
      const curves = scope?.curves ?? [];
      if (meshes.length === 0 && curves.length === 0) {
        log("error", "ExportSKP: no exportable document geometry. Bake previews first.");
        return;
      }
      const docSession = documentStore.session;
      const docRevision = documentStore.revision;
      let skpBytes: Uint8Array;
      try {
        const { exportSceneToSkpLazy } = await import("./cad/readSkp");
        if (documentStore.session !== docSession || documentStore.revision !== docRevision) {
          log("error", "ExportSKP: document changed. Retry the export.");
          return;
        }
        skpBytes = await exportSceneToSkpLazy(
          {
            meshes,
            curves,
            layers: layersRef.current.map((l) => ({ name: l.name, color: l.color })),
            hasExactBrep,
          },
          {
            format: opts?.format,
            tessellateExact: opts?.tessellateExact,
            /* dxfScope already applied the selection; forward the id sets so
               the writer's own selectedOnly filter keeps the same meshes. */
            selectedOnly: opts?.selectedOnly,
            ...(opts?.selectedOnly
              ? {
                  selectedMeshIds: new Set(selectedMeshIdsRef.current),
                  selectedCurveIds: new Set(selectedCurveIdsRef.current),
                }
              : {}),
          },
        );
        if (documentStore.session !== docSession || documentStore.revision !== docRevision) {
          log("error", "ExportSKP: document changed. Retry the export.");
          return;
        }
      } catch (error) {
        const msg = error instanceof Error ? error.message : String(error);
        log("error", msg.startsWith("ExportSKP:") ? msg : `ExportSKP: ${msg}`);
        return;
      }
      const blob = new Blob([skpBytes.slice()], { type: "application/octet-stream" });
      const url = URL.createObjectURL(blob);
      const anchor = document.createElement("a");
      anchor.href = url;
      anchor.download = "tomo3d-export.skp";
      anchor.click();
      URL.revokeObjectURL(url);
      log("result", `ExportSKP: exported ${opts?.format === "2017" ? "SketchUp 2017" : "SketchUp 2021+ VFF"} (${skpBytes.byteLength} bytes).`);
    },
    [log],
  );

  const applyLayerIsolation = useCallback((targets: ReadonlySet<string>) => {
    const zh = rhinoOptionsRef.current.appearance.language === "zh-CN";
    if (isolateRestoreRef.current) {
      log("info", zh ? "请先用 Unisolate 退出对象隔离。" : "Exit object isolation with Unisolate first.");
      return;
    }
    const session=documentStore.session;
    const candidate=layerIsolationRef.current;
    const prev=candidate?.session === session ? candidate : undefined;
    const meshes=allMeshesNow(), curves=sceneCurvesRef.current;
    const current={meshIds:hiddenMeshIdsRef.current,curveIds:hiddenCurveIdsRef.current};
    const existing=prev ? releaseLayerIsolation(current,prev) : current;
    if (!meshes.some(m=>targets.has(m.layer || "Default") && !existing.meshIds.includes(m.id)) &&
        !curves.some(c=>c.id && targets.has(c.layer || "Default") && !existing.curveIds.includes(c.id))) {
      log("info", zh ? "所选图层没有可隔离的可见对象。请先显示所需对象。" : "No visible objects on those layers. Show objects before isolating.");
      return;
    }
    const {hidden,owned}=stageLayerIsolation(current,{
      meshIds:meshes.filter(m=>!targets.has(m.layer || "Default")).map(m=>m.id),
      curveIds:curves.filter(c=>c.id && !targets.has(c.layer || "Default")).map(c=>c.id!),
    },prev);
    const same = (a:readonly string[],b:readonly string[]) => a.length===b.length && a.every((id,i)=>id===b[i]);
    if (prev && same(prev.meshIds,owned.meshIds) && same(prev.curveIds,owned.curveIds) &&
        same(current.meshIds,hidden.meshIds) && same(current.curveIds,hidden.curveIds)) return;
    commit({hiddenMeshIds:hidden.meshIds,hiddenCurveIds:hidden.curveIds,layerIsolation:{session,...owned}});
    log("result",`LayIso: isolated layer(s) ${[...targets].join(", ")}.`);
  },[allMeshesNow,commit,documentStore,log]);

  const handleIsolateLayer = useCallback((layerName:string) => {
    applyLayerIsolation(new Set([layerName]));
  },[applyLayerIsolation]);

  const openReferenceImages = useCallback(() => {
    setLayoutMode(previous => previous === "blueprint" ? "split" : previous);
    setReferencesOpen(true);
  }, []);

  const focusReferenceInView = useCallback((image: ReferenceImage, updateCplane = true) => {
    if (updateCplane) {
      const cplane = cplaneForReference(image);
      cplaneRef.current = cplane;
      setCplane(cplane);
    }
    setViewportLayout("single");
    setCameraPreset(image.plane);
    setFocusReference(previous => ({ seq: (previous?.seq ?? 0) + 1, image }));
  }, []);

  const importReferenceImage = useCallback(async (file: File) => {
    const epoch = referenceEpochRef.current;
    try {
      const { loadReferenceImageFile, sanitizeReferenceImages } = await import("./core/referenceImage");
      const plane = cameraPreset === "front" || cameraPreset === "right" ? cameraPreset : "top";
      const image = { ...(await loadReferenceImageFile(file, plane)), opacity: 0.65 };
      if (epoch !== referenceEpochRef.current) return;
      const next = [...referenceImagesRef.current, image];
      const valid = sanitizeReferenceImages(next);
      if (valid?.length !== next.length) {
        throw new Error(lang === "zh-CN" ? "每个工程最多 8 张、总计 24 MiB。请移除旧图或缩小图片。" : "A project can hold up to 8 images and 24 MiB total. Remove or downsize images.");
      }
      commit({referenceImages:next});
      openReferenceImages();
      setActiveReferenceId(image.id);
      focusReferenceInView(image);
      log("result", lang === "zh-CN" ? `已导入底图：${image.name}` : `Reference added: ${image.name}`);
    } catch (error) {
      if (epoch === referenceEpochRef.current) log("error", error instanceof Error ? error.message : String(error));
    }
  }, [cameraPreset, commit, focusReferenceInView, lang, log, openReferenceImages]);

  // Only a recognized native header claims the file. TOMO stays on its original route.
  const tryNative3dm = useCallback(
    async (file: File): Promise<boolean> => {
      try {
        const session = documentStore.session, revision = documentStore.revision;
        if (/\.3dm$/i.test(file.name) && file.size >= 40) {
          const prefix = await file.slice(0,40).arrayBuffer();
          if (new TextDecoder().decode(prefix).startsWith("3D Geometry File Format") && new DataView(prefix).getUint32(32,true) === 1) {
            try {
              if (file.size > 16 * 1024 * 1024) throw Error("16 MiB limit");
              const check = () => {
                if (exactRegistry.current) throw Error("Use a non-B-Rep project to import Rhino meshes and curves.");
                if (documentStore.session !== session || revision !== documentStore.revision ||
                    interactiveSessionRef.current || groupEditCtxRef.current)
                  throw Error("Document changed or editing active");
              };
              check();
              const { readNative, summarizeNative3dmSkips } = await import("./app/readNative");
              const plan = await readNative(new Uint8Array(await file.arrayBuffer()));
              check();
              const { meshes, curves } = plan.candidate;
              const existing = new Set([...allMeshesNow(), ...sceneCurvesRef.current, ...sceneMeshesRef.current].map(o=>o.id));
              const names = new Set<string>();
              for (const obj of [...meshes,...curves]) {
                if (!obj.id || existing.has(obj.id)) throw Error("Duplicate object ID");
                names.add(obj.layer || "Default");
              }
              const layers = [...layersRef.current];
              for (const name of names) {
                const current = layers.find(l=>l.name===name);
                if (current?.layerHidden || current?.layerLocked) {
                  const both = current.layerHidden && current.layerLocked;
                  const state = both ? "已隐藏且已锁定" : current.layerHidden ? "已隐藏" : "已锁定";
                  const action = both ? "显示并解锁" : current.layerHidden ? "显示" : "解锁";
                  const remedy = both ? "Show and unlock" : current.layerHidden ? "Show" : "Unlock";
                  throw Error(`目标图层「${name}」${state}，请${action}后重试。 / ${remedy} destination layer “${name}” and retry.`);
                }
                if (!current) layers.push({name,color:[170,175,182]});
              }
              const omissions = plan.skipped.length ?
                `Skipped ${plan.skipped.length} source object(s) / 跳过 ${plan.skipped.length} 个源对象：${summarizeNative3dmSkips(plan.skipped)}` : "";
              if (!window.confirm("Rhino 3DM · Line, Polyline and Mesh only / 仅导入直线、折线、网格与图层名称。"+
                  "\nMesh: "+meshes.length+" · Line/Polyline: "+curves.length+" · Scale to metres: "+plan.metresPerUnit+
                  "\nQuads triangulated, normals rebuilt. No appearance, metadata or view settings. Add to this project?"+
                  "\n四边面转三角面，重算法线；不含外观、元数据或视图。确认添加？"+
                  (omissions ? "\n\n"+omissions : ""))) {
                log("info","Native 3DM: cancelled.");
                return true;
              }
              check();
              const arrival = importArrival({ meshes, curves, annotations: [] }, layers);
              commit({layers,sceneMeshes:[...sceneMeshesRef.current,...meshes],sceneCurves:[...sceneCurvesRef.current,...curves],
                selectedMeshIds:arrival.selectedMeshIds,selectedCurveIds:arrival.selectedCurveIds});
              if (selectedMeshIdsRef.current !== arrival.selectedMeshIds)
                throw Error("Document did not accept the import");
              finishImport(arrival);
              if (omissions) log("info",`Native 3DM: ${omissions}`);
              const count = arrival.selectedMeshIds.length + arrival.selectedCurveIds.length;
              log("result",`Native 3DM: added ${meshes.length} mesh(es), ${curves.length} curve(s), ${names.size} layer(s) used. SelLast: ${count} selectable imported objects.`);
            } catch (e) {
              log("error", "Native 3DM: nothing imported. "+(e instanceof Error ? e.message : "Read error"));
            }
            return true;
          }
        }
        return false;
      } catch {
        log("error", `Import: failed to read ${file.name}.`);
        return true;
      }
    },
    [allMeshesNow, commit, finishImport, log, documentStore],
  );

  const [beginOpen] = useState(() => {
    const start = createOpenGate(() => ({
      session: documentStore.session, revision: documentStore.revision, graph: graphRef.current,
    }));
    return () => {
      if(__NATIVE_3DM_BOX_DEV__)nativeBoxOpenIntent.current++;
      if (interactiveSessionRef.current?.facePlane) cancelInteractiveSession();
      // An incoming file draft cannot outlive navigation or a fresh Open/New.
      drawingSheetFiles.invalidate();
      closeCadImport();
      return start();
    };
  });

  // Return false only for plain non-project JSON in the shared importer.
  async function routeProjectFile(ticket: OpenTicket, file: File, allowCad = false) {
    const read = await readOpenFile(ticket, file, allowCad);
    if (!ticket.current() || read.kind === "superseded") return true;
    if (read.kind === "error") {
      log("error", `Open: ${read.message}`);
      setStatus(`Open failed: ${read.message}`);
      return true;
    }
    if (read.kind === "cad") return false;
    await applyTomo3DProject(ticket, read.payload, file.name);
    return true;
  }

  const onImportFile = useCallback(
    async (e: ChangeEvent<HTMLInputElement>) => {
      const file = e.target.files?.[0];
      e.target.value = "";
      if (!file) return;
      if (/\.(jpe?g|png)$/i.test(file.name)) {
        await importReferenceImage(file);
        return;
      }
      /* Q-23B: Grasshopper files picked through the shared Import picker
         load into the Blueprint editor instead of the CAD importer. */
      if (/\.(gh|ghx)$/i.test(file.name)) {
        await importGrasshopperFile(file);
        return;
      }
      /* Q-16B: a project file picked through the shared Import picker
         (File > Open routes here) restores the full document. Plain .json
         that is not a project (e.g. glTF) falls through to CAD import. */
      const ticket = /\.json$/i.test(file.name) ? beginOpen() : undefined;
      if (ticket && await routeProjectFile(ticket, file, true)) return;
      /* Wave C-1I: native CAD files open the layer picker dialog. */
      if (/\.(dxf|dwg)$/i.test(file.name)) {
        await openCadFile(file);
        return;
      }
      /* Wave SKP-4: SketchUp files import straight into the scene. */
      if (/\.skp$/i.test(file.name)) {
        await openSkpFile(file);
        return;
      }
      try {
        if (/\.3dm$/i.test(file.name) && await tryNative3dm(file)) return;
        const bytes = new Uint8Array(await file.arrayBuffer());
        if (ticket && !ticket.unchanged()) return;
        let result: { meshes: TriMeshData[]; curves: CurveData[] };
        try {
          const { importCadFileBytes } = await import("./core/geometry/cadIoImport");
          if (ticket && !ticket.unchanged()) return;
          result = importCadFileBytes(file.name, bytes);
        } catch (err) {
          if (ticket && !ticket.current()) return;
          if (/\.(step|stp|iges|igs)$/i.test(file.name)) {
            log(
              "error",
              `Import: could not parse ${file.name} in the browser preview. STEP/IGES import needs the Tauri desktop app.`,
            );
          } else {
            log(
              "error",
              `Import: ${err instanceof Error ? err.message : `failed to parse ${file.name}.`}`,
            );
          }
          return;
        }
        if (result.meshes.length === 0 && result.curves.length === 0) {
          log(
            "error",
            `Import: no geometry found in ${file.name}. Supported browser formats: .obj/.stl/.ply/.dxf/.gltf/.glb/.svg/.off/.3dm [Rhino: Line, Polyline, Mesh only / 直线、折线、网格；${tomo3dmLabel}] (STEP/IGES needs the Tauri desktop app).`,
          );
          return;
        }
        const stem = file.name.replace(/\.[^.]*$/, "");
        for (const mesh of result.meshes) {
          if (!mesh.name) mesh.name = stem || "imported";
        }
        handleImportedGeometry(result, file.name);
      } catch {
        if (ticket && !ticket.current()) return;
        log("error", `Import: failed to read ${file.name}.`);
      }
    },
    /* Q-16B: applyTomo3DProject is declared below (stable useCallback) —
       intentionally omitted here so the deps array is not evaluated before it. */
    [beginOpen, handleImportedGeometry, importGrasshopperFile, importReferenceImage, log, openCadFile, openSkpFile, tryNative3dm],
  );

  /* Q-10B: CAD files dropped onto the 3D viewport — routed through the same
     lazy cadIoImport parser as the file-upload handler above. */
  const onImportDroppedFiles = useCallback(
    async (files: File[], originalCount?: number) => {
      const dropped = files ?? [];
      if (dropped.length === 0) return;
      const ticket = dropped.some(file => /\.json$/i.test(file.name)) ? beginOpen() : undefined;
      if (dropped.length === 1 && (originalCount ?? 1) === 1 &&
          /\.3dm$/i.test(dropped[0].name) && await tryNative3dm(dropped[0])) return;
      let importCadFileBytes: typeof import("./core/geometry/cadIoImport").importCadFileBytes;
      try {
        ({ importCadFileBytes } = await import("./core/geometry/cadIoImport"));
      } catch {
        if (ticket && !ticket.current()) return;
        log("error", "Import: CAD importer failed to load.");
        return;
      }
      for (const file of dropped) {
        if (ticket && !ticket.current()) return;
        try {
          if (/\.(jpe?g|png)$/i.test(file.name)) {
            await importReferenceImage(file);
            continue;
          }
          /* Q-23B: dropped Grasshopper files load into the Blueprint editor. */
          if (/\.(gh|ghx)$/i.test(file.name)) {
            await importGrasshopperFile(file);
            continue;
          }
          /* Wave C-1I: native CAD files open the layer picker dialog. */
          if (/\.(dxf|dwg)$/i.test(file.name)) {
            await openCadFile(file);
            continue;
          }
          /* Wave SKP-4: dropped SketchUp files import straight into the scene. */
          if (/\.skp$/i.test(file.name)) {
            await openSkpFile(file);
            continue;
          }
          /* Q-16B: dropped project files restore the full document. */
          if (ticket && /\.json$/i.test(file.name) && await routeProjectFile(ticket, file, true)) continue;
          const bytes = new Uint8Array(await file.arrayBuffer());
          if (ticket && !ticket.current()) return;
          const result = importCadFileBytes(file.name, bytes);
          if (result.meshes.length === 0 && result.curves.length === 0) {
            log(
              "error",
              `Import: no geometry found in dropped file ${file.name}. Supported formats: .obj/.stl/.ply/.dxf/.gltf/.glb/.svg/.off/.3dm [${tomo3dmLabel}].`,
            );
            continue;
          }
          const stem = file.name.replace(/\.[^.]*$/, "");
          for (const mesh of result.meshes) {
            if (!mesh.name) mesh.name = stem || "imported";
          }
          handleImportedGeometry(result, file.name);
        } catch (err) {
          if (ticket && !ticket.current()) return;
          log(
            "error",
            `Import: ${err instanceof Error ? err.message : `failed to parse dropped file ${file.name}.`}`,
          );
        }
      }
    },
    /* Q-16B: applyTomo3DProject declared below (stable useCallback) —
       see the matching note on onImportFile. */
    [beginOpen, handleImportedGeometry, importGrasshopperFile, importReferenceImage, log, openCadFile, openSkpFile, tryNative3dm],
  );

  /* ---------------- Q-16B: .tomo3d.json project Save / Open ----------------
     The serializer/deserializer module is lazy-loaded with `import()` here
     (and in the file-picker intercepts below) so its code stays out of the
     entry chunk. Save writes the full document — scene meshes/curves
     (Blueprint results are derived from the graph on open, so they are not
     duplicated into the file), layers, graph, annotations, layout sheet,
     named views, CPlane, lights, display mode and options — as a v2
     `.tomo3d.json` download (web mode; also works in the Tauri webview). */
  const refuseSaveDuringExplicitEdit = useCallback(() => {
    if (exactEditSubmitting()) {
      log("info", rhinoOptionsRef.current.appearance.language === "zh-CN"
        ? "保存：精确推拉正在完成，请完成后再保存。"
        : "Save: Exact resize is still finishing. Try Save again after it completes.");
      return true;
    }
    const edit = [...pendingExplicitEdits.current].find(job => !job.cancelled && job.session === documentStore.session);
    if (!edit) return false;
    log("info", rhinoOptionsRef.current.appearance.language === "zh-CN"
      ? `保存：${edit.name} 正在完成，请完成后再保存。`
      : `Save: ${edit.name} is still finishing. Try Save again after it completes.`);
    return true;
  }, [documentStore, exactEditSubmitting, log]);

  const cancelPendingExplicitEdits = useCallback(() => {
    for (const edit of pendingExplicitEdits.current)
      if (edit.session === documentStore.session) edit.cancelled = true;
  }, [documentStore]);

  const readCurrentSaveProject = (snapshot:ReturnType<typeof documentStore.getSnapshot>, projectName:string) => ({
          ...snapshot.exactRegistry?.projectBodies(),
          ...(snapshot.cadLineReferences.length ? {cadLineReferences:snapshot.cadLineReferences} : {}),
          name: projectName,
          meshes: snapshot.sceneMeshes,
          curves: snapshot.sceneCurves,
          layers: layersRef.current,
          activeLayer: activeLayerRef.current,
          blueprint: graphRef.current,
          commentGroups: pendingCommentGroupsRef.current,
          annotations: annotationsRef.current,
          layoutSheet: layoutSheetRef.current,
          namedViews: namedViewsRef.current,
          cplane: cplaneRef.current,
          lights: sceneLightsRef.current,
          displayMode: displayModeRef.current,
          options: optionsWithModelUnits(rhinoOptionsRef.current,snapshot.modelUnits),
          referenceImages: referenceImagesRef.current,
          subdCages: Array.from(subdCagesRef.current, ([meshId, cage]) => ({ meshId, cage })),
          hiddenMeshIds: hiddenMeshIdsRef.current,
          hiddenCurveIds: hiddenCurveIdsRef.current,
          lockedMeshIds: lockedMeshIdsRef.current,
          lockedCurveIds: lockedCurveIdsRef.current,
          archPropsMap: archPropsMapRef.current,
          groups: groupsRef.current,
          blocks: blocksRef.current,
          blockInstances: blockInstancesRef.current,
          historyLinks: [...historyLinksRef.current],
          sunStudy: sunStudyStateRef.current,
          layerStates: savedLayerStatesRef.current,
  });

  const saveTomo3DProject = useCallback(
    async (asName?: string): Promise<boolean> => {
      if (refuseSaveDuringExplicitEdit()) return false;
      const session = documentStore.session;
      try {
        const { serializeTomo3DProjectStrict, tomo3DProjectFileName } =
          await import("./core/projectIO");
        const rectangleCodec=documentStore.session===session && documentStore.getSnapshot().sketchRectangleOwners.length
          ? await import("./core/sketchRectangleProject") : undefined;
        if (documentStore.session !== session) {
          log("info", rhinoOptionsRef.current.appearance.language === "zh-CN"
            ? "保存：工程已切换。请在当前工程重新执行保存。"
            : "Save: the project changed. Save again from the current project.");
          return false;
        }
        if (refuseSaveDuringExplicitEdit()) return false;
        const projectName =
          asName?.trim() || graphRef.current.name?.trim() || projectNameRef.current || "Untitled";
        const snapshot=documentStore.getSnapshot();
        const project = readCurrentSaveProject(snapshot, projectName);
        if (snapshot.sketchRectangleOwners.length && !rectangleCodec)
          throw Error("Rectangle ownership changed during Save. Try Save again.");
        const text=snapshot.sketchRectangleOwners.length
          ? rectangleCodec!.serializeSketchRectangleProject(project,snapshot.sketchRectangleOwners)
          : serializeTomo3DProjectStrict(project);
        const filename = tomo3DProjectFileName(projectName);
        try {
          const blob = new Blob([text], { type: "application/json" });
          const url = URL.createObjectURL(blob);
          const anchor = document.createElement("a");
          anchor.href = url;
          anchor.download = filename;
          document.body.appendChild(anchor);
          anchor.click();
          anchor.remove();
          URL.revokeObjectURL(url);
        } catch {
          log("error", `Save: browser download failed for ${filename}.`);
          return false;
        }
        projectNameRef.current = projectName;
        log(
          "result",
          `Download started for “${projectName}” (${filename}) — ${sceneMeshesRef.current.length} scene meshes, ` +
            `${sceneCurvesRef.current.length} curves, ${graphRef.current.nodes.length} blueprint nodes.`,
        );
        setStatus(`Download started for “${projectName}” (${filename}).`);
        return true;
      } catch (e) {
        log("error", `Save: ${e instanceof Error ? e.message : String(e)}`);
        return false;
      }
    },
    [documentStore, log, refuseSaveDuringExplicitEdit],
  );

  /** Restore only the latest validated file or built-in example. */
  // Some durable project metadata does not create an undo entry. A browser
  // download is not proof that the user kept the file either, so guard
  // replacement conservatively rather than claiming to detect dirty state.
  const hasProjectWork = useCallback(() => Boolean(
    graphRef.current !== EMPTY_GRAPH || layersRef.current !== DEFAULT_LAYERS ||
    documentStore.hasHistory || exactRegistry.current || documentStore.getSnapshot().cadLineReferences.length ||
    sceneMeshesRef.current.length || sceneCurvesRef.current.length || groupsRef.current.length ||
    layoutSheetRef.current !== blankLayoutSheet || annotationsRef.current.length || blocksRef.current.length || sceneLightsRef.current.length ||
    referenceImagesRef.current.length || interactiveSessionRef.current || cplaneRef.current !== WORLD_TOP_CPLANE ||
    historyLinksRef.current.size || (pendingCommentGroupsRef.current?.length ?? 0) || namedViewsRef.current.length ||
    savedLayerStatesRef.current.length || clippingSectionsRef.current.length
  ), [blankLayoutSheet, documentStore, exactRegistry, sceneCurvesRef, sceneMeshesRef]);

  const applyTomo3DProject = useCallback(
    async (ticket: OpenTicket, payload: OpenProjectPayload, sourceName?: string, creating = false): Promise<boolean> => {
      let p=payload.project;
      const migrated=payload.kind==="legacy" && payload.migratedFromV1;
      const canReplace = () => {
        if (!ticket.current()) return false;
        if (ticket.unchanged()) return true;
        log("error", "Open: document changed during loading. Reopen the file to replace it.");
        return false;
      };
      if (!canReplace()) return false;
      if (p.cadLineReferences?.length && !retainedDxfReady) {
        log("error", "Open: this build cannot display retained DXF references. The current project was not changed.");
        return false;
      }
      let restored: typeof exactRegistry.current = null;
      if (p.exactBodies || p.canonicalBodies) {
        try {
          const { restoreExact } = await import("./app/rhino/prismPilot");
          if (!canReplace()) return false;
          const loaded = await restoreExact(p,()=>ticket.current() && ticket.unchanged());
          if (!canReplace()) return false;
          restored=loaded.registry;
          p={...p,meshes:loaded.meshes};
        } catch (error) {
          if (ticket.current()) log("error","Open: "+(error instanceof Error ? error.message : String(error)));
          return false;
        }
      }
      // Validate and rebuild before touching the live document. Strip file-only
      // aliases so future changes cannot be shadowed by an old memberIds array.
      const nextBlockInstances = (p.blockInstances ?? []).map(({id,blockName,insertion,scale,angleDeg,objectIds}) =>
        ({id,blockName,insertion,scale,angleDeg,objectIds}));
      try { blockMemberIndex(nextBlockInstances); }
      catch (error) {
        log("error","Open: " + (error instanceof Error ? error.message : String(error)));
        return false;
      }
      // Only a complete, still-current user file may ask to replace work.
      // Internal examples and New have their own entry-point policies.
      if (!canReplace()) return false;
      if (!creating && sourceName !== undefined && hasProjectWork() && !window.confirm(lang === "zh-CN"
        ? "替换当前工程？任何未保存的修改都会丢失。"
        : "Replace the current project? Any unsaved changes will be lost.")) return false;
      if (!canReplace()) return false;
      const example = !creating && sourceName === undefined;
      const cutaway = example ? p.layerStates?.find(s => s.name === "Cutaway") : undefined;
      const off = new Set(cutaway?.layers.filter(l => !l.visible).map(l => l.name));
      // Compute legacy reference-only alignment before publishing the new drawing.
      const focusImage = !p.meshes.length && !p.curves.length
        ? firstVisibleReference(p.referenceImages ?? []) : undefined;
      const patch:Partial<DocSnapshot> = {
        graph: p.blueprint,
        modelUnits: p.options?.units ?? DEFAULT_RHINO_OPTIONS.units,
        cplane: focusImage ? cplaneForReference(focusImage) : p.cplane ?? WORLD_TOP_CPLANE,
        layoutSheet: p.layoutSheet ?? blankLayoutSheet,
        historyLinks: p.historyLinks ?? [],
        commentGroups: p.commentGroups ?? [],
        annotations: p.annotations ?? [],
        groups: (p.groups ?? []).map(({name,ids})=>({name,ids})),
        blocks: p.blocks ?? [],
        blockInstances: nextBlockInstances,
        exactRegistry:restored,
        cadLineReferences:p.cadLineReferences,
        sketchRectangleOwners:payload.kind==="rectangle" ? payload.owners : undefined,
        sceneMeshes: p.meshes,
        sceneCurves: p.curves,
        layers: p.layers,
        activeLayer: p.activeLayer,
        hiddenMeshIds: cutaway ? p.meshes.filter(m => off.has(m.layer)).map(m => m.id) : (p.hiddenMeshIds ?? []),
        lockedMeshIds: p.lockedMeshIds ?? [],
        selectedMeshIds: [],
        selectedCurveIds: [],
        hiddenCurveIds: cutaway ? p.curves.flatMap(c => c.id && off.has(c.layer ?? "") ? [c.id] : []) : (p.hiddenCurveIds ?? []),
        lockedCurveIds: p.lockedCurveIds ?? [],
        deletedMeshIds: [],
        archPropsMap: p.archPropsMap ?? {},
      };
      if (payload.kind==="rectangle" && !documentStore.canReplaceWithSketchRectangles(patch)) {
        log("error","Open: rectangle ownership does not match its display. The current project was not changed.");
        return false;
      }
      // An open menu belongs to the old viewport selection, even if the user
      // opened it while the incoming project was still being read.
      setViewportMenu(null);
      endColdStart();
      exactPreviewCancel();
      interactiveSessionRef.current = null;
      setInteractiveSession(null);
      previousSelectionRef.current = {meshes:[],curves:[]};
      isolateRestoreRef.current = null;
      lastExecutedRef.current = null;
      lastNonEnterCommandRef.current = null;
      clipboardBlockLinksRef.current = [];
      softCreaseAbort.current?.abort();
      closeCadImport();
      referenceEpochRef.current += 1;
      replaceReferenceImages(p.referenceImages ?? []);
      subdCagesRef.current = new Map((p.subdCages ?? []).map(({ meshId, cage }) => [meshId, cage]));
      syncNativeSubDSelection([]);
      stopSubDPostSelect();
      setActiveReferenceId(p.referenceImages?.[0]?.id ?? null);
      setFocusReference(undefined);
      setReferencesOpen(false);
      if (!commit(patch,"replace")) return false;
      // Clip tools are not serialized with a project. Reset only after a
      // successful replacement so canceled or invalid opens preserve the cut.
      const clip: ClippingPlaneConfig = { enabled: false, axis: "z", position: 18, flip: false };
      clippingPlaneRef.current = clip;
      setClippingPlane(clip);
      clippingSectionsRef.current = [];
      setClippingSections([]);
      selectedClippingSectionIdRef.current = null;
      setSelectedClippingSectionId(null);
      setClippingViewSession(documentStore.session);
      const visibilityOnOpen=sourceName && !creating ? openVisibilityHint(openVisibilityCounts(
        sceneMeshesRef.current,sceneCurvesRef.current,hiddenMeshIdsRef.current,hiddenCurveIdsRef.current),
        p.layerStates?.length ?? 0,lang==="zh-CN") : null;
      const cleanOverlays = { curvatureGraph: false, dir: false, dirFlip: false, nakedEdges: false };
      analysisOverlaysRef.current = cleanOverlays;
      setAnalysisOverlays(cleanOverlays);
      if (focusImage) focusReferenceInView(focusImage, false);
      const nextNamedViews = p.namedViews ?? [];
      setNamedViews(nextNamedViews);
      namedViewsRef.current = nextNamedViews;
      if (!example && p.namedViews) {
        try {
          window.localStorage.setItem(NAMED_VIEWS_STORAGE_KEY, JSON.stringify(p.namedViews));
        } catch {
          /* bookmarks stay in memory */
        }
      }
      const nextLights = p.lights ?? [];
      setSceneLights(nextLights);
      sceneLightsRef.current = nextLights;
      selectedLightIdRef.current = null;
      setSelectedLightId(null);
      if (p.displayMode) {
        setDisplayMode(p.displayMode);
        displayModeRef.current = p.displayMode;
      }
      // The loaded model unit was published by the Store. Restore other
      // options as before without changing the device's stored unit setting.
      setRhinoOptions(prev => ({
        ...prev,...p.options,units:prev.units,
        render:{
          ...DEFAULT_RHINO_OPTIONS.render,...(p.options?.render ?? prev.render),
          sketchUpEnvironmentPreset:p.options?.render?.sketchUpEnvironmentPreset,
          sketchUpEnvironmentBackground:p.options?.render?.sketchUpEnvironmentBackground,
          sketchUpEnvironmentLightStyle:p.options?.render?.sketchUpEnvironmentLightStyle,
          sketchUpSunForShading:p.options?.render?.sketchUpSunForShading,
          sketchUpTimeOffsetMinutes:p.options?.render?.sketchUpTimeOffsetMinutes,
        },
      }));
      stopSketchUpMaterialPick();
      stopSketchUpObjectPaint();
      setSketchUpPickedMaterial(null);
      const canonicalSun = createSunStudyState(p.sunStudy ?? DEFAULT_SUN_STUDY_STATE);
      setSunStudyState(canonicalSun);
      sunStudyStateRef.current = canonicalSun;
      const nextLayerStates = p.layerStates ?? [];
      savedLayerStatesRef.current = nextLayerStates;
      setSavedLayerStates(nextLayerStates);
      if (!example && p.layerStates) {
        void import("./rhino/layerStates")
          .then((mod) => { if (ticket.current()) mod.persistLayerStates(p.layerStates ?? []); })
          .catch(() => {
            /* layer states stay in memory for this session */
          });
      }
      groupEditCtxRef.current = null;
      setGroupEditCtx(null);
      clearGhReport();
      projectNameRef.current = p.name;
      subObjectRef.current = null;
      setSubObjectSelection(null);
      lastCurveRef.current = null;
      lastCreatedIdsRef.current = [];
      setSelectedNodeId(null);
      setActivePrompt(null);
      if (creating) {
        // New starts a fresh editing session, not a sequence of Delete commands.
        // Reset viewport-only project state that the file reader does not store.
        setPointsOn(false);
        turntableRef.current = false;
        setTurntable(false);
        setMmbOpen(false);
        setLayoutOpen(false);
        uvMappingsRef.current = {};
        setUvMappings({});
        setLastCommand(null);
        setViewportLayout("single");
        setCameraPreset("perspective");
        const scale = 95 / Math.hypot(1, 1, 0.62);
        setRestoreCameraSignal({
          seq: ++namedViewSeqRef.current,
          position: [scale, -scale, 10 + 0.62 * scale],
          target: [0, 0, 10],
        });
      }
      const view = example && nextNamedViews[0];
      let ready = Boolean(view);
      if (view) {
        setLayoutMode("viewport");
        setViewportLayout("single");
        setCameraPreset("perspective");
        setAids(prev => ({ ...prev, showGrid: false }));
        setRestoreCameraSignal({ seq: ++namedViewSeqRef.current, position: view.position, target: view.target });
        setRightDockOpen(true);
        setDockTab("layers");
      } else {
        const compileRes = await compileGraph();
        if (!ticket.current() || compileRes.state === "superseded") return true;
        ready = compileRes.state === "ready";
        if (ready) setFitSignal((s) => s + 1);
      }
      if (creating) {
        log("result", lang === "zh-CN" ? "已新建空白工程。" : "New: started a blank project.");
        if (ready) setStatus(lang === "zh-CN" ? "空白工程已就绪。" : "Blank project ready.");
        return true;
      }
      const migratedNote = migrated ? " (migrated from v1 .blueprint.json)" : "";
      log(
        "result",
        `Opened project “${p.name}”${sourceName ? ` (${sourceName})` : ""}${migratedNote} — ` +
          `${p.meshes.length} meshes, ${p.curves.length} curves, ${p.blueprint.nodes.length} blueprint nodes.` +
          (visibilityOnOpen ? ` ${visibilityOnOpen}` : ""),
      );
      if (ready) setStatus(visibilityOnOpen ?? `Opened project “${p.name}”.`);
      return true;
    },
    [blankLayoutSheet, clearGhReport, closeCadImport, commit, compileGraph, focusReferenceInView, hasProjectWork, lang, log, replaceReferenceImages, setRhinoOptions],
  );

  // Keep open work intact. A web example opens in a new tab when needed.
  const loadingExample = useRef(false);
  const openIceHall = useCallback(async (allowNewTab = true) => {
    if (loadingExample.current) return;
    const occupied = () => graphRef.current !== EMPTY_GRAPH || layersRef.current !== DEFAULT_LAYERS ||
      sceneMeshesRef.current.length || sceneCurvesRef.current.length || documentStore.hasHistory || annotationsRef.current.length || sceneLightsRef.current.length ||
      blocksRef.current.length || referenceImagesRef.current.length || interactiveSessionRef.current;
    if (occupied()) {
      if (!isTauri && allowNewTab) {
        const url = new URL(window.location.href);
        url.hash = "songhua";
        window.open(url.href, "_blank", "noopener");
      } else {
        log("info", lang === "zh-CN" ? "已保留当前工程，请在空白窗口打开案例。" : "Open the example in a blank window. Your project has been kept.");
      }
      return;
    }
    const ticket = beginOpen();
    loadingExample.current = true;
    try {
      const { createIceHall } = await import("./examples/songhuaIceHall");
      if (!ticket.current()) return;
      // Recheck after loading so edits made while the chunk was in flight are preserved.
      if (occupied()) {
        log("info", lang === "zh-CN" ? "已保留当前工程，请在空白窗口打开案例。" : "Open the example in a blank window. Your project has been kept.");
        return;
      }
      if (!(await applyTomo3DProject(ticket,{kind:"legacy",project:createIceHall()})) || !ticket.current()) return;
      log("info", lang === "zh-CN"
        ? "雪汀冰场 · Full 全馆，Frame 结构，Coord + 命名视图 06 查风管碰撞。视图 04 改导向板。"
        : "Ice Hall · Full for envelope, Frame for structure. Coord + named view 06 for duct clash, view 04 for signs.");
    } catch (error) {
      if (ticket.current()) log("error", error instanceof Error ? error.message : (lang === "zh-CN" ? "无法打开工程案例。" : "Could not open the example."));
    } finally {
      loadingExample.current = false;
    }
  }, [beginOpen, applyTomo3DProject, isTauri, lang, log]);

  const initialExample = useRef(window.location.hash);
  useEffect(() => {
    const hash = initialExample.current;
    initialExample.current = "";
    if (hash === "#songhua") void openIceHall(false);
  }, [openIceHall]);

  const triggerOpenProject = useCallback(() => {
    projectFileInputRef.current?.click();
    log("info", "Open: choose a .tomo3d.json or .blueprint.json project file.");
  }, [log]);

  const onOpenProjectFile = useCallback(
    async (e: ChangeEvent<HTMLInputElement>) => {
      const file = e.target.files?.[0];
      e.target.value = "";
      if (!file) return;
      /* Q-23B: a Grasshopper file picked here loads into the Blueprint editor. */
      if (/\.(gh|ghx)$/i.test(file.name)) {
        await importGrasshopperFile(file);
        return;
      }
      await routeProjectFile(beginOpen(), file);
    },
    [beginOpen, applyTomo3DProject, importGrasshopperFile, log],
  );

  const planLayerMove = useCallback((target:string, blocked = false, create = false) =>
    stageCurrentLayerMove({
      newLayer:create ? {name:target,color:LAYER_PALETTE[layersRef.current.length % LAYER_PALETTE.length]} : undefined,
      target, layers:layersRef.current, meshes:sceneMeshesRef.current, curves:sceneCurvesRef.current,
      meshIds:selectedMeshIdsRef.current, curveIds:selectedCurveIdsRef.current,
      blockedMeshes:new Set([...hiddenMeshIdsRef.current,...lockedMeshIdsRef.current,...deletedMeshIdsRef.current,
        ...documentStore.getSnapshot().sketchRectangleOwners.map(owner=>owner.meshId),
        ...selectedMeshIdsRef.current.filter(id=>blockObjectMapRef.current.has(id) || subdCagesRef.current.has(id))]),
      blockedCurves:new Set([...hiddenCurveIdsRef.current,...lockedCurveIdsRef.current,
        ...selectedCurveIdsRef.current.filter(id=>blockObjectMapRef.current.has(id))]),
      mixed:!!(blocked || exactRegistry.current || groupEditCtxRef.current ||
        interactiveSessionRef.current || subObjectRef.current || nativeSubDSelectionRef.current.length ||
        selectedLightIdRef.current || selectedAnnotationIdRef.current || selectedClippingSectionIdRef.current),
    }), [documentStore]);

  /* ---------------- command execution ---------------- */
  const executeParsedBody = useCallback(
    async (parsed: ParsedCommand, pending?: PendingExplicitEdit, ownsAiSession?: () => boolean): Promise<void> => {
      if (ownsAiSession?.() === false) return;
      const spec: RhinoCommandSpec = parsed.spec;
      const name = spec.name;
      const toolGeneration=viewportInteractionGeneration();
      const commandLayout = bindDocumentLayout(documentStore.session);
      if (["Copy","Delete","Group","AddToGroup","Block","Move","Rotate","Scale","Scale1D","Scale2D","Mirror","Twist",
           "Array","ArrayLinear","ArrayPolar","ChangeLayer","ChangeToCurrentLayer","SetMaterial"].includes(name) &&
          refuseRectangleLegacyEdit(name,[...selectedMeshIdsRef.current,...(subObjectRef.current?[subObjectRef.current.meshId]:[])])) return;
      const pendingEditCurrent = () => !pending || (!pending.cancelled && pending.session === documentStore.session);
      // Read live document references only for commands that replace mesh inputs.
      // Selection-only compatibility commands bypass commit (no Undo).
      // Invalidate the component owner synchronously, even on empty selection.
      const clearCommandFace = () => {
        if (!subObjectRef.current) return;
        subObjectRef.current = null;
        setSubObjectSelection(null);
        pickedFace.current = undefined;
      };
      const selectCommandMeshes = (ids: string[]) => {
        clearCommandFace();
        selectedMeshIdsRef.current = ids;
        setSelectedMeshIds(ids);
      };
      const selectCommandCurves = (ids: string[]) => {
        clearCommandFace();
        selectedCurveIdsRef.current = ids;
        setSelectedCurveIds(ids);
      };
      const readMeshScope = () => ({
        session:documentStore.session, revision:documentStore.revision,
        selectedMeshIds:selectedMeshIdsRef.current, sceneMeshes:sceneMeshesRef.current,
        layers:layersRef.current, activeLayer:activeLayerRef.current, archPropsMap:archPropsMapRef.current,
        mixed:Boolean(groupEditCtxRef.current || selectedCurveIdsRef.current.length || subObjectRef.current ||
          nativeSubDSelectionRef.current.length || selectedLightIdRef.current || selectedAnnotationIdRef.current ||
          selectedClippingSectionIdRef.current || interactiveSessionRef.current),
        blocked:new Set([...hiddenMeshIdsRef.current,...deletedMeshIdsRef.current,...lockedMeshIdsRef.current,
          ...(name==="MoveSubDGuarded" || name==="CheckSubDCurtain" ? [] : subdCagesRef.current.keys())]),
        groups:groupsRef.current, instances:blockInstancesRef.current,
        history:historyLinksRef.current, previews:resultRef.current?.meshes ?? [],
      });
      // Exact deletions must never fall through to mesh tombstones, face
      // editing or the legacy light/annotation Delete paths.
      if (exactRegistry.current && name==="Delete") {
        const registry=exactRegistry.current;
        const blocked=()=>!pendingEditCurrent() || ownsAiSession?.()===false || exactEditSubmitting() ||
          [...pendingExplicitEdits.current].some(job=>job!==pending&&!job.cancelled&&job.session===documentStore.session);
        if (registry.scope==="mixed" && blocked()) {
          log("info","Delete: wait for the pending exact edit to finish.");
          return;
        }
        const scope=readMeshScope();
        const patch=stageExactDelete(registry,{
          ...scope,mixed:scope.mixed || !!((registry.scope!=="mixed" && sceneCurvesRef.current.length) ||
            physicalEdgeRef.current.length || chainRef.current || subDPostSelectRef.current ||
            (blueprintFocusRef.current && selectedNodeId)),
        });
        if (!patch) {
          log("error",registry.scope==="mixed" ? "Delete: select one visible, unlocked whole exact solid only." :
            "Delete: select visible, unlocked whole exact solids only.");
          return;
        }
        if (registry.scope==="mixed") {
          exactPreviewCancel();
          if (blocked() || documentStore.session!==scope.session || documentStore.revision!==scope.revision ||
              exactRegistry.current!==registry || selectedMeshIdsRef.current!==scope.selectedMeshIds) return;
        }
        if (commit(patch)) log("result","Delete: removed "+scope.selectedMeshIds.length+" exact solid(s). Undo restores them.");
        return;
      }
      if (name === "ExportCAD" || name === "ExportDXF") {
        const issue = dxfExportIssue(!!exactRegistry.current);
        if (issue) { log("error", issue); return; }
      }
      /* Wave SKP-4: SketchUp export writes triangle meshes, so exact solids
         refuse unless the caller opted into TessellateExact. (`options` is
         only bound later in this handler, hence parsed.options here.) */
      if (name === "ExportSKP" && exactRegistry.current &&
          !/^(yes|true|1|on)$/i.test((findOptString(parsed.options, ["TessellateExact"]) ?? "").trim())) {
        log("error", "ExportSKP: exact B-Rep solids require TessellateExact=Yes before exporting to SketchUp triangle meshes.");
        return;
      }
      const faceRegistry = exactRegistry.current;
      const rhinoPushPull = name === "PushPull" && viewportInteractionProfile() === "rhino";
      const faceRoute = rhinoPushPull ? rhinoFaceEditOwner(subObjectRef.current, faceRegistry) : undefined;
      const ordinaryMixedPushPull = faceRoute === "ordinary" && faceRegistry?.scope === "mixed";
      if (faceRoute === "no-face" && faceRegistry?.projectBodies().canonicalBodies?.length) {
        const zh = rhinoOptionsRef.current.appearance.language === "zh-CN";
        log("info", zh ? "PushPull：请先用 Ctrl+Shift 选中可见、未锁定的面。" :
          "PushPull: Ctrl+Shift-click a visible, unlocked face first.");
        return;
      }
      if (faceRoute === "canonical" && __CANONICAL_HANDLES__ && !isTauri) {
        const zh = rhinoOptionsRef.current.appearance.language === "zh-CN";
        const input = canonicalPushPullInput(parsed, rhinoOptionsRef.current.units);
        if (input.kind !== "preview") {
          log("info", input.kind === "unsupportedMode"
            ? (zh ? "PushPull：精确实体只支持移动顶面，不支持网格挤出模式。" :
                "PushPull: exact solids support moving the top face, not mesh extrusion mode.")
            : input.kind === "interactiveOnly"
            ? (zh ? "PushPull：精确编辑需要在预览中手动确认。" :
                "PushPull: exact editing requires confirmation in the preview.")
            : (zh ? "PushPull：请输入非零有符号距离，例如 PushPull -250mm。" :
                "PushPull: enter a nonzero signed distance, for example PushPull -250mm."));
          return;
        }
        await dispatchExact(input.command, {
          read: () => {
            const scope = readExact();
            // An old Rhino preview must not acquire authority after a profile switch.
            return isCurrentViewportGesture(toolGeneration) ? scope : {...scope,busy:true};
          },
          log, commit,
        });
        return;
      }
      if (canonicalBoxExperiment && name==="ExtrudeCrv") {
        const modelUnits=rhinoOptionsRef.current.units;
        const selectedClosedProfileIds=resolveSelectedCurves().flatMap(curve=>curve.closed && curve.id ? [curve.id] : []);
        const route=explicitCanonicalExtrusion(parsed,{
          enabled:canonicalBoxExperiment,profile:viewportInteractionProfile(),units:modelUnits,
          selectedCurveIds:selectedCurveIdsRef.current,selectedMeshIds:selectedMeshIdsRef.current,
          selectedHasClosedProfile:selectedClosedProfileIds.length>0,selectedClosedProfileIds,
        });
        const zh=rhinoOptionsRef.current.appearance.language==="zh-CN";
        if(route.kind==="reject"){
          const reasons={
            interactiveOnly: zh?"精确拉伸请从命令栏直接输入，不支持宏。":"Enter exact extrusion directly; macros are not supported.",
            unsupportedOptions: zh?"精确拉伸仅支持沿世界 Z 轴的有符号高度，不支持 Direction、Both 或 CPlane。":"Exact extrusion supports signed world Z only, not Direction, Both or CPlane.",
            explicitHeightRequired: zh?"请输入单个有符号高度，例如 Height=-150mm Solid=Yes。":"Enter one signed height, e.g. Height=-150mm Solid=Yes.",
            invalidHeight: zh?"请输入有限且非零的有符号高度。":"Enter a finite, nonzero signed height.",
            invalidSolid: zh?"Solid=Yes 只能指定一次。":"Specify Solid=Yes exactly once.",
            selectOneProfile: zh?"请只选择一条轮廓，不要同时选择网格。":"Select one profile only, with no mesh selected.",
            selectTwoClosedProfiles: zh?"请只选择两条不同且闭合的轮廓，不要同时选择网格。":"Select two distinct closed profiles and no mesh.",
          };
          log("error",(zh?"精确拉伸：":"Exact extrusion: ")+reasons[route.reason]);
          return;
        }
        if(route.kind==="prepare"){
          const job:PendingExplicitEdit={session:documentStore.session,name,cancelled:false};
          const intent=coldIntent.current;
          const submitted=lastNonEnterCommandRef.current;
          const current=()=>!job.cancelled && documentStore.session===job.session &&
            coldIntent.current===intent && lastNonEnterCommandRef.current===submitted &&
            isCurrentViewportGesture(toolGeneration) && ownsAiSession?.()!==false &&
            rhinoOptionsRef.current.units===modelUnits;
          pendingExplicitEdits.current.add(job);
          try{
            const receipt=await prepareExactExtrusion(route.input);
            if(!current()){receipt.cancel();return;}
            if(!receipt.confirm()){
              log("info",zh?"精确拉伸已失效，未创建实体。":"Exact extrusion expired. No solid was created.");
              return;
            }
            log("result",(zh?"已创建精确拉伸实体。":"Created canonical extrusion. ")+receipt.message+".");
          }catch(error){
            if(current())log("error",error instanceof Error?error.message:
              zh?"精确拉伸失败，未创建实体。":"Exact extrusion failed. No solid was created.");
          }finally{
            pendingExplicitEdits.current.delete(job);
          }
          return;
        }
      }
      if (canonicalBoxExperiment && name==="Box") {
        const input=parseExplicitCanonicalBox(parsed.rawArgs);
        if(!input) {
          log("info","Exact Box experiment: enter Box Width=4 Depth=3 Height=2 (metres). No box was created.");
          return;
        }
        try {
          const preview=await prepareExactBox(input);
          if (!pendingEditCurrent() || ownsAiSession?.()===false) {preview.cancel();return;}
          if(!preview.confirm()) {log("info","Exact Box preview expired. No box was created.");return;}
          log("result","Created canonical Box. "+preview.message+".");
        } catch(error) {
          log("error",error instanceof Error ? error.message : "Exact Box is unavailable. No box was created.");
        }
        return;
      }
      if (!ordinaryMixedPushPull && !(name==="SelName" && faceRegistry?.scope==="mixed") && exactRegistry.current && !(canonicalBoxExperiment && name==="TomoAI") && !/^(Undo|Redo|Save|SaveAs|Open|What|Volume|Area|Top|Front|Right|CPlaneWorldFront|Perspective|ZoomExtents|Zoom|SelAll|SelNone|Lock|Unlock|UnlockAll|Hide|Show|ExportSKP)$/i.test(name)) {
        log("error", name === "ExportSTEP" ? exactStepIssue : "Exact solids: use ExactResize on a picked face; mesh commands disabled.");
        return;
      }
      const capturePackValidity = () => {
        const refs = [graphRef, sceneMeshesRef, sceneCurvesRef, selectedMeshIdsRef, selectedCurveIdsRef,
          layersRef, activeLayerRef, hiddenMeshIdsRef, hiddenCurveIdsRef, lockedMeshIdsRef, lockedCurveIdsRef,
          selectedAnnotationIdRef, referenceEpochRef];
        const marker = documentStore.marker;
        const snapshot = refs.map(ref => ref.current);
        return () => documentStore.marker === marker && refs.every((ref, i) => ref.current === snapshot[i]);
      };
      // Capture before other asynchronous dispatchers run. A superseded cold
      // command must not edit a later selection or resume a stale macro.
      const captureColdR610 = () => {
        const current = capturePackValidity();
        const intent = coldIntent.current;
        return () => {
          if (current() && coldIntent.current === intent && lastNonEnterCommandRef.current === parsed) return true;
          intent.stopped = true;
          return false;
        };
      };
      const validR610 = !isGapFillPackLoaded("r610") && isR610Command(name) ? captureColdR610() : undefined;
      if (!/^(?:save|saveas)$/i.test(name)) softCreaseAbort.current?.abort();
      if (name.toLowerCase() !== "enter") lastNonEnterCommandRef.current = parsed;
      const pendingKind = chainRef.current?.kind ?? subDPostSelectKind;
      if (chainRef.current && !/^(?:save|saveas)$/i.test(name)) {
        if (name.toLowerCase()==="enter") { finishChain("accept"); return; }
        finishChain("cancel");
      }
      if (!/^(?:save|saveas)$/i.test(name)) {
        if (name.toLowerCase()==="enter" && advanceEdgeFilter()) return;
        cancelEdgeFilter();
      }
      if (name === "ExtrudeSrf") {
        const face = subObjectRef.current;
        const ids = selectedMeshIdsRef.current;
        const id = face ? face.meshId : ids[0];
        const source = id && editableFaceSource(id, readFaceDocument(id));
        const layer = layersRef.current.find(l => l.name === activeLayerRef.current);
        const zh = rhinoOptionsRef.current.appearance.language === "zh-CN";
        if (!source || !layer || layer.layerHidden || layer.layerLocked ||
            (face ? face.kind !== "face" || !!face.controlComponent || ids.length !== 0 : ids.length !== 1) ||
            selectedCurveIdsRef.current.length || nativeSubDSelectionRef.current.length ||
            selectedAnnotationIdRef.current || selectedLightIdRef.current || selectedClippingSectionIdRef.current ||
            interactiveSessionRef.current || subDPostSelectRef.current || pendingKind) {
          log("error", zh ? "ExtrudeSrf：请只选一个可编辑平面，或 Ctrl+Shift 单击一个平面子面，当前图层需可写。"
            : "ExtrudeSrf: select one editable planar surface or Ctrl+Shift click one planar face. Use a writable layer.");
          return;
        }
        const valid = capturePackValidity();
        const units = rhinoOptionsRef.current.units;
        const current = () => ownsAiSession?.() !== false && valid() &&
          subObjectRef.current === face && units === rhinoOptionsRef.current.units &&
          editableFaceSource(id, readFaceDocument(id)) === source && !interactiveSessionRef.current && !exactRegistry.current;
        const args = parsed.hasExplicitArgs ? surfaceExtrusionArgs(parsed.rawArgs, units) : null;
        if (parsed.hasExplicitArgs && !args) {
          log("error", zh ? "ExtrudeSrf：需要非零高度，如 Height=2m。仅支持实心拉伸并保留原对象。"
            : "ExtrudeSrf: enter a nonzero height, e.g. Height=2m. Only a new solid retaining the source is supported.");
          return;
        }
        const intent = coldIntent.current;
        // A prompt-only request has no authorized mutation. A valid explicit
        // height owns a pending edit until the lazy kernel settles or Esc.
        const pendingSurface = args ? { session: documentStore.session, name, cancelled: false } : null;
        if (pendingSurface) pendingExplicitEdits.current.add(pendingSurface);
        const stillRequested = () => current() && coldIntent.current === intent && lastNonEnterCommandRef.current === parsed &&
          (!pendingSurface || (!pendingSurface.cancelled && pendingSurface.session === documentStore.session));
        try {
          const { extrudePlanarSurface, planarExtrusionDrawing } = await import("./core/geometry/extrudePlanarSurface");
          if (!stillRequested()) return;
          if (!args) {
            const {rim,axis,basePoint}=planarExtrusionDrawing(source,face);
            const prompt=zh ? "ExtrudeSrf：单击选取沿法线的距离，或输入有符号高度（如 2m）；也可输入 Height=2m Direction=x,y,z。Esc 取消。"
              : "ExtrudeSrf: click a distance along the normal, or enter a signed height (e.g. 2m); optional Height=2m Direction=x,y,z. Esc cancels.";
            const session: InteractiveSessionState={commandName:name,stepIndex:0,prompt,options:{},pickedPoints:[],
              pickConstraint:{kind:"surface-distance",basePoint,axis},canFinishWithEnter:false,selectedTargetIds:[id]};
            const height=(point:Pt)=>point.reduce((sum,x,i)=>sum+(x-basePoint[i]!)*axis[i]!,0);
            let ended=false;
            const visualCurrent=()=>!ended&&current();
            const pick=(point:Pt)=>{
              if(!visualCurrent())return;
              const amount=height(point);
              if(!Number.isFinite(amount)||Math.abs(amount)<1e-7)return;
              try {
                const solid=extrudePlanarSurface(source,amount,undefined,face);
                ended=true;
                setActivePrompt(null);
                clearCommandFace();
                finishCreatedMesh(solid,name);
              } catch(error) {
                log("error", "ExtrudeSrf: "+(error instanceof Error?error.message:String(error)));
              }
            };
            hoverPointRef.current=basePoint;setHoverPoint(basePoint);
            setActivePrompt({spec:{...spec,prompt},values:{},isCurrent:current,
              surfaceDrawing:{session,rim,height,current:visualCurrent,pick}});
            log("info",prompt);
            return;
          }
          const solid = extrudePlanarSurface(source, args.height, args.direction, face);
          clearCommandFace();
          finishCreatedMesh(solid, name);
        } catch (error) {
          if (!stillRequested()) return;
          const detail = error instanceof Error ? error.message : String(error);
          log("error", !args
            ? zh
              ? "ExtrudeSrf：请选择一个无孔平面，或 Ctrl+Shift 单击一个实体的平面子面。"
              : "ExtrudeSrf: " + detail + " For a solid, Ctrl+Shift click a single planar face."
            : "ExtrudeSrf: " + detail);
        } finally {
          if (pendingSurface) pendingExplicitEdits.current.delete(pendingSurface);
        }
        return;
      }
      if (name==="CheckSubDCurtain") {
        const zh=lang==="zh-CN";
        const request=selectedMeshIdsRef.current.length===2 ? captureMeshTargets(readMeshScope()) : null;
        const cages=subdCagesRef.current;
        if (!request || parsed.rawArgs.trim() || request.picked.some(m=>!liveChainCage(m.id))) {
          log("error",zh ? "CheckSubDCurtain：仅选一个独立 SubD 屋面和一片开链 Panels 幕墙，无需参数。" : parsed.spec.prompt);
          return;
        }
        try {
          const {checkSubDCurtain,panelRanges}=await import("./app/rhino/checkSubDCurtain");
          if (!request.matches(readMeshScope()) || cages!==subdCagesRef.current)
            throw Error(zh?"场景或选择已改变，请重新选择。":"Document or selection changed. Select again.");
          const {count,max,panels}=checkSubDCurtain(request.picked.map(mesh=>({mesh,cage:cages.get(mesh.id)!})),zh);
          const gap=formatMeasurement(max,1,rhinoOptionsRef.current.units);
          const list=panels.length ? (zh?"，面板编号 ":"; panel #")+panelRanges(panels) : "";
          log("result","CheckSubDCurtain: "+(zh
            ? `墙头最大高差 ${gap}，超差 ${panels.length}/${count}${list}。按墙头顺序从 1 起，阈值 1e-8 m。只读，未关联。`
            : `max head height difference ${gap}; ${panels.length}/${count} over 1e-8 m${list}. Numbered from 1 along the head. Read only, no link.`));
        } catch(error) {
          log("error","CheckSubDCurtain: "+(error instanceof Error ? error.message : String(error)));
        }
        return;
      }
      if (name==="MoveSubDGuarded") {
        const zh=lang==="zh-CN", units=rhinoOptionsRef.current.units;
        const request=selectedMeshIdsRef.current.length===1 ? captureMeshTargets(readMeshScope()) : null;
        const source=request?.picked[0], cage=source && liveChainCage(source.id);
        if (!request || !source || !cage || subDPostSelectRef.current) {
          log("error",zh ? "MoveSubDGuarded：只选一个独立 SubD 整体。输入 MoveSubDGuarded Delta=0,0,450mm，再点移边和保护边。" : parsed.spec.prompt);
          return;
        }
        try {
          const picking=!/\b(?:edge|protect)\s*=/i.test(parsed.rawArgs);
          const [{moveSubDGuarded},picker]=await Promise.all([
            import("./app/rhino/moveSubDGuarded"),
            picking ? import("./app/rhino/guardedEdgePick") : undefined,
          ]);
          const apply=(raw:string)=>{
            if (!request.matches(readMeshScope()) || cage!==liveChainCage(source.id) || units!==rhinoOptionsRef.current.units)
              throw Error(zh ? "场景或选择已改变，请重新选择。" : "Document or selection changed. Select again.");
            const {next,max,tolerance,samples}=moveSubDGuarded(raw,cage,source,units,zh);
            if (next) {
              const cages=new Map(subdCagesRef.current);
              cages.set(source.id,next.cage);
              commit({sceneMeshes:sceneMeshesRef.current.map(m=>m===source ? next.mesh : m),subdCages:[...cages]});
            }
            const d=formatMeasurement(max,1,units), limit=formatMeasurement(tolerance,1,units);
            const status=next ? (zh?"已移动":"moved") : max>tolerance ? (zh?"超差，未移动":"over tolerance, not moved") : (zh?"仅检查，未移动":"check only, not moved");
            log(next ? "result" : "info","MoveSubDGuarded: "+status+(zh
              ? `。保护边 ${samples} 个显示样点，最大偏差 ${d}，容差 ${limit}。原幕墙和分缝为独立快照，不自动更新。`
              : `. ${samples} display samples, max drift ${d}, tolerance ${limit}. Existing curtain and seam snapshots do not update.`));
          };
          if (!picker) apply(parsed.rawArgs);
          else {
            if (chainRef.current || subDPostSelectRef.current || !request.matches(readMeshScope()) ||
                cage!==liveChainCage(source.id) || units!==rhinoOptionsRef.current.units)
              throw Error(zh?"场景或选择已改变，请重新选择。":"Document or selection changed. Select again.");
            const session=new picker.GuardedEdgePick(source.id,cage,parsed.rawArgs,units,zh,apply);
            chainRef.current=session;
            syncNativeSubDSelection(session.items);
            setSubDPostSelectKind("edge");
            log("info", session.prompt);
          }
        } catch(error) {
          log("error","MoveSubDGuarded: "+(error instanceof Error ? error.message : String(error)));
        }
        return;
      }
      if (name==="Cap") {
        const request=selectedMeshIdsRef.current.length===1 ? captureMeshTargets(readMeshScope()) : null;
        const zh=rhinoOptionsRef.current.appearance.language==="zh-CN";
        if (!request || parsed.rawArgs.trim()) {
          log("error",zh ? "Cap：请只选一个未锁定、可见且无关联的独立网格，不带参数；不会自动拼接分开的面。" :
            "Cap: preselect one visible, unlocked standalone mesh. No arguments. Cap does not join separate walls.");
          return;
        }
        try {
          const {stageCapWithTranslatedFallback}=await import("./app/rhino/capWithTranslatedFallback");
          const live=readMeshScope();
          if (!request.matches(live)) throw Error("Document changed. Select again.");
          const source=request.picked[0];
          const {mesh:capped,openings,family}=stageCapWithTranslatedFallback(source);
          if (!commit({sceneMeshes:live.sceneMeshes.map(m=>m===source ? capped : m)})) return;
          log("result",family==="translated"
            ? (zh ? "Cap：已封闭同一直拉壳的两个平移匹配平面端口，网格通过闭壳检查。"
              : "Cap: filled two exactly translated planar ends. Closed mesh topology verified.")
            : openings===2
            ? (zh ? "Cap：已封闭直拉壳两端匹配的轴对齐平面开口，网格通过闭壳检查。"
              : "Cap: closed two matching axis-plane ends of one straight shell. Closed mesh topology verified.")
            : (zh ? "Cap：已封闭一个轴对齐的凸形或正交 L 形开口，网格通过闭壳检查。"
              : "Cap: filled one convex or orthogonal L-shaped axis-plane opening. Closed mesh topology verified."));
        } catch(error) {
          log("error","Cap: "+(error instanceof Error ? error.message : String(error)));
        }
        return;
      }
      if (name==="Trim") {
        const request=selectedMeshIdsRef.current.length===1 ? captureMeshTargets(readMeshScope()) : null;
        const zh=rhinoOptionsRef.current.appearance.language==="zh-CN";
        if (!request) {
          log("error",zh ? "Trim：请选择一个独立网格；暂不支持修剪曲线。未修改模型。"
            : "Trim: select one editable standalone mesh. Curve trimming is not supported. No geometry changed.");
          return;
        }
        const intent=coldIntent.current;
        try {
          const units=rhinoOptionsRef.current.units;
          const {trimMesh,trimPlane}=await import("./app/rhino/trimMesh");
          if (coldIntent.current!==intent || intent.stopped) return;
          const plane=trimPlane(parsed.rawArgs,units);
          const live=readMeshScope();
          if (!request.matches(live) || units!==rhinoOptionsRef.current.units || lastNonEnterCommandRef.current!==parsed)
            throw Error("Document or selection changed. Select again.");
          const source=request.picked[0]!;
          const result=trimMesh(source,plane);
          commit({sceneMeshes:live.sceneMeshes.map(m=>m===source ? result : m)});
          log("result",zh ? "Trim：已裁切网格，切口未封闭，不可测实体体积。"
            : "Trim: clipped the mesh, without a cap. The result is not a closed solid.");
        } catch(error) {
          log("error","Trim: "+(error instanceof Error ? error.message : String(error))+
            (zh ? " 未修改模型。" : " No geometry changed."));
        }
        return;
      }
      if (name==="Split") {
        const request=selectedMeshIdsRef.current.length===1 ? captureMeshTargets(readMeshScope()) : null;
        const zh=rhinoOptionsRef.current.appearance.language==="zh-CN";
        if (!request) {
          log("error",zh ? "Split：请只选一个未锁定、可见且无关联的独立网格。" :
            "Split: select one visible, unlocked standalone document mesh without links.");
          return;
        }
        try {
          const units=rhinoOptionsRef.current.units;
          const {splitPatch,splitPlane}=await import("./app/rhino/splitMesh");
          const live=readMeshScope();
          if (!request.matches(live) || units!==rhinoOptionsRef.current.units) throw Error("Document changed. Select again.");
          const ids=[uid("mesh"),uid("mesh")];
          if (live.previews.some(m=>ids.includes(m.id)) || ids.some(id=>live.blocked.has(id))) throw Error("Invalid result ID.");
          commit(splitPatch(request.picked[0],splitPlane(parsed.rawArgs,units),live.sceneMeshes,live.archPropsMap,ids));
          lastCreatedIdsRef.current=ids;
          log("result",zh ? "Split：已生成两个开口网格，未补盖。可测面积，不可用作实体体积。" :
            "Split: two open meshes, no caps. Measure surface area, not solid volume.");
        } catch(error) {
          log("error","Split: "+(error instanceof Error ? error.message : String(error)));
        }
        return;
      }
      if (name==="SelSubDEdges") {
        if (subDPostSelectRef.current || interactiveSession || selectedCurveIdsRef.current.length) {
          log("info","SelSubDEdges: finish other tools and preselect only SubDs."); return;
        }
        beginEdgeFilter(selectedMeshIdsRef.current,parsed.rawArgs);
        return;
      }
      if (name==="InvertSubObjects") {
        if (subDPostSelectRef.current || interactiveSession || subObjectRef.current) {
          log("info",name+": finish other tools and select only authored SubD components."); return;
        }
        const inverted = invertSubObjects(nativeSubDSelectionRef.current,liveChainCage);
        if (typeof inverted === "string") { log("info",name+": "+inverted); return; }
        syncNativeSubDSelection(inverted);
        log("result",name+": "+inverted.length+" SubD component(s) selected.");
        return;
      }
      if (name==="SelFacesToBoundary") {
        if (subDPostSelectRef.current && pendingKind!=="face") {
          log("info","Finish the current component selection first."); return;
        }
        const region=SubDRegionSession.start(nativeSubDSelectionRef.current,liveChainCage);
        if (typeof region==="string") { log("info",name+": "+region); return; }
        chainRef.current=region;
        setSubDPostSelectKind("face");
        log("info",name+": pick faces inside regions to add. Enter accepts; Esc restores the boundary.");
        return;
      }
      if (name==="SelEdgeLoop" || name==="SelEdgeRing" || name==="SelFaceLoop") {
        const mode = name==="SelFaceLoop" ? "face" : name==="SelEdgeLoop" ? "loop" : "ring";
        if (subDPostSelectRef.current && pendingKind!==(mode==="face" ? "face" : "edge")) {
          log("info","Finish the current component selection first."); return;
        }
        if (![...subdCagesRef.current.keys()].some(liveChainCage)) {
          log("info",name + ": no visible unlocked SubD control cage."); return;
        }
        chainRef.current = new SubDChainSession(mode,
          nativeSubDSelectionRef.current,subdCagesRef.current);
        setSubDPostSelectKind("edge");
        const target = mode==="face" ? "an edge between two SubD quads" : "SubD edges";
        log("info",name + ": pick "+target+". Ctrl-click a bright seed to remove its group. Enter accepts; Esc cancels.");
        return;
      }
      const options = parsed.options;
      const num = (aliases: string[], fallback: number) => parseNumOpt(options, aliases, fallback);
      const vec = (aliases: string[], fallback: Pt) => parseVecOpt(options, aliases, fallback);
      const centerVec = (fallback: Pt = [0, 0, 0]) =>
        vec(["Center", "Centre", "Point", "Base", "Origin"], fallback);

      /* Q-25B: lazy SubD engine (cached dynamic import; see loadSubdModule). */
      const {
        bevelSubDFace,
        cloneSubDCage,
        createSubDBoxCage,
        createSubDConeCage,
        createSubDCylinderCage,
        createCheckedSubDLoftCage,
        createExactOpenSubDLoftCage,
        createSubDSweep1Cage,
        createMultiPipeCage,
        createSubDPlaneCage,
        createSubDSphereCage,
        createSubDTorusCage,
        Bevel: bevelSubDR7,
        Bridge: bridgeSubDR7,
        InsertEdge: insertSubDEdgeR7,
        QuadRemesh: quadRemeshR7,
        Reflect: reflectSubDR7,
        RemoveCrease: removeCreaseR7,
        Slide: slideSubDR7,
        SoftTransform: softTransformR7,
        SubDCrease: creaseSubDR7,
        SubDDisplayToggle: toggleSubDDisplayR7,
        ToSubD: toSubDR7,
        extrudeSubDFace,
        insetSubDFace,
        reflectSubDCage,
        subdCageToMesh,
      } = await loadSubdModule();
      if (ownsAiSession?.() === false) return;

      // Route native SubD operations before generic mesh compatibility packs.
      if (name === "ToggleSubDFaceEdgeVertex") {
        const old = subDSelectionMode;
        const next = old === "face" ? "edge" : old === "edge" ? "vertex" : "face";
        setSubDSelectionMode(next);
        log("result", `SubD component filter: ${next}.`);
        return;
      }
      if (name === "ToggleSubDDisplay" || name === "SubDDisplayToggle" || name === "SubDTab") {
        const entries = [...subdCagesRef.current.entries()];
        if (!entries.length) return;
        const smooth = entries.every(([, cage]) => !cage.smooth);
        const map = new Map(entries.map(([id,cage])=>[id,{...cage,smooth}]));
        const next = sceneMeshesRef.current.map(m=>{
          const cage = map.get(m.id);
          return cage ? {...m,...subdCageToMesh(cage,m.id)} : m;
        });
        subdCagesRef.current=map;
        syncNativeSubDSelection([]);
        commit({sceneMeshes:next}, false);
        log("result", `SubD display: ${smooth?"Smooth":"Box"}.`);
        return;
      }
      if (name === "ExtractControlPolygon" || name === "ExtractRenderMesh") {
        const inputs = selectedMeshIdsRef.current.flatMap(id=>{
          const cage=subdCagesRef.current.get(id);
          return cage ? [{id,cage}] : [];
        });
        if (inputs.length || name === "ExtractControlPolygon") {
          if(!inputs.length){log("info",`${name}: select one or more SubD objects.`);return;}
          const { extractSubDControlPolygon, extractSubDRenderMesh } = await import("./core/geometry/subdExtract");
          const faces=inputs.map(({id,cage})=>{
            const source=sceneMeshesRef.current.find(x=>x.id===id);
            const f=name==="ExtractControlPolygon"?extractSubDControlPolygon:extractSubDRenderMesh;
            const extracted=f(cage,uid("subd-mesh"));
            if(name==="ExtractRenderMesh"&&source) return {...extracted,opacity:source.opacity,roughness:source.roughness,metalness:source.metalness};
            return extracted;
          });
          commit({sceneMeshes:[...sceneMeshesRef.current,...faces],selectedMeshIds:faces.map(x=>x.id)});
          log("result", `${name}: ${faces.length} mesh(es); original SubD kept.`);
          return;
        }
      }
      if (name === "Scale1D" && nativeSubDSelectionRef.current.length &&
          (parsed.hasExplicitArgs || /^(yes|true|1)$/i.test(options.Copy ?? ""))) {
        log("info", "Scale1D: use three points without Copy for selected SubD components.");
        return;
      }
      if ((name === "Move" || name === "Scale1D") && !parsed.hasExplicitArgs && nativeSubDSelectionRef.current.length) {
        const inputs = () => {
          const scene = sceneMeshesRef.current;
          const blocked = new Set([...lockedMeshIdsRef.current,...hiddenMeshIdsRef.current,...deletedMeshIdsRef.current]);
          return { scene, cages: subdCagesRef.current, picks: nativeSubDSelectionRef.current,
            eligible: new Set(scene.map(m => m.id).filter(id => !blocked.has(id))) };
        };
        const start = inputs();
        const { prepareComponentMove } = await import("./app/subdComponentMove");
        if (start.picks !== nativeSubDSelectionRef.current || start.cages !== subdCagesRef.current) return;
        const plan = prepareComponentMove(start, inputs, (sceneMeshes, cages, count) => {
          commit({ sceneMeshes, subdCages: [...cages] });
          syncNativeSubDSelection([]);
          lastInteractiveCommitAtRef.current = performance.now();
          log("result", `${name}: ${name === "Move" ? "moved" : "scaled"} ${count} SubD control vertices.`);
        }, message => log("info", name + ": " + message));
        if (!plan.ok) { log("info", name + ": " + plan.message); return; }
        beginInteractiveSession(name, { ...options }, plan.ids, null, plan.move);
        return;
      }
      const hasNativeSelection=nativeSubDSelectionRef.current.length>0;
      const selectedAnyCage=selectedMeshIdsRef.current.some(id=>subdCagesRef.current.has(id));
      if (name === "ToNURBS") {
        log("info", `${name}: the native SubD workflow is not implemented yet; geometry was not changed.`);
        return;
      }
      if (hasNativeSelection && ["Move","Copy","Rotate","Scale","Mirror","PushPull","Inset","ExtrudeSubD"].includes(name)) {
        log("info", `${name}: this SubD component workflow is not wired yet. No geometry changed.`);
        return;
      }
      if (name==="Stitch" && /(?:^|\s)(?:Mode\s*=|ExactLoop\b|Seam[AB]\s*=)/i.test(parsed.rawArgs)) {
        const ids=[...selectedMeshIdsRef.current], [body,cap]=ids;
        const source=sceneMeshesRef.current, cages=subdCagesRef.current, props=archPropsMapRef.current;
        const picked=ids.map(liveChainCage);
        const help="Stitch Mode=ExactLoop SeamA=i:j SeamB=k:l — select the shell then its single planar cap. Zero-based vertex IDs; replaces the two inputs.";
        try {
          const [{stitchExactCap},{nativeSubDSources}]=await Promise.all([
            import("./app/stitchExactCap"), import("./app/rhino/refreshSubD"),
          ]);
          if (!body || !cap || body===cap || ids.length!==2 || selectedCurveIdsRef.current.length ||
              nativeSubDSelectionRef.current.length || subObjectRef.current || selectedMeshIdsRef.current.length!==2 ||
              ids.some((id,i)=>id!==selectedMeshIdsRef.current[i] || !picked[i] || picked[i]!==liveChainCage(id)) ||
              source!==sceneMeshesRef.current || cages!==subdCagesRef.current || props!==archPropsMapRef.current)
            throw Error(help);
          if (groupEditCtxRef.current || groupsRef.current.some(g=>g.ids.some(id=>ids.includes(id))) ||
              blockInstancesRef.current.some(g=>g.objectIds.some(id=>ids.includes(id))) ||
              [...historyLinksRef.current].some(([x,y])=>ids.includes(x)||ids.includes(y)))
            throw Error("Use standalone objects without group, block or history links.");
          const meshes=nativeSubDSources(ids,source,resultRef.current?.meshes ?? []);
          const side=(id:string)=>({cage:cages.get(id)!,mesh:meshes.get(id)!});
          const pa=props[body] ?? defaultArchProps(meshes.get(body));
          const pb=props[cap] ?? defaultArchProps(meshes.get(cap));
          if ((["materialId","customColor","customOpacity","customRoughness","customMetalness","level","category","phase"] as const)
              .some(k=>pa[k]!==pb[k]) || pb.mark || pb.comments)
            throw Error("Use matching finishes and an unannotated cap.");
          const joined=stitchExactCap(parsed.rawArgs,side(body),side(cap));
          const next=new Map(cages);
          next.set(body,joined.cage);
          next.delete(cap);
          const archPropsMap={...props};
          delete archPropsMap[cap];
          commit({subdCages:[...next],archPropsMap,sceneMeshes:source.filter(m=>m.id!==cap)
            .map(m=>m.id===body?joined.mesh:m),selectedMeshIds:[body],selectedCurveIds:[]});
          log("result",`Stitch ExactLoop: ${joined.count} control edges joined. Cap consumed; smooth shape may change. Existing seams are snapshots.`);
        } catch (e) {
          log("error","Stitch: "+(e instanceof Error?e.message:String(e)));
        }
        return;
      }
      if (isNativeSubDEdit(name) &&
          (name !== "Delete" || hasNativeSelection) &&
          ((name !== "DeleteFaces" && name !== "Fill") || (name === "Fill" && hasNativeFillOptions(parsed)) ||
            hasNativeSelection || selectedAnyCage || !resolveSelected().length)) {
        const deleting=name==="DeleteFaces" || name==="Delete";
        const need: SubObjectKind = deleting?"face":"edge";
        const live=new Set(sceneMeshesRef.current.map(m=>m.id));
        const forbidden=new Set([...lockedMeshIdsRef.current,...hiddenMeshIdsRef.current,...deletedMeshIdsRef.current]);
        const entries=nativeSubDSelectionRef.current.filter(p=>p.controlComponent?.kind===need &&
          live.has(p.meshId) && !forbidden.has(p.meshId) && subdCagesRef.current.has(p.meshId));
        if ((name==="Slide" || name==="InsertEdge" || name==="Stitch") && (entries.length!==nativeSubDSelectionRef.current.length || subObjectRef.current)) {
          log("info",name+": only visible, unlocked authored SubD control edges are supported."); return;
        }
        if(!entries.length) {
          if(name==="Delete") {log("info","Delete: select SubD faces. Edge/vertex deletion is not implemented.");return;}
          subDPostSelectRef.current=parsed;setSubDPostSelectKind(need);
          log("info", `${name}: select SubD ${need==="face"?"faces":"edges"}, then press Enter. Esc cancels.`);
          return;
        }
        stopSubDPostSelect();
        try {
          const source = subdCagesRef.current;
          const snapshot = sceneMeshesRef.current;
          const picks = nativeSubDSelectionRef.current;
          const original = isSoftCreaseEdit(name) ? new Map(source) : source;
          const archSnapshot = archPropsMapRef.current;
          const controller = isSoftCreaseEdit(name) ? new AbortController() : null;
          const edit = controller
            ? await (async () => {
              softCreaseAbort.current = controller;
              try {
                return await (await import("./app/softCreaseDialog")).promptSoftCrease(
                options, entries, original, snapshot, setSoftCreasePreview, controller.signal,
                rhinoOptionsRef.current.appearance.language === "zh-CN",
                );
              } finally {
                if (softCreaseAbort.current === controller) softCreaseAbort.current = null;
              }
            })()
            : await stageNativeSubDEdit(name, options, entries, source, snapshot, rhinoOptionsRef.current.units, archSnapshot);
          if (!edit || controller?.signal.aborted) return;
          if (controller && (snapshot !== sceneMeshesRef.current || source.size !== original.size ||
              [...original].some(([id,cage]) => source.get(id) !== cage) ||
              picks !== nativeSubDSelectionRef.current || entries.some(p =>
                hiddenMeshIdsRef.current.includes(p.meshId) || lockedMeshIdsRef.current.includes(p.meshId) ||
                deletedMeshIdsRef.current.includes(p.meshId)))) {
            log("info", "CreaseSubDEdge: selection or scene changed; preview discarded.");
            return;
          }
          if (!edit.ok) { log("info", edit.message); return; }
          if ((name==="Slide" || name==="InsertEdge" || name==="Stitch") && (picks!==nativeSubDSelectionRef.current || snapshot!==sceneMeshesRef.current ||
              (name==="Stitch" && archSnapshot!==archPropsMapRef.current) || entries.some(p=>!liveChainCage(p.meshId)))) {
            log("info",name+": selection or scene changed. Select again."); return;
          }
          if (source !== subdCagesRef.current) {
            log("info", `${name}: SubD changed during the edit. Select again.`);
            return;
          }
          const { nextCages, touched, changed } = edit;
          if(!changed){log("info",`${name}: no change.`);return;}
          if (edit.created) {
            if (snapshot !== sceneMeshesRef.current || picks !== nativeSubDSelectionRef.current ||
                entries.some(p => hiddenMeshIdsRef.current.includes(p.meshId) ||
                  lockedMeshIdsRef.current.includes(p.meshId) || deletedMeshIdsRef.current.includes(p.meshId))) {
              log("info", `${name}: source changed. Select again.`);
              return;
            }
            const id = uid("mesh");
            if (nextCages.has(id) || allMeshesNow().some(m => m.id === id)) throw Error("Object ID collision. Retry.");
            const cage = { ...edit.created.cage, name:uniqueMeshName(edit.created.cage.name) };
            const mesh = { ...subdCageToMesh(cage,id), ...edit.created.appearance };
            nextCages.set(id,cage);
            pushHistory();
            subdCagesRef.current = nextCages;
            commit({sceneMeshes:[...snapshot,mesh],selectedMeshIds:[id],selectedCurveIds:[]}, false);
            lastCreatedIdsRef.current = [id];
            syncNativeSubDSelection([]);
            log("result", `${name}: created ${cage.name} (${changed} faces); both inputs kept.`);
            return;
          }
          const next=sceneMeshesRef.current.flatMap(m=>{
            if(!touched.has(m.id))return [m];
            const c=nextCages.get(m.id);
            return c?[{...m,...subdCageToMesh(c,m.id)}]:[];
          });
          pushHistory();subdCagesRef.current=nextCages;
          commit({sceneMeshes:next,selectedMeshIds:selectedMeshIdsRef.current.filter(id=>!touched.has(id)||nextCages.has(id))},false);
          syncNativeSubDSelection(edit.postSelection ?? []);
          log("result", name==="Stitch" ? `Stitch: joined two SubDs along ${changed-1} shared control edge(s).` :
            `${name}: updated ${changed} SubD component(s).`);
        } catch(error) {
          log("error", `${name}: ${error instanceof Error?error.message:String(error)}`);
        }
        return;
      }

      /* Q-25B/Q-25: lazy drafting / mesh-analysis / clipping engines (cached). */
      const {
        computeContourCurves,
        computeMake2D,
        computeSectionCurves,
        computeSilhouetteCurves,
        fillMeshHoles,
        reduceMesh,
        repairMesh,
        unweldMesh,
        weldMesh,
      } = await loadLazyViewportOps();
      if (ownsAiSession?.() === false) return;
      const {
        clippingSectionPlane,
        computeAutoCPlane,
        createClippingSection,
        createClippingSectionFromAxis,
        extractClippingSliceMeshes,
        planeToCPlaneState,
        shrinkWrapMeshes,
        updateClippingSectionDrawing,
      } = await loadRhino8Module();
      if (!pendingEditCurrent() || ownsAiSession?.() === false) return;

      /* ---- Q-16B: .tomo3d.json project Save / SaveAs / Open ----
         Intercepted before every gap-fill pack (R6-11B also lists SaveAs)
         so Save/SaveAs always write the correct project schema and Open always
         opens the project picker. */
      if (name === "Save" || name === "SaveAs" || name === "SaveProject" || name === "SaveACopy") {
        const fileOpt = findOptString(options, ["File", "Filename", "Name", "Path"]);
        await saveTomo3DProject(fileOpt || undefined);
        return;
      }
      if (name === "Open" || name === "OpenProject") {
        triggerOpenProject();
        return;
      }
      /* Q-23B: ImportGH opens the Grasshopper picker (also intercepted in
         executeRawSingle, since ImportGH is not a catalog entry). */
      if (name === "ImportGH") {
        triggerImportGh();
        return;
      }

      /* ---- Q-18B: Live Selection Filter commands, handled in App BEFORE
         every lazy gap-fill pack. Bare `SelectionFilter` toggles the
         floating dock; the sub-object forms (Edges/Faces/Vertices/None)
         update the live filter state (and PointsOn grips) and show the
         dock — none of this may be delegated to a lazy pack that can
         only log. ---- */
      const selectionFilterResult = applySelectionFilterCommand(
        selectionFilterRef.current,
        name,
        selectionFilterOpenRef.current,
        parsed.rawArgs,
      );
      if (selectionFilterResult) {
        selectionFilterRef.current = selectionFilterResult.filter;
        setSelectionFilter(selectionFilterResult.filter);
        selectionFilterOpenRef.current = selectionFilterResult.open;
        setSelectionFilterOpen(selectionFilterResult.open);
        if (selectionFilterResult.pointsOn !== null) setPointsOn(selectionFilterResult.pointsOn);
        if (selectionFilterResult.kind === "Edges") setSubDSelectionMode("edge");
        else if (selectionFilterResult.kind === "Faces") setSubDSelectionMode("face");
        else if (selectionFilterResult.kind === "Vertices") setSubDSelectionMode("vertex");
        else if (selectionFilterResult.kind === "None") setSubDSelectionMode("auto");
        log("result", selectionFilterResult.message);
        return;
      }

      /*---- Q-20B: Live Sun & Shadow Study commands, handled in App BEFORE
         every lazy gap-fill pack. Bare `Sun`/`SunStudy` (catalog alias)
         toggles the floating SunStudyPanel, `SunOn` opens + syncs it and
         `SunOff` closes it — none of this may be delegated to a lazy pack
         that can only log. ----*/
      if (applySunStudyCommand(name)) {
        return;
      }

      /*---- Q-21B: Rhino 9 Layer State Manager commands, handled in App
         BEFORE every lazy gap-fill pack via dynamic import of
         ./rhino/layerStates so the entry chunk stays small. ----*/
      if (await handleLayerStateCommand(name, parsed.rawArgs, options)) {
        return;
      }

      /*---- Q-24B: Plug-in Manager + MIT UNA / UCL Space Syntax official
         plug-in commands, handled in App BEFORE every lazy gap-fill pack
         via dynamic import of ./plugins/sdk, ./plugins/mitUnaPlugin and
         ./plugins/uclSpaceSyntaxPlugin so the entry chunk stays small. ----*/
      if (await handlePluginCommand(name, parsed.rawArgs, options)) {
        return;
      }

      /* ---- Wave R6-7B: Rhino 6 Curves, Surfaces & Holes (gapFillR67.ts) ---- */
      if (
        await executeGapFillR67CommandLazy(name.toLowerCase(), parsed.rawArgs, {
          options,
          meshes: () => allMeshesNow(),
          selectedMeshes: () => resolveSelected(),
          curves: () => sceneCurvesRef.current,
          selectedCurves: () => resolveSelectedCurves(),
          selectedCurve: () => resolveSelectedCurve(),
          cursor: hoverPointRef.current as [number, number, number],
          addMesh: (mesh, label) => {
            finishCreatedMesh(mesh, label);
          },
          addCurve: (curve, label) => {
            finishCreatedCurve(curve, label);
          },
          addCurves: (curves, label) => {
            if (curves.length === 0) return;
            const stored = curves.map((curve) => {
              const s = clone(curve);
              s.id = uid("crv");
              s.name = uniqueCurveName(s.name || label);
              s.layer = activeLayerRef.current;
              s.color = s.color || ([61, 211, 245] as [number, number, number]);
              return s;
            });
            commit({
              sceneCurves: [...sceneCurvesRef.current, ...stored],
              selectedCurveIds: stored.map((s) => s.id as string),
            });
            lastCurveRef.current = stored[stored.length - 1] ?? null;
            log("result", `Created ${stored.length} curve(s) — ${label}.`);
          },
          updateMesh: (mesh) => {
            const source = allMeshesNow().find((m) => m.id === mesh.id);
            if (!source) return;
            const baked = bakeTransformed([source], () => clone(mesh), "replace");
            const nextArch = { ...archPropsMapRef.current };
            const newId = baked.newIds[0];
            if (newId && newId !== source.id && nextArch[source.id]) nextArch[newId] = nextArch[source.id];
            commit({
              sceneMeshes: baked.sceneMeshes,
              hiddenMeshIds: baked.hiddenMeshIds,
              selectedMeshIds: newId ? [newId] : [source.id],
              archPropsMap: nextArch,
            });
            lastCreatedIdsRef.current = newId ? [newId] : [];
          },
          updateCurve: (curve) => {
            const idx = sceneCurvesRef.current.findIndex((c) => c.id === curve.id);
            if (idx >= 0) {
              const stored = clone(curve);
              const next = [...sceneCurvesRef.current];
              next[idx] = stored;
              commit({ sceneCurves: next, selectedCurveIds: [curve.id as string] });
              lastCurveRef.current = stored;
            } else {
              finishCreatedCurve(curve, curve.name || "Curve");
            }
          },
          removeCurves: (ids) => {
            const drop = new Set(ids);
            commit({
              sceneCurves: sceneCurvesRef.current.filter((c) => !drop.has(c.id ?? "")),
              selectedCurveIds: selectedCurveIdsRef.current.filter((id) => !drop.has(id)),
            });
          },
          removeMeshes: (ids) => {
            const drop = new Set(ids);
            commit({
              sceneMeshes: sceneMeshesRef.current.filter((m) => !drop.has(m.id)),
              deletedMeshIds: Array.from(new Set([...deletedMeshIdsRef.current, ...ids])),
              selectedMeshIds: selectedMeshIdsRef.current.filter((id) => !drop.has(id)),
            });
          },
          setDisplayMode: (mode) => setDisplayMode(mode),
          setOverlays: (patch) => {
            const next = { ...analysisOverlaysRef.current, ...patch };
            analysisOverlaysRef.current = next;
            setAnalysisOverlays(next);
          },
          log: (kind, text) => log(kind, text),
        })
      ) {
        return;
      }

      // R68's mesh soup path duplicates originals and cannot preserve cage ownership.
      if (name === "Array") {
        if (!parsed.hasExplicitArgs) {
          const ids=resolveSelected().map(m=>m.id);
          ids.push(...resolveSelectedCurves().flatMap(c=>c.id ? [c.id] : []));
          beginInteractiveSession(name,{},ids);
          return;
        }
        if (/^mode\s*=\s*unitcell$/i.test(parsed.rawArgs.trim())) {
          if (!selectedMeshIdsRef.current.length && !selectedCurveIdsRef.current.length) {
            const session = startInteractiveSession("Array",{},[]);
            const selecting = updateInteractiveSelection({...session,cellPostSelect:true},[]);
            applyInteractiveOutcome({status:"continue",session:selecting,logMessage:selecting.prompt});
          } else {
            const sources = arraySources("Array");
            if (sources) applyInteractiveOutcome(beginCell(cplaneRef.current, sources.meshes, sources.curves));
          }
          return;
        }
        if (!explicitArrayComplete(parsed,"linear")) {
          log("error","Array: use Count and Step=x,y,z, or run Array on its own to pick two spacing points.");
          return;
        }
        commitLinearArray(undefined, options, "Array");
        return;
      }

      /* ---- Wave R6-8B: Rhino 6 Meshes, UDT & OSnap/Modeling Aids (gapFillR68.ts) ---- */
      if (
        await executeGapFillR68CommandLazy(name.toLowerCase(), parsed.rawArgs, {
          options,
          meshes: () => allMeshesNow(),
          selectedMeshes: () => resolveSelected(),
          curves: () => sceneCurvesRef.current,
          selectedCurves: () => resolveSelectedCurves(),
          selectedCurve: () => resolveSelectedCurve(),
          cursor: hoverPointRef.current as [number, number, number],
          lockedMeshIds: () => lockedMeshIdsRef.current,
          aids: aidsRef.current,
          addMesh: (mesh, label) => {
            finishCreatedMesh(mesh, label);
          },
          addMeshes: (meshes, label) => {
            if (meshes.length === 0) return;
            const stored = meshes.map((mesh) => {
              const s = clone(mesh);
              s.id = uid("mesh");
              s.name = uniqueMeshName(s.name || label);
              s.layer = activeLayerRef.current;
              return s;
            });
            commit({
              sceneMeshes: [...sceneMeshesRef.current, ...stored],
              selectedMeshIds: stored.map((s) => s.id),
              archPropsMap: {
                ...archPropsMapRef.current,
                ...Object.fromEntries(stored.map((s) => [s.id, defaultArchProps(s)])),
              },
            });
            lastCreatedIdsRef.current = stored.map((s) => s.id);
            log("result", `Created ${stored.length} mesh(es) — ${label}.`);
          },
          addCurve: (curve, label) => {
            finishCreatedCurve(curve, label);
          },
          addCurves: (curves, label) => {
            if (curves.length === 0) return;
            const stored = curves.map((curve) => {
              const s = clone(curve);
              s.id = uid("crv");
              s.name = uniqueCurveName(s.name || label);
              s.layer = activeLayerRef.current;
              s.color = s.color || ([61, 211, 245] as [number, number, number]);
              return s;
            });
            commit({
              sceneCurves: [...sceneCurvesRef.current, ...stored],
              selectedCurveIds: stored.map((s) => s.id as string),
            });
            lastCurveRef.current = stored[stored.length - 1] ?? null;
            log("result", `Created ${stored.length} curve(s) — ${label}.`);
          },
          updateMesh: (mesh) => {
            const source = allMeshesNow().find((m) => m.id === mesh.id);
            if (!source) return;
            const baked = bakeTransformed([source], () => clone(mesh), "replace");
            const nextArch = { ...archPropsMapRef.current };
            const newId = baked.newIds[0];
            if (newId && newId !== source.id && nextArch[source.id]) nextArch[newId] = nextArch[source.id];
            commit({
              sceneMeshes: baked.sceneMeshes,
              hiddenMeshIds: baked.hiddenMeshIds,
              selectedMeshIds: newId ? [newId] : [source.id],
              archPropsMap: nextArch,
            });
            lastCreatedIdsRef.current = newId ? [newId] : [];
          },
          updateCurve: (curve) => {
            const idx = sceneCurvesRef.current.findIndex((c) => c.id === curve.id);
            if (idx >= 0) {
              const stored = clone(curve);
              const next = [...sceneCurvesRef.current];
              next[idx] = stored;
              commit({ sceneCurves: next, selectedCurveIds: [curve.id as string] });
              lastCurveRef.current = stored;
            } else {
              finishCreatedCurve(curve, curve.name || "Curve");
            }
          },
          removeCurves: (ids) => {
            const drop = new Set(ids);
            commit({
              sceneCurves: sceneCurvesRef.current.filter((c) => !drop.has(c.id ?? "")),
              selectedCurveIds: selectedCurveIdsRef.current.filter((id) => !drop.has(id)),
            });
          },
          removeMeshes: (ids) => {
            const drop = new Set(ids);
            commit({
              sceneMeshes: sceneMeshesRef.current.filter((m) => !drop.has(m.id)),
              deletedMeshIds: Array.from(new Set([...deletedMeshIdsRef.current, ...ids])),
              selectedMeshIds: selectedMeshIdsRef.current.filter((id) => !drop.has(id)),
            });
          },
          selectMeshes: selectCommandMeshes,
          selectCurves: selectCommandCurves,
          setDisplayMode: (mode) => setDisplayMode(mode),
          setOverlays: (patch) => {
            const next = { ...analysisOverlaysRef.current, ...patch };
            analysisOverlaysRef.current = next;
            setAnalysisOverlays(next);
          },
          setAids: (patch) => setAids((prev) => ({ ...prev, ...patch })),
          setOsnapEnabled: (enabled) => setAids((prev) => (prev.osnap === enabled ? prev : { ...prev, osnap: enabled })),
          setOsnapFilter: (key, enabled) => {
            setOsnapFilters((prev) => ({ ...prev, [key]: enabled }) as typeof prev);
          },
          setOrthoAngleDeg: (deg) =>
            setRhinoOptions((prev) => ({ ...prev, modelingAids: { ...prev.modelingAids, orthoAngleDeg: deg } })),
          setGridSnapStep: (step) => {
            setRhinoOptions((prev) => ({ ...prev, modelingAids: { ...prev.modelingAids, gridSnapStep: step } }));
            setAids((prev) => ({ ...prev, gridSnapStep: step }));
          },
          setOsnapRadiusPx: (px) =>
            setRhinoOptions((prev) => ({ ...prev, modelingAids: { ...prev.modelingAids, osnapRadiusPx: px } })),
          setCplanePlane: (origin, normal) => {
            const cp = cplaneFromNormal(origin, normal, "RemapCPlane");
            if (cp) {
              cplaneRef.current = cp;
              setCplane(cp);
            }
          },
          log: (kind, text) => log(kind, text),
        })
      ) {
        return;
      }

      if (name === "ChangeToCurrentLayer" || name === "ChangeLayer") {
        const zh = rhinoOptionsRef.current.appearance.language === "zh-CN";
        const targetSpec = name === "ChangeLayer"
          ? namedLayerTarget(parsed.rawArgs, layersRef.current)
          : {name:activeLayerRef.current, create:false};
        if (!targetSpec) {
          log("error", zh ? '请指定唯一目标图层，例如 ChangeLayer Layer="首层 外墙"。'
            : 'Specify one target layer, e.g. ChangeLayer Layer="Ground Floor".');
          return;
        }
        const target = targetSpec.name;
        const plan = planLayerMove(target, name === "ChangeToCurrentLayer" && !!parsed.rawArgs.trim(), targetSpec.create);
        if (!plan.ok) {
          const message = plan.reason === "target"
            ? (zh ? "请选择可见、未锁定的目标图层。" : "Choose a visible, unlocked target layer.")
            : (zh ? "请先选择可编辑的完整普通对象；没有移动任何对象。"
                  : "Select editable whole ordinary objects first. No objects were moved.");
          log("error",name+": "+message);
          return;
        }
        if (!plan.patch) {
          log("info",zh ? "所选对象已在目标图层。" : "The selected objects are already on the target layer.");
          return;
        }
        commit(plan.patch);
        log("result",zh ? `已将 ${plan.count} 个对象移至「${target}」，可一次撤销。`
                        : `Moved ${plan.count} object(s) to “${target}”. Undo restores the batch.`);
        return;
      }

      /* ---- Wave R6-9A: Rhino 6 Workflow, Viewports, Layers, Blocks & Drafting Order (workflowCommandsR69.ts) ---- */
      if (
        await executeWorkflowCommandR69Lazy(name.toLowerCase(), parsed.rawArgs, {
          options,
          meshes: () => allMeshesNow(),
          selectedMeshes: () => resolveSelected(),
          curves: () => sceneCurvesRef.current,
          selectedCurves: () => resolveSelectedCurves(),
          selectedCurve: () => resolveSelectedCurve(),
          cursor: hoverPointRef.current as [number, number, number],
          selectedMeshIds: () => selectedMeshIdsRef.current,
          selectedCurveIds: () => selectedCurveIdsRef.current,
          hiddenMeshIds: () => hiddenMeshIdsRef.current,
          hiddenCurveIds: () => hiddenCurveIdsRef.current,
          lockedMeshIds: () => lockedMeshIdsRef.current,
          lockedCurveIds: () => lockedCurveIdsRef.current,
          layers: () => layersRef.current,
          activeLayer: () => activeLayerRef.current,
          annotations: () => annotationsRef.current,
          layoutSheet: () => layoutSheetRef.current,
          sceneLights: () => sceneLightsRef.current,
          selectedLightId: () => selectedLightIdRef.current,
          uvMappings: () => uvMappingsRef.current,
          clipboard: () => clipboardRef.current,
          viewportLayout: () => viewportLayoutRef.current,
          cameraPreset: () => cameraPresetRef.current,
          displayMode: () => displayModeRef.current,
          addMesh: (mesh, label) => {
            finishCreatedMesh(mesh, label);
          },
          addMeshes: (meshes, label) => {
            if (meshes.length === 0) return;
            const stored = meshes.map((mesh) => {
              const s = clone(mesh);
              s.id = uid("mesh");
              s.name = uniqueMeshName(s.name || label);
              s.layer = activeLayerRef.current;
              return s;
            });
            commit({
              sceneMeshes: [...sceneMeshesRef.current, ...stored],
              selectedMeshIds: stored.map((s) => s.id),
              archPropsMap: {
                ...archPropsMapRef.current,
                ...Object.fromEntries(stored.map((s) => [s.id, defaultArchProps(s)])),
              },
            });
            lastCreatedIdsRef.current = stored.map((s) => s.id);
            log("result", `Created ${stored.length} mesh(es) — ${label}.`);
          },
          addCurve: (curve, label) => {
            finishCreatedCurve(curve, label);
          },
          addCurves: (curves, label) => {
            if (curves.length === 0) return;
            const stored = curves.map((curve) => {
              const s = clone(curve);
              s.id = uid("crv");
              s.name = uniqueCurveName(s.name || label);
              s.layer = activeLayerRef.current;
              s.color = s.color || ([61, 211, 245] as [number, number, number]);
              return s;
            });
            commit({
              sceneCurves: [...sceneCurvesRef.current, ...stored],
              selectedCurveIds: stored.map((s) => s.id as string),
            });
            lastCurveRef.current = stored[stored.length - 1] ?? null;
            log("result", `Created ${stored.length} curve(s) — ${label}.`);
          },
          updateMesh: (mesh) => {
            const source = allMeshesNow().find((m) => m.id === mesh.id);
            if (!source) return;
            const baked = bakeTransformed([source], () => clone(mesh), "replace");
            const nextArch = { ...archPropsMapRef.current };
            const newId = baked.newIds[0];
            if (newId && newId !== source.id && nextArch[source.id]) nextArch[newId] = nextArch[source.id];
            commit({
              sceneMeshes: baked.sceneMeshes,
              hiddenMeshIds: baked.hiddenMeshIds,
              selectedMeshIds: newId ? [newId] : [source.id],
              archPropsMap: nextArch,
            });
            lastCreatedIdsRef.current = newId ? [newId] : [];
          },
          updateCurve: (curve) => {
            const idx = sceneCurvesRef.current.findIndex((cv) => cv.id === curve.id);
            if (idx >= 0) {
              const stored = clone(curve);
              const next = [...sceneCurvesRef.current];
              next[idx] = stored;
              commit({ sceneCurves: next, selectedCurveIds: [curve.id as string] });
              lastCurveRef.current = stored;
            } else {
              finishCreatedCurve(curve, curve.name || "Curve");
            }
          },
          removeCurves: (ids) => {
            const drop = new Set(ids);
            commit({
              sceneCurves: sceneCurvesRef.current.filter((cv) => !drop.has(cv.id ?? "")),
              selectedCurveIds: selectedCurveIdsRef.current.filter((id) => !drop.has(id)),
            });
          },
          removeMeshes: (ids) => {
            const drop = new Set(ids);
            commit({
              sceneMeshes: sceneMeshesRef.current.filter((m) => !drop.has(m.id)),
              deletedMeshIds: Array.from(new Set([...deletedMeshIdsRef.current, ...ids])),
              selectedMeshIds: selectedMeshIdsRef.current.filter((id) => !drop.has(id)),
            });
          },
          selectMeshes: selectCommandMeshes,
          selectCurves: selectCommandCurves,
          setHiddenMeshIds: (ids) => commit({ hiddenMeshIds: ids }),
          setHiddenCurveIds: (ids) => commit({ hiddenCurveIds: ids }),
          setLockedMeshIds: (ids) => commit({ lockedMeshIds: ids }),
          setLockedCurveIds: (ids) => commit({ lockedCurveIds: ids }),
          setLayers: (next) => commit({ layers: next }),
          setActiveLayer: (layerName) => commit({ activeLayer: layerName }),
          setAnnotations: (next) => {
            annotationsRef.current = next;
            setAnnotations(next);
          },
          setLayoutSheet: commandLayout.write,
          setLayoutOpen: commandLayout.show,
          setDisplayMode: (mode) => setDisplayMode(mode),
          setCameraPreset: (preset) => { if (commandLayout.current()) setCameraPreset(preset); },
          setViewportLayout: (layout) => { if (commandLayout.current()) setViewportLayout(layout); },
          setClippingEnabled: (enabled, patch) => {
            const next = { ...clippingPlaneRef.current, ...(patch ?? {}), enabled };
            clippingPlaneRef.current = next;
            setClippingPlane(next);
          },
          setTurntable: (on) => {
            turntableRef.current = on;
            setTurntable(on);
          },
          setPointsOn: (on) => setPointsOn(on),
          setSceneLights: (lights) => {
            sceneLightsRef.current = lights;
            setSceneLights(lights);
          },
          setSelectedLightId: (id) => {
            selectedLightIdRef.current = id;
            setSelectedLightId(id);
          },
          setUvMappings: (mappings) => {
            uvMappingsRef.current = mappings;
            setUvMappings(mappings);
          },
          setMappingWidgetVisible: (visible) => {
            mappingWidgetVisibleRef.current = visible;
            setMappingWidgetVisible(visible);
          },
          setClipboard: (clip) => {
            clipboardRef.current = clip;
            clipboardBlockLinksRef.current = [];
          },
          setCplane: (cp) => {
            cplaneRef.current = cp;
            setCplane(cp);
          },
          getCplane: () => cplaneRef.current,
          fitAll: () => setFitSignal((s) => s + 1),
          fitSelected: () => setFitSelectedSignal((s) => s + 1),
          captureViewport: () => setCaptureSignal((s) => s + 1),
          openOptions: (section) => {
            if (section) setOptionsSection(section);
            setOptionsOpen(true);
          },
          clearUndo: () => {
            documentStore.clear();
          },
          purgeRecordHistory: () => {
            if (historyLinksRef.current.size) pushHistory();
            historyLinksRef.current.clear();
          },
          executeRaw: (raw) => {
            actionsRef.current.executeRaw(raw);
          },
          repeatLast: () => {
            const prevCommand = lastNonEnterCommandRef.current;
            if (prevCommand) {
              lastExecutedRef.current = { ...prevCommand, options: { ...prevCommand.options } };
              setLastCommand(prevCommand.spec.name);
              void executeParsed({ ...prevCommand, options: { ...prevCommand.options } });
            } else {
              actionsRef.current.repeatLast();
            }
          },
          lastCommandName: () => lastNonEnterCommandRef.current?.spec.name ?? "",
          commandNames: () => RHINO_COMMAND_CATALOG.map((specEntry) => specEntry.name),
          downloadText: (filename, text) => {
            try {
              const blob = new Blob([text], { type: "application/json" });
              const url = URL.createObjectURL(blob);
              const anchor = document.createElement("a");
              anchor.href = url;
              anchor.download = filename;
              document.body.appendChild(anchor);
              anchor.click();
              anchor.remove();
              URL.revokeObjectURL(url);
            } catch {
              /* download is best-effort in the browser preview */
            }
          },
          setStatus: (text) => setStatus(text),
          log: (kind, text) => log(kind, text),
        })
      ) {
        return;
      }

      /* ---- Wave R6-10B: Promoted partials + Sel* suite + Animation/Render/Camera (gapFillR610.ts) ---- */
      if (
        await executeGapFillR610CommandLazy(name.toLowerCase(), parsed.rawArgs, {
          getModelUnits: () => rhinoOptionsRef.current.units,
          options,
          meshes: () => allMeshesNow(),
          selectedMeshes: () => resolveSelected(),
          curves: () => sceneCurvesRef.current,
          selectedCurves: () => resolveSelectedCurves(),
          selectedCurve: () => resolveSelectedCurve(),
          cursor: hoverPointRef.current as [number, number, number],
          selectedMeshIds: () => selectedMeshIdsRef.current,
          selectedCurveIds: () => selectedCurveIdsRef.current,
          hiddenMeshIds: () => hiddenMeshIdsRef.current,
          hiddenCurveIds: () => hiddenCurveIdsRef.current,
          lockedMeshIds: () => lockedMeshIdsRef.current,
          lockedCurveIds: () => lockedCurveIdsRef.current,
          layers: () => layersRef.current,
          activeLayer: () => activeLayerRef.current,
          annotations: () => annotationsRef.current,
          sceneLights: () => sceneLightsRef.current,
          selectedLightId: () => selectedLightIdRef.current,
          displayMode: () => displayModeRef.current,
          cameraPreset: () => cameraPresetRef.current,
          viewportLayout: () => viewportLayoutRef.current,
          historyLinks: () => historyLinksRef.current,
          addMesh: (mesh, label) => {
            finishCreatedMesh(mesh, label);
          },
          addMeshes: (meshes, label) => {
            if (meshes.length === 0) return;
            const stored = meshes.map((mesh) => {
              const s = clone(mesh);
              s.id = uid("mesh");
              s.name = uniqueMeshName(s.name || label);
              s.layer = activeLayerRef.current;
              return s;
            });
            commit({
              sceneMeshes: [...sceneMeshesRef.current, ...stored],
              selectedMeshIds: stored.map((s) => s.id),
              archPropsMap: {
                ...archPropsMapRef.current,
                ...Object.fromEntries(stored.map((s) => [s.id, defaultArchProps(s)])),
              },
            });
            lastCreatedIdsRef.current = stored.map((s) => s.id);
            log("result", `Created ${stored.length} mesh(es) — ${label}.`);
          },
          addCurve: (curve, label) => {
            finishCreatedCurve(curve, label);
          },
          addCurves: (curves, label) => {
            if (curves.length === 0) return;
            const stored = curves.map((curve) => {
              const s = clone(curve);
              s.id = uid("crv");
              s.name = uniqueCurveName(s.name || label);
              s.layer = activeLayerRef.current;
              s.color = s.color || ([61, 211, 245] as [number, number, number]);
              return s;
            });
            commit({
              sceneCurves: [...sceneCurvesRef.current, ...stored],
              selectedCurveIds: stored.map((s) => s.id as string),
            });
            lastCurveRef.current = stored[stored.length - 1] ?? null;
            log("result", `Created ${stored.length} curve(s) — ${label}.`);
          },
          updateMesh: (mesh) => {
            const source = allMeshesNow().find((m) => m.id === mesh.id);
            if (!source) return;
            const baked = bakeTransformed([source], () => clone(mesh), "replace");
            const nextArch = { ...archPropsMapRef.current };
            const newId = baked.newIds[0];
            if (newId && newId !== source.id && nextArch[source.id]) nextArch[newId] = nextArch[source.id];
            commit({
              sceneMeshes: baked.sceneMeshes,
              hiddenMeshIds: baked.hiddenMeshIds,
              selectedMeshIds: newId ? [newId] : [source.id],
              archPropsMap: nextArch,
            });
            lastCreatedIdsRef.current = newId ? [newId] : [];
          },
          updateCurve: (curve) => {
            const idx = sceneCurvesRef.current.findIndex((cv) => cv.id === curve.id);
            if (idx >= 0) {
              const stored = clone(curve);
              const next = [...sceneCurvesRef.current];
              next[idx] = stored;
              commit({ sceneCurves: next, selectedCurveIds: [curve.id as string] });
              lastCurveRef.current = stored;
            } else {
              finishCreatedCurve(curve, curve.name || "Curve");
            }
          },
          removeCurves: (ids) => {
            const drop = new Set(ids);
            commit({
              sceneCurves: sceneCurvesRef.current.filter((cv) => !drop.has(cv.id ?? "")),
              selectedCurveIds: selectedCurveIdsRef.current.filter((id) => !drop.has(id)),
            });
          },
          removeMeshes: (ids) => {
            const drop = new Set(ids);
            commit({
              sceneMeshes: sceneMeshesRef.current.filter((m) => !drop.has(m.id)),
              deletedMeshIds: Array.from(new Set([...deletedMeshIdsRef.current, ...ids])),
              selectedMeshIds: selectedMeshIdsRef.current.filter((id) => !drop.has(id)),
            });
          },
          selectMeshes: selectCommandMeshes,
          selectCurves: selectCommandCurves,
          setHiddenMeshIds: (ids) => commit({ hiddenMeshIds: ids }),
          setHiddenCurveIds: (ids) => commit({ hiddenCurveIds: ids }),
          setAnnotations: (next) => {
            annotationsRef.current = next;
            setAnnotations(next);
          },
          setDisplayMode: (mode) => setDisplayMode(mode),
          setCameraPreset: (preset) => setCameraPreset(preset),
          setViewportLayout: (layout) => setViewportLayout(layout),
          setTurntable: (on) => {
            turntableRef.current = on;
            setTurntable(on);
          },
          setPointsOn: (on) => setPointsOn(on),
          setSceneLights: (lights) => {
            sceneLightsRef.current = lights;
            setSceneLights(lights);
          },
          setSelectedLightId: (id) => {
            selectedLightIdRef.current = id;
            setSelectedLightId(id);
          },
          setCplane: (cp) => {
            cplaneRef.current = cp;
            setCplane(cp);
          },
          getCplane: () => cplaneRef.current,
          fitAll: () => setFitSignal((s) => s + 1),
          fitSelected: () => setFitSelectedSignal((s) => s + 1),
          captureViewport: () => setCaptureSignal((s) => s + 1),
          openOptions: (section) => {
            if (section) setOptionsSection(section);
            setOptionsOpen(true);
          },
          executeRaw: (raw) => {
            actionsRef.current.executeRaw(raw);
          },
          undo: () => doUndo(),
          redo: () => doRedo(),
          downloadText: (filename, text) => {
            try {
              const blob = new Blob([text], { type: "application/json" });
              const url = URL.createObjectURL(blob);
              const anchor = document.createElement("a");
              anchor.href = url;
              anchor.download = filename;
              document.body.appendChild(anchor);
              anchor.click();
              anchor.remove();
              URL.revokeObjectURL(url);
            } catch {
              /* download is best-effort in the browser preview */
            }
          },
          setStatus: (text) => setStatus(text),
          log: (kind, text) => log(kind, text),
        }, validR610)
      ) {
        return;
      }

      /* ---- Wave R6-11B: Final 134 Rhino 6.0 commands (gapFillR611.ts) ---- */
      if (
        await executeGapFillR611CommandLazy(name.toLowerCase(), parsed.rawArgs, {
          options,
          meshes: () => allMeshesNow(),
          selectedMeshes: () => resolveSelected(),
          curves: () => sceneCurvesRef.current,
          selectedCurves: () => resolveSelectedCurves(),
          selectedCurve: () => resolveSelectedCurve(),
          cursor: hoverPointRef.current as [number, number, number],
          selectedMeshIds: () => selectedMeshIdsRef.current,
          selectedCurveIds: () => selectedCurveIdsRef.current,
          hiddenMeshIds: () => hiddenMeshIdsRef.current,
          hiddenCurveIds: () => hiddenCurveIdsRef.current,
          lockedMeshIds: () => lockedMeshIdsRef.current,
          lockedCurveIds: () => lockedCurveIdsRef.current,
          layers: () => layersRef.current,
          activeLayer: () => activeLayerRef.current,
          addMesh: (mesh, label) => {
            finishCreatedMesh(mesh, label);
          },
          addMeshes: (meshes, label) => {
            if (meshes.length === 0) return;
            const stored = meshes.map((mesh) => {
              const s = clone(mesh);
              s.id = uid("mesh");
              s.name = uniqueMeshName(s.name || label);
              s.layer = activeLayerRef.current;
              return s;
            });
            commit({
              sceneMeshes: [...sceneMeshesRef.current, ...stored],
              selectedMeshIds: stored.map((s) => s.id),
              archPropsMap: {
                ...archPropsMapRef.current,
                ...Object.fromEntries(stored.map((s) => [s.id, defaultArchProps(s)])),
              },
            });
            lastCreatedIdsRef.current = stored.map((s) => s.id);
            log("result", `Created ${stored.length} mesh(es) — ${label}.`);
          },
          addCurve: (curve, label) => {
            finishCreatedCurve(curve, label);
          },
          addCurves: (curves, label) => {
            if (curves.length === 0) return;
            const stored = curves.map((curve) => {
              const s = clone(curve);
              s.id = uid("crv");
              s.name = uniqueCurveName(s.name || label);
              s.layer = activeLayerRef.current;
              s.color = s.color || ([61, 211, 245] as [number, number, number]);
              return s;
            });
            commit({
              sceneCurves: [...sceneCurvesRef.current, ...stored],
              selectedCurveIds: stored.map((s) => s.id as string),
            });
            lastCurveRef.current = stored[stored.length - 1] ?? null;
            log("result", `Created ${stored.length} curve(s) — ${label}.`);
          },
          updateMesh: (mesh) => {
            const source = allMeshesNow().find((m) => m.id === mesh.id);
            if (!source) return;
            const baked = bakeTransformed([source], () => clone(mesh), "replace");
            const nextArch = { ...archPropsMapRef.current };
            const newId = baked.newIds[0];
            if (newId && newId !== source.id && nextArch[source.id]) nextArch[newId] = nextArch[source.id];
            commit({
              sceneMeshes: baked.sceneMeshes,
              hiddenMeshIds: baked.hiddenMeshIds,
              selectedMeshIds: newId ? [newId] : [source.id],
              archPropsMap: nextArch,
            });
            lastCreatedIdsRef.current = newId ? [newId] : [];
          },
          updateCurve: (curve) => {
            const idx = sceneCurvesRef.current.findIndex((cv) => cv.id === curve.id);
            if (idx >= 0) {
              const stored = clone(curve);
              const next = [...sceneCurvesRef.current];
              next[idx] = stored;
              commit({ sceneCurves: next, selectedCurveIds: [curve.id as string] });
              lastCurveRef.current = stored;
            } else {
              finishCreatedCurve(curve, curve.name || "Curve");
            }
          },
          removeCurves: (ids) => {
            const drop = new Set(ids);
            commit({
              sceneCurves: sceneCurvesRef.current.filter((cv) => !drop.has(cv.id ?? "")),
              selectedCurveIds: selectedCurveIdsRef.current.filter((id) => !drop.has(id)),
            });
          },
          removeMeshes: (ids) => {
            const drop = new Set(ids);
            commit({
              sceneMeshes: sceneMeshesRef.current.filter((m) => !drop.has(m.id)),
              deletedMeshIds: Array.from(new Set([...deletedMeshIdsRef.current, ...ids])),
              selectedMeshIds: selectedMeshIdsRef.current.filter((id) => !drop.has(id)),
            });
          },
          selectMeshes: selectCommandMeshes,
          selectCurves: selectCommandCurves,
          setHiddenMeshIds: (ids) => commit({ hiddenMeshIds: ids }),
          setHiddenCurveIds: (ids) => commit({ hiddenCurveIds: ids }),
          setLockedMeshIds: (ids) => commit({ lockedMeshIds: ids }),
          setLockedCurveIds: (ids) => commit({ lockedCurveIds: ids }),
          setLayers: (layers) => commit({ layers }),
          setActiveLayer: (n) => commit({ activeLayer: n }),
          setPointsOn: (on) => setPointsOn(on),
          fitAll: () => setFitSignal((s) => s + 1),
          fitSelected: () => setFitSelectedSignal((s) => s + 1),
          captureViewport: () => setCaptureSignal((s) => s + 1),
          openOptions: (section) => {
            if (section) setOptionsSection(section);
            setOptionsOpen(true);
          },
          executeRaw: (raw) => {
            actionsRef.current.executeRaw(raw);
          },
          undo: () => doUndo(),
          redo: () => doRedo(),
          cancelPrompt: () => actionsRef.current.cancelPrompt(),
          downloadText: (filename, text) => {
            try {
              const blob = new Blob([text], { type: "application/json" });
              const url = URL.createObjectURL(blob);
              const anchor = document.createElement("a");
              anchor.href = url;
              anchor.download = filename;
              document.body.appendChild(anchor);
              anchor.click();
              anchor.remove();
              URL.revokeObjectURL(url);
            } catch {
              /* download is best-effort in the browser preview */
            }
          },
          setStatus: (text) => setStatus(text),
          log: (kind, text) => log(kind, text),
        })
      ) {
        return;
      }

      /* ---- Rhino 9 SubD & NURBS commands (live Catmull-Clark engine) ---- */
      const lastSubDEntry = (): { id: string; cage: SubDCage } | null => {
        const ids = [...subdCagesRef.current.keys()];
        for (let i = ids.length - 1; i >= 0; i -= 1) {
          const id = ids[i] as string;
          const cage = subdCagesRef.current.get(id);
          if (cage && allMeshesNow().some((m) => m.id === id)) return { id, cage };
        }
        return null;
      };
      const selectedSubDEntries = (): Array<{ id: string; cage: SubDCage }> =>
        selectedMeshIdsRef.current.flatMap((id) => {
          const cage = subdCagesRef.current.get(id);
          return cage ? [{ id, cage }] : [];
        });
      const resolveSubDEntries = (): Array<{ id: string; cage: SubDCage }> => {
        const selected = selectedSubDEntries();
        if (selected.length > 0) return selected;
        const last = lastSubDEntry();
        return last ? [last] : [];
      };
      const commitSubDEntries = (
        entries: Array<{ id: string; cage: SubDCage }>,
        record = true,
      ): Map<string, TriMeshData> => {
        if (record) pushHistory();
        const meshesById = new Map(
          entries.map((e) => [e.id, subdCageToMesh(e.cage, e.id)] as const),
        );
        let nextScene = sceneMeshesRef.current.map((m) => meshesById.get(m.id) ?? m);
        let nextHidden = hiddenMeshIdsRef.current;
        const blueprintIds = new Set((resultRef.current?.meshes ?? []).map((m) => m.id));
        for (const entry of entries) {
          subdCagesRef.current.set(entry.id, entry.cage);
          if (!nextScene.some((m) => m.id === entry.id)) {
            nextScene = [...nextScene, meshesById.get(entry.id) as TriMeshData];
            if (blueprintIds.has(entry.id) && !nextHidden.includes(entry.id)) {
              nextHidden = [...nextHidden, entry.id];
            }
          }
        }
        commit({
          sceneMeshes: nextScene,
          hiddenMeshIds: nextHidden,
          selectedMeshIds: entries.map((e) => e.id),
        }, false);
        lastCreatedIdsRef.current = entries.map((e) => e.id);
        return meshesById;
      };
      const createSubDObject = (cage: SubDCage): TriMeshData => {
        const created = finishCreatedMesh(subdCageToMesh(cage, ""), cage.name, cage.color, cage);
        cage.layer = created.layer;
        cage.name = created.name;
        subdCagesRef.current.set(created.id, cage);
        const stats = computeMeshStats(created);
        log(
          "info",
          `${created.name}: SubD cage ${cage.vertices.length} verts / ${cage.faces.length} faces, ` +
            `smooth level ${cage.level} -> ${stats.triangles} triangles. Tab toggles Smooth/Box Cage, ToNURBS converts.`,
        );
        return created;
      };
      const applyToSubD = (
        label: string,
        operation: (cage: SubDCage) => SubDCage,
        success: (cage: SubDCage) => string,
      ): boolean => {
        const target = resolveSubDEntries()[0];
        if (!target) {
          log("info", `${label}: no SubD object yet — run SubDBox/SubDSphere first.`);
          return false;
        }
        const next = operation(cloneSubDCage(target.cage));
        next.name = target.cage.name;
        next.layer = target.cage.layer;
        commitSubDEntries([{ id: target.id, cage: next }]);
        log("result", success(next));
        return true;
      };

      /* ---- Wave R9-2B: 83 remaining Rhino 9.0 commands (gapFillR92.ts) ---- */
      if (
        await executeGapFillR92CommandLazy(name.toLowerCase(), parsed.rawArgs, {
          options,
          meshes: () => allMeshesNow(),
          selectedMeshes: () => resolveSelected(),
          curves: () => sceneCurvesRef.current,
          selectedCurves: () => resolveSelectedCurves(),
          selectedCurve: () => resolveSelectedCurve(),
          cursor: hoverPointRef.current as [number, number, number],
          selectedMeshIds: () => selectedMeshIdsRef.current,
          selectedCurveIds: () => selectedCurveIdsRef.current,
          hiddenMeshIds: () => hiddenMeshIdsRef.current,
          hiddenCurveIds: () => hiddenCurveIdsRef.current,
          lockedMeshIds: () => lockedMeshIdsRef.current,
          lockedCurveIds: () => lockedCurveIdsRef.current,
          layers: () => layersRef.current,
          activeLayer: () => activeLayerRef.current,
          annotations: () => annotationsRef.current,
          layoutSheet: () => layoutSheetRef.current,
          clippingPlane: () => clippingPlaneRef.current,
          cameraPreset: () => cameraPresetRef.current,
          clipboard: () => clipboardRef.current,
          subDCages: () => subdCagesRef.current,
          addMesh: (mesh, label) => {
            finishCreatedMesh(mesh, label);
          },
          addMeshes: (meshes, label) => {
            if (meshes.length === 0) return;
            const stored = meshes.map((mesh) => {
              const s = clone(mesh);
              s.id = uid("mesh");
              s.name = uniqueMeshName(s.name || label);
              s.layer = activeLayerRef.current;
              return s;
            });
            commit({
              sceneMeshes: [...sceneMeshesRef.current, ...stored],
              selectedMeshIds: stored.map((s) => s.id),
              archPropsMap: {
                ...archPropsMapRef.current,
                ...Object.fromEntries(stored.map((s) => [s.id, defaultArchProps(s)])),
              },
            });
            lastCreatedIdsRef.current = stored.map((s) => s.id);
            log("result", `Created ${stored.length} mesh(es) — ${label}.`);
          },
          addCurve: (curve, label) => {
            finishCreatedCurve(curve, label);
          },
          addCurves: (curves, label) => {
            if (curves.length === 0) return;
            const stored = curves.map((curve) => {
              const s = clone(curve);
              s.id = uid("crv");
              s.name = uniqueCurveName(s.name || label);
              s.layer = activeLayerRef.current;
              s.color = s.color || ([61, 211, 245] as [number, number, number]);
              return s;
            });
            commit({
              sceneCurves: [...sceneCurvesRef.current, ...stored],
              selectedCurveIds: stored.map((s) => s.id as string),
            });
            lastCurveRef.current = stored[stored.length - 1] ?? null;
            log("result", `Created ${stored.length} curve(s) — ${label}.`);
          },
          updateMesh: (mesh) => {
            const source = allMeshesNow().find((m) => m.id === mesh.id);
            if (!source) return;
            const baked = bakeTransformed([source], () => clone(mesh), "replace");
            const nextArch = { ...archPropsMapRef.current };
            const newId = baked.newIds[0];
            if (newId && newId !== source.id && nextArch[source.id]) nextArch[newId] = nextArch[source.id];
            commit({
              sceneMeshes: baked.sceneMeshes,
              hiddenMeshIds: baked.hiddenMeshIds,
              selectedMeshIds: newId ? [newId] : [source.id],
              archPropsMap: nextArch,
            });
            lastCreatedIdsRef.current = newId ? [newId] : [];
          },
          updateCurve: (curve) => {
            const idx = sceneCurvesRef.current.findIndex((cv) => cv.id === curve.id);
            if (idx >= 0) {
              const stored = clone(curve);
              const next = [...sceneCurvesRef.current];
              next[idx] = stored;
              commit({ sceneCurves: next, selectedCurveIds: [curve.id as string] });
              lastCurveRef.current = stored;
            } else {
              finishCreatedCurve(curve, curve.name || "Curve");
            }
          },
          removeCurves: (ids) => {
            const drop = new Set(ids);
            commit({
              sceneCurves: sceneCurvesRef.current.filter((cv) => !drop.has(cv.id ?? "")),
              selectedCurveIds: selectedCurveIdsRef.current.filter((id) => !drop.has(id)),
            });
          },
          removeMeshes: (ids) => {
            const drop = new Set(ids);
            commit({
              sceneMeshes: sceneMeshesRef.current.filter((m) => !drop.has(m.id)),
              deletedMeshIds: Array.from(new Set([...deletedMeshIdsRef.current, ...ids])),
              selectedMeshIds: selectedMeshIdsRef.current.filter((id) => !drop.has(id)),
            });
          },
          selectMeshes: selectCommandMeshes,
          selectCurves: selectCommandCurves,
          setHiddenMeshIds: (ids) => commit({ hiddenMeshIds: ids }),
          setHiddenCurveIds: (ids) => commit({ hiddenCurveIds: ids }),
          setLockedMeshIds: (ids) => commit({ lockedMeshIds: ids }),
          setLockedCurveIds: (ids) => commit({ lockedCurveIds: ids }),
          setLayers: (layers) => commit({ layers }),
          setActiveLayer: (n) => commit({ activeLayer: n }),
          setAnnotations: (next) => {
            annotationsRef.current = next;
            setAnnotations(next);
          },
          setLayoutSheet: commandLayout.write,
          setLayoutOpen: commandLayout.show,
          setClippingPlane: (enabled, patch) => {
            const next = { ...clippingPlaneRef.current, ...(patch ?? {}), enabled };
            clippingPlaneRef.current = next;
            setClippingPlane(next);
          },
          setCameraPreset: (preset) => setCameraPreset(preset),
          setPointsOn: (on) => setPointsOn(on),
          setClipboard: (clip) => {
            clipboardRef.current = clip;
            clipboardBlockLinksRef.current = [];
          },
          addSubDCage: (cage) => {
            createSubDObject(cage);
          },
          commitSubDCage: (id, cage) => {
            commitSubDEntries([{ id, cage }]);
          },
          fitAll: () => setFitSignal((s) => s + 1),
          fitSelected: () => setFitSelectedSignal((s) => s + 1),
          captureViewport: () => setCaptureSignal((s) => s + 1),
          openOptions: (section) => {
            if (section) setOptionsSection(section);
            setOptionsOpen(true);
          },
          executeRaw: (raw) => {
            actionsRef.current.executeRaw(raw);
          },
          undo: () => doUndo(),
          redo: () => doRedo(),
          cancelPrompt: () => actionsRef.current.cancelPrompt(),
          downloadText: (filename, text) => {
            try {
              const blob = new Blob([text], { type: "application/json" });
              const url = URL.createObjectURL(blob);
              const anchor = document.createElement("a");
              anchor.href = url;
              anchor.download = filename;
              document.body.appendChild(anchor);
              anchor.click();
              anchor.remove();
              URL.revokeObjectURL(url);
            } catch {
              /* download is best-effort in the browser preview */
            }
          },
          setStatus: (text) => setStatus(text),
          log: (kind, text) => log(kind, text),
        }, capturePackValidity)
      ) {
        return;
      }

      if (
        name === "SubDBox" ||
        name === "SubDSphere" ||
        name === "SubDCylinder" ||
        name === "SubDTorus" ||
        name === "SubDPlane" ||
        name === "SubDCone"
      ) {
        const origin = centerVec();
        let cage: SubDCage;
        if (name === "SubDBox") {
          cage = createSubDBoxCage(
            num(["Width", "W"], 10),
            num(["Depth", "D"], 10),
            num(["Height", "H"], 10),
            origin,
          );
        } else if (name === "SubDSphere") {
          cage = createSubDSphereCage(num(["Radius", "R"], 5), origin);
        } else if (name === "SubDCylinder") {
          cage = createSubDCylinderCage(
            num(["Radius", "R"], 5),
            num(["Height", "H"], 10),
            Math.round(num(["Segments", "Sides"], 12)),
            origin,
          );
        } else if (name === "SubDTorus") {
          cage = createSubDTorusCage(
            num(["MajorRadius", "Major", "R"], 10),
            num(["MinorRadius", "Minor", "r"], 3),
            Math.round(num(["USegments", "uSegments"], 16)),
            Math.round(num(["VSegments", "vSegments"], 10)),
            origin,
          );
        } else if (name === "SubDCone") {
          cage = createSubDConeCage(
            num(["Radius", "R"], 5),
            num(["Height", "H"], 10),
            Math.round(num(["Segments", "Sides"], 12)),
            origin,
            num(["TopRadius"], 0),
          );
        } else {
          cage = createSubDPlaneCage(
            num(["Width", "W"], 10),
            num(["Height", "Depth", "H", "D"], 10),
            Math.round(num(["SegmentsX", "SX", "XSegments"], 4)),
            Math.round(num(["SegmentsY", "SY", "YSegments"], 4)),
            origin,
          );
        }
        cage.layer = activeLayerRef.current;
        createSubDObject(cage);
        return;
      }
      /* ---- Rhino 7 SubD suite (R7-1B, subdR7.ts) ---- */
      const subdOptBool = (key: string, fallback: boolean): boolean => {
        const raw = options[key];
        return raw === undefined ? fallback : raw.toLowerCase() === "true" || raw === "1";
      };
      if (name === "SubDLoft") {
        if (!parsed.hasExplicitArgs) {
          beginLoft(selectedCurveIdsRef.current, resolveSelectedCurves(), subdCageToMesh, createSubDObject, uid("loft-preview"));
          return;
        }
        const order = new Map(selectedCurveIdsRef.current.map((id, i) => [id, i]));
        const selected = resolveSelectedCurves().sort((a,b) => (order.get(a.id ?? "") ?? 0) - (order.get(b.id ?? "") ?? 0));
        const first = selected[0];
        const sameKind = first && selected.every(c => c.closed === first.closed);
        const valid = selected.every(c => {
          const points = c.points;
          const unique = new Set(points.map(v => `${v.x}:${v.y}:${v.z}`));
          return unique.size >= (c.closed ? 3 : 2) && points.every(v => [v.x,v.y,v.z].every(Number.isFinite));
        });
        if (selected.length < 2 || !sameKind || !valid) {
          log("info", lang === "zh-CN" ? "SubDLoft：按顺序选择至少两条有效截线，不要混用开放和闭合曲线。" : "SubDLoft: select at least two valid profiles in order; do not mix open and closed curves.");
          return;
        }
        const cage = first.closed || subdOptBool("Resample", false)
          ? createCheckedSubDLoftCage(selected, { closed: first.closed, capped: first.closed && subdOptBool("Capped", true) })
          : createExactOpenSubDLoftCage(selected.map(c => c.points.map(v => [v.x, v.y, v.z] as Pt)), {
              creaseRails: subdOptBool("CreaseRails", false) ? ["start", "end"] : undefined,
            })?.cage;
        if (!cage) {
          log("info", lang === "zh-CN" ? "SubDLoft：截线退化、点数不符或连线交叉。请检查顺序和方向；点数不同时可使用 Resample=true。" : "SubDLoft: check for degenerate profiles, unmatched point counts, or crossed connections. Check profile order and direction; use Resample=true for unequal counts.");
          return;
        }
        cage.layer = activeLayerRef.current;
        createSubDObject(cage);
        return;
      }
      if (name === "RefreshSubD" || name === "SubDSeams" || name === "SubDCurtain") {
        const whole = [...selectedMeshIdsRef.current];
        const picked = nativeSubDSelectionRef.current;
        const ids = [...new Set([...whole,...picked.map(p=>p.meshId)])];
        const before = ids.map(id=>liveChainCage(id));
        const current = captureCadSelection(() => ({
          source:sceneMeshesRef.current, curveIds:selectedCurveIdsRef.current,
          meshIds:selectedMeshIdsRef.current, layer:activeLayerRef.current, units:rhinoOptionsRef.current.units,
        }));
        const zh = lang === "zh-CN";
        try {
          const [{refreshSubD,nativeSubDSources},seams,curtain] = await Promise.all([
            import("./app/rhino/refreshSubD"),
            name==="SubDSeams" ? import("./core/geometry/subdSeams") : undefined,
            name==="SubDCurtain" ? import("./app/rhino/subdCurtain") : undefined,
          ]);
          if(!current() || picked!==nativeSubDSelectionRef.current || ids.some((id,i)=>before[i]!==liveChainCage(id))){
            log("info", name+(zh ? "：场景或选择已改变，请重选。" : ": scene or selection changed. Select again."));
            return;
          }
          const scene=sceneMeshesRef.current, graph=resultRef.current?.meshes ?? [];
          if(name==="RefreshSubD"){
            if(parsed.rawArgs.trim() || !ids.length || selectedCurveIdsRef.current.length)
              throw Error(zh ? "请只选中可编辑的 SubD，不需要参数。" : "Select editable SubDs only; no arguments.");
            const next=refreshSubD(scene,graph,ids,liveChainCage);
            commit({sceneMeshes:next});
            log("result", zh ? "RefreshSubD：已刷新 "+ids.length+" 个对象。既有分缝和幕墙是独立快照，需要重新提取。" :
              "RefreshSubD: refreshed "+ids.length+" object(s). Existing seams and curtains are independent snapshots; re-extract after edits.");
            return;
          }
          if(curtain){
            const id=picked[0]?.meshId;
            const mesh=id ? nativeSubDSources([id],scene,graph).get(id) : undefined;
            const result=curtain.subDCurtain(parsed.rawArgs,picked,id?liveChainCage(id):undefined,
              rhinoOptionsRef.current.units,id?{mesh,meshId:id,zh}:undefined);
            createSubDObject(result.cage);
            syncNativeSubDSelection([]);
            const detail = zh ? "独立快照，改壳后需重建；非 G2" : "independent snapshot, rebuild after edits; not G2";
            log("result", `SubDCurtain: ${result.samples} samples, gap=${formatMeasurement(result.maxGap, 1, rhinoOptionsRef.current.units)}; ${detail}.`);
            return;
          }
          if(!seams) return;
          const { seamCurves, resolveSeamInputs } = seams;
          const boundary = (findOptString(options, ["BoundaryOnly"]) ?? "false").trim();
          if(!/^(yes|no|true|false|1|0)$/i.test(boundary)) throw Error("BoundaryOnly=Yes/No");
          const entries = resolveSeamInputs(
            subdCagesRef.current, whole, picked, liveChainCage, /^(yes|true|1)$/i.test(boundary),
          );
          if (!entries.length) {
            log("info", lang === "zh-CN" ? "SubDSeams：请选中可编辑的细分曲面或控制边。" : "SubDSeams: select an editable SubD cage or its control edges.");
            return;
          }
          const sources=nativeSubDSources(entries.map(e=>e.meshId),scene,graph);
          const curves = entries.flatMap(({ meshId, cage, edges }) => seamCurves(cage, edges,{meshId,mesh:sources.get(meshId),zh})
            .map(curve => ({ ...curve, id: uid("subd-seam"), layer: activeLayerRef.current })));
          if (!curves.length) { log("info", "SubDSeams: no matching edges."); return; }
          commit({sceneCurves:[...sceneCurvesRef.current,...curves], selectedCurveIds:curves.map(c=>c.id),selectedMeshIds:[]});
          log("result", zh
            ? `SubDSeams：新增 ${curves.length} 条独立分缝线。修改控制笼后需重新提取，旧线不会替换。`
            : `SubDSeams: ${curves.length} editable curve(s). Re-extract after editing the cage. Existing curves are not replaced.`);
        } catch (error) {
          log("error", `${name}: ${error instanceof Error ? error.message : String(error)}`);
        }
        return;
      }
      if (name === "RecessedRamp") {
        const zh = lang === "zh-CN";
        try {
          const source = sceneCurvesRef.current;
          const ids = [...selectedCurveIdsRef.current];
          const layer = activeLayerRef.current;
          const curves = resolveSelectedCurves();
          if (selectedMeshIdsRef.current.length || curves.length !== 2 || !parsed.rawArgs.trim()) {
            log("info", zh ? "先选起点、终点两条闭合地坪折线，再指定相向边（从 1 起）：RecessedRamp EdgeA=1 EdgeB=1" : parsed.spec.prompt);
            return;
          }
          const { recessedRamp } = await import("./rhino/recessedRamp");
          const current = selectedCurveIdsRef.current;
          if (source !== sceneCurvesRef.current || layer !== activeLayerRef.current ||
              selectedMeshIdsRef.current.length || ids.length !== current.length ||
              ids.some((id, index) => id !== current[index]) || resolveSelectedCurves().length !== 2) {
            log("info", zh ? "RecessedRamp：场景或选择已改变，请重新选择。" : "RecessedRamp: scene or selection changed. Select again.");
            return;
          }
          const { mesh, slope, crossSlope } = recessedRamp(parsed.rawArgs, curves, ids);
          const ramp = { ...mesh, id: uid("ramp"), layer };
          commit({ sceneMeshes: [...sceneMeshesRef.current, ramp], selectedMeshIds: [ramp.id], selectedCurveIds: [] });
          const percent = (v: number) => (v*100).toFixed(2) + "%";
          log("result", zh
            ? `RecessedRamp：纵坡 ${percent(slope)}，横坡（左→右）${percent(crossSlope)}。仅生成坡面，未裁切场地。`
            : `RecessedRamp: slope ${percent(slope)}, cross slope (left to right) ${percent(crossSlope)}. Surface only; no site trimming.`);
        } catch (error) {
          log("error", `RecessedRamp: ${error instanceof Error ? error.message : String(error)}`);
        }
        return;
      }
      if (name === "RecessedSite") {
        const order = new Map(selectedCurveIdsRef.current.map((id, i) => [id, i]));
        const selected = resolveSelectedCurves().sort((a,b) => (order.get(a.id ?? "") ?? 0) - (order.get(b.id ?? "") ?? 0));
        if (selected.length !== 2 || selected.some(c => !c.closed)) {
          log("info", lang === "zh-CN" ? "RecessedSite：先选场地外边界，再选下沉广场边界，两条都需要闭合。" : "RecessedSite: select the closed outside boundary first, then the closed plaza boundary.");
          return;
        }
        try {
          const current = captureCadSelection(() => ({
            source: sceneCurvesRef.current, curveIds: selectedCurveIdsRef.current,
            meshIds: selectedMeshIdsRef.current, layer: activeLayerRef.current,
            units: rhinoOptionsRef.current.units,
          }));
          const { buildRecessedSite, parseSiteGrade } = await import("./core/geometry/siteGrading");
          const available = resolveSelectedCurves();
          if (!current() || available.length !== selected.length || !selected.every(c => available.includes(c))) {
            log("info", lang === "zh-CN" ? "RecessedSite：场景或选择已改变，请重新选择。" : "RecessedSite: scene or selection changed. Select again.");
            return;
          }
          const [outer, plaza] = selected.map(c => c.points.map(v => [v.x, v.y, v.z] as Pt));
          const grade = parseSiteGrade(parsed.rawArgs, rhinoOptionsRef.current.units);
          const result = buildRecessedSite(outer!, plaza!, grade);
          const next = [result.terrain,result.plaza,result.curb].map(m=>({...m,id:uid("site"),layer:activeLayerRef.current}));
          commit({sceneMeshes:[...sceneMeshesRef.current,...next],selectedMeshIds:next.map(m=>m.id),selectedCurveIds:[]});
          log("result","RecessedSite: created terrain, plaza floor and curb.");
        } catch (error) {
          log("error", `RecessedSite: ${error instanceof Error ? error.message : String(error)}`);
        }
        return;
      }

      if (name === "SubDSweep1") {
        const radius = num(["Radius", "R"], 2);
        const curves = resolveSelectedCurves();
        const profileCurve = curves[0];
        const pathCurve = curves[1] ?? (curves.length === 1 ? undefined : sceneCurvesRef.current[1]);
        const scenePath = curves.length === 1 ? (profileCurve as CurveData) : pathCurve;
        const cage = profileCurve && pathCurve
          ? createSubDSweep1Cage(profileCurve, pathCurve)
          : scenePath
            ? createSubDSweep1Cage(radius, scenePath)
            : createSubDSweep1Cage(radius, []);
        cage.layer = activeLayerRef.current;
        createSubDObject(cage);
        return;
      }
      if (name === "MultiPipe") {
        const radius = num(["Radius", "R"], 1);
        const selectedCurves = resolveSelectedCurves();
        const paths = selectedCurves.length > 0 ? selectedCurves : [...sceneCurvesRef.current];
        const cage = createMultiPipeCage(paths.length > 0 ? paths : [], radius, {
          radialSegments: Math.round(num(["Segments", "RadialSegments"], 8)),
        });
        cage.layer = activeLayerRef.current;
        createSubDObject(cage);
        if (paths.length === 0) {
          log("info", "MultiPipe: no rail curves selected — created default twin pipes.");
        }
        return;
      }
      if (name === "Bridge") {
        const dist = num(["Distance"], 5);
        const selected = selectedSubDEntries();
        if (selected.length >= 2) {
          const first = selected[0] as { id: string; cage: SubDCage };
          const second = selected[1] as { id: string; cage: SubDCage };
          const bridged = bridgeSubDR7(cloneSubDCage(first.cage), cloneSubDCage(second.cage));
          bridged.name = first.cage.name;
          bridged.layer = first.cage.layer;
          pushHistory();
          subdCagesRef.current.delete(second.id);
          commitSubDEntries([{ id: first.id, cage: bridged }], false);
          commit({
            sceneMeshes: sceneMeshesRef.current.filter((m) => m.id !== second.id),
            selectedMeshIds: [first.id],
          }, false);
          log("result", `Bridge: connected ${first.cage.name} to ${second.cage.name} (${bridged.faces.length} faces).`);
        } else {
          applyToSubD(
            name,
            (c) => bridgeSubDR7(c, undefined, { distance: dist }),
            (c) => `Bridge: bridged the top face of ${c.name} outward by ${fmt2(dist)} (${c.faces.length} faces).`,
          );
        }
        return;
      }
      if (name === "SubDCrease" || name === "RemoveCrease") {
        const faceRaw = Math.round(num(["FaceIndex"], -1));
        const faceIndex = faceRaw >= 0 ? faceRaw : undefined;
        applyToSubD(
          name,
          (c) => (name === "SubDCrease" ? creaseSubDR7(c, undefined, faceIndex) : removeCreaseR7(c, undefined, faceIndex)),
          (c) =>
            `${name}: ${c.name} now has ${c.creases?.length ?? 0} creased edge(s) — subdivision keeps them sharp.`,
        );
        return;
      }
      if (name === "InsertEdge") {
        const faceRaw = Math.round(num(["FaceIndex"], -1));
        const faceIndex = faceRaw >= 0 ? faceRaw : undefined;
        applyToSubD(
          name,
          (c) => insertSubDEdgeR7(c, faceIndex),
          (c) => `InsertEdge: split a face of ${c.name} with a new edge (${c.vertices.length} cage verts, ${c.faces.length} faces).`,
        );
        return;
      }
      if (name === "Reflect") {
        const point = vec(["Point", "Center", "Origin"], [0, 0, 0]);
        const normal = vec(["Normal", "Direction"], [1, 0, 0]);
        applyToSubD(
          name,
          (c) => reflectSubDR7(c, point, normal),
          (c) => `Reflect: mirrored ${c.name} across the plane through ${fmtVec(point)} (normal ${fmtVec(normal)}).`,
        );
        return;
      }
      if (name === "OffsetSubD") {
        try {
          const [{parseSubDOffset}, {offsetSubDControlPoints}] = await Promise.all([
            import("./core/geometry/subdOffsetCommand"), import("./core/geometry/subdOffset"),
          ]);
          const opts = parseSubDOffset(parsed.rawArgs, rhinoOptionsRef.current.units);
          const snapshot = sceneMeshesRef.current;
          const selected = new Set(selectedMeshIdsRef.current);
          const sources = snapshot.filter(m => selected.has(m.id));
          if (!sources.length || sources.length !== selected.size || selectedCurveIdsRef.current.length ||
              nativeSubDSelectionRef.current.length || sources.some(m => !subdCagesRef.current.has(m.id) ||
                hiddenMeshIdsRef.current.includes(m.id) || lockedMeshIdsRef.current.includes(m.id) ||
                deletedMeshIdsRef.current.includes(m.id))) {
            throw Error("OffsetSubD: select only visible, unlocked whole SubDs.");
          }
          const outputs = sources.flatMap(source =>
            offsetSubDControlPoints(subdCagesRef.current.get(source.id)!, opts).map(cage => ({source,cage})));
          const nextCages = new Map(subdCagesRef.current);
          const existing = new Set(allMeshesNow().map(m => m.id));
          const copies = outputs.map(({source,cage}) => {
            const id = uid("mesh");
            if (existing.has(id) || nextCages.has(id)) throw Error("OffsetSubD: object ID collision.");
            cage.name = uniqueMeshName(cage.name);
            nextCages.set(id,cage);
            const {opacity,roughness,metalness,layer,color} = source;
            return {...subdCageToMesh(cage,id),opacity,roughness,metalness,layer,color};
          });
          const ids = copies.map(m => m.id);
          pushHistory();
          subdCagesRef.current = nextCages;
          commit({sceneMeshes:[...snapshot,...copies],selectedMeshIds:ids,selectedCurveIds:[]},false);
          lastCreatedIdsRef.current = ids;
          log("result", `OffsetSubD: created ${ids.length} independent ControlPoints copies. Smooth surface distance is approximate.`);
        } catch (error) {
          log("error", error instanceof Error ? error.message : String(error));
        }
        return;
      }
      if (name === "SubDDisplayToggle") {
        const targets = resolveSubDEntries();
        if (targets.length === 0) {
          log("info", "SubDDisplayToggle: no SubD object yet — run SubDBox/SubDSphere first.");
          return;
        }
        const modeRaw = (options["Mode"] ?? "toggle").toLowerCase();
        const mode = (modeRaw === "smooth" || modeRaw === "box" || modeRaw === "flat" ? modeRaw : "toggle") as
          | "smooth"
          | "box"
          | "toggle";
        const flipped = targets.map(({ id, cage }) => ({ id, cage: toggleSubDDisplayR7(cage, mode) }));
        commitSubDEntries(flipped);
        for (const entry of flipped) {
          log("result", `${entry.cage.name}: SubD display: ${entry.cage.smooth ? "Smooth" : "Box Cage"}`);
        }
        return;
      }
      if (name === "Knife") {
        const ids = selectedMeshIdsRef.current;
        const id = ids[0];
        const resolve = () => id && sceneMeshesRef.current.some(m => m.id===id) &&
          ![...hiddenMeshIdsRef.current,...lockedMeshIdsRef.current,...deletedMeshIdsRef.current].includes(id)
            ? subdCagesRef.current.get(id) : undefined;
        const source = resolve();
        if (parsed.hasExplicitArgs || !id || ids.length!==1 || !source || nativeSubDSelectionRef.current.length) {
          log("info","Knife: select one editable SubD object. Only opposite-edge quad strips; no arguments or through-cut.");
          return;
        }
        const { knifeSubDStrip } = await import("./core/geometry/subdKnifeStrip");
        if (source!==resolve()) return;
        cancelInteractiveSession();
        stopSubDPostSelect();
        beginKnife({id,source,resolve,knife:knifeSubDStrip,render:subdCageToMesh,commit: cage => {
          commitSubDEntries([{id,cage}]);
          log("result", "Knife: split "+(cage.faces.length-source.faces.length)+" quad(s), both sides retained.");
        }});
        return;
      }
      if (name === "MatchSubD") {
        if (parsed.hasExplicitArgs) {
          log("info", "MatchSubD: use the interactive boundary picker; no scripted arguments.");
          return;
        }
        const { matchSubDEdges } = await import("./core/geometry/matchSubDEdges");
        cancelInteractiveSession();
        stopSubDPostSelect();
        const picks = nativeSubDSelectionRef.current;
        syncNativeSubDSelection([]);
        beginMatch({
          resolve: id => sceneMeshesRef.current.some(m => m.id === id) &&
            !hiddenMeshIdsRef.current.includes(id) && !lockedMeshIdsRef.current.includes(id) &&
            !deletedMeshIdsRef.current.includes(id) ? subdCagesRef.current.get(id) : undefined,
          match: matchSubDEdges,
          render: subdCageToMesh,
          commit: (id,cage) => {
            commitSubDEntries([{id,cage}]);
            log("result", "MatchSubD: updated source control positions only.");
          },
        }, picks);
        return;
      }
      if (name === "SoftTransform") {
        const centre = vec(["Center", "Centre", "Point"], [0, 0, 5]);
        const delta = vec(["Delta", "Vector", "Direction"], [0, 0, 5]);
        const radius = num(["Radius", "Falloff"], 10);
        applyToSubD(
          name,
          (c) => softTransformR7(c, { center: centre, delta, radius }),
          (c) => `SoftTransform: soft-moved ${c.name} around ${fmtVec(centre)} by ${fmtVec(delta)} (radius ${fmt2(radius)}).`,
        );
        return;
      }
      if (name === "SelSubD") {
        const live = new Set(allMeshesNow().map((m) => m.id));
        const ids = [...subdCagesRef.current.keys()].filter((id) => live.has(id));
        if (ids.length === 0) {
          log("info", "SelSubD: no SubD objects in the scene yet.");
        } else {
          commit({ selectedMeshIds: ids });
          log("result", `SelSubD: selected ${ids.length} SubD object(s).`);
        }
        return;
      }
      if (name === "QuadRemesh") {
        const target = Math.round(num(["TargetFaces", "Faces", "Count"], 200));
        if (resolveSubDEntries().length > 0) {
          applyToSubD(
            name,
            (c) => {
              const remeshed = quadRemeshR7(c, target);
              remeshed.name = c.name;
              return remeshed;
            },
            (c) => `QuadRemesh: remeshed ${c.name} into a clean quad cage (${c.faces.length} faces, ${c.vertices.length} verts).`,
          );
          return;
        }
        const meshTarget = resolveSelected()[0] ?? allMeshesNow().slice(-1)[0];
        if (meshTarget) {
          const cage = quadRemeshR7(clone(meshTarget), target);
          cage.layer = activeLayerRef.current;
          const created = createSubDObject(cage);
          commit({
            hiddenMeshIds: hiddenMeshIdsRef.current.includes(meshTarget.id)
              ? hiddenMeshIdsRef.current
              : [...hiddenMeshIdsRef.current, meshTarget.id],
            selectedMeshIds: [created.id],
          });
          log("result", `QuadRemesh: remeshed ${meshTarget.name} -> ${created.name} (${cage.faces.length} quad faces).`);
          return;
        }
        const fallback = quadRemeshR7(createSubDBoxCage(10, 10, 10, centerVec()), target);
        fallback.layer = activeLayerRef.current;
        createSubDObject(fallback);
        log("info", "QuadRemesh: scene empty — remeshed a default SubDBox into quads.");
        return;
      }
      if (name === "NurbsSphere" || name === "NurbsTorus") {
        const mesh =
          name === "NurbsSphere"
            ? createPrimitiveMesh("sphere", { ...options, Segments: "40" })
            : createPrimitiveMesh("torus", { ...options, Segments: "40" });
        mesh.name = name === "NurbsSphere" ? "NURBS Sphere" : "NURBS Torus";
        finishCreatedMesh(mesh, mesh.name, name === "NurbsSphere" ? MESH_COLORS.Sphere : MESH_COLORS.Torus);
        log(
          "info",
          `${mesh.name}: high-precision NURBS surface (40 segments) — PointsOn shows control points, ToMesh converts to mesh.`,
        );
        return;
      }
      if (name === "SubDExtrude" || name === "ExtrudeSubD") {
        const dist = num(["Height", "Distance", "H", "D"], 10);
        const target = resolveSubDEntries()[0];
        if (!target) {
          const base = createSubDBoxCage(10, 10, 10, centerVec());
          base.layer = activeLayerRef.current;
          createSubDObject(extrudeSubDFace(base, dist));
          log(
            "info",
            `SubDExtrude: no SubD selected — created a SubDBox and extruded its top face by ${fmt2(dist)}.`,
          );
          return;
        }
        applyToSubD(
          name,
          (c) => extrudeSubDFace(c, dist),
          (c) =>
            `SubDExtrude: extruded top face of ${c.name} by ${fmt2(dist)} (${c.vertices.length} cage verts, ${c.faces.length} faces).`,
        );
        return;
      }
      if (name === "SubDInset" || name === "SubDBevel" || name === "Bevel") {
        const isBevel = name === "SubDBevel" || name === "Bevel";
        const ratio = num(["Ratio"], isBevel ? 0.15 : 0.2);
        applyToSubD(
          name,
          (c) => (isBevel ? bevelSubDFace(c, ratio) : insetSubDFace(c, ratio)),
          (c) =>
            `${name}: ${isBevel ? "beveled" : "inset"} top face of ${c.name} (ratio ${fmt2(ratio)}, ${c.faces.length} faces).`,
        );
        return;
      }
      if (name === "SubDReflect" || name === "SubDMirror") {
        applyToSubD(
          name,
          (c) => reflectSubDCage(c),
          (c) => `SubDReflect: mirrored ${c.name} across the X=0 symmetry plane (${c.faces.length} faces).`,
        );
        return;
      }
      if (name === "SubDTab" || name === "ToggleSubD" || name === "Tab") {
        const targets = resolveSubDEntries();
        if (targets.length === 0) {
          log(
            "info",
            "SubDTab: no SubD object yet — run SubDBox/SubDSphere first, then Tab toggles Smooth/Box Cage.",
          );
          return;
        }
        const flipped = targets.map(({ id, cage }) => {
          const next = cloneSubDCage(cage);
          next.smooth = !next.smooth;
          return { id, cage: next };
        });
        commitSubDEntries(flipped);
        for (const entry of flipped) {
          log(
            "result",
            `${entry.cage.name}: SubD display: ${entry.cage.smooth ? "Smooth" : "Box Cage"}`,
          );
        }
        return;
      }
      if (name === "ToNURBS") {
        const selectedMesh = resolveSelected()[0];
        const subdTarget =
          selectedSubDEntries()[0] ?? (selectedMesh ? undefined : resolveSubDEntries()[0]);
        if (subdTarget) {
          const nurbsCage = cloneSubDCage(subdTarget.cage);
          nurbsCage.smooth = true;
          nurbsCage.level = 3;
          nurbsCage.name = `${subdTarget.cage.name} (NURBS)`;
          const mesh = subdCageToMesh(nurbsCage, subdTarget.id);
          const inScene = sceneMeshesRef.current.some((m) => m.id === subdTarget.id);
          commit({
            sceneMeshes: inScene
              ? sceneMeshesRef.current.map((m) => (m.id === subdTarget.id ? mesh : m))
              : [...sceneMeshesRef.current, mesh],
            selectedMeshIds: [subdTarget.id],
          });
          subdCagesRef.current.delete(subdTarget.id);
          lastCreatedIdsRef.current = [subdTarget.id];
          log(
            "result",
            `ToNURBS: converted ${subdTarget.cage.name} -> ${nurbsCage.name} (smooth level 3, ${Math.round(mesh.indices.length / 3)} triangles).`,
          );
          return;
        }
        const meshTarget = selectedMesh ?? allMeshesNow().slice(-1)[0];
        if (!meshTarget) {
          const mesh = createPrimitiveMesh("sphere", { ...options, Segments: "40" });
          mesh.name = "NURBS Sphere";
          finishCreatedMesh(mesh, mesh.name, MESH_COLORS.Sphere);
          log("info", "ToNURBS: scene empty — created a default NURBS Sphere.");
          return;
        }
        const baked = bakeTransformed(
          [meshTarget],
          (m) => {
            const converted = clone(m);
            converted.name = `${m.name} (NURBS)`;
            return converted;
          },
          "replace",
        );
        const nextArch = { ...archPropsMapRef.current };
        const nid = baked.newIds[0];
        if (nid && nid !== meshTarget.id && nextArch[meshTarget.id]) nextArch[nid] = nextArch[meshTarget.id];
        commit({
          sceneMeshes: baked.sceneMeshes,
          hiddenMeshIds: baked.hiddenMeshIds,
          selectedMeshIds: baked.newIds,
          archPropsMap: nextArch,
        });
        lastCreatedIdsRef.current = baked.newIds;
        log("result", `ToNURBS: converted ${meshTarget.name} -> ${meshTarget.name} (NURBS) (triangulated preview).`);
        return;
      }
      if (name === "ToSubD") {
        if (selectedSubDEntries().length > 0) {
          log("info", "ToSubD: selection is already a SubD object.");
          return;
        }
        const meshTarget = resolveSelected()[0] ?? allMeshesNow().slice(-1)[0];
        if (meshTarget) {
          const cage = toSubDR7(clone(meshTarget));
          cage.layer = activeLayerRef.current;
          const created = createSubDObject(cage);
          commit({
            hiddenMeshIds: hiddenMeshIdsRef.current.includes(meshTarget.id)
              ? hiddenMeshIdsRef.current
              : [...hiddenMeshIdsRef.current, meshTarget.id],
            selectedMeshIds: [created.id],
          });
          log(
            "result",
            `ToSubD: converted ${meshTarget.name} -> editable SubD cage ${created.name} (${cage.vertices.length} verts, ${cage.faces.length} faces) — Tab toggles Smooth/Box.`,
          );
          return;
        }
        const curveTarget = resolveSelectedCurve();
        if (curveTarget) {
          const cage = toSubDR7(clone(curveTarget));
          cage.layer = activeLayerRef.current;
          createSubDObject(cage);
          log("result", `ToSubD: converted curve ${curveTarget.name ?? ""} into a SubD cage.`);
          return;
        }
        const fallback = createSubDBoxCage(10, 10, 10, centerVec());
        fallback.layer = activeLayerRef.current;
        createSubDObject(fallback);
        log("info", "ToSubD: scene empty — created a default SubDBox cage.");
        return;
      }
      if (name === "ToMesh") {
        const target = resolveSelected()[0] ?? allMeshesNow().slice(-1)[0];
        if (!target) {
          const mesh = createPrimitiveMesh("box", { ...options });
          mesh.name = "Box";
          finishCreatedMesh(mesh, mesh.name, MESH_COLORS.Box);
          log("info", "ToMesh: scene empty — created a default Box mesh.");
          return;
        }
        const baked = bakeTransformed(
          [target],
          (m) => {
            const converted = clone(m);
            converted.name = `${m.name} Mesh`;
            return converted;
          },
          "replace",
        );
        const nextArch = { ...archPropsMapRef.current };
        const nid = baked.newIds[0];
        if (nid && nid !== target.id && nextArch[target.id]) nextArch[nid] = nextArch[target.id];
        commit({
          sceneMeshes: baked.sceneMeshes,
          hiddenMeshIds: baked.hiddenMeshIds,
          selectedMeshIds: baked.newIds,
          archPropsMap: nextArch,
        });
        subdCagesRef.current.delete(target.id);
        if (nid) subdCagesRef.current.delete(nid);
        lastCreatedIdsRef.current = baked.newIds;
        log("result", `${name}: converted ${target.name} → Mesh (triangulated preview).`);
        return;
      }

      if (name === "Fillet" || name === "Chamfer") {
        const lines = resolveSelectedCurves();
        if (groupEditCtxRef.current || blockInstancesRef.current.some(b => lines.some(c => b.objectIds.includes(c.id!)))) {
          log("error", `${name}: use standalone lines outside block and group editing.`);
          return;
        }
        setActivePrompt(null);
        setLastCommand(name);
        const units = rhinoOptionsRef.current.units;
        if (name === "Chamfer") {
          // resolveSelectedCurves follows scene order; asymmetric distances follow selection order.
          const ids = selectedCurveIdsRef.current;
          lines.sort((a,b) => ids.indexOf(a.id!) - ids.indexOf(b.id!));
          applyInteractiveOutcome(beginChamfer(lines, parsed.rawArgs, units, parsed.hasExplicitArgs));
        } else applyInteractiveOutcome(beginFillet(lines, options, units, parsed.hasExplicitArgs));
        return;
      }

      // Both interactive and explicit-height extrusion consume one profile.
      // Same-named CAD layers can contain plan and section curves in either order.
      if (name === "ExtrudeCrv" && selectedCurveIdsRef.current.length > 1) {
        const count = selectedCurveIdsRef.current.length;
        log("error", rhinoOptionsRef.current.appearance.language === "zh-CN"
          ? `ExtrudeCrv：已选 ${count} 条曲线。请只选一条曲线；生成实体请选单条闭合平面轮廓。`
          : `ExtrudeCrv: ${count} curves selected. Select one curve. For a solid, choose one closed planar profile.`);
        return;
      }

      if (name === "ExtrudeCrv") {
        // Only committed, visible, unlocked scene curves qualify. Never infer
        // consent from a lone scene object or a blueprint preview.
        const profiles = resolveSelectedCurves();
        const profile = profiles[0];
        if (profiles.length !== 1 || !profile?.id) {
          log("error", rhinoOptionsRef.current.appearance.language === "zh-CN"
            ? "ExtrudeCrv：请先选中一条可见且未锁定的曲线，再运行拉伸。"
            : "ExtrudeCrv: select one visible, unlocked curve first.");
          return;
        }
        if (!parsed.hasExplicitArgs) {
          beginInteractiveSession(name, { ...options }, [], clone(profile));
          return;
        }
        const typed = explicitExtrusionOptions(parsed.rawArgs, rhinoOptionsRef.current.units);
        const zh = rhinoOptionsRef.current.appearance.language === "zh-CN";
        if ("error" in typed) {
          log("error", typed.error === "solid" ? (zh
            ? "ExtrudeCrv：Solid 只能指定一次，取值为 Yes 或 No。"
            : "ExtrudeCrv: specify Solid=Yes or Solid=No once.")
            : "ExtrudeCrv: enter a finite nonzero height along Z, e.g. Height=150mm.");
          return;
        }
        if (typed.solid === "yes" && !profile.closed) {
          log("error", zh ? "ExtrudeCrv：Solid=Yes 需要闭合平面轮廓。"
            : "ExtrudeCrv: Solid=Yes needs a closed planar profile.");
          return;
        }
        const mesh = extrudeCurveLocal(profile, typed.height, typed.solid !== "no");
        if (!mesh.positions.length) {
          log("error", rhinoOptionsRef.current.appearance.language === "zh-CN"
            ? "ExtrudeCrv：轮廓含重复点或拉伸后退化，请检查轮廓和拉伸方向。"
            : "ExtrudeCrv: repeated points or degenerate extrusion. Check the profile and direction.");
          return;
        }
        // Keep the authored profile; transfer the selection to the new shell
        // in the same transaction, as the interactive extrusion does.
        finishCreatedMesh(mesh, name, MESH_COLORS[name], undefined, "mesh-only");
        return;
      }

      if (name === "Polyline") {
        const requested = parsed.rawArgs.trim();
        const face = subObjectRef.current;
        const explicit = /^OnFace\b/i.test(requested);
        // A real Rhino subface selection is explicit user intent. Leave
        // ordinary CPlane drawing, macros, and SketchUp's keys untouched.
        const inferFace = !parsed.inMacro && !parsed.hasExplicitArgs && !requested &&
          viewportInteractionProfile() === "rhino" && face?.kind === "face";
        if (explicit || inferFace) {
          const pick = pickedFace.current, layer = activeLayerRef.current;
          const source = face && editableFaceSource(face.meshId,readFaceDocument(face.meshId));
          const current = () => !!pick?.current() && pickedFace.current === pick && !exactRegistry.current &&
            !clippingPlaneRef.current.enabled && !groupEditCtxRef.current && layer === activeLayerRef.current &&
            layersRef.current.some(l => l.name === layer && !l.layerHidden && !l.layerLocked);
          const plane = face && source && !interactiveSessionRef.current &&
            (!explicit || /^OnFace$/i.test(requested)) && lockFacePlane(source,face,current);
          if (!plane) {
            log("error",rhinoOptionsRef.current.appearance.language === "zh-CN"
              ? "Polyline OnFace：所选面不能用于贴面绘制。请选择可编辑的无孔凸平面（2–128 个三角面），关闭剖切并使用可写图层；如需在工作平面绘制，请先取消面选择。"
              : "Polyline OnFace: cannot draw on this face. Choose an editable convex planar face without holes (2–128 triangles), turn off clipping, and use a writable layer. Clear the face selection to draw on the CPlane.");
            return;
          }
          beginInteractiveSession(name, {}, [], null, undefined, plane);
          return;
        }
      }

      /* ---- Interactive viewport commands (no explicit args → point-picking) ---- */
      const polarAxis = name==="ArrayPolar" ? parsePolarAxis(options,cplaneRef.current) : undefined;
      if (polarAxis?.error) { log("error",polarAxis.error); return; }
      const polarPick = name==="ArrayPolar" && /^axis\s*=\s*(cplane|worldz)$/i.test(parsed.rawArgs.trim());
      const centerArcPick = name==="ArcCenter" && !parsed.inMacro &&
        (!parsed.hasExplicitArgs || /^direction\s*=\s*(cw|ccw)$/i.test(parsed.rawArgs.trim()));
      if(name==="ArcCenter"&&!centerArcPick){
        log("error","ArcCenter: start the viewport tool with no arguments, or Direction=CW/CCW.");
        return;
      }
      if ((!parsed.hasExplicitArgs || polarPick || centerArcPick) && isInteractiveViewportCommand(name)) {
        // Lazy command modules can load across a controls change before any
        // picker exists to retire. Typed non-interactive commands are distinct.
        if(!isCurrentViewportGesture(toolGeneration)){
          log("info",rhinoOptionsRef.current.appearance.language==="zh-CN"?"操作习惯已切换，请重新启动待拾取工具。":"Controls changed. Start the picking tool again.");
          return;
        }
        const transformCommandNames = new Set(["Move", "Copy", "Rotate", "Scale", "Scale1D", "Scale2D", "Mirror", "ArrayLinear", "ArrayPolar", "Array"]);
        if (transformCommandNames.has(name)) {
          const targetIds = resolveSelected().map((m) => m.id);
          if (includesCurveTargets(name)) targetIds.push(...resolveSelectedCurves().flatMap(c => c.id ? [c.id] : []));
          /* Rhino verb-noun: with nothing preselected, interactive.ts enters
             post-selection (`__selecting`) instead of aborting. */
          beginInteractiveSession(name, polarPick ? {...options,Axis:polarAxis?.normal ? "CPlane" : "WorldZ"} : {...options}, targetIds);
          return;
        }
        beginInteractiveSession(name, { ...options }, [], undefined, undefined, undefined,
          name === "Circle" && !parsed.inMacro && !parsed.hasExplicitArgs);
        return;
      }

      /* ---- Primitives (Box/Cylinder/Sphere/Cone/Torus/Plane) ---- */
      const primKind = PRIMITIVE_KINDS[name];
      if (primKind) {
        if (!pendingEditCurrent() || ownsAiSession?.() === false) return;
        const mesh = createPrimitiveMesh(primKind, { ...options });
        finishCreatedMesh(mesh, name, MESH_COLORS[name]);
        return;
      }

      /* ---- Curves ---- */
      const curveKind = CURVE_KINDS[name];
      if (curveKind) {
        const opts: Record<string, number | Pt | string> = { ...options };
        if (name === "Polyline" || name === "InterpCrv") {
          const pts = findOptString(options, ["Points", "Pts"]) ?? collectArgPoints(options);
          if (pts) opts.Points = pts;
        }
        const curve = createCurvePrimitive(curveKind, opts);
        if (name === "Line") {
          const [from, to] = curve.points;
          if (!from || !to || !validRhinoLineLength(Math.hypot(to.x - from.x, to.y - from.y, to.z - from.z))) {
            log("error", lang === "zh-CN" ? "直线的起点与终点必须不同。" : "Line requires two distinct endpoints.");
            return;
          }
        }
        finishCreatedCurve(curve, name);
        return;
      }

      /* ---- Solid-from-curve / curve utilities (non-interactive commands) ---- */
      /* ---- Circle3Pt ---- */
      if (name === "Circle3Pt") {
        const pts = findOptString(options, ["Points", "Pts"]) ?? collectArgPoints(options);
        if (pts) {
          const numbers = pts.split(/[,;\s]+/).map(Number).filter(Number.isFinite);
          if (numbers.length >= 6) {
            const a = numbers.slice(0, 3) as Pt;
            const b = numbers.slice(3, 6) as Pt;
            const c = numbers.slice(6, 9) as Pt;
            if (numbers.length >= 9) {
              const ab: Pt = [b[0]-a[0], b[1]-a[1], b[2]-a[2]];
              const ac: Pt = [c[0]-a[0], c[1]-a[1], c[2]-a[2]];
              const cross: Pt = [ab[1]*ac[2]-ab[2]*ac[1], ab[2]*ac[0]-ab[0]*ac[2], ab[0]*ac[1]-ab[1]*ac[0]];
              const normal = Math.hypot(...cross) || 1;
              const d = 2 * normal;
              const center: Pt = [
                (cross[1]*ac[2]-cross[2]*ac[1]) / d + a[0],
                (cross[2]*ac[0]-cross[0]*ac[2]) / d + a[1],
                (cross[0]*ac[1]-cross[1]*ac[0]) / d + a[2],
              ];
              const centerV: Pt = [a[0]-center[0], a[1]-center[1], a[2]-center[2]];
              const radius = Math.hypot(...centerV);
              finishCreatedCurve(createCurvePrimitive("circle", { Radius: radius, Center: center }), "Circle3Pt");
              return;
            }
            const mid: Pt = [(a[0]+b[0])/2, (a[1]+b[1])/2, (a[2]+b[2])/2];
            const radius = Math.hypot(b[0]-a[0], b[1]-a[1], b[2]-a[2]) / 2;
            finishCreatedCurve(createCurvePrimitive("circle", { Radius: radius, Center: mid }), "Circle3Pt");
            return;
          }
        }
        log("info", "Circle3Pt: insufficient 3-point data — switching to interactive Circle.");
        beginInteractiveSession("Circle", { ...options }, []);
        return;
      }
      if (name === "CircleDiameter") {
        const diameter = num(["Diameter", "D"], 10);
        finishCreatedCurve(
          createCurvePrimitive("circle", { Radius: diameter / 2, Center: centerVec() }),
          "CircleDiameter",
        );
        return;
      }
      if (name === "RectCenter") {
        const width = num(["Width", "W"], 10);
        const height = num(["Height", "H", "Depth", "D"], 10);
        finishCreatedCurve(
          createCurvePrimitive("rectangle", { Width: width, Height: height, Center: centerVec() }),
          "Rectangle",
        );
        log("info", "RectCenter: Rectangle created with Center = Yes.");
        return;
      }
      if (name === "Point" || name === "Points") {
        const pts = findOptString(options, ["Points", "Pts"]) ?? collectArgPoints(options);
        const list = pts
          ? (pts.match(/-?\d+(?:\.\d+)?/g) ?? []).map(Number)
          : centerVec().flat();
        const labels = name === "Points" ? "Points" : "Point";
        for (let i = 0; i + 2 < list.length; i += 3) {
          const p = { x: list[i] as number, y: list[i + 1] as number, z: list[i + 2] as number };
          finishCreatedCurve(
            { points: [p, { x: p.x, y: p.y, z: p.z }], closed: false, kind: "Line" },
            labels,
          );
        }
        return;
      }
      if (name === "Explode") {
        const curves = resolveSelectedCurves();
        if (curves.length === 0) {
          log("error", "Explode: select a polyline/rectangle/polygon curve first.");
          return;
        }
        const segments: CurveData[] = [];
        for (const c of curves) {
          if (!["Polyline", "Rectangle", "Polygon"].includes(c.kind)) continue;
          const pts = c.points;
          const count = c.closed ? pts.length : Math.max(0, pts.length - 1);
          for (let i = 0; i < count; i += 1) {
            segments.push({
              points: [{ ...(pts[i] as Vec3) }, { ...(pts[(i + 1) % pts.length] as Vec3) }],
              closed: false,
              kind: "Line",
              name: uniqueCurveName("Line"),
              layer: c.layer || activeLayerRef.current,
              color: c.color || [61, 211, 245],
            });
          }
        }
        if (segments.length === 0) {
          log("error", "Explode: selected curve(s) are not polyline/rectangle/polygon.");
          return;
        }
        commit({
          sceneCurves: [
            ...sceneCurvesRef.current.filter((c) => !curves.some((s) => s.id === c.id)),
            ...segments,
          ],
          selectedCurveIds: segments.map((c) => c.id as string),
        });
        log("result", `Explode: created ${segments.length} line segment(s).`);
        return;
      }

      if (name === "Pipe") {
        // Preserve Pipe's single-curve convenience and default helix.
        const curves = sceneCurvesRef.current;
        let profile = resolveSelectedCurves()[0] ??
          (!repeatingRef.current && curves.length === 1 ? curves[0] : undefined);
        if (!profile) {
          profile = createCurvePrimitive("helix", { Radius: 5, Height: 20, Turns: 3, Center: [0, 0, 0] });
          log("info", `${name}: no curve selected — using a default profile.`);
        }
        const radius = num(["Radius", "R"], 1);
        const mesh = pipeCurveLocal(profile, radius);
        finishCreatedMesh(mesh, name, MESH_COLORS[name]);
        return;
      }

      if (name === "Revolve" && (options.Output ?? "Surface").toLowerCase() !== "surface") {
        const profiles = resolveSelectedCurves();
        const profile = profiles[0];
        if (profiles.length !== 1 || !profile?.id) {
          log("info", "Revolve Output=SubD: select one editable profile first.");
          return;
        }
        try {
          const fields = revolveFields(parsed.rawArgs);
          const { revolveSubD } = await import("./core/geometry/revolveSubD");
          cancelInteractiveSession();
          stopSubDPostSelect();
          syncNativeSubDSelection([]);
          beginRevolve(fields, {
            profile, normal: () => cplaneRef.current, build: revolveSubD,
            previewId: uid("revolve-preview"), mesh: subdCageToMesh, commit: createSubDObject,
            current: () => {
              const valid = sceneCurvesRef.current.includes(profile) &&
                !hiddenCurveIdsRef.current.includes(profile.id!) && !lockedCurveIdsRef.current.includes(profile.id!);
              if (!valid) log("info", "Revolve: profile changed or unavailable; preview discarded.");
              return valid;
            },
          });
        } catch (e) { log("info", e instanceof Error ? e.message : String(e)); }
        return;
      }
      if (name === "Revolve") {
        let profile = resolveSelectedCurve();
        if (!profile) {
          profile = {
            points: [
              { x: 5, y: 0, z: 0 },
              { x: 5, y: 0, z: 10 },
            ],
            closed: false,
            kind: "Line",
          };
          log("info", "Revolve: no profile curve — using a default vertical profile at x=5.");
        }
        const angle = num(["Angle", "AngleDeg"], 360);
        const mesh = revolveCurveMeshLocal(profile, centerVec(), angle);
        finishCreatedMesh(mesh, name, MESH_COLORS[name]);
        return;
      }

      if (name === "Loft") {
        const order = new Map(selectedCurveIdsRef.current.map((id, i) => [id, i]));
        const picked = resolveSelectedCurves().sort((a, b) => (order.get(a.id ?? "") ?? 0) - (order.get(b.id ?? "") ?? 0));
        const mesh = loftCurvesLocal(picked);
        if (!mesh.indices.length) {
          log("info", lang === "zh-CN" ? "Loft：请按顺序选择至少两条有效截线，不要混用开放和闭合曲线。" : "Loft: select at least two valid profiles in order; do not mix open and closed curves.");
          return;
        }
        finishCreatedMesh(mesh, name, MESH_COLORS[name]);
        log("info", lang === "zh-CN" ? `已放样 ${picked.length} 条截线。` : `Lofted ${picked.length} profiles.`);
        return;
      }

      /* ---- Transforms on the selection ---- */
      const transformNames = new Set([
        "Move",
        "Copy",
        "Rotate",
        "Scale",
        "Scale1D",
        "Mirror",
        "Twist",
        "ArrayLinear",
        "ArrayPolar",
      ]);
      if (transformNames.has(name)) {
        const sources = resolveSelected().filter(m => !hiddenMeshIdsRef.current.includes(m.id));
        const curveSources = resolveSelectedCurves();
        if (refuseRectangleLegacyEdit(name,sources.map(mesh=>mesh.id))) return;
        const lockedSkipped =
          selectedMeshIdsRef.current.length + selectedCurveIdsRef.current.length -
          sources.length - curveSources.length;
        if (sources.length === 0 && curveSources.length === 0) {
          log(
            "error",
            `${name}: no objects selected${lockedSkipped > 0 ? " (locked objects are skipped)" : ""} — click objects in the viewport or run SelAll first.`,
          );
          return;
        }
        if (name === "Scale1D") {
          const ids = [...sources.map(m => m.id), ...curveSources.flatMap(c => c.id ? [c.id] : [])];
          const result = explicitScale1D(parsed.rawArgs, ids);
          if (result.status === "commit") applyInteractiveOutcome(result);
          else log("error", result.logMessage ?? "Scale1D: invalid arguments.");
          return;
        }
        let fn: (m: TriMeshData) => TriMeshData;
        let mode: "replace" | "copy" = "replace";
        let verb = name;
        let affine: Parameters<typeof transformMeshLocal>[1] | undefined;
        switch (name) {
          case "Move":
          case "Copy": {
            const named = name==="Copy" ? explicitCopyTranslation(parsed.rawArgs) : namedTranslation(parsed.rawArgs);
            if (named === null) {
              log("error", name==="Copy" ? copyTranslationUsage(rhinoOptionsRef.current.appearance.language==="zh-CN")
                : name + ": expected Delta=x,y,z (m by default; mm, cm, m, ft, in allowed).");
              return;
            }
            const delta = named ?? vec(["Delta", "Offset", "Vector", "Step"], [10, 0, 0]);
            if (name === "Move" && named) {
              const ids = [...sources.map(m => m.id), ...curveSources.flatMap(c => c.id ? [c.id] : [])];
              const ticket = readOrdinaryMove(ids);
              if (ticket === "refused") { refuseOrdinaryMove(); return; }
              if (ticket) {
                finishOrdinaryMove(ticket, ids, delta);
                return;
              }
            }
            affine = { translate: delta };
            fn = (m) => transformMeshLocal(m, affine!);
            if (name === "Copy") mode = "copy";
            verb = `${name} ${fmtVec(delta)}`;
            break;
          }
          case "Rotate":
          case "Scale": {
            const transform=explicitScaleRotate(name,parsed.rawArgs);
            if(!transform) {
              log("error",scaleRotateUsage(name,rhinoOptionsRef.current.appearance.language==="zh-CN"));
              return;
            }
            const {value,pivot,rotateDeg}=transform;
            affine=name==="Rotate" ? {rotateDeg,pivot} : {scale:[value,value,value],pivot};
            fn=m=>transformMeshLocal(m,affine!);
            verb=name==="Rotate" ? `Rotate ${fmt2(value)}°` : `Scale ×${fmt2(value)}`;
            break;
          }
          case "Mirror": {
            const pivot = vec(["Point", "Center", "Origin", "Pivot"], [0, 0, 0]);
            const normal = vec(["Normal", "PlaneNormal"], [0, 0, 1]);
            affine = { mirrorNormal: normal, pivot };
            fn = (m) => transformMeshLocal(m, affine!);
            verb = "Mirror";
            break;
          }
          case "Twist": {
            const angle = num(["Angle", "Twist", "TwistDeg"], 90);
            const pivot = centerVec();
            fn = (m) => transformMeshLocal(m, { twistDeg: angle, pivot });
            verb = `Twist ${fmt2(angle)}°`;
            break;
          }
          case "ArrayLinear": {
            if (!explicitArrayComplete(parsed,"linear")) {
              log("error","ArrayLinear: use Count and Step=x,y,z, or run ArrayLinear on its own to pick spacing.");
              return;
            }
            commitLinearArray([...sources.map(m => m.id), ...curveSources.flatMap(c => c.id ? [c.id] : [])], options);
            return;
          }
          default: {
            if (!explicitArrayComplete(parsed,"polar")) {
              log("error","ArrayPolar: use Count, Center=x,y,z and Angle, or run ArrayPolar on its own for the point picker.");
              return;
            }
            // Explicit ArrayPolar shares the interactive copy transaction, never replace the source.
            const targetIds = [...sources.map(m=>m.id),...curveSources.flatMap(c=>c.id ? [c.id] : [])];
            const center = polarCenter(options.Center);
            if (!center) {
              log("error","ArrayPolar: expected Center=x,y,z."); return;
            }
            applyInteractiveOutcome({status:"commit",session:null,transformAction:{kind:"array_polar",
              targetIds,pivot:center,polarNormal:polarAxis?.normal,arrayCount:Number(options.Count),rotateDegZ:Number(options.Angle)}});
            return;
          }
        }
        /* RecordHistory: children of the transformed sources follow live. */
        const historyLinks = historyLinksRef.current;
        const sourceIds = new Set([...sources.map((m) => m.id), ...curveSources.map((c) => c.id ?? "")]);
        const descendantIds = new Set<string>();
        let frontier = [...sourceIds];
        while (mode === "replace" && aidsRef.current.recordHistory && frontier.length > 0) {
          const nextFrontier: string[] = [];
          for (const [child, parent] of historyLinks) {
            if (frontier.includes(parent) && !sourceIds.has(child) && !descendantIds.has(child)) {
              descendantIds.add(child);
              nextFrontier.push(child);
            }
          }
          frontier = nextFrontier;
        }
        const placement = (name === "Move" || name === "Copy") && affine?.translate
          ? prepareMove([...sources.map(m => m.id), ...descendantIds,
              ...(name === "Move" ? curveSources.flatMap(c => c.id ? [c.id] : []) : [])],
              affine.translate, name === "Move") : undefined;
        if (placement && !placement.ok) { log("error", name + ": " + placement.error); return; }
        const baked = bakeTransformed(sources, m => placement?.moved.get(m.id) ?? fn(m), mode);
        let nextCurves = [...sceneCurvesRef.current];
        const newCurveIds: string[] = [];
        for (const curve of curveSources) {
          const transformed = placement?.movedCurves.get(curve.id!) ?? curveTransform(curve,
            (name==="Move" || name==="Copy" || name==="Scale" || name==="Rotate") && affine
              ? affine : curveOptsFromCommand(name,vec));
          if (mode === "copy") {
            transformed.id = uid("crv");
            transformed.name = `${curve.name || name}_Copy`;
          } else {
            transformed.id = curve.id;
            transformed.name = curve.name;
          }
          transformed.layer = curve.layer || activeLayerRef.current;
          if (mode === "copy") nextCurves.push(transformed);
          else nextCurves = nextCurves.map((c) => (c.id === curve.id ? transformed : c));
          newCurveIds.push(transformed.id as string);
        }
        const childSources = allMeshesNow().filter((m) => descendantIds.has(m.id) &&
          !lockedMeshIdsRef.current.includes(m.id) && !hiddenMeshIdsRef.current.includes(m.id));
        const childBaked =
          childSources.length > 0 ? bakeTransformed(childSources, m => placement?.moved.get(m.id) ?? fn(m), "replace") : null;
        let finalSceneMeshes = baked.sceneMeshes;
        let finalHiddenIds = baked.hiddenMeshIds;
        if (childBaked) {
          const changed = new Set(childBaked.newIds);
          const childById = new Map(childBaked.sceneMeshes.filter(m => changed.has(m.id)).map((m) => [m.id, m] as const));
          finalSceneMeshes = finalSceneMeshes.map((m) => childById.get(m.id) ?? m);
          for (const m of childBaked.sceneMeshes) {
            if (!finalSceneMeshes.some((s) => s.id === m.id)) finalSceneMeshes.push(m);
          }
          finalHiddenIds = Array.from(new Set([...finalHiddenIds, ...childBaked.hiddenMeshIds]));
        }
        commit({
          ...(mode === "copy"
            ? copiedBlockPatch(blockInstancesRef.current, placement, sources, baked.newIds, () => uid("blk"))
            : placement?.patch),
          subdCages: affine ? stageAffineSubDCages(
            subdCagesRef.current, [...sources, ...childSources],
            [...baked.newIds, ...(childBaked?.newIds ?? [])], affine,
          ) : undefined,
          sceneMeshes: finalSceneMeshes,
          hiddenMeshIds: finalHiddenIds,
          selectedMeshIds: baked.newIds,
          sceneCurves: nextCurves,
          selectedCurveIds: newCurveIds,
        });
        lastCreatedIdsRef.current = [...baked.newIds, ...newCurveIds];
        if (aidsRef.current.recordHistory) {
          sources.forEach((src, i) => {
            const newId = baked.newIds[i];
            if (newId && newId !== src.id) historyLinks.set(newId, src.id);
          });
          curveSources.forEach((src, i) => {
            const newId = newCurveIds[i];
            if (newId && newId !== src.id) historyLinks.set(newId, src.id as string);
          });
          log(
            "info",
            `RecordHistory: ${baked.newIds.length + newCurveIds.length} object(s) recorded as children of their source` +
              `${childSources.length ? `; ${childSources.length} child object(s) updated live` : ""}.`,
          );
        }
        log(
          "result",
          `${verb}: ${sources.length + curveSources.length} object(s) ${mode === "copy" ? "copied" : "transformed"}` +
            `${lockedSkipped > 0 ? ` (${lockedSkipped} locked skipped)` : ""}.`,
        );
        return;
      }

      /* ---- Undo / Redo ---- */
      if (name === "Undo") {
        doUndo();
        return;
      }
      if (name === "Redo") {
        doRedo();
        return;
      }

      /* ---- Join ---- */
      if (name === "Join") {
        const ids = selectedCurveIdsRef.current;
        const zh = rhinoOptionsRef.current.appearance.language === "zh-CN";
        if (ids.length && selectedMeshIdsRef.current.length) {
          log("error", zh ? "Join：请勿混选曲线和网格。" : "Join: do not mix curves and meshes.");
          return;
        }
        if (selectedMeshIdsRef.current.length) {
          try {
            const result = await joinMeshes(readMeshScope, (a,b)=>nativeMeshBoolean("Union",a,b), ()=>uid("mesh"), commit);
            if (result.status==="ok") {
              lastCreatedIdsRef.current = [result.id];
              log("result", `Join: merged ${result.count} objects into ${result.name}.`);
            } else if (result.status==="stale") {
              log("error", zh ? "Join：文档或选择已改变，请重新选择。" : "Join: document or selection changed. Select again.");
            } else {
              log("error", zh ? "Join：请选择至少两个独立、可见、未锁定的普通网格，不含图块、组或历史关联。"
                : "Join: select at least two independent visible, unlocked meshes without block, group or history links.");
            }
          } catch (e) {
            log("error", `Join failed: ${e instanceof Error ? e.message : String(e)}`);
          }
          return;
        }
        const curves = resolveSelectedCurves();
        const blocked = ids.length !== 2 || groupEditCtxRef.current ||
          groupsRef.current.some(g => g.ids.some(id => ids.includes(id))) ||
          blockInstancesRef.current.some(b => b.objectIds.some(id => ids.includes(id))) ||
          [...historyLinksRef.current].some(([a,b]) => ids.includes(a) || ids.includes(b)) ||
          curves.some(c => layersRef.current.some(l => l.name === c.layer && (l.layerLocked || l.layerHidden)));
        const result = blocked ? null : joinOpenLines(sceneCurvesRef.current, curves, ids);
        if (result?.status === "ok") {
          commit({ sceneCurves: result.curves, selectedCurveIds: [result.id] });
          log("result", zh ? "Join：已连接两条曲线。" : "Join: joined two curves.");
        } else if (result?.status === "gap") {
          const distance = formatMeasurement(result.distance, 1, rhinoOptionsRef.current.units);
          log("error", zh ? `Join：端点间距 ${distance}，请先捕捉到同一点。` :
            `Join: endpoint gap ${distance}. Snap endpoints together first.`);
        } else {
          log("error", zh ? "Join：请选择两条仅有一个公共端点的独立开放直线或折线。" :
            "Join: select two independent open lines or polylines sharing one endpoint.");
        }
        return;
      }

      /* ---- Delete ---- */
      if (name === "Delete") {
        const selected = selectedMeshIdsRef.current;
        if (refuseRectangleLegacyEdit(name,selected)) return;
        const selectedCurves = selectedCurveIdsRef.current;
        const selectedIds = new Set([...selected,...selectedCurves]);
        const availability = stageOrdinaryDelete(selectedIds,{
          hiddenMeshIds:hiddenMeshIdsRef.current, lockedMeshIds:lockedMeshIdsRef.current,
          hiddenCurveIds:hiddenCurveIdsRef.current, lockedCurveIds:lockedCurveIdsRef.current,
          layers:layersRef.current,
        });
        if (!availability.ok) {
          log("error", rhinoOptionsRef.current.appearance.language === "zh-CN"
            ? "Delete：选区中有隐藏或锁定对象。未删除任何对象，请重新选择可编辑对象。"
            : "Delete: selection contains hidden or locked objects. Nothing was deleted. Reselect editable objects.");
          return;
        }
        const blocksBefore = blockInstancesRef.current;
        const deletion = stageBlockDeletion(blocksBefore, selectedIds, availability.unavailable);
        if (!deletion.ok) {
          log("error", rhinoOptionsRef.current.appearance.language === "zh-CN"
            ? "Delete：请选中完整且未锁定、未隐藏的图块。未删除任何对象。"
            : "Delete: select a complete, unlocked and visible block. Nothing was deleted.");
          return;
        }
        const selectedLight = selectedLightIdRef.current;
        const selectedAnnotation = selectedAnnotationIdRef.current;
        if (selectedLight) {
          pushHistory();
          const nextLights = sceneLightsRef.current.filter((l) => l.id !== selectedLight);
          sceneLightsRef.current = nextLights;
          setSceneLights(nextLights);
          selectedLightIdRef.current = null;
          setSelectedLightId(null);
          log("result", "Delete: removed light. Undo (Ctrl+Z) restores it.");
        }
        if (selectedAnnotation) {
          pushHistory();
          const nextAnnotations = annotationsRef.current.filter((a) => a.id !== selectedAnnotation);
          annotationsRef.current = nextAnnotations;
          setAnnotations(nextAnnotations);
          selectedAnnotationIdRef.current = null;
          setSelectedAnnotationId(null);
          log("result", "Delete: removed annotation. Undo (Ctrl+Z) restores it.");
        }
        if (selected.length === 0 && selectedCurves.length === 0) {
          if (!selectedLight && !selectedAnnotation) log("error", "Delete: nothing selected.");
          return;
        }
        const selSet = new Set(selected);
        const curveSet = new Set(selectedCurves);
        const nextScene = sceneMeshesRef.current.filter((m) => !selSet.has(m.id));
        const nextDeleted = Array.from(new Set([...deletedMeshIdsRef.current, ...selected]));
        const beforeGroups = groupsRef.current;
        const nextGroups = removeDeletedGroupMembers(beforeGroups, new Set([...selSet,...curveSet]));
        if (!commit({
          sceneMeshes: nextScene,
          sceneCurves: sceneCurvesRef.current.filter((c) => !curveSet.has(c.id ?? "")),
          deletedMeshIds: nextDeleted,
          ...(deletion.instances !== blocksBefore ? {blockInstances:deletion.instances} : {}),
          ...(nextGroups !== beforeGroups ? {groups:nextGroups} : {}),
          selectedMeshIds: [],
          selectedCurveIds: [],
        })) return;
        log("result", `Delete: removed ${selected.length + selectedCurves.length} object(s). Undo (Ctrl+Z) restores them.`);
        return;
      }

      /* ---- Booleans (native TS mesh boolean; errors instead of fake merges) ---- */
      const boolOp = BOOLEAN_OPS[name];
      if (boolOp) {
        const zh = rhinoOptionsRef.current.appearance.language === "zh-CN";
        const pair = captureBooleanPair(readMeshScope());
        if (!pair) {
          log("error", zh ? `${name}：每次仅选两个独立、可见、未锁定的普通网格，不含图块、组或历史关联。`
            : `${name}: select exactly two independent visible, unlocked meshes without block, group or history links.`);
          return;
        }
        const {a,b} = pair;
        const current = () => {
          if (pair.matches(readMeshScope())) return true;
          log("error", zh ? `${name}：文档或选择已改变，请重新选择。`
            : `${name}: document or selection changed. Select again.`);
          return false;
        };
        try {
          const raw = await nativeMeshBoolean(boolOp, clone(a), clone(b));
          if (!current()) return;
          const resultMesh = verifiedSolidBooleanResult(raw);
          if (!resultMesh) {
            log("error", zh ? `${name}：结果未形成单个闭合实体，已保留两个原对象。`
              : `${name}: could not verify one closed solid result. Both originals kept.`);
            return;
          }
          resultMesh.id = uid("mesh");
          resultMesh.name = `${a.name} ${boolOp}`;
          resultMesh.layer = a.layer || activeLayerRef.current;
          const sourceIds = new Set([a.id, b.id]);
          const nextScene = sceneMeshesRef.current.filter((m) => !sourceIds.has(m.id));
          commit({
            sceneMeshes: [...nextScene, resultMesh],
            selectedMeshIds: [resultMesh.id],
          });
          lastCreatedIdsRef.current = [resultMesh.id];
          log("result", `${name}: created ${resultMesh.name} from ${a.name} and ${b.name}.`);
        } catch (e) {
          if (!current()) return;
          if (e instanceof MeshCsgEmptyResult && boolOp !== "Union") {
            const message = boolOp === "Difference"
              ? (zh ? "没有剩余实体，已保留两个原对象。" : "No solid remains. Both originals kept.")
              : (zh ? "没有交集实体，已保留两个原对象。" : "No solid intersection. Both originals kept.");
            log("info", `${name}: ${message}`);
          } else {
            log("error", `${name} failed: ${e instanceof Error ? e.message : String(e)}`);
          }
        }
        return;
      }

      /* ---- File / Import & export ---- */
      if (name === "Import" || name === "ImportDXF" || name === "ImportPLY") {
        if (fileInputRef.current) {
          fileInputRef.current.accept =
            name === "ImportDXF"
              ? ".dxf"
              : name === "ImportPLY"
                ? ".ply"
                : ".dxf,.ply,.obj,.stl,.gltf,.glb,.svg,.off,.3dm,.step,.stp,.iges,.json,.gh,.ghx,.jpg,.jpeg,.png,.skp";
        }
        fileInputRef.current?.click();
        log(
          "info",
          name === "ImportDXF"
            ? "ImportDXF: choose a .dxf file."
            : name === "ImportPLY"
              ? "ImportPLY: choose a .ply file."
              : "Import: choose geometry, a JPG/PNG tracing reference, or a Grasshopper .gh/.ghx file (STEP/IGES needs the desktop app).",
        );
        return;
      }
      if (name === "ExportSTEP") {
        await doExport("step");
        return;
      }
      if (name === "ExportIGES") {
        await doExport("iges");
        return;
      }
      if (name === "ExportOBJ" || name === "ExportSTL") {
        const mode = selectedOption(findOptString(options, ["SelectedOnly"]), "auto");
        if (!mode) { log("error",`${name}: use SelectedOnly=Yes or No.`); return; }
        await doExport(name === "ExportOBJ" ? "obj" : "stl", mode);
        return;
      }
      if (name === "ExportDXF") {
        const mode = selectedOption(findOptString(options, ["SelectedOnly"]), "auto");
        if (!mode) { log("error","ExportDXF: use SelectedOnly=Yes or No."); return; }
        await doExport("dxf", mode);
        return;
      }
      if (name === "ExportGLTF") {
        await doExport("gltf");
        return;
      }
      if (name === "ExportGLB") {
        await doExport("glb");
        return;
      }
      if (name === "ExportPLY") {
        await doExport("ply");
        return;
      }
      if (name === "ExportSVG" || name === "ExportPDF") {
        const view = (findOptString(options, ["View"]) ?? "top").trim().toLowerCase();
        if (view !== "top" && view !== "front" && view !== "right") {
          log("error", `${name}: use View=Top, View=Front or View=Right.`);
          return;
        }
        await doExport(name === "ExportSVG" ? "svg" : "pdf", "auto", view);
        return;
      }
      if (name === "Export3DM") {
        await doExport("3dm");
        return;
      }

      /* ---- Selection ---- */
      if (name === "SelAll" || name === "SelNone" || name === "SelLast") {
        const annotated = annotationsRef.current.some(a => a.selected);
        const transient = Boolean(subObjectRef.current || nativeSubDSelectionRef.current.length ||
          chainRef.current || subDPostSelectRef.current || selectedAnnotationIdRef.current || annotated);
        const current = {
          selectedMeshIds: selectedMeshIdsRef.current, selectedCurveIds: selectedCurveIdsRef.current,
        };
        const candidates = name === "SelNone" ? null : {
          meshes: allMeshesNow(), curves: sceneCurvesRef.current,
          hiddenMeshes: hiddenMeshIdsRef.current, hiddenCurves: hiddenCurveIdsRef.current,
          lockedMeshes: lockedMeshIdsRef.current, lockedCurves: lockedCurveIdsRef.current,
        };
        const plan = name === "SelLast"
          ? planLastSelection(current, transient, candidates!, lastCreatedIdsRef.current, layersRef.current)
          : planGlobalSelection(current, transient, candidates);
        if (!plan) {
          log("info", "SelLast: no accessible recent selection. Check hidden or locked objects.");
          return;
        }
        const { patch, record } = plan;
        if (name === "SelNone") {
          cadAnnotationPick.current = null;
          selectedAnnotationIdRef.current = null;
          setSelectedAnnotationId(null);
          if (annotated) {
            annotationsRef.current = annotationsRef.current.map(a => a.selected ? {...a,selected:false} : a);
            setAnnotations(annotationsRef.current);
          }
        }
        commit(patch, record);
        log("result", name === "SelNone" ? "SelNone: selection cleared." :
          `${name}: ${patch.selectedMeshIds.length + patch.selectedCurveIds.length} object(s) selected.`);
        return;
      }
      if (name === "SelCrv") {
        const hidden = new Set(hiddenCurveIdsRef.current);
        const locked = new Set(lockedCurveIdsRef.current);
        const ids = sceneCurvesRef.current
          .filter((c) => !hidden.has(c.id ?? "") && !locked.has(c.id ?? ""))
          .map((c) => c.id as string);
        commit({ selectedCurveIds: ids, selectedMeshIds: [] });
        log("result", `SelCrv: ${ids.length} curve(s) selected.`);
        return;
      }
      if (name === "SelSrf" || name === "SelPolysrf") {
        const hidden = new Set(hiddenMeshIdsRef.current);
        const locked = new Set(lockedMeshIdsRef.current);
        const ids = allMeshesNow()
          .filter((m) => !hidden.has(m.id) && !locked.has(m.id))
          .map((m) => m.id);
        commit({ selectedMeshIds: ids, selectedCurveIds: [] });
        log("result", `${name}: ${ids.length} surface(s) selected.`);
        return;
      }
      if (name === "Invert") {
        const hidden = new Set(hiddenMeshIdsRef.current);
        const hiddenCurves = new Set(hiddenCurveIdsRef.current);
        const locked = new Set(lockedMeshIdsRef.current);
        const lockedCurves = new Set(lockedCurveIdsRef.current);
        const selected = new Set(selectedMeshIdsRef.current);
        const selectedCurves = new Set(selectedCurveIdsRef.current);
        const ids = allMeshesNow()
          .filter((m) => !hidden.has(m.id) && !locked.has(m.id) && !selected.has(m.id))
          .map((m) => m.id);
        const curveIds = sceneCurvesRef.current
          .filter((c) => !hiddenCurves.has(c.id ?? "") && !lockedCurves.has(c.id ?? "") && !selectedCurves.has(c.id ?? ""))
          .map((c) => c.id as string);
        commit({ selectedMeshIds: ids, selectedCurveIds: curveIds });
        log("result", `Invert: ${ids.length + curveIds.length} object(s) now selected.`);
        return;
      }

      /* ---- Rhino 6 selection filters ---- */
      const visibleMeshes = (): TriMeshData[] => {
        const hidden = new Set(hiddenMeshIdsRef.current);
        const locked = new Set(lockedMeshIdsRef.current);
        return allMeshesNow().filter((m) => !hidden.has(m.id) && !locked.has(m.id));
      };
      const visibleCurves = (): CurveData[] => {
        const hidden = new Set(hiddenCurveIdsRef.current);
        const locked = new Set(lockedCurveIdsRef.current);
        return sceneCurvesRef.current.filter((c) => !!c.id && !hidden.has(c.id) && !locked.has(c.id));
      };
      const rememberSelection = () => {
        previousSelectionRef.current = {
          meshes: [...selectedMeshIdsRef.current],
          curves: [...selectedCurveIdsRef.current],
        };
      };
      const applySelection = (meshIds: string[], curveIds: string[], label: string) => {
        // Repeating a filter must not consume Undo, clear Redo or replace SelPrev.
        if (!sameCadSelection(selectedMeshIdsRef.current, selectedCurveIdsRef.current, meshIds, curveIds)) {
          rememberSelection();
          commit({ selectedMeshIds: meshIds, selectedCurveIds: curveIds });
        }
        log("result", `${label}: ${meshIds.length + curveIds.length} object(s) selected.`);
      };
      const curveLength = (c: CurveData): number => {
        let len = 0;
        for (let i = 1; i < c.points.length; i += 1) {
          const a = c.points[i - 1] as Vec3;
          const b = c.points[i] as Vec3;
          len += Math.hypot(b.x - a.x, b.y - a.y, b.z - a.z);
        }
        if (c.closed && c.points.length > 1) {
          const a = c.points[c.points.length - 1] as Vec3;
          const b = c.points[0] as Vec3;
          len += Math.hypot(b.x - a.x, b.y - a.y, b.z - a.z);
        }
        return len;
      };
      if (name === "SelPrev") {
        const prev = previousSelectionRef.current;
        const current = { meshes: [...selectedMeshIdsRef.current], curves: [...selectedCurveIdsRef.current] };
        if (prev.meshes.length + prev.curves.length === 0) {
          log("info", "SelPrev: no previous selection recorded.");
          return;
        }
        previousSelectionRef.current = current;
        commit({ selectedMeshIds: prev.meshes, selectedCurveIds: prev.curves });
        log("result", `SelPrev: restored ${prev.meshes.length + prev.curves.length} previously selected object(s).`);
        return;
      }
      if (name === "SelPt") {
        const isPoint = (c: CurveData): boolean => {
          if (c.points.length !== 2) return false;
          const a = c.points[0] as Vec3;
          const b = c.points[1] as Vec3;
          return Math.abs(a.x - b.x) < 1e-9 && Math.abs(a.y - b.y) < 1e-9 && Math.abs(a.z - b.z) < 1e-9;
        };
        applySelection([], visibleCurves().filter(isPoint).map((c) => c.id as string), "SelPt");
        return;
      }
      if (
        name === "SelOpenCrv" ||
        name === "SelClosedCrv" ||
        name === "SelLine" ||
        name === "SelPolyline"
      ) {
        const curves = visibleCurves().filter((c) =>
          name === "SelOpenCrv"
            ? !c.closed
            : name === "SelClosedCrv"
              ? c.closed
              : name === "SelLine"
                ? c.kind === "Line"
                : c.kind === "Polyline",
        );
        applySelection([], curves.map((c) => c.id as string), name);
        return;
      }
      if (name === "SelMesh" || name === "SelOpenPolysrf" || name === "SelClosedPolysrf") {
        const meshes = visibleMeshes().filter((m) =>
          name === "SelMesh" ? true : name === "SelClosedPolysrf" ? meshIsClosed(m) : !meshIsClosed(m),
        );
        applySelection(meshes.map((m) => m.id), [], name);
        return;
      }
      if (name === "SelLayer") {
        const layer = (findOptString(options, ["Layer", "Name"]) ?? activeLayerRef.current).trim().toLowerCase();
        const meshes = visibleMeshes().filter((m) => (m.layer || "").toLowerCase() === layer);
        const curves = visibleCurves().filter((c) => (c.layer || "").toLowerCase() === layer);
        if (meshes.length + curves.length === 0) {
          log("info", `SelLayer: no visible objects on layer “${layer}”.`);
          return;
        }
        applySelection(meshes.map((m) => m.id), curves.map((c) => c.id as string), `SelLayer ${layer}`);
        return;
      }
      if (name === "ImportCAD") {
        cadFileInputRef.current?.click();
        return;
      }
      if (name === "ImportSKP") {
        skpFileInputRef.current?.click();
        return;
      }
      if (name === "ExportSKP") {
        const fmt = String(findOptString(options, ["Format"]) ?? "vff").toLowerCase() === "2017" ? "2017" : "vff";
        const isYesOpt = (v: string | undefined) => /^(yes|true|1|on)$/i.test((v ?? "").trim());
        await handleExportSkp({
          format: fmt,
          selectedOnly: isYesOpt(findOptString(options, ["SelectedOnly"])),
          tessellateExact: isYesOpt(findOptString(options, ["TessellateExact"])),
        });
        return;
      }
      if (name === "ExportCAD") {
        const mode = selectedOption(findOptString(options, ["SelectedOnly"]), "all");
        if (!mode) { log("error","ExportCAD: use SelectedOnly=Yes or No."); return; }
        await handleExportCad(mode === "selected");
        return;
      }
      if (name === "LayIso") {
        const targets=new Set<string>();
        for (const mesh of allMeshesNow()) if (selectedMeshIdsRef.current.includes(mesh.id)) targets.add(mesh.layer || "Default");
        for (const curve of sceneCurvesRef.current) if (curve.id && selectedCurveIdsRef.current.includes(curve.id)) targets.add(curve.layer || "Default");
        if (!targets.size) targets.add(activeLayerRef.current);
        applyLayerIsolation(targets);
        return;
      }
      if (name === "LayUniso") {
        const owned=layerIsolationRef.current;
        const zh=rhinoOptionsRef.current.appearance.language === "zh-CN";
        if (!owned || owned.session!==documentStore.session) {
          log("info", zh ? "当前工程没有可恢复的图层隔离；原有隐藏状态未改变。" :
            "No layer isolation to restore in this project. Existing visibility was not changed.");
          return;
        }
        const next=releaseLayerIsolation({meshIds:hiddenMeshIdsRef.current,curveIds:hiddenCurveIdsRef.current},owned);
        commit({hiddenMeshIds:next.meshIds,hiddenCurveIds:next.curveIds,layerIsolation:null});
        log("result", zh ? "已退出图层隔离；其他隐藏状态保留。" : "Layer isolation restored. Other hides were preserved.");
        return;
      }
      if (name === "SelColor") {
        const hex = findOptString(options, ["Color"]);
        let target: [number, number, number] = [
          num(["r", "Red"], 170),
          num(["g", "Green"], 175),
          num(["b", "Blue"], 182),
        ];
        if (hex) {
          const clean = hex.replace("#", "");
          if (/^[0-9a-f]{6}$/i.test(clean)) {
            target = [
              Number.parseInt(clean.slice(0, 2), 16),
              Number.parseInt(clean.slice(2, 4), 16),
              Number.parseInt(clean.slice(4, 6), 16),
            ];
          }
        }
        const to255 = (c: [number, number, number]): [number, number, number] => {
          const max = Math.max(c[0], c[1], c[2]);
          return max <= 1.001 ? [c[0] * 255, c[1] * 255, c[2] * 255] : c;
        };
        const near = (c: [number, number, number] | undefined): boolean => {
          if (!c) return false;
          const v = to255(c);
          return (
            Math.abs(v[0] - target[0]) <= 2 &&
            Math.abs(v[1] - target[1]) <= 2 &&
            Math.abs(v[2] - target[2]) <= 2
          );
        };
        const meshes = visibleMeshes().filter((m) => near(m.color));
        const curves = visibleCurves().filter((c) => near(c.color));
        if (meshes.length + curves.length === 0) {
          log("info", `SelColor: no object matches rgb(${target.join(", ")}).`);
          return;
        }
        applySelection(meshes.map((m) => m.id), curves.map((c) => c.id as string), `SelColor rgb(${target.join(",")})`);
        return;
      }
      if (name === "SelName") {
        const owned=exactRegistry.current;
        if (owned?.scope==="mixed") {
          if (exactEditSubmitting() || interactiveSessionRef.current || groupEditCtxRef.current) return;
          const raw=(findOptString(options, ["Name", "Pattern"]) ?? parsed.rawArgs).trim();
          const scene=documentStore.getSnapshot();
          const result=mixedSelName({
            registry:owned,meshes:scene.sceneMeshes,curves:scene.sceneCurves,layers:layersRef.current,
            blockedMeshes:new Set([...hiddenMeshIdsRef.current,...lockedMeshIdsRef.current,...deletedMeshIdsRef.current]),
            blockedCurves:new Set([...hiddenCurveIdsRef.current,...lockedCurveIdsRef.current]),
          },raw);
          if (result.kind!=="picked") {
            log("info",result.kind==="ambiguous"?"SelName: several objects share this name. Use a unique object ID.":
              "SelName: enter the unique full name or ID of a visible, unlocked scene object.");
            return;
          }
          if (!sameCadSelection(selectedMeshIdsRef.current,selectedCurveIdsRef.current,result.meshIds,result.curveIds) ||
              subObjectRef.current || physicalEdgeRef.current.length || nativeSubDSelectionRef.current.length) {
            rememberSelection();
            exactPreviewCancel();
            selectComponents([]); physicalEdgeRef.current=[]; setPhysicalEdgeSelection([]);
            selectedMeshIdsRef.current=result.meshIds; setSelectedMeshIds(result.meshIds);
            selectedCurveIdsRef.current=result.curveIds; setSelectedCurveIds(result.curveIds);
          }
          log("result",`SelName “${raw}”: 1 object(s) selected.`);
          return;
        }
        const pattern = (findOptString(options, ["Name", "Pattern"]) ?? parsed.rawArgs).trim().toLowerCase();
        if (!pattern) {
          const names = [
            ...allMeshesNow().map((m) => m.name),
            ...sceneCurvesRef.current.map((c) => c.name ?? ""),
          ].filter(Boolean);
          log(
            "info",
            `SelName: ${names.length} named object(s) — pass Name=pattern. Some names: ${[...new Set(names)].slice(0, 12).join(", ")}`,
          );
          return;
        }
        const meshes = allMeshesNow().filter((m) => m.name.toLowerCase().includes(pattern));
        const curves = sceneCurvesRef.current.filter((c) => (c.name ?? "").toLowerCase().includes(pattern));
        applySelection(
          meshes.map((m) => m.id),
          curves.map((c) => c.id).filter((id): id is string => !!id),
          `SelName “${pattern}”`,
        );
        return;
      }
      if (name === "SelDup") {
        const bySig = new Map<string, string[]>();
        for (const m of allMeshesNow()) {
          const sig = meshSignature(m);
          bySig.set(sig, [...(bySig.get(sig) ?? []), m.id]);
        }
        const dupIds = [...bySig.values()].filter((ids) => ids.length > 1).flat();
        if (dupIds.length === 0) {
          log("info", "SelDup: no duplicate objects found.");
          return;
        }
        applySelection(dupIds, [], "SelDup");
        return;
      }
      if (name === "SelShortCrv") {
        const maxLen = num(["Length", "MaxLength"], 5);
        const curves = visibleCurves().filter((c) => curveLength(c) < maxLen);
        applySelection([], curves.map((c) => c.id as string), `SelShortCrv < ${fmt2(maxLen)}`);
        return;
      }
      if (name === "SelSmall") {
        const maxSize = num(["Size", "MaxSize"], 5);
        const meshes = visibleMeshes().filter((m) => {
          const s = computeMeshStats(m);
          return (
            Math.hypot(
              (s.max[0] as number) - (s.min[0] as number),
              (s.max[1] as number) - (s.min[1] as number),
              (s.max[2] as number) - (s.min[2] as number),
            ) < maxSize
          );
        });
        applySelection(meshes.map((m) => m.id), [], `SelSmall < ${fmt2(maxSize)}`);
        return;
      }
      if (name === "SelVisible") {
        applySelection(
          visibleMeshes().map((m) => m.id),
          visibleCurves().map((c) => c.id as string),
          "SelVisible",
        );
        return;
      }

      /* ---- Visibility ---- */
      if (name === "Hide") {
        const selected = selectedMeshIdsRef.current;
        const selectedCurves = selectedCurveIdsRef.current;
        if (layersRef.current.some(l => l.layerHidden?.meshIds.some(id => selected.includes(id)) ||
            l.layerHidden?.curveIds.some(id => selectedCurves.includes(id)))) {
          log("error", "Hide: selection already hidden by a layer. Release the layer first.");
          return;
        }
        if (selected.length === 0 && selectedCurves.length === 0) {
          log("error", "Hide: nothing selected.");
          return;
        }
        const owner = layerIsolationRef.current;
        // An explicit Hide promotes these temporary hides to independent
        // hides, so leaving the isolation cannot reveal them again.
        const layerIsolation = owner?.session === documentStore.session
          ? {...owner,...releaseLayerIsolation(owner,{meshIds:selected,curveIds:selectedCurves})}
          : undefined;
        commit({
          layerIsolation,
          hiddenMeshIds: Array.from(new Set([...hiddenMeshIdsRef.current, ...selected])),
          hiddenCurveIds: Array.from(new Set([...hiddenCurveIdsRef.current, ...selectedCurves])),
          selectedMeshIds: [],
          selectedCurveIds: [],
        });
        log("result", `Hide: ${selected.length + selectedCurves.length} object(s) hidden. Run Show to bring them back.`);
        return;
      }
      if (name === "Show") {
        const hidden = new Set(hiddenMeshIdsRef.current);
        const hiddenCurves = new Set(hiddenCurveIdsRef.current);
        const selectedHidden = selectedMeshIdsRef.current.filter((id) => hidden.has(id));
        const selectedHiddenCurves = selectedCurveIdsRef.current.filter((id) => hiddenCurves.has(id));
        if (selectedHidden.length > 0 || selectedHiddenCurves.length > 0) {
          commit({
            hiddenMeshIds: hiddenMeshIdsRef.current.filter((id) => !selectedHidden.includes(id)),
            hiddenCurveIds: hiddenCurveIdsRef.current.filter((id) => !selectedHiddenCurves.includes(id)),
          });
          log("result", `Show: ${selectedHidden.length + selectedHiddenCurves.length} selected object(s) shown.`);
        } else {
          commit({ hiddenMeshIds: [], hiddenCurveIds: [] });
          log("result", "Show: all hidden objects shown.");
        }
        return;
      }
      if (name === "Isolate") {
        if (layerIsolationRef.current?.session === documentStore.session) {
          log("info", rhinoOptionsRef.current.appearance.language === "zh-CN"
            ? "请先用 LayUniso 退出图层隔离。" : "Exit layer isolation with LayUniso first.");
          return;
        }
        const selected = new Set([...selectedMeshIdsRef.current, ...selectedCurveIdsRef.current]);
        if (selected.size === 0) {
          log("error", "Isolate: select the object(s) to keep visible first.");
          return;
        }
        const ids = allMeshesNow()
          .filter((m) => !selected.has(m.id))
          .map((m) => m.id);
        const curveIds = sceneCurvesRef.current
          .filter((c) => !selected.has(c.id ?? ""))
          .map((c) => c.id as string);
        isolateRestoreRef.current = {
          hiddenMeshes: [...hiddenMeshIdsRef.current],
          hiddenCurves: [...hiddenCurveIdsRef.current],
        };
        commit({
          hiddenMeshIds: Array.from(new Set([...hiddenMeshIdsRef.current, ...ids])),
          hiddenCurveIds: Array.from(new Set([...hiddenCurveIdsRef.current, ...curveIds])),
        });
        log("result", `Isolate: ${selected.size} object(s) kept, ${ids.length + curveIds.length} hidden.`);
        return;
      }
      if (name === "Lock") {
        const selected = selectedMeshIdsRef.current;
        const selectedCurves = selectedCurveIdsRef.current;
        if (layersRef.current.some(l => l.layerLocked?.meshIds.some(id => selected.includes(id)) ||
            l.layerLocked?.curveIds.some(id => selectedCurves.includes(id)))) {
          log("error", "Lock: selection already locked by a layer. Release the layer first.");
          return;
        }
        if (selected.length === 0 && selectedCurves.length === 0) {
          log("error", "Lock: nothing selected.");
          return;
        }
        const selSet = new Set(selected);
        const curveSet = new Set(selectedCurves);
        commit({
          lockedMeshIds: Array.from(new Set([...lockedMeshIdsRef.current, ...selected])),
          lockedCurveIds: Array.from(new Set([...lockedCurveIdsRef.current, ...selectedCurves])),
          selectedMeshIds: selectedMeshIdsRef.current.filter((id) => !selSet.has(id)),
          selectedCurveIds: selectedCurveIdsRef.current.filter((id) => !curveSet.has(id)),
        });
        log("result", `Lock: ${selected.length + selectedCurves.length} object(s) locked (excluded from picking/editing).`);
        return;
      }
      if (name === "Unlock") {
        const locked = new Set(lockedMeshIdsRef.current);
        const lockedCurves = new Set(lockedCurveIdsRef.current);
        const selectedLocked = selectedMeshIdsRef.current.filter((id) => locked.has(id));
        const selectedLockedCurves = selectedCurveIdsRef.current.filter((id) => lockedCurves.has(id));
        if (selectedLocked.length > 0 || selectedLockedCurves.length > 0) {
          commit({
            lockedMeshIds: lockedMeshIdsRef.current.filter((id) => !selectedLocked.includes(id)),
            lockedCurveIds: lockedCurveIdsRef.current.filter((id) => !selectedLockedCurves.includes(id)),
          });
          log("result", `Unlock: ${selectedLocked.length + selectedLockedCurves.length} object(s) unlocked.`);
        } else {
          const count = lockedMeshIdsRef.current.length + lockedCurveIdsRef.current.length;
          commit({ lockedMeshIds: [], lockedCurveIds: [] });
          log("result", `Unlock: all objects unlocked (${count}).`);
        }
        return;
      }
      if (name === "ShowSelected") {
        const hidden = new Set(hiddenMeshIdsRef.current);
        const hiddenCurves = new Set(hiddenCurveIdsRef.current);
        const meshSel = selectedMeshIdsRef.current.filter((id) => hidden.has(id));
        const curveSel = selectedCurveIdsRef.current.filter((id) => hiddenCurves.has(id));
        if (meshSel.length + curveSel.length === 0) {
          log("info", "ShowSelected: select hidden objects first (Show unhides everything).");
          return;
        }
        commit({
          hiddenMeshIds: hiddenMeshIdsRef.current.filter((id) => !meshSel.includes(id)),
          hiddenCurveIds: hiddenCurveIdsRef.current.filter((id) => !curveSel.includes(id)),
        });
        log("result", `ShowSelected: ${meshSel.length + curveSel.length} object(s) shown.`);
        return;
      }
      if (name === "Unisolate") {
        if (layerIsolationRef.current?.session === documentStore.session) {
          log("info", rhinoOptionsRef.current.appearance.language === "zh-CN"
            ? "请先用 LayUniso 退出图层隔离。" : "Exit layer isolation with LayUniso first.");
          return;
        }
        const restore = isolateRestoreRef.current;
        if (!restore) {
          log("info", rhinoOptionsRef.current.appearance.language === "zh-CN"
            ? "没有可解除的对象隔离，现有隐藏状态不变。若要显示全部隐藏对象，请使用 Show。"
            : "No object isolation to restore. Existing visibility is unchanged. Use Show to reveal all hidden objects.");
          return;
        }
        isolateRestoreRef.current = null;
        commit({ hiddenMeshIds: restore.hiddenMeshes, hiddenCurveIds: restore.hiddenCurves });
        log("result", "Unisolate: restored the pre-Isolate visibility.");
        return;
      }
      if (name === "UnlockSelected") {
        const locked = new Set(lockedMeshIdsRef.current);
        const lockedCurves = new Set(lockedCurveIdsRef.current);
        const meshSel = selectedMeshIdsRef.current.filter((id) => locked.has(id));
        const curveSel = selectedCurveIdsRef.current.filter((id) => lockedCurves.has(id));
        if (meshSel.length + curveSel.length === 0) {
          log("info", "UnlockSelected: select locked objects first.");
          return;
        }
        commit({
          lockedMeshIds: lockedMeshIdsRef.current.filter((id) => !meshSel.includes(id)),
          lockedCurveIds: lockedCurveIdsRef.current.filter((id) => !curveSel.includes(id)),
        });
        log("result", `UnlockSelected: ${meshSel.length + curveSel.length} object(s) unlocked.`);
        return;
      }
      if (name === "HideSwap" || name === "LockSwap") {
        const allMeshIds = allMeshesNow().map((m) => m.id);
        const allCurveIds = sceneCurvesRef.current
          .map((c) => c.id)
          .filter((id): id is string => !!id);
        if (name === "HideSwap") {
          const hidden = new Set(hiddenMeshIdsRef.current);
          const hiddenCurves = new Set(hiddenCurveIdsRef.current);
          const nextHidden = allMeshIds.filter((id) => !hidden.has(id));
          const nextHiddenCurves = allCurveIds.filter((id) => !hiddenCurves.has(id));
          commit({
            hiddenMeshIds: nextHidden,
            hiddenCurveIds: nextHiddenCurves,
            selectedMeshIds: [],
            selectedCurveIds: [],
          });
          log(
            "result",
            `HideSwap: ${hidden.size + hiddenCurves.size} shown, ${nextHidden.length + nextHiddenCurves.length} hidden.`,
          );
        } else {
          const locked = new Set(lockedMeshIdsRef.current);
          const lockedCurves = new Set(lockedCurveIdsRef.current);
          const nextLocked = allMeshIds.filter((id) => !locked.has(id));
          const nextLockedCurves = allCurveIds.filter((id) => !lockedCurves.has(id));
          commit({
            lockedMeshIds: nextLocked,
            lockedCurveIds: nextLockedCurves,
            selectedMeshIds: [],
            selectedCurveIds: [],
          });
          log(
            "result",
            `LockSwap: ${locked.size + lockedCurves.size} unlocked, ${nextLocked.length + nextLockedCurves.length} locked.`,
          );
        }
        return;
      }

      /* ---- Rhino 6 groups ---- */
      const setGroupsLive = (next: ObjectGroup[]) => {
        pushHistory();
        groupsRef.current = next;
        setGroups(next);
      };
      if (name === "Group") {
        const selected = [...selectedMeshIdsRef.current, ...selectedCurveIdsRef.current];
        if (refuseRectangleLegacyEdit(name,selected)) return;
        if (selected.length === 0) {
          log("error", "Group: nothing selected.");
          return;
        }
        const requested = (findOptString(options, ["Name", "Group"]) ?? "").trim();
        let gname = requested;
        if (!gname) {
          let n = groupsRef.current.length + 1;
          while (groupsRef.current.some((g) => g.name === `Group ${String(n).padStart(2, "0")}`)) n += 1;
          gname = `Group ${String(n).padStart(2, "0")}`;
        }
        const existing = groupsRef.current.find((g) => g.name.toLowerCase() === gname.toLowerCase());
        const next = existing
          ? groupsRef.current.map((g) =>
              g === existing ? { ...g, ids: Array.from(new Set([...g.ids, ...selected])) } : g,
            )
          : [...groupsRef.current, { name: gname, ids: selected }];
        setGroupsLive(next);
        log("result", `Group: ${selected.length} object(s) in “${gname}”${existing ? " (merged)" : ""}.`);
        return;
      }
      if (name === "Ungroup") {
        const selected = new Set([...selectedMeshIdsRef.current, ...selectedCurveIdsRef.current]);
        if (selected.size === 0) {
          log("error", "Ungroup: nothing selected.");
          return;
        }
        const before = groupsRef.current.length;
        const next = groupsRef.current
          .map((g) => ({ ...g, ids: g.ids.filter((id) => !selected.has(id)) }))
          .filter((g) => g.ids.length > 0);
        setGroupsLive(next);
        log("result", `Ungroup: removed the selection from groups (${before - next.length} empty group(s) dissolved).`);
        return;
      }
      if (name === "AddToGroup" || name === "RemoveFromGroup") {
        const selected = [...selectedMeshIdsRef.current, ...selectedCurveIdsRef.current];
        if (name==="AddToGroup" && refuseRectangleLegacyEdit(name,selected)) return;
        if (selected.length === 0) {
          log("error", `${name}: nothing selected.`);
          return;
        }
        const requested = (findOptString(options, ["Name", "Group"]) ?? "").trim();
        if (!requested) {
          log(
            "error",
            `${name}: enter Name=GroupName (${groupsRef.current.map((g) => g.name).join(", ") || "no groups yet"}).`,
          );
          return;
        }
        const group = groupsRef.current.find((g) => g.name.toLowerCase() === requested.toLowerCase());
        if (!group) {
          log("error", `${name}: group “${requested}” not found.`);
          return;
        }
        const selectedSet = new Set(selected);
        const next = groupsRef.current
          .map((g) =>
            g.name !== group.name
              ? g
              : name === "AddToGroup"
                ? { ...g, ids: Array.from(new Set([...g.ids, ...selected])) }
                : { ...g, ids: g.ids.filter((id) => !selectedSet.has(id)) },
          )
          .filter((g) => g.ids.length > 0 || g.name !== group.name);
        setGroupsLive(next);
        log(
          "result",
          `${name}: ${selected.length} object(s) ${name === "AddToGroup" ? "added to" : "removed from"} “${group.name}”.`,
        );
        return;
      }
      if (name === "SelGroup") {
        const requested = (findOptString(options, ["Name", "Group"]) ?? "").trim();
        const selected = new Set([...selectedMeshIdsRef.current, ...selectedCurveIdsRef.current]);
        const targets = requested
          ? groupsRef.current.filter((g) => g.name.toLowerCase() === requested.toLowerCase())
          : groupsRef.current.filter((g) => g.ids.some((id) => selected.has(id)));
        if (targets.length === 0) {
          log(
            "info",
            `SelGroup: no matching group${requested ? ` “${requested}”` : " for the selection"} (${groupsRef.current.length} group(s) exist).`,
          );
          return;
        }
        const ids = Array.from(new Set(targets.flatMap((g) => g.ids)));
        // Layer masks own specific object IDs; a partially masked layer may
        // still contain editable objects. Use the same effective masks as Move.
        const visibleMeshIds = new Set(visibleMeshes().map((m) => m.id));
        const visibleCurveIds = new Set(visibleCurves().map((c) => c.id));
        const meshIds = ids.filter((id) => visibleMeshIds.has(id));
        const curveIds = ids.filter((id) => visibleCurveIds.has(id));
        const label = `SelGroup ${targets.map((g) => g.name).join(", ")}`;
        if (!meshIds.length && !curveIds.length) {
          log("info", lang === "zh-CN"
            ? `${label}：没有可选成员。请显示并解锁相关图层或对象；原选区未变。`
            : `${label}: no visible, unlocked group members. Show or unlock the relevant layers or objects. Existing selection unchanged.`);
          return;
        }
        applySelection(meshIds, curveIds, label);
        return;
      }

      /* ---- Rhino 6 block instances ---- */
      const setBlocksLive = (next: BlockDef[]) => {
        blocksRef.current = next;
        setBlocks(next);
      };
      const blockGeometry = (
        def: BlockDef,
        insertion: Pt,
        scale: number,
        angleDeg: number,
      ): { meshes: TriMeshData[]; curves: CurveData[] } => {
        const offset: Pt = [
          insertion[0] - def.basePoint[0],
          insertion[1] - def.basePoint[1],
          insertion[2] - def.basePoint[2],
        ];
        const xformOpts: CurveTransformOptions = {
          translate: offset,
          scale: [scale, scale, scale],
          rotateDeg: [0, 0, angleDeg],
          pivot: def.basePoint,
        };
        return {
          meshes: def.meshes.map((m) => transformMeshLocal(clone(m), xformOpts)),
          curves: def.curves.map((c) => curveTransform(c, xformOpts)),
        };
      };
      const insertBlockInstance = (def: BlockDef, insertion: Pt, scale: number, angleDeg: number): number => {
        const geo = blockGeometry(def, insertion, scale, angleDeg);
        const merged = mergeMeshList(geo.meshes, `${def.name} <Block>`);
        const curves = geo.curves.map((c) => {
          const out = clone(c);
          out.id = uid("crv");
          out.name = `${def.name} <Block>`;
          out.layer = activeLayerRef.current;
          return out;
        });
        const objectIds: string[] = [];
        if (merged) {
          merged.id = uid("mesh");
          merged.name = uniqueMeshName(`${def.name} <Block>`);
          merged.layer = activeLayerRef.current;
          objectIds.push(merged.id);
        }
        for (const c of curves) objectIds.push(c.id as string);
        const instance: BlockInstance = {
          id: uid("blk"),
          blockName: def.name,
          insertion,
          scale,
          angleDeg,
          objectIds,
        };
        blockInstancesRef.current = [...blockInstancesRef.current, instance];
        for (const oid of objectIds) blockObjectMapRef.current.set(oid, instance.id);
        commit({
          sceneMeshes: merged ? [...sceneMeshesRef.current, merged] : sceneMeshesRef.current,
          sceneCurves: curves.length ? [...sceneCurvesRef.current, ...curves] : sceneCurvesRef.current,
          selectedMeshIds: merged ? [merged.id] : [],
          selectedCurveIds: curves.map((c) => c.id as string),
        },false);
        return objectIds.length;
      };
      if (name === "Block") {
        const sceneSource = resolveSelected().filter((m) =>
          sceneMeshesRef.current.some((s) => s.id === m.id),
        );
        const curveSource = resolveSelectedCurves();
        if (refuseRectangleLegacyEdit(name,sceneSource.map(mesh=>mesh.id))) return;
        if (sceneSource.length === 0 && curveSource.length === 0) {
          log("error", "Block: select scene mesh/curve objects first (blueprint result objects cannot be blocked).");
          return;
        }
        const basePoint = vec(["BasePoint", "Point", "Base", "Origin"], [0, 0, 0]);
        const requested = (findOptString(options, ["Name"]) ?? "").trim();
        const bname = requested || `Block ${String(blocksRef.current.length + 1).padStart(2, "0")}`;
        const def: BlockDef = {
          name: bname,
          basePoint,
          meshes: sceneSource.map((m) => clone(m)),
          curves: curveSource.map((c) => clone(c)),
        };
        pushHistory();
        setBlocksLive([
          ...blocksRef.current.filter((b) => b.name.toLowerCase() !== bname.toLowerCase()),
          def,
        ]);
        const meshIds = new Set(sceneSource.map((m) => m.id));
        const curveIds = new Set(curveSource.map((c) => c.id ?? ""));
        commit({
          sceneMeshes: sceneMeshesRef.current.filter((m) => !meshIds.has(m.id)),
          sceneCurves: sceneCurvesRef.current.filter((c) => !curveIds.has(c.id ?? "")),
          selectedMeshIds: [],
          selectedCurveIds: [],
        },false);
        const inserted = insertBlockInstance(def, basePoint, 1, 0);
        log(
          "result",
          `Block: defined “${bname}” from ${sceneSource.length + curveSource.length} object(s) and inserted ${inserted} instance object(s).`,
        );
        return;
      }
      if (name === "Insert") {
        const requested = (findOptString(options, ["Name", "Block"]) ?? "").trim();
        const def = requested
          ? blocksRef.current.find((b) => b.name.toLowerCase() === requested.toLowerCase())
          : blocksRef.current[blocksRef.current.length - 1];
        if (!def) {
          log(
            "error",
            `Insert: block not found${requested ? ` “${requested}”` : " (no blocks defined)"} — run Block first or BlockManager to list.`,
          );
          return;
        }
        const point = vec(["Point", "Insertion", "Center", "Origin"], [0, 0, 0]);
        const mode = (findOptString(options, ["Members"]) ?? "Merged").trim().toLowerCase();
        if (mode !== "merged" && mode !== "separate") {
          log("error","Insert: use Members=Merged or Members=Separate."); return;
        }
        if (mode === "separate") {
          if (groupEditCtxRef.current || blocksRef.current.filter(b=>b.name.toLowerCase()===def.name.toLowerCase()).length !== 1) {
            log("error","Insert: exit edit mode and select one unambiguous definition."); return;
          }
          const scale = num(["Scale","Factor"],1), angleDeg = num(["Angle","Rotation"],0);
          const world = blockGeometry(def,point,scale,angleDeg).meshes;
          const owner: BlockInstance = {id:uid("blk"),blockName:def.name,insertion:point,
            scale,angleDeg,objectIds:world.map(()=>uid("mesh"))};
          const occupied = new Set([...allMeshesNow(),...sceneCurvesRef.current,...blockInstancesRef.current]
            .flatMap(o=>o.id ? [o.id] : []));
          const draft = stageSeparateInsert(def,world,owner,occupied,activeLayerRef.current);
          if (!draft.ok) { log("error","Insert: "+draft.error); return; }
          commit({sceneMeshes:[...sceneMeshesRef.current,...draft.meshes],
            blockInstances:[...blockInstancesRef.current,draft.owner],
            selectedMeshIds:draft.owner.objectIds,selectedCurveIds:[]});
          log("result", "Insert: "+def.name+" ("+draft.meshes.length+" separate mesh members).");
          return;
        }
        pushHistory();
        const inserted = insertBlockInstance(def, point, num(["Scale", "Factor"], 1), num(["Angle", "Rotation"], 0));
        log("result", `Insert: “${def.name}” at ${fmtVec(point)} (${inserted} object(s)).`);
        return;
      }
      if (name === "ExplodeBlock") {
        const selected = new Set([...selectedMeshIdsRef.current, ...selectedCurveIdsRef.current]);
        const instanceIds = new Set(
          [...selected]
            .map((id) => blockObjectMapRef.current.get(id))
            .filter((v): v is string => !!v),
        );
        if (instanceIds.size === 0) {
          log("info", "ExplodeBlock: select block instance objects first (SelBlockInstance).");
          return;
        }
        const removed = new Set<string>();
        const explodedMeshes: TriMeshData[] = [];
        const explodedCurves: CurveData[] = [];
        for (const iid of instanceIds) {
          const instance = blockInstancesRef.current.find((i) => i.id === iid);
          if (!instance) continue;
          for (const oid of instance.objectIds) removed.add(oid);
          const def = blocksRef.current.find((b) => b.name === instance.blockName);
          if (!def) continue;
          const geo = blockGeometry(def, instance.insertion, instance.scale, instance.angleDeg);
          for (const m of geo.meshes) {
            m.id = uid("mesh");
            m.name = uniqueMeshName(`${def.name} Exploded`);
            m.layer = activeLayerRef.current;
            explodedMeshes.push(m);
          }
          for (const c of geo.curves) {
            c.id = uid("crv");
            c.name = `${def.name} Exploded`;
            c.layer = activeLayerRef.current;
            explodedCurves.push(c);
          }
        }
        pushHistory();
        blockInstancesRef.current = blockInstancesRef.current.filter((i) => !instanceIds.has(i.id));
        for (const oid of removed) blockObjectMapRef.current.delete(oid);
        commit({
          sceneMeshes: [...sceneMeshesRef.current.filter((m) => !removed.has(m.id)), ...explodedMeshes],
          sceneCurves: [...sceneCurvesRef.current.filter((c) => !removed.has(c.id ?? "")), ...explodedCurves],
          selectedMeshIds: explodedMeshes.map((m) => m.id),
          selectedCurveIds: explodedCurves.map((c) => c.id as string),
        },false);
        log(
          "result",
          `ExplodeBlock: ${instanceIds.size} instance(s) exploded into ${explodedMeshes.length} mesh(es) + ${explodedCurves.length} curve(s).`,
        );
        return;
      }
      if (name === "BlockManager") {
        const requested = (findOptString(options, ["Name"]) ?? "").trim();
        const instances = blockInstancesRef.current;
        if (requested) {
          const ids = new Set(
            instances
              .filter((i) => i.blockName.toLowerCase() === requested.toLowerCase())
              .flatMap((i) => i.objectIds),
          );
          if (ids.size === 0) {
            log("info", `BlockManager: no instances of “${requested}”.`);
            return;
          }
          applySelection(
            [...ids].filter((id) => allMeshesNow().some((m) => m.id === id)),
            [...ids].filter((id) => sceneCurvesRef.current.some((c) => c.id === id)),
            `BlockManager ${requested}`,
          );
          return;
        }
        if (blocksRef.current.length === 0) {
          log("info", "BlockManager: no block definitions yet — select objects and run Block.");
          return;
        }
        for (const def of blocksRef.current) {
          const count = instances.filter((i) => i.blockName === def.name).length;
          log(
            "info",
            `Block “${def.name}”: ${def.meshes.length} mesh(es), ${def.curves.length} curve(s), base ${fmtVec(def.basePoint)}, ${count} instance(s).`,
          );
        }
        log(
          "info",
          `BlockManager: ${instances.length} instance(s) total — run BlockManager Name=BlockName to select them, ExplodeBlock to explode.`,
        );
        return;
      }
      if (name === "SelBlockInstance") {
        const ids = blockInstancesRef.current.flatMap((i) => i.objectIds);
        if (ids.length === 0) {
          log("info", "SelBlockInstance: no block instances in the scene.");
          return;
        }
        applySelection(
          ids.filter((id) => allMeshesNow().some((m) => m.id === id)),
          ids.filter((id) => sceneCurvesRef.current.some((c) => c.id === id)),
          "SelBlockInstance",
        );
        return;
      }

      /* ---- Construction plane (CPlane) ---- */
      const setCPlaneLive = (next: CPlaneState, label: string) => {
        pushHistory();
        const normalized = normalizeCPlane(next);
        cplaneRef.current = normalized;
        setCplane(normalized);
        const hist = cplaneStackRef.current;
        hist.stack = [...hist.stack.slice(0, hist.index + 1), normalized].slice(-40);
        hist.index = hist.stack.length - 1;
        log(
          "result",
          `CPlane: ${label} — origin ${fmtVec(normalized.origin)}, X ${fmtVec(normalized.xAxis)}, Y ${fmtVec(normalized.yAxis)}.`,
        );
      };
      if (name === "CPlaneWorldTop") {
        setCPlaneLive({ ...WORLD_TOP_CPLANE }, "World Top");
        return;
      }
      if (name === "CPlaneWorldFront") {
        const applyFront=()=>setCPlaneLive({ ...WORLD_FRONT_CPLANE }, "World Front");
        if (!exactRegistry.current) applyFront();
        else if (!runExactWorldFront(
          ()=>exactEditSubmitting() || [...pendingExplicitEdits.current].some(job=>
            !job.cancelled && job.session===documentStore.session),
          ()=>{exactPreviewCancel();},applyFront,
        )) {
          log("info",rhinoOptionsRef.current.appearance.language==="zh-CN"
            ? "CPlane：请等当前精确编辑结束后再切换工作平面。"
            : "CPlane: wait for the pending exact edit to finish before changing the construction plane.");
        }
        return;
      }
      if (name === "CPlaneWorldRight") {
        setCPlaneLive({ ...WORLD_RIGHT_CPLANE }, "World Right");
        return;
      }
      if (name === "CPlane3Pt") {
        const origin = vec(["Origin", "Point", "Center", "Base"], [0, 0, 0]);
        const xPoint = vec(["XPoint", "PointX", "XAxis", "Point1"], [1, 0, 0]);
        const yPoint = vec(["YPoint", "PointY", "YAxis", "Point2"], [0, 1, 0]);
        const next = cplaneFromPoints(origin, xPoint, yPoint);
        if (!next) {
          log("error", "CPlane3Pt: points are collinear — pick three non-collinear points.");
          return;
        }
        setCPlaneLive(next, "3-Point");
        return;
      }
      if (name === "CPlaneOrigin") {
        const point = vec(["Point", "Origin", "Center"], [0, 0, 0]);
        setCPlaneLive({ ...cplaneRef.current, origin: point }, `origin ${fmtVec(point)}`);
        return;
      }
      if (name === "CPlaneObject") {
        const target = resolveSelected()[0] ?? allMeshesNow().slice(-1)[0];
        if (!target) {
          log("error", "CPlaneObject: no mesh in the scene.");
          return;
        }
        const normalVec = planarMeshNormal(target);
        if (!normalVec) {
          log("error", `CPlaneObject: ${target.name} is not planar.`);
          return;
        }
        const center = computeMeshStats(target).center;
        setCPlaneLive(
          cplaneFromNormal(center, [normalVec.x, normalVec.y, normalVec.z], `Object: ${target.name}`),
          `object ${target.name}`,
        );
        return;
      }
      if (name === "CPlanePrevious" || name === "CPlaneNext") {
        const hist = cplaneStackRef.current;
        const nextIndex = name === "CPlaneNext" ? hist.index + 1 : hist.index - 1;
        if (nextIndex < 0 || nextIndex >= hist.stack.length) {
          log(
            "info",
            `CPlane: no ${name === "CPlaneNext" ? "next" : "previous"} CPlane (${hist.index + 1}/${hist.stack.length}).`,
          );
          return;
        }
        hist.index = nextIndex;
        const target = hist.stack[nextIndex] as CPlaneState;
        cplaneRef.current = target;
        setCplane(target);
        log(
          "result",
          `CPlane: ${name === "CPlaneNext" ? "next" : "previous"} → ${target.name} (${hist.index + 1}/${hist.stack.length}).`,
        );
        return;
      }
      if (name === "NamedCPlane") {
        const requested = (findOptString(options, ["Name", "CPlane"]) ?? parsed.rawArgs).trim();
        const action = (findOptString(options, ["Action", "Mode"]) ?? "").toLowerCase();
        const map = namedCplanesRef.current;
        if (!requested) {
          const keys = Object.keys(map);
          log(
            "info",
            `NamedCPlane: ${keys.length} saved${keys.length ? ` (${keys.join(", ")})` : ""} — NamedCPlane Name=Office saves/restores, Action=delete removes.`,
          );
          return;
        }
        const key = Object.keys(map).find((k) => k.toLowerCase() === requested.toLowerCase());
        if (action === "delete" || action === "remove") {
          if (!key) {
            log("error", `NamedCPlane: “${requested}” not found.`);
            return;
          }
          const next = { ...map };
          delete next[key];
          namedCplanesRef.current = next;
          setNamedCplanes(next);
          saveNamedCPlanes(next);
          log("result", `NamedCPlane: deleted “${key}”.`);
          return;
        }
        if (key && action !== "save") {
          setCPlaneLive(map[key] as CPlaneState, `named “${key}” restored`);
          return;
        }
        const next = { ...map, [requested]: cplaneRef.current };
        namedCplanesRef.current = next;
        setNamedCplanes(next);
        saveNamedCPlanes(next);
        log("result", `NamedCPlane: saved current CPlane as “${requested}”.`);
        return;
      }
      if (name === "RecordHistory") {
        const next = !aidsRef.current.recordHistory;
        toggleAid("recordHistory");
        log("result", `RecordHistory: ${next ? "ON — parent edits now update children live" : "OFF"}.`);
        return;
      }
      if (name === "PurgeHistory") {
        const count = historyLinksRef.current.size;
        if (count) pushHistory();
        historyLinksRef.current.clear();
        log("result", `PurgeHistory: cleared ${count} history link(s).`);
        return;
      }

      /* ---- Analysis ---- */
      /* Stored values are metres; display in rhinoOptionsRef.current.units. */
      if (name === "What" || name === "Volume" || name === "Area" || name === "BoundingBox") {
        const allMeshes = allMeshesNow();
        const allCurves = sceneCurvesRef.current;
        const zh = rhinoOptionsRef.current.appearance.language === "zh-CN";
        const scope = planPropertyScope(name, {
          meshes: allMeshes,
          curves: allCurves,
          selectedMeshIds: selectedMeshIdsRef.current,
          selectedCurveIds: selectedCurveIdsRef.current,
          blockedMeshIds: [...hiddenMeshIdsRef.current, ...lockedMeshIdsRef.current, ...deletedMeshIdsRef.current],
          blockedCurveIds: [...hiddenCurveIdsRef.current, ...lockedCurveIdsRef.current],
        });
        if (scope.kind === "empty" || scope.kind === "unavailable") {
          log("info", scope.kind === "empty" ? `${name}: no objects in the scene yet.` :
            zh ? `${name}：当前选区没有可检查的对象。` : `${name}: no available objects in the current selection.`);
          return;
        }
        if (scope.kind === "overview") {
          const layerCount = new Set([...allMeshes, ...allCurves].map(object => object.layer || "Default")).size;
          log("info", `What: ${scope.meshCount} mesh(es), ${scope.curveCount} curve(s) on ${layerCount} layer(s) — select objects for per-object detail.`);
          return;
        }
        if (scope.kind === "curvesUnsupported") {
          log("info", zh ? `${name}：暂不支持测量曲线。未测量其他对象。` :
            `${name}: curve measurement is not supported. No other objects were measured.`);
          return;
        }
        const {meshes, curves, excludedCurves} = scope;
        const curveNote = excludedCurves ? (zh ? ` 未计入 ${excludedCurves} 条选中曲线。` :
          ` ${excludedCurves} selected curve(s) not included.`) : "";
        if (name === "What") {
          for (const c of curves) {
            let length = 0;
            for (let i = 1; i < c.points.length; i += 1) {
              const a = c.points[i - 1] as Vec3;
              const b = c.points[i] as Vec3;
              length += Math.hypot(b.x - a.x, b.y - a.y, b.z - a.z);
            }
            if (c.closed && c.points.length > 1) {
              const a = c.points[c.points.length - 1] as Vec3;
              const b = c.points[0] as Vec3;
              length += Math.hypot(b.x - a.x, b.y - a.y, b.z - a.z);
            }
            const label = whatCurveLabel(c, rhinoOptionsRef.current.appearance.language === "zh-CN");
            log("result", `What ${label.name} [${c.layer || activeLayerRef.current}]: ${label.type} · ${c.points.length} points · ${c.closed ? "closed" : "open"} · length ${formatMeasurement(length, 1, rhinoOptionsRef.current.units)}`);
          }
        }
        if (meshes.length === 0) return;
        let totalVolume = 0;
        let skippedVolumes = 0;
        let totalArea = 0;
        const unionMin: Pt = [Infinity, Infinity, Infinity];
        const unionMax: Pt = [-Infinity, -Infinity, -Infinity];
        for (const mesh of meshes) {
          const stats = computeMeshStats(mesh);
          const cage = name === "What" || name === "Volume" ? subdCagesRef.current.get(mesh.id) : undefined;
          const authority=exactRegistry.current?.get(mesh.id);
          if(authority) stats.volume=authority.volume;
          const unavailable = (name==="What" || name==="Volume") && (authority
            ? !(Number.isFinite(authority.volume) && authority.volume>0) : !canMeasureVolume(mesh,stats.volume,cage));
          const reason = cage ? "open or invalid SubD" : "open or unverified mesh";
          if (unavailable) skippedVolumes++;
          else totalVolume += Math.abs(stats.volume);
          totalArea += stats.area;
          for (let i = 0; i < 3; i += 1) {
            unionMin[i] = Math.min(unionMin[i] as number, stats.min[i] as number);
            unionMax[i] = Math.max(unionMax[i] as number, stats.max[i] as number);
          }
          if (name === "What") {
            log(
              "result",
              `What ${mesh.name} [${mesh.layer}]: ${stats.vertices} verts · ${stats.triangles} tris · ` +
                `volume ${cage && !unavailable ? "estimate " : ""}${unavailable ? "N/A (" + reason + ")" : formatMeasurement(Math.abs(stats.volume), 3, rhinoOptionsRef.current.units)} · area ${formatMeasurement(stats.area, 2, rhinoOptionsRef.current.units)} · ` +
                `bbox ${formatCoordinateTriple(stats.min, rhinoOptionsRef.current.units)} → ${formatCoordinateTriple(stats.max, rhinoOptionsRef.current.units)} (center ${formatCoordinateTriple(stats.center, rhinoOptionsRef.current.units)})`,
            );
          } else if (name === "Volume") {
            if (unavailable) log("info", `Volume ${mesh.name}: N/A (${reason}).`);
            else log("result", `Volume ${mesh.name}: ${cage ? "mesh estimate " : ""}${formatMeasurement(Math.abs(stats.volume), 3, rhinoOptionsRef.current.units)} (signed ${formatMeasurement(stats.volume, 3, rhinoOptionsRef.current.units)})`);
          } else if (name === "Area") {
            log("result", `Area ${mesh.name}: ${formatMeasurement(stats.area, 2, rhinoOptionsRef.current.units)}`);
          }
        }
        if (name === "Volume") {
          if (skippedVolumes === meshes.length) log("info", `Volume total: N/A (${skippedVolumes} open or unverified objects).${curveNote}`);
          else if (skippedVolumes) log("info", `Volume total: ${formatMeasurement(totalVolume, 3, rhinoOptionsRef.current.units)} (measured only ${meshes.length-skippedVolumes}/${meshes.length}).${curveNote}`);
          else log("result", `Volume total: ${formatMeasurement(totalVolume, 3, rhinoOptionsRef.current.units)} across ${meshes.length} object(s).${curveNote}`);
        } else if (name === "Area") {
          log("result", `Area total: ${formatMeasurement(totalArea, 2, rhinoOptionsRef.current.units)} across ${meshes.length} object(s).${curveNote}`);
        } else if (name === "BoundingBox") {
          const size: Pt = [
            (unionMax[0] as number) - (unionMin[0] as number),
            (unionMax[1] as number) - (unionMin[1] as number),
            (unionMax[2] as number) - (unionMin[2] as number),
          ];
          log(
            "result",
            `BoundingBox (${meshes.length} object(s)): min ${formatCoordinateTriple(unionMin, rhinoOptionsRef.current.units)} · max ${formatCoordinateTriple(unionMax, rhinoOptionsRef.current.units)} · size ${formatCoordinateTriple(size, rhinoOptionsRef.current.units)}`,
          );
        }
        return;
      }

      if (name === "Distance") {
        const measurement=explicitDistance(parsed.rawArgs);
        if (!measurement) {
          log("error", "Distance: use From=x,y,z To=x,y,z, or run Distance on its own and pick two points.");
          return;
        }
        const {from,to,length}=measurement;
        const units=rhinoOptionsRef.current.units;
        log("result", `Distance: ${formatMeasurement(length, 1, units)} — ${formatCoordinateTriple(from, units)} → ${formatCoordinateTriple(to, units)}`);
        return;
      }

      /* ---- Analysis overlays: ShowEdges / CurvatureGraph / Dir ---- */
      if (name === "ShowEdges" || name === "CurvatureGraph" || name === "Dir") {
        const prev = analysisOverlaysRef.current;
        let next: AnalysisOverlayState;
        if (name === "ShowEdges") {
          const modeRaw = (findOptString(options, ["Mode"]) ?? "toggle").trim().toLowerCase();
          const value =
            modeRaw === "on" || modeRaw === "true" || modeRaw === "yes"
              ? true
              : modeRaw === "off" || modeRaw === "false" || modeRaw === "no"
                ? false
                : !prev.nakedEdges;
          next = { ...prev, nakedEdges: value };
          log("result", `ShowEdges: naked-edge overlay ${value ? "ON" : "OFF"} (magenta = boundary edges).`);
        } else if (name === "CurvatureGraph") {
          next = { ...prev, curvatureGraph: !prev.curvatureGraph };
          log("result", `CurvatureGraph: comb hairlines ${next.curvatureGraph ? "ON" : "OFF"}.`);
        } else {
          const flipRaw = (findOptString(options, ["Flip"]) ?? "").trim().toLowerCase();
          /* Options always carry defaults; only `Flip=...` typed by the user flips. */
          const hasFlip = /(^|\s)\(?flip\s*=/i.test(parsed.rawArgs);
          const flipValue = flipRaw === "true" || flipRaw === "1" || flipRaw === "yes" || flipRaw === "on";
          next = hasFlip
            ? { ...prev, dir: true, dirFlip: flipValue }
            : { ...prev, dir: !prev.dir };
          log(
            "result",
            `Dir: normal arrows ${next.dir ? "ON" : "OFF"}${next.dir ? ` (${next.dirFlip ? "flipped inward" : "outward"})` : ""}.`,
          );
        }
        analysisOverlaysRef.current = next;
        setAnalysisOverlays(next);
        return;
      }

      /* ---- Mesh editing: Weld / Unweld / ReduceMesh / FillMeshHoles / RepairMesh ---- */
      if (
        name === "Weld" ||
        name === "Unweld" ||
        name === "ReduceMesh" ||
        name === "FillMeshHoles" ||
        name === "RepairMesh"
      ) {
        const targets = resolveSelected();
        const pool = targets.length > 0 ? targets : allMeshesNow().slice(-1);
        if (pool.length === 0) {
          log("error", `${name}: select a mesh first.`);
          return;
        }
        const edited = new Map<string, TriMeshData>();
        const summaries: string[] = [];
        for (const source of pool) {
          let edit: MeshEditResult;
          if (name === "Weld") {
            edit = weldMesh(source, num(["Tolerance", "Tol"], 0.0001));
          } else if (name === "Unweld") {
            edit = unweldMesh(source);
          } else if (name === "ReduceMesh") {
            edit = reduceMesh(source, num(["Percentage", "Percent", "Ratio"], 50) / 100);
          } else if (name === "FillMeshHoles") {
            edit = fillMeshHoles(source, Math.round(num(["MaxEdges", "Edges"], 1024)));
          } else {
            edit = repairMesh(source, num(["Tolerance", "Tol"], 0.0001));
          }
          if (edit.mesh.positions.length === 0) {
            summaries.push(`${source.name}: ${edit.summary} (skipped empty result)`);
            continue;
          }
          edited.set(source.id, edit.mesh);
          summaries.push(`${source.name}: ${edit.summary}`);
        }
        if (edited.size === 0) {
          summaries.forEach((line) => log("error", line));
          return;
        }
        const nextScene = sceneMeshesRef.current.map((mesh) => edited.get(mesh.id) ?? mesh);
        const resultIds = new Set((resultRef.current?.meshes ?? []).map((mesh) => mesh.id));
        const additions: TriMeshData[] = [];
        const hiddenOriginals: string[] = [];
        for (const [id, mesh] of edited) {
          if (nextScene.some((candidate) => candidate.id === id)) continue;
          if (!resultIds.has(id)) continue;
          additions.push({ ...mesh, id: uid("mesh") });
          hiddenOriginals.push(id);
        }
        const hidden =
          hiddenOriginals.length > 0
            ? Array.from(new Set([...hiddenMeshIdsRef.current, ...hiddenOriginals]))
            : hiddenMeshIdsRef.current;
        commit({
          sceneMeshes: [...nextScene, ...additions],
          hiddenMeshIds: hidden,
          selectedMeshIds: additions.length > 0 ? additions.map((mesh) => mesh.id) : selectedMeshIdsRef.current,
        });
        summaries.forEach((line) => log("result", line));
        return;
      }

      if (name === "Help") {
        setShortcutsOpen(true);
        log(
          "info",
          `Help: ${RHINO_COMMAND_CATALOG.length} Rhino commands loaded. ` +
            "Type any command (or alias like ZE/M/CO) in the Command: line; interactive commands open ( Key=Value ) options — Enter/Space accepts, Esc cancels.",
        );
        return;
      }

      /* ---- View ---- */
      if (name === "NamedView") {
        /* Toggle via refs + log so this branch needs no late-bound closure. */
        const next = !namedViewsOpenRef.current;
        namedViewsOpenRef.current = next;
        setNamedViewsOpen(next);
        log(
          "result",
          next
            ? `NamedView: panel open — save the current camera angle, then restore/delete bookmarks (${namedViewsRef.current.length} saved).`
            : "NamedView: panel closed.",
        );
        return;
      }
      if (name === "ZoomExtents") {
        setFitSignal((s) => s + 1);
        log("result", "ZoomExtents: fitting all objects in view.");
        return;
      }
      if (name === "ZoomSelected") {
        setFitSelectedSignal((s) => s + 1);
        log("result", "ZoomSelected: fitting the selection in view.");
        return;
      }
      if (name === "4View") {
        setViewportLayout("4view");
        log("result", "4View: Top / Perspective / Front / Right split viewports.");
        return;
      }
      const cameraPresetCmd = CAMERA_BY_COMMAND[name];
      if (cameraPresetCmd) {
        setViewportLayout("single");
        setCameraPreset(cameraPresetCmd);
        log("result", `Viewport: ${name}.`);
        return;
      }

      /* ---- Options / Sun / ViewCapture / Sub-Object PushPull & Inset ---- */
      if (name === "Options") {
        setOptionsSection(undefined);
        setOptionsOpen(true);
        log("result", "Options: Rhino Options dialog opened (Ctrl+,).");
        return;
      }
      /* `Sun`/`SunStudy` are handled earlier (Q-20B intercept before the
         lazy gap-fill packs toggles the floating SunStudyPanel); the deep
         Render & Sun settings remain available via Options. */
      if (name === "ViewCaptureToFile") {
        setCaptureSignal((s) => s + 1);
        log("info", "ViewCaptureToFile: capturing viewport to PNG…");
        return;
      }
      if (name === "PushPull") {
        if (pendingPushPull.current) {
          pendingPushPull.current=null;
          setActivePrompt(prev=>prev?.spec.name==="PushPull" ? null : prev);
        }
        const sub=subObjectRef.current;
        if (!sub) {
          log("info","Ctrl+Shift+Click any face on a solid to select it, then drag the Gumball or enter PushPull <distance>.");
          setRightDockOpen(true);
          setDockTab("properties");
          return;
        }
        const settings=rhinoOptionsRef.current;
        const units=settings.units;
        const input=readPushPullInput(parsed,units,settings.modelingAids.pushPullMode!=="extend");
        const zh=settings.appearance.language==="zh-CN";
        const prompt=zh ? "PushPull：输入非零的有符号距离（如 -500mm 或 2m），Enter 确认，Esc 取消。"
          : "PushPull: enter a nonzero signed distance (e.g. -500mm or 2m). Enter confirms; Esc cancels.";
        if (input.kind==="invalid") {
          log("error",prompt);
          return;
        }
        if (input.kind==="ready") {
          handleSubObjectPushPull(sub,input.distance,input.extrude);
          return;
        }
        if (parsed.inMacro) {
          coldIntent.current.stopped=true;
          log("error",zh ? "PushPull：宏中必须明确输入距离。宏已停止。" : "PushPull requires an explicit distance in a macro. Macro stopped.");
          return;
        }
        const pick=pickedFace.current;
        const stale=zh ? "PushPull：选择或工程已改变，请重新选面。"
          : "PushPull: selection or document changed. Select the face again.";
        if (!pick?.current()) {
          log("error",stale);
          return;
        }
        const owner={};
        pendingPushPull.current=owner;
        const isCurrent=()=>pendingPushPull.current===owner && pickedFace.current===pick &&
          subObjectRef.current===sub && pick.current() && rhinoOptionsRef.current.units===units &&
          !interactiveSessionRef.current && !exactRegistry.current;
        const take=createPushPullTextIntent(units,input.extrude,isCurrent);
        setActivePrompt({spec:{...spec,prompt,options:[]},values:{},isCurrent,staleMessage:stale,
          submitText:(text)=>{
            const reply=take(text);
            if (reply.kind==="prompt" || reply.kind==="invalid") { log("info",prompt);return; }
            pendingPushPull.current=null;
            setActivePrompt(null);
            if (reply.kind==="stale") { log("error",stale);return; }
            lastExecutedRef.current=resolveCommandInput(
              `PushPull Distance=${reply.distance}m Mode=${reply.extrude ? "Extrude" : "Extend"}`);
            setLastCommand("PushPull");
            log("command","PushPull "+text);
            handleSubObjectPushPull(sub,reply.distance,reply.extrude);
          }});
        log("info",prompt);
        return;
      }
      if (name === "Inset") {
        if (!subObjectRef.current) {
          log(
            "info",
            "Ctrl+Shift+Click any face on a solid to select it, then run Inset <ratio> (e.g. Inset 0.2).",
          );
          setRightDockOpen(true);
          setDockTab("properties");
          return;
        }
        const ratio=insetRatio(parsed.rawArgs);
        if (ratio===null) {
          const zh=rhinoOptionsRef.current.appearance.language==="zh-CN";
          log("info",zh ? "Inset：请输入 0.01 至 0.9 的比例，例如 Inset 0.2。未修改模型。"
            : "Inset: enter a ratio from 0.01 to 0.9, e.g. Inset 0.2. No geometry changed.");
          return;
        }
        handleSubObjectInset(ratio);
        return;
      }

      /* ---- Wave L: PointsOn / ClippingPlane / Turntable / SetMaterial / SlicePlane ---- */
      const axisIndex: Record<ClippingPlaneConfig["axis"], number> = { x: 0, y: 1, z: 2 };
      const axisFromNormal = (n: Pt): ClippingPlaneConfig["axis"] => {
        const ax = Math.abs(n[0]);
        const ay = Math.abs(n[1]);
        const az = Math.abs(n[2]);
        return ax >= ay && ax >= az ? "x" : ay >= az ? "y" : "z";
      };
      const sceneAxisMidpoint = (axis: ClippingPlaneConfig["axis"]): number => {
        const idx = axisIndex[axis];
        let min = Infinity;
        let max = -Infinity;
        let found = false;
        for (const m of allMeshesNow()) {
          for (const p of m.positions) {
            const v = p[idx];
            if (!Number.isFinite(v)) continue;
            found = true;
            if (v < min) min = v;
            if (v > max) max = v;
          }
        }
        return found ? (min + max) / 2 : axis === "z" ? 15 : 0;
      };
      if (name === "PointsOn") {
        setPointsOn(true);
        const hiddenCurves = new Set(hiddenCurveIdsRef.current);
        const resultCurves = resultRef.current?.curves ?? [];
        const combined: Array<{ curve: CurveData; source: "result" | "scene"; index: number }> = [
          ...resultCurves.map((curve, index) => ({ curve, source: "result" as const, index })),
          ...sceneCurvesRef.current.map((curve, index) => ({ curve, source: "scene" as const, index })),
        ];
        const visible = combined.filter((e, idx) =>
          !hiddenCurves.has(e.curve.id || `curve_${idx}`),
        );
        let selCurveIds = [...selectedCurveIdsRef.current];
        let selMeshIds = [...selectedMeshIdsRef.current];
        if (selCurveIds.length === 0 && selMeshIds.length === 0) {
          const firstVisible = visible[0];
          const firstSubD = [...subdCagesRef.current.entries()].find(([id]) =>
            allMeshesNow().some((m) => m.id === id),
          );
          if (firstVisible) {
            selCurveIds = [firstVisible.curve.id || "curve_0"];
          } else if (firstSubD) {
            selMeshIds = [firstSubD[0]];
          }
          if (selCurveIds.length > 0) {
            selectedCurveIdsRef.current = selCurveIds;
            setSelectedCurveIds(selCurveIds);
          }
          if (selMeshIds.length > 0) {
            selectedMeshIdsRef.current = selMeshIds;
            setSelectedMeshIds(selMeshIds);
          }
        }
        const curveByOverlayId = new Map<string, CurveData>();
        visible.forEach((e, idx) => curveByOverlayId.set(e.curve.id || `curve_${idx}`, e.curve));
        let cpCount = 0;
        for (const id of selCurveIds) {
          const curve = curveByOverlayId.get(id) ?? combined.find((e) => e.curve.id === id)?.curve;
          if (curve) cpCount += curve.points.length;
        }
        for (const id of selMeshIds) {
          const cage = subdCagesRef.current.get(id);
          if (cage) cpCount += cage.vertices.length;
        }
        log(
          cpCount > 0 ? "result" : "info",
          cpCount > 0
            ? `PointsOn: ${cpCount} control point(s) visible — drag a white grip to deform live (PointsOff hides them).`
            : "PointsOn: no curve or SubD object to show control points for — create or select a curve/SubD first.",
        );
        return;
      }
      if (name === "PointsOff") {
        setPointsOn(false);
        log("result", "PointsOff: control points hidden (PointsOn shows them again).");
        return;
      }
      if (name === "ClippingPlane") {
        const prevClip = clippingPlaneRef.current;
        const axisRaw = (findOptString(options, ["Axis"]) ?? "").trim().toLowerCase();
        const axis: ClippingPlaneConfig["axis"] =
          axisRaw === "x" || axisRaw === "y" || axisRaw === "z"
            ? axisRaw
            : axisFromNormal(vec(["Normal", "Direction"], [0, 0, 1]));
        const idx = axisIndex[axis];
        const positionOpt = num(["Position", "Distance", "Offset"], Number.NaN);
        const pointVec = vec(["Point", "Center", "Origin"], [0, 0, 0]);
        let position = prevClip.position;
        if (Number.isFinite(positionOpt)) {
          position = positionOpt;
        } else if (pointVec[idx] !== 0) {
          position = pointVec[idx];
        } else if (!prevClip.enabled) {
          position = sceneAxisMidpoint(axis);
        }
        const flipRaw = (findOptString(options, ["Flip"]) ?? "").trim().toLowerCase();
        const flip =
          flipRaw === "true" || flipRaw === "1" || flipRaw === "yes"
            ? true
            : flipRaw === "false" || flipRaw === "0" || flipRaw === "no"
              ? false
              : (prevClip.flip ?? false);
        const nextClip: ClippingPlaneConfig = {
          ...prevClip,
          enabled: !prevClip.enabled,
          axis,
          position,
          flip,
        };
        clippingPlaneRef.current = nextClip;
        setClippingPlane(nextClip);
        log(
          "result",
          nextClip.enabled
            ? `ClippingPlane: ON — sectional cut axis=${axis} position=${fmt2(position)}${flip ? " (flipped)" : ""} (re-run to toggle off).`
            : "ClippingPlane: OFF — section cut removed.",
        );
        return;
      }
      if (name === "Turntable") {
        const nextTurntable = !turntableRef.current;
        turntableRef.current = nextTurntable;
        setTurntable(nextTurntable);
        log(
          "result",
          `Turntable: ${nextTurntable ? "ON — viewport orbits continuously for presentation" : "OFF — orbit stopped"}.`,
        );
        return;
      }
      if (name === "SetMaterial") {
        const rawR = num(["r", "Red"], 0.8);
        const rawG = num(["g", "Green"], 0.8);
        const rawB = num(["b", "Blue"], 0.8);
        const use255 = rawR > 1.001 || rawG > 1.001 || rawB > 1.001;
        const channel = (v: number): number => {
          const scaled = use255 ? v : v * 255;
          return Math.round(Math.min(255, Math.max(0, Number.isFinite(scaled) ? scaled : 0)));
        };
        const color: [number, number, number] = [channel(rawR), channel(rawG), channel(rawB)];
        const clamp01 = (v: number): number => Math.min(1, Math.max(0, v));
        const opacity = clamp01(num(["opacity"], 1));
        const roughness = clamp01(num(["roughness"], 0.4));
        const metalness = clamp01(num(["metalness"], 0));
        const patch: {
          color: [number, number, number];
          opacity: number;
          roughness: number;
          metalness: number;
        } = { color, opacity, roughness, metalness };
        const selected = resolveSelected();
        const targets = selected.length > 0 ? selected : allMeshesNow().slice(-1);
        if(refuseRectangleLegacyEdit(name,targets.map(mesh=>mesh.id))) return;
        if (targets.length === 0) {
          log("error", "SetMaterial: no mesh in scene — create geometry first.");
          return;
        }
        // Stage once: committing only the inspector fields after a live PBR
        // update would have put the new colour into the undo snapshot.
        const ids = new Set(targets.map(m=>m.id));
        const applied = ids.size;
        const hex = `#${color.map((v) => v.toString(16).padStart(2, "0")).join("")}`;
        const archPropsMap = {...archPropsMapRef.current};
        for (const m of targets) archPropsMap[m.id] = {
          ...(archPropsMap[m.id] ?? defaultArchProps(m)),
          customColor:hex, customOpacity:opacity, customRoughness:roughness, customMetalness:metalness,
        };
        const paint = (m:TriMeshData) => ids.has(m.id) ? {...m,...patch} : m;
        const scene = sceneMeshesRef.current;
        const cages = new Map(subdCagesRef.current);
        for (const id of ids) {
          const cage = cages.get(id);
          if (cage) cages.set(id,{...cage,color:[...color]});
        }
        commit({
          archPropsMap,
          ...(scene.some(m=>ids.has(m.id)) ? {sceneMeshes:scene.map(paint)} : {}),
          ...(targets.some(m=>cages.has(m.id)) ? {subdCages:[...cages]} : {}),
        });
        const evaluated = resultRef.current;
        if (evaluated?.meshes.some(m=>ids.has(m.id)))
          replaceResult({...evaluated,meshes:evaluated.meshes.map(paint)});
        log(
          "result",
          `SetMaterial: ${applied} mesh(es) → rgb(${color[0]}, ${color[1]}, ${color[2]}) opacity ${fmt2(opacity)} roughness ${fmt2(roughness)} metalness ${fmt2(metalness)} (live in viewport).`,
        );
        return;
      }
      if (name === "SlicePlane") {
        const axis = axisFromNormal(vec(["Normal", "Direction"], [0, 0, 1]));
        const idx = axisIndex[axis];
        const pointVec = vec(["Point", "Center", "Origin"], [0, 0, 0]);
        const position = pointVec[idx] !== 0 ? pointVec[idx] : sceneAxisMidpoint(axis);
        const prevClip = clippingPlaneRef.current;
        const nextClip: ClippingPlaneConfig = { ...prevClip, enabled: true, axis, position };
        clippingPlaneRef.current = nextClip;
        setClippingPlane(nextClip);
        const selectedCount = resolveSelected().length;
        log(
          "info",
          `SlicePlane: browser viewport cannot split solids — opened ClippingPlane section cut (axis=${axis}, position=${fmt2(position)})` +
            `${selectedCount > 0 ? ` for ${selectedCount} selected mesh(es)` : ""}; re-run ClippingPlane to toggle it off.`,
        );
        return;
      }

      /* ---- Wave R8-1B: ShrinkWrap / ClippingSections / AutoCPlane ---- */
      {
        const syncClippingSections = (next: ClippingSectionState[]) => {
          clippingSectionsRef.current = next;
          setClippingSections(next);
        };
        const syncSelectedClippingSection = (id: string | null) => {
          selectedClippingSectionIdRef.current = id;
          setSelectedClippingSectionId(id);
        };
        const sectionBoolOpt = (aliases: string[], fallback: boolean): boolean => {
          const raw = (findOptString(options, aliases) ?? "").trim().toLowerCase();
          if (raw === "true" || raw === "1" || raw === "yes" || raw === "on") return true;
          if (raw === "false" || raw === "0" || raw === "no" || raw === "off") return false;
          return fallback;
        };
        const targetClippingSections = (nameOpt: string): ClippingSectionState[] => {
          const all = clippingSectionsRef.current;
          if (all.length === 0) return [];
          const wanted = nameOpt.trim().toLowerCase();
          if (wanted) {
            const byName = all.filter((s) => s.name.toLowerCase() === wanted);
            if (byName.length > 0) return byName;
          }
          const selId = selectedClippingSectionIdRef.current;
          const selected = selId ? all.filter((s) => s.id === selId) : [];
          return selected.length > 0 ? selected : all;
        };
        const refreshClippingSections = (
          sections: ClippingSectionState[],
          meshesForDraw: TriMeshData[],
        ): ClippingSectionState[] =>
          sections.map((s) => {
            const updated = updateClippingSectionDrawing(s, meshesForDraw);
            return { ...updated, selected: s.selected, visible: s.visible, enabled: s.enabled };
          });
        const withRefreshedSections = (refreshed: ClippingSectionState[]): ClippingSectionState[] => {
          const byId = new Map(refreshed.map((s) => [s.id, s]));
          return clippingSectionsRef.current.map((s) => byId.get(s.id) ?? s);
        };
        /* Replace curves previously extracted from refreshed sections (same ids). */
        const syncExtractedClippingCurves = (refreshed: ClippingSectionState[]): CurveData[] => {
          let nextCurves = sceneCurvesRef.current;
          for (const sec of refreshed) {
            if (sec.extractedCurveIds.length === 0) continue;
            const rebuilt = sec.cutCurves.map((curve, index) => {
              const stored = clone(curve);
              stored.id = sec.extractedCurveIds[index] ?? uid("crv");
              stored.name = `${sec.name} Drawing ${index + 1}`;
              stored.layer = activeLayerRef.current;
              stored.color = curve.color ?? ([255, 90, 90] as [number, number, number]);
              return stored;
            });
            const oldIds = new Set(sec.extractedCurveIds);
            nextCurves = [
              ...nextCurves.filter((c) => !oldIds.has(c.id ?? "")),
              ...rebuilt,
            ];
            sec.extractedCurveIds = rebuilt.map((c) => c.id as string);
          }
          return nextCurves;
        };

        if (name === "ShrinkWrap") {
          const sources = resolveSelected().length > 0 ? resolveSelected() : allMeshesNow();
          if (sources.length === 0) {
            log("error", "ShrinkWrap: no mesh in the scene — create geometry first.");
            return;
          }
          const edgeLenRaw = num(["EdgeLength", "EdgeLen", "Edge"], 0);
          const edgeLen = edgeLenRaw > 0 ? edgeLenRaw : undefined;
          const offset = num(["Offset"], 0);
          const mesh = shrinkWrapMeshes(sources, edgeLen, offset);
          if (mesh.positions.length === 0 || mesh.indices.length === 0) {
            log("error", "ShrinkWrap: could not build a wrap mesh from the source geometry.");
            return;
          }
          mesh.name = "ShrinkWrap";
          finishCreatedMesh(mesh, "ShrinkWrap");
          log(
            "result",
            `ShrinkWrap: wrapped ${sources.length} mesh(es) — ${mesh.positions.length} verts, ` +
              `${mesh.indices.length / 3} triangles, edge ${edgeLen !== undefined ? fmt2(edgeLen) : "auto"}, offset ${fmt2(offset)}.`,
          );
          return;
        }

        if (name === "ClippingSections") {
          const requestedName = (findOptString(options, ["Name"]) ?? "").trim();
          const axisRaw = (findOptString(options, ["Axis"]) ?? "").trim().toLowerCase();
          const positionRaw = num(["Position"], Number.NaN);
          const flip = sectionBoolOpt(["Flip"], false);
          let section: ClippingSectionState;
          if (
            (axisRaw === "x" || axisRaw === "y" || axisRaw === "z") &&
            Number.isFinite(positionRaw)
          ) {
            section = createClippingSectionFromAxis(
              axisRaw,
              positionRaw,
              flip,
              requestedName || undefined,
            );
          } else {
            const originPt = vec(["Origin", "Point", "Center"], [0, 0, 0]);
            const normalPt = vec(["Normal", "Direction"], [0, 0, 1]);
            let origin: Vec3 = { x: originPt[0], y: originPt[1], z: originPt[2] };
            if (
              (axisRaw === "x" || axisRaw === "y" || axisRaw === "z") &&
              originPt[0] === 0 &&
              originPt[1] === 0 &&
              originPt[2] === 0
            ) {
              const mid = sceneAxisMidpoint(axisRaw);
              origin =
                axisRaw === "x"
                  ? { x: mid, y: 0, z: 0 }
                  : axisRaw === "y"
                    ? { x: 0, y: mid, z: 0 }
                    : { x: 0, y: 0, z: mid };
            }
            section = createClippingSection(
              origin,
              { x: normalPt[0], y: normalPt[1], z: normalPt[2] },
              requestedName || undefined,
            );
            section.flip = flip;
          }
          section.enabled = true;
          section.visible = true;
          section.selected = true;
          syncClippingSections([
            ...clippingSectionsRef.current.map((s) => ({ ...s, selected: false })),
            section,
          ]);
          syncSelectedClippingSection(section.id);
          /* Keep the legacy single-plane viewport cut in sync when the
             section normal is axis-dominant (the common case). */
          const legacyAxis = axisFromNormal([section.normal.x, section.normal.y, section.normal.z]);
          const originComponents: Record<ClippingPlaneConfig["axis"], number> = {
            x: section.origin.x,
            y: section.origin.y,
            z: section.origin.z,
          };
          const legacyNext: ClippingPlaneConfig = {
            ...clippingPlaneRef.current,
            enabled: true,
            axis: legacyAxis,
            position: originComponents[legacyAxis],
            flip: section.flip,
          };
          clippingPlaneRef.current = legacyNext;
          setClippingPlane(legacyNext);
          log(
            "result",
            `ClippingSections: created “${section.name}” at (${fmt2(section.origin.x)}, ${fmt2(section.origin.y)}, ${fmt2(section.origin.z)}) ` +
              `normal (${fmt2(section.normal.x)}, ${fmt2(section.normal.y)}, ${fmt2(section.normal.z)})${section.flip ? " (flipped)" : ""} — sectioning ON.`,
          );
          return;
        }

        if (name === "ClippingDrawings" || name === "UpdateClippingDrawings") {
          if (clippingSectionsRef.current.length === 0) {
            log("info", `${name}: no clipping sections — run ClippingSections first.`);
            return;
          }
          const meshesForDraw = allMeshesNow();
          const refreshed = refreshClippingSections(clippingSectionsRef.current, meshesForDraw);
          syncClippingSections(refreshed);
          const nextCurves = syncExtractedClippingCurves(refreshed);
          if (nextCurves !== sceneCurvesRef.current) {
            commit({ sceneCurves: nextCurves }, false);
          }
          const curveCount = refreshed.reduce((n, s) => n + s.cutCurves.length, 0);
          log(
            "result",
            `${name}: ${refreshed.length} section(s) refreshed — ${curveCount} cut curve(s) ` +
              `across ${meshesForDraw.length} mesh(es)${name === "ClippingDrawings" ? " (live drawings shown in viewport)" : ""}.`,
          );
          return;
        }

        if (name === "ExtractClippingSections") {
          if (clippingSectionsRef.current.length === 0) {
            log("info", "ExtractClippingSections: no clipping sections — run ClippingSections first.");
            return;
          }
          const nameOpt = findOptString(options, ["Name"]) ?? "";
          const targets = targetClippingSections(nameOpt);
          const refreshed = refreshClippingSections(targets, allMeshesNow());
          syncClippingSections(withRefreshedSections(refreshed));
          const previousIds = new Set(refreshed.flatMap((s) => s.extractedCurveIds));
          const added: CurveData[] = [];
          for (const sec of refreshed) {
            const newIds: string[] = [];
            for (const curve of sec.cutCurves) {
              const stored = clone(curve);
              stored.id = uid("crv");
              stored.name = `${sec.name} Section`;
              stored.layer = activeLayerRef.current;
              stored.color = curve.color ?? ([255, 90, 90] as [number, number, number]);
              added.push(stored);
              newIds.push(stored.id);
            }
            sec.extractedCurveIds = newIds;
          }
          if (added.length === 0) {
            log("info", "ExtractClippingSections: the section plane does not cut any mesh.");
            return;
          }
          commit({
            sceneCurves: [
              ...sceneCurvesRef.current.filter((c) => !previousIds.has(c.id ?? "")),
              ...added,
            ],
            selectedCurveIds: added.map((c) => c.id as string),
          });
          log(
            "result",
            `ExtractClippingSections: ${added.length} cut curve(s) extracted from ${refreshed.length} section(s).`,
          );
          return;
        }

        if (name === "ExtractClippingSlices") {
          if (clippingSectionsRef.current.length === 0) {
            log("info", "ExtractClippingSlices: no clipping sections — run ClippingSections first.");
            return;
          }
          const nameOpt = findOptString(options, ["Name"]) ?? "";
          const targets = targetClippingSections(nameOpt);
          const meshesForDraw = allMeshesNow();
          const refreshed = refreshClippingSections(targets, meshesForDraw);
          syncClippingSections(withRefreshedSections(refreshed));
          const sliceIds: string[] = [];
          let sliceCount = 0;
          for (const sec of refreshed) {
            const slices = extractClippingSliceMeshes(
              meshesForDraw,
              sec.origin,
              sec.normal,
              `${sec.name} Slice`,
            );
            for (const slice of slices) {
              const created = finishCreatedMesh(slice, `${sec.name} Slice`, slice.color);
              sliceIds.push(created.id);
              sliceCount += 1;
            }
          }
          if (sliceCount === 0) {
            log("info", "ExtractClippingSlices: no closed cut loops to slice (open sections produce no slice meshes).");
            return;
          }
          commit({
            sceneMeshes: sceneMeshesRef.current,
            selectedMeshIds: sliceIds,
          });
          log("result", `ExtractClippingSlices: ${sliceCount} slice mesh(es) created.`);
          return;
        }

        if (name === "ClearClippingSections") {
          const count = clippingSectionsRef.current.length;
          syncClippingSections([]);
          syncSelectedClippingSection(null);
          const legacyNext: ClippingPlaneConfig = { ...clippingPlaneRef.current, enabled: false };
          clippingPlaneRef.current = legacyNext;
          setClippingPlane(legacyNext);
          log(
            "result",
            count > 0
              ? `ClearClippingSections: removed ${count} clipping section(s) (extracted curves/meshes stay in the scene).`
              : "ClearClippingSections: no clipping sections to clear.",
          );
          return;
        }

        if (name === "SaveClippingSectionViews") {
          const all = clippingSectionsRef.current;
          if (all.length === 0) {
            log("info", "SaveClippingSectionViews: no clipping sections — run ClippingSections first.");
            return;
          }
          const bounds = boundsOfPoints(allMeshesNow().flatMap((m) => m.positions));
          const diag = bounds
            ? Math.hypot(bounds.max[0] - bounds.min[0], bounds.max[1] - bounds.min[1], bounds.max[2] - bounds.min[2])
            : 60;
          const dist = Math.max(20, diag * 1.2);
          const bookmarks: NamedViewBookmark[] = all.map((s) => ({
            id: uid("nv"),
            name: `${s.name} View`,
            position: [
              s.origin.x - s.normal.x * dist,
              s.origin.y - s.normal.y * dist,
              s.origin.z - s.normal.z * dist,
            ],
            target: [s.origin.x, s.origin.y, s.origin.z],
            createdAt: Date.now(),
          }));
          const nextViews = [...namedViewsRef.current, ...bookmarks];
          namedViewsRef.current = nextViews;
          setNamedViews(nextViews);
          try {
            window.localStorage.setItem(NAMED_VIEWS_STORAGE_KEY, JSON.stringify(nextViews));
          } catch {
            /* persistence is best-effort */
          }
          const last = bookmarks[bookmarks.length - 1] as NamedViewBookmark;
          namedViewSeqRef.current += 1;
          setRestoreCameraSignal({
            seq: namedViewSeqRef.current,
            position: last.position,
            target: last.target,
          });
          log(
            "result",
            `SaveClippingSectionViews: saved ${bookmarks.length} named view(s) (${bookmarks.map((b) => b.name).join(", ")}) — viewing the last one.`,
          );
          return;
        }

        if (name === "SaveClippingSectionCPlanes") {
          const all = clippingSectionsRef.current;
          if (all.length === 0) {
            log("info", "SaveClippingSectionCPlanes: no clipping sections — run ClippingSections first.");
            return;
          }
          const nextNamed = { ...namedCplanesRef.current };
          for (const sec of all) {
            const cplaneName = `${sec.name} CPlane`;
            nextNamed[cplaneName] = planeToCPlaneState(clippingSectionPlane(sec), cplaneName);
          }
          namedCplanesRef.current = nextNamed;
          setNamedCplanes(nextNamed);
          saveNamedCPlanes(nextNamed);
          const activeSec =
            all.find((s) => s.id === selectedClippingSectionIdRef.current) ?? (all[all.length - 1] as ClippingSectionState);
          setCPlaneLive(
            planeToCPlaneState(clippingSectionPlane(activeSec), `${activeSec.name} CPlane`),
            `clipping section “${activeSec.name}”`,
          );
          log(
            "result",
            `SaveClippingSectionCPlanes: saved ${all.length} named CPlane(s) (${all.map((s) => `${s.name} CPlane`).join(", ")}).`,
          );
          return;
        }

        if (name === "ViewClippingSections") {
          if (clippingSectionsRef.current.length === 0) {
            log("info", "ViewClippingSections: no clipping sections — run ClippingSections first.");
            return;
          }
          const nameOpt = findOptString(options, ["Name"]) ?? "";
          const targets = targetClippingSections(nameOpt);
          const targetIds = new Set(targets.map((s) => s.id));
          const visibleRaw = (findOptString(options, ["Visible", "Show"]) ?? "").trim().toLowerCase();
          const nextVisible =
            visibleRaw === "true" || visibleRaw === "1" || visibleRaw === "yes" || visibleRaw === "on"
              ? true
              : visibleRaw === "false" || visibleRaw === "0" || visibleRaw === "no" || visibleRaw === "off"
                ? false
                : targets.some((s) => !s.visible);
          syncClippingSections(
            clippingSectionsRef.current.map((s) =>
              targetIds.has(s.id) ? { ...s, visible: nextVisible } : s,
            ),
          );
          log(
            "result",
            `ViewClippingSections: ${targets.length} section(s) ${nextVisible ? "shown" : "hidden"} in the viewport.`,
          );
          return;
        }

        if (name === "AutoCPlane") {
          const target = resolveSelected()[0] ?? allMeshesNow().slice(-1)[0];
          if (!target) {
            log("error", "AutoCPlane: no mesh in the scene — create or select a face first.");
            return;
          }
          const faceIndexRaw = num(["FaceIndex", "Triangle", "Tri"], -1);
          let triIndex: number | undefined = faceIndexRaw >= 0 ? Math.trunc(faceIndexRaw) : undefined;
          if (triIndex === undefined) {
            const sub = subObjectRef.current;
            if (sub && sub.meshId === target.id && sub.triangleIndices[0] !== undefined) {
              triIndex = sub.triangleIndices[0];
            }
          }
          const plane = computeAutoCPlane(target, triIndex);
          setCPlaneLive(
            planeToCPlaneState(plane, `AutoCPlane: ${target.name}`),
            `AutoCPlane on ${target.name}${triIndex !== undefined ? ` face ${triIndex}` : ""}`,
          );
          return;
        }

        if (name === "SelClippingPlane") {
          const all = clippingSectionsRef.current;
          if (all.length === 0) {
            log("info", "SelClippingPlane: no clipping sections — run ClippingSections first.");
            return;
          }
          const nameOpt = (findOptString(options, ["Name"]) ?? "").trim().toLowerCase();
          let chosen: ClippingSectionState | undefined;
          if (nameOpt) {
            chosen = all.find((s) => s.name.toLowerCase() === nameOpt);
            if (!chosen) {
              log("error", `SelClippingPlane: no section named “${nameOpt}”.`);
              return;
            }
          } else {
            const currentIndex = all.findIndex((s) => s.id === selectedClippingSectionIdRef.current);
            chosen = all[(currentIndex + 1) % all.length] as ClippingSectionState;
          }
          syncClippingSections(all.map((s) => ({ ...s, selected: s.id === chosen.id })));
          syncSelectedClippingSection(chosen.id);
          log(
            "result",
            `SelClippingPlane: selected “${chosen.name}” at (${fmt2(chosen.origin.x)}, ${fmt2(chosen.origin.y)}, ${fmt2(chosen.origin.z)}) ` +
              `normal (${fmt2(chosen.normal.x)}, ${fmt2(chosen.normal.y)}, ${fmt2(chosen.normal.z)}) (${all.indexOf(chosen) + 1}/${all.length}).`,
          );
          return;
        }
      }

      /* ---- Wave R6-6B1: Rhino 6 scene lights + UV texture mapping ---- */
      {
        const lightKindByCommand: Record<string, SceneLightKind> = {
          PointLight: "PointLight",
          Spotlight: "Spotlight",
          DirectionalLight: "DirectionalLight",
          LinearLight: "LinearLight",
          RectangularLight: "RectangularLight",
        };
        const boolOpt = (aliases: string[], fallback: boolean): boolean => {
          const raw = (findOptString(options, aliases) ?? "").trim().toLowerCase();
          if (raw === "true" || raw === "1" || raw === "yes" || raw === "on") return true;
          if (raw === "false" || raw === "0" || raw === "no" || raw === "off") return false;
          return fallback;
        };
        if (lightKindByCommand[name]) {
          const kind = lightKindByCommand[name] as SceneLightKind;
          lightNameSeqRef.current += 1;
          const requestedName = (findOptString(options, ["Name"]) ?? "").trim();
          const light = createSceneLight(kind, {
            name: requestedName || `${kind} ${lightNameSeqRef.current}`,
            position: vec(["Position", "Point"], [0, 0, 30]),
            target: vec(["Target"], [0, 0, 0]),
            color: (findOptString(options, ["Color"]) ?? "").trim() || undefined,
            intensity: Math.max(0, num(["Intensity"], kind === "PointLight" ? 1.2 : 2)),
            distance: Math.max(0, num(["Distance"], 0)),
            angleDeg: num(["Angle", "AngleDeg"], 45),
            enabled: boolOpt(["Enabled"], true),
            castShadow: boolOpt(["CastShadow", "Shadow"], kind === "Spotlight" || kind === "DirectionalLight"),
          });
          const next = [...sceneLightsRef.current, light];
          sceneLightsRef.current = next;
          setSceneLights(next);
          selectedLightIdRef.current = light.id;
          setSelectedLightId(light.id);
          log(
            "result",
            `${kind}: created “${light.name}” at (${fmt2(light.position[0])}, ${fmt2(light.position[1])}, ${fmt2(light.position[2])}) ` +
              `intensity ${fmt2(light.intensity)}${light.enabled ? "" : " (disabled)"} — gizmo shown in viewport (SelLight / ClearLights).`,
          );
          return;
        }
        if (name === "Lights") {
          const list = sceneLightsRef.current;
          if (list.length === 0) {
            log("info", "Lights: no scene lights yet — PointLight / Spotlight / DirectionalLight / LinearLight / RectangularLight creates one.");
          } else {
            log(
              "result",
              `Lights (${list.length}): ${list
                .map((l) => `${l.name} [${l.kind}, intensity ${fmt2(l.intensity)}${l.enabled ? "" : ", off"}]`)
                .join("; ")}`,
            );
          }
          return;
        }
        if (name === "SelLight") {
          const list = sceneLightsRef.current;
          if (list.length === 0) {
            log("info", "SelLight: no scene lights to select — create one first (e.g. PointLight).");
            return;
          }
          const requested = (findOptString(options, ["Name"]) ?? "").trim().toLowerCase();
          let picked: SceneLight | undefined;
          if (requested) {
            picked = list.find((l) => l.name.toLowerCase() === requested || l.id.toLowerCase() === requested);
            if (!picked) {
              log("info", `SelLight: no light named “${requested}” — lights: ${list.map((l) => l.name).join(", ")}.`);
              return;
            }
          } else {
            const idx = list.findIndex((l) => l.id === selectedLightIdRef.current);
            picked = list[(idx + 1) % list.length] ?? list[0];
          }
          if (!picked) return;
          selectedLightIdRef.current = picked.id;
          setSelectedLightId(picked.id);
          log("result", `SelLight: selected “${picked.name}” (${picked.kind}, intensity ${fmt2(picked.intensity)}${picked.enabled ? "" : ", off"}) — its gizmo is highlighted.`);
          return;
        }
        if (name === "ClearLights") {
          const count = sceneLightsRef.current.length;
          sceneLightsRef.current = [];
          setSceneLights([]);
          selectedLightIdRef.current = null;
          setSelectedLightId(null);
          log("result", count > 0 ? `ClearLights: removed ${count} scene light(s).` : "ClearLights: no scene lights to clear.");
          return;
        }

        const uvModeByCommand: Record<string, UvMappingMode> = {
          ApplyBoxMapping: "box",
          ApplyPlanarMapping: "planar",
          ApplyCylindricalMapping: "cylindrical",
          ApplySphericalMapping: "spherical",
          ApplySurfaceMapping: "surface",
        };
        if (uvModeByCommand[name]) {
          const mode = uvModeByCommand[name] as UvMappingMode;
          const selected = resolveSelected();
          const targets = selected.length > 0 ? selected : allMeshesNow();
          if (targets.length === 0) {
            log("error", `${name}: no mesh in scene — create geometry first.`);
            return;
          }
          const next: Record<string, UvMappingMode> = { ...uvMappingsRef.current };
          for (const m of targets) next[m.id] = mode;
          uvMappingsRef.current = next;
          setUvMappings(next);
          mappingWidgetVisibleRef.current = true;
          setMappingWidgetVisible(true);
          log(
            "result",
            `${name}: ${mode} UV mapping applied to ${targets.length} mesh(es)${selected.length > 0 ? " (selection)" : " (all objects)"} — mapping widget shown (MappingWidgetOff hides it, ClearMapping removes it).`,
          );
          return;
        }
        if (name === "MappingWidget") {
          mappingWidgetVisibleRef.current = true;
          setMappingWidgetVisible(true);
          const count = Object.keys(uvMappingsRef.current).length;
          log(
            count > 0 ? "result" : "info",
            count > 0
              ? `MappingWidget: ON — widget shown on ${count} mapped object(s).`
              : "MappingWidget: ON — no UV mapping assigned yet (run ApplyBoxMapping etc. first).",
          );
          return;
        }
        if (name === "MappingWidgetOff") {
          mappingWidgetVisibleRef.current = false;
          setMappingWidgetVisible(false);
          log("result", "MappingWidgetOff: mapping widget hidden.");
          return;
        }
        if (name === "ClearMapping") {
          const selected = resolveSelected();
          const next: Record<string, UvMappingMode> = { ...uvMappingsRef.current };
          let removed = 0;
          if (selected.length > 0) {
            for (const m of selected) {
              if (next[m.id] !== undefined) {
                delete next[m.id];
                removed += 1;
              }
            }
          } else {
            removed = Object.keys(next).length;
            for (const key of Object.keys(next)) delete next[key];
          }
          uvMappingsRef.current = next;
          setUvMappings(next);
          log(
            removed > 0 ? "result" : "info",
            removed > 0
              ? `ClearMapping: UV mapping removed from ${removed} object(s).`
              : "ClearMapping: no UV mapping assigned to clear.",
          );
          return;
        }
      }

      /* ---- Wave R9-1B: Rhino 9 V9 commands ---- */
      {
        const commitEditedMeshes = (edited: Map<string, TriMeshData>): number => {
          if (edited.size === 0) return 0;
          let nextScene = sceneMeshesRef.current.map((mesh) => edited.get(mesh.id) ?? mesh);
          const resultIds = new Set((resultRef.current?.meshes ?? []).map((mesh) => mesh.id));
          const additions: TriMeshData[] = [];
          const hiddenOriginals: string[] = [];
          for (const [id, mesh] of edited) {
            if (nextScene.some((candidate) => candidate.id === id)) continue;
            if (!resultIds.has(id)) continue;
            additions.push({ ...mesh, id: uid("mesh") });
            hiddenOriginals.push(id);
          }
          nextScene = [...nextScene, ...additions];
          const hidden =
            hiddenOriginals.length > 0
              ? Array.from(new Set([...hiddenMeshIdsRef.current, ...hiddenOriginals]))
              : hiddenMeshIdsRef.current;
          commit({
            sceneMeshes: nextScene,
            hiddenMeshIds: hidden,
            selectedMeshIds: additions.length > 0 ? additions.map((mesh) => mesh.id) : selectedMeshIdsRef.current,
          });
          return edited.size;
        };
        const curveCentroid = (points: Vec3[]): Pt => {
          if (points.length === 0) return [0, 0, 0];
          const sum = points.reduce(
            (acc, p) => [acc[0] + p.x, acc[1] + p.y, acc[2] + p.z] as Pt,
            [0, 0, 0] as Pt,
          );
          return [sum[0] / points.length, sum[1] / points.length, sum[2] / points.length];
        };

        if (name === "TomoAI") {
          const promptText = tomoAiCommandPrompt(parsed.rawArgs,
            findOptString(options, ["Prompt", "Text", "Description"]) ?? "");
          if (promptText === null) {
            log("error", rhinoOptionsRef.current.appearance.language === "zh-CN"
              ? "TomoAI：请用一对引号括住完整提示词，或在面板里输入。"
              : "TomoAI: enclose the whole prompt in matching quotes, or enter it in the panel.");
            return;
          }
          tomoAISignalSeqRef.current += 1;
          setTomoAISignal({ seq: tomoAISignalSeqRef.current, prompt: promptText, session: documentStore.session });
          setTomoAIOpen(true);
          const drawingNotice = drawingInputNotice(promptText, rhinoOptionsRef.current.appearance.language === "zh-CN");
          log(
            drawingNotice ? "info" : "result",
            drawingNotice && usesLocalDrawingCandidate(promptText) ? (rhinoOptionsRef.current.appearance.language==="zh-CN"
              ? "TomoAI：已打开本地图纸候选面板，未提交任何操作。"
              : "TomoAI: local drawing candidate panel opened. No edit submitted.") : drawingNotice ?? (promptText
              ? `TomoAI: panel opened. Review the local plan before applying it.`
              : "TomoAI: assistant panel opened — describe CAD in words, then Run."),
          );
          return;
        }

        if (name === "GlobalEdgeContinuity") {
          const creaseDeg = num(["Angle", "CreaseAngle", "SharpAngle"], 30);
          const selected = resolveSelected();
          const meshes = selected.length > 0 ? selected : allMeshesNow();
          if (meshes.length === 0) {
            log("info", "GlobalEdgeContinuity: no objects in the scene yet.");
            return;
          }
          let totalEdges = 0;
          let naked = 0;
          let nonManifold = 0;
          let sharp = 0;
          let smooth = 0;
          for (const mesh of meshes) {
            const tris = mesh.indices.length > 0 ? mesh.indices : mesh.positions.map((_, i) => i);
            const faceCount = Math.floor(tris.length / 3);
            const normals: Pt[] = [];
            for (let f = 0; f < faceCount; f += 1) {
              const ia = tris[f * 3] as number;
              const ib = tris[f * 3 + 1] as number;
              const ic = tris[f * 3 + 2] as number;
              const a = mesh.positions[ia];
              const b = mesh.positions[ib];
              const c = mesh.positions[ic];
              if (!a || !b || !c) {
                normals.push([0, 0, 1]);
                continue;
              }
              const ux = b[0] - a[0];
              const uy = b[1] - a[1];
              const uz = b[2] - a[2];
              const vx = c[0] - a[0];
              const vy = c[1] - a[1];
              const vz = c[2] - a[2];
              const nx = uy * vz - uz * vy;
              const ny = uz * vx - ux * vz;
              const nz = ux * vy - uy * vx;
              const len = Math.hypot(nx, ny, nz) || 1;
              normals.push([nx / len, ny / len, nz / len]);
            }
            const edgeFaces = new Map<string, number[]>();
            const addEdge = (i: number, j: number, f: number) => {
              const key = i < j ? `${i}_${j}` : `${j}_${i}`;
              const list = edgeFaces.get(key);
              if (list) list.push(f);
              else edgeFaces.set(key, [f]);
            };
            for (let f = 0; f < faceCount; f += 1) {
              const ia = tris[f * 3] as number;
              const ib = tris[f * 3 + 1] as number;
              const ic = tris[f * 3 + 2] as number;
              addEdge(ia, ib, f);
              addEdge(ib, ic, f);
              addEdge(ic, ia, f);
            }
            for (const faces of edgeFaces.values()) {
              totalEdges += 1;
              if (faces.length === 1) {
                naked += 1;
              } else if (faces.length > 2) {
                nonManifold += 1;
              } else {
                const n1 = normals[faces[0] as number] as Pt;
                const n2 = normals[faces[1] as number] as Pt;
                const dot = Math.max(-1, Math.min(1, n1[0] * n2[0] + n1[1] * n2[1] + n1[2] * n2[2]));
                const angleDeg = (Math.acos(dot) * 180) / Math.PI;
                if (angleDeg <= creaseDeg) smooth += 1;
                else sharp += 1;
              }
            }
          }
          log(
            "result",
            `GlobalEdgeContinuity: ${meshes.length} object(s) · ${totalEdges} edges · ` +
              `${smooth} smooth (≤${fmt2(creaseDeg)}°) · ${sharp} sharp creases · ${naked} naked · ${nonManifold} non-manifold.`,
          );
          return;
        }

        if (name === "Elmo") {
          const vertex = Math.round(num(["Vertex", "VertexIndex", "Index"], 0));
          const delta = vec(["Delta", "Vector", "Direction"], [0, 0, 1]);
          applyToSubD(
            name,
            (c) => slideSubDR7(c, vertex, delta),
            (c) => `Elmo: slid edge-loop vertex ${vertex} of ${c.name} by ${fmtVec(delta)} along the surface.`,
          );
          return;
        }

        if (name === "InflateCrv") {
          const src = resolveSelectedCurve();
          if (!src || src.points.length === 0) {
            log("info", "InflateCrv: select a curve first.");
            return;
          }
          const dist = num(["Distance", "Amount", "Inflate"], 1);
          const centre = vec(["Center", "Centre", "Point"], curveCentroid(src.points));
          const inflated = clone(src);
          inflated.id = uid("crv");
          inflated.name = uniqueCurveName("InflatedCrv");
          inflated.layer = activeLayerRef.current;
          inflated.points = src.points.map((p) => {
            const dx = p.x - centre[0];
            const dy = p.y - centre[1];
            const dz = p.z - centre[2];
            const len = Math.hypot(dx, dy, dz);
            if (len < 1e-6) return { x: p.x + dist, y: p.y, z: p.z };
            return { x: p.x + (dx / len) * dist, y: p.y + (dy / len) * dist, z: p.z + (dz / len) * dist };
          });
          commit({
            sceneCurves: [...sceneCurvesRef.current, inflated],
            selectedCurveIds: [inflated.id as string],
          });
          lastCurveRef.current = inflated;
          log("result", `InflateCrv: inflated ${src.name ?? "curve"} outward by ${fmt2(dist)} -> ${inflated.name}.`);
          return;
        }

        if (name === "StretchCrv") {
          const src = resolveSelectedCurve();
          if (!src || src.points.length === 0) {
            log("info", "StretchCrv: select a curve first.");
            return;
          }
          const factor = num(["Factor", "Scale"], 1.5);
          const axisRaw = vec(["Axis", "Direction"], [1, 0, 0]);
          const axisLen = Math.hypot(axisRaw[0], axisRaw[1], axisRaw[2]) || 1;
          const axis: Pt = [axisRaw[0] / axisLen, axisRaw[1] / axisLen, axisRaw[2] / axisLen];
          const centre = vec(["Center", "Centre", "Point", "Origin"], curveCentroid(src.points));
          const stretched = clone(src);
          stretched.points = src.points.map((p) => {
            const t =
              (p.x - centre[0]) * axis[0] + (p.y - centre[1]) * axis[1] + (p.z - centre[2]) * axis[2];
            const k = t * (factor - 1);
            return { x: p.x + axis[0] * k, y: p.y + axis[1] * k, z: p.z + axis[2] * k };
          });
          const inScene = src.id !== undefined && sceneCurvesRef.current.some((c) => c.id === src.id);
          if (inScene) {
            commit({
              sceneCurves: sceneCurvesRef.current.map((c) => (c.id === src.id ? stretched : c)),
              selectedCurveIds: [src.id as string],
            });
            lastCurveRef.current = stretched;
            log("result", `StretchCrv: stretched ${src.name ?? "curve"} by ×${fmt2(factor)} along ${fmtVec(axis)} about ${fmtVec(centre)}.`);
          } else {
            stretched.id = uid("crv");
            stretched.name = uniqueCurveName("StretchedCrv");
            stretched.layer = activeLayerRef.current;
            commit({
              sceneCurves: [...sceneCurvesRef.current, stretched],
              selectedCurveIds: [stretched.id],
            });
            lastCurveRef.current = stretched;
            log("result", `StretchCrv: stretched copy by ×${fmt2(factor)} along ${fmtVec(axis)} -> ${stretched.name}.`);
          }
          return;
        }

        if (name === "BatchRenderNamedViews") {
          const views = [...namedViewsRef.current];
          if (views.length === 0) {
            log("info", "BatchRenderNamedViews: no named views yet — save one with NamedView first.");
            return;
          }
          views.forEach((view, i) => {
            window.setTimeout(() => {
              namedViewSeqRef.current += 1;
              setRestoreCameraSignal({
                seq: namedViewSeqRef.current,
                position: view.position,
                target: view.target,
              });
              setCaptureSignal((s) => s + 1);
            }, i * 600);
          });
          log("result", `BatchRenderNamedViews: capturing ${views.length} named view(s) to PNG in sequence (${views.map((v) => v.name).join(", ")}).`);
          return;
        }

        if (name === "FillSubD") {
          const selected = resolveSelected();
          const subdMeshes = resolveSubDEntries()
            .map((e) => allMeshesNow().find((m) => m.id === e.id))
            .filter((m): m is TriMeshData => Boolean(m));
          const pool = selected.length > 0 ? selected : subdMeshes;
          if (pool.length === 0) {
            log("info", "FillSubD: select a SubD object first (or run SubDBox/SubDSphere).");
            return;
          }
          const edited = new Map<string, TriMeshData>();
          const summaries: string[] = [];
          for (const source of pool) {
            const edit = fillMeshHoles(source, Math.round(num(["MaxEdges", "Edges"], 1024)));
            if (edit.mesh.positions.length === 0) {
              summaries.push(`${source.name}: ${edit.summary} (skipped empty result)`);
              continue;
            }
            edited.set(source.id, edit.mesh);
            summaries.push(`${source.name}: ${edit.summary}`);
          }
          if (commitEditedMeshes(edited) === 0) {
            summaries.forEach((line) => log("error", line));
          } else {
            summaries.forEach((line) => log("result", `FillSubD ${line}`));
          }
          return;
        }

        if (name === "SoftTransformSrf") {
          const centre = vec(["Center", "Centre", "Point"], [0, 0, 5]);
          const delta = vec(["Delta", "Vector", "Direction"], [0, 0, 5]);
          const radius = num(["Radius", "Falloff"], 10);
          if (resolveSubDEntries().length > 0) {
            applyToSubD(
              name,
              (c) => softTransformR7(c, { center: centre, delta, radius }),
              (c) =>
                `SoftTransformSrf: soft-moved surface ${c.name} around ${fmtVec(centre)} by ${fmtVec(delta)} (radius ${fmt2(radius)}).`,
            );
            return;
          }
          const selected = resolveSelected();
          const pool = selected.length > 0 ? selected : allMeshesNow().slice(-1);
          if (pool.length === 0) {
            log("info", "SoftTransformSrf: select a surface first (or run SubDBox/SubDSphere).");
            return;
          }
          const edited = new Map<string, TriMeshData>();
          for (const source of pool) {
            const mesh = clone(source);
            mesh.positions = mesh.positions.map((p) => {
              const d = Math.hypot(p[0] - centre[0], p[1] - centre[1], p[2] - centre[2]);
              if (d >= radius || radius <= 0) return [p[0], p[1], p[2]] as [number, number, number];
              const t = 1 - d / radius;
              const w = t * t * (3 - 2 * t);
              return [p[0] + delta[0] * w, p[1] + delta[1] * w, p[2] + delta[2] * w] as [number, number, number];
            });
            /* Recompute smooth vertex normals for the displaced surface. */
            const tris = mesh.indices.length > 0 ? mesh.indices : mesh.positions.map((_, i) => i);
            const acc = mesh.positions.map(() => [0, 0, 0] as [number, number, number]);
            for (let f = 0; f + 2 < tris.length; f += 3) {
              const ia = tris[f] as number;
              const ib = tris[f + 1] as number;
              const ic = tris[f + 2] as number;
              const a = mesh.positions[ia];
              const b = mesh.positions[ib];
              const c = mesh.positions[ic];
              if (!a || !b || !c) continue;
              const ux = b[0] - a[0];
              const uy = b[1] - a[1];
              const uz = b[2] - a[2];
              const vx = c[0] - a[0];
              const vy = c[1] - a[1];
              const vz = c[2] - a[2];
              const nx = uy * vz - uz * vy;
              const ny = uz * vx - ux * vz;
              const nz = ux * vy - uy * vx;
              for (const idx of [ia, ib, ic]) {
                const slot = acc[idx] as [number, number, number];
                slot[0] += nx;
                slot[1] += ny;
                slot[2] += nz;
              }
            }
            mesh.normals = acc.map((n, i) => {
              const len = Math.hypot(n[0], n[1], n[2]);
              if (len < 1e-9) {
                const old = source.normals?.[i];
                return old ? [old[0], old[1], old[2]] as [number, number, number] : [0, 0, 1] as [number, number, number];
              }
              return [n[0] / len, n[1] / len, n[2] / len] as [number, number, number];
            });
            edited.set(source.id, mesh);
          }
          const changed = commitEditedMeshes(edited);
          if (changed === 0) {
            log("info", "SoftTransformSrf: no surface could be updated.");
          } else {
            log(
              "result",
              `SoftTransformSrf: soft-moved ${changed} surface(s) around ${fmtVec(centre)} by ${fmtVec(delta)} (radius ${fmt2(radius)}).`,
            );
          }
          return;
        }
      }

      /* ---- Display modes ---- */
      const displayCmd = DISPLAY_BY_COMMAND[name];
      if (displayCmd) {
        setDisplayMode(displayCmd);
        log("result", `Display mode: ${name}.`);
        return;
      }

      /* SelectionFilter family: handled at the top of executeParsed
         (Q-18B, before the lazy gap-fill packs) — see above. */

      /* ---- Modeling aids ---- */
      if (name === "Grid" || name === "Ortho" || name === "Osnap" || name === "Gumball") {
        const key: AidKey =
          name === "Grid" ? "showGrid" : name === "Ortho" ? "ortho" : name === "Osnap" ? "osnap" : "gumball";
        const next = !aids[key];
        toggleAid(key);
        if (key === "showGrid") {
          setRhinoOptions((prev) =>
            prev.grid.showGrid === next ? prev : { ...prev, grid: { ...prev.grid, showGrid: next } },
          );
        }
        log("result", `${name}: ${next ? "ON" : "OFF"}.`);
        return;
      }

      /* ---- Drafting: dimensions, text, hatch, Make2D, contour/section/silhouette, layout ---- */
      {
        const vecFrom = (p: Pt): Vec3 => ({ x: p[0], y: p[1], z: p[2] });
        const addAnnotation = (annotation: DraftingAnnotation): number => {
          const next = [...annotationsRef.current, annotation];
          commit({annotations:next});
          return next.length;
        };
        const addGeneratedCurves = (label: string, generated: CurveData[]): void => {
          if (generated.length === 0) {
            log("info", `${label}: no curves generated.`);
            return;
          }
          const added = generated.map((curve, index) => {
            const stored = clone(curve);
            stored.id = uid("crv");
            stored.name = `${curve.name ?? label} ${index + 1}`;
            stored.layer = activeLayerRef.current;
            return stored;
          });
          commit({ sceneCurves: [...sceneCurvesRef.current, ...added] });
          log("result", `${label}: ${added.length} curve(s) added to the scene.`);
        };
        const selectedBounds = (): { min: Pt; max: Pt } | null => {
          const selected = resolveSelected();
          const source = selected.length > 0 ? selected : allMeshesNow();
          return boundsOfPoints(source.flatMap((mesh) => mesh.positions));
        };
        const selectAnnotationKinds = (label: string, kinds: DraftingAnnotation["kind"][]): void => {
          const kindSet = new Set<DraftingAnnotation["kind"]>(kinds);
          let count = 0;
          const next = annotationsRef.current.map((annotation) => {
            const hit = kindSet.has(annotation.kind);
            if (hit) count += 1;
            return { ...annotation, selected: hit };
          });
          annotationsRef.current = next;
          setAnnotations(next);
          selectedAnnotationIdRef.current = null;
          setSelectedAnnotationId(null);
          rememberAnnotationPick(next, next.filter(a => a.selected).map(a => a.id));
          log("result", `${label}: ${count} annotation(s) selected.`);
        };

        if (name === "Dim" || name === "DimAligned" || name === "DimRotated") {
          const p1 = vec(["From", "Point1", "Base"], cursorPos);
          const p2 = vec(["To", "Point2"], [p1[0] + 10, p1[1], p1[2]]);
          const gap = num(["Gap", "Offset"], 2);
          const text = findOptString(options, ["Text", "Label"]);
          const base = {
            id: uid("ann"),
            p1: vecFrom(p1),
            p2: vecFrom(p2),
            gap,
            ...(text ? { text } : {}),
          };
          const count =
            name === "Dim"
              ? addAnnotation({ kind: "dim_linear", ...base })
              : name === "DimAligned"
                ? addAnnotation({ kind: "dim_aligned", ...base })
                : addAnnotation({ kind: "dim_rotated", ...base, angle: num(["Angle"], 0) });
          log("result", `${name}: dimension added (${count} annotation(s)).`);
          return;
        }
        if (name === "DimAngle") {
          const vertex = vec(["Vertex", "Center", "Base"], cursorPos);
          const point1 = vec(["Point1", "From"], [vertex[0] + 10, vertex[1], vertex[2]]);
          const point2 = vec(["Point2", "To"], [vertex[0], vertex[1] + 10, vertex[2]]);
          addAnnotation({
            kind: "dim_angle",
            id: uid("ann"),
            vertex: vecFrom(vertex),
            p1: vecFrom(point1),
            p2: vecFrom(point2),
          });
          log("result", "DimAngle: angular dimension added.");
          return;
        }
        if (name === "DimRadius") {
          const center = centerVec(cursorPos);
          const edge = vec(["Point", "Edge", "RadiusPoint"], [center[0] + 5, center[1], center[2]]);
          addAnnotation({
            kind: "dim_radius",
            id: uid("ann"),
            center: vecFrom(center),
            point: vecFrom(edge),
          });
          log("result", "DimRadius: radius dimension added.");
          return;
        }
        if (name === "DimDiameter") {
          const center = centerVec(cursorPos);
          const point1 = vec(["Point1"], [center[0] - 5, center[1], center[2]]);
          const point2 = vec(["Point2"], [center[0] + 5, center[1], center[2]]);
          addAnnotation({
            kind: "dim_diameter",
            id: uid("ann"),
            center: vecFrom(center),
            points: [vecFrom(point1), vecFrom(point2)],
          });
          log("result", "DimDiameter: diameter dimension added.");
          return;
        }
        if (name === "DimOrdinate") {
          const axisRaw = (findOptString(options, ["Axis"]) ?? "x").toLowerCase();
          const axis: "x" | "y" | "z" = axisRaw === "y" ? "y" : axisRaw === "z" ? "z" : "x";
          addAnnotation({
            kind: "dim_ordinate",
            id: uid("ann"),
            axis,
            coordinate: num(["Coordinate", "Coord"], cursorPos[0]),
          });
          log("result", `DimOrdinate: ordinate dimension on ${axis} added.`);
          return;
        }
        if (name === "DimArea" || name === "DimVolume") {
          const bounds = selectedBounds();
          if (!bounds) {
            log("info", `${name}: no geometry in the scene.`);
            return;
          }
          const { min, max } = bounds;
          const rectangle: Vec3[] = [
            { x: min[0], y: min[1], z: min[2] },
            { x: max[0], y: min[1], z: min[2] },
            { x: max[0], y: max[1], z: min[2] },
            { x: min[0], y: max[1], z: min[2] },
          ];
          if (name === "DimArea") {
            addAnnotation({ kind: "dim_area", id: uid("ann"), boundary: rectangle });
          } else {
            addAnnotation({
              kind: "dim_volume",
              id: uid("ann"),
              boundary: [
                ...rectangle,
                { x: min[0], y: min[1], z: max[2] },
                { x: max[0], y: min[1], z: max[2] },
                { x: max[0], y: max[1], z: max[2] },
                { x: min[0], y: max[1], z: max[2] },
              ],
            });
          }
          log("result", `${name}: annotation added.`);
          return;
        }
        if (name === "DimCurveLength") {
          const curve = resolveSelectedCurve();
          if (!curve) {
            log("info", "DimCurveLength: select a curve first.");
            return;
          }
          addAnnotation({ kind: "dim_curve_length", id: uid("ann"), curve: clone(curve) });
          log("result", "DimCurveLength: curve length dimension added.");
          return;
        }
        if (name === "Leader") {
          const point = vec(["Point", "From"], cursorPos);
          const text = findOptString(options, ["Text", "Note"]) ?? "Note";
          addAnnotation({
            kind: "leader",
            id: uid("ann"),
            points: [
              vecFrom(point),
              vecFrom([point[0] + 5, point[1] + 3, point[2]]),
              vecFrom([point[0] + 15, point[1] + 3, point[2]]),
            ],
            text,
          });
          log("result", `Leader: “${text}” added.`);
          return;
        }
        if (name === "Text") {
          const point = vec(["Point", "Insertion"], cursorPos);
          const value = findOptString(options, ["Text", "Value"]) ?? "Text";
          addAnnotation({
            kind: "text",
            id: uid("ann"),
            value,
            insertion: vecFrom(point),
            height: num(["Height"], 1),
          });
          log("result", `Text: “${value}” added.`);
          return;
        }
        if (name === "Dot") {
          const point = vec(["Point"], cursorPos);
          addAnnotation({
            kind: "dot",
            id: uid("ann"),
            position: vecFrom(point),
            radius: num(["Radius"], 0.25),
          });
          log("result", "Dot: marker added.");
          return;
        }
        if (name === "Hatch") {
          const boundaryCurve = resolveSelectedCurves()[0];
          let boundary: Vec3[] = [];
          if (boundaryCurve) {
            boundary = boundaryCurve.points.map((p) => ({ x: p.x, y: p.y, z: p.z }));
          } else {
            const bounds = selectedBounds();
            if (bounds) {
              const { min, max } = bounds;
              boundary = [
                { x: min[0], y: min[1], z: min[2] },
                { x: max[0], y: min[1], z: min[2] },
                { x: max[0], y: max[1], z: min[2] },
                { x: min[0], y: max[1], z: min[2] },
              ];
            }
          }
          if (boundary.length < 3) {
            log("info", "Hatch: select a closed curve or a mesh first.");
            return;
          }
          const count = addAnnotation({
            kind: "hatch",
            id: uid("ann"),
            boundary,
            spacing: num(["Spacing"], hatchSpacingRef.current),
            angleDeg: num(["Angle"], 45),
            cross: (findOptString(options, ["Cross"]) ?? "false").toLowerCase() === "true",
          });
          log("result", `Hatch: pattern added (${count} annotation(s)).`);
          return;
        }
        if (name === "HatchScale") {
          const factor = Math.max(0.01, num(["Scale", "Factor"], 2));
          hatchSpacingRef.current = Math.max(0.01, hatchSpacingRef.current * factor);
          let hatches = 0;
          const next = annotationsRef.current.map((annotation) => {
            if (annotation.kind !== "hatch") return annotation;
            hatches += 1;
            return { ...annotation, spacing: Math.max(0.01, (annotation.spacing ?? 1) * factor) };
          });
          annotationsRef.current = next;
          setAnnotations(next);
          log("result", `HatchScale: ${hatches} hatch pattern(s) scaled ×${fmt2(factor)}.`);
          return;
        }
        if (name === "Centermark") {
          const center = centerVec(cursorPos);
          addAnnotation({
            kind: "centermark",
            id: uid("ann"),
            center: vecFrom(center),
            radius: num(["Radius"], 2),
            lineLength: num(["LineLength", "Length"], 3),
          });
          log("result", "Centermark: center mark added.");
          return;
        }
        if (name === "RevCloud") {
          const from = vec(["From", "Point1", "Base"], cursorPos);
          const to = vec(["To", "Point2"], [from[0] + 20, from[1] + 10, from[2]]);
          addAnnotation({
            kind: "revcloud",
            id: uid("ann"),
            points: [
              { x: from[0], y: from[1], z: from[2] },
              { x: to[0], y: from[1], z: from[2] },
              { x: to[0], y: to[1], z: from[2] },
              { x: from[0], y: to[1], z: from[2] },
            ],
            convex: (findOptString(options, ["Convex"]) ?? "true").toLowerCase() !== "false",
            width: Math.abs(to[0] - from[0]),
            height: Math.abs(to[1] - from[1]),
          });
          log("result", "RevCloud: revision cloud added.");
          return;
        }
        if (name === "Make2D") {
          const rawView = (findOptString(options, ["View", "Direction"]) ?? "top").toLowerCase();
          const view: Make2DView =
            rawView === "front" || rawView === "right" || rawView === "perspective" || rawView === "4view"
              ? rawView
              : "top";
          const includeHidden =
            (findOptString(options, ["IncludeHidden", "Hidden"]) ?? "false").toLowerCase() === "true";
          const source = draftingVisibleGeometry(allMeshesNow(), sceneCurvesRef.current, layersRef.current,
            hiddenMeshIdsRef.current, hiddenCurveIdsRef.current);
          const output = computeMake2D(source.meshes, source.curves, view, includeHidden);
          addGeneratedCurves(`Make2D (${view})`, output.curves);
          log(
            "result",
            `Make2D: ${output.visibleCount} visible / ${output.hiddenCount} hidden segment(s).`,
          );
          return;
        }
        if (name === "Contour") {
          addGeneratedCurves(
            "Contour",
            computeContourCurves(allMeshesNow(), num(["Spacing", "Interval"], 1), vecFrom(vec(["Normal", "Direction"], [0, 0, 1]))),
          );
          return;
        }
        if (name === "Section") {
          addGeneratedCurves(
            "Section",
            computeSectionCurves(
              allMeshesNow(),
              vecFrom(vec(["Origin", "Point", "Base"], [0, 0, 0])),
              vecFrom(vec(["Normal", "Direction"], [0, 0, 1])),
            ),
          );
          return;
        }
        if (name === "Silhouette") {
          addGeneratedCurves(
            "Silhouette",
            computeSilhouetteCurves(allMeshesNow(), vecFrom(vec(["Direction", "Light"], [0, 0, -1]))),
          );
          return;
        }
        if (name === "Layout" || name === "LayoutProperties" || name === "PrintPreview") {
          // Bare Layout reopens the saved sheet; the catalog's A3 is not a user edit.
          const paper = parsed.rawArgs.trim() && findOptString(options, ["PaperSize"])?.toUpperCase();
          if (paper === "A4" || paper === "A3" || paper === "A1") {
            commandLayout.write((prev) => ({ ...prev, paperSize: paper }));
          }
          commandLayout.show(true);
          log("result", `${name}: paper-space Layout sheet open.`);
          return;
        }
        if (name === "Detail") {
          const rawView = (findOptString(options, ["View"]) ?? "top").toLowerCase();
          const view = rawView === "front" || rawView === "right" || rawView === "perspective" ? rawView : "top";
          const scale = Math.max(1, num(["Scale"], 100));
          commandLayout.write((prev) => ({
            ...prev,
            details: [
              ...prev.details,
              { id: uid("detail"), name: `Detail ${prev.details.length + 1}`, view, scale },
            ],
          }));
          commandLayout.show(true);
          log("result", `Detail: added ${view} viewport at 1:${scale}.`);
          return;
        }
        if (name === "SelDim") {
          selectAnnotationKinds("SelDim", [
            "dim_linear",
            "dim_aligned",
            "dim_rotated",
            "dim_angle",
            "dim_radius",
            "dim_diameter",
            "dim_ordinate",
            "dim_area",
            "dim_volume",
            "dim_curve_length",
          ]);
          return;
        }
        if (name === "SelDot") {
          selectAnnotationKinds("SelDot", ["dot"]);
          return;
        }
        if (name === "SelText") {
          selectAnnotationKinds("SelText", ["text"]);
          return;
        }
        if (name === "SelHatch") {
          selectAnnotationKinds("SelHatch", ["hatch"]);
          return;
        }
        if (name === "SelLeader") {
          selectAnnotationKinds("SelLeader", ["leader"]);
          return;
        }
        if (name === "ClearAnnotations") {
          annotationsRef.current = [];
          setAnnotations([]);
          log("result", "ClearAnnotations: all drafting annotations removed.");
          return;
        }
      }

      /* ---- Blueprint ---- */
      if (name === "Build") {
        const build = await compileGraph();
        if (build.state === "superseded") return;
        if (build.state === "ready") {
          const res = build.result;
          const errors = res.diagnostics.filter((d) => d.severity.toLowerCase().includes("error")).length;
          log(
            errors > 0 ? "error" : "result",
            `Build “${graphRef.current.name}”: ${res.meshes.length} meshes · ${res.curves.length} curves · ` +
              `${res.total_duration_ms.toFixed(1)} ms${errors ? ` · ${errors} error(s) — see Diagnostics` : " · no errors"}.`,
          );
        } else {
          log("error", "Build failed — see the Diagnostics strip.");
        }
        return;
      }
      if (name === "Grasshopper") {
        setLayoutMode((prev) => (prev === "viewport" ? "split" : prev));
        log("result", "Grasshopper: UE Blueprint canvas shown (use the Blueprint panel toggle to change layout).");
        return;
      }

      const suggestion = suggestCommands(name, 1)[0];
      log(
        "error",
        `Error: command “${name}” is not implemented yet.` +
          (suggestion ? ` Did you mean ${suggestion.name}?` : ""),
      );
    },
    [canonicalBoxExperiment,prepareExactBox,prepareExactExtrusion,exactEditSubmitting,exactPreviewCancel,selectComponents,applyLayerIsolation, beginEdgeFilter, cancelEdgeFilter, advanceEdgeFilter, interactiveSession, finishChain, liveChainCage, subDPostSelectKind, beginKnife, beginMatch, beginRevolve, cancelInteractiveSession, subDSelectionMode, syncNativeSubDSelection, stopSubDPostSelect,
      applyInteractiveOutcome, arraySources, prepareMove,
      aids,
      bakeTransformed,
      commit,
      commitLinearArray,
      bindDocumentLayout,
      compileGraph,
      cursorPos,
      doExport,
      rememberAnnotationPick,
      selectedNodeId,
      handleExportCad,
      handleExportSkp,
      dispatchExact, readExact, isTauri,
      doRedo,
      doUndo,
      finishCreatedCurve,
      finishCreatedMesh,
      finishOrdinaryMove,
      readOrdinaryMove,
      refuseOrdinaryMove,
      handleSubObjectInset,
      handleSubObjectPushPull,
      replaceResult,
      curveOptsFromCommand,
      curveTransform,
      log,
      pushHistory,
      resolveSelected,
      resolveSelectedCurves,
      resolveSelectedCurve,
      allMeshesNow,
      uniqueCurveName,
      handlePluginCommand,
      refuseRectangleLegacyEdit,
    ],
  );

  // Explicit primitive creation is already authorized; an interactive
  // point picker has not committed anything and does not block Save.
  const executeParsed = useCallback(async (parsed: ParsedCommand, ownsAiSession?: () => boolean): Promise<void> => {
    if (ownsAiSession?.() === false) return;
    if (!parsed.hasExplicitArgs || !PRIMITIVE_KINDS[parsed.spec.name]) return executeParsedBody(parsed, undefined, ownsAiSession);
    const edit = { session: documentStore.session, name: parsed.spec.name, cancelled: false };
    pendingExplicitEdits.current.add(edit);
    try { await executeParsedBody(parsed, edit, ownsAiSession); }
    finally { pendingExplicitEdits.current.delete(edit); }
  }, [documentStore, executeParsedBody]);

  /* Aid toggles need a stable definition before executeParsed's closure above
     re-renders; function declaration via const below is assigned each render
     through the closure variable hoisting trick — instead define directly. */
  function toggleAid(key: AidKey): void {
    setAids((prev) => {
      switch (key) {
        case "gridSnap":
          return { ...prev, gridSnap: !prev.gridSnap };
        case "ortho":
          return { ...prev, ortho: !prev.ortho };
        case "planar":
          return { ...prev, planar: !prev.planar };
        case "osnap":
          return { ...prev, osnap: !prev.osnap };
        case "smartTrack":
          return { ...prev, smartTrack: !prev.smartTrack };
        case "gumball":
          return { ...prev, gumball: !prev.gumball };
        case "showGrid":
          return { ...prev, showGrid: !prev.showGrid };
        case "recordHistory":
          return { ...prev, recordHistory: !prev.recordHistory };
      }
    });
  }

  const repeatLast = useCallback(() => {
    if (softCreaseAbort.current && !softCreaseAbort.current.signal.aborted) return;
    if (advanceEdgeFilter() || finishChain("accept")) return;
    const pending = subDPostSelectRef.current;
    if (pending) { void executeParsed(pending); return; }
    if (interactiveSession) {
      if (interactiveSession.canFinishWithEnter || shouldCommitDefaultOnEmptyEnter(interactiveSession)) finishInteractive();
      return;
    }
    if (activePrompt) {
      // handled by acceptPrompt through actionsRef below
      return;
    }
    const last = lastExecutedRef.current;
    if (!last) {
      log("info", "Nothing to repeat yet — run a command first.");
      return;
    }
    log("command", last.spec.name);
    repeatingRef.current = true;
    void executeParsed({ ...last, options: { ...last.options } }).finally(() => {
      repeatingRef.current = false;
    });
  }, [advanceEdgeFilter, activePrompt, executeParsed, finishChain, finishInteractive, interactiveSession, log]);

  /* RMB-click repeat is deliberately deaf for 400 ms after an interactive
     command committed — the finishing right-click must never relaunch it
     (e.g. a second ExtrudeCrv solid on the same curve). */
  const handleRepeatLastFromViewport = useCallback(() => {
    if (performance.now() - lastInteractiveCommitAtRef.current < 400) return;
    actionsRef.current.repeatLast();
  }, []);

  /* ---------------- raw command entry / interactive prompt ---------------- */
  /* Single-command core: `executeRaw` below owns macro splitting. */
  const wallToolBusy = useRef(false);
  wallToolBusy.current = !!(revolveUI.active || loft.active || knifeUI.active || matchUI.active || softCreasePreview || activePrompt);
  const readNativeBoxPilot=useCallback(():PilotScope=>{
    const live=readExact(),scene=documentStore.getSnapshot();
    return {...live,
      available:__NATIVE_3DM_BOX_DEV__ && !isTauri && viewportInteractionProfile()==="rhino",
      controlsGeneration:viewportInteractionGeneration(),
      openIntent:nativeBoxOpenIntent.current,
      // Canonical coordinates are always metres. For this first slice also
      // refuse any other current document display/input unit.
      authorityUnit:rhinoOptionsRef.current.units==="m" ? "m" : "unsupported",
      authoredBox:nativeBoxBirth.current,
      clippingActive:clippingPlaneRef.current.enabled||clippingSectionsRef.current.some(s=>s.enabled),
      // This baseline has no face-material store. The stage individually
      // rejects existing Arch/PBR/vertex/override data and unresolved scope.
      hasFaceMaterialOverrides:false,
      busy:live.busy||wallToolBusy.current||nativeBoxExactPreview.current,
      extras:live.extras||!!(scene.cadLineReferences.length||scene.sketchRectangleOwners.length),
    };
  },[documentStore,isTauri,readExact]);

  const executeRawSingle = useCallback(
    async (raw: string, inMacro = false, ownsAiSession?: () => boolean): Promise<void> => {
      if (ownsAiSession?.() === false) return;
      const text = raw.trim();
      if (!text) {
        repeatLast();
        return;
      }
      const commandToken = text.split(/\s+/)[0] ?? "";
      if (!/^(?:save|saveas)$/i.test(commandToken.replace(/^[_!-]+/,""))) softCreaseAbort.current?.abort();
      if (!/^(?:save|saveas|enter)$/i.test(commandToken.replace(/^[_!-]+/,""))) cancelEdgeFilter();
      /* Q-16B: Save/Open are not guaranteed catalog entries on every path
         (File menu Save, Ctrl+S and Ctrl+O route through executeRaw), so
         handle project commands before catalog resolution. */
      const projectToken = commandToken.toLowerCase();
      const wall = !inMacro && /^_?makehole$/i.test(text);
      if (wall) {
        lastExecutedRef.current = null;
        log("command", text);
      }
      const boxControlsGeneration=__NATIVE_3DM_BOX_DEV__ ? viewportInteractionGeneration() : -1;
      const boxOpenIntent=__NATIVE_3DM_BOX_DEV__ ? nativeBoxOpenIntent.current : -1;
      const exact = dispatchExact(text, {
        wall: wall ? {read:readWall, busy:()=>wallToolBusy.current, commit, zh:rhinoOptionsRef.current.appearance.language==="zh-CN"} : undefined,
        read:readExact, log,
        onCommittedBox:__NATIVE_3DM_BOX_DEV__ && !isTauri ? (receipt,registry)=>{
          if(viewportInteractionProfile()!=="rhino"||!isCurrentViewportGesture(boxControlsGeneration)||
              nativeBoxOpenIntent.current!==boxOpenIntent)return;
          const committed=readExact();
          if(committed.registry===registry)
            nativeBoxBirth.current=bindNativeBoxCreation(committed,receipt.request,receipt.reply);
        } : undefined,
        commit(patch) {
          commit(patch);
          if (patch.sceneCurves) lastCurveRef.current=null;
        },
      });
      if (exact) return exact;
      if (
        projectToken === "save" ||
        projectToken === "saveas" ||
        projectToken === "saveproject" ||
        projectToken === "saveacopy"
      ) {
        const fileMatch = /\b(?:file|filename|name|path)\s*=\s*(\S+)/i.exec(text);
        let asName = fileMatch?.[1]?.replace(/^"|"$/g, "");
        if (projectToken === "saveas" && fileMatch && /^["']/.test(fileMatch[1]!)) {
          const value = text.slice(fileMatch.index + fileMatch[0].length - fileMatch[1]!.length);
          const quoted = /^(?:"((?:\\.|[^"\\])*)"|'((?:\\.|[^'\\])*)')(?=\s|$)/.exec(value);
          if (!quoted) {
            log("error", rhinoOptionsRef.current.appearance.language === "zh-CN"
              ? "SaveAs：请用成对的引号括住完整文件名。"
              : "SaveAs: enclose the full filename in matching quotes.");
            return;
          }
          asName = quoted[1] ?? quoted[2];
        }
        log("command", text);
        await saveTomo3DProject(asName || undefined);
        return;
      }
      if (projectToken === "open" || projectToken === "openproject") {
        log("command", text);
        triggerOpenProject();
        return;
      }
      /* Q-19B: architectural quantity takeoff CSV. Intercepted before
         catalog resolution; the takeoff module is dynamic-imported so it
         code-splits out of the entry chunk. */
      if (
        projectToken === "exporttakeoffcsv" ||
        projectToken === "quantitytakeoff" ||
        projectToken === "schedulecsv"
      ) {
        log("command", text);
        const { computeQuantityTakeoff, downloadTakeoffCsv } = await import("./core/takeoffCsv");
        // Project totals count authored meshes, not transient Blueprint previews.
        // Selection and viewport visibility are deliberately not quantity filters.
        const summary = computeQuantityTakeoff(
          sceneMeshesRef.current,
          archPropsMapRef.current,
          rhinoOptionsRef.current.units,
          subdCagesRef.current,
          blockObjectMapRef.current,
        );
        downloadTakeoffCsv(summary);
        const measured = summary.grandTotal.measuredCount;
        const coverage = measured < summary.objectCount ? ` (measured only ${measured}/${summary.objectCount})` : "";
        log(
          "result",
          `Quantity takeoff exported: ${summary.objectCount} object(s), ` +
            `${summary.totalTriangles} triangles, volume ` +
            (summary.totalVolume === null ? "N/A (open or unverified objects)." : `${fmt2(summary.totalVolume)} ${rhinoOptionsRef.current.units}^3${coverage}.`),
        );
        return;
      }
      /* Q-20B: `SunOn`/`SunOff` are not catalog entries, so handle the Sun
         Study family before catalog resolution (bare `Sun`/`SunStudy`
         toggle the panel too, exactly as in executeParsed). */
      if (applySunStudyCommand(commandToken)) {
        log("command", text);
        setLastCommand("Sun");
        return;
      }
      /* Q-21B: LayerStateManager / SaveLayerState / RestoreLayerState are
         not catalog entries, so intercept them before catalog resolution
         (exactly like SunOn/SunOff above). */
      {
        const layerToken = commandToken.toLowerCase().replace(/^_+/, "").replace(/^!/, "");
        if (
          layerToken === "layerstatemanager" ||
          layerToken === "savelayerstate" ||
          layerToken === "restorelayerstate"
        ) {
          log("command", text);
          setLastCommand(
            layerToken === "layerstatemanager"
              ? "LayerStateManager"
              : layerToken === "savelayerstate"
                ? "SaveLayerState"
                : "RestoreLayerState",
          );
          await handleLayerStateCommand(commandToken, text.slice(commandToken.length).trim());
          return;
        }
      }
      /* Q-24B: PlugInManager / Plugins / 插件管理器， CommercialCluster,
         UnaAnalyze, CommercialFloorplan and SpaceSyntaxVGA are plug-in
         commands, not catalog entries, so intercept them before catalog
         resolution (exactly like LayerStateManager above) — the handler
         dynamic-imports ./plugins/sdk, ./plugins/mitUnaPlugin and
         ./plugins/uclSpaceSyntaxPlugin so they stay out of the entry chunk. */
      {
        const pluginToken = commandToken.toLowerCase().replace(/^_+/, "").replace(/^!/, "");
        if (
          pluginToken === "pluginmanager" ||
          pluginToken === "plugins" ||
          pluginToken === "插件管理器" ||
          pluginToken === "commercialcluster" ||
          pluginToken === "unaanalyze" ||
          pluginToken === "optimizecluster" ||
          pluginToken === "commercialfloorplan" ||
          pluginToken === "spacesyntaxvga" ||
          pluginToken === "solarradiation" ||
          pluginToken === "windcanyon" ||
          pluginToken === "solarcourtyard" ||
          pluginToken === "egressanalyze" ||
          pluginToken === "daylightdepth" ||
          pluginToken === "towercoreplan" ||
          pluginToken === "parkinglayout" ||
          pluginToken === "trussfea" ||
          pluginToken === "funicularvault" ||
          pluginToken === "timbergridshell" ||
          pluginToken === "topooptcantilever" ||
          pluginToken === "embodiedcarbon" ||
          pluginToken === "sabinert60" ||
          pluginToken === "auditoriumraytrace" ||
          pluginToken === "concerthall" ||
          pluginToken === "acousticcanopy" ||
          pluginToken === "walkshedisochrone" ||
          pluginToken === "landuseentropy" ||
          pluginToken === "todmasterplan" ||
          pluginToken === "transitcorridor" ||
          pluginToken === "adaptiveshading" ||
          pluginToken === "robotictoolpath" ||
          pluginToken === "kineticorigamifacade" ||
          pluginToken === "robotictimberpavilion" ||
          pluginToken === "socialforcecrowd" ||
          pluginToken === "fruinlosaudit" ||
          pluginToken === "transitconcourse" ||
          pluginToken === "stadiumvomitory"
        ) {
          log("command", text);
          setLastCommand(commandToken);
          await handlePluginCommand(commandToken, text.slice(commandToken.length).trim());
          return;
        }
      }
      /* Q-23B: `ImportGH` is not a catalog entry, so handle it before
         catalog resolution (exactly like SunOn/SunOff above) — it opens
         the Grasshopper .gh/.ghx picker for the Blueprint editor. */
      if (projectToken === "importgh") {
        log("command", text);
        setLastCommand("ImportGH");
        triggerImportGh();
        return;
      }
      /* Q-29B2b: `ExportGHX` is not a catalog entry either — export the
         current Blueprint graph as Grasshopper .ghx XML (lazy ghExport). */
      if (projectToken === "exportghx") {
        if (documentStore.getSnapshot().cadLineReferences.length) {
          log("error",retainedExportNotice(rhinoOptionsRef.current.appearance.language === "zh-CN"));
          return;
        }
        log("command", text);
        setLastCommand("ExportGHX");
        try {
          const mod = await import("./core/blueprint/ghExport");
          const res = mod.downloadBlueprintGhx(graphRef.current);
          const notice = mod.ghxCurveNotice(graphRef.current, rhinoOptionsRef.current.appearance.language === "zh-CN");
          log(notice ? "info" : "result", `ExportGHX: exported ${res.filename} (${res.nodeCount} nodes, ${res.wireCount} wires).${notice ? " " + notice : ""}`);
        } catch (err) {
          log("error", `ExportGHX failed: ${err instanceof Error ? err.message : String(err)}`);
        }
        return;
      }
      const sketchup = viewportInteractionProfile() === "sketchup";
      const parsed = resolveSketchCommandInput(text, sketchup, inMacro, rhinoOptionsRef.current.customAliases);
      if (!parsed) {
        const firstToken = text.split(/\s+/)[0] ?? text;
        const suggestions = suggestCommands(firstToken, 3).map((s) => s.name);
        log(
          "error",
          `Unknown command “${firstToken}”.${suggestions.length ? ` Did you mean: ${suggestions.join(", ")}?` : " Type Help for the command list."}`,
        );
        return;
      }
      log("command", sketchup && !inMacro && !parsed.hasExplicitArgs && parsed.spec.name==="Line" ? SUPER_LINE : text);
      if (
        !inMacro &&
        parsed.spec.interactive &&
        parsed.spec.name !== "PushPull" &&
        !parsed.hasExplicitArgs &&
        !isInteractiveViewportCommand(parsed.spec.name) &&
        (parsed.spec.options?.length ?? 0) > 0
      ) {
        setActivePrompt({ spec: parsed.spec, values: { ...parsed.options } });
        log("info", `${parsed.spec.prompt} ${formatCommandOptions(parsed.spec, parsed.options)}`);
        return;
      }
      /* Q-19B: inside a macro (`_Box; _SelAll`) no segment may stall on the
         interactive prompt — run it with explicit (default) args instead. */
      const copyOnly = parsed.spec.name === "Scale1D" && /^copy\s*=\s*(yes|no)$/i.test(parsed.rawArgs);
      const toExecute = inMacro ? { ...parsed, hasExplicitArgs: true, inMacro:true }
        : copyOnly ? { ...parsed, hasExplicitArgs: false } : parsed;
      lastExecutedRef.current = { ...toExecute, options: { ...toExecute.options } };
      setLastCommand(parsed.spec.name);
      await executeParsed(toExecute, ownsAiSession);
    },
    [commit, dispatchExact, readExact, readWall, cancelEdgeFilter, allMeshesNow, applySunStudyCommand, executeParsed, handleLayerStateCommand, handlePluginCommand, log, repeatLast],
  );

  /* Q-18B: Rhino macro entry point. A submitted line may be a whole
     multi-line macro (`;`-separated and/or newline-separated commands,
     `!`/`_` prefixes, `#`/`//` comments, quoted arguments) — split it
     with parseRhinoMacro and run every segment in order. An empty
     submission still repeats the last command (Enter/Space repeat).
     This is the CommandBar submit handler path (onExecuteRaw). */
  const executeRaw = useCallback(
    async (raw: string, manual = false, ownsAiSession?: () => boolean): Promise<void> => {
      if (ownsAiSession?.() === false) return;
      const segments = parseRhinoMacro(raw);
      const aliases = rhinoOptionsRef.current.customAliases;
      if (segments.length === 1) {
        const token = segments[0]!.split(/\s+/, 1)[0]!;
        const canonical = findCommandSpec(token, aliases)?.name ?? token.replace(/^[-_!]+/, "");
        // Refusal must be before changing coldIntent or cancelling previews.
        if (/^save(?:as|project|acopy)?$/i.test(canonical) && refuseSaveDuringExplicitEdit()) return;
      }
      if (segments.some(segment => {
        const token = segment.split(/\s+/, 1)[0]!;
        return /^[-_!]*new$/i.test(token) ||
          (aliases && findCommandSpec(token, aliases)?.name === "New");
      })) {
        const zh = rhinoOptionsRef.current.appearance.language === "zh-CN";
        if (segments.length !== 1 || /\s/.test(segments[0]!)) {
          log("error", zh ? "请单独执行 New，不带参数。" : "Run New on its own, without arguments.");
          return;
        }
        if (hasProjectWork() && !window.confirm(zh
          ? "新建空白工程？当前工程将关闭，未保存的修改会丢失。"
          : "Start a blank project? The current project will close, and unsaved changes will be lost.")) return;
        const ticket = beginOpen();
        coldIntent.current = { stopped: false };
        cancelKnife(); cancelLoft(); cancelMatch(); cancelRevolve();
        skpAbortRef.current?.abort();
        log("command", "New");
        await applyTomo3DProject(ticket,{kind:"legacy",project:{
          schemaVersion: 2, app: "TOMO3D", savedAt: "", name: "Untitled",
          meshes: [], curves: [], layers: DEFAULT_LAYERS, activeLayer: DEFAULT_LAYERS[0]!.name, blueprint: EMPTY_GRAPH,
          cplane: WORLD_TOP_CPLANE, displayMode: "shaded", layoutSheet: blankLayoutSheet,
        }},undefined,true);
        return;
      }
      if (segments.length>1) for(const segment of segments) {
        const transform=resolveCommandInput(segment,aliases);
        const name=transform?.spec.name;
        if (transform && name==="Copy" && !explicitCopyTranslation(transform.rawArgs)) {
          log("error",copyTranslationUsage(rhinoOptionsRef.current.appearance.language==="zh-CN"));
          return;
        }
        if (transform && (name==="Scale" || name==="Rotate") && !explicitScaleRotate(name,transform.rawArgs)) {
          log("error",scaleRotateUsage(name,rhinoOptionsRef.current.appearance.language==="zh-CN"));
          return;
        }
      }
      const intent = coldIntent.current = { stopped: false };
      if (interactiveSessionRef.current?.facePlane && !/^\s*_*save(?:as)?\b/i.test(raw)) cancelInteractiveSession();
      // Reject the whole line BEFORE dispatching any macro segment.
      if (/(?:^|[;\r\n])\s*(?:[!_]\s*)*BoxBatch\b/i.test(raw) &&
          (!/["']/.test(raw) || segments.some(s => /^BoxBatch\b/i.test(s)))) {
        if (!manual || /[;\r\n]/.test(raw)) {
          log("error", "BoxBatch: enter one standalone line in the command bar.");
          return;
        }
        const session=documentStore.session, revision=documentStore.revision, layer=activeLayerRef.current;
        const valid=()=>{
          const target=layersRef.current.find(l=>l.name===layer);
          return target && !target.layerHidden && !target.layerLocked && activeLayerRef.current===layer &&
            session===documentStore.session && revision===documentStore.revision &&
            !groupEditCtxRef.current && !interactiveSessionRef.current && !subObjectRef.current &&
            !nativeSubDSelectionRef.current.length && !chainRef.current && !subDPostSelectRef.current;
        };
        try {
          const {stageBoxBatch,boxBatchHelp}=await import("./app/boxBatch");
          if(!valid()){log("error","BoxBatch: check document changes, active edits and layer access.");return;}
          const old=sceneMeshesRef.current, previews=resultRef.current?.meshes ?? [];
          const taken=new Set([...old,...previews,...sceneCurvesRef.current].map(o=>o.id ?? ""));
          for(const id of [...deletedMeshIdsRef.current,...Object.keys(archPropsMapRef.current)]) taken.add(id);
          const meshes=stageBoxBatch(raw,layer,taken,[...old,...previews].map(m=>m.name));
          if(!meshes){log("error","BoxBatch: check unique names and increasing integer bounds. "+boxBatchHelp);return;}
          const archPropsMap={...archPropsMapRef.current};
          for(const m of meshes) archPropsMap[m.id]=defaultArchProps(m);
          const ids=meshes.map(m=>m.id);
          if(!valid()){log("error","BoxBatch: document changed.");return;}
          commit({sceneMeshes:[...old,...meshes],archPropsMap,selectedMeshIds:ids,selectedCurveIds:[]});
          lastCreatedIdsRef.current=ids;
          log("result",`BoxBatch: added ${ids.length} boxes. Undo once to remove this batch.`);
        } catch {log("error","BoxBatch: unable to build the batch.");}
        return;
      }
      const singleCommand = segments.length === 1 ? segments[0]!.split(/\s+/, 1)[0]?.toLowerCase() : "";
      if (singleCommand !== "save" && singleCommand !== "saveas") { cancelKnife(); cancelLoft(); cancelMatch(); cancelRevolve(); }
      if (segments.length === 0) {
        if (!raw.trim()) repeatLast();
        return;
      }
      if (segments.length > 1) {
        log("info", `Macro: running ${segments.length} commands.`);
        // Q-19B: inMacro = segments.length > 1 — every macro segment runs
        // with explicit (default) args so none stalls on the prompt.
        for (const segment of segments) {
          await executeRawSingle(segment, true, ownsAiSession);
          if (intent.stopped || ownsAiSession?.() === false) return;
        }
      } else {
        for (const segment of segments) {
          await executeRawSingle(segment, false, ownsAiSession);
        }
      }
    },
    [applyTomo3DProject, beginOpen, blankLayoutSheet, cancelKnife, cancelMatch, cancelLoft, cancelRevolve, executeRawSingle, hasProjectWork, log, refuseSaveDuringExplicitEdit, repeatLast, cancelInteractiveSession],
  );

  const acceptPrompt = useCallback((text = "") => {
    if (!activePrompt) return;
    if (activePrompt.isCurrent && !activePrompt.isCurrent()) {
      if (activePrompt.spec.name==="PushPull") pendingPushPull.current=null;
      setActivePrompt(null);
      log("error", activePrompt.staleMessage ?? "ExtrudeSrf: selection or document changed. Select the surface again.");
      return;
    }
    if (activePrompt.submitText) { activePrompt.submitText(text);return; }
    if (activePrompt.spec.name === "ExtrudeSrf" && !surfaceExtrusionArgs(text, rhinoOptionsRef.current.units)) {
      log("error", activePrompt.spec.prompt);
      return;
    }
    const parsed: ParsedCommand = {
      spec: activePrompt.spec,
      rawArgs: text,
      options: { ...activePrompt.values },
      hasExplicitArgs: true,
    };
    setActivePrompt(null);
    lastExecutedRef.current = parsed;
    setLastCommand(parsed.spec.name);
    log("command", `${parsed.spec.name} ${text || formatCommandOptions(parsed.spec, parsed.options)}`.trim());
    void executeParsed(parsed);
  }, [activePrompt, executeParsed, log]);

  const cancelPrompt = useCallback(() => {
    cancelPendingExplicitEdits();
    coldIntent.current = { stopped: false };
    pendingPushPull.current=null;
    if(exactPreviewCancel()) return;
    if (finishChain("cancel")) return;
    if (subDPostSelectRef.current) {
      stopSubDPostSelect();syncNativeSubDSelection([]);return;
    }
    if (!activePrompt) {
      if (subObjectRef.current || nativeSubDSelectionRef.current.length || physicalEdgeRef.current.length) handleClearSubObject();
      return;
    }
    log("info", `${activePrompt.spec.name}: cancelled.`);
    setActivePrompt(null);
  }, [activePrompt, cancelPendingExplicitEdits, log, finishChain, stopSubDPostSelect, syncNativeSubDSelection, handleClearSubObject]);

  const updatePromptOption = useCallback(
    (key: string, value: string) => {
      setActivePrompt((prev) => {
        if (!prev) return prev;
        const canonical =
          prev.spec.options?.find((o) => o.key.toLowerCase() === key.toLowerCase())?.key ?? key;
        return { ...prev, values: { ...prev.values, [canonical]: value } };
      });
    },
    [],
  );

  const runCommand = useCallback(
    (cmd: string) => {
      void executeRaw(cmd);
    },
    [executeRaw],
  );

  const prepareLocalComponentMenu=useCallback(():LocalComponentMenu|null=>{
    const saved=readLocalComponentWorkspace();
    const stale=()=>log("info",lang==="zh-CN"
      ?"当前工程或图层已改变。请重新打开组件列表；没有写入。"
      :"The document or layer changed. Open Local components again; nothing changed.");
    if(!saved.writable||interactiveSessionRef.current){
      log("info",lang==="zh-CN"?"请先结束编辑并选择可写图层，再打开组件列表。":
        "Finish the current edit and choose a writable layer before opening Local components.");
      return null;
    }
    stopSketchUpMaterialPick();
    stopSketchUpObjectPaint();
    const same=()=>{
      const now=readLocalComponentWorkspace();
      return !interactiveSessionRef.current && now.writable && now.session===saved.session &&
        now.revision===saved.revision && now.layer===saved.layer && now.definitions===saved.definitions;
    };
    function creationScope(workspace:LocalComponentWorkspace):LocalComponentCreationScope{
      const blocked=new Set([...hiddenMeshIdsRef.current,...lockedMeshIdsRef.current,...deletedMeshIdsRef.current,
        ...groupsRef.current.flatMap(group=>group.ids),...blockObjectMapRef.current.keys(),
        ...subdCagesRef.current.keys(),...historyLinksRef.current.keys(),...historyLinksRef.current.values(),
        ...documentStore.getSnapshot().sketchRectangleOwners.map(owner=>owner.meshId)]);
      const layerCounts=new Map<string,number>();
      for(const row of layersRef.current)layerCounts.set(row.name,(layerCounts.get(row.name)??0)+1);
      const writableLayers=new Set(layersRef.current.filter(row=>!row.layerLocked&&!row.layerHidden &&
        layerCounts.get(row.name)===1).map(row=>row.name));
      for(const curve of sceneCurvesRef.current)if(curve.id)blocked.add(curve.id);
      return {...workspace,meshes:sceneMeshesRef.current,meshIds:selectedMeshIdsRef.current,blocked,writableLayers,
        mixed:!!(selectedCurveIdsRef.current.length || selectedLightIdRef.current || selectedAnnotationIdRef.current ||
          selectedClippingSectionIdRef.current || interactiveSessionRef.current)};
    }
    const creation=armLocalComponentCreation(creationScope(saved));
    const entries=saved.definitions.slice(0,128);
    return {
      entries:entries.map(def=>({label:def.name,members:def.meshes.length,available:localComponentChoice(saved.definitions,def)})),
      canCreate:creation!==null,
      create(){
        if(!creation||!same()){stale();return;}
        const occupied=new Set([...allMeshesNow(),...sceneCurvesRef.current,...blockInstancesRef.current]
          .flatMap(item=>item.id?[item.id]:[]));
        const proposal=creation.create(creationScope(readLocalComponentWorkspace()),occupied,()=>uid("blk"));
        if(!proposal.ok){
          log("error",lang==="zh-CN"?"无法创建组件；没有改动当前模型。":proposal.error);
          return;
        }
        const revision=documentStore.revision;
        commit({blocks:[...blocksRef.current,proposal.def],blockInstances:[...blockInstancesRef.current,proposal.owner],
          selectedMeshIds:proposal.owner.objectIds,selectedCurveIds:[]});
        if(documentStore.revision!==revision)log("result",lang==="zh-CN"
          ?`已从 ${proposal.def.meshes.length} 个对象原地创建组件“${proposal.def.name}”，可一次撤销。`
          :`Created local component “${proposal.def.name}” in place from ${proposal.def.meshes.length} object(s). One Undo restores the original selection.`);
      },
      choose(index){
        const def=entries[index];
        if(!def||!same()){stale();return;}
        const lease=armLocalComponent(readLocalComponentWorkspace(),def);
        if(!lease){
          log("info",lang==="zh-CN"?"只能放置已验证的普通网格定义。没有写入。":"This definition is not a verified mesh-only component. Nothing changed.");
          return;
        }
        const mode=beginInteractiveSession("ComponentInsert",{},[]);
        localComponentPlacement.current={mode,lease};
        viewportPaneRef.current?.querySelector<HTMLCanvasElement>("canvas[data-model-viewport=true]")?.focus({preventScroll:true});
      },
    };
  },[allMeshesNow,beginInteractiveSession,commit,documentStore,lang,log,readLocalComponentWorkspace,stopSketchUpMaterialPick,stopSketchUpObjectPaint]);

  /** CommandBar empty-line `Tab` handoff (reuses the SubDTab command path). */
  const handleToggleSubDSmooth = useCallback(() => {
    runCommand("SubDTab");
  }, [runCommand]);

  /* ---------------- viewport callbacks ---------------- */
  const sketchupGroupEdit = useRef(false);
  const handleExitGroupEdit = useCallback(() => {
    if (groupEditCtxRef.current && (sketchupGroupEdit.current || viewportInteractionProfile() === "sketchup")) {
      // Inside a group, a click can select just one child. That edit-local
      // selection must not still authorize object commands after closing it.
      selectedMeshIdsRef.current = [];
      selectedCurveIdsRef.current = [];
      setSelectedMeshIds([]);
      setSelectedCurveIds([]);
      handleClearSubObject();
    }
    sketchupGroupEdit.current = false;
    groupEditCtxRef.current = null;
    setGroupEditCtx(null);
  }, [handleClearSubObject]);

  const preselectGroupEditMembers = useCallback((memberIds: readonly string[]) => {
    const next = planGroupEditEntrySelection(memberIds, {
      meshes: allMeshesNow(), curves: sceneCurvesRef.current,
      hiddenMeshes: hiddenMeshIdsRef.current, lockedMeshes: lockedMeshIdsRef.current,
      deletedMeshes: deletedMeshIdsRef.current, hiddenCurves: hiddenCurveIdsRef.current,
      lockedCurves: lockedCurveIdsRef.current,
    });
    selectedMeshIdsRef.current = next.selectedMeshIds;
    selectedCurveIdsRef.current = next.selectedCurveIds;
    setSelectedMeshIds(next.selectedMeshIds);
    setSelectedCurveIds(next.selectedCurveIds);
  }, [allMeshesNow]);

  const handleDoubleClickMesh = useCallback(
    (hitId: string | null) => {
      const next = resolveDoubleClickTarget(
        hitId,
        groupsRef.current,
        blockInstancesRef.current,
        groupEditCtxRef.current,
      );
      if (groupEditCtxRef.current && !next) {
        handleExitGroupEdit();
        return;
      }
      groupEditCtxRef.current = next;
      setGroupEditCtx(next);
      if (next) {
        if (next.kind === "group") {
          preselectGroupEditMembers(next.memberIds);
        } else {
          const meshIds = new Set(allMeshesNow().map((m) => m.id));
          const curveIds = new Set(sceneCurvesRef.current.map((c) => c.id ?? ""));
          setSelectedMeshIds(next.memberIds.filter((id) => meshIds.has(id)));
          setSelectedCurveIds(next.memberIds.filter((id) => curveIds.has(id)));
        }
        log(
          "result",
          `Editing ${next.kind === "group" ? next.name : next.blockName} - double-click empty space or press Esc to exit.`,
        );
      }
    },
    [allMeshesNow, handleExitGroupEdit, log, preselectGroupEditMembers],
  );

  const releaseComponentPick = useCallback(() => {
    if (!chainRef.current && !subDPostSelectRef.current &&
        (subObjectRef.current || nativeSubDSelectionRef.current.length || physicalEdgeRef.current.length)) handleClearSubObject();
  }, [handleClearSubObject]);

  const handleSelectMeshes = useCallback(
    (ids: string[], mode: "replace" | "add" | "toggle" | "remove") => {
      blueprintFocusRef.current = false;
      if (mode === "replace" || (mode !== "remove" && ids.length)) releaseComponentPick();
      const locked = new Set(lockedMeshIdsRef.current);
      const deleted = new Set(deletedMeshIdsRef.current);
      const expanded = expandSelectionForGroupsAndBlocks(
        ids,
        groupsRef.current,
        blockInstancesRef.current,
        groupEditCtxRef.current,
      );
      const knownCurveIds = new Set(sceneCurvesRef.current.map((c) => c.id ?? ""));
      const nextSelected = updateMeshIds(selectedMeshIdsRef.current, expanded, mode,
        locked, new Set(hiddenMeshIdsRef.current), deleted, knownCurveIds);
      selectedMeshIdsRef.current = nextSelected;
      setSelectedMeshIds(nextSelected);
      /* Rhino verb-noun post-selection: keep the active session's targets in sync. */
      const curSess = interactiveSessionRef.current;
      if (curSess && curSess.options.__selecting === "Yes") {
        const updated = updateInteractiveSelection(curSess, (curSess.cellPostSelect || includesCurveTargets(curSess.commandName)) ? [...nextSelected, ...selectedCurveIdsRef.current] : nextSelected);
        interactiveSessionRef.current = updated;
        setInteractiveSession(updated);
      }
    },
    [releaseComponentPick],
  );

  /* P-4J: movable lights & annotations (gizmo drag / nudge). */
  const handleMoveLight = useCallback(
    (lightId: string, [dx, dy, dz]: Pt) => {
      if (!sceneLightsRef.current.some((l) => l.id === lightId)) return;
      pushHistory();
      const shift = (p: [number, number, number]): [number, number, number] => [
        p[0] + dx,
        p[1] + dy,
        p[2] + dz,
      ];
      const next = sceneLightsRef.current.map((light) =>
        light.id === lightId
          ? { ...light, position: shift(light.position), target: shift(light.target) }
          : light,
      );
      sceneLightsRef.current = next;
      setSceneLights(next);
    },
    [pushHistory],
  );

  const handleMoveAnnotation = useCallback(
    (annotationId: string, [dx, dy, dz]: Pt) => {
      if (!annotationsRef.current.some((a) => a.id === annotationId)) return;
      pushHistory();
      const shift = (p: Vec3): Vec3 => ({ x: p.x + dx, y: p.y + dy, z: p.z + dz });
      const next = annotationsRef.current.map((annotation) => {
        if (annotation.id !== annotationId) return annotation;
        const shifted = { ...annotation } as DraftingAnnotation;
        const record = shifted as unknown as Record<string, unknown>;
        for (const key of ["position", "insertion", "p1", "p2", "vertex", "center", "point"]) {
          const value = record[key];
          if (value && typeof value === "object" && "x" in (value as Vec3)) {
            record[key] = shift(value as Vec3);
          }
        }
        for (const key of ["points", "boundary"]) {
          const value = record[key];
          if (Array.isArray(value)) record[key] = (value as Vec3[]).map(shift);
        }
        return shifted;
      });
      annotationsRef.current = next;
      setAnnotations(next);
    },
    [pushHistory],
  );

  const handleSelectCurves = useCallback(
    (ids: string[], mode: "replace" | "add" | "toggle" | "remove") => {
      blueprintFocusRef.current = false;
      if (mode === "replace" || (mode !== "remove" && ids.length)) releaseComponentPick();
      const hidden = new Set(hiddenCurveIdsRef.current);
      const locked = new Set(lockedCurveIdsRef.current);
      const expanded = expandSelectionForGroupsAndBlocks(
        ids,
        groupsRef.current,
        blockInstancesRef.current,
        groupEditCtxRef.current,
      );
      const knownMeshIds = new Set([
        ...(resultRef.current?.meshes ?? []).map((m) => m.id),
        ...sceneMeshesRef.current.map((m) => m.id),
      ]);
      const valid = expanded.filter(
        (id) => !knownMeshIds.has(id) && !hidden.has(id) && !locked.has(id),
      );
      const next = new Set(mode === "replace" ? [] : selectedCurveIdsRef.current);
      for (const id of valid) {
        if (mode === "remove" || (mode === "toggle" && next.has(id))) next.delete(id);
        else next.add(id);
      }
      selectedCurveIdsRef.current = [...next];
      setSelectedCurveIds(selectedCurveIdsRef.current);
      const session = interactiveSessionRef.current;
      if (session && (session.cellPostSelect || includesCurveTargets(session.commandName)) && session.options.__selecting === "Yes") {
        const updated = updateInteractiveSelection(session, [...selectedMeshIdsRef.current, ...next]);
        interactiveSessionRef.current = updated;
        setInteractiveSession(updated);
      }
    },
    [releaseComponentPick],
  );

  // Selection changes retire the panel's confirmation capability. Only
  // this App-local closure can read the session, IDs or geometry.
  const readAiMove = useCallback(() => {
    const meshIds = selectedMeshIdsRef.current;
    if (exactRegistry.current || groupEditCtxRef.current || interactiveSessionRef.current || subObjectRef.current ||
        nativeSubDSelectionRef.current.length || chainRef.current || subDPostSelectRef.current ||
        selectedLightIdRef.current || selectedAnnotationIdRef.current || selectedClippingSectionIdRef.current ||
        blueprintFocusRef.current ||
        groupsRef.current.some(group=>meshIds.some(id=>group.ids.includes(id)))) return null;
    return {
      session:documentStore.session, revision:documentStore.revision, meshIds,
      curveIds:selectedCurveIdsRef.current, historyLinks:historyLinksRef.current,
      scene:{blocks:blocksRef.current, blockInstances:blockInstancesRef.current,
        sceneMeshes:sceneMeshesRef.current, sceneCurves:sceneCurvesRef.current},
      loose:{layers:layersRef.current,groups:groupsRef.current,previews:resultRef.current?.meshes ?? []},
      unavailable:new Set([...lockedMeshIdsRef.current,...hiddenMeshIdsRef.current,
        ...deletedMeshIdsRef.current,...subdCagesRef.current.keys(),
        ...documentStore.getSnapshot().sketchRectangleOwners.map(owner=>owner.meshId)]),
    };
  }, [selectedMeshIds,selectedCurveIds,sceneMeshes,sceneCurves,hiddenMeshIds,lockedMeshIds,
    deletedMeshIds,groupEditCtx,subObjectSelection,nativeSubDSelection,layers,groups,result,
    selectedLightId,selectedAnnotationId,selectedClippingSectionId]);
  const prepareAiMove = useCallback((prompt:string)=>
    prepareSelectedMove(prompt,readAiMove,patch=>commit(patch),{exactOnly:canonicalBoxExperiment}),
    [canonicalBoxExperiment,commit,readAiMove]);
  const readAiDrawing = useCallback(() => {
    const curveIds=selectedCurveIdsRef.current;
    if (exactRegistry.current || selectedMeshIdsRef.current.length || groupEditCtxRef.current ||
        interactiveSessionRef.current || subObjectRef.current || nativeSubDSelectionRef.current.length ||
        chainRef.current || subDPostSelectRef.current || blueprintFocusRef.current || selectedLightIdRef.current ||
        selectedAnnotationIdRef.current || selectedClippingSectionIdRef.current) return null;
    const blockedLayers=new Set(layersRef.current.filter(l=>l.layerHidden || l.layerLocked).map(l=>l.name.toLowerCase()));
    const history=historyLinksRef.current;
    return {
      session:documentStore.session,revision:documentStore.revision,batch:aiCadBatch.current,curveIds,
      sceneCurves:sceneCurvesRef.current,
      unavailable:new Set([...hiddenCurveIdsRef.current,...lockedCurveIdsRef.current,
        ...groupsRef.current.flatMap(g=>g.ids),...blockInstancesRef.current.flatMap(b=>b.objectIds),
        ...history.keys(),...history.values(),
        ...sceneCurvesRef.current.flatMap(c=>c.id && (!c.layer || blockedLayers.has(c.layer.toLowerCase())) ? [c.id] : [])]),
    };
  }, [documentStore,documentStore.revision,selectedCurveIds,selectedMeshIds,sceneCurves,layers,groups,
    hiddenCurveIds,lockedCurveIds,groupEditCtx,subObjectSelection,nativeSubDSelection,
    selectedLightId,selectedAnnotationId,selectedClippingSectionId]);
  const prepareAiDrawing = useCallback((height:string)=>prepareDrawingExtrusion(height,readAiDrawing,mesh=>{
    const id=uid("mesh");
    const changed=commit({sceneMeshes:[...sceneMeshesRef.current,{...mesh,id}],
      selectedMeshIds:[id],selectedCurveIds:[]});
    if(changed) lastCreatedIdsRef.current=[id];
    return changed;
  },{exactOnly:canonicalBoxExperiment}),[canonicalBoxExperiment,commit,readAiDrawing]);
  const eligibleAiBlock = useMemo(() => tomoAIOpen ? selectedMoveLabel(readAiMove()) : null,
    [tomoAIOpen,readAiMove]);
  const aiDocumentSession = documentStore.session;
  const aiPanelGeneration = useRef({ session: aiDocumentSession, key: 0 });
  if (aiPanelGeneration.current.session !== aiDocumentSession) {
    aiPanelGeneration.current = { session: aiDocumentSession, key: aiPanelGeneration.current.key + 1 };
  }
  const aiDocumentIsCurrent = () => documentStore.session === aiDocumentSession;
  // App owns the final write check, including the gap before React replaces
  // an old AI panel after New/Open. A same-session Box needs no selection.
  const runAiCommand = (cmd: string) => {
    if (!aiDocumentIsCurrent()) return false;
    void executeRaw(cmd, false, aiDocumentIsCurrent);
    return true;
  };

  const startBlockGumball = useCallback((ids:string[])=>{
    // Loose-object transforms resolve IDs at release. A reopened file can
    // contain those same IDs; never authorize a drag against its new owners.
    const {session,revision}=documentStore;
    const controls=viewportInteractionGeneration();
    const sameControls=()=>isCurrentViewportGesture(controls);
    const loose=():false|undefined=>{
      if(sameControls() && documentStore.session===session && documentStore.revision===revision) return;
      log("error",lang==="zh-CN" ? "文档或操作习惯已变更，已取消操作轴变换。" : "Gumball cancelled: document or controls changed.");
      return false; // restore preview; undefined alone continues ordinary dispatch
    };
    if(!blockInstancesRef.current.length) return loose;
    const context=()=>({
      session:documentStore.session, revision:documentStore.revision,
      scene:{blocks:blocksRef.current, blockInstances:blockInstancesRef.current,
        sceneMeshes:sceneMeshesRef.current, sceneCurves:sceneCurvesRef.current},
      unavailable:new Set([...lockedMeshIdsRef.current,...hiddenMeshIdsRef.current,
        ...deletedMeshIdsRef.current,...subdCagesRef.current.keys()]),
    });
    const selection=()=>[...selectedMeshIdsRef.current,...selectedCurveIdsRef.current];
    if (![...ids,...selection()].some(id=>blockObjectMapRef.current.has(id))) return loose;
    const start=context();
    const guard=(finish?: (delta:GumballTransformDelta)=>boolean|undefined)=>{
      const guarded=guardBlockCopy(ids,start,()=>groupEditCtxRef.current ? null : {...context(),ids:selection()},finish,
        ()=>log("error",lang==="zh-CN"
          ? "关联图块仅支持单个完整网格块的平移复制。未生成副本，请使用 Copy 命令。"
          : "Linked blocks: only a single whole mesh block can be translation-copied here. Nothing copied. Use Copy instead."));
      return (delta:GumballTransformDelta)=>sameControls()?guarded(delta):false;
    };
    if (groupEditCtxRef.current) return guard();
    // A single picked member of a split block must not fall through to the loose mesh path.
    const owners=new Set(ids.map(id=>blockObjectMapRef.current.get(id)));
    const split=start.scene.blockInstances.some(b=>owners.has(b.id) && b.objectIds.length>1);
    if (split || ids.length>1 || selection().length>1) {
      return guard(beginBlockBatch(ids,start,()=>groupEditCtxRef.current ? null : { ...context(), ids:selection() },patch=>{
        commit(patch);
        lastCreatedIdsRef.current=ids;
        log("result",split ? `Gumball: transformed one block instance (${ids.length} members; Ctrl+Z to undo).`
          : `Gumball: transformed ${ids.length} block instances (Ctrl+Z to undo).`);
      },error=>log("error","Gumball: "+error)));
    }
    const id=ids[0];
    if (!id || selectedCurveIdsRef.current.length) return guard();
    return guard(beginBlockGumball(id,start,()=>groupEditCtxRef.current ||
      selectedMeshIdsRef.current.length!==1 || selectedMeshIdsRef.current[0]!==id ||
      selectedCurveIdsRef.current.length ? null : context(),patch=>{
        commit(patch);
        lastCreatedIdsRef.current=[id];
        log("result","Gumball: transformed one block instance (Ctrl+Z to undo).");
      },error=>log("error","Gumball: "+error)));
  },[commit,log,lang,documentStore]);

  const applyGumballTransform = useCallback(
    (ids: string[], delta: GumballTransformDelta) => {
      if (exactRegistry.current) { log("error","Use ExactResize distance (m)."); return; }
      const locked = new Set(lockedMeshIdsRef.current);
      const lockedCurves = new Set(lockedCurveIdsRef.current);
      const hiddenCurves = new Set(hiddenCurveIdsRef.current);
      const sources = allMeshesNow().filter((m) => ids.includes(m.id) && !locked.has(m.id) && !hiddenMeshIdsRef.current.includes(m.id));
      const curves = sceneCurvesRef.current.filter(
        (c) => ids.includes(c.id ?? "") && !lockedCurves.has(c.id ?? "") && !hiddenCurves.has(c.id ?? ""),
      );
      if (sources.length === 0 && curves.length === 0) return;
      const copy = delta.copy === true;
      const meshTransform = (m: TriMeshData) =>
        transformMeshLocal(m, {
          translate: delta.translate,
          rotateDeg: delta.rotateDeg,
          scale: delta.scale,
          scaleMatrix: delta.scaleMatrix,
          pivot: delta.pivot,
        });
      const curveOpts: CurveTransformOptions = {
        translate: delta.translate,
        rotateDeg: delta.rotateDeg,
        scale: delta.scale,
        scaleMatrix: delta.scaleMatrix,
        pivot: delta.pivot,
      };
      const baked = bakeTransformed(sources, meshTransform, copy ? "copy" : "replace");
      let nextCurves = [...sceneCurvesRef.current];
      const newCurveIds: string[] = [];
      for (const curve of curves) {
        const transformed = curveTransform(curve, curveOpts);
        transformed.layer = curve.layer || activeLayerRef.current;
        if (copy) {
          transformed.id = uid("crv");
          transformed.name = `${curve.name || "Curve"}_Copy`;
          nextCurves.push(transformed);
        } else {
          transformed.id = curve.id;
          transformed.name = curve.name;
          nextCurves = nextCurves.map((c) => (c.id === curve.id ? transformed : c));
        }
        newCurveIds.push(transformed.id as string);
      }
      /* P-3D: keep linked BlockInstances (and Groups) consistent with the
         transformed geometry. Block instances carry a world placement, so
         copies register as new linked instances and in-place transforms
         update the placement of every instance that owns a target id. */
      pushHistory();
      const scaleAvg = (delta.scale[0] + delta.scale[1] + delta.scale[2]) / 3;
      const uniformScale = Math.abs(scaleAvg) > 1e-9 ? scaleAvg : 1;
      if (copy) {
        /* Map every copied source id to its freshly baked copy id. */
        const copyIdMap = new Map<string, string>();
        sources.forEach((source, index) => {
          const newId = baked.newIds[index];
          if (newId) copyIdMap.set(source.id, newId);
        });
        curves.forEach((curve, index) => {
          const newId = newCurveIds[index];
          if (newId && curve.id) copyIdMap.set(curve.id, newId);
        });

        /* Alt-drag a Block instance → a new linked instance. */
        const copiedByBlock = new Map<string, string[]>();
        for (const [sourceId, newId] of copyIdMap) {
          const instanceId = blockObjectMapRef.current.get(sourceId);
          if (!instanceId) continue;
          const list = copiedByBlock.get(instanceId) ?? [];
          list.push(newId);
          copiedByBlock.set(instanceId, list);
        }
        for (const [sourceInstanceId, linkedIds] of copiedByBlock) {
          const sourceInst = blockInstancesRef.current.find((b) => b.id === sourceInstanceId);
          if (!sourceInst) continue;
          const linked: BlockInstance = {
            id: uid("blk"),
            blockName: sourceInst.blockName,
            insertion: [
              sourceInst.insertion[0] + delta.translate[0],
              sourceInst.insertion[1] + delta.translate[1],
              sourceInst.insertion[2] + delta.translate[2],
            ],
            scale: sourceInst.scale * uniformScale,
            angleDeg: sourceInst.angleDeg + delta.rotateDeg[2],
            objectIds: linkedIds,
          };
          blockInstancesRef.current = [...blockInstancesRef.current, linked];
          for (const oid of linkedIds) blockObjectMapRef.current.set(oid, linked.id);
        }

        /* Alt-drag a Group (outside edit mode) → a clean grouped copy. */
        if (!groupEditCtxRef.current) {
          const copiedSources = new Set(copyIdMap.keys());
          let nextGroups = [...groupsRef.current];
          for (const group of groupsRef.current) {
            if (group.ids.length === 0 || !group.ids.every((id) => copiedSources.has(id))) continue;
            const copiedIds = group.ids.map((id) => copyIdMap.get(id) as string);
            let n = nextGroups.length + 1;
            while (nextGroups.some((g) => g.name === `Group ${String(n).padStart(2, "0")}`)) n += 1;
            nextGroups = [
              ...nextGroups,
              { name: `Group ${String(n).padStart(2, "0")}`, ids: copiedIds },
            ];
          }
          if (nextGroups.length !== groupsRef.current.length) {
            groupsRef.current = nextGroups;
            setGroups(nextGroups);
          }
        }
      } else if (!groupEditCtxRef.current) {
        /* Transforming a whole Block instance in place: move/scale/rotate
           its world placement so sibling propagation stays accurate. */
        const moving = new Set(ids);
        blockInstancesRef.current = blockInstancesRef.current.map((inst) =>
          inst.objectIds.some((oid) => moving.has(oid))
            ? {
                ...inst,
                insertion: [
                  inst.insertion[0] + delta.translate[0],
                  inst.insertion[1] + delta.translate[1],
                  inst.insertion[2] + delta.translate[2],
                ] as [number, number, number],
                scale: inst.scale * uniformScale,
                angleDeg: inst.angleDeg + delta.rotateDeg[2],
              }
            : inst,
        );
      }
      /* Q-22B: inside Block edit mode, propagate the same delta to
         sibling instances of the same block (never on Ctrl+copy). */
      const syncDelta = {
        translate: delta.translate,
        rotateDeg: delta.rotateDeg,
        scale: delta.scale,
        pivot: delta.pivot,
      };
      const syncedMeshes = copy
        ? baked.sceneMeshes
        : syncBlockSiblingsDelta(baked.sceneMeshes, blockInstancesRef.current, groupEditCtxRef.current, syncDelta);
      const syncedCurves = copy
        ? nextCurves
        : syncBlockSiblingsDelta(nextCurves, blockInstancesRef.current, groupEditCtxRef.current, syncDelta);
      commit(
        {
          subdCages: stageAffineSubDCages(subdCagesRef.current, sources, baked.newIds, curveOpts),
          sceneMeshes: syncedMeshes,
          hiddenMeshIds: baked.hiddenMeshIds,
          selectedMeshIds: baked.newIds,
          sceneCurves: syncedCurves,
          selectedCurveIds: newCurveIds,
        },
        false,
      );
      const total = sources.length + curves.length;
      lastCreatedIdsRef.current = [...baked.newIds, ...newCurveIds];
      log(
        "result",
        copy
          ? `Copied ${total} object(s) via Alt+Gumball.`
          : `Gumball ${delta.mode}: transformed ${total} object(s) (Ctrl+Z to undo).`,
      );
    },
    [allMeshesNow, bakeTransformed, commit, curveTransform, log, setGroups, pushHistory],
  );

  const handleGumballTransform = useCallback(
    (ids: string[], delta: GumballTransformDelta) => applyGumballTransform(ids, delta),
    [applyGumballTransform],
  );

  const handleGumballTransformCurves = useCallback(
    (ids: string[], delta: GumballTransformDelta) => applyGumballTransform(ids, delta),
    [applyGumballTransform],
  );

  const handleGumballModeChange = useCallback((mode: GumballMode) => {
    setAids((prev) => ({ ...prev, gumballMode: mode, gumball: true }));
  }, []);

  /**
   * Rhino Gumball extrude dot commit. Precedence mirrors the viewport:
   * a Ctrl+Shift face sub-object pushes/pulls its face, and an explicitly
   * selected curves in Rhino create open sidewalls. Standalone surfaces use a
   * separate axis-directed lease below.
   */
  const handleGumballExtrude = useCallback(
    (distance: number) => {
      if (!Number.isFinite(distance) || Math.abs(distance) < 1e-4) return;
      const sub = subObjectRef.current;
      if (sub && sub.kind === "face") {
        handleSubObjectPushPull(sub, distance, true);
        return;
      }
      const curve = singleExtrudeProfile(
        selectedCurveIdsRef.current, selectedMeshIdsRef.current, resolveSelectedCurves(),
      );
      if (curve) {
        const cap = viewportInteractionProfile() !== "rhino";
        const mesh = extrudeCurveLocal(curve, distance, cap);
        if (!mesh.positions.length) {
          log("error", rhinoOptionsRef.current.appearance.language === "zh-CN"
            ? "ExtrudeCrv：轮廓含重复点或拉伸后退化，请检查轮廓和拉伸方向。"
            : "ExtrudeCrv: repeated points or degenerate extrusion. Check the profile and direction.");
          return;
        }
        mesh.layer = curve.layer || activeLayerRef.current;
        mesh.color = MESH_COLORS["ExtrudeCrv"] ?? mesh.color;
        finishCreatedMesh(mesh, "ExtrudeCrv", undefined, undefined, "mesh-only");
        return;
      }
      log(
        "info",
        "Gumball extrude: select a curve or Ctrl+Shift+Click a face first.",
      );
    },
    [finishCreatedMesh, handleSubObjectPushPull, log, resolveSelectedCurves],
  );

  const mmbBusyOutsidePicker = !!(activePrompt || exactPreviewActive || edgeFilter.session ||
    revolveUI.active || knifeUI.active || loft.active || matchUI.active || subDPostSelectKind || chainRef.current);
  const mmbBusy = !!interactiveSession || mmbBusyOutsidePicker;
  const contextBusyOutsidePicker = mmbBusyOutsidePicker || !!(pointsOn || groupEditCtx || softCreasePreview || subObjectSelection ||
    nativeSubDSelection.length || selectedAnnotationId || selectedLightId || selectedClippingSectionId ||
    layoutMode === "blueprint");
  const contextBusy = !!interactiveSession || contextBusyOutsidePicker;
  useEffect(() => { if (contextBusy) closeViewportMenu(); }, [contextBusy, closeViewportMenu]);

  const surfaceExtrudeBusy=useRef(false);
  surfaceExtrudeBusy.current=contextBusy || !aids.gumball || clippingPlane.enabled;
  const readGumballSurface=useCallback(() => {
    if (surfaceExtrudeBusy.current || exactRegistry.current || interactiveSessionRef.current ||
        nativeSubDSelectionRef.current.length || subObjectRef.current || selectedCurveIdsRef.current.length ||
        selectedMeshIdsRef.current.length!==1 || clippingPlaneRef.current.enabled) return;
    const id=selectedMeshIdsRef.current[0]!;
    const layer=layersRef.current.find(layer=>layer.name===activeLayerRef.current);
    if (!layer || layer.layerHidden || layer.layerLocked ||
        !standaloneTargets([id],selectedMeshIdsRef.current,[id],blockObjectMapRef.current,
          historyLinksRef.current,resultRef.current?.meshes ?? [],groupsRef.current)) return;
    const source=editableFaceSource(id,readFaceDocument(id));
    if (!source || source.heatmapMeta || source.vertexColors) return;
    return source;
  }, [readFaceDocument]);
  const surfaceCandidate=readGumballSurface();
  const [certifiedSurface,setCertifiedSurface]=useState<{
    source:TriMeshData;
    normal:Pt;
    extrude:typeof import("./core/geometry/extrudePlanarSurface").extrudePlanarSurface;
  }>();
  useEffect(()=>{
    if (!surfaceCandidate) return;
    let live=true;
    void import("./core/geometry/extrudePlanarSurface").then(mod=>{
      if (!live || readGumballSurface()!==surfaceCandidate) return;
      try {
        mod.validatePlanarExtrusionSource(surfaceCandidate);
        const normal=planarMeshNormal(surfaceCandidate);
        if (normal) setCertifiedSurface({source:surfaceCandidate,normal:[normal.x,normal.y,normal.z],extrude:mod.extrudePlanarSurface});
      } catch { /* Unverified surfaces do not get extrusion dots. */ }
    }).catch(()=>{ /* An unavailable lazy kernel exposes no authoring action. */ });
    return ()=>{live=false;};
  },[surfaceCandidate,readGumballSurface]);

  const surfaceExtrudeTicket=useRef<object | null>(null);
  const surfaceExtrude=useMemo<SurfaceExtrudeHost | null>(()=>certifiedSurface && certifiedSurface.source===surfaceCandidate ? {
    sourceId:certifiedSurface.source.id,
    normal:certifiedSurface.normal,
    begin(axis) {
      const {source,normal,extrude}=certifiedSurface;
      const magnitude=Math.hypot(...axis);
      if (readGumballSurface()!==source || !(magnitude>0 && Number.isFinite(magnitude))) return null;
      const direction:Pt=[axis[0]/magnitude,axis[1]/magnitude,axis[2]/magnitude];
      if (Math.abs(direction[0]*normal[0]+direction[1]*normal[1]+direction[2]*normal[2])<=1e-10) return null;
      const ticket=surfaceExtrudeTicket.current={};
      const {session,revision,marker}=documentStore;
      const layer=activeLayerRef.current;
      const isCurrent=()=>surfaceExtrudeTicket.current===ticket && documentStore.session===session &&
        documentStore.revision===revision && documentStore.marker===marker && activeLayerRef.current===layer &&
        readGumballSurface()===source;
      const cancel=()=>{if (surfaceExtrudeTicket.current===ticket) surfaceExtrudeTicket.current=null;};
      return {
        isCurrent,cancel,
        commit(distance) {
          if (!isCurrent() || !Number.isFinite(distance) || distance===0) {cancel();return;}
          try {
            const solid=extrude(source,distance,direction);
            if (!isCurrent()) return;
            finishCreatedMesh(solid,"ExtrudeSrf");
          } catch (error) {
            log("error","ExtrudeSrf: "+(error instanceof Error ? error.message : String(error)));
          } finally {cancel();}
        },
      };
    },
  } : null,[certifiedSurface,surfaceCandidate,documentStore,finishCreatedMesh,log,readGumballSurface]);

  // A mixed group is one click, not two selection gestures. Never commit
  // half a group when one member is unavailable.
  const handleMixedGroupPick = useCallback((id: string, mode: "replace" | "add" | "remove" | "toggle") => {
    if (!groupsRef.current.length || exactRegistry.current || interactiveSessionRef.current ||
        chainRef.current || subDPostSelectRef.current) return false;
    const next = mixedGroupPick({
      id, mode, groups: groupsRef.current, instances: blockInstancesRef.current, edit: groupEditCtxRef.current,
      meshes: allMeshesNow(), curves: sceneCurvesRef.current, layers: layersRef.current,
      blocked: [...hiddenMeshIdsRef.current, ...lockedMeshIdsRef.current, ...deletedMeshIdsRef.current,
        ...hiddenCurveIdsRef.current, ...lockedCurveIdsRef.current],
      selectedMeshIds: selectedMeshIdsRef.current, selectedCurveIds: selectedCurveIdsRef.current,
    });
    if (!next) return false;
    if (next.blocked) return true;
    blueprintFocusRef.current = false;
    if (mode !== "remove") releaseComponentPick();
    selectedMeshIdsRef.current = next.selectedMeshIds;
    selectedCurveIdsRef.current = next.selectedCurveIds;
    setSelectedMeshIds(next.selectedMeshIds);
    setSelectedCurveIds(next.selectedCurveIds);
    return true;
  }, [allMeshesNow, releaseComponentPick]);

  const handleOpenMmb = useCallback((pos: { x: number; y: number }) => {
    if (mmbBusy || interactiveSessionRef.current || chainRef.current || subDPostSelectRef.current) return;
    setMmbPosition(pos);
    setMmbOpen(true);
  }, [mmbBusy]);

  const closeMmb = useCallback(() => {
    setMmbOpen(false);
    setMmbPinned(false);
  }, []);

  /* ---------------- Rhino 9 `NamedView` camera bookmarks ---------------- */
  const persistNamedViews = useCallback((next: NamedViewBookmark[]) => {
    setNamedViews(next);
    try {
      window.localStorage.setItem(NAMED_VIEWS_STORAGE_KEY, JSON.stringify(next));
    } catch {
      /* localStorage may be unavailable (private mode) — bookmarks stay in memory. */
    }
  }, []);

  /* Keep the ref mirror in sync for the one-shot keyboard/command closures. */
  useEffect(() => {
    namedViewsOpenRef.current = namedViewsOpen;
  }, [namedViewsOpen]);
  useEffect(() => {
    namedViewsRef.current = namedViews;
  }, [namedViews]);

  const closeNamedViews = useCallback(() => {
    namedViewsOpenRef.current = false;
    setNamedViewsOpen(false);
  }, []);

  const handleNamedViewSave = useCallback(
    (name: string) => {
      const capture = captureCameraRef.current;
      const cam = typeof capture === "function" ? capture() : null;
      if (!cam) {
        log("error", "NamedView: the Perspective viewport is not ready to capture yet.");
        return;
      }
      const bookmark: NamedViewBookmark = {
        id: uid("nv"),
        name: name.trim() || `View ${namedViewsRef.current.length + 1}`,
        position: cam.position,
        target: cam.target,
        createdAt: Date.now(),
      };
      persistNamedViews([...namedViewsRef.current, bookmark]);
      log(
        "result",
        `NamedView: saved “${bookmark.name}” at pos ${fmtVec(bookmark.position)}. ` +
          "Restore it from the Named Views panel.",
      );
    },
    [log, persistNamedViews],
  );

  const handleNamedViewRestore = useCallback(
    (view: NamedViewBookmark) => {
      namedViewSeqRef.current += 1;
      setRestoreCameraSignal({
        seq: namedViewSeqRef.current,
        position: view.position,
        target: view.target,
      });
      log("result", `NamedView: restored “${view.name}”.`);
    },
    [log],
  );

  const handleNamedViewDelete = useCallback(
    (id: string) => {
      const target = namedViewsRef.current.find((v) => v.id === id);
      persistNamedViews(namedViewsRef.current.filter((v) => v.id !== id));
      if (target) log("result", `NamedView: deleted “${target.name}”.`);
    },
    [log, persistNamedViews],
  );

  /* Ctrl+V / Ctrl+D: duplicate the mesh+curve selection as a translated copy. */
  const offsetCopySelection = useCallback(
    (delta: Pt, label: string) => {
      if(refuseRectangleLegacyEdit(label,selectedMeshIdsRef.current)) return;
      const meshes = resolveSelected().filter(m => !hiddenMeshIdsRef.current.includes(m.id));
      const curves = resolveSelectedCurves();
      if (meshes.length === 0 && curves.length === 0) {
        log("error", `${label}: nothing selected — click objects in the viewport first.`);
        return;
      }
      const baked = bakeTransformed(meshes, (m) => transformMeshLocal(m, { translate: delta }), "copy");
      let nextCurves = [...sceneCurvesRef.current];
      const newCurveIds: string[] = [];
      for (const curve of curves) {
        const transformed = curveTransform(curve, { translate: delta });
        transformed.id = uid("crv");
        transformed.name = `${curve.name || "Curve"}_Copy`;
        transformed.layer = curve.layer || activeLayerRef.current;
        nextCurves = [...nextCurves, transformed];
        newCurveIds.push(transformed.id as string);
      }
      commit({
        subdCages: stageAffineSubDCages(subdCagesRef.current, meshes, baked.newIds, { translate: delta }),
        sceneMeshes: baked.sceneMeshes,
        hiddenMeshIds: baked.hiddenMeshIds,
        sceneCurves: nextCurves,
        selectedMeshIds: baked.newIds,
        selectedCurveIds: newCurveIds,
      });
      lastCreatedIdsRef.current = [...baked.newIds, ...newCurveIds];
      log(
        "result",
        `${label}: duplicated ${meshes.length + curves.length} object(s) ${fmtVec(delta)} away.`,
      );
    },
    [bakeTransformed, commit, curveTransform, log, refuseRectangleLegacyEdit, resolveSelected, resolveSelectedCurves],
  );

  const copySelectionToClipboard = useCallback(() => {
    if(refuseRectangleLegacyEdit("Copy",selectedMeshIdsRef.current)) return;
    const meshes = resolveSelected();
    const curves = resolveSelectedCurves();
    if (meshes.length === 0 && curves.length === 0) {
      log("error", "Copy: nothing selected — click objects in the viewport first.");
      return;
    }
    clipboardRef.current = { meshes: meshes.map((m) => clone(m)), curves: curves.map((c) => clone(c)) };
    /* P-3D: remember which copied objects belong to a linked BlockInstance. */
    const links = new Map<
      string,
      {
        blockName: string;
        insertion: Pt;
        scale: number;
        angleDeg: number;
        meshIds: string[];
        curveIds: string[];
      }
    >();
    const noteBlockLink = (id: string, kind: "mesh" | "curve"): void => {
      const instanceId = blockObjectMapRef.current.get(id);
      if (!instanceId) return;
      const inst = blockInstancesRef.current.find((b) => b.id === instanceId);
      if (!inst) return;
      const entry = links.get(inst.id) ?? {
        blockName: inst.blockName,
        insertion: [...inst.insertion] as Pt,
        scale: inst.scale,
        angleDeg: inst.angleDeg,
        meshIds: [],
        curveIds: [],
      };
      if (kind === "mesh") entry.meshIds.push(id);
      else entry.curveIds.push(id);
      links.set(inst.id, entry);
    };
    for (const m of meshes) noteBlockLink(m.id, "mesh");
    for (const c of curves) if (c.id) noteBlockLink(c.id, "curve");
    clipboardBlockLinksRef.current = [...links.values()];
    log(
      "result",
      `Copy: ${meshes.length} object(s) / ${curves.length} curve(s) copied — Ctrl+V pastes an offset copy.`,
    );
  }, [log, refuseRectangleLegacyEdit, resolveSelected, resolveSelectedCurves]);

  const pasteClipboard = useCallback(() => {
    const { meshes, curves } = clipboardRef.current;
    if (meshes.length === 0 && curves.length === 0) {
      log("info", "Paste: the clipboard is empty — select objects and press Ctrl+C first.");
      return;
    }
    const delta: Pt = [10, 0, 0];
    let nextScene = [...sceneMeshesRef.current];
    const newIds: string[] = [];
    const meshIdMap = new Map<string, string>();
    for (const source of meshes) {
      const copy = clone(source);
      copy.id = uid("mesh");
      copy.name = uniqueMeshName(`${source.name || "Object"}_Copy`);
      copy.layer = source.layer || activeLayerRef.current;
      copy.positions = copy.positions.map((p) => [p[0] + delta[0], p[1] + delta[1], p[2] + delta[2]]);
      /* `edges` is a FLAT array of points (consecutive pairs = one edge). */
      copy.edges = copy.edges.map((p) => [
        p[0] + delta[0],
        p[1] + delta[1],
        p[2] + delta[2],
      ]);
      nextScene = [...nextScene, copy];
      newIds.push(copy.id);
      meshIdMap.set(source.id, copy.id);
    }
    let nextCurves = [...sceneCurvesRef.current];
    const newCurveIds: string[] = [];
    const curveIdMap = new Map<string, string>();
    for (const source of curves) {
      const moved = curveTransform(source, { translate: delta });
      moved.id = uid("crv");
      moved.name = uniqueCurveName(`${source.name || "Curve"}_Copy`);
      moved.layer = source.layer || activeLayerRef.current;
      nextCurves = [...nextCurves, moved];
      newCurveIds.push(moved.id as string);
      if (source.id) curveIdMap.set(source.id, moved.id as string);
    }
    /* P-3D: re-link pasted block members as new BlockInstances. */
    pushHistory();
    if (clipboardBlockLinksRef.current.length > 0) {
      const linkedInstances: BlockInstance[] = [];
      for (const link of clipboardBlockLinksRef.current) {
        const linkedIds = [
          ...link.meshIds.map((id) => meshIdMap.get(id)).filter((id): id is string => Boolean(id)),
          ...link.curveIds.map((id) => curveIdMap.get(id)).filter((id): id is string => Boolean(id)),
        ];
        if (linkedIds.length === 0) continue;
        const instance: BlockInstance = {
          id: uid("blk"),
          blockName: link.blockName,
          insertion: [
            link.insertion[0] + delta[0],
            link.insertion[1] + delta[1],
            link.insertion[2] + delta[2],
          ],
          scale: link.scale,
          angleDeg: link.angleDeg,
          objectIds: linkedIds,
        };
        linkedInstances.push(instance);
        for (const oid of linkedIds) blockObjectMapRef.current.set(oid, instance.id);
      }
      if (linkedInstances.length > 0) {
        blockInstancesRef.current = [...blockInstancesRef.current, ...linkedInstances];
      }
    }
    const nextArch = { ...archPropsMapRef.current };
    for (const id of newIds) nextArch[id] = defaultArchProps(nextScene.find((m) => m.id === id));
    commit({
      sceneMeshes: nextScene,
      sceneCurves: nextCurves,
      selectedMeshIds: newIds,
      selectedCurveIds: newCurveIds,
      archPropsMap: nextArch,
    },false);
    lastCreatedIdsRef.current = [...newIds, ...newCurveIds];
    log(
      "result",
      `Paste: ${meshes.length} object(s) / ${curves.length} curve(s) pasted with a ${fmtVec(delta)} offset.`,
    );
  }, [commit, curveTransform, log, uniqueCurveName, uniqueMeshName, pushHistory]);

  const focusCommandBar = useCallback((seed: string) => {
    // Complete the first-key handoff before the next physical key arrives.
    flushSync(() => setFocusRequest((prev) => ({ seq: (prev?.seq ?? 0) + 1, seedText: seed })));
  }, []);

  const cancelInteractiveStep = useCallback(() => {
    const interactive=interactiveSessionRef.current;
    if (interactive?.sketchPencil && interactive.pickedPoints.length===0) {
      cancelInteractiveSession(rhinoOptionsRef.current.appearance.language==="zh-CN"
        ? "SuperLine：已返回选择。" : "SuperLine: returned to Select.",true);
    } else escapeInteractiveSession();
  },[cancelInteractiveSession,escapeInteractiveSession]);

  const handleEscape = useCallback(() => {
    if(sketchUpObjectPaintLease.current){stopSketchUpObjectPaint();return;}
    if (sketchUpMaterialPickLease.current) {stopSketchUpMaterialPick();return;}
    cancelPendingExplicitEdits();
    coldIntent.current = { stopped: false };
    if(exactPreviewCancel()) return;
    if (finishChain("cancel")) return;
    if (interactiveSessionRef.current?.componentTransform) {
      cancelInteractiveSession();
      return;
    }
    if (subDPostSelectRef.current || nativeSubDSelectionRef.current.length) {
      stopSubDPostSelect();syncNativeSubDSelection([]);return;
    }
    if (interactiveSessionRef.current) {
      cancelInteractiveStep();
      return;
    }
    if (activePrompt) {
      cancelPrompt();
      return;
    }
    if (mmbOpen) {
      closeMmb();
      return;
    }
    if (layoutOpen) {
      setLayoutOpen(false);
      return;
    }
    if (shortcutsOpen) {
      setShortcutsOpen(false);
      return;
    }
    if (namedViewsOpen) {
      setNamedViewsOpen(false);
      return;
    }

    if (subObjectRef.current || physicalEdgeRef.current.length) {
      handleClearSubObject();
      return;
    }
    if (groupEditCtxRef.current) {
      handleExitGroupEdit();
      return;
    }
    selectedMeshIdsRef.current = [];
    setSelectedMeshIds([]);
  }, [activePrompt, cancelPendingExplicitEdits, cancelInteractiveSession, cancelInteractiveStep, cancelPrompt, closeMmb, layoutOpen, mmbOpen, namedViewsOpen, optionsOpen, shortcutsOpen, finishChain, stopSubDPostSelect, syncNativeSubDSelection, handleClearSubObject, handleExitGroupEdit, stopSketchUpMaterialPick, stopSketchUpObjectPaint]);

  const handleDeleteSmart = useCallback(() => {
    if(interactiveSessionRef.current?.commandName==="ComponentInsert"){
      cancelInteractiveSession();
      return;
    }
    const chain=chainRef.current;
    if(chain && "accept" in chain){
      if(chain.items!==nativeSubDSelectionRef.current || liveChainCage(chain.id)!==chain.cage) { finishChain("cancel"); return; }
      chain.back();
      syncNativeSubDSelection(chain.items);
      log("info",chain.prompt);
      return;
    }
    if (blueprintFocusRef.current && selectedNodeId) {
      pushHistory();
      const g = graphRef.current;
      const next: BlueprintGraph = {
        ...g,
        nodes: g.nodes.filter((n) => n.id !== selectedNodeId),
        wires: g.wires.filter((w) => w.from_node !== selectedNodeId && w.to_node !== selectedNodeId),
      };
      changeGraph(next);
      setSelectedNodeId(null);
      log("result", `Deleted Blueprint node ${selectedNodeId}.`);
      return;
    }
    void executeRaw("Delete");
  }, [changeGraph, executeRaw, log, pushHistory, selectedNodeId, syncNativeSubDSelection, liveChainCage, finishChain]);

  /* Keep the one-shot keyboard listener pointed at the latest closures. */
  actionsRef.current = {
    undo: doUndo,
    redo: doRedo,
    executeRaw,
    repeatLast: () => {
      if (interactiveSession) {
        if (interactiveSession.canFinishWithEnter || shouldCommitDefaultOnEmptyEnter(interactiveSession)) finishInteractive();
      } else if (activePrompt) acceptPrompt();
      else repeatLast();
    },
    acceptPrompt,
    cancelPrompt,
    escape: handleEscape,
    deleteSmart: handleDeleteSmart,
    focusCommand: focusCommandBar,
    copySelection: copySelectionToClipboard,
    pasteClipboard,
    duplicateSelection: () => offsetCopySelection([10, 0, 0], "Duplicate"),
  };

  const sketchKeysBusy = useRef(false);
  const sketchPanelsBusy = !!(cadImportModalState || viewportMenu || mmbOpen || optionsOpen || shortcutsOpen ||
    namedViewsOpen || layoutOpen || pluginManagerOpen || tomoAIOpen || kineticOpen || referencesOpen ||
    selectionFilterOpen || sunStudyOpen || transientMesh);
  sketchKeysBusy.current = contextBusy || sketchPanelsBusy;

  const sketchPullViewport = useRef<(() => void) | null>(null);
  const bindSketchPullViewport = useCallback((start: (() => void) | null) => {
    sketchPullViewport.current = start;
  }, []);
  const startSketchPullFromToolbar = useCallback(() => sketchPullViewport.current?.(), []);

  const regionPilot=devRectangleRegions||splitPreference.enabled;
  const regionsStillEnabled=()=>devRectangleRegions || (splitPreference.enabled&&superLineFaceSplitPreference()===splitPreference);
  const sketchRectangleEditable=(source:TriMeshData)=>{
    const layer=layersRef.current.find(l=>l.name===source.layer);
    return Boolean(layer && !layer.layerHidden && !layer.layerLocked && !hiddenMeshIdsRef.current.includes(source.id) &&
      !lockedMeshIdsRef.current.includes(source.id) && !groupsRef.current.some(group=>group.ids.includes(source.id)) &&
      !blockObjectMapRef.current.has(source.id) && !subdCagesRef.current.has(source.id) && !groupEditCtxRef.current);
  };
  const rectangleProject=(sceneMeshes:TriMeshData[])=>readCurrentSaveProject({...documentStore.getSnapshot(),sceneMeshes},
    graphRef.current.name?.trim() || projectNameRef.current || "Untitled");
  makeDividerEditor.current=regionPilot ? lease=>createSketchRectangleDividerEditor({store:documentStore,
    viewLease:()=>regionsStillEnabled()&&viewportInteractionProfile()==="sketchup"&&viewportLayoutRef.current==="single"&&cameraPresetRef.current==="perspective"&&
      !clippingPlaneRef.current.enabled&&!clippingSectionsRef.current.some(s=>s.enabled) ? lease() : undefined,
    editable:sketchRectangleEditable,allocateId:()=>uid("rect"),project:rectangleProject,capture:takeSnapshot,publish:publishPatch,
  }) : undefined;
  rectangleRegionStoreRef.current=regionPilot ? createSketchRectangleRegionStore({
    store:documentStore,enabled:()=>regionsStillEnabled()&&viewportInteractionProfile()==="sketchup",
    editable:sketchRectangleEditable,allocateId:()=>uid("rect"),
    project:rectangleProject,
    capture:takeSnapshot,publish:publishPatch,
  }):null;
  // P and its toolbar button share the same picker, not the Rhino command.
  const sketchPull: SketchPullHost = {
    registryScope:()=>exactRegistry.current?.scope,
    hitOwner:source=>sketchPullOwner(exactRegistry.current,sceneMeshesRef.current,source),
    beginExact(viewReady) {
      if(!viewReady || sketchKeysBusy.current || interactiveSessionRef.current) return false;
      if(!__CANONICAL_HANDLES__ || !__CANONICAL_KERNEL__ || isTauriRuntime()) {
        log("info",lang==="zh-CN" ? "本版本精确实体请使用 ExactResize。" : "Use ExactResize for an exact solid in this build.");
        return false;
      }
      return true;
    },
    exactTarget(face,source,viewCurrent) {
      if(!sketchExactBoxTarget(readExact(),face,source))return;
      selectComponents([],face);
      const lease=armSketchExactBoxPull({read:readExact,log,commit},face,source,viewCurrent);
      if(!lease&&subObjectRef.current===face)handleClearSubObject();
      return lease;
    },
    ...(regionPilot ? {
      allowOffset:()=>Boolean(devRectangleRegions&&rectangleRegionStoreRef.current && !interactiveSessionRef.current &&
        !sketchKeysBusy.current && !exactRegistry.current && !documentStore.getSnapshot().cadLineReferences.length),
      rectangleRim(source:TriMeshData) {
        if(!regionsStillEnabled())return;
        const scene=documentStore.getSnapshot();
        if(!scene.sceneMeshes.includes(source)||!sketchRectangleEditable(source)||scene.exactRegistry||scene.cadLineReferences.length)return;
        const owner=scene.sketchRectangleOwners.find(o=>o.meshId===source.id);
        if(owner)return !owner.inset&&!owner.lift&&!owner.divider ? owner.outer.boundary : undefined;
        return documentStore.authoredRectangle(source)?.owner.outer.boundary;
      },
      rectangleRegion:createSketchRectanglePicker({
        supported:source=>regionsStillEnabled()&&(devRectangleRegions||!documentStore.getSnapshot().sketchRectangleOwners.find(o=>o.meshId===source.id)?.inset),
        adapter:()=>rectangleRegionStoreRef.current,divider:lease=>makeDividerEditor.current?.(lease),store:documentStore,profile:viewportInteractionProfile,
        busy:()=>Boolean(sketchKeysBusy.current||interactiveSessionRef.current||wallToolBusy.current),
        editable:sketchRectangleEditable,capture:takeSnapshot,publish:publishPatch,
      }),
    } : {}),
    begin(viewReady) {
      const active=interactiveSessionRef.current;
      const pencilReady=canSketchPullReplace(active);
      if (pencilReady ? contextBusyOutsidePicker || sketchPanelsBusy : sketchKeysBusy.current || active) return;
      if (!viewReady) {
        log("info", lang === "zh-CN" ? "推拉请切换至未裁切的单透视视图。" : "Use an unclipped single Perspective view for Push/Pull.");
        return;
      }
      if (exactRegistry.current && exactRegistry.current.scope!=="mixed") return;
      if (pencilReady) cancelInteractiveSession();
      return armSketchPushPull(() => ({
        profile: viewportInteractionProfile(), session: documentStore.session, revision: documentStore.revision,
        registry: exactRegistry.current, mode: rhinoOptionsRef.current.modelingAids.pushPullMode,
        isOrdinary:source=>sketchPullOwner(exactRegistry.current,sceneMeshesRef.current,source)==="ordinary",
        face: subObjectRef.current, pick: pickedFace.current,
        busy: !!(interactiveSessionRef.current || groupEditCtxRef.current || wallToolBusy.current),
      }), commitFaceEdit);
    },
    select(face, source) {
      if (sketchPullOwner(exactRegistry.current,sceneMeshesRef.current,source)!=="ordinary" ||
          groupsRef.current.some(g => g.ids.includes(source.id)) ||
          editableFaceSource(source.id, readFaceDocument(source.id)) !== source) return false;
      selectComponents([], face);
      return true;
    },
    clear(face) { if (subObjectRef.current === face) handleClearSubObject(); },
  };

  /* ---------------- global Rhino keyboard shortcuts + type-to-command ---------------- */
  const pencilEscapeHeld=useRef(false);
  useEffect(() => {
    let cancelledWallKey = "";
    const onKey = (e: KeyboardEvent) => {
      if (isPlatformFunctionKey(e)) return;
      if (optionsOpen) return;
      const a = actionsRef.current;
      const target = e.target as HTMLElement | null;
      const tag = target?.tagName ?? "";
      const inField =
        tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || target?.isContentEditable === true;
      const key = e.key;

      // A focused field owns its composition. In particular, never re-seed
      // the command bar after it already handled a physical IME keystroke.
      if (e.defaultPrevented || (inField && isCommandImeKey(e))) return;

      const code = e.code || "";
      const keyUpper = key.length === 1 ? key.toUpperCase() : key;
      const codeLetter = /^Key([A-Z])$/.exec(code)?.[1] ?? "";
      const letter = codeLetter || (/^[A-Z]$/.test(keyUpper) ? keyUpper : "");
      const isComma = code === "Comma" || key === ",";
      const isSpace = code === "Space" || key === " " || key === "Spacebar";
      const isEnter = code === "Enter" || code === "NumpadEnter" || key === "Enter";
      const isEscape = code === "Escape" || key === "Escape";
      const isDelete = code === "Delete" || key === "Delete";
      const isBackspace = code === "Backspace" || key === "Backspace";

      if (e.ctrlKey || e.metaKey) {
        /* The CommandBar keeps focus after every command, so object clipboard
           shortcuts must still work from its (usually empty) input line —
           only a real text selection/text makes Ctrl+C/V native. */
        const isCommandInput = (target as HTMLElement | null)?.classList?.contains("command-bar__input") === true;
        const inputEl = isCommandInput ? (target as HTMLInputElement) : null;
        const hasTextSelection =
          !!inputEl &&
          typeof inputEl.selectionStart === "number" &&
          typeof inputEl.selectionEnd === "number" &&
          inputEl.selectionEnd > inputEl.selectionStart;
        const commandLineEmpty = !inputEl || inputEl.value.trim() === "";
        const objectClipboard = !inField || (isCommandInput && commandLineEmpty && !hasTextSelection);
        // Text edits own Undo/Redo. Only an empty command line delegates to the model.
        if (!objectClipboard && (letter === "Z" || letter === "Y")) return;
        if (letter === "Z" && !e.shiftKey) {
          e.preventDefault();
          a.undo();
          return;
        }
        if (letter === "Y" || (letter === "Z" && e.shiftKey)) {
          e.preventDefault();
          a.redo();
          return;
        }
        if (letter === "B") {
          e.preventDefault();
          void a.executeRaw("Build");
          return;
        }
        /* Q-16B: Ctrl+S saves the .tomo3d.json project, Ctrl+O opens the
           project picker (plain, no Shift/Alt — Ctrl+Shift+S stays ZoomSelected). */
        if (letter === "S" && !e.shiftKey && !e.altKey) {
          e.preventDefault();
          void a.executeRaw("Save");
          return;
        }
        if (letter === "O" && !e.shiftKey && !e.altKey) {
          e.preventDefault();
          void a.executeRaw("Open");
          return;
        }
        if (isComma) {
          e.preventDefault();
          void a.executeRaw("Options");
          return;
        }
        if (e.shiftKey && letter === "E") {
          e.preventDefault();
          void a.executeRaw("ZoomExtents");
          return;
        }
        if (e.shiftKey && letter === "S") {
          e.preventDefault();
          void a.executeRaw("ZoomSelected");
          return;
        }
        if (letter === "A") {
          const activeElement = document.activeElement as HTMLElement | null;
          const activeIsEditable =
            document.activeElement instanceof HTMLInputElement ||
            document.activeElement instanceof HTMLTextAreaElement ||
            activeElement?.isContentEditable === true;
          if (activeIsEditable || inField) {
            /* Focus is in a text field: let the browser select its text
               (native Ctrl+A) instead of intercepting it as SelAll. */
            return;
          }
        }
        if (objectClipboard && letter === "A") {
          e.preventDefault();
          void a.executeRaw("SelAll");
          return;
        }
        if (objectClipboard && e.altKey && letter === "H") {
          e.preventDefault();
          void a.executeRaw("Show");
          return;
        }
        if (objectClipboard && letter === "H") {
          e.preventDefault();
          void a.executeRaw("Hide");
          return;
        }
        /* Copy / Paste / Duplicate act on the current viewport selection. */
        if (objectClipboard && letter === "C") {
          e.preventDefault();
          a.copySelection();
          return;
        }
        if (objectClipboard && letter === "V" &&
            (!isCommandInput || clipboardRef.current.meshes.length > 0 || clipboardRef.current.curves.length > 0)) {
          e.preventDefault();
          a.pasteClipboard();
          return;
        }
        if (objectClipboard && letter === "D") {
          e.preventDefault();
          a.duplicateSelection();
          return;
        }
        return;
      }

      if (inField || e.altKey) return;

      // Let native controls and focusable ARIA widgets activate or move focus.
      // Do not preventDefault: e.g. Space clicks a button on keyup. Keep
      // viewport typing, Esc and modifier shortcuts independent.
      const isTab = code === "Tab" || key === "Tab";
      if ((isEnter || isSpace || isTab) && target?.closest?.(
        'button, a[href], summary, [role="button"], [role="link"], [role="switch"], [role="tab"], ' +
        '[role="checkbox"], [role="radio"], [role="option"], [role="slider"], [role="combobox"], ' +
        '[role="menuitem"], [role="menuitemcheckbox"], [role="menuitemradio"]'
      )) return;

      if (target instanceof HTMLCanvasElement && target.dataset.modelViewport === "true" &&
          target === document.activeElement && viewportInteractionProfile() === "sketchup" &&
          !document.querySelector('dialog[open], [aria-modal="true"]:not([hidden])')) {
        const session = interactiveSessionRef.current;
        const drawing = session && !session.componentTransform && !session.facePlane && isSketchViewportTool(session.commandName);
        const action = sketchKey(e, drawing ? "drawing" : sketchKeysBusy.current || session ? "busy" : "idle");
        if (action) {
          e.preventDefault();
          if (action === "cancelDrawing") cancelInteractiveSession();
          else if (action !== "consume" && action !== session?.commandName) {
            if (drawing) cancelInteractiveSession();
            void a.executeRaw(action);
          }
          return;
        }
      }
      if (isTab && subdCagesRef.current.size > 0) {
        e.preventDefault();
        void a.executeRaw("SubDTab");
        return;
      }
      if (isEscape) {
        e.preventDefault();
        // A held Pencil Escape cannot exit the next state or clear saved picks.
        if (e.repeat && (pencilEscapeHeld.current || interactiveSessionRef.current?.sketchPencil)) return;
        if (!e.repeat) pencilEscapeHeld.current=!!interactiveSessionRef.current?.sketchPencil;
        a.escape();
        return;
      }
      if (isEnter || isSpace) {
        e.preventDefault();
        // A held confirm key must not execute a second command after a mode
        // transition. Each action needs a fresh press.
        if (!e.repeat) a.repeatLast();
        return;
      }
      if (isDelete || isBackspace) {
        e.preventDefault();
        // A held key that dismissed the preview must not delete the sources
        // on auto-repeat. A fresh Delete still uses ordinary selection rules.
        const physical = isDelete ? "Delete" : "Backspace";
        if (e.repeat && cancelledWallKey === physical) return;
        cancelledWallKey = exactPreviewCancel(undefined, "MakeHole") ? physical : "";
        if (!cancelledWallKey) a.deleteSmart();
        return;
      }
      /* Forward one physical key to the command bar from the viewport. */
      const typed = commandPhysicalText(e);
      if (/^[A-Za-z0-9_!-]$/.test(typed) || (typed && interactiveSessionRef.current)) {
        e.preventDefault();
        a.focusCommand(typed);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [exactPreviewCancel, cancelInteractiveSession, optionsOpen]);

  /* ---------------- derived render data ---------------- */
  const allMeshesRender = useMemo(() => {
    const deleted = new Set(deletedMeshIds);
    // P-3.5C: the selected Grasshopper battery's live preview glows iconic
    // GH neon green in the 3D viewport (heatmap / vertex-colored meshes keep
    // their scientific palette untouched).
    const resultMeshes = (result?.meshes ?? []).map((m) => {
      if (
        selectedNodeId &&
        m.id.startsWith(`gh-preview::${selectedNodeId}::`) &&
        !m.vertexColors?.length
      ) {
        return { ...m, color: [46, 213, 115] as [number, number, number], opacity: 0.9 };
      }
      return m;
    });
    return [...resultMeshes, ...sceneMeshes].filter((m) => !deleted.has(m.id));
  }, [result, sceneMeshes, deletedMeshIds, selectedNodeId]);

  /* Q-22B: meshes dimmed while a group/block edit is active. */
  const layoutGeometry = useMemo(() => layoutOpen
    ? draftingVisibleGeometry(allMeshesRender, sceneCurves, layers, hiddenMeshIds, hiddenCurveIds) : null,
    [layoutOpen, allMeshesRender, sceneCurves, layers, hiddenMeshIds, hiddenCurveIds]);

  const dimmedMeshIds = useMemo(
    () => computeDimmedIdsForEditMode(allMeshesRender.map((m) => m.id), groupEditCtx),
    [allMeshesRender, groupEditCtx],
  );
  const editingGroupLabel = labelForEditContext(groupEditCtx);

  /* Wave L: SubD cage vertices for the PointsOn overlay. Cage edits always
     replace the scene mesh, so `sceneMeshes` is the invalidation tick. */
  const subdControlPoints = useMemo<Record<string, [number, number, number][]>>(
    () =>
      Object.fromEntries(
        [...subdCagesRef.current.entries()].map(
          ([id, cage]): [string, [number, number, number][]] => [
            id,
            cage.vertices.map((v) => [v[0], v[1], v[2]] as [number, number, number]),
          ],
        ),
      ),
    [sceneMeshes],
  );

  /* Modeling aids with the live Osnap filter set merged in (single source of
     truth lives in `osnapFilters` state above). */
  const aidsWithOsnap = useMemo<ModelState>(
    () => ({ ...aids, osnapFilters }),
    [aids, osnapFilters],
  );

  const pickingGuard=!!chainRef.current && "accept" in chainRef.current;
  const viewportAids = useMemo(
    () => pickingGuard || sketchUpObjectPainting || edgeFilter.session || revolveUI.active || knifeUI.active || loft.active || matchUI.active ? { ...aidsWithOsnap, gumball: false } : aidsWithOsnap,
    [pickingGuard, sketchUpObjectPainting, edgeFilter.session, revolveUI.active, knifeUI.active, loft.active, matchUI.active, aidsWithOsnap],
  );

  // Only the ordinary scene may authorize a Cut. Never infer targets
  // from the viewport's post-filtered display meshes or another preview.
  const interactionProfile = useViewportInteractionProfile();
  useLayoutEffect(()=>{
    const current=localComponentPlacement.current;
    if(!current)return;
    if(interactiveSessionRef.current!==current.mode){
      current.lease.cancel();
      localComponentPlacement.current=null;
    }else if(!current.lease.matches(readLocalComponentWorkspace())){
      cancelInteractiveSession(lang==="zh-CN"?"放置已取消：工程或图层发生变化。":"Placement canceled: project or layer changed.");
    }
  },[activeLayer,cancelInteractiveSession,clippingPlane,clippingSections,documentStore.session,documentStore.revision,groupEditCtx,interactionProfile,
    interactiveSession,lang,readLocalComponentWorkspace]);
  useLayoutEffect(()=>{
    if (interactionProfile!=="sketchup" || !sketchUpTrayOpen) stopSketchUpMaterialPick();
  },[interactionProfile,sketchUpTrayOpen,stopSketchUpMaterialPick]);
  const sketchUpTrayVisible=interactionProfile==="sketchup" && layoutMode!=="blueprint" && sketchUpTrayOpen;
  // Keep the real inspector slot (rail or dock) at its usual width under
  // an unpinned overlay. Visibility removes its controls, not its layout.
  const sketchUpTrayFloating=sketchUpTrayVisible && !sketchUpTrayPinned;
  useLayoutEffect(()=>{
    const lease=sketchUpObjectPaintLease.current;
    if(lease&&(!sketchUpTrayVisible || sketchUpTrayClosedSections.includes("materials") ||
        !sketchUpTrayOpenSections.materials || !canSketchUpObjectPaint() ||
        lease.session!==documentStore.session || lease.revision!==documentStore.revision))stopSketchUpObjectPaint();
  },[canSketchUpObjectPaint,displayMode,clippingPlane,clippingSections,groupEditCtx,interactiveSession,documentStore.session,
    documentStore.revision,sketchUpTrayVisible,sketchUpTrayClosedSections,sketchUpTrayOpenSections,stopSketchUpObjectPaint]);
  const toggleSketchUpTray=(event:React.MouseEvent<HTMLButtonElement>)=>{
    setSketchUpTrayClosedSections([]);
    setSketchUpTrayFocus(event.detail===0);
    setSketchUpTrayOpen(true);
  };
  const closeSketchUpTray=()=>{
    setSketchUpTrayOpen(false);
    requestAnimationFrame(()=>sketchUpTrayTrigger.current?.focus());
  };
  const showSketchUpTraySection=(section:SketchUpTraySection)=>{
    setSketchUpTrayFocus(false);
    setSketchUpTrayClosedSections(previous=>previous.filter(value=>value!==section));
    setSketchUpTrayOpenSections(previous=>({...previous,[section]:true}));
    setSketchUpTrayOpen(true);
  };
  const openSketchUpLegacyDock=(tab:"properties")=>{
    setSketchUpTrayOpen(false);
    setDockTab(tab);
    setRightDockOpen(true);
  };
  const sketchUpMaterialPanelVisible=sketchUpTrayVisible && sketchUpTrayOpenSections.materials &&
    !sketchUpTrayClosedSections.includes("materials");
  const sketchUpMaterialView=useSketchUpMaterialView({
    visible:sketchUpMaterialPanelVisible,
    ids:sketchUpMaterialPanelVisible ? currentSketchUpMaterialIds() : NO_SKETCHUP_MATERIAL_IDS,
    zh:lang==="zh-CN",
    ordinaryOwners:!blockInstancesRef.current.length && !subdCagesRef.current.size && !historyLinksRef.current.size,
    session:documentStore.session,revision:documentStore.revision,
    scene:sceneMeshesRef.current,arch:archPropsMapRef.current,layers:layersRef.current,
    hidden:hiddenMeshIdsRef.current,locked:lockedMeshIdsRef.current,deleted:deletedMeshIdsRef.current,
    readScope:readSketchUpMaterialScope,
  });
  const sketchUpTrayLabel=lang==="zh-CN" ? "打开默认面板" : "Open Default Tray";
  useLayoutEffect(()=>subscribeViewportInteractionTransition(()=>{
    retireWorkspaceInteractionDraft({picker:interactiveSessionRef.current,painting:!!sketchUpObjectPaintLease.current,
      sampling:!!sketchUpMaterialPickLease.current},{
      picker:()=>cancelInteractiveSession(lang==="zh-CN"?"操作习惯已切换，待拾取工具已取消。":"Controls changed. Pending tool canceled.",true),
      painting:stopSketchUpObjectPaint,sampling:stopSketchUpMaterialPick,
    });
    if(chainRef.current) finishChain("cancel");
    if(subDPostSelectRef.current) stopSubDPostSelect();
    closeViewportMenu();
    // Keep existing contexts open. In particular, a child selected within an
    // edit may never become a loose selection because controls changed twice.
    if(groupEditCtxRef.current)sketchupGroupEdit.current=true;
  }),[cancelInteractiveSession,closeViewportMenu,finishChain,lang,stopSketchUpMaterialPick,stopSketchUpObjectPaint,stopSubDPostSelect]);
  useLayoutEffect(() => {
    // Changing navigation in Options does not end an edit or convert a
    // child pick into a top-level selection. Once a context uses SketchUp,
    // it keeps the same safe exit rule until closed.
    if (!groupEditCtx) sketchupGroupEdit.current = false;
    else if (interactionProfile === "sketchup") sketchupGroupEdit.current = true;
  }, [groupEditCtx, interactionProfile]);


  const contextSelection = () => ({ meshIds: selectedMeshIdsRef.current, curveIds: selectedCurveIdsRef.current });
  function openViewportMenu(position: ViewportContextPosition, hit?: FrontHit) {
    if (contextBusy || interactiveSessionRef.current || chainRef.current || subDPostSelectRef.current) return;
    if (interactionProfile !== "sketchup") return setViewportMenu(position);
    if (!hit || hit.kind === "blocked") return;
    let plan: ContextPlan = { kind: "view" };
    if (hit.kind === "picked") {
      const ids = expandSelectionForGroupsAndBlocks([hit.id], groupsRef.current, blockInstancesRef.current, null);
      const meshes = new Set(allMeshesNow().map(m => m.id));
      const curves = new Set(sceneCurvesRef.current.map(c => c.id));
      const meshIds: string[] = [], curveIds: string[] = [];
      for (const id of ids) {
        // Avoid partial group selection, duplicate namespaces and stale render IDs.
        if (meshes.has(id) === curves.has(id)) return;
        if (meshes.has(id)) {
          if (hiddenMeshIdsRef.current.includes(id) || lockedMeshIdsRef.current.includes(id)) return;
          meshIds.push(id);
        } else {
          if (hiddenCurveIdsRef.current.includes(id) || lockedCurveIdsRef.current.includes(id)) return;
          curveIds.push(id);
        }
      }
      plan = planContextTarget({ ...hit, owner: { meshIds, curveIds } }, contextSelection());
      if (plan.kind !== "picked") return;
      if (plan.action === "replace") {
        blueprintFocusRef.current = false;
        selectedMeshIdsRef.current = meshIds;
        selectedCurveIdsRef.current = curveIds;
        setSelectedMeshIds(meshIds);
        setSelectedCurveIds(curveIds);
      }
    }
    setViewportMenu({ ...position, context: { plan, session: documentStore.session, revision: documentStore.revision } });
  }
  const cutPreference = useWallCutPreference();
  const cutBusy = useRef(false);
  cutBusy.current = !!(wallToolBusy.current || transientMesh || edgeFilter.session || clippingPlane.enabled ||
    !viewportAids.gumball || cameraPreset !== "perspective" || viewportLayout !== "single" || turntable || pointsOn);
  const wallCut = useMemo(() => cutPreference.enabled && !exactPreviewActive &&
      !cutBusy.current && selectedCurveIds.length === 1 && !selectedMeshIds.length
    ? prepareCut({read:readWall, busy:()=>cutBusy.current || wallCutPreference() !== cutPreference,commit,zh:lang==="zh-CN"},log) : undefined,
    [cutPreference,prepareCut,readWall,commit,lang,log,exactPreviewActive,cutBusy.current,selectedCurveIds,selectedMeshIds,
      sceneCurves,sceneMeshes,layers,groups,blockInstancesRef.current,result,lockedMeshIds,hiddenMeshIds,lockedCurveIds,hiddenCurveIds,documentStore.revision,documentStore.marker]);

  /* Live rubber-band preview for the active interactive session. */
  const rawSurfaceDrawing=activePrompt?.surfaceDrawing;
  const surfaceDrawing=rawSurfaceDrawing?.current()?rawSurfaceDrawing:undefined;
  const viewportSession=exactDrawing?.session??interactiveSession??surfaceDrawing?.session;
  const interactivePreview=useMemo(()=>{
    if(!viewportSession)return null;
    if(viewportSession.commandName==="ComponentInsert"){
      const pending=localComponentPlacement.current;
      if(pending?.mode!==viewportSession || !pending.lease.matches(readLocalComponentWorkspace()))return null;
      return {curves:[],meshes:[],markers:[hoverPoint],guideLines:pending.lease.guides(hoverPoint),
        dimensionLabel:pending.lease.label,dimensionAnchor:hoverPoint};
    }
    if(surfaceDrawing?.session!==viewportSession)
      return computeInteractivePreview(viewportSession,hoverPoint,allMeshesRender,sceneCurves);
    const constraint=viewportSession.pickConstraint;
    if(constraint.kind!=="surface-distance")return null;
    const distance=surfaceDrawing.height(hoverPoint);
    if(!Number.isFinite(distance)||Math.abs(distance)<1e-7)return null;
    const {rim}=surfaceDrawing, {axis,basePoint}=constraint;
    const top=rim.map(p=>p.map((x,i)=>x+distance*axis[i]!) as Pt);
    if(top.some(p=>!p.every(Number.isFinite)))return null;
    const guideLines=top.flatMap((p,i)=>[{from:rim[i]!,to:p},{from:p,to:top[(i+1)%top.length]!}]);
    return {curves:[],meshes:[],markers:[],guideLines,
      dimensionLabel:formatMeasurement(distance,1,rhinoOptions.units),dimensionAnchor:hoverPoint};
  },[viewportSession,surfaceDrawing,hoverPoint,allMeshesRender,sceneCurves,rhinoOptions.units,readLocalComponentWorkspace]);

  /* ---------------- draggable split pane (Rhino viewport | UE-GH) ---------------- */
  const viewportPaneRef = useRef<HTMLElement | null>(null);
  const blueprintPaneRef = useRef<HTMLElement | null>(null);
  const splitDragRef=useRef<(WorkspaceSplitterPress&{splitter:HTMLDivElement})|null>(null);
  const clearWorkspaceSplitter=useCallback(()=>{
    const drag=splitDragRef.current;
    if(!drag)return null;
    splitDragRef.current=null;
    drag.splitter.classList.remove("is-dragging");
    document.body.classList.remove("split-dragging");
    try{drag.splitter.releasePointerCapture(drag.pointerId);}catch{/* already released */}
    return drag;
  },[]);
  useLayoutEffect(()=>{
    if(!workspaceLayoutLink)return;
    const stop=subscribeViewportInteractionTransition(({after})=>{
      const current=readWorkspaceLayout();
      const drag=clearWorkspaceSplitter();
      const committed=drag?{...current,ratio:drag.initialRatio}:current;
      showWorkspaceLayout(workspaceLayoutLink.activate(after,committed));
    });
    return ()=>{stop();clearWorkspaceSplitter();};
  },[clearWorkspaceSplitter,readWorkspaceLayout,showWorkspaceLayout,workspaceLayoutLink]);
  useLayoutEffect(()=>{
    if(!workspaceLayoutLink||layoutMode==="split")return;
    // Automatic (Open/import/reference/etc.) layout changes can remove the
    // splitter. Discard its unfinished preview, but do not store either change.
    const drag=clearWorkspaceSplitter();
    if(drag)showWorkspaceLayout({...readWorkspaceLayout(),ratio:drag.initialRatio});
  },[clearWorkspaceSplitter,layoutMode,readWorkspaceLayout,showWorkspaceLayout,workspaceLayoutLink]);

  const handleSplitPointerDown = (e: ReactPointerEvent<HTMLDivElement>) => {
    if(workspaceLayoutLink&&(e.button!==0||splitDragRef.current))return;
    e.preventDefault();
    const viewportEl = viewportPaneRef.current;
    const blueprintEl = blueprintPaneRef.current;
    if (!viewportEl || !blueprintEl) return;
    const splitter = e.currentTarget;
    try {
      splitter.setPointerCapture(e.pointerId);
    } catch {
      /* pointer capture is a progressive enhancement */
    }
    const viewportRect = viewportEl.getBoundingClientRect();
    const blueprintRect = blueprintEl.getBoundingClientRect();
    splitDragRef.current = {
      startX: e.clientX,
      startViewportWidth: viewportRect.width,
      totalWidth: viewportRect.width + blueprintRect.width + 4,
      pointerId:e.pointerId,splitter,initialRatio:splitRatioRef.current,
    };
    splitter.classList.add("is-dragging");
    document.body.classList.add("split-dragging");
  };

  const handleSplitPointerMove = (e: ReactPointerEvent<HTMLDivElement>) => {
    const drag = splitDragRef.current;
    if (!drag) return;
    if(workspaceLayoutLink){
      if(drag.pointerId===e.pointerId)showWorkspaceLayout({...readWorkspaceLayout(),ratio:workspaceSplitterRatioAt(drag,e.clientX)});
      return;
    }
    const nextViewportWidth = Math.min(
      Math.max(drag.startViewportWidth + (e.clientX - drag.startX), 300),
      Math.max(360, drag.totalWidth - 360),
    );
    setSplitRatio(Math.min(0.82, Math.max(0.18, nextViewportWidth / drag.totalWidth)));
  };

  const endSplitDrag = (e: ReactPointerEvent<HTMLDivElement>) => {
    const drag=splitDragRef.current;
    if(!drag)return;
    if(workspaceLayoutLink){
      const current=readWorkspaceLayout();
      const release=finishWorkspaceSplitter(drag,e.pointerId,e.clientX,e.type!=="pointerup"||current.mode!=="split");
      if(!release)return;
      clearWorkspaceSplitter();
      const settled={...current,ratio:release.ratio};
      showWorkspaceLayout(release.save?workspaceLayoutLink.commitSplit(settled,release.ratio):settled);
      return;
    }
    splitDragRef.current = null;
    e.currentTarget.classList.remove("is-dragging");
    document.body.classList.remove("split-dragging");
    try {
      e.currentTarget.releasePointerCapture(e.pointerId);
    } catch {
      /* already released */
    }
  };

  const selectedRender = useMemo(
    () => selectedRenderMeshes(allMeshesRender, selectedMeshIds),
    [allMeshesRender, selectedMeshIds],
  );

  /* P-3D: Group/Block summaries for the ArchInspector cards. */
  const courtyardPair = useMemo(() => {
    if (!tomoAIOpen || selectedMeshIds.length || selectedCurveIds.length !== 2 ||
        groupEditCtx || subObjectSelection || nativeSubDSelection.length ||
        selectedCurveIds.some(id => hiddenCurveIds.includes(id) ||
          blockInstancesRef.current.some(b => b.objectIds.includes(id)))) return;
    const pair = sceneCurves.filter(c => c.id && selectedCurveIds.includes(c.id));
    return pair.length === 2 && pair[0].id !== pair[1].id ? pair : undefined;
  }, [tomoAIOpen, selectedMeshIds, selectedCurveIds, groupEditCtx, subObjectSelection,
    nativeSubDSelection, hiddenCurveIds, sceneCurves]);

  const selectedGroupForInspector = useMemo(() => {
    const ids = [...selectedMeshIds, ...selectedCurveIds];
    if (ids.length === 0) return null;
    const primary =
      groups.find((g) => ids.every((id) => g.ids.includes(id))) ??
      groups.find((g) => g.ids.includes(ids[0]));
    return primary ? { name: primary.name, memberCount: primary.ids.length } : null;
  }, [groups, selectedCurveIds, selectedMeshIds]);

  const selectedBlockForInspector = useMemo(() => {
    const ids = [...selectedMeshIds, ...selectedCurveIds];
    if (ids.length === 0) return null;
    const instanceOf = (id: string): string | null => blockObjectMapRef.current.get(id) ?? null;
    const mapped = ids.map(instanceOf).filter((id): id is string => Boolean(id));
    if (mapped.length === 0) return null;
    const primaryId = mapped.every((id) => id === mapped[0]) ? mapped[0] : instanceOf(ids[0]);
    if (!primaryId) return null;
    const inst = blockInstancesRef.current.find((b) => b.id === primaryId);
    if (!inst) return null;
    return {
      name: inst.blockName,
      instanceId: inst.id,
      instanceCount: blockInstancesRef.current.filter((b) => b.blockName === inst.blockName).length,
      memberCount: inst.objectIds.length,
    };
  }, [selectedCurveIds, selectedMeshIds]);

  const handleEnterGroupEditFromInspector = () => {
    if (selectedGroupForInspector) {
      const group = groupsRef.current.find((g) => g.name === selectedGroupForInspector.name);
      if (group) {
        const next: GroupEditContext = { kind: "group", name: group.name, memberIds: [...group.ids] };
        groupEditCtxRef.current = next;
        setGroupEditCtx(next);
        preselectGroupEditMembers(next.memberIds);
        log("result", `Editing ${group.name} - double-click empty space or press Esc to exit.`);
        return;
      }
    }
    if (selectedBlockForInspector) {
      const inst = blockInstancesRef.current.find((b) => b.id === selectedBlockForInspector.instanceId);
      if (inst) {
        const next: GroupEditContext = {
          kind: "block",
          instanceId: inst.id,
          blockName: inst.blockName,
          memberIds: [...inst.objectIds],
        };
        groupEditCtxRef.current = next;
        setGroupEditCtx(next);
        setSelectedMeshIds(inst.objectIds.filter((id) => allMeshesRender.some((m) => m.id === id)));
        setSelectedCurveIds(inst.objectIds.filter((id) => sceneCurves.some((c) => c.id === id)));
        log("result", `Editing ${inst.blockName} - double-click empty space or press Esc to exit.`);
      }
    }
  };

  const viewportHiddenIds = useMemo(
    () => Array.from(new Set([...hiddenMeshIds, ...deletedMeshIds])),
    [hiddenMeshIds, deletedMeshIds],
  );

  const layerInfos = useMemo(() => {
    const map = new Map<string, LayerState & { meshIds: string[]; curveIds: string[] }>();
    for (const l of layers) map.set(l.name, { ...l, meshIds: [], curveIds: [] });
    for (const m of allMeshesRender) {
      const name = m.layer || "Default";
      let info = map.get(name);
      if (!info) {
        info = { name, color: m.color, meshIds: [], curveIds: [] };
        map.set(name, info);
      }
      info.meshIds.push(m.id);
    }
    for (const c of sceneCurves) {
      if (!c.id) continue;
      const name = c.layer || "Default";
      if (!map.has(name)) map.set(name,{name,color:c.color ?? [170,182,194],meshIds:[],curveIds:[]});
      map.get(name)!.curveIds.push(c.id);
    }
    return Array.from(map.values());
  }, [layers, allMeshesRender, sceneCurves]);

  const archPropsMapComplete = useMemo(() => {
    const next: Record<string, ArchObjectProps> = { ...archPropsMap };
    for (const m of allMeshesRender) {
      if (!next[m.id]) next[m.id] = defaultArchProps(m);
    }
    return next;
  }, [archPropsMap, allMeshesRender]);

  const layersForInspector = useMemo(
    () => layerInfos.map(info => ({
      name: info.name, color: rgbCss(info.color), visible: !info.layerHidden, locked: !!info.layerLocked,
    })), [layerInfos],
  );

  const toggleLayerMask = (name: string, only: "visibility" | "lock") => {
    const entry = layersForInspector.find(l => l.name === name);
    if (!entry) return;
    const hide = only === "visibility";
    const members = layerInfos.find(l => l.name === name)!;
    if ((hide ? entry.visible : !entry.locked) &&
        members.meshIds.every(id => (hide ? hiddenMeshIds : lockedMeshIds).includes(id)) &&
        members.curveIds.every(id => (hide ? hiddenCurveIds : lockedCurveIds).includes(id))) {
      log("info", `Layer ${name}: no current members to change. Individual hides and locks are preserved.`);
      return;
    }
    applyLayerStateEntries([{ ...entry, visible: !entry.visible, locked: !entry.locked }], only);
    const action = hide ? (entry.visible ? "hidden" : "shown") : (entry.locked ? "unlocked" : "locked");
    log("result", `Layer ${name}: ${action} for current members only. Individual hides and locks are preserved.`);
  };
  const toggleLayerVisible = (name: string) => toggleLayerMask(name, "visibility");
  const toggleLayerLock = (name: string) => toggleLayerMask(name, "lock");

  const layerObjectCounts = useMemo<Record<string, number>>(
    () => Object.fromEntries(layerInfos.map((info) => [info.name, info.meshIds.length + info.curveIds.length])),
    [layerInfos],
  );

  const selectActiveLayer = (name: string) => {
    const previous = activeLayerRef.current;
    activeLayerRef.current = name;
    setActiveLayer(name);
    if (name === previous) return;
    // This panel change is not a document transaction. Retire the stroke
    // now so a second layer click cannot restore its original layer lease.
    if (interactiveSessionRef.current?.sketchPencil) escapeInteractiveSession();
    const facePlane = interactiveSessionRef.current?.facePlane;
    if (facePlane && !facePlane.current()) {
      cancelInteractiveSession(lang === "zh-CN"
        ? "Polyline OnFace：当前图层已切换，未添加轮廓。请重新选中墙面再开始。"
        : "Polyline OnFace: current layer changed. No outline added. Reselect the wall face to restart.");
    }
  };

  const parseHexColor = (hex: string): [number, number, number] | null => {
    const m = hex.trim().match(/^#([0-9a-f]{6})$/i);
    if (!m) return null;
    const n = Number.parseInt(m[1], 16);
    return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
  };

  const changeLayerColor = (name: string, hex: string) => {
    const color = parseHexColor(hex);
    if (!color) return;
    commit({
      layers: layers.some((l) => l.name === name)
        ? layers.map((l) => (l.name === name ? { ...l, color } : l))
        : [...layers, { name, color }],
    });
  };

  const addLayer = (requestedName?: string) => {
    const taken = new Set(layerInfos.map((l) => l.name));
    let name = (requestedName ?? newLayerName).trim();
    if (!name) {
      let n = 1;
      while (taken.has(`Layer ${n}`)) n += 1;
      name = `Layer ${n}`;
    }
    if (taken.has(name)) {
      log("error", `Layer “${name}” already exists.`);
      return;
    }
    const color = LAYER_PALETTE[layers.length % LAYER_PALETTE.length] as [number, number, number];
    commit({ layers: [...layers, { name, color }], activeLayer: name });
    setNewLayerName("");
    log("result", `Created layer “${name}” and made it current. New objects will land on it.`);
  };

  const deleteLayer = (name: string) => {
    if (name === "Default" || layers.length <= 1 || !layers.some((l) => l.name === name)) return;
    if(refuseRectangleLegacyEdit("Delete layer",sceneMeshesRef.current.filter(mesh=>mesh.layer===name).map(mesh=>mesh.id))) return;
    const hasDefault = layers.some((l) => l.name === "Default");
    const fallbackColor: [number, number, number] = [150, 160, 175];
    const nextLayers = layers.filter((l) => l.name !== name);
    if (!hasDefault) nextLayers.unshift({ name: "Default", color: fallbackColor });
    commit({
      layers: nextLayers,
      activeLayer: activeLayer === name ? "Default" : activeLayer,
      sceneMeshes: sceneMeshes.map((m) => (m.layer === name ? { ...m, layer: "Default" } : m)),
      sceneCurves: sceneCurves.map((c) => (c.layer === name ? { ...c, layer: "Default" } : c)),
    });
    log("result", `Deleted layer “${name}”. Its objects moved to “Default”.`);
  };

  const showAllLayers = () => {
    applyLayerStateEntries(layersForInspector.map(l=>({...l,visible:true})), "visibility");
    log("result", "All layers shown. Individual hides preserved.");
  };

  const unlockAllLayers = () => {
    applyLayerStateEntries(layersForInspector.map(l=>({...l,locked:false})), "lock");
    log("result", "All layers unlocked. Individual locks preserved.");
  };

  /* Q-21B: RhinoLayerPanel layer-state callbacks (dynamic import keeps
     the manager out of the entry chunk). */
  const handleSaveLayerState = (name: string) => {
    void (async () => {
      const mod = await import("./rhino/layerStates");
      const created = mod.createLayerState(name, layerStateEntriesNow());
      const next = mod.saveLayerState(savedLayerStatesRef.current, created);
      savedLayerStatesRef.current = next;
      setSavedLayerStates(next);
      mod.persistLayerStates(next);
      log("result", `Saved layer state "${created.name}" (${created.layers.length} layer(s)).`);
    })();
  };

  const handleRestoreLayerState = (name: string) => {
    void (async () => {
      const mod = await import("./rhino/layerStates");
      const entries = layerStateEntriesNow();
      const state =
        mod.getLayerState(savedLayerStatesRef.current, name) ?? mod.builtInLayerState(name, entries);
      if (!state) {
        log("error", `Layer state "${name}" not found.`);
        return;
      }
      applyLayerStateEntries(mod.restoreLayerState(state, entries));
      log("result", `Restored layer state "${state.name}" (${state.layers.length} layer(s)).`);
    })();
  };

  const handleDeleteLayerState = (name: string) => {
    void (async () => {
      const mod = await import("./rhino/layerStates");
      const next = mod.deleteLayerState(savedLayerStatesRef.current, name);
      savedLayerStatesRef.current = next;
      setSavedLayerStates(next);
      mod.persistLayerStates(next);
      log("result", `Deleted layer state "${name}".`);
    })();
  };

  // Prepare only on right-click. Never retarget a menu to a later selection or document.
  const layerMoveBusy = contextBusy || !!(transientMesh || cadImportModalState || mmbOpen || pickingGuard);
  const layerMoveBusyRef = useRef(layerMoveBusy);
  layerMoveBusyRef.current = layerMoveBusy;
  const prepareLayerMove = useCallback((target:string) => {
    if (layerMoveBusy || chainRef.current || subDPostSelectRef.current) return;
    const {session,revision} = documentStore;
    const meshes = selectedMeshIdsRef.current, curves = selectedCurveIdsRef.current;
    const initial = planLayerMove(target);
    if (!initial.ok || !initial.patch) return;
    return () => {
      if (session !== documentStore.session || revision !== documentStore.revision ||
          selectedMeshIdsRef.current !== meshes || selectedCurveIdsRef.current !== curves ||
          layerMoveBusyRef.current || chainRef.current || subDPostSelectRef.current) return;
      const plan = planLayerMove(target);
      if (!plan.ok || !plan.patch) return;
      commit(plan.patch);
      log("result", lang === "zh-CN" ? `已将 ${plan.count} 个对象移至「${target}」，可一次撤销。`
        : `Moved ${plan.count} object(s) to “${target}”. Undo restores the batch.`);
    };
  }, [layerMoveBusy,documentStore,documentStore.session,documentStore.revision,
      selectedMeshIds,selectedCurveIds,planLayerMove,commit,log,lang]);

  const selectLayerObjects = (name: string) => {
    const info = layerInfos.find((l) => l.name === name);
    if (!info) return;
    const ids = info.meshIds.filter(id => !hiddenMeshIds.includes(id) && !lockedMeshIds.includes(id));
    const curves = info.curveIds.filter(id => !hiddenCurveIds.includes(id) && !lockedCurveIds.includes(id));
    if (!ids.length && !curves.length) {
      log("info", lang === "zh-CN"
        ? `图层“${name}”没有可见且未锁定的对象，已保留原选择。`
        : `No visible, unlocked objects on layer “${name}”. Selection unchanged.`);
      return;
    }
    commit({ selectedMeshIds: ids, selectedCurveIds: curves });
    log("result", `Selected ${ids.length + curves.length} object(s) on layer “${name}”.`);
  };

  const sortedTimings = useMemo(
    () => [...(result?.timings ?? [])].sort((a, b) => b.duration_us - a.duration_us).slice(0, 7),
    [result],
  );
  const nodeKindById = useMemo(() => {
    const m = new Map<string, string>();
    graph.nodes.forEach((n) => m.set(n.id, n.kind));
    return m;
  }, [graph]);

  const dockTabBtn = (tab: DockTab): CSSProperties => ({
    flex: 1,
    padding: "6px 4px",
    border: "none",
    borderBottom: dockTab === tab ? "2px solid var(--accent)" : "2px solid transparent",
    background: dockTab === tab ? "#232b36" : "transparent",
    color: dockTab === tab ? "#bfe3ff" : "var(--text-2)",
    fontSize: 11.5,
    fontWeight: dockTab === tab ? 800 : 600,
  });


  const modelingStatus = (
    <RhinoStatusBar
        language={lang}
        cursorPos={cursorPos}
        units={rhinoOptions.units}
        activeLayer={activeLayer}
        aids={aidsWithOsnap}
        osnapFilters={osnapFilters}
        onToggleOsnapFilter={toggleOsnapFilter}
        selectedCount={selectedRender.length + selectedCurveIds.length}
        totalObjects={allMeshesRender.length + sceneCurves.length}
        lastCommand={lastCommand}
        isTauri={isTauri}
        onToggleAid={toggleAid}
        onGumballModeChange={handleGumballModeChange}
        onToggleSelectionFilter={() => runCommand("SelectionFilter")}
        selectionFilterActive={selectionFilter.enabled}
        selectionFilterOpen={selectionFilterOpen}
        onToggleSunStudy={() => runCommand("Sun")}
        sunStudyActive={sunStudyState.shadows}
        sunStudyOpen={sunStudyOpen}
        onTogglePlugins={() => setPluginManagerOpen((v) => !v)}
        pluginsOpen={pluginManagerOpen}
        enabledPluginCount={enabledPluginCount}
        onRunCommand={runCommand}
        activeViewport={cameraPreset}
        onViewportTabSelect={(preset) => {
          setViewportLayout("single");
          setCameraPreset(preset);
        }}
        viewportLayout={viewportLayout}
        onToggle4View={() => setViewportLayout((v) => (v === "4view" ? "single" : "4view"))}
      />
  );

  const layerPanel = (
    <RhinoLayerPanel
      layers={layersForInspector}
      activeLayer={activeLayer}
      objectCounts={layerObjectCounts}
      language={lang}
      onSelectActiveLayer={selectActiveLayer}
      onToggleVisible={toggleLayerVisible}
      onToggleLocked={toggleLayerLock}
      onChangeColor={changeLayerColor}
      onAddLayer={addLayer}
      onDeleteLayer={deleteLayer}
      onShowAll={showAllLayers}
      onUnlockAll={unlockAllLayers}
      onSelectLayerObjects={selectLayerObjects}
      prepareLayerMove={prepareLayerMove}
      onIsolateLayer={handleIsolateLayer}
      onImportCad={() => cadFileInputRef.current?.click()}
      onExportCad={() => handleExportCad(false, true)}
      layerStates={savedLayerStates}
      onSaveLayerState={handleSaveLayerState}
      onRestoreLayerState={handleRestoreLayerState}
      onDeleteLayerState={handleDeleteLayerState}
    />
  );

  return (
    <div className={interactionProfile === "sketchup" ? "app app--sketchup-chrome" : "app"} style={uiScale !== 1 ? ({ "--tomo-ui-scale": uiScale } as CSSProperties) : undefined}>
      {/* ======================= Rhino 9 native top stack: Menu → Command → Ribbon ======================= */}
      {interactionProfile !== "sketchup" && ribbonTab === "Standard" && !interactiveSession && !activePrompt && <SkipToStandard lang={lang} />}
      <RhinoMenuBar
        blueprintOpen={layoutMode !== "viewport"}
        onToggleBlueprint={() => chooseLayout(layoutMode === "viewport" ? "split" : "viewport")}
        onOpenOptions={() => {
          setOptionsSection(undefined);
          setOptionsOpen(true);
        }}
        onOpenShortcuts={() => setShortcutsOpen(true)}
        onOpenIceHall={openIceHall}
        onOpenReferenceImages={openReferenceImages}
        onRunCommand={runCommand}
        onImportCad={() => cadFileInputRef.current?.click()}
        onExportCad={() => handleExportCad(false)}
        onExportSelectedCad={() => handleExportCad(true)}
        onImportSkp={() => skpFileInputRef.current?.click()}
        onExportSkp={() => void handleExportSkp({ format: "vff" })}
        language={lang}
        profileControl={<ViewportProfileSwitch language={lang} />}
        rightSlot={
          <>
            <span
              className={`runtime-badge runtime-badge--mini${isTauri ? " is-tauri" : " is-browser"}`}
              title={`${isTauri ? "Desktop — commands run in the Rust core via Tauri v2" : "Web — browser preview: lightweight JS evaluator bridge"} · ${status}`}
            >
              <span className="runtime-badge__dot" />
              {isTauri ? "Desktop" : "Web"}
            </span>
            <div className="layout-seg layout-seg--mini" role="group" aria-label="Layout mode">
              {(
                [
                  { id: "split", label: t(lang, "layout.split", "Split") },
                  { id: "viewport", label: "3D" },
                  { id: "blueprint", label: t(lang, "layout.blueprint", "Blueprint") },
                ] as { id: LayoutMode; label: string }[]
              ).map((m) => (
                <button
                  key={m.id}
                  type="button"
                  className={layoutMode === m.id ? "is-active" : ""}
                  onClick={() => chooseWorkspaceLayoutButton(m.id)}
                >
                  {m.label}
                </button>
              ))}
            </div>
            <button
              type="button"
              className="menu-right-btn"
              onClick={() => void doExport("step")}
              title="Export current geometry as STEP AP214"
            >
              <Download size={12} /> STEP
            </button>

            {(displayMode === "rendered" || displayMode === "arctic") && (
              <label
                className="sun-quick-slider sun-quick-slider--mini"
                title={`Sun elevation ${Math.round(rhinoOptions.render.sunElevationDeg)}° — scrub daylight shadows live (full Sun settings: Options → Render & Sun)`}
              >
                <Sun size={12} />
                <span>Sun {Math.round(rhinoOptions.render.sunElevationDeg)}°</span>
                <input
                  type="range"
                  min={2}
                  max={85}
                  step={1}
                  value={rhinoOptions.render.sunElevationDeg}
                  aria-label="Sun elevation degrees"
                  onChange={(e) => {
                    const elevation = Number(e.target.value);
                    setRhinoOptions((prev) =>
                      prev.render.sunElevationDeg === elevation
                        ? prev
                        : { ...prev, render: { ...prev.render, sunElevationDeg: elevation } },
                    );
                  }}
                />
              </label>
            )}
          </>
        }
      />

      {/* ======================= Command line ======================= */}
      <CommandBar
        measurementMode={interactionProfile === "sketchup"}
        logs={logs}
        language={lang}
        activePrompt={activePrompt}
        lastCommand={interactionProfile==="sketchup" && lastCommand==="Line" ? SUPER_LINE : lastCommand}
        focusRequest={focusRequest}
        onExecuteRaw={raw => executeRaw(raw, true)}
        onUpdatePromptOption={updatePromptOption}
        onAcceptPrompt={acceptPrompt}
        onCancelPrompt={cancelPrompt}
        onRepeatLast={() => actionsRef.current.repeatLast()}
        onClearLogs={() => setLogs([])}
        onSubDTabToggle={handleToggleSubDSmooth}
        customAliases={rhinoOptions.customAliases}
        interactiveSession={interactiveSession}
        onInteractiveText={handleInteractiveText}
        onInteractiveOptionClick={handleInteractiveOptionClick}
        onInteractiveCancel={revolveUI.active ? revolveUI.cancel : cancelInteractiveStep}
      />

      {NativeBoxDevPanel && !isTauri && interactionProfile==="rhino" &&
        <Suspense fallback={null}><NativeBoxDevPanel read={readNativeBoxPilot} zh={lang==="zh-CN"} /></Suspense>}

      {/* ======================= Ribbon ======================= */}
      {interactionProfile === "sketchup" ? <SketchupTopToolbar
        language={lang}
        onRunCommand={runCommand}
        osnap={aids.osnap}
        onToggleOsnap={() => toggleAid("osnap")}
        onToggleKinetic={() => setKineticOpen(open => !open)}
        kineticOpen={kineticOpen}
      /> : <RhinoTopToolbar
        activeTab={ribbonTab}
        language={lang}
        onTabChange={setRibbonTab}
        displayMode={displayMode}
        viewportLayout={viewportLayout}
        gumballEnabled={aids.gumball}
        onRunCommand={runCommand}
        onOpenShortcuts={() => setShortcutsOpen(true)}
        onOpenOptions={() => {
          setOptionsSection(undefined);
          setOptionsOpen(true);
        }}
      />}

      {/* Rhino 9 3-bar chrome only (MenuBar → CommandBar → Ribbon above);
          the redundant 4th topbar row was consolidated into RhinoMenuBar's
          rightSlot — Undo/Redo live in the Ribbon + Ctrl+Z/Y, Build in the
          Blueprint header + Ctrl+B. Main body follows directly. */}
      {/* ======================= Main body ======================= */}
      <main
        className="workspace"
        style={{
          position:"relative",
          flex: "1 1 auto",
          minHeight: 0,
          display: "flex",
          flexDirection: "row",
          overflow: "hidden",
        }}
      >
        {interactionProfile === "sketchup" ? layoutMode !== "blueprint" && (
          <SketchupToolStrip
            onProperties={() => openSketchUpLegacyDock("properties")}
            onMaterials={()=>showSketchUpTraySection("materials")}
            onPrepareComponents={prepareLocalComponentMenu}
            paintingObjects={sketchUpObjectPainting}
            onEnvironment={()=>showSketchUpTraySection("environment")}
            onShadows={()=>showSketchUpTraySection("shadows")}
            onSketchPushPull={startSketchPullFromToolbar}
            language={lang}
            activeCommand={interactiveSession?.commandName ?? activePrompt?.spec.name}
            onRunCommand={runCommand}
            onSelect={() => {
              if(sketchUpObjectPaintLease.current){stopSketchUpObjectPaint();return;}
              // Select leaves the Pencil tool; Esc only clears its pending stroke.
              if (interactiveSessionRef.current?.sketchPencil) cancelInteractiveSession();
              else if (interactiveSession || activePrompt) handleEscape();
            }}
            onLayers={() => showSketchUpTraySection("layers")}
          />
        ) : (
          <RhinoLeftSidebar
            activeCommand={interactiveSession?.commandName ?? activePrompt?.spec.name ?? lastCommand}
            language={lang}
            onRunCommand={runCommand}
          />
        )}

        <div className="split-panes">
        {layoutMode !== "blueprint" && (
          <section
            ref={viewportPaneRef}
            className="pane pane--viewport"
            style={{
              position: "relative",
              flex:
                layoutMode === "split"
                  ? `0 0 ${(splitRatio * 100).toFixed(2)}%`
                  : "1 1 0",
              minWidth: 0,
              minHeight: 0,
              display: "flex",
              flexDirection: "column",
            }}
            onMouseDownCapture={() => {
              blueprintFocusRef.current = false;
            }}
          >
            {exactPanel}
            {loft.panel}
            {edgeFilter.panel}
            {revolveUI.panel}
            {knifeUI.panel}
            {matchUI.panel}
            <Suspense fallback={<div style={{ flex: 1, minHeight: 0, display: "grid", placeItems: "center", color: "var(--text-2)" }}>Loading viewport…</div>}>
            <Viewport3D
              cadLineReferences={retainedDxfReady ? cadLineReferences : undefined}
              interactionProfile={interactionProfile}
              sketchPull={sketchPull}
              bindSketchPullViewport={bindSketchPullViewport}
              documentRevision={documentStore.revision}
              readPackedDxfProofLease={packedDxfProofEnabled&&packedDxfProofSession.current===documentStore.session ? ()=>{
                const live=documentStore.session;
                if(packedDxfProofSession.current!==live)return null;
                return packedDxfProofLease(live,sceneCurvesRef.current,hiddenCurveIdsRef.current);
              }:undefined}
              packedMixedDxfSource={mixedPackedDxfEnabled&&mixedDxfProof.current?.session===documentStore.session&&
                mixedDxfProof.current.receipt.curves===sceneCurves ? {
                  receipt:mixedDxfProof.current.receipt,
                  read:()=>{
                    const live=documentStore.session,proof=mixedDxfProof.current,curves=sceneCurvesRef.current;
                    if(!proof||proof.session!==live||proof.receipt.curves!==curves||sceneMeshesRef.current.length||
                        documentStore.getSnapshot().cadLineReferences.length||exactRegistry.current)return null;
                    const ids=hiddenCurveIdsRef.current;
                    if(mixedDxfVisibility.current?.ids!==ids)mixedDxfVisibility.current={ids,hidden:new Set(ids)};
                    return {lease:packedDxfProofLease(live,curves,ids),curves,hiddenIds:mixedDxfVisibility.current.hidden};
                  },
              }:undefined}
              axisLock={sketchAxisLock}
              result={result}
              exactOrigins={previewOrigins ?? renderRegistry?.origins}
              standaloneScene={!groupEditCtx && !groups.length && !blockInstancesRef.current.length &&
                !blockObjectMapRef.current.size && !historyLinksRef.current.size && !subdCagesRef.current.size
                ? sceneMeshes : undefined}
              extraMeshes={exactPreviewScene ?? knifeUI.preview ?? matchUI.preview ?? softCreasePreview ?? (transientMesh ? [...sceneMeshes, transientMesh] : sceneMeshes)}
              extraCurves={sceneCurves}
              referenceImages={referenceImages}
              focusReference={focusReference}
              annotations={annotations}
              displayMode={displayMode}
              cameraPreset={cameraPreset}
              viewportLayout={viewportLayout}
              hiddenMeshIds={viewportHiddenIds}
              hiddenCurveIds={hiddenCurveIds}
              lockedMeshIds={transientMesh ? [...lockedMeshIds, transientMesh.id] : lockedMeshIds}
              lockedCurveIds={lockedCurveIds}
              selectedMeshIds={edgeFilter.session ? (edgeFilter.session.snapshot ? [] : [...edgeFilter.session.cages.keys()]) : selectedMeshIds}
              selectedCurveIds={loft.active ? loft.ids : selectedCurveIds}
              aids={viewportAids}
              wallCut={wallCut}
              cplane={cplane}
              fitSignal={fitSignal}
              importBounds={importFocus?.revision === documentStore.revision ? importFocus.bounds : undefined}
              fitSelectedSignal={fitSelectedSignal}
              onDisplayModeChange={setDisplayMode}
              onCameraPresetChange={setCameraPreset}
              onViewportLayoutChange={setViewportLayout}
              onPickMixedGroup={mmbBusy || pointsOn || softCreasePreview || groupEditCtx ? undefined : handleMixedGroupPick}
              onSelectMeshes={edgeFilter.session ? edgeFilter.pick : revolveUI.active || loft.active ? () => {} : handleSelectMeshes}
              onSampleMeshAppearance={sketchUpTrayVisible
                ? sketchUpObjectPainting?paintSketchUpObject:sketchUpMaterialPicking?sampleSketchUpMaterial:undefined
                : undefined}
              paintingWholeObject={sketchUpObjectPainting}
              onSelectCurves={edgeFilter.session || revolveUI.active ? () => {} : loft.active ? (ids, mode) => loft.select(
                ids.filter(id => !hiddenCurveIds.includes(id) && !lockedCurveIds.includes(id)), mode,
              ) : handleSelectCurves}
              onRepeatLastCommand={edgeFilter.session ? () => advanceEdgeFilter() : revolveUI.active ? revolveUI.advance : knifeUI.active ? knifeUI.advance : matchUI.active ? matchUI.advance : handleRepeatLastFromViewport}
              onOpenViewportMenu={contextBusy ? undefined : openViewportMenu}
              onOpenMmbPopup={handleOpenMmb}
              onCursorMove={setCursorPos}
              onBeginBlockGumball={startBlockGumball}
              blockAxisDeg={groupEditCtx || edgeFilter.session ? undefined : blockObjectAxis(blockInstancesRef.current, selectedMeshIds, selectedCurveIds)}
              onGumballTransform={handleGumballTransform}
              onGumballTransformCurves={handleGumballTransformCurves}
              onGumballModeChange={handleGumballModeChange}
              onGumballExtrude={handleGumballExtrude}
              surfaceExtrude={surfaceExtrude}
              language={lang}
              interactiveSession={revolveUI.session ?? viewportSession}
              interactivePreview={revolveUI.session ? {
                markers: revolveUI.session.pickedPoints, curves: [], meshes: [],
                guideLines: revolveUI.session.pickedPoints.map(from => ({ from, to: hoverPoint, dashed: true })),
              } : interactivePreview}
              onViewportPickPoint={revolveUI.session ? revolveUI.pick : exactDrawing?.pick ?? surfaceDrawing?.pick ?? handleInteractivePoint}
              onViewportHoverPoint={handleInteractiveHover}
              onInteractiveFinish={revolveUI.active ? revolveUI.advance : exactDrawing ? () => exactPreviewCancel() : finishInteractive}
              onInteractiveCancel={revolveUI.active ? revolveUI.cancel : exactDrawing ? () => exactPreviewCancel() : surfaceDrawing ? cancelPrompt : () => cancelInteractiveSession()}
              archPropsMap={archPropsMapComplete}
              options={rhinoOptions}
              subObjectSelection={exactPreviewActive ? null : subObjectSelection}
              subdCages={knifeUI.active ? knifeUI.boxCages : subdCagesRef.current}
              nativeSubDSelection={edgeFilter.session?.marks ?? (knifeUI.active ? knifeUI.marks : matchUI.active ? matchUI.picks ?? [] : nativeSubDSelection)}
              physicalEdgeSelection={exactPreviewActive ? undefined : physicalEdgeSelection}
              onSelectComponentEdges={(exactPreviewActive || edgeFilter.session || knifeUI.active || matchUI.active)
                ? undefined : selectComponentEdges}
              subdSelectionMode={subDSelectionMode}
              subdPostSelectKind={knifeUI.active || matchUI.active ? "edge" : subDPostSelectKind}
              onSelectSubObject={edgeFilter.session ? () => {} : knifeUI.active ? knifeUI.select : matchUI.active ? matchUI.select : handleSelectSubObject}
              onBeginPushPull={startFaceEdit}
              onSubObjectPushPullDrag={commitFaceEdit}
              onBeginFaceCopy={beginSubObjectFaceCopy}
              captureSignal={captureSignal}
              onCapturedImage={handleCapturedImage}
              pointsOn={pointsOn}
              subdControlPoints={subdControlPoints}
              onMoveControlPoint={handleMoveControlPoint}
              clippingPlane={clippingViewIsCurrent ? clippingPlane : undefined}
              onChangeClippingPlane={setClippingPlane}
              clippingSections={clippingViewIsCurrent ? clippingSections : undefined}
              turntable={turntable}
              captureCameraRef={captureCameraRef}
              restoreCameraSignal={restoreCameraSignal}
              analysisOverlays={analysisOverlays}
              sceneLights={sceneLights}
              selectedLightId={selectedLightId}
              selectedAnnotationId={selectedAnnotationId}
              onSelectLight={(id) => {
                setSelectedLightId(id);
                if (id) { cadAnnotationPick.current = null; setSelectedAnnotationId(null); }
              }}
              onSelectAnnotation={(id) => {
                rememberAnnotationPick(annotationsRef.current, id ? [id] : []);
                setSelectedAnnotationId(id);
                if (id) setSelectedLightId(null);
              }}
              onMoveLight={handleMoveLight}
              onMoveAnnotation={handleMoveAnnotation}
              uvMappings={uvMappings}
              mappingWidgetVisible={mappingWidgetVisible}
              smartTrackEnabled={aidsWithOsnap.smartTrack}
              selectionFilter={selectionFilter}
              onImportDroppedFiles={onImportDroppedFiles}
              dimmedMeshIds={dimmedMeshIds}
              editingGroupLabel={editingGroupLabel}
              onDoubleClickMesh={handleDoubleClickMesh}
              onExitGroupEdit={handleExitGroupEdit}
            />
            </Suspense>
            {referencesOpen && (
              <ReferenceImagesPanel
                images={referenceImages}
                activeId={activeReferenceId}
                language={lang}
                onSelect={setActiveReferenceId}
                onAdd={() => referenceFileInputRef.current?.click()}
                onClose={() => setReferencesOpen(false)}
                onChange={image => replaceReferenceImages(referenceImagesRef.current.map(ref => ref.id === image.id ? image : ref))}
                onRemove={id => commit({referenceImages:referenceImagesRef.current.filter(ref => ref.id !== id)})}
                onTrace={image => {
                  if (!image.visible) replaceReferenceImages(referenceImagesRef.current.map(ref => ref.id === image.id ? { ...ref, visible: true } : ref));
                  focusReferenceInView(image);
                  setReferencesOpen(false);
                }}
              />
            )}
            {selectionFilterOpen && (
              <Suspense fallback={null}>
                <SelectionFilterBar
                  filter={selectionFilter}
                  onChange={setSelectionFilter}
                  onClose={() => setSelectionFilterOpen(false)}
                />
              </Suspense>
            )}
            {sunStudyOpen && (
              <Suspense fallback={null}>
                <SunStudyPanel
                  state={sunStudyState}
                  onChange={handleSunStudyChange}
                  onClose={() => applySunStudyCommand("SunOff")}
                  language={lang}
                />
              </Suspense>
            )}
          </section>
        )}

        {layoutMode === "split" && (
          <div
            className="split-handle"
            role="separator"
            aria-orientation="vertical"
            aria-label="Resize Rhino viewport and UE Blueprint panes"
            title="Drag to resize panes · Double-click to reset (68%)"
            onPointerDown={handleSplitPointerDown}
            onPointerMove={handleSplitPointerMove}
            onPointerUp={endSplitDrag}
            onPointerCancel={endSplitDrag}
            onLostPointerCapture={workspaceLayoutLink?endSplitDrag:undefined}
            onDoubleClick={() => setSplitRatio(0.68)}
          >
            <GripVertical size={14} />
          </div>
        )}

        {layoutMode !== "viewport" && (
          <section
            ref={blueprintPaneRef}
            className="pane pane--blueprint"
            style={{
              flex: layoutMode === "split" ? "1 1 0" : "1 1 auto",
              minWidth: 0,
              minHeight: 0,
              display: "flex",
              flexDirection: "column",
              borderLeft: "none",
            }}
            onMouseDownCapture={() => {
              blueprintFocusRef.current = true;
            }}
          >
            <div style={{ flex: "1 1 auto", minHeight: 0, display: "flex", flexDirection: "column" }}>
              <Suspense fallback={null}>
              <BlueprintCanvas
                graph={graph}
                catalog={catalog}
                result={result}
                selectedNodeId={selectedNodeId}
                onSelectedNodeChange={(id) => {
                  setSelectedNodeId(id);
                  if (id) blueprintFocusRef.current = true;
                }}
                onBakeToScene={handleBakeBlueprintToScene}
                onFillCurveSlot={(slot) => {
                  const ids = selectedCurveIdsRef.current;
                  const ambiguous = ids.length === 1 && sceneCurvesRef.current.filter(c => c.id === ids[0]).length > 1;
                  const next = !ambiguous && ids.length === 1 && !selectedMeshIdsRef.current.length
                    ? fillCurveSlot(graphRef.current, slot, resolveSelectedCurves()) : null;
                  if (next) commit({ graph: next });
                  const message = ambiguous
                    ? (lang === "zh-CN" ? "曲线 ID 重复，未复制。" : "Duplicate curve ID. Nothing copied.")
                    : next
                      ? (lang === "zh-CN" ? "已复制场景坐标，未链接外部 Rhino 对象。" : "Scene coordinates copied. No external Rhino link.")
                      : (lang === "zh-CN" ? "请仅选一条可编辑直线或多段线，以及一个无输入连线的空曲线节点。" :
                        "Select one editable line or polyline and one empty curve node without input wires.");
                  log(next ? "result" : "info", message);
                  setStatus(message);
                }}
                onGraphChange={changeGraph}
                onScrubEnd={() => graphRef.endScrub()}
                onCompile={() => {
                  void compileGraph();
                }}
                compiling={compiling}
                autoEval={autoEval}
                onAutoEvalChange={setAutoEval}
                language={lang}
                commentGroups={blueprintCommentGroups}
                onCommentGroupsChange={(groups) => {
                  setBlueprintCommentGroups(groups);
                  pendingCommentGroupsRef.current = groups;
                }}
                onGrasshopperImported={(ghResult) => {
                  void applyGhImportResult(ghResult);
                }}
              />
              </Suspense>
            </div>

            {/* ---------- Diagnostics / Timings ---------- */}
            <div className="diagnostics-bar" style={{ flex: "none" }}>
              <div className="diagnostics-bar__head">
                <span>
                  <button
                    type="button"
                    data-testid="diagnostics-toggle"
                    aria-expanded={diagnosticsExpanded}
                    onClick={() => setDiagnosticsExpanded((v) => !v)}
                    style={{
                      padding: "1px 6px",
                      fontSize: 11,
                      background: "transparent",
                      border: "none",
                      color: "inherit",
                      cursor: "pointer",
                    }}
                  >
                    {diagnosticsExpanded ? "▾" : "▸"}
                  </button>
                  <Activity size={13} /> Diagnostics / Timings
                </span>
                {result && result.diagnostics.length === 0 && <span className="diag-chip">✓ Clean</span>}
                {result ? (
                  <>
                    <span className="diag-chip">
                      <Timer size={11} /> {result.total_duration_ms.toFixed(2)} ms total
                    </span>

                    {result.step_export_path && (
                      <span className="diag-chip diag-chip--path" title={result.step_export_path}>
                        STEP: {result.step_export_path}
                      </span>
                    )}
                  </>
                ) : (
                  <span className="diag-chip">{blankBuildHint ?? "not compiled yet — Ctrl+B"}</span>
                )}
              </div>
              {diagnosticsExpanded && (
              <div className="diagnostics-bar__body">
                <div className="diagnostics-list">
                  {!result && <p className="diag-empty">{blankBuildHint ? blankBuildHint + " · Ctrl+B" : "Press Compile (or Ctrl+B) to evaluate the blueprint."}</p>}
                  {result && result.diagnostics.length === 0 && (
                    <p className="diag-empty diag-empty--ok">
                      <CheckCircle2 size={13} /> No diagnostics — graph evaluated cleanly.
                    </p>
                  )}
                  {(result?.diagnostics ?? []).map((d, i) => {
                    const sev = d.severity.toLowerCase();
                    const isError = sev.includes("error") || sev.includes("fatal");
                    return (
                      <div
                        key={`${d.node_id ?? "diag"}-${i}`}
                        className={`diag-row${isError ? " is-error" : sev.includes("warn") ? " is-warn" : ""}`}
                      >
                        {isError ? <AlertTriangle size={12} /> : <CheckCircle2 size={12} />}
                        <span className="diag-row__sev">{d.severity}</span>
                        {d.node_id && (
                          <span className="diag-row__node" title={d.node_id}>
                            {nodeKindById.get(d.node_id) ?? d.node_id}
                          </span>
                        )}
                        <span className="diag-row__msg">{d.message}</span>
                      </div>
                    );
                  })}
                </div>
                <div className="timings-list">
                  <h4>Slowest nodes</h4>
                  {sortedTimings.length === 0 && <p className="diag-empty">—</p>}
                  {sortedTimings.map((t) => (
                    <div key={t.node_id} className="timing-row">
                      <span className="timing-row__name" title={t.node_id}>
                        {nodeKindById.get(t.node_id) ?? t.node_id}
                      </span>
                      <span className="timing-row__ms">{(t.duration_us / 1000).toFixed(2)} ms</span>
                    </div>
                  ))}
                </div>
              </div>
              )}
            </div>
          </section>
        )}
        </div>

        {/* ======================= Right Dock ======================= */}
        {sketchUpTrayVisible && (
          <Suspense fallback={sketchUpTrayFloating ? null : <div className="su-tray-loading-slot" aria-hidden="true" />}>
            <SketchUpWorkbenchTray language={lang} options={rhinoOptions} tags={{
                layers:layersForInspector,activeLayer,onSelectActiveLayer:selectActiveLayer,onToggleVisible:toggleLayerVisible,
                onToggleLocked:toggleLayerLock,onChangeColor:changeLayerColor,onAddLayer:addLayer,onDeleteLayer:deleteLayer,
                onSelectLayerObjects:selectLayerObjects,onIsolateLayer:handleIsolateLayer,
              }}
              pinned={sketchUpTrayPinned} onPinnedChange={setSketchUpTrayPinned}
              openSections={sketchUpTrayOpenSections} onOpenSectionsChange={setSketchUpTrayOpenSections}
              closedSections={sketchUpTrayClosedSections} onClosedSectionsChange={sections=>setSketchUpTrayClosedSections([...sections])}
              focusOnMount={sketchUpTrayFocus} onClose={closeSketchUpTray} onAutoClose={()=>setSketchUpTrayOpen(false)}
              onEnvironmentChange={changeSketchUpEnvironment}
              material={{
                selectedMaterial:sketchUpMaterialView.selectedMaterial,pickedMaterial:sketchUpPickedMaterial,
                canApply:sketchUpMaterialView.canApply,picking:sketchUpMaterialPicking,
                onPickMaterial:beginSketchUpMaterialPick,onApply:applySketchUpMaterial,onEdit:editSketchUpMaterial,
                objectPainting:sketchUpObjectPainting,onArmObjectPaint:beginSketchUpObjectPaint,onCancelObjectPaint:stopSketchUpObjectPaint,
              }}
              shadow={{
                state:{...sunStudyState,shadows:rhinoOptions.render.shadowsEnabled},
                onChange:handleSunStudyChange,lighting:rhinoOptions.render,onLightingChange:updateSketchUpRender,
                timeZone:rhinoOptions.render.sketchUpTimeOffsetMinutes??0,
                onTimeZoneChange:offset=>Number.isInteger(offset) && Math.abs(offset)<=14*60 &&
                  updateSketchUpRender({sketchUpTimeOffsetMinutes:offset}),
                sunlightFaces:rhinoOptions.render.sketchUpSunForShading===true,
                onSunlightFacesChange:enabled=>updateSketchUpRender({sketchUpSunForShading:enabled}),
              }}
            />
          </Suspense>
        )}
        {(!sketchUpTrayVisible || sketchUpTrayFloating) && (rightDockOpen ? (
          <aside
            className="right-dock"
            aria-label="Rhino dock"
            aria-hidden={sketchUpTrayFloating || undefined}
            style={{
              visibility: sketchUpTrayFloating ? "hidden" : undefined,
              flex: "none",
              width: 260,
              minWidth: 260,
              minHeight: 0,
              display: "flex",
              flexDirection: "column",
              background: "var(--bg-2)",
              borderLeft: "1px solid var(--line)",
            }}
          >
            <div style={{ display: "flex", alignItems: "stretch", borderBottom: "1px solid var(--line)", flex: "none" }}
              onKeyDown={e => {
                // Native tab button keys must not repeat a modeling command or toggle SubD.
                if (!e.ctrlKey && !e.altKey && !e.metaKey &&
                    (e.key === "Enter" || e.key === " " || e.key === "Tab")) e.stopPropagation();
              }}>
              <button type="button" style={dockTabBtn("properties")} onClick={() => setDockTab("properties")}>
                {t(lang, "dock.properties", "Properties")}
              </button>
              <button type="button" style={dockTabBtn("layers")} onClick={() => setDockTab("layers")}>
                <Layers size={12} style={{ verticalAlign: "-2px", marginRight: 4 }} />
                {t(lang, "dock.layers", "Layers")}
              </button>
              <button type="button" style={dockTabBtn("shortcuts")} onClick={() => setDockTab("shortcuts")}>
                {t(lang, "dock.shortcuts", "Shortcuts")}
              </button>
              {interactionProfile==="sketchup" && layoutMode!=="blueprint" && <button type="button"
                aria-label={sketchUpTrayLabel} title={sketchUpTrayLabel}
                onClick={toggleSketchUpTray} ref={sketchUpTrayTrigger}><ChevronLeft size={15}/></button>}
              <button
                type="button"
                title="Collapse dock"
                onClick={() => setRightDockOpen(false)}
                style={{
                  flex: "none",
                  width: 30,
                  display: "grid",
                  placeItems: "center",
                  background: "transparent",
                  border: "none",
                  borderLeft: "1px solid var(--line)",
                  color: "var(--text-2)",
                }}
              >
                <ChevronRight size={15} />
              </button>
            </div>

            <div key={dockTab} className="tomo-dock-scroll" style={{ flex: "1 1 0%", minHeight: 0, overflowY: "auto", overscrollBehavior: "contain", padding: "10px 12px 32px" }}>
              {dockTab === "properties" && (
                <Suspense fallback={null}>
                <ArchInspector
                  language={lang}
                  selectedMeshes={selectedRender}
                  subdCages={subdCagesRef.current}
                  allMeshes={allMeshesRender}
                  subObject={subObjectSelection}
                  allowFacePolyline={!!subObjectSelection && !interactiveSession && !exactRegistry.current &&
                    !clippingPlane.enabled && !groupEditCtx && !!pickedFace.current?.current() &&
                    layers.some(l => l.name === activeLayer && !l.layerHidden && !l.layerLocked)}
                  archPropsMap={archPropsMapComplete}
                  levels={levels}
                  layers={layersForInspector}
                  units={rhinoOptions.units}
                  canUpdateArchProps={canUpdateArchProps}
                  onDefinitionAppearance={previewDefinitionAppearance}
                  onUpdateArchProps={handleUpdateArchProps}
                  onUpdateMeshPbr={handleUpdateMeshPbr}
                  onRenameMesh={handleRenameMesh}
                  onResizeMesh={handleResizeMesh}
                  onAssignLayer={handleAssignLayer}
                  onSubObjectPushPull={(distance, extrudeWalls) => {
                    const sub = subObjectRef.current;
                    if (sub) handleSubObjectPushPull(sub, distance, extrudeWalls);
                  }}
                  onSubObjectInset={handleSubObjectInset}
                  onSubObjectDelete={handleSubObjectDelete}
                  onClearSubObject={handleClearSubObject}
                  onRunCommand={runCommand}
                  selectedGroup={selectedGroupForInspector}
                  selectedBlock={selectedBlockForInspector}
                  groupEditCtx={groupEditCtx}
                  onEnterGroupEdit={handleEnterGroupEditFromInspector}
                  onExitGroupEdit={handleExitGroupEdit}
                />
                </Suspense>
              )}

              {dockTab === "layers" && (
                <Suspense fallback={null}>
                {layerPanel}
                </Suspense>
              )}

              {dockTab === "shortcuts" && (
                <Suspense fallback={null}>
                  <ShortcutsPanel lang={lang} />
                </Suspense>
              )}
            </div>
          </aside>
        ) : (
          <nav className="right-rail" aria-label={lang === "zh-CN" ? "检查器侧栏" : "Rhino inspector rail"}
            aria-hidden={sketchUpTrayFloating || undefined}
            style={{visibility:sketchUpTrayFloating ? "hidden" : undefined}}
            onKeyDown={stopViewportToolKeys}
          >
            {interactionProfile==="sketchup" && layoutMode!=="blueprint" && <button type="button"
              className="right-rail__expand" aria-label={sketchUpTrayLabel} title={sketchUpTrayLabel}
              onClick={toggleSketchUpTray} ref={sketchUpTrayTrigger}><ChevronLeft size={15}/></button>}
            <button
              type="button"
              className={dockTab === "properties" ? "is-active" : ""}
              title={t(lang, "dock.properties", "Properties")}
              aria-label={t(lang, "dock.openProperties", "Open Properties")}
              onClick={() => {
                setDockTab("properties");
                setRightDockOpen(true);
              }}
            >
              <SlidersHorizontal size={16} />
              <span>{t(lang, "dock.propsShort", "Props")}</span>
            </button>
            <button
              type="button"
              className={dockTab === "layers" ? "is-active" : ""}
              title={t(lang, "dock.layers", "Layers")}
              aria-label={t(lang, "dock.openLayers", "Open Layers")}
              onClick={() => {
                setDockTab("layers");
                setRightDockOpen(true);
              }}
            >
              <Layers size={16} />
              <span>{t(lang, "dock.layers", "Layers")}</span>
            </button>
            <button
              type="button"
              className={dockTab === "shortcuts" ? "is-active" : ""}
              title={t(lang, "dock.shortcuts", "Shortcuts")}
              aria-label={t(lang, "dock.openShortcuts", "Open Shortcuts")}
              onClick={() => {
                setDockTab("shortcuts");
                setRightDockOpen(true);
              }}
            >
              <Keyboard size={16} />
              <span>{t(lang, "dock.keysShort", "Keys")}</span>
            </button>
            <button
              type="button"
              className="right-rail__expand"
              title={lang === "zh-CN" ? "展开侧栏（属性、图层、快捷键）" : "Open the Rhino dock (Properties / Layers / Shortcuts)"}
              aria-label={lang === "zh-CN" ? "展开检查器侧栏" : "Expand inspector dock"}
              onClick={() => setRightDockOpen(true)}
            >
              <ChevronLeft size={15} />
            </button>
          </nav>
        ))}
      </main>

      <Suspense fallback={null}>
      <KineticTimeline
        graph={graph}
        onUpdateSlider={handleKineticSliderUpdate}
        open={kineticOpen}
        onToggleOpen={() => setKineticOpen((v) => !v)}
        language={lang}
      />
      </Suspense>

      {/* ======================= Status bar ======================= */}
      {interactionProfile === "sketchup" ? <SketchupStatus language={lang}
        prompt={viewportSession?.sketchPencil && lang==="zh-CN"
          ? viewportSession.pickedPoints.length ? "SuperLine：请选择终点。" : "SuperLine：请选择起点。"
          : viewportSession?.prompt ?? activePrompt?.spec.prompt}
        status={logs[logs.length - 1]?.text}
        measurement={interactivePreview?.dimensionLabel}
        modelAids={modelingStatus}
      /> : modelingStatus}

      {/* ======================= Floating overlays ======================= */}
      {/* Fixed anchor so the absolute-positioned Named Views panel lands
          beside the viewport instead of over the menu/command bar. */}
      <div style={{ position: "fixed", top: 150, right: 0, width: 0, height: 0, zIndex: 60 }}>
        {namedViewsOpen && (
          <Suspense fallback={null}>
            <NamedViewsPopover
              open={namedViewsOpen}
              views={namedViews}
              language={lang}
              onSaveCurrent={handleNamedViewSave}
              onRestore={handleNamedViewRestore}
              onDelete={handleNamedViewDelete}
              onClose={closeNamedViews}
            />
          </Suspense>
        )}
      </div>

      <DeferredPanel open={tomoAIOpen}>
        <TomoAIPanel
          key={aiPanelGeneration.current.key}
          open={tomoAIOpen}
          onClose={() => setTomoAIOpen(false)}
          onRunCommand={runAiCommand}
          isCurrentProject={aiDocumentIsCurrent}
          language={lang}
          promptSignal={tomoAISignal?.session === aiDocumentSession ? tomoAISignal : null}
          courtyardPair={courtyardPair}
          selectedOutline={tomoAIOpen && !selectedMeshIds.length && selectedCurveIds.length === 1
            ? sceneCurves.find(c => c.id === selectedCurveIds[0]) : undefined}
          elevationMeshes={tomoAIOpen && selectedMeshIds.length > 0 &&
            selectedMeshIds.length <= MAX_ELEVATION_MESHES && !selectedCurveIds.length &&
            selectedRender.length === selectedMeshIds.length && !groupEditCtx && !subObjectSelection &&
            !nativeSubDSelection.length && new Set(selectedRender.map(m => m.id)).size === selectedMeshIds.length &&
            selectedRender.every(m => sceneMeshes.includes(m) && !hiddenMeshIds.includes(m.id) &&
              !subdCagesRef.current.has(m.id) && !blockInstancesRef.current.some(b => b.objectIds.includes(m.id)))
            ? selectedRender : undefined}
          eligibleBlock={eligibleAiBlock}
          prepareExactBox={canonicalBoxExperiment ? prepareExactBox : undefined}
          readExactExtrudeSelection={canonicalBoxExperiment ? readAiExactExtrudeSelection : undefined}
          prepareExactExtrusion={canonicalBoxExperiment ? prepareExactExtrusion : undefined}
          exactOnlyPilot={canonicalBoxExperiment}
          prepareMove={prepareAiMove}
          prepareDrawing={prepareAiDrawing}
          drawingSheetReader={automaticSheetReadout ? drawingSheetFiles.reader : undefined}
          measurementCounts={{ meshes: selectedMeshIds.length, curves: selectedCurveIds.length }}
          selectedCount={selectedRender.length + selectedCurveIds.length}
        />
      </DeferredPanel>

      <DeferredPanel open={layoutOpen}>
        <LayoutSheetView
          open={layoutOpen}
          sheet={layoutSheet}
          meshes={layoutGeometry?.meshes ?? []}
          curves={layoutGeometry?.curves ?? []}
          onSheetChange={layoutPanelActions.write}
          onClose={() => layoutPanelActions.show(false)}
        />
      </DeferredPanel>

      {viewportMenu && !contextBusy && (
        <Suspense fallback={null}>
          <ViewportContextMenu
            position={viewportMenu}
            selected={viewportMenu.context ? viewportMenu.context.plan.kind === "picked"
              : !!(selectedMeshIds.length || selectedCurveIds.length)}
            zh={lang === "zh-CN"}
            close={closeViewportMenu}
            run={name => {
              const ctx = viewportMenu.context;
              if (ctx && (ctx.session !== documentStore.session || ctx.revision !== documentStore.revision ||
                  !contextTargetCommands(ctx.plan, contextSelection()).includes(name))) return;
              // A user alias must never turn a read-only view action into a write.
              if (resolveCommandInput(name, rhinoOptionsRef.current.customAliases)?.spec.name === name)
                runCommand(name);
              else log("info", `${name}: command alias conflict.`);
            }}
          />
        </Suspense>
      )}

      {mmbOpen && (
        <Suspense fallback={null}>
          <MiddleMousePopup
            open={mmbOpen}
            language={lang}
            position={mmbPosition}
            pinned={mmbPinned}
            commands={DEFAULT_MMB_COMMANDS}
            logs={logs}
            aliases={rhinoOptions.customAliases}
            busy={mmbBusy}
            onClose={closeMmb}
            onTogglePin={() => setMmbPinned((v) => !v)}
            onRunCommand={runCommand}
            onPositionChange={setMmbPosition}
          />
        </Suspense>
      )}

      {shortcutsOpen && (
        <div
          role="dialog"
          aria-label="Rhino shortcuts and aliases"
          onMouseDown={(e) => {
            if (e.target === e.currentTarget) setShortcutsOpen(false);
          }}
          style={{
            position: "fixed",
            inset: 0,
            background: "rgba(4,6,9,0.62)",
            display: "grid",
            placeItems: "center",
            zIndex: 90,
            padding: 18,
          }}
        >
          <div
            style={{
              width: "min(680px, 96vw)",
              maxHeight: "92dvh",
              display: "flex",
              flexDirection: "column",
              borderRadius: 12,
              border: "1px solid var(--line-strong)",
              background: "linear-gradient(180deg, var(--bg-3), var(--bg-2))",
              boxShadow: "0 26px 70px rgba(0,0,0,0.7)",
              overflow: "hidden",
            }}
          >
            <div
              style={{
                flex: "none",
                display: "flex",
                alignItems: "center",
                gap: 8,
                padding: "10px 12px",
                borderBottom: "1px solid var(--line)",
                fontWeight: 800,
                fontSize: 13,
              }}
            >
              <Keyboard size={15} style={{ color: "var(--amber)" }} />
              Rhino Shortcuts &amp; Command Aliases
              <span style={{ color: "var(--text-3)", fontWeight: 500, fontSize: 11 }}>
                {RHINO_COMMAND_CATALOG.length} commands · Esc closes
              </span>
              <span style={{ flex: 1 }} />
              <button
                type="button"
                title="Close (Esc)"
                onClick={() => setShortcutsOpen(false)}
                style={{
                  display: "grid",
                  placeItems: "center",
                  width: 26,
                  height: 26,
                  borderRadius: 6,
                  border: "1px solid transparent",
                  background: "transparent",
                  color: "var(--text-2)",
                }}
              >
                <X size={15} />
              </button>
            </div>
            <div style={{ overflowY: "auto", padding: "12px 14px 16px" }}>
              <Suspense fallback={null}>
                <ShortcutsPanel lang={lang} />
              </Suspense>
            </div>
          </div>
        </div>
      )}

      {optionsOpen && (
        <RhinoOptionsModal
          open={optionsOpen}
          initialSection={optionsSection}
          options={rhinoOptions}
          onChange={applyRhinoOptionsFromUi}
          onResetDefaults={() => applyRhinoOptionsFromUi(clone(DEFAULT_RHINO_OPTIONS))}
          onClose={() => setOptionsOpen(false)}
        />
      )}

      {/* Wave C-1I: native CAD (.dxf/.dwg) picker + layer-picker dialog. */}
      <input
        ref={cadFileInputRef}
        type="file"
        accept=".dxf,.dwg"
        aria-label="Import CAD .dxf or .dwg file"
        style={{ display: "none" }}
        onChange={(e) => {
          const file = e.target.files?.[0];
          e.target.value = "";
          if (file) void openCadFile(file);
        }}
      />
      {cadImportModalState?.reading ? (
        <div className="cad-reading">
          <span role="status" title={cadImportModalState.fileName}>
            {cadImportModalState.pilot
              ? (lang === "zh-CN" ? "本地 DWG 线条试验 · 正在检查…" : "Local DWG line pilot · Checking…")
              : (lang === "zh-CN" ? "正在解析 DXF…" : "Reading DXF…")} <bdi>{cadImportModalState.fileName}</bdi>
          </span>
          <button
            type="button"
            onKeyDown={stopViewportToolKeys}
            onClick={() => {
              if (cadRead.current === cadImportModalState.reading) closeCadImport();
            }}
          >
            {lang === "zh-CN" ? "取消" : "Cancel"}
          </button>
        </div>
      ) : cadImportModalState && (
        <Suspense fallback={null}>
          <CadImportModal
            open
            fileName={cadImportModalState.fileName}
            parsedDoc={cadImportModalState.parsedDoc}
            conversionProblem={cadImportModalState.conversionProblem}
            readProblem={cadImportModalState.readProblem}
            dwgInfo={cadImportModalState.dwgInfo}
            pilot={cadImportModalState.pilot}
            zh={lang === "zh-CN"}
            onConfirm={handleConfirmCadImport}
            calibration={cadImportModalState.calibration}
            onConfirmCalibrated={cadImportModalState.calibration ? (options,draft)=>void handleConfirmCadImport(options,false,draft) : undefined}
            mixedCalibration={cadImportModalState.mixedCalibration}
            mixedCalibrationBusy={cadImportModalState.mixedCalibrationBusy}
            mixedCalibrationUnavailable={cadImportModalState.mixedCalibrationUnavailable}
            onConfirmMixedCalibrated={cadImportModalState.mixedCalibration ? handleConfirmMixedCadImport : undefined}
            onConfirmReadOnlyReferences={cadImportModalState.retainedSource ? options=>void handleConfirmCadImport(options,true) : undefined}
            readOnlyReferenceBusy={cadImportModalState.retainedBusy}
            readOnlyReferenceProblem={cadImportModalState.retainedProblem}
            onClose={closeCadImport}
          />
        </Suspense>
      )}


      {/* Q-24B: Plug-in Manager (lazy-loaded; PlugInManager command,
          Plugins status-bar chip, or 插件管理器）. */}
      <DeferredPanel open={pluginManagerOpen}>
        <PluginManagerModal
          open={pluginManagerOpen}
          onClose={() => setPluginManagerOpen(false)}
          onRunCommand={(cmd) => runCommand(cmd)}
        />
      </DeferredPanel>

      <input
        ref={referenceFileInputRef}
        type="file"
        accept=".jpg,.jpeg,.png"
        aria-label="Import JPG or PNG reference image"
        style={{ display: "none" }}
        onChange={(e) => {
          const file = e.target.files?.[0];
          e.target.value = "";
          if (file) void importReferenceImage(file);
        }}
      />
      <input
        ref={skpFileInputRef}
        type="file"
        accept=".skp"
        aria-label="Import SketchUp .skp file"
        style={{ display: "none" }}
        onChange={(e) => {
          const file = e.target.files?.[0];
          e.target.value = "";
          if (file) void openSkpFile(file);
        }}
      />
      <input
        ref={fileInputRef}
        type="file"
        accept=".dxf,.dwg,.ply,.obj,.stl,.gltf,.glb,.svg,.off,.3dm,.step,.stp,.iges,.json,.tomo3d.json,.blueprint.json,.gh,.ghx,.jpg,.jpeg,.png,.skp"
        aria-label="Import CAD file, TOMO3D project, or Grasshopper .gh/.ghx file"
        style={{ display: "none" }}
        onChange={(e) => {
          void onImportFile(e);
        }}
      />
      {/* Q-23B: dedicated Grasshopper picker for the ImportGH command */}
      <input
        ref={ghFileInputRef}
        type="file"
        accept=".gh,.ghx"
        aria-label="Import Grasshopper .gh or .ghx file"
        style={{ display: "none" }}
        onChange={(e) => {
          const file = e.target.files?.[0];
          e.target.value = "";
          if (file) void importGrasshopperFile(file);
        }}
      />
      {/* Q-16B: dedicated project picker for Open / Ctrl+O */}
      <input
        ref={projectFileInputRef}
        type="file"
        accept=".tomo3d.json,.blueprint.json,.json"
        aria-label="Open TOMO3D project"
        style={{ display: "none" }}
        onChange={(e) => {
          void onOpenProjectFile(e);
        }}
      />
    </div>
  );
}
