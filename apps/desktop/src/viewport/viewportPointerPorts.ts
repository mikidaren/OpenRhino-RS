import type { createViewportPointResolver } from "./viewportPointResolver";
import type { FaceDragState } from "./gumballGesturePorts";
import type { ExactNativeBlockPickV2,KernelReadDisplay, KernelViewportBinding, KernelViewportV2Binding } from "./kernelReadDisplay";
import type { Pt } from "../core/geometry/math";
import type { WorldAxis, SketchAxisLock } from "./sketchAxis";
import type { PencilReferenceEdge } from "./sketchPencilReference";
import type { PointerOwner } from "./pointerOwner";
import type { SketchPullHost } from "./sketchPullInput";
import type { SubDCage } from "../core/geometry/subd";
import type { ReferenceImage } from "../core/referenceImage";
import type { MutableRefObject } from "react";
import type * as THREE from "three";
import type { CameraPreset, CurveData, DisplayMode, InteractiveSessionState, ModelingAids, RhinoOptionsState, SnapHit, SubObjectSelection, SubDSelectionMode, SubObjectKind, TriMeshData, ViewportLayout } from "../types/blueprint";
import type { CPlaneState } from "./cplane";
import type { PackedMixedCadHost, MixedCadHostAuthority } from "./packedMixedCadHost";
import type { PackedMixedDxfReceipt } from "../cad/packedMixedDxfReceipt";
import type { PackedCadSnapLifecycle, PackedCadSnapScope } from "./packedCadSnapLifecycle";
import type { PackedViewportCadLease } from "./packedCadViewportProof";
import type { PackedSnapLease } from "./packedEndMidSnap";
import type { PaneRect, SnapCandidate, SnapSegment } from "./osnap";
import type { RhinoGumball } from "./rhinoGumball";
import type { CurveRecord, MeshRecord } from "./materials";
import type { PaneState } from "./cameraController";
import type { FrontHit } from "./frontContextHit";
import type { CadPilotSlot } from "./cadPilotSlot";
import type { InteractionProfile } from "./interactionProfile";
import type { MarqueeState, PhysicalEdgePick } from "./marqueeSelect";
import type { ClippingPlaneConfig, ControlPointHandle } from "./controlPoints";
import type { ClippingSectionState } from "./rhino8";
import type { createViewportSmartTrack } from "./viewportSmartTrack";
import type { SelectionFilterState } from "../components/SelectionFilterBar";
import type { Viewport3DProps } from "../components/Viewport3D";
import type { Dispatch, SetStateAction } from "react";

export type NativeBlockClickV2=Readonly<{view:KernelViewportV2Binding["view"]; pane:CameraPreset; cameraKey:string;
  at:readonly [number,number]; pick:ExactNativeBlockPickV2}>;

