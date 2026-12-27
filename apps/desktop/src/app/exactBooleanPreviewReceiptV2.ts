import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {ExactEdgeFeatureBatchV2} from "./exactSolidFeatureV2";
import {isSolidBatchCommandV2,type ExactSolidBatchFeatureCommandV2} from "./exactSolidBatchFeatureV2";

type Operation="union"|"difference"|"intersection";
export type ExactBooleanReplacementCommandV2 =
  | Readonly<{type:"boolean_many";operation:Operation;operands:readonly string[]}>
  | Readonly<{type:"boolean_sets";operation:Operation|"split";targets:readonly string[];tools:readonly string[]}>;
type Change=Readonly<{upserted?:unknown;removed?:unknown;document_changed?:unknown;
  document_upserted?:unknown;document_removed?:unknown;topology?:unknown}>;
type Output=Readonly<{id:string;kind:"body"}>;
type Scope<C=ExactBooleanReplacementCommandV2|ExactEdgeFeatureBatchV2|ExactSolidBatchFeatureCommandV2>=Readonly<{command:C;operands:readonly string[];
  affected:readonly string[];source:KernelReadProjectionV2}>;
export type ExactBooleanPreviewReceiptV2=Readonly<{
  outputs:readonly Output[];maskedIds:readonly string[];
  matchesCommit(change:Change|undefined):boolean;
  matchesProjection(before:unknown,after:unknown):boolean;
}>;

const id=(x:unknown):x is string=>typeof x==="string"&&!!x&&x===x.trim()&&!/[\x00-\x1f\x7f-\x9f]/.test(x);
const ids=(x:unknown,limit:number):x is string[]=>Array.isArray(x)&&x.length<=limit&&[...x].every(id)&&new Set(x).size===x.length;
const same=(a:unknown,b:unknown)=>a===b||JSON.stringify(a)===JSON.stringify(b);
const sameSet=(a:readonly string[],b:readonly string[])=>a.length===b.length&&a.every(x=>b.includes(x));
const readGraph=(view:KernelReadProjectionV2)=>view.documentGraph?.status==="ready"?view.documentGraph:undefined;
const entityIds=(view:KernelReadProjectionV2)=>new Set([
  ...view.caches.map(x=>x.bodyId),...(view.curveCaches??[]).map(x=>x.entityId),
  ...(view.pointCaches??[]).map(x=>x.entityId),...view.unavailable.map(x=>x.entityId),
  ...(readGraph(view)?.objects??[]).map(x=>x.entityId),
]);

/** No geometry decisions in the host. Seal only the native operand scope and
 * authoritative baseline whose graph rows will be reconciled after a commit. */
export function exactBooleanPreviewScopeV2(command:ExactBooleanReplacementCommandV2,source:KernelReadProjectionV2):Scope<ExactBooleanReplacementCommandV2>|undefined {
  if(!command||!source||source.documentGraph?.status==="unavailable")return;
  const multi=command.type==="boolean_many";
  if(!multi&&command.type!=="boolean_sets")return;
  const op=command.operation;
  if(op!=="union"&&op!=="difference"&&op!=="intersection"&&(multi||op!=="split"))return;
  if(multi?!ids(command.operands,16):!ids(command.targets,16)||!ids(command.tools,16)||!command.targets.length||!command.tools.length)return;
  const operands=Object.freeze(multi?[...command.operands]:[...command.targets,...command.tools]);
  if(!ids(operands,16)||operands.length<2)return;
  const knownBodies=new Set(source.caches.map(x=>x.bodyId));
  if(!operands.every(x=>knownBodies.has(x)))return;
  const frozen=Object.freeze(multi?{type:command.type,operation:op,operands}:
    {type:command.type,operation:op,targets:Object.freeze([...command.targets]),tools:Object.freeze([...command.tools])}) as ExactBooleanReplacementCommandV2;
  const affected=!multi&&op==="split"?Object.freeze([...command.targets]):operands;
  return Object.freeze({command:frozen,operands,affected,source});
}

/** Edge features modify their selected native roots in place, not the graph.
 * Seal all real member identities before asking Rust for the replacement. */
