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
