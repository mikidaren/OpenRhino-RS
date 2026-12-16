type ObjectId={id?:string};
type GroupEntryScene={
  meshes:readonly ObjectId[];
  curves:readonly ObjectId[];
  hiddenMeshes:readonly string[];
  lockedMeshes:readonly string[];
  deletedMeshes:readonly string[];
  hiddenCurves:readonly string[];
  lockedCurves:readonly string[];
};

/** Entry preselection is only the editable subset. Leave the full edit
 * context and group ownership intact for visibility and later clicks. */
export function planGroupEditEntrySelection(memberIds:readonly string[],scene:GroupEntryScene) {
  const meshIds=new Set(scene.meshes.map(o=>o.id)),curveIds=new Set(scene.curves.map(o=>o.id));
  const blockedMeshes=new Set([...scene.hiddenMeshes,...scene.lockedMeshes,...scene.deletedMeshes]);
  const blockedCurves=new Set([...scene.hiddenCurves,...scene.lockedCurves]);
  const selectedMeshIds:string[]=[],selectedCurveIds:string[]=[];
  for(const id of new Set(memberIds)) {
    if(!id)continue;
    const mesh=meshIds.has(id),curve=curveIds.has(id);
    if(mesh===curve)continue;
    if(mesh&&!blockedMeshes.has(id))selectedMeshIds.push(id);
    if(curve&&!blockedCurves.has(id))selectedCurveIds.push(id);
  }
  return {selectedMeshIds,selectedCurveIds};
}
