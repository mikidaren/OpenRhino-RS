type SceneObjects=readonly {id?:string}[];
type VisibilityCounts=Readonly<{total:number;visible:number;hidden:number}>;

function countMasked(objects:SceneObjects, hiddenIds:readonly string[]):number {
  if(!hiddenIds.length)return 0;
  const hidden=new Set(hiddenIds);
  return objects.reduce((count,object)=>count+(object.id && hidden.has(object.id) ? 1 : 0),0);
}

/** Count native scene objects by their effective document masks. Not the
 * current camera, clipping, preview geometry or block definition templates. */
export function openVisibilityCounts(meshes:SceneObjects,curves:SceneObjects,
  hiddenMeshIds:readonly string[],hiddenCurveIds:readonly string[]):VisibilityCounts {
  const total=meshes.length+curves.length;
  const hidden=countMasked(meshes,hiddenMeshIds)+countMasked(curves,hiddenCurveIds);
  return {total,visible:total-hidden,hidden};
}

/** Keep ordinary opens quiet; surface a material mask or multiple saved views.
 * This is a readout only: it never restores a preset or changes the masks. */
export function openVisibilityHint({total,visible,hidden}:VisibilityCounts,savedStates:number,zh:boolean):string|null {
  if(!total || (savedStates<2 && hidden<10 && hidden*4<total)) return null;
  const fmt=new Intl.NumberFormat(zh?"zh-CN":"en-US");
  const [all,shown,masked]=[total,visible,hidden].map(x=>fmt.format(x));
  return zh
    ? `工程显隐：共 ${all} 个，未隐藏 ${shown} 个，隐藏 ${masked} 个。查看「图层 → 图层状态」。`
    : `Document visibility: ${all} total, ${shown} not hidden, ${masked} hidden. See Layers → Layer States.`;
}
