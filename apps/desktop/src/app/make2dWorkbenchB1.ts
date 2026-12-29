import {parseModelLength,type MeasurementUnit} from "../core/measurement";
import type {PaneState} from "../viewport/cameraController";
import {exactGroupEntityIdsV2} from "./exactGroupEditV2";
import type {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {ClippingPlaneConfig} from "../viewport/controlPoints";
import type {ClippingSectionState} from "../viewport/clippingSectionFrame";

export const drawingViews=["current","4view","top","front","right","isometric","perspective","bottom","back","left"] as const;
export type DrawingView=typeof drawingViews[number];
export type DrawVector=[number,number,number];
export type DrawSection={origin:DrawVector;normal:DrawVector};
export type DrawingCamera={projection:"parallel"|"perspective";eye:DrawVector;target:DrawVector;up:DrawVector;fovYDegrees?:number;near?:number;far?:number};
export type DrawingOptions={view:DrawingView;output:"drawing"|"svg"|"dxf"|"pdf";includeHidden:boolean;includeTangents:boolean;keepSourceLayers:boolean;unit:MeasurementUnit;scaleDenominator:number;section?:DrawSection|null;explicitIds?:string[];extraIds?:string[];wholeDocument?:boolean};
export const drawingNames:ReadonlySet<string>=new Set(["Make2D","Make2DSVG","Make2DDXF","ExportPDF","ExportSVG"]);
export const drawingUnits:readonly MeasurementUnit[]=["mm","cm","m","ft","in"];
const viewName=(s:string)=>({iso:"isometric",four:"4view",fourview:"4view"} as Record<string,DrawingView>)[s]??drawingViews.find(x=>x===s);
const triple=(s:string,f:(s:string)=>number|null)=>{const xyz=s.split(",").map(v=>v.trim()?f(v):null);return xyz.length===3&&xyz.every(v=>v!==null&&Number.isFinite(v))?xyz as DrawVector:undefined;};

/** Parse user-facing choices only. Native Rust owns geometry and unit/scale writing. */
export function parseDrawingCommand(name:string,raw:string,unit:MeasurementUnit):DrawingOptions|undefined {
  if(!drawingNames.has(name))return;
  const options:DrawingOptions={view:name==="ExportPDF"||name==="ExportSVG"?"top":"current",output:name==="Make2DSVG"||name==="ExportSVG"?"svg":name==="Make2DDXF"?"dxf":name==="ExportPDF"?"pdf":"drawing",includeHidden:true,includeTangents:false,keepSourceLayers:false,unit,scaleDenominator:name==="ExportPDF"?100:1,...(name==="ExportPDF"||name==="ExportSVG"?{wholeDocument:true}:{})};
  for(const token of raw.trim().split(/\s+/).filter(Boolean)){
    const split=token.indexOf("="), key=split<0?"":token.slice(0,split).toLowerCase(),word=token.slice(split+1),value=word.toLowerCase().replace(/^_/,"");
    if(key==="view"||key==="direction"||!key&&viewName(value)){
      const view=viewName(value);if(!view)return;options.view=view;
    }else if(key==="unit"||key==="units"||!key&&drawingUnits.includes(value as MeasurementUnit)){
      if(!drawingUnits.includes(value as MeasurementUnit))return;options.unit=value as MeasurementUnit;
    }else if(key==="scale"||!key&&/^\d+(?::\d+)?$/.test(value)){
      const ratio=value.split(":").map(Number);const d=ratio.length===2?ratio[1]!/ratio[0]!:ratio[0];
      if(ratio.length>2||!ratio.every(n=>n>0&&Number.isFinite(n))||!Number.isFinite(d)||!(d!>0))return;
      options.scaleDenominator=d!;
    }else if(key==="format"||!key&&(value==="svg"||value==="dxf"||value==="pdf")){
      if((value!=="svg"&&value!=="dxf"&&value!=="pdf")||(name!=="Make2D"&&options.output!==value))return;options.output=value;
    }else if(["hidden","includehidden","tangents","includetangents","sourcelayers","keepsourcelayers"].includes(key)){
      if(!["yes","no","true","false","on","off","1","0"].includes(value))return;
      const field=key.includes("tangent")?"includeTangents":key.includes("layer")?"keepSourceLayers":"includeHidden";
      options[field]=["yes","true","on","1"].includes(value);
    }else if(key==="section"){
      if(["none","off","no"].includes(value)){options.section=null;continue;}
      const fields=value.split(":");if(fields.length!==2)return;
      const origin=triple(fields[0]!,s=>parseModelLength(s,unit)),normal=triple(fields[1]!,Number);
      if(!origin||!normal||!normal.some(v=>v!==0))return;options.section={origin,normal};
    }else if(key==="ids"){
      const ids=word.split(",").filter(Boolean);if(!ids.length)return;options.explicitIds=ids;
    }else return;
  }
  return options;
}
type Selection=ReturnType<ReturnType<typeof createExactInteractionSelectionV2>["get"]>;
export function collectDrawingScope(s:Selection,v:KernelReadProjectionV2|undefined,additional:readonly string[]) {
  if(s.view&&s.view!==v)return {ids:[...new Set(additional)]}; // never broaden a stale subset to the full model
  const ids=new Set<string>();
  if(s.body){ids.add(s.body.pick.bodyId);if(s.body.intent==="subObject"&&s.body.previous)ids.add(s.body.previous.bodyId);}
  if(s.curve)ids.add(s.curve.entityId);
  s.group?.bodies.forEach(p=>ids.add(p.bodyId));s.group?.curves.forEach(p=>ids.add(p.entityId));
  s.group?.points?.forEach(p=>ids.add(p.entityId));s.subObjects?.forEach(p=>ids.add(p.bodyId));
  s.drawingOccurrences?.forEach(id=>ids.add(id));
  additional.forEach(id=>ids.add(id));
  return ids.size?{ids:v?exactGroupEntityIdsV2(v,[...ids]):[...ids]}:undefined;
}

export function captureDrawingCamera(view:DrawingView,source:((preset?:PaneState["preset"])=>PaneState|undefined)|null):DrawingCamera|undefined{
  if(view!=="current"&&view!=="perspective"&&view!=="4view")return;
  const pane=source?.(view==="current"?undefined:"perspective");if(!pane)return;
  const c=pane.camera,eye=c.position.toArray() as DrawVector,target=pane.target.toArray() as DrawVector;
  // Camera.up is the orbit axis, not the actual rolled screen up.
  const up=c.up.clone().set(0,1,0).applyQuaternion(c.quaternion).toArray() as DrawVector;
  return {eye,target,up,projection:"isPerspectiveCamera" in c?"perspective":"parallel",
    ...("getEffectiveFOV" in c?{fovYDegrees:c.getEffectiveFOV()}:{}),near:c.near,far:c.far};
}
type V={x:number;y:number;z:number};
const coord=(p:V):DrawVector=>[p.x,p.y,p.z];
export function captureDrawingSection(plane:ClippingPlaneConfig,sections:readonly ClippingSectionState[],selected?:string|null):DrawSection|undefined{
  const section=sections.find(s=>s.enabled&&s.id===selected)??sections.find(s=>s.enabled);
  if(section){const normal=coord(section.normal);return {origin:coord(section.origin),normal:section.flip?normal.map(n=>n===0?0:-n) as DrawVector:normal};}
  if(plane.enabled){
    const i={x:0,y:1,z:2}[plane.axis],origin:DrawVector=[0,0,0],normal:DrawVector=[0,0,0];
    origin[i]=plane.position;normal[i]=plane.flip?-1:1;return {origin,normal};
  }
}
