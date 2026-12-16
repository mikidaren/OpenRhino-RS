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
import { isFaceCopyGrip, type FaceCopyGripLease } from "../viewport/faceCopyGrip";
import { surfaceExtrudeAxisMask, type SurfaceExtrudeAxis, type SurfaceExtrudeHost, type SurfaceExtrudeLease } from "../viewport/surfaceExtrude";
import { singleExtrudeProfile } from "../app/rhino/curveExtrudeSelection";
import { canSketchPullReplace } from "../viewport/sketchKeys";
import { createRectangleRegionPickReceipts } from "../viewport/rectangleRegionPickReceipt";
import { pickRectanglePencilRim } from "../viewport/rectanglePencilRim";
import { installSketchPull, type SketchPullHost } from "../viewport/sketchPullInput";
import { sketchPullFrontHit } from "../viewport/sketchPullFrontHit";
import { lockedRhinoFaceOccludes } from "../viewport/lockedRhinoFaceOcclusion";
import type { ExactNormalDrag } from "../app/rhino/exactRequest";
import type { PushPullEdit } from "../app/rhino/pushPullEdit";
import { formatMeasurement, parseModelLength } from "../core/measurement";
import { Line2 } from "three/examples/jsm/lines/Line2.js";
import { LineGeometry } from "three/examples/jsm/lines/LineGeometry.js";
import { LineMaterial } from "three/examples/jsm/lines/LineMaterial.js";
import { controlEdgeFraction } from "../rhino/knifeStripSession";
import { subdPickTopology, subdPickEdge } from "../core/geometry/subdPickTopology";
import type { SubDCage } from "../core/geometry/subd";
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
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type DragEvent as ReactDragEvent, type MutableRefObject } from "react";
import * as THREE from "three";
import { ViewportTools } from "./ViewportTools";
import { isSoftwareRenderer } from "../viewport/softwareRenderer";
import { ChevronDown, FileUp, MousePointer2 } from "lucide-react";
import type {
  ArchObjectProps,
  CameraPreset,
  CurveData,
  DisplayMode,
  EvaluationResult,
  GumballMode,
  GumballTransformDelta,
  HeatmapMetadata,
  InteractivePreview,
  InteractiveSessionState,
  ModelingAids,
  RhinoOptionsState,
  SnapHit,
  SubObjectSelection,
  SubDSelectionMode,
  SubObjectKind,
  TriMeshData,
  ViewportLayout,
} from "../types/blueprint";
import { DEFAULT_RHINO_OPTIONS, extractCoplanarFaceRegion } from "../rhino/arch";
import {
  CAMERA_PRESETS,
  CONCEPT_SKY,
  DISPLAY_MODES,
  FOUR_POS,
  FOUR_PRESETS,
  LIGHT_BACKDROP_MODES,
  PRESET_LABEL,
  disposeObject,
  finiteOr,
  parseColorSafe,
} from "../viewport/constants";
import { sunFrustum } from "../viewport/sunFrustum";
import { buildCPlaneGrid, buildGroundShadowCatcher, buildOriginAxes } from "../viewport/grid";
import { WORLD_TOP_CPLANE, cplaneZAxis, sameCPlane } from "../viewport/cplane";
import type { CPlaneState } from "../viewport/cplane";
import {
  buildPushPullPreviewGroup,
  buildSubObjectHighlight,
  extractCoplanarFaceRegionFallback,
} from "../viewport/subObject";
import {
  buildCurveSegments,
  buildSnapCandidates,
  computeInteractivePoint as computeInteractivePointCore, pointerOrtho, commandDrawingFrame,
  findOsnapHit as findOsnapHitCore,OSNAP_ORDER,osnapFilterEnabled,
  paneRectForLayout,
  projectToContainer,
} from "../viewport/osnap";
import { pickFacePlane } from "../viewport/pickFacePlane";
import { createPackedCadBrowserTransport } from "../viewport/packedCadBrowserTransport";
import {createPackedMixedCadBrowserTransport} from "../viewport/packedMixedCadBrowserTransport";
import {PackedMixedCadHost,type MixedCadHostAuthority} from "../viewport/packedMixedCadHost";
import type {PackedMixedDxfReceipt} from "../cad/packedMixedDxfReceipt";
import { PackedCadSnapLifecycle,PREPARING_PACKED_CAD_SNAP,type PackedCadSnapScope } from "../viewport/packedCadSnapLifecycle";
import type { PackedViewportCadLease } from "../viewport/packedCadViewportProof";
import type { PackedSnapLease } from "../viewport/packedEndMidSnap";
import type { PaneRect, SnapCandidate, SnapSegment } from "../viewport/osnap";
import {
  applyGumballDeltaToOriginals,
  buildGumballSnapshot,
  buildGumballTransformDelta,
  gumballModeForHandleKind,
} from "../viewport/gumball";
import type { GumballSnapshot } from "../viewport/gumball";
import {
  RhinoGumball,
  buildGumballNumericTransform,
  parseGumballNumericExpression,
} from "../viewport/rhinoGumball";
import type {
  RhinoGumballDragResult,
  RhinoGumballHandleInfo,
} from "../viewport/rhinoGumball";
import { useGumballSettings, resetGumballPivot } from "../viewport/gumballSettings";
import { objectFrame } from "../viewport/gumballFrame";
import { extrudeCurveLocal } from "../core/geometry/localOps";
import {
  buildSceneMesh,
  selectionUpdater,
  resolveHeatmapMeta,
  resolveVertexColors,
} from "../viewport/materials";
import type { CurveRecord, MeshRecord } from "../viewport/materials";
import { CurveDisplayPrefix, type CurveDisplayInput } from "../viewport/curveDisplayPrefix";
import { certifyIdleCurveIds, idleCurveSelectionStamp } from "../viewport/idleCurveSelection";
import { buildSceneLightsGroup } from "../viewport/lights";
import type { SceneLight } from "../viewport/lights";
import type { UvMappingMode } from "../viewport/uvMapping";
import { DraftingLayer } from "../viewport/draftingLayer";
import { annotationAnchorPosition } from "../viewport/drafting";
import type { DraftingAnnotation } from "../viewport/drafting";
import {
  applySceneLodAndCulling,
  createVolumetricCloudDome,
  loadGraphicsQuality,
  cloudDriftSpeed,
} from "../viewport/graphicsQuality";
import type {
  GraphicsQualitySettings,
  VolumetricCloudDome,
} from "../viewport/graphicsQuality";
import {
  DEFAULT_ANALYSIS_OVERLAYS,
  buildCurvatureGraphOverlay,
  buildDirOverlay,
  buildNakedEdgeOverlay,
} from "../viewport/analysisModes";
import type { AnalysisOverlayState } from "../viewport/analysisModes";
import {
  clientToPaneNdc,
  applyPaneMouseProfile,
  createPaneCameras,
  dollyPaneByDragDelta,
  fitCameraToBounds,
  syncPaneCameraSizes,
} from "../viewport/cameraController";
import type { PaneState } from "../viewport/cameraController";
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
  marqueeEdgeTest,
} from "../viewport/marqueeSelect";
import { paintMarqueeOverlay } from "../viewport/marqueeOverlay";
import { createMarqueeSkyClock } from "../viewport/marqueeSkyClock";
import type { MarqueeState, PhysicalEdgePick } from "../viewport/marqueeSelect";
import { physicalSubObjectEdges } from "../viewport/physicalSubObjectEdges";
import { LineSegments2 } from "three/examples/jsm/lines/LineSegments2.js";
import { LineSegmentsGeometry } from "three/examples/jsm/lines/LineSegmentsGeometry.js";
import {
  GRIP_ACTIVE_COLOR,
  GRIP_COLOR,
  buildClippingPlaneGizmo,
  buildControlPointOverlay,
  makeThreeClippingPlane,
} from "../viewport/controlPoints";
import type { ClippingPlaneConfig, ControlPointHandle } from "../viewport/controlPoints";
import { clippingSectionFrameCorners } from "../viewport/rhino8";
import type { ClippingSectionState } from "../viewport/rhino8";
import {
  MAX_SMART_POINTS,
  SMART_TRACK_CYAN_HEX,
  SMART_TRACK_DWELL_MS,
  SMART_TRACK_WHITE_HEX,
  SmartPointDwellTracker,
  registerSmartPoint,
  resolveSmartTrackPoint,
  smartPointKeyFor,
  smartTrackGuideSegmentPositions,
  smartTrackHudLabel,
} from "../viewport/smartTrack";
import type { SmartPoint, SmartTrackSnapResult } from "../viewport/smartTrack";
import {
  bakeProceduralStudioEnvironment,
  isSupportedCadFilename,
  shouldUseStudioEnvironment,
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
export interface Viewport3DProps {
  interactionProfile?: InteractionProfile;
  sketchPull?: SketchPullHost;
  bindSketchPullViewport?: (start: (() => void) | null) => void;
  documentRevision?: number;
  readPackedDxfProofLease?:()=>PackedViewportCadLease|null;
  packedMixedDxfSource?:{receipt:PackedMixedDxfReceipt;read:()=>MixedCadHostAuthority|null};
  axisLock: MutableRefObject<SketchAxisLock | null>;
  wallCut?: import("../app/rhino/wallCut").WallCut;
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
  onViewportPickPoint?: (point: [number, number, number], snap: SnapHit | null, curveId?: string) => void;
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
  onBeginPushPull?: (sub: SubObjectSelection, extrude: boolean, hit: TriMeshData, normalArrow:boolean) => PushPullEdit | ExactNormalDrag | undefined;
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
  const cadDragCounterRef = useRef(0);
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
  const subObjectDragRef = useRef<{
    active: boolean;
    startCentroid: THREE.Vector3;
    distance: number;
    /* Extrude-dot drags feed an explicit distance (pivot stays put). */
    explicit?: boolean;
    edit?: PushPullEdit | ExactNormalDrag;
    normalArrowFace?: SubObjectSelection;
    /** Even a refused copy owns the gesture and cannot become PushPull on release. */
    copy?: { face: SubObjectSelection; lease: FaceCopyGripLease | null };
  }>({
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
  const [cadDragOver, setCadDragOver] = useState(false);
  const [activePane, setActivePane] = useState<CameraPreset>(cameraPreset);
  const marqueeOverlayRef = useRef<HTMLDivElement | null>(null);
  const [cutStatus,setCutStatus] = useState<{distance:number;ready:boolean}|null>(null);
  const [cutHover,setCutHover] = useState(false);
  const [surfaceAxisHover, setSurfaceAxisHover] = useState<number | null>(null);
  const surfaceExtrudeLease = useRef<SurfaceExtrudeLease | null>(null);
  const [gumballDraggingUi, setGumballDraggingUi] = useState(false);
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
  /* Q-25B: heatmap legend dismissed per current heatmap title. */
  const [dismissedHeatmapTitle, setDismissedHeatmapTitle] = useState<string | null>(null);
  /* Q-11B: Rhino 9 Gumball click-to-type inline numeric input popover,
     opened by a <4px click on a move/rotate/scale/extrude handle. */
  const [gumballNumeric, setGumballNumeric] = useState<{
    handle: RhinoGumballHandleInfo;
    axisWorld: [number, number, number];
    x: number;
    y: number;
  } | null>(null);
  const [gumballNumericText, setGumballNumericText] = useState("");
  const gumballNumericInputRef = useRef<HTMLInputElement | null>(null);
  const gumballNumericRef = useRef<{
    handle: RhinoGumballHandleInfo;
    axisWorld: [number, number, number];
    x: number;
    y: number;
  } | null>(null);
  useEffect(() => {
    if (!gumballNumeric) return;
    const el = gumballNumericInputRef.current;
    if (el) {
      el.focus();
      el.select();
    }
  }, [gumballNumeric]);
  /* Rhino 9 viewport title dropdown: anchored at the top-left title pill
     ("title") or above the bottom-left active-mode badge ("badge"). */
  const [titleMenuAnchor, setTitleMenuAnchor] = useState<"title" | "badge" | null>(null);
  const titleMenuRef = useRef<HTMLDivElement | null>(null);
  const badgeMenuRef = useRef<HTMLDivElement | null>(null);
  useEffect(() => {
    if (!titleMenuAnchor) return;
    const onPointerDown = (event: PointerEvent) => {
      const target = event.target as Node | null;
      if (!target) return;
      if (titleMenuRef.current?.contains(target) || badgeMenuRef.current?.contains(target)) return;
      setTitleMenuAnchor(null);
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") setTitleMenuAnchor(null);
    };
    document.addEventListener("pointerdown", onPointerDown);
    document.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown);
      document.removeEventListener("keydown", onKeyDown);
    };
  }, [titleMenuAnchor]);

  /* Q-9B: toggling SmartTrack off or ending the command clears points. */
  useEffect(() => {
    if (!smartTrackOn) clearSmartTrackPoints();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [smartTrackOn]);
  useEffect(() => {
    if (!interactiveSession) clearSmartTrackPoints();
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
  // An exact registry can have an empty origins map for a legacy archive.
  // Keep the old picker in exact documents and while an exact preview is active.
  const exactFaceContextRef = useRef(exactOrigins !== undefined);
  exactFaceContextRef.current = exactOrigins !== undefined;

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
  /* Center-handle pivot relocation: custom pivot per selection, no geometry. */
  const customGumballPivotRef = useRef<{ ids: string; position: THREE.Vector3 } | null>(null);
  const gumballCenterDragRef = useRef<{ startPos: THREE.Vector3 } | null>(null);
  const gumballResetVersionRef = useRef(gumballSettings.resetVersion);

  function setGumballCopy(value: boolean) {
    gumballCopyRef.current = value;
    setGumballCopyUi(value);
  }
  const lastCursorRef = useRef<{ time: number; key: string }>({ time: 0, key: "" });
  /* Q-9B: live SmartTrack state (points, dwell tracker, dwell timer). */
  const smartTrackEnabledRef = useRef(smartTrackOn);
  smartTrackEnabledRef.current = smartTrackOn;
  const smartPointsRef = useRef<SmartPoint[]>([]);
  const smartTrackDwellRef = useRef<SmartPointDwellTracker | null>(null);
  if (smartTrackDwellRef.current === null) {
    smartTrackDwellRef.current = new SmartPointDwellTracker(SMART_TRACK_DWELL_MS);
  }
  const smartTrackTimerRef = useRef<number | null>(null);
  const smartTrackWinRef = useRef<SmartTrackSnapResult | null>(null);
  const smartTrackSeqRef = useRef(0);
  const prevFitSignalRef = useRef(0);
  const prevFitSelectedSignalRef = useRef(0);
  /* Wave P: last applied NamedView restore seq (-1 = none applied yet). */
  const prevRestoreCameraSeqRef = useRef(-1);

  /* ---------------------------------------------------------------- */
  /* Pane geometry helpers                                             */
  /* ---------------------------------------------------------------- */
  function containerSize(): { w: number; h: number } {
    const el = canvasWrapRef.current;
    return { w: el?.clientWidth || 1, h: el?.clientHeight || 1 };
  }

  function paneRectForPreset(preset: CameraPreset, w: number, h: number): PaneRect {
    return paneRectForLayout(layoutRef.current, preset, w, h);
  }
  function paneAtClient(clientX: number, clientY: number): CameraPreset | null {
    const el = canvasWrapRef.current;
    if (!el) return null;
    const rect = el.getBoundingClientRect();
    if (rect.width === 0 || rect.height === 0) return null;
    const x = clientX - rect.left;
    const y = clientY - rect.top;
    if (x < 0 || y < 0 || x >= rect.width || y >= rect.height) return null;
    if (layoutRef.current !== "4view") return cameraPresetRef.current;
    const col = x < rect.width / 2 ? 0 : 1;
    const row = y < rect.height / 2 ? 0 : 1;
    for (const p of FOUR_PRESETS) {
      if (FOUR_POS[p].col === col && FOUR_POS[p].row === row) return p;
    }
    return cameraPresetRef.current;
  }

  function ndcForClient(clientX: number, clientY: number, preset: CameraPreset): THREE.Vector2 | null {
    const el = canvasWrapRef.current;
    if (!el) return null;
    const rect = el.getBoundingClientRect();
    if (rect.width === 0 || rect.height === 0) return null;
    const pane = paneRectForPreset(preset, rect.width, rect.height);
    return clientToPaneNdc(clientX, clientY, rect, pane);
  }

  function syncCameraSizes() {
    const { w, h } = containerSize();
    syncPaneCameraSizes(panesRef.current, w, h, paneRectForPreset);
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
  function computeModelBox(includeReferences=false): THREE.Box3 | null {
    const model = modelRef.current;
    const box = model?.children.length ? new THREE.Box3().setFromObject(model) : new THREE.Box3();
    const cadBounds = includeReferences ? cadRenderOwnerRef.current?.bounds() : null;
    if (cadBounds) box.union(cadBounds);
    return box.isEmpty() ? null : box;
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
    const selected = new Set(selectedRef.current);
    const union = new THREE.Box3();
    let found = false;
    for (const rec of recordsRef.current) {
      if (!selected.has(rec.id)) continue;
      rec.object.updateWorldMatrix(true, false);
      const b = rec.box.clone().applyMatrix4(rec.object.matrixWorld);
      if (!found) union.copy(b);
      else union.union(b);
      found = true;
    }
    const selectedCurvesBox = new Set(selectedCurveRef.current);
    for (const rec of curveRecordsRef.current) {
      if (!selectedCurvesBox.has(rec.id)) continue;
      rec.object.updateWorldMatrix(true, false);
      const b = rec.box.clone().applyMatrix4(rec.object.matrixWorld);
      if (!found) union.copy(b);
      else union.union(b);
      found = true;
    }
    return found && !union.isEmpty() ? union : null;
  }

  function fitPaneToBox(pane: PaneState, box: THREE.Box3, usePresetDir: boolean, fit: "default" | "import" = "default") {
    const { w, h } = containerSize();
    const rect = paneRectForPreset(pane.preset, w, h);
    const aspect = rect.width / Math.max(1, rect.height);
    fitCameraToBounds(pane, box, usePresetDir, aspect, fit);
  }

  function fitPanes(box: THREE.Box3 | null, usePresetDir: boolean, fit: "default" | "import" = "default") {
    if (!box) return;
    const presets =
      layoutRef.current === "4view" ? FOUR_PRESETS : [cameraPresetRef.current];
    for (const preset of presets) {
      const pane = panesRef.current.get(preset);
      if (pane) fitPaneToBox(pane, box, usePresetDir, fit);
    }
  }

  function fitAllPanes(usePresetDir: boolean) {
    fitPanes(computeModelBox(true), usePresetDir);
  }

  function fitSelectedPanes() {
    fitPanes(computeSelectedBox() ?? computeModelBox(), false);
  }

  /* ---------------------------------------------------------------- */
  /* Picking, marquee, cursor raycast                                  */
  /* ---------------------------------------------------------------- */
  function modelRayAt(clientX: number, clientY: number, preset: CameraPreset) {
    const pane = panesRef.current.get(preset);
    if (!pane) return null;
    const ndc = ndcForClient(clientX, clientY, preset);
    if (!ndc) return null;
    pane.camera.updateMatrixWorld();
    pane.camera.updateProjectionMatrix();
    const ray = new THREE.Raycaster();
    const camDist = pane.camera.position.distanceTo(pane.target);
    // Parallel views zoom by frustum size, not distance to the target.
    // Keep depth sorting intact where multiple curves really overlap.
    if (pane.camera instanceof THREE.OrthographicCamera) {
      const { w, h } = containerSize();
      const height = paneRectForPreset(preset, w, h).height;
      ray.params.Line.threshold = orthoCurvePickRadius(pane.camera, height);
    } else {
      ray.params.Line.threshold = Math.max(0.3, camDist * 0.018);
    }
    ray.setFromCamera(ndc, pane.camera);

    return ray;
  }

  function contextHitAt(x: number, y: number, preset: CameraPreset, exactObject=false): FrontHit {
    if (paneAtClient(x, y) !== preset || clippingPlaneRef.current?.enabled ||
        gumballRef.current?.pick(x, y)) return { kind: "blocked" };
    const ray = modelRayAt(x, y, preset);
    if (!ray) return { kind: "blocked" };
    const aux = pickLightOrAnnotationAt(x, y, preset);
    if (aux.lightId || aux.annotationId) return { kind: "blocked" };
    // Visible locked or filtered objects must occlude, not disappear from, this pick.
    const empty = new Set<string>();
    const meshes = meshPickTargets(recordsRef.current, empty, true, true, passesMeshSelectionFilter);
    const curves = curvePickTargets(pickCurvesRef.current, empty, true);
    return frontContextHit(ray.intersectObjects(meshes, false), ray.intersectObjects(curves, false),
      (type, id) => type === "mesh"
        ? !lockedRef.current.includes(id) && passesMeshSelectionFilter(id)
        : !lockedCurveRef.current.includes(id) && passesSelectionFilter("curve", selectionFilterRef.current),exactObject);
  }

  function pickMeshAndCurveAt(
    clientX: number,
    clientY: number,
    preset: CameraPreset,
  ): { meshId: string | null; curveId: string | null; meshDistance: number; curveDistance: number; curvePoint?: THREE.Vector3 } {
    const none = { meshId: null, curveId: null, meshDistance: Infinity, curveDistance: Infinity };
    const ray = modelRayAt(clientX, clientY, preset);
    if (!ray) return none;
    const locked = new Set(lockedRef.current);
    const lockedCurves = new Set(lockedCurveRef.current);
    let meshId: string | null = null;
    let meshDistance = Infinity;
    const filter = selectionFilterRef.current;
    const objects = meshPickTargets(
      recordsRef.current, locked,
      passesSelectionFilter("surface", filter) || passesSelectionFilter("mesh", filter),
      passesSelectionFilter("subd", filter), passesMeshSelectionFilter,
    );
    if (objects.length > 0) {
      const hits = ray.intersectObjects(objects, false);
      for (const hit of hits) {
        const id = hit.object.userData.meshId as string | undefined;
        if (id && !locked.has(id) && passesMeshSelectionFilter(id)) {
          meshId = id;
          meshDistance = hit.distance;
          break;
        }
      }
    }

    let curveId: string | null = null;
    let curveDistance = Infinity;
    let curvePoint: THREE.Vector3 | undefined;
    const curves = curvePickTargets(
      pickCurvesRef.current, lockedCurves, passesSelectionFilter("curve", filter),
    );
    if (curves.length > 0) {
      const hits = ray.intersectObjects(curves, false);
      for (const hit of hits) {
        const id = hit.object.userData.curveId as string | undefined;
        if (id && !lockedCurves.has(id)) {
          curveId = id;
          curveDistance = hit.distance;
          curvePoint = hit.point;
          break;
        }
      }
    }
    return { meshId, curveId, meshDistance, curveDistance, curvePoint };
  }

  /* Fingerprint of everything about the pick ray except the pixel itself
     (pane camera pose + viewport size); compared by reference/value at
     pointerup to validate reuse of the pointerdown pick. */
  function pickCameraKey(preset: CameraPreset): string {
    const pane = panesRef.current.get(preset);
    const rect = canvasWrapRef.current?.getBoundingClientRect();
    if (!pane || !rect) return "";
    const area=paneRectForPreset(preset,rect.width,rect.height);
    return pickViewKey(pane.camera,{...area,left:rect.left+area.left,top:rect.top+area.top});
  }

  /* Wave P-4H2: pick a light / annotation gizmo (recursive raycast). */
  function pickLightOrAnnotationAt(
    clientX: number,
    clientY: number,
    preset: CameraPreset,
  ): { lightId: string | null; annotationId: string | null } {
    const none = { lightId: null, annotationId: null };
    const pane = panesRef.current.get(preset);
    if (!pane) return none;
    const ndc = ndcForClient(clientX, clientY, preset);
    if (!ndc) return none;
    pane.camera.updateMatrixWorld();
    const ray = new THREE.Raycaster();
    ray.setFromCamera(ndc, pane.camera);
    const targets: THREE.Object3D[] = [];
    if (lightsGroupRef.current) targets.push(lightsGroupRef.current);
    if (draftingLayer.group) targets.push(draftingLayer.group);
    if (targets.length === 0) return none;
    const hits = ray.intersectObjects(targets, true);
    for (const hit of hits) {
      let obj: THREE.Object3D | null = hit.object;
      while (obj) {
        const lightId = obj.userData.lightId as string | undefined;
        if (lightId) return { lightId, annotationId: null };
        const annotationId = obj.userData.annotationId as string | undefined;
        if (annotationId) return { lightId: null, annotationId };
        obj = obj.parent;
      }
    }
    return none;
  }

  /* Wave L3: raycast PointsOn grip meshes (before regular object picking). */
  function pickGripAt(clientX: number, clientY: number, preset: CameraPreset): ControlPointHandle | null {
    if (gripHandlesRef.current.length === 0) return null;
    const pane = panesRef.current.get(preset);
    if (!pane) return null;
    const ndc = ndcForClient(clientX, clientY, preset);
    if (!ndc) return null;
    const ray = new THREE.Raycaster();
    ray.setFromCamera(ndc, pane.camera);
    const hits = ray.intersectObjects(gripHandlesRef.current.map((h) => h.mesh), false);
    if (hits.length === 0) return null;
    const hitMesh = hits[0].object as THREE.Mesh;
    return gripHandlesRef.current.find((h) => h.mesh === hitMesh) ?? null;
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
    const topo = subdPickTopology(cage);
    const hitTri = hit.faceIndex;
    if (hitTri === undefined || hitTri === null || topo.triangleFaces.length !== mesh.indices.length / 3) return null;
    const face = topo.triangleFaces[hitTri];
    if (face === undefined) return null;
    const authored = cage.faces[face] ?? [];
    const {w,h} = containerSize();
    const view = paneRectForPreset(preset,w,h);
    const projected = (pt: [number, number, number]) => {
      const s = new THREE.Vector3(...pt).applyMatrix4(hit.object.matrixWorld).project(pane.camera);
      return new THREE.Vector2((s.x-ndc.x)*view.width/2, (s.y-ndc.y)*view.height/2);
    };
    const mode = nativeSubDRef.current.postSelect ?? nativeSubDRef.current.mode;
    const fallbackPoint = mesh.positions[mesh.indices[3*hitTri]!] ?? [0,0,0];
    const normal = hit.face?.normal.toArray() as [number,number,number] | undefined;
    const common = { meshId:mesh.id, area:0, normal:normal ?? [0,0,1] as [number,number,number],
      centroid:fallbackPoint, triangleIndices:[], vertexIndices:[] };
    if (mode === "auto" || mode === "vertex") {
      let index: number | undefined, dist = 9;
      for (const vi of authored) {
        const p = topo.points[vi];
        if (!p) continue;
        const d = projected(p).length();
        if (d < dist) { index=vi; dist=d; }
      }
      if (index !== undefined) {
        const p=topo.points[index]!;
        return {...common,kind:"vertex",centroid:p,controlPath:[p],controlComponent:{kind:"vertex",index}};
      }
      if (mode === "vertex") return null;
    }
    if (mode === "auto" || mode === "edge") {
      let picked: {edge:readonly[number,number];path:[number,number,number][]} | undefined;
      let dist = 8, screenT = 0;
      for (let i=0;i<authored.length;i++) {
        const a=authored[i]!, b=authored[(i+1)%authored.length]!;
        const item = subdPickEdge(topo, a, b);
        if (!item) continue;
        for (let j=1;j<item.path.length;j++) {
          const A=projected(item.path[j-1]!), B=projected(item.path[j]!);
          const ab=B.clone().sub(A);
          const divisor=ab.lengthSq();
          const t=divisor>0 ? Math.max(0,Math.min(1,-A.dot(ab)/divisor)) : 0;
          const d=A.addScaledVector(ab,t).length();
          if (d<dist) { dist=d; picked=item; screenT=t; }
        }
      }
      let controlEdgeParameter: number | undefined;
      if (picked && !cage.smooth && picked.path.length===2) {
        const clipW = (p:[number,number,number]) => new THREE.Vector4(...p,1)
          .applyMatrix4(hit.object.matrixWorld).applyMatrix4(pane.camera.matrixWorldInverse)
          .applyMatrix4(pane.camera.projectionMatrix).w;
        controlEdgeParameter = controlEdgeFraction(screenT,clipW(picked.path[0]!),clipW(picked.path[1]!));
      }
      if(picked) return {...common,kind:"edge",controlEdgeParameter,centroid:picked.path[Math.floor(picked.path.length/2)]!,controlPath:picked.path,
        controlComponent:{kind:"edge",vertices:[...picked.edge]}};
      if(mode==="edge")return null;
    }
    const tris=topo.faceTriangles[face] ?? [];
    return {...common,kind:"face",triangleIndices:tris,controlComponent:{kind:"face",index:face}};
  }
  /** Direct pilot picks never borrow geometry by mesh ID or see through a
   * locked nearer face. Clipping is a hard stop; frustum depth and equal
   * depth of distinct residents are checked before choosing a triangle. */
  function frontRectangleRegionAt(clientX:number,clientY:number) {
    if(!sketchPullRef.current?.rectangleRegion || layoutRef.current!=="single" || cameraPresetRef.current!=="perspective" ||
       paneAtClient(clientX,clientY)!=="perspective" || turntableRef.current || pencilReferenceClipped() ||
       !passesSelectionFilter("subObject",selectionFilterRef.current))return;
    const pane=panesRef.current.get("perspective"),ndc=ndcForClient(clientX,clientY,"perspective");
    if(!pane||!ndc||Math.abs(ndc.x)>1||Math.abs(ndc.y)>1)return;
    const camera=pane.camera,ray=new THREE.Raycaster(),point=new THREE.Vector3();
    camera.updateMatrixWorld(); ray.setFromCamera(ndc,camera);
    const hits=ray.intersectObjects(recordsRef.current.filter(r=>r.object.visible).map(r=>r.object),false).filter(hit=>{
      const depth=point.copy(hit.point).project(camera).z;
      return Number.isFinite(depth)&&Math.abs(depth)<=1+64*Number.EPSILON;
    });
    const hit=hits[0];
    if(!hit)return;
    const eps=Math.min(1e-3,Math.max(1e-6,Math.abs(hit.distance)*1e-8));
    if(!(hit.object instanceof THREE.Mesh)||hits.some(other=>other.object!==hit.object&&other.distance-hit.distance<=eps))
      return {kind:"denied"} as const;
    return rectangleHitReceipts.current.front([{object:hit.object,faceIndex:hit.faceIndex}],
      id=>meshesDataRef.current.get(id),id=>lockedRef.current.includes(id));
  }

  function curveCoversRectangleRim(point:Pt,camera:THREE.PerspectiveCamera,width:number,height:number) {
    if(!curveRecordsRef.current.length)return false;
    const world=new THREE.Vector3(...point),ndc=world.clone().project(camera);
    const ray=new THREE.Raycaster();ray.setFromCamera(new THREE.Vector2(ndc.x,ndc.y),camera);
    const depth=world.clone().sub(ray.ray.origin).dot(ray.ray.direction);
    const eps=Math.min(1e-3,Math.max(1e-6,Math.abs(depth)*1e-8));
    ray.far=depth+eps;
    ray.params.Line.threshold=4*depth/(camera.projectionMatrix.elements[5]!*height);
    return ray.intersectObjects(curveRecordsRef.current.map(r=>r.object).filter(o=>o.visible),false).some(hit=>{
      const p=hit.point.clone().project(camera);
      return Math.abs(p.z)<=1+64*Number.EPSILON&&Math.hypot((p.x-ndc.x)*width*.5,(p.y-ndc.y)*height*.5)<=2;
    });
  }

  /* Ctrl+Shift+Click: true SubD control identity or ordinary solid face. */
  function pickSubObjectAt(clientX: number, clientY: number, preset: CameraPreset, strict = false): SubObjectSelection | null {
    if (!nativeSubDRef.current.postSelect && !passesSelectionFilter("subObject", selectionFilterRef.current)) return null;
    const pane = panesRef.current.get(preset);
    if (!pane) return null;
    const ndc = ndcForClient(clientX, clientY, preset);
    if (!ndc) return null;
    const locked = new Set(lockedRef.current);
    const watchLockedFaces = !strict && !exactFaceContextRef.current && locked.size > 0 &&
      !nativeSubDRef.current.cages?.size && !nativeSubDRef.current.postSelect &&
      nativeSubDRef.current.mode !== "edge" && nativeSubDRef.current.mode !== "vertex";
    // Keep locked geometry in the ordinary Rhino face ray only as a possible occluder.
    const objects = recordsRef.current.filter((r) => strict ? r.object.visible :
      !locked.has(r.id) || (watchLockedFaces && r.object.visible)).map((r) => r.object);
    if (objects.length === 0) return null;
    const ray = new THREE.Raycaster();
    if (strict) pane.camera.updateMatrixWorld();
    if (watchLockedFaces) pane.camera.updateMatrixWorld();
    ray.setFromCamera(ndc, pane.camera);
    const hits = ray.intersectObjects(objects, false);
    // SketchUp P must not guess which coincident object the user meant.
    const front = strict ? sketchPullFrontHit(hits, pane.camera) : undefined;
    if (strict && !front) return null;
    let lockedFaceDistance = Infinity;
    for (const hit of front ? [front] : hits) {
      const meshId = hit.object.userData.meshId as string | undefined;
      if (!meshId) continue;
      if (locked.has(meshId)) {
        if (watchLockedFaces && hit.distance < lockedFaceDistance &&
            lockedRhinoFaceOccludes(hit, pane.camera, displayModeRef.current)) {
          lockedFaceDistance = hit.distance;
        }
        continue;
      }
      const mesh = meshesDataRef.current.get(meshId);
      if (!mesh) continue;
      const cage = nativeSubDRef.current.cages?.get(meshId);
      if (cage) return strict ? null : pickSubDControl(cage,mesh,hit,pane,ndc,preset);
      if (nativeSubDRef.current.postSelect || nativeSubDRef.current.mode === "edge" ||
          nativeSubDRef.current.mode === "vertex") return null;
      if (typeof hit.faceIndex !== "number") continue;
      const faceIndex = hit.faceIndex;
      let sub: SubObjectSelection | null = null;
      try {
        sub = extractCoplanarFaceRegion(mesh, faceIndex ?? 0);
      } catch {
        sub = null;
      }
      if (!sub && !strict) sub = extractCoplanarFaceRegionFallback(mesh, faceIndex ?? 0);
      if (sub) return lockedFaceDistance < hit.distance ? null : sub;
    }
    return null;
  }
  function pickComponentEdges(m: MarqueeState, preset: CameraPreset) {
    const picked: {physical: PhysicalEdgePick[]; subd: SubObjectSelection[]} = {physical: [], subd: []};
    const pane = panesRef.current.get(preset);
    if (!pane || pencilReferenceClipped() || !passesSelectionFilter("subObject", selectionFilterRef.current)) return picked;
    const {w, h} = containerSize();
    pane.camera.updateMatrixWorld();
    const hit = marqueeEdgeTest(m, pane.camera, paneRectForPreset(preset, w, h));
    const locked = new Set(lockedRef.current), seen = new Set<string>();
    for (const {id, object} of recordsRef.current) {
      if (seen.has(id) || !object.visible || locked.has(id)) continue;
      seen.add(id);
      const source = meshesDataRef.current.get(id);
      if (!source) continue;
      const cage = nativeSubDRef.current.cages?.get(id);
      if (cage) {
        if (!passesSelectionFilter("subd", selectionFilterRef.current)) continue;
        for (const {edge, path} of subdPickTopology(cage).edges.values()) {
          if (hit(path)) picked.subd.push({
            meshId:id, kind:"edge", area:0, normal:[0,0,1], centroid:path[Math.floor(path.length / 2)]!,
            triangleIndices:[], vertexIndices:[], controlPath:path,
            controlComponent:{kind:"edge", vertices:[...edge]},
          });
        }
      } else if (passesMeshSelectionFilter(id)) {
        for (const edge of physicalSubObjectEdges(source)) {
          if (hit([edge.a, edge.b])) picked.physical.push({source, ...edge});
        }
      }
    }
    return picked;
  }

  function singlePhysicalEdge(x: number, y: number, preset: CameraPreset, wrap: HTMLElement) {
    const pane = panesRef.current.get(preset);
    if (!pane || paneAtClient(x, y) !== preset) return;
    const bounds = wrap.getBoundingClientRect(), px = x - bounds.left, py = y - bounds.top;
    const picks = pickComponentEdges({startX:px + 5, curX:px - 5, startY:py - 5, curY:py + 5}, preset);
    if (picks.physical.length !== 1 || picks.subd.length) return;
    const candidate = picks.physical[0]!;
    // A bounded hit is read-only; never select it through a closer surface.
    const ndc = ndcForClient(x, y, preset);
    if (!ndc) return;
    const camera = pane.camera;
    const a = new THREE.Vector3(...candidate.a).project(camera);
    const b = new THREE.Vector3(...candidate.b).project(camera);
    const delta = new THREE.Vector2(b.x - a.x, b.y - a.y);
    const {w, h} = containerSize(), frame = paneRectForPreset(preset, w, h);
    const scaled = new THREE.Vector2(delta.x * frame.width, delta.y * frame.height);
    const offset = new THREE.Vector2((ndc.x - a.x) * frame.width, (ndc.y - a.y) * frame.height);
    const t = scaled.lengthSq() ? THREE.MathUtils.clamp(offset.dot(scaled) / scaled.lengthSq(), 0, 1) : 0;
    const screen = new THREE.Vector2(a.x + t * delta.x, a.y + t * delta.y);
    const world = new THREE.Vector3(screen.x, screen.y, a.z + t * (b.z - a.z)).unproject(camera);
    const ray = new THREE.Raycaster();
    ray.setFromCamera(screen,camera);
    const depth = world.sub(ray.ray.origin).dot(ray.ray.direction);
    if (!Number.isFinite(depth) || depth <= 0) return;
    ray.far = depth - Math.max(1e-5, depth * 1e-7);
    if (ray.intersectObjects(recordsRef.current.filter(r => r.object.visible).map(r => r.object),false).length) return;
    return candidate;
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
    facePoints?: SnapCandidate[], certify=false): SnapHit | null {
    const picked = sessionRef.current?.pickedPoints;
    const prevPoint =
      picked && picked.length > 0 ? picked[picked.length - 1] : null;
    return findOsnapHitCore(clientX, clientY, preset, {
      aids: aidsRef.current,
      options: optionsRef.current,
      layout: layoutRef.current,
      panes: panesRef.current,
      canvasWrapEl: canvasWrapRef.current,
      snapCandidates: facePoints ?? snapCandidatesRef.current,
      snapSegments: facePoints ? [] : snapSegmentsRef.current,
      certifyNear: certify && !facePoints
        ? (segment,point,t)=>certifyPencilEdge(segment,point,t,preset) : undefined,
      prevPoint,
    });
  }

  /* ---------------------------------------------------------------- */
  /* Q-9B: live SmartTrack points, dwell/Ctrl registration, 3D guides  */
  /* ---------------------------------------------------------------- */
  function clearSmartTrackTimer() {
    if (smartTrackTimerRef.current !== null) {
      window.clearTimeout(smartTrackTimerRef.current);
      smartTrackTimerRef.current = null;
    }
  }

  /* Esc / command end / toggle-off: drop every SmartPoint + overlay. */
  function clearSmartTrackPoints() {
    clearSmartTrackTimer();
    smartTrackDwellRef.current?.reset();
    smartPointsRef.current = [];
    smartTrackWinRef.current = null;
    const group = smartTrackGroupRef.current;
    if (group) {
      while (group.children.length > 0) {
        const child = group.children[0];
        group.remove(child);
        disposeObject(child);
      }
    }
    setSmartTrackHud(null);
  }

  function smartPointKindForSnap(kind: SnapHit["kind"]): SmartPoint["kind"] {
    switch (kind) {
      case "End":
        return "end";
      case "Mid":
        return "mid";
      case "Cen":
        return "center";
      case "Quad":
        return "quad";
      case "Near":
        return "near";
      case "Grid":
        return "grid";
      default:
        return "point";
    }
  }

  function registerSmartPointLocal(
    point: [number, number, number],
    kind?: SmartPoint["kind"],
  ): SmartPoint[] {
    smartTrackSeqRef.current += 1;
    const sp: SmartPoint = {
      id: `st-${smartPointKeyFor(point)}-${kind ?? "point"}`,
      point: [point[0], point[1], point[2]],
      kind,
    };
    smartPointsRef.current = registerSmartPoint(smartPointsRef.current, sp, MAX_SMART_POINTS);
    return smartPointsRef.current;
  }

  /* Hovered OSnap candidate: register after ~350ms of continuous dwell.
     The timer re-checks the cached hover pick so a stationary cursor
     registers even when no further pointermove events arrive. */
  function noteSmartTrackCandidate(snap: SnapHit) {
    const tracker = smartTrackDwellRef.current;
    if (!tracker) return;
    const kind = smartPointKindForSnap(snap.kind);
    const candidate: SmartPoint = {
      id: `st-${smartPointKeyFor(snap.point)}-${kind}`,
      point: [snap.point[0], snap.point[1], snap.point[2]],
      kind,
    };
    const now = performance.now();
    const registered = tracker.consider(candidate, now);
    if (registered) {
      clearSmartTrackTimer();
      registerSmartPointLocal([registered.point[0], registered.point[1], registered.point[2]], registered.kind);
      renderSmartTrackOverlay(smartTrackWinRef.current, activePaneRef.current);
      return;
    }
    clearSmartTrackTimer();
    const since = tracker.pendingSince;
    if (since === null) return;
    const delay = Math.max(0, SMART_TRACK_DWELL_MS - (now - since)) + 1;
    smartTrackTimerRef.current = window.setTimeout(() => {
      smartTrackTimerRef.current = null;
      if (!smartTrackEnabledRef.current || !sessionRef.current) return;
      const last = lastHoverPickRef.current;
      if (!last?.snap || last.aids !== aidsRef.current || last.session !== sessionRef.current) return;
      const lastKind = smartPointKindForSnap(last.snap.kind);
      const reg = tracker.consider(
        {
          id: `st-${smartPointKeyFor(last.snap.point)}-${lastKind}`,
          point: [last.snap.point[0], last.snap.point[1], last.snap.point[2]],
          kind: lastKind,
        },
        performance.now(),
      );
      if (reg) {
        registerSmartPointLocal([reg.point[0], reg.point[1], reg.point[2]], reg.kind);
        renderSmartTrackOverlay(smartTrackWinRef.current, activePaneRef.current);
      }
    }, delay);
  }

  function renderSmartTrackOverlay(win: SmartTrackSnapResult | null, preset: CameraPreset) {
    const group = smartTrackGroupRef.current;
    if (!group) return;
    while (group.children.length > 0) {
      const child = group.children[0];
      group.remove(child);
      disposeObject(child);
    }
    if (!smartTrackEnabledRef.current) return;
    const points = smartPointsRef.current;
    if (points.length === 0 && !win?.snapped) return;
    const pane = panesRef.current.get(preset);
    const camPos = pane?.camera.position ?? null;
    /* Glowing white/cyan ring markers at the active SmartPoints. */
    points.forEach((sp, idx) => {
      const center = new THREE.Vector3(sp.point[0], sp.point[1], sp.point[2]);
      const dist = camPos ? camPos.distanceTo(center) : 100;
      const radius = THREE.MathUtils.clamp(dist * 0.02, 0.15, 2.5);
      const ring = new THREE.Mesh(
        new THREE.RingGeometry(radius * 0.72, radius, 40),
        new THREE.MeshBasicMaterial({
          color: idx % 2 === 0 ? SMART_TRACK_CYAN_HEX : SMART_TRACK_WHITE_HEX,
          transparent: true,
          opacity: 0.95,
          depthTest: false,
          side: THREE.DoubleSide,
        }),
      );
      ring.name = `smarttrack_ring_${idx}`;
      ring.position.copy(center);
      if (camPos) ring.lookAt(camPos);
      ring.renderOrder = 999;
      group.add(ring);
      const dot = new THREE.Mesh(
        new THREE.SphereGeometry(radius * 0.2, 14, 10),
        new THREE.MeshBasicMaterial({ color: SMART_TRACK_WHITE_HEX, transparent: true, opacity: 0.98, depthTest: false }),
      );
      dot.name = `smarttrack_dot_${idx}`;
      dot.position.copy(center);
      dot.renderOrder = 999;
      group.add(dot);
    });
    /* Crisp dashed guide rays for the winning snap (cyan + white). */
    const guides = win?.snapped ? win.guides : [];
    guides.forEach((guide, gi) => {
      const positions = smartTrackGuideSegmentPositions([guide]);
      if (positions.length < 6) return;
      const geo = new THREE.BufferGeometry();
      geo.setAttribute("position", new THREE.BufferAttribute(new Float32Array(positions), 3));
      const sampleDist = camPos ? camPos.distanceTo(new THREE.Vector3(guide.start[0], guide.start[1], guide.start[2])) : 100;
      const dash = THREE.MathUtils.clamp(sampleDist * 0.03, 0.25, 2);
      const line = new THREE.LineSegments(
        geo,
        new THREE.LineDashedMaterial({
          color: gi === 0 ? SMART_TRACK_CYAN_HEX : SMART_TRACK_WHITE_HEX,
          dashSize: dash,
          gapSize: dash * 0.62,
          transparent: true,
          opacity: 0.95,
          depthTest: false,
        }),
      );
      line.name = `smarttrack_guide_${gi}`;
      line.renderOrder = 999;
      line.computeLineDistances();
      group.add(line);
    });
  }

  function smartTrackToleranceFor(preset: CameraPreset, point: [number, number, number]): number {
    const pane = panesRef.current.get(preset);
    if (!pane) return 1;
    const dist = pane.camera.position.distanceTo(new THREE.Vector3(point[0], point[1], point[2]));
    return THREE.MathUtils.clamp(dist * 0.012, 0.25, 2.5);
  }

  type InteractivePoint = {point:[number,number,number]; snap:SnapHit|null; pencilAxis?:WorldAxis;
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
        smartTrackDwellRef.current?.clearCandidate();
        clearSmartTrackTimer();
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
      smartTrackWinRef.current = null;
      setSmartTrackHud(null);
      smartTrackDwellRef.current?.clearCandidate();
      clearSmartTrackTimer();
      renderSmartTrackOverlay(null, preset);
      return autoAxis(null);
    }
    if (smartTrackEnabledRef.current && sessionRef.current) {
      if (core.snap) noteSmartTrackCandidate(core.snap);
      else {
        smartTrackDwellRef.current?.clearCandidate();
        clearSmartTrackTimer();
      }
      const drawingFrame = commandDrawingFrame(preset, sessionRef.current, cp);
      const n = cplaneZAxis(drawingFrame ?? cplaneRef.current);
      const resolved = resolveSmartTrackPoint({
        cursor: core.point,
        osnapPoint: core.snap?.point ?? null,
        smartPoints: smartPointsRef.current,
        enabled: true,
        language,
        snapTolerance: smartTrackToleranceFor(preset, core.point),
        planeNormal: [n[0], n[1], n[2]],
      });
      // Guides from an earlier, off-plane snap cannot drag a free point
      // back onto that guide's plane. True object snaps already win above.
      if (resolved.smartTrack && drawingFrame &&
          Math.abs(resolved.point.reduce((d, value, i) => d + n[i]! * (value - core.point[i]!), 0)) > 1e-8) {
        smartTrackWinRef.current = null;
        setSmartTrackHud(null);
        renderSmartTrackOverlay(null, preset);
        return autoAxis(core);
      }
      smartTrackWinRef.current = resolved.smartTrack;
      if (resolved.smartTrack) {
        setSmartTrackHud({ label: smartTrackHudLabel(resolved.smartTrack) });
        renderSmartTrackOverlay(resolved.smartTrack, preset);
        return { point: resolved.point, snap: core.snap };
      }
      setSmartTrackHud(null);
      renderSmartTrackOverlay(null, preset);
    } else {
      smartTrackWinRef.current = null;
      setSmartTrackHud(null);
    }
    return autoAxis(core);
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
    clearSmartTrackTimer();
    smartTrackDwellRef.current?.reset();
    if (!aids.gridSnap && smartPointsRef.current.some(point => point.kind === "grid")) {
      smartPointsRef.current = smartPointsRef.current.filter(point => point.kind !== "grid");
      smartTrackWinRef.current = null;
      setSmartTrackHud(null);
      renderSmartTrackOverlay(null, last?.pane ?? activePaneRef.current);
    }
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

  function applySubObjectPushPullPreview() {
    const pivot = pivotRef.current;
    const dragState = subObjectDragRef.current;
    const { edit, copy } = dragState;
    const sub = copy?.face ?? edit?.face;
    if (!pivot || !sub) return;
    pivot.updateMatrixWorld(true);
    const normal = new THREE.Vector3(...sub.normal);
    if (normal.lengthSq() < 1e-14) normal.set(0, 0, 1);
    normal.normalize();
    /* Extrude-dot drags report an explicit distance (the pivot stays put);
       arrow drags keep deriving it from the pivot displacement. */
    const distance = dragState.explicit
      ? dragState.distance
      : pivot.position.clone().sub(dragState.startCentroid).dot(normal);
    dragState.distance = distance;
    if (copy) {
      const zh = optionsRef.current.appearance.language === "zh-CN";
      const label = copy.lease?.isCurrent()
        ? (zh ? "复制面 · 仅距离预览" : "Copy face · distance only")
        : (zh ? "此面不能复制" : "Face copy unavailable");
      showFaceDistanceGuide(sub, distance, normal, label);
      return;
    }
    if (!edit || previewFrame.current !== null) return;
    previewFrame.current = requestAnimationFrame(() => {
      previewFrame.current = null;
      if ("release" in edit) {
        if(edit.isCurrent()) {
          edit.sample(dragState.distance);
          setPushPullUi({distance:dragState.distance,x:24,y:24,label:"ExactResize"});
        }
      } else showFaceCandidate(edit, dragState.distance, normal);
    });
  }

  function paintFaceShell(record: MeshRecord, mesh: TriMeshData, group: THREE.Group) {
    const candidate = buildPushPullPreviewGroup(mesh, parseColorSafe(optionsRef.current.appearance.subObjectColor, 0xffae00));
    group.add(candidate);
    const objects = [record.object, record.displayEdge, subObjectGroupRef.current]
      .flatMap(object => object ? [{object, visible: object.visible}] : []);
    faceMask.current = {
      hide() {
        for (const entry of objects) {
          entry.visible = entry.object.visible;
          entry.object.visible = false;
        }
      },
      restore() { for (const entry of objects) entry.object.visible = entry.visible; },
    };
    faceMask.current.hide();
    return candidate.getObjectByName("PushPullCandidate");
  }

  function showFaceCandidate(edit: PushPullEdit, distance: number, normal: THREE.Vector3) {
    clearPushPullPreview();
    const sub = edit.face;
    const group = pushPullPreviewRef.current;
    const record = recordsRef.current.find(r => r.id === sub.meshId);
    if (!group || !record || edit.source !== meshesDataRef.current.get(sub.meshId) ||
        sub !== subObjectRef.current || lockedRef.current.includes(sub.meshId)) return;
    const result = edit.preview(distance);
    if (result.kind === "shell") paintFaceShell(record, result.mesh, group);
    const zh = optionsRef.current.appearance.language === "zh-CN";
    const label = result.kind === "shell" ? "PushPull" : result.kind === "unverified"
      ? (zh ? "未验证 · 仅距离" : "Unverified · distance only")
      : (zh ? "不能推拉" : "Invalid distance");
    showFaceDistanceGuide(sub, distance, normal, label);
  }

  /** A guide can state distance without rendering unverified model geometry. */
  function showFaceDistanceGuide(sub: SubObjectSelection, distance: number, normal: THREE.Vector3, label: string) {
    const pane = panesRef.current.get(activePaneRef.current);
    const wrapEl = canvasWrapRef.current;
    if (pane && wrapEl) {
      const rect = paneRectForPreset(activePaneRef.current, wrapEl.clientWidth || 1, wrapEl.clientHeight || 1);
      const anchor = new THREE.Vector3(...sub.centroid).addScaledVector(normal, distance);
      const screen = projectToContainer(anchor, pane.camera, rect);
      if (screen) setPushPullUi({ distance, label, x: screen.x, y: screen.y });
      else setPushPullUi({ distance, label, x: 24, y: 24 });
    } else {
      setPushPullUi({ distance, label, x: 24, y: 24 });
    }
  }

  function clearPushPullPreview() {
    if (previewFrame.current !== null) cancelAnimationFrame(previewFrame.current);
    previewFrame.current = null;
    faceMask.current?.restore();
    faceMask.current = null;
    const group = pushPullPreviewRef.current;
    if (group) {
      while (group.children.length > 0) {
        const child = group.children[0];
        group.remove(child);
        disposeObject(child);
      }
    }
    setPushPullUi(null);
  }
  function pickedRegularGumball() {
    const locked = new Set(lockedRef.current);
    const selected = new Set(selectedRef.current);
    const picked = recordsRef.current.filter((r) => selected.has(r.id) && !locked.has(r.id));
    const lockedCurves = new Set(lockedCurveRef.current);
    const selectedCurves = new Set(selectedCurveRef.current);
    const pickedCurves = curveRecordsRef.current.filter(
      (r) => selectedCurves.has(r.id) && !lockedCurves.has(r.id),
    );
    return { picked, pickedCurves };
  }
  function gumballSelectionKey(
    picked: readonly { id: string }[],
    pickedCurves: readonly { id: string }[],
  ): string {
    return [
      ...picked.map((r) => `m:${r.id}`),
      ...pickedCurves.map((r) => `c:${r.id}`),
    ].join("|");
  }
  function resetCustomGumballPivot() {
    gumballCenterDragRef.current = null;
    customGumballPivotRef.current = null;
    gumballDraggingRef.current = false;
    setGumballDraggingUi(false);
    setGumballCopy(false);
    updateControlsEnabled();
    resetGumballPivot();
  }
  function applyGumballPreview() {
    if (gumballCenterDragRef.current) return; /* center: pivot only, no geometry */
    if (subObjectDragRef.current.active) {
      applySubObjectPushPullPreview();
      return;
    }
    const snap = gumballSnapshotRef.current;
    const pivot = pivotRef.current;
    if (!snap || !pivot) return;
    applyGumballDeltaToOriginals(pivot, snap);
  }
  function settleSurfaceExtrude(distance?: number) {
    const lease = surfaceExtrudeLease.current;
    surfaceExtrudeLease.current = null;
    if (!lease) return;
    if (distance !== undefined && Number.isFinite(distance) && Math.abs(distance) > 1e-4 && lease.isCurrent()) {
      lease.commit(distance);
    } else {
      lease.cancel();
    }
  }

  function latchFaceCopy() {
    const drag = subObjectDragRef.current;
    if (!drag.active || !drag.normalArrowFace) return false;
    if (drag.copy) return true;
    const face = drag.normalArrowFace;
    // Latch first, including a rejected host lease. There is no PushPull fallback.
    const copy: { face: SubObjectSelection; lease: FaceCopyGripLease | null } = { face, lease: null };
    drag.copy = copy;
    const previous = drag.edit;
    drag.edit = undefined;
    previous?.cancel();
    clearPushPullPreview();
    const mesh = meshesDataRef.current.get(face.meshId);
    copy.lease = (mesh && callbacksRef.current.onBeginFaceCopy?.(face, mesh)) ?? null;
    setGumballCopy(true);
    applySubObjectPushPullPreview();
    return true;
  }

  function startGumballDrag(handle: RhinoGumballHandleInfo, ctrlDown: boolean, altDown: boolean) {
    const pivot = pivotRef.current;
    if (!pivot || gumballSnapshotRef.current || sessionRef.current) return;
    const sub0 = subObjectRef.current;
    const isExtrude = handle.kind === "extrude";
    /* Sub-object PushPull takes precedence for translate-class handles
       (Rhino face drag = push/pull along the face normal). Rotate/scale
       handles fall through to the whole-object transform below. */
    const translateClass =
      handle.kind === "move" || handle.kind === "plane" || handle.kind === "center" || isExtrude;
    /* Center handle on a regular mesh/curve selection relocates the pivot
       only: no geometry snapshot, no Ctrl-copy. Sub-objects and
       light/annotation selections keep their existing paths below. */
    if (handle.kind === "center" && !sub0) {
      const { picked, pickedCurves } = pickedRegularGumball();
      if (picked.length > 0 || pickedCurves.length > 0) {
        gumballCenterDragRef.current = { startPos: pivot.position.clone() };
        gumballDraggingRef.current = true;
        setGumballDraggingUi(true);
        setGumballCopy(false);
        updateControlsEnabled();
        return;
      }
    }
    if (sub0 && aidsRef.current.gumball && translateClass) {
      const mesh = meshesDataRef.current.get(sub0.meshId);
      const extrude = optionsRef.current.modelingAids.pushPullMode !== "extend";
      const normalArrow = handle.kind === "move" && handle.axisIndex === 2;
      const copyFace = isFaceCopyGrip(handle.kind, handle.axisIndex, sub0.kind,
        interactionProfileRef.current === "sketchup");
      subObjectDragRef.current = {
        edit: !(copyFace && altDown) && mesh
          ? callbacksRef.current.onBeginPushPull?.(sub0, extrude, mesh, normalArrow) : undefined,
        normalArrowFace: copyFace ? sub0 : undefined,
        active: true,
        startCentroid: new THREE.Vector3(...sub0.centroid),
        distance: 0,
        explicit: isExtrude,
      };
      gumballDraggingRef.current = true;
      setGumballCopy(false);
      setGumballDraggingUi(true);
      updateControlsEnabled();
      if (!(altDown && latchFaceCopy())) applySubObjectPushPullPreview();
      return;
    }
    gumballDraggingRef.current = true;
    setGumballDraggingUi(true);
    updateControlsEnabled(); /* suppress camera orbit while dragging */
    /* Pure extrude-dot drag: no transform snapshot — live ghost preview +
       onGumballExtrude commit instead. */
    if (isExtrude) return;
    const locked = new Set(lockedRef.current);
    const selected = new Set(selectedRef.current);
    const picked = recordsRef.current.filter((r) => selected.has(r.id) && !locked.has(r.id));
    const lockedCurves = new Set(lockedCurveRef.current);
    const selectedCurves = new Set(selectedCurveRef.current);
    const pickedCurves = curveRecordsRef.current.filter(
      (r) => selectedCurves.has(r.id) && !lockedCurves.has(r.id),
    );
    if (picked.length === 0 && pickedCurves.length === 0) {
      /* Wave P-4H2: gumball drag on a selected light / annotation. */
      if (selectedLightIdRef.current) {
        auxDragRef.current = { kind: "light", id: selectedLightIdRef.current, startPos: pivot.position.clone() };
        return;
      }
      if (selectedAnnotationIdRef.current) {
        auxDragRef.current = { kind: "annotation", id: selectedAnnotationIdRef.current, startPos: pivot.position.clone() };
        return;
      }
      return;
    }
    staticOrbitKey.current = undefined;
    if(CAD_DISPLAY_PILOT&&pickedCurves.length&&rendererRef.current){
      const slot=cadPilotByRenderer?.get(rendererRef.current);
      // Preview matrices may survive the gesture; only geometry generation
      // replacement can certify these original curve records again.
      if(slot){slot.curveSource=undefined;slot.pilot?.curves.revoke();}
    }
    gumballSnapshotRef.current = buildGumballSnapshot({
      mode: gumballModeForHandleKind(handle.kind),
      pivot,
      pickedMeshes: picked,
      pickedCurves,
    });
    if (!sub0 && (picked.length || pickedCurves.length)) {
      const finish=callbacksRef.current.onBeginBlockGumball?.([...picked,...pickedCurves].map(r=>r.id));
      if(finish) blockDrags.current.set(gumballSnapshotRef.current,finish);
    }
    /* Ctrl or Alt already held on pointer-down starts this drag in Copy mode. */
    setGumballCopy(ctrlDown || altKeyHeldRef.current || ctrlKeyHeldRef.current);
  }
  function cancelHandleDrag(){
    if(cancelFaceDrag()) return true;
    const g=gumballRef.current;
    if(!gumballDraggingRef.current && !g?.dragging) return false;
    g?.cancelDrag();
    settleSurfaceExtrude();
    const snap=gumballSnapshotRef.current;
    if(snap){
      for(const {object,matrix,matrixAutoUpdate} of snap.originals){
        object.matrix.copy(matrix);
        matrix.decompose(object.position,object.quaternion,object.scale);
        object.matrixAutoUpdate=matrixAutoUpdate ?? true;
        object.matrixWorldNeedsUpdate=true;
      }
    }
    gumballSnapshotRef.current=null;
    auxDragRef.current=null;
    gumballCenterDragRef.current=null;
    gumballDraggingRef.current=false;
    clearGumballExtrudeGhost();
    setPushPullUi(null);
    setGumballDraggingUi(false);
    setGumballCopy(false);
    updateControlsEnabled();
    return true;
  }
  function cancelFaceDrag() {
    if (!subObjectDragRef.current.active) return false;
    subObjectDragRef.current.edit?.cancel();
    subObjectDragRef.current.copy?.lease?.cancel();
    gumballRef.current?.cancelDrag();
    subObjectDragRef.current.distance = 0;
    cancelGumballNumericInput();
    if (subObjectDragRef.current.active) finishGumballDrag();
    return true;
  }

  useEffect(() => {
    const { active, edit, copy } = subObjectDragRef.current;
    if (active && copy && (copy.face !== subObjectSelection || (copy.lease && !copy.lease.isCurrent()))) {
      cancelFaceDrag();
      return;
    }
    if (active && edit && (!edit.isCurrent() || edit.face !== subObjectSelection ||
        edit.source !== ("release" in edit ? standaloneScene?.find(m=>m.id===edit.source.id) :
          meshesDataRef.current.get(edit.source.id)) ||
        lockedMeshIds.includes(edit.source.id) || hiddenMeshIds.includes(edit.source.id) ||
        edit.extrude !== (resolvedOptions.modelingAids.pushPullMode !== "extend"))) cancelFaceDrag();
  }); // Check active gesture even on selection-only and document revision changes.

  useLayoutEffect(() => {
    if (!surfaceExtrudeLease.current || surfaceExtrudeLease.current.isCurrent()) return;
    if (gumballNumericRef.current?.handle.surfaceExtrude) cancelGumballNumericInput();
    else cancelHandleDrag();
  });

  function finishGumballDrag() {
    /* Sub-object PushPull commit */
    if (subObjectDragRef.current.active) {
      const sub = subObjectRef.current;
      const pivot = pivotRef.current;
      const { distance, edit, copy } = subObjectDragRef.current;
      // The last pointer sample may still be waiting for its animation frame.
      if (previewFrame.current !== null && distance !== 0 && edit && !("release" in edit)) edit.preview(distance);
      subObjectDragRef.current = { active: false, startCentroid: new THREE.Vector3(), distance: 0 };
      gumballDraggingRef.current = false;
      setGumballCopy(false);
      setGumballDraggingUi(false);
      clearPushPullPreview();
      /* Rest pivot to the (pre-drag) centroid; parent rebuild will re-seat it. */
      if (pivot && sub) {
        pivot.position.set(sub.centroid[0], sub.centroid[1], sub.centroid[2]);
        pivot.quaternion.identity();
        const nrm = new THREE.Vector3(...sub.normal);
        if (nrm.lengthSq() > 1e-14) {
          nrm.normalize();
          pivot.quaternion.setFromUnitVectors(new THREE.Vector3(0, 0, 1), nrm);
        }
        pivot.updateMatrixWorld(true);
      }
      updateControlsEnabled();
      if (copy) {
        const { lease } = copy;
        if (lease && Number.isFinite(distance) && Math.abs(distance) > 1e-4 && lease.isCurrent()) lease.commit(distance);
        else lease?.cancel();
        return;
      }
      if (edit && "release" in edit) edit.release(distance);
      else if (edit && distance !== 0) {
        const extrudeWalls = (optionsRef.current?.modelingAids.pushPullMode ?? "extrude") === "extrude";
        callbacksRef.current.onSubObjectPushPullDrag?.(edit, distance, extrudeWalls);
      }
      return;
    }
    if (auxDragRef.current) {
      const drag = auxDragRef.current;
      const pivotNow = pivotRef.current;
      const d = pivotNow ? pivotNow.position.clone().sub(drag.startPos) : null;
      auxDragRef.current = null;
      gumballDraggingRef.current = false;
      setGumballDraggingUi(false);
      setGumballCopy(false);
      updateControlsEnabled();
      if (d && d.lengthSq() > 1e-8) {
        if (drag.kind === "light") callbacksRef.current.onMoveLight?.(drag.id, [d.x, d.y, d.z]);
        else callbacksRef.current.onMoveAnnotation?.(drag.id, [d.x, d.y, d.z]);
      }
      return;
    }
    const snap = gumballSnapshotRef.current;
    const pivot = pivotRef.current;
    gumballSnapshotRef.current = null;
    gumballDraggingRef.current = false;
    setGumballDraggingUi(false);
    updateControlsEnabled();
    if (!snap || !pivot) {
      setGumballCopy(false);
      return;
    }
    applyGumballPreviewFinal(snap, pivot);
    const delta = buildGumballTransformDelta(snap, pivot, gumballCopyRef.current);
    if (!delta) {
      setGumballCopy(false);
      return;
    }
    setGumballCopy(false);
    const blockResult = blockDrags.current.get(snap)?.(delta);
    if (blockResult!==undefined) {
      if (!blockResult) {
        pivot.position.copy(snap.startPos);
        pivot.quaternion.copy(snap.startQuat);
        pivot.scale.copy(snap.startScale);
        applyGumballDeltaToOriginals(pivot,snap,true);
      }
      return;
    }
    if (snap.selectedIds.length > 0) {
      callbacksRef.current.onGumballTransform?.(snap.selectedIds, delta);
    }
    if (snap.selectedCurveIds.length > 0) {
      callbacksRef.current.onGumballTransformCurves?.(snap.selectedCurveIds, delta);
    }
    /* Preview transforms stay applied until the parent data (and therefore
       the rebuild effect) catches up with the reported delta. */
  }
  function applyGumballPreviewFinal(snap: GumballSnapshot, pivot: THREE.Object3D) {
    applyGumballDeltaToOriginals(pivot, snap, true);
  }
  /* ---------------------------------------------------------------- */
  /* Q-11B: Gumball click-to-type numeric input (pointerdown→pointerup */
  /* with <4px travel, detected in RhinoGumball; the drag-start         */
  /* snapshot taken on pointerdown is preserved here)                    */
  /* ---------------------------------------------------------------- */
  function openGumballNumericInput(
    handle: RhinoGumballHandleInfo,
    axisWorldVec: THREE.Vector3,
    clientX: number,
    clientY: number,
  ) {
    if (sessionRef.current) {
      if (handle.surfaceExtrude) settleSurfaceExtrude();
      return;
    }
    if (handle.kind === "center") {
      resetCustomGumballPivot();
      return;
    }
    if (
      handle.kind !== "move" &&
      handle.kind !== "rotate" &&
      handle.kind !== "scale" &&
      handle.kind !== "extrude"
    ) {
      return;
    }
    const subActive = subObjectDragRef.current.active;
    if (subObjectDragRef.current.copy) {
      // This first copy mode is drag-only. Do not open ordinary move/PushPull.
      cancelFaceDrag();
      return;
    }
    /* Whole-object transforms apply against the pointerdown snapshot;
       extrude-dot keeps no snapshot (distance-only commit). */
    if (handle.kind !== "extrude" && !subActive && !gumballSnapshotRef.current) return;
    /* Drop any tiny-move preview artifacts; RhinoGumball already restored
       the pivot exactly to the drag-start transform. */
    clearPushPullPreview();
    clearGumballExtrudeGhost();
    if (subActive) subObjectDragRef.current.distance = 0;
    gumballDraggingRef.current = false;
    setGumballDraggingUi(false);
    updateControlsEnabled();
    const rect = (mountRef.current ?? canvasWrapRef.current)?.getBoundingClientRect();
    const rawX = rect ? clientX - rect.left : 12;
    const rawY = rect ? clientY - rect.top : 12;
    const entry = {
      handle: { ...handle, axisLocal: handle.axisLocal.clone() },
      axisWorld: [axisWorldVec.x, axisWorldVec.y, axisWorldVec.z] as [number, number, number],
      x: rect ? Math.min(Math.max(rawX, 8), Math.max(8, rect.width - 184)) : rawX,
      y: rect ? Math.min(Math.max(rawY, 24), Math.max(24, rect.height - 24)) : rawY,
    };
    gumballNumericRef.current = entry;
    setGumballNumericText(handle.kind === "scale" ? "1" : "0");
    setGumballNumeric(entry);
  }

  function cancelGumballNumericInput() {
    if (!gumballNumericRef.current) return; /* blur after Enter-apply: no-op */
    if (gumballNumericRef.current.handle.surfaceExtrude) settleSurfaceExtrude();
    gumballNumericRef.current = null;
    const pivot = pivotRef.current;
    const snap = gumballSnapshotRef.current;
    if (pivot && snap) {
      pivot.position.copy(snap.startPos);
      pivot.quaternion.copy(snap.startQuat);
      pivot.scale.copy(snap.startScale);
    }
    if (subObjectDragRef.current.active) {
      const edit=subObjectDragRef.current.edit;
      if(edit && "release" in edit) edit.cancel();
      subObjectDragRef.current = { active: false, startCentroid: new THREE.Vector3(), distance: 0 };
    }
    gumballSnapshotRef.current = null;
    gumballDraggingRef.current = false;
    setGumballDraggingUi(false);
    setGumballCopy(false);
    clearPushPullPreview();
    clearGumballExtrudeGhost();
    setPushPullUi(null);
    setGumballNumeric(null);
    updateControlsEnabled();
  }

  function applyGumballNumericInput() {
    const entry = gumballNumericRef.current;
    if (!entry) return;
    const input = parseGumballNumericExpression(gumballNumericText);
    const value = subObjectDragRef.current.active || entry.handle.surfaceExtrude
      ? parseModelLength(input === null ? gumballNumericText : String(input), optionsRef.current.units) : input;
    if (value === null) {
      gumballNumericInputRef.current?.select();
      return;
    }
    const transform = buildGumballNumericTransform(entry.handle, value, { axisWorld: entry.axisWorld });
    if (!transform) {
      gumballNumericInputRef.current?.select();
      return;
    }
    /* Close first so the input blur that follows is a no-op. */
    gumballNumericRef.current = null;
    setGumballNumeric(null);
    const pivot = pivotRef.current;
    /* Sub-object PushPull: move arrows translate along their axis (the
       face distance is derived from the pivot displacement, exactly as
       in a drag); the extrude dot carries an explicit distance. */
    if (subObjectDragRef.current.active) {
      if (entry.handle.kind === "extrude") {
        subObjectDragRef.current.distance = transform.distance;
      } else if (pivot) {
        pivot.position
          .copy(subObjectDragRef.current.startCentroid)
          .add(new THREE.Vector3(...transform.translate));
        applySubObjectPushPullPreview();
      }
      const state = subObjectDragRef.current;
      if(state.edit && !("release" in state.edit)) state.edit.preview(state.distance);
      clearGumballExtrudeGhost();
      finishGumballDrag();
      return;
    }
    if (entry.handle.kind === "extrude") {
      gumballSnapshotRef.current = null;
      gumballDraggingRef.current = false;
      setGumballDraggingUi(false);
      setGumballCopy(false);
      clearGumballExtrudeGhost();
      setPushPullUi(null);
      updateControlsEnabled();
      if (entry.handle.surfaceExtrude) settleSurfaceExtrude(transform.distance);
      else if (Math.abs(transform.distance) > 1e-4) {
        callbacksRef.current.onGumballExtrude?.(transform.distance, entry.axisWorld);
      }
      return;
    }
    const snap = gumballSnapshotRef.current;
    if (!pivot || !snap) {
      gumballDraggingRef.current = false;
      setGumballDraggingUi(false);
      setGumballCopy(false);
      updateControlsEnabled();
      return;
    }
    /* Mutate the pivot exactly as the drag would, then reuse the normal
       preview + commit path (which pushes undo upstream). */
    if (transform.mode === "translate") {
      pivot.position.copy(snap.startPos).add(new THREE.Vector3(...transform.translate));
      pivot.quaternion.copy(snap.startQuat);
      pivot.scale.copy(snap.startScale);
    } else if (transform.mode === "rotate") {
      pivot.position.copy(snap.startPos);
      pivot.quaternion
        .setFromAxisAngle(
          new THREE.Vector3(...transform.axisWorld),
          THREE.MathUtils.degToRad(transform.angleDeg),
        )
        .multiply(snap.startQuat);
      pivot.scale.copy(snap.startScale);
    } else {
      pivot.position.copy(snap.startPos);
      pivot.quaternion.copy(snap.startQuat);
      pivot.scale.copy(snap.startScale);
      const i = entry.handle.axisIndex;
      if (i >= 0 && i <= 2) {
        pivot.scale.setComponent(i, snap.startScale.getComponent(i) * transform.value);
      }
    }
    applyGumballPreview();
    finishGumballDrag();
  }
  /* ---------------------------------------------------------------- */
  /* Rhino Gumball extrude-dot drag: live ghost + commit               */
  /* ---------------------------------------------------------------- */
  function clearGumballExtrudeGhost() {
    const group = previewGroupRef.current;
    if (!group) return;
    for (const child of [...group.children]) {
      if (child.name.startsWith("gumball_extrude")) {
        group.remove(child);
        disposeObject(child);
      }
    }
  }

  function previewGumballExtrude(distance: number, axisWorld: THREE.Vector3, active: boolean) {
    if (active && surfaceExtrudeLease.current && !surfaceExtrudeLease.current.isCurrent()) {
      cancelHandleDrag();
      return;
    }
    /* Sub-object face: reuse the validated shell and distance readout. */
    if (subObjectDragRef.current.active) {
      if (!active) return;
      subObjectDragRef.current.distance = distance;
      applySubObjectPushPullPreview();
      return;
    }
    clearGumballExtrudeGhost();
    if (!active) {
      setPushPullUi(null);
      return;
    }
    buildGumballExtrudeGhost(distance, axisWorld);
  }

  function buildGumballExtrudeGhost(distance: number, axisWorld: THREE.Vector3) {
    const group = previewGroupRef.current;
    if (!group || Math.abs(distance) <= 1e-4) return;
    const pivot = pivotRef.current;
    /* Dashed amber guide from the gumball along the extrude axis. */
    if (pivot) {
      pivot.updateMatrixWorld(true);
      const from = new THREE.Vector3().setFromMatrixPosition(pivot.matrixWorld);
      const to = from.clone().addScaledVector(axisWorld, distance);
      const dash = THREE.MathUtils.clamp(Math.abs(distance) / 12, 0.25, 2);
      const guide = new THREE.Line(
        new THREE.BufferGeometry().setFromPoints([from, to]),
        new THREE.LineDashedMaterial({
          color: 0xffd84d,
          transparent: true,
          opacity: 0.95,
          depthTest: false,
          dashSize: dash,
          gapSize: dash * 0.6,
        }),
      );
      guide.name = "gumball_extrude_guide";
      guide.renderOrder = 998;
      guide.computeLineDistances();
      group.add(guide);
    }
    // Match the curve commit: Rhino Gumball previews open sidewalls.
    const curveIds = new Set(selectedCurveRef.current);
    const curve = curveIds.size ? curvesDataRef.current.find((c, idx) => curveIds.has(c.id ?? `curve_${idx}`)) : undefined;
    if (curve && Math.abs(axisWorld.z) > 0.999 && curve.points.length > 1) {
      try {
        const cap = interactionProfileRef.current !== "rhino";
        const ghostData = extrudeCurveLocal(curve, distance, cap);
        const geo = new THREE.BufferGeometry();
        const pos = new Float32Array(ghostData.positions.length * 3);
        ghostData.positions.forEach((p, i) => {
          pos[i * 3] = p[0];
          pos[i * 3 + 1] = p[1];
          pos[i * 3 + 2] = p[2];
        });
        geo.setAttribute("position", new THREE.BufferAttribute(pos, 3));
        if (ghostData.indices && ghostData.indices.length > 0) geo.setIndex(ghostData.indices.slice());
        geo.computeVertexNormals();
        geo.computeBoundingSphere();
        const ghostMesh = new THREE.Mesh(
          geo,
          new THREE.MeshStandardMaterial({
            color: 0xffd84d,
            roughness: 0.4,
            metalness: 0.05,
            transparent: true,
            opacity: 0.24,
            depthWrite: false,
            side: THREE.DoubleSide,
          }),
        );
        ghostMesh.name = "gumball_extrude_ghost";
        ghostMesh.renderOrder = 997;
        group.add(ghostMesh);
        const edges = new THREE.LineSegments(
          new THREE.EdgesGeometry(geo, 30),
          new THREE.LineBasicMaterial({
            color: 0xffe9a1,
            transparent: true,
            opacity: 0.95,
            depthTest: false,
          }),
        );
        edges.name = "gumball_extrude_ghost_edges";
        edges.renderOrder = 998;
        group.add(edges);
      } catch {
        /* ghost extrusion unavailable — guide line + pill still show */
      }
    } else {
      /* Planar surface: shifted wireframe ghost along the extrude axis. */
      // Read the current selection on each sample. Multi-picks keep scene order.
      const ids = selectedRef.current;
      const meshes = meshesDataRef.current;
      let meshData = ids.length === 1 ? meshes.get(ids[0]) : undefined;
      if (ids.length > 1) {
        const selected = new Set(ids);
        for (const mesh of meshes.values()) {
          if (selected.has(mesh.id)) { meshData = mesh; break; }
        }
      }
      if (meshData && meshData.edges.length > 0 && meshData.edges.length <= 4000) {
        const pts: THREE.Vector3[] = [];
        for (const p of meshData.edges) {
          pts.push(new THREE.Vector3(p[0], p[1], p[2]).addScaledVector(axisWorld, distance));
        }
        const wire = new THREE.LineSegments(
          new THREE.BufferGeometry().setFromPoints(pts),
          new THREE.LineBasicMaterial({
            color: 0xffd84d,
            transparent: true,
            opacity: 0.8,
            depthTest: false,
          }),
        );
        wire.name = "gumball_extrude_wire";
        wire.renderOrder = 998;
        group.add(wire);
      }
    }
    /* Floating distance pill at the extrude tip. */
    const pane = panesRef.current.get(activePaneRef.current);
    const wrapEl = canvasWrapRef.current;
    if (pane && wrapEl && pivot) {
      pivot.updateMatrixWorld(true);
      const anchor = new THREE.Vector3()
        .setFromMatrixPosition(pivot.matrixWorld)
        .addScaledVector(axisWorld, distance);
      const rect = paneRectForPreset(activePaneRef.current, wrapEl.clientWidth || 1, wrapEl.clientHeight || 1);
      const screen = projectToContainer(anchor, pane.camera, rect);
      setPushPullUi({ distance, x: screen?.x ?? 24, y: screen?.y ?? 24, label: "Extrude" });
    }
  }

  function commitRhinoGumballDrag(result: RhinoGumballDragResult) {
    /* Center drag: store the relocated pivot for this selection only.
       No geometry/history commit and no Ctrl-copy; an unmoved center is a
       click, which resets the pivot (also routed via onClick when the
       gumball reports a click instead of a commit). */
    if (result.handle.kind === "center" && gumballCenterDragRef.current) {
      const centerDrag = gumballCenterDragRef.current;
      gumballCenterDragRef.current = null;
      gumballDraggingRef.current = false;
      setGumballDraggingUi(false);
      setGumballCopy(false);
      updateControlsEnabled();
      const pivot = pivotRef.current;
      if (pivot) {
        if (pivot.position.distanceToSquared(centerDrag.startPos) <= 1e-12) {
          resetCustomGumballPivot();
        } else {
          const { picked, pickedCurves } = pickedRegularGumball();
          const key = gumballSelectionKey(picked, pickedCurves);
          if (key) {
            customGumballPivotRef.current = { ids: key, position: pivot.position.clone() };
          }
          pivot.updateMatrixWorld(true);
        }
      }
      return;
    }
    /* Sub-object PushPull (arrow or extrude-dot drag on a face). */
    if (subObjectDragRef.current.active) {
      finishGumballDrag();
      return;
    }
    if (result.handle.kind === "extrude") {
      gumballDraggingRef.current = false;
      setGumballDraggingUi(false);
      setGumballCopy(false);
      clearGumballExtrudeGhost();
      setPushPullUi(null);
      updateControlsEnabled();
      const d = result.distance;
      if (result.handle.surfaceExtrude) settleSurfaceExtrude(d);
      else if (Math.abs(d) > 1e-4) {
        callbacksRef.current.onGumballExtrude?.(d, [
          result.axisWorld.x,
          result.axisWorld.y,
          result.axisWorld.z,
        ]);
      }
      return;
    }
    finishGumballDrag();
  }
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

    /* Gumball pivot: the Rhino Gumball manipulates this identity object. */
    const pivot = new THREE.Object3D();
    pivot.name = "RhinoGumballPivot";
    scene.add(pivot);
    pivotRef.current = pivot;

    /* --- Rhino 9 Gumball (all-in-one move/rotate/scale/planar/extrude) ---
       Constructed BEFORE the pane cameras so its pointerdown listener on
       the canvas registers ahead of OrbitControls: a grabbed handle then
       stopImmediatePropagation()'s the event so neither orbit nor object
       picking ever sees the gesture. */
    const gumball = new RhinoGumball({
      owner:pointerOwner,
      scene,
      domElement: renderer.domElement,
      pivot,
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
      onPreview: (handle) => {
        if (handle.kind === "extrude") return;
        if (handle.kind === "center" && gumballCenterDragRef.current) return;
        applyGumballPreview();
      },
      onCommit: (res) => commitRhinoGumballDrag(res),
      onCancel: cancelHandleDrag,
      onClick: (handle, axisWorld, clientX, clientY) => {
        if (handle.kind === "center") {
          if (!gumballCenterDragRef.current) {
            cancelFaceDrag();
            auxDragRef.current = null;
            resetCustomGumballPivot();
          }
          return;
        }
        openGumballNumericInput(handle, axisWorld, clientX, clientY);
      },
      onExtrudePreview: (distance, axisWorld, active) =>
        previewGumballExtrude(distance, axisWorld, active),
    });
    gumballRef.current = gumball;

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
      quadFrames.invalidate();
      const w = mount.clientWidth || 1;
      const h = mount.clientHeight || 1;
      const current=renderer.getSize(viewportSize);
      if(current.x!==w||current.y!==h) renderer.setSize(w, h);
      syncCameraSizes();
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
      if (layoutRef.current !== "4view") {
        const pane = panes.get(cameraPresetRef.current) ?? active;
        if (!pane) return;
        updateGumballForCamera(pane.camera);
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
        model.renderViews(FOUR_PRESETS, (preset) => {
          const pane = panes.get(preset);
          if (!pane) return;
          const rect = paneRectForPreset(preset, w, h);
          const yBottom = h - (rect.top + rect.height); /* WebGL origin is bottom-left */
          renderer.setViewport(rect.left, yBottom, rect.width, rect.height);
          renderer.setScissor(rect.left, yBottom, rect.width, rect.height);
          updateGumballForCamera(pane.camera);
          renderer.render(scene, pane.camera);
        }, staticKey);
        renderer.setScissorTest(false);
      }
    };
    loop();

    return () => {
      cancelAnimationFrame(raf);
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
    const model = modelRef.current;
    if (!model) return;
    const hidden = new Set(hiddenMeshIds);
    const locked = new Set(lockedMeshIds);
    const hiddenCurves = new Set(hiddenCurveIds);
    const lockedCurves = new Set(lockedCurveIds);
    const dimmed = new Set(dimmedMeshIds);

    const pilotSlot=CAD_DISPLAY_PILOT&&rendererRef.current?cadPilotByRenderer?.get(rendererRef.current):undefined;
    if(CAD_DISPLAY_PILOT&&pilotSlot){pilotSlot.curveSource=undefined;pilotSlot.pilot?.curves.replace();}
    staticOrbitKey.current = {};
    const edit=subObjectDragRef.current.edit;
    const exactDrag=edit && "release" in edit && edit.isCurrent();
    const exactPass=exactOrigins && standaloneScene && !result?.meshes.length && !result?.curves.length &&
      !extraCurves.length && !faceMask.current && (!gumballDraggingRef.current || exactDrag) && !gumballSnapshotRef.current
      ? exactMeshPass.begin(model) : undefined;
    const meshes: TriMeshData[] = [...(result?.meshes ?? []), ...extraMeshes];
    const curves: CurveData[] = [...(result?.curves ?? []), ...extraCurves];
    const visibleCurves: CurveDisplayInput[] = [];
    curves.forEach((curve, curveIndex) => {
      if (!curve.points || curve.points.length < 2) return;
      const curveId = curve.id || "curve_" + curveIndex;
      if (hiddenCurves.has(curveId)) return;
      const isLockedCurve = lockedCurves.has(curveId);
      visibleCurves.push({
        standalone: !!standaloneScene && extraCurves[curveIndex - (result?.curves.length ?? 0)] === curve,
        curve,curveIndex,isLockedCurve,
      });
    });
    const curvePlan = curveDisplay.begin(model,visibleCurves,
      !exactPass && !!standaloneScene && !meshes.length && !result?.curves.length &&
      !faceMask.current && !gumballDraggingRef.current && !gumballSnapshotRef.current);
    if (!exactPass) {
      exactMeshPass.clear();
      for (const child of model.detachRootsFrom(curvePlan.prefix)) disposeObject(child);
    }
    const records: MeshRecord[] = [];
    let idleIds: Set<string> | undefined = new Set();
    const pass = createPreviewOrbitPass();

    meshes.forEach((mesh, meshIndex) => {
      if (hidden.has(mesh.id)) return;
      records.push(
        (exactPass?.build ?? buildSceneMesh)({
          // Exact owner at this index; appended temporary meshes never qualify.
          exactOrigin: exactOrigins?.get(mesh.id),
          standalone: standaloneScene?.[meshIndex - (result?.meshes.length ?? 0)] === mesh,
          model,
          mesh,
          meshIndex,
          displayMode,
          isLocked: locked.has(mesh.id),
          isSelected: false,
          dimmed: dimmed.has(mesh.id),
          archProps: archPropsMapRef.current?.[mesh.id],
          displayOverrides: optionsRef.current?.displayOverrides,
          uvMapping: uvMappings?.[mesh.id],
          mappingWidgetVisible,
        }),
      );
      // Bind render identity at construction, even before opt-in. The front probe
      // still authorizes a click only while the feature is enabled.
      rectangleHitReceipts.current.bind(records[records.length-1].object,mesh);
      // Classify once during rebuild, never scan the model from RAF.
      if (idleIds) {
        if (!records[records.length - 1].orbitEdge || idleIds.has(mesh.id)) idleIds = undefined;
        else idleIds.add(mesh.id);
      }
      if (displayMode === "shaded" && result?.meshes[meshIndex] === mesh &&
          !locked.has(mesh.id) && !dimmed.has(mesh.id)) {
        pass.track(mesh, records[records.length - 1].object.material, archPropsMapRef.current?.[mesh.id]);
      }
    });
    exactPass?.finish();
    denseOrbit.current = createDenseOrbitPass(records);
    previewOrbit.current = pass;

    const curveRecords = curvePlan.build();
    const pickCurves = curveRecords.filter(record => !lockedCurves.has(record.id)).map(record => record.object);

    if (faceMask.current) cancelFaceDrag();
    recordsRef.current = records;
    const idleCurveIds = standaloneScene && !meshes.length && !result?.curves.length &&
      visibleCurves.length === curves.length && curveRecords.length === curves.length
      ? certifyIdleCurveIds(visibleCurves) : undefined;
    idleMeshIds.current = idleIds;
    // Only the simple static model used by the orbit-edge pass is certified:
    // no authored/exact/preview mix, extra lights, anchored or edited meshes.
    sunOrbitModel.current = !!idleIds && !exactOrigins && !result?.meshes.length &&
      !result?.curves.length && !extraCurves.length;
    curveRecordsRef.current = curveRecords;
    pickCurvesRef.current = pickCurves;
    updateMeshSelection.current = selectionUpdater(records);
    if(CAD_DISPLAY_PILOT&&pilotSlot&&pilotSlot.state!=="retired"&&idleCurveIds&&idleCurveIds.size>=512&&standaloneScene&&
        !hiddenCurves.size&&!lockedCurves.size&&!exactOrigins&&!gumballDraggingRef.current&&!gumballSnapshotRef.current){
      pilotSlot.curveSource={model,inputs:visibleCurves,records:curveRecords};
      pilotSlot.pilot?.curves.replace(pilotSlot.curveSource);
    }
    const paintCurveSelection = selectionUpdater(curveRecords);
    updateCurveSelection.current = ids => {
      paintCurveSelection(ids);
      if(CAD_DISPLAY_PILOT&&pilotSlot&&pilotSlot.state!=="retired"){
        pilotSlot.selection=ids;
        pilotSlot.pilot?.curves.applySelection(ids);
      }
      appliedIdleCurveSelection.current = idleCurveSelectionStamp(idleCurveIds, ids);
    };
    updateMeshSelection.current(selectedRef.current);
    updateCurveSelection.current(selectedCurveRef.current);
    /* Fresh materials must inherit the live section cut immediately. */
    applyClippingToModel();

    /* U1c Bug #3: no auto-zoom on draw/create — the camera stays where
       the user left it; ZE / ZS / Showcase load (fitSignal) and the
       manual Fit buttons are the only things that re-fit the panes. */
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
    const scene = sceneRef.current;
    if (!scene) return;
    if (!analysisOverlays.curvatureGraph && !analysisOverlays.dir && !analysisOverlays.nakedEdges) {
      return;
    }
    const hidden = new Set(hiddenMeshIds);
    const meshes = [...(result?.meshes ?? []), ...extraMeshes].filter((mesh) => !hidden.has(mesh.id));
    if (meshes.length === 0) return;
    const group = new THREE.Group();
    group.name = "analysisOverlays";
    if (analysisOverlays.nakedEdges) group.add(buildNakedEdgeOverlay(meshes));
    if (analysisOverlays.curvatureGraph) group.add(buildCurvatureGraphOverlay(meshes));
    if (analysisOverlays.dir) group.add(buildDirOverlay(meshes, { flip: analysisOverlays.dirFlip }));
    scene.add(group);
    analysisOverlayGroupRef.current = group;
    return () => {
      scene.remove(group);
      disposeObject(group);
      if (analysisOverlayGroupRef.current === group) analysisOverlayGroupRef.current = null;
    };
  }, [result, extraMeshes, hiddenMeshIds, analysisOverlays]);

  /* Rhino 6 scene lights: real Three.js lights + wireframe gizmos in their
     own scene group so model rebuilds never wipe them. */
  useEffect(() => {
    const scene = sceneRef.current;
    if (!scene || !sceneLights || sceneLights.length === 0) return;
    const group = buildSceneLightsGroup(sceneLights, { selectedLightId });
    lightsGroupRef.current = group;
    scene.add(group);
    return () => {
      scene.remove(group);
      disposeObject(group);
      if (lightsGroupRef.current === group) lightsGroupRef.current = null;
    };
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
    const lease=packedProofRead.current?.()??null;
    const sameLegacy=(active:PackedSnapLease)=>{
      const old=packedProofLegacy.current;
      return !!old&&old.session===active.session&&old.geometryRevision===active.geometryRevision&&
        old.visibility===active.visibility&&old.visibilityRevision===active.visibilityRevision;
    };
    const buildLegacy=()=>{
      const meshes: TriMeshData[] = [...(result?.meshes ?? []), ...extraMeshes];
      const curves: CurveData[] = [...(result?.curves ?? []), ...extraCurves];
      snapCandidatesRef.current = buildSnapCandidates(
        meshes,curves,new Set(hiddenMeshIds),new Set(hiddenCurveIds),
      );
      snapSegmentsRef.current = buildCurveSegments(curves,new Set(hiddenCurveIds));
      packedProofLegacy.current=lease&&lease.visibility===hiddenCurveIds&&lease.curves===extraCurves&&
        !result?.meshes?.length&&!result?.curves?.length&&!extraMeshes.length?lease:null;
    };
    if(!lease||!packedProofSupports||lease.visibility!==hiddenCurveIds||lease.curves!==extraCurves){
      if(packedMixedHeld.current){
        packedMixedHeld.current.cancel();packedMixedHeld.current=null;setPackedProofStatus(null);
      }
      if(packedProofHeld.current){
        // A new document drops authority immediately; an old eligible
        // document/view can retain a ready cache without being queried here.
        if(!lease){packedProofHeld.current.close();packedProofHeld.current=null;}
        else packedProofHeld.current.route({...packedProofScope.current,enabled:false});
        setPackedProofStatus(null);
      }
      buildLegacy();
      return;
    }
    const mixed=packedMixedSource.current;
    if(mixed){
      packedProofHeld.current?.close();packedProofHeld.current=null;
      const host=packedMixedHeld.current??(packedMixedHeld.current=new PackedMixedCadHost(
        ()=>packedMixedSource.current?.read()??null,sameLegacy,createPackedMixedCadBrowserTransport));
      // Keep the existing object snap semantics. Index work is independent of real
      // object snaps being off; a pointer reads the actual aid and scope.
      const scope={...packedProofScope.current,osnapEnabled:true,command:"Line" as const,gridSnap:false};
      if(!host.prepare("1",scope,mixed.receipt)){
        if(!sameLegacy(lease))buildLegacy();
        setPackedProofStatus(null);
        return;
      }
      const stop=new AbortController();
      let timer:number|undefined;
      const schedule=(drive:()=>void)=>{
        const scheduler=(window as unknown as {scheduler?:{postTask?:(task:()=>void,
          options:{priority:"background";signal:AbortSignal})=>Promise<unknown>}}).scheduler;
        if(scheduler?.postTask&&host.workStage()!=="worker"){
          void scheduler.postTask(drive,{priority:"background",signal:stop.signal}).catch(()=>{});
        }else timer=window.setTimeout(drive,host.workStage()==="worker"?8:4);
      };
      const drive=()=>{
        const live=packedProofRead.current?.();
        if(stop.signal.aborted)return;
        if(packedMixedSource.current?.receipt!==mixed.receipt||!live||
            live.session!==lease.session||live.geometryRevision!==lease.geometryRevision||
            live.visibility!==lease.visibility||live.visibilityRevision!==lease.visibilityRevision){
          setPackedProofStatus(null);return;
        }
        const route=host.route("1",scope);
        if(route.route==="packed"){setPackedProofStatus("ready");return;}
        if(host.needsExactLegacy()){
          if(!sameLegacy(lease))buildLegacy();
          setPackedProofStatus(null);return;
        }
        setPackedProofStatus(route.route==="waiting"?"preparing":null);
        host.step();
        schedule(drive);
      };
      // Do not pack in React's paint/update turn.
      setPackedProofStatus(sameLegacy(lease)?null:"preparing");
      schedule(drive);
      return ()=>{stop.abort();if(timer!==undefined)window.clearTimeout(timer);};
    }
    if(packedMixedHeld.current){packedMixedHeld.current.cancel();packedMixedHeld.current=null;}
    const owner=packedProofHeld.current??(packedProofHeld.current=new PackedCadSnapLifecycle(
      ()=>packedProofRead.current?.()??null,sameLegacy,createPackedCadBrowserTransport(),
    ));
    // Preparing a geometry index is independent of whether object snaps are temporarily off.
    // Pointer evaluation, unlike this schedule, always respects the real Osnap toggle.
    const scope={...packedProofScope.current,osnapEnabled:true};
    const stage=owner.start(scope,{lease,curves:extraCurves,hiddenIds:new Set(hiddenCurveIds),editableLinesOnly:true});
    let timer:number|undefined;
    const drive=()=>{
      const live=packedProofRead.current?.();
      const route=owner.route(scope);
      // A pending timer can run between the project mutation and React's
      // effect cleanup. Neither old geometry nor its UI may be republished.
      if(!live||live.session!==lease.session||live.geometryRevision!==lease.geometryRevision||
          live.visibility!==lease.visibility||live.visibilityRevision!==lease.visibilityRevision){
        setPackedProofStatus(null);
        return;
      }
      if(route.route==="packed"){
        setPackedProofStatus("ready");
        return;
      }
      if(route.route==="blocked"&&route.requestMatchingLegacy){
        buildLegacy();setPackedProofStatus(null);return;
      }
      if(route.route==="blocked")setPackedProofStatus("preparing");
      else setPackedProofStatus(null);
      const next=owner.step(512,2);
      if(next.stage==="legacy"&&route.route==="legacy"){setPackedProofStatus(null);return;}
      timer=window.setTimeout(drive,4);
    };
    if(stage==="legacy"||stage==="stale"){
      if(!sameLegacy(lease))buildLegacy();
      setPackedProofStatus(null);
    }else drive();
    return ()=>{if(timer!==undefined)window.clearTimeout(timer);};
  }, [result, extraMeshes, extraCurves, hiddenMeshIds, hiddenCurveIds,packedProofDocument,packedProofSupports,packedProofKinds,packedMixedReceipt]);

  /* Live ClippingPlane: push axis/position/flip onto every model material
     and show/hide the translucent cyan section gizmo (never clipped).
     Wave R8-1B: named ClippingSections get amber frames (+ live drawing
     curves when showDrawing) and also apply as material clipping planes. */
  useEffect(() => {
    const scene = sceneRef.current;
    applyClippingToModel();
    if (clipGizmoGroupRef.current) {
      if (scene) scene.remove(clipGizmoGroupRef.current);
      disposeObject(clipGizmoGroupRef.current);
      clipGizmoGroupRef.current = null;
    }
    if (clippingSectionsGroupRef.current) {
      if (scene) scene.remove(clippingSectionsGroupRef.current);
      disposeObject(clippingSectionsGroupRef.current);
      clippingSectionsGroupRef.current = null;
    }
    if (!scene) return;
    if (clippingPlane?.enabled) {
      const gizmo = buildClippingPlaneGizmo(clippingPlane, clippingExtent());
      scene.add(gizmo);
      clipGizmoGroupRef.current = gizmo;
    }
    const visibleSections = (clippingSections ?? []).filter((s) => s.visible);
    if (visibleSections.length > 0) {
      const group = new THREE.Group();
      group.name = "RhinoClippingSections";
      const extent = clippingExtent();
      for (const section of visibleSections) {
        const color = section.selected ? 0xffc400 : 0xff8c42;
        const corners = clippingSectionFrameCorners(section, extent).map(
          (p) => new THREE.Vector3(p.x, p.y, p.z),
        );
        const frame = new THREE.LineLoop(
          new THREE.BufferGeometry().setFromPoints(corners),
          new THREE.LineBasicMaterial({
            color,
            transparent: true,
            opacity: 0.95,
            depthTest: false,
            clippingPlanes: [],
          }),
        );
        frame.name = `clipping_section_frame_${section.id}`;
        frame.renderOrder = 26;
        group.add(frame);
        const origin = new THREE.Vector3(section.origin.x, section.origin.y, section.origin.z);
        const xAxis = new THREE.Vector3(section.xAxis.x, section.xAxis.y, section.xAxis.z);
        const yAxis = new THREE.Vector3(section.yAxis.x, section.yAxis.y, section.yAxis.z);
        const normal = new THREE.Vector3(section.normal.x, section.normal.y, section.normal.z);
        const basis = new THREE.Matrix4().makeBasis(xAxis, yAxis, normal);
        const fill = new THREE.Mesh(
          new THREE.PlaneGeometry(extent, extent),
          new THREE.MeshBasicMaterial({
            color,
            transparent: true,
            opacity: 0.08,
            depthWrite: false,
            side: THREE.DoubleSide,
            depthTest: false,
            clippingPlanes: [],
          }),
        );
        fill.name = `clipping_section_fill_${section.id}`;
        fill.applyMatrix4(basis);
        fill.position.copy(origin);
        fill.renderOrder = 25;
        group.add(fill);
        /* Live linked drawing curves (ClippingDrawings), never clipped. */
        if (section.showDrawing) {
          for (const curve of section.cutCurves) {
            if (!curve.points || curve.points.length < 2) continue;
            const pts = curve.points.map((p) => new THREE.Vector3(p.x, p.y, p.z));
            const geo = new THREE.BufferGeometry().setFromPoints(pts);
            const line = curve.closed
              ? new THREE.LineLoop(
                  geo,
                  new THREE.LineBasicMaterial({
                    color: 0xff5a5a,
                    transparent: true,
                    opacity: 0.95,
                    depthTest: false,
                    clippingPlanes: [],
                  }),
                )
              : new THREE.Line(
                  geo,
                  new THREE.LineBasicMaterial({
                    color: 0xff5a5a,
                    transparent: true,
                    opacity: 0.95,
                    depthTest: false,
                    clippingPlanes: [],
                  }),
                );
            line.name = `clipping_drawing_${section.id}`;
            line.renderOrder = 27;
            group.add(line);
          }
        }
      }
      scene.add(group);
      clippingSectionsGroupRef.current = group;
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [clippingPlane, clippingSections, result, extraMeshes, extraCurves]);

  /* PointsOn overlay: white-square grips (+ dashed control polygon) for the
     selected curves / SubDs, rebuilt on data or selection ticks. */
  useEffect(() => {
    const scene = sceneRef.current;
    if (pointsOnGroupRef.current) {
      if (scene) scene.remove(pointsOnGroupRef.current);
      disposeObject(pointsOnGroupRef.current);
      pointsOnGroupRef.current = null;
    }
    gripHandlesRef.current = [];
    hoverGripMeshRef.current = null;
    if (!pointsOn) {
      if (gripDragRef.current) finishGripDrag();
      activeGripRef.current = null;
      return;
    }
    if (!scene) return;
    const hidden = new Set(hiddenCurveIds);
    const curves = [...(result?.curves ?? []), ...extraCurves].filter(
      (c, idx) => !hidden.has(c.id || `curve_${idx}`),
    );
    const { group, handles } = buildControlPointOverlay(
      curves,
      new Set(selectedCurveIds),
      subdControlPoints ?? {},
      new Set(selectedMeshIds),
      activeGripRef.current,
    );
    scene.add(group);
    pointsOnGroupRef.current = group;
    gripHandlesRef.current = handles;
    refreshGripColors();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pointsOn, result, extraCurves, selectedCurveIds, selectedMeshIds, subdControlPoints, hiddenCurveIds]);

  /* Live rubber-band preview: curves / ghost meshes / guides / markers.
     The 3D pick-point marker (pick_point_*) survives preview rebuilds so
     the hovered landing point never flickers/disappears between moves. */
  useEffect(() => {
    const group = previewGroupRef.current;
    if (!group) return;
    for (const child of [...group.children]) {
      if (child.name.startsWith("pick_point_")) continue;
      group.remove(child);
      disposeObject(child);
    }
    if (!interactivePreview) return;

    (interactivePreview.curves ?? []).forEach((curve, ci) => {
      if (!curve.points || curve.points.length < 2) return;
      const pts = curve.points.map((p) => new THREE.Vector3(p.x, p.y, p.z));
      const geo = new THREE.BufferGeometry().setFromPoints(pts);
      const mat = new THREE.LineBasicMaterial({
        color: referenceCue ? PENCIL_REFERENCE_COLOR : pencilColorAxis === null ? 0x38bdf8 : PENCIL_AXIS_COLORS[pencilColorAxis],
        transparent: true,
        opacity: 0.98,
        depthTest: false,
      });
      const line =
        curve.closed && pts.length > 2 ? new THREE.LineLoop(geo, mat) : new THREE.Line(geo, mat);
      line.name = `preview_curve_${ci}`;
      line.renderOrder = 10;
      group.add(line);
    });

    (interactivePreview.meshes ?? []).forEach((mesh, mi) => {
      if (!mesh.positions || mesh.positions.length === 0) return;
      const geo = new THREE.BufferGeometry();
      const pos = new Float32Array(mesh.positions.length * 3);
      mesh.positions.forEach((p, i) => {
        pos[i * 3] = p[0];
        pos[i * 3 + 1] = p[1];
        pos[i * 3 + 2] = p[2];
      });
      geo.setAttribute("position", new THREE.BufferAttribute(pos, 3));
      if (mesh.normals && mesh.normals.length === mesh.positions.length && mesh.normals.length > 0) {
        const nor = new Float32Array(mesh.normals.length * 3);
        mesh.normals.forEach((n, i) => {
          nor[i * 3] = n[0];
          nor[i * 3 + 1] = n[1];
          nor[i * 3 + 2] = n[2];
        });
        geo.setAttribute("normal", new THREE.BufferAttribute(nor, 3));
      } else {
        geo.computeVertexNormals();
      }
      if (mesh.indices && mesh.indices.length > 0) geo.setIndex(mesh.indices.slice());
      geo.computeBoundingBox();
      geo.computeBoundingSphere();

      const mat = new THREE.MeshStandardMaterial({
        color: 0x38bdf8,
        roughness: 0.38,
        metalness: 0.06,
        transparent: true,
        opacity: 0.28,
        depthWrite: false,
        side: THREE.DoubleSide,
      });
      const previewMesh = new THREE.Mesh(geo, mat);
      previewMesh.name = `preview_mesh_${mi}`;
      previewMesh.renderOrder = 9;
      group.add(previewMesh);

      const eMat = new THREE.LineBasicMaterial({
        color: 0x7dd3fc,
        transparent: true,
        opacity: 0.95,
        depthTest: false,
      });
      let edgeGeo: THREE.BufferGeometry;
      if (mesh.edges && mesh.edges.length >= 2) {
        const ePos = new Float32Array(mesh.edges.length * 3);
        mesh.edges.forEach((p, i) => {
          ePos[i * 3] = p[0];
          ePos[i * 3 + 1] = p[1];
          ePos[i * 3 + 2] = p[2];
        });
        edgeGeo = new THREE.BufferGeometry();
        edgeGeo.setAttribute("position", new THREE.BufferAttribute(ePos, 3));
      } else {
        edgeGeo = new THREE.EdgesGeometry(geo, 30);
      }
      const edges = new THREE.LineSegments(edgeGeo, eMat);
      edges.name = `preview_mesh_${mi}__edges`;
      edges.renderOrder = 11;
      group.add(edges);
    });

    (interactivePreview.guideLines ?? []).forEach((guide, gi) => {
      const from = new THREE.Vector3(guide.from[0], guide.from[1], guide.from[2]);
      const to = new THREE.Vector3(guide.to[0], guide.to[1], guide.to[2]);
      if (from.distanceToSquared(to) < 1e-12) return;
      const geo = new THREE.BufferGeometry().setFromPoints([from, to]);
      const guideColor = referenceCue ? new THREE.Color(PENCIL_REFERENCE_COLOR)
        : pencilColorAxis === null ? new THREE.Color(guide.color ?? 0xf5b93d)
        : new THREE.Color(PENCIL_AXIS_COLORS[pencilColorAxis]);
      const isDashed = guide.dashed !== false;
      let mat: THREE.Material;
      if (isDashed) {
        const len = from.distanceTo(to);
        const dash = THREE.MathUtils.clamp(len / 14, 0.25, 1.6);
        mat = new THREE.LineDashedMaterial({
          color: guideColor,
          transparent: true,
          opacity: 0.92,
          depthTest: false,
          dashSize: dash,
          gapSize: dash * 0.62,
        });
      } else {
        mat = new THREE.LineBasicMaterial({
          color: guideColor,
          transparent: true,
          opacity: 0.92,
          depthTest: false,
        });
      }
      const line = new THREE.Line(geo, mat);
      line.name = `preview_guide_${gi}`;
      line.renderOrder = 10;
      if (isDashed) line.computeLineDistances();
      group.add(line);
    });

    const markers = interactivePreview.markers ?? [];
    if (markers.length > 0) {
      const pts = markers.map((m) => new THREE.Vector3(m[0], m[1], m[2]));
      const geo = new THREE.BufferGeometry().setFromPoints(pts);
      const mat = new THREE.PointsMaterial({
        color: 0xe0f7ff,
        size: 7,
        sizeAttenuation: false,
        transparent: true,
        opacity: 0.98,
        depthTest: false,
      });
      const points = new THREE.Points(geo, mat);
      points.name = "preview_markers";
      points.renderOrder = 12;
      group.add(points);
    }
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
    const renderer = rendererRef.current;
    const scene = sceneRef.current;
    const opts = optionsRef.current;
    const isRendered = displayMode === "rendered";
    const isArctic = displayMode === "arctic";
    const isShadowMode =
      isRendered || isArctic || displayMode === "concept" || displayMode === "shaded";
    const shadowsEnabled = shadowsEnabledOpt ?? true;
    const inSketchUp = interactionProfile === "sketchup";
    const fixedShading = inSketchUp && !shadowsEnabled && !traySunShadingOpt;
    const shadowMapSz = gfxQuality.shadowMapSize;
    if (renderer) {
      renderer.shadowMap.enabled = isShadowMode;
      renderer.shadowMap.type = THREE.PCFSoftShadowMap;
      /* Gentle highlight roll-off for Rendered and Shaded only (analysis/vertex modes keep NoToneMapping) */
      renderer.toneMapping = isRendered || displayMode === "shaded" ? THREE.ACESFilmicToneMapping : THREE.NoToneMapping;
      renderer.toneMappingExposure = finiteOr(exposureOpt, 1) > 0 ? finiteOr(exposureOpt, 1) : 1;
    }
    if (scene) {
      /* Q-10B: restrained, neutral PMREM balance so additive env + lights don't blow out */
      scene.environmentIntensity = displayMode === "rendered" ? 0.7 : displayMode === "shaded" ? 0.55 : 1;
      if (displayMode === "arctic") {
        scene.background = parseColorSafe("#e8ecf1", 0xe8ecf1);
      } else if (displayMode === "technical") {
        scene.background = parseColorSafe(techBgOpt || opts?.displayOverrides?.technicalBgColor || "#f3f5f8", 0xf3f5f8);
      } else if (displayMode === "pen") {
        scene.background = parseColorSafe(penPaperOpt || opts?.displayOverrides?.penPaperColor || "#f6f1e6", 0xf6f1e6);
      } else if (displayMode === "artistic") {
        /* Warm parchment paper */
        scene.background = parseColorSafe("#f3ead8", 0xf3ead8);
      } else if (displayMode === "monochrome") {
        /* Pure architectural crisp-white paper */
        scene.background = parseColorSafe("#f8f9fb", 0xf8f9fb);
      } else if (displayMode === "concept") {
        /* Rhino 9 Concept: crisp soft blue-gray architectural sky */
        scene.background = parseColorSafe(CONCEPT_SKY, 0xdce6f0);
      } else {
        const trayColor=sketchUpTrayBackground(opts,interactionProfile,displayMode);
        scene.background = parseColorSafe(trayColor || bgTopOpt || "#191c22", 0x191c22);
      }
    }
    const key = keyLightRef.current;
    const { cx, cy, minZ, radius } = sceneBounds;
    const half = Math.max(45, radius * 1.25);
    if (key) {
      const el = THREE.MathUtils.degToRad(fixedShading ? 50 : finiteOr(sunElevationDeg, 50));
      const az = THREE.MathUtils.degToRad(fixedShading ? -35 : finiteOr(sunAzimuthDeg, -35));
      const fit = sunFrustum(radius, minZ, sceneBounds.maxZ, el);
      const { r, targetZ } = fit;
      key.position.set(
        cx + r * Math.cos(el) * Math.cos(az),
        cy + r * Math.cos(el) * Math.sin(az),
        targetZ + r * Math.sin(el),
      );
      key.target.position.set(cx, cy, targetZ);
      key.target.updateMatrixWorld(true);
      key.castShadow = isShadowMode && shadowsEnabled && shadowMapSz > 0;
      key.shadow.camera.left = -fit.half;
      key.shadow.camera.right = fit.half;
      key.shadow.camera.top = fit.half;
      key.shadow.camera.bottom = -fit.half;
      key.shadow.camera.near = fit.near;
      key.shadow.camera.far = fit.far;
      key.shadow.bias = -0.0004;
      key.shadow.normalBias = Math.max(0.03, half * 0.0009);
      if (shadowMapSz > 0 && (key.shadow.mapSize.x !== shadowMapSz || key.shadow.mapSize.y !== shadowMapSz)) {
        key.shadow.mapSize.set(shadowMapSz, shadowMapSz);
        if (key.shadow.map) { key.shadow.map.dispose(); key.shadow.map = null; }
      }
      key.shadow.camera.updateProjectionMatrix();
      const style=(inSketchUp && trayLightOpt) || envStyleOpt;
      const envDim=style === "overcast" ? 0.55 : style === "sky" ? 1.15 : 1;
      key.intensity = isShadowMode
        ? finiteOr(sunIntensityOpt, 3) * envDim
        : isRendered ? 3.0 : 2.4;
    }
    if (ambientRef.current) {
      ambientRef.current.intensity = isShadowMode
        ? finiteOr(ambientIntensityOpt, displayMode === "rendered" ? 0.5 : 0.35)
        : 0.35;
    }
    if (hemiRef.current) {
      hemiRef.current.intensity =
        displayMode === "arctic"
          ? 1.25
          : displayMode === "concept"
            ? 1.15
            : displayMode === "monochrome"
            ? 0.8
            : displayMode === "artistic"
              ? 0.95
              : displayMode === "technical" || displayMode === "pen"
                ? 0.9
                : displayMode === "shaded"
                  ? 0.85
                  : 1.05;
    }
    if (shadowCatcherRef.current) {
      const catcher = shadowCatcherRef.current;
      catcher.position.set(cx, cy, Math.min(-0.01, minZ - 0.02));
      const catcherScale = Math.max(1, (half * 4) / 600);
      catcher.scale.set(catcherScale, catcherScale, 1);
      (catcher.material as THREE.ShadowMaterial).opacity =
        displayMode === "shaded" ? 0.16 : displayMode === "concept" ? 0.2 : 0.26;
      catcher.visible = isShadowMode && shadowsEnabled && shadowMapSz > 0 && (groundShadowOpt ?? true);
    }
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
    const group = subObjectGroupRef.current;
    if (!group) return;
    while (group.children.length > 0) {
      const child = group.children[0];
      group.remove(child);
      disposeObject(child);
    }
    const color = subObjectColorOpt || optionsRef.current?.appearance.subObjectColor || "#ffae00";
    const bySource = new Map<TriMeshData, PhysicalEdgePick[]>();
    for (const pick of physicalEdgeSelection ?? []) {
      if (meshesDataRef.current.get(pick.source.id) !== pick.source) continue;
      const previous = bySource.get(pick.source);
      if (previous) previous.push(pick);
      else bySource.set(pick.source, [pick]);
    }
    for (const picks of bySource.values()) {
      // Render-relative coordinates preserve short edges at survey-scale offsets.
      const origin = picks[0]!.a;
      const geometry = new LineSegmentsGeometry().setPositions(picks.flatMap(({a, b}) =>
        [a, b].flatMap(point => point.map((value, index) => value - origin[index]!))));
      const line = new LineSegments2(geometry, new LineMaterial({color, linewidth:3, depthTest:false, depthWrite:false}));
      line.position.set(...origin);
      line.renderOrder=35;group.add(line);
    }
    for (const sub of [subObjectSelection, ...(nativeSubDSelection ?? [])]) {
      if (!sub) continue;
      const mesh = meshesDataRef.current.get(sub.meshId);
      if (!mesh) continue;
      const drag=subObjectDragRef.current.edit;
      // Replacement triangles need not have the original indexing.
      if(drag && "release" in drag && drag.source!==mesh) continue;
      const points = sub.controlPath?.map(p => new THREE.Vector3(...p)) ?? [];
      if (sub.kind === "edge" && points.length > 1) {
        const geometry = new LineGeometry().setPositions(points.flatMap(p=>p.toArray()));
        const line = new Line2(geometry, new LineMaterial({
          color:sub.chainSeed ? "#00ffff" : color, linewidth:sub.chainSeed ? 5 : 3,
          transparent:true, depthTest:false, depthWrite:false,
        }));
        line.renderOrder=sub.chainSeed ? 36 : 35;group.add(line);
      } else if (sub.kind === "vertex" && points.length) {
        const dot=new THREE.Points(new THREE.BufferGeometry().setFromPoints(points),
          new THREE.PointsMaterial({color,size:8,sizeAttenuation:false,depthTest:false}));
        dot.renderOrder=35;group.add(dot);
      } else buildSubObjectHighlight(group,mesh,sub,color,
        exactOrigins?.get(mesh.id));
    }
  }, [subObjectSelection, nativeSubDSelection, physicalEdgeSelection, result, extraMeshes, subObjectColorOpt, exactOrigins]);

  /* ================================================================== */
  /* Gumball sync: seat pivot at selection centroid, snaps + canExtrude */
  /* ================================================================== */
  useEffect(() => {
    const g = gumballRef.current;
    const pivot = pivotRef.current;
    if (!g || !pivot) return;
    const gumballSizeOpt = finiteOr(optionsRef.current?.modelingAids.gumballSize, 0);
    g.setSize(gumballSizeOpt > 0 ? THREE.MathUtils.clamp(gumballSizeOpt, 0.4, 1.8) : 1);
    g.setTranslateSnap(aids.gridSnap && aids.gridSnapStep > 0 ? aids.gridSnapStep : null);
    const rotSnapDeg = finiteOr(optionsRef.current?.modelingAids.orthoAngleDeg, 15);
    g.setRotateSnap(aids.ortho ? THREE.MathUtils.degToRad(rotSnapDeg > 0 ? rotSnapDeg : 15) : null);

    if (interactiveSession) {
      g.setEnabled(false);
      return;
    }
    if (!aids.gumball) {
      g.setEnabled(false);
      return;
    }
    if (g.dragging || gumballDraggingRef.current) return;
    g.setCut(undefined);

    if (gumballResetVersionRef.current !== gumballSettings.resetVersion) {
      gumballResetVersionRef.current = gumballSettings.resetVersion;
      customGumballPivotRef.current = null;
    }

    /* Sub-object Gumball: seat at the face centroid, Z along the face
       normal — the extrude dot extrudes the face along that normal. */
    const sub = subObjectSelection ?? null;
    let canExtrude = false;
    let surfaceAxes: number | undefined;
    if (sub) {
      canExtrude = true;
      pivot.position.set(sub.centroid[0], sub.centroid[1], sub.centroid[2]);
      pivot.quaternion.identity();
      const nrm = new THREE.Vector3(...sub.normal);
      if (nrm.lengthSq() > 1e-14) {
        nrm.normalize();
        pivot.quaternion.setFromUnitVectors(new THREE.Vector3(0, 0, 1), nrm);
      }
      pivot.scale.set(1, 1, 1);
      pivot.updateMatrixWorld(true);
    } else {
      const selected = new Set(selectedMeshIds);
      const locked = new Set(lockedMeshIds);
      const picked = recordsRef.current.filter((r) => selected.has(r.id) && !locked.has(r.id));
      const selectedCurves = new Set(selectedCurveIds);
      const lockedCurves = new Set(lockedCurveIds);
      const pickedCurves = curveRecordsRef.current.filter(
        (r) => selectedCurves.has(r.id) && !lockedCurves.has(r.id),
      );
      if (picked.length === 0 && pickedCurves.length === 0) {
        customGumballPivotRef.current = null;
        /* Wave P-4H2: seat the gumball on a selected light or annotation. */
        const selLightId = selectedLightIdRef.current;
        const selLight = selLightId
          ? (sceneLightsRef.current ?? []).find((l) => l.id === selLightId)
          : undefined;
        if (selLight) {
          pivot.position.set(selLight.position[0], selLight.position[1], selLight.position[2]);
          pivot.quaternion.identity();
          pivot.scale.set(1, 1, 1);
          pivot.updateMatrixWorld(true);
          g.setCanExtrude(false);
          g.setEnabled(true);
          return;
        }
        const selAnnId = selectedAnnotationIdRef.current;
        const selAnn = selAnnId
          ? (annotationsRef.current ?? []).find((a) => a.id === selAnnId)
          : undefined;
        if (selAnn) {
          const p = annotationAnchorPosition(selAnn);
          pivot.position.set(p[0], p[1], p[2]);
          pivot.quaternion.identity();
          pivot.scale.set(1, 1, 1);
          pivot.updateMatrixWorld(true);
          g.setCanExtrude(false);
          g.setEnabled(true);
          return;
        }
        g.setEnabled(false);
        return;
      }
      const union = new THREE.Box3();
      let first = true;
      for (const rec of picked) {
        rec.object.updateWorldMatrix(true, false);
        const b = rec.box.clone().applyMatrix4(rec.object.matrixWorld);
        if (first) union.copy(b);
        else union.union(b);
        first = false;
      }
      for (const rec of pickedCurves) {
        rec.object.updateWorldMatrix(true, false);
        const b = rec.box.clone().applyMatrix4(rec.object.matrixWorld);
        if (first) union.copy(b);
        else union.union(b);
        first = false;
      }
      const center = union.getCenter(new THREE.Vector3());
      /* Custom center-relocated pivot lasts only for the same selection. */
      const selectionKey = gumballSelectionKey(picked, pickedCurves);
      const customPivot = customGumballPivotRef.current;
      if (customPivot && customPivot.ids === selectionKey) {
        pivot.position.copy(customPivot.position);
      } else {
        if (customPivot) customGumballPivotRef.current = null;
        pivot.position.copy(center);
      }
      pivot.scale.set(1, 1, 1);
      // Preserve the transform frame; the standalone extrusion dots follow
      // the actual arrows within that frame, not a substitute normal.
      if (gumballSettings.space === "object") {
        pivot.quaternion.identity();
        const firstRec = picked[0] ?? pickedCurves[0];
        if (blockAxisDeg !== undefined) {
          pivot.quaternion.setFromAxisAngle(new THREE.Vector3(0, 0, 1), THREE.MathUtils.degToRad(blockAxisDeg));
        } else if (firstRec) {
          firstRec.object.updateWorldMatrix(true, false);
          pivot.quaternion.copy(objectFrame(firstRec.object));
        }
      } else {
        pivot.quaternion.identity();
      }
      pivot.updateMatrixWorld(true);
      canExtrude = !!singleExtrudeProfile(selectedCurveIds, selectedMeshIds, pickedCurves);
      if (surfaceExtrude && picked.length === 1 && picked[0].id === surfaceExtrude.sourceId && !pickedCurves.length) {
        const axes: SurfaceExtrudeAxis[] = [0, 1, 2].map(i =>
          new THREE.Vector3().setComponent(i, 1).applyQuaternion(pivot.quaternion).toArray());
        surfaceAxes = surfaceExtrudeAxisMask(surfaceExtrude.normal, axes);
      }
      if (wallCut && !customGumballPivotRef.current && gumballSettings.space === "world" &&
          !picked.length && pickedCurves.length === 1 && pickedCurves[0].id === wallCut.id) g.setCut(wallCut);
    }
    if (surfaceAxes !== undefined) g.setSurfaceExtrudeAxes(surfaceAxes);
    else g.setCanExtrude(canExtrude);
    g.setEnabled(true);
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
    gumballSettings.resetVersion,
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
      clearSmartTrackTimer();
      smartTrackWinRef.current = null;
      smartTrackDwellRef.current?.clearCandidate();
      setSmartTrackHud(null);
      renderSmartTrackOverlay(null, activePaneRef.current);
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
          setSmartTrackHud(null);
          clearPickMarker();
        }
      }
    };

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
          const drawingPlane = sessionRef.current?.centerArcPlane ?? sessionRef.current?.rectanglePlane;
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
              ? {...snap,pencilEdge:undefined} : snap);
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

      if (down.ctrlShift) {
        if (down.marquee && down.edgeRecords === recordsRef.current && cb.onSelectComponentEdges &&
            !sessionRef.current && !nativeSubDRef.current.postSelect &&
            nativeSubDRef.current.mode !== "face" && nativeSubDRef.current.mode !== "vertex") {
          const rect = wrap.getBoundingClientRect();
          const hits = pickComponentEdges({
            startX:down.relX, startY:down.relY, curX:e.clientX - rect.left, curY:e.clientY - rect.top,
          }, down.pane);
          if (hits.physical.length || hits.subd.length) cb.onSelectComponentEdges(hits.physical, hits.subd);
        }
        return;
      }

      if (down.marquee && down.startedOnEmpty) {
        const rect = wrap.getBoundingClientRect();
        const ids = computeMarqueeSelection(
          {
            startX: down.relX,
            startY: down.relY,
            curX: e.clientX - rect.left,
            curY: e.clientY - rect.top,
          },
          down.pane,
        );
        const curveIds = computeMarqueeCurveSelection(
          {
            startX: down.relX,
            startY: down.relY,
            curX: e.clientX - rect.left,
            curY: e.clientY - rect.top,
          },
          down.pane,
        );
        const mode = selectionMode(selectionKeys,ids.length+curveIds.length>0,down.interactionProfile);
        if (!mode) return;
        cb.onSelectMeshes?.(ids, mode);
        cb.onSelectCurves?.(curveIds, mode);
      }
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
      setSmartTrackHud(null);
      smartTrackWinRef.current = null;
      smartTrackDwellRef.current?.clearCandidate();
      clearSmartTrackTimer();
      renderSmartTrackOverlay(null, activePaneRef.current);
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
        clearSmartTrackPoints();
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
      /* Q-9B: pressing Ctrl registers a temporary SmartPoint immediately
         (max 8, duplicates suppressed) at the current hovered pick. */
      if (smartTrackEnabledRef.current && sessionRef.current && !e.repeat) {
        const last = lastHoverPickRef.current;
        const pt = last?.aids === aidsRef.current && last.session === sessionRef.current
          ? last.snap?.point ?? last.point : undefined;
        if (pt) {
          registerSmartPointLocal(
            [pt[0], pt[1], pt[2]],
            last?.snap ? smartPointKindForSnap(last.snap.kind) : "point",
          );
          renderSmartTrackOverlay(smartTrackWinRef.current, activePaneRef.current);
        }
      }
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

  /* ================================================================== */
  /* HUD / tabs handlers                                               */
  /* ================================================================== */
  function handleTabClick(preset: CameraPreset) {
    setActivePanePreset(preset);
  }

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

  /* ================================================================== */
  /* Readout data                                                      */
  /* ================================================================== */
  const { triangleCount, vertexCount } = useMemo(() => {
    let triangleCount = 0;
    let vertexCount = 0;
    for (const m of allMeshes) {
      triangleCount += Math.floor((m.indices?.length ?? 0) / 3);
      vertexCount += m.positions?.length ?? 0;
    }
    return { triangleCount, vertexCount };
  }, [allMeshes]);
  const objectCount = allMeshes.length + allCurves.length;
  const firstSelected = useMemo(() => {
    if (!selectedMeshIds.length) return null;
    const ids = new Set(selectedMeshIds);
    return allMeshes.find((m) => ids.has(m.id)) ?? null;
  }, [allMeshes, selectedMeshIds]);
  const firstSelectedCurve = useMemo(() => {
    if (!selectedCurveIds.length) return null;
    const ids = new Set(selectedCurveIds);
    return allCurves.find((c, idx) => ids.has(c.id || "curve_" + idx)) ?? null;
  }, [allCurves, selectedCurveIds]);
  const gumballActive =
    aids.gumball &&
    !interactiveSession &&
    (selectedMeshIds.length > 0 || selectedCurveIds.length > 0 || !!subObjectSelection);
  const isLightBackdrop = LIGHT_BACKDROP_MODES.has(displayMode);
  const pushPullSubLabel = subObjectSelection
    ? `Face ${subObjectSelection.triangleIndices.length} tris · ${(subObjectSelection.area ?? 0).toFixed(2)}`
    : null;

  /* Rhino 9 `Perspective ▾` title dropdown data (bilingual when zh-CN). */
  const isZh = language === "zh-CN";
  const activeDisplayMode =
    DISPLAY_MODES.find((m) => m.id === displayMode) ?? { id: "shaded" as DisplayMode, label: "Shaded" };
  const DISPLAY_MODE_ZH: Partial<Record<DisplayMode, string>> = {
    wireframe: "线框",
    shaded: "着色",
    ghosted: "幽灵",
    xray: "X光",
    rendered: "渲染",
    arctic: "北极",
    technical: "技术",
    pen: "钢笔",
    zebra: "斑马线",
    emap: "环境贴图",
    draftangle: "拔模角",
    artistic: "艺术模式",
    monochrome: "单色模式",
    concept: "概念模式",
  };
  const VIEW_ZH: Partial<Record<CameraPreset, string>> = {
    perspective: "透视",
    top: "顶视",
    front: "前视",
    right: "右视",
    bottom: "底视",
    back: "后视",
    left: "左视",
    isometric: "等轴测",
  };
  const activeTitlePreset = viewportLayout === "4view" ? activePane : cameraPreset;
  const applyTitleMenuPreset = (preset: CameraPreset) => {
    onCameraPresetChange?.(preset);
    setActivePanePreset(preset);
    if (viewportLayout === "4view") onViewportLayoutChange?.("single");
    setTitleMenuAnchor(null);
  };
  const renderTitleMenu = () => (
    <div
      className={`vp-title-menu${titleMenuAnchor === "badge" ? " vp-title-menu--above" : ""}`}
      role="menu"
      aria-label={isZh ? "视图与显示模式" : "Viewport menu"}
    >
      <div className="vp-title-menu__heading">
        {isZh ? "显示模式 · Display Modes" : "Display Modes"}
      </div>
      {DISPLAY_MODES.map((m) => {
        const isActiveMode = displayMode === m.id;
        const zhLabel = DISPLAY_MODE_ZH[m.id];
        return (
          <button
            key={m.id}
            type="button"
            role="menuitemradio"
            aria-checked={isActiveMode}
            className={`vp-title-menu__item${isActiveMode ? " is-active" : ""}`}
            onClick={() => {
              onDisplayModeChange?.(m.id);
              setTitleMenuAnchor(null);
            }}
            title={zhLabel ? `${m.label} · ${zhLabel}` : m.label}
          >
            <span className="vp-title-menu__check">{isActiveMode ? "✓" : ""}</span>
            <span>{isZh && zhLabel ? zhLabel : m.label}</span>
            {isZh && zhLabel ? <span className="vp-title-menu__dim">{m.label}</span> : null}
          </button>
        );
      })}
      <div className="vp-title-menu__divider" role="separator" />
      <div className="vp-title-menu__heading">{isZh ? "设置视图 · Set View" : "Set View"}</div>
      {CAMERA_PRESETS.map((p) => {
        const isActiveView = activeTitlePreset === p.id;
        const zhLabel = VIEW_ZH[p.id];
        return (
          <button
            key={p.id}
            type="button"
            role="menuitemradio"
            aria-checked={isActiveView}
            className={`vp-title-menu__item${isActiveView ? " is-active" : ""}`}
            onClick={() => applyTitleMenuPreset(p.id)}
            title={zhLabel ? `${p.label} · ${zhLabel}` : p.label}
          >
            <span className="vp-title-menu__check">{isActiveView ? "✓" : ""}</span>
            <span>{isZh && zhLabel ? zhLabel : p.label}</span>
            {isZh && zhLabel ? <span className="vp-title-menu__dim">{p.label}</span> : null}
          </button>
        );
      })}
      <button
        type="button"
        role="menuitemcheckbox"
        aria-checked={viewportLayout === "4view"}
        className={`vp-title-menu__item${viewportLayout === "4view" ? " is-active" : ""}`}
        onClick={() => {
          onViewportLayoutChange?.(viewportLayout === "4view" ? "single" : "4view");
          setTitleMenuAnchor(null);
        }}
        title={isZh ? "4View 四视图布局" : "Toggle Rhino 4View layout"}
      >
        <span className="vp-title-menu__check">{viewportLayout === "4view" ? "✓" : ""}</span>
        <span>4View</span>
        {isZh ? <span className="vp-title-menu__dim">四视图</span> : null}
      </button>
      <div className="vp-title-menu__divider" role="separator" />
      <button
        type="button"
        role="menuitem"
        className="vp-title-menu__item"
        onClick={() => {
          fitAllPanes(false);
          setTitleMenuAnchor(null);
        }}
        title={isZh ? "缩放以显示全部对象 (ZE)" : "Zoom Extents (ZE) — fit all objects"}
      >
        <span className="vp-title-menu__check" />
        <span>{isZh ? "缩放至全部" : "Zoom Extents"}</span>
        <span className="vp-title-menu__shortcut">ZE</span>
      </button>
      <button
        type="button"
        role="menuitem"
        className="vp-title-menu__item"
        onClick={() => {
          fitSelectedPanes();
          setTitleMenuAnchor(null);
        }}
        title={isZh ? "缩放以显示选中对象 (ZS)" : "Zoom Selected (ZS) — fit selected objects"}
      >
        <span className="vp-title-menu__check" />
        <span>{isZh ? "缩放至选中" : "Zoom Selected"}</span>
        <span className="vp-title-menu__shortcut">ZS</span>
      </button>
    </div>
  );

  const isInteractive = interactiveSession != null;
  const navigationHint = interactionProfile === "sketchup"
    ? isInteractive
      ? (isZh ? "单击取点 · 中键拖动旋转 · Shift+中键平移 · Enter 确认 · Esc 取消"
        : "Click to pick · MMB orbit · Shift+MMB pan · Enter confirm · Esc cancel")
      : (isZh ? "中键拖动旋转 · Shift+中键平移 · 滚轮缩放 · 右键菜单 · Ctrl+Shift+单击选面"
        : "MMB orbit · Shift+MMB pan · Wheel zoom · RMB menu · Ctrl+Shift+Click face")
    : isInteractive
    ? (isZh ? "单击取点 · 右键完成或取消 · 拖动右键旋转 · 输入数值或 x,y · Esc 取消"
      : "Click viewport to pick · RMB click finish/cancel · RMB drag orbit · type value or x,y · Esc cancel")
    : (isZh ? "右键拖动旋转或平移 · Shift+右键切换平移或旋转 · Ctrl+右键或滚轮缩放 · 右键单击重复 · 中键打开菜单 · Ctrl+Shift+单击选面 · 空白处拖动框选或交叉选择 · 拖动 Gumball 时按 Ctrl 复制"
      : "RMB orbit / pan · Shift+RMB pan / orbit · Ctrl+RMB & wheel zoom · RMB click repeat · MMB popup · Ctrl+Shift+Click face: sub-object · drag empty: blue window / green crossing · Ctrl tap/hold while dragging Gumball: copy");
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
  /* Q-9B: SmartTrack snaps take the cyan (#22d3ee) HUD accent. */
  const osnapBadgeColor = smartTrackHud
    ? "#22d3ee"
    : hoverSnap?.kind === "End"
      ? "#f5b93d"
      : hoverSnap?.kind === "Mid"
        ? "#38bdf8"
        : hoverSnap?.kind === "Cen"
          ? "#34d399"
          : "#e2e8f0";
  const osnapBadgePos =
    hoverSnap?.screenX != null && hoverSnap?.screenY != null
      ? { x: hoverSnap.screenX, y: hoverSnap.screenY }
      : hoverScreen;

  /* Clipping Plane HUD: slider bounded to the live model bbox on the cut
     axis (fallback -20..80), always expanded to include the cut position. */
  const clipCfg = clippingPlane?.enabled ? clippingPlane : null;
  const clipRange = ((): { min: number; max: number } => {
    if (!clipCfg) return { min: -20, max: 80 };
    const box = computeModelBox();
    let min = -20;
    let max = 80;
    if (box) {
      const idx = clipCfg.axis === "x" ? 0 : clipCfg.axis === "y" ? 1 : 2;
      const lo = box.min.getComponent(idx);
      const hi = box.max.getComponent(idx);
      if (Number.isFinite(lo) && Number.isFinite(hi) && hi - lo > 1e-6) {
        min = lo;
        max = hi;
      }
    }
    if (Number.isFinite(clipCfg.position)) {
      min = Math.min(min, clipCfg.position);
      max = Math.max(max, clipCfg.position);
    }
    return { min, max };
  })();

  /* Q-10B: 9-format CAD drag-and-drop onto the viewport canvas container. */
  function handleCadDragEnter(event: ReactDragEvent<HTMLDivElement>) {
    if (!event.dataTransfer || !Array.from(event.dataTransfer.types).includes("Files")) return;
    event.preventDefault();
    cadDragCounterRef.current += 1;
    setCadDragOver(true);
  }
  function handleCadDragOver(event: ReactDragEvent<HTMLDivElement>) {
    if (!event.dataTransfer || !Array.from(event.dataTransfer.types).includes("Files")) return;
    event.preventDefault();
    event.dataTransfer.dropEffect = "copy";
    if (!cadDragOver) setCadDragOver(true);
  }
  function handleCadDragLeave(event: ReactDragEvent<HTMLDivElement>) {
    event.preventDefault();
    cadDragCounterRef.current = Math.max(0, cadDragCounterRef.current - 1);
    if (cadDragCounterRef.current === 0) setCadDragOver(false);
  }
  function handleCadDrop(event: ReactDragEvent<HTMLDivElement>) {
    event.preventDefault();
    cadDragCounterRef.current = 0;
    setCadDragOver(false);
    const files = Array.from(event.dataTransfer?.files ?? []).filter(file => isSupportedCadFilename(file.name) || /\.(jpe?g|png)$/i.test(file.name));
    if (files.length === 0 || !onImportDroppedFiles) return;
    const maybe = onImportDroppedFiles(files, event.dataTransfer.files.length);
    if (maybe && typeof (maybe as Promise<void>).catch === "function") {
      void (maybe as Promise<void>).catch(() => undefined);
    }
  }

  /* Q-25B: scientific heatmap legend meta from the first visible mesh that
     carries heatmap metadata; fallback for vertex-colored meshes without
     meta (title from the mesh name, 0..1 range, depthmapX palette). */
  const heatmapMeta = useMemo((): HeatmapMetadata | null => {
    const hidden = new Set(hiddenMeshIds);
    const visible = allMeshes.filter(
      (m) => m && !hidden.has(m.id),
    );
    for (const m of visible) {
      const meta = resolveHeatmapMeta(m);
      if (meta) return meta;
    }
    const colored = visible.find((m) => resolveVertexColors(m) !== null);
    if (colored) {
      return {
        title: colored.name || "Heatmap",
        unit: "",
        minValue: 0,
        maxValue: 1,
        palette: "depthmapx",
      };
    }
    return null;
  }, [allMeshes, hiddenMeshIds]);
  const heatmapGradient =
    heatmapMeta?.palette === "turbo"
      ? "linear-gradient(90deg, #30123b 0%, #28bceb 25%, #a4fc3c 50%, #fb7e21 75%, #7a0403 100%)"
      : heatmapMeta?.palette === "viridis"
        ? "linear-gradient(90deg, #440154 0%, #3b528b 25%, #21918c 50%, #5ec962 75%, #fde725 100%)"
        : "linear-gradient(90deg, #1d4ed8 0%, #06b6d4 25%, #22c55e 50%, #eab308 75%, #dc2626 100%)";
  const showHeatmapLegend =
    heatmapMeta !== null && dismissedHeatmapTitle !== heatmapMeta.title;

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

      {paintingWholeObject && <div role="status" data-whole-object-paint=""
        style={{position:"absolute",bottom:18,left:"50%",transform:"translateX(-50%)",pointerEvents:"none",
          background:"var(--bg-1)",color:"var(--text-1)",border:"1px solid var(--line)",padding:"6px 10px",borderRadius:4}}>
        {language==="zh-CN"?"点击一个可编辑对象，涂整件对象。Esc 取消。":"Click one editable object to paint the whole object. Esc cancels."}
      </div>}

      {/* Q-25B: scientific heatmap legend (bottom-right, dismissible) */}
      {showHeatmapLegend && heatmapMeta && (
        <div
          data-testid="viewport-heatmap-legend"
          style={{
            position: "absolute",
            right: 12,
            bottom: 12,
            zIndex: 36,
            width: 220,
            padding: "8px 10px 9px",
            borderRadius: 10,
            background: "rgba(8, 15, 26, 0.78)",
            border: "1px solid rgba(148, 163, 184, 0.35)",
            color: "#e2e8f0",
            pointerEvents: "auto",
            backdropFilter: "blur(6px)",
            WebkitBackdropFilter: "blur(6px)",
            boxShadow: "0 2px 12px rgba(0, 0, 0, 0.35)",
            fontSize: 11,
          }}
        >
          <div style={{ display: "flex", alignItems: "center", gap: 6, marginBottom: 6 }}>
            <span style={{ flex: 1, fontWeight: 600, whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" }}>
              {heatmapMeta.title}
            </span>
            {heatmapMeta.unit && (
              <span
                style={{
                  padding: "0 6px",
                  borderRadius: 999,
                  background: "rgba(148, 163, 184, 0.18)",
                  border: "1px solid rgba(148, 163, 184, 0.5)",
                  fontSize: 10,
                  lineHeight: "16px",
                }}
              >
                {heatmapMeta.unit}
              </span>
            )}
            <button
              type="button"
              aria-label="Dismiss heatmap legend"
              onClick={() => setDismissedHeatmapTitle(heatmapMeta.title)}
              style={{
                border: "none",
                background: "transparent",
                color: "#94a3b8",
                fontSize: 13,
                lineHeight: 1,
                padding: "1px 3px",
                cursor: "pointer",
              }}
            >
              ×
            </button>
          </div>
          <div
            style={{
              height: 10,
              borderRadius: 5,
              background: heatmapGradient,
              border: "1px solid rgba(255, 255, 255, 0.25)",
            }}
          />
          <div
            style={{
              display: "flex",
              justifyContent: "space-between",
              marginTop: 4,
              color: "#cbd5e1",
              fontVariantNumeric: "tabular-nums",
            }}
          >
            <span>{heatmapMeta.minValue.toFixed(2)}</span>
            <span>{((heatmapMeta.minValue + heatmapMeta.maxValue) / 2).toFixed(2)}</span>
            <span>{heatmapMeta.maxValue.toFixed(2)}</span>
          </div>
        </div>
      )}

      {/* Q-22B: group/block edit-mode pill */}
      {editingGroupLabel && (
        <div
          style={{
            position: "absolute",
            top: 10,
            left: "50%",
            transform: "translateX(-50%)",
            zIndex: 35,
            display: "flex",
            alignItems: "center",
            gap: 8,
            padding: "4px 6px 4px 12px",
            borderRadius: 999,
            background: "rgba(8, 15, 26, 0.78)",
            color: "#e2e8f0",
            fontSize: 12,
            whiteSpace: "nowrap",
            backdropFilter: "blur(6px)",
            WebkitBackdropFilter: "blur(6px)",
            boxShadow: "0 2px 12px rgba(0, 0, 0, 0.35)",
          }}
        >
          <span>
            Editing {editingGroupLabel} — Double-click empty space or press Esc to exit
          </span>
          <button
            type="button"
            onClick={() => {
              if (onExitGroupEdit) onExitGroupEdit();
              else onDoubleClickMesh?.(null);
            }}
            style={{
              border: "1px solid rgba(148, 163, 184, 0.5)",
              borderRadius: 999,
              background: "rgba(148, 163, 184, 0.18)",
              color: "#e2e8f0",
              fontSize: 11,
              padding: "2px 9px",
              cursor: "pointer",
            }}
          >
            Exit
          </button>
        </div>
      )}

      {/* Q-10B: frosted drop-zone overlay while a CAD file hovers the viewport */}
      {cadDragOver && (
        <div
          aria-hidden="true"
          style={{
            position: "absolute",
            inset: 12,
            zIndex: 40,
            pointerEvents: "none",
            display: "grid",
            placeItems: "center",
            borderRadius: 16,
            border: "2px dashed rgba(125, 211, 252, 0.92)",
            background: "rgba(8, 15, 26, 0.38)",
            backdropFilter: "blur(6px) saturate(140%)",
            WebkitBackdropFilter: "blur(6px) saturate(140%)",
            boxShadow: "inset 0 0 0 1px rgba(255, 255, 255, 0.14), 0 18px 50px rgba(0, 0, 0, 0.35)",
          }}
        >
          <div
            style={{
              display: "flex",
              flexDirection: "column",
              alignItems: "center",
              gap: 8,
              color: "#e0f2fe",
              textAlign: "center",
              padding: 16,
            }}
          >
            <FileUp size={34} strokeWidth={1.75} />
            <div style={{ fontSize: 16, fontWeight: 700 }}>
              {isZh ? "拖放模型文件或图片底图" : "Drop models or reference images"}
            </div>
            <div style={{ fontSize: 12, opacity: 0.85 }}>
              OBJ · STL · PLY · DXF · glTF / GLB · 3DM · SVG · OFF · JPG · PNG
            </div>
          </div>
        </div>
      )}

      {/* 4View viewport title tabs */}
      {viewportLayout === "4view" &&
        FOUR_PRESETS.map((preset) => {
          const pos = FOUR_POS[preset];
          const isActive = activePane === preset;
          return (
            <div
              key={preset}
              role="tab"
              aria-selected={isActive}
              title={`${PRESET_LABEL[preset]} view — double-click to maximize`}
              onClick={() => handleTabClick(preset)}
              onDoubleClick={() => handleTabDoubleClick(preset)}
              onPointerEnter={() => {
                if (!downInfoRef.current) setActivePanePreset(preset);
              }}
              style={{
                position: "absolute",
                left: pos.col === 0 ? 0 : "50%",
                top: pos.row === 0 ? 0 : "50%",
                zIndex: 6,
                padding: "4px 12px 5px",
                background: isActive ? "rgba(47, 111, 179, 0.95)" : "rgba(13, 17, 23, 0.85)",
                color: "#fff",
                border: "1px solid rgba(255, 255, 255, 0.22)",
                borderTop: pos.row === 0 ? "none" : undefined,
                borderLeft: pos.col === 0 ? "none" : undefined,
                borderRadius:
                  pos.col === 0 && pos.row === 0
                    ? "0 0 8px 0"
                    : pos.col === 1 && pos.row === 0
                      ? "0 0 0 8px"
                      : pos.col === 0
                        ? "0 8px 0 0"
                        : "8px 0 0 0",
                fontSize: 11,
                fontWeight: 700,
                letterSpacing: 0.2,
                cursor: "pointer",
                userSelect: "none",
                pointerEvents: "auto",
                boxShadow: isActive ? "0 2px 10px rgba(47, 111, 179, 0.55)" : undefined,
              }}
            >
              {PRESET_LABEL[preset]} ▾
            </div>
          );
        })}

      {/* Rhino window / crossing selection marquee */}
      <div style={{ position: "absolute", inset: 0, overflow: "hidden", pointerEvents: "none", zIndex: 7 }}>
        <div ref={marqueeOverlayRef} hidden aria-hidden="true" data-testid="viewport-marquee"
          style={{ position: "absolute", boxSizing: "border-box" }} />
      </div>

      {/* Interactive crosshair pick indicator */}
      {isInteractive && hoverScreen && (
        <div
          aria-hidden
          style={{
            position: "absolute",
            left: hoverScreen.x,
            top: hoverScreen.y,
            width: 18,
            height: 18,
            transform: "translate(-50%, -50%)",
            pointerEvents: "none",
            zIndex: 8,
          }}
        >
          <div
            style={{
              position: "absolute",
              left: 0,
              right: 0,
              top: "50%",
              height: 1,
              marginTop: -0.5,
              background: "rgba(255,255,255,0.75)",
            }}
          />
          <div
            style={{
              position: "absolute",
              top: 0,
              bottom: 0,
              left: "50%",
              width: 1,
              marginLeft: -0.5,
              background: "rgba(255,255,255,0.75)",
            }}
          />
          <div
            style={{
              position: "absolute",
              left: "50%",
              top: "50%",
              width: 3,
              height: 3,
              transform: "translate(-50%, -50%)",
              borderRadius: "50%",
              background: "#fff",
            }}
          />
        </div>
      )}

      {packedProofStatus && packedProofSupports && aids.osnap && (
        <div className="vp-chip" role="status" data-packed-dxf-snap={packedProofStatus}
          style={{position:"absolute",left:12,top:58,zIndex:9,pointerEvents:"none"}}>
          {packedProofStatus==="preparing" ? (language==="zh-CN"?PREPARING_PACKED_CAD_SNAP.zh:PREPARING_PACKED_CAD_SNAP.en)
            : (language==="zh-CN"?"对象捕捉已就绪":"Object snaps ready")}
        </div>
      )}

      {/* Osnap marker: crisp hollow square + End/Mid/Cen/Grid tag.
          Q-9B: a winning SmartTrack snap reuses this badge with the cyan
          accent and its SmartTrack Ortho/Polar/Ext/Int label. */}
      {isInteractive && osnapBadgePos && (hoverSnap || smartTrackHud) && (
        <div
          aria-hidden
          style={{
            position: "absolute",
            left: osnapBadgePos.x,
            top: osnapBadgePos.y,
            transform: "translate(-50%, -50%)",
            zIndex: 9,
            pointerEvents: "none",
          }}
        >
          <div
            style={{
              width: 10,
              height: 10,
              boxSizing: "border-box",
              border: `2px solid ${osnapBadgeColor}`,
              background: "rgba(0,0,0,0.25)",
            }}
          />
          <span
            style={{
              position: "absolute",
              left: 14,
              top: -7,
              color: osnapBadgeColor,
              border: `1px solid ${osnapBadgeColor}`,
              background: "rgba(10,14,20,0.88)",
              padding: "1px 5px",
              borderRadius: 4,
              fontSize: 10,
              fontFamily: "ui-monospace, SFMono-Regular, Menlo, monospace",
              fontWeight: 700,
              lineHeight: "14px",
              whiteSpace: "nowrap",
            }}
          >
            {smartTrackHud?.label ?? hoverSnap?.kind}
          </span>
        </div>
      )}

      {/* Floating dimension readout pill */}
      {isInteractive && interactivePreview?.dimensionLabel && dimensionScreen && (
        <div
          aria-hidden
          style={{
            position: "absolute",
            left: dimensionScreen.x,
            top: dimensionScreen.y,
            transform: "translate(14px, 14px)",
            zIndex: 9,
            pointerEvents: "none",
            background: "rgba(10, 14, 20, 0.85)",
            border: "1px solid rgba(94, 234, 212, 0.45)",
            color: "#e6fff8",
            padding: "4px 9px",
            borderRadius: 999,
            fontSize: 11,
            fontFamily: "ui-monospace, SFMono-Regular, Menlo, monospace",
            fontVariantNumeric: "tabular-nums",
            whiteSpace: "nowrap",
            boxShadow: "0 4px 14px rgba(0,0,0,0.35)",
          }}
        >
          {interactivePreview.dimensionLabel}
        </div>
      )}

      {sketchHint && <div role="status" data-sketch-pull=""
        style={{ position:"absolute", zIndex:20, top:42, left:"50%", transform:"translateX(-50%)",
          background:"var(--surface, #fff)", color:"var(--text, #172030)", border:"1px solid #8896a4",
          borderRadius:6, padding:"6px 12px", fontSize:12, width:"max-content", maxWidth:"90%", pointerEvents:"none" }}>
        {sketchHint}
      </div>}

      {/* Floating PushPull distance pill while dragging the sub-object Gumball */}
      {pushPullUi && (
        <div
          aria-hidden
          style={{
            position: "absolute",
            left: pushPullUi.x,
            top: pushPullUi.y,
            transform: "translate(14px, -28px)",
            zIndex: 10,
            pointerEvents: "none",
            background: "rgba(43, 30, 4, 0.88)",
            border: "1px solid rgba(255, 174, 0, 0.65)",
            color: "#ffe1a1",
            padding: "4px 10px",
            borderRadius: 999,
            fontSize: 11,
            fontFamily: "ui-monospace, SFMono-Regular, Menlo, monospace",
            fontVariantNumeric: "tabular-nums",
            fontWeight: 700,
            whiteSpace: "nowrap",
            boxShadow: "0 4px 14px rgba(0,0,0,0.35)",
          }}
        >
          {pushPullUi.label ?? "PushPull"} {pushPullUi.distance >= 0 ? "+" : ""}
          {formatMeasurement(Number(pushPullUi.distance.toPrecision(6)), 1, optionsRef.current.units)}
        </div>
      )}

      {/* Q-11B: Rhino 9 Gumball click-to-type numeric input (Enter applies
          the exact transform + undo, Escape/blur closes cleanly) */}
      {gumballNumeric && (
        <div
          role="group"
          aria-label="Gumball numeric input"
          onPointerDown={(e) => e.stopPropagation()}
          style={{
            position: "absolute",
            left: gumballNumeric.x,
            top: gumballNumeric.y,
            transform: "translate(12px, -50%)",
            zIndex: 30,
            display: "flex",
            alignItems: "center",
            gap: 5,
            background: "rgba(10, 14, 20, 0.92)",
            border: "1px solid rgba(94, 234, 212, 0.55)",
            borderRadius: 6,
            padding: "3px 7px",
            color: "#e6fff8",
            boxShadow: "0 4px 14px rgba(0,0,0,0.35)",
          }}
        >
          <span
            style={{
              fontSize: 10,
              fontWeight: 700,
              letterSpacing: 0.2,
              color: "#5eead4",
              fontFamily: "ui-monospace, SFMono-Regular, Menlo, monospace",
              whiteSpace: "nowrap",
            }}
          >
            {gumballNumeric.handle.kind === "rotate"
              ? "Rotate"
              : gumballNumeric.handle.kind === "scale"
                ? "Scale"
                : gumballNumeric.handle.kind === "extrude"
                  ? "Extrude"
                  : "Move"}
            {gumballNumeric.handle.axisIndex >= 0
              ? ` ${["X", "Y", "Z"][gumballNumeric.handle.axisIndex] ?? ""}`
              : ""}
          </span>
          <input
            ref={gumballNumericInputRef}
            value={gumballNumericText}
            aria-label="Gumball numeric value"
            autoComplete="off"
            onChange={(e) => setGumballNumericText(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                applyGumballNumericInput();
              } else if (e.key === "Escape") {
                e.preventDefault();
                e.stopPropagation();
                cancelGumballNumericInput();
              }
            }}
            onBlur={() => cancelGumballNumericInput()}
            style={{
              width: 72,
              background: "transparent",
              border: "none",
              outline: "none",
              color: "#e6fff8",
              fontSize: 12,
              fontFamily: "ui-monospace, SFMono-Regular, Menlo, monospace",
              fontVariantNumeric: "tabular-nums",
            }}
          />
          <span style={{ fontSize: 10, color: "#5eead4" }}>
            {gumballNumeric.handle.kind === "rotate" ? "°" : gumballNumeric.handle.kind === "scale" ? "×" : ""}
          </span>
        </div>
      )}

      {/* Floating Clipping Plane section-cut pill (Rhino 9 dark HUD) */}
      {clipCfg && (
        <div
          role="group"
          aria-label={isZh ? "剖切平面控制" : "Clipping Plane controls"}
          onPointerDown={(e) => e.stopPropagation()}
          style={{
            position: "absolute",
            right: 12,
            bottom: 64,
            zIndex: 15,
            display: "flex",
            alignItems: "center",
            flexWrap: "nowrap",
            whiteSpace: "nowrap",
            width: "auto",
            gap: 6,
            background: "rgba(10, 14, 20, 0.88)",
            border: "1px solid rgba(34, 211, 238, 0.55)",
            borderRadius: 999,
            padding: "4px 8px",
            color: "#cffafe",
            fontSize: 11,
            fontWeight: 600,
            boxShadow: "0 4px 16px rgba(0,0,0,0.45)",
          }}
        >
          <span style={{ whiteSpace: "nowrap", letterSpacing: 0.2 }}>
            {isZh ? "剖切平面" : "Clipping Plane"}
          </span>
          {(["z", "x", "y"] as const).map((axis) => {
            const isActive = clipCfg.axis === axis;
            return (
              <button
                key={axis}
                type="button"
                aria-pressed={isActive}
                title={`${isZh ? "剖切轴" : "Cut axis"} ${axis.toUpperCase()}`}
                onClick={() => onChangeClippingPlane?.({ ...clipCfg, axis })}
                style={{
                  padding: "2px 8px",
                  borderRadius: 999,
                  border: `1px solid ${isActive ? "rgba(34,211,238,0.9)" : "rgba(255,255,255,0.22)"}`,
                  background: isActive ? "rgba(34,211,238,0.28)" : "rgba(255,255,255,0.06)",
                  color: isActive ? "#a5f3fc" : "#e2e8f0",
                  fontSize: 11,
                  fontWeight: 700,
                  cursor: "pointer",
                }}
              >
                {axis.toUpperCase()}
              </button>
            );
          })}
          <input
            type="range"
            aria-label={isZh ? "剖切位置" : "Clipping plane position"}
            title={`${clipCfg.axis.toUpperCase()} = ${Number.isFinite(clipCfg.position) ? clipCfg.position.toFixed(2) : "0.00"}`}
            min={clipRange.min}
            max={clipRange.max}
            step={(clipRange.max - clipRange.min) / 200 || 0.1}
            value={Number.isFinite(clipCfg.position) ? clipCfg.position : clipRange.min}
            onChange={(e) =>
              onChangeClippingPlane?.({ ...clipCfg, position: Number(e.target.value) })
            }
            style={{ width: 88, accentColor: "#22d3ee", cursor: "pointer" }}
          />
          <span
            style={{
              fontVariantNumeric: "tabular-nums",
              color: "#a5f3fc",
              minWidth: 42,
              textAlign: "right",
            }}
          >
            {Number.isFinite(clipCfg.position) ? clipCfg.position.toFixed(2) : "0.00"}
          </span>
          <button
            type="button"
            aria-pressed={!!clipCfg.flip}
            title={isZh ? "翻转剖切方向" : "Flip cut direction"}
            onClick={() => onChangeClippingPlane?.({ ...clipCfg, flip: !clipCfg.flip })}
            style={{
              padding: "2px 9px",
              borderRadius: 999,
              border: `1px solid ${clipCfg.flip ? "rgba(34,211,238,0.9)" : "rgba(255,255,255,0.22)"}`,
              background: clipCfg.flip ? "rgba(34,211,238,0.28)" : "rgba(255,255,255,0.06)",
              color: clipCfg.flip ? "#a5f3fc" : "#e2e8f0",
              fontSize: 11,
              fontWeight: 700,
              cursor: "pointer",
            }}
          >
            Flip
          </button>
          <button
            type="button"
            aria-label={isZh ? "关闭剖切平面" : "Close Clipping Plane"}
            title={isZh ? "关闭剖切平面" : "Close Clipping Plane"}
            onClick={() => onChangeClippingPlane?.({ ...clipCfg, enabled: false })}
            style={{
              width: 22,
              height: 22,
              padding: 0,
              borderRadius: 999,
              border: "1px solid rgba(255,255,255,0.22)",
              background: "rgba(255,255,255,0.06)",
              color: "#e2e8f0",
              fontSize: 12,
              lineHeight: "20px",
              fontWeight: 700,
              cursor: "pointer",
            }}
          >
            ×
          </button>
        </div>
      )}

      {!!cadLineReferences?.length && <div role="status" className="vp-chip"
        style={{position:"absolute",bottom:36,left:12,zIndex:7,pointerEvents:"none"}}>
        {cadClipped ? (isZh ? "剖切时隐藏只读 CAD 参照" : "Read-only CAD reference hidden while clipping")
          : cadRenderState === "failed" ? (isZh ? "CAD 参照显示失败，数据仍保留" : "CAD reference could not be displayed; data retained")
          : cadRenderState === "context-lost" ? (isZh ? "图形上下文已丢失，CAD 参照仍保留" : "Graphics context lost; CAD reference data retained")
          : cadRenderState === "ready" ? (isZh ? "只读 CAD 参照" : "Read-only CAD reference")
          : (isZh ? "正在准备只读 CAD 参照…" : "Preparing read-only CAD reference…")}
      </div>}

      {wallCut && (cutHover || cutStatus) && <div className="vp-chip" style={{position:"absolute",top:56,left:12,zIndex:7,pointerEvents:"none"}}>
        {(() => {
          const format = (m: number) => m < .01 ? `${+(m * 1000).toPrecision(3)} mm` : `${+m.toPrecision(4)} m`;
          const target = format(wallCut.thickness);
          if (!cutStatus) return isZh ? `切割 · 向墙内拖过 ${target}` : `Cut · drag inward through ${target}`;
          const inward = wallCut.inwardDistance(cutStatus.distance);
          if (cutStatus.ready) return isZh ? "已拖穿 · 松开预览" : "Through wall · release to review";
          if (inward < 0) return isZh ? "正在向外拖 · 请反向" : "Dragging outward · reverse direction";
          if (inward >= wallCut.thickness || !Number.isFinite(inward)) {
            return isZh ? "当前拖拽路径不可切割" : "Cut unavailable along this drag path";
          }
          const progress = format(inward);
          return isZh ? `向内拖 · ${progress} / ${target}` : `Drag inward · ${progress} / ${target}`;
        })()}
      </div>}

      {surfaceExtrude && aids.gumball && !interactiveSession && !subObjectSelection && !gumballDraggingUi && !gumballNumeric && (
        <div className="vp-chip" role="status" style={{position:"absolute",top:56,left:12,zIndex:7,pointerEvents:"none"}}>
          {surfaceAxisHover !== null
            ? (isZh ? `沿 ${"XYZ"[surfaceAxisHover]} 轴拉伸 · 拖动或点击输入距离` : `Extrude along ${"XYZ"[surfaceAxisHover]} · drag or click to enter a distance`)
            : (isZh ? "金色圆点可拉伸；平行的轴不可拉伸" : "Gold dots extrude; axes parallel to the surface are unavailable")}
        </div>
      )}

      {/* Alt/Ctrl tap/hold Copy while dragging the Gumball */}
      {gumballCopyUi && (
        <div
          aria-hidden
          style={{
            position: "absolute",
            top: viewportLayout === "4view" ? 44 : 14,
            left: "50%",
            transform: "translateX(-50%)",
            zIndex: 10,
            pointerEvents: "none",
            background: "rgba(6, 78, 59, 0.92)",
            border: "1px solid rgba(52, 211, 153, 0.85)",
            color: "#d1fae5",
            padding: "4px 12px",
            borderRadius: 999,
            fontSize: 11,
            fontWeight: 700,
            whiteSpace: "nowrap",
            boxShadow: "0 4px 14px rgba(0,0,0,0.4)",
          }}
        >
          {language === "zh-CN" ? "+ 复制 (Alt)" : "+ Copy (Alt)"}
        </div>
      )}

      {!!physicalEdgeSelection?.length && <div role="status" className="vp-chip" data-testid="viewport-physical-edge-selection"
        style={{position:"absolute",left:10,bottom:viewportLayout === "4view" ? 10 : 86,zIndex:6,pointerEvents:"none"}}>
        {language === "zh-CN" ? `已选边：${physicalEdgeSelection.length}` : `Edges selected: ${physicalEdgeSelection.length}`}
      </div>}
      {/* Active sub-object chip */}
      {subObjectSelection && pushPullSubLabel && (
        <div
          style={{
            position: "absolute",
            left: 10,
            bottom: viewportLayout === "4view" ? 10 : 86,
            zIndex: 6,
            pointerEvents: "none",
          }}
        >
          <span className="vp-chip" title="Ctrl+Shift+Click a face to change sub-object">
            Sub-object · {pushPullSubLabel}
            <span className="vp-chip__dim">
              · n ({subObjectSelection.normal[0].toFixed(2)}, {subObjectSelection.normal[1].toFixed(2)},{" "}
              {subObjectSelection.normal[2].toFixed(2)})
            </span>
          </span>
        </div>
      )}

      {/* Top-left Rhino 9 title pill: `Perspective ▾` dropdown (single view;
          in 4View the per-pane tabs replace it). Double-click toggles 4View. */}
      {viewportLayout === "single" && (
        <div className="vp-hud vp-hud--top-left">
          <div className="vp-title-wrap" ref={titleMenuRef}>
            <button
              type="button"
              className="vp-title-pill"
              aria-haspopup="menu"
              aria-expanded={titleMenuAnchor === "title"}
              onClick={() => setTitleMenuAnchor((prev) => (prev === "title" ? null : "title"))}
              onDoubleClick={() => {
                handlePresetPillDoubleClick(cameraPreset);
                setTitleMenuAnchor(null);
              }}
              title={
                isZh
                  ? "视图与显示模式 — 双击切换 4View"
                  : "View & display modes — double-click toggles 4View"
              }
            >
              {PRESET_LABEL[cameraPreset]}
              <ChevronDown size={12} />
            </button>
            {titleMenuAnchor === "title" && renderTitleMenu()}
          </div>
        </div>
      )}

      {/* Top-right: layout toggle, ZE / ZS, selection chip */}
      <div
        className="vp-hud vp-hud--top-right"
        style={viewportLayout === "4view" ? { top: 38 } : undefined}
      >
        <ViewportTools
          zh={isZh}
          four={viewportLayout === "4view"}
          gumball={aids.gumball && !isInteractive}
          toggleLayout={() => onViewportLayoutChange?.(viewportLayout === "4view" ? "single" : "4view")}
          fitAll={() => fitAllPanes(false)}
          fitSelected={fitSelectedPanes}
        />
        <button
          type="button"
          className={`vp-pill vp-pill--action${showText ? " is-active" : ""}`}
          aria-label={isZh ? "显示文字" : "Show text"}
          aria-pressed={showText}
          title={isZh
            ? "切换视口文字显示；尺寸和引线保留，不修改工程"
            : "Toggle text in this viewport; dimensions, leaders and project data are unchanged"}
          onClick={() => setShowText(value => !value)}
        >
          {isZh ? (showText ? "文字" : "文字已隐藏") : (showText ? "Text" : "Text hidden")}
        </button>
        {firstSelected && (
          <span className="vp-chip">
            <MousePointer2 size={11} /> {firstSelected.name || firstSelected.id}
            <span className="vp-chip__dim">
              · {firstSelected.layer}
              {selectedMeshIds.length > 1 ? ` · +${selectedMeshIds.length - 1}` : ""}
            </span>
          </span>
        )}
        {!firstSelected && firstSelectedCurve && (
          <span className="vp-chip">
            <MousePointer2 size={11} /> {firstSelectedCurve.name || firstSelectedCurve.id || "curve"}
            <span className="vp-chip__dim">
              · curve
              {selectedCurveIds.length > 1 ? ` · +${selectedCurveIds.length - 1}` : ""}
            </span>
          </span>
        )}
      </div>

      {/* Bottom-left stats + display mode HUD */}
      <div className="vp-hud vp-hud--bottom-left">
        <div className="vp-stats">
          <span>
            <strong>{objectCount}</strong> objects
          </span>
          <span>
            <strong>{triangleCount.toLocaleString()}</strong> triangles
          </span>
          <span>
            <strong>{vertexCount.toLocaleString()}</strong> verts
          </span>
          <span>
            eval <strong>{result ? `${result.total_duration_ms.toFixed(1)} ms` : "—"}</strong>
          </span>
          {softwareRenderer && (
            <span className="vp-stats__sync" title={isZh
              ? "浏览器正在用软件渲染。请在浏览器系统设置打开图形加速并重启；可在 chrome://gpu 或 edge://gpu 检查 WebGL。"
              : "The browser is rendering in software. Enable graphics acceleration in browser settings, restart, and check WebGL in chrome://gpu or edge://gpu."}>
              {isZh ? "软件渲染" : "Software rendering"}
            </span>
          )}
          {gumballActive && (
            <span style={gumballDraggingUi ? { color: "#ffd84d" } : undefined}>
              Gumball
              {gumballDraggingUi ? " · dragging" : ""}
            </span>
          )}
        </div>
        {/* Tiny active-mode badge — the full Display Modes list lives in the
            Rhino 9 `Perspective ▾` dropdown (also opened from here). */}
        <div className="vp-title-wrap" ref={badgeMenuRef}>
          <button
            type="button"
            className="vp-pill vp-pill--action vp-display-badge"
            aria-haspopup="menu"
            aria-expanded={titleMenuAnchor === "badge"}
            onClick={() => setTitleMenuAnchor((prev) => (prev === "badge" ? null : "badge"))}
            title={
              isZh
                ? `${DISPLAY_MODE_ZH[displayMode] ?? activeDisplayMode.label} 显示模式 — 打开视图菜单`
                : `${activeDisplayMode.label} display — open viewport menu`
            }
          >
            {isZh ? (DISPLAY_MODE_ZH[displayMode] ?? activeDisplayMode.label) : activeDisplayMode.label}
            <ChevronDown size={11} />
          </button>
          {titleMenuAnchor === "badge" && renderTitleMenu()}
        </div>
      </div>

      <div className="vp-hud vp-hud--bottom-right">
        {referenceCue ? (
          <span className="vp-axes-legend" role="status" data-reference-inference={referenceCue.kind}
                data-reference-locked={referenceCue.locked}>
            <span style={{color:"#d946ef"}}>{referenceCue.kind === "parallel"
              ? (isZh ? "平行于参考边" : "Parallel to Edge")
              : (isZh ? "垂直于参考边" : "Perpendicular to Edge")}</span>
            {axisEndOn ? (isZh ? "请移动鼠标" : "Move to preview")
              : referenceCue.locked ? (isZh ? "已锁定" : "Locked") : (isZh ? "按 ↓ 锁定" : "↓ to lock")}
          </span>
        ) : axisCue !== null ? (
          <span className="vp-axes-legend" role="status" data-locked-axis={"XYZ"[axisCue]}>
            <span className={["axis-x", "axis-y", "axis-z"][axisCue]}>{["→ X", "← Y", "↑ Z"][axisCue]}</span>
            {axisEndOn ? (isZh ? "请旋转视图" : "Orbit to pick")
              : axisLock.current?.source === "shift" ? (isZh ? "松开 Shift 解锁" : "Release Shift to unlock")
              : (isZh ? "再按解锁" : "Press again to unlock")}
          </span>
        ) : inferredAxis !== null ? (
          <span className="vp-axes-legend" role="status" data-inferred-axis={"XYZ"[inferredAxis]}>
            <span className={["axis-x","axis-y","axis-z"][inferredAxis]}>
              {(isZh ? ["沿红轴","沿绿轴","沿蓝轴"] : ["On Red Axis","On Green Axis","On Blue Axis"])[inferredAxis]}
            </span>
            {isZh ? "按住 Shift 锁定" : "Hold Shift to lock"}
          </span>
        ) : <span className="vp-hint" title={navigationHint}>{navigationHint}</span>}
        <span className="vp-axes-legend">
          <span className="axis-x">X</span>
          <span className="axis-y">Y</span>
          <span className="axis-z">Z-up</span>
        </span>
      </div>

      {objectCount === 0 && !referenceImages?.some(image => image.visible) && (
        <div className="vp-empty">
          <strong>{isZh ? "开始建模" : "Start modeling"}</strong>
          <span>{isZh
            ? "拖入 DXF 或底图，输入 Polyline 画线，或 Ctrl+B 编译蓝图"
            : "Drop a DXF or image, type Polyline or build (Ctrl+B)"}</span>
        </div>
      )}
    </div>
  );
}
