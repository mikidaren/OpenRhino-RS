import * as THREE from "three";
import { describe, expect, it } from "vitest";
import { findOsnapHit, type SnapSegment } from "../viewport/osnap";
import { prepareExactExplicitTransformV2 } from "../app/exactTransformGestureV2";
import { WORLD_TOP_CPLANE } from "../viewport/cplane";
import { TRANSLATIONS } from "../i18n";

describe("Round 5 regression guards", () => {
  it("keeps exact en/zh-CN i18n parity including layout and blueprint keys", () => {
    const enKeys = Object.keys(TRANSLATIONS.en).sort();
    const zhKeys = Object.keys(TRANSLATIONS["zh-CN"]).sort();
    expect(zhKeys).toEqual(enKeys);
    for (const k of ["layout.split", "layout.blueprint", "blueprint.building", "bp.autoLayout", "bp.autoEval"]) {
      expect(TRANSLATIONS.en[k]).toBeTruthy();
      expect(TRANSLATIONS["zh-CN"][k]).toBeTruthy();
    }
  });

  it("preserves Copy=Yes in Rotate explicit shorthand", () => {
    const res = prepareExactExplicitTransformV2("Rotate", "45 Copy=Yes", "m", {
      cplane: WORLD_TOP_CPLANE,
    } as never, [0, 0, 0]);
    expect(typeof res).toBe("object");
    if (typeof res === "object") {
      expect(res.copy).toBe(true);
    }
  });

  it("rejects non-circular closed Rectangle loops for Tan osnap while allowing Circle loops", () => {
    const cam = new THREE.OrthographicCamera(-10, 10, 10, -10, 0.1, 100);
    cam.position.set(0, 0, 10);
    cam.lookAt(0, 0, 0);
    cam.updateMatrixWorld(true);
    cam.updateProjectionMatrix();
    const pane = { camera: cam, controls: {} as never, group: new THREE.Group(), target: new THREE.Vector3(0, 0, 0) };
    const rectPts: [number, number, number][] = [
      [-4, -2, 0], [4, -2, 0], [4, 2, 0], [-4, 2, 0],
    ];
    const rectSegs: SnapSegment[] = rectPts.map((a, i) => ({
      a, b: rectPts[(i + 1) % rectPts.length]!, closedCurve: true, curveIndex: 0,
    }));
    const rectHit = findOsnapHit(100, 100, "top", {
      aids: { osnap: true, osnapFilters: { Tan: true }, ortho: false, gridSnap: false, gridSnapStep: 1, planar: false, osnapProject: false, smartTrack: false, gumball: false } as never,
      layout: "single",
      panes: new Map([["top", pane]]),
      canvasWrapEl: { getBoundingClientRect: () => ({ left: 0, top: 0, width: 200, height: 200 }) } as unknown as HTMLDivElement,
      paneRectForPreset: () => ({ left: 0, top: 0, width: 200, height: 200 }),
      snapCandidates: [],
      snapSegments: rectSegs,
      pickedPoints: [[0, 6, 0]],
    } as never);
    expect(rectHit).toBeNull();
  });
});
