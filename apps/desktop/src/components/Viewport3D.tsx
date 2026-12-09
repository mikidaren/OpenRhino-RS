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
  OsnapKind,
  RhinoOptionsState,
  SnapHit,
  SubObjectSelection,
  TriMeshData,
  ViewportLayout,
} from "../types/blueprint";
import { DEFAULT_RHINO_OPTIONS, extractCoplanarFaceRegion, getArchMaterial } from "../rhino/arch";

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

/* ------------------------------------------------------------------ */
/* Constants / small helpers                                           */
/* ------------------------------------------------------------------ */
const DISPLAY_MODES: { id: DisplayMode; label: string }[] = [
  { id: "wireframe", label: "Wireframe" },
  { id: "shaded", label: "Shaded" },
  { id: "ghosted", label: "Ghosted" },
  { id: "xray", label: "X-Ray" },
  { id: "rendered", label: "Rendered" },
  { id: "arctic", label: "Arctic" },
  { id: "technical", label: "Technical" },
  { id: "pen", label: "Pen" },
];

const LIGHT_BACKDROP_MODES: ReadonlySet<DisplayMode> = new Set(["arctic", "technical", "pen"]);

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

function parseColorSafe(value: string | undefined, fallback: number): THREE.Color {
  if (!value) return new THREE.Color(fallback);
  try {
    const c = new THREE.Color(value);
    return c;
  } catch {
    return new THREE.Color(fallback);
  }
}

function finiteOr(value: number | undefined, fallback: number): number {
  return typeof value === "number" && Number.isFinite(value) ? value : fallback;
}

/* CPlane grid built from live RhinoOptionsState.grid (count/minorSpacing/majorEvery).
   size = count * minorSpacing so GridHelper spacing == minorSpacing. */
function buildCPlaneGrid(
  grid: RhinoOptionsState["grid"] | undefined,
  light: boolean,
): THREE.Group {
  const group = new THREE.Group();
  group.name = "RhinoCPlaneGrid";
  const count = THREE.MathUtils.clamp(Math.round(finiteOr(grid?.count, 140)) || 140, 10, 600);
  const minorSpacing = finiteOr(grid?.minorSpacing, 1) > 0 ? finiteOr(grid?.minorSpacing, 1) : 1;
  const majorEvery = Math.max(1, Math.round(finiteOr(grid?.majorEvery, 10)) || 10);
  const size = count * minorSpacing;
  const minor = new THREE.GridHelper(
    size,
    count,
    light ? 0xc3ccd6 : 0x252a33,
    light ? 0xc3ccd6 : 0x252a33,
  );
  minor.rotation.x = Math.PI / 2;
  minor.position.z = -0.02;
  minor.name = "grid-minor";
  const minorMat = minor.material as THREE.LineBasicMaterial;
  minorMat.transparent = true;
  minorMat.opacity = light ? 0.55 : 0.55;
  group.add(minor);
  const majorDiv = Math.max(1, Math.round(count / majorEvery));
  const major = new THREE.GridHelper(size, majorDiv, light ? 0x8fa0b3 : 0x313845, light ? 0x8fa0b3 : 0x313845);
  major.rotation.x = Math.PI / 2;
  major.position.z = -0.01;
  major.name = "grid-major";
  const majorMat = major.material as THREE.LineBasicMaterial;
  majorMat.transparent = true;
  majorMat.opacity = light ? 0.8 : 0.95;
  group.add(major);
  return group;
}

/* Local fallback coplanar extractor (used only if the arch engine returns null),
   mirroring openrhino-geom::subobject: spatial-epsilon connectivity, 5deg, plane 1e-3. */
