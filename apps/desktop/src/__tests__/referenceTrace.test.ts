import { describe, expect, it } from "vitest";
import * as THREE from "three";
import { DEFAULT_AIDS } from "../app/constants";
import type { CameraPreset } from "../types/blueprint";
import { computeInteractivePoint, type ComputeInteractivePointContext } from "../viewport/osnap";

const orientations: Array<{ preset: CameraPreset; pos: [number, number, number]; axis: 0|1|2 }> = [
  { preset: "top", pos: [0, 0, 50], axis: 2 },
  { preset: "front", pos: [0, -50, 0], axis: 1 },
  { preset: "right", pos: [50, 0, 0], axis: 0 },
];
function context(preset: CameraPreset, pos: [number, number, number]): ComputeInteractivePointContext {
  const camera = new THREE.OrthographicCamera(-10, 10, 10, -10, .1, 100);
  camera.position.set(...pos);
  if (preset !== "top") camera.up.set(0, 0, 1);
  camera.lookAt(0, 0, 0);
  camera.updateMatrixWorld(true);
  return {
    referenceFixedCoordinate: 3.18,
    session: { commandName: "Polyline", stepIndex: 0, prompt: "", options: {}, pickedPoints: [],
      pickConstraint: { kind: "cplane" }, canFinishWithEnter: true, selectedTargetIds: [] },
    panes: new Map([[preset, { camera, target: new THREE.Vector3() }]]),
    aids: { ...DEFAULT_AIDS, planar: false, ortho: false, gridSnap: false, gridSnapStep: .5, osnap: true },
    options: undefined, layout: "single", canvasWrapEl: null,
    ndcForClient: () => new THREE.Vector2(.217, -.137),
    findOsnapHit: () => null,
  };
}
describe("reference trace coordinate", () => {
  it.each(orientations)("uses the offset sheet in $preset without rounding", ({ preset, pos, axis }) => {
    const ctx = context(preset, pos);
    const point = computeInteractivePoint(0, 0, preset, false, ctx)?.point;
    expect(point?.[axis]).toBeCloseTo(3.18, 8);
    expect(Math.abs(point?.[preset === "right" ? 1 : 0] ?? 0)).toBeCloseTo(2.17, 8);
    ctx.aids = { ...ctx.aids, gridSnap: true };
    const snapped = computeInteractivePoint(0, 0, preset, false, ctx)?.point;
    expect(snapped?.[axis]).toBeCloseTo(3.18, 8);
    expect(Math.abs(snapped?.[preset === "right" ? 1 : 0] ?? 0)).toBe(2);
  });
});

it("Scale1D: third point follows a vertical reference axis in perspective, not world XY", () => {
  const ctx = context("perspective",[10,-15,12]);
  const camera = new THREE.PerspectiveCamera(48, 1, .1, 200);
  camera.position.set(10,-15,12);
  camera.up.set(0,0,1);
  camera.lookAt(0,0,4);
  camera.updateMatrixWorld(true);
  ctx.panes.set("perspective",{camera,target:new THREE.Vector3(0,0,4)});
  ctx.session = {...ctx.session!,commandName:"Scale1D",stepIndex:2,pickedPoints:[[2,1,2],[2,1,5]]};
  const ndc = new THREE.Vector3(2,1,8).project(camera);
  ctx.ndcForClient = () => new THREE.Vector2(ndc.x,ndc.y);
  const hit = computeInteractivePoint(0,0,"perspective",false,ctx);
  expect(hit?.point[2]).toBeCloseTo(8,8);
});