export interface DownInfo {
  kernelViewAtDown?:KernelViewportBinding["view"];
  exactViewAtDown?:KernelViewportV2Binding["view"];
  exactComponentAtDown?:KernelViewportV2Binding;
  appearanceCameraKey?: string;
  appearancePaint?: import("./nativePaintGestures").NativePaintAction;
  appearanceSample?: (id:string|null, face?:import("../app/kernelReadProjectionV2").KernelDisplayPickV2) => void;
  interactionProfile: InteractionProfile;
  interactionGeneration:number;
  sessionAtDown: InteractiveSessionState | null;
  button: number;
  navigationDragged: boolean;
  navigationModified?: boolean;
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
  exactComponentDrag?: boolean;
  edgeRecords?: MeshRecord[];
  selectionCtrlKey: boolean;
  startedOnGumball: boolean;
  startedOnGumballRight?: boolean;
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

export type HoverPick = {
  session: InteractiveSessionState | null;
  aids: ModelingAids;
  cplane: CPlaneState;
  cameraKey: string;
  shiftKey: boolean;
  point: [number, number, number];
  snap: SnapHit | null;
  gridAdjusted?: true;
  osnapSuspended?: boolean;
  documentRevision?: number;
  clientX: number;
  clientY: number;
  pane: CameraPreset;
  stepIndex: number;
};

type PointerCallback =
  "onCursorMove" | "onDoubleClickMesh" | "onDoubleClickAnnotation" | "onInteractiveCancel" | "onInteractiveFinish" |
  "onMoveControlPoint" | "onOpenMmbPopup" | "onOpenViewportMenu" | "onPickMixedGroup" | "blueprintPreviewPick" |
  "onRepeatLastCommand" | "onSampleMeshAppearance" | "onPaintNativeAppearance" | "onSelectAnnotation" | "onSelectComponentEdges" |
  "onSelectCurves" | "onSelectLight" | "onSelectMeshes" | "onSelectSubObject" | "onViewportHoverPoint" |
  "onViewportPickPoint" | "onBeginDirectOrdinaryCopy";

/** Stable renderer/model mirrors shared with the pointer domain. Direct writes are limited to gesture state. */
export interface PointerPorts {
  CAD_DISPLAY_PILOT: boolean;
  onOpenGumballMenu?: (position: { x: number; y: number }) => void;
  invalidateDirectAltCopy?: () => void;
  activeGripRef: MutableRefObject<{ targetKind: "curve" | "subd"; targetId: string; pointIndex: number; } | null>;
  activePaneRef: MutableRefObject<CameraPreset>;
  aidsRef: MutableRefObject<ModelingAids>;
  altKeyHeldRef: MutableRefObject<boolean>;
  axisLock: MutableRefObject<SketchAxisLock | null>;
  cadPilotByRenderer: WeakMap<THREE.WebGLRenderer, CadPilotSlot> | undefined;
  callbacksRef: MutableRefObject<Pick<Viewport3DProps, PointerCallback>>;
  canPaintOnlyMarquee: (down: DownInfo) => boolean;
  cancelFaceDrag: () => boolean;
  cancelGumballNumericInput: () => void;
  cancelHandleDrag: () => boolean;
  canvasWrapRef: MutableRefObject<HTMLDivElement | null>;
  clippingPlaneRef: MutableRefObject<ClippingPlaneConfig | undefined>;
  clippingSectionsRef: MutableRefObject<ClippingSectionState[] | undefined>;
  computeMarqueeCurveSelection: (m: MarqueeState, preset: CameraPreset) => string[];
  computeMarqueeSelection: (m: MarqueeState, preset: CameraPreset) => string[];
  computeAssetMarqueeSelection?: (m:MarqueeState,preset:CameraPreset)=>string[];
  onAssetMarquee?: (ids:string[], mode:NonNullable<ReturnType<typeof import("./selectionGesture").selectionMode>>)=>void;
  containerSize: () => { w: number; h: number; };
  contextHitAt: (x: number, y: number, preset: CameraPreset, exactObject?: boolean, readOnly?: ReadonlySet<string>) => FrontHit;
  cplaneRef: MutableRefObject<CPlaneState>;
  ctrlDollyRef: MutableRefObject<{ pane: CameraPreset; lastY: number; pointerId?: number } | null>;
  ctrlKeyHeldRef: MutableRefObject<boolean>;
  curveCoversRectangleRim: (point: Pt, camera: THREE.PerspectiveCamera, width: number, height: number) => boolean;
  curveRecordsRef: MutableRefObject<CurveRecord[]>;
  displayModeRef: MutableRefObject<DisplayMode>;
  downInfoRef: MutableRefObject<DownInfo | null>;
  exactBinding: MutableRefObject<KernelViewportV2Binding | undefined>;
  exactUi: MutableRefObject<Pick<Viewport3DProps, "onExactMarquee" | "exactSelectionV2" | "exactMarqueeSelectionV2"> & { hiddenMeshIds: string[]; hiddenCurveIds: string[] }>;
  finishGripDrag: () => void;
  frontRectangleRegionAt: (clientX: number, clientY: number) => { readonly kind: "bound"; readonly source: TriMeshData; readonly triangle: number; } | { readonly kind: "denied"; } | undefined;
  gripDragRef: MutableRefObject<{ handle: ControlPointHandle; moved?: boolean; pointerStart: THREE.Vector3; gripStart: THREE.Vector3; plane: THREE.Plane; pane: CameraPreset; pointerId: number; } | null>;
  gripHandlesRef: MutableRefObject<ControlPointHandle[]>;
  gumballCopyRef: MutableRefObject<boolean>;
  gumballDraggingRef: MutableRefObject<boolean>;
  gumballRef: MutableRefObject<RhinoGumball | null>;
  hoverGripMeshRef: MutableRefObject<THREE.Mesh | null>;
  interactionProfileRef: MutableRefObject<InteractionProfile>;
  isDomOnlyMarqueeMove: (event: PointerEvent) => boolean;
  isPlainMarqueePointer: (event: PointerEvent) => boolean;
  kernelBinding: MutableRefObject<KernelViewportBinding | undefined>;
  kernelDisplayRef: MutableRefObject<KernelReadDisplay | null>;
  pointerLanguage: MutableRefObject<"en" | "zh-CN">;
  lastCursorRef: MutableRefObject<{ time: number; key: string; }>;
  lastHoverPickRef: MutableRefObject<HoverPick | null>;
  latchFaceCopy: () => boolean;
  layoutRef: MutableRefObject<ViewportLayout>;
  lockedCurveRef: MutableRefObject<string[]>;
  lockedRef: MutableRefObject<string[]>;
  meshesDataRef: MutableRefObject<Map<string, TriMeshData>>;
  modelRayAt: (clientX: number, clientY: number, preset: CameraPreset) => THREE.Raycaster | null;
  nativeSubDRef: MutableRefObject<{ cages: ReadonlyMap<string, SubDCage> | undefined; mode: SubDSelectionMode; postSelect: SubObjectKind | null; }>;
  ndcForClient: (clientX: number, clientY: number, preset: CameraPreset) => THREE.Vector2 | null;
  optionsRef: MutableRefObject<RhinoOptionsState>;
  orbitingRef: MutableRefObject<boolean>;
  packedMixedHeld: MutableRefObject<PackedMixedCadHost | null>;
  packedMixedSource: MutableRefObject<{ receipt: PackedMixedDxfReceipt; read: () => MixedCadHostAuthority | null; } | undefined>;
  packedProofHeld: MutableRefObject<PackedCadSnapLifecycle | null>;
  packedProofRead: MutableRefObject<(() => PackedViewportCadLease | null) | undefined>;
  packedProofScope: MutableRefObject<PackedCadSnapScope>;
  paneAtClient: (clientX: number, clientY: number) => CameraPreset | null;
  paneRectForPreset: (preset: CameraPreset, w: number, h: number) => PaneRect;
  panesRef: MutableRefObject<Map<CameraPreset, PaneState>>;
  passesSelectionFilter: (kind: string, filter: SelectionFilterState | null | undefined) => boolean;
  pencilReference: MutableRefObject<{ edge: PencilReferenceEdge; id: string; pane: CameraPreset; session: InteractiveSessionState; } | null>;
  pickCameraKey: (preset: CameraPreset) => string;
  pickComponentEdges: (m: MarqueeState, preset: CameraPreset) => { physical: PhysicalEdgePick[]; subd: SubObjectSelection[]; };
  pickCurvesRef: MutableRefObject<THREE.Object3D[]>;
  pickGripAt: (clientX: number, clientY: number, preset: CameraPreset) => ControlPointHandle | null;
  pickLightOrAnnotationAt: (clientX: number, clientY: number, preset: CameraPreset) => { lightId: string | null; annotationId: string | null; dotOverlay?: true; };
  pickMeshAndCurveAt: (clientX: number, clientY: number, preset: CameraPreset) => { meshId: string | null; curveId: string | null; meshDistance: number; curveDistance: number; curvePoint?: THREE.Vector3; };
  pickSubObjectAt: (clientX: number, clientY: number, preset: CameraPreset, strict?: boolean) => SubObjectSelection | null;
  pointerOwner: PointerOwner;
  pointsOnRef: MutableRefObject<boolean>;
  previewGroupRef: MutableRefObject<THREE.Group | null>;
  recordsRef: MutableRefObject<MeshRecord[]>;
  referenceInputs: MutableRefObject<{ standaloneScene: readonly TriMeshData[] | undefined; extraCurves: CurveData[]; generatedCurves: CurveData[] | undefined; hiddenCurveIds: string[]; documentRevision: number | undefined; }>;
  refreshGripColors: () => void;
  renderTokenRef: MutableRefObject<object>;
  rendererRef: MutableRefObject<THREE.WebGLRenderer | null>;
  selectionFilterRef: MutableRefObject<SelectionFilterState | undefined>;
  sessionRef: MutableRefObject<InteractiveSessionState | null>;
  setActivePanePreset: (preset: CameraPreset) => void;
  setAxisCue: Dispatch<SetStateAction<WorldAxis | null>>;
  setAxisEndOn: Dispatch<SetStateAction<boolean>>;
  setGumballCopy: (value: boolean) => void;
  setHoverScreen: Dispatch<SetStateAction<{ x: number; y: number; } | null>>;
  setHoverSnap: Dispatch<SetStateAction<SnapHit | null>>;
  setInferredAxis: Dispatch<SetStateAction<WorldAxis | null>>;
  setMarquee: (next: MarqueeState | null, domOnly?: boolean) => void;
  setReferenceCue: Dispatch<SetStateAction<{ kind: "parallel" | "perpendicular"; locked: boolean; } | null>>;
  singlePhysicalEdge: (x: number, y: number, preset: CameraPreset, _wrap: HTMLElement) => PhysicalEdgePick | undefined;
  sketchPullRef: MutableRefObject<SketchPullHost | undefined>;
  smartTrack: ReturnType<typeof createViewportSmartTrack>;
  snapCandidatesRef: MutableRefObject<SnapCandidate[]>;
  snapSegmentsRef: MutableRefObject<SnapSegment[]>;
  subObjectDragRef: MutableRefObject<FaceDragState>;
  syncControlPolygon: (handle: ControlPointHandle, pos: THREE.Vector3) => void;
  tracePlaneRef: MutableRefObject<ReferenceImage["plane"] | undefined>;
  updateControlsEnabled: () => void;
}

export type PointerFlowHost = Pick<PointerPorts,
  "canvasWrapRef" | "sessionRef" | "paneAtClient" | "activePaneRef" | "pickMeshAndCurveAt" |
  "callbacksRef" | "pointerOwner" | "CAD_DISPLAY_PILOT" | "downInfoRef" | "setActivePanePreset" |
  "rendererRef" | "panesRef" | "ctrlDollyRef" | "updateControlsEnabled" | "gumballRef" |
  "setGumballCopy" | "nativeSubDRef" | "pointsOnRef" | "pickGripAt" | "ndcForClient" | "gripDragRef" |
  "activeGripRef" | "hoverGripMeshRef" | "refreshGripColors" | "kernelBinding" | "exactBinding" |
  "recordsRef" | "packedProofScope" | "packedProofRead" | "pickCurvesRef" | "lockedRef" |
  "lockedCurveRef" | "selectionFilterRef" | "renderTokenRef" | "pickCameraKey" | "cadPilotByRenderer" |
  "axisLock" | "referenceInputs" | "modelRayAt" | "curveRecordsRef" | "pencilReference" | "smartTrack" |
  "setHoverSnap" | "interactionProfileRef" | "setReferenceCue" | "aidsRef" | "setAxisEndOn" |
  "setInferredAxis" | "setAxisCue" | "setHoverScreen" | "gumballDraggingRef" | "gripHandlesRef" |
  "syncControlPolygon" | "canPaintOnlyMarquee" | "isPlainMarqueePointer" | "pickLightOrAnnotationAt" |
  "setMarquee" | "isDomOnlyMarqueeMove" | "kernelDisplayRef" | "previewGroupRef" | "layoutRef" |
  "passesSelectionFilter" | "finishGripDrag" | "contextHitAt" | "lastHoverPickRef" | "cplaneRef" |
  "sketchPullRef" | "frontRectangleRegionAt" | "curveCoversRectangleRim" | "pickSubObjectAt" |
  "singlePhysicalEdge" | "pickComponentEdges" | "computeMarqueeSelection" |
  "computeMarqueeCurveSelection" | "computeAssetMarqueeSelection" | "onAssetMarquee" | "containerSize" | "exactUi" | "paneRectForPreset" |
  "cancelHandleDrag" | "cancelFaceDrag" | "altKeyHeldRef" | "latchFaceCopy" | "ctrlKeyHeldRef" |
  "subObjectDragRef" | "gumballCopyRef" | "cancelGumballNumericInput" | "orbitingRef" | "invalidateDirectAltCopy" | "onOpenGumballMenu"
> & ReturnType<typeof createViewportPointResolver>;