export function exactEdgePreviewScopeV2(command:ExactEdgeFeatureBatchV2,source:KernelReadProjectionV2):Scope<ExactEdgeFeatureBatchV2>|undefined{
  if(!command||!source||source.documentGraph?.status==="unavailable"||
    (command.type!=="fillet_edges"&&command.type!=="chamfer_edges")||!Array.isArray(command.members)||!command.members.length)return;
  const seen=new Set<string>(),faces=new Set<string>(),bodies=new Map(source.caches.map(c=>[c.bodyId,c]));
  const operands=new Set<string>();
  for(const member of command.members){
    if(!member||!member.target||!id(member.target.body)||!id(member.target.edge)||!id(member.new_face)||faces.has(member.new_face))return;
    const {body,edge}=member.target,key=JSON.stringify([body,edge]),cache=bodies.get(body);
    const size="radius" in member?member.radius:"distance" in member?member.distance:NaN;
    if(!cache?.edgeSegmentIds.includes(edge)||cache.triangleFaceIds.includes(member.new_face)||seen.has(key)||!Number.isFinite(size)||size<=0)return;
    if(command.type==="fillet_edges"&&!("radius" in member)||command.type==="chamfer_edges"&&!("distance" in member))return;
    seen.add(key);faces.add(member.new_face);operands.add(body);
  }
  const frozen=Object.freeze({...command,members:Object.freeze(command.members.map(m=>Object.freeze({...m,target:Object.freeze({...m.target})})))}) as ExactEdgeFeatureBatchV2;
  const ids=Object.freeze([...operands]);
  return Object.freeze({command:frozen,operands:ids,affected:ids,source});
}

/** Native shell, offset and cap keep every selected root. They may change
 * material face lineage while preserving the document's object identities. */
export function exactSolidBatchPreviewScopeV2(command:ExactSolidBatchFeatureCommandV2,source:KernelReadProjectionV2):Scope<ExactSolidBatchFeatureCommandV2>|undefined{
  if(!command||!source||source.documentGraph?.status==="unavailable"||!isSolidBatchCommandV2(command)||
    !Array.isArray(command.members)||!command.members.length)return;
  const bodies=new Map(source.caches.map(c=>[c.bodyId,c])),operands=new Set<string>(),names=new Set<string>();
  const fresh=(name:string)=>id(name)&&!names.has(name)&&!bodies.has(name);
  for(const member of command.members){
    if(!member||!id(member.body)||operands.has(member.body))return;
    const cache=bodies.get(member.body);if(!cache)return;
    operands.add(member.body);
    if(command.type==="shell_solids"){
      if(!("inward_thickness" in member)||!Number.isFinite(member.inward_thickness)||member.inward_thickness<=0||!member.boundary)return;
      if(member.boundary.kind==="sealed"){
        if(!fresh(member.boundary.void_shell))return;names.add(member.boundary.void_shell);
      }else if(member.boundary.kind!=="open"||!ids(member.boundary.opening_faces,cache.triangleFaceIds.length)||
        !member.boundary.opening_faces.length||!member.boundary.opening_faces.every((f:string)=>cache.triangleFaceIds.includes(f)))return;
    }else if(command.type==="offset_solids"){
      if(!("signed_distance" in member)||!Number.isFinite(member.signed_distance)||member.signed_distance===0)return;
    }else{
      if(!("face_prefix" in member)||!fresh(member.face_prefix))return;names.add(member.face_prefix);
    }
  }
  const frozen=Object.freeze({...command,members:Object.freeze(command.members.map(m=>Object.freeze("boundary" in m?{...m,boundary:
    Object.freeze(m.boundary.kind==="open"?{...m.boundary,opening_faces:Object.freeze([...m.boundary.opening_faces])}:{...m.boundary})}: {...m})))}) as ExactSolidBatchFeatureCommandV2;
  const roots=Object.freeze([...operands]);return Object.freeze({command:frozen,operands:roots,affected:roots,source});
}

function isProjection(x:unknown):x is KernelReadProjectionV2 {
  return !!x&&typeof x==="object"&&Array.isArray((x as KernelReadProjectionV2).caches)&&Array.isArray((x as KernelReadProjectionV2).unavailable);
}

