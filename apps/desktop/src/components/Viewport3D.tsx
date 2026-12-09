import { useEffect, useRef, useState } from "react";
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { TransformControls } from "three/examples/jsm/controls/TransformControls.js";
import { Crosshair, Maximize2, MousePointer2 } from "lucide-react";
import type {
  CameraPreset,
  CurveData,
  DisplayMode,
  EvaluationResult,
  GumballMode,
  GumballTransformDelta,
  ModelingAids,
  TriMeshData,
  ViewportLayout,
} from "../types/blueprint";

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
  aids: ModelingAids;
  fitSignal?: number;
  fitSelectedSignal?: number;
  onDisplayModeChange?: (mode: DisplayMode) => void;
  onCameraPresetChange?: (preset: CameraPreset) => void;
  onViewportLayoutChange?: (layout: ViewportLayout) => void;
  onSelectMeshes?: (ids: string[], mode: "replace" | "add" | "toggle" | "remove") => void;
  onRepeatLastCommand?: () => void;
  onOpenMmbPopup?: (pos: { x: number; y: number }) => void;
  onCursorMove?: (pos: [number, number, number]) => void;
  onGumballTransform?: (ids: string[], delta: GumballTransformDelta) => void;
  onGumballModeChange?: (mode: GumballMode) => void;
}

/* ------------------------------------------------------------------ */
/* Constants / small helpers                                           */
/* ------------------------------------------------------------------ */
const DISPLAY_MODES: { id: DisplayMode; label: string }[] = [
  { id: "shaded", label: "Shaded" },
  { id: "wireframe", label: "Wireframe" },
  { id: "ghosted", label: "Ghosted" },
  { id: "xray", label: "X-Ray" },
  { id: "rendered", label: "Rendered" },
];

const CAMERA_PRESETS: { id: CameraPreset; label: string }[] = [
  { id: "perspective", label: "Perspective" },
  { id: "top", label: "Top" },
  { id: "front", label: "Front" },
  { id: "right", label: "Right" },
];

/* Classic Rhino 2x2: TL Top, TR Perspective, BL Front, BR Right */
const FOUR_PRESETS: CameraPreset[] = ["top", "perspective", "front", "right"];
const FOUR_POS: Record<CameraPreset, { col: number; row: number }> = {
  top: { col: 0, row: 0 },
  perspective: { col: 1, row: 0 },
  front: { col: 0, row: 1 },
  right: { col: 1, row: 1 },
};

const PRESET_LABEL: Record<CameraPreset, string> = {
  perspective: "Perspective",
  top: "Top",
  front: "Front",
  right: "Right",
};

const SELECTION_YELLOW = 0xffd84d;
const LOCKED_GRAY = 0x8d97a1;
const CYAN = 0x35d3f5;
const AMBER = 0xf5b93d;

function presetDirection(preset: CameraPreset): THREE.Vector3 {
  switch (preset) {
    case "top":
      return new THREE.Vector3(0, 0, 1);
    case "front":
      return new THREE.Vector3(0, -1, 0);
    case "right":
      return new THREE.Vector3(1, 0, 0);
    default:
      return new THREE.Vector3(1, -1, 0.62).normalize();
  }
}

function presetUp(preset: CameraPreset): THREE.Vector3 {
  /* Top plan view looks straight down -Z, so screen-up is +Y.
     Every other view keeps Rhino's Z-up screen-up. */
  return preset === "top" ? new THREE.Vector3(0, 1, 0) : new THREE.Vector3(0, 0, 1);
}

function meshColor(c: [number, number, number]): THREE.Color {
  const max = Math.max(c[0], c[1], c[2], 0.0001);
  const div = max > 1.001 ? 255 : 1;
  return new THREE.Color(c[0] / div, c[1] / div, c[2] / div);
}

function disposeObject(root: THREE.Object3D) {
  root.traverse((obj) => {
    const mesh = obj as THREE.Mesh;
    if (mesh.geometry) mesh.geometry.dispose();
    const mat = (mesh as { material?: unknown }).material as
      | THREE.Material
      | THREE.Material[]
      | undefined;
    if (Array.isArray(mat)) mat.forEach((m) => m.dispose());
    else if (mat) mat.dispose();
  });
}

