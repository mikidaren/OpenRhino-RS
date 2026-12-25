import {parseModelLength,type MeasurementUnit} from "../core/measurement";
import {
  kernelDisplayPickV2,type KernelDisplayPickV2,type KernelDisplayPlacementV2,
  type KernelReadLeaseV2,type KernelReadProjectionV2,type KernelRenderCacheV2,
} from "./kernelReadProjectionV2";

export function nativeSubobjectTargetV2({kind,bodyId:body,id}:KernelDisplayPickV2){
  if(kind==="vertex")return {kind,body,vertex:id};
  if(kind==="edge")return {kind,body,edge:id};
  return {kind,body,face:id};
}

type Vector = Readonly<{x:number;y:number;z:number}>;
type Viewport = Readonly<{
  view:KernelReadProjectionV2;
  ownsBody?(pick:KernelDisplayPickV2):boolean;
  resolve(cache:KernelRenderCacheV2,kind:KernelDisplayPickV2["kind"],index:number):KernelDisplayPickV2|undefined;
}>;
type Selection = Readonly<{intent:"body"|"subObject";picks:readonly KernelDisplayPickV2[]}>;
type Resolution =
  | {kind:"unhandled"}
  | {kind:"rejected";reason:"staleSelection"|"singleSubobjectRequired"|"foreignPick"|"targetKind"|
      "explicitParametersRequired"|"invalidParameters"|"invalidPlacement"}
  | {kind:"ready";documentId:string;expectedRevision:number;command:
      | {type:"offset_face";target:{body:string;face:string};signed_distance:number}
      | {type:"move_edge";target:{body:string;edge:string};local_displacement:Vector}
      | {type:"cap";target:{body:string;edge:string};new_face:string}};

const units:readonly MeasurementUnit[]=["m","mm","cm","ft","in"];
const eps=128*Number.EPSILON;
const dot=(a:Vector,b:Vector)=>a.x*b.x+a.y*b.y+a.z*b.z;
const finite=(p:Vector)=>[p.x,p.y,p.z].every(Number.isFinite);
function rigid({origin,x_axis:x,y_axis:y,normal:z}:KernelDisplayPlacementV2) {
  return finite(origin)&&[x,y,z].every(v=>finite(v)&&Math.abs(dot(v,v)-1)<=eps)&&
    Math.abs(dot(x,y))<=eps&&Math.hypot(
      x.y*y.z-x.z*y.y-z.x,x.z*y.x-x.x*y.z-z.y,x.x*y.y-x.y*y.x-z.z,
    )<=eps;
}
function distanceInput(raw:string,key:"Distance"|"Delta") {
  return new RegExp("^\\s*"+key+"\\s*=\\s*(.+?)\\s*$","i").exec(raw)?.[1];
}

/** Wrap the exact viewport resolver at the ray-pick boundary. The returned
 * pick keeps its original identity (including for existing face actions).
 * No caller-supplied body, face or edge string can mint an edit selection. */
