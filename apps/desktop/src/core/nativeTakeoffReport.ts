import type {ExactQuantityReportV2,QuantityMetric,QuantityMetrics} from "../app/exactQuantitiesV2";
import type {RhinoUnitSystem} from "../types/blueprint";

export type NativeTakeoffFormat="csv"|"json";
const factors:Record<RhinoUnitSystem,number>={mm:1000,cm:100,m:1,ft:1/0.3048,in:1/0.0254};
export const quantityFactor=(unit:RhinoUnitSystem,power:1|2|3)=>(factors[unit]??1)**power;
export const quantityUnit=(unit:RhinoUnitSystem,power:1|2|3)=>unit+(power===2?"²":power===3?"³":"");
const dimensions=[
  ["areaM2","area","Area",2],["volumeM3","volume","Volume",3],
  ["lengthM","length","Length",1],["perimeterM","perimeter","Perimeter",1],
] as const;

function displayMetric(metric:QuantityMetric,scale:number) {
  if (!metric || typeof metric !== "object") return {method:"not_applicable" as const,value:null};
  const value = metric.value == null ? null : (typeof metric.value === "number" ? (Number.isFinite(metric.value) ? metric.value*scale : null) : metric.value);
  return {...metric,value,
    ...(metric.lower==null?{}:{lower:(typeof metric.lower==="number"?(Number.isFinite(metric.lower)?metric.lower*scale:null):metric.lower)}),
    ...(metric.upper==null?{}:{upper:(typeof metric.upper==="number"?(Number.isFinite(metric.upper)?metric.upper*scale:null):metric.upper)})};
}

function displayMetrics(metrics:QuantityMetrics,unit:RhinoUnitSystem) {
  const convert=(metric:QuantityMetric,power:1|2|3)=>displayMetric(metric,quantityFactor(unit,power));
  return {area:convert(metrics.areaM2,2),volume:convert(metrics.volumeM3,3),length:convert(metrics.lengthM,1),
    perimeter:convert(metrics.perimeterM,1),centroid:Array.isArray(metrics.centroidM)&&metrics.centroidM.length===3&&metrics.centroidM.every((v:any)=>typeof v==="number"&&Number.isFinite(v))
      ?metrics.centroidM.map((v:number)=>v*quantityFactor(unit,1)):null};
}

type Field=string|number|null|undefined;
function csvField(value:Field):string{
  if(value==null)return "";
  let text=String(value);
  // Spreadsheet-safe text; numeric quantities (including signed numbers) remain numeric.
  if(typeof value==="string"&&(/^\s*[=+@-]/.test(text)||/^[\t\r\n]/.test(text))&&!/^\s*[+-]?\d+(?:\.\d+)?\s*$/.test(text))text="'"+text;
  return /[",\r\n]/.test(text)?'"'+text.replace(/"/g,'""')+'"':text;
}
const csvRow=(fields:Field[])=>fields.map(csvField).join(",");

function formatCsv(report:ExactQuantityReportV2,unit:RhinoUnitSystem):string{
  const headings=[
    "Record","Document ID","Revision","ID","Root ID","Object ID","Name","Kind","Instance path","Layer ID","Layer",
    "Layer path","Material ID","Material","Material owner","Material source","Definition ID","Definition",
    "Root count","Leaf count","Reason",
    ...dimensions.flatMap(([, ,label,power])=>[
      `${label} (${quantityUnit(unit,power)})`,`${label} method`,
      `${label} lower (${quantityUnit(unit,power)})`,`${label} upper (${quantityUnit(unit,power)})`,
    ]),
    ...["X","Y","Z"].map(axis=>`Centroid ${axis} (${unit})`),"Coverage",
    "Native Entity ID","Part ID","Root name","Group memberships","Locked","Perimeter meaning",
  ];
  const common=(kind:string,id:string):Field[]=>[kind,report.documentId,report.revision,id];
  function values(metrics?:QuantityMetrics):Field[]{
    if(!metrics||typeof metrics!=="object")return Array(dimensions.length*4+3).fill(null);
    const centroid = Array.isArray(metrics.centroidM)&&metrics.centroidM.length===3&&metrics.centroidM.every((v:any)=>typeof v==="number"&&Number.isFinite(v))
      ? metrics.centroidM.map((v:number)=>v*quantityFactor(unit,1)) : [null,null,null];
    return [
      ...dimensions.flatMap(([key,,,power])=>{
        const metric=displayMetric(metrics[key] as QuantityMetric,quantityFactor(unit,power));
        return [metric.value,metric.method,metric.lower,metric.upper];
      }),
      ...centroid,
    ];
  }
  const lines=[csvRow(headings)];
  for(const row of report.rows){
    lines.push(csvRow([...common("object",row.id),row.rootId,row.objectId,row.name,row.kind,
      JSON.stringify(row.instancePath),row.layer?.id,row.layer?.name,row.layer?JSON.stringify(row.layer.path):null,
      row.material?.id,row.material?.name,row.material?.owner,row.material?.kind,row.definition?.id,row.definition?.name,
      null,null,null,...values(row.metrics),null,row.entityId,row.partId,row.rootName,
      JSON.stringify(row.groups),row.locked===undefined?null:String(row.locked),report.perimeterMeaning]));
  }
  for(const group of report.groups){
    lines.push(csvRow([...common(group.kind,group.id),null,null,group.name,group.kind,
      ...Array(10).fill(null),group.rootCount,group.leafCount,null,...values(group.metrics),
      JSON.stringify(group.coverage),...Array(5).fill(null),report.perimeterMeaning]));
  }
  if(report.totals){
    lines.push(csvRow([...common("total",""),null,null,"Grand Total",null,...Array(10).fill(null),
      report.rootCount,report.leafCount,null,...values(report.totals),JSON.stringify(report.coverage),...Array(5).fill(null),report.perimeterMeaning]));
  }
  for(const row of report.skipped){
    lines.push(csvRow([...common("skipped",row.id),null,null,null,row.kind,...Array(12).fill(null),row.reason,...values(),null,row.bodyId,...Array(4).fill(null),report.perimeterMeaning]));
  }
  return "\uFEFF"+lines.join("\r\n")+"\r\n";
}

/** Convert native SI quantities for delivery, preserving IDs, revision, methods and bounds.
 * No display mesh is consulted and unavailable/non-applicable measurements stay null. */
export function formatNativeTakeoffReport(report:ExactQuantityReportV2,unit:RhinoUnitSystem,format:NativeTakeoffFormat):string{
  if(format==="csv")return formatCsv(report,unit);
  return JSON.stringify({...report,schema:"tomo.quantities.report/1",sourceSchema:report.schema,
    units:{length:unit,area:quantityUnit(unit,2),volume:quantityUnit(unit,3)},
    rows:report.rows.map(row=>({...row,metrics:displayMetrics(row.metrics,unit)})),
    groups:report.groups.map(group=>({...group,metrics:displayMetrics(group.metrics,unit)})),
    ...(report.totals?{totals:displayMetrics(report.totals,unit)}:{}),
  },null,2)+"\n";
}