function extractCoplanarFaceRegionFallback(
  mesh: TriMeshData,
  seedTriangleIndex: number,
  angleTolDeg = 5.0,
): SubObjectSelection | null {
  const indices = mesh.indices ?? [];
  const triCount = Math.floor(indices.length / 3);
  if (seedTriangleIndex < 0 || seedTriangleIndex >= triCount || !mesh.positions) return null;
  const triVerts = (t: number): [number, number, number][] => {
    const a = mesh.positions[indices[t * 3]];
    const b = mesh.positions[indices[t * 3 + 1]];
    const c = mesh.positions[indices[t * 3 + 2]];
    return a && b && c ? [a, b, c] : [];
  };
  const triNormal = (t: number): THREE.Vector3 | null => {
    const v = triVerts(t);
    if (v.length < 3) return null;
    const a = new THREE.Vector3(...v[0]);
    const b = new THREE.Vector3(...v[1]);
    const c = new THREE.Vector3(...v[2]);
    const n = new THREE.Vector3().subVectors(b, a).cross(new THREE.Vector3().subVectors(c, a));
    return n.lengthSq() > 1e-14 ? n.normalize() : null;
  };
  const seedN = triNormal(seedTriangleIndex);
  const seedV = triVerts(seedTriangleIndex);
  if (!seedN || seedV.length < 3) return null;
  const seedP = new THREE.Vector3(...seedV[0]);
  const cosTol = Math.cos(THREE.MathUtils.degToRad(angleTolDeg));
  const keyOf = (p: [number, number, number]) =>
    `${Math.round(p[0] / 1e-4)},${Math.round(p[1] / 1e-4)},${Math.round(p[2] / 1e-4)}`;
  const byVertex = new Map<string, number[]>();
  for (let t = 0; t < triCount; t++) {
    for (const p of triVerts(t)) {
      const k = keyOf(p);
      const arr = byVertex.get(k) ?? [];
      if (!arr.includes(t)) arr.push(t);
      byVertex.set(k, arr);
    }
  }
  const visited = new Set<number>([seedTriangleIndex]);
  const queue = [seedTriangleIndex];
  while (queue.length) {
    const t = queue.pop() as number;
    for (const p of triVerts(t)) {
      for (const nb of byVertex.get(keyOf(p)) ?? []) {
        if (visited.has(nb)) continue;
        const n = triNormal(nb);
        if (!n || n.dot(seedN) < cosTol) continue;
        const v0 = triVerts(nb)[0];
        if (!v0) continue;
        if (Math.abs(new THREE.Vector3(...v0).sub(seedP).dot(seedN)) >= 1e-3) continue;
        visited.add(nb);
        queue.push(nb);
      }
    }
  }
  const triangleIndices = [...visited].sort((a, b) => a - b);
  const vertexSet = new Set<number>();
  const centroid = new THREE.Vector3();
  let area = 0;
  for (const t of triangleIndices) {
    const v = triVerts(t);
    if (v.length < 3) continue;
    vertexSet.add(indices[t * 3]);
    vertexSet.add(indices[t * 3 + 1]);
    vertexSet.add(indices[t * 3 + 2]);
    const a = new THREE.Vector3(...v[0]);
    const b = new THREE.Vector3(...v[1]);
    const c = new THREE.Vector3(...v[2]);
    centroid.add(a).add(b).add(c);
    area += new THREE.Vector3().subVectors(b, a).cross(new THREE.Vector3().subVectors(c, a)).length() / 2;
  }
  if (triangleIndices.length === 0) return null;
  centroid.multiplyScalar(1 / (triangleIndices.length * 3));
  return {
    meshId: mesh.id,
    kind: "face",
    triangleIndices,
    vertexIndices: [...vertexSet],
    normal: [seedN.x, seedN.y, seedN.z],
    centroid: [centroid.x, centroid.y, centroid.z],
    area,
  };
}

function subObjectVertex(mesh: TriMeshData, vertexIndex: number): [number, number, number] | null {
  const p = mesh.positions?.[vertexIndex];
  return p ? [p[0], p[1], p[2]] : null;
}

/* Boundary edges (used by exactly 1 selected triangle) as segment points. */
function subObjectBoundaryPoints(
  mesh: TriMeshData,
  sub: SubObjectSelection,
  offset: THREE.Vector3,
): number[] {
  const counts = new Map<string, { a: number; b: number; n: number }>();
  const indices = mesh.indices ?? [];
  for (const t of sub.triangleIndices) {
    const vi = [indices[t * 3], indices[t * 3 + 1], indices[t * 3 + 2]];
    if (vi.some((v) => v === undefined)) continue;
    const pairs: Array<[number, number]> = [
      [vi[0], vi[1]],
      [vi[1], vi[2]],
      [vi[2], vi[0]],
    ];
    for (const [a, b] of pairs) {
      const key = a < b ? `${a}_${b}` : `${b}_${a}`;
      const rec = counts.get(key) ?? { a, b, n: 0 };
      rec.n++;
      counts.set(key, rec);
    }
  }
  const out: number[] = [];
  for (const rec of counts.values()) {
    if (rec.n !== 1) continue;
    const pa = subObjectVertex(mesh, rec.a);
    const pb = subObjectVertex(mesh, rec.b);
    if (!pa || !pb) continue;
    out.push(pa[0] + offset.x, pa[1] + offset.y, pa[2] + offset.z, pb[0] + offset.x, pb[1] + offset.y, pb[2] + offset.z);
  }
  return out;
}

