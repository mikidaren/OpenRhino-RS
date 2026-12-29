import { describe, expect, it } from "vitest";
import * as THREE from "three";
import {
  applyInteractivePoint,
  computeInteractivePreview,
  startInteractiveSession,
} from "./interactive";
import { computeInteractivePoint } from "../viewport/osnap";
import { WORLD_FRONT_CPLANE, WORLD_TOP_CPLANE } from "../viewport/cplane";
import type { CurveData, InteractiveSessionState, TriMeshData } from "../types/blueprint";

const BOX_MESH: TriMeshData = {
  id: "m1",
  name: "Box",
  layer: "0",
  color: [180, 180, 180],
  positions: [
    [0, 0, 0],
    [10, 0, 0],
    [10, 5, 0],
    [0, 5, 0],
  ],
  normals: [
    [0, 0, 1],
    [0, 0, 1],
    [0, 0, 1],
    [0, 0, 1],
  ],
  indices: [0, 1, 2, 0, 2, 3],
  edges: [],
};

const LINE_CURVE: CurveData = {
  id: "c1",
  name: "Line",
  layer: "0",
  kind: "Line",
  closed: false,
  points: [
    { x: 0, y: 0, z: 0 },
    { x: 10, y: 0, z: 0 },
  ],
};

function makeOrthoTopContext(session: InteractiveSessionState, targetPoint: THREE.Vector3) {
  const camera = new THREE.OrthographicCamera(-20, 20, 20, -20, 0.1, 200);
  camera.position.set(0, 0, 50);
  camera.lookAt(0, 0, 0);
  camera.updateMatrixWorld();
  const ndc = targetPoint.clone().project(camera);
  return {
    session,
    cplane: WORLD_TOP_CPLANE,
    panes: new Map([["top" as const, { camera, target: new THREE.Vector3(0, 0, 0) }]]),
    aids: {
      osnap: false,
      osnapProject: false,
      osnapFilters: { end: true, mid: true, near: true, center: true, int: true, perp: true, grid: false },
      ortho: false,
      planar: false,
      gridSnap: false,
      gridSnapStep: 1,
      smartTrack: false,
      gumball: false,
      gumballMode: "translate" as const,
      showGrid: true,
      recordHistory: false,
    },
    layout: "single" as const,
    canvasWrapEl: null,
    options: undefined,
    ndcForClient: () => new THREE.Vector2(ndc.x, ndc.y),
    findOsnapHit: () => null,
  };
}

