import type { SubDCage } from "../core/geometry/subd";
import { affinePointTransform, type TransformMeshLocalOptions } from "../core/geometry/localOps";
import { clone } from "./sceneHelpers";

/** Stage edits in bake order; commit only after the previous snapshot has been saved. */
export function stageAffineSubDCages(
  cages: ReadonlyMap<string, SubDCage>,
  sources: readonly { id: string }[],
  targets: readonly string[],
  options: Omit<TransformMeshLocalOptions, "twistDeg">,
): [string, SubDCage][] | undefined {
  if (!cages.size) return;
  const transform = affinePointTransform(options);
  let next: Map<string, SubDCage> | undefined;
  sources.forEach(({ id }, i) => {
    const cage = cages.get(id);
    if (!cage) return;
    const target = targets[i];
    if (!target) throw new Error("Missing baked SubD target");
    const edited = clone(cage);
    edited.vertices = cage.vertices.map(transform);
    if (options.mirrorNormal) edited.faces.forEach(face => face.reverse());
    if (target !== id) edited.name += "_Copy";
    (next ??= new Map(cages)).set(target, edited);
  });
  return next ? [...next] : undefined;
}
