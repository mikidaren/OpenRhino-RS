import { Matrix3, Vector3 } from "three";
import type { FinishTexture } from "./textures";

// Plane coordinates are in metres. Rotation is counterclockwise from +U.
export type Placement = {
  width: number;
  height: number;
  angle: number;
  origin: [number, number];
  flipU?: boolean;
  flipV?: boolean;
};
export type PlacedFinish = FinishTexture & { placement?: Placement; metresPerUnit?: number };

export function fromEdge(origin: [number, number], end: [number, number], aspect: number): Placement {
  const dx = end[0] - origin[0],
    dy = end[1] - origin[1];
  const width = Math.hypot(dx, dy);
  if (!width || !Number.isFinite(aspect) || aspect === 0) throw new RangeError("Pick two distinct points");
  return { origin, width, height: width / aspect, angle: Math.atan2(dy, dx) };
}

export function projection({
  metres,
  placement,
  metresPerUnit = 1,
}: Pick<PlacedFinish, "metres" | "placement" | "metresPerUnit">) {
  const safeMetres = Number.isFinite(metres) && metres !== 0 ? metres : 1;
  const safeMetresPerUnit = Number.isFinite(metresPerUnit) && metresPerUnit !== 0 ? metresPerUnit : 1;
  if (!placement) return new Matrix3().makeScale(safeMetresPerUnit / safeMetres, safeMetresPerUnit / safeMetres);
  const {
    width,
    height,
    angle,
    origin: [x, y],
    flipU,
    flipV,
  } = placement;
  const safeWidth = Number.isFinite(width) && width !== 0 ? width : 1;
  const safeHeight = Number.isFinite(height) && height !== 0 ? height : 1;
  const u = (flipU ? -1 : 1) / safeWidth,
    v = (flipV ? -1 : 1) / safeHeight;
  const c = Math.cos(angle),
    s = Math.sin(angle);
  const scale = new Matrix3().makeScale(safeMetresPerUnit, safeMetresPerUnit);
  return new Matrix3()
    .set(c * u, s * u, -(x * c + y * s) * u, -s * v, c * v, (x * s - y * c) * v, 0, 0, 1)
    .multiply(scale);
}

// A layer number, three unwrapped UV pairs and two wrap modes. Local
// finishes use positive IDs, GLB asset layers use negative IDs, and zero
// names an untextured surface.
// Use the geometric plane even when the shading normals are smoothed.
export const finishSide = 512;
export const finishBytes = finishSide * finishSide * 4;
export const tileStride = 13;
// Projection plane shared by the triangle stream and model-space ruler.
export function projectionAxis(n: Vector3) {
  const x = Math.abs(n.x),
    y = Math.abs(n.y),
    z = Math.abs(n.z);
  return z >= Math.max(x, y) ? 2 : y > x ? 1 : 0;
}

export function triangleWriter() {
  const a = new Vector3(),
    b = new Vector3(),
    c = new Vector3();
  return (data: Float32Array, start: number, tiles: Float32Array, slot: number, matrix: Matrix3) => {
    a.fromArray(data, start);
    const n = b
      .fromArray(data, start + 12)
      .sub(a)
      .cross(c.fromArray(data, start + 24).sub(a));
    const axis = projectionAxis(n);
    const i = axis === 0 ? 1 : 0,
      j = axis === 2 ? 1 : 2;
    let dest = (start / 36) * tileStride;
    tiles[dest++] = slot + 1;
    for (let k = start; k < start + 36; k += 12) {
      a.set(data[k + i], data[k + j], 1).applyMatrix3(matrix);
      tiles[dest++] = a.x;
      tiles[dest++] = a.y;
    }
  };
}
