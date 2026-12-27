import { describe, expect, it, vi } from "vitest";
import * as THREE from "three";
import { DEFAULT_AIDS } from "../app/constants";
import { DEFAULT_RHINO_OPTIONS } from "../rhino/arch";
import { RhinoGumball, type RhinoGumballHandleInfo } from "./rhinoGumball";
import { syncGumballGeometry } from "./viewportGumballController";

function pointerEvent(type: string, x: number, y: number, shiftKey = false) {
  return Object.assign(new Event(type, { cancelable: true }), {
    button: 0,
    pointerId: 1,
    clientX: x,
    clientY: y,
    shiftKey,
    altKey: false,
    ctrlKey: false,
    metaKey: false,
  }) as unknown as PointerEvent;
}

function keyEvent(type: "keydown" | "keyup", key: string, shiftKey: boolean) {
  return Object.assign(new Event(type, { cancelable: true }), {
    key,
    shiftKey,
  }) as unknown as KeyboardEvent;
}

function setupRotateRig() {
  const target = Object.assign(new EventTarget(), { style: { cursor: "" } });
  const win = new EventTarget();
  const pivot = new THREE.Object3D();
  const camera = new THREE.OrthographicCamera(-5, 5, 5, -5, 0.1, 100);
  camera.position.set(0, 0, 20);
  camera.lookAt(0, 0, 0);
  camera.updateMatrixWorld(true);

  const g = new RhinoGumball({
    scene: new THREE.Scene(),
    domElement: target as unknown as HTMLElement,
    pivot,
    getCamera: () => camera,
    toNdc: (x, y) => new THREE.Vector2(x / 200, -y / 200),
    isCopy: () => false,
  });

  const handle: RhinoGumballHandleInfo = {
    kind: "rotate",
    axisIndex: 2,
    axisLocal: new THREE.Vector3(0, 0, 1),
  };
  vi.spyOn(g, "pick").mockReturnValue(handle);
  vi.stubGlobal("window", win);
  g.setEnabled(true);
  g.update(camera);

  const angleDegAt = () => {
    const euler = new THREE.Euler().setFromQuaternion(pivot.quaternion, "XYZ");
    return THREE.MathUtils.radToDeg(euler.z);
  };

  return {
    g,
    pivot,
    target,
    win,
    angleDegAt,
    moveToDeg(deg: number, shiftKey: boolean) {
      const rad = THREE.MathUtils.degToRad(deg);
      const x = Math.cos(rad) * 100;
      const y = -Math.sin(rad) * 100;
      win.dispatchEvent(pointerEvent("pointermove", x, y, shiftKey));
    },
    startAtZero(shiftKey = false) {
      target.dispatchEvent(pointerEvent("pointerdown", 100, 0, shiftKey));
    },
    releaseAtDeg(deg: number, shiftKey: boolean) {
      const rad = THREE.MathUtils.degToRad(deg);
      const x = Math.cos(rad) * 100;
      const y = -Math.sin(rad) * 100;
      win.dispatchEvent(pointerEvent("pointerup", x, y, shiftKey));
    },
    dispose() {
      g.dispose();
      vi.unstubAllGlobals();
    },
  };
}

describe("RhinoGumball Shift-rotate ortho snap", () => {
  it("rotates freely without Shift, snaps to 45°/90° with Shift, and toggles live on Shift keydown/keyup", () => {
    const rig = setupRotateRig();
    try {
      rig.g.setRotateSnap(null);
      rig.g.setShiftRotateSnap(THREE.MathUtils.degToRad(45));
      rig.startAtZero(false);

      rig.moveToDeg(22, false);
      expect(rig.angleDegAt()).toBeCloseTo(22, 1);

      rig.moveToDeg(38, true);
      expect(rig.angleDegAt()).toBeCloseTo(45, 5);

      rig.moveToDeg(78, true);
      expect(rig.angleDegAt()).toBeCloseTo(90, 5);

      // Releasing Shift while stationary immediately unsnaps back to raw drag angle.
      rig.win.dispatchEvent(keyEvent("keyup", "Shift", false));
      expect(rig.angleDegAt()).toBeCloseTo(78, 1);

      // Pressing Shift while stationary immediately snaps back to 90°.
      rig.win.dispatchEvent(keyEvent("keydown", "Shift", true));
      expect(rig.angleDegAt()).toBeCloseTo(90, 5);

      rig.moveToDeg(-80, true);
      expect(rig.angleDegAt()).toBeCloseTo(-90, 5);

      rig.releaseAtDeg(-80, true);
      expect(rig.angleDegAt()).toBeCloseTo(-90, 5);
    } finally {
      rig.dispose();
    }
  });

  it("inverts active Ortho angle snap when Shift is held during rotation", () => {
    const rig = setupRotateRig();
    try {
      rig.g.setRotateSnap(THREE.MathUtils.degToRad(45));
      rig.g.setShiftRotateSnap(THREE.MathUtils.degToRad(45));
      rig.startAtZero(false);

      rig.moveToDeg(22, false);
      expect(rig.angleDegAt()).toBeCloseTo(0, 5);

      rig.moveToDeg(22, true);
      expect(rig.angleDegAt()).toBeCloseTo(22, 1);

      rig.moveToDeg(78, false);
      expect(rig.angleDegAt()).toBeCloseTo(90, 5);
    } finally {
      rig.dispose();
    }
  });

  it("syncGumballGeometry maps default 30° orthoAngleDeg to 45° Shift-rotate snap and honors explicit 90°", () => {
    const rig = setupRotateRig();
    try {
      const baseHost = {
        g: rig.g,
        pivot: rig.pivot,
        aids: { ...DEFAULT_AIDS, gumball: true, ortho: false },
        interactiveSession: null,
        dragging: false,
        settings: { space: "world", resetVersion: 0 },
        resetVersion: { current: 0 },
        customPivot: { current: null },
        selectedMeshIds: [],
        lockedMeshIds: [],
        selectedCurveIds: [],
        lockedCurveIds: [],
        records: [],
        curves: [],
        auxiliary: () => undefined,
      };

      // Default 30° maps to 45° so Shift hits 45° and 90° cleanly.
      syncGumballGeometry({
        ...baseHost,
        options: { ...DEFAULT_RHINO_OPTIONS, modelingAids: { ...DEFAULT_RHINO_OPTIONS.modelingAids, orthoAngleDeg: 30 } },
      });
      rig.startAtZero(false);
      rig.moveToDeg(38, true);
      expect(rig.angleDegAt()).toBeCloseTo(45, 5);
      rig.g.cancelDrag();

      // Explicit 90° is honored.
      syncGumballGeometry({
        ...baseHost,
        options: { ...DEFAULT_RHINO_OPTIONS, modelingAids: { ...DEFAULT_RHINO_OPTIONS.modelingAids, orthoAngleDeg: 90 } },
      });
      rig.startAtZero(false);
      rig.moveToDeg(60, true);
      expect(rig.angleDegAt()).toBeCloseTo(90, 5);
      rig.g.cancelDrag();
    } finally {
      rig.dispose();
    }
  });
});
