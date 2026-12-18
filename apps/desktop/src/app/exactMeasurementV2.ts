/** Command preparation/receipt validation for v2 Rust read-only measurements.
 * The controller must serialize queries in its ready phase, supply the live
 * lease on return, and never try a legacy estimate for a refused exact query. */
type Lease = Readonly<{documentId:string;revision:number}>;
type Point = Readonly<{x:number;y:number;z:number}>;
type Metric = "area"|"volume"|"mass_properties";
type Query = Readonly<{kind:"body";metric:Metric;entityId:string}> |
  Readonly<{kind:"distance";start:Point;end:Point}>;
type Plan = Readonly<{request:string;lease:Lease}> & (
  Readonly<{kind:"body";metric:Metric}>|Readonly<{kind:"distance"}>);
type Result = Readonly<{kind:"distance";metres:number}> | Readonly<{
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

export function prepareExactMeasurementV2(lease:Lease,query:Query):Plan|undefined {
  if(!identifier(lease.documentId)||new TextEncoder().encode(lease.documentId).length>128||
      !Number.isSafeInteger(lease.revision)||lease.revision<0)return;
  const pinned=Object.freeze({documentId:lease.documentId,revision:lease.revision});
  const request=(command:unknown)=>JSON.stringify({protocolVersion:2,documentId:pinned.documentId,
    op:"execute",expectedRevision:pinned.revision,command});
  if(query.kind==="distance"){
    const start=point(query.start),end=point(query.end);
    if(start&&end)return Object.freeze({kind:"distance",lease:pinned,request:request({type:"distance",start,end})});
  }else if(query.kind==="body"&&identifier(query.entityId)&&
      (query.metric==="area"||query.metric==="volume"||query.metric==="mass_properties")){
    return Object.freeze({kind:"body",metric:query.metric,lease:pinned,request:request({type:"mass_properties",entity:query.entityId})});
  }
}

export function decodeExactMeasurementV2(plan:Plan,raw:unknown,current:Lease|undefined):Result|undefined {
  const {documentId,revision}=plan.lease;
  if(current?.documentId!==documentId||current.revision!==revision)return;
  const wire=row(raw);
  if(!wire||wire.ok!==true||wire.protocolVersion!==2||wire.documentId!==documentId||
      wire.revision!==revision)return;
  const result=row(wire.result),reply=row(result?.reply);
  if(result?.op!=="execute"||reply?.base_revision!==revision||reply.revision!==revision)return;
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
