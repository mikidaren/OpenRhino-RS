import { describe, expect, it, vi } from "vitest";
import * as THREE from "three";
import { computeInteractivePoint, findOsnapHit, type OsnapPaneLike, type SnapSegment } from "./osnap";
import { WORLD_TOP_CPLANE, type CPlaneState } from "./cplane";
import { createRhinoElevatorLock } from "./rhinoPointModifiers";
import { startExactPointCommandV2, type ExactPointDefinitionV2 } from "../app/exactPointCommandV2";
import { DEFAULT_AIDS } from "../app/constants";
import { type CameraPreset, type InteractiveSessionState, type ModelingAids } from "../types/blueprint";

function makePerspPane(pos: [number, number, number], target: [number, number, number], fov = 50, aspect = 1.6): OsnapPaneLike {
  const camera = new THREE.PerspectiveCamera(fov, aspect, 0.1, 2000);
  camera.up.set(0, 0, 1);
  camera.position.set(pos[0], pos[1], pos[2]);
  camera.lookAt(target[0], target[1], target[2]);
  camera.updateMatrixWorld(true);
  camera.updateProjectionMatrix();
  return { camera, target: new THREE.Vector3(target[0], target[1], target[2]) };
}

function makeOrthoPane(
  pos: [number, number, number],
  target: [number, number, number],
  halfH = 10,
  aspect = 1.6,
): OsnapPaneLike {
  const camera = new THREE.OrthographicCamera(-halfH * aspect, halfH * aspect, halfH, -halfH, 0.1, 2000);
  camera.up.set(0, 0, 1);
  camera.position.set(pos[0], pos[1], pos[2]);
  camera.lookAt(target[0], target[1], target[2]);
  camera.updateMatrixWorld(true);
  camera.updateProjectionMatrix();
  return { camera, target: new THREE.Vector3(target[0], target[1], target[2]) };
}

function projectToScreen(point: [number, number, number], camera: THREE.Camera, w = 800, h = 500) {
  const v = new THREE.Vector3(point[0], point[1], point[2]).project(camera);
  return {
    x: (v.x * 0.5 + 0.5) * w,
    y: (-v.y * 0.5 + 0.5) * h,
    ndc: new THREE.Vector2(v.x, v.y),
  };
}

function baseSession(commandName = "SrfPt", pickedPoints: [number, number, number][] = []): InteractiveSessionState {
  return {
    commandName,
    stepIndex: pickedPoints.length,
    prompt: "Pick corner",
    pickedPoints,
    options: {},
    selectedTargetIds: [],
    canFinishWithEnter: false,
    pickConstraint: { kind: "cplane" },
  };
}

