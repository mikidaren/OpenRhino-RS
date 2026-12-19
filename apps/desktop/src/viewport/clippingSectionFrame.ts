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
export function clippingSectionFrameCorners(state: ClippingSectionState, size: number): Vec3[] {
  const half = (Number.isFinite(size) && size > 0 ? size : 60) / 2;
  const corners: [number, number][] = [
    [-half, -half],
    [half, -half],
    [half, half],
    [-half, half],
  ];
  return corners.map(([u, v]) =>
    add(state.origin, add(mul(state.xAxis, u), mul(state.yAxis, v))),
  );
}
