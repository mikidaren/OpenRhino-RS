import {exactSelectedComponentsV2} from "./exactSubobjectSetV2";
import type {CommittedExactEditV2} from "./exactAuthoringV2";
import type {KernelDisplayPickV2,KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {createExactInteractionSelectionV2,ExactPickGroupV2} from "./exactInteractionSelectionV2";

type Picks=ReturnType<typeof createExactInteractionSelectionV2>;
type Snapshot=ReturnType<Picks["get"]>;
type Sub=Pick<KernelDisplayPickV2,"bodyId"|"kind"|"id">;
export type ExactSelectionRetentionTargetV2=Readonly<{
  sourceSnapshot:Snapshot;
  target:Readonly<{documentId:string;revision:number}>;
  roots:Readonly<{bodies:readonly string[];curves:readonly string[];points:readonly string[];instances?:readonly string[]}>;
  subObjects:readonly Sub[];
}>;
export type ReboundExactSelectionV2=ExactPickGroupV2 & Readonly<{subObjects:readonly KernelDisplayPickV2[]}>;
const row=(v:unknown):Record<string,unknown>|undefined=>v&&typeof v==="object"&&!Array.isArray(v)?v as Record<string,unknown>:undefined;

/** UI-only, one-shot continuation of an actual edit's original selection.
 * Native admission never depends on a retention ticket. Old pick proofs remain
 * invalid at the new revision until actual current residents remint them. */
export function createExactSelectionRetentionV2(picks:Picks,currentView:()=>KernelReadProjectionV2|undefined){
  let pending:{snapshot:Snapshot;view:KernelReadProjectionV2;ready?:ExactSelectionRetentionTargetV2;projection?:KernelReadProjectionV2}|undefined;
  const sameIntent=()=>pending&&picks.get()===pending.snapshot;
  function arm(snapshot=picks.get()){
    if(!snapshot.view||!snapshot.body&&!snapshot.curve&&!snapshot.group&&!snapshot.subObjects?.length)return ()=>{};
    const ticket={snapshot,view:snapshot.view};
    pending=ticket;
    return ()=>{if(pending===ticket)pending=undefined;};
  }
  function accept(edit:CommittedExactEditV2<KernelReadProjectionV2>){
    const p=pending;
    if(!p||!sameIntent()||edit.projection!==currentView()||p.view.documentId!==edit.lease.documentId||edit.lease.revision!==p.view.revision+1){pending=undefined;return;}
    const before=p.snapshot;
    const roots={bodies:[...(before.body?.intent==="body"?[before.body.pick.bodyId]:[]),...(before.group?.bodies??[]).map(x=>x.bodyId)],
      curves:[...(before.curve?[before.curve.entityId]:[]),...(before.group?.curves??[]).map(x=>x.entityId)],
      points:(before.group?.points??[]).map(x=>x.entityId),
      ...(before.drawingOccurrences?.length?{instances:[...before.drawingOccurrences]}:{})};
    const old=exactSelectedComponentsV2(before);
    const topology=row(edit.change.topology),preserved=Array.isArray(topology?.preserved)?topology.preserved:[];
    const changed=new Set(Array.isArray(edit.change.upserted)?edit.change.upserted:[]);
    const removed=new Set(Array.isArray(edit.change.removed)?edit.change.removed:[]);
    const subObjects:Sub[]=[];
    for(const pick of old){
      if(!removed.has(pick.bodyId)&&(!changed.has(pick.bodyId)||edit.change.rootTopologyIdsPreserved===true)){
        subObjects.push({bodyId:pick.bodyId,kind:pick.kind,id:pick.id});continue;
      }
      const candidates=preserved.map(row).filter(r=>{const f=row(r?.from),entity=row(f?.entity);return f?.body===pick.bodyId&&entity?.kind===pick.kind&&entity.id===pick.id;});
      if(candidates.length!==1)continue;
      const to=row(candidates[0]?.to),entity=row(to?.entity);
      if(typeof to?.body==="string"&&entity?.kind===pick.kind&&typeof entity.id==="string")
        subObjects.push({bodyId:to.body,kind:pick.kind,id:entity.id});
    }
    p.ready={sourceSnapshot:before,target:edit.lease,roots,subObjects};
    p.projection=edit.projection;
  }
  function waiting(view:KernelReadProjectionV2|undefined){
    if(!pending||!sameIntent()){pending=undefined;return false;}
    return !!view&&view.documentId===pending.view.documentId&&(view===pending.view||pending.projection===view);
  }
  function apply(view:KernelReadProjectionV2,rebind:(target:ExactSelectionRetentionTargetV2)=>ReboundExactSelectionV2|undefined){
    const p=pending;
    if(!p||!p.ready||p.projection!==view||currentView()!==view||!sameIntent())return false;
    pending=undefined;
    const hits=rebind(p.ready);
    if(!hits){picks.clear();return true;}
    if(hits.subObjects.length){picks.components(view,hits.subObjects);return true;}
    picks.marquee(view,hits,"replace");
    return true;
  }
  return {arm,accept,waiting,apply};
}