describe("3D point picking & SrfPt improvements", () => {
  it("leaves centerArcPlane undefined on WORLD_TOP_CPLANE so Front/Right/Back/Left resolve 3D coords", () => {
    let active: InteractiveSessionState | null = null;
    const def: ExactPointDefinitionV2 = {
      start: () => ({
        prompt: "First corner",
        points: [],
        step: (input) => (input.kind === "point" ? { error: "done" } : { error: "nope" }),
      }),
    };
    const fakeOp = { current: () => undefined, active: () => undefined, ensure: async () => undefined } as never;
    startExactPointCommandV2(def, {
      name: "SrfPt",
      raw: "",
      context: { id: "doc1", plane: WORLD_TOP_CPLANE, units: "m" },
      operation: fakeOp,
      eligible: () => true,
      current: () => true,
      session: () => active,
      setSession: (s) => { active = s; },
      log: () => {},
    });
    expect(active).not.toBeNull();
    expect(active!.centerArcPlane).toBeUndefined();

    // Verify Front/Back resolve XZ and Right/Left resolve YZ (not dead null).
    const panes = new Map<CameraPreset, OsnapPaneLike>([
      ["front", makeOrthoPane([0, -20, 5], [0, 0, 5])],
      ["back", makeOrthoPane([0, 20, 5], [0, 0, 5])],
      ["right", makeOrthoPane([20, 0, 5], [0, 0, 5])],
      ["left", makeOrthoPane([-20, 0, 5], [0, 0, 5])],
    ]);
    for (const preset of ["front", "back", "right", "left"] as const) {
      const targetPt: [number, number, number] = preset === "front" || preset === "back" ? [3, 0, 8] : [0, 4, 8];
      const proj = projectToScreen(targetPt, panes.get(preset)!.camera);
      const res = computeInteractivePoint(proj.x, proj.y, preset, false, {
        cplane: WORLD_TOP_CPLANE,
        session: active,
        panes,
        aids: { ...DEFAULT_AIDS, gridSnap: false, osnap: false },
        options: undefined,
        layout: "single",
        canvasWrapEl: null,
        ndcForClient: () => proj.ndc,
        findOsnapHit: () => null,
      });
      expect(res).not.toBeNull();
      expect(res!.point[2]).toBeCloseTo(8, 3);
      if (preset === "front" || preset === "back") {
        expect(res!.point[0]).toBeCloseTo(3, 3);
        expect(res!.point[1]).toBeCloseTo(0, 3);
      } else {
        expect(res!.point[0]).toBeCloseTo(0, 3);
        expect(res!.point[1]).toBeCloseTo(4, 3);
      }
    }
  });

  it("preserves custom tilted CPlane in startExactPointCommandV2", () => {
    let active: InteractiveSessionState | null = null;
    const tilted: CPlaneState = { name: "Tilted", origin: [0, 0, 5], xAxis: [1, 0, 0], yAxis: [0, 0.8, 0.6] };
    const def: ExactPointDefinitionV2 = {
      start: () => ({ prompt: "Corner", points: [], step: () => ({ error: "stop" }) }),
    };
    const fakeOp = { current: () => undefined, active: () => undefined, ensure: async () => undefined } as never;
    startExactPointCommandV2(def, {
      name: "SrfPt",
      raw: "",
      context: { id: "doc1", plane: tilted, units: "m" },
      operation: fakeOp,
      eligible: () => true,
      current: () => true,
      session: () => active,
      setSession: (s) => { active = s; },
      log: () => {},
    });
    expect(active!.centerArcPlane).toEqual(tilted);
  });

  it("snaps Near to an elevated Z=15m edge at a shallow grazing Perspective angle", () => {
    const pane = makePerspPane([0, -35, 16], [0, 0, 15], 50, 1.6);
    const seg: SnapSegment = { a: [-10, 0, 15], b: [10, 0, 15], closedCurve: false };
    const midPt: [number, number, number] = [2, 0, 15];
    const proj = projectToScreen(midPt, pane.camera, 800, 500);
    const wrap = { getBoundingClientRect: () => ({ left: 0, top: 0, width: 800, height: 500 }) } as HTMLDivElement;
    const hit = findOsnapHit(proj.x, proj.y, "perspective", {
      panes: new Map<CameraPreset, OsnapPaneLike>([["perspective", pane]]),
      layout: "single",
      canvasWrapEl: wrap,
      options: undefined,
      aids: { ...DEFAULT_AIDS, osnap: true, osnapFilters: { ...DEFAULT_AIDS.osnapFilters, end: false, mid: false, point: false, cen: false, near: true } },
      snapCandidates: [],
      snapSegments: [seg],
    });
    expect(hit).not.toBeNull();
    expect(hit!.kind).toBe("Near");
    expect(hit!.point[0]).toBeCloseTo(2, 2);
    expect(hit!.point[1]).toBeCloseTo(0, 2);
    expect(hit!.point[2]).toBeCloseTo(15, 2);
  });

  it("uses findSurfaceHit in 3D views while respecting OSnap priority, toggle, project, and Box base coplanarity", () => {
    const pane = makePerspPane([20, -20, 20], [0, 0, 0], 50, 1.6);
    const panes = new Map<CameraPreset, OsnapPaneLike>([["perspective", pane]]);
    const surfacePt: [number, number, number] = [3, 4, 8];
    const findSurfaceHit = vi.fn(() => surfacePt);

    const makeCtx = (overrides: { session?: InteractiveSessionState; aids?: Partial<ModelingAids>; osnapHit?: [number, number, number] | null }) => ({
      cplane: WORLD_TOP_CPLANE,
      session: overrides.session ?? baseSession("SrfPt"),
      panes,
      aids: { ...DEFAULT_AIDS, gridSnap: false, osnap: true, ...overrides.aids },
      options: undefined,
      layout: "single" as const,
      canvasWrapEl: null,
      ndcForClient: () => new THREE.Vector2(0, 0),
      findOsnapHit: () => (overrides.osnapHit ? { kind: "End" as const, point: overrides.osnapHit } : null),
      findSurfaceHit,
    });

    // 1. Face interior hit lands at Z = 8.
    const onSrf = computeInteractivePoint(400, 250, "perspective", false, makeCtx({}));
    expect(onSrf?.point).toEqual([3, 4, 8]);
    expect(onSrf?.snap?.kind).toBe("Near");

    // 2. Discrete OSnap wins over face interior.
    const edgeWin = computeInteractivePoint(400, 250, "perspective", false, makeCtx({ osnapHit: [0, 0, 8] }));
    expect(edgeWin?.point).toEqual([0, 0, 8]);
    expect(edgeWin?.snap?.kind).toBe("End");

    // 3. When osnap is OFF, surface hit is bypassed.
    findSurfaceHit.mockClear();
    const off = computeInteractivePoint(400, 250, "perspective", false, makeCtx({ aids: { osnap: false } }));
    expect(findSurfaceHit).not.toHaveBeenCalled();
    expect(off?.point[2]).toBeCloseTo(0, 5);

    // 4. When osnapProject is ON, surface hit projects onto CPlane Z = 0.
    const projected = computeInteractivePoint(400, 250, "perspective", false, makeCtx({ aids: { osnapProject: true } }));
    expect(projected?.point[2]).toBeCloseTo(0, 5);
    expect(projected?.snap?.sourcePoint).toEqual([3, 4, 8]);

    // 5. Box corner 2 stays coplanar with Box corner 1.
    const boxCorner2 = computeInteractivePoint(
      400,
      250,
      "perspective",
      false,
      makeCtx({ session: baseSession("Box", [[0, 0, 2]]) }),
    );
    expect(boxCorner2?.point[2]).toBeCloseTo(2, 5);
  });

  it("supports Rhino Elevator Mode vertical tracking and OSnap height transfer", () => {
    const lock = createRhinoElevatorLock();
    const session = baseSession("SrfPt");
    const scope = { session, pane: "perspective" as const, plane: WORLD_TOP_CPLANE, revision: 1, layout: "single" as const };
    expect(lock.begin(scope, [5, 5, 0])).toBe(true);

    const elev = lock.active(scope);
    expect(elev).toBeDefined();
    expect(elev!.base).toEqual([5, 5, 0]);
    expect(elev!.axis).toEqual([0, 0, 1]);

    // Ray aimed through (5, 5, 9) tracks straight up along Z.
    const ray = new THREE.Ray(new THREE.Vector3(25, 5, 9), new THREE.Vector3(-1, 0, 0));
    const tracked = elev!.resolve(ray, 0);
    expect(tracked).toBeDefined();
    expect(tracked![0]).toBeCloseTo(5, 5);
    expect(tracked![1]).toBeCloseTo(5, 5);
    expect(tracked![2]).toBeCloseTo(9, 5);

    // OSnap height transfer preserves base XY and borrows Z = 12.5.
    const transferred = elev!.resolve(ray, 0, [99, -40, 12.5]);
    expect(transferred).toEqual([5, 5, 12.5]);

    // Changing revision or clearing drops the elevator lock.
    expect(lock.active({ ...scope, revision: 2 })).toBeUndefined();
    expect(lock.clear()).toBe(false);
  });
});
