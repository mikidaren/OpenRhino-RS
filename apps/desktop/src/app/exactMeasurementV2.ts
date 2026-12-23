import {parseModelLength,type MeasurementUnit} from "../core/measurement";

/** Command preparation/receipt validation for v2 Rust read-only measurements.
 * The controller must serialize queries in its ready phase, supply the live
 * lease on return, and never try a legacy estimate for a refused exact query. */
type Lease = Readonly<{documentId:string;revision:number}>;
type Point = Readonly<{x:number;y:number;z:number}>;
type Metric = "area"|"volume"|"mass_properties";
type Query = Readonly<{kind:"body";metric:Metric;entityId:string}> |
  Readonly<{kind:"distance";start:Point;end:Point}> |
  Readonly<{kind:"length";entityId:string}> |
  Readonly<{kind:"angle";from1:Point;to1:Point;from2:Point;to2:Point}>;
type Plan = Readonly<{request:string;lease:Lease}> & (
  Readonly<{kind:"body";metric:Metric;op:"execute"}>|Readonly<{kind:"distance";op:"execute"}>|
  Readonly<{kind:"angle";op:"measure_angle"}>|Readonly<{kind:"length";op:"measure_curve_length";entityId:string}>);
type Result = Readonly<{kind:"distance";metres:number}> | Readonly<{kind:"length";metres:number}> |
  Readonly<{kind:"angle";radians:number;degrees:number}> | Readonly<{
  kind:"body";metric:Metric;value:Readonly<{
    areaM2:number;volumeM3:number;centroidM:Point;boundsMinM:Point;boundsMaxM:Point;
  }>;
}>;
const axes = ["x","y","z"] as const;
const finite = (v:unknown):v is number=>typeof v==="number"&&Number.isFinite(v);
const row = (v:unknown):Record<string,unknown>|undefined=>
  v!==null&&typeof v==="object"&&!Array.isArray(v)?v as Record<string,unknown>:undefined;
function point(v:unknown):Point|undefined {
  const p=row(v);
  return p&&finite(p.x)&&finite(p.y)&&finite(p.z)?Object.freeze({x:p.x,y:p.y,z:p.z}):undefined;
}
const identifier=(s:unknown):s is string=>typeof s==="string"&&!!s.trim()&&!/[\x00-\x1f\x7f-\x9f]/.test(s);

/** Validate only native leg admission; the angle itself is measured in Rust. */
export function validAngleLegV2(from:Point,to:Point):boolean {
  const delta=axes.map(axis=>to[axis]-from[axis]);
  return delta.every(Number.isFinite)&&delta.some(value=>value!==0);
}

export function prepareExactMeasurementV2(lease:Lease,query:Query):Plan|undefined {
  if(!identifier(lease.documentId)||new TextEncoder().encode(lease.documentId).length>128||
      !Number.isSafeInteger(lease.revision)||lease.revision<0)return;
  const pinned=Object.freeze({documentId:lease.documentId,revision:lease.revision});
  const request=(command:unknown)=>JSON.stringify({protocolVersion:2,documentId:pinned.documentId,
    op:"execute",expectedRevision:pinned.revision,command});
  const read=(op:"measure_angle"|"measure_curve_length", fields:object)=>JSON.stringify({
    protocolVersion:2,documentId:pinned.documentId,op,expectedRevision:pinned.revision,...fields,
  });
  if(query.kind==="length"&&identifier(query.entityId)&&new TextEncoder().encode(query.entityId).length<=256){
    return Object.freeze({kind:"length",lease:pinned,entityId:query.entityId,op:"measure_curve_length",request:read("measure_curve_length",{entityId:query.entityId})});
  } else if(query.kind==="angle"){
    const from1=point(query.from1),to1=point(query.to1),from2=point(query.from2),to2=point(query.to2);
    if(from1&&to1&&from2&&to2&&validAngleLegV2(from1,to1)&&validAngleLegV2(from2,to2))return Object.freeze({kind:"angle",lease:pinned,op:"measure_angle",request:read("measure_angle",{from1,to1,from2,to2})});
  } else if(query.kind==="distance"){
    const start=point(query.start),end=point(query.end);
    if(start&&end)return Object.freeze({kind:"distance",lease:pinned,op:"execute",request:request({type:"distance",start,end})});
  }else if(query.kind==="body"&&identifier(query.entityId)&&
      (query.metric==="area"||query.metric==="volume"||query.metric==="mass_properties")){
    return Object.freeze({kind:"body",metric:query.metric,lease:pinned,op:"execute",request:request({type:"mass_properties",entity:query.entityId})});
  }
}