interface PaneState {
  preset: CameraPreset;
  camera: THREE.PerspectiveCamera | THREE.OrthographicCamera;
  target: THREE.Vector3;
  controls: OrbitControls;
  /** Orthographic frustum height in world units (at zoom 1). */
  viewHeight: number;
}

interface MeshRecord {
  id: string;
  object: THREE.Mesh;
  /** Geometry bounding box in local (== world, identity) coordinates. */
  box: THREE.Box3;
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
  startedOnGumball: boolean;
  startedOnMeshId: string | null;
  startedOnEmpty: boolean;
  marquee: boolean;
}

interface MarqueeState {
  startX: number;
  startY: number;
  curX: number;
  curY: number;
}

interface GumballSnapshot {
  mode: GumballMode;
  selectedIds: string[];
  startPos: THREE.Vector3;
  startQuat: THREE.Quaternion;
  startScale: THREE.Vector3;
  startMatrix: THREE.Matrix4;
  originals: { object: THREE.Object3D; matrix: THREE.Matrix4 }[];
}

interface PaneRect {
  left: number;
  top: number;
  width: number;
  height: number;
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
  aids,
  fitSignal = 0,
  fitSelectedSignal = 0,
  onDisplayModeChange,
  onCameraPresetChange,
  onViewportLayoutChange,
  onSelectMeshes,
  onRepeatLastCommand,
  onOpenMmbPopup,
  onCursorMove,
  onGumballTransform,
  onGumballModeChange,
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
  const ambientRef = useRef<THREE.AmbientLight | null>(null);
  const keyLightRef = useRef<THREE.DirectionalLight | null>(null);
  const syncSizesRef = useRef<(() => void) | null>(null);

  const [activePane, setActivePane] = useState<CameraPreset>(cameraPreset);
  const [marquee, setMarquee] = useState<MarqueeState | null>(null);
  const [gumballDraggingUi, setGumballDraggingUi] = useState(false);

  /* ---- live mirrors read by native handlers / three loop ---- */
  const aidsRef = useRef(aids);
  aidsRef.current = aids;
  const layoutRef = useRef<ViewportLayout>(viewportLayout);
  layoutRef.current = viewportLayout;
  const cameraPresetRef = useRef<CameraPreset>(cameraPreset);
  cameraPresetRef.current = cameraPreset;
  const selectedRef = useRef<string[]>(selectedMeshIds);
  selectedRef.current = selectedMeshIds;
  const lockedRef = useRef<string[]>(lockedMeshIds);
  lockedRef.current = lockedMeshIds;
  const callbacksRef = useRef({
    onDisplayModeChange,
    onCameraPresetChange,
    onViewportLayoutChange,
    onSelectMeshes,
    onRepeatLastCommand,
    onOpenMmbPopup,
    onCursorMove,
    onGumballTransform,
    onGumballModeChange,
  });
  callbacksRef.current = {
    onDisplayModeChange,
    onCameraPresetChange,
    onViewportLayoutChange,
    onSelectMeshes,
    onRepeatLastCommand,
    onOpenMmbPopup,
    onCursorMove,
    onGumballTransform,
    onGumballModeChange,
  };

  const activePaneRef = useRef<CameraPreset>(cameraPreset);
  const downInfoRef = useRef<DownInfo | null>(null);
  const ctrlDollyRef = useRef<{ pane: CameraPreset; lastY: number } | null>(null);
  const gumballDraggingRef = useRef(false);
  const gumballSnapshotRef = useRef<GumballSnapshot | null>(null);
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
    if (layoutRef.current !== "4view") return { left: 0, top: 0, width: w, height: h };
    const pos = FOUR_POS[preset];
    return { left: (pos.col * w) / 2, top: (pos.row * h) / 2, width: w / 2, height: h / 2 };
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
  function pickAt(clientX: number, clientY: number, preset: CameraPreset): string | null {
    const pane = panesRef.current.get(preset);
    if (!pane) return null;
    const ndc = ndcForClient(clientX, clientY, preset);
    if (!ndc) return null;
    const locked = new Set(lockedRef.current);
    const objects = recordsRef.current
      .filter((r) => !locked.has(r.id))
      .map((r) => r.object);
    if (objects.length === 0) return null;
    const ray = new THREE.Raycaster();
    ray.setFromCamera(ndc, pane.camera);
    const hits = ray.intersectObjects(objects, false);
    for (const hit of hits) {
      const id = hit.object.userData.meshId as string | undefined;
      if (id && !locked.has(id)) return id;
    }
    return null;
  }

