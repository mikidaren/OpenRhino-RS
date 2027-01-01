import type {BlueprintGraph,EvaluationResult} from "../../types/blueprint";
import {formatQuantity,quantity,type MassQuantity} from "./massPropertiesReport";

export const CURVE_QUANTITY_PORT="curve_quantity_report";
export const curveQuantityKind=(kind:string|undefined)=>kind==="curve.length"||kind==="math.section_props_2d";
export type CurveQuantityRow=Readonly<{lengthM:MassQuantity;areaM2:MassQuantity;perimeterM:MassQuantity;centroidM:readonly[number,number,number]|null;ixxM4:MassQuantity;iyyM4:MassQuantity;sectionModulusXM3:MassQuantity;sectionModulusYM3:MassQuantity}>;
export type CurveQuantityReport=Readonly<{node:string;rows:readonly CurveQuantityRow[]}>;
const record=(v:unknown):v is Record<string,unknown>=>v!==null&&typeof v==="object"&&!Array.isArray(v);
const finite=(v:unknown):v is number=>typeof v==="number"&&Number.isFinite(v);
export function readCurveQuantityRows(v:unknown):readonly CurveQuantityRow[]|undefined{
  if(!record(v)||v.kind!=="blueprint_curve_quantities"||v.status!=="ready"||!Array.isArray(v.rows))return;
  const rows:CurveQuantityRow[]=[];
  for(const r of v.rows){
    if(!record(r))return;
    const lengthM=quantity(r.lengthM),areaM2=quantity(r.areaM2),perimeterM=quantity(r.perimeterM),ixxM4=quantity(r.ixxM4),iyyM4=quantity(r.iyyM4),sectionModulusXM3=quantity(r.sectionModulusXM3),sectionModulusYM3=quantity(r.sectionModulusYM3);
    if(!lengthM||!areaM2||!perimeterM||!ixxM4||!iyyM4||!sectionModulusXM3||!sectionModulusYM3)return;
    const c=r.centroidM;
    if(c!==null&&(!Array.isArray(c)||c.length!==3||!c.every(finite)))return;
    const centroidM=c===null?null:[c[0],c[1],c[2]] as const;
    rows.push({lengthM,areaM2,perimeterM,centroidM,ixxM4,iyyM4,sectionModulusXM3,sectionModulusYM3});
  }
  return rows;
}
const evaluatedGraphs=new WeakMap<EvaluationResult,BlueprintGraph>();
export function associateCurveQuantityGraph(result:EvaluationResult,graph:BlueprintGraph){
  if(result.exactBlueprint?.curveQuantityReports?.length)evaluatedGraphs.set(result,graph);
}
export function curveQuantityGraph(result:EvaluationResult){return evaluatedGraphs.get(result);}
const number=(v:number)=>String(Number(v.toPrecision(8)));
const ports=[["area","areaM2","m²","面积","Area"],["perimeter","perimeterM","m","周长","Perimeter"],["ixx","ixxM4","m⁴","二次矩 Ixx","Second moment Ixx"],["iyy","iyyM4","m⁴","二次矩 Iyy","Second moment Iyy"],["section_modulus_x","sectionModulusXM3","m³","X 截面模数","Section modulus X"],["section_modulus_y","sectionModulusYM3","m³","Y 截面模数","Section modulus Y"]] as const;
export function curveQuantityPresentation(report:CurveQuantityReport,kind:string,language:"en"|"zh-CN"){
  const zh=language==="zh-CN",length=kind==="curve.length";
  const text=report.rows.length!==1?(zh?`原生算量 · ${report.rows.length} 项`:`Native quantities · ${report.rows.length} items`):(zh?"原生算量 · 查看数值":"Native quantities · View results");
  const centroid=(r:CurveQuantityRow)=>r.centroidM?`(${r.centroidM.map(number).join(", ")}) m`:(zh?"不可用":"Unavailable");
  const lines=report.rows.map((r,i)=>[
    ...(report.rows.length>1?[`#${i+1}`]:[]),
    ...(length?[`${zh?"弧长":"Length"}: ${formatQuantity(r.lengthM,"m",zh)}`]:[...ports.map(([,key,unit,lzh,len])=>`${zh?lzh:len}: ${formatQuantity(r[key],unit,zh)}`),`${zh?"世界形心":"World centroid"}: ${centroid(r)}`]),
  ].join("\n"));
  return {text,title:lines.join("\n\n"),port:(id:string)=>{
    if(report.rows.length!==1)return;
    const r=report.rows[0];
    if(length)return id==="length"?formatQuantity(r.lengthM,"m",zh):undefined;
    if(id==="centroid")return centroid(r);
    const p=ports.find(port=>port[0]===id);
    return p&&formatQuantity(r[p[1]],p[2],zh);
  }};
}
