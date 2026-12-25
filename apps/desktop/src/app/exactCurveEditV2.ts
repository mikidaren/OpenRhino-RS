import {filletLinePair,tuple,sub,dot as worldDot} from "./exactFilletLinePairV2";
import {parseModelLength,type MeasurementUnit} from "../core/measurement";
import type {ExactEditAuthorityV2} from "./exactEditV2";
import type {KernelDisplayPlacementV2} from "./kernelReadProjectionV2";

export type ExactCurveEditSelectionV2=Readonly<{documentId:string;revision:number;ids:readonly string[]}>;
type Chart=KernelDisplayPlacementV2;
type Edit=
  | {operation:"offset_2d";chart:Chart;curve:string;distance:number}
  | {operation:"trim_2d";chart:Chart;curve:string;from:number;to:number}
  | {operation:"fillet_2d";chart:Chart;incoming:string;outgoing:string;connector:string;radius:number}
  | {operation:"chamfer_2d";chart:Chart;incoming:string;outgoing:string;connector:string;first_setback:number;second_setback:number}
  | {operation:"join_curves";chart:Chart;pieces:string[];result:string;closed:boolean};
type Rejection="staleSelection"|"invalidCurves"|"invalidChart"|"invalidParameters"|"invalidOutputId";
type Resolution=
  | {kind:"ready";documentId:string;expectedRevision:number;command:{type:"curve_edit";edits:[Edit]}}
  | {kind:"rejected";reason:Rejection}
  | {kind:"unhandled"};

