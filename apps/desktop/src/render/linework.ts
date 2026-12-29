import { Vector3 } from "three";
import type { KernelReadProjectionV2 } from "../app/kernelReadProjectionV2";
import type { KernelReadDisplay } from "../viewport/kernelReadDisplay";
import { guidePng } from "./guidePng";

// Body edges are already segment pairs. Standalone architectural curves
// are consecutive points in their local, world-aligned display frame.
export function displaySegments(view: KernelReadProjectionV2, display: KernelReadDisplay) {
  const xyz: number[] = [];
  const point = new Vector3();
  for (const body of view.caches) {
    const surface = display.renderSurface(body.bodyId);
    if (!surface || !display.isExactVisibleV2(view, body.bodyId)) continue;
    for (const p of body.edges) {
      point.fromArray(p).applyMatrix4(surface.matrixWorld);
      xyz.push(point.x, point.y, point.z);
    }
  }
  for (const curve of view.curveCaches ?? []) {
    if (!display.isExactVisibleV2(view, curve.entityId)) continue;
    const { x, y, z } = curve.placement.origin;
    for (let i = 1; i < curve.positions.length; i++) {
      const a = curve.positions[i - 1], b = curve.positions[i];
      xyz.push(a[0] + x, a[1] + y, a[2] + z, b[0] + x, b[1] + y, b[2] + z);
    }
  }
  for (const seg of display.renderNativeSegments()) xyz.push(seg);
  return new Float32Array(xyz);
}

export function lineworkPng(width: number, height: number, mask: Uint8Array) {
  const paper = new Uint8Array((width + 1) * height);
  const overlay = new Uint8Array((2 * width + 1) * height);
  let i = 0;
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++, i++) {
      paper[i + y + 1] = 255 - mask[i];
      overlay[2 * i + y + 2] = mask[i];
    }
  }
  return {
    "Linework.png": guidePng(width, height, 1, paper),
    "Linework-Alpha.png": guidePng(width, height, "gray-alpha", overlay),
  };
}
