import { describe, expect, it } from "vitest";
import * as THREE from "three";
import { computeMarqueeCurveSelection } from "../viewport/marqueeSelect";
import type { MarqueeCurveLike } from "../viewport/marqueeSelect";

const camera = new THREE.OrthographicCamera(-5, 5, 5, -5, 0.1, 100);
camera.position.z = 10;
camera.updateMatrixWorld();
const pane = { left: 0, top: 0, width: 100, height: 100 };
const crossing = { startX: 60, startY: 40, curX: 40, curY: 60 };
const window = { ...crossing, startX: 40, curX: 60 };
const curve = (id: string, points: MarqueeCurveLike["points"], closed = false): MarqueeCurveLike =>
  ({ id, points, closed, object: new THREE.Object3D() });

describe("curve marquee", () => {
  it("crosses a segment whose endpoints are outside without affecting window selection", () => {
    const curves = [
      curve("across", [[-2, 0, 0], [2, 0, 0]]),
      curve("near-miss", [[-2, 1.5, 0], [2, 1.5, 0]]),
      curve("within", [[-0.5, 0, 0], [0.5, 0, 0]]),
    ];
    expect(computeMarqueeCurveSelection(curves, crossing, camera, pane, new Set())).toEqual(["across", "within"]);
    expect(computeMarqueeCurveSelection(curves, window, camera, pane, new Set())).toEqual(["within"]);
    expect(computeMarqueeCurveSelection(curves, crossing, camera, pane, new Set(["across"]))).toEqual(["within"]);
  });
  it("checks the closing segment only for a closed curve", () => {
    const points = [[-2, 0, 0], [0, 4, 0], [2, 0, 0]] as const;
    expect(computeMarqueeCurveSelection([curve("loop", points, true), curve("open", points)], crossing, camera, pane, new Set())).toEqual(["loop"]);
  });
});

describe("curve depth clipping", () => {
  it("excludes lines outside near/far and applies object transforms in both directions", () => {
    const curves = [
      curve("behind", [[0, 0, 12], [0.5, 0, 12]]),
      curve("near", [[0, 0, 9.95], [0.5, 0, 9.95]]),
      curve("far", [[0, 0, -91], [0.5, 0, -91]]),
      curve("visible", [[0, 0, 12], [0.5, 0, 12]]),
    ];
    curves[3]!.object.position.z = -12;
    for (const drag of [window, crossing]) {
      expect(computeMarqueeCurveSelection(curves, drag, camera, pane, new Set())).toEqual(["visible"]);
    }
  });

  it("crosses the visible part of a segment straddling a perspective eye, never its hidden extension", () => {
    const eye = new THREE.PerspectiveCamera(90, 1, 1, 10);
    eye.updateMatrixWorld();
    const curves = [
      curve("straddles", [[-2, 0, 1], [2, 0, -5]]),
      curve("hidden-intersection", [[-1, 0, 1], [3, 0, -5]]),
      curve("partial", [[0, 0, -0.5], [0, 0, -2]]),
    ];
    expect(computeMarqueeCurveSelection(curves, crossing, eye, pane, new Set())).toEqual(["straddles", "partial"]);
    expect(computeMarqueeCurveSelection(curves, window, eye, pane, new Set())).toEqual([]);
  });
});
