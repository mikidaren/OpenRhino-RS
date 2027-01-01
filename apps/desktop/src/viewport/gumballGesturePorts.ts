import type * as THREE from "three";
import type { Viewport3DProps } from "../components/Viewport3D";
import type {
  CameraPreset, CurveData, GumballTransformDelta, InteractiveSessionState, ModelingAids,
  RhinoOptionsState, SubObjectSelection, TriMeshData,
} from "../types/blueprint";
import type { PushPullEdit } from "../app/rhino/pushPullEdit";
import type { FaceCopyGripLease } from "./faceCopyGrip";
import type { GumballSnapshot, GumballPickRecordLike } from "./gumball";
import type { InteractionProfile } from "./interactionProfile";
import type { KernelReadDisplay, KernelViewportV2Binding } from "./kernelReadDisplay";
import type { PaneRect } from "./osnap";
import type { RhinoGumball, RhinoGumballHandleInfo } from "./rhinoGumball";
import type { SurfaceExtrudeLease } from "./surfaceExtrude";
import type { PaneState } from "./cameraController";

type Live<T> = { current: T };

export interface FaceDragState {
  active: boolean;
  startCentroid: THREE.Vector3;
  distance: number;
  /** Extrude-dot drags feed an explicit distance (the pivot stays put). */
  explicit?: boolean;
  edit?: PushPullEdit;
  moveArrowFace?: SubObjectSelection;
  /** Even a refused copy owns the gesture and cannot become PushPull on release. */
  copy?: { face: SubObjectSelection; lease: FaceCopyGripLease | null };
}

export interface GumballNumericEntry {
  exactExtrusion?:boolean;
  handle: RhinoGumballHandleInfo;
  axisWorld: [number, number, number];
  x: number;
  y: number;
  exactSubGrip?:true;
  exactComponent?:true;
  preview?(text:string):void;
}
type DistanceHud = { distance: number; x: number; y: number; label?: string };

type GestureCallbacks = Pick<Viewport3DProps,
  | "onBeginFaceCopy" | "onBeginPushPull" | "onSubObjectPushPullDrag" | "onBeginBlockGumball"
  | "onGumballTransform" | "onGumballTransformCurves" | "onGumballExtrude" | "onMoveLight" | "onMoveAnnotation"
>;

/** Live scene/editor ports. No rendered props or transient input text are snapshotted here. */
export interface GumballGestureHost {
  pivotRef: Live<THREE.Object3D | null>;
  gumballRef: Live<Pick<RhinoGumball, "dragging" | "cancelDrag"> | null>;
  subObjectDragRef: Live<FaceDragState>;
  subObjectRef: Live<SubObjectSelection | null>;
  meshesDataRef: Live<ReadonlyMap<string, TriMeshData>>;
  curvesDataRef: Live<readonly CurveData[]>;
  recordsRef: Live<readonly GumballPickRecordLike[]>;
  curveRecordsRef: Live<readonly GumballPickRecordLike[]>;
  selectedRef: Live<readonly string[]>;
  lockedRef: Live<readonly string[]>;
  selectedCurveRef: Live<readonly string[]>;
  lockedCurveRef: Live<readonly string[]>;
  selectedLightIdRef: Live<string | null>;
  selectedAnnotationIdRef: Live<string | null>;
  optionsRef: Live<RhinoOptionsState>;
  aidsRef: Live<Pick<ModelingAids, "gumball">>;
  interactionProfileRef: Live<InteractionProfile>;
  sessionRef: Live<InteractiveSessionState | null>;
  callbacksRef: Live<GestureCallbacks>;
  gumballSnapshotRef: Live<GumballSnapshot | null>;
  blockDrags: Live<WeakMap<GumballSnapshot, (delta: GumballTransformDelta) => boolean | undefined>>;
  exactGumballSnapshots: Live<WeakSet<GumballSnapshot>>;
  exactUi: Live<Pick<Viewport3DProps, "exactGumballSelectionV2" | "onBeginExactGumballV2" | "exactSubPickV2" | "exactSubObjectsV2" | "onBeginExactSubGripV2" | "onBeginExactSubTransformV2"> & { exactSubAllPicksV2?: readonly import("../app/kernelReadProjectionV2").KernelDisplayPickV2[]; exactSubFramePlanarV2?: boolean; onExtractExactSubobjectV2?:(pick:import("../app/kernelReadProjectionV2").KernelDisplayPickV2,worldDisplacement:[number,number,number])=>void; onTransformExactSubobjectV2?:(pick:import("../app/kernelReadProjectionV2").KernelDisplayPickV2 | readonly import("../app/kernelReadProjectionV2").KernelDisplayPickV2[],delta:GumballTransformDelta)=>void; onBeginExactExtrudeV2?:(selection:import("../app/exactGumballInteractionV2").ExactGumballSelectionV2,axis:[number,number,number])=>import("../app/exactGumballExtrudeV2").ExactGumballExtrudeGestureV2|undefined;hiddenMeshIds: readonly string[];hiddenCurveIds:readonly string[]; onGumballRefusedV2?: (reason: string) => void }>;
  paintGrip?:(overlay?:import("./exactSubGripDragV2").GripOverlayV2)=>void;
  exactBinding: Live<Pick<KernelViewportV2Binding, "view"> | undefined>;
  kernelDisplayRef: Live<Pick<KernelReadDisplay, "exactGumballTargetsV2" | "isExactVisibleV2"> | null>;
  auxDragRef: Live<{ kind: "light" | "annotation"; id: string; startPos: THREE.Vector3 } | null>;
  gumballCenterDragRef: Live<{ startPos: THREE.Vector3 } | null>;
  customGumballPivotRef: Live<{ ids: string; position: THREE.Vector3 } | null>;
  gumballCopyRef: Live<boolean>;
  gumballDraggingRef: Live<boolean>;
  altKeyHeldRef: Live<boolean>;
  ctrlKeyHeldRef: Live<boolean>;
  staticOrbitKey: Live<object | undefined>;
  surfaceExtrudeLease: Live<SurfaceExtrudeLease | null>;
  gumballNumericRef: Live<GumballNumericEntry | null>;
  gumballNumericInputRef: Live<Pick<HTMLInputElement, "select"> | null>;
  mountRef: Live<HTMLDivElement | null>;
  canvasWrapRef: Live<HTMLDivElement | null>;
  panesRef: Live<ReadonlyMap<CameraPreset, Pick<PaneState, "camera">>>;
  activePaneRef: Live<CameraPreset>;
  paneRectForPreset(preset: CameraPreset, w: number, h: number): PaneRect;
  previewGroupRef: Live<THREE.Group | null>;
  pushPullPreviewRef: Live<THREE.Group | null>;
  subObjectGroupRef: Live<THREE.Group | null>;
  faceMask: Live<{ hide(): void; restore(): void } | null>;
  previewFrame: Live<number | null>;
  setPushPullUi(value: DistanceHud | null): void;
  setGumballCopy(value: boolean): void;
  setGumballDraggingUi(value: boolean): void;
  setExactScaleFeedback(value: null): void;
  setGumballNumeric(entry: GumballNumericEntry | null): void;
  setGumballNumericText(value: string): void;
  revokeCurvePilot(): void;
  updateControlsEnabled(): void;
}
