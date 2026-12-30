import { Camera, Matrix4 } from "three";

export const formats = ["16:9", "3:2", "4:3", "1:1", "9:16"];
export function aspectOf(format: string) {
  if (typeof format !== "string" || !format.trim()) return 0;
  const parts = format.split(":");
  if (parts.length !== 2) return 0;
  const x = Number(parts[0]);
  const y = Number(parts[1]);
  if (!Number.isFinite(x) || !Number.isFinite(y) || x <= 0 || y <= 0) return 0;
  return x / y;
}
// Fractions of the live camera rectangle, shared between mask and export.
export function frame(view: number, ratio: number) {
  if (!Number.isFinite(view) || view <= 0 || !Number.isFinite(ratio) || ratio <= 0) {
    return { x: 1, y: 1 };
  }
  const x = Math.min(1, ratio / view);
  const y = Math.min(1, view / ratio);
  return { x: x > 0 && Number.isFinite(x) ? x : 1, y: y > 0 && Number.isFinite(y) ? y : 1 };
}
export function cropped<T extends Camera>(camera: T, view: number, ratio: number) {
  if (!Number.isFinite(view) || view <= 0 || !Number.isFinite(ratio) || ratio <= 0) return camera;
  const { x, y } = frame(view, ratio);
  if (!Number.isFinite(x) || !Number.isFinite(y) || x <= 0 || y <= 0) return camera;
  const copy = camera.clone();
  copy.projectionMatrix.premultiply(new Matrix4().makeScale(1 / x, 1 / y, 1));
  copy.projectionMatrixInverse.copy(copy.projectionMatrix).invert();
  return copy;
}