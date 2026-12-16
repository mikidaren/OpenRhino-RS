import type { Tomo3DBlockInstance } from "../core/projectIO";

/** A selected member cannot be deleted independently of its owning block.
 * Remove complete selected placements and their links in the same commit. */
export function stageBlockDeletion(
  instances: Tomo3DBlockInstance[], selectedIds: ReadonlySet<string>,
  unavailable: ReadonlySet<string>,
) {
  const remove = new Set<Tomo3DBlockInstance>();
  const removedMembers = new Set<string>();
  for (const owner of instances) {
    const members = owner.objectIds, alias = owner.memberIds;
    if (!members.some(id => selectedIds.has(id)) && !alias?.some(id => selectedIds.has(id))) continue;
    if (!members.length || (alias && (alias.length !== members.length ||
        members.some((id,i) => id !== alias[i]))) || members.some(id =>
        !id || !selectedIds.has(id) || unavailable.has(id) || removedMembers.has(id)))
      return {ok:false as const};
    for (const id of members) {
      if (removedMembers.has(id)) return {ok:false as const};
      removedMembers.add(id);
    }
    remove.add(owner);
  }
  return {ok:true as const, instances:remove.size ? instances.filter(owner => !remove.has(owner)) : instances};
}