const names=new Set(["Offset2D","Trim2D","Fillet2D","Chamfer2D","JoinCurves"]);
export const isExactCurveEditV2=(name:string)=>names.has(name);
const sizeLimit=256;
const id=(s:string)=>typeof s==="string"&&s.trim().length>0&&!/[\x00-\x1f\x7f-\x9f]/.test(s);
const reject=(reason:Rejection):Resolution=>({kind:"rejected",reason});
const num=/^[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?$/i;
function dimensionless(value:string|undefined):number|undefined {
  if(value===undefined||!num.test(value))return;
  const n=Number(value);
  return Number.isFinite(n)?n:undefined;
}

function parseFields(raw:string):Map<string,string>|undefined {
  if(raw.length>512)return;
  const fields=new Map<string,string>(), s=raw.trim();
  if(s==="")return fields;
  const match=/\s*([a-z]+)\s*=\s*(\S+?)(?:\s+(mm|cm|m|ft|in)(?=\s|$))?(?=\s|$)/igy;
  while(match.lastIndex<s.length){
    const result=match.exec(s);
    if(!result)return;
    const [,k,v,unit]=result,key=k!.toLowerCase();
    if(fields.has(key))return;
    fields.set(key,v!+(unit??""));
  }
  return fields;
}

type XYZ=Chart["origin"];
function copyChart(chart:Chart|undefined):Chart|undefined {
  if(!chart)return;
  const {origin,x_axis:x,y_axis:y,normal:z}=chart;
  const finite=(p:XYZ)=>!!p&&[p.x,p.y,p.z].every(Number.isFinite);
  const cardinal=(p:XYZ)=>finite(p)&&[p.x,p.y,p.z].every(v=>v===0||Math.abs(v)===1)&&
    Math.abs(p.x)+Math.abs(p.y)+Math.abs(p.z)===1;
  if(!finite(origin)||![x,y,z].every(cardinal)||x.y*y.z-x.z*y.y!==z.x||x.z*y.x-x.x*y.z!==z.y||x.x*y.y-x.y*y.x!==z.z)return;
  const vec=(p:XYZ)=>({x:p.x,y:p.y,z:p.z});
  return {origin:vec(origin),x_axis:vec(x),y_axis:vec(y),normal:vec(z)};
}

/** Build one atomic edit from live minted curve receipts, never from user-provided IDs.
 * Chart is an explicit world-space SI frame; the owner decides coplanarity,
 * exact arithmetic, current topology, support and retired IDs. */
export function prepareExactCurveEditV2(
  name:string,raw:string,units:MeasurementUnit,selection:ExactCurveEditSelectionV2|undefined,
  authority:ExactEditAuthorityV2|undefined,chartInput:Chart|undefined,mintId:()=>string,
):Resolution {
  if(!isExactCurveEditV2(name))return {kind:"unhandled"};
  if(!authority||!selection||!id(authority.documentId)||!Number.isSafeInteger(authority.revision)||
    authority.revision<0||selection.documentId!==authority.documentId||
    selection.revision!==authority.revision)return reject("staleSelection");
  const {ids}=selection,{documentId,revision,entities}=authority;
  const single=name==="Offset2D"||name==="Trim2D",join=name==="JoinCurves";
  if((join?ids.length<2||ids.length>sizeLimit:ids.length!==(single?1:2))||
    new Set(ids).size!==ids.length||ids.some(s=>!id(s)||entities.get(s)?.kind!=="curve"))return reject("invalidCurves");
  const chart=copyChart(chartInput);
  if(!chart)return reject("invalidChart");
  const fields=parseFields(raw);
  if(!fields||!(["m","mm","cm","ft","in"] as const).includes(units))return reject("invalidParameters");
  const length=(k:string)=>{const v=fields.get(k);return v===undefined?null:parseModelLength(v,units);};
  const ready=(edit:Edit):Resolution=>({kind:"ready",documentId,expectedRevision:revision,command:{type:"curve_edit",edits:[edit]}});
  const output=()=>{const fresh=mintId();return id(fresh)&&!entities.has(fresh)?fresh:undefined;};
  const [a,b]=ids as readonly [string,string?];
  if(name==="Offset2D"){
    const distance=length("distance");
    return fields.size===1&&distance!==null&&distance!==0?ready({operation:"offset_2d",curve:a,chart,distance}):reject("invalidParameters");
  }
  if(name==="Trim2D"){
    const from=dimensionless(fields.get("from")),to=dimensionless(fields.get("to"));
    return fields.size===2&&from!==undefined&&to!==undefined&&from<to?ready({operation:"trim_2d",curve:a,chart,from,to}):reject("invalidParameters");
  }
  if(join){
    const flag=fields.get("closed")?.toLowerCase();
    if(fields.size!==0&&(fields.size!==1||flag!=="true"&&flag!=="false"))return reject("invalidParameters");
    const result=output();
    return result?ready({operation:"join_curves",pieces:[...ids],result,chart,closed:flag==="true"}):reject("invalidOutputId");
  }
  if(!b)return reject("invalidCurves");
  if(name==="Fillet2D"){
    const radius=length("radius");
    if(fields.size!==1||radius===null||!(radius>0))return reject("invalidParameters");
    const connector=output();
    return connector?ready({operation:"fillet_2d",incoming:a,outgoing:b,connector,chart,radius}):reject("invalidOutputId");
  }
  const first_setback=length("first"),second_setback=length("second");
  if(fields.size!==2||first_setback===null||second_setback===null||!(first_setback>0&&second_setback>0))return reject("invalidParameters");
  const connector=output();
  return connector?ready({operation:"chamfer_2d",incoming:a,outgoing:b,connector,chart,first_setback,second_setback}):reject("invalidOutputId");
}


export const isExactPickedCornerV2=(name:string):name is ExactPickedCornerNameV2=>name==="Fillet"||name==="Chamfer";
export type ExactPickedCornerNameV2="Fillet"|"Chamfer";
export type ExactCornerOptionsV2=Readonly<{first:number;second:number;trim:boolean;join:boolean}>;
export type ExactCornerCurveV2=Readonly<{
  cache:import("./kernelReadProjectionV2").KernelLineRenderCacheV2;
  point:XYZ;
}>;
export type ExactCornerCommandV2=Readonly<{type:"curve_edit";edits:readonly [{
  incoming:string;outgoing:string;connector:string;chart:Chart;extend:true;
}&({operation:"fillet_2d_directed";radius:number;engineering?:true;reverse_incoming?:true;reverse_outgoing?:true}|{operation:"chamfer_2d_directed";first_setback:number;second_setback:number})]}>;

export function updateExactCornerOptionsV2(name:ExactPickedCornerNameV2,previous:ExactCornerOptionsV2,
    raw:string,units:MeasurementUnit):ExactCornerOptionsV2|undefined{
  const s=raw.trim();
  if(!s)return previous;
  if(s.length>512)return;
  const length=(v:string)=>{const n=parseModelLength(v,units);return n!==null&&Number.isFinite(n)&&n>0?n:undefined;};
  const next={...previous};
  const fields=/\s*(radius|distances|distancea|distanceb|trim|join)\s*=\s*([^=]+?)(?=\s+[a-z]+\s*=|$)/igy;
  const seen=new Set<string>();
  const apply=(key:string,value:string)=>{
    if(seen.has(key))return false;
    seen.add(key);
    if(key==="trim"||key==="join"){
      if(!/^(yes|no)$/i.test(value))return false;
      next[key]=/^yes$/i.test(value);return true;
    }
    if(name==="Fillet"){
      const n=key==="radius"?length(value):undefined;
      if(n===undefined)return false;
      next.first=next.second=n;return true;
    }
    if(key==="distances"){
      const pair=value.split(",").map(length);
      if(pair.length!==2||pair[0]===undefined||pair[1]===undefined||seen.has("distancea")||seen.has("distanceb"))return false;
      [next.first,next.second]=[pair[0],pair[1]];return true;
    }
    const n=length(value);
    if(n===undefined||seen.has("distances")||!(key==="distancea"||key==="distanceb"))return false;
    next[key==="distancea"?"first":"second"]=n;return true;
  };
  if(!s.includes("="))return apply(name==="Fillet"?"radius":"distances",s)?next:undefined;
  while(fields.lastIndex<s.length){
    const field=fields.exec(s);
    if(!field||!apply(field[1]!.toLowerCase(),field[2]!.trim()))return;
  }
  return next;
}

/** Resolve the side of each proven line hit, not the authored geometry. Rust
 * exclusively constructs the connector and replacements. Its directed command
 * keeps incoming.start and outgoing.end and certifies perpendicular supports. */
export type ExactCornerPlanV2={kind:"ready";command:ExactCornerCommandV2}|{kind:"rejected";reason:string};
export function planExactPickedCornerV2(name:ExactPickedCornerNameV2,opts:ExactCornerOptionsV2,
    a:ExactCornerCurveV2,b:ExactCornerCurveV2,chartInput:Chart,connector:string):ExactCornerPlanV2{
  const refused=(reason:string):ExactCornerPlanV2=>({kind:"rejected",reason});
  const chart=copyChart(chartInput);
  if(opts.join)return refused("Join=Yes needs a native mixed-curve join");
  if(!opts.trim)return refused("Trim=No needs a native connector-only edit");
  if(a.cache.entityId===b.cache.entityId)return refused("pick two distinct lines");
  if(!id(connector)||connector===a.cache.entityId||connector===b.cache.entityId)return refused("invalid connector identity");
  if(name==="Fillet"){
    const pair=filletLinePair(a.cache,b.cache);
    if("error" in pair)return refused(pair.error!);
    const signA=worldDot(sub(tuple(a.point),pair.corner),pair.u),signB=worldDot(sub(tuple(b.point),pair.corner),pair.v);
    if(!signA||!signB||!Number.isFinite(signA)||!Number.isFinite(signB))return refused("pick a retained side away from the support intersection");
    const first=signA<0,second=signB<0;
    return {kind:"ready",command:{type:"curve_edit",edits:[{operation:"fillet_2d_directed",
      incoming:(first?a:b).cache.entityId,outgoing:(first?b:a).cache.entityId,connector,chart:chartInput,extend:true,
      radius:opts.first,engineering:true,...(first===second?(first?{reverse_outgoing:true}:{reverse_incoming:true}):{})}]}};
  }
  if(!chart)return refused("the active CPlane is not a certified cardinal chart");
  const dot=(u:XYZ,v:XYZ)=>u.x*v.x+u.y*v.y+u.z*v.z;
  const diff=(u:XYZ,v:XYZ)=>({x:u.x-v.x,y:u.y-v.y,z:u.z-v.z});
  const read=(h:ExactCornerCurveV2)=>{
    const start=diff(h.cache.placement.origin,chart.origin),cursor=diff(h.point,chart.origin);
    const [x,y,z]=h.cache.positions[1],delta={x,y,z};
    const dx=dot(delta,chart.x_axis),dy=dot(delta,chart.y_axis);
    if(![start.x,start.y,start.z,dx,dy,cursor.x,cursor.y,cursor.z].every(Number.isFinite))
      return {error:"invalid line or pick coordinates"} as const;
    if(dot(delta,chart.normal)!==0)return {error:"line direction is not coplanar with the active CPlane"} as const;
    if(dx===0&&dy===0)return {error:"degenerate line direction"} as const;
    if(dx!==0&&dy!==0)return {error:"native directed edit requires cardinal line supports in the active CPlane"} as const;
    return {x:dot(start,chart.x_axis),y:dot(start,chart.y_axis),dx,dy,
      cursorX:dot(cursor,chart.x_axis),cursorY:dot(cursor,chart.y_axis)};
  };
  const ca=read(a),cb=read(b);
  if("error" in ca)return refused(ca.error!);
  if("error" in cb)return refused(cb.error!);
  if((ca.dx===0)===(cb.dx===0))return refused("line supports are not perpendicular");
  const ix=ca.dx===0?ca.x:cb.x,iy=ca.dy===0?ca.y:cb.y;
  const keepsStart=(c:typeof ca)=>{
    const t=c.dx!==0?(c.cursorX-ix)/c.dx:(c.cursorY-iy)/c.dy;
    return t===0||!Number.isFinite(t)?undefined:t<0;
  };
  const first=keepsStart(ca),second=keepsStart(cb);
  // Exactly one input must pick its start side. Swapping two inputs preserves
  // the clicked sides, including unequal bevel distances.
  if(first===undefined||second===undefined)return refused("pick a retained side away from the support intersection");
  if(first===second)return refused("the native directed edit cannot preserve both selected retained sides");
  const incoming=(first?a:b).cache.entityId,outgoing=(first?b:a).cache.entityId;
  const common={incoming,outgoing,connector,chart,extend:true as const};
  return {kind:"ready",command:{type:"curve_edit",edits:[
    {...common,operation:"chamfer_2d_directed",first_setback:first?opts.first:opts.second,second_setback:first?opts.second:opts.first}]}};

}
