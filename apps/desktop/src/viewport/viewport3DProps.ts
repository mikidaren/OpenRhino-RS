import type {ExactRootSelectionReadRefV2} from "../app/useExactRootSelectionRegistrationV2";
import type {ExactGumballExtrudeGestureV2} from "../app/exactGumballExtrudeV2";
import type {ExactPushPullOptionsV2} from "../app/exactPushPullOptionsV2";
import type {ViewportCameraActionPort} from "../viewport/viewportCameraActions";
import type {ExactGumballCommitV2, ExactGumballSelectionV2} from "../app/exactGumballInteractionV2";
import type {KernelViewportBinding, KernelViewportV2Binding} from "../viewport/kernelReadDisplay";
import type {RetainedDxfAssets} from "../cad/retainedDxfArchive";
import type {SketchAxisLock} from "../viewport/sketchAxis";
import type {FaceCopyGripLease} from "../viewport/faceCopyGrip";
import type {SurfaceExtrudeHost} from "../viewport/surfaceExtrude";
import type {SketchPullHost} from "../viewport/sketchPullInput";
import type {SubDCage} from "../core/geometry/subd";
import type {PushPullEdit} from "../app/rhino/pushPullEdit";
import type {ReferenceImage} from "../core/referenceImage";
import type {MutableRefObject} from "react";
import type {ArchObjectProps, CameraPreset, CurveData, DisplayMode, EvaluationResult, GumballMode, GumballTransformDelta, InteractivePreview, InteractiveSessionState, InteractiveViewportPointSource, ModelingAids, RhinoOptionsState, SnapHit, SubObjectSelection, SubDSelectionMode, SubObjectKind, TriMeshData, ViewportLayout} from "../types/blueprint";
import type {CPlaneState} from "../viewport/cplane";
import type {MixedCadHostAuthority} from "../viewport/packedMixedCadHost";
import type {PackedMixedDxfReceipt} from "../cad/packedMixedDxfReceipt";
import type {PackedViewportCadLease} from "../viewport/packedCadViewportProof";
import type {SceneLight} from "../viewport/lights";
import type {UvMappingMode} from "../viewport/uvMapping";
import type {DraftingAnnotation} from "../viewport/drafting";
import type {AnalysisOverlayState} from "../viewport/analysisModes";
import type {FrontHit} from "../viewport/frontContextHit";
import type {ViewportContextPosition} from "../viewport/viewportContext";
import type {InteractionProfile} from "../viewport/interactionProfile";
import type {PhysicalEdgePick} from "../viewport/marqueeSelect";
import type {ClippingPlaneConfig} from "../viewport/controlPoints";
import type {ClippingSectionState} from "../viewport/rhino8";
import type {SelectionFilterState} from "../components/SelectionFilterBar";

/** Public viewport contract; re-exported by Viewport3D for existing consumers. */
export type ExactMarqueeSelectionV2=import("../viewport/kernelReadDisplay").ExactMarqueeSelectionV2;
export interface Viewport3DProps {
  viewportDirectionLockRef?: MutableRefObject<(() => boolean) | null>;
  viewportElevatorRef?: MutableRefObject<import("../viewport/rhinoPointModifiers").ViewportElevatorHandle | null>;
  exactGumballSelectionV2?:ExactGumballSelectionV2;
  exactSubPickV2?:import("../app/kernelReadProjectionV2").KernelDisplayPickV2;
  onBeginExactExtrudeV2?:(selection:ExactGumballSelectionV2,axis:[number,number,number])=>ExactGumballExtrudeGestureV2|undefined;
  onBeginExactSubGripV2?:(pick:NonNullable<Viewport3DProps["exactSubPickV2"]>,axis:[number,number,number])=>import("../viewport/sketchPullInput").SketchPullV2Lease|undefined;
  onExtractExactSubobjectV2?:(pick:NonNullable<Viewport3DProps["exactSubPickV2"]>,worldDisplacement:[number,number,number])=>void;
  onBeginExactSubTransformV2?:(picks:readonly import("../app/kernelReadProjectionV2").KernelDisplayPickV2[])=>import("../app/exactGumballInteractionV2").ExactSubobjectTransformDraftV2|undefined;
  onTransformExactSubobjectV2?:(pick:NonNullable<Viewport3DProps["exactSubPickV2"]>|readonly NonNullable<Viewport3DProps["exactSubPickV2"]>[],delta:GumballTransformDelta)=>void;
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
  exactDrawingOccurrencesV2?: readonly string[];
  exactEditIsolationV2?: Readonly<{entityIds:ReadonlySet<string>;instanceIds:ReadonlySet<string>}>;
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
  onPaintNativeAppearance?: import("./nativePaintGestures").NativePaintAction;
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
  onCommandNotice?: (message: string) => void;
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
  dimensionStyle?:import("./dimensionStyle").DimensionStyle;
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
  dimmedCurveIds?: string[];
  editingGroupLabel?: string | null;
  onExitGroupEdit?: () => void;
}
