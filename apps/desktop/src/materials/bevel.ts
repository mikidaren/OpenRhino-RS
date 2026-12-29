import { Vector3 } from "three";
import { tileStride } from "./placement";

// Architectural layers repeat. Their unused wrap pair carries the crease mask
// and radius in model units. Negative GLB layers retain both sampler modes.
export function bevelTiles(
  data: Float32Array,
  tiles: Float32Array,
  solid: number,
  edgeBevelMm: number,
  metres: number,
  overrides: number[],
) {
  if (!Number.isFinite(metres) || metres === 0) metres = 1;
  if (!Number.isFinite(solid) || solid < 0) solid = 0;
  if (!edgeBevelMm && !overrides.some(Boolean)) return tiles;
  const out = tiles.slice();
  const pairs = new Map<string, number>();
  const point = (i: number) => new Vector3().fromArray(data, i);
  function mark(i: number, other: number) {
    const row = Math.floor(i / 36) * tileStride;
    const width = overrides[tiles[row] - 1] || edgeBevelMm;
    if (!width) return;
    const corner = i % 36;
    const a = i - corner + ((corner + 12) % 36);
    const n = point(a + 3);
    if (n.dot(point(other + 3)) > 0.95) return;
    const bit = corner / 12 + (n.dot(point(other).sub(point(a))) > 0 ? 3 : 0);
    out[row + 7] = -(-out[row + 7] | (1 << bit));
    out[row + 8] = width / (1000 * metres);
  }
  for (let i = 0; i < solid * 12; i += 36) {
    if (tiles[(i / 36) * tileStride] < 0) continue;
    const keys = [0, 12, 24].map((j) => data.subarray(i + j, i + j + 3).join(","));
    for (let j = 0; j < 3; j++) {
      const a = keys[(j + 1) % 3],
        b = keys[(j + 2) % 3];
      const key = a < b ? a + "/" + b : b + "/" + a;
      const prior = pairs.get(key);
      const index = i + j * 12;
      if (prior === undefined) pairs.set(key, index);
      else {
        mark(index, prior);
        mark(prior, index);
        pairs.delete(key);
      }
    }
  }
  return out;
}