describe("Rotate and Rotate3D interactive ergonomics", () => {
  it("does not draw a rotated ghost or angle label before the first reference point is picked", () => {
    const s = startInteractiveSession("Rotate", {}, ["m1", "c1"]);
    s.pickedPoints = [[0, 0, 0]];
    s.viewportPointFrame = Object.freeze({
      plane: WORLD_TOP_CPLANE,
      preset: "perspective",
      anyPane: true,
    });
    const preview = computeInteractivePreview(s, [6, 8, 0], [BOX_MESH], [LINE_CURVE]);
    expect(preview.meshes).toHaveLength(0);
    expect(preview.curves).toHaveLength(0);
    expect(preview.dimensionLabel).toBeUndefined();
    expect(preview.guideLines).toHaveLength(1);
    expect(preview.guideLines[0]).toMatchObject({ from: [0, 0, 0], to: [6, 8, 0] });
  });

  it("shows 0° at the reference point and normalizes signed angle across the -X branch cut", () => {
    const s = startInteractiveSession("Rotate", {}, ["m1"]);
    const p0: [number, number, number] = [0, 0, 0];
    const refAngle = (170 * Math.PI) / 180;
    const p1: [number, number, number] = [10 * Math.cos(refAngle), 10 * Math.sin(refAngle), 0];
    const targetAngle = (-170 * Math.PI) / 180;
    const p2: [number, number, number] = [10 * Math.cos(targetAngle), 10 * Math.sin(targetAngle), 0];

    s.pickedPoints = [p0, p1];
    const zeroPreview = computeInteractivePreview(s, p1, [BOX_MESH], []);
    expect(zeroPreview.dimensionLabel).toBe("∠ 0.0°");
    expect(zeroPreview.meshes[0]?.positions[1]![0]).toBeCloseTo(10, 6);
    expect(zeroPreview.meshes[0]?.positions[1]![1]).toBeCloseTo(0, 6);

    const wrapPreview = computeInteractivePreview(s, p2, [BOX_MESH], []);
    expect(wrapPreview.dimensionLabel).toBe("∠ 20.0°");

    const committed = applyInteractivePoint(s, p2, "0", [BOX_MESH]);
    expect(committed.status).toBe("commit");
    expect(committed.transformAction?.rotateDegZ).toBeCloseTo(20, 6);
  });

  it("rotates both mesh and curve previews around CPlane Z on a tilted Front CPlane", () => {
    const s = startInteractiveSession("Rotate", {}, ["m1", "c1"]);
    s.pickedPoints = [
      [0, 0, 0],
      [10, 0, 0],
    ];
    s.viewportPointFrame = Object.freeze({
      plane: WORLD_FRONT_CPLANE,
      preset: "perspective",
      anyPane: true,
    });
    const preview = computeInteractivePreview(s, [0, 0, 10], [BOX_MESH], [LINE_CURVE]);
    const meshPt = preview.meshes[0]!.positions[1]!;
    const curvePt = preview.curves[0]!.points[1]!;
    expect(meshPt[0]).toBeCloseTo(0, 6);
    expect(meshPt[1]).toBeCloseTo(0, 6);
    expect(meshPt[2]).toBeCloseTo(10, 6);
    expect(curvePt.x).toBeCloseTo(0, 6);
    expect(curvePt.y).toBeCloseTo(0, 6);
    expect(curvePt.z).toBeCloseTo(10, 6);
  });

  it("snaps Rotate Step 2 Ortho around p0 relative to the p0->p1 reference ray", () => {
    const s = startInteractiveSession("Rotate", {}, ["m1"]);
    const refRad = (30 * Math.PI) / 180;
    s.pickedPoints = [
      [0, 0, 0],
      [10 * Math.cos(refRad), 10 * Math.sin(refRad), 0],
    ];
    // Aim at 112° (82° from the 30° reference ray -> snaps to 30° + 90° = 120°).
    const aimRad = (112 * Math.PI) / 180;
    const aim = new THREE.Vector3(10 * Math.cos(aimRad), 10 * Math.sin(aimRad), 0);
    const ctx = makeOrthoTopContext(s, aim);
    const res = computeInteractivePoint(0, 0, "top", true, ctx);
    expect(res).not.toBeNull();
    const expectedRad = (120 * Math.PI) / 180;
    expect(res!.point[0]).toBeCloseTo(10 * Math.cos(expectedRad), 5);
    expect(res!.point[1]).toBeCloseTo(10 * Math.sin(expectedRad), 5);
    expect(res!.point[2]).toBeCloseTo(0, 5);
  });

  it("resolves Rotate3D Step 3 on the plane perpendicular to the chosen axis (with Ortho)", () => {
    const s = startInteractiveSession("Rotate3D", {}, ["m1"]);
    s.pickedPoints = [
      [0, 0, 0],
      [10, 0, 0],
      [0, 10, 0],
    ];
    const camera = new THREE.PerspectiveCamera(45, 1, 0.1, 200);
    camera.position.set(20, 20, 20);
    camera.lookAt(0, 0, 0);
    camera.updateMatrixWorld();

    // Aim near (0, 2, 10): ~78.7° from +Y around +X.
    const aim = new THREE.Vector3(0, 2, 10);
    const ndc = aim.clone().project(camera);
    const ctx = {
      session: s,
      cplane: WORLD_TOP_CPLANE,
      panes: new Map([["perspective" as const, { camera, target: new THREE.Vector3(0, 0, 0) }]]),
      aids: {
        osnap: false,
        osnapProject: false,
        osnapFilters: { end: true, mid: true, near: true, center: true, int: true, perp: true, grid: false },
        ortho: false,
        planar: false,
        gridSnap: false,
        gridSnapStep: 1,
        smartTrack: false,
        gumball: false,
        gumballMode: "translate" as const,
        showGrid: true,
        recordHistory: false,
      },
      layout: "single" as const,
      canvasWrapEl: null,
      options: undefined,
      ndcForClient: () => new THREE.Vector2(ndc.x, ndc.y),
      findOsnapHit: () => null,
    };

    const free = computeInteractivePoint(0, 0, "perspective", false, ctx);
    expect(free).not.toBeNull();
    expect(free!.point[0]).toBeCloseTo(0, 5);
    expect(free!.point[1]).toBeCloseTo(2, 4);
    expect(free!.point[2]).toBeCloseTo(10, 4);

    const snapped = computeInteractivePoint(0, 0, "perspective", true, ctx);
    expect(snapped).not.toBeNull();
    expect(snapped!.point[0]).toBeCloseTo(0, 5);
    expect(snapped!.point[1]).toBeCloseTo(0, 5);
    expect(snapped!.point[2]).toBeCloseTo(Math.hypot(2, 10), 4);
  });
});
