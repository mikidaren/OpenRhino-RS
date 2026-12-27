import * as THREE from "three";
import { computeInteractivePoint, type ComputeInteractivePointContext } from "../viewport/osnap";
import { expect, it } from "vitest";
import { applyInteractiveTextInput, applyInteractivePoint, computeInteractivePreview, startInteractiveSession } from "./interactive";
import type { TriMeshData } from "../types/blueprint";

function reference(exact = false) {
  const s = startInteractiveSession("Scale1D", { Copy: "Yes" }, ["roof"]);
  if (exact) {
    s.exactGhostMesh = {
      id: "roof",
      name: "Roof",
      layer: "Default",
      color: [180, 180, 180],
      positions: [[0, 0, 0], [1, 0, 0], [0, 0, 3]],
      normals: [[0, 1, 0], [0, 1, 0], [0, 1, 0]],
      indices: [0, 1, 2],
      edges: [],
    } as TriMeshData;
  }
  const base = applyInteractivePoint(s, [0, 0, 0], "Default", []).session!;
  return applyInteractivePoint(base, [0, 0, 3], "Default", []).session!;
}

it("projects off-axis 3D snaps onto the 1D scale axis instead of using 3D Euclidean length", () => {
  const s = reference(true);
  // Matches the real Perspective screenshot scenario: Z-axis Scale1D snapped to a distant corner.
  const base = applyInteractivePoint(startInteractiveSession("Scale1D", { Copy: "Yes" }, ["roof"]), [0, 0, 0], "Default", []).session!;
  base.exactGhostMesh = s.exactGhostMesh;
  const s2 = applyInteractivePoint(base, [0, 0, 1], "Default", []).session!;
  const offAxis: [number, number, number] = [16.7, 0, 2.5];
  const preview = computeInteractivePreview(s2, offAxis, []);
  expect(preview.dimensionLabel).toContain("Scale1D ×2.50 (L0 1.0, L1 2.5)");
  expect(preview.markers.slice(-1)[0]).toEqual([0, 0, 2.5]);
  expect(preview.guideLines.some((g) => g.from[0] === 16.7 && g.to[0] === 0 && g.to[2] === 2.5)).toBe(true);
  const committed = applyInteractivePoint(s2, offAxis, "Default", []);
  expect(committed.status).toBe("commit");
  expect(committed.transformAction).toMatchObject({
    scaleAxis: [0, 0, 1],
    scaleFactor: 2.5,
    scaleReferenceLengths: [1, 2.5],
  });
});

it("keeps degenerate zero-projection clicks on step 2 for exact Scale1D", () => {
  const s = reference(true);
  const out = applyInteractivePoint(s, [16.7, 0, 0], "Default", []);
  expect(out.status).toBe("continue");
  expect(out.session?.pickedPoints).toHaveLength(2);
  expect(out.logMessage).toContain("nonzero distance along the scale axis");
});

it("preserves an intentionally tiny axial movement and explicit signed factor", () => {
  const s = reference();
  expect(applyInteractivePoint(s, [0, 0, -6e-14], "Default", []).transformAction?.scaleFactor).toBeCloseTo(-6e-14 / 3, 24);
  expect(applyInteractiveTextInput(s, "2,0,-0.00000000000006", [0, 0, 0], "Default", []).transformAction?.scaleFactor).toBeCloseTo(-6e-14 / 3, 24);
  expect(applyInteractiveTextInput(s, "-0.00000000000006m", [0, 0, 0], "Default", []).transformAction?.scaleFactor).toBeCloseTo(-6e-14 / 3, 24);
  s.options.__scaleFactor = "-2e-14";
  expect(applyInteractivePoint(s, [2, 0, 0], "Default", []).transformAction?.scaleFactor).toBe(-2e-14);
});

it("tracks the 1D reference axis smoothly in Perspective even far off the 3px line and ignores synthetic Near hits", () => {
  const s = reference();
  const camera = new THREE.PerspectiveCamera(48, 1, 0.1, 200);
  camera.position.set(10, -15, 12);
  camera.up.set(0, 0, 1);
  camera.lookAt(0, 0, 4);
  camera.updateMatrixWorld(true);
  const ctx: ComputeInteractivePointContext = {
    session: s,
    panes: new Map([["perspective", { camera, target: new THREE.Vector3(0, 0, 4) }]]),
    aids: { gridSnap: false, planar: false, osnap: true } as ComputeInteractivePointContext["aids"],
    canvasWrapEl: { getBoundingClientRect: () => ({ width: 1000, height: 1000 }) } as HTMLDivElement,
    options: undefined,
    layout: "single",
    ndcForClient: () => new THREE.Vector2(),
    findOsnapHit: () => null,
    findSurfaceHit: () => [40, 20, 0],
  };
  const pick = (world: number[]) => {
    const n = new THREE.Vector3(...world).project(camera);
    ctx.ndcForClient = () => new THREE.Vector2(n.x, n.y);
    return computeInteractivePoint(0, 0, "perspective", false, ctx)!.point;
  };
  const axial = pick([0, 0, 8]);
  const offAxis = pick([4, 0, 5]);
  expect(axial[0]).toBeCloseTo(0, 8);
  expect(axial[1]).toBeCloseTo(0, 8);
  expect(axial[2]).toBeCloseTo(8, 8);
  // Even far off the 3px vertical line, free-space ray tracks the Z axis (x=0, y=0)
  // and is NOT hijacked by findSurfaceHit returning [40, 20, 0].
  expect(offAxis[0]).toBeCloseTo(0, 8);
  expect(offAxis[1]).toBeCloseTo(0, 8);
  expect(offAxis[2]).toBeGreaterThan(0);
  const action = applyInteractivePoint(s, offAxis, "Default", []).transformAction;
  expect(action?.scaleAxis).toEqual([0, 0, 1]);
  expect(action?.scaleFactor).toBeCloseTo(offAxis[2] / 3, 8);
});