export function decodeExactMeasurementV2(plan:Plan,raw:unknown,current:Lease|undefined):Result|undefined {
  const {documentId,revision}=plan.lease;
  if(current?.documentId!==documentId||current.revision!==revision)return;
  const wire=row(raw);
  if(!wire||wire.ok!==true||wire.protocolVersion!==2||wire.documentId!==documentId||
      wire.revision!==revision)return;
  const result=row(wire.result);
  if(result?.op!==plan.op)return;
  if(plan.kind==="length"){
    if(result.entityId===plan.entityId&&finite(result.metres)&&result.metres>0)
      return Object.freeze({kind:"length",metres:result.metres});
    return;
  }
  if(plan.kind==="angle"){
    const {radians,degrees}=result;
    if(finite(radians)&&finite(degrees)&&radians>=0&&radians<=Math.PI&&degrees>=0&&degrees<=180&&
        Math.abs(degrees-radians*180/Math.PI)<1e-11)
      return Object.freeze({kind:"angle",radians,degrees});
    return;
  }
  const reply=row(result.reply);
  if(reply?.base_revision!==revision||reply.revision!==revision)return;
  const output=row(reply.output);
  if(plan.kind==="distance"){
    if(output?.kind==="distance"&&finite(output.metres)&&output.metres>=0)
      return Object.freeze({kind:"distance",metres:output.metres});
    return;
  }
  const p=output?.kind==="mass_properties"?row(output.value):undefined;
  if(!p||!finite(p.area)||p.area<=0||!finite(p.volume)||p.volume<=0)return;
  const centroid=point(p.centroid),min=point(p.bounds_min),max=point(p.bounds_max);
  if(!centroid||!min||!max||axes.some(a=>min[a]>=max[a]||centroid[a]<min[a]||centroid[a]>max[a]))return;
  return Object.freeze({kind:"body",metric:plan.metric,value:Object.freeze({
    areaM2:p.area,volumeM3:p.volume,centroidM:centroid,boundsMinM:min,boundsMaxM:max,
  })});
}


/** Named world points use document units unless an explicit suffix overrides them. */
export function exactAngleInputV2(raw:string,units:MeasurementUnit="m"):Extract<Query,{kind:"angle"}>|undefined {
  if(raw.length>512)return;
  const tokens=raw.trim().replace(/\s*([=,])\s*/g,"$1").split(/\s+/), fields=new Map<string,Point>();
  if(tokens.length!==4)return;
  for(const token of tokens){
    const match=/^(from1|to1|from2|to2)=(.*)$/i.exec(token);
    if(!match)return;
    const key=match[1].toLowerCase(), xyz=match[2].split(",").map(x=>parseModelLength(x,units));
    if(fields.has(key)||xyz.length!==3||!xyz.every(finite))return;
    const [x,y,z]=xyz;
    fields.set(key,{x,y,z});
  }
  const from1=fields.get("from1"),to1=fields.get("to1"),from2=fields.get("from2"),to2=fields.get("to2");
  if(from1&&to1&&from2&&to2&&validAngleLegV2(from1,to1)&&validAngleLegV2(from2,to2))return {kind:"angle",from1,to1,from2,to2};
}
