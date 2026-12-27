import {useAssetViewport,useRenderCamera} from "../tomoAsset/viewport";
import {passesSelectionFilter,useExactRootSelectionRegistrationV2,type ExactRootSelectionReadRefV2} from "../app/useExactRootSelectionRegistrationV2";
import {useKernelViewportPresentation} from "../viewport/useKernelViewportPresentation";
import { createRhinoDirectionLock } from "../viewport/rhinoPointModifiers";
import {useExactPreviewPresentationV2} from "../viewport/useExactPreviewPresentationV2";
import {exactSubGripFrameV2} from "../app/exactSubGripFrameV2";
import type {GripOverlayV2} from "../viewport/exactSubGripDragV2";
import {exactGripPreviewColorsV2} from "../viewport/exactGripPreviewSceneV2";
import {canExactGumballExtrudeV2,type ExactGumballExtrudeGestureV2} from "../app/exactGumballExtrudeV2";
import type {ExactPushPullOptionsV2} from "../app/exactPushPullOptionsV2";
import { createRhinoCameraGuide } from "../viewport/rhinoCameraGuide";
import { setQuadPaneSurface } from "../viewport/quadPaneSurface";
import { listenViewportFocusLoss } from "../viewport/viewportFocusLoss";
import { useViewportSceneResources } from "../viewport/viewportSceneResources";
import { useViewportEnvironment, listenViewportQuality } from "../viewport/useViewportEnvironment";
import { useViewportCameraRig, useViewportCameraSignals } from "../viewport/useViewportCameraRig";
import { useViewportCameraActions,type ViewportCameraActionPort } from "../viewport/viewportCameraActions";
import { useViewportSceneHost, CAD_DISPLAY_PILOT, cadPilotByRenderer, type ViewportFrameScene } from "../viewport/useViewportSceneHost";
import type { DownInfo, HoverPick } from "../viewport/viewportPointerPorts";
import { createViewportPointResolver } from "../viewport/viewportPointResolver";
import { useViewportPointerFlow } from "../viewport/useViewportPointerFlow";
import { createGumballGestureSession } from "../viewport/gumballGestureSession";
import type { FaceDragState, GumballNumericEntry } from "../viewport/gumballGesturePorts";
import {type ExactGumballCommitV2,type ExactGumballSelectionV2} from "../app/exactGumballInteractionV2";
import type {ExactCurvePickV2} from "../viewport/kernelReadDisplay";
import type {KernelDisplayPickV2} from "../app/kernelReadProjectionV2";
import {exactObjectQuaternionV2,exactPointerScaleFactorV2} from "../viewport/exactInteractionV2";
import { type KernelViewportBinding, type KernelViewportV2Binding } from "../viewport/kernelReadDisplay";
import { mountViewportGumball, syncGumballGeometry } from "../viewport/viewportGumballController";
import { ViewportHeatmapLegend } from "./ViewportHeatmapLegend";
import { ViewportWholeObjectPaintCue } from "./ViewportWholeObjectPaintCue";
import { ViewportGroupEditCue } from "./ViewportGroupEditCue";
import { ViewportCadReferenceCue } from "./ViewportCadReferenceCue";
import {useNativeDwgReferenceOverlay} from "../viewport/useNativeDwgReferenceOverlay";
import { ViewportPaneTabs } from "./ViewportPaneTabs";
import { ViewportPointHud } from "./ViewportPointHud";
import { ViewportGumballNumericHud } from "./ViewportGumballNumericHud";
import { ViewportGumballFeedback } from "./ViewportGumballFeedback";
import { ViewportClippingHud } from "./ViewportClippingHud";
import { ViewportChrome } from "./ViewportChrome";
import { GumballContextMenu } from "./GumballContextMenu";
import { ViewportDropOverlay } from "./ViewportDropOverlay";
import { useViewportFileDrop } from "./useViewportFileDrop";
import { buildKernelViewportResidentV2 } from "../app/kernelViewportV2";
import type { Pt } from "../core/geometry/math";
import { type CadReferenceRenderState } from "../viewport/cadReferenceRenderOwner";
import type { RetainedDxfAssets } from "../cad/retainedDxfArchive";
import { canLockAxis, type WorldAxis, type SketchAxisLock } from "../viewport/sketchAxis";
import { type PencilReferenceEdge } from "../viewport/sketchPencilReference";
import { PointerOwner } from "../viewport/pointerOwner";
import { subscribeViewportInteractionTransition } from "../rhino/interactionPreference";
import type { FaceCopyGripLease } from "../viewport/faceCopyGrip";
import { type SurfaceExtrudeHost, type SurfaceExtrudeLease } from "../viewport/surfaceExtrude";
import { canSketchPullReplace } from "../viewport/sketchKeys";
import { createRectangleRegionPickReceipts } from "../viewport/rectangleRegionPickReceipt";
import { installSketchPull, type SketchPullHost } from "../viewport/sketchPullInput";
import type { SubDCage } from "../core/geometry/subd";
import { formatMeasurement, parseModelLength } from "../core/measurement";
import type { PushPullEdit } from "../app/rhino/pushPullEdit";
import { createDenseOrbitPass } from "../viewport/denseOrbit";
import { createPreviewOrbitPass } from "../viewport/previewOrbitPass";
import { createSettledLodGate } from "../viewport/settledLod";
import { createCameraSettledCheck } from "../viewport/settledCamera";
import { createQuadFrameGate } from "../viewport/quadFrameGate";
import { ExactMeshPass } from "../viewport/exactMeshPass";
import type { ReferenceImage } from "../core/referenceImage";
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type MutableRefObject } from "react";
import * as THREE from "three";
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
import { DEFAULT_RHINO_OPTIONS } from "../rhino/arch";
import { FOUR_PRESETS, LIGHT_BACKDROP_MODES } from "../viewport/constants";
import { WORLD_TOP_CPLANE } from "../viewport/cplane";
import type { CPlaneState } from "../viewport/cplane";
import { OSNAP_ORDER, osnapFilterEnabled, projectToContainer } from "../viewport/osnap";
import {PackedMixedCadHost,type MixedCadHostAuthority} from "../viewport/packedMixedCadHost";
import type {PackedMixedDxfReceipt} from "../cad/packedMixedDxfReceipt";
import { PackedCadSnapLifecycle,type PackedCadSnapScope } from "../viewport/packedCadSnapLifecycle";
import type { PackedViewportCadLease } from "../viewport/packedCadViewportProof";
import type { PackedSnapLease } from "../viewport/packedEndMidSnap";
import type { SnapCandidate, SnapSegment } from "../viewport/osnap";
import type { GumballSnapshot } from "../viewport/gumball";
import { useGumballSettings } from "../viewport/gumballSettings";
import {
  
  selectionUpdater,
} from "../viewport/materials";
import { syncModelGeometry, syncAnalysisOverlays, syncSceneLights, syncOsnapCandidates, syncClippingOverlays, syncControlPointsOverlay, syncInteractivePreview, syncSubObjectHighlights } from "../viewport/sceneSync";
import { CurveDisplayPrefix } from "../viewport/curveDisplayPrefix";
import {  idleCurveSelectionStamp } from "../viewport/idleCurveSelection";
import type { SceneLight } from "../viewport/lights";
import type { UvMappingMode } from "../viewport/uvMapping";
import { DraftingLayer } from "../viewport/draftingLayer";
import { annotationAnchorPosition } from "../viewport/drafting";
import type { DraftingAnnotation } from "../viewport/drafting";
import { applySceneLodAndCulling, loadGraphicsQuality, cloudDriftSpeed } from "../viewport/graphicsQuality";
import type { GraphicsQualitySettings } from "../viewport/graphicsQuality";
import {
  DEFAULT_ANALYSIS_OVERLAYS
} from "../viewport/analysisModes";
import type { AnalysisOverlayState } from "../viewport/analysisModes";
import type { PaneState } from "../viewport/cameraController";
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
import { type FrontHit } from "../viewport/frontContextHit";
import { loadCadPilotSlot, type CadPilotSlot } from "../viewport/cadPilotSlot";
import { type ViewportContextPosition } from "../viewport/viewportContext";
import { type InteractionProfile } from "../viewport/interactionProfile";
import { sketchUpTrayBackground } from "../viewport/sketchUpTrayAppearance";
import { computeMarqueeCurveSelection as computeMarqueeCurveSelectionCore, computeMarqueeMeshSelection } from "../viewport/marqueeSelect";
import { paintMarqueeOverlay } from "../viewport/marqueeOverlay";
import { createMarqueeSkyClock } from "../viewport/marqueeSkyClock";
import type { MarqueeState, PhysicalEdgePick } from "../viewport/marqueeSelect";
import {
  GRIP_ACTIVE_COLOR,
  GRIP_COLOR,
  
  
  makeThreeClippingPlane
} from "../viewport/controlPoints";
import type { ClippingPlaneConfig, ControlPointHandle } from "../viewport/controlPoints";
import type { ClippingSectionState } from "../viewport/rhino8";
import { createViewportSmartTrack } from "../viewport/viewportSmartTrack";
import type { SelectionFilterState } from "./SelectionFilterBar";

