import type {BlueprintGraph,EvaluationResult} from "../../types/blueprint";

export type MassQuantity=Readonly<{method:"analytic_numeric"|"numeric_integral";value:number}>|
  Readonly<{method:"certified_interval";lower:number;upper:number}>|
  Readonly<{method:"not_applicable"|"unavailable"}>;
export type MassPropertiesRow=Readonly<{areaM2:MassQuantity;volumeM3:MassQuantity;centroidM:readonly [number,number,number]|null;densityKgM3:number|null;massKg:MassQuantity}>;
export type MassPropertiesReport=Readonly<{node:string;rows:readonly MassPropertiesRow[]}>;
export const MASS_REPORT_PORT="quantity_report";
const record=(v:unknown):v is Record<string,unknown>=>v!==null&&typeof v==="object"&&!Array.isArray(v);
const finite=(v:unknown):v is number=>typeof v==="number"&&Number.isFinite(v);
const nonnegative=(v:unknown):v is number=>finite(v)&&v>=0;
export function quantity(v:unknown):MassQuantity|undefined{
  if(!record(v))return;
  switch(v.method){
    case "analytic_numeric":case "numeric_integral":return nonnegative(v.value)?{method:v.method,value:v.value}:undefined;
    case "certified_interval":return nonnegative(v.lower)&&nonnegative(v.upper)&&v.lower<=v.upper?{method:v.method,lower:v.lower,upper:v.upper}:undefined;
    case "not_applicable":case "unavailable":return {method:v.method};
  }
}
/** Native quantities are receipts, never a secondary geometric calculation. */
export function readMassPropertiesRows(v:unknown):readonly MassPropertiesRow[]|undefined{
  if(!record(v)||v.kind!=="blueprint_mass_properties"||v.status!=="ready"||!Array.isArray(v.rows))return;
  const rows:MassPropertiesRow[]=[];
  for(const r of v.rows){
    if(!record(r))return;
    const areaM2=quantity(r.areaM2),volumeM3=quantity(r.volumeM3),massKg=quantity(r.massKg);
    if(!areaM2||!volumeM3||!massKg||!(r.densityKgM3===null||nonnegative(r.densityKgM3)))return;
    const c=r.centroidM;
    if(c!==null&&(!Array.isArray(c)||c.length!==3||!c.every(finite)))return;
    const centroidM=c===null?null:[c[0],c[1],c[2]] as const;
    rows.push({areaM2,volumeM3,centroidM,densityKgM3:r.densityKgM3,massKg});
  }
  return rows;
}
const evaluatedGraphs=new WeakMap<EvaluationResult,BlueprintGraph>();
export function associateMassPropertiesGraph(result:EvaluationResult,graph:BlueprintGraph){
  if(result.exactBlueprint?.massPropertiesReports?.length)evaluatedGraphs.set(result,graph);
}
export function massPropertiesGraph(result:EvaluationResult){return evaluatedGraphs.get(result);}
const number=(v:number)=>String(Number(v.toPrecision(8)));
export function formatQuantity(q:MassQuantity,unit:string,zh:boolean){
  if("value" in q)return `${number(q.value)} ${unit} · ${q.method==="analytic_numeric"?(zh?"解析数值":"Analytic numeric"):(zh?"数值积分":"Numeric integral")}`;
  if("lower" in q)return `[${q.lower}, ${q.upper}] ${unit} · ${zh?"认证区间":"Certified interval"}`;
  return q.method==="not_applicable"?(zh?"不适用":"Not applicable"):(zh?"不可用":"Unavailable");
}
export function massPropertiesPresentation(report:MassPropertiesReport,language:"en"|"zh-CN"){
  const zh=language==="zh-CN";
  const text=report.rows.length!==1?(zh?`原生算量 · ${report.rows.length} 项`:`Native quantities · ${report.rows.length} items`):(zh?"原生算量 · 查看数值":"Native quantities · View results");
  const lines=report.rows.map((r,i)=>[
    ...(report.rows.length>1?[`#${i+1}`]:[]),
    `${zh?"表面积":"Area"}: ${formatQuantity(r.areaM2,"m²",zh)}`,
    `${zh?"体积":"Volume"}: ${formatQuantity(r.volumeM3,"m³",zh)}`,
    `${zh?"世界质心":"World centroid"}: ${r.centroidM?`(${r.centroidM.map(number).join(", ")}) m`:(zh?"不可用":"Unavailable")}`,
    `${zh?"密度":"Density"}: ${r.densityKgM3===null?(zh?"不可用":"Unavailable"):`${number(r.densityKgM3)} kg/m³`}`,
    `${zh?"质量":"Mass"}: ${formatQuantity(r.massKg,"kg",zh)}`,
  ].join("\n"));
  return {text,title:lines.join("\n\n"),port:(id:string)=>{
    if(report.rows.length!==1)return;
    const r=report.rows[0];
    if(id==="volume")return formatQuantity(r.volumeM3,"m³",zh);
    if(id==="surface_area"||id==="area")return formatQuantity(r.areaM2,"m²",zh);
    if(id==="mass")return formatQuantity(r.massKg,"kg",zh);
    if(["centroid","center_of_mass","center"].includes(id))return r.centroidM?`(${r.centroidM.map(number).join(", ")}) m`:(zh?"不可用":"Unavailable");
  }};
}
