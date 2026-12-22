import type {ExactBatchSelectionV2} from "./exactBatchTargetsV2";

export type MergeAllCoplanarFacesV2 = Readonly<{type:"merge_all_coplanar_faces";targets:string[]}>;

/** Input must come from the current viewport binding, not IDs in command
 * text. The kernel independently enforces editability, topology and atomicity. */
export function prepareMergeAllCoplanarFacesV2(selection:ExactBatchSelectionV2|undefined):MergeAllCoplanarFacesV2|undefined {
  if (!selection||selection.curves.length||selection.points?.length) return;
  const {targets,bodies}=selection;
  if (targets.length<1||targets.length>256||targets.length!==bodies.length) return;
  const ids=targets.map(t=>t.id);
  if (new Set(ids).size!==ids.length||bodies.some((b,i)=>b.bodyId!==ids[i])) return;
  return {type:"merge_all_coplanar_faces",targets:ids};
}