/* Live PushPull prism: offset top face + side quads along normal*distance. */
function buildPushPullPrismGeometry(
  mesh: TriMeshData,
  sub: SubObjectSelection,
  distance: number,
): THREE.BufferGeometry {
  const n = new THREE.Vector3(...sub.normal);
  if (n.lengthSq() < 1e-14) n.set(0, 0, 1);
  n.normalize();
  const d = n.multiplyScalar(distance);
  const indices = mesh.indices ?? [];
  const pos: number[] = [];
  const push = (vi: number, off: THREE.Vector3) => {
    const p = subObjectVertex(mesh, vi);
    if (!p) return false;
    pos.push(p[0] + off.x, p[1] + off.y, p[2] + off.z);
    return true;
  };
  const zero = new THREE.Vector3();
  for (const t of sub.triangleIndices) {
    const vi = [indices[t * 3], indices[t * 3 + 1], indices[t * 3 + 2]];
    if (vi.some((v) => v === undefined)) continue;
    /* offset top cap */
    push(vi[0], d); push(vi[1], d); push(vi[2], d);
    /* side quads a,b,b+d, a+d */
    const pairs: Array<[number, number]> = [[vi[0], vi[1]], [vi[1], vi[2]], [vi[2], vi[0]]];
    for (const [a, b] of pairs) {
      const before = pos.length;
      push(a, zero); push(b, zero); push(b, d);
      push(a, zero); push(b, d); push(a, d);
      if (pos.length !== before + 18) pos.length = before;
    }
  }
  const geo = new THREE.BufferGeometry();
  geo.setAttribute("position", new THREE.BufferAttribute(new Float32Array(pos), 3));
  geo.computeVertexNormals();
  return geo;
}

/* ------------------------------------------------------------------ */
/* Osnap candidates (End / Mid / Cen), capped so hover stays at 60fps  */
/* ------------------------------------------------------------------ */
interface SnapCandidate {
  point: [number, number, number];
  kind: Exclude<OsnapKind, "Grid">;
}
const SNAP_END_CAP = 1100;
const SNAP_MID_CAP = 1100;
const SNAP_CEN_CAP = 300;