export function readExactBooleanPreviewReceiptV2(scope:Scope,change:Change|undefined,outputLimit:number):ExactBooleanPreviewReceiptV2|undefined{
  if(!change||!ids(change.upserted,outputLimit)||!ids(change.removed,scope.affected.length)||
     !change.topology||typeof change.topology!=="object"||Array.isArray(change.topology))return;
  const up=Object.freeze([...change.upserted]),rm=Object.freeze([...change.removed]);
  const affected=new Set(scope.affected),beforeIds=entityIds(scope.source);
  if(rm.some(x=>!affected.has(x)||up.includes(x))||up.some(x=>beforeIds.has(x)&&!affected.has(x)))return;
  const maskedIds=Object.freeze(scope.affected.filter(x=>rm.includes(x)||up.includes(x)));
  if(!maskedIds.length)return; // a replacement must affect at least one of its sources
  const edge=scope.command.type==="fillet_edges"||scope.command.type==="chamfer_edges";
  const solid=isSolidBatchCommandV2(scope.command);
  if((edge||solid)&&(rm.length||!sameSet(up,scope.affected))||edge&&change.document_changed===true)return;
  const graph=readGraph(scope.source),objects=new Map(graph?.objects.map(x=>[x.id,x]));
  const docUp=change.document_upserted??[],docRm=change.document_removed??[];
  const graphChanged=change.document_changed===true;
  if((change.document_changed!==undefined&&typeof change.document_changed!=="boolean")||
     !ids(docUp,outputLimit)||!ids(docRm,scope.affected.length)||
     (graphChanged&&!graph)||(!graphChanged&&(docUp.length||docRm.length))||
     docUp.some(x=>docRm.includes(x)))return;
  if(!sameSet(docRm,[...objects.values()].filter(x=>rm.includes(x.entityId)).map(x=>x.id)))return;
  // A replacement never changes an occurrence/definition or an unrelated
  // authored row. Unknown UUIDs must resolve to actual new output rows on read.
  const reserved=new Set([...objects.keys(),...(graph?[...graph.instances,...graph.definitions,...graph.groups,...graph.layers,...graph.materials].map(x=>x.id):[])]);
  if(docUp.some(x=>reserved.has(x)&&!up.includes(objects.get(x)?.entityId??"")))return;
  const updated=Object.freeze([...docUp]),deleted=Object.freeze([...docRm]),evolution=JSON.stringify(change.topology);
  const outputs=Object.freeze(up.map(id=>Object.freeze({id,kind:"body" as const})));
  return Object.freeze({outputs,maskedIds,
    matchesCommit(receipt:Change|undefined){
      return !!receipt&&same(receipt.upserted,up)&&same(receipt.removed,rm)&&
        (receipt.document_changed??false)===graphChanged&&same(receipt.document_upserted??[],updated)&&
        same(receipt.document_removed??[],deleted)&&JSON.stringify(receipt.topology)===evolution;
    },
    matchesProjection(preview:unknown,after:unknown){
      if(!isProjection(preview)||!isProjection(after)||after.documentGraph?.status==="unavailable")return false;
      const afterIds=entityIds(after),expected=new Set([...beforeIds].filter(x=>!rm.includes(x)).concat([...up]));
      if(afterIds.size!==expected.size||![...expected].every(x=>afterIds.has(x)))return false;
      const final=new Map(after.caches.map(x=>[x.bodyId,x]));
      if(preview.caches.length!==up.length||!up.every(x=>final.has(x)&&same(preview.caches.find(y=>y.bodyId===x),final.get(x))))return false;
      // Split tools are retained exactly; the old native graph is immutable
      // except for the source-linked transitions reported in this receipt.
      if(scope.command.type==="boolean_sets"&&scope.command.operation==="split"&&
        !scope.command.tools.every(x=>same(scope.source.caches.find(y=>y.bodyId===x),final.get(x))))return false;
      const next=readGraph(after);
      if(!graphChanged)return same(graph,next);
      if(solid){
        if(!graph||!next||updated.length||deleted.length)return false;
        const {materials:beforeMaterials,...beforeOther}=graph,{materials:afterMaterials,...afterOther}=next;
        if(!same(beforeOther,afterOther)||beforeMaterials.length!==afterMaterials.length)return false;
        const selectedObjects=new Map(graph.objects.filter(x=>affected.has(x.entityId)).map(x=>[x.id,x.entityId]));
        return beforeMaterials.every((before,i)=>{
          const {face_bindings:previous,...base}=before,{face_bindings:current,...changed}=afterMaterials[i]!;
          if(!same(base,changed))return false;
          const unrelated=(entries:typeof previous)=>(entries??[]).filter(([o])=>!selectedObjects.has(o));
          if(!same(unrelated(previous),unrelated(current)))return false;
          return (current??[]).every(([object,face])=>{
            const body=selectedObjects.get(object);return !body||final.get(body)?.triangleFaceIds.includes(face);
          });
        });
      }
      if(!graph||!next||!same(graph.instances,next.instances)||!same(graph.layers,next.layers)||!same(graph.definitions,next.definitions)||
         next.objects.some(x=>!objects.has(x.id)&&!up.includes(x.entityId)))return false;
      const nextObjects=new Map(next.objects.map(x=>[x.id,x]));
      const actualUp=next.objects.filter(x=>!same(objects.get(x.id),x)).map(x=>x.id);
      const actualRm=[...objects.keys()].filter(x=>!nextObjects.has(x));
      return sameSet(updated,actualUp)&&sameSet(deleted,actualRm);
    },
  });
}