  function projectToContainer(
    point: THREE.Vector3,
    camera: THREE.Camera,
    rect: PaneRect,
  ): { x: number; y: number } | null {
    /* Reject points behind a perspective camera (project() would flip them). */
    if (camera instanceof THREE.PerspectiveCamera) {
      const dir = camera.getWorldDirection(new THREE.Vector3());
      const toPoint = point.clone().sub(camera.position);
      if (dir.dot(toPoint) <= 0) return null;
    }
    const p = point.clone().project(camera);
    if (!Number.isFinite(p.x) || !Number.isFinite(p.y)) return null;
    return {
      x: rect.left + ((p.x + 1) / 2) * rect.width,
      y: rect.top + ((1 - p.y) / 2) * rect.height,
    };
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
  /* Gumball live preview + delta                                      */
  /* ---------------------------------------------------------------- */
  function applyGumballPreview() {
    const snap = gumballSnapshotRef.current;
    const pivot = pivotRef.current;
    if (!snap || !pivot) return;
    pivot.updateMatrixWorld(true);
    const delta = pivot.matrixWorld.clone().multiply(new THREE.Matrix4().copy(snap.startMatrix).invert());
    const pos = new THREE.Vector3();
    const quat = new THREE.Quaternion();
    const scale = new THREE.Vector3();
    for (const orig of snap.originals) {
      const preview = delta.clone().multiply(orig.matrix);
      preview.decompose(pos, quat, scale);
      orig.object.position.copy(pos);
      orig.object.quaternion.copy(quat);
      orig.object.scale.copy(scale);
    }
  }

  function startGumballDrag() {
    const pivot = pivotRef.current;
    if (!pivot || gumballSnapshotRef.current) return;
    const locked = new Set(lockedRef.current);
    const selected = new Set(selectedRef.current);
    const picked = recordsRef.current.filter((r) => selected.has(r.id) && !locked.has(r.id));
    if (picked.length === 0) return;
    pivot.updateMatrixWorld(true);
    const originals = picked.map((r) => {
      r.object.updateMatrix();
      return { object: r.object as THREE.Object3D, matrix: r.object.matrix.clone() };
    });
    gumballSnapshotRef.current = {
      mode: aidsRef.current.gumballMode,
      selectedIds: picked.map((r) => r.id),
      startPos: pivot.position.clone(),
      startQuat: pivot.quaternion.clone(),
      startScale: pivot.scale.clone(),
      startMatrix: pivot.matrixWorld.clone(),
      originals,
    };
    gumballDraggingRef.current = true;
    setGumballDraggingUi(true);
    updateControlsEnabled(); /* suppress camera orbit while dragging */
  }

  function finishGumballDrag() {
    const snap = gumballSnapshotRef.current;
    const pivot = pivotRef.current;
    gumballSnapshotRef.current = null;
    gumballDraggingRef.current = false;
    setGumballDraggingUi(false);
    updateControlsEnabled();
    if (!snap || !pivot) return;
    applyGumballPreviewFinal(snap, pivot);
    const deltaQuat = pivot.quaternion
      .clone()
      .multiply(snap.startQuat.clone().invert());
    const euler = new THREE.Euler().setFromQuaternion(deltaQuat, "XYZ");
    const rotateDeg: [number, number, number] = [
      THREE.MathUtils.radToDeg(euler.x),
      THREE.MathUtils.radToDeg(euler.y),
      THREE.MathUtils.radToDeg(euler.z),
    ];
    const translateVec = pivot.position.clone().sub(snap.startPos);
    const scale: [number, number, number] = [
      snap.startScale.x !== 0 ? pivot.scale.x / snap.startScale.x : 1,
      snap.startScale.y !== 0 ? pivot.scale.y / snap.startScale.y : 1,
      snap.startScale.z !== 0 ? pivot.scale.z / snap.startScale.z : 1,
    ];
    const nontrivial =
      translateVec.lengthSq() > 1e-12 ||
      Math.abs(rotateDeg[0]) > 1e-6 ||
      Math.abs(rotateDeg[1]) > 1e-6 ||
      Math.abs(rotateDeg[2]) > 1e-6 ||
      Math.abs(scale[0] - 1) > 1e-9 ||
      Math.abs(scale[1] - 1) > 1e-9 ||
      Math.abs(scale[2] - 1) > 1e-9;
    if (!nontrivial) return;
    const delta: GumballTransformDelta = {
      mode: snap.mode,
      translate: [translateVec.x, translateVec.y, translateVec.z],
      rotateDeg,
      scale,
      pivot: [snap.startPos.x, snap.startPos.y, snap.startPos.z],
    };
    callbacksRef.current.onGumballTransform?.(snap.selectedIds, delta);
    /* Preview transforms stay applied until the parent data (and therefore
       the rebuild effect) catches up with the reported delta. */
  }

  function applyGumballPreviewFinal(snap: GumballSnapshot, pivot: THREE.Object3D) {
    pivot.updateMatrixWorld(true);
    const delta = pivot.matrixWorld.clone().multiply(new THREE.Matrix4().copy(snap.startMatrix).invert());
    const pos = new THREE.Vector3();
    const quat = new THREE.Quaternion();
    const scale = new THREE.Vector3();
    for (const orig of snap.originals) {
      const preview = delta.clone().multiply(orig.matrix);
      preview.decompose(pos, quat, scale);
      orig.object.position.copy(pos);
      orig.object.quaternion.copy(quat);
      orig.object.scale.copy(scale);
    }
  }

  /* ================================================================== */
  /* One-time Three.js setup: renderer, panes, controls, gumball        */
  /* ================================================================== */
  useEffect(() => {
    const mount = canvasWrapRef.current;
    if (!mount) return;

    const renderer = new THREE.WebGLRenderer({ antialias: true, powerPreference: "high-performance" });
    renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    renderer.setSize(mount.clientWidth || 1, mount.clientHeight || 1);
    renderer.outputColorSpace = THREE.SRGBColorSpace;
    mount.appendChild(renderer.domElement);
    renderer.domElement.style.display = "block";
    rendererRef.current = renderer;

    const scene = new THREE.Scene();
    scene.background = new THREE.Color(0x0d1013);
    sceneRef.current = scene;

    /* Lights: hemisphere + warm key + cool rim + fill (+ ambient for Rendered) */
    const hemi = new THREE.HemisphereLight(0xdfe9ff, 0x33291d, 1.05);
    scene.add(hemi);
    const ambient = new THREE.AmbientLight(0xfff1dd, 0.35);
    scene.add(ambient);
    ambientRef.current = ambient;
    const key = new THREE.DirectionalLight(0xfff2df, 2.4);
    key.position.set(55, -42, 85);
    scene.add(key);
    keyLightRef.current = key;
    const rim = new THREE.DirectionalLight(0x7fb4ff, 1.15);
    rim.position.set(-60, 44, 26);
    scene.add(rim);
    const fill = new THREE.DirectionalLight(0xffffff, 0.4);
    fill.position.set(-20, -60, 30);
    scene.add(fill);

    /* Rhino-style XY construction plane grid (Z = 0) */
    const gridGroup = new THREE.Group();
    const minor = new THREE.GridHelper(140, 140, 0x232b34, 0x1a2129);
    minor.rotation.x = Math.PI / 2;
    minor.position.z = -0.02;
    const minorMat = minor.material as THREE.LineBasicMaterial;
    minorMat.transparent = true;
    minorMat.opacity = 0.55;
    gridGroup.add(minor);
    const major = new THREE.GridHelper(140, 14, 0x39434f, 0x2b333d);
    major.rotation.x = Math.PI / 2;
    major.position.z = -0.01;
    const majorMat = major.material as THREE.LineBasicMaterial;
    majorMat.transparent = true;
    majorMat.opacity = 0.95;
    gridGroup.add(major);
    gridGroup.visible = aidsRef.current.showGrid;
    scene.add(gridGroup);
    gridRef.current = gridGroup;

    /* XYZ axes: red X, green Y, blue Z */
    const origin = new THREE.Vector3(0, 0, 0);
    const ax = new THREE.ArrowHelper(new THREE.Vector3(1, 0, 0), origin, 22, 0xe04646, 3, 1.6);
    const ay = new THREE.ArrowHelper(new THREE.Vector3(0, 1, 0), origin, 22, 0x4dc94d, 3, 1.6);
    const az = new THREE.ArrowHelper(new THREE.Vector3(0, 0, 1), origin, 22, 0x3d7bd9, 3, 1.6);
    scene.add(ax, ay, az);

    const model = new THREE.Group();
    model.name = "OpenRhinoModel";
    scene.add(model);
    modelRef.current = model;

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
      disposeObject(gridGroup);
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
      gridRef.current = null;
      pivotRef.current = null;
      transformRef.current = null;
      ambientRef.current = null;
      keyLightRef.current = null;
      syncSizesRef.current = null;
      recordsRef.current = [];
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

    while (model.children.length > 0) {
      const child = model.children[0];
      model.remove(child);
      disposeObject(child);
    }
    const records: MeshRecord[] = [];

    const meshes: TriMeshData[] = [...(result?.meshes ?? []), ...extraMeshes];
    const curves: CurveData[] = [...(result?.curves ?? []), ...extraCurves];

    meshes.forEach((mesh, meshIndex) => {
      if (hidden.has(mesh.id)) return;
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
      if (mesh.indices && mesh.indices.length > 0) {
        geo.setIndex(mesh.indices.slice());
      }
      geo.computeBoundingBox();
      geo.computeBoundingSphere();

      const isLocked = locked.has(mesh.id);
      const isSelected = selected.has(mesh.id) && !isLocked;
      const baseColor = meshColor(mesh.color);

      let color = baseColor.clone();
      if (isLocked) color.lerp(new THREE.Color(LOCKED_GRAY), 0.65);
      if (isSelected) color.lerp(new THREE.Color(SELECTION_YELLOW), 0.32);
      if (displayMode === "xray" && !isLocked) color.lerp(new THREE.Color(0xffffff), 0.2);

      let roughness = 0.52;
      let metalness = 0.22;
      let transparent = false;
      let opacity = 1;
      let depthWrite = true;
      let wireframe = false;
      if (displayMode === "wireframe") {
        wireframe = true;
        roughness = 0.85;
        metalness = 0.02;
      } else if (displayMode === "ghosted") {
        transparent = true;
        opacity = 0.28;
        depthWrite = false;
        roughness = 0.65;
        metalness = 0.05;
      } else if (displayMode === "xray") {
        transparent = true;
        opacity = 0.14;
        depthWrite = false;
        roughness = 0.4;
        metalness = 0.05;
      } else if (displayMode === "rendered") {
        /* Warm studio look: glossy/matte architectural surfaces,
           no mesh wireframe and (below) no edge overlay. */
        roughness = 0.34;
        metalness = 0.04;
      }
      if (isLocked) {
        roughness = 0.9;
        metalness = 0.02;
      }

      const mat = new THREE.MeshStandardMaterial({
        color,
        roughness,
        metalness,
        side: THREE.DoubleSide,
        wireframe,
        transparent,
        opacity,
        depthWrite,
        emissive: isSelected ? new THREE.Color(SELECTION_YELLOW) : new THREE.Color(0x000000),
        emissiveIntensity: isSelected ? 0.22 : 0,
      });
      const threeMesh = new THREE.Mesh(geo, mat);
      threeMesh.name = mesh.name || mesh.id;
      threeMesh.userData.meshId = mesh.id;
      threeMesh.userData.meshIndex = meshIndex;
      model.add(threeMesh);
      records.push({
        id: mesh.id,
        object: threeMesh,
        box: geo.boundingBox ? geo.boundingBox.clone() : new THREE.Box3(),
      });

      /* Rhino edge overlay: bright yellow (#ffd84d) when selected,
         muted gray when locked, darkened surface colour otherwise.
         Rendered mode hides edges except for the selection highlight. */
      const showEdges = displayMode !== "rendered" || isSelected;
      if (showEdges) {
        const edgeColor = isSelected
          ? new THREE.Color(SELECTION_YELLOW)
          : isLocked
            ? new THREE.Color(0x77828d)
            : baseColor.clone().multiplyScalar(0.42);
        const eMat = new THREE.LineBasicMaterial({
          color: edgeColor,
          transparent: true,
          opacity: isLocked
            ? 0.55
            : displayMode === "xray"
              ? 0.95
              : displayMode === "ghosted"
                ? 0.85
                : displayMode === "wireframe"
                  ? 0.95
                  : isSelected
                    ? 1
                    : 0.6,
          depthTest: true,
        });
        if (mesh.edges && mesh.edges.length >= 2) {
          const ePos = new Float32Array(mesh.edges.length * 3);
          mesh.edges.forEach((p, i) => {
            ePos[i * 3] = p[0];
            ePos[i * 3 + 1] = p[1];
            ePos[i * 3 + 2] = p[2];
          });
          const eGeo = new THREE.BufferGeometry();
          eGeo.setAttribute("position", new THREE.BufferAttribute(ePos, 3));
          const lines = new THREE.LineSegments(eGeo, eMat);
          lines.name = `${threeMesh.name}__edges`;
          model.add(lines);
        } else {
          const eGeo = new THREE.EdgesGeometry(geo, 30);
          const lines = new THREE.LineSegments(eGeo, eMat);
          lines.name = `${threeMesh.name}__edges`;
          model.add(lines);
        }
      }
    });

    curves.forEach((curve, ci) => {
      if (!curve.points || curve.points.length < 2) return;
      const pts = curve.points.map((p) => new THREE.Vector3(p.x, p.y, p.z));
      const geo = new THREE.BufferGeometry().setFromPoints(pts);
      const mat = new THREE.LineBasicMaterial({
        color: ci % 2 === 0 ? CYAN : AMBER,
        transparent: true,
        opacity: 0.95,
      });
      const line =
        curve.closed && pts.length > 2 ? new THREE.LineLoop(geo, mat) : new THREE.Line(geo, mat);
      line.name = `curve_${ci}_${curve.kind}`;
      model.add(line);
    });

    recordsRef.current = records;

    /* Auto-fit only when the object set itself changes,
       not on every selection / display tick. */
    const signature =
      meshes.map((m) => m.id).join("|") + `#${curves.length}${extraMeshes.length}${extraCurves.length}`;
    if (signature !== signatureRef.current) {
      const first = signatureRef.current === "";
      signatureRef.current = signature;
      if (meshes.length > 0 || curves.length > 0) {
        requestAnimationFrame(() => fitAllPanes(first));
      }
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [result, extraMeshes, extraCurves, displayMode, hiddenMeshIds, lockedMeshIds, selectedMeshIds]);

  /* Grid visibility + Rendered-mode studio light boost */
  useEffect(() => {
    if (gridRef.current) gridRef.current.visible = aids.showGrid;
    if (ambientRef.current) ambientRef.current.intensity = displayMode === "rendered" ? 0.75 : 0.35;
    if (keyLightRef.current) keyLightRef.current.intensity = displayMode === "rendered" ? 3.0 : 2.4;
  }, [aids.showGrid, displayMode]);

  /* ================================================================== */
  /* Gumball sync: attach pivot at selection centroid, mode + snaps     */
  /* ================================================================== */
  useEffect(() => {
    const tc = transformRef.current;
    const pivot = pivotRef.current;
    if (!tc || !pivot) return;
    tc.setMode(aids.gumballMode);
    tc.setTranslationSnap(aids.gridSnap && aids.gridSnapStep > 0 ? aids.gridSnapStep : null);
    tc.setRotationSnap(aids.ortho ? THREE.MathUtils.degToRad(15) : null);

    if (!aids.gumball) {
      tc.detach();
      tc.enabled = false;
      return;
    }
    if (gumballDraggingRef.current) return;

    const selected = new Set(selectedMeshIds);
    const locked = new Set(lockedMeshIds);
    const picked = recordsRef.current.filter((r) => selected.has(r.id) && !locked.has(r.id));
    if (picked.length === 0) {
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
    result,
    extraMeshes,
    aids.gumball,
    aids.gumballMode,
    aids.gridSnap,
    aids.gridSnapStep,
    aids.ortho,
    activePane,
    viewportLayout,
  ]);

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
      const grabbedGumball = !!transformRef.current?.dragging;
      let pickedId: string | null = null;
      if (e.button === 0 && !grabbedGumball) {
        pickedId = pickAt(e.clientX, e.clientY, pane);
      }
      downInfoRef.current = {
        button: e.button,
        startX: e.clientX,
        startY: e.clientY,
        relX: e.clientX - rect.left,
        relY: e.clientY - rect.top,
        pane,
        shiftKey: e.shiftKey,
        ctrlKey: e.ctrlKey,
        startedOnGumball: grabbedGumball,
        startedOnMeshId: pickedId,
        startedOnEmpty: e.button === 0 && !grabbedGumball && pickedId === null,
        marquee: false,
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
        !down.startedOnGumball &&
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

      /* Hover: route to the pane under the cursor + live CPlane cursor */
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
          emitCursorMove(e.clientX, e.clientY, pane ?? activePaneRef.current);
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
        /* RMB short click (< 4px, no Shift/Ctrl) = Enter / Repeat */
        if (dist < 4 && !down.ctrlKey && !down.shiftKey) cb.onRepeatLastCommand?.();
        return;
      }
      if (down.button === 1) {
        /* MMB short click (< 4px) = Middle-Mouse Popup Toolbar */
        if (dist < 4) cb.onOpenMmbPopup?.({ x: e.clientX, y: e.clientY });
        return;
      }
      if (down.button !== 0 || down.startedOnGumball) return;

      if (dist < 5) {
        /* Left click pick */
        const picked = pickAt(e.clientX, e.clientY, down.pane);
        if (picked) {
          cb.onSelectMeshes?.(
            [picked],
            down.shiftKey ? "toggle" : down.ctrlKey ? "remove" : "replace",
          );
        } else {
          cb.onSelectMeshes?.([], "replace");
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
        cb.onSelectMeshes?.(ids, mode);
      }
    };

    const onUp = (e: PointerEvent) => endPointer(e, false);
    const onCancel = (e: PointerEvent) => endPointer(e, true);

    wrap.addEventListener("contextmenu", onContextMenu);
    wrap.addEventListener("mousedown", onMouseDownCapture, true);
    wrap.addEventListener("pointerdown", onDownCapture, true);
    wrap.addEventListener("pointerdown", onDown);
    wrap.addEventListener("wheel", onWheelCapture, { capture: true, passive: true });
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onCancel);

    return () => {
      wrap.removeEventListener("contextmenu", onContextMenu);
      wrap.removeEventListener("mousedown", onMouseDownCapture, true);
      wrap.removeEventListener("pointerdown", onDownCapture, true);
      wrap.removeEventListener("pointerdown", onDown);
      wrap.removeEventListener("wheel", onWheelCapture, { capture: true });
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onCancel);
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
  const gumballModeLabel =
    aids.gumballMode === "translate" ? "M" : aids.gumballMode === "rotate" ? "R" : "S";
  const gumballActive = aids.gumball && selectedMeshIds.length > 0;

  const marqueeRect = marquee
    ? {
        left: Math.min(marquee.startX, marquee.curX),
        top: Math.min(marquee.startY, marquee.curY),
        width: Math.abs(marquee.curX - marquee.startX),
        height: Math.abs(marquee.curY - marquee.startY),
        windowSelect: marquee.curX >= marquee.startX,
      }
    : null;

  return (
    <div className="viewport3d" ref={mountRef}>
      <div className="viewport3d-canvas" ref={canvasWrapRef} />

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
          {aids.gumball && (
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
        <div className="vp-hud__group" role="group" aria-label="Display mode">
          {DISPLAY_MODES.map((m) => (
            <button
              key={m.id}
              type="button"
              className={`vp-pill${displayMode === m.id ? " is-active" : ""}`}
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
          RMB orbit / pan · Shift+RMB pan / orbit · Ctrl+RMB &amp; wheel zoom · RMB click repeat ·
          MMB popup · drag empty: blue window / green crossing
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
