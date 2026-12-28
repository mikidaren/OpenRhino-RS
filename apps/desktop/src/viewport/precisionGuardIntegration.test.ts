import { describe, expect, it, vi } from "vitest";
import * as THREE from "three";
import { DEFAULT_AIDS } from "../app/constants";
import { DEFAULT_RHINO_OPTIONS } from "../rhino/arch";
import type { CameraPreset, InteractiveSessionState, RhinoOptionsState, SnapHit } from "../types/blueprint";
import { WORLD_TOP_CPLANE } from "./cplane";
import {
  computeInteractivePoint,
  findOsnapHit,
  type OsnapPaneLike,
  type SnapCandidate,
  type SnapSegment,
} from "./osnap";
import { buildSmartTrackGuides, computeSmartTrackSnap, type SmartPoint } from "./smartTrack";
import { createViewportSmartTrack } from "./viewportSmartTrack";
import { syncGumballGeometry } from "./viewportGumballController";
import { RhinoGumball } from "./rhinoGumball";

const RAD = Math.PI / 180;

function makeOptions(precisionGuard: boolean, precisionGuardAngleDeg = 2): RhinoOptionsState {
  return {
    ...DEFAULT_RHINO_OPTIONS,
    modelingAids: {
      ...DEFAULT_RHINO_OPTIONS.modelingAids,
      precisionGuard,
      precisionGuardAngleDeg,
    },
  };
}

function makeTopPane(halfW = 20, halfH = 12): OsnapPaneLike {
  const camera = new THREE.OrthographicCamera(-halfW, halfW, halfH, -halfH, 0.1, 200);
  camera.position.set(0, 0, 50);
  camera.lookAt(0, 0, 0);
  camera.updateMatrixWorld(true);
  camera.updateProjectionMatrix();
  return { camera, target: new THREE.Vector3(0, 0, 0) };
}

function makePerspPane(pos: [number, number, number], target: [number, number, number]): OsnapPaneLike {
  const camera = new THREE.PerspectiveCamera(50, 1.6, 0.1, 2000);
  camera.up.set(0, 0, 1);
  camera.position.set(...pos);
  camera.lookAt(...target);
  camera.updateMatrixWorld(true);
  camera.updateProjectionMatrix();
  return { camera, target: new THREE.Vector3(...target) };
}

function projectScreen(pt: [number, number, number], camera: THREE.Camera, w = 800, h = 500) {
  const v = new THREE.Vector3(...pt).project(camera);
  return { x: (v.x * 0.5 + 0.5) * w, y: (-v.y * 0.5 + 0.5) * h, ndc: new THREE.Vector2(v.x, v.y) };
}

function sessionOf(commandName: string, pickedPoints: [number, number, number][] = []): InteractiveSessionState {
  return {
    commandName,
    stepIndex: pickedPoints.length,
    prompt: "",
    options: {},
    pickedPoints,
    selectedTargetIds: [],
    canFinishWithEnter: false,
    pickConstraint: { kind: "cplane" },
  };
}

