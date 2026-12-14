// Shared projected areas for polygonal rings, in squared model units.
// Callers own validation, tolerances, and the meaning of positive offsets.
type XY = readonly [number, number];
type XYZ = readonly [number, number, number];

// Translate BEFORE multiplying: a 125 mm survey post can otherwise lose
// its winding. First and last edges contribute zero in this local frame.
function coordinateArea2(ring: readonly (readonly number[])[], u: number, v: number): number {
  if (ring.length < 3) return 0;
  const origin = ring[0];
  let sum = 0;
  for (let i = 1; i + 1 < ring.length; i++) {
    const a = ring[i], b = ring[i + 1];
    sum += (a[u] - origin[u]) * (b[v] - origin[v]) - (b[u] - origin[u]) * (a[v] - origin[v]);
  }
  return sum;
}

export function twiceSignedAreaXY(ring: readonly (XY | XYZ)[]): number {
  return coordinateArea2(ring, 0, 1);
}

export function signedAreaXY(ring: readonly (XY | XYZ)[]): number {
  return twiceSignedAreaXY(ring) / 2;
}

/** Polygon normal scaled by twice its area. Used for the direction
 * of closed lofts and sweeps, without changing their degeneracy threshold. */
export function twiceAreaVector(ring: readonly XYZ[]): [number, number, number] {
  return [coordinateArea2(ring, 1, 2), coordinateArea2(ring, 2, 0), twiceSignedAreaXY(ring)];
}
