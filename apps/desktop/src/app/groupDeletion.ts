/** Update the ordinary Group records alongside the scene removal, not on
 * reopen. Otherwise a deleted member remains in SelGroup and saved projects. */
export function removeDeletedGroupMembers<T extends {ids:string[];memberIds?:string[]}>(
  groups: T[], deleted: ReadonlySet<string>,
): T[] {
  let changed = false;
  const next = groups.flatMap(group => {
    if (!group.ids.some(id => deleted.has(id)) &&
        !group.memberIds?.some(id => deleted.has(id))) return [group];
    changed = true;
    const ids = group.ids.filter(id => !deleted.has(id));
    return ids.length ? [{
      ...group, ids,
      ...(group.memberIds ? {memberIds:group.memberIds.filter(id => !deleted.has(id))} : {}),
    }] : [];
  });
  return changed ? next : groups;
}
