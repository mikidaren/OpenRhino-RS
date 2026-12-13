import type { TriMeshData } from "../types/blueprint";

/** Only document meshes and block definitions reach this boundary.
 * Never infer a legend from ordinary vertex paint or persist a viewport cache. */
export function restoreProjectColors(mesh: TriMeshData, source: Record<string,unknown>, strict:boolean) {
  const colors = source.vertexColors ?? source.vertex_colors;
  if (colors != null && !(Array.isArray(colors) && colors.length === 0)) {
    const rgb: [number,number,number][] = [];
    if (Array.isArray(colors) && colors.length === mesh.positions.length) {
      for (const row of colors) {
        if (!Array.isArray(row) || row.length !== 3) break;
        const [r,g,b] = row;
        if (![r,g,b].every(n=>Number.isFinite(n) && n >= 0 && n <= 255)) break;
        rgb.push([r,g,b]);
      }
    }
    if (rgb.length && rgb.length === mesh.positions.length) mesh.vertexColors = rgb;
    else if (strict) throw Error(mesh.id + ".vertexColors: expected one RGB triple (0..255) per vertex");
  }
  const raw = source.heatmapMeta ?? source.heatmap_meta;
  if (raw == null) return;
  const meta = raw as Record<string,unknown>;
  const {title, unit, palette} = meta;
  const minValue = meta.minValue ?? meta.min_value;
  const maxValue = meta.maxValue ?? meta.max_value;
  if (typeof title !== "string" || typeof unit !== "string" ||
      typeof minValue !== "number" || !Number.isFinite(minValue) ||
      typeof maxValue !== "number" || !Number.isFinite(maxValue) ||
      (palette !== undefined && typeof palette !== "string")) {
    if (strict) throw Error(mesh.id + ".heatmapMeta: invalid legend");
    return;
  }
  mesh.heatmapMeta = {title,unit,minValue,maxValue};
  if (typeof palette === "string") mesh.heatmapMeta.palette = palette;
}