describe("Precision Guard integration", () => {
  it("snaps Near segment slivers to exact endpoints when precisionGuard is ON", () => {
    const pane = makeTopPane(10, 10);
    const seg: SnapSegment = { a: [0, 0, 0], b: [10, 0, 0], closedCurve: false };
    // t = 0.01 along [0,0,0] -> [10,0,0] is (0.1, 0, 0)
    const screen = projectScreen([0.1, 0, 0], pane.camera);
    const wrap = { getBoundingClientRect: () => ({ left: 0, top: 0, width: 800, height: 500 }) } as HTMLDivElement;
    const hit = findOsnapHit(screen.x, screen.y, "top", {
      aids: {
        ...DEFAULT_AIDS,
        osnap: true,
        osnapFilters: { ...DEFAULT_AIDS.osnapFilters, end: true, mid: true, near: true },
      },
      options: makeOptions(true, 2),
      layout: "single",
      panes: new Map<CameraPreset, OsnapPaneLike>([["top", pane]]),
      canvasWrapEl: wrap,
      snapCandidates: [],
      snapSegments: [seg],
    });
    expect(hit).not.toBeNull();
    expect(hit!.kind).toBe("Near");
    expect(hit!.point).toEqual([0, 0, 0]);
  });

  it("lets End win over a closer Mid within expanded kindSlackPx when precisionGuard is ON", () => {
    const pane = makeTopPane(100, 100);
    // Place End and Mid ~4 px apart on screen; put cursor 0.5 px from Mid, 4.5 px from End.
    const candidates: SnapCandidate[] = [
      { kind: "Mid", point: [0, 0, 0] },
      { kind: "End", point: [1.1, 0, 0] }, // ~4.4 px on 800px / 200 world width
    ];
    const screen = projectScreen([0.1, 0, 0], pane.camera);
    const wrap = { getBoundingClientRect: () => ({ left: 0, top: 0, width: 800, height: 500 }) } as HTMLDivElement;
    const baseCtx = {
      aids: {
        ...DEFAULT_AIDS,
        osnap: true,
        osnapFilters: { ...DEFAULT_AIDS.osnapFilters, end: true, mid: true, near: false },
      },
      layout: "single" as const,
      panes: new Map<CameraPreset, OsnapPaneLike>([["top", pane]]),
      canvasWrapEl: wrap,
      snapCandidates: candidates,
      snapSegments: [],
    };
    const guarded = findOsnapHit(screen.x, screen.y, "top", { ...baseCtx, options: makeOptions(true, 2) });
    const unguarded = findOsnapHit(screen.x, screen.y, "top", { ...baseCtx, options: makeOptions(false, 2) });
    expect(guarded?.kind).toBe("End");
    expect(unguarded?.kind).toBe("Mid");
  });

  it("bypasses findSurfaceHit when osnapFilters.near is false", () => {
    const pane = makePerspPane([20, -20, 20], [0, 0, 0]);
    const findSurfaceHit = vi.fn(() => [3, 4, 8] as [number, number, number]);
    const res = computeInteractivePoint(400, 250, "perspective", false, {
      cplane: WORLD_TOP_CPLANE,
      session: sessionOf("SrfPt"),
      panes: new Map([["perspective", pane]]),
      aids: {
        ...DEFAULT_AIDS,
        gridSnap: false,
        osnap: true,
        osnapFilters: { ...DEFAULT_AIDS.osnapFilters, near: false },
      },
      options: makeOptions(true, 2),
      layout: "single",
      canvasWrapEl: null,
      ndcForClient: () => new THREE.Vector2(0, 0),
      findOsnapHit: () => null,
      findSurfaceHit,
    });
    expect(findSurfaceHit).not.toHaveBeenCalled();
    expect(res?.point[2]).toBeCloseTo(0, 6);
  });

  it("snaps near-axis Line picks and Scale1D End reference picks when precisionGuard is ON", () => {
    const pane = makeTopPane(20, 12);
    const slightlyOff: [number, number, number] = [10, 10 * Math.tan(1 * RAD), 0];
    const proj = projectScreen(slightlyOff, pane.camera);
    const baseCtx = {
      cplane: WORLD_TOP_CPLANE,
      panes: new Map<CameraPreset, OsnapPaneLike>([["top", pane]]),
      aids: { ...DEFAULT_AIDS, gridSnap: false, osnap: true, ortho: false },
      layout: "single" as const,
      canvasWrapEl: null,
      ndcForClient: () => proj.ndc,
    };

    const lineOn = computeInteractivePoint(proj.x, proj.y, "top", false, {
      ...baseCtx,
      session: sessionOf("Line", [[0, 0, 0]]),
      options: makeOptions(true, 2),
      findOsnapHit: () => null,
    });
    expect(lineOn?.point[1]).toBe(0);
    expect(lineOn?.point[0]).toBeCloseTo(10, 4);

    const lineOff = computeInteractivePoint(proj.x, proj.y, "top", false, {
      ...baseCtx,
      session: sessionOf("Line", [[0, 0, 0]]),
      options: makeOptions(false, 2),
      findOsnapHit: () => null,
    });
    expect(lineOff?.point[1]).toBeCloseTo(slightlyOff[1], 4);

    const scaleOn = computeInteractivePoint(proj.x, proj.y, "top", false, {
      ...baseCtx,
      session: sessionOf("Scale1D", [[0, 0, 0]]),
      options: makeOptions(true, 2),
      findOsnapHit: () => ({ kind: "End", point: slightlyOff }),
    });
    expect(scaleOn?.point[1]).toBe(0);
    expect(scaleOn?.point[0]).toBeCloseTo(10, 4);
  });

  it("suppresses near-orthogonal SmartTrack extensions and avoids mid-air Z averaging", () => {
    const pts: SmartPoint[] = [
      { id: "a", point: [0, 0, 0] },
      { id: "b", point: [10, 10 * Math.tan(1 * RAD), 0] },
    ];
    const guardedGuides = buildSmartTrackGuides(pts, { precisionGuard: true, precisionGuardAngleDeg: 2 });
    const unguardedGuides = buildSmartTrackGuides(pts, { precisionGuard: false });
    expect(guardedGuides.some((g) => g.kind === "extension")).toBe(false);
    expect(unguardedGuides.some((g) => g.kind === "extension")).toBe(true);

    const elevPts: SmartPoint[] = [
      { id: "p1", point: [0, 0, 0] },
      { id: "p2", point: [5, 5, 4] },
    ];
    const hit = computeSmartTrackSnap([5, 0, 0.1], elevPts, {
      snapTolerance: 1,
      precisionGuard: true,
      precisionGuardAngleDeg: 2,
    });
    expect(hit.snapped).toBe(true);
    expect(hit.kind).toBe("intersection");
    expect(hit.point[2]).toBe(0);
  });

  it("allows SmartTrack alignment guides over weak Near snaps when precisionGuard is ON", () => {
    const overlay = new THREE.Group();
    let nowMs = 0;
    const session = sessionOf("Line");
    const aids = { ...DEFAULT_AIDS, smartTrack: true };
    const ctrl = createViewportSmartTrack({
      enabled: () => true,
      session: () => session,
      aids: () => aids,
      lastHover: () => null,
      activePane: () => "top",
      pane: () => ({ camera: { position: new THREE.Vector3(0, 0, 10) } }),
      overlay: () => overlay,
      showHud: () => {},
      now: () => nowMs,
      schedule: () => 1,
      cancelScheduled: () => {},
    });
    // Register (0, 0, 0) via an End snap dwell
    const endSnap: SnapHit = { kind: "End", point: [0, 0, 0] };
    ctrl.guide({ point: [0, 0, 0], snap: endSnap }, "top", WORLD_TOP_CPLANE, WORLD_TOP_CPLANE, "en", makeOptions(true, 2));
    nowMs = 500;
    ctrl.guide({ point: [0, 0, 0], snap: endSnap }, "top", WORLD_TOP_CPLANE, WORLD_TOP_CPLANE, "en", makeOptions(true, 2));

    // A weak Near snap at (5, 0.08, 0) still aligns to the X guide at (5, 0, 0) when guard is ON.
    const nearSnap: SnapHit = { kind: "Near", point: [5, 0.08, 0] };
    const res = ctrl.guide(
      { point: [5, 0.08, 0], snap: nearSnap },
      "top",
      WORLD_TOP_CPLANE,
      WORLD_TOP_CPLANE,
      "en",
      makeOptions(true, 2),
    );
    expect(res?.point[0]).toBeCloseTo(5, 6);
    expect(res?.point[1]).toBe(0);
  });

  it("canonicalizes 1°-tilted Gumball object frame only when precisionGuard is ON", () => {
    const geom = new THREE.BoxGeometry(2, 2, 2);
    const mesh = new THREE.Mesh(geom);
    mesh.quaternion.setFromEuler(new THREE.Euler(1 * RAD, 0.5 * RAD, 0, "XYZ"));
    mesh.updateMatrixWorld(true);
    const pivot = new THREE.Object3D();
    const gumball = {
      setSize: vi.fn(),
      setTranslateSnap: vi.fn(),
      setRotateSnap: vi.fn(),
      setShiftRotateSnap: vi.fn(),
      setPrecisionGuard: vi.fn(),
      setEnabled: vi.fn(),
      setCut: vi.fn(),
      setCanExtrude: vi.fn(),
      setSubGripAxes: vi.fn(),
      dragging: false,
    } as unknown as RhinoGumball;

    const baseHost = {
      g: gumball,
      pivot,
      aids: { ...DEFAULT_AIDS, gumball: true },
      interactiveSession: null,
      dragging: false,
      settings: { space: "object", resetVersion: 0 },
      resetVersion: { current: 0 },
      customPivot: { current: null },
      selectedMeshIds: ["m1"],
      lockedMeshIds: [],
      selectedCurveIds: [],
      lockedCurveIds: [],
      records: [{ id: "m1", object: mesh, box: new THREE.Box3().setFromBufferAttribute(geom.getAttribute("position") as THREE.BufferAttribute) }],
      curves: [],
      auxiliary: () => undefined,
    };

    syncGumballGeometry({ ...baseHost, options: makeOptions(true, 2) });
    const basisOn = new THREE.Matrix4().makeRotationFromQuaternion(pivot.quaternion);
    const colsOn = [0, 1, 2].map((i) => new THREE.Vector3().setFromMatrixColumn(basisOn, i));
    for (const c of colsOn) {
      const sorted = [Math.abs(c.x), Math.abs(c.y), Math.abs(c.z)].sort((a, b) => a - b);
      expect(sorted[0]).toBe(0);
      expect(sorted[1]).toBe(0);
      expect(sorted[2]).toBe(1);
    }
    expect(gumball.setPrecisionGuard).toHaveBeenCalledWith({ enabled: true, angleDeg: 2 });

    syncGumballGeometry({ ...baseHost, options: makeOptions(false, 2) });
    const basisOff = new THREE.Matrix4().makeRotationFromQuaternion(pivot.quaternion);
    const colsOff = [0, 1, 2].map((i) => new THREE.Vector3().setFromMatrixColumn(basisOff, i));
    const hasTilt = colsOff.some((c) => Math.max(Math.abs(c.x), Math.abs(c.y), Math.abs(c.z)) < 0.99999);
    expect(hasTilt).toBe(true);
    expect(gumball.setPrecisionGuard).toHaveBeenCalledWith({ enabled: false, angleDeg: 2 });
  });
});
