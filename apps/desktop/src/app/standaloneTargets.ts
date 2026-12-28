/** A staged edit must address exactly the same editable owners at commit.
 * Neither a filtered subset nor another selection of the same size is safe. */
export function standaloneTargets(
  targets: readonly string[], selected: readonly string[], editable: readonly (string | undefined)[],
  blocks: ReadonlyMap<string, string>, history: ReadonlyMap<string, string>,
  previews: readonly {id:string}[], groups: readonly {ids: readonly string[]}[] = [],
): boolean {
  const ids = new Set(targets);
  if (!ids.size || ids.size !== targets.length || ids.has("")) return false;
  for (const list of [selected, editable]) {
    if (list.length !== ids.size || new Set(list).size !== ids.size ||
        list.some(id => !id || !ids.has(id))) return false;
  }
  if (targets.some(id => blocks.has(id)) || previews.some(m => ids.has(m.id)) ||
      groups.some(group => group.ids.some(id => ids.has(id)) && group.ids.some(id => !ids.has(id)))) return false;
  for (const [child,parent] of history) if (ids.has(child) || ids.has(parent)) return false;
  return true;
}
