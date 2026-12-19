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

