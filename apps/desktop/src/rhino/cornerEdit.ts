import type { CurveData } from "../types/blueprint";

// Keep IDs, layers and unrelated scene objects. Refuse stale previews, not a partial edit.
export function applyCornerEdit(scene: CurveData[], edit: { original: CurveData[]; replacements?: CurveData[] }, addition: CurveData) {
  if (!edit.original.every(c => scene.includes(c) && scene.filter(item => item.id === c.id).length === 1)) return null;
  return [...scene.map(c => {
    const i = edit.original.indexOf(c);
    return i < 0 || !edit.replacements ? c : { ...c, points: edit.replacements[i]!.points };
  }), addition];
}
