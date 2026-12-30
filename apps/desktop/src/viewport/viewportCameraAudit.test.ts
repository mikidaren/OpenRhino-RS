import { describe, expect, it } from "vitest";
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import {
  applyOrbitSphericalDelta,
  clientToPaneNdc,
  dollyPaneByDragDelta,
  fitCameraToBounds,
  orbitDeltaAngles,
  panCameraByDelta,
  zoomTowardCursor,
  type PaneState,
} from "./cameraController";
import {
  computeModelBox,
  computeSelectedBox,
  containerSize,
  viewportSurface,
  type BoxRecordLike,
} from "./cameraFitting";
import { clippingSectionFrameCorners, type ClippingSectionState } from "./clippingSectionFrame";
import { committedWorldFitBounds, type CommittedFitGeometry } from "./committedWorldFitBounds";
import {
  cplanePointToWorld,
  cplaneZAxis,
  normalizeCPlane,
  projectToCPlane,
  WORLD_TOP_CPLANE,
} from "./cplane";

function pane(preset: "perspective" | "top" = "perspective"): PaneState {
  const camera = preset === "perspective"
    ? new THREE.PerspectiveCamera(45, 1.5, 0.1, 5000)
    : new THREE.OrthographicCamera(-1, 1, 1, -1, 0.1, 5000);
  const controls = {
    target: new THREE.Vector3(),
    update() {},
    minDistance: 0.5,
    maxDistance: 2000,
    minZoom: 0.02,
    maxZoom: 200,
    enableDamping: false,
    autoRotate: false,
  } as unknown as PaneState["controls"];
  return { preset, camera, target: new THREE.Vector3(), controls, viewHeight: 100 };
}