function buildSnapCandidates(
  meshes: TriMeshData[],
  curves: CurveData[],
  hiddenIds: ReadonlySet<string>,
): SnapCandidate[] {
  const ends: SnapCandidate[] = [];
  const mids: SnapCandidate[] = [];
  const cens: SnapCandidate[] = [];
  const seenEnd = new Set<string>();
  const seenMid = new Set<string>();
  const seenCen = new Set<string>();
  const keyOf = (p: [number, number, number]) =>
    `${p[0].toFixed(3)},${p[1].toFixed(3)},${p[2].toFixed(3)}`;
  const add = (
    list: SnapCandidate[],
    seen: Set<string>,
    cap: number,
    kind: SnapCandidate["kind"],
    p: [number, number, number],
  ) => {
    if (list.length >= cap) return;
    const key = keyOf(p);
    if (seen.has(key)) return;
    seen.add(key);
    list.push({ point: [p[0], p[1], p[2]], kind });
  };
  const midOf = (
    a: [number, number, number],
    b: [number, number, number],
  ): [number, number, number] => [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2, (a[2] + b[2]) / 2];

  for (const curve of curves) {
    if (!curve.points || curve.points.length === 0) continue;
    const pts: [number, number, number][] = curve.points.map((p) => [p.x, p.y, p.z]);
    add(ends, seenEnd, SNAP_END_CAP, "End", pts[0]);
    if (!curve.closed && pts.length > 1) {
      add(ends, seenEnd, SNAP_END_CAP, "End", pts[pts.length - 1]);
    }
    const segCount = curve.closed ? pts.length : pts.length - 1;
    for (let i = 0; i < segCount; i++) {
      const a = pts[i % pts.length];
      const b = pts[(i + 1) % pts.length];
      add(mids, seenMid, SNAP_MID_CAP, "Mid", midOf(a, b));
    }
    if (curve.closed && pts.length >= 3) {
      const c: [number, number, number] = [0, 0, 0];
      for (const p of pts) {
        c[0] += p[0];
        c[1] += p[1];
        c[2] += p[2];
      }
      add(cens, seenCen, SNAP_CEN_CAP, "Cen", [c[0] / pts.length, c[1] / pts.length, c[2] / pts.length]);
    }
  }

  for (const mesh of meshes) {
    if (hiddenIds.has(mesh.id)) continue;
    if (mesh.positions && mesh.positions.length > 0) {
      let minX = Infinity, minY = Infinity, minZ = Infinity;
      let maxX = -Infinity, maxY = -Infinity, maxZ = -Infinity;
      for (const p of mesh.positions) {
        if (p[0] < minX) minX = p[0];
        if (p[1] < minY) minY = p[1];
        if (p[2] < minZ) minZ = p[2];
        if (p[0] > maxX) maxX = p[0];
        if (p[1] > maxY) maxY = p[1];
        if (p[2] > maxZ) maxZ = p[2];
      }
      if (Number.isFinite(minX)) {
        add(cens, seenCen, SNAP_CEN_CAP, "Cen", [
          (minX + maxX) / 2,
          (minY + maxY) / 2,
          (minZ + maxZ) / 2,
        ]);
      }
    }
    if (mesh.edges && mesh.edges.length >= 2) {
      for (let i = 0; i + 1 < mesh.edges.length; i += 2) {
        const a = mesh.edges[i];
        const b = mesh.edges[i + 1];
        add(ends, seenEnd, SNAP_END_CAP, "End", a);
        add(ends, seenEnd, SNAP_END_CAP, "End", b);
        add(mids, seenMid, SNAP_MID_CAP, "Mid", midOf(a, b));
      }
    } else if (mesh.indices && mesh.indices.length >= 3 && mesh.positions) {
      for (let i = 0; i + 2 < mesh.indices.length; i += 3) {
        const a = mesh.positions[mesh.indices[i]];
        const b = mesh.positions[mesh.indices[i + 1]];
        const c = mesh.positions[mesh.indices[i + 2]];
        if (!a || !b || !c) continue;
        const pairs: Array<[[number, number, number], [number, number, number]]> = [
          [a, b],
          [b, c],
          [c, a],
        ];
        for (const [p, q] of pairs) {
          add(ends, seenEnd, SNAP_END_CAP, "End", p);
          add(ends, seenEnd, SNAP_END_CAP, "End", q);
          add(mids, seenMid, SNAP_MID_CAP, "Mid", midOf(p, q));
        }
      }
    }
  }
  return [...ends, ...mids, ...cens];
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
  ctrlShift: boolean;
  startedOnGumball: boolean;
  startedOnMeshId: string | null;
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
    onRepeatLastCommand,
    onOpenMmbPopup,
    onCursorMove,
    onGumballTransform,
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
    onRepeatLastCommand,
    onOpenMmbPopup,
    onCursorMove,
    onGumballTransform,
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
  /* Interactive Osnap + Ortho + height picking                        */
  /* ---------------------------------------------------------------- */
  function findOsnapHit(clientX: number, clientY: number, preset: CameraPreset): SnapHit | null {
    const a = aidsRef.current;
    if (!a.osnap) return null;
    const filters = a.osnapFilters;
    const enabled: Record<OsnapKind, boolean> = {
      End: filters?.end ?? true,
      Mid: filters?.mid ?? true,
      Cen: filters?.cen ?? true,
      Grid: filters?.grid ?? true,
    };
    if (!enabled.End && !enabled.Mid && !enabled.Cen) return null;
    const pane = panesRef.current.get(preset);
    const el = canvasWrapRef.current;
    if (!pane || !el) return null;
    const rect = el.getBoundingClientRect();
    if (rect.width === 0 || rect.height === 0) return null;
    const paneRect = paneRectForPreset(preset, rect.width, rect.height);
    const pointerX = clientX - rect.left;
    const pointerY = clientY - rect.top;
    const isPerspective = pane.camera instanceof THREE.PerspectiveCamera;
    const camDir = pane.camera.getWorldDirection(new THREE.Vector3());
    const v = new THREE.Vector3();
    const toPoint = new THREE.Vector3();
    const best = new Map<
      Exclude<OsnapKind, "Grid">,
      { point: [number, number, number]; screenX: number; screenY: number; dist2: number }
    >();
    for (const cand of snapCandidatesRef.current) {
      if (!enabled[cand.kind]) continue;
      v.set(cand.point[0], cand.point[1], cand.point[2]);
      if (isPerspective) {
        toPoint.copy(v).sub(pane.camera.position);
        if (camDir.dot(toPoint) <= 0) continue;
      }
      const p = v.project(pane.camera);
      if (!Number.isFinite(p.x) || !Number.isFinite(p.y)) continue;
      const sx = paneRect.left + ((p.x + 1) / 2) * paneRect.width;
      const sy = paneRect.top + ((1 - p.y) / 2) * paneRect.height;
      const dx = sx - pointerX;
      const dy = sy - pointerY;
      const dist2 = dx * dx + dy * dy;
      const osnapRadiusPx = finiteOr(optionsRef.current?.modelingAids.osnapRadiusPx, 14) > 0 ? finiteOr(optionsRef.current?.modelingAids.osnapRadiusPx, 14) : 14;
      if (dist2 > osnapRadiusPx * osnapRadiusPx) continue;
      const prev = best.get(cand.kind);
      if (!prev || dist2 < prev.dist2) {
        best.set(cand.kind, {
          point: [cand.point[0], cand.point[1], cand.point[2]],
          screenX: sx,
          screenY: sy,
          dist2,
        });
      }
    }
    /* Priority End > Mid > Cen (Grid is resolved by the caller). */
    for (const kind of ["End", "Mid", "Cen"] as const) {
      const hit = best.get(kind);
      if (hit) return { point: hit.point, kind, screenX: hit.screenX, screenY: hit.screenY };
    }
    return null;
  }

  function computeInteractivePoint(
    clientX: number,
    clientY: number,
    preset: CameraPreset,
    shiftKey: boolean,
  ): { point: [number, number, number]; snap: SnapHit | null } | null {
    const session = sessionRef.current;
    const pane = panesRef.current.get(preset);
    if (!session || !pane) return null;
    const ndc = ndcForClient(clientX, clientY, preset);
    if (!ndc) return null;
    const ray = new THREE.Raycaster();
    ray.setFromCamera(ndc, pane.camera);
    const a = aidsRef.current;
    const step = a.gridSnapStep;

    if (session.pickConstraint.kind === "height") {
      const base = session.pickConstraint.basePoint;
      const camDir = pane.camera.getWorldDirection(new THREE.Vector3());
      /* Vertical plane through basePoint, normal = horizontal camera forward. */
      const normal = new THREE.Vector3(camDir.x, camDir.y, 0);
      if (normal.lengthSq() < 1e-8) {
        /* Top view looks along Z: height on a vertical plane is degenerate. */
        return { point: [base[0], base[1], base[2]], snap: null };
      }
      normal.normalize();
      const baseVec = new THREE.Vector3(base[0], base[1], base[2]);
      const plane = new THREE.Plane(normal, -normal.dot(baseVec));
      const hit = new THREE.Vector3();
      if (!ray.ray.intersectPlane(plane, hit)) {
        return { point: [base[0], base[1], base[2]], snap: null };
      }
      let z = hit.z;
      if (a.gridSnap && step > 0) z = Math.round(z / step) * step;
      return { point: [base[0], base[1], z], snap: null };
    }

    const picked = session.pickedPoints;
    const last = picked.length > 0 ? picked[picked.length - 1] : null;
    const zPlane = a.planar && last ? last[2] : 0;
    const plane = new THREE.Plane(new THREE.Vector3(0, 0, 1), -zPlane);
    const hit = new THREE.Vector3();
    if (!ray.ray.intersectPlane(plane, hit)) return null;

    const snap = findOsnapHit(clientX, clientY, preset);
    if (snap) return { point: [snap.point[0], snap.point[1], snap.point[2]], snap };

    let x = hit.x;
    let y = hit.y;
    let lockAxis: "x" | "y" | null = null;
    let orthoLockedPoint: [number, number] | null = null;
    /* Shift temporarily toggles Ortho, exactly like Rhino. Angle snap honours
       options.modelingAids.orthoAngleDeg (15/30/45/90, default 90). */
    const orthoActive = Boolean(a.ortho) !== Boolean(shiftKey);
    const orthoAngleDegRaw = finiteOr(optionsRef.current?.modelingAids.orthoAngleDeg, 90);
    const orthoAngleDeg = orthoAngleDegRaw > 0 ? orthoAngleDegRaw : 90;
    if (orthoActive && last) {
      if (orthoAngleDeg >= 89) {
        if (Math.abs(x - last[0]) >= Math.abs(y - last[1])) {
          y = last[1];
          lockAxis = "y";
        } else {
          x = last[0];
          lockAxis = "x";
        }
      } else {
        const dx0 = x - last[0];
        const dy0 = y - last[1];
        const len0 = Math.hypot(dx0, dy0);
        if (len0 > 1e-9) {
          const ang = Math.atan2(dy0, dx0);
          const snapped = Math.round(THREE.MathUtils.radToDeg(ang) / orthoAngleDeg) * orthoAngleDeg;
          const rad = THREE.MathUtils.degToRad(snapped);
          x = last[0] + Math.cos(rad) * len0;
          y = last[1] + Math.sin(rad) * len0;
          orthoLockedPoint = [x, y];
        }
      }
    }

    const filtersGrid = a.osnapFilters?.grid ?? true;
    const gridActive = a.gridSnap || (a.osnap && filtersGrid);
    if (gridActive && step > 0) {
      x = Math.round(x / step) * step;
      y = Math.round(y / step) * step;
      /* Keep the Ortho-locked coordinate exact after grid snapping. */
      if (lockAxis === "x" && last) x = last[0];
      if (lockAxis === "y" && last) y = last[1];
      if (orthoLockedPoint) { x = orthoLockedPoint[0]; y = orthoLockedPoint[1]; }
    }

    let gridSnapHit: SnapHit | null = null;
    if (a.osnap && filtersGrid && gridActive && step > 0) {
      const el = canvasWrapRef.current;
      if (el) {
        const elRect = el.getBoundingClientRect();
        const paneRect = paneRectForPreset(preset, elRect.width, elRect.height);
        const projected = projectToContainer(new THREE.Vector3(x, y, zPlane), pane.camera, paneRect);
        if (projected) {
          const dx = projected.x - (clientX - elRect.left);
          const dy = projected.y - (clientY - elRect.top);
          const gridOsnapR = finiteOr(optionsRef.current?.modelingAids.osnapRadiusPx, 14) > 0 ? finiteOr(optionsRef.current?.modelingAids.osnapRadiusPx, 14) : 14;
          if (dx * dx + dy * dy <= gridOsnapR * gridOsnapR) {
            gridSnapHit = {
              point: [x, y, zPlane],
              kind: "Grid",
              screenX: projected.x,
              screenY: projected.y,
            };
          }
        }
      }
    }
    return { point: [x, y, zPlane], snap: gridSnapHit };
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
      const prismGeo = buildPushPullPrismGeometry(mesh, sub, distance);
      const subColor = parseColorSafe(optionsRef.current?.appearance.subObjectColor, 0xffae00);
      const prismMat = new THREE.MeshBasicMaterial({
        color: subColor,
        transparent: true,
        opacity: 0.32,
        depthTest: false,
        side: THREE.DoubleSide,
      });
      const prism = new THREE.Mesh(prismGeo, prismMat);
      prism.name = "PushPullPreviewPrism";
      prism.renderOrder = 13;
      group.add(prism);
      const edgePts = subObjectBoundaryPoints(mesh, sub, normal.clone().multiplyScalar(distance));
      if (edgePts.length >= 6) {
        const eGeo = new THREE.BufferGeometry();
        eGeo.setAttribute("position", new THREE.BufferAttribute(new Float32Array(edgePts), 3));
        const eMat = new THREE.LineBasicMaterial({ color: 0xffd84d, transparent: true, opacity: 0.95, depthTest: false });
        const edges = new THREE.LineSegments(eGeo, eMat);
        edges.name = "PushPullPreviewTopEdges";
        edges.renderOrder = 14;
        group.add(edges);
      }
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
    /* Sub-object PushPull commit */
    if (subObjectDragRef.current.active) {
      const sub = subObjectRef.current;
      const pivot = pivotRef.current;
      const distance = subObjectDragRef.current.distance;
      subObjectDragRef.current = { active: false, startCentroid: new THREE.Vector3(), distance: 0 };
      gumballDraggingRef.current = false;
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
    const axesGroup = new THREE.Group();
    axesGroup.name = "RhinoAxes";
    const origin = new THREE.Vector3(0, 0, 0);
    const ax = new THREE.ArrowHelper(new THREE.Vector3(1, 0, 0), origin, 22, 0xd9534f, 3, 1.6);
    const ay = new THREE.ArrowHelper(new THREE.Vector3(0, 1, 0), origin, 22, 0x5cb85c, 3, 1.6);
    const az = new THREE.ArrowHelper(new THREE.Vector3(0, 0, 1), origin, 22, 0x3d7bd9, 3, 1.6);
    axesGroup.add(ax, ay, az);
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
      let roughness = 0.52;
      let metalness = 0.22;
      let transparent = false;
      let opacity = 1;
      let depthWrite = true;
      let wireframe = false;
      let castShadow = false;
      let receiveShadow = false;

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
        /* PBR Architectural Render: per-object arch material + real sun shadows. */
        const archProps = archPropsMapRef.current?.[mesh.id];
        let archDef: ReturnType<typeof getArchMaterial> | undefined;
        try {
          archDef = getArchMaterial(archProps?.materialId);
        } catch {
          archDef = undefined;
        }
        roughness = archProps?.customRoughness ?? archDef?.roughness ?? 0.34;
        metalness = archProps?.customMetalness ?? archDef?.metalness ?? 0.04;
        opacity = archProps?.customOpacity ?? archDef?.opacity ?? 1;
        transparent = Boolean(archDef?.transparent) || opacity < 1;
        if (opacity < 1) depthWrite = false;
        if (archProps?.customColor) {
          color = parseColorSafe(archProps.customColor, 0xffffff);
        } else if (archProps && archDef) {
          color = parseColorSafe(archDef.color, 0xffffff);
        }
        /* Without arch props, keep the mesh/layer colour but take PBR response. */
        castShadow = true;
        receiveShadow = true;
      } else if (displayMode === "arctic") {
        /* Rhino iconic white-model maquette: matte plaster, soft shadows, no edges. */
        color = new THREE.Color("#f5f6f8");
        roughness = 0.94;
        metalness = 0.0;
        castShadow = true;
        receiveShadow = true;
      } else if (displayMode === "technical") {
        color = new THREE.Color("#fbfcfd");
        roughness = 0.95;
        metalness = 0.0;
      } else if (displayMode === "pen") {
        color = new THREE.Color("#f6f1e6");
        roughness = 0.95;
        metalness = 0.0;
      }

      if (displayMode === "xray" && !isLocked) {
        /* keep pre-lift below via lerp after mode colour chosen */
      }
      if (isLocked) {
        color.lerp(new THREE.Color(LOCKED_GRAY), 0.55);
        roughness = 0.9;
        metalness = 0.02;
      }
      if (isSelected) color.lerp(new THREE.Color(SELECTION_YELLOW), 0.32);
      if (displayMode === "xray" && !isLocked) color.lerp(new THREE.Color(0xffffff), 0.2);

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
      threeMesh.castShadow = castShadow;
      threeMesh.receiveShadow = receiveShadow;
      model.add(threeMesh);
      records.push({
        id: mesh.id,
        object: threeMesh,
        box: geo.boundingBox ? geo.boundingBox.clone() : new THREE.Box3(),
      });

      /* Edge overlay per mode, honouring displayOverrides.showEdges/edgeOpacity.
         Rendered & Arctic hide edges except the selection highlight. */
      const overrides = optionsRef.current?.displayOverrides;
      const edgeOpacityOverride = overrides && typeof overrides.edgeOpacity === "number" && Number.isFinite(overrides.edgeOpacity) ? overrides.edgeOpacity : undefined;
      let showEdges: boolean;
      let edgeColor: THREE.Color;
      let edgeOpacity: number;
      if (displayMode === "rendered" || displayMode === "arctic") {
        showEdges = isSelected;
        edgeColor = new THREE.Color(SELECTION_YELLOW);
        edgeOpacity = 1;
      } else if (displayMode === "technical") {
        showEdges = overrides?.showEdges !== false;
        edgeColor = isSelected ? new THREE.Color(SELECTION_YELLOW) : new THREE.Color("#1a202c");
        edgeOpacity = isSelected ? 1 : (edgeOpacityOverride ?? 0.92);
      } else if (displayMode === "pen") {
        showEdges = overrides?.showEdges !== false;
        edgeColor = isSelected ? new THREE.Color(SELECTION_YELLOW) : new THREE.Color("#231f1a");
        edgeOpacity = isSelected ? 1 : (edgeOpacityOverride ?? 0.95);
      } else {
        showEdges = overrides?.showEdges !== false;
        edgeColor = isSelected
          ? new THREE.Color(SELECTION_YELLOW)
          : isLocked
            ? new THREE.Color(0x77828d)
            : baseColor.clone().multiplyScalar(0.42);
        const modeOpacity = isLocked
          ? 0.55
          : displayMode === "xray"
            ? 0.95
            : displayMode === "ghosted"
              ? 0.85
              : displayMode === "wireframe"
                ? 0.95
                : isSelected
                  ? 1
                  : 0.6;
        edgeOpacity = edgeOpacityOverride !== undefined && !isSelected ? edgeOpacityOverride : modeOpacity;
      }
      if (showEdges) {
        const eMat = new THREE.LineBasicMaterial({
          color: edgeColor,
          transparent: true,
          opacity: edgeOpacity,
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
  }, [
    result,
    extraMeshes,
    extraCurves,
    displayMode,
    hiddenMeshIds,
    lockedMeshIds,
    selectedMeshIds,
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
    snapCandidatesRef.current = buildSnapCandidates(meshes, curves, new Set(hiddenMeshIds));
  }, [result, extraMeshes, extraCurves, hiddenMeshIds]);

  /* Live rubber-band preview: curves / ghost meshes / guides / markers. */
  useEffect(() => {
    const group = previewGroupRef.current;
    if (!group) return;
    while (group.children.length > 0) {
      const child = group.children[0];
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
    const normal = new THREE.Vector3(...sub.normal);
    if (normal.lengthSq() < 1e-14) normal.set(0, 0, 1);
    normal.normalize();
    const offset = normal.clone().multiplyScalar(0.015);
    const indices = mesh.indices ?? [];
    const posArr: number[] = [];
    for (const t of sub.triangleIndices) {
      const vi = [indices[t * 3], indices[t * 3 + 1], indices[t * 3 + 2]];
      for (const vIdx of vi) {
        const p = subObjectVertex(mesh, vIdx);
        if (!p) continue;
        posArr.push(p[0] + offset.x, p[1] + offset.y, p[2] + offset.z);
      }
    }
    if (posArr.length < 9) return;
    const fillColor = parseColorSafe(subObjectColorOpt || optionsRef.current?.appearance.subObjectColor || "#ffae00", 0xffae00);
    const fillGeo = new THREE.BufferGeometry();
    fillGeo.setAttribute("position", new THREE.BufferAttribute(new Float32Array(posArr), 3));
    fillGeo.computeVertexNormals();
    const fillMat = new THREE.MeshBasicMaterial({
      color: fillColor,
      transparent: true,
      opacity: 0.45,
      depthTest: false,
      side: THREE.DoubleSide,
    });
    const fill = new THREE.Mesh(fillGeo, fillMat);
    fill.name = "SubObjectHighlightFill";
    fill.renderOrder = 12;
    group.add(fill);
    const boundary = subObjectBoundaryPoints(mesh, sub, offset);
    if (boundary.length >= 6) {
      const bGeo = new THREE.BufferGeometry();
      bGeo.setAttribute("position", new THREE.BufferAttribute(new Float32Array(boundary), 3));
      const bMat = new THREE.LineBasicMaterial({ color: 0xffe14d, transparent: true, opacity: 0.98, depthTest: false });
      const lines = new THREE.LineSegments(bGeo, bMat);
      lines.name = "SubObjectHighlightBoundary";
      lines.renderOrder = 13;
      group.add(lines);
    }
    const arrowLen = THREE.MathUtils.clamp(Math.sqrt(Math.max(sub.area || 1, 0.0001)), 1.2, 6);
    const centroid = new THREE.Vector3(...sub.centroid).addScaledVector(normal, 0.03);
    const arrow = new THREE.ArrowHelper(normal, centroid, arrowLen, 0xffd84d, Math.min(0.6, arrowLen * 0.3), 0.3);
    arrow.name = "SubObjectNormalArrow";
    arrow.renderOrder = 14;
    group.add(arrow);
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
      let pickedId: string | null = null;
      if (e.button === 0 && !grabbedGumball && !interactiveAtDown) {
        pickedId = pickAt(e.clientX, e.clientY, pane);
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
        startedOnEmpty: e.button === 0 && !interactiveAtDown && !grabbedGumball && pickedId === null && !ctrlShiftSub,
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
              setHoverScreen({ x: e.clientX - rect.left, y: e.clientY - rect.top });
              setHoverSnap(computed.snap);
              callbacksRef.current.onViewportHoverPoint?.(computed.point, computed.snap);
            } else {
              setHoverScreen(null);
              setHoverSnap(null);
            }
          } else {
            emitCursorMove(e.clientX, e.clientY, pane ?? activePaneRef.current);
          }
        } else if (sessionRef.current) {
          setHoverScreen(null);
          setHoverSnap(null);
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
          const computed = computeInteractivePoint(e.clientX, e.clientY, down.pane, e.shiftKey);
          if (computed) {
            const rect = wrap.getBoundingClientRect();
            setHoverScreen({ x: e.clientX - rect.left, y: e.clientY - rect.top });
            setHoverSnap(computed.snap);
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
    const onLeave = () => {
      setHoverSnap(null);
      setHoverScreen(null);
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
  const gumballActive = aids.gumball && !interactiveSession && (selectedMeshIds.length > 0 || !!subObjectSelection);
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
            : "RMB orbit / pan · Shift+RMB pan / orbit · Ctrl+RMB & wheel zoom · RMB click repeat · MMB popup · Ctrl+Shift+Click face: sub-object · drag empty: blue window / green crossing"}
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
