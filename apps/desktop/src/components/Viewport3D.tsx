import { useCallback, useEffect, useRef } from "react";
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { Maximize2, MousePointer2 } from "lucide-react";
import type {
  CameraPreset,
  DisplayMode,
  EvaluationResult,
  TriMeshData,
} from "../types/blueprint";

export interface Viewport3DProps {
  result: EvaluationResult | null;
  displayMode: DisplayMode;
  cameraPreset: CameraPreset;
  hiddenMeshIds?: string[];
  selectedMeshId?: string | null;
  fitSignal?: number;
  onDisplayModeChange?: (mode: DisplayMode) => void;
  onCameraPresetChange?: (preset: CameraPreset) => void;
  onSelectMesh?: (id: string | null) => void;
}

const DISPLAY_MODES: { id: DisplayMode; label: string }[] = [
  { id: "shaded", label: "Shaded" },
  { id: "wireframe", label: "Wireframe" },
  { id: "ghosted", label: "Ghosted" },
  { id: "xray", label: "X-Ray" },
];

const CAMERA_PRESETS: { id: CameraPreset; label: string }[] = [
  { id: "perspective", label: "Perspective" },
  { id: "top", label: "Top" },
  { id: "front", label: "Front" },
  { id: "right", label: "Right" },
];

const CYAN = 0x35d3f5;
const AMBER = 0xf5b93d;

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

function presetDirection(preset: CameraPreset): THREE.Vector3 {
  switch (preset) {
    case "top":
      return new THREE.Vector3(0, -0.025, 1).normalize();
    case "front":
      return new THREE.Vector3(0, -1, 0.03).normalize();
    case "right":
      return new THREE.Vector3(1, 0, 0.03).normalize();
    default:
      return new THREE.Vector3(1, -1, 0.62).normalize();
  }
}

