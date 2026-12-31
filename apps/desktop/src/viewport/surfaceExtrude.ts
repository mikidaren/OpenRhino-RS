export type SurfaceExtrudeAxis = [number, number, number];

// The model host authorizes the source and owns the extrusion transaction.
export type SurfaceExtrudeLease = {
  isCurrent(): boolean;
  commit(distance: number): void;
  cancel(): void;
};

export type SurfaceExtrudeHost = {
  sourceId: string;
  normal: SurfaceExtrudeAxis;
  begin(axis: SurfaceExtrudeAxis): SurfaceExtrudeLease | null;
};

// Frames supply unit axes. Check each component because a tilted surface
// may legitimately sweep a different closed volume along all three axes.
export function surfaceExtrudeAxisMask(normal: Readonly<SurfaceExtrudeAxis>, axes: readonly Readonly<SurfaceExtrudeAxis>[]) {
  const length = Math.hypot(...normal);
  if (!(length > 0) || !Number.isFinite(length)) return 0;
  return axes.reduce((mask, [x, y, z], i) =>
    Math.abs(normal[0]*x+normal[1]*y+normal[2]*z) / length > 1e-10 ? mask | (1 << i) : mask, 0);
}
