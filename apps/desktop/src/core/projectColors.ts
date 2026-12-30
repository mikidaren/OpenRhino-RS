import type { TriMeshData } from "../types/blueprint";

/** Only document meshes and block definitions reach this boundary.
 * Never infer a legend from ordinary vertex paint or persist a viewport cache. */
function own(source: unknown, key: string): unknown {
  if (!source || typeof source !== "object") return undefined;
  return Object.prototype.hasOwnProperty.call(source, key) ? (source as Record<string, unknown>)[key] : undefined;
}

export function restoreProjectColors(mesh: TriMeshData, source: Record<string,unknown>, strict:boolean) {
  const colors = own(source, "vertexColors") ?? own(source, "vertex_colors");
  if (colors != null && !(Array.isArray(colors) && colors.length === 0)) {
    const rgb: [number,number,number][] = [];
    if (Array.isArray(colors) && colors.length === mesh.positions.length) {
      for (const row of colors) {
        if (!Array.isArray(row) || row.length !== 3) break;
        const [r,g,b] = row;
        if (![r,g,b].every(n=>typeof n === "number" && Number.isFinite(n) && n >= 0 && n <= 255)) break;
        rgb.push([r as number,g as number,b as number]);
      }
    }
    if (rgb.length && rgb.length === mesh.positions.length) mesh.vertexColors = rgb;
    else if (strict) throw Error(mesh.id + ".vertexColors: expected one RGB triple (0..255) per vertex");
  }
  const raw = own(source, "heatmapMeta") ?? own(source, "heatmap_meta");
  if (raw == null) return;
  const meta = (raw && typeof raw === "object" && !Array.isArray(raw)) ? (raw as Record<string,unknown>) : null;
  if (!meta) {
    if (strict) throw Error(mesh.id + ".heatmapMeta: invalid legend");
    return;
  }
  const title = own(meta, "title");
  const unit = own(meta, "unit");
  const palette = own(meta, "palette");
  const minValue = own(meta, "minValue") ?? own(meta, "min_value");
  const maxValue = own(meta, "maxValue") ?? own(meta, "max_value");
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
