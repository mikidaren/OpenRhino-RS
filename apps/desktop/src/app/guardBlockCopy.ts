import type { BlockEditContext } from "./blockTransaction";
import type { GumballTransformDelta } from "../types/blueprint";

type Finish = (delta: GumballTransformDelta) => boolean | undefined;

// Linked selections only. `false` restores the viewport preview before any
// writes. `undefined` delegates a valid complete selection (including multiple
// block instances, groups, loose geometry, and rotate/scale Alt-copies) to the
// unified transform+relation path (`applyGumballTransform` + `stageGroupGumballRelations`).
export function guardBlockCopy(
  ids: string[],
  start: BlockEditContext,
  read: () => (BlockEditContext & { ids: string[] }) | null,
  move: Finish | undefined,
  reject: () => void,
): Finish {
  return (delta) => {
    if (!delta.copy && move) return move(delta);
    const live = read();
    const selected = new Set(ids);
    const finiteDelta =
      delta.translate.every(Number.isFinite) &&
      delta.rotateDeg.every(Number.isFinite) &&
      delta.scale.every((s) => Number.isFinite(s) && s !== 0) &&
      delta.pivot.every(Number.isFinite) &&
      (!delta.scaleMatrix || delta.scaleMatrix.every(Number.isFinite));
    if (
      ids.length &&
      selected.size === ids.length &&
      live &&
      live.ids.length === ids.length &&
      live.ids.every((id) => selected.has(id)) &&
      [...selected].every((id) => !live.unavailable.has(id)) &&
      live.session === start.session &&
      live.revision === start.revision &&
      live.scene.blockInstances === start.scene.blockInstances &&
      live.scene.blocks === start.scene.blocks &&
      live.scene.sceneMeshes === start.scene.sceneMeshes &&
      live.scene.sceneCurves === start.scene.sceneCurves &&
      finiteDelta
    ) {
      // Every touched block instance must be selected in full so no copy splits an instance.
      const touched = live.scene.blockInstances.filter((inst) =>
        inst.objectIds.some((id) => selected.has(id)),
      );
      if (touched.every((inst) => inst.objectIds.every((id) => selected.has(id)))) {
        return undefined;
      }
    }
    reject();
    return false;
  };
}
