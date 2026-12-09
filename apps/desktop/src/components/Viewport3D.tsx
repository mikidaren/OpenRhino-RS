import { useEffect, useRef, useState } from "react";
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { TransformControls } from "three/examples/jsm/controls/TransformControls.js";
import { Crosshair, Maximize2, MousePointer2 } from "lucide-react";
import type {
  ArchObjectProps,
  CameraPreset,
  CurveData,
  DisplayMode,
  EvaluationResult,
  GumballMode,
  GumballTransformDelta,
  InteractivePreview,
  InteractiveSessionState,
  ModelingAids,
  RhinoOptionsState,
  SnapHit,
  SubObjectSelection,
  TriMeshData,
  ViewportLayout,
} from "../types/blueprint";
import { DEFAULT_RHINO_OPTIONS, extractCoplanarFaceRegion } from "../rhino/arch";
import {
  CAMERA_PRESETS,
  DISPLAY_MODES,
  FOUR_POS,
  FOUR_PRESETS,
  LIGHT_BACKDROP_MODES,
  PRESET_LABEL,
  disposeObject,
  finiteOr,
  parseColorSafe,
  presetDirection,
  presetUp,
} from "../viewport/constants";
import { buildCPlaneGrid, buildOriginAxes } from "../viewport/grid";
import {
  buildPushPullPreviewGroup,
  buildSubObjectHighlight,
  extractCoplanarFaceRegionFallback,
} from "../viewport/subObject";
import {
  buildSnapCandidates,
  computeInteractivePoint as computeInteractivePointCore,
  findOsnapHit as findOsnapHitCore,
  paneRectForLayout,
  projectToContainer,
} from "../viewport/osnap";
import type { PaneRect, SnapCandidate } from "../viewport/osnap";
import {
  applyGumballDeltaToOriginals,
  buildGumballSnapshot,
  buildGumballTransformDelta,
} from "../viewport/gumball";
import type { GumballSnapshot } from "../viewport/gumball";
import { buildSceneCurve, buildSceneMesh } from "../viewport/materials";
import type { CurveRecord, MeshRecord } from "../viewport/materials";

/* ------------------------------------------------------------------ */
/* Contract props (rhino-ui-contract.md section 6)                     */
/* ------------------------------------------------------------------ */
export interface Viewport3DProps {
  result: EvaluationResult | null;
  extraMeshes?: TriMeshData[];
  extraCurves?: CurveData[];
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
  fitSignal?: number;
  fitSelectedSignal?: number;
  onDisplayModeChange?: (mode: DisplayMode) => void;
  onCameraPresetChange?: (preset: CameraPreset) => void;
  onViewportLayoutChange?: (layout: ViewportLayout) => void;
  onSelectMeshes?: (ids: string[], mode: "replace" | "add" | "toggle" | "remove") => void;
  onSelectCurves?: (ids: string[], mode: "replace" | "add" | "toggle" | "remove") => void;
  onRepeatLastCommand?: () => void;
  onOpenMmbPopup?: (pos: { x: number; y: number }) => void;
  onCursorMove?: (pos: [number, number, number]) => void;
  onGumballTransform?: (ids: string[], delta: GumballTransformDelta) => void;
  onGumballTransformCurves?: (ids: string[], delta: GumballTransformDelta) => void;
  onGumballModeChange?: (mode: GumballMode) => void;
  language?: "en" | "zh-CN";
  interactiveSession?: InteractiveSessionState | null;
  interactivePreview?: InteractivePreview | null;
  onViewportPickPoint?: (point: [number, number, number], snap: SnapHit | null) => void;
  onViewportHoverPoint?: (point: [number, number, number], snap: SnapHit | null) => void;
  onInteractiveFinish?: () => void;
  onInteractiveCancel?: () => void;
  /* Phase 4: architectural props, live Rhino options, sub-objects, capture */
  archPropsMap?: Record<string, ArchObjectProps>;
  options?: RhinoOptionsState;
  subObjectSelection?: SubObjectSelection | null;
  onSelectSubObject?: (sub: SubObjectSelection | null) => void;
  onSubObjectPushPullDrag?: (sub: SubObjectSelection, distance: number, extrudeWalls: boolean) => void;
  captureSignal?: number;
  onCapturedImage?: (dataUrl: string) => void;
}
interface PaneState {
  preset: CameraPreset;
  camera: THREE.PerspectiveCamera | THREE.OrthographicCamera;
  target: THREE.Vector3;
  controls: OrbitControls;
  /** Orthographic frustum height in world units (at zoom 1). */
  viewHeight: number;
}
interface DownInfo {
  button: number;
  startX: number;
  startY: number;
  relX: number;
  relY: number;
  pane: CameraPreset;
  shiftKey: boolean;
  ctrlKey: boolean;
  ctrlShift: boolean;
  startedOnGumball: boolean;
  startedOnMeshId: string | null;
  startedOnCurveId: string | null;
  startedOnEmpty: boolean;
  marquee: boolean;
  interactive: boolean;
}

interface MarqueeState {
  startX: number;
  startY: number;
  curX: number;
  curY: number;
}

