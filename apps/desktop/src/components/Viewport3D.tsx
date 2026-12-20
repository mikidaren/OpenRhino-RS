import { createGumballGestureSession } from "../viewport/gumballGestureSession";
import type { FaceDragState, GumballNumericEntry } from "../viewport/gumballGesturePorts";
import {createGumballFirstPaintGate} from "../viewport/gumballFirstPaint";
import {createGumballShaderWarmup} from "../viewport/gumballShaderWarmup";
import type {ExactCurvePickV2} from "../viewport/kernelReadDisplay";
import type {KernelDisplayPickV2} from "../app/kernelReadProjectionV2";
import {exactPointerScaleFactorV2} from "../viewport/exactInteractionV2";
import { KernelReadDisplay, type KernelViewportBinding, type KernelViewportV2Binding } from "../viewport/kernelReadDisplay";
import { mountViewportGumball, syncGumballGeometry } from "../viewport/viewportGumballController";
import { pickKernelAt, publishMarqueeSelection } from "../viewport/viewportPickController";
import { ViewportHeatmapLegend } from "./ViewportHeatmapLegend";
import { ViewportWholeObjectPaintCue } from "./ViewportWholeObjectPaintCue";
import { ViewportGroupEditCue } from "./ViewportGroupEditCue";
import { ViewportCadReferenceCue } from "./ViewportCadReferenceCue";
import { ViewportPaneTabs } from "./ViewportPaneTabs";
import { ViewportPointHud } from "./ViewportPointHud";
import { ViewportGumballNumericHud } from "./ViewportGumballNumericHud";
import { ViewportGumballFeedback } from "./ViewportGumballFeedback";
import { ViewportClippingHud } from "./ViewportClippingHud";
import { ViewportChrome } from "./ViewportChrome";
import { ViewportDropOverlay } from "./ViewportDropOverlay";
import { useViewportFileDrop } from "./useViewportFileDrop";
import { committedWorldFitBounds } from "../viewport/committedWorldFitBounds";
import { buildKernelViewportResidentV2 } from "../app/kernelViewportV2";
import { isPlatformFunctionKey } from "../app/platformKeys";
import type { Pt } from "../core/geometry/math";
import { createCadReferenceRenderOwner, type CadReferenceRenderState } from "../viewport/cadReferenceRenderOwner";
import type { RetainedDxfAssets } from "../cad/retainedDxfArchive";
import { axisForKey, wantsSketchInferenceShift, wantsSketchReferenceKey, canLockAxis, worldAxisPoint, validAxisPreview, type WorldAxis, type SketchAxisLock } from "../viewport/sketchAxis";
import { findPencilAuthoredOccurrence, inferPencilReference, pointOnPencilReference, PENCIL_REFERENCE_COLOR, type PencilReferenceEdge } from "../viewport/sketchPencilReference";
import { inferSketchPencilAxis, pencilAxisGridPoint, PENCIL_AXIS_COLORS, visibleSketchAxisPoint } from "../viewport/sketchPencilAxis";
import { PointerOwner } from "../viewport/pointerOwner";
import { isCurrentViewportGesture, subscribeViewportInteractionTransition, viewportInteractionGeneration, viewportInteractionProfile } from "../rhino/interactionPreference";
import { createWorkspaceGroupClickSeries } from "../rhino/workspaceInteractionDraft";
import type { FaceCopyGripLease } from "../viewport/faceCopyGrip";
import { type SurfaceExtrudeHost, type SurfaceExtrudeLease } from "../viewport/surfaceExtrude";
import { canSketchPullReplace } from "../viewport/sketchKeys";
import { createRectangleRegionPickReceipts } from "../viewport/rectangleRegionPickReceipt";
import { pickRectanglePencilRim } from "../viewport/rectanglePencilRim";
import { installSketchPull, type SketchPullHost } from "../viewport/sketchPullInput";
import type { SubDCage } from "../core/geometry/subd";
import { formatMeasurement, parseModelLength } from "../core/measurement";
import { LineMaterial } from "three/examples/jsm/lines/LineMaterial.js";
import type { PushPullEdit } from "../app/rhino/pushPullEdit";
import { createDenseOrbitPass } from "../viewport/denseOrbit";
import { createSunOrbitReuse } from "../viewport/sunOrbit";
import { createPreviewOrbitPass } from "../viewport/previewOrbitPass";
import { createSettledLodGate } from "../viewport/settledLod";
import { createCameraSettledCheck } from "../viewport/settledCamera";
import { createQuadFrameGate } from "../viewport/quadFrameGate";
import { ExactMeshPass } from "../viewport/exactMeshPass";
import { MultiViewModel } from "../viewport/multiViewModel";
import { createReferencePlanes, referenceBox } from "../viewport/referencePlanes";
import type { ReferenceImage } from "../core/referenceImage";
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type MutableRefObject } from "react";
import * as THREE from "three";
import { isSoftwareRenderer } from "../viewport/softwareRenderer";
import type {
  ArchObjectProps,
  CameraPreset,
  CurveData,
  DisplayMode,
  EvaluationResult,
  GumballMode,
  GumballTransformDelta,
  InteractivePreview,
  InteractiveSessionState, InteractiveViewportPointSource,
  ModelingAids,
  RhinoOptionsState,
  SnapHit,
  SubObjectSelection,
  SubDSelectionMode,
  SubObjectKind,
  TriMeshData,
  ViewportLayout
} from "../types/blueprint";
import { DEFAULT_RHINO_OPTIONS, extractCoplanarFaceRegion } from "../rhino/arch";
import {
  CAMERA_PRESETS,
  
  FOUR_PRESETS,
  LIGHT_BACKDROP_MODES,
  disposeObject,
  finiteOr,
} from "../viewport/constants";
import { buildCPlaneGrid, buildGroundShadowCatcher, buildOriginAxes } from "../viewport/grid";
import { WORLD_TOP_CPLANE, cplaneZAxis, sameCPlane } from "../viewport/cplane";
import type { CPlaneState } from "../viewport/cplane";
import {
  extractCoplanarFaceRegionFallback
} from "../viewport/subObject";
import {
  
  
  computeInteractivePoint as computeInteractivePointCore, pointerOrtho,
  OSNAP_ORDER,osnapFilterEnabled,
  paneRectForLayout,
  projectToContainer
} from "../viewport/osnap";
import { pickFacePlane } from "../viewport/pickFacePlane";
import {PackedMixedCadHost,type MixedCadHostAuthority} from "../viewport/packedMixedCadHost";
import type {PackedMixedDxfReceipt} from "../cad/packedMixedDxfReceipt";
import { PackedCadSnapLifecycle,type PackedCadSnapScope } from "../viewport/packedCadSnapLifecycle";
import type { PackedViewportCadLease } from "../viewport/packedCadViewportProof";
import type { PackedSnapLease } from "../viewport/packedEndMidSnap";
import type { PaneRect, SnapCandidate, SnapSegment } from "../viewport/osnap";
import type { GumballSnapshot } from "../viewport/gumball";
import type { RhinoGumball } from "../viewport/rhinoGumball";
import { useGumballSettings } from "../viewport/gumballSettings";
import {
  
  selectionUpdater,
} from "../viewport/materials";
import {
  syncModelGeometry,
  syncAnalysisOverlays,
  syncSceneLights,
  syncOsnapCandidates,
  syncClippingOverlays,
  syncControlPointsOverlay,
  syncInteractivePreview,
  syncLightingAndEnvironment,
  syncSubObjectHighlights
} from "../viewport/sceneSync";
import type { CurveRecord, MeshRecord } from "../viewport/materials";
import { CurveDisplayPrefix, type CurveDisplayInput } from "../viewport/curveDisplayPrefix";
import {  idleCurveSelectionStamp } from "../viewport/idleCurveSelection";
import type { SceneLight } from "../viewport/lights";
import type { UvMappingMode } from "../viewport/uvMapping";
import { DraftingLayer } from "../viewport/draftingLayer";
import { annotationAnchorPosition } from "../viewport/drafting";
import type { DraftingAnnotation } from "../viewport/drafting";
import {
  applySceneLodAndCulling,
  createVolumetricCloudDome,
  loadGraphicsQuality,
  cloudDriftSpeed
} from "../viewport/graphicsQuality";
import type {
  GraphicsQualitySettings,
  VolumetricCloudDome
} from "../viewport/graphicsQuality";
import {
  DEFAULT_ANALYSIS_OVERLAYS
} from "../viewport/analysisModes";
import type { AnalysisOverlayState } from "../viewport/analysisModes";
import {
  clientToPaneNdc,
  applyPaneMouseProfile,
  createPaneCameras,
  dollyPaneByDragDelta,
  fitCameraToBounds,
  syncPaneCameraSizes
} from "../viewport/cameraController";
import type { PaneState } from "../viewport/cameraController";
import {
  containerSize as fitContainerSize,
  paneRectForPreset as fitPaneRectForPreset,
  paneAtClient as fitPaneAtClient,
  ndcForClient as fitNdcForClient,
  syncCameraSizes as fitSyncCameraSizes,
  computeModelBox as fitComputeModelBox,
  computeSelectedBox as fitComputeSelectedBox,
  fitPaneToBox as fitSinglePaneToBox,
  fitPanes as fitAllPanesToBox,
  fitAllPanes as fitModelPanes,
  fitSelectedPanes as fitSelectionPanes
} from "../viewport/cameraFitting";
import {
  modelRayAt as pickModelRayAt,
  contextHitAt as pickContextHitAt,
  pickMeshAndCurveAt as pickMeshCurve,
  pickCameraKey as getPickCameraKey,
  pickLightOrAnnotationAt as pickLightAnnotation,
  pickGripAt as pickControlGrip,
  pickSubDControl as pickSubDComponent,
  frontRectangleRegionAt as pickFrontRectangleRegion,
  curveCoversRectangleRim as checkCurveCoversRectangleRim,
  pickSubObjectAt as pickSubObject,
  pickComponentEdges as pickComponentEdgeSet,
  singlePhysicalEdge as pickSinglePhysicalEdge,
  type ViewportPickHost
} from "../viewport/viewportPicking";
import { isSubObjectPick, selectionMode, sketchUpSelectModifier } from "../viewport/selectionGesture";
import { frontContextHit, type FrontHit } from "../viewport/frontContextHit";
import { meshPickTargets, curvePickTargets } from "../viewport/objectPickTargets";
import { admitsCadPilotGpu } from "../viewport/cadPilotGpu";
import { loadCadPilotSlot, newCadPilotSlot, releaseCadPilotSlot, type CadPilotSlot } from "../viewport/cadPilotSlot";
import { viewportRightAction, type ViewportContextPosition } from "../viewport/viewportContext";
import { pickViewKey } from "../viewport/navigationPick";
import { isOrbitDrag, opensMiddlePopup, shouldCtrlDolly, type InteractionProfile } from "../viewport/interactionProfile";
import { orthoCurvePickRadius } from "../viewport/curvePickRadius";
import { sketchUpTrayBackground } from "../viewport/sketchUpTrayAppearance";
import {
  computeMarqueeCurveSelection as computeMarqueeCurveSelectionCore,
  computeMarqueeMeshSelection,
  marqueeEdgeTest
} from "../viewport/marqueeSelect";
import { paintMarqueeOverlay } from "../viewport/marqueeOverlay";
import { createMarqueeSkyClock } from "../viewport/marqueeSkyClock";
import type { MarqueeState, PhysicalEdgePick } from "../viewport/marqueeSelect";
import { physicalSubObjectEdges } from "../viewport/physicalSubObjectEdges";
import {
  GRIP_ACTIVE_COLOR,
  GRIP_COLOR,
  
  
  makeThreeClippingPlane
} from "../viewport/controlPoints";
import type { ClippingPlaneConfig, ControlPointHandle } from "../viewport/controlPoints";
import type { ClippingSectionState } from "../viewport/rhino8";
import { createViewportSmartTrack } from "../viewport/viewportSmartTrack";
import { queryViewportOsnap } from "../viewport/viewportOsnapQuery";
import {
  bakeProceduralStudioEnvironment,
  shouldUseStudioEnvironment
} from "../viewport/studioEnv";
import type { SelectionFilterState } from "./SelectionFilterBar";

/*
 * Canonical `passesSelectionFilter` lives in `./SelectionFilterBar`
 * (which App lazy-loads); it is mirrored here function-for-function so
 * this always-loaded chunk does not statically import the dock module
 * (that would defeat the lazy chunk and trip a Vite warning).
 */
export function passesSelectionFilter(
  kind: string,
  filter: SelectionFilterState | null | undefined,
): boolean {
  if (!filter || !filter.enabled) return true;
  const k = kind.trim().toLowerCase().replace(/[\s_]+/g, "-");
  if (k === "curve" || k === "curves") return filter.curves !== false;
  if (k === "surface" || k === "surfaces" || k === "srf" || k === "solid" || k === "brep" || k === "nurbs") {
    return filter.surfaces !== false;
  }
  if (k === "subd") return filter.subd !== false;
  if (k === "mesh" || k === "meshes") return filter.meshes !== false;
  if (
    k === "annotation" || k === "annotations" || k === "dimension" ||
    k === "dimensions" || k === "text" || k === "leader" || k === "hatch"
  ) {
    return filter.annotations !== false;
  }
  if (k === "light" || k === "lights") return filter.lights !== false;
  if (
    k === "subobject" || k === "subobjects" || k === "sub-object" ||
    k === "sub-objects" || k === "point" || k === "grip" || k === "face"
  ) {
    return filter.subObjects !== false;
  }
  return true;
}
export { isSupportedCadFilename } from "../viewport/studioEnv";

/* ------------------------------------------------------------------ */
/* Contract props (rhino-ui-contract.md section 6)                     */
/* ------------------------------------------------------------------ */
export type ExactMarqueeSelectionV2 = Readonly<{bodies:readonly KernelDisplayPickV2[];curves:readonly ExactCurvePickV2[]}>;
export interface Viewport3DProps {
  exactBodyIdV2?:string;
  exactMarqueeSelectionV2?:ExactMarqueeSelectionV2;
  onBeginExactGumballV2?:(bodyId:string)=>((delta:GumballTransformDelta)=>boolean)|undefined;
  onExactMarquee?:(hits:ExactMarqueeSelectionV2, mode:"replace"|"add"|"toggle"|"remove")=>void;
  kernelRead?:KernelViewportBinding;
  kernelViewportV2?:KernelViewportV2Binding;
  exactSolidPreviewV2?:Readonly<{cache:import("../app/kernelReadProjectionV2").KernelRenderCacheV2;rendered:()=>void}>;
  exactSelectionV2?: import("../app/kernelReadProjectionV2").KernelDisplayPickV2;
  interactionProfile?: InteractionProfile;
  sketchPull?: SketchPullHost;
  bindSketchPullViewport?: (start: (() => void) | null) => void;
  documentRevision?: number;
  readPackedDxfProofLease?:()=>PackedViewportCadLease|null;
  packedMixedDxfSource?:{receipt:PackedMixedDxfReceipt;read:()=>MixedCadHostAuthority|null};
  axisLock: MutableRefObject<SketchAxisLock | null>;
  wallCut?: import("../app/rhino/wallHole").WallCut;
  result: EvaluationResult | null;
  // Exact authored array only in documents free of block, group, history and SubD owners.
  exactOrigins?: ReadonlyMap<string,[number,number,number]>;
  /** Validated read-only assets; intentionally outside authored model records. */
  cadLineReferences?: RetainedDxfAssets;
  standaloneScene?: readonly TriMeshData[];
  extraMeshes?: TriMeshData[];
  extraCurves?: CurveData[];
  referenceImages?: readonly ReferenceImage[];
  focusReference?: { seq: number; image: ReferenceImage };
  displayMode: DisplayMode;
  cameraPreset: CameraPreset;
  viewportLayout: ViewportLayout;
  hiddenMeshIds?: string[];
  lockedMeshIds?: string[];
  selectedMeshIds?: string[];
  selectedCurveIds?: string[];
  hiddenCurveIds?: string[];
  lockedCurveIds?: string[];
  aids: ModelingAids;
  /* Active construction plane: grid orientation, cursor picking plane. */
  cplane?: CPlaneState;
  fitSignal?: number;
  importBounds?: import("../cad/importArrival").ImportBounds;
  fitSelectedSignal?: number;
  onDisplayModeChange?: (mode: DisplayMode) => void;
  onCameraPresetChange?: (preset: CameraPreset) => void;
  onViewportLayoutChange?: (layout: ViewportLayout) => void;
  onPickMixedGroup?: (id: string, mode: "replace" | "add" | "toggle" | "remove") => boolean;
  onSampleMeshAppearance?: (id: string | null) => void;
  paintingWholeObject?: boolean;
  onSelectMeshes?: (ids: string[], mode: "replace" | "add" | "toggle" | "remove") => void;
  onSelectCurves?: (ids: string[], mode: "replace" | "add" | "toggle" | "remove") => void;
  onRepeatLastCommand?: () => void;
  onOpenViewportMenu?: (position:ViewportContextPosition, hit?:FrontHit) => void;
  onOpenMmbPopup?: (pos: { x: number; y: number }) => void;
  onCursorMove?: (pos: [number, number, number]) => void;
  blockAxisDeg?: number;
  onBeginBlockGumball?: (ids:string[])=>((delta:GumballTransformDelta)=>boolean|undefined)|undefined;
  onGumballTransform?: (ids: string[], delta: GumballTransformDelta) => void;
  onGumballTransformCurves?: (ids: string[], delta: GumballTransformDelta) => void;
  onGumballModeChange?: (mode: GumballMode) => void;
  /* U1c: Rhino Gumball extrude-dot commit (curve / planar surface extrusion
     along the gumball +Z/normal axis; wired by App in U1e). */
  onGumballExtrude?: (distance: number, axis: [number, number, number]) => void;
  surfaceExtrude?: SurfaceExtrudeHost | null;
  language?: "en" | "zh-CN";
  interactiveSession?: InteractiveSessionState | null;
  interactivePreview?: InteractivePreview | null;
  onViewportPickPoint?: (point: [number, number, number], snap: SnapHit | null, curveId?: string, source?:InteractiveViewportPointSource) => void;
  onViewportHoverPoint?: (point: [number, number, number], snap: SnapHit | null) => void;
  onInteractiveFinish?: () => void;
  onInteractiveCancel?: () => void;
  /* Phase 4: architectural props, live Rhino options, sub-objects, capture */
  archPropsMap?: Record<string, ArchObjectProps>;
  options?: RhinoOptionsState;
  subObjectSelection?: SubObjectSelection | null;
  subdCages?: ReadonlyMap<string, SubDCage>;
  nativeSubDSelection?: readonly SubObjectSelection[];
  physicalEdgeSelection?: readonly PhysicalEdgePick[];
  onSelectComponentEdges?: (physical: PhysicalEdgePick[], subd: SubObjectSelection[]) => void;
  subdSelectionMode?: SubDSelectionMode;
  subdPostSelectKind?: SubObjectKind | null;
  onSelectSubObject?: (sub: SubObjectSelection | null, subtract?: boolean, ctrl?: boolean) => void;
  onBeginPushPull?: (sub: SubObjectSelection, extrude: boolean, hit: TriMeshData) => PushPullEdit | undefined;
  onBeginFaceCopy?: (face: SubObjectSelection, source: TriMeshData) => FaceCopyGripLease | null;
  onSubObjectPushPullDrag?: (edit: PushPullEdit, distance: number, extrudeWalls: boolean) => void;
  captureSignal?: number;
  onCapturedImage?: (dataUrl: string) => void;
  /* Wave L3: Rhino 9 `PointsOn` grips, live `ClippingPlane` cut, `Turntable` */
  pointsOn?: boolean;
  subdControlPoints?: Record<string, [number, number, number][]>;
  onMoveControlPoint?: (targetKind: "curve" | "subd", targetId: string, pointIndex: number, pos: [number, number, number], firstMove?: boolean) => void;
  clippingPlane?: ClippingPlaneConfig;
  onChangeClippingPlane?: (next: ClippingPlaneConfig) => void;
  /* Wave R8-1B: Rhino 8 named clipping sections (+ live linked drawings) */
  clippingSections?: ClippingSectionState[];
  turntable?: boolean;
  /* Wave P: Rhino 9 `NamedView` camera bookmark capture/restore bridge */
  captureCameraRef?: MutableRefObject<(() => { position: [number, number, number]; target: [number, number, number] } | null) | null>;
  restoreCameraSignal?: { seq: number; position: [number, number, number]; target: [number, number, number] } | null;
  /* Wave R6-4c: CurvatureGraph / Dir / ShowEdges analysis overlays */
  analysisOverlays?: AnalysisOverlayState;
  /* Wave R6-6B1: Rhino 6 scene lights + UV texture mapping */
  sceneLights?: SceneLight[];
  selectedLightId?: string | null;
  selectedAnnotationId?: string | null;
  onSelectLight?: (lightId: string | null) => void;
  onSelectAnnotation?: (annotationId: string | null) => void;
  onMoveLight?: (lightId: string, delta: [number, number, number]) => void;
  onMoveAnnotation?: (annotationId: string, delta: [number, number, number]) => void;
  uvMappings?: Record<string, UvMappingMode>;
  mappingWidgetVisible?: boolean;
  /** Drafting annotations (dimensions, leaders, text, hatch, ...) rendered over the model. */
  annotations?: DraftingAnnotation[];
  /* Q-9B: live Rhino 9 SmartTrack 3D guides. Defaults to `aids.smartTrack`
     when omitted; App passes the status-bar toggle state explicitly. */
  smartTrackEnabled?: boolean;
  /* Q-13B: Rhino 9 Selection Filter — when enabled, click/marquee picking
     only returns object kinds whose toggle is on. Omitted = unrestricted. */
  selectionFilter?: SelectionFilterState;
  /* Q-10B: files dropped on the viewport (9 CAD formats, pre-filtered by
     Viewport3D); App routes them through the lazy cadIoImport importer. */
  onImportDroppedFiles?: (files: File[], originalCount?: number) => void | Promise<void>;
  /* Q-22B: group/block double-click edit — hit id (or null for empty
     space) on canvas dblclick, meshes dimmed outside the edit context,
     and the top-center "Editing <label>" pill. */
  onDoubleClickMesh?: (hitMeshId: string | null) => void;
  dimmedMeshIds?: string[];
  editingGroupLabel?: string | null;
  onExitGroupEdit?: () => void;
}
interface DownInfo {
  kernelViewAtDown?:KernelViewportBinding["view"];
  exactViewAtDown?:KernelViewportV2Binding["view"];
  appearanceSample?: (id:string|null) => void;
  interactionProfile: InteractionProfile;
  interactionGeneration:number;
  sessionAtDown: InteractiveSessionState | null;
  button: number;
  navigationDragged: boolean;
  contextStart?: number;
  orbitRecords?: MeshRecord[];
  /** Trusted plain Top mouse navigation; never an editing/Gumball receipt. */
  selectedCadTopPan?: true;
  sunOrbitInterrupted?: true;
  startX: number;
  startY: number;
  relX: number;
  relY: number;
  pane: CameraPreset;
  shiftKey: boolean;
  ctrlKey: boolean;
  ctrlShift: boolean;
  edgeRecords?: MeshRecord[];
  selectionCtrlKey: boolean;
  startedOnGumball: boolean;
  startedOnMeshId: string | null;
  startedOnCurveId: string | null;
  startedOnEmpty: boolean;
  marquee: boolean;
  domOnlyMarquee?: true;
  interactive: boolean;
  packedProofAtDown?:PackedSnapLease;
  facePlane?: InteractiveSessionState["facePlane"];
  startedOnGrip?: boolean;
  pickedMeshDistance?: number;
  pickedCurveDistance?: number;
  /* Snapshot of every input pickMeshAndCurveAt reads, so the pointerup
     click pick may reuse the pointerdown result only when nothing that
     could change the hit has changed (exact pixel + camera + records). */
  pickReuse?: {
    records: MeshRecord[];
    pickCurves: THREE.Object3D[];
    locked: string[];
    lockedCurves: string[];
    filter: SelectionFilterState | undefined;
    renderToken: object;
    cameraKey: string;
  };
}

/* ================================================================== */
/* Viewport3D                                                          */
/* ================================================================== */
const EMPTY: never[] = [];
const CAD_DISPLAY_PILOT=import.meta.env.VITE_TOMO3D_CAD_DISPLAY_PILOT==="1";
const cadPilotByRenderer=CAD_DISPLAY_PILOT?new WeakMap<THREE.WebGLRenderer,CadPilotSlot>():undefined;

