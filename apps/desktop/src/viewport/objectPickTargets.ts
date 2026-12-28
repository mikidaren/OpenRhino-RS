import type { Object3D, Raycaster } from "three";
import { indexedCurveCandidates } from "./curvePickSpatialIndex";

/** Keep record order for coincident hits. Only a mixed SubD/ordinary mask
 * needs per-record classification (which looks up and folds the name). */
export function meshPickTargets(
  records: readonly {id: string; object: Object3D}[],
  locked: ReadonlySet<string>,
  ordinary: boolean,
  subd: boolean,
  passes: (id: string) => boolean,
): Object3D[] {
  const targets: Object3D[] = [];
  if (!ordinary && !subd) return targets;
  for (const {id, object} of records) {
    if (object.visible && !locked.has(id) && (ordinary === subd || passes(id))) {
      targets.push(object);
    }
  }
  return targets;
}

export function curvePickTargets(
  curves: readonly Object3D[], locked: ReadonlySet<string>, enabled: boolean, ray?: Raycaster,
): Object3D[] {
  if (!enabled) return [];
  return (ray ? indexedCurveCandidates(curves, ray) : curves).filter(obj => obj.visible && !locked.has(obj.userData.curveId));
}
