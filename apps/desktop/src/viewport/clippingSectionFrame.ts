import type { CurveData, Vec3 } from "../types/blueprint";

export interface ClippingSectionState {
  id: string;
  name: string;
  /** Point on the section plane. */
  origin: Vec3;
  /** Unit plane normal (the side the section "looks" toward). */
  normal: Vec3;
  xAxis: Vec3;
  yAxis: Vec3;
  /** Whether the plane currently cuts the model. */
  enabled: boolean;
  /** Whether the plane frame is shown in the viewport. */
  visible: boolean;
  /** Whether the linked drawing (cut curves) is shown live. */
  showDrawing: boolean;
  flip: boolean;
  selected?: boolean;
  cutCurves: CurveData[];
  svg: string;
  /** Scene-curve ids created by ExtractClippingSections for this section. */
  extractedCurveIds: string[];
  meshIds: string[];
  createdAt: number;
}

const v3 = (x: number, y: number, z: number): Vec3 => ({ x, y, z });
const add = (a: Vec3, b: Vec3): Vec3 => v3(a.x + b.x, a.y + b.y, a.z + b.z);
const mul = (a: Vec3, s: number): Vec3 => v3(a.x * s, a.y * s, a.z * s);

/** Four frame corners (CCW) of a `size` x `size` square centred on the section. */
function sanitizeOrigin(o: Vec3): Vec3 {
  return v3(
    Number.isFinite(o?.x) ? o.x : 0,
    Number.isFinite(o?.y) ? o.y : 0,
    Number.isFinite(o?.z) ? o.z : 0,
  );
}
function sanitizeAxis(a: Vec3, fallback: Vec3): Vec3 {
  if (!a || !Number.isFinite(a.x) || !Number.isFinite(a.y) || !Number.isFinite(a.z)) return fallback;
  const len = Math.hypot(a.x, a.y, a.z);
  if (!Number.isFinite(len) || len < 1e-12) return fallback;
  return a;
}
export function clippingSectionFrameCorners(state: ClippingSectionState, size: number): Vec3[] {
  const half = (Number.isFinite(size) && size > 0 ? size : 60) / 2;
  const origin = sanitizeOrigin(state?.origin ?? v3(0, 0, 0));
  let x = sanitizeAxis(state?.xAxis, v3(1, 0, 0));
  let y = sanitizeAxis(state?.yAxis, v3(0, 1, 0));
  // Degenerate (parallel) axes: pick a perpendicular fallback for y.
  const crossLen = Math.hypot(
    x.y * y.z - x.z * y.y,
    x.z * y.x - x.x * y.z,
    x.x * y.y - x.y * y.x,
  );
  if (!Number.isFinite(crossLen) || crossLen < 1e-12) {
    const arbitrary = Math.abs(x.z) < 0.9 ? v3(0, 0, 1) : v3(0, 1, 0);
    const cx = x.y * arbitrary.z - x.z * arbitrary.y;
    const cy = x.z * arbitrary.x - x.x * arbitrary.z;
    const cz = x.x * arbitrary.y - x.y * arbitrary.x;
    const clen = Math.hypot(cx, cy, cz);
    if (Number.isFinite(clen) && clen >= 1e-12) {
      const scale = Math.hypot(x.x, x.y, x.z) || 1;
      y = v3((cx / clen) * scale, (cy / clen) * scale, (cz / clen) * scale);
    } else {
      y = v3(0, 1, 0);
    }
  }
  const corners: [number, number][] = [
    [-half, -half],
    [half, -half],
    [half, half],
    [-half, half],
  ];
  return corners.map(([u, v]) =>
    add(origin, add(mul(x, u), mul(y, v))),
  );
}
