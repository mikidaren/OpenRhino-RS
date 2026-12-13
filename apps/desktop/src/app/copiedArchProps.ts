import type { ArchObjectProps } from "../types/blueprint";

/** Pair by bake order, never by selection or scene order. As in legacyArray,
 * mark and comments are authored fields; the baked mesh ID is the unique key. */
export function copiedArchProps(
  props: Readonly<Record<string,ArchObjectProps>>,
  sources: readonly {id:string}[],
  bakedIds: readonly string[],
): Record<string,ArchObjectProps> | undefined {
  let next: Record<string,ArchObjectProps> | undefined;
  sources.forEach(({id},i) => {
    const target = bakedIds[i];
    if (!target || target === id || !Object.prototype.hasOwnProperty.call(props,id)) return;
    (next ??= {...props})[target] = {...props[id]!};
  });
  return next;
}
