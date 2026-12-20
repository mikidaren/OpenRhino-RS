import type { CurveData } from "../types/blueprint";
import type { CurveTransformOptions } from "./types";
import { clone } from "./sceneHelpers";

export function curveTransform(c: CurveData, opts: CurveTransformOptions): CurveData {
  const out = clone(c);
  const pivot = opts.pivot ?? [0, 0, 0];
  const rad = (d: number) => (d * Math.PI) / 180;
  out.points = out.points.map((p) => {
    let x = p.x;
    let y = p.y;
    let z = p.z;
    if (opts.scaleMatrix && opts.scaleMatrix.length >= 9) {
      const m = opts.scaleMatrix;
      const dx = x - pivot[0];
      const dy = y - pivot[1];
      const dz = z - pivot[2];
      x = pivot[0] + m[0]! * dx + m[1]! * dy + m[2]! * dz;
      y = pivot[1] + m[3]! * dx + m[4]! * dy + m[5]! * dz;
      z = pivot[2] + m[6]! * dx + m[7]! * dy + m[8]! * dz;
    } else if (opts.scale) {
      x = pivot[0] + (x - pivot[0]) * opts.scale[0];
      y = pivot[1] + (y - pivot[1]) * opts.scale[1];
      z = pivot[2] + (z - pivot[2]) * opts.scale[2];
    }
    if (opts.rotateDeg) {
      const [rx, ry, rz] = opts.rotateDeg;
      if (rx) {
        const dx = x - pivot[0];
        const dy = y - pivot[1];
        const dz = z - pivot[2];
        y = pivot[1] + dy * Math.cos(rad(rx)) - dz * Math.sin(rad(rx));
        z = pivot[2] + dy * Math.sin(rad(rx)) + dz * Math.cos(rad(rx));
      }
      if (ry) {
        const dx = x - pivot[0];
        const dy = y - pivot[1];
        const dz = z - pivot[2];
        x = pivot[0] + dx * Math.cos(rad(ry)) + dz * Math.sin(rad(ry));
        z = pivot[2] - dx * Math.sin(rad(ry)) + dz * Math.cos(rad(ry));
      }
      if (rz) {
        const dx = x - pivot[0];
        const dy = y - pivot[1];
        x = pivot[0] + dx * Math.cos(rad(rz)) - dy * Math.sin(rad(rz));
        y = pivot[1] + dx * Math.sin(rad(rz)) + dy * Math.cos(rad(rz));
      }
    }
    if (opts.mirrorNormal) {
      const n = opts.mirrorNormal;
      const len = Math.hypot(n[0], n[1], n[2]) || 1;
      const dot = (x - pivot[0]) * n[0] / len + (y - pivot[1]) * n[1] / len + (z - pivot[2]) * n[2] / len;
      x -= 2 * dot * n[0] / len;
      y -= 2 * dot * n[1] / len;
      z -= 2 * dot * n[2] / len;
    }
    if (opts.translate) {
      x += opts.translate[0];
      y += opts.translate[1];
      z += opts.translate[2];
    }
    return { x, y, z };
  });
  return out;
}
