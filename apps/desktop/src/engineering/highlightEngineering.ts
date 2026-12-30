import type {KernelReadProjectionV2,KernelReadLeaseV2} from "../app/kernelReadProjectionV2";
import type {createExactInteractionSelectionV2} from "../app/exactInteractionSelectionV2";
import type {ExactRootSelectionReadRefV2} from "../app/useExactRootSelectionRegistrationV2";
type Ports={
  view:()=>KernelReadProjectionV2|undefined;lease:()=>KernelReadLeaseV2|undefined;
  candidates:ExactRootSelectionReadRefV2["current"];
  picks:ReturnType<typeof createExactInteractionSelectionV2>;onApplied:()=>void;
};
/** Select real renderer-minted native roots solely for a pinned engineering
 * report. Group/Block instance IDs lacking a loose-root receipt are never
 * invented or coerced. No model command, revision change, or SelAll rewrite. */
export function highlightEngineering(scope:KernelReadLeaseV2,ids:readonly string[],p:Ports):boolean {
  const view=p.view(),lease=p.lease(),prior=p.picks.get();
  if(!view||!lease||!ids.length||view.documentId!==scope.documentId||view.revision!==scope.revision||
      lease.documentId!==scope.documentId||lease.revision!==scope.revision)return false;
  const graph=view.documentGraph;
  const actualRoots=new Set([
    ...view.caches.map(c=>c.bodyId),...(view.curveCaches??[]).map(c=>c.entityId),...(view.pointCaches??[]).map(c=>c.entityId),
  ]);
  const objectRoots=new Map(graph?.status==="ready"?graph.objects.filter(r=>r.owner.kind==="model").map(r=>[r.id,r.entityId]):[]);
  const definitions=new Set(graph?.status==="ready"?graph.objects.filter(r=>r.owner.kind!=="model").map(r=>r.entityId):[]);
  const selected=new Set<string>();
  for(const id of ids){
    if(typeof id!=="string"||!id.length)return false;
    const entity=objectRoots.get(id)??id;
    if(definitions.has(entity)||!actualRoots.has(entity))return false;
    selected.add(entity);
  }
  const read=p.candidates?.("all",selected);
  if(!read||read.binding.view!==view||read.result.kind!=="ready")return false;
  const {binding,result:{hits}}=read;
  if(!hits.bodies.every(binding.ownsBody)||!hits.curves.every(binding.ownsCurve)||!(hits.points??[]).every(binding.ownsPoint))return false;
  const returned=new Set([...hits.bodies.map(h=>h.bodyId),...hits.curves.map(h=>h.entityId),...(hits.points??[]).map(h=>h.entityId)]);
  if(returned.size!==selected.size||[...selected].some(id=>!returned.has(id)))return false;
  const current=p.lease();
  if(p.view()!==view||p.picks.get()!==prior||current?.documentId!==scope.documentId||current.revision!==scope.revision)return false;
  p.picks.marquee(view,hits,"replace");p.onApplied();return true;
}