describe("viewport camera audit", () => {
  it("fitCameraToBounds ignores empty and non-finite boxes", () => {
    const p = pane();
    const before = p.camera.position.clone();
    fitCameraToBounds(p, new THREE.Box3(), true, 1);
    fitCameraToBounds(p, new THREE.Box3(new THREE.Vector3(Infinity, 0, 0), new THREE.Vector3(1, 1, 1)), true, 1);
    expect(Number.isFinite(p.camera.position.x)).toBe(true);
    expect(p.camera.position.distanceTo(before)).toBeLessThan(1e-9);
  });

  it("orbit math avoids NaN for zero distance and bad viewport sizes", () => {
    const p = pane();
    const target = p.camera.position.clone();
    applyOrbitSphericalDelta(p.camera, target, 10, 10, 0);
    expect(Number.isFinite(p.camera.position.x)).toBe(true);
    const angles = orbitDeltaAngles(5, 5, NaN);
    expect(Number.isFinite(angles.theta)).toBe(true);
    expect(Number.isFinite(angles.phi)).toBe(true);
  });

  it("pan math avoids NaN when target equals position", () => {
    const p = pane();
    p.camera.position.set(0, 0, 0);
    p.target.set(0, 0, 0);
    panCameraByDelta(p.camera as any, p.target, 5, 5, 100);
    expect(Number.isFinite(p.camera.position.x)).toBe(true);
  });

  it("zoomTowardCursor sanitizes orthographic zoom bounds", () => {
    const p = pane("top");
    (p.camera as THREE.OrthographicCamera).zoom = -1;
    zoomTowardCursor(p.camera as any, p.target, new THREE.Vector3(0, 0, 0), 2, 0, -5);
    const z = (p.camera as THREE.OrthographicCamera).zoom;
    expect(Number.isFinite(z)).toBe(true);
    expect(z).toBeGreaterThan(0);
  });

  it("dollyPaneByDragDelta sanitizes orthographic zoom bounds", () => {
    const p = pane("top");
    (p.camera as THREE.OrthographicCamera).zoom = 0;
    (p.controls as any).minZoom = 0;
    (p.controls as any).maxZoom = 0;
    dollyPaneByDragDelta(p, 10);
    const z = (p.camera as THREE.OrthographicCamera).zoom;
    expect(Number.isFinite(z)).toBe(true);
    expect(z).toBeGreaterThan(0);
  });

  it("clientToPaneNdc rejects non-positive dimensions", () => {
    expect(clientToPaneNdc(1, 1, { left: 0, top: 0, width: 0, height: 10 }, { left: 0, top: 0, width: 10, height: 10 } as any)).toBeNull();
    expect(clientToPaneNdc(1, 1, { left: 0, top: 0, width: 10, height: 10 }, { left: 0, top: 0, width: -5, height: 10 } as any)).toBeNull();
  });

  it("containerSize and viewportSurface handle bad inputs", () => {
    expect(containerSize(null)).toEqual({ w: 1, h: 1 });
    expect(containerSize({ clientWidth: 0, clientHeight: -3 } as any)).toEqual({ w: 1, h: 1 });
    expect(viewportSurface(undefined, null)).toBeUndefined();
  });

  it("computeModelBox rejects non-finite bounds", () => {
    const box = new THREE.Box3(new THREE.Vector3(0, 0, 0), new THREE.Vector3(Infinity, 1, 1));
    expect(computeModelBox(null, false, null, box)).toBeNull();
    expect(computeModelBox(null, false, box, null)).toBeNull();
  });

  it("computeSelectedBox skips invalid records", () => {
    const obj = new THREE.Object3D();
    const rec: BoxRecordLike = { id: "a", object: obj, box: new THREE.Box3(new THREE.Vector3(0, 0, 0), new THREE.Vector3(Infinity, 1, 1)) };
    const res = computeSelectedBox({ records: [rec], selectedIds: ["a"] });
    expect(res).toBeNull();
  });

  it("clippingSectionFrameCorners handles degenerate axes and bad sizes", () => {
    const s: ClippingSectionState = {
      id: "x", name: "Section", origin: { x: NaN, y: 1, z: 2 } as any,
      normal: { x: 0, y: 0, z: 0 } as any,
      xAxis: { x: 0, y: 0, z: 0 } as any,
      yAxis: { x: 0, y: 1, z: 0 } as any,
      enabled: true, visible: true, showDrawing: true, flip: false,
      cutCurves: [], svg: "", extractedCurveIds: [], meshIds: [], createdAt: 0,
    };
    const corners = clippingSectionFrameCorners(s, NaN);
    expect(corners.every((c) => Number.isFinite(c.x) && Number.isFinite(c.y) && Number.isFinite(c.z))).toBe(true);
    // invalid size falls back to 60
    expect(clippingSectionFrameCorners({ ...s, origin: { x: 0, y: 0, z: 0 }, xAxis: { x: 1, y: 0, z: 0 }, yAxis: { x: 0, y: 1, z: 0 } } as any, 0)).toHaveLength(4);
  });

  it("committedWorldFitBounds handles empty and non-finite inputs", () => {
    expect(committedWorldFitBounds([])).toBeNull();
    expect(committedWorldFitBounds(null as any)).toBeNull();
    const invalid: CommittedFitGeometry = { positions: [[Infinity, 0, 0]] };
    expect(committedWorldFitBounds([invalid])).toBeNull();
    const basisBad: CommittedFitGeometry = {
      positions: [[0, 0, 0]],
      placement: {
        origin: { x: NaN, y: 0, z: 0 },
        x_axis: { x: 1, y: 0, z: 0 },
        y_axis: { x: 0, y: 1, z: 0 },
        normal: { x: 0, y: 0, z: 1 },
      },
    };
    expect(committedWorldFitBounds([basisBad])).toBeNull();
  });

  it("cplane helpers handle singular bases and NaN", () => {
    const cp = normalizeCPlane({
      name: "bad",
      origin: [NaN, 1, 2],
      xAxis: [0, 0, 0],
      yAxis: [0, 0, 0],
    });
    expect(Number.isFinite(cp.xAxis[0])).toBe(true);
    // orthonormal check
    const dot = cp.xAxis[0] * cp.yAxis[0] + cp.xAxis[1] * cp.yAxis[1] + cp.xAxis[2] * cp.yAxis[2];
    expect(Math.abs(dot)).toBeLessThan(1e-9);
    const z = cplaneZAxis(cp);
    expect(Number.isFinite(z[0]) && Number.isFinite(z[1]) && Number.isFinite(z[2])).toBe(true);
    const proj = projectToCPlane(cp, [NaN, NaN, NaN]);
    expect(Number.isFinite(proj.u)).toBe(true);
    expect(Number.isFinite(proj.v)).toBe(true);
    const world = cplanePointToWorld(cp, NaN, Infinity);
    expect(world.every(Number.isFinite)).toBe(true);
    expect(WORLD_TOP_CPLANE.name).toBe("World Top");
  });
});