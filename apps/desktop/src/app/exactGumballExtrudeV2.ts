import {createOrientedBoxDraftV2} from "./orientedBoxDraftV2";
import type {ExactAuthoringLeaseV2,ExactPreviewOutputV2} from "./exactAuthoringV2";
import type {ExactBatchSelectionV2} from "./exactBatchTargetsV2";
import type {M2Ghost,M2Command} from "./m2ToolPortsV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";

import {surfaceExtrudeAxisMask} from "../viewport/surfaceExtrude";

type Pt=readonly [number,number,number];
type Source={kind:"curve";id:string}|{kind:"sheet";body:string};
export type ExactExtrudeSourceV2={source:Source;entity_id:string;object_id:string|null};
export type ExactGumballExtrudeCommandV2=Readonly<{
  type:"extrude_sources_batch";world_displacement:{x:number;y:number;z:number};
  layer:string|null;sources:readonly ExactExtrudeSourceV2[];
}>;
/** Source eligibility comes from the native planar-sheet classification, not
 * rendered triangle counts. Mixed points/solid faces must never be skipped. */
export function canExactGumballExtrudeV2(selection:ExactBatchSelectionV2|undefined):boolean {
  if(!selection||selection.points?.length||
     selection.bodies.some(b=>b.planarSheet!==true))return false;
  const ids=[...selection.bodies.map(b=>b.bodyId),...selection.curves.map(c=>c.entityId)];
  return ids.length>0&&ids.length<=256&&new Set(ids).size===ids.length&&
    selection.targets.length===ids.length&&new Set(selection.targets.map(t=>t.id)).size===ids.length&&selection.targets.every(t=>ids.includes(t.id));
}

/** Every selected native sheet must sweep a nonzero thickness. Curves do not
 * constrain this mask. Older carriers without a normal keep their existing
 * native execution validation rather than inventing a plane from display data. */
export function exactGumballExtrudeAxisMaskV2(selection:ExactBatchSelectionV2|undefined,axes:readonly Pt[]):number {
  if(!selection||!canExactGumballExtrudeV2(selection))return 0;
  return selection.bodies.reduce((mask,body)=>body.planarSheetNormal?
    mask&surfaceExtrudeAxisMask(body.planarSheetNormal,axes):mask,(1<<axes.length)-1);
}

export interface ExactGumballExtrudePortsV2 {
  selection:ExactBatchSelectionV2; view:KernelReadProjectionV2; lease:ExactAuthoringLeaseV2;
  layer:string|null;
  current():boolean;
  peek(lease:ExactAuthoringLeaseV2,command:ExactGumballExtrudeCommandV2,outputs:readonly ExactPreviewOutputV2[]):Promise<M2Ghost|undefined>;
  execute(lease:ExactAuthoringLeaseV2,command:ExactGumballExtrudeCommandV2):Promise<{kind:string;code?:string;message?:string}>;
  mintId():string; mintObjectId():string;
  paint(ghost:M2Ghost|undefined):void;
  log(kind:"info"|"result"|"error",text:string):void;
  lastPeekError?:()=>string|undefined;
  onPeekStatus?:(message:string|null)=>void;
}
export type ExactGumballExtrudeGestureV2=Readonly<{
  hover(distance:number):void;commit(distance:number):boolean;cancel():void;current():boolean;
}>;

/** Pointer-down pins one real native selection, target layer, and signed axis.
 * All previews use the same destination IDs, no display-derived geometry.
 * A final release awaits retirement of the last native read-only draft and
 * publishes one native batch; the caller rebinds selection to its sources. */
