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

export const MAX_ELEVATION_MESHES = 32;

export function selectionElevation(meshes: readonly Pick<TriMeshData, "positions" | "indices">[]) {
  if (!meshes.length || meshes.length > MAX_ELEVATION_MESHES) return null;
  let bottom = Infinity, top = -Infinity;
  for (const mesh of meshes) {
    const bounds = meshElevation(mesh);
    if (!bounds) return null;
    bottom = Math.min(bottom, bounds.bottom);
    top = Math.max(top, bounds.top);
  }
  const height = top - bottom;
  return Number.isFinite(height) ? { bottom, top, height, count: meshes.length } : null;
}

// Use raw selection counts, never a rendered subset of the selection.
export function measurementHint(meshes: number, curves: number, zh: boolean,
  status?: "unsupported" | "invalid" | "block") {
  if (meshes && curves) return zh
    ? `混选了 ${meshes} 个网格和 ${curves} 条曲线。只选网格查整体标高，或单选水平闭合折线查面积。`
    : `Mixed selection (meshes: ${meshes}, curves: ${curves}). Select only meshes for Z bounds or one horizontal closed polyline for area.`;
  if (curves > 1) return zh
    ? `已选 ${curves} 条曲线。未扣洞口。试算需两条同标高、水平闭合且不自交的独立折线（各 ≤512 点），内圈须完全位于外圈内，不能碰边或穿越凹口。`
    : `${curves} curves selected. Holes are not deducted. Select two simple closed horizontal standalone polylines at the same Z (≤512 points each), with one strictly inside the other, without touching or crossing an edge.`;
  if (meshes > MAX_ELEVATION_MESHES) return zh
    ? `已选 ${meshes} 个网格，未计算整体标高。请分批选择，每批最多 ${MAX_ELEVATION_MESHES} 个。`
    : `${meshes} meshes selected. No Z bounds calculated. Select at most ${MAX_ELEVATION_MESHES} per batch.`;
  if (meshes && status === "invalid") return zh
    ? "网格标高无法计算。请逐个选择网格，检查三角面索引和顶点坐标。"
    : "No Z bounds calculated. Select meshes individually and check triangle indices and vertex coordinates.";
  if (meshes && status === "unsupported") return zh
    ? "当前选择不支持标高核查。请只选可见的独立网格，排除图块和 SubD。"
    : "Z bounds unavailable. Select only visible standalone meshes, excluding blocks and SubD.";
  return null;
}
