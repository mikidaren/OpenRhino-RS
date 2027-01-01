import {useAssetViewport,useRenderCamera} from "../tomoAsset/viewport";
import { passesSelectionFilter, useExactRootSelectionRegistrationV2 } from "../app/useExactRootSelectionRegistrationV2";
import {useKernelViewportPresentation} from "../viewport/useKernelViewportPresentation";
import { createRhinoDirectionLock } from "../viewport/rhinoPointModifiers";
import {useExactPreviewPresentationV2} from "../viewport/useExactPreviewPresentationV2";
import {exactSubGripFrameV2,exactSubObjectGumballFrameV2} from "../app/exactSubGripFrameV2";
import type {GripOverlayV2} from "../viewport/exactSubGripDragV2";
import {exactGripPreviewColorsV2} from "../viewport/exactGripPreviewSceneV2";

import {startViewportFrames} from "../viewport/viewportFrameLoop";
import { setQuadPaneSurface } from "../viewport/quadPaneSurface";
import type {Viewport3DProps,ExactMarqueeSelectionV2} from "../viewport/viewport3DProps";
import { useViewportSceneResources } from "../viewport/viewportSceneResources";
import { useViewportEnvironment, listenViewportQuality } from "../viewport/useViewportEnvironment";
import { useViewportCameraRig, useViewportCameraSignals } from "../viewport/useViewportCameraRig";
import { useViewportCameraActions } from "../viewport/viewportCameraActions";
import { useViewportSceneHost, CAD_DISPLAY_PILOT, cadPilotByRenderer, type ViewportFrameScene } from "../viewport/useViewportSceneHost";
import type { DownInfo, HoverPick } from "../viewport/viewportPointerPorts";
import { createViewportPointResolver } from "../viewport/viewportPointResolver";
import { useViewportPointerFlow } from "../viewport/useViewportPointerFlow";
import { createGumballGestureSession } from "../viewport/gumballGestureSession";
import type { FaceDragState, GumballNumericEntry } from "../viewport/gumballGesturePorts";
import {exactObjectQuaternionV2,exactPointerScaleFactorV2} from "../viewport/exactInteractionV2";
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
import { localSelectionOverlay } from "../viewport/kernelLocalSelectionV2";
import type { Pt } from "../core/geometry/math";
import { type CadReferenceRenderState } from "../viewport/cadReferenceRenderOwner";
import { canLockAxis, type WorldAxis } from "../viewport/sketchAxis";
import { type PencilReferenceEdge } from "../viewport/sketchPencilReference";
import { PointerOwner } from "../viewport/pointerOwner";
import { subscribeViewportInteractionTransition } from "../rhino/interactionPreference";
import { type SurfaceExtrudeLease } from "../viewport/surfaceExtrude";
import { canSketchPullReplace } from "../viewport/sketchKeys";
import { createRectangleRegionPickReceipts } from "../viewport/rectangleRegionPickReceipt";
import { installSketchPull } from "../viewport/sketchPullInput";
import type { SubDCage } from "../core/geometry/subd";
import { formatMeasurement, parseModelLength } from "../core/measurement";
import { createDenseOrbitPass } from "../viewport/denseOrbit";
import { createPreviewOrbitPass } from "../viewport/previewOrbitPass";
import { createQuadFrameGate } from "../viewport/quadFrameGate";
import { ExactMeshPass } from "../viewport/exactMeshPass";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import * as THREE from "three";
import type { CameraPreset, CurveData, DisplayMode, GumballTransformDelta, InteractiveSessionState, RhinoOptionsState, SnapHit, SubObjectSelection, TriMeshData, ViewportLayout } from "../types/blueprint";
import { DEFAULT_RHINO_OPTIONS } from "../rhino/arch";
import { FOUR_PRESETS, LIGHT_BACKDROP_MODES } from "../viewport/constants";
import { WORLD_TOP_CPLANE } from "../viewport/cplane";
import type { CPlaneState } from "../viewport/cplane";
import { OSNAP_ORDER, osnapFilterEnabled, projectToContainer } from "../viewport/osnap";
import { PackedMixedCadHost } from "../viewport/packedMixedCadHost";
import { PackedCadSnapLifecycle,type PackedCadSnapScope } from "../viewport/packedCadSnapLifecycle";
import type { PackedSnapLease } from "../viewport/packedEndMidSnap";
import type { SnapCandidate, SnapSegment } from "../viewport/osnap";
import type { GumballSnapshot } from "../viewport/gumball";
import { useGumballSettings } from "../viewport/gumballSettings";
import {
  
  selectionUpdater,
} from "../viewport/materials";
import {shouldStageBlueprintPreview,useStablePreviewIdLists,useBlueprintPreviewSnapReadiness} from "../viewport/blueprintPreviewPublication";
import { publishLargeBlueprintPreview, syncModelGeometry, syncAnalysisOverlays, syncSceneLights, syncOsnapCandidates, syncClippingOverlays, syncControlPointsOverlay, syncInteractivePreview, syncSubObjectHighlights } from "../viewport/sceneSync";
import { CurveDisplayPrefix } from "../viewport/curveDisplayPrefix";
import {  idleCurveSelectionStamp } from "../viewport/idleCurveSelection";
import type { SceneLight } from "../viewport/lights";
import { DraftingLayer } from "../viewport/draftingLayer";
import { annotationAnchorPosition } from "../viewport/drafting";
import type { DraftingAnnotation } from "../viewport/drafting";
import { loadGraphicsQuality } from "../viewport/graphicsQuality";
import type { GraphicsQualitySettings } from "../viewport/graphicsQuality";
import {
  DEFAULT_ANALYSIS_OVERLAYS
} from "../viewport/analysisModes";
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
import { perspectiveCadBatch } from "../viewport/perspectiveCadCurveBatch";
import { type CadPilotSlot } from "../viewport/cadPilotSlot";
import { computeMarqueeCurveSelection as computeMarqueeCurveSelectionCore, computeMarqueeMeshSelection } from "../viewport/marqueeSelect";
import { paintMarqueeOverlay } from "../viewport/marqueeOverlay";
import type { MarqueeState } from "../viewport/marqueeSelect";
import {
  GRIP_ACTIVE_COLOR,
  GRIP_COLOR,
  
  
  makeThreeClippingPlane
} from "../viewport/controlPoints";
import type { ClippingPlaneConfig, ControlPointHandle } from "../viewport/controlPoints";
import type { ClippingSectionState } from "../viewport/rhino8";
import { createViewportSmartTrack } from "../viewport/viewportSmartTrack";
import type { SelectionFilterState } from "./SelectionFilterBar";
import { watchFinishDetail } from "../materials/detailSettings";
export {passesSelectionFilter} from "../app/useExactRootSelectionRegistrationV2";
export { isSupportedCadFilename } from "../viewport/studioEnv";

