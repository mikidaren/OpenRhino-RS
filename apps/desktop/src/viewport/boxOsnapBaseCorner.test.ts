import * as THREE from "three";
import { describe, expect, it } from "vitest";
import { DEFAULT_AIDS } from "../app/constants";
import { computeInteractivePoint } from "./osnap";

describe("Box base corner OSnap Z flattening", () => {
  it("flattens snapped corner 2 Z to corner 1 Z even when Planar aid is off", () => {
    const camera = new THREE.PerspectiveCamera(45, 1, 0.1, 100);
    camera.position.set(10, -10, 10);
    camera.up.set(0, 0, 1);
    camera.lookAt(0, 0, 0);
    camera.updateMatrixWorld(true);

    const result = computeInteractivePoint(0, 0, "perspective", false, {
      session: {
        commandName: "Box",
        stepIndex: 1,
        prompt: "Other corner of base or length:",
        options: {},
        pickedPoints: [[0, 0, 1]],
        pickConstraint: { kind: "cplane" },
        canFinishWithEnter: false,
        selectedTargetIds: [],
      },
      panes: new Map([["perspective", { camera, target: new THREE.Vector3() }]]),
      aids: { ...DEFAULT_AIDS, planar: false, ortho: false, gridSnap: false, osnap: true, osnapProject: false },
      options: undefined,
      layout: "single",
      canvasWrapEl: null,
      ndcForClient: () => new THREE.Vector2(0, 0),
      findOsnapHit: () => ({ kind: "End", point: [4, 3, 10] }),
    });

    expect(result?.point).toEqual([4, 3, 1]);
  });

  it("locks Box corner 2 Z to corner 1 Z even when the camera looks near/above the horizon", () => {
    const camera = new THREE.PerspectiveCamera(45, 1, 0.1, 100);
    camera.position.set(10, -10, 0.5);
    camera.up.set(0, 0, 1);
    camera.lookAt(0, 0, 15);
    camera.updateMatrixWorld(true);

    const result = computeInteractivePoint(0, 0, "perspective", false, {
      session: {
        commandName: "Box",
        stepIndex: 1,
        prompt: "Other corner of base or length:",
        options: {},
        pickedPoints: [[0, 0, 2]],
        pickConstraint: { kind: "cplane" },
        canFinishWithEnter: false,
        selectedTargetIds: [],
      },
      panes: new Map([["perspective", { camera, target: new THREE.Vector3(0, 0, 15) }]]),
      aids: { ...DEFAULT_AIDS, planar: false, ortho: false, gridSnap: false, osnap: false },
      options: undefined,
      layout: "single",
      canvasWrapEl: null,
      ndcForClient: () => new THREE.Vector2(0, 0),
      findOsnapHit: () => null,
    });

    expect(result?.point[2]).toBe(2);
  });

  it("locks default World Top Box base to square on Shift and avoids 90-degree Ortho collapse", () => {
    const camera = new THREE.PerspectiveCamera(45, 1, 0.1, 100);
    camera.position.set(0, -10, 20);
    camera.up.set(0, 0, 1);
    camera.lookAt(0, 0, 0);
    camera.updateMatrixWorld(true);

    const session = {
      commandName: "Box",
      stepIndex: 1,
      prompt: "Other corner of base or length:",
      options: {},
      pickedPoints: [[0, 0, 0]] as [number, number, number][],
      pickConstraint: { kind: "cplane" as const },
      canFinishWithEnter: false,
      selectedTargetIds: [],
    };
    const baseCtx = {
      session,
      panes: new Map([["perspective" as const, { camera, target: new THREE.Vector3() }]]),
      options: undefined,
      layout: "single" as const,
      canvasWrapEl: null,
      ndcForClient: () => new THREE.Vector2(0.4, 0.1),
      findOsnapHit: () => null,
    };

    const squared = computeInteractivePoint(0, 0, "perspective", true, {
      ...baseCtx,
      aids: { ...DEFAULT_AIDS, ortho: false, gridSnap: false, osnap: false },
    })!;
    expect(Math.abs(squared.point[0])).toBeCloseTo(Math.abs(squared.point[1]), 6);
    expect(Math.abs(squared.point[0])).toBeGreaterThan(0.1);

    const ortho = computeInteractivePoint(0, 0, "perspective", false, {
      ...baseCtx,
      aids: { ...DEFAULT_AIDS, ortho: true, gridSnap: false, osnap: false },
    })!;
    expect(Math.abs(ortho.point[0])).toBeGreaterThan(0.1);
    expect(Math.abs(ortho.point[1])).toBeGreaterThan(0.1);
  });

  it("ignores base-elevation OSnap during Box height step while preserving elevated snaps", () => {
    const camera = new THREE.PerspectiveCamera(45, 1, 0.1, 100);
    camera.position.set(10, -10, 10);
    camera.up.set(0, 0, 1);
    camera.lookAt(0, 0, 0);
    camera.updateMatrixWorld(true);

    const baseCtx = {
      session: {
        commandName: "Box",
        stepIndex: 2,
        prompt: "Height:",
        options: {},
        pickedPoints: [[0, 0, 1], [4, 3, 1]] as [number, number, number][],
        pickConstraint: { kind: "height" as const, basePoint: [4, 3, 1] as [number, number, number] },
        canFinishWithEnter: true,
        selectedTargetIds: [],
      },
      panes: new Map([["perspective" as const, { camera, target: new THREE.Vector3() }]]),
      aids: { ...DEFAULT_AIDS, gridSnap: false, osnap: true },
      options: undefined,
      layout: "single" as const,
      canvasWrapEl: null,
      ndcForClient: () => new THREE.Vector2(0, 0.2),
    };

    const flatSnap = computeInteractivePoint(0, 0, "perspective", false, {
      ...baseCtx,
      findOsnapHit: () => ({ kind: "End", point: [2, 2, 1] }),
    })!;
    expect(Math.abs(flatSnap.point[2] - 1)).toBeGreaterThan(1e-3);

    const roofSnap = computeInteractivePoint(0, 0, "perspective", false, {
      ...baseCtx,
      findOsnapHit: () => ({ kind: "End", point: [2, 2, 8] }),
    })!;
    expect(roofSnap.point).toEqual([4, 3, 8]);
  });

  it("resolves nonzero Box height from radial drag in Top view and Front view", () => {
    const topCam = new THREE.OrthographicCamera(-20, 20, 20, -20, 0.1, 100);
    topCam.position.set(0, 0, 30);
    topCam.lookAt(0, 0, 0);
    topCam.updateMatrixWorld(true);

    const topHit = computeInteractivePoint(0, 0, "top", false, {
      session: {
        commandName: "Box",
        stepIndex: 2,
        prompt: "Height:",
        options: {},
        pickedPoints: [[0, 0, 0], [4, 3, 0]],
        pickConstraint: { kind: "height", basePoint: [4, 3, 0] },
        canFinishWithEnter: true,
        selectedTargetIds: [],
      },
      panes: new Map([["top", { camera: topCam, target: new THREE.Vector3() }]]),
      aids: { ...DEFAULT_AIDS, gridSnap: false, osnap: false },
      options: undefined,
      layout: "single",
      canvasWrapEl: null,
      ndcForClient: () => new THREE.Vector2(0.5, 0.5),
      findOsnapHit: () => null,
    })!;
    expect(topHit.point[2]).toBeGreaterThan(1);

    const frontCam = new THREE.OrthographicCamera(-20, 20, 20, -20, 0.1, 100);
    frontCam.position.set(0, -30, 0);
    frontCam.up.set(0, 0, 1);
    frontCam.lookAt(0, 0, 0);
    frontCam.updateMatrixWorld(true);

    const frontHit = computeInteractivePoint(0, 0, "front", false, {
      session: {
        commandName: "Box",
        stepIndex: 2,
        prompt: "Height along construction plane normal:",
        options: {},
        pickedPoints: [[0, 0, 0], [4, 0, 3]],
        exactBoxPlane: { name: "Front", origin: [0, 0, 0], xAxis: [1, 0, 0], yAxis: [0, 0, 1] },
        pickConstraint: { kind: "surface-distance", basePoint: [4, 0, 3], axis: [0, -1, 0] },
        canFinishWithEnter: true,
        selectedTargetIds: [],
      },
      panes: new Map([["front", { camera: frontCam, target: new THREE.Vector3() }]]),
      aids: { ...DEFAULT_AIDS, gridSnap: false, osnap: false },
      options: undefined,
      layout: "single",
      canvasWrapEl: null,
      ndcForClient: () => new THREE.Vector2(0.5, 0.5),
      findOsnapHit: () => null,
    })!;
    expect(frontHit.point[1]).toBeLessThan(-1);
  });
});