export function bindExactSubobjectEditV2(
  viewport:Viewport, currentLease:()=>KernelReadLeaseV2|undefined,
) {
  const {view}=viewport;
  const picked=new WeakMap<KernelDisplayPickV2,{cache:KernelRenderCacheV2;authored:KernelDisplayPickV2}>();
  const active=()=>{
    const current=currentLease();
    return current?.documentId===view.documentId&&current.revision===view.revision?current:undefined;
  };
  function resolve(cache:KernelRenderCacheV2,kind:KernelDisplayPickV2["kind"],index:number) {
    const current=active();
    if(!current)return;
    const authored=kernelDisplayPickV2(view,cache,kind,index,current);
    if(!authored)return;
    const pick=viewport.resolve(cache,kind,index);
    if(!pick||pick.documentId!==authored.documentId||pick.revision!==authored.revision||
        pick.bodyId!==authored.bodyId||pick.kind!==authored.kind||pick.id!==authored.id)return;
    picked.set(pick,{cache,authored});
    return pick;
  }
  function prepare(name:string, raw:string, unit:MeasurementUnit, selection:Selection, allocateCapFaceId?:()=>string):Resolution {
    const kind=name.trim().toLowerCase();
    if(kind!=="offsetface"&&kind!=="moveedge"&&kind!=="cap")return {kind:"unhandled"};
    const current=active();
    if(!current)return {kind:"rejected",reason:"staleSelection"};
    const [pick]=selection.picks;
    if(selection.intent!=="subObject"||selection.picks.length!==1||!pick)
      return {kind:"rejected",reason:"singleSubobjectRequired"};
    const proof=picked.get(pick);
    if(!proof||!view.caches.includes(proof.cache)||pick.bodyId!==proof.cache.bodyId||
        pick.documentId!==current.documentId||pick.revision!==current.revision||
        pick.kind!==proof.authored.kind||pick.id!==proof.authored.id)
      return {kind:"rejected",reason:"foreignPick"};
    const {cache}=proof;
    const expected={documentId:current.documentId,expectedRevision:current.revision};
    if(kind==="cap"){
      if(pick.kind!=="edge")return {kind:"rejected",reason:"targetKind"};
      if(raw.trim()||!allocateCapFaceId)return {kind:"rejected",reason:"invalidParameters"};
      let id:string;
      try{id=allocateCapFaceId();}catch{return {kind:"rejected",reason:"invalidParameters"};}
      if(!active())return {kind:"rejected",reason:"staleSelection"};
      if(typeof id!=="string"||!id||id.trim()!==id||/[\x00-\x1f\x7f-\x9f]/.test(id)||
          new TextEncoder().encode(id).length>128||cache.triangleFaceIds.includes(id))
        return {kind:"rejected",reason:"invalidParameters"};
      // A display edge is not proof of a naked cycle. Only the Rust Cap
      // operation decides geometry eligibility and persistent ID freshness.
      return {kind:"ready",...expected,command:{
        type:"cap",target:{body:cache.bodyId,edge:proof.authored.id},new_face:id,
      }};
    }
    if(!units.includes(unit))return {kind:"rejected",reason:"invalidParameters"};
    if(kind==="offsetface"){
      if(pick.kind!=="face")return {kind:"rejected",reason:"targetKind"};
      const argument=distanceInput(raw,"Distance");
      if(argument===undefined)return {kind:"rejected",reason:"explicitParametersRequired"};
      const distance=parseModelLength(argument,unit);
      if(distance===null||distance===0)return {kind:"rejected",reason:"invalidParameters"};
      return {kind:"ready",...expected,command:{
        type:"offset_face",target:{body:cache.bodyId,face:pick.id},signed_distance:distance,
      }};
    }
    if(pick.kind!=="edge")return {kind:"rejected",reason:"targetKind"};
    const argument=distanceInput(raw,"Delta");
    if(argument===undefined)return {kind:"rejected",reason:"explicitParametersRequired"};
    const words=argument.split(",");
    if(words.length!==3)return {kind:"rejected",reason:"invalidParameters"};
    const [x,y,z]=words.map(value=>parseModelLength(value,unit));
    if(x==null||y==null||z==null||(x===0&&y===0&&z===0))return {kind:"rejected",reason:"invalidParameters"};
    const placement=cache.placement;
    if(!rigid(placement))return {kind:"rejected",reason:"invalidPlacement"};
    const world={x,y,z};
    // Displacement is a vector, not a point. The world origin cancels.
    const local={x:dot(world,placement.x_axis),y:dot(world,placement.y_axis),z:dot(world,placement.normal)};
    if(!finite(local))return {kind:"rejected",reason:"invalidParameters"};
    return {kind:"ready",...expected,command:{
      type:"move_edge",target:{body:cache.bodyId,edge:pick.id},local_displacement:local,
    }};
  }
  const owns=(pick:KernelDisplayPickV2)=>{
    if (active() && viewport.ownsBody?.(pick)) return true;
    const proof=picked.get(pick),live=active();
    return !!proof&&!!live&&view.caches.includes(proof.cache)&&pick.bodyId===proof.cache.bodyId&&
      pick.documentId===live.documentId&&pick.revision===live.revision&&
      pick.kind===proof.authored.kind&&pick.id===proof.authored.id;
  };
  return {resolve,prepare,owns};
}
