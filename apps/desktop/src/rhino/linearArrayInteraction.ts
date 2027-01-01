import type { CurveData, InteractiveSessionState, TriMeshData } from "../types/blueprint";

export function linearArrayCount(session: InteractiveSessionState): number | undefined {
  const count = Number(session.options.Items ?? Object.entries(session.options).find(([key]) => /^(items|number)$/i.test(key))?.[1]);
  return Number.isInteger(count) && count >= 2 && count <= (session.exactArray?.maxItems ?? 1000) ? count : undefined;
}

type Point = [number, number, number];

export function linearArrayStep(from: Point, to: Point, count: number): Point | undefined {
  const step: Point = [to[0]-from[0], to[1]-from[1], to[2]-from[2]];
  return step.some(v => v !== 0) && step.every(v => Number.isFinite(v * (count-1))) ? step : undefined;
}

/** Reject oversize interactive arrays rather than showing a misleading subset. */
export function linearPreviewFits(count: number, meshes: readonly TriMeshData[], curves: readonly CurveData[]): boolean {
  const points = meshes.reduce((sum,m) => sum + m.positions.length + m.edges.length, 0)
    + curves.reduce((sum,c) => sum + c.points.length, 0);
  return (count-1) * (meshes.length + curves.length) <= 5000 && (count-1) * points <= 250000;
}
