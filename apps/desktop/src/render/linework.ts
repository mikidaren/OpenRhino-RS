import { Vector3 } from "three";
import type { KernelReadProjectionV2 } from "../app/kernelReadProjectionV2";
import type { KernelReadDisplay } from "../viewport/kernelReadDisplay";
import { guidePng } from "./guidePng";

// Body edges are already segment pairs. Standalone architectural curves
// are consecutive points in their local, world-aligned display frame.
export function displaySegments(view: KernelReadProjectionV2, display: KernelReadDisplay) {
  const xyz: number[] = [];
  if (!view || !display) return new Float32Array(xyz);
  const point = new Vector3();
  const caches = Array.isArray(view.caches) ? view.caches : [];
  for (const body of caches) {
    if (!body || typeof body.bodyId !== "string") continue;
    const surface = typeof display.renderSurface === "function" ? display.renderSurface(body.bodyId) : undefined;
    if (!surface || typeof display.isExactVisibleV2 !== "function" || !display.isExactVisibleV2(view, body.bodyId)) continue;
    const edges = Array.isArray(body.edges) ? body.edges : [];
    for (const p of edges) {
      if (!Array.isArray(p) || p.length < 3) continue;
      if (!p.every((v) => Number.isFinite(v))) continue;
      try { point.fromArray(p).applyMatrix4(surface.matrixWorld); } catch { continue; }
      if (!Number.isFinite(point.x) || !Number.isFinite(point.y) || !Number.isFinite(point.z)) continue;
      xyz.push(point.x, point.y, point.z);
    }
  }
  const curveCaches = Array.isArray(view.curveCaches) ? view.curveCaches : [];
  for (const curve of curveCaches) {
    if (!curve || typeof curve.entityId !== "string") continue;
    if (typeof display.isExactVisibleV2 !== "function" || !display.isExactVisibleV2(view, curve.entityId)) continue;
    const origin = curve.placement?.origin;
    if (!origin || !Number.isFinite(origin.x) || !Number.isFinite(origin.y) || !Number.isFinite(origin.z)) continue;
    const positions = Array.isArray(curve.positions) ? curve.positions : [];
    for (let i = 1; i < positions.length; i++) {
      const a = positions[i - 1], b = positions[i];
      if (!Array.isArray(a) || !Array.isArray(b) || a.length < 3 || b.length < 3) continue;
      if (![...a, ...b].every((v) => Number.isFinite(v))) continue;
      xyz.push(a[0] + origin.x, a[1] + origin.y, a[2] + origin.z, b[0] + origin.x, b[1] + origin.y, b[2] + origin.z);
    }
  }
  try {
    const native = typeof display.renderNativeSegments === "function" ? display.renderNativeSegments() : [];
    if (Array.isArray(native)) for (const seg of native) if (Number.isFinite(seg)) xyz.push(seg);
  } catch {
    // ignore
  }
  return new Float32Array(xyz);
}

export function lineworkPng(width: number, height: number, mask: Uint8Array) {
  if (!Number.isInteger(width) || !Number.isInteger(height) || width <= 0 || height <= 0) {
    throw new Error("Linework dimensions must be positive integers.");
  }
  const safeMask = mask instanceof Uint8Array ? mask : new Uint8Array();
  const paper = new Uint8Array((width + 1) * height);
  const overlay = new Uint8Array((2 * width + 1) * height);
  let i = 0;
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++, i++) {
      const value = i < safeMask.length ? Math.min(255, Math.max(0, safeMask[i])) : 0;
      paper[i + y + 1] = 255 - value;
      overlay[2 * i + y + 2] = value;
    }
  }
  return {
    "Linework.png": guidePng(width, height, 1, paper),
    "Linework-Alpha.png": guidePng(width, height, "gray-alpha", overlay),
  };
}