export default function Viewport3D({
  result,
  displayMode,
  cameraPreset,
  hiddenMeshIds = [],
  selectedMeshId = null,
  fitSignal = 0,
  onDisplayModeChange,
  onCameraPresetChange,
  onSelectMesh,
}: Viewport3DProps) {
  const mountRef = useRef<HTMLDivElement | null>(null);
  const canvasWrapRef = useRef<HTMLDivElement | null>(null);
  const rendererRef = useRef<THREE.WebGLRenderer | null>(null);
  const sceneRef = useRef<THREE.Scene | null>(null);
  const cameraRef = useRef<THREE.PerspectiveCamera | null>(null);
  const controlsRef = useRef<OrbitControls | null>(null);
  const modelRef = useRef<THREE.Group | null>(null);
  const pickMeshesRef = useRef<THREE.Mesh[]>([]);
  const downPosRef = useRef<{ x: number; y: number } | null>(null);
  const lastSignatureRef = useRef<string>("");
  const presetRef = useRef<CameraPreset>(cameraPreset);
  presetRef.current = cameraPreset;

  const fitView = useCallback((usePresetDir: boolean) => {
    const camera = cameraRef.current;
    const controls = controlsRef.current;
    const model = modelRef.current;
    if (!camera || !controls || !model) return;
    const box = new THREE.Box3().setFromObject(model);
    const has = !box.isEmpty() && Number.isFinite(box.max.x);
    const center = has
      ? box.getCenter(new THREE.Vector3())
      : new THREE.Vector3(0, 0, 10);
    const sphere = has ? box.getBoundingSphere(new THREE.Sphere()) : null;
    const radius = sphere ? Math.max(sphere.radius, 1) : 30;
    const fov = THREE.MathUtils.degToRad(camera.fov);
    const dist = Math.max(18, (radius / Math.sin(fov / 2)) * 1.12);
    let dir: THREE.Vector3;
    if (usePresetDir) {
      dir = presetDirection(presetRef.current);
    } else {
      const cur = camera.position.clone().sub(controls.target);
      dir = cur.lengthSq() > 0.001 ? cur.normalize() : presetDirection(presetRef.current);
    }
    camera.position.copy(center).addScaledVector(dir, dist);
    controls.target.copy(center);
    camera.up.set(0, 0, 1);
    camera.lookAt(center);
    controls.update();
  }, []);

  /* ---------- one-time Three.js setup ---------- */
  useEffect(() => {
    const mount = canvasWrapRef.current;
    if (!mount) return;

    const renderer = new THREE.WebGLRenderer({ antialias: true, powerPreference: "high-performance" });
    renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    renderer.setSize(mount.clientWidth || 1, mount.clientHeight || 1);
    renderer.outputColorSpace = THREE.SRGBColorSpace;
    mount.appendChild(renderer.domElement);
    rendererRef.current = renderer;

    const scene = new THREE.Scene();
    scene.background = new THREE.Color(0x0d1013);
    sceneRef.current = scene;

    const camera = new THREE.PerspectiveCamera(
      45,
      (mount.clientWidth || 1) / Math.max(1, mount.clientHeight || 1),
      0.1,
      3000,
    );
    camera.up.set(0, 0, 1); // Z-up CAD camera (Rhino / FreeCAD convention)
    camera.position.set(46, -46, 34);
    cameraRef.current = camera;

    const controls = new OrbitControls(camera, renderer.domElement);
    controls.enableDamping = true;
    controls.dampingFactor = 0.09;
    controls.screenSpacePanning = false;
    controls.maxDistance = 1200;
    controls.minDistance = 0.5;
    controls.target.set(0, 0, 10);
    controlsRef.current = controls;

    /* Lights: hemisphere fill + directional key / rim */
    const hemi = new THREE.HemisphereLight(0xdfe9ff, 0x33291d, 1.05);
    scene.add(hemi);
    const key = new THREE.DirectionalLight(0xfff2df, 2.4);
    key.position.set(55, -42, 85);
    scene.add(key);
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
    scene.add(gridGroup);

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

    const resize = () => {
      const w = mount.clientWidth || 1;
      const h = mount.clientHeight || 1;
      camera.aspect = w / h;
      camera.updateProjectionMatrix();
      renderer.setSize(w, h);
    };
    const ro = new ResizeObserver(resize);
    ro.observe(mount);
    resize();

    let raf = 0;
    const loop = () => {
      raf = requestAnimationFrame(loop);
      controls.update();
      renderer.render(scene, camera);
    };
    loop();

    return () => {
      cancelAnimationFrame(raf);
      ro.disconnect();
      controls.dispose();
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
      cameraRef.current = null;
      controlsRef.current = null;
      modelRef.current = null;
    };
  }, []);

  /* ---------- rebuild model on result / display changes ---------- */
  useEffect(() => {
    const model = modelRef.current;
    if (!model) return;
    const hidden = new Set(hiddenMeshIds);
    // clear previous
    while (model.children.length > 0) {
      const child = model.children[0];
      model.remove(child);
      disposeObject(child);
    }
    pickMeshesRef.current = [];

    const meshes: TriMeshData[] = result?.meshes ?? [];
    const curves = result?.curves ?? [];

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

      const color = meshColor(mesh.color);
      const selected = mesh.id === selectedMeshId;
      const mat = new THREE.MeshStandardMaterial({
        color,
        roughness: displayMode === "wireframe" ? 0.85 : 0.52,
        metalness: displayMode === "ghosted" || displayMode === "xray" ? 0.05 : 0.22,
        side: THREE.DoubleSide,
        wireframe: displayMode === "wireframe",
        transparent: displayMode === "ghosted" || displayMode === "xray",
        opacity:
          displayMode === "ghosted" ? 0.3 : displayMode === "xray" ? 0.16 : 1,
        depthWrite: !(displayMode === "ghosted" || displayMode === "xray"),
        emissive: selected ? new THREE.Color(0x8a5a00) : new THREE.Color(0x000000),
        emissiveIntensity: selected ? 0.55 : 0,
      });
      const threeMesh = new THREE.Mesh(geo, mat);
      threeMesh.name = mesh.name || mesh.id;
      threeMesh.userData.meshId = mesh.id;
      threeMesh.userData.meshIndex = meshIndex;
      model.add(threeMesh);
      pickMeshesRef.current.push(threeMesh);

      /* Crisp Rhino wireframe / isocurve edges */
      if (mesh.edges && mesh.edges.length >= 2) {
        const ePos = new Float32Array(mesh.edges.length * 3);
        mesh.edges.forEach((p, i) => {
          ePos[i * 3] = p[0];
          ePos[i * 3 + 1] = p[1];
          ePos[i * 3 + 2] = p[2];
        });
        const eGeo = new THREE.BufferGeometry();
        eGeo.setAttribute("position", new THREE.BufferAttribute(ePos, 3));
        const edgeColor = selected
          ? new THREE.Color(0xffc44d)
          : color.clone().multiplyScalar(0.42);
        const eMat = new THREE.LineBasicMaterial({
          color: edgeColor,
          transparent: true,
          opacity:
            displayMode === "xray" ? 0.95 : displayMode === "ghosted" ? 0.85 : displayMode === "wireframe" ? 0.9 : 0.6,
          depthTest: true,
        });
        const lines = new THREE.LineSegments(eGeo, eMat);
        lines.name = `${threeMesh.name}__edges`;
        model.add(lines);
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

    // Auto fit only when the object set signature changes (not on every slider tick)
    const signature = meshes.map((m) => m.id).join("|") + `#${curves.length}`;
    if (signature !== lastSignatureRef.current) {
      const first = lastSignatureRef.current === "";
      lastSignatureRef.current = signature;
      if (meshes.length > 0 || curves.length > 0) {
        requestAnimationFrame(() => fitView(first ? true : false));
      }
    }
  }, [result, displayMode, hiddenMeshIds, selectedMeshId, fitView]);

  /* ---------- camera preset ---------- */
  useEffect(() => {
    fitView(true);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [cameraPreset]);

  /* ---------- external fit signal (ZoomExtents command) ---------- */
  useEffect(() => {
    if (fitSignal > 0) fitView(true);
  }, [fitSignal, fitView]);

  /* ---------- click-to-select picking ---------- */
  useEffect(() => {
    const mount = canvasWrapRef.current;
    if (!mount) return;
    const el = mount;
    const onDown = (e: PointerEvent) => {
      downPosRef.current = { x: e.clientX, y: e.clientY };
    };
    const onUp = (e: PointerEvent) => {
      const d = downPosRef.current;
      downPosRef.current = null;
      if (!d || !onSelectMesh) return;
      if (Math.hypot(e.clientX - d.x, e.clientY - d.y) > 5) return;
      const camera = cameraRef.current;
      const renderer = rendererRef.current;
      if (!camera || !renderer) return;
      const rect = renderer.domElement.getBoundingClientRect();
      if (rect.width === 0 || rect.height === 0) return;
      const ndx = ((e.clientX - rect.left) / rect.width) * 2 - 1;
      const ndy = -(((e.clientY - rect.top) / rect.height) * 2 - 1);
      const ray = new THREE.Raycaster();
      ray.setFromCamera(new THREE.Vector2(ndx, ndy), camera);
      const hits = ray.intersectObjects(pickMeshesRef.current, false);
      if (hits.length > 0) {
        const id = hits[0].object.userData.meshId as string | undefined;
        onSelectMesh(id ?? null);
      } else {
        onSelectMesh(null);
      }
    };
    el.addEventListener("pointerdown", onDown);
    el.addEventListener("pointerup", onUp);
    return () => {
      el.removeEventListener("pointerdown", onDown);
      el.removeEventListener("pointerup", onUp);
    };
  }, [onSelectMesh]);

  const triangleCount = (result?.meshes ?? []).reduce(
    (sum, m) => sum + Math.floor((m.indices?.length ?? 0) / 3),
    0,
  );
  const vertexCount = (result?.meshes ?? []).reduce((s, m) => s + (m.positions?.length ?? 0), 0);
  const objectCount = (result?.meshes ?? []).length + (result?.curves ?? []).length;
  const selectedMesh = (result?.meshes ?? []).find((m) => m.id === selectedMeshId) ?? null;

  return (
    <div className="viewport3d" ref={mountRef}>
      <div className="viewport3d-canvas" ref={canvasWrapRef} />

      {/* Top-left view-preset HUD */}
      <div className="vp-hud vp-hud--top-left">
        <div className="vp-hud__group" role="group" aria-label="Camera preset">
          {CAMERA_PRESETS.map((p) => (
            <button
              key={p.id}
              type="button"
              className={`vp-pill${cameraPreset === p.id ? " is-active" : ""}`}
              onClick={() => onCameraPresetChange?.(p.id)}
              title={`Set ${p.label} view`}
            >
              {p.label}
            </button>
          ))}
        </div>
        <button
          type="button"
          className="vp-pill vp-pill--action"
          onClick={() => fitView(true)}
          title="Zoom Extents (fit all objects)"
        >
          <Maximize2 size={12} /> Zoom Extents
        </button>
      </div>

      {/* Top-right selection HUD */}
      {selectedMesh && (
        <div className="vp-hud vp-hud--top-right">
          <span className="vp-chip">
            <MousePointer2 size={11} /> {selectedMesh.name || selectedMesh.id}
            <span className="vp-chip__dim">· {selectedMesh.layer}</span>
          </span>
        </div>
      )}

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
          {result?.freecad_sync_requested && <span className="vp-stats__sync">FreeCAD sync requested</span>}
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
        <span className="vp-hint">Drag orbit · Right-drag / Ctrl-drag pan · Wheel zoom · Click object to select</span>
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
