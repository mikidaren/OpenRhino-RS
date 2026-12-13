import type { CurveData, Vec3 } from "../../types/blueprint";

// Mirror openrhino-geom sweep.rs. Keep the seam and winding, allocating
// integer edge spans within each half-perimeter, even for thin rectangles.
export function rectangleLoftRing(section: CurveData, ring: Vec3[], count: number): Vec3[] | null {
  if (!section.closed || section.kind !== "Rectangle" || ring.length !== 4 || count < 4) return null;
  const edge = (i: number) => {
    const a = ring[i], b = ring[(i + 1) % 4];
    return { x: b.x - a.x, y: b.y - a.y, z: b.z - a.z };
  };
  const x = edge(0), y = edge(1), back = edge(2);
  const length = (p: Vec3) => Math.sqrt(p.x * p.x + p.y * p.y + p.z * p.z);
  const w = length(x), h = length(y);
  if (!Number.isFinite(w + h) || Math.min(w, h) <= 1e-12
    || Math.abs(x.x * y.x + x.y * y.y + x.z * y.z) > 1e-9 * w * h
    || length({ x: x.x + back.x, y: x.y + back.y, z: x.z + back.z }) > 1e-9 * Math.min(w, h)) {
    return null;
  }
  const out: Vec3[] = [];
  const half = Math.floor(count / 2);
  for (const [start, budget] of [[0, half], [2, count - half]]) {
    const along = Math.max(1, Math.min(budget - 1, Math.round(budget * (w / (w + h)))));
    for (const [i, steps] of [[start, along], [start + 1, budget - along]]) {
      const a = ring[i], d = edge(i);
      out.push({ ...a });
      for (let j = 1; j < steps; ++j) {
        const t = j / steps;
        out.push({ x: a.x + d.x * t, y: a.y + d.y * t, z: a.z + d.z * t });
      }
    }
  }
  return out;
}
