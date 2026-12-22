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
});
