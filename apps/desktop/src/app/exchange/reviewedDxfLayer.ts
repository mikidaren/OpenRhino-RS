import type {KernelReadProjectionV2} from "../kernelReadProjectionV2";
import type {ExactAuthoringLeaseV2} from "../exactAuthoringV2";
type Store={getKernelReadProjectionV2:()=>KernelReadProjectionV2|undefined;subscribe:(f:()=>void)=>()=>void};
/** Only the current layer chooser is synchronized. Never synthesize a shell
 * layer, edit the native graph or recapture another document. */
export function bindReviewedDxfCurrentLayer(store:Store,lease:ExactAuthoringLeaseV2,names:readonly string[],
  readName:()=>string,choose:(name:string)=>void):boolean {
  const view=store.getKernelReadProjectionV2(),g=view?.documentGraph;
  if(!view||view.documentId!==lease.documentId||view.revision!==lease.revision||g?.status!=="ready"||!g.objects.length)return false;
  const offered=new Set(names.map(n=>n.toLowerCase())),nativeIds=new Set(g.layers.map(l=>l.id));
  const uuid=/^[a-f0-9]{8}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{12}$/;
  if(g.layers.length!==offered.size||g.layers.some(l=>!offered.has(l.name.toLowerCase())||!uuid.test(l.id)||l.id==="00000000-0000-0000-0000-000000000000")||
     nativeIds.size!==g.layers.length||g.objects.some(o=>!nativeIds.has(o.layer)))return false;
  const old=readName(),rows=[...g.layers],first=rows.find(l=>l.name===old)??rows[0];
  if(!first)return false;
  if(first.name!==old)choose(first.name);
  let restoreId:string|undefined;
  const stop=store.subscribe(()=>{
    const v=store.getKernelReadProjectionV2();
    if(!v||v.documentId!==lease.documentId){stop();return;}
    const graph=v.documentGraph;
    if(!graph && !v.caches.length && !v.curveCaches?.length && !v.pointCaches?.length){
      const selected=rows.find(l=>l.name===readName());
      if(selected){restoreId=selected.id;if(readName()!==old)choose(old);}
    }else if(restoreId&&graph?.status==="ready"){
      const selected=graph.layers.find(l=>l.id===restoreId&&rows.some(original=>original.id===l.id&&original.name===l.name));
      restoreId=undefined;if(selected&&readName()===old&&selected.name!==old)choose(selected.name);
    }
  });
  return true;
}