export default function Viewport3D({
  kernelRead, kernelViewportV2, exactSolidPreviewV2, exactSelectionV2, exactMarqueeSelectionV2, exactBodyIdV2, onBeginExactGumballV2, onExactMarquee,
  result,
  standaloneScene,
  exactOrigins,
  cadLineReferences,
  extraMeshes = EMPTY,
  extraCurves = EMPTY,
  displayMode,
  cameraPreset,
  viewportLayout,
  hiddenMeshIds = EMPTY,
  lockedMeshIds = EMPTY,
  selectedMeshIds = EMPTY,
  selectedCurveIds = EMPTY,
  hiddenCurveIds = EMPTY,
  lockedCurveIds = EMPTY,
  aids,
  cplane = WORLD_TOP_CPLANE,
  fitSignal = 0,
  referenceImages,
  focusReference,
  importBounds,
  fitSelectedSignal = 0,
  onDisplayModeChange,
  onCameraPresetChange,
  onViewportLayoutChange,
  onPickMixedGroup,
  onSampleMeshAppearance,
  paintingWholeObject=false,
  onSelectMeshes,
  onSelectCurves,
  onRepeatLastCommand,
  onOpenViewportMenu,
  onOpenMmbPopup,
  onCursorMove,
  blockAxisDeg,
  onBeginBlockGumball,
  onGumballTransform,
  onGumballTransformCurves,
  onGumballModeChange,
  onGumballExtrude,
  surfaceExtrude,
  language = "en",
  interactionProfile = "rhino",
  sketchPull,
  bindSketchPullViewport,
  documentRevision,
  readPackedDxfProofLease,
  packedMixedDxfSource,
  axisLock,
  wallCut,
  interactiveSession = null,
  interactivePreview: requestedInteractivePreview = null,
  onViewportPickPoint,
  onViewportHoverPoint,
  onInteractiveFinish,
  onInteractiveCancel,
  archPropsMap = {},
  options,
  subObjectSelection = null,
  subdCages,
  nativeSubDSelection,
  physicalEdgeSelection,
  onSelectComponentEdges,
  subdSelectionMode = "auto",
  subdPostSelectKind = null,
  onSelectSubObject,
  onBeginPushPull,
  onBeginFaceCopy,
  onSubObjectPushPullDrag,
  captureSignal = 0,
  onCapturedImage,
  pointsOn = false,
  subdControlPoints,
  onMoveControlPoint,
  clippingPlane,
  onChangeClippingPlane,
  clippingSections,
  turntable = false,
  captureCameraRef,
  restoreCameraSignal = null,
  analysisOverlays = DEFAULT_ANALYSIS_OVERLAYS,
  annotations = [],
  sceneLights,
  selectedLightId = null,
  selectedAnnotationId = null,
  onSelectLight,
  onSelectAnnotation,
  onMoveLight,
  onMoveAnnotation,
  uvMappings,
  mappingWidgetVisible = false,
  smartTrackEnabled,
  selectionFilter,
  onImportDroppedFiles,
  dimmedMeshIds = EMPTY,
  editingGroupLabel = null,
  onDoubleClickMesh,
  onExitGroupEdit,
}: Viewport3DProps) {
  /* Q-9B: explicit prop wins, otherwise fall back to the modeling aid. */
  const smartTrackOn = smartTrackEnabled ?? aids.smartTrack;
  const gumballSettings = useGumballSettings();
  const mountRef = useRef<HTMLDivElement | null>(null);
  const canvasWrapRef = useRef<HTMLDivElement | null>(null);
  const rendererRef = useRef<THREE.WebGLRenderer | null>(null);
  const kernelDisplayRef=useRef<KernelReadDisplay|null>(null);
  const kernelBinding=useRef(kernelRead),exactBinding=useRef(kernelViewportV2);
  const exactUi=useRef({exactBodyIdV2,onBeginExactGumballV2,onExactMarquee,hiddenMeshIds,hiddenCurveIds});
  exactUi.current={exactBodyIdV2,onBeginExactGumballV2,onExactMarquee,hiddenMeshIds,hiddenCurveIds};
  const exactFitRef=useRef<{view:KernelViewportV2Binding["view"];box:THREE.Box3|null}>();
  const [softwareRenderer, setSoftwareRenderer] = useState(false);
  const [quadFrames] = useState(createQuadFrameGate);
  // Any React commit may change model materials, overlays, or camera/layout.
  useEffect(() => { quadFrames.invalidate(); });
  const sceneRef = useRef<THREE.Scene | null>(null);
  const cadRenderOwnerRef = useRef<ReturnType<typeof createCadReferenceRenderOwner> | null>(null);
  const [cadRenderState, setCadRenderState] = useState<CadReferenceRenderState>("empty");
  // A retained drawing is an independent scene sibling, not an editable
  // mesh or a preview. A changed exact origin must not remove or rebuild it.
  const cadAssets = cadLineReferences;
  const cadClipped = !!(clippingPlane?.enabled || clippingSections?.some(section=>section.enabled));
  const cadRenderInputs = useRef({assets:cadAssets,clipped:cadClipped,authored:false,importBounds});
  cadRenderInputs.current = {assets:cadAssets,clipped:cadClipped,importBounds,
    authored:!!(extraMeshes.length || extraCurves.length || result?.meshes.length || result?.curves.length)};
  const lastCadAssets = useRef<RetainedDxfAssets|undefined>(undefined);
  const pendingCadFit = useRef<{assets:RetainedDxfAssets; reason:"first-reference"|"extents"}>();
  const framedImportBounds = useRef<typeof importBounds>();
  const cadFitsDone = useRef(new WeakSet<RetainedDxfAssets>());

  const referencePlanesRef = useRef<ReturnType<typeof createReferencePlanes> | null>(null);
  /* Q-10B: baked procedural Studio PMREM texture (disposed on unmount). */
  const studioEnvTextureRef = useRef<THREE.Texture | null>(null);
  const [exactMeshPass]=useState(()=>new ExactMeshPass());
  const [curveDisplay] = useState(() => new CurveDisplayPrefix());
  function updateCadPilotScene(slot:CadPilotSlot) {
    if(slot.annotations!==annotations){
      slot.annotations=annotations;
      slot.ordinaryAnnotations=annotations.every(a=>a.kind==="text"&&!a.selected);
    }
    slot.allowed=!!standaloneScene&&!exactOrigins&&!result?.meshes.length&&!result?.curves.length&&
      !extraMeshes.length&&!hiddenCurveIds.length&&!lockedCurveIds.length&&
      !cadAssets?.length&&!referenceImages?.length&&!sceneLights?.length&&!editingGroupLabel&&
      !mappingWidgetVisible&&!analysisOverlays.curvatureGraph&&!analysisOverlays.dir&&!analysisOverlays.nakedEdges;
  }
  if(CAD_DISPLAY_PILOT&&rendererRef.current){
    const slot=cadPilotByRenderer?.get(rendererRef.current);
    if(slot&&slot.state!=="retired")updateCadPilotScene(slot);
  }
  const modelRef = useRef<MultiViewModel | null>(null);
  const gridRef = useRef<THREE.Group | null>(null);
  const pivotRef = useRef<THREE.Object3D | null>(null);
  const gumballRef = useRef<RhinoGumball | null>(null);
  const panesRef = useRef<Map<CameraPreset, PaneState>>(new Map());
  const updateMeshSelection = useRef<ReturnType<typeof selectionUpdater>>(() => {});
  const updateCurveSelection = useRef<ReturnType<typeof selectionUpdater>>(() => {});
  const appliedIdleCurveSelection = useRef<readonly string[]>();
  const idleMeshIds = useRef<ReadonlySet<string>>();
  const recordsRef = useRef<MeshRecord[]>([]);
  const rectangleHitReceipts=useRef(createRectangleRegionPickReceipts<THREE.Mesh>());
  const denseOrbit = useRef<ReturnType<typeof createDenseOrbitPass>>(undefined);
  const sunOrbitModel = useRef(false);
  const previewOrbit = useRef<ReturnType<typeof createPreviewOrbitPass> | null>(null);
  const curveRecordsRef = useRef<CurveRecord[]>([]);
  const pickCurvesRef = useRef<THREE.Object3D[]>([]);
  const ambientRef = useRef<THREE.AmbientLight | null>(null);
  const keyLightRef = useRef<THREE.DirectionalLight | null>(null);
  const lightsGroupRef = useRef<THREE.Group | null>(null);
  const [draftingLayer] = useState(() => new DraftingLayer());
  // View state only: the project keeps its complete annotation list.
  const [showText, setShowText] = useState(true);
  const viewportAnnotations = useMemo(
    () => showText ? annotations : annotations.filter(a => a.kind !== "text"),
    [annotations, showText],
  );
  const hiddenTextSelection = !showText && selectedAnnotationId !== null &&
    annotations.some(a => a.id === selectedAnnotationId && a.kind === "text");
  const viewportSelectedAnnotationId = hiddenTextSelection ? null : selectedAnnotationId;
  useEffect(() => {
    if (hiddenTextSelection) onSelectAnnotation?.(null);
  }, [hiddenTextSelection, onSelectAnnotation]);
  const cloudDomeRef = useRef<VolumetricCloudDome | null>(null);
  const syncSizesRef = useRef<(() => void) | null>(null);
  const previewGroupRef = useRef<THREE.Group | null>(null);
  /* Q-9B: dedicated SmartTrack overlay group (survives preview rebuilds). */
  const smartTrackGroupRef = useRef<THREE.Group | null>(null);
  const snapCandidatesRef = useRef<SnapCandidate[]>([]);
  const packedProofHeld=useRef<PackedCadSnapLifecycle|null>(null);
  const packedMixedHeld=useRef<PackedMixedCadHost|null>(null);
  const packedMixedSource=useRef(packedMixedDxfSource);
  packedMixedSource.current=packedMixedDxfSource;
  const packedProofRead=useRef(readPackedDxfProofLease);
  packedProofRead.current=packedMixedDxfSource?()=>{
    const live=packedMixedSource.current?.read();
    return live?{...live.lease,curves:live.curves}:null;
  }:readPackedDxfProofLease;
  const packedProofLegacy=useRef<PackedSnapLease|null>(null);
  const [packedProofStatus,setPackedProofStatus]=useState<"preparing"|"ready"|null>(null);
  const packedProofBoundary=!!(readPackedDxfProofLease||packedMixedDxfSource)&&interactionProfile==="rhino"&&viewportLayout==="single"&&
    cameraPreset==="top"&&!clippingPlane?.enabled&&!clippingSections?.some(section=>section.enabled)&&!focusReference&&
    !result?.curves?.length&&!result?.meshes?.length&&!extraMeshes.length&&!lockedCurveIds.length&&
    (!interactiveSession||(interactiveSession.commandName==="Line"&&interactiveSession.pickConstraint.kind==="cplane"&&
      !interactiveSession.facePlane&&!interactiveSession.rectanglePlane&&!interactiveSession.componentTransform&&
      !interactiveSession.chamferPick&&!interactiveSession.filletPick&&interactiveSession.options.__selecting!=="Yes"));
  const packedProofKinds=packedProofBoundary?
    OSNAP_ORDER.filter(kind=>osnapFilterEnabled(aids.osnapFilters,kind)).join(","):"";
  const packedProofSupports=packedProofBoundary&&!!packedProofKinds&&
    packedProofKinds.split(",").every(kind=>kind==="End"||kind==="Mid")&&!aids.gridSnap&&
    !osnapFilterEnabled(aids.osnapFilters,"Grid");
  const packedProofScope=useRef<PackedCadSnapScope>({enabled:false,rhino:true,layout:"single",preset:"top",
    knownUnclipped:true,osnapEnabled:true,filterKinds:[]});
  packedProofScope.current={enabled:packedProofSupports,rhino:interactionProfile==="rhino",layout:viewportLayout,
    preset:cameraPreset,knownUnclipped:packedProofBoundary,osnapEnabled:aids.osnap,
    filterKinds:packedProofKinds?packedProofKinds.split(","):[]};
  const packedProofDocument=packedProofRead.current?.()?.session;
  const packedMixedReceipt=packedMixedDxfSource?.receipt;
  useEffect(()=>()=>{packedProofHeld.current?.close();packedProofHeld.current=null;
    packedMixedHeld.current?.cancel();packedMixedHeld.current=null;},[]);
  const snapSegmentsRef = useRef<SnapSegment[]>([]);
  const subObjectGroupRef = useRef<THREE.Group | null>(null);
  const pushPullPreviewRef = useRef<THREE.Group | null>(null);
  const shadowCatcherRef = useRef<THREE.Mesh | null>(null);
  const axesGroupRef = useRef<THREE.Group | null>(null);
  const hemiRef = useRef<THREE.HemisphereLight | null>(null);
  const meshesDataRef = useRef<Map<string, TriMeshData>>(new Map());
  const subObjectDragRef = useRef<FaceDragState>({
    active: false,
    startCentroid: new THREE.Vector3(),
    distance: 0,
  });
  const prevCaptureSignalRef = useRef(0);
  /* Wave L3: PointsOn grips / clipping plane / turntable live state */
  const pointsOnGroupRef = useRef<THREE.Group | null>(null);
  const clipGizmoGroupRef = useRef<THREE.Group | null>(null);
  const analysisOverlayGroupRef = useRef<THREE.Group | null>(null);
  const gripHandlesRef = useRef<ControlPointHandle[]>([]);
  const gripDragRef = useRef<{
    handle: ControlPointHandle;
    moved?: boolean;
    pointerStart: THREE.Vector3;
    gripStart: THREE.Vector3;
    plane: THREE.Plane;
    pane: CameraPreset;
    pointerId: number;
  } | null>(null);
  const hoverGripMeshRef = useRef<THREE.Mesh | null>(null);
  const activeGripRef = useRef<{ targetKind: "curve" | "subd"; targetId: string; pointIndex: number } | null>(null);
  const clipPlaneThreeRef = useRef<THREE.Plane>(new THREE.Plane(new THREE.Vector3(0, 0, -1), 0));
  const clipWasEnabledRef = useRef(false);
  const turntableRef = useRef(turntable);
  turntableRef.current = turntable;
  const pointsOnRef = useRef(pointsOn);
  pointsOnRef.current = pointsOn;
  const clippingPlaneRef = useRef<ClippingPlaneConfig | undefined>(clippingPlane);
  clippingPlaneRef.current = clippingPlane;
  /* Wave R8-1B: named clipping sections (frames + live drawings) */
  const clippingSectionsGroupRef = useRef<THREE.Group | null>(null);
  const clippingSectionsRef = useRef<ClippingSectionState[] | undefined>(clippingSections);
  clippingSectionsRef.current = clippingSections;

  /* Q-10B: frosted CAD drop-zone overlay visibility while dragging files. */
  const [activePane, setActivePane] = useState<CameraPreset>(cameraPreset);
  const marqueeOverlayRef = useRef<HTMLDivElement | null>(null);
  const [cutStatus,setCutStatus] = useState<{distance:number;ready:boolean}|null>(null);
  const [cutHover,setCutHover] = useState(false);
  const [surfaceAxisHover, setSurfaceAxisHover] = useState<number | null>(null);
  const surfaceExtrudeLease = useRef<SurfaceExtrudeLease | null>(null);
  const [gumballDraggingUi, setGumballDraggingUi] = useState(false);
  const [exactScaleFeedback,setExactScaleFeedback]=useState<{axis:string;factor:number}|null>(null);
  const [gumballCopyUi, setGumballCopyUi] = useState(false);
  /* Wave P-4H2: game-style graphics quality (LOD / DRS / clouds / shadows). */
  const [gfxQuality, setGfxQuality] = useState<GraphicsQualitySettings>(() => loadGraphicsQuality());
  const gfxQualityRef = useRef<GraphicsQualitySettings>(gfxQuality);
  gfxQualityRef.current = gfxQuality;
  const lastDprRef = useRef(0);
  const [hoverSnap, setHoverSnap] = useState<SnapHit | null>(null);
  /* Q-9B: winning SmartTrack snap label for the OSnap HUD badge (cyan). */
  const [smartTrackHud, setSmartTrackHud] = useState<{ label: string } | null>(null);
  const [hoverScreen, setHoverScreen] = useState<{ x: number; y: number } | null>(null);
  // An invalid normal ray or leaving the canvas clears hoverScreen.
  // Don't show a distance that is no longer pickable in this view.
  const interactivePreview = interactiveSession?.pickConstraint.kind === "surface-distance" && hoverScreen === null
    ? null
    : requestedInteractivePreview;
  const [pushPullUi, setPushPullUi] = useState<{ distance: number; x: number; y: number; label?: string } | null>(null);
  /* Q-11B: Rhino 9 Gumball click-to-type inline numeric input popover,
     opened by a <4px click on a move/rotate/scale/extrude handle. */
  const [gumballNumeric, setGumballNumeric] = useState<GumballNumericEntry | null>(null);
  const [gumballNumericText, setGumballNumericText] = useState("");
  const gumballNumericInputRef = useRef<HTMLInputElement | null>(null);
  const gumballNumericRef = useRef<GumballNumericEntry | null>(null);
  useEffect(() => {
    if (!gumballNumeric) return;
    const el = gumballNumericInputRef.current;
    if (el) {
      el.focus();
      el.select();
    }
  }, [gumballNumeric]);

  /* Q-9B: toggling SmartTrack off or ending the command clears points. */
  useEffect(() => {
    if (!smartTrackOn) smartTrack.clearPoints();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [smartTrackOn]);
  useEffect(() => {
    if (!interactiveSession) smartTrack.clearPoints();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [interactiveSession]);

  /* Wave P-4H2: live graphics-quality settings pushed from the app shell. */
  useEffect(() => {
    const onGfx = (ev: Event) => {
      const detail = (ev as CustomEvent<GraphicsQualitySettings>).detail;
      setGfxQuality(detail && typeof detail === "object" ? detail : loadGraphicsQuality());
    };
    window.addEventListener("tomo:graphics-quality-changed", onGfx as EventListener);
    window.addEventListener("storage", onGfx);
    return () => {
      window.removeEventListener("tomo:graphics-quality-changed", onGfx as EventListener);
      window.removeEventListener("storage", onGfx);
    };
  }, []);

  /* Re-apply the effective pixel ratio whenever the quality settings change. */
  useEffect(() => {
    const renderer = rendererRef.current;
    if (renderer) applyEffectivePixelRatio(renderer);
  }, [gfxQuality]);

  /* ---- live mirrors read by native handlers / three loop ---- */
  const sketchPullRef = useRef(sketchPull);
  sketchPullRef.current = sketchPull;
  const [sketchHint, setSketchHint] = useState("");
  const interactionProfileRef = useRef(interactionProfile);
  interactionProfileRef.current = interactionProfile;
  const aidsRef = useRef(aids);
  aidsRef.current = aids;
  const cplaneRef = useRef<CPlaneState>(cplane);
  cplaneRef.current = cplane;
  const tracePlaneRef = useRef(focusReference?.image.plane);
  tracePlaneRef.current = focusReference?.image.plane;
  const sessionRef = useRef<InteractiveSessionState | null>(interactiveSession ?? null);
  sessionRef.current = interactiveSession ?? null;
  const layoutRef = useRef<ViewportLayout>(viewportLayout);
  layoutRef.current = viewportLayout;
  const cameraPresetRef = useRef<CameraPreset>(cameraPreset);
  cameraPresetRef.current = cameraPreset;
  const displayModeRef = useRef<DisplayMode>(displayMode);
  displayModeRef.current = displayMode;
  const selectedRef = useRef<string[]>(selectedMeshIds);
  selectedRef.current = selectedMeshIds;
  const lockedRef = useRef<string[]>(lockedMeshIds);
  lockedRef.current = lockedMeshIds;
  const selectedCurveRef = useRef<string[]>(selectedCurveIds);
  selectedCurveRef.current = selectedCurveIds;
  const lockedCurveRef = useRef<string[]>(lockedCurveIds);
  lockedCurveRef.current = lockedCurveIds;
  const selectedLightIdRef = useRef<string | null>(selectedLightId);
  selectedLightIdRef.current = selectedLightId;
  const selectedAnnotationIdRef = useRef<string | null>(viewportSelectedAnnotationId);
  selectedAnnotationIdRef.current = viewportSelectedAnnotationId;
  const sceneLightsRef = useRef<SceneLight[] | undefined>(sceneLights);
  sceneLightsRef.current = sceneLights;
  const annotationsRef = useRef<DraftingAnnotation[]>(viewportAnnotations);
  annotationsRef.current = viewportAnnotations;
  const selectionFilterRef = useRef<SelectionFilterState | undefined>(selectionFilter);
  selectionFilterRef.current = selectionFilter;
  /* Scene meshes are tessellated surfaces/solids, so a mesh record
     passes when either the Surfaces or the Meshes toggle allows it;
     SubD-named meshes are governed by the SubD toggle alone. */
  const passesMeshSelectionFilter = (id: string): boolean => {
    const filter = selectionFilterRef.current;
    if (!filter || !filter.enabled) return true;
    const data = meshesDataRef.current.get(id);
    const label = `${data?.name ?? ""} ${id}`.toLowerCase();
    if (label.includes("subd")) return passesSelectionFilter("subd", filter);
    return (
      passesSelectionFilter("surface", filter) ||
      passesSelectionFilter("mesh", filter)
    );
  };
  const resolvedOptions: RhinoOptionsState = options ?? DEFAULT_RHINO_OPTIONS;
  const optionsRef = useRef<RhinoOptionsState>(resolvedOptions);
  optionsRef.current = resolvedOptions;
  const archPropsMapRef = useRef(archPropsMap);
  archPropsMapRef.current = archPropsMap;
  const subObjectRef = useRef<SubObjectSelection | null>(subObjectSelection ?? null);
  subObjectRef.current = subObjectSelection ?? null;
  const nativeSubDRef = useRef({ cages: subdCages, mode: subdSelectionMode, postSelect: subdPostSelectKind });
  nativeSubDRef.current = { cages: subdCages, mode: subdSelectionMode, postSelect: subdPostSelectKind };

  // The old per-render mesh Map also invalidated a pending pointerdown
  // pick. Keep that conservative guard independent of the scene cache.
  const renderTokenRef = useRef({});
  renderTokenRef.current = {};
  const allMeshes = useMemo(() => [...(result?.meshes ?? []), ...extraMeshes], [result?.meshes, extraMeshes]);
  const allCurves = useMemo(() => [...(result?.curves ?? []), ...extraCurves], [result?.curves, extraCurves]);
  meshesDataRef.current = useMemo(() => new Map(allMeshes.map((m) => [m.id, m])), [allMeshes]);
  /* Live curve-data mirror (extrude ghost preview reads this through refs). */
  const curvesDataRef = useRef<CurveData[]>([]);
  curvesDataRef.current = allCurves;
  const callbacksRef = useRef({
    onDisplayModeChange,
    onCameraPresetChange,
    onViewportLayoutChange,
    onPickMixedGroup,
    onSelectMeshes,
    onSampleMeshAppearance,
    onSelectCurves,
    onRepeatLastCommand,
    onOpenViewportMenu,
    onOpenMmbPopup,
    onCursorMove,
    onBeginBlockGumball,
    onGumballTransform,
    onGumballTransformCurves,
    onGumballModeChange,
    onGumballExtrude,
    surfaceExtrude,
    onViewportPickPoint,
    onViewportHoverPoint,
    onInteractiveFinish,
    onInteractiveCancel,
    onSelectSubObject,
    onSelectComponentEdges,
    onBeginPushPull,
    onBeginFaceCopy,
    onSubObjectPushPullDrag,
    onCapturedImage,
    onMoveControlPoint,
    onChangeClippingPlane,
    onDoubleClickMesh,
    onExitGroupEdit,
    onSelectLight,
    onSelectAnnotation,
    onMoveLight,
    onMoveAnnotation,
  });
  callbacksRef.current = {
    onDisplayModeChange,
    onCameraPresetChange,
    onViewportLayoutChange,
    onPickMixedGroup,
    onSelectMeshes,
    onSampleMeshAppearance,
    onSelectCurves,
    onRepeatLastCommand,
    onOpenViewportMenu,
    onOpenMmbPopup,
    onCursorMove,
    onBeginBlockGumball,
    onGumballTransform,
    onGumballTransformCurves,
    onGumballModeChange,
    onGumballExtrude,
    surfaceExtrude,
    onViewportPickPoint,
    onViewportHoverPoint,
    onInteractiveFinish,
    onInteractiveCancel,
    onSelectSubObject,
    onSelectComponentEdges,
    onBeginPushPull,
    onBeginFaceCopy,
    onSubObjectPushPullDrag,
    onCapturedImage,
    onMoveControlPoint,
    onChangeClippingPlane,
    onDoubleClickMesh,
    onExitGroupEdit,
    onSelectLight,
    onSelectAnnotation,
    onMoveLight,
    onMoveAnnotation,
  };

  const activePaneRef = useRef<CameraPreset>(cameraPreset);
  const [pointerOwner]=useState(()=>new PointerOwner());
  const downInfoRef = useRef<DownInfo | null>(null);

  function canPaintOnlyMarquee(down: DownInfo) {
    const mode = displayModeRef.current;
    return down.button === 0 && down.startedOnEmpty && !down.interactive && !down.navigationDragged &&
      !down.sessionAtDown && !sessionRef.current && pointerOwner.mode === "selecting" &&
      down.interactionProfile === interactionProfileRef.current &&
      layoutRef.current === "single" && activePaneRef.current === down.pane && cameraPresetRef.current === down.pane &&
      (mode === "shaded" || mode === "wireframe") &&
      !turntableRef.current && !orbitingRef.current && !ctrlDollyRef.current && !gripDragRef.current &&
      !gumballDraggingRef.current && !gumballRef.current?.dragging &&
      !gumballCenterDragRef.current && !gumballNumericRef.current && !gumballSnapshotRef.current &&
      !auxDragRef.current && !subObjectRef.current && !subObjectDragRef.current.edit && !faceMask.current &&
      !pointsOnRef.current && !selectedLightIdRef.current && !selectedAnnotationIdRef.current &&
      !clippingPlaneRef.current?.enabled && !clippingSectionsRef.current?.some(section => section.enabled) &&
      !previewGroupRef.current?.children.length && previewFrame.current === null;
  }

  function isPlainMarqueePointer(event: PointerEvent) {
    return event.pointerType === "mouse" && event.isPrimary && event.buttons === 1 &&
      !event.shiftKey && !event.ctrlKey && !event.metaKey && !event.altKey &&
      event.target === rendererRef.current?.domElement && pointerOwner.owns("canvas", event.pointerId);
  }

  function isDomOnlyMarqueeMove(event: PointerEvent) {
    const down = downInfoRef.current;
    return !!down?.domOnlyMarquee && canPaintOnlyMarquee(down) && isPlainMarqueePointer(event);
  }

  function setMarquee(next: MarqueeState | null, domOnly = false) {
    paintMarqueeOverlay(marqueeOverlayRef.current, next);
    if (!domOnly) quadFrames.invalidate();
  }
  const ctrlDollyRef = useRef<{ pane: CameraPreset; lastY: number } | null>(null);
  const gumballDraggingRef = useRef(false);
  const gumballCopyRef = useRef(false);
  /* Wave P-4H2: camera-orbit flag for dynamic resolution + auxiliary
     (light / annotation) gumball drag bookkeeping. */
  const orbitingRef = useRef(false);
  // The scene and model roots are fixed. Children change on model rebuild
  // or live Gumball edits. Never reuse their transforms across those boundaries.
  const staticOrbitKey = useRef<object | undefined>(undefined);
  const auxDragRef = useRef<{ kind: "light" | "annotation"; id: string; startPos: THREE.Vector3 } | null>(null);
  const ctrlKeyHeldRef = useRef(false);
  const altKeyHeldRef = useRef(false);
  const lastComputedPickRef = useRef<{
    session: InteractiveSessionState | null;
    aids: ModelingAids;
    cplane: CPlaneState;
    cameraKey: string;
    shiftKey: boolean;
    point: [number, number, number];
    snap: SnapHit | null;
    gridAdjusted?: true;
    clientX: number;
    clientY: number;
    pane: CameraPreset;
    stepIndex: number;
  } | null>(null);
  /* Worker-spec alias: both names point at the same cached hover pick. */
  const lastHoverPickRef = lastComputedPickRef;
  // Segment-local: a new point, document edit or preset switch revokes the lock.
  useLayoutEffect(() => () => { axisLock.current = null; }, [axisLock]);
  const [axisCue, setAxisCue] = useState<WorldAxis | null>(null);
  const [inferredAxis, setInferredAxis] = useState<WorldAxis | null>(null);
  const [referenceCue, setReferenceCue] = useState<{kind:"parallel"|"perpendicular"; locked:boolean} | null>(null);
  const pencilReference = useRef<{edge:PencilReferenceEdge; id:string; pane:CameraPreset; session:InteractiveSessionState} | null>(null);
  const referenceInputs = useRef({standaloneScene,extraCurves,generatedCurves:result?.curves,hiddenCurveIds,documentRevision});
  referenceInputs.current = {standaloneScene,extraCurves,generatedCurves:result?.curves,hiddenCurveIds,documentRevision};
  const pencilColorAxis = interactionProfile === "sketchup" && interactiveSession?.commandName === "Line"
    ? axisCue ?? inferredAxis : null;
  const [axisEndOn, setAxisEndOn] = useState(false);
  useLayoutEffect(() => {
    pencilReference.current = null;
    setReferenceCue(null);
    setInferredAxis(null);
    if (!axisLock.current && !isSketchPencilSession(interactiveSession)) return;
    axisLock.current = null;
    setAxisCue(null);
    setAxisEndOn(false);
    setHoverSnap(null);
    setHoverScreen(null);
    clearPickMarker();
    const points = interactiveSession?.pickedPoints;
    if (interactiveSession && canLockAxis(interactiveSession) && points?.length)
      callbacksRef.current.onViewportHoverPoint?.(points[points.length - 1]!, null);
  }, [interactiveSession, interactionProfile, documentRevision, cameraPreset, viewportLayout, cplane]);
  const blockDrags = useRef(new WeakMap<GumballSnapshot,(delta:GumballTransformDelta)=>boolean|undefined>());
  const gumballSnapshotRef = useRef<GumballSnapshot | null>(null);
  const exactGumballSnapshots=useRef(new WeakSet<GumballSnapshot>());
  /* Center-handle pivot relocation: custom pivot per selection, no geometry. */
  const customGumballPivotRef = useRef<{ ids: string; position: THREE.Vector3 } | null>(null);
  const gumballCenterDragRef = useRef<{ startPos: THREE.Vector3 } | null>(null);
  const gumballResetVersionRef = useRef(gumballSettings.resetVersion);

  function setGumballCopy(value: boolean) {
    gumballCopyRef.current = value;
    setGumballCopyUi(value);
  }
  const lastCursorRef = useRef<{ time: number; key: string }>({ time: 0, key: "" });
  const smartTrackEnabledRef = useRef(smartTrackOn);
  smartTrackEnabledRef.current = smartTrackOn;
  const smartTrackRef = useRef<ReturnType<typeof createViewportSmartTrack> | null>(null);
  const smartTrack = smartTrackRef.current ??= createViewportSmartTrack({
    enabled: () => smartTrackEnabledRef.current,
    session: () => sessionRef.current,
    aids: () => aidsRef.current,
    lastHover: () => lastHoverPickRef.current,
    activePane: () => activePaneRef.current,
    pane: preset => panesRef.current.get(preset),
    overlay: () => smartTrackGroupRef.current,
    showHud: setSmartTrackHud,
    now: () => performance.now(),
    schedule: (work, delay) => window.setTimeout(work, delay),
    cancelScheduled: timer => window.clearTimeout(timer),
  });
  const prevFitSignalRef = useRef(0);
  const prevFitSelectedSignalRef = useRef(0);
  /* Wave P: last applied NamedView restore seq (-1 = none applied yet). */
  const prevRestoreCameraSeqRef = useRef(-1);

  /* ---------------------------------------------------------------- */
  /* Pane geometry helpers                                             */
  /* ---------------------------------------------------------------- */
  function containerSize(): { w: number; h: number } {
    return fitContainerSize(canvasWrapRef.current);
  }

  function paneRectForPreset(preset: CameraPreset, w: number, h: number): PaneRect {
    return fitPaneRectForPreset(layoutRef.current, preset, w, h);
  }
  function paneAtClient(clientX: number, clientY: number): CameraPreset | null {
    return fitPaneAtClient(
      clientX, clientY,
      canvasWrapRef.current?.getBoundingClientRect() ?? null,
      layoutRef.current, cameraPresetRef.current,
    );
  }

  function ndcForClient(clientX: number, clientY: number, preset: CameraPreset): THREE.Vector2 | null {
    return fitNdcForClient(
      clientX, clientY,
      canvasWrapRef.current?.getBoundingClientRect() ?? null,
      layoutRef.current, preset,
    );
  }

  function syncCameraSizes() {
    const { w, h } = containerSize();
    fitSyncCameraSizes(panesRef.current, w, h, layoutRef.current);
  }

  /* ---------------------------------------------------------------- */
  /* Controls enable / active pane routing                             */
  /* ---------------------------------------------------------------- */
  function updateControlsEnabled() {
    const busy = gumballDraggingRef.current || ctrlDollyRef.current !== null || gripDragRef.current !== null;
    panesRef.current.forEach((pane) => {
      pane.controls.enabled = !busy && pane.preset === activePaneRef.current;
    });
  }

  /* Wave P-4H2: render scale + dynamic resolution (dip while orbiting). */
  function applyEffectivePixelRatio(renderer: THREE.WebGLRenderer) {
    const q = gfxQualityRef.current;
    const baseDpr = (window.devicePixelRatio || 1) * q.renderScale;
    const effectiveDpr = Math.min(
      2.5,
      Math.max(0.5, baseDpr * (orbitingRef.current && q.dynamicResolution ? 0.75 : 1)),
    );
    if (Math.abs(effectiveDpr - lastDprRef.current) > 0.02) {
      renderer.setPixelRatio(effectiveDpr);
      lastDprRef.current = effectiveDpr;
    }
  }

  function setActivePanePreset(preset: CameraPreset) {
    /* Skip the React commit entirely when the pane is already active (the
       common pointerdown/hover case); the ref mirrors the state exactly. */
    if (activePaneRef.current !== preset) {
      activePaneRef.current = preset;
      setActivePane(preset);
    }
    updateControlsEnabled();
  }

  /* ---------------------------------------------------------------- */
  /* Fitting (ZoomExtents / ZoomSelected)                              */
  /* ---------------------------------------------------------------- */
  function exactCommittedFitBox(): THREE.Box3|null {
    const view=exactBinding.current?.view;
    if(!view)return null;
    if(exactFitRef.current?.view!==view)exactFitRef.current={view,box:committedWorldFitBounds([...view.caches,...(view.curveCaches??[])])};
    const model=exactFitRef.current.box,blocks=kernelDisplayRef.current?.nativeBounds(view);return model&&blocks?model.clone().union(blocks):model??blocks??null;
  }
  function computeModelBox(includeReferences=false): THREE.Box3 | null {
    const cadBounds = includeReferences ? cadRenderOwnerRef.current?.bounds() ?? null : null;
    return fitComputeModelBox(modelRef.current, includeReferences, cadBounds, exactCommittedFitBox());
  }

  function fitReadyCad() {
    const current = cadRenderInputs.current;
    const pending = pendingCadFit.current;
    if (!current.assets || current.clipped || pending?.assets !== current.assets ||
        !cadRenderOwnerRef.current?.bounds()) return;
    // The same commit may also request a tighter import fit. Wait for that
    // effect instead of reframing an already positioned reference-only view.
    if (pending.reason === "first-reference" && current.importBounds &&
        current.importBounds !== framedImportBounds.current) return;
    pendingCadFit.current = undefined;
    cadFitsDone.current.add(current.assets);
    fitAllPanes(false);
  }

  function syncCadRenderOwner() {
    const owner = cadRenderOwnerRef.current;
    if (!owner) return;
    const {assets,clipped,authored} = cadRenderInputs.current;
    if (lastCadAssets.current !== assets) {
      if (!assets?.length) pendingCadFit.current = undefined;
      else if (!lastCadAssets.current?.length && !authored && !cadFitsDone.current.has(assets)) {
        pendingCadFit.current = {assets, reason:"first-reference"};
      } else if (pendingCadFit.current?.assets !== assets) pendingCadFit.current = undefined;
      lastCadAssets.current = assets;
    }
    owner.setShown(!clipped);
    owner.set(assets);
    fitReadyCad();
  }

  function computeSelectedBox(): THREE.Box3 | null {
    return fitComputeSelectedBox({
      records: recordsRef.current,
      curveRecords: curveRecordsRef.current,
      selectedIds: selectedRef.current,
      selectedCurveIds: selectedCurveRef.current,
    });
  }

  function paneFitContext() {
    const { w, h } = containerSize();
    return {
      panes: panesRef.current,
      layout: layoutRef.current,
      activePreset: cameraPresetRef.current,
      containerW: w,
      containerH: h,
    };
  }

  function fitPaneToBox(pane: PaneState, box: THREE.Box3, usePresetDir: boolean, fit: "default" | "import" = "default") {
    const { w, h } = containerSize();
    fitSinglePaneToBox(pane, box, usePresetDir, paneRectForPreset(pane.preset, w, h), fit);
  }

  function fitPanes(box: THREE.Box3 | null, usePresetDir: boolean, fit: "default" | "import" = "default") {
    fitAllPanesToBox(paneFitContext(), box, usePresetDir, fit);
  }

  function fitAllPanes(usePresetDir: boolean) {
    fitModelPanes(
      paneFitContext(),
      { model: modelRef.current, cadBounds: cadRenderOwnerRef.current?.bounds() ?? null, exactBounds: exactCommittedFitBox() },
      usePresetDir,
    );
  }

  function fitSelectedPanes() {
    fitSelectionPanes(
      paneFitContext(),
      {
        records: recordsRef.current,
        curveRecords: curveRecordsRef.current,
        selectedIds: selectedRef.current,
        selectedCurveIds: selectedCurveRef.current,
      },
      modelRef.current,
    );
  }

  /* ---------------------------------------------------------------- */
  /* Picking, marquee, cursor raycast                                  */
  /* ---------------------------------------------------------------- */
  function pickHost(): ViewportPickHost {
    const subD = nativeSubDRef.current;
    return {
      containerRect: () => canvasWrapRef.current?.getBoundingClientRect() ?? null,
      layout: () => layoutRef.current,
      activePreset: () => cameraPresetRef.current,
      panes: panesRef.current,
      records: recordsRef.current,
      curveRecords: curveRecordsRef.current,
      pickCurves: pickCurvesRef.current,
      lightsGroup: lightsGroupRef.current,
      draftingGroup: draftingLayer.group,
      gripHandles: gripHandlesRef.current,
      meshesData: meshesDataRef.current,
      subD: { cages: subD.cages, mode: subD.mode ?? "auto", postSelect: subD.postSelect ?? undefined },
      lockedIds: lockedRef.current,
      lockedCurveIds: lockedCurveRef.current,
      selectionFilter: selectionFilterRef.current,
      passesSelectionFilter,
      passesMeshSelectionFilter,
      clippingEnabled: () => !!clippingPlaneRef.current?.enabled,
      gumballHit: (x, y) => !!gumballRef.current?.pick(x, y),
      pencilReferenceClipped: () => Boolean(pencilReferenceClipped()),
      rectangleReceipts: rectangleHitReceipts.current,
      sketchPullRectangleRegion: () => !!sketchPullRef.current?.rectangleRegion,
      turntable: () => turntableRef.current,
    };
  }

  function modelRayAt(clientX: number, clientY: number, preset: CameraPreset) {
    return pickModelRayAt(pickHost(), clientX, clientY, preset);
  }

  function contextHitAt(x: number, y: number, preset: CameraPreset, exactObject=false): FrontHit {
    return pickContextHitAt(pickHost(), x, y, preset, exactObject);
  }

  function pickMeshAndCurveAt(
    clientX: number,
    clientY: number,
    preset: CameraPreset,
  ): { meshId: string | null; curveId: string | null; meshDistance: number; curveDistance: number; curvePoint?: THREE.Vector3 } {
    return pickMeshCurve(pickHost(), clientX, clientY, preset);
  }

  /* Fingerprint of everything about the pick ray except the pixel itself
     (pane camera pose + viewport size); compared by reference/value at
     pointerup to validate reuse of the pointerdown pick. */
  function pickCameraKey(preset: CameraPreset): string {
    return getPickCameraKey(pickHost(), preset);
  }

  /* Wave P-4H2: pick a light / annotation gizmo (recursive raycast). */
  function pickLightOrAnnotationAt(
    clientX: number,
    clientY: number,
    preset: CameraPreset,
  ): { lightId: string | null; annotationId: string | null } {
    return pickLightAnnotation(pickHost(), clientX, clientY, preset);
  }

  /* Wave L3: raycast PointsOn grip meshes (before regular object picking). */
  function pickGripAt(clientX: number, clientY: number, preset: CameraPreset): ControlPointHandle | null {
    return pickControlGrip(pickHost(), clientX, clientY, preset);
  }

  function setGripMaterialColor(mesh: THREE.Mesh, color: number) {
    const mat = mesh.material as THREE.MeshBasicMaterial | THREE.MeshBasicMaterial[];
    if (Array.isArray(mat)) mat.forEach((m) => m.color.set(color));
    else if (mat && "color" in mat) mat.color.set(color);
  }

  /* Gold while hovered/dragging/active; white otherwise (active grip wins). */
  function refreshGripColors() {
    const active = activeGripRef.current;
    for (const h of gripHandlesRef.current) {
      const isActive =
        h.mesh === hoverGripMeshRef.current ||
        (!!active && h.targetKind === active.targetKind && h.targetId === active.targetId && h.pointIndex === active.pointIndex) ||
        (!!gripDragRef.current && h === gripDragRef.current.handle);
      setGripMaterialColor(h.mesh, isActive ? GRIP_ACTIVE_COLOR : GRIP_COLOR);
    }
  }

  function finishGripDrag() {
    if (!gripDragRef.current) return;
    gripDragRef.current = null;
    hoverGripMeshRef.current = null;
    refreshGripColors();
    updateControlsEnabled();
  }

  /* Keep the dashed control-polygon glued to a grip while it is dragged. */
  function syncControlPolygon(handle: ControlPointHandle, pos: THREE.Vector3) {
    if (handle.targetKind !== "curve") return;
    const group = pointsOnGroupRef.current;
    if (!group) return;
    for (const child of group.children) {
      if (child.userData.controlPolygonTargetId !== handle.targetId) continue;
      const line = child as THREE.Line;
      const attr = line.geometry.getAttribute("position");
      if (attr && handle.pointIndex >= 0 && handle.pointIndex < attr.count) {
        attr.setXYZ(handle.pointIndex, pos.x, pos.y, pos.z);
        attr.needsUpdate = true;
        line.computeLineDistances();
      }
      break;
    }
  }

  /* Section-cut extent from the live model bbox (60 fallback, HUD range). */
  function clippingExtent(): number {
    const box = computeModelBox();
    if (!box) return 60;
    const size = box.getSize(new THREE.Vector3());
    const extent = Math.max(size.x, size.y, size.z);
    return Number.isFinite(extent) && extent > 0 ? extent * 1.6 : 60;
  }

  /*
   * Apply the live clipping plane to every model mesh material. The shared
   * THREE.Plane instance is mutated in place (`copy`) so already-assigned
   * materials track slider moves with no recompile; `needsUpdate` is only
   * forced when the enabled state (plane count) actually toggles.
   */
  function applyClippingToModel() {
    const cfg = clippingPlaneRef.current;
    const legacyEnabled = !!cfg?.enabled;
    if (cfg) clipPlaneThreeRef.current.copy(makeThreeClippingPlane(cfg));
    const planes: THREE.Plane[] = legacyEnabled ? [clipPlaneThreeRef.current] : [];
    /* Wave R8-1B: every enabled named section also cuts the model. The kept
       side mirrors the legacy plane (normal side is removed unless flipped). */
    for (const section of clippingSectionsRef.current ?? []) {
      if (!section.enabled) continue;
      const n = new THREE.Vector3(section.normal.x, section.normal.y, section.normal.z);
      if (n.lengthSq() < 1e-12) continue;
      n.normalize();
      const sign = section.flip ? 1 : -1;
      const originDot =
        n.x * section.origin.x + n.y * section.origin.y + n.z * section.origin.z;
      planes.push(
        new THREE.Plane(
          new THREE.Vector3(sign * n.x, sign * n.y, sign * n.z),
          -sign * originDot,
        ),
      );
    }
    const enabled = planes.length > 0;
    const toggled = enabled !== clipWasEnabledRef.current;
    clipWasEnabledRef.current = enabled;
    kernelDisplayRef.current?.clip(planes);
    const model = modelRef.current;
    if (!model) return;
    model.traverse((obj) => {
      const mat = (obj as THREE.Object3D & { material?: THREE.Material | THREE.Material[] }).material;
      if (!mat) return;
      const mats = Array.isArray(mat) ? mat : [mat];
      for (const m of mats) {
        m.clippingPlanes = planes;
        m.clipShadows = enabled;
        if (toggled) m.needsUpdate = true;
      }
    });
  }

  function pickSubDControl(cage: SubDCage, mesh: TriMeshData, hit: THREE.Intersection, pane: PaneState, ndc: THREE.Vector2, preset: CameraPreset): SubObjectSelection | null {
    return pickSubDComponent(pickHost(), cage, mesh, hit, pane, ndc, preset);
  }
  /** Direct pilot picks never borrow geometry by mesh ID or see through a
   * locked nearer face. Clipping is a hard stop; frustum depth and equal
   * depth of distinct residents are checked before choosing a triangle. */
  function frontRectangleRegionAt(clientX:number,clientY:number) {
    return pickFrontRectangleRegion(pickHost(), clientX, clientY);
  }

  function curveCoversRectangleRim(point:Pt,camera:THREE.PerspectiveCamera,width:number,height:number) {
    return checkCurveCoversRectangleRim(pickHost(), point, camera, width, height);
  }

  /* Ctrl+Shift+Click: true SubD control identity or ordinary solid face. */
  function pickSubObjectAt(clientX: number, clientY: number, preset: CameraPreset, strict = false): SubObjectSelection | null {
    return pickSubObject(pickHost(), clientX, clientY, preset, strict);
  }
  function pickComponentEdges(m: MarqueeState, preset: CameraPreset) {
    return pickComponentEdgeSet(pickHost(), m, preset);
  }

  function singlePhysicalEdge(x: number, y: number, preset: CameraPreset, _wrap: HTMLElement) {
    return pickSinglePhysicalEdge(pickHost(), x, y, preset);
  }

  function computeMarqueeSelection(m: MarqueeState, preset: CameraPreset): string[] {
    const pane = panesRef.current.get(preset);
    if (!pane) return [];
    const { w, h } = containerSize();
    const rect = paneRectForPreset(preset, w, h);
    return computeMarqueeMeshSelection(
      recordsRef.current, m, pane.camera, rect, new Set(lockedRef.current),
    ).filter((id) => passesMeshSelectionFilter(id));
  }

  function computeMarqueeCurveSelection(m: MarqueeState, preset: CameraPreset): string[] {
    const pane = panesRef.current.get(preset);
    if (!pane) return [];
    const { w, h } = containerSize();
    const rect = paneRectForPreset(preset, w, h);
    if (!passesSelectionFilter("curve", selectionFilterRef.current)) return [];
    return computeMarqueeCurveSelectionCore(
      curveRecordsRef.current, m, pane.camera, rect, new Set(lockedCurveRef.current),
    );
  }

  function emitCursorMove(clientX: number, clientY: number, preset: CameraPreset) {
    const pane = panesRef.current.get(preset);
    const cb = callbacksRef.current.onCursorMove;
    if (!pane || !cb) return;
    const ndc = ndcForClient(clientX, clientY, preset);
    if (!ndc) return;
    const ray = new THREE.Raycaster();
    ray.setFromCamera(ndc, pane.camera);
    const hit = new THREE.Vector3();
    /* Intersect the pick ray with the active CPlane (not just world Z=0). */
    const cp = cplaneRef.current;
    const cpNormal = cplaneZAxis(cp);
    const plane = new THREE.Plane(
      new THREE.Vector3(cpNormal[0], cpNormal[1], cpNormal[2]),
      -(cpNormal[0] * cp.origin[0] + cpNormal[1] * cp.origin[1] + cpNormal[2] * cp.origin[2]),
    );
    // Both vectors are unit length. An edge-on CPlane has no unique cursor
    // hit; camera roundoff must not turn it into a distant coordinate.
    if (Math.abs(ray.ray.direction.dot(plane.normal)) <= 1e-12) return;
    if (!ray.ray.intersectPlane(plane, hit)) return;
    let { x, y, z } = hit;
    const a = aidsRef.current;
    if (a.gridSnap && a.gridSnapStep > 0) {
      x = Math.round(x / a.gridSnapStep) * a.gridSnapStep;
      y = Math.round(y / a.gridSnapStep) * a.gridSnapStep;
      z = Math.round(z / a.gridSnapStep) * a.gridSnapStep;
    }
    const key = `${x.toFixed(3)},${y.toFixed(3)},${z.toFixed(3)}`;
    const now = performance.now();
    if (key === lastCursorRef.current.key) return;
    if (now - lastCursorRef.current.time < 16) return; /* clean throttle */
    lastCursorRef.current = { time: now, key };
    cb([x, y, z]);
  }
  /* ---------------------------------------------------------------- */
  /* Interactive Osnap + Ortho + height picking (solvers: viewport/osnap) */
  /* ---------------------------------------------------------------- */
  function findOsnapHit(clientX: number, clientY: number, preset: CameraPreset,
    facePoints?: SnapCandidate[], certify = false): SnapHit | null {
    return queryViewportOsnap(clientX, clientY, preset, {
      aids: aidsRef.current, options: optionsRef.current, layout: layoutRef.current,
      panes: panesRef.current, canvasWrapEl: canvasWrapRef.current,
      candidates: snapCandidatesRef.current, segments: snapSegmentsRef.current,
      pickedPoints: sessionRef.current?.pickedPoints,
    }, facePoints, certify ? (segment, point, t) => certifyPencilEdge(segment, point, t, preset) : undefined);
  }

  type InteractivePoint = {point:[number,number,number]; snap:SnapHit|null; gridAdjusted?:true; pencilAxis?:WorldAxis;
    pencilReference?: NonNullable<ReturnType<typeof inferPencilReference>>};
  function pencilReferenceClipped() {
    // Raycaster does not apply renderer planes; named sections still cut
    // geometry even when the separate legacy ClippingPlane is disabled.
    return clippingPlaneRef.current?.enabled || clippingSectionsRef.current?.some(section => section.enabled);
  }
  function livePencilEdge(id: string, source?: object, renderIndex?: number): PencilReferenceEdge | null {
    const {standaloneScene,extraCurves,generatedCurves,hiddenCurveIds} = referenceInputs.current;
    if (!standaloneScene || hiddenCurveIds.includes(id) || lockedCurveRef.current.includes(id) ||
        pencilReferenceClipped() || !passesSelectionFilter("curve",selectionFilterRef.current)) return null;
    const line = findPencilAuthoredOccurrence(generatedCurves ?? [],extraCurves,id,renderIndex);
    if (!line || (source && line !== source) || line.kind !== "Line" || line.closed ||
        line.bakeSource || line.points.length !== 2) return null;
    const xyz = (p:typeof line.points[number]): [number,number,number] => [p.x,p.y,p.z];
    return {source:line,a:xyz(line.points[0]!),b:xyz(line.points[1]!)};
  }
  function certifyPencilEdge(segment:SnapSegment, point:Pt, t:number, preset:CameraPreset) {
    const {curve,curveIndex,segmentIndex}=segment;
    if (!curve?.id || curveIndex===undefined || segmentIndex!==0 || !(t>0 && t<1) ||
        displayModeRef.current!=="shaded" || !livePencilEdge(curve.id,curve,curveIndex)) return undefined;
    const pane=panesRef.current.get(preset);
    if (!pane) return undefined;
    const camera=pane.camera, target=new THREE.Vector3(...point), ndc=target.clone().project(camera);
    if (![ndc.x,ndc.y,ndc.z].every(Number.isFinite) || Math.abs(ndc.x)>1 || Math.abs(ndc.y)>1 || Math.abs(ndc.z)>1)
      return undefined;
    const ray=new THREE.Raycaster();
    ray.setFromCamera(new THREE.Vector2(ndc.x,ndc.y),camera);
    const depth=target.clone().sub(ray.ray.origin).dot(ray.ray.direction);
    const near=new THREE.Vector3(ndc.x,ndc.y,-1).unproject(camera).sub(ray.ray.origin).dot(ray.ray.direction);
    const epsilon=Math.min(1e-3,Math.max(1e-6,Math.abs(depth)*1e-8));
    if (!Number.isFinite(depth) || !Number.isFinite(near) || !(depth>near)) return undefined;
    ray.near=Math.max(0,near);
    ray.far=depth+epsilon;
    if (ray.intersectObjects(recordsRef.current.map(r=>r.object).filter(o=>o.visible),false)
      .some(hit=>hit.distance<=depth+epsilon)) return undefined;
    const {w,h}=containerSize();
    const {width,height}=paneRectForPreset(preset,w,h);
    // Use the renderer's actual registered straight lines, not a coordinate-only ID
    // search. Filter Three's coarse world threshold back to one displayed pixel.
    ray.params.Line.threshold=camera instanceof THREE.PerspectiveCamera
      ? 3*depth/(camera.projectionMatrix.elements[5]!*height)
      : 3/(camera.projectionMatrix.elements[5]!*height);
    let own=false;
    for (const hit of ray.intersectObjects(curveRecordsRef.current.map(r=>r.object).filter(o=>o.visible),false)) {
      const p=hit.point.clone().project(camera);
      if (Math.abs(p.z)>1 || Math.hypot((p.x-ndc.x)*width*.5,(p.y-ndc.y)*height*.5)>1)
        continue;
      if (hit.object.userData.curveIndex!==curveIndex || hit.object.userData.curveId!==curve.id) return undefined;
      if (Math.abs(hit.distance-depth)<=epsilon) own=true;
    }
    return own ? {curve,segmentIndex,point:[...point] as Pt} : undefined;
  }
  function referencePointer(clientX:number,clientY:number,preset:CameraPreset) {
    const pane=panesRef.current.get(preset), cursor=ndcForClient(clientX,clientY,preset);
    const ray=cursor && modelRayAt(clientX,clientY,preset);
    if (!pane || !cursor || !ray) return null;
    const {w,h}=containerSize();
    return {cursor,ray:ray.ray,camera:pane.camera,size:paneRectForPreset(preset,w,h)};
  }
  function referenceScope(session: InteractiveSessionState, preset:CameraPreset) {
    const view=panesRef.current.get(preset)?.camera;
    return view && {session,view,revision:referenceInputs.current.documentRevision ?? 0};
  }
  function isSketchPencilSession(session: InteractiveSessionState | null | undefined) {
    return interactionProfileRef.current === "sketchup" && session?.commandName === "Line" && canLockAxis(session);
  }

  function computeInteractivePoint(
    clientX: number,
    clientY: number,
    preset: CameraPreset,
    shiftKey: boolean,
    capturePencilEdge = false,
    commitPackedPick = false,
  ): InteractivePoint | null {
    const session = sessionRef.current;
    if (session?.facePlane) {
      // This lock replaces the working plane for this command only. Never
      // project SmartTrack/Grid or a scene-wide snap onto the selected wall.
      const lock = session.facePlane;
      const pane = panesRef.current.get(preset), ndc = ndcForClient(clientX,clientY,preset);
      if (!pane || !ndc || meshesDataRef.current.get(lock.source.id) !== lock.source ||
          lockedRef.current.includes(lock.source.id) || clippingPlaneRef.current?.enabled) return null;
      return pickFacePlane(lock,pane.camera,ndc,recordsRef.current.map(r => r.object).filter(o => o.visible),
        points => findOsnapHit(clientX,clientY,preset,points),session.pickedPoints,pointerOrtho(aidsRef.current.ortho,shiftKey));
    }
    // Explicit axis inference outranks drawing aids. A projected point is
    // not the original object snap, so never attach a misleading snap label.
    const lock = axisLock.current;
    if (lock && session === lock.session) {
      if (lock.source === "reference") {
        const point = lock.resolve(clientX,clientY,preset);
        setAxisEndOn(!point);
        return point ? {point,snap:null} : null;
      }
      const ray = modelRayAt(clientX, clientY, preset);
      const base = session.pickedPoints[session.pickedPoints.length - 1]!;
      const projected = ray && worldAxisPoint(base, lock.axis, ray.ray);
      const point = projected && lock.source === "shift" && aidsRef.current.gridSnap
        ? pencilAxisGridPoint(base,lock.axis,projected,aidsRef.current.gridSnapStep) : projected;
      const camera = panesRef.current.get(preset)?.camera;
      const visible = point && (!isSketchPencilSession(session) || (camera && visibleSketchAxisPoint(point,camera)));
      setAxisEndOn(!visible);
      return visible && point ? { point, snap: null } : null;
    }
    const pencil = isSketchPencilSession(session);
    const autoAxis = (fallback: InteractivePoint | null): InteractivePoint | null => {
      // Real object snaps and explicit Ortho still win. Grid Snap spaces the
      // inferred distance without outranking a sketch axis.
      const aids = aidsRef.current;
      if (!session || !pencil || aids.ortho || (fallback?.snap && fallback.snap.kind !== "Grid")) return fallback;
      const donor = pencilReference.current;
      const pointer = donor?.session === session && donor.pane === preset && referencePointer(clientX,clientY,preset);
      const scope = pointer && referenceScope(session,preset);
      if (donor && pointer && scope && paneAtClient(clientX,clientY) === preset) {
        const edge = livePencilEdge(donor.id,donor.edge.source);
        const anchor = session.pickedPoints[session.pickedPoints.length-1]!;
        const relation = edge && inferPencilReference(anchor,cplaneZAxis(cplaneRef.current),[edge],scope,pointer);
        if (relation && edge) {
          const hit = pointOnPencilReference(relation,edge,scope,pointer,aids.gridSnap ? aids.gridSnapStep : 0);
          return hit && {...hit,snap:null,pencilReference:relation};
        }
      }
      const pane = panesRef.current.get(preset), ndc = ndcForClient(clientX,clientY,preset);
      const ray = ndc && modelRayAt(clientX,clientY,preset);
      if (!pane || !ndc || !ray) return fallback;
      const {w,h} = containerSize();
      const anchor = session.pickedPoints[session.pickedPoints.length-1]!;
      const candidate = inferSketchPencilAxis(anchor,ndc,ray.ray,pane.camera,paneRectForPreset(preset,w,h));
      if (!candidate) return fallback;
      const point = aids.gridSnap ? pencilAxisGridPoint(anchor,candidate.axis,candidate.point,aids.gridSnapStep)
        : candidate.point;
      if (fallback?.snap?.kind === "Grid") {
        smartTrack.clearCandidate();
      }
      return point && visibleSketchAxisPoint(point,pane.camera) ? {point,snap:null,pencilAxis:candidate.axis} : null;
    };
    const cp = cplaneRef.current;
    const n = cplaneZAxis(cp);
    const axis = preset === "top" ? 2 : preset === "front" ? 1 : preset === "right" ? 0 : null;
    const referenceFixedCoordinate = tracePlaneRef.current === preset && axis !== null && Math.abs(n[axis]) > 0.999999
      ? cp.origin[axis] : undefined;
    // In Pencil mode Shift holds an acquired inference, not Rhino temporary Ortho.
    const context = {
      referenceFixedCoordinate, cplane: cp,
      session: sessionRef.current,
      panes: panesRef.current,
      aids: aidsRef.current,
      options: optionsRef.current,
      layout: layoutRef.current,
      canvasWrapEl: canvasWrapRef.current,
      ndcForClient,
      findOsnapHit: capturePencilEdge && interactionProfileRef.current === "sketchup" && session?.commandName === "Line"
        ? (x:number,y:number,pane:CameraPreset)=>findOsnapHit(x,y,pane,undefined,true) : findOsnapHit,
    };
    let core:ReturnType<typeof computeInteractivePointCore>;
    const packedLease=packedProofRead.current?.();
    const packedScope=packedProofScope.current;
    if((packedLease||packedMixedSource.current)&&packedScope.enabled&&packedScope.osnapEnabled&&preset==="top"&&
        layoutRef.current==="single"&&interactionProfileRef.current==="rhino"&&!pencilReferenceClipped()&&
        tracePlaneRef.current===undefined&&session?.commandName==="Line"){
      const route=packedMixedSource.current
        ? packedMixedHeld.current?.route("1",{...packedScope,command:"Line",gridSnap:aidsRef.current.gridSnap})
        : packedProofHeld.current?.route(packedScope);
      if(!packedLease||!route||route.route==="blocked"||route.route==="waiting"||
          (packedMixedSource.current&&route.route==="legacy"))core=null;
      else if(route.route==="packed"){
        const proof=route.receiver.query(packedLease,context,clientX,clientY,preset,shiftKey);
        // An indexed miss is proven; pending/expired snapshots are not
        // allowed to turn into an ordinary free CPlane click.
        core=proof.state!=="ready" ? null : commitPackedPick&&proof.evidence.raw
          ? route.receiver.authorize(proof.evidence,packedLease,session) : proof.evidence.landed;
      }else core=computeInteractivePointCore(clientX,clientY,preset,pencil?false:shiftKey,context);
    }else core=computeInteractivePointCore(clientX,clientY,preset,pencil?false:shiftKey,context);
    if (!core) {
      smartTrack.clearTracking(preset);
      return autoAxis(null);
    }
    return smartTrack.guide(core, preset, cp, cplaneRef.current, language) ?? autoAxis(core);
  }
  /* ---------------------------------------------------------------- */
  /* 3D pick-point marker (dot + drop-line to z = 0) + zero-drift cache */
  /* ---------------------------------------------------------------- */
  function clearPickMarker() {
    lastHoverPickRef.current = null;
    const group = previewGroupRef.current;
    if (!group) return;
    for (const child of [...group.children]) {
      if (child.name.startsWith("pick_point_")) {
        group.remove(child);
        disposeObject(child);
      }
    }
  }

  function renderPickMarker(
    point: [number, number, number],
    snap: SnapHit | null,
    preset: CameraPreset,
    pencilAxis?: WorldAxis,
    magenta = false,
  ) {
    const group = previewGroupRef.current;
    if (!group) return;
    for (const child of [...group.children]) {
      if (child.name.startsWith("pick_point_")) {
        group.remove(child);
        disposeObject(child);
      }
    }
    const pointVec = new THREE.Vector3(point[0], point[1], point[2]);
    const pane = panesRef.current.get(preset);
    const camDist = pane ? pane.camera.position.distanceTo(pointVec) : 100;
    const radius = THREE.MathUtils.clamp(camDist * 0.014, 0.12, 2.2);
    const dot = new THREE.Mesh(
      new THREE.SphereGeometry(radius, 20, 14),
      new THREE.MeshBasicMaterial({
        color: magenta ? PENCIL_REFERENCE_COLOR : pencilAxis !== undefined ? PENCIL_AXIS_COLORS[pencilAxis] : snap ? 0xffd84d : 0x5eead4,
        transparent: true,
        opacity: 0.98,
        depthTest: false,
      }),
    );
    dot.name = "pick_point_dot";
    dot.position.copy(pointVec);
    dot.renderOrder = 20;
    group.add(dot);

    if (!magenta && pencilAxis !== 2 && Math.abs(pointVec.z) > 1e-4) {
      const ground = new THREE.Vector3(pointVec.x, pointVec.y, 0);
      const dash = THREE.MathUtils.clamp(camDist * 0.03, 0.2, 1.5);
      const dropGeo = new THREE.BufferGeometry().setFromPoints([pointVec.clone(), ground]);
      const drop = new THREE.Line(
        dropGeo,
        new THREE.LineDashedMaterial({
          color: 0xf5b93d,
          dashSize: dash,
          gapSize: dash * 0.62,
          transparent: true,
          opacity: 0.9,
          depthTest: false,
        }),
      );
      drop.name = "pick_point_drop_line";
      drop.renderOrder = 19;
      drop.computeLineDistances();
      group.add(drop);

      const groundDot = new THREE.Mesh(
        new THREE.SphereGeometry(radius * 0.55, 16, 12),
        new THREE.MeshBasicMaterial({
          color: 0xf5b93d,
          transparent: true,
          opacity: 0.85,
          depthTest: false,
        }),
      );
      groundDot.name = "pick_point_ground_dot";
      groundDot.position.copy(ground);
      groundDot.renderOrder = 19;
      group.add(groundDot);
    }
  }

  function cacheHoverPick(
    computed: InteractivePoint,
    clientX: number,
    clientY: number,
    preset: CameraPreset,
    shiftKey: boolean,
  ) {
    const entry = {
      cameraKey: pickCameraKey(preset), shiftKey, cplane: cplaneRef.current,
      session: sessionRef.current, aids: aidsRef.current,
      point: [computed.point[0], computed.point[1], computed.point[2]] as [number, number, number],
      snap: computed.snap,
      gridAdjusted: computed.gridAdjusted,
      clientX,
      clientY,
      pane: preset,
      stepIndex: sessionRef.current?.stepIndex ?? -1,
    };
    lastHoverPickRef.current = entry;
    lastComputedPickRef.current = entry;
    const pencilAxis = isSketchPencilSession(sessionRef.current)
      ? computed.pencilAxis ?? axisLock.current?.axis : undefined;
    renderPickMarker(entry.point, entry.snap, preset, pencilAxis,
      !!computed.pencilReference || axisLock.current?.source === "reference");
  }

  // The Grid Snap toggle can change snapping without moving the mouse. Refresh the same
  // interactive preview and retire Grid-derived tracks, not object guides.
  useLayoutEffect(() => {
    const last = lastHoverPickRef.current;
    smartTrack.resetGrid(aids.gridSnap, last?.pane ?? activePaneRef.current);
    if (!last?.session || last.session !== sessionRef.current || downInfoRef.current ||
        paneAtClient(last.clientX,last.clientY) !== last.pane) return;
    const next = computeInteractivePoint(last.clientX,last.clientY,last.pane,last.shiftKey);
    setInferredAxis(next?.pencilAxis ?? null);
    setHoverSnap(next?.snap ?? null);
    if (!next) { clearPickMarker(); return; }
    cacheHoverPick(next,last.clientX,last.clientY,last.pane,last.shiftKey);
    callbacksRef.current.onViewportHoverPoint?.(next.point,next.snap);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [aids.gridSnap, aids.gridSnapStep]);

  /* ---------------------------------------------------------------- */
  /* Gumball live preview + delta                                      */
  /* ---------------------------------------------------------------- */
  const faceMask = useRef<{ hide(): void; restore(): void } | null>(null);
  const previewFrame = useRef<number | null>(null);

  // The native Gumball and React HUD share one transaction owner; all mutable inputs are live refs.
  const gestureOwner = useRef<ReturnType<typeof createGumballGestureSession> | null>(null);
  const {
    applyGumballPreview, startGumballDrag, commitRhinoGumballDrag, cancelHandleDrag, cancelFaceDrag,
    resetCustomGumballPivot, latchFaceCopy, settleSurfaceExtrude, clearPushPullPreview, paintFaceShell,
    previewGumballExtrude, openGumballNumericInput, applyGumballNumericInput, cancelGumballNumericInput,
  } = gestureOwner.current ??= createGumballGestureSession({
    pivotRef, gumballRef, subObjectDragRef, subObjectRef, meshesDataRef, curvesDataRef, recordsRef,
    curveRecordsRef, selectedRef, lockedRef, selectedCurveRef, lockedCurveRef, selectedLightIdRef,
    selectedAnnotationIdRef, optionsRef, aidsRef, interactionProfileRef, sessionRef, callbacksRef,
    gumballSnapshotRef, blockDrags, exactGumballSnapshots, exactUi, exactBinding, kernelDisplayRef,
    auxDragRef, gumballCenterDragRef, customGumballPivotRef, gumballCopyRef, gumballDraggingRef,
    altKeyHeldRef, ctrlKeyHeldRef, staticOrbitKey, surfaceExtrudeLease, gumballNumericRef,
    gumballNumericInputRef, mountRef, canvasWrapRef, panesRef, activePaneRef, paneRectForPreset,
    previewGroupRef, pushPullPreviewRef, subObjectGroupRef, faceMask, previewFrame, setPushPullUi,
    setGumballCopy, setGumballDraggingUi, setExactScaleFeedback, setGumballNumeric,
    setGumballNumericText, updateControlsEnabled,
    revokeCurvePilot() {
      if (!CAD_DISPLAY_PILOT || !rendererRef.current) return;
      const slot = cadPilotByRenderer?.get(rendererRef.current);
      // Preview matrices can outlive the gesture; only a geometry generation change requalifies curves.
      if (slot) { slot.curveSource = undefined; slot.pilot?.curves.revoke(); }
    },
  });

  useEffect(() => {
    const { active, edit, copy } = subObjectDragRef.current;
    if (active && copy && (copy.face !== subObjectSelection || (copy.lease && !copy.lease.isCurrent()))) {
      cancelFaceDrag();
      return;
    }
    if (active && edit && (!edit.isCurrent() || edit.face !== subObjectSelection ||
        edit.source !== meshesDataRef.current.get(edit.source.id) ||
        lockedMeshIds.includes(edit.source.id) || hiddenMeshIds.includes(edit.source.id) ||
        edit.extrude !== (resolvedOptions.modelingAids.pushPullMode !== "extend"))) cancelFaceDrag();
  }); // Check active gesture even on selection-only and document revision changes.

  useLayoutEffect(() => {
    if (!surfaceExtrudeLease.current || surfaceExtrudeLease.current.isCurrent()) return;
    if (gumballNumericRef.current?.handle.surfaceExtrude) cancelGumballNumericInput();
    else cancelHandleDrag();
  });

  /* ================================================================== */
  /* One-time Three.js setup: renderer, panes, controls, gumball        */
  /* ================================================================== */
  useEffect(() => {
    const mount = canvasWrapRef.current;
    if (!mount) return;

    const renderer = new THREE.WebGLRenderer({
      antialias: true,
      powerPreference: "high-performance",
      preserveDrawingBuffer: true,
    });
    renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    applyEffectivePixelRatio(renderer);
    renderer.setSize(mount.clientWidth || 1, mount.clientHeight || 1);
    renderer.outputColorSpace = THREE.SRGBColorSpace;
    renderer.localClippingEnabled = true;
    renderer.shadowMap.enabled = true;
    renderer.shadowMap.type = THREE.PCFSoftShadowMap;
    const sunOrbit = createSunOrbitReuse();
    renderer.domElement.addEventListener("webglcontextlost", sunOrbit.invalidate);
    renderer.domElement.addEventListener("webglcontextrestored", sunOrbit.invalidate);
    mount.appendChild(renderer.domElement);
    renderer.domElement.style.display = "block";
    renderer.domElement.dataset.modelViewport = "true";
    rendererRef.current = renderer;
    const updateGraphicsStatus = () => setSoftwareRenderer(isSoftwareRenderer(renderer.getContext()));
    updateGraphicsStatus();
    renderer.domElement.addEventListener("webglcontextrestored", updateGraphicsStatus);

    const scene = new THREE.Scene();
    scene.background = new THREE.Color(0x191c22);
    sceneRef.current = scene;
    referencePlanesRef.current = createReferencePlanes(scene, quadFrames.invalidate);
    const cadOwner = createCadReferenceRenderOwner(scene, state => {
      setCadRenderState(state);
      quadFrames.invalidate();
      if (state === "ready") fitReadyCad();
    });
    cadRenderOwnerRef.current = cadOwner;
    const gl=CAD_DISPLAY_PILOT?renderer.getContext():undefined;
    const pilotSlot=CAD_DISPLAY_PILOT&&typeof WebGL2RenderingContext!=="undefined"&&
      gl instanceof WebGL2RenderingContext&&admitsCadPilotGpu(gl)?newCadPilotSlot():undefined;
    if(CAD_DISPLAY_PILOT&&pilotSlot){updateCadPilotScene(pilotSlot);cadPilotByRenderer?.set(renderer,pilotSlot);}
    const cadContextLost = CAD_DISPLAY_PILOT&&pilotSlot?()=>{
      cadOwner.contextLost();
      releaseCadPilotSlot(pilotSlot);
    }:()=>cadOwner.contextLost();
    const cadContextRestored = () => cadOwner.contextRestored();
    renderer.domElement.addEventListener("webglcontextlost",cadContextLost);
    renderer.domElement.addEventListener("webglcontextrestored",cadContextRestored);
    syncCadRenderOwner();


    /* Q-10B: procedural Studio PBR environment (PMREM-baked, no HDRI URLs).
       Graceful fallback: bake returns null when PMREM is unsupported. */
    if (shouldUseStudioEnvironment(displayModeRef.current)) {
      const studioTex = bakeProceduralStudioEnvironment(renderer);
      if (studioTex) {
        studioEnvTextureRef.current = studioTex;
        scene.environment = studioTex;
      }
    }

    /* Lights: hemisphere + warm key + cool rim + fill (+ ambient for Rendered) */
    const hemi = new THREE.HemisphereLight(0xdfe9ff, 0x33291d, 1.05);
    scene.add(hemi);
    hemiRef.current = hemi;
    const ambient = new THREE.AmbientLight(0xfff1dd, 0.35);
    scene.add(ambient);
    ambientRef.current = ambient;
    const key = new THREE.DirectionalLight(0xfff2df, 2.4);
    key.position.set(55, -42, 85);
    key.castShadow = false;
    key.shadow.mapSize.set(2048, 2048);
    key.shadow.camera.left = -90;
    key.shadow.camera.right = 90;
    key.shadow.camera.top = 90;
    key.shadow.camera.bottom = -90;
    key.shadow.camera.near = 1;
    key.shadow.camera.far = 400;
    key.shadow.bias = -0.0005;
    key.target.position.set(0, 0, 0);
    scene.add(key);
    scene.add(key.target);
    keyLightRef.current = key;
    const rim = new THREE.DirectionalLight(0x7fb4ff, 1.15);
    rim.position.set(-60, 44, 26);
    scene.add(rim);
    const fill = new THREE.DirectionalLight(0xffffff, 0.4);
    fill.position.set(-20, -60, 30);
    scene.add(fill);

    /* Rhino-style XY construction plane grid (Z = 0), rebuilt live from options.grid */
    const initialOpts = optionsRef.current;
    const gridGroup = buildCPlaneGrid(initialOpts?.grid, false, cplaneRef.current, displayMode);
    gridGroup.visible = aidsRef.current.showGrid && (initialOpts?.grid.showGrid ?? true);
    scene.add(gridGroup);
    gridRef.current = gridGroup;

    /* XYZ axes: red X, green Y, blue Z (visibility follows options.grid.showAxes) */
    const axesGroup = buildOriginAxes();
    axesGroup.visible = initialOpts?.grid.showAxes ?? true;
    scene.add(axesGroup);
    axesGroupRef.current = axesGroup;

    /* Ground shadow-catcher (Rendered/Arctic architectural sun shadows on site) */
    const shadowCatcher = buildGroundShadowCatcher();
    scene.add(shadowCatcher);
    shadowCatcherRef.current = shadowCatcher;

    /* Wave P-4H2: procedural volumetric cloud sky dome (quality-gated). */
    const cloudDome = createVolumetricCloudDome(2400);
    cloudDome.mesh.visible = false;
    scene.add(cloudDome.mesh);
    cloudDomeRef.current = cloudDome;

    /* Sub-object highlight + live PushPull replacement shell. */
    const subObjectGroup = new THREE.Group();
    subObjectGroup.name = "RhinoSubObjectHighlight";
    scene.add(subObjectGroup);
    subObjectGroupRef.current = subObjectGroup;
    const pushPullGroup = new THREE.Group();
    pushPullGroup.name = "RhinoPushPullPreview";
    scene.add(pushPullGroup);
    pushPullPreviewRef.current = pushPullGroup;

    const model = new MultiViewModel();
    model.name = "Tomo3DModel";
    scene.add(model);
    modelRef.current = model;
    const kernelDisplay=new KernelReadDisplay();
    scene.add(kernelDisplay.group);
    kernelDisplayRef.current=kernelDisplay;

    /* Live rubber-band preview group for interactive commands. */
    const previewGroup = new THREE.Group();
    previewGroup.name = "RhinoInteractivePreview";
    scene.add(previewGroup);
    previewGroupRef.current = previewGroup;

    /* Q-9B: SmartTrack guide rays + SmartPoint ring markers (dedicated
       group so preview rebuilds never wipe the live guides). */
    const smartTrackGroup = new THREE.Group();
    smartTrackGroup.name = "RhinoSmartTrack";
    scene.add(smartTrackGroup);
    smartTrackGroupRef.current = smartTrackGroup;

    const {pivot,gumball}=mountViewportGumball({
      scene,domElement:renderer.domElement,owner:pointerOwner,
      toNdc: (cx, cy) => ndcForClient(cx, cy, activePaneRef.current),
      getCamera: () => panesRef.current.get(activePaneRef.current)?.camera ?? null,
      isCopy: () => gumballCopyRef.current,
      onHoverChange: handle => {
        setCutHover(handle?.kind === "cut");
        setSurfaceAxisHover(handle?.surfaceExtrude ? handle.axisIndex : null);
      },
      onBeginSurfaceExtrude: axis => {
        if (gumballNumericRef.current) cancelGumballNumericInput();
        settleSurfaceExtrude();
        const host = callbacksRef.current.surfaceExtrude;
        if (!host || selectedRef.current.length !== 1 || selectedRef.current[0] !== host.sourceId ||
            selectedCurveRef.current.length || subObjectRef.current || sessionRef.current) return false;
        const edit = host.begin(axis.toArray());
        if (!edit) return false;
        surfaceExtrudeLease.current = edit;
        return true;
      },
      onCutChange:state=>{
        gumballDraggingRef.current=!!state;
        updateControlsEnabled();
        setCutStatus(state);
      },
      onDragStart: startGumballDrag,
      centerDragging:()=>!!gumballCenterDragRef.current,
      onPreview:applyGumballPreview,
      mapPointerScale:(raw,axisIndex,uniform)=>{
        const snap=gumballSnapshotRef.current;
        if(!snap||!exactGumballSnapshots.current.has(snap))return raw;
        const factor=exactPointerScaleFactorV2(raw), axis=uniform?"XYZ":("XYZ"[axisIndex]??"XYZ");
        setExactScaleFeedback(previous=>previous?.axis===axis&&previous.factor===factor?previous:{axis,factor});
        return factor;
      },
      onCommit: (res) => commitRhinoGumballDrag(res),
      onCancel: cancelHandleDrag,
      resetCenter:()=>{cancelFaceDrag();auxDragRef.current=null;resetCustomGumballPivot();},
      onClick:openGumballNumericInput,
      onExtrudePreview: (distance, axisWorld, active) =>
        previewGumballExtrude(distance, axisWorld, active),
    });
    pivotRef.current=pivot;
    gumballRef.current=gumball;
    const gumballShaders=createGumballShaderWarmup(renderer,gumball.root,scene);
    const firstGumballPaint=createGumballFirstPaintGate();
    const resetGumballPaint=()=>{gumballShaders.reset();firstGumballPaint.reset();quadFrames.invalidate();};
    renderer.domElement.addEventListener("webglcontextrestored",resetGumballPaint);

    /* --- one camera + OrbitControls per preset --- */
    const startAspect = (mount.clientWidth || 1) / Math.max(1, mount.clientHeight || 1);
    const panes = createPaneCameras(renderer.domElement, startAspect);
    panesRef.current = panes;
    /* Wave P-4H2: DRS dips the render resolution while the camera orbits. */
    const stopWatchingCanvas = quadFrames.listen(renderer.domElement, event =>
      event instanceof PointerEvent && isDomOnlyMarqueeMove(event));
    const onOrbitStart = () => { orbitingRef.current = true; staticOrbitKey.current = {}; };
    const onOrbitEnd = () => { orbitingRef.current = false; };
    panes.forEach((p) => {
      p.controls.addEventListener("change", quadFrames.invalidate);
      p.controls.addEventListener("start", onOrbitStart);
      p.controls.addEventListener("end", onOrbitEnd);
    });

    syncCameraSizes();
    updateControlsEnabled();

    const viewportSize=new THREE.Vector2();
    const resize = () => {
      const w = mount.clientWidth, h = mount.clientHeight;
      if(w<=0||h<=0)return;
      const current=renderer.getSize(viewportSize);
      if(current.x!==w||current.y!==h) renderer.setSize(w, h);
      syncCameraSizes();
      quadFrames.invalidate();
    };
    syncSizesRef.current = resize;
    const ro = new ResizeObserver(resize);
    ro.observe(mount);
    resize();

    /* --- render loop: ONE renderer, scissor-tested panes --- */
    let raf = 0;
    let lastFrameTime = performance.now();
    let lastOrbiting = orbitingRef.current;
    const takeLod = createSettledLodGate();
    const cameraSettled = createCameraSettledCheck();
    let lodFrame = 0;
    let lodLastMs = 0;
    let lodSettling = false;
    /* Orbit-perf guard: while the camera orbits, the full-model LOD walk
       (below) is deferred — a transient dip like dynamic resolution —
       and runs on the first post-orbit frame, so the settled view
       matches the eager path. */
    let lodPendingAfterOrbit = false;
    /* Focus-loss recovery for a lost OrbitControls "end": that event is
       dispatched only from OrbitControls' pointerup/pointercancel path, so
       Alt-Tab / hiding the tab mid-orbit can swallow it and strand
       orbitingRef=true — the LOD walk below would stay deferred forever
       and dynamic resolution would stay dipped. Window blur and tab-hidden
       are window-level interruptions, unlike a per-pointer pointercancel:
       OrbitControls ends a pinch only when its last tracked pointer goes,
       so one finger cancelling must not end the gesture here, and neither
       event can fire mid-gesture in a focused, visible window. Resetting
       here therefore cannot race a normal multi-touch orbit, while the
       explicit pending flag also covers a blur landing before the loop
       below has seen the orbit-start transition. The guard keeps the
       blur + visibilitychange pair (both may fire) idempotent. */
    const endOrbitOnFocusLoss = () => {
      if(pointerOwner.mode==="dragging") cancelHandleDrag();
      else if(pointerOwner.cancel("canvas")){
        downInfoRef.current=null;
        ctrlDollyRef.current=null;
        finishGripDrag();
        setMarquee(null);
        updateControlsEnabled();
      }
      if (!orbitingRef.current) return;
      orbitingRef.current = false;
      lodPendingAfterOrbit = true;
    };
    const onVisibilityChange = () => {
      quadFrames.invalidate();
      if (document.visibilityState === "hidden") endOrbitOnFocusLoss();
    };
    window.addEventListener("blur", endOrbitOnFocusLoss);
    document.addEventListener("visibilitychange", onVisibilityChange);
    /* Reused scratch objects for the turntable / cloud-dome math below. */
    const turntableOffset = new THREE.Vector3();
    const turntableSpherical = new THREE.Spherical();
    const turntablePos = new THREE.Vector3();
    const cloudSunDir = new THREE.Vector3();
    const marqueeSkyTime = createMarqueeSkyClock();
    const marqueeSkyCameraSettled = createCameraSettledCheck();
    /* Per-pane gumball refresh: update() rebases scale/billboards for
       the given camera, so it must run for every rendered pane. */
    const updateGumballForCamera = (camera: THREE.PerspectiveCamera | THREE.OrthographicCamera) => {
      const gumball = gumballRef.current;
      if (!gumball) return;
      gumball.update(camera);
    };
    const loop = () => {
      raf = requestAnimationFrame(loop);
      const now = performance.now();
      const dt = Math.min(Math.max((now - lastFrameTime) / 1000, 0), 0.1);
      lastFrameTime = now;
      const w = mount.clientWidth || 1;
      const h = mount.clientHeight || 1;
      const active = panes.get(activePaneRef.current);
      previewOrbit.current?.update(orbitingRef.current, selectedRef.current);
      if (orbitingRef.current !== lastOrbiting) {
        lastOrbiting = orbitingRef.current;
        applyEffectivePixelRatio(renderer);
        if (lastOrbiting) {
          /* Orbit start: defer the LOD walk until the first post-orbit
             frame (below). Shadow-map behavior is untouched, so there
             is no frozen state to restore if an orbit-end is missed. */
          lodPendingAfterOrbit = true;
        }
      }
      /* Turntable: smooth perspective azimuth orbit (~0.24 rad/s, dt-based),
         paused while the user drags the camera / gumball / a PointsOn grip. */
      if (
        turntableRef.current &&
        !gumballDraggingRef.current &&
        !gripDragRef.current &&
        !ctrlDollyRef.current &&
        !downInfoRef.current
      ) {
        const persp = panes.get("perspective");
        if (persp && persp.camera instanceof THREE.PerspectiveCamera) {
          const offset = turntableOffset.copy(persp.camera.position).sub(persp.target);
          if (offset.lengthSq() > 1e-12) {
            const spherical = turntableSpherical.setFromVector3(offset);
            spherical.theta += 0.24 * dt;
            persp.camera.position.copy(persp.target).add(turntablePos.setFromSpherical(spherical));
            persp.camera.lookAt(persp.target);
            persp.controls.target.copy(persp.target);
          }
        }
      }
      if (active && !gumballDraggingRef.current) active.controls.update();

      const down = downInfoRef.current;
      const domOnlyMarquee = !!down?.domOnlyMarquee && canPaintOnlyMarquee(down);
      // Preserve the decorative sky only when the camera is independently
      // settled. Damping/dolly, tools and other live work keep their own
      // render signals; pausing this clock does not pause the renderer.
      const canPauseSky = domOnlyMarquee && !lodPendingAfterOrbit && !!active &&
        marqueeSkyCameraSettled(active.camera);
      /* Wave P-4H2: volumetric cloud dome follows the active camera. */
      const dome = cloudDomeRef.current;
      let driftingClouds = false;
      if (dome) {
        const q = gfxQualityRef.current;
        // Zero is the slider's static sky, not a missing legacy preference.
        const speed = cloudDriftSpeed(q.cloudSpeed);
        const mode = displayModeRef.current;
        const trayColor = sketchUpTrayBackground(optionsRef.current,interactionProfileRef.current,mode);
        const showClouds = !trayColor && q.volumetricClouds &&
          (mode === "rendered" || mode === "concept" || mode === "shaded");
        dome.mesh.visible = showClouds;
        const pauseSky = showClouds && speed > 0 && canPauseSky;
        const skyTime = marqueeSkyTime(now, pauseSky);
        driftingClouds = showClouds && speed > 0 && !pauseSky;
        if (showClouds && active && !pauseSky) {
          const sunDir = keyLightRef.current
            ? cloudSunDir.copy(keyLightRef.current.position).normalize()
            : cloudSunDir.set(0.45, -0.35, 0.82);
          dome.update({
            elapsedSec: (skyTime / 1000) * speed,
            sunDirection: sunDir,
            coverage: q.cloudCoverage,
            speed,
            cameraPos: active.camera.position,
            skyStyle: mode === "concept" ? "concept" : "day",
          });
        }
      }

      // Leave RAF + controls running. Reuse the preserved image only for a
      // settled, unattended single view or the existing static quad composite.
      const live = driftingClouds || !!turntableRef.current ||
        orbitingRef.current || lodPendingAfterOrbit || gumballDraggingRef.current ||
        !!gripDragRef.current || !!ctrlDollyRef.current || (!!down && !domOnlyMarquee) || !!sessionRef.current;
      // One selected mesh among ordinary opaque Shaded meshes. orbitEdge excludes anchored,
      // preview, locked and preset-material meshes. Selection changes invalidate
      // via the React effect; canvas capture wakes hover even over a handle.
      const settledHandles = !gumball.dragging && !gumballCenterDragRef.current &&
        !gumballNumericRef.current && !subObjectDragRef.current.edit && !faceMask.current;
      const idleSelection = gumball.root.visible && settledHandles && selectedRef.current.length === 1 &&
        idleMeshIds.current?.has(selectedRef.current[0]) && !curveRecordsRef.current.length;
      // Curve count is not activity. Reuse a settled frame only when this
      // exact, already-painted standalone Line/Arc selection was certified.
      const idleCurves = settledHandles && !selectedRef.current.length &&
        appliedIdleCurveSelection.current === selectedCurveRef.current &&
        !previewGroupRef.current?.children.length && previewFrame.current === null;
      const frame = quadFrames.take(now, live || (layoutRef.current !== "4view" && (
        (displayModeRef.current !== "shaded" && displayModeRef.current !== "wireframe") ||
        !active || active.preset !== cameraPresetRef.current || (!!selectedRef.current.length && !idleSelection) ||
        (!!selectedCurveRef.current.length && !idleCurves) || !!selectedLightIdRef.current || !!selectedAnnotationIdRef.current ||
        !!auxDragRef.current || !!gumballSnapshotRef.current || !!subObjectRef.current || !!pointsOnRef.current ||
        !cameraSettled(active.camera) // Pointer events already invalidate the preserved frame in quadFrames.listen.
      )));
      // A selection/model edit can land inside the LOD throttle window.
      // Allow one final pass when that window closes before staying idle.
      if (frame === "skip" && (!lodSettling || now - lodLastMs <= 120)) return;
      lodSettling = frame === "wake";

      /* Wave P-4H2: distance/screen-space LOD + small-feature culling,
         throttled to ~8 frames / 120ms so it costs nothing per frame.
         Orbit-perf: that pass traverses every model object and forces a
         matrix-world update, so while the user is orbiting it is deferred
         wholesale (pending flag) and runs once on the first post-orbit
         frame at the settled camera — same function, same camera, and a
         fresh selection set from the live selection ref, hence identical
         final visibility and shadows. */
      lodFrame += 1;
      if (modelRef.current && active && (lodPendingAfterOrbit || lodFrame % 8 === 0 || now - lodLastMs > 120)) {
        if (orbitingRef.current) {
          lodPendingAfterOrbit = true;
        } else {
          // The LOD cache is independent of the preserved frame gate.
          // A model rebuild rotates this token; a drag invalidates it.
          const settledKey = layoutRef.current !== "4view" && !lodPendingAfterOrbit &&
            !selectedRef.current.length && !selectedCurveRef.current.length &&
            !gumballDraggingRef.current && !gumballSnapshotRef.current &&
            !sessionRef.current && !gripDragRef.current && !ctrlDollyRef.current &&
            !downInfoRef.current && !turntableRef.current && !dome?.mesh.visible
            ? staticOrbitKey.current : undefined;
          lodPendingAfterOrbit = false;
          lodLastMs = now;
          lodSettling = false;
          const quadViews = layoutRef.current === "4view" ? FOUR_PRESETS.flatMap(preset => {
            const pane = panes.get(preset);
            if (!pane) return [];
            return [{ camera: pane.camera, viewportHeightPx: paneRectForPreset(preset, w, h).height }];
          }) : [];
          const lodCamera = quadViews[0]?.camera ?? active.camera;
          const lodHeight = quadViews[0]?.viewportHeightPx ?? h;
          if (takeLod(now, settledKey, lodCamera, lodHeight, gfxQualityRef.current)) {
            // LOD owns normal visibility. Preserve its latest decision behind
            // the candidate shell without ever drawing both at once.
            faceMask.current?.restore();
            applySceneLodAndCulling(
              modelRef.current,
              lodCamera,
              lodHeight,
              gfxQualityRef.current,
              new Set(selectedRef.current),
              quadViews.slice(1),
            );
            faceMask.current?.hide();
          }
        }
      }

      const staticKey = orbitingRef.current && !gumballDraggingRef.current &&
        !gumballSnapshotRef.current && !selectedRef.current.length && !selectedCurveRef.current.length
        ? staticOrbitKey.current : undefined;
      const repaintGizmo=firstGumballPaint.draw(gumball.root,exactUi.current.exactBodyIdV2,prepareGizmo=>{
      if (layoutRef.current !== "4view") {
        const pane = panes.get(cameraPresetRef.current) ?? active;
        if (!pane) return false;
        prepareGizmo(()=>updateGumballForCamera(pane.camera));
        renderer.setScissorTest(false);
        renderer.setViewport(0, 0, w, h);
        const drawPilot=CAD_DISPLAY_PILOT&&pilotSlot?()=>{
          if(pilotSlot.state!=="retired"){
            // One certified subset of ordinary scenes. This is never the
            // offscreen capture, four views, hit testing, or an edit pass.
            const top=pilotSlot.allowed&&pilotSlot.ordinaryAnnotations&&pane.preset==="top"&&
              cameraPresetRef.current==="top"&&active?.preset==="top"&&
              (displayModeRef.current==="wireframe"||displayModeRef.current==="shaded")&&settledHandles&&
              !selectedRef.current.length&&!gumballSnapshotRef.current&&!auxDragRef.current&&!subObjectRef.current&&
              !pointsOnRef.current&&!selectedLightIdRef.current&&!selectedAnnotationIdRef.current&&
              !clippingPlaneRef.current?.enabled&&!clippingSectionsRef.current?.some(section=>section.enabled)&&
              !previewGroupRef.current?.children.length&&previewFrame.current===null;
            // The previously verified trusted Rhino Top RMB receipt protects
            // curves only. Text stays native for every moving-camera frame.
            const pan=top&&down?.selectedCadTopPan&&down.navigationDragged&&down.orbitRecords===recordsRef.current&&
              !down.sunOrbitInterrupted&&pointerOwner.mode==="orbiting"&&orbitingRef.current&&
              interactionProfileRef.current==="rhino"&&active?.controls.enabled&&active.controls.enablePan&&
              !down.sessionAtDown&&!sessionRef.current&&!driftingClouds&&!turntableRef.current&&
              !ctrlDollyRef.current&&!gripDragRef.current&&!gumballDraggingRef.current&&!gumballRef.current?.dragging;
            const still=top&&!live&&!down;
            const curves=!!(pilotSlot.curveSource&&(still||pan)&&
              selectedCurveRef.current.length===pilotSlot.curveSource.records.length);
            const text=!!(still&&draftingLayer.group&&annotationsRef.current.length>=512);
            if(!pilotSlot.pilot&&(curves||text))
              loadCadPilotSlot(pilotSlot,()=>import("../viewport/cadDisplayPilot"),quadFrames.invalidate);
            const pilot=pilotSlot.pilot;
            if(pilot){
              if(!text)pilot.text.dispose(); // avoid holding stale/source or moving-view copies
              if(curves||text){
                const ordinary=()=>renderer.render(scene,pane.camera);
                const drawText=text?()=>pilot.text.render(renderer,scene,pane.camera,draftingLayer.group??undefined,
                  true,selectedAnnotationIdRef.current,ordinary):ordinary;
                if(curves)pilot.curves.render(scene,pane.camera,selectedCurveRef.current,drawText);
                else drawText();
                return true;
              }
            }
          }
          return false;
        }:undefined;
        const draw = (key?: object) => {
          if (key) model.renderViews([pane.camera], camera => renderer.render(scene, camera), key);
          else if (!CAD_DISPLAY_PILOT||!drawPilot?.()) renderer.render(scene, pane.camera);
        };
        const down = downInfoRef.current, pass = denseOrbit.current;
        if (pass && orbitingRef.current && down?.navigationDragged && down.orbitRecords === recordsRef.current &&
            down.pane === "perspective" && pane.camera instanceof THREE.PerspectiveCamera &&
            displayModeRef.current === "shaded" && gfxQualityRef.current.lodEnabled &&
            !down.interactive && !sessionRef.current && !gripDragRef.current && !ctrlDollyRef.current &&
            !gumballDraggingRef.current && !gumballSnapshotRef.current && !turntableRef.current &&
            !subObjectRef.current && !pointsOnRef.current && !clippingPlaneRef.current?.enabled &&
            !clippingSectionsRef.current?.some(section => section.enabled)) {
          // Mesh selection changes materials and edge visibility, not transforms.
          // This dense orbit excludes live edits; the Gumball is a scene sibling.
          const key = selectedCurveRef.current.length ? undefined : staticOrbitKey.current;
          const sun = keyLightRef.current;
          const view = pane.camera;
          const stableSun = staticKey && sun && sunOrbitModel.current && down.interactionProfile === "rhino" &&
            interactionProfileRef.current === "rhino" && down.button === 2 && !down.sunOrbitInterrupted &&
            !sceneLightsRef.current?.length && !faceMask.current && previewFrame.current === null &&
            renderer.shadowMap.enabled && renderer.shadowMap.autoUpdate && !renderer.shadowMap.needsUpdate &&
            renderer.shadowMap.type === THREE.PCFSoftShadowMap;
          pass(view, h, gfxQualityRef.current.lodEdgeCullPx, selectedRef.current, () =>
            sunOrbit.render(stableSun ? { key:staticKey, camera:view, sun, model, records:recordsRef.current } : undefined,
              () => draw(key)));
        } else {
          sunOrbit.invalidate();
          draw(staticKey);
        }
      } else {
        if(CAD_DISPLAY_PILOT)pilotSlot?.pilot?.text.dispose();
        sunOrbit.invalidate();
        renderer.setScissorTest(true);
        let drew=false;
        model.renderViews(FOUR_PRESETS, (preset) => {
          const pane = panes.get(preset);
          if (!pane) return;
          drew=true;
          const rect = paneRectForPreset(preset, w, h);
          const yBottom = h - (rect.top + rect.height); /* WebGL origin is bottom-left */
          renderer.setViewport(rect.left, yBottom, rect.width, rect.height);
          renderer.setScissor(rect.left, yBottom, rect.width, rect.height);
          prepareGizmo(()=>updateGumballForCamera(pane.camera));
          renderer.render(scene, pane.camera);
        }, staticKey);
        renderer.setScissorTest(false);
        return drew;
      }
      return true;
      });
      if(repaintGizmo)quadFrames.invalidate();
      if(active&&aidsRef.current.gumball&&mount.clientWidth>0&&mount.clientHeight>0)gumballShaders.afterDraw(active.camera);
    };
    loop();

    return () => {
      cancelAnimationFrame(raf);
      gumballShaders.dispose();
      renderer.domElement.removeEventListener("webglcontextrestored",resetGumballPaint);
      stopWatchingCanvas();
      gripDragRef.current = null;
      gripHandlesRef.current = [];
      hoverGripMeshRef.current = null;
      activeGripRef.current = null;
      if (pointsOnGroupRef.current) {
        scene.remove(pointsOnGroupRef.current);
        disposeObject(pointsOnGroupRef.current);
        pointsOnGroupRef.current = null;
      }
      if (clipGizmoGroupRef.current) {
        scene.remove(clipGizmoGroupRef.current);
        disposeObject(clipGizmoGroupRef.current);
        clipGizmoGroupRef.current = null;
      }
      ro.disconnect();
      window.removeEventListener("blur", endOrbitOnFocusLoss);
      document.removeEventListener("visibilitychange", onVisibilityChange);
      panes.forEach((p) => {
        p.controls.removeEventListener("change", quadFrames.invalidate);
        p.controls.removeEventListener("start", onOrbitStart);
        p.controls.removeEventListener("end", onOrbitEnd);
        p.controls.dispose();
      });
      panes.clear();
      panesRef.current = new Map();
      draftingLayer.clear();
      settleSurfaceExtrude();
      subObjectDragRef.current.copy?.lease?.cancel();
      gumball.dispose();
      gumballRef.current = null;
      exactMeshPass.clear();
      curveDisplay.clear();
      if(CAD_DISPLAY_PILOT&&pilotSlot){releaseCadPilotSlot(pilotSlot);cadPilotByRenderer?.delete(renderer);}
      disposeObject(model);
      disposeObject(previewGroup);
      disposeObject(smartTrackGroup);
      disposeObject(gridGroup);
      disposeObject(axesGroup);
      disposeObject(subObjectGroup);
      disposeObject(pushPullGroup);
      disposeObject(shadowCatcher);
      scene.remove(cloudDome.mesh);
      cloudDome.dispose();
      cloudDomeRef.current = null;
      if (studioEnvTextureRef.current) {
        if (scene.environment === studioEnvTextureRef.current) scene.environment = null;
        studioEnvTextureRef.current.dispose();
        studioEnvTextureRef.current = null;
      }
      renderer.domElement.removeEventListener("webglcontextlost",cadContextLost);
      renderer.domElement.removeEventListener("webglcontextrestored",cadContextRestored);
      cadOwner.dispose();
      cadRenderOwnerRef.current = null;
      lastCadAssets.current = undefined;
      pendingCadFit.current = undefined;
      referencePlanesRef.current?.dispose();
      referencePlanesRef.current = null;
      kernelDisplay.dispose();
      kernelDisplayRef.current=null;
      scene.traverse((obj) => {
        const m = obj as THREE.Mesh;
        if (m.geometry) m.geometry.dispose();
      });
      renderer.domElement.removeEventListener("webglcontextrestored", updateGraphicsStatus);
      renderer.domElement.removeEventListener("webglcontextlost", sunOrbit.invalidate);
      renderer.domElement.removeEventListener("webglcontextrestored", sunOrbit.invalidate);
      renderer.dispose();
      if (renderer.domElement.parentElement === mount) {
        mount.removeChild(renderer.domElement);
      }
      rendererRef.current = null;
      sceneRef.current = null;
      modelRef.current = null;
      previewGroupRef.current = null;
      smartTrackGroupRef.current = null;
      gridRef.current = null;
      axesGroupRef.current = null;
      shadowCatcherRef.current = null;
      subObjectGroupRef.current = null;
      clearPushPullPreview();
      pushPullPreviewRef.current = null;
      hemiRef.current = null;
      pivotRef.current = null;
      gumballRef.current = null;
      ambientRef.current = null;
      keyLightRef.current = null;
      syncSizesRef.current = null;
      recordsRef.current = [];
      appliedIdleCurveSelection.current = undefined;
      idleMeshIds.current = undefined;
      curveRecordsRef.current = [];
      pickCurvesRef.current = [];
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  /* ================================================================== */
  /* Keep single-key tool shortcuts local to the model canvas.         */
  /* ================================================================== */
  useEffect(() => {
    const canvas = rendererRef.current?.domElement;
    if (!canvas || interactionProfile !== "sketchup") return;
    canvas.tabIndex = -1;
    const pull = installSketchPull(canvas, {
      owner: pointerOwner,
      host: () => sketchPullRef.current,
      key(starting) {
        if (layoutRef.current !== "single" || cameraPresetRef.current !== "perspective" ||
            turntableRef.current || clippingPlaneRef.current?.enabled || clippingSectionsRef.current?.some(s=>s.enabled) ||
            gumballNumericRef.current || (sessionRef.current && !(starting && canSketchPullReplace(sessionRef.current)))) return "";
        const camera = panesRef.current.get("perspective")?.camera;
        const pose = pickCameraKey("perspective");
        return camera && pose ? camera.uuid + "," + pose : "";
      },
      ray({clientX,clientY}) {
        const ndc = ndcForClient(clientX,clientY,"perspective");
        const pane = panesRef.current.get("perspective");
        if (!ndc || !pane) return;
        const caster = new THREE.Raycaster();
        caster.setFromCamera(ndc,pane.camera);
        return caster.ray;
      },
      frameV2:()=>exactBinding.current?.view,
      pickV2({clientX,clientY}) {
        const binding=exactBinding.current,pane=panesRef.current.get("perspective");
        if(!binding?.view.caches.length||!pane)return;
        const ray=modelRayAt(clientX,clientY,"perspective");
        if(!ray)return;
        const hit=kernelDisplayRef.current?.pickV2(binding,ray,pane.camera,
          [...recordsRef.current.map(r=>r.object),...pickCurvesRef.current],
          passesSelectionFilter("subObject",selectionFilterRef.current),0);
        if(!hit)return;
        const {pick,point,normal}=hit;
        if(!pick||!point||!normal||lockedRef.current.includes(pick.bodyId))return {kind:"claimed"};
        return {kind:"face",pick,point,normal};
      },
      paintV2({cache},rendered) {
        const group=pushPullPreviewRef.current, binding=exactBinding.current;
        const mask=binding&&kernelDisplayRef.current?.maskV2(binding.view,cache.bodyId);
        if(!group||!mask)return;
        const surface=new THREE.MeshStandardMaterial({color:0xffae00,roughness:0.75});
        const wire=new THREE.LineBasicMaterial({color:0x663900});
        const resident=buildKernelViewportResidentV2(cache,surface,wire);
        if(!resident){surface.dispose();wire.dispose();return;}
        group.add(resident.root); faceMask.current=mask; mask.hide();
        resident.surface.onAfterRender=(renderer,_scene,camera)=>{
          if(camera!==panesRef.current.get("perspective")?.camera||renderer.getRenderTarget())return;
          resident.surface.onAfterRender=()=>{};
          rendered();
        };
        quadFrames.invalidate();
      },
      front({clientX,clientY}) {return frontRectangleRegionAt(clientX,clientY);},
      region(source,triangle,operation) {
        return sketchPullRef.current?.rectangleRegion?.(source,triangle,operation)??{kind:"ordinary"};
      },
      pick({clientX,clientY}) {
        const face = pickSubObjectAt(clientX,clientY,"perspective",true);
        const source = face && meshesDataRef.current.get(face.meshId);
        if (source && face) return {source,face};
      },
      paint(source, mesh, rendered) {
        const record = recordsRef.current.find(r=>r.id===source.id), group = pushPullPreviewRef.current;
        if (!record || !group || source !== meshesDataRef.current.get(source.id)) return;
        const shell = paintFaceShell(record,mesh,group);
        if (shell) shell.onAfterRender = (renderer, _scene, camera) => {
          if (camera !== panesRef.current.get("perspective")?.camera || renderer.getRenderTarget()) return;
          shell.onAfterRender = () => {};
          rendered();
        };
      },
      clear: clearPushPullPreview,
      parseDistance:text=>parseModelLength(text,optionsRef.current.units),
      hint(en,zh,distance) {
        const options = optionsRef.current;
        const text = options.appearance.language === "zh-CN" ? zh : en;
        setSketchHint(distance == null ? text : formatMeasurement(Number(distance.toPrecision(6)),1,options.units) + " · " + text);
      },
    });
    const stopProfileTransition=subscribeViewportInteractionTransition(pull.cancel);
    bindSketchPullViewport?.(() => {
      canvas.focus({preventScroll:true});
      pull.start();
    });
    return () => {
      stopProfileTransition();
      bindSketchPullViewport?.(null);
      pull.dispose();
      canvas.removeAttribute("tabindex");
      if (document.activeElement === canvas) canvas.blur();
    };
  }, [interactionProfile, bindSketchPullViewport]);

  /* ================================================================== */
  /* Rebuild model geometry on data / display changes                   */
  /* ================================================================== */
  useEffect(() => { referencePlanesRef.current?.update(referenceImages ?? []); }, [referenceImages]);
  useEffect(() => {
    kernelBinding.current=kernelRead;
    exactBinding.current=kernelViewportV2;
    kernelDisplayRef.current?.sync(kernelRead?.view,kernelViewportV2?.view);
    quadFrames.invalidate();
  }, [kernelRead,kernelViewportV2,quadFrames]);
  useEffect(() => {
    kernelDisplayRef.current?.setExactSelectionV2(kernelViewportV2?.view,exactSelectionV2,exactMarqueeSelectionV2);
    quadFrames.invalidate();
  // A changed legacy view also replaces the resident display objects.
  }, [kernelRead?.view,kernelViewportV2?.view,exactSelectionV2,exactMarqueeSelectionV2,quadFrames]);
  useEffect(() => {
    kernelDisplayRef.current?.setExactCurveHighlightV2(kernelViewportV2?.view,kernelViewportV2?.curve?.readLease,
      kernelViewportV2?.curve?.selected,exactMarqueeSelectionV2?.curves);
    quadFrames.invalidate();
  }, [kernelRead?.view,kernelViewportV2?.view,kernelViewportV2?.curve,exactMarqueeSelectionV2,quadFrames]);
  useEffect(() => {
    const scene=sceneRef.current;
    if(!scene||!exactSolidPreviewV2||!kernelViewportV2)return;
    const mask=kernelDisplayRef.current?.maskV2(kernelViewportV2.view,exactSolidPreviewV2.cache.bodyId);
    if(!mask)return;
    const surface=new THREE.MeshStandardMaterial({color:0x1e90ff,transparent:true,opacity:0.68,depthWrite:false,
      polygonOffset:true,polygonOffsetFactor:-1,polygonOffsetUnits:-1});
    const wire=new THREE.LineBasicMaterial({color:0x8ff6ff});
    const resident=buildKernelViewportResidentV2(exactSolidPreviewV2.cache,surface,wire);
    if(!resident){surface.dispose();wire.dispose();return;}
    scene.add(resident.root);
    mask.hide();
    // The preview group is never registered with picking or scene mutation.
    resident.surface.onAfterRender=(renderer)=>{
      if(renderer.getRenderTarget())return;
      resident.surface.onAfterRender=()=>{};
      queueMicrotask(exactSolidPreviewV2.rendered);
    };
    quadFrames.invalidate();
    return ()=>{resident.dispose();surface.dispose();wire.dispose();mask.restore();quadFrames.invalidate();};
  },[exactSolidPreviewV2,kernelViewportV2?.view,quadFrames]);

  useEffect(() => {
    syncModelGeometry({ CAD_DISPLAY_PILOT, cadPilotByRenderer, applyClippingToModel, exactMeshPass, denseOrbit, previewOrbit, curveDisplay, rectangleHitReceipts, selectionUpdater, standaloneScene, sunOrbitModel, cancelFaceDrag, faceMask, modelRef, rendererRef, recordsRef, curveRecordsRef, pickCurvesRef, selectedRef, selectedCurveRef, staticOrbitKey, subObjectDragRef, gumballDraggingRef, gumballSnapshotRef, archPropsMapRef, optionsRef, idleCurveSelectionStamp, idleMeshIds, appliedIdleCurveSelection, result, extraMeshes, extraCurves, hiddenMeshIds, lockedMeshIds, hiddenCurveIds, lockedCurveIds, dimmedMeshIds, displayMode, uvMappings, mappingWidgetVisible, exactOrigins, updateCurveSelection, updateMeshSelection });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [
    result,
    standaloneScene,
    exactOrigins,
    extraMeshes,
    extraCurves,
    displayMode,
    hiddenMeshIds,
    lockedMeshIds,
    hiddenCurveIds,
    lockedCurveIds,
    archPropsMap,
    options?.displayOverrides.showEdges,
    options?.displayOverrides.edgeOpacity,
    // Paper and technical backgrounds update scene.background only; keep model buffers.
    uvMappings,
    mappingWidgetVisible,
    dimmedMeshIds,
  ]);

  // Selection feedback is a material-only delta. Never dispose or regenerate the model here.
  useEffect(() => { updateMeshSelection.current(selectedMeshIds); }, [selectedMeshIds]);
  useEffect(() => { updateCurveSelection.current(selectedCurveIds); }, [selectedCurveIds]);

  /* Analysis overlays (CurvatureGraph / Dir / ShowEdges) live in their own
     scene group, so display-mode and model rebuilds never wipe them. */
  useEffect(() => {
    return syncAnalysisOverlays({ sceneRef, analysisOverlayGroupRef, result, extraMeshes, hiddenMeshIds, analysisOverlays });
  }, [result, extraMeshes, hiddenMeshIds, analysisOverlays]);

  /* Rhino 6 scene lights: real Three.js lights + wireframe gizmos in their
     own scene group so model rebuilds never wipe them. */
  useEffect(() => {
    return syncSceneLights({ sceneRef, lightsGroupRef, sceneLights, selectedLightId });
  }, [sceneLights, selectedLightId]);

  /* Drafting annotations (dimensions, leaders, text, dots, hatches, revclouds)
     live in their own scene group so model rebuilds never wipe them. */
  useEffect(() => {
    const scene = sceneRef.current;
    if (!scene) return;
    return draftingLayer.replace(scene, viewportAnnotations, viewportSelectedAnnotationId, options?.units);
  }, [viewportAnnotations, viewportSelectedAnnotationId, draftingLayer, options?.units]);

  /* Osnap candidates: ordinary scenes still use the original synchronous effect. */
  useEffect(() => {
    const exactViewV2=kernelViewportV2?.view;
    return syncOsnapCandidates({exactViewV2,exactVisibleV2:(id:string)=>!!exactViewV2&&
      kernelDisplayRef.current?.isExactVisibleV2(exactViewV2,id)===true, snapCandidatesRef, snapSegmentsRef, packedMixedHeld, packedMixedSource, packedProofHeld, packedProofLegacy, packedProofRead, packedProofScope, packedProofSupports, setPackedProofStatus, result, extraMeshes, extraCurves, hiddenMeshIds, hiddenCurveIds });
  }, [result, extraMeshes, extraCurves, hiddenMeshIds, hiddenCurveIds,packedProofDocument,packedProofSupports,packedProofKinds,packedMixedReceipt,kernelViewportV2?.view]);

  /* Live ClippingPlane: push axis/position/flip onto every model material
     and show/hide the translucent cyan section gizmo (never clipped).
     Wave R8-1B: named ClippingSections get amber frames (+ live drawing
     curves when showDrawing) and also apply as material clipping planes. */
  useEffect(() => {
    syncClippingOverlays({ applyClippingToModel, sceneRef, clipGizmoGroupRef, clippingSectionsGroupRef, clippingPlane, clippingSections, clippingExtent });
  }, [clippingPlane, clippingSections, result, extraMeshes, extraCurves]);

  /* PointsOn overlay: white-square grips (+ dashed control polygon) for the
     selected curves / SubDs, rebuilt on data or selection ticks. */
  useEffect(() => {
    syncControlPointsOverlay({ finishGripDrag, refreshGripColors, sceneRef, pointsOnGroupRef, gripHandlesRef, gripDragRef, activeGripRef, hoverGripMeshRef, result, extraCurves, hiddenCurveIds, selectedMeshIds, selectedCurveIds, pointsOn, subdControlPoints });
  }, [pointsOn, result, extraCurves, selectedCurveIds, selectedMeshIds, subdControlPoints, hiddenCurveIds]);

  /* Live rubber-band preview: curves / ghost meshes / guides / markers.
     The 3D pick-point marker (pick_point_*) survives preview rebuilds so
     the hovered landing point never flickers/disappears between moves. */
  useEffect(() => {
    syncInteractivePreview({ previewGroupRef, interactivePreview, pencilColorAxis, referenceCue });
  }, [interactivePreview, pencilColorAxis, referenceCue?.kind]);

  /* Live RhinoOptionsState: dynamic grid rebuild from options.grid */
  const gridCount = resolvedOptions.grid?.count;
  const gridMinorSpacing = resolvedOptions.grid?.minorSpacing;
  const gridMajorEvery = resolvedOptions.grid?.majorEvery;
  const gridShowAxes = resolvedOptions.grid?.showAxes;
  const gridShowGrid = resolvedOptions.grid?.showGrid;

  /* Scene bounds (XY centre, lowest Z, bounding-circle radius) drive the
     dynamic shadow frustum and the adaptive construction grid. Iterates raw
     mesh positions defensively; falls back to a 45-unit studio scene. */
  const sceneBounds = useMemo(() => {
    const fallback = { cx: 0, cy: 0, minZ: 0, maxZ: 0, radius: 45 };
    let minX = Infinity;
    let minY = Infinity;
    let minZ = Infinity;
    let maxZ = -Infinity;
    let maxX = -Infinity;
    let maxY = -Infinity;
    for (const mesh of [...(result?.meshes ?? []), ...extraMeshes]) {
      for (const p of mesh.positions ?? []) {
        if (!p || p.length < 3) continue;
        const [x, y, z] = p;
        if (!Number.isFinite(x) || !Number.isFinite(y) || !Number.isFinite(z)) continue;
        if (x < minX) minX = x;
        if (x > maxX) maxX = x;
        if (y < minY) minY = y;
        if (y > maxY) maxY = y;
        if (z < minZ) minZ = z;
        if (z > maxZ) maxZ = z;
      }
    }
    if (
      !Number.isFinite(minX) ||
      !Number.isFinite(maxX) ||
      !Number.isFinite(minY) ||
      !Number.isFinite(maxY) ||
      !Number.isFinite(minZ)
    ) {
      return fallback;
    }
    const cx = (minX + maxX) / 2;
    const cy = (minY + maxY) / 2;
    const radius = Math.max(30, Math.min(800, Math.hypot(maxX - cx, maxY - cy)));
    return { cx, cy, minZ, maxZ, radius };
  }, [result, extraMeshes]);

  useEffect(() => {
    const grid = gridRef.current;
    if (!grid || !grid.parent) return;
    const light = LIGHT_BACKDROP_MODES.has(displayMode);
    const rebuilt = buildCPlaneGrid(optionsRef.current?.grid, light, cplaneRef.current, displayMode);
    rebuilt.visible = aidsRef.current.showGrid && (gridShowGrid ?? true);
    const parent = grid.parent;
    parent.remove(grid);
    disposeObject(grid);
    parent.add(rebuilt);
    gridRef.current = rebuilt;
    /* Adaptive construction grid: grow in clean 1/2/5/10/20/50 steps so
       360 m urban masterplans never outgrow the default grid span, while
       small models keep the stock 1× grid (zero visual disruption). */
    const defaultHalf = (gridCount ?? 20) * (gridMinorSpacing ?? 1);
    if (sceneBounds.radius > defaultHalf) {
      const factor =
        [1, 2, 5, 10, 20, 50].find((f) => defaultHalf * f >= sceneBounds.radius * 1.15) ?? 50;
      rebuilt.scale.set(factor, factor, 1);
      if (sameCPlane(cplaneRef.current, WORLD_TOP_CPLANE)) {
        rebuilt.position.set(
          Math.round(sceneBounds.cx / (10 * factor)) * 10 * factor,
          Math.round(sceneBounds.cy / (10 * factor)) * 10 * factor,
          0,
        );
      }
    } else {
      rebuilt.scale.set(1, 1, 1);
      if (sameCPlane(cplaneRef.current, WORLD_TOP_CPLANE)) rebuilt.position.set(0, 0, 0);
    }
    if (axesGroupRef.current) axesGroupRef.current.visible = gridShowAxes ?? true;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [gridCount, gridMinorSpacing, gridMajorEvery, gridShowGrid, gridShowAxes, aids.showGrid, displayMode, cplane, sceneBounds]);

  /* Live render state: background, ACES exposure, sun position/shadows, catcher. */
  const sunElevationDeg = resolvedOptions.render?.sunElevationDeg;
  const sunAzimuthDeg = resolvedOptions.render?.sunAzimuthDeg;
  const sunIntensityOpt = resolvedOptions.render?.sunIntensity;
  const ambientIntensityOpt = resolvedOptions.render?.ambientIntensity;
  const shadowsEnabledOpt = resolvedOptions.render?.shadowsEnabled;
  const groundShadowOpt = resolvedOptions.render?.groundShadowPlane;
  const exposureOpt = resolvedOptions.render?.exposure;
  const envStyleOpt = resolvedOptions.render?.envStyle;
  const bgTopOpt = resolvedOptions.appearance?.viewportBgTop;
  const trayBackgroundOpt = resolvedOptions.render?.sketchUpEnvironmentBackground;
  const trayLightOpt = resolvedOptions.render?.sketchUpEnvironmentLightStyle;
  const traySunShadingOpt = resolvedOptions.render?.sketchUpSunForShading === true;
  const techBgOpt = resolvedOptions.displayOverrides?.technicalBgColor;
  const penPaperOpt = resolvedOptions.displayOverrides?.penPaperColor;
  useEffect(() => {
    syncLightingAndEnvironment({ ambientRef, hemiRef, keyLightRef, shadowCatcherRef, sceneRef, rendererRef, optionsRef, displayMode, gfxQuality, interactionProfile, sceneBounds, ambientIntensityOpt, bgTopOpt, envStyleOpt, exposureOpt, groundShadowOpt, penPaperOpt, shadowsEnabledOpt, sunAzimuthDeg, sunElevationDeg, sunIntensityOpt, techBgOpt, trayLightOpt, traySunShadingOpt });
  }, [
    displayMode,
    sunElevationDeg,
    sunAzimuthDeg,
    sunIntensityOpt,
    ambientIntensityOpt,
    shadowsEnabledOpt,
    groundShadowOpt,
    exposureOpt,
    envStyleOpt,
    interactionProfile,
    trayBackgroundOpt,
    trayLightOpt,
    traySunShadingOpt,
    bgTopOpt,
    techBgOpt,
    penPaperOpt,
    sceneBounds,
    gfxQuality,
  ]);

  /* Q-10B: attach/detach the baked Studio PMREM env map per display mode
     (Rendered / Concept / Shaded); texture is baked once and reused. */
  useEffect(() => {
    const scene = sceneRef.current;
    const renderer = rendererRef.current;
    if (!scene || !renderer) return;
    if (!shouldUseStudioEnvironment(displayMode)) {
      if (studioEnvTextureRef.current && scene.environment === studioEnvTextureRef.current) {
        scene.environment = null;
      }
      return;
    }
    if (!studioEnvTextureRef.current) {
      const studioTex = bakeProceduralStudioEnvironment(renderer);
      if (studioTex) studioEnvTextureRef.current = studioTex;
    }
    if (studioEnvTextureRef.current) scene.environment = studioEnvTextureRef.current;
  }, [displayMode]);

  /* ViewCaptureToFile: captureSignal increment -> synchronous render -> PNG dataURL. */
  useEffect(() => {
    if (!captureSignal || captureSignal <= 0) return;
    if (captureSignal === prevCaptureSignalRef.current) return;
    prevCaptureSignalRef.current = captureSignal;
    const renderer = rendererRef.current;
    const scene = sceneRef.current;
    if (!renderer || !scene) return;
    try {
      const { w, h } = containerSize();
      if (layoutRef.current === "4view") {
        renderer.setScissorTest(true);
        for (const preset of FOUR_PRESETS) {
          const pane = panesRef.current.get(preset);
          if (!pane) continue;
          const rect = paneRectForPreset(preset, w, h);
          const yBottom = h - (rect.top + rect.height);
          renderer.setViewport(rect.left, yBottom, rect.width, rect.height);
          renderer.setScissor(rect.left, yBottom, rect.width, rect.height);
          renderer.render(scene, pane.camera);
        }
        renderer.setScissorTest(false);
      } else {
        const pane = panesRef.current.get(cameraPresetRef.current) ?? panesRef.current.get(activePaneRef.current);
        renderer.setScissorTest(false);
        renderer.setViewport(0, 0, w, h);
        if (pane) renderer.render(scene, pane.camera);
      }
      callbacksRef.current.onCapturedImage?.(renderer.domElement.toDataURL("image/png"));
    } catch {
      /* capture unavailable (context lost) — ignore silently */
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [captureSignal]);
  /* Sub-object highlight overlay: amber fill offset along normal, boundary, normal arrow. */
  const subObjectColorOpt = resolvedOptions.appearance?.subObjectColor;
  useEffect(() => {
    syncSubObjectHighlights({ meshesDataRef, subObjectDragRef, subObjectGroupRef, optionsRef, subObjectSelection, nativeSubDSelection, physicalEdgeSelection, subObjectColorOpt, exactOrigins });
  }, [subObjectSelection, nativeSubDSelection, physicalEdgeSelection, result, extraMeshes, subObjectColorOpt, exactOrigins]);

  /* ================================================================== */
  /* Gumball sync: seat pivot at selection centroid, snaps + canExtrude */
  /* ================================================================== */
  useEffect(() => {
    syncGumballGeometry({
      g:gumballRef.current,pivot:pivotRef.current,options:optionsRef.current,aids,interactiveSession,
      dragging:gumballDraggingRef.current,resetVersion:gumballResetVersionRef,customPivot:customGumballPivotRef,
      settings:gumballSettings,subObjectSelection,selectedMeshIds,lockedMeshIds,selectedCurveIds,lockedCurveIds,
      records:recordsRef.current,curves:curveRecordsRef.current,blockAxisDeg,surfaceExtrude,wallCut,
      auxiliary:()=>{
        if(exactBodyIdV2&&kernelViewportV2&&onBeginExactGumballV2&&!lockedMeshIds.includes(exactBodyIdV2)&&!hiddenMeshIds.includes(exactBodyIdV2)){
          const box=kernelDisplayRef.current?.selectedBodyBoundsV2(kernelViewportV2.view,exactBodyIdV2);
          if(box)return box.getCenter(new THREE.Vector3()).toArray();
        }
        const light=(sceneLightsRef.current??[]).find(l=>l.id===selectedLightIdRef.current);
        if(light)return light.position;
        const annotation=(annotationsRef.current??[]).find(a=>a.id===selectedAnnotationIdRef.current);
        return annotation?annotationAnchorPosition(annotation):undefined;
      },
    });
  }, [
    selectedMeshIds,
    lockedMeshIds,
    hiddenMeshIds,
    selectedCurveIds,
    lockedCurveIds,
    hiddenCurveIds,
    result,
    extraMeshes,
    aids.gumball,
    aids.gridSnap,
    aids.gridSnapStep,
    aids.ortho,
    activePane,
    viewportLayout,
    interactiveSession,
    subObjectSelection,
    options?.modelingAids.orthoAngleDeg,
    options?.modelingAids.gumballSize,
    selectedLightId,
    viewportSelectedAnnotationId,
    sceneLights,
    viewportAnnotations,
    blockAxisDeg,
    wallCut,
    surfaceExtrude,
    gumballSettings.space,
    gumballSettings.angleSnap,
    gumballSettings.resetVersion,exactBodyIdV2,kernelViewportV2?.view,onBeginExactGumballV2,
  ]);

  /* Clear transient pick overlays when a session starts / ends. */
  useEffect(() => {
    if (!interactiveSession) {
      setHoverSnap(null);
      setHoverScreen(null);
      clearPickMarker();
    } else {
      setMarquee(null);
    }
  }, [interactiveSession]);

  /* ================================================================== */
  /* Camera preset / layout / fit signals                              */
  /* ================================================================== */
  useLayoutEffect(() => {
    // The pressed handle is solved against the camera and pane at pointer-down.
    // A view change invalidates that gesture, not the original geometry.
    if (pointerOwner.mode === "dragging") cancelHandleDrag();
    if (gumballNumericRef.current?.handle.surfaceExtrude) cancelGumballNumericInput();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [cameraPreset, viewportLayout]);

  useEffect(() => {
    setActivePanePreset(cameraPreset);
    const pane = panesRef.current.get(cameraPreset);
    if (pane) {
      const box = computeModelBox(true);
      if (box) fitPaneToBox(pane, box, true);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [cameraPreset]);

  useLayoutEffect(() => {
    // A controls change can alter either dock before ResizeObserver delivers.
    // The first pointer must use the camera aspect of the newly laid out pane.
    syncSizesRef.current?.();
  }, [interactionProfile]);

  useEffect(() => {
    syncSizesRef.current?.();
    if (viewportLayout === "single") {
      setActivePanePreset(cameraPresetRef.current);
    } else {
      updateControlsEnabled();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [viewportLayout]);

  useEffect(() => {
    if (!focusReference) return;
    const pane = panesRef.current.get(focusReference.image.plane);
    if (pane) fitPaneToBox(pane, referenceBox(focusReference.image), true);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [focusReference]);

  useLayoutEffect(() => {
    syncCadRenderOwner();
    // Uses committed asset identity and clipping, never transient scene arrays.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [cadAssets, cadClipped]);

  useEffect(() => {
    if (fitSignal > 0 && fitSignal !== prevFitSignalRef.current) {
      prevFitSignalRef.current = fitSignal;
      if (cadAssets?.length && !cadClipped && cadRenderOwnerRef.current?.state() === "loading") {
        pendingCadFit.current = {assets:cadAssets, reason:"extents"};
        return;
      }
      fitAllPanes(false);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [fitSignal]);

  useEffect(() => {
    if (!importBounds) return;
    const { min, max } = importBounds;
    fitPanes(new THREE.Box3(new THREE.Vector3(...min), new THREE.Vector3(...max)), false, "import");
    framedImportBounds.current = importBounds;
    const pending = pendingCadFit.current;
    if (cadAssets && pending?.assets === cadAssets && pending.reason === "first-reference") {
      pendingCadFit.current = undefined;
      cadFitsDone.current.add(cadAssets);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [importBounds]);

  useEffect(() => {
    if (fitSelectedSignal > 0 && fitSelectedSignal !== prevFitSelectedSignalRef.current) {
      prevFitSelectedSignalRef.current = fitSelectedSignal;
      fitSelectedPanes();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [fitSelectedSignal]);

  /* Wave P: NamedView camera bookmark capture — wire `captureCameraRef`
     to read the live Perspective pane camera on demand. */
  useEffect(() => {
    if (!captureCameraRef) return;
    const captureCamera = (): { position: [number, number, number]; target: [number, number, number] } | null => {
      const pane = panesRef.current.get("perspective");
      if (!pane) return null;
      const p = pane.camera.position;
      const t = pane.target;
      if (![p.x, p.y, p.z, t.x, t.y, t.z].every(Number.isFinite)) return null;
      return {
        position: [p.x, p.y, p.z],
        target: [t.x, t.y, t.z],
      };
    };
    captureCameraRef.current = captureCamera;
    return () => {
      if (captureCameraRef.current === captureCamera) captureCameraRef.current = null;
    };
  }, [captureCameraRef]);

  /* Wave P: NamedView restore — on a new seq, jump the Perspective pane
     camera + orbit target to the bookmark and re-sync OrbitControls
     (same pattern as `fitCameraToBounds`) so the next drag orbits from
     the restored pose instead of snapping back to the pre-restore pose. */
  useEffect(() => {
    const signal = restoreCameraSignal;
    if (!signal) return;
    if (signal.seq === prevRestoreCameraSeqRef.current) return;
    prevRestoreCameraSeqRef.current = signal.seq;
    const pane = panesRef.current.get("perspective");
    if (!pane) return;
    const [px, py, pz] = signal.position;
    const [tx, ty, tz] = signal.target;
    if (![px, py, pz, tx, ty, tz].every(Number.isFinite)) return;
    const target = new THREE.Vector3(tx, ty, tz);
    pane.target.copy(target);
    pane.controls.target.copy(target);
    pane.camera.position.set(px, py, pz);
    pane.camera.lookAt(target);
    pane.controls.update();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [restoreCameraSignal?.seq]);

  /* ================================================================== */
  /* Rhino mouse ergonomics (native listeners, refs only)               */
  /* ================================================================== */
  useEffect(() => {
    const wrap = canvasWrapRef.current;
    if (!wrap) return;

    const groupClicks=createWorkspaceGroupClickSeries();
    const onContextMenu = (e: Event) => e.preventDefault();

    /* Q-22B: double-click enters/exits group & block edit mode. The
       closer of the picked mesh/curve wins; an empty-space double-click
       reports null so App can exit the active edit context. */
    const onDoubleClick = (e: MouseEvent) => {
      if(sessionRef.current || !groupClicks.consume(viewportInteractionGeneration()))return;
      const pane = paneAtClient(e.clientX, e.clientY) ?? activePaneRef.current;
      const picked = pickMeshAndCurveAt(e.clientX, e.clientY, pane);
      const hitId =
        picked.meshId && picked.curveId
          ? picked.meshDistance <= picked.curveDistance
            ? picked.meshId
            : picked.curveId
          : (picked.meshId ?? picked.curveId);
      callbacksRef.current.onDoubleClickMesh?.(hitId);
    };

    /* Middle-click must never start browser autoscroll. */
    const onMouseDownCapture = (e: MouseEvent) => {
      if (e.button === 1) e.preventDefault();
    };

    /* Capture phase on the wrapper runs BEFORE OrbitControls (listeners
       on the canvas itself), so the hovered pane is routed first and
       Ctrl+RMB dolly can disable the orbit controls before they ever
       see the gesture. */
    let refreshFrame = 0;
    let capturedProfile: InteractionProfile = "rhino";
    let capturedGeneration=-1;
    const macOS = /^Mac/.test(window.navigator.platform);
    const onDownCapture = (e: PointerEvent) => {
      if (pointerOwner.mode !== "idle") {
        if(CAD_DISPLAY_PILOT){
          const down = downInfoRef.current;
          if (down?.selectedCadTopPan && (!pointerOwner.owns("canvas", e.pointerId) || e.buttons !== 2))
            down.selectedCadTopPan = undefined;
        }
        return;
      }
      cancelAnimationFrame(refreshFrame);
      const pane = paneAtClient(e.clientX, e.clientY);
      if (pane) setActivePanePreset(pane);
      if (e.button === 1) e.preventDefault();
      capturedProfile=viewportInteractionProfile();
      capturedGeneration=viewportInteractionGeneration();
      const canvas = rendererRef.current?.domElement;
      if (capturedProfile === "sketchup" && e.button === 0 && canvas && e.target === canvas)
        canvas.focus({ preventScroll: true });
      const active = panesRef.current.get(pane ?? activePaneRef.current);
      if (active) applyPaneMouseProfile(active.controls, active.preset, capturedProfile);
      if (shouldCtrlDolly(capturedProfile, e)) {
        ctrlDollyRef.current = { pane: pane ?? activePaneRef.current, lastY: e.clientY };
        updateControlsEnabled();
        e.preventDefault();
      }
    };

    /* Bubble phase on the wrapper. The Rhino Gumball consumes its own
       pointerdown on the canvas (stopImmediatePropagation before
       OrbitControls), so a handle grab normally never reaches here;
       the dragging check below stays as a safety net. */
    const onDown = (e: PointerEvent) => {
      if(pointerOwner.mode!=="idle" || !isCurrentViewportGesture(capturedGeneration)) return;
      const pane = paneAtClient(e.clientX, e.clientY) ?? activePaneRef.current;
      const rect = wrap.getBoundingClientRect();
      const interactiveAtDown =
        sessionRef.current !== null && sessionRef.current.options.__selecting !== "Yes";
      const grabbedGumball = !interactiveAtDown && !!gumballRef.current?.dragging;
      if (grabbedGumball && (e.altKey || e.ctrlKey)) setGumballCopy(true);
      let pickedId: string | null = null;
      let pickedCurveId: string | null = null;
      let startedOnGrip = false;
      const ctrlKey = e.ctrlKey || e.metaKey;
      const ctrlShiftSub = e.button === 0 && !interactiveAtDown && !grabbedGumball &&
        isSubObjectPick({ctrlKey,shiftKey:e.shiftKey},capturedProfile,!!nativeSubDRef.current.postSelect);
      // PointsOn grips never claim an idle edge marquee chord.
      if (e.button === 0 && !grabbedGumball && !interactiveAtDown && pointsOnRef.current &&
          !(ctrlShiftSub && ctrlKey && e.shiftKey && !sessionRef.current &&
            !nativeSubDRef.current.postSelect && nativeSubDRef.current.mode !== "face" &&
            nativeSubDRef.current.mode !== "vertex" && callbacksRef.current.onSelectComponentEdges)) {
        const grip = pickGripAt(e.clientX, e.clientY, pane);
        const paneState = grip ? panesRef.current.get(pane) : undefined;
        if (grip && paneState) {
          const camDir = new THREE.Vector3();
          paneState.camera.getWorldDirection(camDir);
          const ndc = ndcForClient(e.clientX, e.clientY, pane);
          if (!ndc) return;
          const ray = new THREE.Raycaster();
          ray.setFromCamera(ndc, paneState.camera);
          const gripStart = grip.mesh.position.clone();
          const plane = new THREE.Plane().setFromNormalAndCoplanarPoint(camDir, gripStart);
          const pointerStart = ray.ray.intersectPlane(plane, new THREE.Vector3());
          if (!pointerStart) return;
          gripDragRef.current = { handle: grip, plane, pane, pointerId: e.pointerId, pointerStart, gripStart };
          activeGripRef.current = {
            targetKind: grip.targetKind,
            targetId: grip.targetId,
            pointIndex: grip.pointIndex,
          };
          hoverGripMeshRef.current = grip.mesh;
          startedOnGrip = true;
          refreshGripColors();
          updateControlsEnabled();
        }
      }
      /* One combined pick (was pickAt + pickCurveAt = two full-scene
         mesh+curve raycasts). Kept for validated reuse at pointerup. */
      let downPick: ReturnType<typeof pickMeshAndCurveAt> | null = null;
      const appearanceSample = e.button === 0 && !ctrlKey && !e.shiftKey && !e.altKey &&
        !interactiveAtDown && !grabbedGumball && !startedOnGrip && capturedProfile === "sketchup"
        ? callbacksRef.current.onSampleMeshAppearance : undefined;
      if (e.button === 0 && !grabbedGumball && !interactiveAtDown && !startedOnGrip && !appearanceSample) {
        downPick = pickMeshAndCurveAt(e.clientX, e.clientY, pane);
        pickedId = downPick.meshId;
        pickedCurveId = downPick.curveId;
      }
      if(!pointerOwner.begin(e.button!==0 ? "orbiting" : interactiveAtDown ? "picking" : "selecting",e.pointerId)) return;
      downInfoRef.current = {
        kernelViewAtDown:kernelBinding.current?.view, exactViewAtDown:exactBinding.current?.view,
        appearanceSample,
        interactionProfile: capturedProfile,
        interactionGeneration:capturedGeneration,
        sessionAtDown: sessionRef.current,
        button: e.button,
        navigationDragged: false,
        contextStart: e.button === 2 && !e.altKey && !sessionRef.current && !grabbedGumball &&
          callbacksRef.current.onOpenViewportMenu ? e.timeStamp : undefined,
        orbitRecords: isOrbitDrag(capturedProfile, e) ? recordsRef.current : undefined,
        startX: e.clientX,
        startY: e.clientY,
        relX: e.clientX - rect.left,
        relY: e.clientY - rect.top,
        pane,
        shiftKey: e.shiftKey,
        ctrlKey,
        selectionCtrlKey: capturedProfile === "sketchup" ? sketchUpSelectModifier(e,macOS) : ctrlKey,
        ctrlShift: ctrlShiftSub,
        edgeRecords: ctrlShiftSub && ctrlKey && e.shiftKey && !e.altKey && !!pane &&
          !startedOnGrip && !sessionRef.current && !nativeSubDRef.current.postSelect &&
          nativeSubDRef.current.mode !== "face" && nativeSubDRef.current.mode !== "vertex" &&
          callbacksRef.current.onSelectComponentEdges ? recordsRef.current : undefined,
        startedOnGumball: grabbedGumball,
        startedOnMeshId: pickedId,
        startedOnCurveId: pickedCurveId,
        startedOnEmpty:
          e.button === 0 &&
          !interactiveAtDown &&
          !grabbedGumball &&
          !startedOnGrip &&
          !appearanceSample &&
          pickedId === null &&
          pickedCurveId === null &&
          !ctrlShiftSub,
        marquee: false,
        interactive: interactiveAtDown,
        packedProofAtDown:packedProofScope.current.enabled ? packedProofRead.current?.()??undefined : undefined,
        facePlane: sessionRef.current?.facePlane,
        startedOnGrip,
        pickedMeshDistance: downPick?.meshDistance,
        pickedCurveDistance: downPick?.curveDistance,
        pickReuse: downPick
          ? {
              records: recordsRef.current,
              pickCurves: pickCurvesRef.current,
              locked: lockedRef.current,
              lockedCurves: lockedCurveRef.current,
              filter: selectionFilterRef.current,
              renderToken: renderTokenRef.current,
              cameraKey: pickCameraKey(pane),
            }
          : undefined,
      };
      if(CAD_DISPLAY_PILOT&&downInfoRef.current.orbitRecords&&rendererRef.current&&
        cadPilotByRenderer?.get(rendererRef.current)?.pilot?.curves&&pane==="top"&&capturedProfile==="rhino"&&
        e.isTrusted&&e.pointerType==="mouse"&&e.isPrimary&&e.buttons===2&&
        e.target===rendererRef.current.domElement&&!sessionRef.current&&!grabbedGumball&&!startedOnGrip)
        downInfoRef.current.selectedCadTopPan=true;
    };

    // Refresh a stationary pointer once after navigation. This is preview-only:
    // no fake click, and no delayed action after another down, leave or Esc.
    function refreshAfterNavigation(e:MouseEvent) {
      const session=sessionRef.current;
      if (!session || session.options.__selecting==="Yes") return;
      const {clientX,clientY,shiftKey}=e;
      cancelAnimationFrame(refreshFrame);
      refreshFrame=requestAnimationFrame(()=>{
        if (downInfoRef.current || sessionRef.current!==session) return;
        const preset=paneAtClient(clientX,clientY);
        if (preset) hoverAt(clientX,clientY,preset,shiftKey,wrap!.getBoundingClientRect());
      });
    }
    let axisCursor: { x: number; y: number } | null = null;
    let pencilDwell: number | undefined;
    const clearPencilDwell = () => window.clearTimeout(pencilDwell);
    function schedulePencilReference(clientX:number,clientY:number,preset:CameraPreset) {
      clearPencilDwell();
      const session=sessionRef.current;
      const scope=session && referenceScope(session,preset);
      if (!scope || !session || !isSketchPencilSession(session) || axisLock.current ||
          !referenceInputs.current.standaloneScene || pencilReferenceClipped()) return;
      pencilDwell=window.setTimeout(() => {
        if (session!==sessionRef.current || scope.revision!==(referenceInputs.current.documentRevision??0) ||
            !axisCursor || axisCursor.x!==clientX || axisCursor.y!==clientY || paneAtClient(clientX,clientY)!==preset ||
            axisLock.current || downInfoRef.current || pointerOwner.mode!=="idle" || pencilReferenceClipped()) return;
        const ray=modelRayAt(clientX,clientY,preset);
        const pointer=referencePointer(clientX,clientY,preset);
        if (!ray || !pointer || pointer.camera!==scope.view) return;
        // An exact pane-pixel confirmation narrows Three's broader line-ray threshold.
        // Include locked curves/occluding meshes, avoiding a hit-through to another Line.
        const close=ray.intersectObjects(curveRecordsRef.current.map(c=>c.object).filter(o=>o.visible),false)
          .filter(({point,distance})=>{
            const p=point.clone().project(pointer.camera);
            return Number.isFinite(distance) && p.z>=-1 && p.z<=1 &&
              Math.hypot((p.x-pointer.cursor.x)*pointer.size.width/2,(p.y-pointer.cursor.y)*pointer.size.height/2)<=6;
          });
        if (!close.length) return; // blank movement does not revoke an acquired reference
        const candidate=close[0]!;
        const id=candidate.object.userData.curveId as string|undefined;
        const renderIndex: unknown = candidate.object.userData.curveIndex;
        const edge=close.length===1 && id && typeof renderIndex === "number"
          ? livePencilEdge(id,undefined,renderIndex) : null;
        const solids=recordsRef.current.map(r=>r.object).filter(o=>o.visible);
        const occluder=ray.intersectObjects(solids,false)[0];
        pencilReference.current=edge && id && (!occluder || occluder.distance>candidate.distance+1e-6)
          ? {edge,id,pane:preset,session} : null;
        hoverAt(clientX,clientY,preset,false,wrap!.getBoundingClientRect(),false);
      },180);
    }
    function refreshAxisCursor(session: InteractiveSessionState, refresh = true) {
      const cursor = axisCursor;
      clearPickMarker();
      smartTrack.clearTracking(activePaneRef.current);
      setHoverSnap(null);
      const pane = cursor && paneAtClient(cursor.x, cursor.y);
      if (refresh && cursor && pane) hoverAt(cursor.x, cursor.y, pane, false, wrap!.getBoundingClientRect());
      else callbacksRef.current.onViewportHoverPoint?.(session.pickedPoints[session.pickedPoints.length - 1]!, null);
    }
    const onAxisKey = (e: KeyboardEvent) => {
      const axis = axisForKey(e), hold = wantsSketchInferenceShift(e), reference = wantsSketchReferenceKey(e);
      const canvas = rendererRef.current?.domElement;
      const session = sessionRef.current;
      if ((axis === null && !hold && !reference) || !canvas || e.target !== canvas || document.activeElement !== canvas ||
          interactionProfileRef.current !== "sketchup" || !session || !canLockAxis(session) ||
          downInfoRef.current || pointerOwner.mode !== "idle" ||
          document.querySelector('dialog[open], [aria-modal="true"]:not([hidden])')) return;
      const cursor=axisCursor, preset=cursor && paneAtClient(cursor.x,cursor.y);
      const current=(hold || reference) && isSketchPencilSession(session) && !axisLock.current && cursor && preset
        ? computeInteractivePoint(cursor.x,cursor.y,preset,false) : null;
      if (reference || (hold && current?.pencilReference)) {
        if (!isSketchPencilSession(session)) return;
        if (axisLock.current?.source === "reference" && reference && !axisLock.current.hold) {
          axisLock.current=null;
          setReferenceCue(null);
        } else {
          const relation = current?.pencilReference;
          const donor = pencilReference.current;
          if (!relation || !donor || !preset || axisLock.current) return;
          const scope=referenceScope(session,preset);
          if (!scope) return;
          const isCurrent=() => sessionRef.current===session && pencilReference.current===donor &&
            !!livePencilEdge(donor.id,donor.edge.source) && referenceScope(session,preset)?.view===scope.view &&
            referenceInputs.current.documentRevision===scope.revision;
          axisLock.current={session,source:"reference",direction:relation.direction,hold,isCurrent,
            resolve:(x,y,pane) => {
              const pointer=pane===preset && isCurrent() && referencePointer(x,y,preset);
              const edge=pointer && livePencilEdge(donor.id,donor.edge.source);
              return pointer && edge ? pointOnPencilReference(relation,edge,scope,pointer,
                aidsRef.current.gridSnap ? aidsRef.current.gridSnapStep : 0)?.point ?? null : null;
            }};
          setReferenceCue({kind:relation.kind,locked:true});
        }
        e.preventDefault();
        e.stopPropagation();
        setAxisEndOn(false);
        setInferredAxis(null);
        refreshAxisCursor(session);
        return;
      }
      let next: WorldAxis | null;
      if (hold) {
        const cursor = axisCursor;
        const pane = cursor && paneAtClient(cursor.x,cursor.y);
        if (!isSketchPencilSession(session) || axisLock.current || !cursor || !pane) return;
        const current = computeInteractivePoint(cursor.x,cursor.y,pane,false)?.pencilAxis;
        if (current === undefined) return;
        next = current;
      } else {
        next = axisLock.current?.axis === axis ? null : axis;
      }
      e.preventDefault();
      e.stopPropagation();
      axisLock.current = next === null ? null : {session,axis:next,source:hold ? "shift" : "arrow"};
      setAxisCue(next);
      setReferenceCue(null);
      setInferredAxis(null);
      setAxisEndOn(false);
      refreshAxisCursor(session);
    };
    function releasePencilShift(refresh: boolean) {
      const lock = axisLock.current;
      if (lock?.source !== "shift" && !(lock?.source === "reference" && lock.hold)) return;
      axisLock.current = null;
      setReferenceCue(null);
      setAxisCue(null);
      setInferredAxis(null);
      setAxisEndOn(false);
      if (sessionRef.current === lock.session) refreshAxisCursor(lock.session,refresh);
    }
    const onAxisKeyUp = (e: KeyboardEvent) => {
      if (e.key === "Shift" && !e.shiftKey) releasePencilShift(!downInfoRef.current);
    };
    const onAxisBlur = () => releasePencilShift(false);
    function hoverAt(x:number,y:number,preset:CameraPreset,shift:boolean,rect:DOMRect, acquire=true) {
      axisCursor = { x, y };
      if (acquire) schedulePencilReference(x,y,preset);
      const computed=computeInteractivePoint(x,y,preset,shift);
      setInferredAxis(computed?.pencilAxis ?? null);
      if (axisLock.current?.source !== "reference") {
        const kind=computed?.pencilReference?.kind;
        setReferenceCue(current=>current?.kind===kind && !current?.locked ? current : kind ? {kind,locked:false} : null);
      }
      if (!computed) {
        const points = axisLock.current?.session.pickedPoints;
        if (points?.length) callbacksRef.current.onViewportHoverPoint?.(points[points.length - 1]!, null);
        setHoverScreen(null); setHoverSnap(null); clearPickMarker(); return;
      }
      cacheHoverPick(computed,x,y,preset,shift);
      setHoverScreen({x:x-rect.left,y:y-rect.top});
      setHoverSnap(computed.snap);
      callbacksRef.current.onViewportHoverPoint?.(computed.point,computed.snap);
    }

    // Do not resume a display optimization in a mixed gesture after releasing
    // a key. Existing navigation still owns input; this only retires receipts.
    const interruptSunOrbit = () => {
      const down = downInfoRef.current;
      if (down?.button === 2 && down.orbitRecords) down.sunOrbitInterrupted = true;
    };

    const onOrbitKey = (event: KeyboardEvent) => {
      if (!isPlatformFunctionKey(event)) interruptSunOrbit();
    };

    /* Wheel over a pane routes zoom to that pane's camera
       (its OrbitControls does the actual smooth dolly). */
    const onWheelCapture = (e: WheelEvent) => {
      interruptSunOrbit();
      if (!downInfoRef.current) refreshAfterNavigation(e);
      const pane = paneAtClient(e.clientX, e.clientY);
      if (pane && pane !== activePaneRef.current && !downInfoRef.current && !gumballDraggingRef.current) {
        setActivePanePreset(pane);
      }
    };

    const onMove = (e: PointerEvent) => {
      if(pointerOwner.mode!=="idle" && !pointerOwner.owns("canvas",e.pointerId))return;
      if (refreshFrame) { cancelAnimationFrame(refreshFrame); refreshFrame=0; }
      const down = downInfoRef.current;
      if (CAD_DISPLAY_PILOT&&down?.selectedCadTopPan && (!e.isTrusted || e.pointerType !== "mouse" || !e.isPrimary))
        down.selectedCadTopPan = undefined;
      if (down?.button === 2 && (e.buttons !== 2 || e.shiftKey || e.ctrlKey || e.metaKey || e.altKey)) {
        interruptSunOrbit();
      }
      if (down && (down.button === 1 || down.button === 2)
          && Math.hypot(e.clientX - down.startX, e.clientY - down.startY) >= 4) {
        down.navigationDragged = true;
      }

      /* Camera orbit/pan drag (RMB/MMB): OrbitControls owns this gesture.
         The branches below would all no-op for it (marquee/grip need LMB,
         hover needs no active down), so bail before any pick or React
         state work. Ctrl+RMB dolly is intercepted just below. */
      if (down && down.button !== 0 && !ctrlDollyRef.current) return;

      /* Ctrl + RMB vertical dolly (smooth zoom) */
      if (ctrlDollyRef.current && down && down.button === 2) {
        const paneState = panesRef.current.get(ctrlDollyRef.current.pane);
        if (paneState) {
          const dy = e.clientY - ctrlDollyRef.current.lastY;
          ctrlDollyRef.current.lastY = e.clientY;
          dollyPaneByDragDelta(paneState, dy);
        }
        return;
      }

      /* PointsOn grip drag: intersect the drag ray with the camera-facing
         plane through the grip and report the live position upstream. */
      if (gripDragRef.current && down?.startedOnGrip && e.pointerId === gripDragRef.current.pointerId) {
        const drag = gripDragRef.current;
        const ndc = ndcForClient(e.clientX, e.clientY, drag.pane);
        const paneState = panesRef.current.get(drag.pane);
        if (ndc && paneState) {
          const ray = new THREE.Raycaster();
          ray.setFromCamera(ndc, paneState.camera);
          const hit = new THREE.Vector3();
          if (ray.ray.intersectPlane(drag.plane, hit)) {
            // Use the original pointer delta: a hit anywhere on the grip should not recenter it.
            if (!drag.moved && hit.equals(drag.pointerStart)) return;
            hit.sub(drag.pointerStart).add(drag.gripStart);
            drag.handle.mesh.position.copy(hit);
            /* Overlay may have been rebuilt mid-drag by the parent update:
               glue the current grip (same identity) and ride along on it. */
            const current = gripHandlesRef.current.find(
              (h) =>
                h.targetKind === drag.handle.targetKind &&
                h.targetId === drag.handle.targetId &&
                h.pointIndex === drag.handle.pointIndex,
            );
            if (current && current.mesh !== drag.handle.mesh) {
              current.mesh.position.copy(hit);
              drag.handle = current;
              refreshGripColors();
            }
            syncControlPolygon(drag.handle, hit);
            const firstMove = !drag.moved;
            drag.moved = true;
            callbacksRef.current.onMoveControlPoint?.(drag.handle.targetKind, drag.handle.targetId, drag.handle.pointIndex, [
              hit.x,
              hit.y,
              hit.z,
            ], firstMove);
          }
        }
        return;
      }

      /* Left-drag on empty space: window / crossing marquee */
      if (
        down &&
        down.button === 0 &&
        !down.interactive &&
        (!sessionRef.current || (sessionRef.current.cellPostSelect && sessionRef.current.options.__selecting === "Yes")) &&
        !down.startedOnGumball &&
        ((!down.ctrlShift && down.startedOnEmpty) ||
          (down.edgeRecords && down.edgeRecords === recordsRef.current && !!callbacksRef.current.onSelectComponentEdges))
      ) {
        const dist = Math.hypot(e.clientX - down.startX, e.clientY - down.startY);
        if (dist >= 5) {
          if (!down.marquee && canPaintOnlyMarquee(down) && isPlainMarqueePointer(e)) {
            // The first move still invalidates. Reuse the down ray only at
            // the same view and exclude light/annotation starts as well.
            if (down.pickReuse?.cameraKey === pickCameraKey(down.pane)) {
              const aux = pickLightOrAnnotationAt(down.startX, down.startY, down.pane);
              if (!aux.lightId && !aux.annotationId) down.domOnlyMarquee = true;
            }
          }
          down.marquee = true;
          const rect = wrap.getBoundingClientRect();
          setMarquee({
            startX: down.relX,
            startY: down.relY,
            curX: e.clientX - rect.left,
            curY: e.clientY - rect.top,
          }, isDomOnlyMarqueeMove(e));
        }
        return;
      }

      /* Hover: route to the pane under the cursor + live CPlane cursor.
         During an interactive session this instead drives the Osnap /
         Ortho / height rubber-band point via onViewportHoverPoint. */
      if (e.buttons === 0 && !down) {
        const rect = wrap.getBoundingClientRect();
        const inside =
          e.clientX >= rect.left &&
          e.clientX < rect.right &&
          e.clientY >= rect.top &&
          e.clientY < rect.bottom;
        if (inside) {
          const pane = paneAtClient(e.clientX, e.clientY);
          if (pane && pane !== activePaneRef.current) setActivePanePreset(pane);
          /* Gold PointsOn grip under the cursor (hover affordance). */
          if (pointsOnRef.current && !sessionRef.current) {
            const grip = pickGripAt(e.clientX, e.clientY, pane ?? activePaneRef.current);
            const hoverMesh = grip?.mesh ?? null;
            if (hoverMesh !== hoverGripMeshRef.current) {
              hoverGripMeshRef.current = hoverMesh;
              refreshGripColors();
            }
          }
          if (sessionRef.current) {
            hoverAt(e.clientX,e.clientY,pane ?? activePaneRef.current,e.shiftKey,rect);
          } else {
            emitCursorMove(e.clientX, e.clientY, pane ?? activePaneRef.current);
          }
        } else if (sessionRef.current) {
          setHoverScreen(null);
          setHoverSnap(null);
          smartTrack.hideHud();
          clearPickMarker();
        }
      }
    };

    const pickOwnedGeometry=(e:PointerEvent,down:DownInfo,intent:"body"|"subObject")=>
      pickKernelAt({
        exact:exactBinding.current,legacy:kernelBinding.current,pane:panesRef.current.get(down.pane),
        display:kernelDisplayRef.current,canvas:rendererRef.current?.domElement,
        interactive:sessionRef.current,subDPostSelect:nativeSubDRef.current.postSelect,
        hasPreview:!!previewGroupRef.current?.children.length,
        lockedCurves:lockedCurveRef.current,lockedBodies:lockedRef.current,modelRayAt,
        ordinary:()=>[...recordsRef.current.map(r=>r.object),...pickCurvesRef.current],
        paneHeight:()=>wrap.getBoundingClientRect().height/(layoutRef.current==="4view"?2:1),
        paneAtClient,pickCameraKey,allows:kind=>passesSelectionFilter(kind,selectionFilterRef.current),
      },e,down,intent);

    const endPointer = (e: PointerEvent, cancelled: boolean) => {
      if(!pointerOwner.end("canvas",e.pointerId)) return;
      const down = downInfoRef.current;
      const wasCtrlDolly = ctrlDollyRef.current !== null && (cancelled || e.button === 2);
      if (wasCtrlDolly) ctrlDollyRef.current = null;
      downInfoRef.current = null;
      setMarquee(null);
      if (cancelled) finishGripDrag();
      updateControlsEnabled();
      if (!down || cancelled || !isCurrentViewportGesture(down.interactionGeneration)) return;

      const dist = Math.hypot(e.clientX - down.startX, e.clientY - down.startY);
      const cb = callbacksRef.current;

      if (down.button === 2) {
        const activeSession = sessionRef.current;
        const action = viewportRightAction(down, e, dist, down.sessionAtDown === activeSession);
        if (action === "menu" && !activeSession) {
          const sketchup = down.interactionProfile === "sketchup";
          const invoker = rendererRef.current?.domElement;
          cb.onOpenViewportMenu?.({
            x: e.clientX, y: e.clientY,
            focusInvoker: sketchup && invoker ? () => {
              if (invoker.isConnected && wrap.contains(invoker)) invoker.focus({preventScroll:true});
            } : undefined,
          }, sketchup ? contextHitAt(e.clientX, e.clientY, down.pane) : undefined);
        } else if (action === "command") {
          if (!activeSession) cb.onRepeatLastCommand?.();
          else if (activeSession.canFinishWithEnter) cb.onInteractiveFinish?.();
          else cb.onInteractiveCancel?.();
        } else if (action === "refresh") refreshAfterNavigation(e);
        return;
      }
      if (down.button === 1) {
        if (down.navigationDragged || dist >= 4) refreshAfterNavigation(e);
        else if (e.button === 1 && opensMiddlePopup(down.interactionProfile) && down.sessionAtDown === sessionRef.current)
          cb.onOpenMmbPopup?.({ x: e.clientX, y: e.clientY });
        return;
      }
      if (down.button !== 0) return;

      /* PointsOn drag ended: finish cleanly, no pick/select side effects. */
      if (down.startedOnGrip) {
        finishGripDrag();
        return;
      }

      // SketchUp keyboard tools can take ownership without moving focus away
      // from the canvas. The previous tool must not use this press's release.
      if (down.interactionProfile === "sketchup" && down.sessionAtDown !== sessionRef.current) return;

      if (down.interactive) {
        /* Interactive LMB click: snapped 3D point pick (no marquee / object select). */
        if (dist < 5) {
          if(down.packedProofAtDown){
            const old=down.packedProofAtDown,live=packedProofRead.current?.();
            if(!live||old.session!==live.session||old.geometryRevision!==live.geometryRevision||
                old.visibility!==live.visibility||old.visibilityRevision!==live.visibilityRevision||
                down.sessionAtDown!==sessionRef.current)return;
          }
          if (sessionRef.current?.chamferPick || sessionRef.current?.filletPick) {
            // A construction-plane snap cannot identify the retained ray of a crossing line.
            const hit = pickMeshAndCurveAt(e.clientX,e.clientY,down.pane);
            if (hit.curveId && hit.curvePoint && hit.curveDistance<=hit.meshDistance) {
              cb.onViewportPickPoint?.(hit.curvePoint.toArray(),null,hit.curveId);
            }
            return;
          }
          if (down.facePlane !== sessionRef.current?.facePlane) return;
          const cachedPick = lastHoverPickRef.current;
          const currentPointSession=sessionRef.current, pointFrame=currentPointSession?.viewportPointFrame;
          if((pointFrame||down.sessionAtDown?.viewportPointFrame)&&(!pointFrame||down.sessionAtDown!==currentPointSession||down.pane!==pointFrame.preset||paneAtClient(e.clientX,e.clientY)!==down.pane||layoutRef.current!=="single"||cplaneRef.current!==pointFrame.plane))return;
          const drawingPlane = pointFrame?.plane ?? currentPointSession?.centerArcPlane ?? currentPointSession?.rectanglePlane;
          if ((drawingPlane || down.sessionAtDown?.centerArcPlane || down.sessionAtDown?.rectanglePlane) &&
              down.sessionAtDown !== sessionRef.current) return;
          const componentPick = sessionRef.current?.commandName==="ComponentInsert" ||
            down.sessionAtDown?.commandName==="ComponentInsert";
          if(componentPick&&down.sessionAtDown!==sessionRef.current)return;
          if (axisLock.current && down.sessionAtDown !== axisLock.current.session) return;
          const surfacePick = sessionRef.current?.pickConstraint.kind === "surface-distance" ||
            down.sessionAtDown?.pickConstraint.kind === "surface-distance";
          if (surfacePick && down.sessionAtDown !== sessionRef.current) return;
          const pencilClick = down.interactionProfile === "sketchup" && sessionRef.current?.commandName === "Line";
          const canReusePick = !surfacePick && !componentPick && !drawingPlane && !axisLock.current && !down.facePlane &&
            !pencilClick && !packedProofScope.current.enabled &&
            cachedPick !== null &&
            cachedPick.session === sessionRef.current &&
            cachedPick.aids === aidsRef.current &&
            cachedPick.cplane === cplaneRef.current &&
            cachedPick.pane === down.pane &&
            cachedPick.cameraKey === pickCameraKey(down.pane) &&
            cachedPick.shiftKey === e.shiftKey &&
            cachedPick.stepIndex === (sessionRef.current?.stepIndex ?? -1) &&
            Math.hypot(e.clientX - cachedPick.clientX, e.clientY - cachedPick.clientY) <= 5;
          const computed =
            canReusePick && cachedPick
              ? { point: cachedPick.point, snap: cachedPick.snap }
              : computeInteractivePoint(e.clientX, e.clientY, down.pane, e.shiftKey, pencilClick,true);
          const rimLookup=sketchPullRef.current?.rectangleRim;
          if(pencilClick && rimLookup && !axisLock.current && !e.shiftKey && down.pane==="perspective" &&
             layoutRef.current==="single" && !pencilReferenceClipped() && aidsRef.current.osnap) {
            const camera=panesRef.current.get("perspective")?.camera;
            const frame=wrap.getBoundingClientRect();
            const rim=camera instanceof THREE.PerspectiveCamera ? pickRectanglePencilRim({camera,frame,
              probe:frontRectangleRegionAt,rim:rimLookup,
              competingCurve:p=>curveCoversRectangleRim(p,camera,frame.width,frame.height)},e.clientX,e.clientY,computed?.snap??null) : undefined;
            const axis=computed?.pencilAxis,points=sessionRef.current?.pickedPoints,first=points?.[points.length-1];
            if(rim&&(axis===undefined||!first||validAxisPreview(first,rim.point,axis))) {
              const snap:SnapHit={point:rim.point,kind:"Near",pencilRim:rim};
              setHoverSnap(snap);
              setHoverScreen({x:e.clientX-frame.left,y:e.clientY-frame.top});
              cb.onViewportPickPoint?.(rim.point,snap);
              return;
            }
          }
          if (computed) {
            const lock = axisLock.current;
            const axis = lock?.axis ?? computed.pencilAxis;
            const points = (lock?.session ?? sessionRef.current)?.pickedPoints;
            if (axis !== undefined && points?.length &&
                !validAxisPreview(points[points.length - 1]!, computed.point, axis)) return;
            const rect = wrap.getBoundingClientRect();
            setHoverScreen({ x: e.clientX - rect.left, y: e.clientY - rect.top });
            setHoverSnap(computed.snap);
            cacheHoverPick(computed, e.clientX, e.clientY, down.pane,e.shiftKey);
            const snap=computed.snap;
            // Planar/other constraints can deliberately project the selected
            // point elsewhere; that no longer authorizes a topological split.
            const receiptMatches=snap?.pencilEdge?.point.every((n,i)=>n===computed.point[i]);
            cb.onViewportPickPoint?.(computed.point,snap?.pencilEdge && !receiptMatches
              ? {...snap,pencilEdge:undefined} : snap,undefined,pointFrame&&currentPointSession?{session:currentPointSession,frame:pointFrame,generation:down.interactionGeneration}:undefined);
          }
        }
        return;
      }
      if (down.startedOnGumball) return;

      if (down.appearanceSample) {
        if (dist < 5 && cb.onSampleMeshAppearance === down.appearanceSample) {
          const pick=contextHitAt(e.clientX,e.clientY,down.pane,true);
          down.appearanceSample(pick.kind==="picked"&&pick.type==="mesh"?pick.id:null);
        }
        return;
      }

      const selectionKeys = {shiftKey:down.shiftKey,ctrlKey:down.selectionCtrlKey};

      /* Ctrl+Shift+Left-Click: Rhino sub-object face selection (exact shortcut). */
      if (((down as DownInfo).ctrlShift || nativeSubDRef.current.postSelect) && dist < 5) {
        if(pickOwnedGeometry(e,down,"subObject"))return;
        const sub = pickSubObjectAt(e.clientX, e.clientY, down.pane);
        if (!sub && down.edgeRecords === recordsRef.current && cb.onSelectComponentEdges &&
            !sessionRef.current && !nativeSubDRef.current.postSelect && nativeSubDRef.current.mode === "edge") {
          const target = singlePhysicalEdge(e.clientX, e.clientY, down.pane, wrap);
          if (target) cb.onSelectComponentEdges([target], []);
          return;
        }
        cb.onSelectSubObject?.(sub, e.altKey, e.ctrlKey || e.metaKey);
        return;
      }

      if (dist < 5) {
        if(pickOwnedGeometry(e,down,"body"))return;
        if(!sessionRef.current)groupClicks.record(down.interactionGeneration);
        /* Left click pick: meshes AND curves; a closer curve hit wins.
           Reuse the pointerdown pick only for a stationary click at the
           exact same pixel with camera/records/locks/filter unchanged;
           any doubt falls back to a fresh raycast at the up position. */
        const reuse = down.pickReuse;
        const canReuseDownPick =
          !!reuse &&
          e.clientX === down.startX &&
          e.clientY === down.startY &&
          reuse.records === recordsRef.current &&
          reuse.pickCurves === pickCurvesRef.current &&
          reuse.locked === lockedRef.current &&
          reuse.lockedCurves === lockedCurveRef.current &&
          reuse.filter === selectionFilterRef.current &&
          reuse.renderToken === renderTokenRef.current &&
          reuse.cameraKey === pickCameraKey(down.pane);
        const pickedBoth = canReuseDownPick
          ? {
              meshId: down.startedOnMeshId,
              curveId: down.startedOnCurveId,
              meshDistance: down.pickedMeshDistance ?? Infinity,
              curveDistance: down.pickedCurveDistance ?? Infinity,
            }
          : pickMeshAndCurveAt(e.clientX, e.clientY, down.pane);
        const hitMeshOrCurve = !!(pickedBoth.meshId || pickedBoth.curveId);
        const mode = selectionMode(selectionKeys, hitMeshOrCurve,down.interactionProfile);
        if (!mode) return; // a modified miss must not clear the rest of the selection
        if (hitMeshOrCurve) {
          cb.onSelectLight?.(null);
          cb.onSelectAnnotation?.(null);
        }
        // SketchUp Select replaces the whole ordinary selection, not just
        // the clicked geometry type. Mixed groups already own both channels.
        const replaceWhole = down.interactionProfile === "sketchup" && mode === "replace" &&
          !down.sessionAtDown && !sessionRef.current;
        if (
          pickedBoth.curveId &&
          (!pickedBoth.meshId || pickedBoth.curveDistance <= pickedBoth.meshDistance)
        ) {
          if (!cb.onPickMixedGroup?.(pickedBoth.curveId, mode)) {
            if (replaceWhole) cb.onSelectMeshes?.([], "replace");
            cb.onSelectCurves?.([pickedBoth.curveId], mode);
          }
        } else if (pickedBoth.meshId) {
          if (!cb.onPickMixedGroup?.(pickedBoth.meshId, mode)) {
            if (replaceWhole) cb.onSelectCurves?.([], "replace");
            cb.onSelectMeshes?.([pickedBoth.meshId], mode);
          }
        } else {
          /* Wave P-4H2: no mesh/curve hit -> try light / annotation gizmos. */
          const aux = pickLightOrAnnotationAt(e.clientX, e.clientY, down.pane);
          if (aux.lightId) {
            cb.onSelectMeshes?.([], "replace");
            cb.onSelectCurves?.([], "replace");
            cb.onSelectAnnotation?.(null);
            cb.onSelectLight?.(aux.lightId);
          } else if (aux.annotationId) {
            cb.onSelectMeshes?.([], "replace");
            cb.onSelectCurves?.([], "replace");
            cb.onSelectLight?.(null);
            cb.onSelectAnnotation?.(aux.annotationId);
          } else {
            cb.onSelectMeshes?.([], "replace");
            cb.onSelectCurves?.([], "replace");
            cb.onSelectLight?.(null);
            cb.onSelectAnnotation?.(null);
          }
        }
        return;
      }

      publishMarqueeSelection(down,e,{
        rect:()=>wrap.getBoundingClientRect(), currentEdgeRecords:recordsRef.current,
        componentEligible:!sessionRef.current&&!nativeSubDRef.current.postSelect&&
          nativeSubDRef.current.mode!=="face"&&nativeSubDRef.current.mode!=="vertex",
        pickComponentEdges, computeMarqueeSelection, computeMarqueeCurveSelection,
        computeExactMarqueeSelection:(area,preset)=>{
          const binding=exactBinding.current,pane=panesRef.current.get(preset),display=kernelDisplayRef.current;
          if(!binding||binding.view!==down.exactViewAtDown||!pane||!display)return {bodies:[],curves:[]};
          const {w,h}=containerSize(),filter=selectionFilterRef.current;
          const bodyBlocked=new Set([...exactUi.current.hiddenMeshIds,...lockedRef.current]);
          const curveBlocked=new Set([...exactUi.current.hiddenCurveIds,...lockedCurveRef.current]);
          return display.computeExactMarqueeSelection(binding,area,pane.camera,paneRectForPreset(preset,w,h),
            id=>passesSelectionFilter("surface",filter)&&!bodyBlocked.has(id),id=>passesSelectionFilter("curve",filter)&&!curveBlocked.has(id));
        },
        onExactMarquee:exactUi.current.onExactMarquee,
        onEdges:cb.onSelectComponentEdges,onMeshes:cb.onSelectMeshes,onCurves:cb.onSelectCurves,
      });
    };

    const onUp = (e: PointerEvent) => endPointer(e, false);
    const onCancel = (e: PointerEvent) => endPointer(e, true);
    const onLeave = () => {
      axisCursor = null;
      clearPencilDwell();
      if (axisLock.current?.source !== "reference") setReferenceCue(null);
      setInferredAxis(null);
      cancelAnimationFrame(refreshFrame);
      setHoverSnap(null);
      setHoverScreen(null);
      smartTrack.clearTracking(activePaneRef.current);
      clearPickMarker();
      if (hoverGripMeshRef.current) {
        hoverGripMeshRef.current = null;
        refreshGripColors();
      }
    };

    /* Tap Ctrl mid-Gumball-drag toggles Copy (Rhino tap-to-copy, on Ctrl).
       Alt works like native Rhino too: holding/tapping Alt during a drag
       turns Copy on (and keeps it on until pointerup). The held flags also
       seed Copy when Ctrl/Alt was down at drag start; keyup never clears a
       tapped-on Copy — only another Ctrl tap, drag end, or
       finishGumballDrag resets it. */
    const onKeyDownGumballCopy = (e: KeyboardEvent) => {
      /* Q-9B: Esc clears temporary SmartPoints. */
      if (e.key === "Escape") {
        if (downInfoRef.current?.edgeRecords && pointerOwner.cancel("canvas")) {
          downInfoRef.current = null;
          setMarquee(null);
          updateControlsEnabled();
        }
        if(pointerOwner.mode==="dragging") cancelHandleDrag();
        else cancelFaceDrag();
        const down = downInfoRef.current;
        if (down?.domOnlyMarquee && canPaintOnlyMarquee(down)) {
          pointerOwner.cancel("canvas");
          downInfoRef.current = null;
          setMarquee(null);
          updateControlsEnabled();
        }
        if (downInfoRef.current) downInfoRef.current.orbitRecords = undefined;
        smartTrack.clearPoints();
        return;
      }
      const isAlt = e.key === "Alt" || e.code === "AltLeft" || e.code === "AltRight";
      if ((gumballRef.current?.cutting || gumballRef.current?.surfaceExtruding) &&
          (isAlt || e.key === "Shift" || e.key === "Control" || e.key === "Meta")) {
        e.preventDefault(); cancelHandleDrag(); return;
      }
      if (isAlt) {
        altKeyHeldRef.current = true;
        if (gumballDraggingRef.current) {
          /* Keep Windows from handing focus to the browser menu bar mid-drag. */
          e.preventDefault();
          if (!latchFaceCopy()) setGumballCopy(true);
        }
        return;
      }
      if (e.key !== "Control" && e.code !== "ControlLeft" && e.code !== "ControlRight") return;
      ctrlKeyHeldRef.current = true;
      if (!e.repeat) smartTrack.registerHovered();
      if (gumballDraggingRef.current && !e.repeat && !subObjectDragRef.current.copy) {
        setGumballCopy(!gumballCopyRef.current);
      }
    };
    const onKeyUpGumballCopy = (e: KeyboardEvent) => {
      if (e.key === "Alt" || e.code === "AltLeft" || e.code === "AltRight") {
        altKeyHeldRef.current = false;
        return;
      }
      if (e.key !== "Control" && e.code !== "ControlLeft" && e.code !== "ControlRight") return;
      ctrlKeyHeldRef.current = false;
    };

    wrap.addEventListener("contextmenu", onContextMenu);
    const stopProfileTransition=subscribeViewportInteractionTransition(()=>{
      // Release/number entry from the previous controls must not publish a
      // Gumball transform, even while the same group or block remains open.
      cancelGumballNumericInput();
      if(pointerOwner.mode==="dragging"){
        cancelHandleDrag();
        pointerOwner.cancel("gumball");
      }
      pointerOwner.cancel("canvas");
      groupClicks.retire();
      clearPencilDwell();
      altKeyHeldRef.current=false;
      ctrlKeyHeldRef.current=false;
      downInfoRef.current=null;
      ctrlDollyRef.current=null;
      orbitingRef.current=false;
      finishGripDrag(); // completed move samples were already committed
      lastHoverPickRef.current=null;
      cancelAnimationFrame(refreshFrame);
      setMarquee(null);
      setHoverSnap(null);
      setHoverScreen(null);
      clearPickMarker();
      updateControlsEnabled();
    });
    wrap.addEventListener("pointerleave", onLeave);
    wrap.addEventListener("mousedown", onMouseDownCapture, true);
    wrap.addEventListener("keydown", onAxisKey);
    wrap.addEventListener("pointerdown", onDownCapture, true);
    wrap.addEventListener("pointerdown", onDown);
    wrap.addEventListener("dblclick", onDoubleClick);
    wrap.addEventListener("wheel", onWheelCapture, { capture: true, passive: true });
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onCancel);
    window.addEventListener("keydown", onOrbitKey, true);
    window.addEventListener("keydown", onKeyDownGumballCopy);
    window.addEventListener("keyup", onKeyUpGumballCopy);
    window.addEventListener("keyup", onAxisKeyUp);
    window.addEventListener("blur", onAxisBlur);

    return () => {
      cancelAnimationFrame(refreshFrame);
      wrap.removeEventListener("contextmenu", onContextMenu);
      clearPencilDwell();
      stopProfileTransition();
      wrap.removeEventListener("pointerleave", onLeave);
      wrap.removeEventListener("mousedown", onMouseDownCapture, true);
      wrap.removeEventListener("keydown", onAxisKey);
      wrap.removeEventListener("pointerdown", onDownCapture, true);
      wrap.removeEventListener("pointerdown", onDown);
    wrap.removeEventListener("dblclick", onDoubleClick);
      wrap.removeEventListener("wheel", onWheelCapture, { capture: true });
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onCancel);
      window.removeEventListener("keydown", onOrbitKey, true);
      window.removeEventListener("keydown", onKeyDownGumballCopy);
      window.removeEventListener("keyup", onKeyUpGumballCopy);
      window.removeEventListener("keyup", onAxisKeyUp);
      window.removeEventListener("blur", onAxisBlur);
      pointerOwner.cancel("canvas");
      finishGripDrag();
      downInfoRef.current = null;
      ctrlDollyRef.current = null;
      setMarquee(null);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  function handleTabDoubleClick(preset: CameraPreset) {
    const cb = callbacksRef.current;
    if (layoutRef.current === "4view") {
      cb.onCameraPresetChange?.(preset);
      cb.onViewportLayoutChange?.("single");
      setActivePanePreset(preset);
    } else {
      cb.onViewportLayoutChange?.("4view");
    }
  }

  function handlePresetPillDoubleClick(preset: CameraPreset) {
    if (layoutRef.current === "single" && preset === cameraPresetRef.current) {
      callbacksRef.current.onViewportLayoutChange?.("4view");
    }
  }
  const isLightBackdrop = LIGHT_BACKDROP_MODES.has(displayMode);
  const isZh = language === "zh-CN";
  const isInteractive = interactiveSession != null;
  const dimensionScreen = ((): { x: number; y: number } | null => {
    if (!interactivePreview?.dimensionLabel) return null;
    const anchor = interactivePreview.dimensionAnchor;
    if (anchor) {
      const pane = panesRef.current.get(activePane);
      const wrapEl = canvasWrapRef.current;
      if (pane && wrapEl) {
        const rect = paneRectForPreset(activePane, wrapEl.clientWidth || 1, wrapEl.clientHeight || 1);
        const projected = projectToContainer(
          new THREE.Vector3(anchor[0], anchor[1], anchor[2]),
          pane.camera,
          rect,
        );
        if (projected) return projected;
      }
    }
    if (hoverSnap && hoverSnap.screenX != null && hoverSnap.screenY != null) {
      return { x: hoverSnap.screenX, y: hoverSnap.screenY };
    }
    return hoverScreen;
  })();
  const { cadDragOver, handleCadDragEnter, handleCadDragOver, handleCadDragLeave, handleCadDrop } = useViewportFileDrop(onImportDroppedFiles);

  return (
    <div className={`viewport3d${isLightBackdrop ? " is-light-mode" : ""}`} ref={mountRef}>
      <div
        className="viewport3d-canvas"
        ref={canvasWrapRef}
        style={isInteractive ? { cursor: "crosshair" } : undefined}
        onDragEnter={handleCadDragEnter}
        onDragOver={handleCadDragOver}
        onDragLeave={handleCadDragLeave}
        onDrop={handleCadDrop}
      />

      <ViewportWholeObjectPaintCue
        paintingWholeObject={paintingWholeObject}
        isZh={isZh}
      />
      <ViewportHeatmapLegend
        allMeshes={allMeshes}
        hiddenMeshIds={hiddenMeshIds}
      />
      <ViewportGroupEditCue
        isZh={isZh}
        editingGroupLabel={editingGroupLabel}
        onExitGroupEdit={onExitGroupEdit}
        onDoubleClickMesh={onDoubleClickMesh}
      />
      <ViewportDropOverlay
        cadDragOver={cadDragOver}
        isZh={isZh}
      />
      <ViewportPaneTabs
        viewportLayout={viewportLayout}
        activePane={activePane}
        onActivatePane={setActivePanePreset}
        onMaximizePane={handleTabDoubleClick}
        onHoverPane={preset => { if (!downInfoRef.current) setActivePanePreset(preset); }}
      />
      {/* Rhino window / crossing selection marquee */}
      <div style={{ position: "absolute", inset: 0, overflow: "hidden", pointerEvents: "none", zIndex: 7 }}>
        <div ref={marqueeOverlayRef} hidden aria-hidden="true" data-testid="viewport-marquee"
          style={{ position: "absolute", boxSizing: "border-box" }} />
      </div>

      <ViewportPointHud
        isInteractive={isInteractive}
        hoverScreen={hoverScreen}
        packedProofStatus={packedProofStatus}
        packedProofSupports={packedProofSupports}
        osnapEnabled={aids.osnap}
        language={language}
        hoverSnap={hoverSnap}
        smartTrackHud={smartTrackHud}
        interactivePreview={interactivePreview}
        dimensionScreen={dimensionScreen}
        sketchHint={sketchHint}
      />
      <ViewportGumballNumericHud
        pushPullUi={pushPullUi}
        units={optionsRef.current.units}
        gumballNumeric={gumballNumeric}
        gumballNumericInputRef={gumballNumericInputRef}
        gumballNumericText={gumballNumericText}
        setGumballNumericText={setGumballNumericText}
        applyGumballNumericInput={() => applyGumballNumericInput(gumballNumericText)}
        cancelGumballNumericInput={cancelGumballNumericInput}
      />
      <ViewportClippingHud
        clippingPlane={clippingPlane}
        computeModelBox={computeModelBox}
        isZh={isZh}
        onChangeClippingPlane={onChangeClippingPlane}
      />
      <ViewportCadReferenceCue
        hasCadReferences={!!cadLineReferences?.length}
        cadClipped={cadClipped}
        isZh={isZh}
        cadRenderState={cadRenderState}
      />
      <ViewportGumballFeedback
        wallCut={wallCut}
        cutHover={cutHover}
        cutStatus={cutStatus}
        isZh={isZh}
        surfaceExtrude={surfaceExtrude}
        gumballEnabled={aids.gumball}
        isInteractive={isInteractive}
        subObjectSelection={subObjectSelection}
        gumballDraggingUi={gumballDraggingUi}
        hasNumericInput={!!gumballNumeric}
        exactScaleFeedback={exactScaleFeedback}
        surfaceAxisHover={surfaceAxisHover}
        gumballCopyUi={gumballCopyUi}
        viewportLayout={viewportLayout}
        physicalEdgeSelection={physicalEdgeSelection}
      />
      <ViewportChrome
        allMeshes={allMeshes}
        allCurves={allCurves}
        legacyView={kernelRead?.view}
        exactView={kernelViewportV2?.view}
        referenceImages={referenceImages}
        selectedMeshIds={selectedMeshIds}
        selectedCurveIds={selectedCurveIds}
        aids={aids}
        interactiveSession={interactiveSession}
        subObjectSelection={subObjectSelection}
        displayMode={displayMode}
        viewportLayout={viewportLayout}
        activePane={activePane}
        cameraPreset={cameraPreset}
        onCameraPresetChange={onCameraPresetChange}
        setActivePanePreset={setActivePanePreset}
        onViewportLayoutChange={onViewportLayoutChange}
        isZh={isZh}
        isInteractive={isInteractive}
        onDisplayModeChange={onDisplayModeChange}
        fitAllPanes={fitAllPanes}
        fitSelectedPanes={fitSelectedPanes}
        interactionProfile={interactionProfile}
        handlePresetPillDoubleClick={handlePresetPillDoubleClick}
        showText={showText}
        setShowText={setShowText}
        result={result}
        softwareRenderer={softwareRenderer}
        gumballDraggingUi={gumballDraggingUi}
        referenceCue={referenceCue}
        axisEndOn={axisEndOn}
        axisCue={axisCue}
        axisLock={axisLock}
        inferredAxis={inferredAxis}
      />
    </div>
  );
}