export function beginExactGumballExtrudeV2(ports:ExactGumballExtrudePortsV2,axis:Pt):ExactGumballExtrudeGestureV2|undefined {
  if(!canExactGumballExtrudeV2(ports.selection)){ports.log("info","Extrude: select only curves or planar open surfaces.");return;}
  const norm=Math.hypot(...axis),graph=ports.view.documentGraph;
  const authored=graph?.status==="ready";
  if(!Number.isFinite(norm)||norm===0||!ports.current()||ports.view.documentId!==ports.lease.documentId||
     ports.view.revision!==ports.lease.revision||graph?.status==="unavailable"||authored!==(ports.layer!==null)){
    ports.log("info","Extrude: choose an editable selection and active layer.");return;
  }
  const direction=axis.map(n=>n/norm) as [number,number,number];
  if(exactGumballExtrudeAxisMaskV2(ports.selection,[direction])===0){
    ports.log("info","Extrude: choose a direction that is not tangent to any selected planar surface.");return;
  }
  const sourceMap=new Map<string,Source>([
    ...ports.selection.bodies.map(b=>[b.bodyId,{kind:"sheet",body:b.bodyId}] as const),
    ...ports.selection.curves.map(c=>[c.entityId,{kind:"curve",id:c.entityId}] as const),
  ]);
  const reserved=new Set([...ports.view.caches.map(b=>b.bodyId),...(ports.view.curveCaches??[]).map(c=>c.entityId),...(ports.view.pointCaches??[]).map(p=>p.entityId)]);
  const reservedObjects=new Set(authored?[...graph.layers,...graph.objects,...graph.groups,...graph.definitions,...graph.instances,...graph.materials].map(o=>o.id):[]);
  let sources:ExactExtrudeSourceV2[];
  try {
    sources=ports.selection.targets.map(({id})=>{
      const source=sourceMap.get(id)!;
      const entity_id=ports.mintId(),object_id=authored?ports.mintObjectId():null;
      if(!entity_id||reserved.has(entity_id)||authored&&(!object_id||reservedObjects.has(object_id)))throw Error("duplicate destination");
      reserved.add(entity_id);if(object_id)reservedObjects.add(object_id);
      return {source,entity_id,object_id};
    });
  }catch{ports.log("error","Extrude: could not reserve new objects. Try again.");return;}
  const outputs=sources.map(({entity_id})=>({id:entity_id,kind:"body" as const}));

  function command(distance:number):ExactGumballExtrudeCommandV2|undefined {
    const [x,y,z]=direction.map(n=>n*distance);
    if(!Number.isFinite(distance)||![x,y,z].every(Number.isFinite)||Math.hypot(x,y,z)===0)return;
    return {type:"extrude_sources_batch",world_displacement:{x,y,z},layer:ports.layer,sources};
  }
  let open=true,cancelled=false;
  const current=()=>open&&!cancelled&&ports.current();
  const draft=createOrientedBoxDraftV2({current,paint:ports.paint,async peek(raw:M2Command){
    const ghost=await ports.peek(ports.lease,raw as ExactGumballExtrudeCommandV2,outputs);
    if(!ghost||ghost.lease.documentId!==ports.lease.documentId||ghost.lease.revision!==ports.lease.revision||
      ghost.curves.length||ghost.points.length||ghost.bodies.length!==outputs.length||
      outputs.some(o=>ghost.bodies.filter(b=>b.bodyId===o.id).length!==1)){
      if(current())ports.onPeekStatus?.(ports.lastPeekError?.()??"Extrusion unavailable along this direction.");
      return;
    }
    ports.onPeekStatus?.(null);
    return ghost;
  }});
  function cancel(){
    if(cancelled)return;
    open=false;cancelled=true;ports.onPeekStatus?.(null);void draft.retire();
  }
  return {current,hover(distance){if(current()){if(!distance)ports.onPeekStatus?.(null);draft.hover(command(distance));}else cancel();},
    commit(distance){
      if(!open||cancelled)return false;
      const batch=command(distance);
      open=false;ports.onPeekStatus?.(null);
      void (async()=>{
        await draft.retire();
        if(cancelled||!ports.current())return;
        if(!batch){ports.log("info","Extrude: enter a nonzero finite distance.");return;}
        try {
          const result=await ports.execute(ports.lease,batch);
          ports.log(result.kind==="published"?"result":"error",result.kind==="published"?
            "Extrude: exact result published.":`Extrude: ${result.message??result.code??result.kind}. Check the profile and direction.`);
        }catch{ports.log("error","Extrude: could not verify the edit.");}
      })();
      return true;
    },cancel};
}
