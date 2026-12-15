interface DraftingMember { readonly id?: string; readonly layer?: string }
interface DraftingLayer { readonly name: string; readonly layerHidden?: unknown }

/** Model visibility is decided before the projection computes occluded lines.
 * Locks affect editing only; visible locked work still belongs on the drawing. */
export function draftingVisibleGeometry<M extends DraftingMember, C extends DraftingMember>(
  meshes: readonly M[], curves: readonly C[], layers: readonly DraftingLayer[],
  hiddenMeshIds: readonly string[], hiddenCurveIds: readonly string[],
) {
  const off = new Set(layers.filter(layer=>layer.layerHidden).map(layer=>layer.name));
  const visible = (member: DraftingMember, hidden: Set<string>) =>
    !off.has(member.layer || "Default") && (!member.id || !hidden.has(member.id));
  const meshMask=new Set(hiddenMeshIds),curveMask=new Set(hiddenCurveIds);
  return {
    meshes:meshes.filter(mesh=>visible(mesh,meshMask)),
    curves:curves.filter(curve=>visible(curve,curveMask)),
  };
}