export {passesSelectionFilter} from "../app/useExactRootSelectionRegistrationV2";
export { isSupportedCadFilename } from "../viewport/studioEnv";

/* ------------------------------------------------------------------ */
/* Contract props (rhino-ui-contract.md section 6)                     */
/* ------------------------------------------------------------------ */
export type ExactMarqueeSelectionV2=import("../viewport/kernelReadDisplay").ExactMarqueeSelectionV2;
export interface Viewport3DProps {
  viewportDirectionLockRef?: MutableRefObject<(() => boolean) | null>;
  exactGumballSelectionV2?:ExactGumballSelectionV2;
  exactSubPickV2?:import("../app/kernelReadProjectionV2").KernelDisplayPickV2;
  onBeginExactExtrudeV2?:(selection:ExactGumballSelectionV2,axis:[number,number,number])=>ExactGumballExtrudeGestureV2|undefined;
  onBeginExactSubGripV2?:(pick:NonNullable<Viewport3DProps["exactSubPickV2"]>,axis:[number,number,number])=>import("../viewport/sketchPullInput").SketchPullV2Lease|undefined;
  onExtractExactSubobjectV2?:(pick:NonNullable<Viewport3DProps["exactSubPickV2"]>,worldDisplacement:[number,number,number])=>void;
  onTransformExactSubobjectV2?:(pick:NonNullable<Viewport3DProps["exactSubPickV2"]>,delta:GumballTransformDelta)=>void;
  exactMarqueeSelectionV2?:ExactMarqueeSelectionV2;
  onBeginExactGumballV2?:ExactGumballCommitV2;
  onExactMarquee?:(hits:ExactMarqueeSelectionV2, mode:"replace"|"add"|"toggle"|"remove")=>void;
  kernelRead?:KernelViewportBinding;
  kernelViewportV2?:KernelViewportV2Binding;
  readExactRootSelectionRef?:ExactRootSelectionReadRefV2;
  exactUnionPreviewV2?:import("../viewport/exactUnionReplacementSceneV2").ExactUnionReplacementV2;
  exactOutputPreviewV2?:import("../viewport/exactOutputsPreviewSceneV2").ExactOutputPresentationV2;
  exactSolidPreviewV2?:Readonly<{cache:import("../app/kernelReadProjectionV2").KernelRenderCacheV2;rendered:()=>void}>;
  exactSelectionIntentV2?:"body"|"subObject";
  exactSubObjectsV2?:readonly import("../app/kernelReadProjectionV2").KernelDisplayPickV2[];
  exactSelectionV2?: import("../app/kernelReadProjectionV2").KernelDisplayPickV2;
  interactionProfile?: InteractionProfile;
  sketchPull?: SketchPullHost;
  bindSketchPullViewport?: (start: ((options?:ExactPushPullOptionsV2) => boolean) | null) => void;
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
  nativeDwgReference?: import("../viewport/nativeDwgReferenceOverlay").NativeDwgOverlayView;
  standaloneScene?: readonly TriMeshData[];
  extraMeshes?: TriMeshData[];
  extraCurves?: CurveData[];
  referenceImages?: readonly ReferenceImage[];
  focusReference?: { seq: number; image: ReferenceImage };
  displayMode: DisplayMode;
  cameraPreset: CameraPreset;
  sceneVisibility?:import('../scenes/model').Visibility;
  assetContext?:import("../tomoAsset/workspace").Context;
  renderCamera?:MutableRefObject<import("../render/studio").CameraSource|null>;
  cameraActionRef?: MutableRefObject<ViewportCameraActionPort|null>; onFocalLengthChange?: (mm:number|null)=>void;
  viewportLayout: ViewportLayout;
  showRhinoCameraGuide?:boolean;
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
  onActiveModelPaneChange?: (preset:CameraPreset)=>void;
  onPickMixedGroup?: (id: string, mode: "replace" | "add" | "toggle" | "remove") => boolean; blueprintPreviewPick?: {ids: ReadonlySet<string>; pick(id:string):void};
  onSampleMeshAppearance?: (id: string | null, face?:import("../app/kernelReadProjectionV2").KernelDisplayPickV2) => void;
  paintingWholeObject?: boolean;
  paintingFace?:boolean;
  onSelectMeshes?: (ids: string[], mode: "replace" | "add" | "toggle" | "remove") => void;
  onSelectCurves?: (ids: string[], mode: "replace" | "add" | "toggle" | "remove") => void;
  onRepeatLastCommand?: () => void;
  onOpenViewportMenu?: (position:ViewportContextPosition, hit?:FrontHit) => void;
  onOpenMmbPopup?: (pos: { x: number; y: number }) => void;
  onCursorMove?: (pos: [number, number, number]) => void;
  blockAxisDeg?: number;
  selectedOrganization?: string;
  onBeginDirectOrdinaryCopy?: (id:string)=>import("../app/directOrdinaryCopy").DirectOrdinaryCopyLease|undefined;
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
  onDoubleClickAnnotation?: (id: string) => boolean;
  onDoubleClickMesh?: (hitMeshId: string | null) => void;
  dimmedMeshIds?: string[];
  editingGroupLabel?: string | null;
  onExitGroupEdit?: () => void;
}