export type {Viewport3DProps,ExactMarqueeSelectionV2} from "../viewport/viewport3DProps";

const EMPTY: never[] = [];

export default function Viewport3D({
  kernelRead, kernelViewportV2, readExactRootSelectionRef, exactUnionPreviewV2, exactOutputPreviewV2, exactSolidPreviewV2:solidPreview, exactSubPickV2, onBeginExactSubGripV2,onExtractExactSubobjectV2,onTransformExactSubobjectV2,onBeginExactExtrudeV2, exactSelectionV2, exactSelectionIntentV2, exactSubObjectsV2, exactMarqueeSelectionV2, exactDrawingOccurrencesV2, exactEditIsolationV2, exactGumballSelectionV2, onBeginExactGumballV2, onExactMarquee,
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
  onSampleMeshAppearance, onPaintNativeAppearance,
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
  axisLock, viewportDirectionLockRef, viewportElevatorRef,
  wallCut,
  interactiveSession = null,
  interactivePreview: requestedInteractivePreview = null,
  onViewportPickPoint,
  onViewportHoverPoint,
  onInteractiveFinish,
  onInteractiveCancel,
  onCommandNotice,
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
  annotations = [],dimensionStyle,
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
  dimmedCurveIds = EMPTY,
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
  const exactSubAllPicksV2 = useMemo(() => {
    const raw = exactSubPickV2 ? [exactSubPickV2, ...(exactSubObjectsV2 ?? [])] : (exactSubObjectsV2 ?? []);
    if (!raw.length) return undefined;
    const seen = new Set<string>();
    return raw.filter((p) => { const k = `${p.bodyId}\0${p.kind}\0${p.id}`; if (seen.has(k)) return false; seen.add(k); return true; });
  }, [exactSubPickV2, exactSubObjectsV2]);
  const exactSubGumballFrameV2 = useMemo(() => {
    if (!exactSubAllPicksV2?.length || !kernelViewportV2) return undefined;
    const eligible = kernelViewportV2.view.caches.filter((c) => !lockedMeshIds.includes(c.bodyId) && !hiddenMeshIds.includes(c.bodyId));
    return exactSubObjectGumballFrameV2(eligible, exactSubAllPicksV2);
  }, [exactSubAllPicksV2, kernelViewportV2, lockedMeshIds, hiddenMeshIds]);
  const exactUi=useRef({exactSubPickV2,exactSubObjectsV2,exactSubAllPicksV2,exactSubFramePlanarV2:exactSubGumballFrameV2?.planar,onBeginExactSubGripV2,onExtractExactSubobjectV2,onTransformExactSubobjectV2,onBeginExactExtrudeV2,onGumballRefusedV2:(reason:string)=>callbacksRef.current.onCommandNotice?.(reason),exactGumballSelectionV2,onBeginExactGumballV2,onExactMarquee,hiddenMeshIds,hiddenCurveIds,exactMarqueeSelectionV2,exactSelectionV2,exactSelectionIntentV2,kernelViewportV2});
  exactUi.current={exactSubPickV2,exactSubObjectsV2,exactSubAllPicksV2,exactSubFramePlanarV2:exactSubGumballFrameV2?.planar,onBeginExactSubGripV2,onExtractExactSubobjectV2,onTransformExactSubobjectV2,onBeginExactExtrudeV2,onGumballRefusedV2:(reason:string)=>callbacksRef.current.onCommandNotice?.(reason),exactGumballSelectionV2,onBeginExactGumballV2,onExactMarquee,hiddenMeshIds,hiddenCurveIds,exactMarqueeSelectionV2,exactSelectionV2,exactSelectionIntentV2,kernelViewportV2};
  const [softwareRenderer, setSoftwareRenderer] = useState(false);
  const [quadFrames] = useState(createQuadFrameGate);
  useEffect(quadFrames.invalidate,[showRhinoCameraGuide,quadFrames]);
  useEffect(() => watchFinishDetail(quadFrames.invalidate), [quadFrames]);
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
    onSampleMeshAppearance, onPaintNativeAppearance,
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
    onCommandNotice,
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
    onSampleMeshAppearance, onPaintNativeAppearance,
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
    onCommandNotice,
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
  const ctrlDollyRef = useRef<{ pane: CameraPreset; lastY: number; pointerId?: number } | null>(null);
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
  const pencilColorAxis = interactionProfile === "sketchup" && interactiveSession && canLockAxis(interactiveSession)
    ? (axisCue ?? (interactiveSession.commandName === "Line" ? inferredAxis : null)) : null;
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
    isControlsBusy: () => gumballDraggingRef.current || ctrlDollyRef.current !== null || gripDragRef.current !== null || pointerOwner.mode !== "idle",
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
      if (modelRef.current) perspectiveCadBatch(modelRef.current).revoke();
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
      exactSubGripActive:()=>!!(exactUi.current.exactSubPickV2||exactUi.current.exactSubAllPicksV2?.length),
      onExtrudePreview: (distance, axisWorld, active) =>
        previewGumballExtrude(distance, axisWorld, active),
    }),
    startFrames,
  });

  function startFrames(frame:ViewportFrameScene) {
    return startViewportFrames(frame,{
      orbitingRef,pointerOwner,cancelHandleDrag,downInfoRef,ctrlDollyRef,finishGripDrag,setMarquee,updateControlsEnabled,
      quadFrames,gumballRef,sceneRef,activePaneRef,previewOrbit,selectedRef,applyEffectivePixelRatio,turntableRef,
      gumballDraggingRef,gripDragRef,canPaintOnlyMarquee,cloudDomeRef,gfxQualityRef,displayModeRef,optionsRef,
      interactionProfileRef,keyLightRef,sessionRef,gumballCenterDragRef,gumballNumericRef,subObjectDragRef,faceMask,
      idleMeshIds,curveRecordsRef,appliedIdleCurveSelection,selectedCurveRef,previewGroupRef,previewFrame,layoutRef,
      cameraPresetRef,selectedLightIdRef,selectedAnnotationIdRef,auxDragRef,gumballSnapshotRef,subObjectRef,pointsOnRef,
      modelRef,staticOrbitKey,paneRectForPreset,exactUi,clippingPlaneRef,clippingSectionsRef,recordsRef,draftingLayer,kernelDisplayRef,
      annotationsRef,denseOrbit,sunOrbitModel,sceneLightsRef,showCameraGuideRef,aidsRef
    });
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
        if (!preset ||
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
        if(!pick||pick.kind!=="face"||!point||!normal||!binding.faceEditSelection([pick])||lockedRef.current.includes(pick.bodyId))return {kind:"claimed"};
        return {kind:"face",pick,point,normal};
      },
      hoverV2(hit){
        clearPushPullPreview();
        const binding=exactBinding.current,group=pushPullPreviewRef.current;
        if(!hit||!binding||!group||!binding.faceEditSelection([hit.pick])){quadFrames.invalidate();return;}
        const cache=binding.view.caches.find(c=>c.bodyId===hit.pick.bodyId);
        if(!cache)return;
        const fill=new THREE.MeshBasicMaterial({color:0xffae00,transparent:true,opacity:.28,depthWrite:false,polygonOffset:true,polygonOffsetFactor:-2,polygonOffsetUnits:-2});
        const stroke=new THREE.LineBasicMaterial({color:0xffae00});
        const overlay=localSelectionOverlay(cache,hit.pick,fill,stroke);
        if(!overlay){fill.dispose();stroke.dispose();return;}
        const {origin,x_axis:x,y_axis:y,normal:z}=cache.placement;
        overlay.matrixAutoUpdate=false;
        overlay.matrix.set(x.x,y.x,z.x,origin.x,x.y,y.y,z.y,origin.y,x.z,y.z,z.z,origin.z,0,0,0,1);
        overlay.name="PushPullFaceHover";
        group.add(overlay);quadFrames.invalidate();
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
      pick(point) {
        const preset = pullPane(point);
        const face = preset ? pickSubObjectAt(point.clientX, point.clientY, preset, true) : null;
        const source = face && meshesDataRef.current.get(face.meshId);
        if (source && face) return {source,face};
      },
      paint(source, mesh, rendered, point) {
        const paintCamera = panesRef.current.get(pullPane(point) ?? activePaneRef.current)?.camera;
        const record = recordsRef.current.find(r=>r.id===source.id), group = pushPullPreviewRef.current;
        if (!record || !group || !paintCamera || source !== meshesDataRef.current.get(source.id)) return;
        const shell = paintFaceShell(record,mesh,group);
        if (shell) shell.onAfterRender = (renderer, _scene, camera) => {
          if (camera !== paintCamera || renderer.getRenderTarget()) return;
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
    exactSelectionIntentV2,exactSubObjectsV2,exactDrawingOccurrencesV2,exactEditIsolationV2,kernelBinding,exactBinding,kernelDisplayRef,quadFrames});
  const assetSelection=useAssetViewport(assetContext,()=>({display:kernelDisplayRef.current,binding:exactBinding.current,scene:sceneRef.current,canvas:rendererRef.current?.domElement,plane:cplaneRef.current,fit:()=>cameraRig.fitViewportExtents(false,assetContext?.w.selected?{}:undefined),
    pane:paneAtClient,ndc:ndcForClient,camera:p=>panesRef.current.get(p)?.camera,invalidate:quadFrames.invalidate,allowsSelection:()=>passesSelectionFilter("mesh",selectionFilterRef.current)}));
  useExactPreviewPresentationV2(sceneRef,kernelDisplayRef,kernelViewportV2?.view,exactSolidPreviewV2,exactOutputPreviewV2,quadFrames,exactUnionPreviewV2);

  const [preparedBlueprint,setPreparedBlueprint]=useState<object|null>(null),[previewFailure,setPreviewFailure]=useState<{key:object|null;message:string}|null>(null),[previewRetry,setPreviewRetry]=useState(0); const stageEligible=shouldStageBlueprintPreview(result,extraMeshes,extraCurves,kernelViewportV2?.view)&&!exactOrigins&&!faceMask.current&&!gumballDraggingRef.current&&!gumballSnapshotRef.current;
  const stagedVisibility=useStablePreviewIdLists(stageEligible,[hiddenMeshIds,lockedMeshIds,dimmedMeshIds,dimmedCurveIds]); const previewKey=useMemo(()=>stageEligible?{}:null,[previewRetry,stageEligible,result,displayMode,stagedVisibility,archPropsMap,options?.displayOverrides.showEdges,options?.displayOverrides.edgeOpacity,uvMappings,mappingWidgetVisible,editingGroupLabel]); const snapReadiness=useBlueprintPreviewSnapReadiness(stageEligible,aids.osnap,result,hiddenMeshIds,snapCandidatesRef,snapSegmentsRef); const geometryPending=!!previewKey&&preparedBlueprint!==previewKey, previewPending=geometryPending||snapReadiness.pending, previewError=(previewFailure?.key===previewKey?previewFailure?.message:undefined)||snapReadiness.error;
  useEffect(() => {
    const context={ CAD_DISPLAY_PILOT, cadPilotByRenderer, applyClippingToModel, exactMeshPass, denseOrbit, previewOrbit, curveDisplay, rectangleHitReceipts, selectionUpdater, standaloneScene, sunOrbitModel, cancelFaceDrag, faceMask, modelRef, rendererRef, recordsRef, curveRecordsRef, pickCurvesRef, selectedRef, selectedCurveRef, staticOrbitKey, subObjectDragRef, gumballDraggingRef, gumballSnapshotRef, archPropsMapRef, optionsRef, idleCurveSelectionStamp, idleMeshIds, appliedIdleCurveSelection, result, extraMeshes, extraCurves, hiddenMeshIds, lockedMeshIds, hiddenCurveIds, lockedCurveIds, dimmedMeshIds, dimmedCurveIds, hasActiveEditContext: Boolean(editingGroupLabel), displayMode, uvMappings, mappingWidgetVisible, exactOrigins, updateCurveSelection, updateMeshSelection, snapCandidatesRef, snapSegmentsRef, previewPublished:()=>setPreparedBlueprint(previewKey),previewFailed:(message:string)=>setPreviewFailure({key:previewKey,message})};
    if(previewKey)return publishLargeBlueprintPreview(context); syncModelGeometry(context);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [previewKey, previewKey?null:result, previewKey?null:standaloneScene, previewKey?null:exactOrigins, previewKey?null:extraMeshes, previewKey?null:extraCurves,
    previewKey?null:displayMode,
    previewKey?null:hiddenMeshIds,
    previewKey?null:lockedMeshIds,
    previewKey?null:hiddenCurveIds,
    previewKey?null:lockedCurveIds,
    previewKey?null:archPropsMap,
    previewKey?null:options?.displayOverrides.showEdges,
    previewKey?null:options?.displayOverrides.edgeOpacity,
    // Paper and technical backgrounds update scene.background only; keep model buffers.
    previewKey?null:uvMappings,
    previewKey?null:mappingWidgetVisible,
    previewKey?null:dimmedMeshIds,
    previewKey?null:dimmedCurveIds,
    previewKey?null:editingGroupLabel,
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
    return draftingLayer.replace(scene, viewportAnnotations, viewportSelectedAnnotationId, options?.units,dimensionStyle);
  }, [viewportAnnotations, viewportSelectedAnnotationId, draftingLayer, options?.units,dimensionStyle]);

  /* Osnap candidates: ordinary scenes still use the original synchronous effect. */
  useEffect(() => {
    if(previewKey)return;
    const view=kernelViewportV2?.view,instance=interactiveSession?.pencilInstance;
    const exactViewV2=view&&instance?kernelDisplayRef.current?.pencilSnaps(view,instance):view;
    return syncOsnapCandidates({exactViewV2,exactVisibleV2:(id:string)=>!!instance||!!exactViewV2&&
      kernelDisplayRef.current?.isExactVisibleV2(exactViewV2,id)===true, snapCandidatesRef, snapSegmentsRef, packedMixedHeld, packedMixedSource, packedProofHeld, packedProofLegacy, packedProofRead, packedProofScope, packedProofSupports, setPackedProofStatus, result, extraMeshes, extraCurves, hiddenMeshIds, hiddenCurveIds, subdControlPoints });
  }, [previewKey,result, extraMeshes, extraCurves, hiddenMeshIds, hiddenCurveIds,subdControlPoints,packedProofDocument,packedProofSupports,packedProofKinds,packedMixedReceipt,kernelViewportV2?.view,interactiveSession?.pencilInstance]);

  /* Live ClippingPlane: push axis/position/flip onto every model material
     and show/hide the translucent cyan section gizmo (never clipped).
     Wave R8-1B: named ClippingSections get amber frames (+ live drawing
     curves when showDrawing) and also apply as material clipping planes. */
  useEffect(() => {
    syncClippingOverlays({ applyClippingToModel, sceneRef, clipGizmoGroupRef, clippingSectionsGroupRef, clippingPlane, clippingSections, clippingExtent });
  }, [clippingPlane, clippingSections, result, extraMeshes, extraCurves, kernelViewportV2?.view]);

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
  const lastGumballRevisionRef = useRef<number | undefined>(undefined);
  useLayoutEffect(() => {
    const rev = kernelViewportV2?.view.revision;
    if (lastGumballRevisionRef.current !== rev) {
      lastGumballRevisionRef.current = rev;
      customGumballPivotRef.current = null;
    }
    syncGumballGeometry({
      g:gumballRef.current,pivot:pivotRef.current,options:optionsRef.current,aids,interactiveSession,
      dragging:gumballDraggingRef.current,resetVersion:gumballResetVersionRef,exactSubGrip:exactSubGumballFrameV2,customPivot:customGumballPivotRef,
      settings:gumballSettings,subObjectSelection,selectedMeshIds,lockedMeshIds,selectedCurveIds,lockedCurveIds,
      records:recordsRef.current,curves:curveRecordsRef.current,blockAxisDeg,surfaceExtrude,wallCut,cplane,
      auxiliaryKey:exactGumballSelectionV2?exactGumballSelectionV2.selection.targets.map(t=>`x:${t.kind}:${t.id}`).join("|"):undefined,
      auxiliaryExtrudeSelection:kernelViewportV2&&onBeginExactExtrudeV2?exactGumballSelectionV2?.selection:undefined,
      auxiliaryQuaternion:()=>exactObjectQuaternionV2(exactGumballSelectionV2?.selection,id=>kernelDisplayRef.current?.nativeInstanceQuaternionV2(id)),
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
    extraCurves,
    cplane,
    aids.gumball,
    aids.gridSnap,
    aids.gridSnapStep,
    aids.ortho,
    activePane,
    viewportLayout,
    interactiveSession,
    subObjectSelection,
    options?.modelingAids.orthoAngleDeg, options?.modelingAids.gumballSize, options?.modelingAids.precisionGuard, options?.modelingAids.precisionGuardAngleDeg,
    selectedLightId,
    viewportSelectedAnnotationId,
    sceneLights,
    viewportAnnotations,
    blockAxisDeg,
    wallCut,
    surfaceExtrude,
    gumballSettings.space,
    gumballSettings.angleSnap,
    gumballSettings.resetVersion,exactSubPickV2,exactSubGumballFrameV2,exactGumballSelectionV2,kernelViewportV2?.view,onBeginExactGumballV2,onBeginExactExtrudeV2,
  ]);

  useEffect(()=>()=>{gestureOwner.current?.cancelSubGrip();},[exactSubPickV2,exactSubAllPicksV2,kernelViewportV2?.view]);
  useEffect(()=>()=>{gestureOwner.current?.cancelExactGumball();},[exactGumballSelectionV2,kernelViewportV2?.view]);

  useLayoutEffect(() => { rhinoModifiers.direction.clear(); pointResolver.clearVisualInference(); },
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
    importBounds, captureCameraRef, restoreCameraSignal, fitSignal:geometryPending?0:fitSignal, fitSelectedSignal:geometryPending?0:fitSelectedSignal, cadAssets, cadClipped, cameraPresetRef,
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
    computeAssetMarqueeSelection:(m,p)=>{const camera=panesRef.current.get(p)?.camera,{w,h}=containerSize(),r=paneRectForPreset(p,w,h);return camera&&passesSelectionFilter("mesh",selectionFilterRef.current)?assetSelection.current?.pick(camera,new THREE.Vector2(2*(m.startX-r.left)/r.width-1,1-2*(m.startY-r.top)/r.height),new THREE.Vector2(2*(m.curX-r.left)/r.width-1,1-2*(m.curY-r.top)/r.height))??[]:[];},onAssetMarquee:(ids,mode)=>assetSelection.current?.select(ids,mode),
    exactUi, paneRectForPreset, cancelHandleDrag, cancelFaceDrag, altKeyHeldRef, latchFaceCopy,
    ctrlKeyHeldRef, subObjectDragRef, gumballCopyRef, cancelGumballNumericInput, orbitingRef, invalidateDirectAltCopy:()=>quadFrames.invalidate(), onOpenGumballMenu:setGumballMenu,
  },viewportDirectionLockRef,viewportElevatorRef);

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

      {previewPending&&<div role="status" data-blueprint-preview-preparing className="vp-chip" style={{position:"absolute",inset:0,zIndex:20,display:"grid",placeItems:"center",pointerEvents:"auto"}}>{previewError?<span>{isZh?"原生蓝图显示准备失败，重试或关闭对象捕捉。":"Native preview preparation failed; retry or turn off object snaps."} {previewError} <button onClick={()=>snapReadiness.error?snapReadiness.retry():setPreviewRetry(v=>v+1)}>{isZh?"重试":"Retry"}</button></span>:geometryPending?(isZh?`正在准备 ${result?.meshes.length??0} 个原生蓝图对象`:`Preparing ${result?.meshes.length??0} native Blueprint objects`):(isZh?"正在准备对象捕捉":"Preparing object snaps")}</div>}<ViewportWholeObjectPaintCue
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
        hasNativePreview={!!kernelViewportV2?.nativePreview} hasNativeReference={nativeDwgReady} blueprintVisuals={result?.blueprintVisuals}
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