/* ================================================================== */
/* Viewport3D                                                          */
/* ================================================================== */
export default function Viewport3D({
  result,
  extraMeshes = [],
  extraCurves = [],
  displayMode,
  cameraPreset,
  viewportLayout,
  hiddenMeshIds = [],
  lockedMeshIds = [],
  selectedMeshIds = [],
  selectedCurveIds = [],
  hiddenCurveIds = [],
  lockedCurveIds = [],
  aids,
  fitSignal = 0,
  fitSelectedSignal = 0,
  onDisplayModeChange,
  onCameraPresetChange,
  onViewportLayoutChange,
  onSelectMeshes,
  onSelectCurves,
  onRepeatLastCommand,
  onOpenMmbPopup,
  onCursorMove,
  onGumballTransform,
  onGumballTransformCurves,
  onGumballModeChange,
  language = "en",
  interactiveSession = null,
  interactivePreview = null,
  onViewportPickPoint,
  onViewportHoverPoint,
  onInteractiveFinish,
  onInteractiveCancel,
  archPropsMap = {},
  options,
  subObjectSelection = null,
  onSelectSubObject,
  onSubObjectPushPullDrag,
  captureSignal = 0,
  onCapturedImage,
}: Viewport3DProps) {
  const mountRef = useRef<HTMLDivElement | null>(null);
  const canvasWrapRef = useRef<HTMLDivElement | null>(null);
  const rendererRef = useRef<THREE.WebGLRenderer | null>(null);
  const sceneRef = useRef<THREE.Scene | null>(null);
  const modelRef = useRef<THREE.Group | null>(null);
  const gridRef = useRef<THREE.Group | null>(null);
  const pivotRef = useRef<THREE.Object3D | null>(null);
  const transformRef = useRef<TransformControls | null>(null);
  const panesRef = useRef<Map<CameraPreset, PaneState>>(new Map());
  const recordsRef = useRef<MeshRecord[]>([]);
  const curveRecordsRef = useRef<CurveRecord[]>([]);
  const pickCurvesRef = useRef<THREE.Object3D[]>([]);
  const ambientRef = useRef<THREE.AmbientLight | null>(null);
  const keyLightRef = useRef<THREE.DirectionalLight | null>(null);
  const syncSizesRef = useRef<(() => void) | null>(null);
  const previewGroupRef = useRef<THREE.Group | null>(null);
  const snapCandidatesRef = useRef<SnapCandidate[]>([]);
  const subObjectGroupRef = useRef<THREE.Group | null>(null);
  const pushPullPreviewRef = useRef<THREE.Group | null>(null);
  const shadowCatcherRef = useRef<THREE.Mesh | null>(null);
  const axesGroupRef = useRef<THREE.Group | null>(null);
  const hemiRef = useRef<THREE.HemisphereLight | null>(null);
  const meshesDataRef = useRef<Map<string, TriMeshData>>(new Map());
  const subObjectDragRef = useRef<{ active: boolean; startCentroid: THREE.Vector3; distance: number }>({
    active: false,
    startCentroid: new THREE.Vector3(),
    distance: 0,
  });
  const prevCaptureSignalRef = useRef(0);

  const [activePane, setActivePane] = useState<CameraPreset>(cameraPreset);
  const [marquee, setMarquee] = useState<MarqueeState | null>(null);
  const [gumballDraggingUi, setGumballDraggingUi] = useState(false);
  const [gumballCopyUi, setGumballCopyUi] = useState(false);
  const [hoverSnap, setHoverSnap] = useState<SnapHit | null>(null);
  const [hoverScreen, setHoverScreen] = useState<{ x: number; y: number } | null>(null);
  const [pushPullUi, setPushPullUi] = useState<{ distance: number; x: number; y: number } | null>(null);

  /* ---- live mirrors read by native handlers / three loop ---- */
  const aidsRef = useRef(aids);
  aidsRef.current = aids;
  const sessionRef = useRef<InteractiveSessionState | null>(interactiveSession ?? null);
  sessionRef.current = interactiveSession ?? null;
  const layoutRef = useRef<ViewportLayout>(viewportLayout);
  layoutRef.current = viewportLayout;
  const cameraPresetRef = useRef<CameraPreset>(cameraPreset);
  cameraPresetRef.current = cameraPreset;
  const selectedRef = useRef<string[]>(selectedMeshIds);
  selectedRef.current = selectedMeshIds;
  const lockedRef = useRef<string[]>(lockedMeshIds);
  lockedRef.current = lockedMeshIds;
  const selectedCurveRef = useRef<string[]>(selectedCurveIds);
  selectedCurveRef.current = selectedCurveIds;
  const lockedCurveRef = useRef<string[]>(lockedCurveIds);
  lockedCurveRef.current = lockedCurveIds;
  const resolvedOptions: RhinoOptionsState = options ?? DEFAULT_RHINO_OPTIONS;
  const optionsRef = useRef<RhinoOptionsState>(resolvedOptions);
  optionsRef.current = resolvedOptions;
  const archPropsMapRef = useRef(archPropsMap);
  archPropsMapRef.current = archPropsMap;
  const subObjectRef = useRef<SubObjectSelection | null>(subObjectSelection ?? null);
  subObjectRef.current = subObjectSelection ?? null;
  const meshesDataLive: TriMeshData[] = [...(result?.meshes ?? []), ...extraMeshes];
  meshesDataRef.current = new Map(meshesDataLive.map((m) => [m.id, m]));
  const callbacksRef = useRef({
    onDisplayModeChange,
    onCameraPresetChange,
    onViewportLayoutChange,
    onSelectMeshes,
    onSelectCurves,
    onRepeatLastCommand,
    onOpenMmbPopup,
    onCursorMove,
    onGumballTransform,
    onGumballTransformCurves,
    onGumballModeChange,
    onViewportPickPoint,
    onViewportHoverPoint,
    onInteractiveFinish,
    onInteractiveCancel,
    onSelectSubObject,
    onSubObjectPushPullDrag,
    onCapturedImage,
  });
  callbacksRef.current = {
    onDisplayModeChange,
    onCameraPresetChange,
    onViewportLayoutChange,
    onSelectMeshes,
    onSelectCurves,
    onRepeatLastCommand,
    onOpenMmbPopup,
    onCursorMove,
    onGumballTransform,
    onGumballTransformCurves,
    onGumballModeChange,
    onViewportPickPoint,
    onViewportHoverPoint,
    onInteractiveFinish,
    onInteractiveCancel,
    onSelectSubObject,
    onSubObjectPushPullDrag,
    onCapturedImage,
  };

  const activePaneRef = useRef<CameraPreset>(cameraPreset);
  const downInfoRef = useRef<DownInfo | null>(null);
  const ctrlDollyRef = useRef<{ pane: CameraPreset; lastY: number } | null>(null);
  const gumballDraggingRef = useRef(false);
  const gumballCopyRef = useRef(false);
  const ctrlKeyHeldRef = useRef(false);
  const lastComputedPickRef = useRef<{
    point: [number, number, number];
    snap: SnapHit | null;
    clientX: number;
    clientY: number;
    pane: CameraPreset;
    stepIndex: number;
  } | null>(null);
  /* Worker-spec alias: both names point at the same cached hover pick. */
  const lastHoverPickRef = lastComputedPickRef;
  const gumballSnapshotRef = useRef<GumballSnapshot | null>(null);

  function setGumballCopy(value: boolean) {
    gumballCopyRef.current = value;
    setGumballCopyUi(value);
  }
  const signatureRef = useRef<string>("");
  const lastCursorRef = useRef<{ time: number; key: string }>({ time: 0, key: "" });
  const prevFitSignalRef = useRef(0);
  const prevFitSelectedSignalRef = useRef(0);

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
    if (pane.width === 0 || pane.height === 0) return null;
    const x = clientX - rect.left - pane.left;
    const y = clientY - rect.top - pane.top;
    return new THREE.Vector2((x / pane.width) * 2 - 1, -(y / pane.height) * 2 + 1);
  }

  function applyOrthoFrustum(pane: PaneState, aspect: number, resetZoom = false) {
    if (!(pane.camera instanceof THREE.OrthographicCamera)) return;
    const a = Math.max(aspect, 0.0001);
    const halfH = pane.viewHeight / 2;
    const halfW = halfH * a;
    pane.camera.left = -halfW;
    pane.camera.right = halfW;
    pane.camera.top = halfH;
    pane.camera.bottom = -halfH;
    if (resetZoom) pane.camera.zoom = 1;
    pane.camera.updateProjectionMatrix();
  }

  function syncCameraSizes() {
    const { w, h } = containerSize();
    panesRef.current.forEach((pane) => {
      const rect = paneRectForPreset(pane.preset, w, h);
      const aspect = rect.width / Math.max(1, rect.height);
      if (pane.camera instanceof THREE.PerspectiveCamera) {
        pane.camera.aspect = aspect;
        pane.camera.updateProjectionMatrix();
      } else {
        applyOrthoFrustum(pane, aspect);
      }
    });
  }

  /* ---------------------------------------------------------------- */
  /* Controls enable / active pane routing                             */
  /* ---------------------------------------------------------------- */
  function updateControlsEnabled() {
    const busy = gumballDraggingRef.current || ctrlDollyRef.current !== null;
    panesRef.current.forEach((pane) => {
      pane.controls.enabled = !busy && pane.preset === activePaneRef.current;
    });
  }

  function setActivePanePreset(preset: CameraPreset) {
    activePaneRef.current = preset;
    setActivePane((prev) => (prev === preset ? prev : preset));
    const pane = panesRef.current.get(preset);
    const tc = transformRef.current;
    if (tc && pane && !gumballDraggingRef.current) {
      tc.camera = pane.camera;
    }
    updateControlsEnabled();
  }

  /* ---------------------------------------------------------------- */
  /* Fitting (ZoomExtents / ZoomSelected)                              */
  /* ---------------------------------------------------------------- */
  function computeModelBox(): THREE.Box3 | null {
    const model = modelRef.current;
    if (!model || model.children.length === 0) return null;
    const box = new THREE.Box3().setFromObject(model);
    return box.isEmpty() ? null : box;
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

  function fitPaneToBox(pane: PaneState, box: THREE.Box3, usePresetDir: boolean) {
    const camera = pane.camera;
    let dir: THREE.Vector3;
    if (usePresetDir) {
      dir = presetDirection(pane.preset);
      camera.up.copy(presetUp(pane.preset));
    } else {
      const cur = camera.position.clone().sub(pane.target);
      dir = cur.lengthSq() > 0.0001 ? cur.normalize() : presetDirection(pane.preset);
    }
    const center = box.getCenter(new THREE.Vector3());
    const sphere = box.getBoundingSphere(new THREE.Sphere());
    const radius = Math.max(sphere.radius, 1);
    pane.target.copy(center);

    if (camera instanceof THREE.PerspectiveCamera) {
      const aspect = camera.aspect > 0 ? camera.aspect : 1;
      const halfV = THREE.MathUtils.degToRad(camera.fov) / 2;
      const halfH = Math.atan(Math.tan(halfV) * aspect);
      const halfEff = Math.min(halfV, halfH);
      const dist = Math.max((radius / Math.sin(halfEff)) * 1.08, 18);
      camera.position.copy(center).addScaledVector(dir, dist);
    } else {
      const { w, h } = containerSize();
      const rect = paneRectForPreset(pane.preset, w, h);
      const aspect = rect.width / Math.max(1, rect.height);
      const halfH = Math.max(radius, radius / Math.max(aspect, 0.0001)) * 1.08;
      pane.viewHeight = Math.max(halfH * 2, 2);
      const dist = Math.max(250, radius * 4 + 50);
      camera.position.copy(center).addScaledVector(dir, dist);
      applyOrthoFrustum(pane, aspect, true);
    }
    camera.lookAt(center);
    pane.controls.target.copy(center);
    pane.controls.update();
  }

  function fitPanes(box: THREE.Box3 | null, usePresetDir: boolean) {
    if (!box) return;
    const presets =
      layoutRef.current === "4view" ? FOUR_PRESETS : [cameraPresetRef.current];
    for (const preset of presets) {
      const pane = panesRef.current.get(preset);
      if (pane) fitPaneToBox(pane, box, usePresetDir);
    }
  }

  function fitAllPanes(usePresetDir: boolean) {
    fitPanes(computeModelBox(), usePresetDir);
  }

  function fitSelectedPanes() {
    fitPanes(computeSelectedBox() ?? computeModelBox(), false);
  }

  /* ---------------------------------------------------------------- */
  /* Picking, marquee, cursor raycast                                  */
  /* ---------------------------------------------------------------- */
  function pickMeshAndCurveAt(
    clientX: number,
    clientY: number,
    preset: CameraPreset,
  ): { meshId: string | null; curveId: string | null; meshDistance: number; curveDistance: number } {
    const none = { meshId: null, curveId: null, meshDistance: Infinity, curveDistance: Infinity };
    const pane = panesRef.current.get(preset);
    if (!pane) return none;
    const ndc = ndcForClient(clientX, clientY, preset);
    if (!ndc) return none;
    pane.camera.updateMatrixWorld();
    pane.camera.updateProjectionMatrix();
    const locked = new Set(lockedRef.current);
    const lockedCurves = new Set(lockedCurveRef.current);
    const ray = new THREE.Raycaster();
    const camDist = pane.camera.position.distanceTo(pane.target);
    ray.params.Line.threshold = Math.max(0.3, camDist * 0.018);
    ray.setFromCamera(ndc, pane.camera);

    let meshId: string | null = null;
    let meshDistance = Infinity;
    const objects = recordsRef.current
      .filter((r) => !locked.has(r.id))
      .map((r) => r.object);
    if (objects.length > 0) {
      const hits = ray.intersectObjects(objects, false);
      for (const hit of hits) {
        const id = hit.object.userData.meshId as string | undefined;
        if (id && !locked.has(id)) {
          meshId = id;
          meshDistance = hit.distance;
          break;
        }
      }
    }

    let curveId: string | null = null;
    let curveDistance = Infinity;
    const curves = pickCurvesRef.current.filter(
      (obj) => !lockedCurves.has(obj.userData.curveId as string),
    );
    if (curves.length > 0) {
      const hits = ray.intersectObjects(curves, false);
      for (const hit of hits) {
        const id = hit.object.userData.curveId as string | undefined;
        if (id && !lockedCurves.has(id)) {
          curveId = id;
          curveDistance = hit.distance;
          break;
        }
      }
    }
    return { meshId, curveId, meshDistance, curveDistance };
  }

  function pickAt(clientX: number, clientY: number, preset: CameraPreset): string | null {
    return pickMeshAndCurveAt(clientX, clientY, preset).meshId;
  }

  function pickCurveAt(clientX: number, clientY: number, preset: CameraPreset): string | null {
    return pickMeshAndCurveAt(clientX, clientY, preset).curveId;
  }

  /* Ctrl+Shift+Click: raycast -> hit.faceIndex -> coplanar face region. */
  function pickSubObjectAt(clientX: number, clientY: number, preset: CameraPreset): SubObjectSelection | null {
    const pane = panesRef.current.get(preset);
    if (!pane) return null;
    const ndc = ndcForClient(clientX, clientY, preset);
    if (!ndc) return null;
    const locked = new Set(lockedRef.current);
    const objects = recordsRef.current.filter((r) => !locked.has(r.id)).map((r) => r.object);
    if (objects.length === 0) return null;
    const ray = new THREE.Raycaster();
    ray.setFromCamera(ndc, pane.camera);
    const hits = ray.intersectObjects(objects, false);
    for (const hit of hits) {
      const meshId = hit.object.userData.meshId as string | undefined;
      if (!meshId || locked.has(meshId)) continue;
      const mesh = meshesDataRef.current.get(meshId);
      if (!mesh) continue;
      const faceIndex = typeof hit.faceIndex === "number" ? hit.faceIndex : 0;
      let sub: SubObjectSelection | null = null;
      try {
        sub = extractCoplanarFaceRegion(mesh, faceIndex ?? 0);
      } catch {
        sub = null;
      }
      if (!sub) sub = extractCoplanarFaceRegionFallback(mesh, faceIndex ?? 0);
      if (sub) return sub;
    }
    return null;
  }
  function computeMarqueeSelection(m: MarqueeState, preset: CameraPreset): string[] {
    const pane = panesRef.current.get(preset);
    if (!pane) return [];
    const { w, h } = containerSize();
    const rect = paneRectForPreset(preset, w, h);
    const left = Math.min(m.startX, m.curX);
    const right = Math.max(m.startX, m.curX);
    const top = Math.min(m.startY, m.curY);
    const bottom = Math.max(m.startY, m.curY);
    const windowSelect = m.curX >= m.startX; /* left -> right */
    const locked = new Set(lockedRef.current);
    const ids: string[] = [];

    for (const rec of recordsRef.current) {
      if (locked.has(rec.id)) continue;
      rec.object.updateWorldMatrix(true, false);
      const min = rec.box.min;
      const max = rec.box.max;
      const corners: THREE.Vector3[] = [];
      for (const cx of [min.x, max.x])
        for (const cy of [min.y, max.y])
          for (const cz of [min.z, max.z])
            corners.push(new THREE.Vector3(cx, cy, cz).applyMatrix4(rec.object.matrixWorld));
      const projected: { x: number; y: number }[] = [];
      let behind = false;
      for (const c of corners) {
        const p = projectToContainer(c, pane.camera, rect);
        if (!p) behind = true;
        else projected.push(p);
      }
      if (projected.length === 0) continue;
      if (windowSelect) {
        /* Window: ALL 8 projected bbox corners must lie inside. */
        if (behind) continue;
        const allInside = projected.every(
          (p) => p.x >= left && p.x <= right && p.y >= top && p.y <= bottom,
        );
        if (allInside) ids.push(rec.id);
      } else {
        /* Crossing: projected bbox intersects the rectangle. */
        let minX = Infinity;
        let maxX = -Infinity;
        let minY = Infinity;
        let maxY = -Infinity;
        for (const p of projected) {
          if (p.x < minX) minX = p.x;
          if (p.x > maxX) maxX = p.x;
          if (p.y < minY) minY = p.y;
          if (p.y > maxY) maxY = p.y;
        }
        if (minX <= right && maxX >= left && minY <= bottom && maxY >= top) ids.push(rec.id);
      }
    }
    return ids;
  }

  function computeMarqueeCurveSelection(m: MarqueeState, preset: CameraPreset): string[] {
    const pane = panesRef.current.get(preset);
    if (!pane) return [];
    const { w, h } = containerSize();
    const rect = paneRectForPreset(preset, w, h);
    const left = Math.min(m.startX, m.curX);
    const right = Math.max(m.startX, m.curX);
    const top = Math.min(m.startY, m.curY);
    const bottom = Math.max(m.startY, m.curY);
    const windowSelect = m.curX >= m.startX; /* left -> right */
    const lockedCurves = new Set(lockedCurveRef.current);
    const ids: string[] = [];

    for (const rec of curveRecordsRef.current) {
      if (lockedCurves.has(rec.id)) continue;
      rec.object.updateWorldMatrix(true, false);
      const projected: { x: number; y: number }[] = [];
      let behind = false;
      for (const p of rec.points) {
        const world = new THREE.Vector3(p[0], p[1], p[2]).applyMatrix4(rec.object.matrixWorld);
        const sp = projectToContainer(world, pane.camera, rect);
        if (!sp) behind = true;
        else projected.push(sp);
      }
      if (projected.length === 0) continue;
      if (windowSelect) {
        /* Window: ALL projected curve vertices must lie inside. */
        if (behind) continue;
        if (projected.every((p) => p.x >= left && p.x <= right && p.y >= top && p.y <= bottom)) {
          ids.push(rec.id);
        }
      } else {
        /* Crossing: any projected curve vertex inside the rectangle. */
        if (projected.some((p) => p.x >= left && p.x <= right && p.y >= top && p.y <= bottom)) {
          ids.push(rec.id);
        }
      }
    }
    return ids;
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
    const plane = new THREE.Plane(new THREE.Vector3(0, 0, 1), 0); /* CPlane z = 0 */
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
  function findOsnapHit(clientX: number, clientY: number, preset: CameraPreset): SnapHit | null {
    return findOsnapHitCore(clientX, clientY, preset, {
      aids: aidsRef.current,
      options: optionsRef.current,
      layout: layoutRef.current,
      panes: panesRef.current,
      canvasWrapEl: canvasWrapRef.current,
      snapCandidates: snapCandidatesRef.current,
    });
  }

  function computeInteractivePoint(
    clientX: number,
    clientY: number,
    preset: CameraPreset,
    shiftKey: boolean,
  ): { point: [number, number, number]; snap: SnapHit | null } | null {
    return computeInteractivePointCore(clientX, clientY, preset, shiftKey, {
      session: sessionRef.current,
      panes: panesRef.current,
      aids: aidsRef.current,
      options: optionsRef.current,
      layout: layoutRef.current,
      canvasWrapEl: canvasWrapRef.current,
      ndcForClient,
      findOsnapHit,
    });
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
        color: snap ? 0xffd84d : 0x5eead4,
        transparent: true,
        opacity: 0.98,
        depthTest: false,
      }),
    );
    dot.name = "pick_point_dot";
    dot.position.copy(pointVec);
    dot.renderOrder = 20;
    group.add(dot);

    if (Math.abs(pointVec.z) > 1e-4) {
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
    computed: { point: [number, number, number]; snap: SnapHit | null },
    clientX: number,
    clientY: number,
    preset: CameraPreset,
  ) {
    const entry = {
      point: [computed.point[0], computed.point[1], computed.point[2]] as [number, number, number],
      snap: computed.snap,
      clientX,
      clientY,
      pane: preset,
      stepIndex: sessionRef.current?.stepIndex ?? -1,
    };
    lastHoverPickRef.current = entry;
    lastComputedPickRef.current = entry;
    renderPickMarker(entry.point, entry.snap, preset);
  }
  /* ---------------------------------------------------------------- */
  /* Gumball live preview + delta                                      */
  /* ---------------------------------------------------------------- */
  function applySubObjectPushPullPreview() {
    const pivot = pivotRef.current;
    const sub = subObjectRef.current;
    const group = pushPullPreviewRef.current;
    if (!pivot || !sub || !group) return;
    const mesh = meshesDataRef.current.get(sub.meshId);
    if (!mesh) return;
    pivot.updateMatrixWorld(true);
    const normal = new THREE.Vector3(...sub.normal);
    if (normal.lengthSq() < 1e-14) normal.set(0, 0, 1);
    normal.normalize();
    const displacement = pivot.position.clone().sub(subObjectDragRef.current.startCentroid);
    const distance = displacement.dot(normal);
    subObjectDragRef.current.distance = distance;
    while (group.children.length > 0) {
      const child = group.children[0];
      group.remove(child);
      disposeObject(child);
    }
    if (Math.abs(distance) > 1e-6) {
      group.add(
        buildPushPullPreviewGroup(
          mesh,
          sub,
          distance,
          parseColorSafe(optionsRef.current?.appearance.subObjectColor, 0xffae00),
          normal,
        ),
      );
    }
    /* Floating distance pill position (project centroid + normal*distance). */
    const pane = panesRef.current.get(activePaneRef.current);
    const wrapEl = canvasWrapRef.current;
    if (pane && wrapEl) {
      const rect = paneRectForPreset(activePaneRef.current, wrapEl.clientWidth || 1, wrapEl.clientHeight || 1);
      const anchor = new THREE.Vector3(...sub.centroid).addScaledVector(normal, distance);
      const screen = projectToContainer(anchor, pane.camera, rect);
      if (screen) setPushPullUi({ distance, x: screen.x, y: screen.y });
      else setPushPullUi({ distance, x: 24, y: 24 });
    } else {
      setPushPullUi({ distance, x: 24, y: 24 });
    }
  }

  function clearPushPullPreview() {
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
  function applyGumballPreview() {
    if (subObjectDragRef.current.active) {
      applySubObjectPushPullPreview();
      return;
    }
    const snap = gumballSnapshotRef.current;
    const pivot = pivotRef.current;
    if (!snap || !pivot) return;
    applyGumballDeltaToOriginals(pivot, snap);
  }
  function startGumballDrag() {
    const pivot = pivotRef.current;
    if (!pivot || gumballSnapshotRef.current || sessionRef.current) return;
    /* Sub-object PushPull takes precedence over whole-object Gumball. */
    const sub0 = subObjectRef.current;
    if (sub0 && aidsRef.current.gumball && !sessionRef.current) {
      subObjectDragRef.current = {
        active: true,
        startCentroid: new THREE.Vector3(...sub0.centroid),
        distance: 0,
      };
      gumballDraggingRef.current = true;
      setGumballDraggingUi(true);
      updateControlsEnabled();
      applySubObjectPushPullPreview();
      return;
    }
    const locked = new Set(lockedRef.current);
    const selected = new Set(selectedRef.current);
    const picked = recordsRef.current.filter((r) => selected.has(r.id) && !locked.has(r.id));
    const lockedCurves = new Set(lockedCurveRef.current);
    const selectedCurves = new Set(selectedCurveRef.current);
    const pickedCurves = curveRecordsRef.current.filter(
      (r) => selectedCurves.has(r.id) && !lockedCurves.has(r.id),
    );
    if (picked.length === 0 && pickedCurves.length === 0) return;
    gumballSnapshotRef.current = buildGumballSnapshot({
      mode: aidsRef.current.gumballMode,
      pivot,
      pickedMeshes: picked,
      pickedCurves,
    });
    gumballDraggingRef.current = true;
    /* Ctrl already held on pointer-down starts this drag in Copy mode. */
    setGumballCopy(ctrlKeyHeldRef.current || Boolean(downInfoRef.current?.ctrlKey));
    setGumballDraggingUi(true);
    updateControlsEnabled(); /* suppress camera orbit while dragging */
  }
  function finishGumballDrag() {
    /* Sub-object PushPull commit */
    if (subObjectDragRef.current.active) {
      const sub = subObjectRef.current;
      const pivot = pivotRef.current;
      const distance = subObjectDragRef.current.distance;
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
      if (sub && Math.abs(distance) > 1e-3) {
        const extrudeWalls = (optionsRef.current?.modelingAids.pushPullMode ?? "extrude") === "extrude";
        callbacksRef.current.onSubObjectPushPullDrag?.(sub, distance, extrudeWalls);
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
    applyGumballDeltaToOriginals(pivot, snap);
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
    renderer.setSize(mount.clientWidth || 1, mount.clientHeight || 1);
    renderer.outputColorSpace = THREE.SRGBColorSpace;
    renderer.shadowMap.enabled = true;
    renderer.shadowMap.type = THREE.PCFSoftShadowMap;
    mount.appendChild(renderer.domElement);
    renderer.domElement.style.display = "block";
    rendererRef.current = renderer;

    const scene = new THREE.Scene();
    scene.background = new THREE.Color(0x191c22);
    sceneRef.current = scene;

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
    const gridGroup = buildCPlaneGrid(initialOpts?.grid, false);
    gridGroup.visible = aidsRef.current.showGrid && (initialOpts?.grid.showGrid ?? true);
    scene.add(gridGroup);
    gridRef.current = gridGroup;

    /* XYZ axes: red X, green Y, blue Z (visibility follows options.grid.showAxes) */
    const axesGroup = buildOriginAxes();
    axesGroup.visible = initialOpts?.grid.showAxes ?? true;
    scene.add(axesGroup);
    axesGroupRef.current = axesGroup;

    /* Ground shadow-catcher (Rendered/Arctic architectural sun shadows on site) */
    const shadowCatcher = new THREE.Mesh(
      new THREE.PlaneGeometry(600, 600),
      new THREE.ShadowMaterial({ opacity: 0.26 }),
    );
    shadowCatcher.name = "GroundShadowCatcher";
    shadowCatcher.position.z = -0.01;
    shadowCatcher.receiveShadow = true;
    shadowCatcher.visible = false;
    scene.add(shadowCatcher);
    shadowCatcherRef.current = shadowCatcher;

    /* Sub-object highlight + live PushPull prism groups */
    const subObjectGroup = new THREE.Group();
    subObjectGroup.name = "RhinoSubObjectHighlight";
    scene.add(subObjectGroup);
    subObjectGroupRef.current = subObjectGroup;
    const pushPullGroup = new THREE.Group();
    pushPullGroup.name = "RhinoPushPullPreview";
    scene.add(pushPullGroup);
    pushPullPreviewRef.current = pushPullGroup;

    const model = new THREE.Group();
    model.name = "OpenRhinoModel";
    scene.add(model);
    modelRef.current = model;

    /* Live rubber-band preview group for interactive commands. */
    const previewGroup = new THREE.Group();
    previewGroup.name = "RhinoInteractivePreview";
    scene.add(previewGroup);
    previewGroupRef.current = previewGroup;

    /* Gumball pivot: TransformControls manipulates this identity object. */
    const pivot = new THREE.Object3D();
    pivot.name = "RhinoGumballPivot";
    scene.add(pivot);
    pivotRef.current = pivot;

    /* --- one camera + OrbitControls per preset --- */
    const panes = new Map<CameraPreset, PaneState>();
    const startCenter = new THREE.Vector3(0, 0, 10);
    const startAspect = (mount.clientWidth || 1) / Math.max(1, mount.clientHeight || 1);
    for (const preset of CAMERA_PRESETS.map((p) => p.id)) {
      let camera: THREE.PerspectiveCamera | THREE.OrthographicCamera;
      if (preset === "perspective") {
        camera = new THREE.PerspectiveCamera(45, startAspect, 0.1, 5000);
      } else {
        camera = new THREE.OrthographicCamera(-50 * startAspect, 50 * startAspect, 50, -50, 0.1, 5000);
      }
      camera.up.copy(presetUp(preset));
      const dist = preset === "perspective" ? 95 : 250;
      camera.position.copy(startCenter).addScaledVector(presetDirection(preset), dist);
      camera.lookAt(startCenter);

      const target = startCenter.clone();
      const controls = new OrbitControls(camera, renderer.domElement);
      controls.target = target;
      controls.enableDamping = true;
      controls.dampingFactor = 0.09;
      controls.screenSpacePanning = true;
      controls.rotateSpeed = 0.85;
      controls.panSpeed = 0.9;
      controls.zoomSpeed = 0.9;
      controls.minDistance = 0.5;
      controls.maxDistance = 2000;
      if (camera instanceof THREE.OrthographicCamera) {
        controls.minZoom = 0.02;
        controls.maxZoom = 200;
      }
      /* Left button is reserved for picking / marquee / gumball;
         Middle drag pans. Right button follows the Rhino rule and
         OrbitControls itself swaps rotate<->pan when Shift is held:
         perspective RMB = ROTATE (Shift = PAN),
         parallel panes  RMB = PAN    (Shift = ROTATE).
         Ctrl+RMB dolly is intercepted manually below. */
      controls.mouseButtons = {
        LEFT: null,
        MIDDLE: THREE.MOUSE.PAN,
        RIGHT: preset === "perspective" ? THREE.MOUSE.ROTATE : THREE.MOUSE.PAN,
      };
      controls.touches = { ONE: THREE.TOUCH.ROTATE, TWO: THREE.TOUCH.DOLLY_PAN };
      controls.enabled = false;
      panes.set(preset, { preset, camera, target, controls, viewHeight: 100 });
    }
    panesRef.current = panes;
    syncSizesRef.current = syncCameraSizes;

    /* --- Rhino Gumball (TransformControls, r170 helper pattern) --- */
    const activeInitial = panes.get(activePaneRef.current) ?? panes.get("perspective");
    const transformControls = new TransformControls(
      activeInitial ? activeInitial.camera : new THREE.PerspectiveCamera(),
      renderer.domElement,
    );
    transformControls.setSize(0.9);
    transformControls.enabled = false;
    const helper = transformControls.getHelper();
    scene.add(helper);
    transformRef.current = transformControls;

    transformControls.addEventListener("dragging-changed", (event) => {
      if (event.value === true) {
        startGumballDrag();
      } else {
        finishGumballDrag();
      }
    });
    transformControls.addEventListener("objectChange", () => {
      if (gumballDraggingRef.current) applyGumballPreview();
    });

    syncCameraSizes();
    updateControlsEnabled();

    const resize = () => {
      const w = mount.clientWidth || 1;
      const h = mount.clientHeight || 1;
      renderer.setSize(w, h);
      syncCameraSizes();
    };
    const ro = new ResizeObserver(resize);
    ro.observe(mount);
    resize();

    /* --- render loop: ONE renderer, scissor-tested panes --- */
    let raf = 0;
    const loop = () => {
      raf = requestAnimationFrame(loop);
      const w = mount.clientWidth || 1;
      const h = mount.clientHeight || 1;
      const active = panes.get(activePaneRef.current);
      if (active && !gumballDraggingRef.current) active.controls.update();

      if (layoutRef.current !== "4view") {
        const pane = panes.get(cameraPresetRef.current) ?? active;
        if (!pane) return;
        renderer.setScissorTest(false);
        renderer.setViewport(0, 0, w, h);
        renderer.render(scene, pane.camera);
      } else {
        renderer.setScissorTest(true);
        for (const preset of FOUR_PRESETS) {
          const pane = panes.get(preset);
          if (!pane) continue;
          const rect = paneRectForPreset(preset, w, h);
          const yBottom = h - (rect.top + rect.height); /* WebGL origin is bottom-left */
          renderer.setViewport(rect.left, yBottom, rect.width, rect.height);
          renderer.setScissor(rect.left, yBottom, rect.width, rect.height);
          renderer.render(scene, pane.camera);
        }
        renderer.setScissorTest(false);
      }
    };
    loop();

    return () => {
      cancelAnimationFrame(raf);
      ro.disconnect();
      panes.forEach((p) => p.controls.dispose());
      panes.clear();
      panesRef.current = new Map();
      transformControls.detach();
      transformControls.dispose();
      scene.remove(helper);
      disposeObject(helper);
      disposeObject(model);
      disposeObject(previewGroup);
      disposeObject(gridGroup);
      disposeObject(axesGroup);
      disposeObject(subObjectGroup);
      disposeObject(pushPullGroup);
      disposeObject(shadowCatcher);
      scene.traverse((obj) => {
        const m = obj as THREE.Mesh;
        if (m.geometry) m.geometry.dispose();
      });
      renderer.dispose();
      if (renderer.domElement.parentElement === mount) {
        mount.removeChild(renderer.domElement);
      }
      rendererRef.current = null;
      sceneRef.current = null;
      modelRef.current = null;
      previewGroupRef.current = null;
      gridRef.current = null;
      axesGroupRef.current = null;
      shadowCatcherRef.current = null;
      subObjectGroupRef.current = null;
      pushPullPreviewRef.current = null;
      hemiRef.current = null;
      pivotRef.current = null;
      transformRef.current = null;
      ambientRef.current = null;
      keyLightRef.current = null;
      syncSizesRef.current = null;
      recordsRef.current = [];
      curveRecordsRef.current = [];
      pickCurvesRef.current = [];
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  /* ================================================================== */
  /* Rebuild model geometry on data / display / selection changes       */
  /* ================================================================== */
  useEffect(() => {
    const model = modelRef.current;
    if (!model) return;
    const hidden = new Set(hiddenMeshIds);
    const locked = new Set(lockedMeshIds);
    const selected = new Set(selectedMeshIds);
    const hiddenCurves = new Set(hiddenCurveIds);
    const lockedCurves = new Set(lockedCurveIds);
    const selectedCurves = new Set(selectedCurveIds);

    while (model.children.length > 0) {
      const child = model.children[0];
      model.remove(child);
      disposeObject(child);
    }
    const records: MeshRecord[] = [];
    const curveRecords: CurveRecord[] = [];
    const pickCurves: THREE.Object3D[] = [];

    const meshes: TriMeshData[] = [...(result?.meshes ?? []), ...extraMeshes];
    const curves: CurveData[] = [...(result?.curves ?? []), ...extraCurves];
    meshes.forEach((mesh, meshIndex) => {
      if (hidden.has(mesh.id)) return;
      records.push(
        buildSceneMesh({
          model,
          mesh,
          meshIndex,
          displayMode,
          isLocked: locked.has(mesh.id),
          isSelected: selected.has(mesh.id) && !locked.has(mesh.id),
          archProps: archPropsMapRef.current?.[mesh.id],
          displayOverrides: optionsRef.current?.displayOverrides,
        }),
      );
    });

    curves.forEach((curve, ci) => {
      if (!curve.points || curve.points.length < 2) return;
      const curveId = curve.id || "curve_" + ci;
      if (hiddenCurves.has(curveId)) return;
      const isLockedCurve = lockedCurves.has(curveId);
      const record = buildSceneCurve({
        model,
        curve,
        curveIndex: ci,
        isLockedCurve,
        isSelectedCurve: selectedCurves.has(curveId) && !isLockedCurve,
      });
      if (!record) return;
      curveRecords.push(record);
      if (!isLockedCurve) pickCurves.push(record.object);
    });

    recordsRef.current = records;
    curveRecordsRef.current = curveRecords;
    pickCurvesRef.current = pickCurves;

    /* Auto-fit only when the object set itself changes,
       not on every selection / display tick. */
    const signature =
      meshes.map((m) => m.id).join("|") +
      `#${curves.map((c, idx) => c.id || "curve_" + idx).join("|")}${extraMeshes.length}${extraCurves.length}`;
    if (signature !== signatureRef.current) {
      const first = signatureRef.current === "";
      signatureRef.current = signature;
      if (meshes.length > 0 || curves.length > 0) {
        requestAnimationFrame(() => fitAllPanes(first));
      }
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [
    result,
    extraMeshes,
    extraCurves,
    displayMode,
    hiddenMeshIds,
    lockedMeshIds,
    selectedMeshIds,
    hiddenCurveIds,
    lockedCurveIds,
    selectedCurveIds,
    archPropsMap,
    options?.displayOverrides.showEdges,
    options?.displayOverrides.edgeOpacity,
    options?.displayOverrides.technicalBgColor,
    options?.displayOverrides.penPaperColor,
  ]);

  /* Osnap candidates: rebuilt whenever the scene geometry changes. */
  useEffect(() => {
    const meshes: TriMeshData[] = [...(result?.meshes ?? []), ...extraMeshes];
    const curves: CurveData[] = [...(result?.curves ?? []), ...extraCurves];
    snapCandidatesRef.current = buildSnapCandidates(
      meshes,
      curves,
      new Set(hiddenMeshIds),
      new Set(hiddenCurveIds),
    );
  }, [result, extraMeshes, extraCurves, hiddenMeshIds, hiddenCurveIds]);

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
        color: 0x38bdf8,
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
      const guideColor = guide.color ? new THREE.Color(guide.color) : new THREE.Color(0xf5b93d);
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
  }, [interactivePreview]);

  /* Live RhinoOptionsState: dynamic grid rebuild from options.grid */
  const gridCount = resolvedOptions.grid?.count;
  const gridMinorSpacing = resolvedOptions.grid?.minorSpacing;
  const gridMajorEvery = resolvedOptions.grid?.majorEvery;
  const gridShowAxes = resolvedOptions.grid?.showAxes;
  const gridShowGrid = resolvedOptions.grid?.showGrid;
  useEffect(() => {
    const grid = gridRef.current;
    if (!grid || !grid.parent) return;
    const light = LIGHT_BACKDROP_MODES.has(displayMode);
    const rebuilt = buildCPlaneGrid(optionsRef.current?.grid, light);
    rebuilt.visible = aidsRef.current.showGrid && (gridShowGrid ?? true);
    const parent = grid.parent;
    parent.remove(grid);
    disposeObject(grid);
    parent.add(rebuilt);
    gridRef.current = rebuilt;
    if (axesGroupRef.current) axesGroupRef.current.visible = gridShowAxes ?? true;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [gridCount, gridMinorSpacing, gridMajorEvery, gridShowGrid, gridShowAxes, aids.showGrid, displayMode]);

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
  const techBgOpt = resolvedOptions.displayOverrides?.technicalBgColor;
  const penPaperOpt = resolvedOptions.displayOverrides?.penPaperColor;
  useEffect(() => {
    const renderer = rendererRef.current;
    const scene = sceneRef.current;
    const opts = optionsRef.current;
    const isRendered = displayMode === "rendered";
    const isArctic = displayMode === "arctic";
    const isShadowMode = isRendered || isArctic;
    const shadowsEnabled = shadowsEnabledOpt ?? true;
    if (renderer) {
      renderer.shadowMap.enabled = isShadowMode;
      renderer.shadowMap.type = THREE.PCFSoftShadowMap;
      renderer.toneMapping = isRendered ? THREE.ACESFilmicToneMapping : THREE.NoToneMapping;
      renderer.toneMappingExposure = finiteOr(exposureOpt, 1) > 0 ? finiteOr(exposureOpt, 1) : 1;
    }
    if (scene) {
      if (displayMode === "arctic") {
        scene.background = parseColorSafe("#e8ecf1", 0xe8ecf1);
      } else if (displayMode === "technical") {
        scene.background = parseColorSafe(techBgOpt || opts?.displayOverrides?.technicalBgColor || "#f3f5f8", 0xf3f5f8);
      } else if (displayMode === "pen") {
        scene.background = parseColorSafe(penPaperOpt || opts?.displayOverrides?.penPaperColor || "#f6f1e6", 0xf6f1e6);
      } else {
        scene.background = parseColorSafe(bgTopOpt || "#191c22", 0x191c22);
      }
    }
    const key = keyLightRef.current;
    if (key) {
      const el = THREE.MathUtils.degToRad(finiteOr(sunElevationDeg, 50));
      const az = THREE.MathUtils.degToRad(finiteOr(sunAzimuthDeg, -35));
      const r = 120;
      key.position.set(r * Math.cos(el) * Math.cos(az), r * Math.cos(el) * Math.sin(az), r * Math.sin(el));
      key.target.position.set(0, 0, 0);
      key.target.updateMatrixWorld(true);
      key.castShadow = isShadowMode && shadowsEnabled;
      key.shadow.camera.left = -90;
      key.shadow.camera.right = 90;
      key.shadow.camera.top = 90;
      key.shadow.camera.bottom = -90;
      key.shadow.camera.near = 1;
      key.shadow.camera.far = 400;
      key.shadow.bias = -0.0005;
      if (key.shadow.mapSize.x !== 2048 || key.shadow.mapSize.y !== 2048) {
        key.shadow.mapSize.set(2048, 2048);
        if (key.shadow.map) { key.shadow.map.dispose(); key.shadow.map = null; }
      }
      key.shadow.camera.updateProjectionMatrix();
      const envDim = envStyleOpt === "overcast" ? 0.55 : envStyleOpt === "sky" ? 1.15 : 1;
      key.intensity = isShadowMode
        ? finiteOr(sunIntensityOpt, 3) * envDim
        : isRendered ? 3.0 : 2.4;
    }
    if (ambientRef.current) {
      ambientRef.current.intensity = isShadowMode
        ? finiteOr(ambientIntensityOpt, displayMode === "rendered" ? 0.75 : 0.5)
        : 0.35;
    }
    if (hemiRef.current) {
      hemiRef.current.intensity = displayMode === "arctic" ? 1.25 : displayMode === "technical" || displayMode === "pen" ? 0.9 : 1.05;
    }
    if (shadowCatcherRef.current) {
      shadowCatcherRef.current.visible = isShadowMode && (groundShadowOpt ?? true);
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
    bgTopOpt,
    techBgOpt,
    penPaperOpt,
  ]);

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
    const sub = subObjectSelection ?? null;
    if (!sub) return;
    const mesh = meshesDataRef.current.get(sub.meshId);
    if (!mesh) return;
    buildSubObjectHighlight(
      group,
      mesh,
      sub,
      subObjectColorOpt || optionsRef.current?.appearance.subObjectColor || "#ffae00",
    );
  }, [subObjectSelection, result, extraMeshes, subObjectColorOpt]);

  /* ================================================================== */
  /* Gumball sync: attach pivot at selection centroid, mode + snaps     */
  /* ================================================================== */
  useEffect(() => {
    const tc = transformRef.current;
    const pivot = pivotRef.current;
    if (!tc || !pivot) return;
    const gumballSizeOpt = finiteOr(optionsRef.current?.modelingAids.gumballSize, 0);
    if (gumballSizeOpt > 0) tc.setSize(THREE.MathUtils.clamp(gumballSizeOpt, 0.4, 1.8));
    tc.setTranslationSnap(aids.gridSnap && aids.gridSnapStep > 0 ? aids.gridSnapStep : null);
    const rotSnapDeg = finiteOr(optionsRef.current?.modelingAids.orthoAngleDeg, 15);
    tc.setRotationSnap(aids.ortho ? THREE.MathUtils.degToRad(rotSnapDeg > 0 ? rotSnapDeg : 15) : null);

    if (interactiveSession) {
      tc.detach();
      tc.enabled = false;
      return;
    }
    if (!aids.gumball) {
      tc.detach();
      tc.enabled = false;
      return;
    }
    if (gumballDraggingRef.current) return;

    /* Sub-object Gumball: seat at face centroid, translate mode, Z along normal. */
    const sub = subObjectSelection ?? null;
    if (sub) {
      tc.setMode("translate");
      pivot.position.set(sub.centroid[0], sub.centroid[1], sub.centroid[2]);
      pivot.quaternion.identity();
      const nrm = new THREE.Vector3(...sub.normal);
      if (nrm.lengthSq() > 1e-14) {
        nrm.normalize();
        pivot.quaternion.setFromUnitVectors(new THREE.Vector3(0, 0, 1), nrm);
      }
      pivot.scale.set(1, 1, 1);
      pivot.updateMatrixWorld(true);
      const paneSub = panesRef.current.get(activePaneRef.current);
      if (paneSub) tc.camera = paneSub.camera;
      tc.attach(pivot);
      tc.enabled = true;
      return;
    }
    tc.setMode(aids.gumballMode);

    const selected = new Set(selectedMeshIds);
    const locked = new Set(lockedMeshIds);
    const picked = recordsRef.current.filter((r) => selected.has(r.id) && !locked.has(r.id));
    const selectedCurves = new Set(selectedCurveIds);
    const lockedCurves = new Set(lockedCurveIds);
    const pickedCurves = curveRecordsRef.current.filter(
      (r) => selectedCurves.has(r.id) && !lockedCurves.has(r.id),
    );
    if (picked.length === 0 && pickedCurves.length === 0) {
      tc.detach();
      tc.enabled = false;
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
    pivot.position.copy(center);
    pivot.quaternion.identity();
    pivot.scale.set(1, 1, 1);
    pivot.updateMatrixWorld(true);

    const pane = panesRef.current.get(activePaneRef.current);
    if (pane) tc.camera = pane.camera;
    tc.attach(pivot);
    tc.enabled = true;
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
    aids.gumballMode,
    aids.gridSnap,
    aids.gridSnapStep,
    aids.ortho,
    activePane,
    viewportLayout,
    interactiveSession,
    subObjectSelection,
    options?.modelingAids.orthoAngleDeg,
    options?.modelingAids.gumballSize,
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
  useEffect(() => {
    setActivePanePreset(cameraPreset);
    const pane = panesRef.current.get(cameraPreset);
    if (pane) {
      const box = computeModelBox();
      if (box) fitPaneToBox(pane, box, true);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [cameraPreset]);

  useEffect(() => {
    syncSizesRef.current?.();
    if (viewportLayout === "single") {
      setActivePanePreset(cameraPresetRef.current);
    } else {
      const pane = panesRef.current.get(activePaneRef.current);
      const tc = transformRef.current;
      if (tc && pane && !gumballDraggingRef.current) tc.camera = pane.camera;
      updateControlsEnabled();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [viewportLayout]);

  useEffect(() => {
    if (fitSignal > 0 && fitSignal !== prevFitSignalRef.current) {
      prevFitSignalRef.current = fitSignal;
      fitAllPanes(false);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [fitSignal]);

  useEffect(() => {
    if (fitSelectedSignal > 0 && fitSelectedSignal !== prevFitSelectedSignalRef.current) {
      prevFitSelectedSignalRef.current = fitSelectedSignal;
      fitSelectedPanes();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [fitSelectedSignal]);

  /* ================================================================== */
  /* Rhino mouse ergonomics (native listeners, refs only)               */
  /* ================================================================== */
  useEffect(() => {
    const wrap = canvasWrapRef.current;
    if (!wrap) return;

    const onContextMenu = (e: Event) => e.preventDefault();

    /* Middle-click must never start browser autoscroll. */
    const onMouseDownCapture = (e: MouseEvent) => {
      if (e.button === 1) e.preventDefault();
    };

    /* Capture phase on the wrapper runs BEFORE OrbitControls /
       TransformControls (listeners on the canvas itself), so the
       hovered pane is routed first and Ctrl+RMB dolly can disable
       the orbit controls before they ever see the gesture. */
    const onDownCapture = (e: PointerEvent) => {
      const pane = paneAtClient(e.clientX, e.clientY);
      if (pane) setActivePanePreset(pane);
      if (e.button === 1) e.preventDefault();
      if (e.button === 2 && e.ctrlKey) {
        ctrlDollyRef.current = { pane: pane ?? activePaneRef.current, lastY: e.clientY };
        updateControlsEnabled();
        e.preventDefault();
      }
    };

    /* Bubble phase on the wrapper runs AFTER the canvas listeners,
       so TransformControls has already set .dragging if the pointer
       grabbed the gumball. */
    const onDown = (e: PointerEvent) => {
      const pane = paneAtClient(e.clientX, e.clientY) ?? activePaneRef.current;
      const rect = wrap.getBoundingClientRect();
      const interactiveAtDown = sessionRef.current !== null;
      const grabbedGumball = !interactiveAtDown && !!transformRef.current?.dragging;
      if (grabbedGumball && e.ctrlKey) setGumballCopy(true);
      let pickedId: string | null = null;
      let pickedCurveId: string | null = null;
      if (e.button === 0 && !grabbedGumball && !interactiveAtDown) {
        pickedId = pickAt(e.clientX, e.clientY, pane);
        pickedCurveId = pickCurveAt(e.clientX, e.clientY, pane);
      }
      const ctrlShiftSub = e.button === 0 && e.ctrlKey && e.shiftKey && !interactiveAtDown && !grabbedGumball;
      downInfoRef.current = {
        button: e.button,
        startX: e.clientX,
        startY: e.clientY,
        relX: e.clientX - rect.left,
        relY: e.clientY - rect.top,
        pane,
        shiftKey: e.shiftKey,
        ctrlKey: e.ctrlKey,
        ctrlShift: ctrlShiftSub,
        startedOnGumball: grabbedGumball,
        startedOnMeshId: pickedId,
        startedOnCurveId: pickedCurveId,
        startedOnEmpty:
          e.button === 0 &&
          !interactiveAtDown &&
          !grabbedGumball &&
          pickedId === null &&
          pickedCurveId === null &&
          !ctrlShiftSub,
        marquee: false,
        interactive: interactiveAtDown,
      };
    };

    /* Wheel over a pane routes zoom to that pane's camera
       (its OrbitControls does the actual smooth dolly). */
    const onWheelCapture = (e: WheelEvent) => {
      const pane = paneAtClient(e.clientX, e.clientY);
      if (pane && pane !== activePaneRef.current && !downInfoRef.current && !gumballDraggingRef.current) {
        setActivePanePreset(pane);
      }
    };

    const onMove = (e: PointerEvent) => {
      const down = downInfoRef.current;

      /* Ctrl + RMB vertical dolly (smooth zoom) */
      if (ctrlDollyRef.current && down && down.button === 2) {
        const paneState = panesRef.current.get(ctrlDollyRef.current.pane);
        if (paneState) {
          const dy = e.clientY - ctrlDollyRef.current.lastY;
          ctrlDollyRef.current.lastY = e.clientY;
          const camera = paneState.camera;
          if (camera instanceof THREE.PerspectiveCamera) {
            const offset = camera.position.clone().sub(paneState.target);
            const dist = offset.length();
            if (dist > 0.001) {
              const factor = THREE.MathUtils.clamp(Math.exp(dy * 0.005), 0.5, 2);
              let next = dist * factor;
              next = THREE.MathUtils.clamp(next, 0.5, 2000);
              camera.position.copy(paneState.target).addScaledVector(offset.normalize(), next);
              camera.lookAt(paneState.target);
              paneState.controls.target.copy(paneState.target);
            }
          } else {
            camera.zoom = THREE.MathUtils.clamp(
              camera.zoom * Math.exp(-dy * 0.005),
              0.02,
              200,
            );
            camera.updateProjectionMatrix();
          }
        }
        return;
      }

      /* Left-drag on empty space: window / crossing marquee */
      if (
        down &&
        down.button === 0 &&
        !down.interactive &&
        !sessionRef.current &&
        !down.startedOnGumball &&
        !down.ctrlShift &&
        down.startedOnEmpty
      ) {
        const dist = Math.hypot(e.clientX - down.startX, e.clientY - down.startY);
        if (dist >= 5) {
          down.marquee = true;
          const rect = wrap.getBoundingClientRect();
          setMarquee({
            startX: down.relX,
            startY: down.relY,
            curX: e.clientX - rect.left,
            curY: e.clientY - rect.top,
          });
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
          if (sessionRef.current) {
            const computed = computeInteractivePoint(
              e.clientX,
              e.clientY,
              pane ?? activePaneRef.current,
              e.shiftKey,
            );
            if (computed) {
              cacheHoverPick(computed, e.clientX, e.clientY, pane ?? activePaneRef.current);
              setHoverScreen({ x: e.clientX - rect.left, y: e.clientY - rect.top });
              setHoverSnap(computed.snap);
              callbacksRef.current.onViewportHoverPoint?.(computed.point, computed.snap);
            } else {
              setHoverScreen(null);
              setHoverSnap(null);
              clearPickMarker();
            }
          } else {
            emitCursorMove(e.clientX, e.clientY, pane ?? activePaneRef.current);
          }
        } else if (sessionRef.current) {
          setHoverScreen(null);
          setHoverSnap(null);
          clearPickMarker();
        }
      }
    };

    const endPointer = (e: PointerEvent, cancelled: boolean) => {
      const down = downInfoRef.current;
      const wasCtrlDolly = ctrlDollyRef.current !== null && e.button === 2;
      if (wasCtrlDolly) ctrlDollyRef.current = null;
      downInfoRef.current = null;
      setMarquee(null);
      updateControlsEnabled();
      if (!down || cancelled) return;

      const dist = Math.hypot(e.clientX - down.startX, e.clientY - down.startY);
      const cb = callbacksRef.current;

      if (down.button === 2) {
        /* RMB short click (< 4px, no Shift/Ctrl):
           interactive = Rhino finish/cancel, idle = Repeat Last Command.
           A longer RMB drag still orbits/pans mid-command via OrbitControls. */
        if (dist < 4 && !down.ctrlKey && !down.shiftKey) {
          const activeSession = sessionRef.current;
          if (activeSession) {
            if (activeSession.canFinishWithEnter) cb.onInteractiveFinish?.();
            else cb.onInteractiveCancel?.();
          } else {
            cb.onRepeatLastCommand?.();
          }
        }
        return;
      }
      if (down.button === 1) {
        /* MMB short click (< 4px) = Middle-Mouse Popup Toolbar */
        if (dist < 4) cb.onOpenMmbPopup?.({ x: e.clientX, y: e.clientY });
        return;
      }
      if (down.button !== 0) return;

      if (down.interactive) {
        /* Interactive LMB click: snapped 3D point pick (no marquee / object select). */
        if (dist < 5) {
          const cachedPick = lastHoverPickRef.current;
          const canReusePick =
            cachedPick !== null &&
            cachedPick.pane === down.pane &&
            cachedPick.stepIndex === (sessionRef.current?.stepIndex ?? -1) &&
            Math.hypot(e.clientX - cachedPick.clientX, e.clientY - cachedPick.clientY) <= 5;
          const computed =
            canReusePick && cachedPick
              ? { point: cachedPick.point, snap: cachedPick.snap }
              : computeInteractivePoint(e.clientX, e.clientY, down.pane, e.shiftKey);
          if (computed) {
            const rect = wrap.getBoundingClientRect();
            setHoverScreen({ x: e.clientX - rect.left, y: e.clientY - rect.top });
            setHoverSnap(computed.snap);
            cacheHoverPick(computed, e.clientX, e.clientY, down.pane);
            cb.onViewportPickPoint?.(computed.point, computed.snap);
          }
        }
        return;
      }
      if (down.startedOnGumball) return;

      /* Ctrl+Shift+Left-Click: Rhino sub-object face selection (exact shortcut). */
      if ((down as DownInfo).ctrlShift && dist < 5) {
        const sub = pickSubObjectAt(e.clientX, e.clientY, down.pane);
        cb.onSelectSubObject?.(sub);
        return;
      }

      if (dist < 5) {
        /* Left click pick: meshes AND curves; a closer curve hit wins. */
        const pickedBoth = pickMeshAndCurveAt(e.clientX, e.clientY, down.pane);
        const mode: "replace" | "add" | "toggle" | "remove" = down.shiftKey
          ? "toggle"
          : down.ctrlKey
            ? "remove"
            : "replace";
        if (
          pickedBoth.curveId &&
          (!pickedBoth.meshId || pickedBoth.curveDistance <= pickedBoth.meshDistance)
        ) {
          cb.onSelectCurves?.([pickedBoth.curveId], mode);
        } else if (pickedBoth.meshId) {
          cb.onSelectMeshes?.([pickedBoth.meshId], mode);
        } else {
          cb.onSelectMeshes?.([], "replace");
          cb.onSelectCurves?.([], "replace");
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
        const mode: "replace" | "add" | "remove" = e.shiftKey
          ? "add"
          : e.ctrlKey
            ? "remove"
            : "replace";
        const curveIds = computeMarqueeCurveSelection(
          {
            startX: down.relX,
            startY: down.relY,
            curX: e.clientX - rect.left,
            curY: e.clientY - rect.top,
          },
          down.pane,
        );
        cb.onSelectMeshes?.(ids, mode);
        cb.onSelectCurves?.(curveIds, mode);
      }
    };

    const onUp = (e: PointerEvent) => endPointer(e, false);
    const onCancel = (e: PointerEvent) => endPointer(e, true);
    const onLeave = () => {
      setHoverSnap(null);
      setHoverScreen(null);
      clearPickMarker();
    };

    /* Tap Ctrl mid-Gumball-drag toggles Copy (Rhino tap-to-copy, on Ctrl).
       The held flag also seeds Copy when Ctrl was down at drag start;
       keyup never clears a tapped-on Copy — only another tap, drag end,
       or finishGumballDrag resets it. */
    const onKeyDownGumballCopy = (e: KeyboardEvent) => {
      if (e.key !== "Control" && e.code !== "ControlLeft" && e.code !== "ControlRight") return;
      ctrlKeyHeldRef.current = true;
      if (gumballDraggingRef.current && !e.repeat) {
        setGumballCopy(!gumballCopyRef.current);
      }
    };
    const onKeyUpGumballCopy = (e: KeyboardEvent) => {
      if (e.key !== "Control" && e.code !== "ControlLeft" && e.code !== "ControlRight") return;
      ctrlKeyHeldRef.current = false;
    };

    wrap.addEventListener("contextmenu", onContextMenu);
    wrap.addEventListener("pointerleave", onLeave);
    wrap.addEventListener("mousedown", onMouseDownCapture, true);
    wrap.addEventListener("pointerdown", onDownCapture, true);
    wrap.addEventListener("pointerdown", onDown);
    wrap.addEventListener("wheel", onWheelCapture, { capture: true, passive: true });
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onCancel);
    window.addEventListener("keydown", onKeyDownGumballCopy);
    window.addEventListener("keyup", onKeyUpGumballCopy);

    return () => {
      wrap.removeEventListener("contextmenu", onContextMenu);
      wrap.removeEventListener("pointerleave", onLeave);
      wrap.removeEventListener("mousedown", onMouseDownCapture, true);
      wrap.removeEventListener("pointerdown", onDownCapture, true);
      wrap.removeEventListener("pointerdown", onDown);
      wrap.removeEventListener("wheel", onWheelCapture, { capture: true });
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onCancel);
      window.removeEventListener("keydown", onKeyDownGumballCopy);
      window.removeEventListener("keyup", onKeyUpGumballCopy);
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
  const allMeshes: TriMeshData[] = [...(result?.meshes ?? []), ...extraMeshes];
  const allCurves: CurveData[] = [...(result?.curves ?? []), ...extraCurves];
  const triangleCount = allMeshes.reduce(
    (sum, m) => sum + Math.floor((m.indices?.length ?? 0) / 3),
    0,
  );
  const vertexCount = allMeshes.reduce((s, m) => s + (m.positions?.length ?? 0), 0);
  const objectCount = allMeshes.length + allCurves.length;
  const selectedSet = new Set(selectedMeshIds);
  const firstSelected = allMeshes.find((m) => selectedSet.has(m.id)) ?? null;
  const selectedCurveSetHud = new Set(selectedCurveIds);
  const firstSelectedCurve =
    allCurves.find((c, idx) => selectedCurveSetHud.has(c.id || "curve_" + idx)) ?? null;
  const gumballModeLabel =
    aids.gumballMode === "translate" ? "M" : aids.gumballMode === "rotate" ? "R" : "S";
  const gumballActive =
    aids.gumball &&
    !interactiveSession &&
    (selectedMeshIds.length > 0 || selectedCurveIds.length > 0 || !!subObjectSelection);
  const isLightBackdrop = LIGHT_BACKDROP_MODES.has(displayMode);
  const pushPullSubLabel = subObjectSelection
    ? `Face ${subObjectSelection.triangleIndices.length} tris · ${(subObjectSelection.area ?? 0).toFixed(2)}`
    : null;

  const marqueeRect = marquee
    ? {
        left: Math.min(marquee.startX, marquee.curX),
        top: Math.min(marquee.startY, marquee.curY),
        width: Math.abs(marquee.curX - marquee.startX),
        height: Math.abs(marquee.curY - marquee.startY),
        windowSelect: marquee.curX >= marquee.startX,
      }
    : null;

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
  const osnapBadgeColor =
    hoverSnap?.kind === "End"
      ? "#f5b93d"
      : hoverSnap?.kind === "Mid"
        ? "#38bdf8"
        : hoverSnap?.kind === "Cen"
          ? "#34d399"
          : "#e2e8f0";

  return (
    <div className={`viewport3d${isLightBackdrop ? " is-light-mode" : ""}`} ref={mountRef}>
      <div
        className="viewport3d-canvas"
        ref={canvasWrapRef}
        style={isInteractive ? { cursor: "crosshair" } : undefined}
      />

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
      {marqueeRect && (
        <div
          style={{
            position: "absolute",
            inset: 0,
            overflow: "hidden",
            pointerEvents: "none",
            zIndex: 7,
          }}
        >
          <div
            style={{
              position: "absolute",
              left: marqueeRect.left,
              top: marqueeRect.top,
              width: marqueeRect.width,
              height: marqueeRect.height,
              border: marqueeRect.windowSelect
                ? "1.5px solid rgba(56, 152, 255, 0.95)"
                : "1.5px dashed rgba(64, 214, 128, 0.95)",
              background: marqueeRect.windowSelect
                ? "rgba(56, 152, 255, 0.12)"
                : "rgba(64, 214, 128, 0.12)",
              boxSizing: "border-box",
            }}
          />
        </div>
      )}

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

      {/* Osnap marker: crisp hollow square + End/Mid/Cen/Grid tag */}
      {isInteractive && hoverSnap && hoverSnap.screenX != null && hoverSnap.screenY != null && (
        <div
          aria-hidden
          style={{
            position: "absolute",
            left: hoverSnap.screenX,
            top: hoverSnap.screenY,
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
            {hoverSnap.kind}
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
          PushPull {pushPullUi.distance >= 0 ? "+" : ""}
          {pushPullUi.distance.toFixed(2)}
        </div>
      )}

      {/* Ctrl tap/hold Copy while dragging the Gumball */}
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
          {language === "zh-CN" ? "+ Copy (Ctrl) 复制" : "+ Copy (Ctrl)"}
        </div>
      )}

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

      {/* Top-left view-preset HUD (single view; in 4View the tabs replace it) */}
      {viewportLayout === "single" && (
        <div className="vp-hud vp-hud--top-left">
          <div className="vp-hud__group" role="group" aria-label="Camera preset">
            {CAMERA_PRESETS.map((p) => (
              <button
                key={p.id}
                type="button"
                className={`vp-pill${cameraPreset === p.id ? " is-active" : ""}`}
                onClick={() => {
                  onCameraPresetChange?.(p.id);
                  setActivePanePreset(p.id);
                }}
                onDoubleClick={() => handlePresetPillDoubleClick(p.id)}
                title={`${p.label} view — double-click active view for 4View`}
              >
                {p.label}
              </button>
            ))}
          </div>
        </div>
      )}

      {/* Top-right: layout toggle, ZE / ZS, selection chip */}
      <div
        className="vp-hud vp-hud--top-right"
        style={viewportLayout === "4view" ? { top: 38 } : undefined}
      >
        <div className="vp-hud__group" role="group" aria-label="Viewport tools">
          <button
            type="button"
            className={`vp-pill${viewportLayout === "4view" ? " is-active" : ""}`}
            onClick={() =>
              onViewportLayoutChange?.(viewportLayout === "4view" ? "single" : "4view")
            }
            title={viewportLayout === "4view" ? "Restore single viewport" : "Show Rhino 4View layout"}
          >
            4View
          </button>
          <button
            type="button"
            className="vp-pill"
            onClick={() => fitAllPanes(false)}
            title="Zoom Extents (ZE) — fit all objects"
          >
            <Maximize2 size={12} /> ZE
          </button>
          <button
            type="button"
            className="vp-pill"
            onClick={() => fitSelectedPanes()}
            title="Zoom Selected (ZS) — fit selected objects"
          >
            <Crosshair size={12} /> ZS
          </button>
          {aids.gumball && !isInteractive && (
            <div className="vp-hud__group" role="group" aria-label="Gumball mode">
              {(["translate", "rotate", "scale"] as GumballMode[]).map((mode) => (
                <button
                  key={mode}
                  type="button"
                  className={`vp-pill${aids.gumballMode === mode ? " is-active" : ""}`}
                  onClick={() => onGumballModeChange?.(mode)}
                  title={`Gumball ${mode === "translate" ? "M" : mode === "rotate" ? "R" : "S"} — ${mode}`}
                >
                  {mode === "translate" ? "M" : mode === "rotate" ? "R" : "S"}
                </button>
              ))}
            </div>
          )}
        </div>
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
          {result?.freecad_sync_requested && (
            <span className="vp-stats__sync">FreeCAD sync requested</span>
          )}
          {gumballActive && (
            <span style={gumballDraggingUi ? { color: "#ffd84d" } : undefined}>
              Gumball <strong>{gumballModeLabel}</strong>
              {gumballDraggingUi ? " · dragging" : ""}
            </span>
          )}
        </div>
        <div
          className="vp-hud__group"
          role="group"
          aria-label="Display mode"
          style={
            isLightBackdrop
              ? {
                  flexWrap: "wrap",
                  maxWidth: 520,
                  background: "rgba(248,250,252,0.9)",
                  border: "1px solid rgba(15,23,42,0.14)",
                }
              : { flexWrap: "wrap", maxWidth: 520 }
          }
        >
          {DISPLAY_MODES.map((m) => (
            <button
              key={m.id}
              type="button"
              className={`vp-pill${displayMode === m.id ? " is-active" : ""}`}
              style={isLightBackdrop && displayMode !== m.id ? { color: "#334155" } : undefined}
              onClick={() => onDisplayModeChange?.(m.id)}
              title={`${m.label} display`}
            >
              {m.label}
            </button>
          ))}
        </div>
      </div>

      <div className="vp-hud vp-hud--bottom-right">
        <span className="vp-hint">
          {isInteractive
            ? "Click viewport to pick · RMB click finish/cancel · RMB drag orbit · type value or x,y · Esc cancel"
            : "RMB orbit / pan · Shift+RMB pan / orbit · Ctrl+RMB & wheel zoom · RMB click repeat · MMB popup · Ctrl+Shift+Click face: sub-object · drag empty: blue window / green crossing · Ctrl tap/hold while dragging Gumball: copy"}
        </span>
        <span className="vp-axes-legend">
          <span className="axis-x">X</span>
          <span className="axis-y">Y</span>
          <span className="axis-z">Z-up</span>
        </span>
      </div>

      {objectCount === 0 && (
        <div className="vp-empty">
          <strong>No geometry yet</strong>
          <span>Compile the blueprint (Ctrl+B) or run a Rhino command like Tower.</span>
        </div>
      )}
    </div>
  );
}
