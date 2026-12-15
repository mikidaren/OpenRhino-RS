export type FaceCopyGripLease = {
  isCurrent(): boolean;
  commit(distance: number): void;
  cancel(): void;
};

// The blue move arrow is aligned to the picked face normal. The separate
// gold extrusion dot still has its own meaning, even on that same axis.
export function isFaceCopyGrip(kind: string, axisIndex: number, component: string, sketchup: boolean) {
  return kind === "move" && axisIndex === 2 && component === "face" && !sketchup;
}
