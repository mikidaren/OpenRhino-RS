import type {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import type {KernelPointCacheV2,KernelCurveRenderCacheV2,KernelReadProjectionV2,KernelRenderCacheV2} from "./kernelReadProjectionV2";
import type {bindKernelViewportV2} from "./kernelViewportV2";

// One root command uses the native atomic entity/document window. Array
// fan-out has its own lower native destination bound.
export const MAX_ROOT_BATCH_TARGETS_V2=32_768;
export const MAX_ARRAY_BATCH_OUTPUTS_V2=4_096;

export type ExactBatchTargetV2 =
  | Readonly<{kind:"entity";id:string}>
  | Readonly<{kind:"instance";id:string}>;
export type ExactBatchDestinationV2 =
  | Readonly<{kind:"entity";entity_id:string;object_id:string|null}>
  | Readonly<{kind:"instance";instance_id:string}>;
export type ExactBatchSelectionV2 = Readonly<{
  points?:readonly KernelPointCacheV2[];
  instances?:readonly string[];
  targets:readonly ExactBatchTargetV2[];
  bodies:readonly KernelRenderCacheV2[];
  curves:readonly KernelCurveRenderCacheV2[];
}>;
type Snapshot=ReturnType<ReturnType<typeof createExactInteractionSelectionV2>["get"]>;
type Binding=Pick<ReturnType<typeof bindKernelViewportV2>,"view"|"ownsCurve"|"bodyEditSelection"> & Partial<Pick<ReturnType<typeof bindKernelViewportV2>,"ownsPoint">>;

function editableInstances(view:KernelReadProjectionV2) {
  const g=view.documentGraph;
  if(g?.status!=="ready")return (_id:string)=>false;
  const rows=new Map(g.instances.filter(i=>i.owner.kind==="model"&&i.mode==="normal").map(i=>[i.id,i]));
  const layers=new Map(g.layers.map(l=>[l.id,l]));
  return (id:string):boolean=>{
    const row=rows.get(id);
    if(!row)return false;
    const visited=new Set<string>();
    for(let cursor:string|null=row.layer;cursor!==null;){
      if(visited.has(cursor))return false;
      visited.add(cursor);
      const layer=layers.get(cursor);
      if(!layer?.visible||layer.locked)return false;
      cursor=layer.parent;
    }
    return true;
  };
}

/** Resolve the entire current root selection or none of it. A selected point
 * on a surface may prove a whole object; deliberate subobject edits use their
 * original topology route and may not be promoted to a whole-object edit. */
export function resolveExactBatchSelectionV2(snapshot:Snapshot,binding:Binding|undefined):ExactBatchSelectionV2|undefined {
  const view=binding?.view;
  if(!binding||!view||snapshot.view!==view||view.documentGraph?.status==="unavailable"||
      snapshot.subObjects?.length||snapshot.body?.intent==="subObject")return;
  const pickedBodies=[...(snapshot.body?[snapshot.body.pick]:[]),...(snapshot.group?.bodies??[])];
  const pickedCurves=[...(snapshot.curve?[snapshot.curve]:[]),...(snapshot.group?.curves??[])];
  const pickedPoints=snapshot.group?.points??[];
  const pickedInstances=snapshot.drawingOccurrences??[];
  const bodyCache=new Map(view.caches.map(body=>[body.bodyId,body]));
  const curveCache=new Map(view.curveCaches?.map(curve=>[curve.entityId,curve]));
  const bodies:KernelRenderCacheV2[]=[],curves:KernelCurveRenderCacheV2[]=[],targets:ExactBatchTargetV2[]=[];
  const instances:string[]=[];
  const seen=new Set<string>();
  const add=(target:ExactBatchTargetV2)=>{
    const k=target.kind+":"+target.id;
    if(seen.has(k))return false;
    seen.add(k);targets.push(target);return true;
  };
  for(const pick of pickedBodies){
    const row=bodyCache.get(pick.bodyId);
    if(!row||!binding.bodyEditSelection(pick))return;
    if(add({kind:"entity",id:pick.bodyId}))bodies.push(row);
  }
  for(const pick of pickedCurves){
    const row=curveCache.get(pick.entityId);
    if(!row||!binding.ownsCurve(pick))return;
    if(add({kind:"entity",id:pick.entityId}))curves.push(row);
  }
  const pointCache=new Map(view.pointCaches?.map(point=>[point.entityId,point]));
  const points:KernelPointCacheV2[]=[];
  for(const pick of pickedPoints){
    const row=pointCache.get(pick.entityId);
    if(!row||!binding.ownsPoint?.(pick))return;
    if(add({kind:"entity",id:pick.entityId}))points.push(row);
  }
  const instanceEditable=editableInstances(view);
  for(const id of pickedInstances){
    if(!instanceEditable(id))return;
    if(add({kind:"instance",id}))instances.push(id);
  }
  if(!targets.length)return;
  return {targets,bodies,curves,...(points.length?{points}:{}),...(instances.length?{instances}:{})};
}

/** Native ArrayBatch consumes station-major destinations. For an authored root
 * the kernel also requires a fresh document UUID; loose geometry uses null. */
export function mintExactBatchDestinationsV2(selection:ExactBatchSelectionV2,view:KernelReadProjectionV2,
    count=1,mint:()=>string=()=>crypto.randomUUID()):ExactBatchDestinationV2[]{
  return mintDestinations(selection,view,count,mint,MAX_ARRAY_BATCH_OUTPUTS_V2);
}

/** Direct whole-root Copy has the same actual native atomic entity window as
 * Transform/Remove, not the fan-out envelope of an Array command. */
export function mintExactCopyDestinationsV2(selection:ExactBatchSelectionV2,view:KernelReadProjectionV2,
    count=1,mint:()=>string=()=>crypto.randomUUID()):ExactBatchDestinationV2[]{
  return mintDestinations(selection,view,count,mint,MAX_ROOT_BATCH_TARGETS_V2);
}
function mintDestinations(selection:ExactBatchSelectionV2,view:KernelReadProjectionV2,
    count:number,mint:()=>string,limit:number):ExactBatchDestinationV2[]{
  if(!Number.isSafeInteger(count)||count<1||!selection.targets.length||count>Math.floor(limit/selection.targets.length))return [];
  const linked=new Set(view.documentGraph?.status==="ready"?view.documentGraph.objects.map(row=>row.entityId):[]);
  return Array.from({length:count},()=>selection.targets.map((target):ExactBatchDestinationV2=>
    target.kind==="instance"
      ?{kind:"instance",instance_id:mint()}
      :{kind:"entity",entity_id:mint(),object_id:linked.has(target.id)?mint():null})).flat();
}
