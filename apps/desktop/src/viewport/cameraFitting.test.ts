/*
 * Unit tests for the Wave S1-F camera/fitting extraction:
 * `paneAtClient` quadrant routing, model/selection bounding boxes and
 * perspective/orthographic pane framing in `fitPaneToBox`.
 */
import { describe, expect, it } from "vitest";
import * as THREE from "three";
import type { CameraPreset } from "../types/blueprint";
import type { PaneState } from "./cameraController";
import {
  computeModelBox,
  computeSelectedBox,
  fitPaneToBox,
  paneAtClient,
  paneRectForPreset,
  type ContainerRect,
} from "./cameraFitting";

const rect: ContainerRect = { left: 20, top: 10, width: 800, height: 600 };

function makePane(
  preset: CameraPreset,
  camera: THREE.PerspectiveCamera | THREE.OrthographicCamera,
): PaneState {
  const controls = {
    target: new THREE.Vector3(),
    update() {},
    minDistance: 0.5,
  } as unknown as PaneState["controls"];
  return { preset, camera, target: new THREE.Vector3(), controls, viewHeight: 100 };
}

function boxCorners(box: THREE.Box3): THREE.Vector3[] {
  const { min, max } = box;
  const corners: THREE.Vector3[] = [];
  for (const x of [min.x, max.x]) for (const y of [min.y, max.y]) for (const z of [min.z, max.z]) {
    corners.push(new THREE.Vector3(x, y, z));
  }
  return corners;
}

function expectBoxFramed(camera: THREE.Camera, box: THREE.Box3): void {
  camera.updateMatrixWorld();
  for (const corner of boxCorners(box)) {
    const p = corner.clone().project(camera);
    expect(Math.abs(p.x)).toBeLessThanOrEqual(1 + 1e-6);
    expect(Math.abs(p.y)).toBeLessThanOrEqual(1 + 1e-6);
    expect(p.z).toBeGreaterThanOrEqual(-1);
    expect(p.z).toBeLessThanOrEqual(1);
  }
}

describe("paneAtClient", () => {
  it("returns the active preset anywhere inside a single view", () => {
    expect(paneAtClient(25, 15, rect, "single", "perspective")).toBe("perspective");
    expect(paneAtClient(419, 309, rect, "single", "front")).toBe("front");
  });

  it("rejects points outside the container and empty rects", () => {
    expect(paneAtClient(19, 100, rect, "single", "perspective")).toBeNull();
    expect(paneAtClient(100, 9, rect, "single", "perspective")).toBeNull();
    expect(paneAtClient(820, 100, rect, "single", "perspective")).toBeNull();
    expect(paneAtClient(100, 610, rect, "single", "perspective")).toBeNull();
    expect(paneAtClient(100, 100, { ...rect, width: 0 }, "single", "perspective")).toBeNull();
  });

  it("routes each four-view quadrant to its preset", () => {
    // TL Top, TR Perspective, BL Front, BR Right.
    expect(paneAtClient(20 + 200, 10 + 150, rect, "4view", "top")).toBe("top");
    expect(paneAtClient(20 + 600, 10 + 150, rect, "4view", "top")).toBe("perspective");
    expect(paneAtClient(20 + 200, 10 + 450, rect, "4view", "top")).toBe("front");
    expect(paneAtClient(20 + 600, 10 + 450, rect, "4view", "top")).toBe("right");
  });
});

describe("bounding boxes", () => {
  it("computes the world box of the model group", () => {
    const group = new THREE.Group();
    const mesh = new THREE.Mesh(new THREE.BoxGeometry(2, 2, 2));
    mesh.position.set(5, 0, 0);
    group.add(mesh);
    const box = computeModelBox(group)!;
    expect(box.min.x).toBeCloseTo(4);
    expect(box.max.x).toBeCloseTo(6);
    expect(box.min.y).toBeCloseTo(-1);
    expect(box.max.y).toBeCloseTo(1);
  });

  it("returns null for an empty model and unions CAD bounds only on request", () => {
    const empty = new THREE.Group();
    expect(computeModelBox(empty)).toBeNull();
    const group = new THREE.Group();
    group.add(new THREE.Mesh(new THREE.BoxGeometry(2, 2, 2)));
    const cadBounds = new THREE.Box3(new THREE.Vector3(-10, -1, -1), new THREE.Vector3(-8, 1, 1));
    expect(computeModelBox(group)!.min.x).toBeCloseTo(-1);
    expect(computeModelBox(group, false, cadBounds)!.min.x).toBeCloseTo(-1);
    expect(computeModelBox(group, true, cadBounds)!.min.x).toBeCloseTo(-10);
  });

  it("unions selected mesh and curve boxes and ignores unselected records", () => {
    const record = (id: string, x: number) => ({
      id,
      object: new THREE.Object3D(),
      box: new THREE.Box3(new THREE.Vector3(x, 0, 0), new THREE.Vector3(x + 1, 1, 1)),
    });
    const box = computeSelectedBox({
      records: [record("mesh-a", 0), record("mesh-b", 100)],
      curveRecords: [record("curve-a", 5)],
      selectedIds: ["mesh-a"],
      selectedCurveIds: ["curve-a"],
    })!;
    expect(box.min.x).toBeCloseTo(0);
    expect(box.max.x).toBeCloseTo(6);
    expect(computeSelectedBox({ records: [], selectedIds: [] })).toBeNull();
  });
});

describe("fitPaneToBox framing", () => {
  const box = new THREE.Box3(new THREE.Vector3(0, 0, 0), new THREE.Vector3(2, 2, 2));
  const center = box.getCenter(new THREE.Vector3());

  it("frames a perspective pane around the box", () => {
    const camera = new THREE.PerspectiveCamera(45, rect.width / rect.height, 0.1, 5000);
    const pane = makePane("perspective", camera);
    fitPaneToBox(pane, box, true, paneRectForPreset("single", "perspective", rect.width, rect.height));
    expect(pane.target.distanceTo(center)).toBeLessThan(1e-9);
    expect(camera.position.distanceTo(center)).toBeGreaterThan(0);
    expectBoxFramed(camera, box);
  });

  it("frames an orthographic pane and resets its frustum zoom", () => {
    const camera = new THREE.OrthographicCamera(-1, 1, 1, -1, 0.1, 5000);
    camera.zoom = 3;
    const pane = makePane("top", camera);
    pane.viewHeight = 100;
    fitPaneToBox(pane, box, true, paneRectForPreset("single", "top", rect.width, rect.height));
    expect(pane.target.distanceTo(center)).toBeLessThan(1e-9);
    expect(camera.zoom).toBe(1);
    expect(pane.viewHeight).toBeGreaterThan(0);
    expect(camera.top - camera.bottom).toBeCloseTo(pane.viewHeight);
    expectBoxFramed(camera, box);
  });

  it("keeps the current view direction when usePresetDir is false", () => {
    const camera = new THREE.PerspectiveCamera(45, 1, 0.1, 5000);
    camera.position.set(0, 0, 30);
    const pane = makePane("front", camera);
    const before = camera.position.clone().sub(pane.target).normalize();
    fitPaneToBox(pane, box, false, paneRectForPreset("single", "front", 400, 400));
    const after = camera.position.clone().sub(pane.target).normalize();
    expect(after.dot(before)).toBeCloseTo(1);
    expectBoxFramed(camera, box);
  });
});