/* ================================================================== */
/* Viewport3D                                                          */
/* ================================================================== */
const EMPTY: never[] = [];

export default function Viewport3D({
  kernelRead, kernelViewportV2, readExactRootSelectionRef, exactUnionPreviewV2, exactOutputPreviewV2, exactSolidPreviewV2:solidPreview, exactSubPickV2, onBeginExactSubGripV2,onExtractExactSubobjectV2,onTransformExactSubobjectV2,onBeginExactExtrudeV2, exactSelectionV2, exactSelectionIntentV2, exactSubObjectsV2, exactMarqueeSelectionV2, exactGumballSelectionV2, onBeginExactGumballV2, onExactMarquee,
  result,
  standaloneScene,
  exactOrigins,
  cadLineReferences, nativeDwgReference,
  extraMeshes = EMPTY,
  extraCurves = EMPTY,
  displayMode,
  cameraPreset, sceneVisibility, assetContext, renderCamera, cameraActionRef, onFocalLengthChange,
  viewportLayout, showRhinoCameraGuide=false,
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
  onViewportLayoutChange, onActiveModelPaneChange,
  onPickMixedGroup, blueprintPreviewPick,
  onSampleMeshAppearance,
  paintingWholeObject=false,paintingFace=false,
  onSelectMeshes,
  onSelectCurves,
  onRepeatLastCommand,
  onOpenViewportMenu,
  onOpenMmbPopup,
  onCursorMove,
  blockAxisDeg,
  selectedOrganization, onBeginDirectOrdinaryCopy, onBeginBlockGumball,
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
  axisLock, viewportDirectionLockRef,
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
  onDoubleClickMesh, onDoubleClickAnnotation,
  onExitGroupEdit,
}: Viewport3DProps) {
  /* Q-9B: explicit prop wins, otherwise fall back to the modeling aid. */
  const smartTrackOn = smartTrackEnabled ?? aids.smartTrack;
  const gumballSettings = useGumballSettings();
  const [gumballMenu, setGumballMenu] = useState<{ x: number; y: number } | null>(null);
  const sceneResources = useViewportSceneResources();
  const {
    canvasWrapRef, rendererRef, kernelDisplayRef, sceneRef, cadRenderOwnerRef,
    referencePlanesRef, studioEnvTextureRef, modelRef, gridRef, pivotRef, gumballRef, panesRef,
    appliedIdleCurveSelection, idleMeshIds, recordsRef, curveRecordsRef, pickCurvesRef,
    ambientRef, keyLightRef, cloudDomeRef, syncSizesRef, previewGroupRef, smartTrackGroupRef,
    subObjectGroupRef, pushPullPreviewRef, shadowCatcherRef, axesGroupRef, hemiRef,
    pointsOnGroupRef, clipGizmoGroupRef, orbitingRef, staticOrbitKey
  } = sceneResources;
  const mountRef = useRef<HTMLDivElement | null>(null);
  const kernelBinding=useRef(kernelRead),exactBinding=useRef(kernelViewportV2);
  const [gripOverlay,setGripOverlay]=useState<GripOverlayV2>();
  const exactSolidPreviewV2=gripOverlay??solidPreview;
  const exactUi=useRef({exactSubPickV2,onBeginExactSubGripV2,onExtractExactSubobjectV2,onTransformExactSubobjectV2,onBeginExactExtrudeV2,exactGumballSelectionV2,onBeginExactGumballV2,onExactMarquee,hiddenMeshIds,hiddenCurveIds,exactMarqueeSelectionV2,exactSelectionV2,exactSelectionIntentV2,kernelViewportV2});
  exactUi.current={exactSubPickV2,onBeginExactSubGripV2,onExtractExactSubobjectV2,onTransformExactSubobjectV2,onBeginExactExtrudeV2,exactGumballSelectionV2,onBeginExactGumballV2,onExactMarquee,hiddenMeshIds,hiddenCurveIds,exactMarqueeSelectionV2,exactSelectionV2,exactSelectionIntentV2,kernelViewportV2};
  const [softwareRenderer, setSoftwareRenderer] = useState(false);
  const [quadFrames] = useState(createQuadFrameGate);
  useEffect(quadFrames.invalidate,[showRhinoCameraGuide,quadFrames]);
  // Any React commit may change model materials, overlays, or camera/layout.
  useEffect(() => { quadFrames.invalidate(); });
  const [cadRenderState, setCadRenderState] = useState<CadReferenceRenderState>("empty");
  // A retained drawing is an independent scene sibling, not an editable
  // mesh or a preview. A changed exact origin must not remove or rebuild it.
  const cadAssets = cadLineReferences;
  const cadClipped = !!(clippingPlane?.enabled || clippingSections?.some(section=>section.enabled));
  const cadRenderInputs = useRef({assets:cadAssets,clipped:cadClipped,authored:false,importBounds});
  cadRenderInputs.current = {assets:cadAssets,clipped:cadClipped,importBounds,
    authored:!!(extraMeshes.length || extraCurves.length || result?.meshes.length || result?.curves.length)};

  const [exactMeshPass]=useState(()=>new ExactMeshPass());
  const [curveDisplay] = useState(() => new CurveDisplayPrefix());
  function updateCadPilotScene(slot:CadPilotSlot) {
    if(slot.annotations!==annotations){
      slot.annotations=annotations;
      slot.ordinaryAnnotations=annotations.every(a=>a.kind==="text"&&!a.selected);
    }
    slot.allowed=!!standaloneScene&&!exactOrigins&&!result?.meshes.length&&!result?.curves.length&&
      !extraMeshes.length&&!hiddenCurveIds.length&&!lockedCurveIds.length&&
      !cadAssets?.length&&!nativeDwgReference?.shown&&!referenceImages?.length&&!sceneLights?.length&&!editingGroupLabel&&
      !mappingWidgetVisible&&!analysisOverlays.curvatureGraph&&!analysisOverlays.dir&&!analysisOverlays.nakedEdges;
  }
  if(CAD_DISPLAY_PILOT&&rendererRef.current){
    const slot=cadPilotByRenderer?.get(rendererRef.current);
    if(slot&&slot.state!=="retired")updateCadPilotScene(slot);
  }
  const updateMeshSelection = useRef<ReturnType<typeof selectionUpdater>>(() => {});
  const updateCurveSelection = useRef<ReturnType<typeof selectionUpdater>>(() => {});
  const rectangleHitReceipts=useRef(createRectangleRegionPickReceipts<THREE.Mesh>());
  const denseOrbit = useRef<ReturnType<typeof createDenseOrbitPass>>(undefined);
  const sunOrbitModel = useRef(false);
  const previewOrbit = useRef<ReturnType<typeof createPreviewOrbitPass> | null>(null);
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
    packedProofKinds.split(",").every(kind=>kind==="End"||kind==="Mid")&&!aids.gridSnap&&!aids.osnapProject&&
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
  const meshesDataRef = useRef<Map<string, TriMeshData>>(new Map());
  const subObjectDragRef = useRef<FaceDragState>({
    active: false,
    startCentroid: new THREE.Vector3(),
    distance: 0,
  });
  const prevCaptureSignalRef = useRef(0);
  /* Wave L3: PointsOn grips / clipping plane / turntable live state */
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
  useLayoutEffect(()=>onActiveModelPaneChange?.(activePane),[activePane,onActiveModelPaneChange]);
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
    return listenViewportQuality(window, setGfxQuality);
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
  const showCameraGuideRef=useRef(false);
  showCameraGuideRef.current=showRhinoCameraGuide;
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
  useExactRootSelectionRegistrationV2({readExactRootSelectionRef,kernelDisplayRef,exactBinding,mountRef,exactUi,lockedRef,lockedCurveRef,selectionFilterRef,passesSelectionFilter});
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
    onPickMixedGroup, blueprintPreviewPick,
    onSelectMeshes,
    onSampleMeshAppearance,
    onSelectCurves,
    onRepeatLastCommand,
    onOpenViewportMenu,
    onOpenMmbPopup,
    onCursorMove,
    onBeginDirectOrdinaryCopy, onBeginBlockGumball,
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
    onDoubleClickMesh, onDoubleClickAnnotation,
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
    onPickMixedGroup, blueprintPreviewPick,
    onSelectMeshes,
    onSampleMeshAppearance,
    onSelectCurves,
    onRepeatLastCommand,
    onOpenViewportMenu,
    onOpenMmbPopup,
    onCursorMove,
    onBeginDirectOrdinaryCopy, onBeginBlockGumball,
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
    onDoubleClickMesh, onDoubleClickAnnotation,
    onExitGroupEdit,
    onSelectLight,
    onSelectAnnotation,
    onMoveLight,
    onMoveAnnotation,
  };

  const activePaneRef = useRef<CameraPreset>(cameraPreset);
  useRenderCamera(renderCamera,panesRef,activePaneRef);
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
  // The scene and model roots are fixed. Children change on model rebuild
  // or live Gumball edits. Never reuse their transforms across those boundaries.
  const auxDragRef = useRef<{ kind: "light" | "annotation"; id: string; startPos: THREE.Vector3 } | null>(null);
  const ctrlKeyHeldRef = useRef(false);
  const altKeyHeldRef = useRef(false);
  const rhinoModifiers=useRef({alt:false,direction:createRhinoDirectionLock()}).current;
  const lastHoverPickRef = useRef<HoverPick | null>(null);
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

  const cameraRig = useViewportCameraRig(sceneResources, { layoutRef, cameraPresetRef, activePaneRef, setActivePane,
    isControlsBusy: () => gumballDraggingRef.current || ctrlDollyRef.current !== null || gripDragRef.current !== null,
    gfxQualityRef, exactBinding, selectedRef, selectedCurveRef, cadRenderInputs, exactUiRef: exactUi });
  const { containerSize, paneRectForPreset, paneAtClient, ndcForClient, updateControlsEnabled, applyEffectivePixelRatio,
    setActivePanePreset, computeModelBox, computeSelectedBox, fitPaneToBox, fitAllPanes, fitSelectedPanes } = cameraRig;


  /* ---------------------------------------------------------------- */
  /* Picking, marquee, cursor raycast                                  */
  /* ---------------------------------------------------------------- */
  function pickHost(): ViewportPickHost {
    const subD = nativeSubDRef.current;
    return {
      containerRect: () => canvasWrapRef.current?.getBoundingClientRect() ?? null, surface:cameraRig.surface,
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

  function contextHitAt(x: number, y: number, preset: CameraPreset, exactObject=false, readOnly?: ReadonlySet<string>): FrontHit {
    return pickContextHitAt(pickHost(), x, y, preset, exactObject, readOnly);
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

  const pointerLanguage = useRef(language);
  pointerLanguage.current = language;
  const pointResolver = createViewportPointResolver({
    panesRef, callbacksRef, ndcForClient, cplaneRef, aidsRef, lastCursorRef, optionsRef, layoutRef,
    canvasWrapRef, snapCandidatesRef, snapSegmentsRef, sessionRef, clippingPlaneRef,
    clippingSectionsRef, referenceInputs, lockedCurveRef, passesSelectionFilter, selectionFilterRef,
    displayModeRef, recordsRef, containerSize, paneRectForPreset, curveRecordsRef, modelRayAt,
    interactionProfileRef, meshesDataRef, lockedRef, axisLock, setAxisEndOn, pencilReference,
    paneAtClient, smartTrack, tracePlaneRef, packedProofRead, packedProofScope, packedMixedSource,
    packedMixedHeld, packedProofHeld, pointerLanguage, lastHoverPickRef, previewGroupRef, pickCameraKey,rhinoModifiers,kernelDisplayRef,
  });
  const { isSketchPencilSession, clearPickMarker, pencilReferenceClipped, computeInteractivePoint, cacheHoverPick } = pointResolver;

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
    gumballSnapshotRef, blockDrags, exactGumballSnapshots, exactUi, exactBinding, kernelDisplayRef, paintGrip:setGripOverlay,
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

  useViewportSceneHost(sceneResources, cameraRig, { displayMode, displayModeRef, optionsRef, cplaneRef, aidsRef, quadFrames,
    setSoftwareRenderer, setCadRenderState, updateCadPilotScene, isDomOnlyMarqueeMove, clearPushPullPreview,
    clearGrip() {
      gripDragRef.current = null;
      gripHandlesRef.current = [];
      hoverGripMeshRef.current = null;
      activeGripRef.current = null;
    },
    finishInteractions() {
      draftingLayer.clear();
      settleSurfaceExtrude();
      subObjectDragRef.current.copy?.lease?.cancel();
    },
    clearDisplayCaches() { exactMeshPass.clear(); curveDisplay.clear(); },
    mountGumball: (scene, domElement) => mountViewportGumball({
      scene, domElement, owner: pointerOwner,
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
      exactSubGripActive:()=>!!exactUi.current.exactSubPickV2,
      onExtrudePreview: (distance, axisWorld, active) =>
        previewGumballExtrude(distance, axisWorld, active),
    }),
    startFrames,
  });

  function startFrames({ mount, renderer, scene, model, panes, gumball, sunOrbit, pilotSlot, firstGumballPaint, gumballShaders }: ViewportFrameScene) {
    /* --- render loop: ONE renderer, scissor-tested panes --- */
    let raf = 0;
    let lastFrameTime = performance.now();
    const cameraGuide=createRhinoCameraGuide(scene);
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
    const removeFocusListeners = listenViewportFocusLoss(window, document, () => {
      if (pointerOwner.mode === "dragging") cancelHandleDrag();
      else if (pointerOwner.cancel("canvas")) {
        downInfoRef.current = null;
        ctrlDollyRef.current = null;
        finishGripDrag();
        setMarquee(null);
        updateControlsEnabled();
      }
    }, orbitingRef, () => { lodPendingAfterOrbit = true; }, quadFrames.invalidate);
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
      gumballRef.current?.update(camera);
      sceneRef.current?.userData.assetGumball?.update(camera);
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
      if (active && !gumballDraggingRef.current && !(downInfoRef.current?.button === 0 && !downInfoRef.current.orbitRecords)) active.controls.update();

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
        const showClouds = !sceneRef.current?.userData.hdri && !trayColor && q.volumetricClouds &&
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
      const repaintGizmo=firstGumballPaint.draw(gumball.root,exactUi.current.exactGumballSelectionV2?.selection.targets[0]?.id,prepareGizmo=>{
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
          if(sessionRef.current?.exactPencilReset&&kernelDisplayRef.current)kernelDisplayRef.current.pencilBatch.draw(()=>draw(staticKey));
          else draw(staticKey);
        }
      } else {
        if(CAD_DISPLAY_PILOT)pilotSlot?.pilot?.text.dispose();
        sunOrbit.invalidate();
        renderer.setScissorTest(true);
        let drew=false;
        const perspective=panes.get("perspective");
        cameraGuide.prepare(showCameraGuideRef.current,perspective?.camera,perspective?.target);
        model.renderViews(FOUR_PRESETS, (preset) => {
          const pane = panes.get(preset);
          if (!pane) return;
          drew=true;
          setQuadPaneSurface(renderer, preset);
          prepareGizmo(()=>updateGumballForCamera(pane.camera));
          cameraGuide.draw(preset,()=>renderer.render(scene,pane.camera));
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
    return {
      stop() { cancelAnimationFrame(raf); cameraGuide.dispose(); },
      removeFocusListeners,
    };
  }
  /* ================================================================== */
  /* Keep single-key tool shortcuts local to the model canvas.         */
  /* ================================================================== */
  useEffect(() => {
    const canvas = rendererRef.current?.domElement;
    if (!canvas) return;
    const pullPane=(point?:{clientX:number;clientY:number})=>(point?paneAtClient(point.clientX,point.clientY):activePaneRef.current)??undefined;
    const pull = installSketchPull(canvas, {
      owner: pointerOwner,
      host: () => sketchPullRef.current,
      profile:()=>interactionProfileRef.current,paneAt:pullPane,
      key(starting,point) {
        const preset=pullPane(point);
        if (!preset || (interactionProfileRef.current==="sketchup"&&(layoutRef.current!=="single"||preset!=="perspective")) ||
            turntableRef.current || clippingPlaneRef.current?.enabled || clippingSectionsRef.current?.some(s=>s.enabled) ||
            gumballNumericRef.current || (sessionRef.current && !(starting && canSketchPullReplace(sessionRef.current)))) return "";
        const camera = panesRef.current.get(preset)?.camera;
        const pose = pickCameraKey(preset);
        return camera && pose ? camera.uuid + "," + pose : "";
      },
      ray(point) {
        const preset=pullPane(point);
        return preset?modelRayAt(point.clientX,point.clientY,preset)?.ray:undefined;
      },
      frameV2:()=>exactBinding.current?.view,
      pickV2(client) {
        const binding=exactBinding.current,preset=pullPane(client),pane=preset&&panesRef.current.get(preset);
        if(!binding?.view.caches.length||!pane||!preset)return;
        const ray=modelRayAt(client.clientX,client.clientY,preset);
        if(!ray)return;
        const hit=kernelDisplayRef.current?.pickV2(binding,ray,pane.camera,
          [...recordsRef.current.map(r=>r.object),...pickCurvesRef.current],
          passesSelectionFilter("subObject",selectionFilterRef.current),0);
        if(!hit)return;
        const {pick,point,normal}=hit;
        if(!pick||!point||!normal||lockedRef.current.includes(pick.bodyId))return {kind:"claimed"};
        return {kind:"face",pick,point,normal};
      },
      selectedV2(){
        const binding=exactBinding.current,pick=exactUi.current.exactSubPickV2;
        if(!binding||pick?.kind!=="face"||!binding.faceEditSelection([pick])||lockedRef.current.includes(pick.bodyId)||
           !kernelDisplayRef.current?.isExactVisibleV2(binding.view,pick.bodyId))return;
        const cache=binding.view.caches.find(c=>c.bodyId===pick.bodyId),frame=cache&&exactSubGripFrameV2(cache,pick);
        if(frame)return {kind:"face",pick,point:new THREE.Vector3(...frame.center),normal:new THREE.Vector3(...frame.normal)};
      },
      paintV2({cache,distance},rendered,point) {
        const preset=pullPane(point),paintCamera=preset&&panesRef.current.get(preset)?.camera;
        const group=pushPullPreviewRef.current, binding=exactBinding.current;
        const mask=binding&&kernelDisplayRef.current?.maskV2(binding.view,cache.bodyId);
        if(!group||!mask||!paintCamera)return;
        const colors=distance<0?exactGripPreviewColorsV2("pull",distance):{surface:0xffae00,wire:0x663900};
        const surface=new THREE.MeshStandardMaterial({color:colors.surface,roughness:0.75});
        const wire=new THREE.LineBasicMaterial({color:colors.wire});
        const resident=buildKernelViewportResidentV2(cache,surface,wire);
        if(!resident){surface.dispose();wire.dispose();return;}
        group.add(resident.root); faceMask.current=mask; mask.hide();
        resident.surface.onAfterRender=(renderer,_scene,camera)=>{
          if(camera!==paintCamera||renderer.getRenderTarget())return;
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
    bindSketchPullViewport?.(options => {
      canvas.focus({preventScroll:true});
      return pull.start("centerPull",options);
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
  useKernelViewportPresentation({sceneVisibility,kernelRead,kernelViewportV2,displayMode,exactSelectionV2,exactMarqueeSelectionV2,
    exactSelectionIntentV2,exactSubObjectsV2,kernelBinding,exactBinding,kernelDisplayRef,quadFrames});
  useAssetViewport(assetContext,()=>({scene:sceneRef.current,canvas:rendererRef.current?.domElement,plane:cplaneRef.current,fit:()=>cameraRig.fitViewportExtents(false,assetContext?.w.selected?{}:undefined),
    pane:paneAtClient,ndc:ndcForClient,camera:p=>renderCamera?.current?.(p)?.camera,invalidate:quadFrames.invalidate}));
  useExactPreviewPresentationV2(sceneRef,kernelDisplayRef,kernelViewportV2?.view,exactSolidPreviewV2,exactOutputPreviewV2,quadFrames,exactUnionPreviewV2);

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
    const view=kernelViewportV2?.view,instance=interactiveSession?.pencilInstance;
    const exactViewV2=view&&instance?kernelDisplayRef.current?.pencilSnaps(view,instance):view;
    return syncOsnapCandidates({exactViewV2,exactVisibleV2:(id:string)=>!!instance||!!exactViewV2&&
      kernelDisplayRef.current?.isExactVisibleV2(exactViewV2,id)===true, snapCandidatesRef, snapSegmentsRef, packedMixedHeld, packedMixedSource, packedProofHeld, packedProofLegacy, packedProofRead, packedProofScope, packedProofSupports, setPackedProofStatus, result, extraMeshes, extraCurves, hiddenMeshIds, hiddenCurveIds, subdControlPoints });
  }, [result, extraMeshes, extraCurves, hiddenMeshIds, hiddenCurveIds,subdControlPoints,packedProofDocument,packedProofSupports,packedProofKinds,packedMixedReceipt,kernelViewportV2?.view,interactiveSession?.pencilInstance]);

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

  useViewportEnvironment(sceneResources, { resolvedOptions, optionsRef, aidsRef, cplaneRef,
    result, extraMeshes, aids, displayMode, cplane, gfxQuality, interactionProfile });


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
          setQuadPaneSurface(renderer, preset);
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
  useLayoutEffect(() => {
    syncGumballGeometry({
      g:gumballRef.current,pivot:pivotRef.current,options:optionsRef.current,aids,interactiveSession,
      dragging:gumballDraggingRef.current,resetVersion:gumballResetVersionRef,exactSubGrip:exactSubPickV2&&kernelViewportV2&&!lockedMeshIds.includes(exactSubPickV2.bodyId)&&!hiddenMeshIds.includes(exactSubPickV2.bodyId)
        ?kernelViewportV2.view.caches.filter(c=>c.bodyId===exactSubPickV2.bodyId).map(c=>exactSubGripFrameV2(c,exactSubPickV2))[0]:undefined,customPivot:customGumballPivotRef,
      settings:gumballSettings,subObjectSelection,selectedMeshIds,lockedMeshIds,selectedCurveIds,lockedCurveIds,
      records:recordsRef.current,curves:curveRecordsRef.current,blockAxisDeg,surfaceExtrude,wallCut,
      auxiliaryCanExtrude:!!(kernelViewportV2&&onBeginExactExtrudeV2&&canExactGumballExtrudeV2(exactGumballSelectionV2?.selection)),
      auxiliaryQuaternion:()=>exactObjectQuaternionV2(exactGumballSelectionV2?.selection),
      auxiliary:()=>{
        if(exactGumballSelectionV2&&kernelViewportV2&&onBeginExactGumballV2){
          const box=kernelDisplayRef.current?.exactGumballTargetsV2(kernelViewportV2.view,exactGumballSelectionV2.selection,
            id=>!lockedMeshIds.includes(id)&&!hiddenMeshIds.includes(id),id=>!lockedCurveIds.includes(id)&&!hiddenCurveIds.includes(id))?.box;
          return box?.getCenter(new THREE.Vector3()).toArray();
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
    gumballSettings.resetVersion,exactSubPickV2,exactGumballSelectionV2,kernelViewportV2?.view,onBeginExactGumballV2,onBeginExactExtrudeV2,
  ]);

  useEffect(()=>()=>{gestureOwner.current?.cancelSubGrip();},[exactSubPickV2,kernelViewportV2?.view]);
  useEffect(()=>()=>{gestureOwner.current?.cancelExactGumball();},[exactGumballSelectionV2,kernelViewportV2?.view]);

  useLayoutEffect(() => { rhinoModifiers.direction.clear(); },
    [rhinoModifiers,interactiveSession,interactionProfile,documentRevision,viewportLayout,cameraPreset,cplane]);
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

  const nativeDwgReady=useNativeDwgReferenceOverlay(cadRenderOwnerRef,nativeDwgReference,fitAllPanes,onCameraPresetChange,quadFrames.invalidate);
  useViewportCameraSignals(sceneResources, cameraRig, { cameraPreset, viewportLayout, interactionProfile, focusReference,
    importBounds, captureCameraRef, restoreCameraSignal, fitSignal, fitSelectedSignal, cadAssets, cadClipped, cameraPresetRef,
    cancelViewGesture() {
      if (pointerOwner.mode === "dragging") cancelHandleDrag();
      if (gumballNumericRef.current?.handle.surfaceExtrude) cancelGumballNumericInput();
    } });

  useViewportPointerFlow({
    ...pointResolver,
    canvasWrapRef, sessionRef, paneAtClient, activePaneRef, pickMeshAndCurveAt, callbacksRef,
    pointerOwner, CAD_DISPLAY_PILOT, downInfoRef, setActivePanePreset, rendererRef, panesRef,
    ctrlDollyRef, updateControlsEnabled, gumballRef, setGumballCopy, nativeSubDRef, pointsOnRef,
    pickGripAt, ndcForClient, gripDragRef, activeGripRef, hoverGripMeshRef, refreshGripColors,
    kernelBinding, exactBinding, recordsRef, packedProofScope, packedProofRead, pickCurvesRef,
    lockedRef, lockedCurveRef, selectionFilterRef, renderTokenRef, pickCameraKey,
    cadPilotByRenderer, axisLock, referenceInputs, modelRayAt, curveRecordsRef, pencilReference,
    smartTrack, setHoverSnap, interactionProfileRef, setReferenceCue, aidsRef, setAxisEndOn,
    setInferredAxis, setAxisCue, setHoverScreen, gumballDraggingRef, gripHandlesRef,
    syncControlPolygon, canPaintOnlyMarquee, isPlainMarqueePointer, pickLightOrAnnotationAt,
    setMarquee, isDomOnlyMarqueeMove, kernelDisplayRef, previewGroupRef, layoutRef,
    passesSelectionFilter, finishGripDrag, contextHitAt, lastHoverPickRef, cplaneRef, sketchPullRef,
    frontRectangleRegionAt, curveCoversRectangleRim, pickSubObjectAt, singlePhysicalEdge,
    pickComponentEdges, computeMarqueeSelection, computeMarqueeCurveSelection, containerSize,
    exactUi, paneRectForPreset, cancelHandleDrag, cancelFaceDrag, altKeyHeldRef, latchFaceCopy,
    ctrlKeyHeldRef, subObjectDragRef, gumballCopyRef, cancelGumballNumericInput, orbitingRef, invalidateDirectAltCopy:()=>quadFrames.invalidate(), onOpenGumballMenu:setGumballMenu,
  },viewportDirectionLockRef);

  const {handleTabDoubleClick,handlePresetPillDoubleClick}=useViewportCameraActions({
    port:cameraActionRef,wrap:()=>canvasWrapRef.current,canvas:()=>rendererRef.current?.domElement,
    paneAt:(x,y)=>panesRef.current.get(paneAtClient(x,y)??activePaneRef.current),active:()=>panesRef.current.get(activePaneRef.current),
    rect:preset=>{const {w,h}=containerSize();return paneRectForPreset(preset,w,h);},quad:()=>layoutRef.current==="4view",
    busy:()=>!!sessionRef.current||pointerOwner.mode!=="idle",activate:setActivePanePreset,invalidate:quadFrames.invalidate,history:cameraRig.history,
    fitExtents:(all,selected)=>{const handled=cameraRig.fitViewportZoom(all,selected,exactUi.current);if(handled)quadFrames.invalidate();return handled;},focalLength:onFocalLengthChange,profile:()=>interactionProfileRef.current,
    selectedPreset:()=>cameraPresetRef.current,setPreset:p=>callbacksRef.current.onCameraPresetChange?.(p),setLayout:l=>callbacksRef.current.onViewportLayoutChange?.(l),
  });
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
        paintingWholeObject={paintingWholeObject} paintingFace={paintingFace}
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
        hasCadReferences={!!cadLineReferences?.length} dwgReference={nativeDwgReference} dwgReady={nativeDwgReady}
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
      {gumballMenu && !interactiveSession && aids.gumball && <GumballContextMenu position={gumballMenu} isZh={isZh} onClose={() => setGumballMenu(null)} onResetPivot={resetCustomGumballPivot} />}
      <ViewportChrome assetContext={assetContext}
        allMeshes={allMeshes}
        allCurves={allCurves}
        legacyView={kernelRead?.view}
        exactView={kernelViewportV2?.view}
        hasNativePreview={!!kernelViewportV2?.nativePreview} hasNativeReference={nativeDwgReady}
        referenceImages={referenceImages}
        selectedMeshIds={selectedMeshIds}
        selectedCurveIds={selectedCurveIds} selectedOrganization={selectedOrganization}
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
