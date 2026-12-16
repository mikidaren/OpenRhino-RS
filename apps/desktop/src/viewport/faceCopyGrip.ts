import type { Pt } from "../core/geometry/math";

export type FaceCopyGripLease = {
  isCurrent(): boolean;
  commit(offset: Pt): void;
  cancel(): void;
};

// An Alt drag on a move arrow copies a face along that arrow. The gold
// extrusion dot still has its own meaning, including on the normal axis.
export function isFaceCopyGrip(kind: string, axisIndex: number, component: string, sketchup: boolean) {
  return kind === "move" && Number.isInteger(axisIndex) && axisIndex >= 0 && axisIndex <= 2 &&
    component === "face" && !sketchup;
}

export function faceCopyOffset(from: Pt, to: Pt): Pt | undefined {
  const offset: Pt = [to[0]-from[0], to[1]-from[1], to[2]-from[2]];
  const distance = Math.hypot(...offset);
  return Number.isFinite(distance) && distance > 1e-4 ? offset : undefined;
}
