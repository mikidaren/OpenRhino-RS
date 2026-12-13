import { DoubleSide, type Material } from "three";
import type { PreviewSource } from "../core/blueprint/bakeOwnership";
import type { ArchObjectProps, TriMeshData } from "../types/blueprint";

// Replaced along with scene materials. No model traversal on animation frames.
export function createPreviewOrbitPass() {
  const candidates: { id: string; material: Material }[] = [];
  function track(mesh: TriMeshData & {previewSource?: PreviewSource}, material: Material | Material[], props?: ArchObjectProps) {
    // The workbench synthesizes a default ArchObjectProps for every preview.
    if (props && (props.materialId !== "default" || props.customColor != null || props.customOpacity != null ||
                  props.customRoughness != null || props.customMetalness != null)) return;
    if (!mesh.previewSource?.automaticCoral || mesh.bakeSource || mesh.opacity !== 0.84 ||
        mesh.roughness !== 0.55 || mesh.metalness !== 0.05 ||
        mesh.color[0] !== 214 || mesh.color[1] !== 92 || mesh.color[2] !== 92 ||
        Array.isArray(material) || !material.transparent || material.opacity !== 0.84 ||
        material.side !== DoubleSide || material.forceSinglePass) return;
    candidates.push({id:mesh.id,material});
  }
  // Compare with the last rendered frame, not pointer events: start/end
  // and a preview rebuild can all happen before the next frame.
  let active = false;
  let protectedSelection: readonly string[] | undefined;
  function update(orbiting: boolean, selected: readonly string[]) {
    if (active === orbiting && (!active || protectedSelection === selected)) return;
    active = orbiting;
    protectedSelection = active ? selected : undefined;
    const protectedIds = orbiting && selected.length ? new Set(selected) : null;
    for (const { id, material } of candidates) {
      const single = orbiting && !protectedIds?.has(id);
      if (material.forceSinglePass === single) continue;
      material.forceSinglePass = single;
      // Three's two-pass path restores DoubleSide but leaves the front shader bound.
      material.needsUpdate = true;
    }
  }
  return { track, update };
}
