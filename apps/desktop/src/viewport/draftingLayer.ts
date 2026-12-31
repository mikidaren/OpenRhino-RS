import type { MeasurementUnit } from "../core/measurement";
import type {DimensionStyle} from "./dimensionStyle";
import type * as THREE from "three";
import { buildDraftingGroup, type DraftingAnnotation } from "./drafting";

/** One annotation generation owns its hit targets and only the resources
 * allocated by the builder, never resources attached later by other tools. */
export class DraftingLayer {
  private active: { group: THREE.Group; release: () => void } | null = null;

  get group() { return this.active?.group ?? null; }

  clear() { this.active?.release(); }

  replace(scene: THREE.Scene, annotations: DraftingAnnotation[], selectedId: string | null, units?: MeasurementUnit,dimensionStyle?:DimensionStyle) {
    this.clear();
    if (!annotations.length) return;
    const owned = new Set<{ dispose(): void }>();
    const group = buildDraftingGroup(annotations, selectedId, resource => owned.add(resource), units,dimensionStyle);
    const release = () => {
      if (this.active?.group !== group) return;
      this.active = null;
      group.removeFromParent();
      for (const resource of owned) resource.dispose();
      owned.clear();
    };
    this.active = { group, release };
    scene.add(group);
    return release;
  }
}
