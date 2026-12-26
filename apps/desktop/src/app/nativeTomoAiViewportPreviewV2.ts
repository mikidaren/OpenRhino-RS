import {projectKernelStagedReadV2,type KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {NativeBatchGhostV2} from "../viewport/nativeBatchGhostV2";

/** Exact staged graph from the native owner. Root IDs are native-issued append
 * receipts, not selection or write payloads; display data has no authoring authority. */
export interface NativeTomoAiViewportPreview {
  read:unknown;
  addedRootObjectIds:readonly string[];
  addedRootInstanceIds:readonly string[]; editedLooseEntityIds?:readonly string[];
}
export function prepareNativeTomoAiGhostV2(current:KernelReadProjectionV2,raw:NativeTomoAiViewportPreview,selected?:readonly string[]):NativeBatchGhostV2|undefined{
  if(!raw||!Array.isArray(raw.addedRootObjectIds)||!Array.isArray(raw.addedRootInstanceIds))return;
  if(selected){
    if(selected.length!==1||!current.caches.some(c=>c.bodyId===selected[0])||raw.addedRootObjectIds.length||raw.addedRootInstanceIds.length||!Array.isArray(raw.editedLooseEntityIds))return;
    const reply=raw.read as {result?:Record<string,unknown>};
    if(reply?.result?.documentGraph!==null)return;
    const {documentGraph:_,...looseResult}=reply.result;
    const ids=new Set(raw.editedLooseEntityIds),projected=projectKernelStagedReadV2({...reply,result:looseResult},current);
    if(!ids.size||ids.size!==raw.editedLooseEntityIds.length||!projected||projected.documentGraph||projected.unavailable.length||projected.curveCaches?.length||projected.pointCaches?.length||projected.caches.length!==ids.size)return;
    if(projected.caches.some(c=>!ids.has(c.bodyId)||current.caches.some(old=>old.bodyId===c.bodyId&&old.bodyId!==selected[0])))return;
    return {lease:{documentId:current.documentId,revision:current.revision},bodies:projected.caches,curves:[],points:[]};
  }
  if(raw.editedLooseEntityIds?.length)return;
  const objects=new Set(raw.addedRootObjectIds),instances=new Set(raw.addedRootInstanceIds);
  if(objects.size!==raw.addedRootObjectIds.length||instances.size!==raw.addedRootInstanceIds.length||!objects.size&&!instances.size)return;
  const projected=projectKernelStagedReadV2(raw.read,current),graph=projected?.documentGraph;
  if(!projected||graph?.status!=="ready"||projected.unavailable.length)return;
  const oldGraph=current.documentGraph;
  if(oldGraph?.status==="unavailable")return;
  const oldRoots=new Set(oldGraph?.status==="ready"?[...oldGraph.objects,...oldGraph.instances].filter(r=>r.owner.kind==="model").map(r=>r.id):[]);
  if([...objects,...instances].some(id=>typeof id!=="string"||!id||oldRoots.has(id)))return;
  const oldEntities=new Set([...current.caches.map(c=>c.bodyId),...(current.curveCaches??[]).map(c=>c.entityId),...(current.pointCaches??[]).map(c=>c.entityId),...current.unavailable.map(c=>c.entityId)]);
  const roots=graph.objects.filter(row=>row.owner.kind==="model"&&objects.has(row.id));
  const rootInstances=graph.instances.filter(row=>row.owner.kind==="model"&&instances.has(row.id));
  if(roots.length!==objects.size||rootInstances.length!==instances.size||roots.some(r=>oldEntities.has(r.entityId)))return;
  const ids=new Set(roots.map(r=>r.entityId));
  const bodies=projected.caches.filter(c=>ids.has(c.bodyId));
  const curves=(projected.curveCaches??[]).filter(c=>ids.has(c.entityId));
  const points=(projected.pointCaches??[]).filter(c=>ids.has(c.entityId));
  if(bodies.length+curves.length+points.length!==ids.size)return;
  // Original model roots never enter the detached display. Definition members,
  // resource metadata and actual native occurrence transforms are retained.
  const displayGraph=instances.size?{...graph,objects:graph.objects.filter(r=>r.owner.kind==="definition"),instances:graph.instances.filter(r=>r.owner.kind==="definition"||instances.has(r.id))}:undefined;
  return {lease:{documentId:current.documentId,revision:current.revision},bodies,curves,points,graph:displayGraph};
}
