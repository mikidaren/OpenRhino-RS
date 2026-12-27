// Image-space points are fractions of the source, independent of panel zoom.
export type Mark = [number, number];
export type Gauge = { start: Mark; end: Mark; distance: number };

export function measure({ start, end, distance }: Gauge, aspect: number) {
  const dx = end[0] - start[0],
    dy = (end[1] - start[1]) / aspect;
  const span = Math.hypot(dx, dy);
  if (!span || !(distance > 0)) return;
  const width = distance / span;
  return { width, height: width / aspect, angle: Math.atan2(dy, dx) };
}
