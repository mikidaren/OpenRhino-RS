import type {KernelReadLeaseV2,KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import type {KernelReadDisplay,KernelViewportV2Binding,ExactRootSelectionResultV2} from "../viewport/kernelReadDisplay";

export type NativeLayerSelectionV2 =
  | {kind:"selected"; count:number}
  | {kind:"unchanged"; reason?:string};

type CandidateRead = (ids:ReadonlySet<string>)=>Readonly<{
  binding:KernelViewportV2Binding; result:ExactRootSelectionResultV2;
}>|undefined;
type Ports = Readonly<{
  readCandidates:CandidateRead;
  currentView:()=>KernelReadProjectionV2|undefined;
  currentLease:()=>KernelReadLeaseV2|undefined;
  picks:ReturnType<typeof createExactInteractionSelectionV2>;
  onApplied:()=>void;
}>;

export function exactLooseLayerMembersV2(view:KernelReadProjectionV2){
  return {meshIds:view.caches.map(cache=>cache.bodyId),
    curveIds:[...(view.curveCaches??[]),...(view.pointCaches??[])].map(cache=>cache.entityId)};
}

/** Only the current document's real model roots may enter native picking.
 * An empty/native-ineligible list leaves the existing legacy path available. */
export function selectExactLayerObjectsV2(expected:KernelReadProjectionV2|undefined,ids:readonly string[],ports:Ports):NativeLayerSelectionV2|undefined{
  if(!expected||expected.documentGraph?.status==="unavailable")return;
  const graph=expected.documentGraph;
  const instances=new Set(graph?.instances.filter(row=>row.owner.kind==="model"&&row.mode==="normal").map(row=>row.id));
  const loose=graph?undefined:exactLooseLayerMembersV2(expected);
  const roots=new Set(graph?[...graph.objects.filter(row=>row.owner.kind==="model"&&row.mode==="normal").map(row=>row.entityId),...instances]:
    [...(loose?.meshIds??[]),...(loose?.curveIds??[])]);
  const targets=new Set(ids.filter(id=>roots.has(id)));
  if(!targets.size)return;
  const initial=ports.picks.get();
  const current=()=>{const lease=ports.currentLease();return ports.currentView()===expected&&
    lease?.documentId===expected.documentId&&lease?.revision===expected.revision&&ports.picks.get()===initial;};
  if(!current())return {kind:"unchanged"};
  const read=ports.readCandidates(targets);
  if(!read||read.binding.view!==expected)return {kind:"unchanged"};
  if(read.result.kind==="refused")return {kind:"unchanged",reason:read.result.reason};
  const {binding,result:{hits}}=read;
  const count=hits.bodies.length+hits.curves.length+(hits.points?.length??0)+(hits.drawingOccurrences?.length??0);
  if(!count||!hits.bodies.every(binding.ownsBody)||!hits.curves.every(binding.ownsCurve)||
    !(hits.points??[]).every(binding.ownsPoint)||!(hits.drawingOccurrences??[]).every(id=>instances.has(id))||!current())return {kind:"unchanged"};
  ports.picks.marquee(expected,hits,"replace");ports.onApplied();
  return {kind:"selected",count};
}

/** Carry authenticated model hits through the existing whole-group policy.
 * Model Block occurrences remain drawing selections, not edit authority. */
export function readExactLayerHitsV2(display:KernelReadDisplay,binding:KernelViewportV2Binding,ids:ReadonlySet<string>,
  allowBody:(id:string)=>boolean,allowCurve:(id:string)=>boolean,allowPoint:(id:string)=>boolean):ExactRootSelectionResultV2 {
  const result=display.selectLooseRootsV2(binding,"all",allowBody,allowCurve,allowPoint,ids);
  if(result.kind!=="ready")return result;
  const {view}=binding,graph=view.documentGraph;
  const drawingOccurrences=graph?.status==="ready"?graph.instances.flatMap(row=>
    row.owner.kind==="model"&&row.mode==="normal"&&ids.has(row.id)&&allowBody(row.id)&&display.isExactVisibleV2(view,row.id)?[row.id]:[]):[];
  return {kind:"ready",hits:display.expandExactGroupSelectionV2(binding,
    {...result.hits,...(drawingOccurrences.length?{drawingOccurrences}:{})},allowBody,allowCurve,allowPoint)};
}
