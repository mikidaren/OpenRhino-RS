import type { TriMeshData } from "../types/blueprint";

// Committed triangle coordinates are world metres. Ignore unused vertices.
export function meshElevation(mesh: Pick<TriMeshData, "positions" | "indices">) {
  const { positions, indices } = mesh;
  if (!indices.length || indices.length % 3) return null;
  let bottom = Infinity, top = -Infinity;
  for (const i of indices) {
    const p = positions[i];
    if (!Number.isInteger(i) || !p || !Number.isFinite(p[0]) ||
        !Number.isFinite(p[1]) || !Number.isFinite(p[2])) return null;
    bottom = Math.min(bottom, p[2]);
    top = Math.max(top, p[2]);
  }
  const height = top - bottom;
  return Number.isFinite(height) ? { bottom, top, height } : null;
}
