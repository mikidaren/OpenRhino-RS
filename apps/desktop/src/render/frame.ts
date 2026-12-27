import { Camera, Matrix4 } from "three";

export const formats = ["16:9", "3:2", "4:3", "1:1", "9:16"];
export function aspectOf(format: string) {
  if (!format) return 0;
  const [x, y] = format.split(":").map(Number);
  return x / y;
}
// Fractions of the live camera rectangle, shared between mask and export.
export function frame(view: number, ratio: number) {
  return { x: ratio ? Math.min(1, ratio / view) : 1, y: ratio ? Math.min(1, view / ratio) : 1 };
}
export function cropped<T extends Camera>(camera: T, view: number, ratio: number) {
  if (!ratio) return camera;
  const { x, y } = frame(view, ratio);
  const copy = camera.clone();
  copy.projectionMatrix.premultiply(new Matrix4().makeScale(1 / x, 1 / y, 1));
  copy.projectionMatrixInverse.copy(copy.projectionMatrix).invert();
  return copy;
}
